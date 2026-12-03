// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The assistant's view as rules (gnome-extension/src/voice.js and chat.js): its phases and what each shows, how an
//! answer is cut and read (its light Markdown), the field a request is typed in, the edge's light for each phase, and
//! the conversation with how long it is kept (isled's assistant/chat.rs). Drawn by `win/voice.rs`.

/// The draft of an answer still being written, as `clip` shows it: shared with isled.
pub use isle_assistant::answer::Draft;
use serde::{Deserialize, Serialize};

/// Sizes in CSS pixels (voice.js): the face, the pill while listening and the panel an answer opens into, the round
/// button at the row's end, and the room round the texts (FACE_SIZE, LISTENING_WIDTH, ANSWER_WIDTH, ACTION_SIZE,
/// TEXT_INSET: the row's padding, the face, the action and the gaps between them).
pub const FACE_SIZE: f64 = 36.0;
pub const LISTENING_WIDTH: f64 = 280.0;
pub const ANSWER_WIDTH: f64 = 600.0;
pub const ACTION_SIZE: f64 = 32.0;
pub const ROW_SPACING: f64 = 12.0;
pub const ROW_SIDE: f64 = 16.0;
pub const TEXT_INSET: f64 = 2.0 * ROW_SIDE + FACE_SIZE + 2.0 * ROW_SPACING + ACTION_SIZE;
/// The row's padding above and below the texts (`.isle-voice-row`: 14 and 20, room below for the glow).
pub const ROW_TOP: f64 = 14.0;
pub const ROW_BOTTOM: f64 = 20.0;
/// Always room for the whole face; at most this tall (MIN_HEIGHT, MAX_HEIGHT).
pub const MIN_HEIGHT: f64 = FACE_SIZE + ROW_TOP + ROW_BOTTOM;
pub const MAX_HEIGHT: f64 = 230.0;
/// The conversation, open above the pill, grows the island to at most this; beside a tall row it keeps its header
/// and a message (CHAT_MAX_HEIGHT, CHAT_MIN_HEIGHT).
pub const CHAT_MAX_HEIGHT: f64 = 420.0;
pub const CHAT_MIN_HEIGHT: f64 = 100.0;
/// With no new step for this long (s), "Still working · 0:12" shows it hasn't stalled (STILL_WORKING_S).
pub const STILL_WORKING_S: f64 = 8.0;
/// Answers past this many characters are cut, the panel being small; longer than LONG_REPLY they read as a
/// paragraph, set smaller and lighter.
pub const MAX_REPLY: usize = 360;
pub const LONG_REPLY: usize = 90;
/// What to try, under an empty field: the chip, the words it puts in, and whether it asks at once (IDEAS).
pub const IDEAS: [(&str, &str, bool); 3] = [
    (
        "Today\u{2019}s plan",
        "What\u{2019}s on my calendar today?",
        true,
    ),
    ("Install an app\u{2026}", "Install ", false),
    ("Find a file\u{2026}", "Find ", false),
];
/// "New chat · Undo" stays this long (ms); the old chat is deleted only after it (UNDO_MS).
pub const UNDO_MS: u32 = 5000;
/// How many done steps show below the current one (MAX_DONE_STEPS).
pub const MAX_DONE_STEPS: usize = 3;
/// The greeting it opens with (GREETING).
pub const GREETING: &str = "How can I help?";
/// How each key typed lights the edge, as a syllable does (KEY_LEVEL); the light at rest with animations off
/// (STILL_LEVEL).
pub const KEY_LEVEL: f64 = 0.32;
/// How fast the glow follows the voice up and down, a silent mic fades, and the light moves to each phase's level
/// (MIC_ATTACK, MIC_RELEASE, MIC_FADE, LEVEL_RATE); how much brighter it is a moment as an answer arrives.
pub const MIC_ATTACK: f64 = 14.0;
pub const MIC_RELEASE: f64 = 4.0;
pub const MIC_FADE: f64 = 2.0;
pub const LEVEL_RATE: f64 = 8.0;
pub const REPLY_BOOST: f64 = 0.7;
/// How long an answer stays: one that did something, one to read (by its length), an error (controller.js's
/// VOICE_DONE_MS, VOICE_READ_MS, VOICE_ERROR_MS).
pub const DONE_MS: u32 = 2500;
pub const READ_MS: (u32, u32, u32) = (3000, 45, 8000);
pub const ERROR_MS: u32 = 4000;
/// In the conversation, the field comes back this soon after an answer (CHAT_TYPE_AGAIN_MS).
pub const TYPE_AGAIN_MS: u32 = 250;
/// Messages this far apart get the time between them; your bubble is at most this wide; the little face beside
/// its answers (chat.js's TIME_GAP_MS, BUBBLE_MAX, FACE_SIZE).
pub const TIME_GAP_MS: i64 = 5 * 60_000;
pub const BUBBLE_MAX: f64 = 420.0;
pub const CHAT_FACE: f64 = 18.0;

