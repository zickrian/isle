// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

pub mod account;
pub mod app_log;
pub mod ask;
pub mod change;
pub mod form;
pub mod hooks;
pub mod message;
pub mod model;
pub mod payload;
pub mod session;
pub mod shown;
pub mod signal;
pub mod title;

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Longest texts the island gets, in characters.
pub const MAX_MESSAGE: usize = 160;
pub const MAX_PROJECT: usize = 60;
pub const MAX_SESSION: usize = 100;
pub const MAX_CWD: usize = 1024;
/// How many of the hook's parent processes come along: enough for a terminal or editor and their shells.
pub const MAX_PIDS: usize = 32;
/// Events of one kind from one AI session closer together than this are dropped.
pub const MIN_GAP: Duration = Duration::from_millis(300);
/// A permission waits this long for an answer on the island; then the AI asks in its own terminal
/// (its hook may wait ten minutes: this ends first).
pub const ANSWER_WITHIN: Duration = Duration::from_secs(9 * 60 + 30);
/// Asks waiting at once, at most; more ask in their own terminals (a flood is never shown).
pub const MAX_WAITING: usize = 8;
/// While a permission waits, how often the island's side checks the hook asking is still there (the user may
/// have answered in the terminal, and the AI let its hook go).
pub const STILL_ASKING: Duration = Duration::from_secs(2);
pub const MAX_INPUT: usize = 300;
pub const MAX_TOOL: usize = 60;

/// "asks": a connector does, in the agent's own dialog. A plan's limit that stopped it is back: "resumed", it went on by
/// itself; "paused", it did not.
pub const KINDS: [&str; 6] = ["permission", "waiting", "done", "asks", "resumed", "paused"];
/// The AIs whose hooks Isle puts in; Grok has none of its own: it runs Claude's, and the hook says so.
pub const PROVIDERS: [&str; 4] = ["claude", "codex", "grok", "opencode"];

/// What an AI hook reports, and the island shows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Event {
    pub provider: String,
    pub kind: String,
    pub project: String,
    pub cwd: String,
    pub message: String,
    pub session: String,
    /// Which of the user's accounts (see account.rs); "" for the usual one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account: String,
    /// The hook's parent processes, nearest first: the agent's terminal or editor is among them, so the
    /// island can tell its window from others that merely name the project.
    pub pids: Vec<u32>,
}

impl Event {
    /// Checked, on one line each and cut to size: the project is the folder's name unless given.
    pub fn checked(mut self) -> Result<Self, String> {
        // Grok has no hooks of its own: it runs Claude's, and the hook says so (see payload.rs `ai_of`).
        if !PROVIDERS.contains(&self.provider.as_str()) {
            return Err(format!("unknown provider `{}`", cut(&self.provider, 40)));
        }
        if !KINDS.contains(&self.kind.as_str()) {
            return Err(format!("unknown kind `{}`", cut(&self.kind, 40)));
        }
        // A whole path on this system: "/home/a/isle" on Linux, "C:\Users\a\isle" on Windows.
        let cwd = self.cwd.trim();
        self.cwd = if Path::new(cwd).is_absolute()
            && cwd.chars().count() <= MAX_CWD
            && !cwd.contains(char::is_control)
        {
            cwd.to_owned()
        } else {
            String::new()
        };
        if self.project.trim().is_empty() {
            self.project = Path::new(&self.cwd)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        self.project = cut(&self.project, MAX_PROJECT);
        self.message = cut(&self.message, MAX_MESSAGE);
        self.session = cut(&self.session, MAX_SESSION);
        self.account = cut(&self.account, session::MAX_ACCOUNT);
        self.pids.retain(|&pid| pid > 1);
        self.pids.truncate(MAX_PIDS);
        Ok(self)
    }
}

fn no_call(call: &u64) -> bool {
    *call == 0
}

/// A permission an AI agent asks for, as its hook sends it and the island shows it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Request {
    pub id: String,
    pub provider: String,
    pub project: String,
    pub cwd: String,
    pub session: String,
    /// The tool (Bash, Edit…) and what it would run or touch, on one line.
    pub tool: String,
    pub input: String,
    /// Whether the AI offers to keep it for next time (Claude's "always").
    pub always: bool,
    /// What that would keep, as the agent words it (see shown.rs `rule`); "" when it does not offer to.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rule: String,
    /// Which of the user's accounts (see account.rs); "" for the usual one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub account: String,
    /// What an edit would change, when all of it can be shown (see change.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<change::Change>,
    /// The hook's parent processes (see `Event::pids`).
    pub pids: Vec<u32>,
    /// The subagent that asks, if one does, and which call of its session it is (see signal.rs `call`): isled's
    /// alone, never passed on.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub helper: String,
    #[serde(skip_serializing_if = "no_call")]
    pub call: u64,
}

