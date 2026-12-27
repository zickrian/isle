// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! One step in an agent's session, in Isle's words. Each agent's hooks are read into these here, in the
//! hook's own process, so what a tool is given or returns never leaves it: only a short label does.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{cut, form, payload, shows_whole};

const MAX_ID: usize = 100;
const MAX_LABEL: usize = 80;
const MAX_NAME: usize = 40;
const MAX_QUESTION: usize = 160;
const MAX_CHOICE: usize = 40;
const MAX_QUESTIONS: usize = 4;
const MAX_CHOICES: usize = 4;
/// The longest last words of a turn: what the Agents page has room for.
const MAX_SAID: usize = 400;
/// Codex's tool that asks the user.
pub(super) const CODEX_ASKS: &str = "request_user_input";

/// A question to show, not to answer: its words and its choices'.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub text: String,
    pub choices: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Signal {
    Started,
    Prompted,
    Tool {
        id: String,
        label: String,
        /// What it asks in its terminal alone; it waits for the user until the call is done.
        #[serde(default)]
        asks: Vec<Shown>,
    },
    /// `call` tells which ask it was, if it was one (see `call`).
    ToolDone {
        id: String,
        failed: bool,
        call: u64,
    },
    /// It waits for the user to answer `call`, on the island or in its terminal.
    Asked {
        call: u64,
    },
    /// The user answered `call` in the agent's terminal: it goes on.
    Answered {
        call: u64,
    },
    Helper {
        id: String,
        name: String,
    },
    HelperDone {
        id: String,
    },
    Task {
        id: String,
    },
    TaskDone {
        id: String,
    },
    Progress {
        done: u16,
        total: u16,
    },
    Compacting,
    Compacted,
    /// `said`: its last words, short (see `payload::prose`).
    Stopped {
        background: bool,
        #[serde(default)]
        said: String,
    },
    Failed {
        why: String,
    },
    Interrupted,
    Ended,
}

impl Signal {
    /// Every text on one line and cut to size: any program of the session can send one.
    pub fn checked(mut self) -> Self {
        let tidy = |text: &mut String, max: usize| *text = short(text, max);
        match &mut self {
            Signal::Tool { id, label, asks } => {
                tidy(id, MAX_ID);
                tidy(label, MAX_LABEL);
                asks.truncate(MAX_QUESTIONS);
                for Shown { text, choices } in asks {
                    tidy(text, MAX_QUESTION);
                    choices.truncate(MAX_CHOICES);
                    choices
                        .iter_mut()
                        .for_each(|choice| tidy(choice, MAX_CHOICE));
                }
            }
            Signal::Helper { id, name } => {
                tidy(id, MAX_ID);
                tidy(name, MAX_NAME);
            }
            Signal::ToolDone { id, .. }
            | Signal::HelperDone { id }
            | Signal::Task { id }
            | Signal::TaskDone { id } => tidy(id, MAX_ID),
            Signal::Failed { why } => tidy(why, MAX_NAME),
            Signal::Stopped { said, .. } => *said = cut(said, MAX_SAID),
            _ => {}
        }
        self
    }
}

/// `text` as it is, without what hides or reorders it, at most `max` characters.
fn short(text: &str, max: usize) -> String {
    text.chars()
        .filter(|&c| shows_whole(c.encode_utf8(&mut [0; 4]), 1))
        .take(max)
        .collect()
}

fn file_name(value: &Value) -> String {
    let path = value.as_str().unwrap_or_default();
    short(
        path.rsplit(['/', '\\']).next().unwrap_or_default(),
        MAX_LABEL,
    )
}

/// The site alone: no user, path or query, where secrets are.
fn site(value: &Value) -> String {
    let url = value.as_str().unwrap_or_default();
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    short(host.rsplit('@').next().unwrap_or_default(), MAX_LABEL)
}