/// Where a request is (isled's `Phase`), and typing, which only the view has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Listening,
    Transcribing,
    Thinking,
    Acting,
    Reply,
    Error,
    Typing,
}

impl Phase {
    /// The phases in which a request is being worked on (WORKING).
    pub fn working(self) -> bool {
        matches!(self, Phase::Transcribing | Phase::Thinking | Phase::Acting)
    }
}

/// What the assistant reports (isled's `State`, the parts Windows has): the island shows it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub phase: Phase,
    /// What the user said or typed.
    pub heard: String,
    pub reply: String,
    /// While it writes its answer, what it has said so far; while it works, what it is doing now.
    pub draft: String,
    pub activity: String,
    /// What went wrong, and what to do about it; whether signing in or setting up speech fixes it.
    pub error: String,
    pub hint: String,
    pub sign_in: bool,
    pub set_up: bool,
    /// The AI in use ("claude"…), for its sign-in.
    pub provider: String,
    /// The reply asks something back.
    pub listen: bool,
    /// Its actions ran: it closes sooner.
    pub acted: bool,
    /// Nothing was said.
    pub heard_nothing: bool,
    /// Counts replies, so each one is handled once.
    pub turn: u64,
}

/// What the row says for a report (`setState`): the small line above, the main line, whether that is dim, and
/// whether it is an answer's light Markdown.
pub fn lines(
    report: &Report,
    follow_up: Option<&str>,
    listening: &str,
) -> (String, String, bool, bool) {
    let heard = if report.heard.is_empty() {
        String::new()
    } else {
        format!("\u{201c}{}\u{201d}", report.heard)
    };
    let top = follow_up.unwrap_or_default().to_owned();
    match report.phase {
        Phase::Listening | Phase::Typing => (top, listening.to_owned(), true, false),
        Phase::Transcribing => (top, "One moment\u{2026}".into(), true, false),
        Phase::Thinking => {
            let draft = clip(&report.draft);
            if !draft.is_empty() {
                (heard, draft, false, true)
            } else if !report.activity.is_empty() {
                (heard, report.activity.clone(), true, false)
            } else {
                (heard, "Thinking\u{2026}".into(), true, false)
            }
        }
        Phase::Acting => (heard, report.activity.clone(), true, false),
        Phase::Reply => (heard, clip(&report.reply), false, true),
        Phase::Error => {
            let error = if report.error.is_empty() {
                "Something went wrong".to_owned()
            } else {
                report.error.clone()
            };
            (heard, error, false, false)
        }
    }
}

/// Whether this turn's answer streams: a draft has shown since the turn began (`before`, what was said of the turn
/// until `report`; `last`, the phase before it). A new request, a new chat or the assistant opened again begin one.
pub fn streams(before: bool, report: &Report, last: Phase) -> bool {
    match report.phase {
        Phase::Listening | Phase::Typing | Phase::Transcribing => false,
        Phase::Thinking if !report.draft.trim().is_empty() => true,
        Phase::Thinking | Phase::Acting => before && last.working(),
        Phase::Reply | Phase::Error => before,
    }
}

/// Whether the row's main line (`lines`: `main`, `dim`) is set as a long answer, smaller and lighter: an answer that
/// streams from its first character to the end of its turn (`streamed`), so its type never changes as it comes;
/// anything else that is not dim once longer than LONG_REPLY.
pub fn long_style(report: &Report, main: &str, dim: bool, streamed: bool) -> bool {
    let answer = matches!(report.phase, Phase::Thinking | Phase::Reply);
    !dim && ((answer && streamed) || main.chars().count() > LONG_REPLY)
}