impl Request {
    /// Checked like an `Event`, with the tool cut to size; the input stays exactly as the AI would run it.
    pub fn checked(mut self) -> Result<Self, String> {
        // A hook sends only what shows whole (see payload.rs `request`): anything else asks in the terminal.
        if !shows_whole(&self.input, usize::MAX) {
            return Err("the input has line breaks or hidden characters".into());
        }
        if !shows_whole(&self.rule, MAX_INPUT) || self.always == self.rule.is_empty() {
            return Err("a rule that does not show whole".into());
        }
        if !shows_whole(&self.tool, MAX_TOOL) {
            return Err("a tool whose name does not show whole".into());
        }
        let event = Event {
            provider: self.provider.clone(),
            kind: "permission".into(),
            project: self.project.clone(),
            cwd: self.cwd.clone(),
            message: String::new(),
            session: self.session.clone(),
            account: std::mem::take(&mut self.account),
            pids: std::mem::take(&mut self.pids),
        }
        .checked()?;
        self.project = event.project;
        self.cwd = event.cwd;
        self.session = event.session;
        self.pids = event.pids;
        self.helper = cut(&self.helper, MAX_SESSION);
        self.account = event.account;
        self.input = clip(&self.input, MAX_INPUT);
        if let Some(change) = self.change.take() {
            self.change = Some(
                change
                    .checked()
                    .ok_or("a change that does not show whole")?,
            );
        }
        Ok(self)
    }
}

/// Whether `text` shows as it is, whole, on one line of at most `max` characters: no line breaks,
/// control characters, or characters that hide or reorder text (bidi controls, zero-width ones).
pub fn shows_whole(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !hidden(text)
}

/// Whether something in `text` hides or reorders what is read. An emoji's own mark after it (U+FE0F) does not.
pub fn hidden(text: &str) -> bool {
    let mut last = ' ';
    text.chars().any(|c| {
        let hidden = hides(c) && !(c == '\u{FE0F}' && emoji(last));
        last = c;
        hidden
    })
}

/// Whether U+FE0F after `c` picks its look as an emoji: after any other character it is one nobody sees.
fn emoji(c: char) -> bool {
    matches!(c, '\u{203C}' | '\u{2049}' | '\u{2122}' | '\u{2139}' | '\u{2194}'..='\u{2199}' | '\u{21A9}'..='\u{21AA}'
        | '\u{231A}'..='\u{23FA}' | '\u{24C2}' | '\u{25AA}'..='\u{25FE}' | '\u{2600}'..='\u{27BF}' | '\u{2934}'..='\u{2935}'
        | '\u{2B05}'..='\u{2B55}' | '\u{3030}' | '\u{303D}' | '\u{3297}' | '\u{3299}' | '\u{1F000}'..='\u{1FAFF}')
}

/// Whether `c` hides or reorders what is read: a control, a zero-width or blank character or a tag, or one that sets
/// direction.
pub fn hides(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{115F}'..='\u{1160}' | '\u{17B4}'..='\u{17B5}' | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{2800}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}'
            | '\u{E0000}'..='\u{E0FFF}')
}