/// The program alone, past any `NAME=value` before it: a command's arguments may hold secrets.
fn program(value: &Value) -> String {
    let words = value.as_str().unwrap_or_default().split_whitespace();
    let program = words
        .skip_while(|word| word.contains('='))
        .map(|word| word.trim_matches(['(', '\'', '"']));
    let name = program
        .map(|word| word.rsplit('/').next().unwrap_or_default())
        .next()
        .unwrap_or_default();
    let plain = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'));
    if plain {
        short(name, 32)
    } else {
        String::new()
    }
}

/// What a tool call does, for the island: a file's name, a program, a site; never contents or arguments.
pub fn label(tool: &str, input: &Value) -> String {
    let said = |verb: &str, what: String, alone: &str| {
        if what.is_empty() {
            alone.to_owned()
        } else {
            format!("{verb} {what}")
        }
    };
    match tool {
        "Edit" | "MultiEdit" | "NotebookEdit" => {
            let path = if input["file_path"].is_string() {
                &input["file_path"]
            } else {
                &input["notebook_path"]
            };
            said("Editing", file_name(path), "Editing a file")
        }
        "apply_patch" => "Editing files".into(),
        "Write" => said("Writing", file_name(&input["file_path"]), "Writing a file"),
        "Read" => said("Reading", file_name(&input["file_path"]), "Reading a file"),
        "Bash" | "PowerShell" | "Monitor" => {
            said("Running", program(&input["command"]), "Running a command")
        }
        "Grep" | "Glob" => "Searching the files".into(),
        "WebFetch" => said("Reading", site(&input["url"]), "Reading a page"),
        "WebSearch" => "Searching the web".into(),
        "Agent" | "Task" | "spawn_agent" => "Starting a subagent".into(),
        "AskUserQuestion" | CODEX_ASKS | "request_user_input_async" => "Asking you".into(),
        "ExitPlanMode" => "Planning".into(),
        _ => match tool
            .strip_prefix("mcp__")
            .and_then(|rest| rest.split_once("__"))
        {
            Some((server, _)) => format!("Using {}", short(server, 40)),
            None => format!("Using {}", short(tool, 40)),
        },
    }
}

/// Tells a call from others in its session, without its contents: a permission's payload has no call id. A plan comes
/// back empty, and Codex asks one thing at a time: those go by their tool alone. Claude Code may ask several at once,
/// and each comes back with its answers: they go by what they ask. Never for security: a match only gives an ask back.
pub fn call(tool: &str, input: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    tool.hash(&mut hasher);
    if tool == form::ASKS {
        // All that the word of its answer says of it, too.
        input["mcp_server_name"].as_str().hash(&mut hasher);
        return hasher.finish() | 1;
    }
    if tool == "AskUserQuestion" {
        for question in input["questions"].as_array().into_iter().flatten() {
            question["question"].as_str().hash(&mut hasher);
            question["header"].as_str().hash(&mut hasher);
            for choice in question["options"].as_array().into_iter().flatten() {
                choice["label"].as_str().hash(&mut hasher);
            }
        }
    } else if !matches!(tool, "ExitPlanMode" | CODEX_ASKS) {
        // Codex says why only as it asks, not when the call is done.
        let mut input = input.clone();
        if let Some(fields) = input.as_object_mut() {
            fields.shift_remove("description");
        }
        input.to_string().hash(&mut hasher);
    }
    // The last bit says whether it is a question.
    let question = matches!(tool, "AskUserQuestion" | CODEX_ASKS);
    hasher.finish() & !1 | u64::from(question)
}

/// Whether `call` asks the user a question, rather than for a permission or a plan's approval.
pub(super) fn is_question(asked: u64) -> bool {
    asked & 1 == 1
}

/// The call of what an agent asks in its terminal alone (see `Signal::Tool`).
pub(super) fn terminal_call() -> u64 {
    call(CODEX_ASKS, &Value::Null)
}

