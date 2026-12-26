// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The permissions Claude Desktop asks by itself, for its browser or to use the computer: Claude Code never hears of
//! them, so no hook tells of them. The app's own log does, as each is asked and answered. Not a format it promises:
//! a line not just as expected says nothing.

use super::message::is_thread;

/// The longest name of a tool taken.
const MAX_NAME: usize = 60;

/// What a line of the log says of a permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Word {
    /// `host` is the session's id in the app, `wants` what it asks to do ("click in the browser").
    Asked {
        id: String,
        host: String,
        wants: String,
    },
    /// Answered, or taken back.
    Over { id: String },
}

/// When `line` was written, as the log has it ("2026-12-25 18:27:41", local time), and what it says of a permission.
pub fn read(line: &str) -> Option<(&str, Word)> {
    let (at, said) = line.trim_end().split_once(" [info] ")?;
    let id = |id: &str| is_thread(id).then(|| id.to_owned());
    if let Some(rest) = said.strip_prefix("Emitted tool permission request ") {
        let (asked, rest) = rest.split_once(" for ")?;
        let (tool, host) = rest.split_once(" in session ")?;
        host.strip_prefix("local_").filter(|id| is_thread(id))?;
        return Some((
            at,
            Word::Asked {
                id: id(asked)?,
                host: host.to_owned(),
                wants: wants(tool)?.to_owned(),
            },
        ));
    }
    let over = if let Some(rest) = said.strip_prefix("Received permission response for ") {
        rest.split_once(':')?.0
    } else {
        let rest = said.strip_prefix("Permission request ")?;
        rest.strip_suffix(" aborted")?.split_once(" for ")?.0
    };
    Some((at, Word::Over { id: id(over)? }))
}

/// What the app's own `tool` ("browser:left_click") asks to do, after "wants to"; `None` for one of Claude Code's (Bash,
/// `mcp__…`), whose hook tells of it.
fn wants(tool: &str) -> Option<&'static str> {
    let (of, does) = tool.split_once(':')?;
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if tool.len() > MAX_NAME || of.is_empty() || !of.chars().chain(does.chars()).all(plain) {
        return None;
    }
    Some(match (of, does) {
        ("browser", "left_click" | "right_click" | "double_click" | "triple_click") => {
            "click in the browser"
        }
        ("browser", "type" | "key" | "form_input") => "type in the browser",
        ("browser", "screenshot" | "zoom" | "find" | "read_page" | "get_page_text") => {
            "read a page in the browser"
        }
        ("browser", "javascript_tool") => "run code in a page",
        ("browser", "navigate" | "open_site" | "domain_transition") => "open a site",
        ("browser", _) => "use the browser",
        ("computer", _) => "use your computer",
        ("elicitation", _) => "ask you something",
        _ => "go on, with your OK",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "bf321820-06bf-496c-abe4-58ec940d2da2";
    const HOST: &str = "local_97f26afe-1d1f-413b-ba8f-17f17e40e829";

    fn asked(tool: &str) -> String {
        format!(
            "2026-12-25 18:27:41 [info] Emitted tool permission request {ID} for {tool} in session {HOST}\n"
        )
    }

    #[test]
    fn what_the_app_asks_is_read() {
        let line = asked("browser:left_click");
        let (at, word) = read(&line).unwrap();
        assert_eq!(at, "2026-12-25 18:27:41");
        let wants = "click in the browser".to_owned();
        let (id, host) = (ID.to_owned(), HOST.to_owned());
        assert_eq!(word, Word::Asked { id, host, wants });
        for (tool, says) in [
            ("browser:some_new_thing", "use the browser"),
            ("computer:request_access", "use your computer"),
            ("device:request_access", "go on, with your OK"),
        ] {
            let line = asked(tool);
            assert!(matches!(read(&line), Some((_, Word::Asked { wants, .. })) if wants == says));
        }
    }

    #[test]
    fn its_end_is_read_however_it_ends() {
        for said in [
            format!("Received permission response for {ID}: once (tool: browser:left_click)"),
            format!("Permission request {ID} for browser:left_click aborted"),
        ] {
            let line = format!("2026-12-25 18:31:03 [info] {said}");
            assert_eq!(read(&line).unwrap().1, Word::Over { id: ID.into() });
        }
    }

    #[test]
    fn what_hooks_tell_of_and_other_lines_say_nothing() {
        for tool in [
            "Bash",
            "AskUserQuestion",
            "mcp__a__b",
            "browser:<b>",
            ":x",
            "",
        ] {
            assert_eq!(read(&asked(tool)), None, "{tool}");
        }
        let line = asked("browser:find");
        for other in [
            line.replace(HOST, "local_x"),
            line.replace(ID, "../x"),
            line.replace("[info]", "[warn]"),
            line.replace("Emitted", "He said: Emitted"),
            String::new(),
            "2026-12-25 18:31:03 [info] Permission request".into(),
        ] {
            assert_eq!(read(&other), None, "{other}");
        }
    }
}