/// Why `name`'s alerts ("Claude Code", "Codex") couldn't be turned on or off, in a line for the island, from the
/// `error` logged.
pub fn refusal(name: &str, error: &str) -> String {
    let said = |words: &[&str]| words.iter().any(|word| error.contains(word));
    if said(&["has not set itself up yet"]) {
        format!("Open {name} once, and Isle connects to it.")
    } else if said(&["already sends its notifications"]) {
        format!("{name} already sends its alerts to another app.")
    } else if said(&[
        "not valid JSON",
        "not valid TOML",
        "not a JSON object",
        "not a list",
    ]) {
        format!("{name}’s settings file has a mistake. Isle connects once it is fixed.")
    } else {
        format!("Isle couldn’t change {name}’s settings. It tries again when they change.")
    }
}

/// `text` on one line, its spaces collapsed, at most `max` characters (an ellipsis ends a cut one).
pub fn cut(text: &str, max: usize) -> String {
    let words: Vec<String> = text
        .split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|&c| !hides(c) || c == '\u{FE0F}')
                .collect()
        })
        .filter(|word: &String| !word.is_empty())
        .collect();
    clip(&words.join(" "), max)
}

/// `text` as it is, at most `max` characters (an ellipsis ends a cut one).
pub fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut short: String = text.chars().take(max.saturating_sub(1)).collect();
    short.truncate(short.trim_end().len());
    short.push('…');
    short
}

/// Drops an event that follows the last of its kind from the same AI session too closely.
#[derive(Default)]
pub struct Limiter {
    last: HashMap<(String, String, String), Instant>,
}

impl Limiter {
    /// False for an event too soon after the last of its kind.
    pub fn allow(&mut self, event: &Event, now: Instant) -> bool {
        let key = (
            event.provider.clone(),
            event.kind.clone(),
            event.session.clone(),
        );
        if self
            .last
            .get(&key)
            .is_some_and(|at| now.duration_since(*at) < MIN_GAP)
        {
            return false;
        }
        // Only the recent are kept: each AI session adds its own, which over weeks would pile up.
        self.last.retain(|_, at| now.duration_since(*at) < MIN_GAP);
        self.last.insert(key, now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_asked_about_stays_as_it_runs() {
        let request = |input: &str| {
            Request {
                provider: "claude".into(),
                tool: "Bash".into(),
                input: input.into(),
                ..Request::default()
            }
            .checked()
        };
        assert_eq!(request("grep \"a  b\" f").unwrap().input, "grep \"a  b\" f");
        assert!(request("ls\nrm -rf ~").is_err());
        assert!(request("ls \u{202E}fdp.exe").is_err());
        let long = request(&"x ".repeat(MAX_INPUT)).unwrap().input;
        assert!(long.chars().count() <= MAX_INPUT && long.ends_with('…'));
    }

    #[test]
    fn hidden_characters_never_show_whole() {
        assert!(shows_whole("sudo apt install -y vlc", 400));
        assert!(!shows_whole("echo ok\nrm -rf ~", 400));
        assert!(!shows_whole("ls \u{202E}fdp.exe", 400));
        for c in [
            '\u{200B}',
            '\u{180E}',
            '\u{2028}',
            '\u{2029}',
            '\u{206A}',
            '\u{206F}',
            '\u{E0041}',
            '\u{E007F}',
        ] {
            assert!(!shows_whole(&format!("ls{c}"), 400), "{c:?}");
        }
        assert!(shows_whole(
            "cat año-日本-👩‍.txt".replace('\u{200D}', "").as_str(),
            400
        ));
        // Blank, or a mark on the letter before; an emoji's own mark shows as the emoji.
        for c in [
            '\u{3164}',
            '\u{2800}',
            '\u{FFA0}',
            '\u{34F}',
            '\u{115F}',
            '\u{E0100}',
        ] {
            assert!(!shows_whole(&format!("npm test{c}"), 400), "{c:?}");
        }
        assert!(!shows_whole("test\u{FE0F}", 400) && !shows_whole("⚠\u{FE0F}\u{FE0F}", 400));
        assert!(shows_whole("echo ⚠\u{FE0F}", 400));
        // Letters and signs that are no emoji keep the mark unseen: two names would read the same.
        for c in ['あ', '日', '→', '⁄'] {
            assert!(!shows_whole(&format!("{c}\u{FE0F}"), 400), "{c}");
        }
        assert_eq!(cut("a\u{202E}b\u{200B}", 9), "ab");
        assert!(!shows_whole("abc", 2));
    }

    fn event(json: &str) -> Result<Event, String> {
        serde_json::from_str::<Event>(json).unwrap().checked()
    }

    #[test]
    fn events_are_checked_and_cut_to_size() {
        let checked = event(
            r#"{"provider": "claude", "kind": "permission", "cwd": "/home/a/isle",
                "message": "  Claude needs\n your permission\tto use Bash  ", "session": "abc"}"#,
        )
        .unwrap();
        #[cfg(unix)]
        assert_eq!(checked.project, "isle");
        assert_eq!(checked.message, "Claude needs your permission to use Bash");
        assert_eq!(checked.session, "abc");

        let long = event(&format!(
            r#"{{"provider": "codex", "kind": "done", "cwd": "relative/path",
                 "project": "{}", "message": "{}\u0007"}}"#,
            "p".repeat(100),
            "word ".repeat(100)
        ))
        .unwrap();
        assert_eq!(long.cwd, "");
        assert_eq!(long.project.chars().count(), MAX_PROJECT);
        assert!(long.project.ends_with('…'));
        assert!(long.message.chars().count() <= MAX_MESSAGE);
        assert!(long.message.ends_with("word…"));

