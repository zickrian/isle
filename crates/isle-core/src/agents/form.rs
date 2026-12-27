// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What a connector (an MCP server) asks the user through Claude Code, by its `Elicitation` hook: a form of a few plain
//! fields. Read as strictly as the rest of what is asked (see ask.rs): one with anything the island could not show or
//! check is left to Claude's own dialog, and so is a page to open.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value, json};

use super::ask::{Answer, Ask, Choice, Question, Reply};

/// How its hook's event is called, and so what is asked with it.
pub const ASKS: &str = "Elicitation";
const MAX_FIELDS: usize = 8;
/// What a field may say of itself: with anything else, a limit perhaps, an answer from here could be wrong.
const KNOWN: [&str; 4] = ["type", "title", "description", "default"];

/// The same of the form itself, and of the values of a list.
const KNOWN_OF_FORM: [&str; 7] = [
    "type",
    "title",
    "description",
    "properties",
    "required",
    "additionalProperties",
    "$schema",
];
const KNOWN_OF_ITEMS: [&str; 4] = ["type", "enum", "enumNames", "anyOf"];

/// Whether `about` says nothing but `known` of itself.
fn says_only(about: &Map<String, Value>, known: &[&str]) -> bool {
    about.keys().all(|word| known.contains(&word.as_str()))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Nothing to fill in: only whether to go on.
    Confirm,
    Words,
    Number,
    Integer,
    /// One of `values`, or several where the question takes many.
    Choice,
}

/// What a question of a form takes, and the field it fills.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    key: String,
    pub kind: Kind,
    /// It may go without an answer.
    pub optional: bool,
    /// Of a number, its value; of words, how many characters; of several choices, how many.
    least: Option<Number>,
    most: Option<Number>,
    values: Vec<Value>,
}

/// The form in the hook's payload `asked`.
pub fn read(asked: &Value) -> Option<Ask> {
    let schema = &asked["requested_schema"];
    // No mode is a form, as before there were others.
    if !matches!(asked["mode"].as_str(), None | Some("form"))
        || !says_only(schema.as_object()?, &KNOWN_OF_FORM)
    {
        return None;
    }
    let server = super::ask::line(&asked["mcp_server_name"], 100)?;
    let text =
        super::ask::lines(&asked["message"], 1_000).filter(|text| !text.trim().is_empty())?;
    let empty = Map::new();
    let properties = match &schema["properties"] {
        Value::Null => &empty,
        fields => fields.as_object()?,
    };
    if properties.len() > MAX_FIELDS {
        return None;
    }
    let required: Vec<&str> = match &schema["required"] {
        Value::Null => Vec::new(),
        list => list
            .as_array()?
            .iter()
            .map(Value::as_str)
            .collect::<Option<_>>()?,
    };
    // One it must have and does not tell of could not be filled in.
    if required.iter().any(|key| !properties.contains_key(*key)) {
        return None;
    }
    let read = properties
        .iter()
        .map(|(key, about)| field(key, about, !required.contains(&key.as_str())));
    let (mut questions, mut fields): (Vec<_>, Vec<_>) =
        read.collect::<Option<Vec<_>>>()?.into_iter().unzip();
    if fields.is_empty() {
        questions.push(Question {
            text: String::new(),
            header: String::new(),
            many: false,
            choices: vec![choice("Accept")],
        });
        fields.push(Field {
            key: String::new(),
            kind: Kind::Confirm,
            optional: false,
            least: None,
            most: None,
            values: Vec::new(),
        });
    }
    Some(Ask::Form {
        server,
        text,
        questions,
        fields,
    })
}

fn choice(label: &str) -> Choice {
    Choice {
        label: label.into(),
        description: String::new(),
        preview: None,
    }
}

