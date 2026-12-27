// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the user writes to an agent from the island.

use serde_json::Value;

/// The longest message.
pub const MAX_MESSAGE: usize = 4_000;
/// Claude Code starts no turn for more messages than this in a row with nothing typed in its terminal between them.
pub const CLAUDE_IN_A_ROW: u8 = 8;

/// `text` as it is sent: without what a terminal would take for a command (an escape, a control character);
/// `None` for nothing, or too much of it.
pub fn checked(text: &str) -> Option<String> {
    let plain: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|&c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    let plain = plain.trim();
    (!plain.is_empty() && plain.chars().count() <= MAX_MESSAGE).then(|| plain.to_owned())
}

/// `text` for Claude Code, which hears it as a hook's words: it is told whose they are, and to say them, as no window of
/// its shows what a hook says.
pub fn to_claude(text: &str) -> String {
    format!(
        "The user sent this message from Isle, the island on their desktop. Take it as if they had typed it here. \
         This window does not show it to them: begin your reply with it, quoted (\"> …\"; its first line, if long), then go on.\n\n{text}"
    )
}

/// Whether a prompt Claude Code tells of is a hook's or a task's word that woke it, nothing the user typed there.
pub fn woke(payload: &Value) -> bool {
    let prompt = payload["prompt"].as_str().unwrap_or_default();
    prompt.starts_with("<task-notification>")
}

/// Whether `id` is one of Codex's sessions as it names them, a UUID: never an option, nor the name of another.
pub fn is_thread(id: &str) -> bool {
    let parts: Vec<&str> = id.split('-').collect();
    parts.iter().map(|part| part.len()).eq([8, 4, 4, 4, 12])
        && parts
            .iter()
            .all(|part| part.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_plain_text_and_bounded() {
        assert_eq!(
            checked("  hola\r\n\tniño 👋 \n").as_deref(),
            Some("hola\n\tniño 👋")
        );
        assert_eq!(checked("a\u{1b}[2Jb\0c\u{9b}d").as_deref(), Some("a[2Jbcd"));
        assert_eq!(checked(" \n\u{1b} "), None);
        assert!(checked(&"ñ".repeat(MAX_MESSAGE)).is_some());
        assert_eq!(checked(&"x".repeat(MAX_MESSAGE + 1)), None);
    }

    #[test]
    fn what_wakes_claude_is_not_typed() {
        let said = |prompt: &str| serde_json::json!({"prompt": prompt});
        assert!(woke(&said(
            "<task-notification>\n<summary>Stop hook feedback</summary>"
        )));
        assert!(!woke(&said("what is a <task-notification>?")));
        assert!(!woke(&serde_json::json!({})));
    }

    #[test]
    fn only_a_codex_session_id_is_one() {
        assert!(is_thread("01a2aded-0ccf-7182-9abb-eea2367b1e4e"));
        for id in [
            "",
            "--resume",
            "my session",
            "01a2aded-0ccf-7182-9abb-eea2367b1e4",
            "01a2aded-0ccf-7182-9abb-eea2367b1e4é",
            "01a2aded0ccf71829abbeea2367b1e4e",
        ] {
            assert!(!is_thread(id), "{id}");
        }
    }
}