        assert!(event(r#"{"provider": "agy", "kind": "done"}"#).is_err());
        assert!(event(r#"{"provider": "claude", "kind": "exploded"}"#).is_err());
        assert!(event(r#"{"provider": "claude", "kind": "done"}"#).is_ok());
        assert!(event(r#"{"provider": "grok", "kind": "done"}"#).is_ok());
    }

    #[test]
    fn events_too_close_together_are_dropped() {
        let mut limiter = Limiter::default();
        let done = event(r#"{"provider": "claude", "kind": "done"}"#).unwrap();
        let waiting = event(r#"{"provider": "claude", "kind": "waiting"}"#).unwrap();
        let codex = event(r#"{"provider": "codex", "kind": "done"}"#).unwrap();
        let start = Instant::now();
        assert!(limiter.allow(&done, start));
        assert!(!limiter.allow(&done, start + Duration::from_millis(100)));
        assert!(limiter.allow(&waiting, start + Duration::from_millis(100)));
        assert!(limiter.allow(&codex, start + Duration::from_millis(100)));
        assert!(limiter.allow(&done, start + Duration::from_millis(400)));
        // Sessions long over are forgotten.
        assert_eq!(limiter.last.len(), 1);
    }

    #[test]
    fn a_refusal_reads_plainly() {
        let broken = "/home/u/.claude/settings.json is not valid JSON; fix it first: expected value at line 3";
        assert_eq!(
            refusal("Claude Code", broken),
            "Claude Code’s settings file has a mistake. Isle connects once it is fixed."
        );
        assert_eq!(
            refusal(
                "Codex",
                "Codex already sends its notifications to another program"
            ),
            "Codex already sends its alerts to another app."
        );
        let denied = refusal(
            "Codex",
            "could not write /home/u/.codex/hooks.json: Permission denied",
        );
        assert_eq!(
            denied,
            "Isle couldn’t change Codex’s settings. It tries again when they change."
        );
    }
}
