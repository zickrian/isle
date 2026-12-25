// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What an agent asks its user beyond a permission: questions with choices, and a plan to approve. Read
//! strictly: anything the island could not show whole, as it is, stays in the terminal (`None`).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::hides;

const MAX_QUESTIONS: usize = 4;
const MAX_CHOICES: usize = 8;
const MAX_LINE: usize = 300;
const MAX_PREVIEW: usize = 4_000;
const MAX_PLAN: usize = 32_000;
/// The longest answer or comment typed on the island.
pub const MAX_OWN: usize = 2_000;

/// Whether `tool` asks the user something of its own: allowing it, as a permission, answers nothing.
pub fn asks_itself(tool: &str) -> bool {
    matches!(tool, "AskUserQuestion" | "ExitPlanMode")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    pub description: String,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub text: String,
    pub header: String,
    pub many: bool,
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Ask {
    Questions { questions: Vec<Question> },
    Plan { text: String },
}

/// Choices by position, never by their words: the hook writes the agent's own words back.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    #[serde(default)]
    pub picked: Vec<usize>,
    #[serde(default)]
    pub own: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Reply {
    Answers { answers: Vec<Answer> },
    Approve,
    Change { note: String },
}

fn line(value: &Value, max: usize) -> Option<String> {
    let text = value.as_str()?;
    (text.chars().count() <= max && !text.chars().any(hides)).then(|| text.to_owned())
}

fn lines(value: &Value, max: usize) -> Option<String> {
    let text = value.as_str()?;
    let whole =
        text.chars().count() <= max && !text.chars().any(|c| hides(c) && !matches!(c, '\n' | '\t'));
    whole.then(|| text.to_owned())
}

fn absent(value: &Value) -> bool {
    value.is_null() || value.as_str() == Some("")
}

impl Ask {
    /// The question or plan in a `PermissionRequest` payload; `None` for any other tool, or one to leave
    /// to the terminal.
    pub fn read(payload: &Value) -> Option<Self> {
        let tool = payload["tool_name"].as_str()?;
        (payload["hook_event_name"] == "PermissionRequest")
            .then(|| Self::of(tool, &payload["tool_input"]))?
    }

    /// The question or plan `tool` asks with `input`.
    pub fn of(tool: &str, input: &Value) -> Option<Self> {
        match tool {
            "AskUserQuestion" => {
                questions(&input["questions"]).map(|questions| Ask::Questions { questions })
            }
            "ExitPlanMode" => lines(&input["plan"], MAX_PLAN)
                .filter(|text| !text.trim().is_empty())
                .map(|text| Ask::Plan { text }),
            _ => None,
        }
    }

    /// Whether `reply` answers this, whole and nothing else.
    pub fn takes(&self, reply: &Reply) -> bool {
        match (self, reply) {
            (Ask::Questions { questions }, Reply::Answers { answers }) => {
                questions.len() == answers.len()
                    && questions
                        .iter()
                        .zip(answers)
                        .all(|(question, answer)| question.takes(answer))
            }
            (Ask::Plan { .. }, Reply::Approve) => true,
            (Ask::Plan { .. }, Reply::Change { note }) => typed(note),
            _ => false,
        }
    }
}

fn typed(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= MAX_OWN && !text.contains('\0')
}

impl Question {
    fn takes(&self, answer: &Answer) -> bool {
        let count = answer.picked.len() + usize::from(answer.own.is_some());
        let distinct = answer
            .picked
            .iter()
            .enumerate()
            .all(|(i, n)| !answer.picked[..i].contains(n));
        distinct
            && answer.picked.iter().all(|&n| n < self.choices.len())
            && answer.own.as_deref().is_none_or(typed)
            && if self.many { count > 0 } else { count == 1 }
    }

    /// In the agent's own words: one, or a list where several may be picked.
    fn words(&self, answer: &Answer) -> Value {
        let picked = answer.picked.iter().map(|&n| self.choices[n].label.clone());
        let mut words: Vec<String> = picked.chain(answer.own.clone()).collect();
        if self.many {
            json!(words)
        } else {
            json!(words.remove(0))
        }
    }
}

fn questions(value: &Value) -> Option<Vec<Question>> {
    let list = value.as_array()?;
    if list.is_empty() || list.len() > MAX_QUESTIONS {
        return None;
    }
    let read: Vec<Question> = list.iter().map(question).collect::<Option<_>>()?;
    // Answers go back under the question's words: two alike could not be told apart.
    unique(read.iter().map(|question| question.text.as_str())).then_some(read)
}

fn question(value: &Value) -> Option<Question> {
    let choices: Vec<Choice> = value["options"]
        .as_array()?
        .iter()
        .map(choice)
        .collect::<Option<_>>()?;
    if choices.is_empty()
        || choices.len() > MAX_CHOICES
        || !unique(choices.iter().map(|c| c.label.as_str()))
    {
        return None;
    }
    Some(Question {
        text: line(&value["question"], MAX_LINE).filter(|text| !text.trim().is_empty())?,
        header: if absent(&value["header"]) {
            String::new()
        } else {
            line(&value["header"], MAX_LINE)?
        },
        many: value["multiSelect"].as_bool().unwrap_or(false),
        choices,
    })
}

fn choice(value: &Value) -> Option<Choice> {
    let description = &value["description"];
    let preview = &value["preview"];
    Some(Choice {
        label: line(&value["label"], MAX_LINE).filter(|text| !text.trim().is_empty())?,
        description: if absent(description) {
            String::new()
        } else {
            line(description, MAX_LINE)?
        },
        preview: if absent(preview) {
            None
        } else {
            Some(lines(preview, MAX_PREVIEW)?)
        },
    })
}

fn unique<'a>(mut words: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = std::collections::HashSet::new();
    words.all(|word| seen.insert(word))
}