fn field(key: &str, about: &Value, optional: bool) -> Option<(Question, Field)> {
    let said = about.as_object()?;
    let rules: &[&str] = match about["type"].as_str()? {
        "string" if said.contains_key("oneOf") => &["oneOf"],
        "string" if said.contains_key("enum") => &["enum", "enumNames"],
        "string" => &["minLength", "maxLength"],
        "number" | "integer" => &["minimum", "maximum"],
        "array" => &["items", "minItems", "maxItems"],
        _ => &[],
    };
    if !says_only(said, &[&KNOWN, rules].concat()) {
        return None;
    }
    let mut many = false;
    let mut labels = Vec::new();
    let mut values = Vec::new();
    let (kind, limits) = match about["type"].as_str()? {
        "string" if said.contains_key("enum") || said.contains_key("oneOf") => {
            (labels, values) = options(about, "oneOf")?;
            (Kind::Choice, ["", ""])
        }
        "string" => (Kind::Words, ["minLength", "maxLength"]),
        "number" => (Kind::Number, ["minimum", "maximum"]),
        "integer" => (Kind::Integer, ["minimum", "maximum"]),
        "boolean" => {
            (labels, values) = (
                vec!["Yes".into(), "No".into()],
                vec![json!(true), json!(false)],
            );
            (Kind::Choice, ["", ""])
        }
        "array" => {
            many = true;
            if !says_only(about["items"].as_object()?, &KNOWN_OF_ITEMS) {
                return None;
            }
            (labels, values) = options(&about["items"], "anyOf")?;
            (Kind::Choice, ["minItems", "maxItems"])
        }
        _ => return None,
    };
    let limit = |name: &str| match &about[name] {
        Value::Null => Some(None),
        Value::Number(limit) => Some(Some(limit.clone())),
        _ => None,
    };
    let mut choices = Vec::new();
    for label in &labels {
        choices.push(choice(
            &super::ask::line(&json!(label), 300).filter(|label| !label.trim().is_empty())?,
        ));
    }
    let title = Some(&about["title"]).filter(|title| !super::ask::absent(title));
    let question = Question {
        text: super::ask::line(title.unwrap_or(&json!(key)), 300)?,
        header: match &about["description"] {
            none if super::ask::absent(none) => String::new(),
            about => super::ask::line(about, 300)?,
        },
        many,
        choices,
    };
    let field = Field {
        key: key.into(),
        kind,
        optional,
        least: limit(limits[0])?,
        most: limit(limits[1])?,
        values,
    };
    Some((question, field))
}

/// The labels and the values of what is picked from: an `enum`, with its names if any, or a list of {const, title}.
fn options(about: &Value, titled: &str) -> Option<(Vec<String>, Vec<Value>)> {
    let texts = |list: &Value| -> Option<Vec<String>> {
        let list = list.as_array()?.iter();
        list.map(|text| text.as_str().map(str::to_owned)).collect()
    };
    let (labels, values) = if let Some(list) = about[titled].as_array() {
        let of = |field: &str| -> Option<Vec<String>> {
            let list = list.iter();
            list.map(|one| one[field].as_str().map(str::to_owned))
                .collect()
        };
        (of("title")?, of("const")?)
    } else {
        let values = texts(&about["enum"])?;
        let names = match &about["enumNames"] {
            Value::Null => values.clone(),
            names => texts(names)?,
        };
        (names, values)
    };
    let alike = |list: &[String]| (1..list.len()).any(|at| list[..at].contains(&list[at]));
    let fits = !labels.is_empty()
        && labels.len() <= super::ask::MAX_CHOICES
        && labels.len() == values.len()
        && !alike(&labels)
        && !alike(&values);
    fits.then(|| (labels, values.into_iter().map(Value::String).collect()))
}

impl Field {
    fn within(&self, value: f64) -> bool {
        let limit = |limit: &Option<Number>| limit.as_ref().and_then(Number::as_f64);
        limit(&self.least).is_none_or(|least| value >= least)
            && limit(&self.most).is_none_or(|most| value <= most)
    }

