// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use serde::Deserialize;
use serde_json::Value;

/// What the model must answer with; the extension runs the actions.
pub const SCHEMA: &str = r#"{"type":"object","required":["say","actions"],"properties":{
"say":{"type":"string"},"listen":{"type":"boolean"},"done":{"type":"boolean"},
"actions":{"type":"array","items":{"type":"object","required":["type"],"properties":{
"type":{"type":"string","enum":["open_url","open_app","media","focus","add_task","add_event",
"volume","wifi","bluetooth","dnd","remind","settings","terminal","run","check","close_app","open_folder","brightness","dark_mode","night_light","power_mode","done_task","remove_task","cancel_reminder","remove_event","play_music","window","find_files","list_folder","recent_files","read_text","find_apps","top_processes","chrome_profiles","open_file","reveal_file","chrome_profile","notifications","screenshot","lock","write","arrange"]},
"url":{"type":"string"},"app":{"type":"string"},"command":{"type":"string"},
"text":{"type":"string"},"date":{"type":"string"},"level":{"type":"number"},
"minutes":{"type":"number"},"on":{"type":"boolean"},"panel":{"type":"string"},"path":{"type":"string"},"id":{"type":"number"},"query":{"type":"string"},"uri":{"type":"string"},
"terms":{"type":"array","items":{"type":"string"}},"in":{"type":"string"},"kind":{"type":"string"},
"profile":{"type":"string"},"title":{"type":"string"},"layout":{"type":"string"},
"apps":{"type":"array","items":{"type":"string"}},
"why":{"type":"string"},"detail":{"type":"string"},"root":{"type":"boolean"},"mode":{"type":"string"}}}}}}"#;

/// An answer does at most this many things (to-dos added, windows moved, files looked for): the rest are left, and
/// its words say so (`at_most`). An answer led astray (by a web page it read, say) could ask for thousands.
pub const MAX_ACTIONS: usize = 20;

/// One parsed answer, plus what isled noted while getting it.
#[derive(Debug, Clone, Deserialize)]
pub struct Answer {
    #[serde(deserialize_with = "said")]
    pub say: String,
    #[serde(default)]
    pub actions: Vec<Value>,
    /// The answer asks the user something, so Isle listens again at once.
    #[serde(default)]
    pub listen: bool,
    /// False while the AI wants its actions run and their results back before it goes on.
    #[serde(default = "yes")]
    pub done: bool,
    /// The tools isled ran for this answer, in order (see agent.rs).
    #[serde(skip)]
    pub tools: Vec<String>,
    /// The checks among them, by their command ("powerprofilesctl get").
    #[serde(skip)]
    pub checks: Vec<String>,
    /// Its actions already ran and worked, but those left for once the island closes (see agent.rs).
    #[serde(skip)]
    pub checked: bool,
    /// The commands it asked to run on the way, and how each went (done, failed, denied, stopped), for the
    /// conversation.
    #[serde(skip)]
    pub ran: Vec<(String, String)>,
}

impl Answer {
    /// Keeps at most MAX_ACTIONS of its actions, the first; with more asked, its words say how many were done.
    pub fn at_most(&mut self) {
        let asked = self.actions.len();
        if asked <= MAX_ACTIONS {
            return;
        }
        self.actions.truncate(MAX_ACTIONS);
        self.say = format!(
            "{} (Only the first {MAX_ACTIONS} of the {asked} things asked at once were done.)",
            self.say.trim()
        )
        .trim_start()
        .to_owned();
    }

    /// Just words: what an AI said without the JSON asked for, or an error.
    pub fn plain(say: impl Into<String>) -> Self {
        Self {
            say: say.into(),
            actions: Vec::new(),
            listen: false,
            done: true,
            tools: Vec::new(),
            checks: Vec::new(),
            checked: false,
            ran: Vec::new(),
        }
    }
}

/// Serde default for `done`: an answer that leaves it out is finished.
fn yes() -> bool {
    true
}

/// `say` as an answer holds it, its line breaks line breaks (`newlines`).
fn said<'de, D: serde::Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    String::deserialize(from).map(newlines)
}

/// `say` with the line breaks an AI escaped twice made line breaks again. An AI now and then writes `\\n` in its JSON,
/// so what it says holds a backslash and an n where a line should end, and the island would show them.
pub fn newlines(say: String) -> String {
    const PLAIN: [&str; 4] = ["\\n\\n", "\\n- ", "\\n* ", "\\n1. "];
    if say.contains('\n') || !PLAIN.iter().any(|mark| say.contains(mark)) {
        return say;
    }
    let mut out = String::with_capacity(say.len());
    let mut before = None;
    let mut chars = say.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && before != Some('\\') && chars.peek() == Some(&'n') {
            let mut ahead = chars.clone();
            ahead.next();
            if !ahead.peek().is_some_and(char::is_ascii_lowercase) {
                chars.next();
                out.push('\n');
                before = Some('\n');
                continue;
            }
        }
        out.push(c);
        before = Some(c);
    }
    out
}