/// What Codex asks with `input`, to show.
fn asks(tool: &str, input: &Value) -> Vec<Shown> {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let text = |value: &Value, max| short(value.as_str().unwrap_or_default(), max);
    if tool != CODEX_ASKS {
        return Vec::new();
    }
    list(&input["questions"])
        .iter()
        .take(MAX_QUESTIONS)
        .map(|question| Shown {
            text: text(&question["question"], MAX_QUESTION),
            choices: list(&question["options"])
                .iter()
                .take(MAX_CHOICES)
                .map(|choice| text(&choice["label"], MAX_CHOICE))
                .collect(),
        })
        .filter(|question| !question.text.is_empty())
        .collect()
}

/// The first question Codex asks in its terminal with `payload`, if it does.
pub(super) fn asked_by_codex(payload: &Value) -> Option<String> {
    let asks = asks(payload["tool_name"].as_str()?, &payload["tool_input"]);
    asks.into_iter().next().map(|question| question.text)
}

/// Reads one hook's payload, the same shape in Claude Code and Codex; `None` for one that says nothing new.
pub fn read(payload: &Value) -> Option<Signal> {
    let id = |field: &str| short(payload[field].as_str().unwrap_or_default(), MAX_ID);
    let tool = payload["tool_name"].as_str().unwrap_or_default();
    Some(match payload["hook_event_name"].as_str()? {
        "SessionStart" => Signal::Started,
        "UserPromptSubmit" => Signal::Prompted,
        "PreToolUse" if tool == "update_plan" => progress(&payload["tool_input"]["plan"])?,
        "PreToolUse" => Signal::Tool {
            id: id("tool_use_id"),
            label: label(tool, &payload["tool_input"]),
            asks: asks(tool, &payload["tool_input"]),
        },
        "PermissionRequest" => Signal::Asked {
            call: call(tool, &payload["tool_input"]),
        },
        form::ASKS => Signal::Asked {
            call: call(form::ASKS, payload),
        },
        "ElicitationResult" => Signal::Answered {
            call: call(form::ASKS, payload),
        },
        // Auto mode stopped the call: nothing else tells of its end.
        "PermissionDenied" => Signal::ToolDone {
            id: id("tool_use_id"),
            failed: true,
            call: call(tool, &payload["tool_input"]),
        },
        // OpenCode's alone (see isled's opencode.js).
        "PermissionReplied" => Signal::Answered {
            call: call(tool, &payload["tool_input"]),
        },
        "PostToolUse" => Signal::ToolDone {
            id: id("tool_use_id"),
            failed: false,
            call: call(tool, &payload["tool_input"]),
        },
        "PostToolUseFailure" => Signal::ToolDone {
            id: id("tool_use_id"),
            failed: true,
            call: call(tool, &payload["tool_input"]),
        },
        "SubagentStart" => Signal::Helper {
            id: id("agent_id"),
            name: short(payload["agent_type"].as_str().unwrap_or_default(), MAX_NAME),
        },
        "SubagentStop" => Signal::HelperDone { id: id("agent_id") },
        "TaskCreated" => Signal::Task { id: id("task_id") },
        "TaskCompleted" => Signal::TaskDone { id: id("task_id") },
        "PreCompact" => Signal::Compacting,
        "PostCompact" => Signal::Compacted,
        "Stop" => Signal::Stopped {
            background: payload["background_tasks"]
                .as_array()
                .is_some_and(|tasks| tasks.iter().any(is_work)),
            said: cut(
                &payload::prose(
                    payload["last_assistant_message"]
                        .as_str()
                        .unwrap_or_default(),
                ),
                MAX_SAID,
            ),
        },
        "StopFailure" => Signal::Failed {
            why: short(payload["error"].as_str().unwrap_or_default(), MAX_NAME),
        },
        "Interrupt" => Signal::Interrupted,
        "SessionEnd" => Signal::Ended,
        _ => return None,
    })
}

/// Whether a task left running is work of the agent's own: a command it left on (a server, a log it watches) may never
/// end, and the agent is done with its turn.
fn is_work(task: &Value) -> bool {
    !matches!(task["type"].as_str(), Some("shell" | "monitor"))
}