    /// What `answer` fills the field with: nothing (`Some(None)`) for one left out, `None` for one that does not fit.
    fn filled(&self, question: &Question, answer: &Answer) -> Option<Option<Value>> {
        if answer.picked.is_empty() && answer.own.is_none() {
            return self.optional.then_some(None);
        }
        if !question.takes(answer) {
            return None;
        }
        let own = answer.own.as_deref();
        let value = match self.kind {
            Kind::Confirm => return own.is_none().then_some(None),
            Kind::Words => own
                .filter(|own| self.within(own.chars().count() as f64))
                .map(|own| json!(own))?,
            Kind::Number | Kind::Integer => {
                let number: Number = serde_json::from_str(own?.trim()).ok()?;
                let whole = number.is_i64() || number.is_u64();
                if !(self.kind == Kind::Number || whole) || !self.within(number.as_f64()?) {
                    return None;
                }
                Value::Number(number)
            }
            Kind::Choice if own.is_some() => return None,
            Kind::Choice => {
                let mut picked = answer.picked.iter().map(|&at| self.values.get(at).cloned());
                if question.many {
                    if !self.within(answer.picked.len() as f64) {
                        return None;
                    }
                    Value::Array(picked.collect::<Option<_>>()?)
                } else {
                    picked.next()??
                }
            }
        };
        Some(Some(value))
    }
}

/// The form filled in with `answers`; `None` unless each fits.
pub fn content(questions: &[Question], fields: &[Field], answers: &[Answer]) -> Option<Value> {
    if questions.len() != fields.len() || fields.len() != answers.len() {
        return None;
    }
    let mut content = Map::new();
    for ((question, field), answer) in questions.iter().zip(fields).zip(answers) {
        if let Some(value) = field.filled(question, answer)? {
            content.insert(field.key.clone(), value);
        }
    }
    Some(Value::Object(content))
}