/// What the hook prints for `reply`: `None` (nothing: the terminal goes on asking) unless it answers what
/// this very payload asked. The input is the agent's own, with only `answers` added.
pub fn output(payload: &Value, reply: &Reply) -> Option<String> {
    let ask = Ask::read(payload)?;
    if !ask.takes(reply) {
        return None;
    }
    let decision = match (&ask, reply) {
        (Ask::Questions { questions }, Reply::Answers { answers }) => {
            let mut input = payload["tool_input"].as_object()?.clone();
            let words: Map<String, Value> = questions
                .iter()
                .zip(answers)
                .map(|(question, answer)| (question.text.clone(), question.words(answer)))
                .collect();
            input.insert("answers".into(), Value::Object(words));
            json!({"behavior": "allow", "updatedInput": input})
        }
        // Edits still ask: a plan approved here never raises the permission mode.
        (Ask::Plan { .. }, Reply::Approve) => json!({
            "behavior": "allow",
            "updatedInput": payload["tool_input"],
            "updatedPermissions": [{"type": "setMode", "mode": "default", "destination": "session"}],
        }),
        (Ask::Plan { .. }, Reply::Change { note }) => json!({
            "behavior": "deny",
            "message": format!("The user wants changes to the plan before approving it:\n{}", note.trim()),
        }),
        _ => return None,
    };
    Some(
        json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}})
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked() -> Value {
        json!({"hook_event_name": "PermissionRequest", "tool_name": "AskUserQuestion", "tool_input": {"questions": [
            {"question": "Which framework?", "header": "Framework", "multiSelect": false, "options": [
                {"label": "React", "description": "Library"}, {"label": "Vue", "description": "Framework"}]},
            {"question": "Extras?", "header": null, "multiSelect": true, "options": [
                {"label": "Tests"}, {"label": "Docs"}, {"label": "CI"}]}]}})
    }

    fn plan(text: &str) -> Value {
        json!({"hook_event_name": "PermissionRequest", "tool_name": "ExitPlanMode",
            "tool_input": {"plan": text, "planFilePath": "/p.md"}})
    }

    fn picked(answers: &[&[usize]]) -> Reply {
        let answers = answers
            .iter()
            .map(|picked| Answer {
                picked: picked.to_vec(),
                own: None,
            })
            .collect();
        Reply::Answers { answers }
    }

    fn decision(payload: &Value, reply: &Reply) -> Value {
        let out: Value = serde_json::from_str(&output(payload, reply).unwrap()).unwrap();
        out["hookSpecificOutput"]["decision"].clone()
    }

    #[test]
    fn answers_go_back_in_the_agents_own_words() {
        let decision = decision(&asked(), &picked(&[&[1], &[0, 2]]));
        assert_eq!(decision["behavior"], "allow");
        assert_eq!(
            decision["updatedInput"]["questions"],
            asked()["tool_input"]["questions"]
        );
        assert_eq!(
            decision["updatedInput"]["answers"],
            json!({"Which framework?": "Vue", "Extras?": ["Tests", "CI"]})
        );
    }

    #[test]
    fn an_answer_that_does_not_fit_prints_nothing() {
        let bad: [&[&[usize]]; 6] = [
            &[&[1]],
            &[&[], &[0]],
            &[&[0, 1], &[0]],
            &[&[2], &[0]],
            &[&[0], &[]],
            &[&[0], &[1, 1]],
        ];
        for answers in bad {
            assert_eq!(output(&asked(), &picked(answers)), None, "{answers:?}");
        }
        assert_eq!(output(&asked(), &Reply::Approve), None);
        assert_eq!(output(&plan("# A"), &picked(&[&[0]])), None);
    }

    #[test]
    fn typed_words_are_an_answer() {
        let own = |own: &str| Reply::Answers {
            answers: vec![
                Answer {
                    picked: vec![],
                    own: Some(own.into()),
                },
                Answer {
                    picked: vec![1],
                    own: Some("Changelog".into()),
                },
            ],
        };
        let answers = decision(&asked(), &own("Svelte"))["updatedInput"]["answers"].clone();
        assert_eq!(
            answers,
            json!({"Which framework?": "Svelte", "Extras?": ["Docs", "Changelog"]})
        );
        assert_eq!(output(&asked(), &own("  ")), None);
        assert_eq!(output(&asked(), &own(&"x".repeat(MAX_OWN + 1))), None);
    }

    #[test]
    fn what_cannot_be_shown_as_it_is_stays_in_the_terminal() {
        let with = |path: &str, value: Value| {
            let mut p = asked();
            *p.pointer_mut(path).unwrap() = value;
            p
        };
        let first = "/tool_input/questions/0";
        for payload in [
            with(&format!("{first}/question"), json!("Safe\u{202e}?")),
            with(&format!("{first}/question"), json!("Extras?")),
            with(&format!("{first}/options/0/label"), json!("Vue")),
            with(
                &format!("{first}/options/0/label"),
                json!("a".repeat(MAX_LINE + 1)),
            ),
            with(
                &format!("{first}/options/0/description"),
                json!("a\u{200b}b"),
            ),
            with(&format!("{first}/options"), json!([])),
            with("/tool_input/questions", json!([])),
            with("/tool_input/questions", json!("text")),
            with("/hook_event_name", json!("PreToolUse")),
            plan(""),
            plan("a\u{1b}[2Jb"),
            plan(&"x".repeat(MAX_PLAN + 1)),
        ] {
            assert_eq!(Ask::read(&payload), None, "{payload}");
        }
    }

    #[test]
    fn a_plan_is_approved_without_raising_the_mode_or_sent_back() {
        let asked = plan("# Plan\n\n1. Do it\n");
        let yes = decision(&asked, &Reply::Approve);
        assert_eq!(yes["updatedInput"], asked["tool_input"]);
        assert_eq!(
            yes["updatedPermissions"],
            json!([{"type": "setMode", "mode": "default", "destination": "session"}])
        );
        let no = decision(
            &asked,
            &Reply::Change {
                note: " use sqlite ".into(),
            },
        );
        assert_eq!(no["behavior"], "deny");
        assert!(no["message"].as_str().unwrap().ends_with("\nuse sqlite"));
        assert_eq!(output(&asked, &Reply::Change { note: " ".into() }), None);
    }

    #[test]
    fn a_reply_with_more_than_it_should_is_refused() {
        assert!(serde_json::from_str::<Reply>(r#"{"kind":"approve"}"#).is_ok());
        assert!(
            serde_json::from_str::<Reply>(
                r#"{"kind":"answers","answers":[{"picked":[0],"mode":"auto"}]}"#
            )
            .is_err()
        );
        assert!(serde_json::from_str::<Reply>(r#"{"kind":"always"}"#).is_err());
    }
}
