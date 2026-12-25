// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! A session's title, as its agent keeps it: the one the user gave it or the agent made up. Read in the hook's own
//! process, from the few lines that hold titles; nothing else in those files is looked at.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::Value;

/// How much of a file's end is searched: Claude Code writes its title again as the session goes on.
const TAIL: u64 = 256 * 1024;

/// The end of the file at `path`; empty with no such file.
pub fn tail(path: &Path) -> String {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = std::fs::File::open(path)?;
        let start = file.metadata()?.len().saturating_sub(TAIL);
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::new();
        file.take(TAIL).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    String::from_utf8_lossy(&read().unwrap_or_default()).into_owned()
}

/// The latest `field` of the lines of `text` that `mark` is in and `is` takes.
fn latest(text: &str, mark: &str, field: &str, is: impl Fn(&Value) -> bool) -> Option<String> {
    text.lines()
        .rev()
        .filter(|line| line.contains(mark))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|line| is(line))
        .and_then(|line| line[field].as_str().map(str::to_owned))
}

/// In the end of a Claude Code transcript: the user's own title, else Claude's.
pub fn claude(transcript: &str) -> Option<String> {
    let of = |kind: &str, field: &str| latest(transcript, kind, field, |line| line["type"] == kind);
    of("custom-title", "customTitle").or_else(|| of("ai-title", "aiTitle"))
}

/// In the end of Codex's `session_index.jsonl`, for `session`.
pub fn codex(index: &str, session: &str) -> Option<String> {
    latest(index, session, "thread_name", |line| line["id"] == session)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_own_title_goes_before_claudes() {
        let ai = r#"{"type":"ai-title","aiTitle":"Fix login","sessionId":"a"}"#;
        let own = r#"{"type":"custom-title","customTitle":"Mine","sessionId":"a"}"#;
        let newer = r#"{"type":"ai-title","aiTitle":"Fix the login","sessionId":"a"}"#;
        assert_eq!(claude(&[ai, newer].join("\n")).unwrap(), "Fix the login");
        assert_eq!(claude(&[own, newer].join("\n")).unwrap(), "Mine");
        // What was said may hold such a line; one cut at the start of the tail is none.
        let said = r#"{"type":"user","message":"{\"type\":\"ai-title\"}","aiTitle":"No"}"#;
        assert_eq!(claude(&["le\":\"ai-title\"}", said].join("\n")), None);
        assert_eq!(claude(""), None);
    }

    #[test]
    fn codex_keeps_them_all_in_one_file() {
        let index = "{\"id\":\"a\",\"thread_name\":\"Old\"}\n{\"id\":\"a\",\"thread_name\":\"New\"}\n{\"id\":\"b\",\"thread_name\":\"a\"}";
        assert_eq!(codex(index, "a").unwrap(), "New");
        assert_eq!(codex(index, "c"), None);
    }

    #[test]
    fn a_missing_file_has_none() {
        assert_eq!(tail(Path::new("/nonexistent/isle")), "");
    }
}