fn progress(plan: &Value) -> Option<Signal> {
    let steps = plan.as_array().filter(|steps| !steps.is_empty())?;
    let done = steps
        .iter()
        .filter(|step| step["status"] == "completed")
        .count();
    Some(Signal::Progress {
        done: done.min(999) as u16,
        total: steps.len().min(999) as u16,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_label_never_tells_a_secret() {
        for (tool, input, want) in [
            (
                "Bash",
                json!({"command": "API_KEY=s3cret curl -H 'Authorization: s3cret' https://a.b"}),
                "Running curl",
            ),
            (
                "Bash",
                json!({"command": "/usr/bin/cargo test -p isle-core"}),
                "Running cargo",
            ),
            (
                "Bash",
                json!({"command": "$(cat s3cret)"}),
                "Running a command",
            ),
            (
                "Bash",
                json!({"command": "echo${s3cret}"}),
                "Running a command",
            ),
            ("Bash", json!({}), "Running a command"),
            (
                "WebFetch",
                json!({"url": "https://me:s3cret@docs.rs/zbus?token=s3cret"}),
                "Reading docs.rs",
            ),
            (
                "Edit",
                json!({"file_path": "/home/s3cret/api/store.rs", "new_string": "s3cret"}),
                "Editing store.rs",
            ),
            (
                "mcp__github__create_issue",
                json!({"body": "s3cret"}),
                "Using github",
            ),
        ] {
            assert_eq!(label(tool, &input), want);
        }
    }

    #[test]
    fn a_finished_call_is_told_from_the_others() {
        let bash = |command: &str| call("Bash", &json!({"command": command}));
        assert_eq!(bash("ls"), bash("ls"));
        assert_ne!(bash("ls"), bash("rm"));
        assert_eq!(
            call("ExitPlanMode", &json!({"plan": "# A"})),
            call("ExitPlanMode", &json!({}))
        );
        let asks = |text: &str| json!({"questions": [{"question": text, "options": []}]});
        let mut answered = asks("Which?");
        answered["answers"] = json!({"Which?": "b"});
        let which = call("AskUserQuestion", &asks("Which?"));
        assert_eq!(which, call("AskUserQuestion", &answered));
        // Several asked at once are not one.
        assert_ne!(which, call("AskUserQuestion", &asks("When?")));
        let mut other = asks("Which?");
        other["questions"][0]["options"] = json!([{"label": "a"}]);
        assert_ne!(which, call("AskUserQuestion", &other));
        assert!(is_question(which) && !is_question(bash("ls")));
        assert_ne!(
            call("AskUserQuestion", &json!({})),
            call("ExitPlanMode", &json!({}))
        );
    }

    #[test]
    fn what_comes_over_the_bus_is_cut_and_shows_as_it_is() {
        let sent = Signal::Tool {
            id: "i".repeat(500),
            label: format!("Safe\u{202e}\n{}", "x".repeat(500)),
            asks: vec![
                Shown {
                    text: "\u{202e}q".repeat(500),
                    choices: vec!["c".repeat(500); 50],
                };
                50
            ],
        };
        let Signal::Tool { id, label, asks } = sent.checked() else {
            panic!("it stays what it was")
        };
        assert_eq!((id.len(), label.len()), (MAX_ID, MAX_LABEL));
        assert!(label.starts_with("Safexx"));
        assert_eq!((asks.len(), asks[0].choices.len()), (4, 4));
        assert_eq!(asks[0].text, "q".repeat(MAX_QUESTION));
        assert_eq!(asks[0].choices[0].len(), MAX_CHOICE);
        let why = "y".repeat(500);
        assert_eq!(
            Signal::Failed { why }.checked(),
            Signal::Failed {
                why: "y".repeat(MAX_NAME)
            }
        );
    }

    #[test]
    fn what_codex_asks_in_its_terminal_is_told() {
        let input = json!({"questions": [
            {"id": "a", "question": "When?", "options": [{"label": "Now", "description": "x"}, {"label": "Later"}]},
            {"id": "b"},
        ]});
        let payload = |event: &str| json!({"hook_event_name": event, "tool_name": "request_user_input", "tool_input": input});
        let Some(Signal::Tool { asks, .. }) = read(&payload("PreToolUse")) else {
            panic!("a step")
        };
        let choices = vec!["Now".into(), "Later".into()];
        let text = "When?".into();
        assert_eq!(asks, [Shown { text, choices }]);
        let Some(Signal::ToolDone { call: done, .. }) = read(&payload("PostToolUse")) else {
            panic!("its end")
        };
        assert_eq!(done, terminal_call());
        assert!(is_question(done) && !is_question(call("ExitPlanMode", &json!({}))));
        // Claude Code's go to the island to be answered (see ask.rs).
        let claude = json!({"hook_event_name": "PreToolUse", "tool_name": "AskUserQuestion", "tool_input": input});
        assert!(matches!(read(&claude), Some(Signal::Tool { asks, .. }) if asks.is_empty()));
    }

    #[test]
    fn the_last_words_are_told_short_and_plain() {
        let said = |text: &str| {
            let stop = json!({"hook_event_name": "Stop", "last_assistant_message": text});
            match read(&stop) {
                Some(Signal::Stopped { said, .. }) => said,
                other => panic!("{other:?}"),
            }
        };
        let text = "## Summary\n\nFixed `store.rs`.\n```rs\nlet key = 1;\n```\n- One\n- Two\n\n| a | b |\n|---|---|\n---\nDone.";
        assert_eq!(said(text), "Fixed `store.rs`. • One • Two Done.");
        assert_eq!(said(r#"{"say": "All good.\nMore."}"#), "All good. More.");
        // Nothing but a heading or code: that, rather than nothing.
        assert_eq!(said("# Ready"), "# Ready");
        assert_eq!(said(""), "");
        assert_eq!(said("a\u{202e}b\u{200b}c"), "abc");
        let long = said(&"é ".repeat(5000));
        assert_eq!(long.chars().count(), MAX_SAID);
        assert!(long.ends_with('…'));
        // Another program's, sent to isled itself.
        let sent = Signal::Stopped {
            background: false,
            said: "x\n".repeat(9000),
        }
        .checked();
        assert!(
            matches!(sent, Signal::Stopped { said, .. } if said.chars().count() <= MAX_SAID && !said.contains('\n'))
        );
        // One from before it tells no words.
        let old: Signal =
            serde_json::from_value(json!({"kind": "stopped", "background": false})).unwrap();
        assert_eq!(
            old,
            Signal::Stopped {
                background: false,
                said: String::new()
            }
        );
    }

    #[test]
    fn reads_each_event() {
        let read = |value: Value| super::read(&value);
        assert_eq!(
            read(json!({"hook_event_name": "Stop"})),
            Some(Signal::Stopped {
                background: false,
                said: String::new()
            })
        );
        assert_eq!(
            read(
                json!({"hook_event_name": "Stop", "background_tasks": [{"id": "1", "type": "subagent"}]})
            ),
            Some(Signal::Stopped {
                background: true,
                said: String::new()
            })
        );
        // A server left running is no work of the agent's.
        let left = json!([{"id": "1", "type": "shell"}, {"id": "2", "type": "monitor"}]);
        assert_eq!(
            read(json!({"hook_event_name": "Stop", "background_tasks": left})),
            Some(Signal::Stopped {
                background: false,
                said: String::new()
            })
        );
        // Codex says why as it asks alone.
        let bash = |more: Value| call("Bash", &more);
        assert_eq!(
            bash(json!({"command": "ls", "description": "Test it?"})),
            bash(json!({"command": "ls"}))
        );
        assert_eq!(
            read(
                json!({"hook_event_name": "PreToolUse", "tool_name": "update_plan",
            "tool_input": {"plan": [{"status": "completed"}, {"status": "pending"}]}})
            ),
            Some(Signal::Progress { done: 1, total: 2 })
        );
        assert_eq!(read(json!({"hook_event_name": "Later"})), None);
        assert_eq!(read(json!([])), None);
    }
}