/// The answer in `text`: its JSON, also inside a ```json fence, else the text as said, without actions.
pub fn from_text(text: &str) -> Answer {
    let text = text.trim();
    let inner = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .and_then(|rest| rest.trim_end().strip_suffix("```"))
        .map_or(text, str::trim);
    let mut answer: Answer = serde_json::from_str(inner).unwrap_or_else(|_| Answer::plain(text));
    answer.actions.iter_mut().for_each(window_focus);
    answer
}

/// A `focus` naming an app or window means switching to it, not the focus timer (Codex mixes the two up).
pub fn window_focus(action: &mut Value) {
    let named = ["app", "title"]
        .iter()
        .any(|key| action[*key].as_str().is_some_and(|name| !name.is_empty()));
    if action["type"] == "focus" && named {
        action["type"] = "window".into();
        action["command"] = "focus".into();
    }
}

/// An event, task or reminder whose line came split (`title`, and its time in `detail` or `time`) gets it
/// whole in `text`, as Isle reads it: some AIs split it, and nothing would be added.
pub fn line_in_text(action: &mut Value) {
    let kind = action["type"].as_str().unwrap_or_default();
    let has_text = action["text"]
        .as_str()
        .is_some_and(|text| !text.trim().is_empty());
    if has_text || !matches!(kind, "add_event" | "add_task" | "remind") {
        return;
    }
    let part = |key: &str| {
        action[key]
            .as_str()
            .map(str::trim)
            .filter(|part| !part.is_empty())
    };
    let Some(title) = part("title") else { return };
    let when = (kind == "add_event")
        .then(|| part("time").or_else(|| part("detail")))
        .flatten();
    let line = when.map_or_else(|| title.to_owned(), |when| format!("{title} {when}"));
    action["text"] = line.into();
}

/// How many characters of an answer the island shows in its pill (`MAX_REPLY`: `clip` in the GNOME extension's
/// voice.js, Windows' voice.rs): a draft longer than that shows no more of itself.
pub const SHOWN: usize = 360;
/// How much of an answer still being written its draft is read from: `{"say":"` and more than SHOWN characters
/// however they are escaped (`\uXXXX`).
const DRAFT_BYTES: usize = 8 * 1024;

/// The draft of an answer still being written, as the island shows it.
#[derive(Default)]
pub struct Draft {
    shown: String,
    whole: bool,
}

impl Draft {
    /// What `say` holds now that the answer is `written` (`partial_say`), when that shows something new.
    pub fn after(&mut self, written: &str) -> Option<&str> {
        if self.whole {
            return None;
        }
        let mut end = written.len().min(DRAFT_BYTES);
        while !written.is_char_boundary(end) {
            end -= 1;
        }
        let say = partial_say(&written[..end])?;
        if say == self.shown {
            return None;
        }
        self.whole = say.trim().chars().nth(SHOWN).is_some();
        self.shown = say;
        Some(&self.shown)
    }
}

/// What `say` holds so far in an answer still being written (`{"say": "Hel`), for the island to show as it
/// comes; `None` until its value has begun.
pub fn partial_say(json: &str) -> Option<String> {
    let at = json.find("\"say\"")?;
    let rest = json[at + 5..].trim_start().strip_prefix(':')?.trim_start();
    let mut chars = rest.strip_prefix('"')?.chars();
    let mut say = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('n') => say.push('\n'),
                Some('t') => say.push('\t'),
                // Half a \u escape so far, or half a surrogate pair: shown once it is whole.
                Some('u') => match escaped(&mut chars) {
                    Some(c) => say.push(c),
                    None => break,
                },
                Some(other) => say.push(other),
                None => break,
            },
            c => say.push(c),
        }
    }
    Some(newlines(say))
}