/// An answer cut to MAX_REPLY characters at a word's end, its Markdown kept whole (`clip`).
pub fn clip(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= MAX_REPLY {
        return trimmed.to_owned();
    }
    let cut: String = trimmed.chars().take(MAX_REPLY - 1).collect();
    // At a word's end, so no word is split.
    let end = cut
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map(|(at, _)| {
            // The start of the run of spaces before the last word.
            cut[..at].trim_end().len()
        });
    let mut cut = match end {
        Some(end) if cut[..end].chars().count() > MAX_REPLY / 2 => cut[..end].to_owned(),
        _ => cut,
    };
    cut = format!("{}\u{2026}", cut.trim_end());
    // `Code` or **bold** it cut through closes after the "…", so no stray marks show.
    if cut.matches('`').count() % 2 == 1 {
        cut.push('`');
    }
    let outside_code: String = cut.split('`').step_by(2).collect();
    if outside_code.matches("**").count() % 2 == 1 {
        cut.push_str("**");
    }
    cut
}

/// A piece of an answer's line: its words, bold, or code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub code: bool,
}

/// An answer's light Markdown as runs, line by line (`answerMarkup`): **bold**, `code`, "- " lists as "  •  ", a
/// [link](url) as its words.
pub fn markup(text: &str) -> Vec<Vec<Run>> {
    let unlinked = unlink(text);
    unlinked
        .split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            let listed = ["- ", "* ", "\u{2022} "]
                .iter()
                .find_map(|bullet| trimmed.strip_prefix(bullet))
                .map(str::trim_start);
            let mut runs = Vec::new();
            if listed.is_some() {
                runs.push(Run {
                    text: "  \u{2022}  ".into(),
                    bold: false,
                    code: false,
                });
            }
            let body = listed.unwrap_or(line);
            // Code spans first, as written; bold only in the words between them.
            for (i, part) in split_code(body).into_iter().enumerate() {
                if i % 2 == 1 {
                    runs.push(Run {
                        text: part,
                        bold: false,
                        code: true,
                    });
                    continue;
                }
                for (j, piece) in split_bold(&part).into_iter().enumerate() {
                    if !piece.is_empty() {
                        runs.push(Run {
                            text: piece,
                            bold: j % 2 == 1,
                            code: false,
                        });
                    }
                }
            }
            runs
        })
        .collect()
}