/// What the hook prints for `reply` to the form `ask`.
pub fn output(ask: &Ask, reply: &Reply) -> Option<String> {
    let Ask::Form {
        questions, fields, ..
    } = ask
    else {
        return None;
    };
    let answer = match reply {
        Reply::Answers { answers } => json!({"hookEventName": ASKS, "action": "accept",
            "content": content(questions, fields, answers)?}),
        Reply::Decline => json!({"hookEventName": ASKS, "action": "decline"}),
        _ => return None,
    };
    Some(json!({"hookSpecificOutput": answer}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(schema: Value) -> Value {
        json!({"hook_event_name": "Elicitation", "mcp_server_name": "tickets", "message": "Where to?",
            "mode": "form", "requested_schema": schema})
    }

    fn all() -> Value {
        asked(
            json!({"type": "object", "required": ["team", "days"], "properties": {
                "team": {"type": "string", "title": "Team", "enum": ["a", "b"], "enumNames": ["Alpha", "Beta"]},
                "days": {"type": "integer", "minimum": 1, "maximum": 30, "description": "How long"},
                "note": {"type": "string", "maxLength": 5},
                "urgent": {"type": "boolean"},
                "tags": {"type": "array", "maxItems": 2, "items": {"anyOf": [
                    {"const": "x", "title": "X"}, {"const": "y", "title": "Y"}, {"const": "z", "title": "Z"}]}},
            }}),
        )
    }

    fn picked(picked: &[usize]) -> Answer {
        Answer {
            picked: picked.to_vec(),
            own: None,
        }
    }

    fn own(text: &str) -> Answer {
        Answer {
            picked: Vec::new(),
            own: Some(text.into()),
        }
    }

    fn told(asked: &Value, answers: Vec<Answer>) -> Option<Value> {
        let reply = Reply::Answers { answers };
        let ask = Ask::read(asked).unwrap();
        let out = super::super::ask::output(asked, &reply);
        assert_eq!(ask.takes(&reply), out.is_some());
        let out: Value = serde_json::from_str(&out?).unwrap();
        assert_eq!(out["hookSpecificOutput"]["action"], "accept");
        Some(out["hookSpecificOutput"]["content"].clone())
    }

    #[test]
    fn a_form_is_filled_in_by_its_own_values() {
        let none = || picked(&[]);
        let whole = vec![
            picked(&[1]),
            own(" 7 "),
            own("hi"),
            picked(&[1]),
            picked(&[0, 2]),
        ];
        assert_eq!(
            told(&all(), whole).unwrap(),
            json!({"team": "b", "days": 7, "note": "hi", "urgent": false, "tags": ["x", "z"]})
        );
        let least = vec![picked(&[0]), own("30"), none(), none(), none()];
        assert_eq!(
            told(&all(), least).unwrap(),
            json!({"team": "a", "days": 30})
        );
    }

    #[test]
    fn an_answer_that_does_not_fit_is_none() {
        let none = || picked(&[]);
        for (team, days, note, tags) in [
            (none(), own("7"), none(), none()),
            (own("a"), own("7"), none(), none()),
            (picked(&[2]), own("7"), none(), none()),
            (picked(&[0]), own("0"), none(), none()),
            (picked(&[0]), own("31"), none(), none()),
            (picked(&[0]), own("7.5"), none(), none()),
            (picked(&[0]), own("seven"), none(), none()),
            (picked(&[0]), own("7"), own("longer"), none()),
            (picked(&[0]), own("7"), none(), picked(&[0, 1, 2])),
        ] {
            let answers = vec![team, days, note, none(), tags];
            assert_eq!(told(&all(), answers.clone()), None, "{answers:?}");
        }
        assert_eq!(told(&all(), vec![picked(&[0])]), None);
    }

    #[test]
    fn a_rule_the_island_does_not_check_leaves_the_form_to_claude() {
        let mut form = json!({"type": "object", "properties": {"note": {"type": "string"}}});
        assert!(Ask::read(&asked(form.clone())).is_some());
        form["$schema"] = json!("https://json-schema.org/draft/2020-12/schema");
        form["additionalProperties"] = json!(false);
        assert!(Ask::read(&asked(form.clone())).is_some());
        form["anyOf"] = json!([{"required": ["note"]}]);
        assert!(Ask::read(&asked(form)).is_none());
        let tags = |items: Value| {
            asked(
                json!({"type": "object", "properties": {"tags": {"type": "array", "items": items}}}),
            )
        };
        assert!(Ask::read(&tags(json!({"type": "string", "enum": ["a", "b"]}))).is_some());
        let ruled = json!({"type": "string", "enum": ["a", "b"], "pattern": "^a"});
        assert!(Ask::read(&tags(ruled)).is_none());
    }

    #[test]
    fn a_rule_of_another_kind_of_field_leaves_the_form_to_claude() {
        for field in [
            json!({"type": "integer", "enum": [1, 2]}),
            json!({"type": "boolean", "oneOf": [{"const": true, "title": "Yes"}]}),
            json!({"type": "string", "enum": ["a", "long"], "minLength": 3}),
            json!({"type": "string", "enum": ["a"], "oneOf": [{"const": "b", "title": "B"}]}),
            json!({"type": "string", "enumNames": ["A"]}),
            json!({"type": "number", "minLength": 2}),
        ] {
            let form = asked(json!({"type": "object", "properties": {"x": field.clone()}}));
            assert_eq!(read(&form), None, "{field}");
        }
    }

    #[test]
    fn it_can_be_declined_and_with_no_fields_only_accepted() {
        let decline = super::super::ask::output(&all(), &Reply::Decline).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&decline).unwrap(),
            json!({"hookSpecificOutput": {"hookEventName": "Elicitation", "action": "decline"}})
        );
        assert_eq!(super::super::ask::output(&all(), &Reply::Approve), None);
        let confirm = asked(json!({"type": "object", "properties": {}}));
        assert_eq!(told(&confirm, vec![picked(&[0])]).unwrap(), json!({}));
        assert_eq!(told(&confirm, vec![picked(&[])]), None);
    }

    #[test]
    fn what_the_island_could_not_show_or_check_is_left_to_claude() {
        let one = |about: Value| asked(json!({"type": "object", "properties": {"a": about}}));
        assert!(Ask::read(&one(json!({"type": "string"}))).is_some());
        for payload in [
            one(json!({"type": "string", "format": "email"})),
            one(json!({"type": "string", "pattern": "^a"})),
            one(json!({"type": "object"})),
            one(json!({"type": "string", "title": "a\u{202e}b"})),
            one(json!({"type": "string", "enum": ["a", "a"]})),
            one(json!({"type": "string", "enum": []})),
            one(json!({"type": "string", "enum": ["a"], "enumNames": ["A", "B"]})),
            one(json!({"type": "integer", "minimum": "1"})),
            asked(json!({"type": "object", "properties": {}, "required": ["b"]})),
            asked(json!(null)),
            json!({"hook_event_name": "Elicitation", "mcp_server_name": "s", "message": "Sign in",
                "mode": "url", "url": "https://example.com"}),
        ] {
            assert_eq!(Ask::read(&payload), None, "{payload}");
        }
    }
}