/// The character of a `\u` escape, its `\u` read already: two of them for one beyond U+FFFF (an emoji).
fn escaped(chars: &mut std::str::Chars) -> Option<char> {
    let unit = |chars: &mut std::str::Chars| {
        let code = chars.as_str().get(..4)?;
        *chars = chars.as_str()[4..].chars();
        u16::from_str_radix(code, 16).ok()
    };
    let first = unit(chars)?;
    if !(0xD800..0xDC00).contains(&first) {
        return char::from_u32(first.into());
    }
    *chars = chars.as_str().strip_prefix("\\u")?.chars();
    let second = unit(chars)?;
    char::decode_utf16([first, second]).next()?.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_shows_what_the_island_shows_and_then_stops_reading() {
        let say = "word ".repeat(200);
        let text = format!(r#"{{"say":"{say}","actions":[]}}"#);
        let mut draft = Draft::default();
        let mut shown = Vec::new();
        for end in 1..=text.len() {
            if let Some(now) = draft.after(&text[..end]) {
                shown.push(now.to_owned());
            }
        }
        // Each one new, a letter at a time, until it is longer than the island shows; then none.
        let last = shown.last().unwrap();
        assert_eq!(last.trim().chars().count(), SHOWN + 1);
        assert!(say.starts_with(last.as_str()));
        assert_eq!(shown.len(), SHOWN + 1);
        assert_eq!(draft.after(&text), None);
    }

    #[test]
    fn reads_say_as_it_is_written() {
        assert_eq!(partial_say(r#"{"actions":[],"#), None);
        assert_eq!(partial_say(r#"{"say": "Hel"#).as_deref(), Some("Hel"));
        assert_eq!(
            partial_say(r#"{"say":"a \"b\"\nc","listen":false}"#).as_deref(),
            Some("a \"b\"\nc")
        );
        assert_eq!(
            partial_say(r#"{"say":"caf\u00e9 \u00"#).as_deref(),
            Some("café ")
        );
        assert_eq!(partial_say(r#"{"say":"end\"#).as_deref(), Some("end"));
        // An emoji escaped as a surrogate pair, whole and half written.
        assert_eq!(
            partial_say(r#"{"say":"hi \ud83d\ude00 you"#).as_deref(),
            Some("hi \u{1F600} you")
        );
        for half in [r"\ud83d", r"\ud83d\", r"\ud83d\ude"] {
            let json = format!(r#"{{"say":"hi {half}"#);
            assert_eq!(partial_say(&json).as_deref(), Some("hi "), "{half}");
        }
    }

    #[test]
    fn line_breaks_escaped_twice_are_line_breaks_again() {
        // As an AI wrote it: "\\n" in its JSON, a backslash and an n in what it says.
        let twice =
            r#"{"say": "It works like this.\\n\\nThe steps:\\n- Pick a task.\\n- Set a timer."}"#;
        assert_eq!(
            from_text(twice).say,
            "It works like this.\n\nThe steps:\n- Pick a task.\n- Set a timer."
        );
        let numbered = r#"{"say": "Do this:\\n1. Open it.\\n2. Close it."}"#;
        assert_eq!(
            from_text(numbered).say,
            "Do this:\n1. Open it.\n2. Close it."
        );
        // Its own line breaks are left alone, with whatever else it says.
        let once = r#"{"say": "One.\n\nTwo, in C:\\new\\notes."}"#;
        assert_eq!(from_text(once).say, "One.\n\nTwo, in C:\\new\\notes.");
        // A path alone is no line break, nor is one beside line breaks escaped twice.
        let path = r#"{"say": "It is in C:\\Users\\tester\\notes\\new.txt"}"#;
        assert_eq!(
            from_text(path).say,
            "It is in C:\\Users\\tester\\notes\\new.txt"
        );
        let both = r#"{"say": "Found it.\\n\\nIt is in C:\\Users\\tester\\notes."}"#;
        assert_eq!(
            from_text(both).say,
            "Found it.\n\nIt is in C:\\Users\\tester\\notes."
        );
        // As it is written, too.
        assert_eq!(
            partial_say(r#"{"say": "One.\\n\\nTwo"#).as_deref(),
            Some("One.\n\nTwo")
        );
        // And in an answer taken whole from its structure.
        let whole: Answer =
            serde_json::from_value(serde_json::json!({"say": "A.\\n\\nB."})).unwrap();
        assert_eq!(whole.say, "A.\n\nB.");
    }

    #[test]
    fn reads_an_answer_however_it_is_wrapped() {
        let json = r#"{"say": "Opened", "actions": [{"type": "open_app", "app": "Files"}]}"#;
        assert_eq!(from_text(json).actions.len(), 1);
        assert_eq!(from_text(&format!("```json\n{json}\n```")).actions.len(), 1);
        assert_eq!(from_text(&format!("```\n{json}\n```")).say, "Opened");
        let switch =
            from_text(r#"{"say": "Ok", "actions": [{"type": "focus", "app": "Google Chrome"}]}"#);
        assert_eq!(switch.actions[0]["type"], "window");
        assert_eq!(switch.actions[0]["command"], "focus");
        let timer =
            from_text(r#"{"say": "Ok", "actions": [{"type": "focus", "command": "start"}]}"#);
        assert_eq!(timer.actions[0]["type"], "focus");
        let mut split = serde_json::json!({"type": "add_event", "date": "2026-10-29", "title": "Meeting", "detail": "09:00"});
        line_in_text(&mut split);
        assert_eq!(split["text"], "Meeting 09:00");
        let mut whole =
            serde_json::json!({"type": "add_event", "text": "Lunch 12:00", "title": "Other"});
        line_in_text(&mut whole);
        assert_eq!(whole["text"], "Lunch 12:00");
        let mut task =
            serde_json::json!({"type": "add_task", "title": "Buy milk", "detail": "the oat one"});
        line_in_text(&mut task);
        assert_eq!(task["text"], "Buy milk");
        let plain = from_text("  Sure, it is 3 pm.  ");
        assert_eq!(plain.say, "Sure, it is 3 pm.");
        assert!(plain.actions.is_empty() && plain.done);
    }
}