/// The answer as read, without its marks: for one line of steps ("**done**" as "done").
pub fn plain(text: &str) -> String {
    markup(text)
        .into_iter()
        .map(|runs| runs.into_iter().map(|r| r.text).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// [words](https://…) as its words.
fn unlink(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let found = after.find("](").and_then(|close| {
            let words = &after[..close];
            let target = &after[close + 2..];
            let end = target.find(')')?;
            let url = &target[..end];
            let web = url.starts_with("http://")
                || url.starts_with("https://")
                || url.starts_with("www.");
            (web && !words.is_empty()
                && !words.contains(['\n', ']'])
                && !url.contains(char::is_whitespace))
            .then(|| (words.to_owned(), close + 2 + end + 1))
        });
        match found {
            Some((words, used)) => {
                out.push_str(&rest[..open]);
                out.push_str(&words);
                rest = &after[used..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The last of `parts`, the one being written (there is always one).
fn tail(parts: &mut Vec<String>) -> &mut String {
    if parts.is_empty() {
        parts.push(String::new());
    }
    let last = parts.len() - 1;
    &mut parts[last]
}

/// `text` split at `code` spans: the text between them at even places, each span's inside at odd ones.
fn split_code(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut rest = text;
    while let Some(open) = rest.find('`') {
        let after = &rest[open + 1..];
        match after.find('`') {
            Some(close) if close > 0 => {
                tail(&mut parts).push_str(&rest[..open]);
                parts.push(after[..close].to_owned());
                parts.push(String::new());
                rest = &after[close + 1..];
            }
            _ => {
                tail(&mut parts).push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    tail(&mut parts).push_str(rest);
    parts
}

/// `text` split at **bold**: plain at even places, bold at odd ones (an unclosed ** stays as it is).
fn split_bold(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut rest = text;
    while let Some(open) = rest.find("**") {
        let after = &rest[open + 2..];
        match after.find("**") {
            Some(close) if close > 0 => {
                tail(&mut parts).push_str(&rest[..open]);
                parts.push(after[..close].to_owned());
                parts.push(String::new());
                rest = &after[close + 2..];
            }
            _ => {
                tail(&mut parts).push_str(&rest[..open + 2]);
                rest = after;
            }
        }
    }
    tail(&mut parts).push_str(rest);
    parts
}

/// The edge's light for the phase at `t` (s), `mic` the voice heard (`_levelFor`).
pub fn level_for(phase: Phase, t: f64, mic: f64) -> f64 {
    match phase {
        Phase::Listening => mic,
        // Each key lights it a little, as a syllable does.
        Phase::Typing => 0.08 + 0.6 * mic,
        Phase::Transcribing => 0.28 + 0.05 * (t * 2.0).sin(),
        Phase::Thinking | Phase::Acting => 0.32 + 0.08 * (t * 1.8).sin(),
        Phase::Reply => 0.12 + 0.03 * (t * 1.2).sin(),
        Phase::Error => 0.05,
    }
}

/// How long an answer stays before the view closes on its own (`_onAssistant`).
pub fn close_after(report: &Report) -> u32 {
    match report.phase {
        Phase::Reply if report.acted => DONE_MS,
        Phase::Reply => {
            let (base, per_char, max) = READ_MS;
            (base + per_char * report.reply.chars().count() as u32).min(max)
        }
        _ if report.sign_in || report.set_up => READ_MS.2,
        _ => ERROR_MS,
    }
}

/// m:ss for an elapsed time in seconds (`elapsed`).
pub fn elapsed(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The field a request is typed in: its words and where the caret is (a byte offset on a character's boundary).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    pub text: String,
    pub caret: usize,
}

impl Entry {
    pub fn with(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            caret: text.len(),
        }
    }

    /// Typed or pasted words at the caret (one line: line breaks become spaces).
    pub fn insert(&mut self, words: &str) {
        let words: String = words
            .chars()
            .map(|c| {
                if c == '\r' || c == '\n' || c == '\t' {
                    ' '
                } else {
                    c
                }
            })
            .filter(|c| !c.is_control())
            .collect();
        self.text.insert_str(self.caret, &words);
        self.caret += words.len();
    }

    fn before(&self) -> usize {
        self.text[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(at, _)| at)
    }

    fn after(&self) -> usize {
        self.text[self.caret..]
            .chars()
            .next()
            .map_or(self.caret, |c| self.caret + c.len_utf8())
    }

    /// The character before the caret, or with `word` the word before it.
    pub fn backspace(&mut self, word: bool) {
        let from = if word {
            // After the space before the word: a space may be more than a byte (a no-break or ideographic one).
            let head = self.text[..self.caret].trim_end();
            head.char_indices()
                .rev()
                .find(|(_, c)| c.is_whitespace())
                .map_or(0, |(at, c)| at + c.len_utf8())
        } else {
            self.before()
        };
        self.text.replace_range(from..self.caret, "");
        self.caret = from;
    }

    pub fn delete(&mut self) {
        let to = self.after();
        self.text.replace_range(self.caret..to, "");
    }

    pub fn left(&mut self) {
        self.caret = self.before();
    }

    pub fn right(&mut self) {
        self.caret = self.after();
    }

    pub fn home(&mut self) {
        self.caret = 0;
    }

    pub fn end(&mut self) {
        self.caret = self.text.len();
    }

    /// Its words, ready to send; `None` while blank.
    pub fn request(&self) -> Option<String> {
        let words = self.text.trim();
        (!words.is_empty()).then(|| words.to_owned())
    }
}

/// Who a message is from (isled's chat.rs `Role`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
    Command,
}

/// One message, as the conversation draws it (isled's chat.rs `Item`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub role: Role,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Said rather than typed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spoken: bool,
    /// A command that ran, or was asked for: the command and how it went (done, failed, denied, stopped).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub status: String,
    /// When, in milliseconds since 1970.
    pub at: i64,
}

impl Item {
    /// A command and how it went.
    pub fn command(command: &str, status: &str, at: i64) -> Self {
        Self {
            role: Role::Command,
            text: String::new(),
            spoken: false,
            command: command.to_owned(),
            status: status.to_owned(),
            at,
        }
    }

    /// How its command went, as the conversation says it (chat.js's `STATUS`).
    pub fn status_words(&self) -> &'static str {
        match self.status.as_str() {
            "done" => "Done",
            "failed" => "Failed",
            "denied" => "Denied",
            "stopped" => "Stopped",
            _ => "",
        }
    }
}

/// The conversation keeps this many of the newest messages (SHOWN).
const SHOWN: usize = 50;

/// How long a quiet conversation is kept (`voice-keep-chat`): until midnight, or so long without a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    Day,
    Idle(i64),
}

impl Keep {
    /// Anything not known keeps it for the day.
    pub fn parse(setting: &str) -> Self {
        match setting {
            "idle-30m" => Keep::Idle(30 * 60_000),
            "idle-2h" => Keep::Idle(2 * 3_600_000),
            _ => Keep::Day,
        }
    }
}

/// The current conversation, as saved (chat.json beside Settings): its messages, and the AI conversation that goes
/// with it, so Isle started again resumes it rather than starting over (isled's chat.rs `Chat`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chat {
    pub items: Vec<Item>,
    /// The AI it is had with ("claude"…) and its id there.
    pub provider: String,
    pub conversation: String,
    /// The last time anything was said, in milliseconds since 1970.
    pub last: i64,
    /// The day it began (local, as days since 1970), and its answered turns: a long one starts over.
    pub day: i64,
    pub turns: u32,
}

/// A conversation this long starts over, so it never grows heavy (isled's MAX_TURNS).
pub const MAX_TURNS: u32 = 30;

impl Chat {
    /// Adds a message, letting go of the oldest past SHOWN.
    pub fn push(&mut self, item: Item) {
        self.last = self.last.max(item.at);
        self.items.push(item);
        if self.items.len() > SHOWN {
            self.items.drain(..self.items.len() - SHOWN);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.conversation.is_empty()
    }

    /// Whether, at `now` (ms) on local day `today`, it has ended: it began on an earlier day, has been quiet longer
    /// than `keep`, or grew too long.
    pub fn expired(&self, now: i64, today: i64, keep: Keep) -> bool {
        if self.is_empty() {
            return false;
        }
        if self.day != today || self.turns >= MAX_TURNS {
            return true;
        }
        match keep {
            Keep::Day => false,
            Keep::Idle(quiet) => now - self.last > quiet,
        }
    }

    /// From `text` (chat.json), or empty.
    pub fn parse(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }
}

/// A shortcut as Settings writes it ("Win+Alt+I", "Ctrl+Shift+Space") as RegisterHotKey's modifiers (MOD_ALT 1,
/// MOD_CONTROL 2, MOD_SHIFT 4, MOD_WIN 8) and virtual key; `None` for none, or one it cannot read.
pub fn shortcut(text: &str) -> Option<(u32, u32)> {
    let mut modifiers = 0;
    let mut key = None;
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "alt" => modifiers |= 1,
            "ctrl" | "control" => modifiers |= 2,
            "shift" => modifiers |= 4,
            "win" | "super" => modifiers |= 8,
            "space" => key = Some(0x20),
            letter if letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphanumeric() => {
                key = Some(u32::from(letter.as_bytes()[0].to_ascii_uppercase()));
            }
            // F1 to F12 (VK_F1 is 0x70).
            function => match function
                .strip_prefix('f')
                .and_then(|n| n.parse::<u32>().ok())
            {
                Some(n @ 1..=12) => key = Some(0x6F + n),
                _ => return None,
            },
        }
    }
    // A key alone would take it from every app.
    key.filter(|_| modifiers != 0).map(|key| (modifiers, key))
}

/// A shortcut pressed, as Settings records it (`modifiers` as `shortcut` gives them, `key` a virtual key), in the
/// words `shortcut` reads: "Win+Ctrl+Alt+Shift+K". None for a key a shortcut can't have, or without Ctrl, Alt or
/// the Windows key (Shift and a letter is typing).
pub fn shortcut_name(modifiers: u32, key: u32) -> Option<String> {
    if modifiers & (1 | 2 | 8) == 0 {
        return None;
    }
    let name = match key {
        0x20 => "Space".to_owned(),
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(key)?.to_string(),
        0x70..=0x7B => format!("F{}", key - 0x6F),
        _ => return None,
    };
    let mut parts: Vec<&str> = [(8, "Win"), (2, "Ctrl"), (1, "Alt"), (4, "Shift")]
        .iter()
        .filter(|(bit, _)| modifiers & bit != 0)
        .map(|(_, word)| *word)
        .collect();
    parts.push(&name);
    Some(parts.join("+"))
}

/// A speech model's file as `isle-setup-voice` downloads it: its name, its published SHA-256 and its size
/// (scripts/setup-voice.sh), from whisper.cpp's own files.
pub fn speech_file(model: &str) -> Option<(String, &'static str, u64)> {
    let (sha, size) = match model {
        "tiny" => (
            "c2085835d3f50733e2ff6e4b41ae8a2b8d8110461e18821b09a15c40c42d1cca",
            43_537_433,
        ),
        "base" => (
            "c577b9a86e7e048a0b7eada054f4dd79a56bbfa911fbdacf900ac5b567cbb7d9",
            81_768_585,
        ),
        "small" => (
            "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f",
            264_464_607,
        ),
        "medium" => (
            "42a1ffcbe4167d224232443396968db4d02d4e8e87e213d3ee2e03095dea6502",
            823_369_779,
        ),
        _ => return None,
    };
    Some((isle_core::speech::model_file(model)?, sha, size))
}

/// Where whisper.cpp's models and Silero's voice detector are published (WHISPER_URL, VAD_URL), and the
/// detector's SHA-256.
pub const WHISPER_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";
pub const VAD_URL: &str = "https://huggingface.co/ggml-org/whisper-vad/resolve/main";
pub const VAD_SHA: &str = "29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf";

/// isled's words for what can go wrong in listening (assistant/mod.rs): nothing heard, a muted microphone, no
/// microphone, speech recognition not set up, its model missing, or failing.
pub const NOTHING_HEARD: (&str, &str) =
    ("Didn\u{2019}t catch that", "Press Super+I and speak again.");
pub const MUTED: (&str, &str) = (
    "The microphone is muted",
    "Unmute it, then press Super+I again.",
);
pub const NO_MIC: (&str, &str) = (
    "No microphone",
    "Check that a microphone is connected and not muted.",
);
pub const NOT_SET_UP: (&str, &str) = (
    "Voice isn\u{2019}t set up",
    "Set up downloads speech recognition, once.",
);
pub const MODEL_MISSING: (&str, &str) = (
    "Speech model not downloaded",
    "Set up downloads the one chosen in Settings.",
);
pub const SPEECH_FAILED: (&str, &str) = (
    "Speech recognition failed",
    "Try again. If it keeps failing, Set up puts it right.",
);
/// Speech recognition gave up on a request that took too long (Windows only: isled waits for it).
pub const TOO_SLOW: (&str, &str) = (
    "Speech recognition took too long",
    "Choose a smaller model under Speech recognition in Settings, or type instead.",
);

/// It listens by itself at most this many times in a row, a question back shown this long first
/// (VOICE_MAX_AUTO_LISTENS, VOICE_LISTEN_AGAIN_MS); listening shown this long without recording yet says
/// "Getting ready…" (MIC_WAIT_MS).
pub const MAX_AUTO_LISTENS: u32 = 2;
pub const LISTEN_AGAIN_MS: u32 = 900;
pub const MIC_WAIT_MS: u32 = 400;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_streamed_answer_keeps_one_style_for_its_whole_turn() {
        let report = |phase, draft: &str, reply: &str| Report {
            phase,
            draft: draft.into(),
            reply: reply.into(),
            ..Report::default()
        };
        let style = |report: &Report, streamed: bool| {
            let (_, main, dim, _) = lines(report, None, "Listening\u{2026}");
            long_style(report, &main, dim, streamed)
        };
        // A new request: nothing streamed yet; its first 10 characters of draft are already the long style.
        let asked = report(Phase::Thinking, "", "");
        let mut streamed = streams(false, &asked, Phase::Typing);
        assert!(!streamed && !style(&asked, streamed));
        let drafting = report(Phase::Thinking, "Coffee beg", "");
        streamed = streams(streamed, &drafting, Phase::Thinking);
        assert!(streamed && style(&drafting, streamed));
        // A step between (dim, as today), then the answer that ends the turn, 40 characters: still the long style.
        let step = Report {
            activity: "Looking it up\u{2026}".into(),
            ..report(Phase::Thinking, "", "")
        };
        streamed = streams(streamed, &step, Phase::Thinking);
        assert!(streamed && !style(&step, streamed));
        let short = "x".repeat(40);
        let ended = report(Phase::Reply, "", &short);
        streamed = streams(streamed, &ended, Phase::Thinking);
        assert!(style(&ended, streamed));
        // The next request starts afresh: a 40-character answer that came whole is not, a 200-character one is.
        streamed = streams(streamed, &asked, Phase::Typing);
        assert!(!streamed);
        let whole = report(Phase::Reply, "", &short);
        streamed = streams(streamed, &whole, Phase::Thinking);
        assert!(!style(&whole, streamed));
        assert!(style(&report(Phase::Reply, "", &"y".repeat(200)), streamed));
        // An error is set as today, by its length, whatever streamed before it.
        let failed = Report {
            error: "Claude stopped".into(),
            ..report(Phase::Error, "", "")
        };
        assert!(!style(&failed, true));
    }

    #[test]
    fn shortcuts_read_as_windows_keys() {
        assert_eq!(shortcut("Win+Alt+I"), Some((9, 0x49)));
        assert_eq!(shortcut("Ctrl+Shift+Space"), Some((6, 0x20)));
        assert_eq!(shortcut("I"), None);
        assert_eq!(shortcut(""), None);
        assert_eq!(shortcut("Win+F13"), None);
        assert_eq!(shortcut("Ctrl+Alt+F5"), Some((3, 0x74)));
        // What Settings records reads back as the same keys.
        for (modifiers, key) in [(9, 0x49), (6, 0x20), (3, 0x74), (15, 0x37), (1, 0x7B)] {
            let name = shortcut_name(modifiers, key).unwrap();
            assert_eq!(shortcut(&name), Some((modifiers, key)), "{name}");
        }
        assert_eq!(shortcut_name(9, 0x49).as_deref(), Some("Win+Alt+I"));
        // Shift and a letter is typing; a key Isle can't name is none.
        assert_eq!(shortcut_name(4, 0x41), None);
        assert_eq!(shortcut_name(2, 0x1B), None);
        assert_eq!(speech_file("small").unwrap().0, "ggml-small-q8_0.bin");
        assert_eq!(speech_file("large"), None);
    }

    #[test]
    fn a_word_goes_back_to_any_space() {
        // An ideographic space (three bytes) and a no-break one (two) before the word.
        for space in ["\u{3000}", "\u{a0}", " "] {
            let mut entry = Entry::with(&format!("東京{space}大阪"));
            entry.backspace(true);
            assert_eq!(entry.text, format!("東京{space}"));
        }
        let mut entry = Entry::with("ä");
        entry.backspace(true);
        assert_eq!(entry.text, "");
        entry.backspace(false);
        entry.delete();
        entry.left();
    }

    #[test]
    fn long_answers_are_cut_at_a_word_with_their_marks_closed() {
        assert_eq!(clip("  short  "), "short");
        let long = format!("{} `code that runs on", "word ".repeat(80));
        let cut = clip(&long);
        assert!(cut.chars().count() <= MAX_REPLY + 2);
        assert!(cut.ends_with('`') || cut.ends_with('\u{2026}'));
        assert_eq!(cut.matches('`').count() % 2, 0);
        let bold = format!("{} **bold words go on and on", "a ".repeat(170));
        assert_eq!(clip(&bold).matches("**").count() % 2, 0);
    }

    #[test]
    fn answers_read_as_gnome_reads_them() {
        let lines = markup("Use **this** and `ls -l`.\n- one [site](https://x.org)\nplain");
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[0],
            vec![
                Run {
                    text: "Use ".into(),
                    bold: false,
                    code: false
                },
                Run {
                    text: "this".into(),
                    bold: true,
                    code: false
                },
                Run {
                    text: " and ".into(),
                    bold: false,
                    code: false
                },
                Run {
                    text: "ls -l".into(),
                    bold: false,
                    code: true
                },
                Run {
                    text: ".".into(),
                    bold: false,
                    code: false
                },
            ]
        );
        assert_eq!(lines[1][0].text, "  \u{2022}  ");
        assert_eq!(lines[1][1].text, "one site");
        assert_eq!(plain("**done** it"), "done it");
        // Bold never reaches into code, and a lone mark stays.
        assert_eq!(plain("a ** b `**c**`"), "a ** b **c**");
    }

    #[test]
    fn each_phase_says_what_gnome_says() {
        let mut report = Report {
            phase: Phase::Thinking,
            heard: "hi".into(),
            ..Report::default()
        };
        assert_eq!(
            lines(&report, None, "Listening\u{2026}"),
            (
                "\u{201c}hi\u{201d}".into(),
                "Thinking\u{2026}".into(),
                true,
                false
            )
        );
        report.draft = "Hel".into();
        assert_eq!(lines(&report, None, "").1, "Hel");
        report.phase = Phase::Error;
        assert_eq!(lines(&report, None, "").1, "Something went wrong");
        report.phase = Phase::Reply;
        report.reply = "x".repeat(100);
        assert_eq!(close_after(&report), 3000 + 45 * 100);
        report.acted = true;
        assert_eq!(close_after(&report), DONE_MS);
        assert_eq!(elapsed(72.0), "1:12");
    }

    #[test]
    fn the_field_edits_by_character_and_word() {
        let mut entry = Entry::default();
        entry.insert("héllo wörld\nnext");
        assert_eq!(entry.text, "héllo wörld next");
        entry.left();
        entry.left();
        entry.backspace(false);
        assert_eq!(entry.text, "héllo wörld nxt");
        entry.end();
        entry.backspace(true);
        assert_eq!(entry.text, "héllo wörld ");
        entry.home();
        entry.delete();
        assert_eq!(entry.text, "éllo wörld ");
        assert_eq!(entry.request().as_deref(), Some("éllo wörld"));
        assert_eq!(Entry::with("   ").request(), None);
    }

    #[test]
    fn a_conversation_ends_with_its_day_or_its_quiet() {
        let mut chat = Chat {
            day: 100,
            ..Chat::default()
        };
        assert!(!chat.expired(0, 101, Keep::Day));
        chat.push(Item {
            role: Role::User,
            text: "hi".into(),
            spoken: false,
            command: String::new(),
            status: String::new(),
            at: 1_000,
        });
        assert!(!chat.expired(2_000, 100, Keep::Day));
        assert!(chat.expired(2_000, 101, Keep::Day));
        assert!(chat.expired(1_000 + 31 * 60_000, 100, Keep::parse("idle-30m")));
        assert!(!chat.expired(1_000 + 29 * 60_000, 100, Keep::parse("idle-30m")));
        let saved = serde_json::to_string(&chat).unwrap();
        assert_eq!(Chat::parse(&saved), chat);
        assert_eq!(Chat::parse("nonsense"), Chat::default());
    }

    #[test]
    fn a_command_says_how_it_went() {
        let ran = Item::command("winget install --id VideoLAN.VLC -e", "denied", 1_000);
        assert_eq!(ran.role, Role::Command);
        assert_eq!(ran.status_words(), "Denied");
        // Kept as isled keeps it: the command and its status, no text.
        let saved = serde_json::to_string(&ran).unwrap();
        assert!(!saved.contains("\"text\""), "{saved}");
        assert!(saved.contains("\"status\":\"denied\""), "{saved}");
        assert_eq!(
            Chat::parse(&format!("{{\"items\":[{saved}]}}")).items,
            [ran]
        );
        assert_eq!(Item::command("x", "running", 0).status_words(), "");
    }
}
