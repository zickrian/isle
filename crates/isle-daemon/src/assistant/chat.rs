// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The conversation the island shows: what the user said, the commands that ran, and the answers. Only the
//! current one is kept (chat.json), deleted with the AI's copy at midnight or once quiet as long as Settings says.

use std::collections::HashSet;
use std::io::Cursor;
use std::path::PathBuf;

use image::ImageFormat;
use isle_core::clipboard::content_hash;
use serde::{Deserialize, Serialize};

/// Largest pasted chat image accepted, in bytes of PNG (matches clipboard.rs).
const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
/// Largest pasted chat image accepted, in pixels.
const MAX_IMAGE_PIXELS: u64 = 40_000_000;

/// The island shows this many of the newest messages; older ones are let go.
const SHOWN: usize = 50;

/// Who a message is from; a command is its own kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
    Command,
}

/// One message, as the island draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub role: Role,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Spoken rather than typed (the user's own words).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spoken: bool,
    /// Absolute paths to pasted PNG images attached to a user message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    /// A command that ran, or was asked for: the command and how it went (done, failed, denied, stopped).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub status: String,
    /// When, in milliseconds since 1970.
    pub at: i64,
}

impl Item {
    /// The user's words, typed or spoken.
    pub fn said(text: &str, spoken: bool, at: i64) -> Self {
        Self::said_with_images(text, spoken, Vec::new(), at)
    }

    /// The user's words with attached image paths.
    pub fn said_with_images(text: &str, spoken: bool, images: Vec<String>, at: i64) -> Self {
        Self {
            role: Role::User,
            text: text.to_owned(),
            spoken,
            images,
            command: String::new(),
            status: String::new(),
            at,
        }
    }

    /// The AI's reply.
    pub fn answer(text: &str, at: i64) -> Self {
        Self {
            role: Role::Assistant,
            text: text.to_owned(),
            spoken: false,
            images: Vec::new(),
            command: String::new(),
            status: String::new(),
            at,
        }
    }

    /// A command and how it went.
    pub fn command(command: &str, status: &str, at: i64) -> Self {
        Self {
            role: Role::Command,
            text: String::new(),
            spoken: false,
            images: Vec::new(),
            command: command.to_owned(),
            status: status.to_owned(),
            at,
        }
    }
}

/// How long a quiet conversation is kept, from Settings ("day", "idle-30m", "idle-2h"); never past midnight.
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

/// The current conversation, as saved: its messages, and the AI conversation that goes with it, so a
/// restart of isled resumes it rather than starting over.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chat {
    pub items: Vec<Item>,
    /// The AI it is had with ("claude", "codex", "agy") and its id there.
    pub provider: String,
    pub conversation: String,
    /// The last time anything was said, in milliseconds since 1970.
    pub last: i64,
}

impl Chat {
    /// Adds a message, letting go of the oldest past `SHOWN`.
    pub fn push(&mut self, item: Item) {
        self.last = self.last.max(item.at);
        self.items.push(item);
        if self.items.len() > SHOWN {
            self.items.drain(..self.items.len() - SHOWN);
        }
    }

    /// Nothing said and no AI conversation to resume.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.conversation.is_empty()
    }

    /// Whether, at `now` (ms), it has ended: it began on an earlier day, or has been quiet longer than `keep`.
    pub fn expired(&self, now: i64, keep: Keep) -> bool {
        if self.is_empty() {
            return false;
        }
        let day = |ms: i64| {
            jiff::Timestamp::from_millisecond(ms)
                .ok()
                .map(|time| time.to_zoned_datetime(crate::clock::zone()).date())
        };
        if day(self.last) != day(now) {
            return true;
        }
        match keep {
            Keep::Day => false,
            Keep::Idle(quiet) => now - self.last > quiet,
        }
    }

    /// The island's view: the messages as JSON.
    pub fn history(&self) -> String {
        serde_json::to_string(&self.items).unwrap_or_else(|_| "[]".into())
    }
}

/// Folder where pasted chat images live until their chat is cleared or expires.
fn images_dir() -> PathBuf {
    crate::store::data_dir().join("chat-images")
}

/// Validates a PNG image and saves it under `chat-images/<hash>.png`.
pub fn save_image(bytes: &[u8]) -> anyhow::Result<PathBuf> {
    anyhow::ensure!(!bytes.is_empty(), "empty image");
    anyhow::ensure!(bytes.len() <= MAX_IMAGE_BYTES, "image is too large");
    let (width, height) =
        image::ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png).into_dimensions()?;
    let pixels = u64::from(width) * u64::from(height);
    anyhow::ensure!(
        pixels > 0 && pixels <= MAX_IMAGE_PIXELS,
        "image dimensions are too large"
    );
    let dir = images_dir();
    crate::store::create_private_dir(&dir)?;
    let path = dir.join(format!("{}.png", content_hash(bytes)));
    if !path.is_file() {
        crate::store::write_private(&path, bytes)?;
    }
    Ok(path)
}

/// Removes any saved chat image not referenced by `chats`.
pub fn prune_images(chats: &[&Chat]) {
    let dir = images_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let active: HashSet<&str> = chats
        .iter()
        .flat_map(|chat| chat.items.iter())
        .flat_map(|item| item.images.iter().map(String::as_str))
        .collect();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && !active.contains(path.to_string_lossy().as_ref()) {
            std::fs::remove_file(path).ok();
        }
    }
}

/// Now, in milliseconds since 1970.
pub fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// `text` with what looks like a secret blanked out (private keys, tokens, passwords in the clear), before
/// it goes to the AI or into the conversation: a command's output can print them.
pub fn mask_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_key = false;
    for line in text.lines() {
        if line.contains("-----BEGIN") && line.contains("PRIVATE KEY") {
            in_key = true;
            out.push_str("[private key hidden]\n");
            continue;
        }
        if in_key {
            in_key = !(line.contains("-----END") && line.contains("PRIVATE KEY"));
            continue;
        }
        out.push_str(&mask_line(line));
        out.push('\n');
    }
    if !text.ends_with('\n') {
        out.pop();
    }
    out
}

/// One line of `mask_secrets`: the value after a secret-sounding key, or a known key prefix.
fn mask_line(line: &str) -> String {
    // ASCII-only, so offsets in `lower` stay valid in `line` (İ grows when lowercased).
    let lower = line.to_ascii_lowercase();
    // "password=…", "token: …", "Authorization: Bearer …": what follows is hidden.
    for key in [
        "password",
        "passwd",
        "secret",
        "token",
        "api_key",
        "apikey",
        "api-key",
        "authorization",
    ] {
        if let Some(at) = lower.find(key) {
            let rest = &line[at + key.len()..];
            if let Some(sep) = rest.find([':', '=']) {
                let value = rest[sep + 1..].trim();
                if !value.is_empty() {
                    let cut = at + key.len() + sep + 1;
                    return format!("{} [hidden]", line[..cut].trim_end());
                }
            }
        }
    }
    // Keys that announce themselves: GitHub, OpenAI, Anthropic, AWS, Slack.
    line.split(' ')
        .map(|word| {
            let token =
                word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-');
            let known = [
                "ghp_",
                "gho_",
                "github_pat_",
                "sk-",
                "xoxb-",
                "xoxp-",
                "AKIA",
            ]
            .iter()
            .any(|prefix| token.starts_with(prefix) && token.len() >= 20);
            if known {
                "[hidden]".to_owned()
            } else {
                word.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: i8, hour: i8, minute: i8) -> i64 {
        jiff::civil::date(2026, 10, day)
            .at(hour, minute, 0, 0)
            .to_zoned_datetime(crate::clock::zone())
            .unwrap()
            .timestamp()
            .as_millisecond()
    }

    #[test]
    fn a_conversation_never_outlives_its_day() {
        let mut chat = Chat::default();
        assert!(!chat.expired(at(23, 12, 0), Keep::Day));
        chat.push(Item::said("halo", false, at(23, 9, 0)));
        assert!(!chat.expired(at(23, 23, 59), Keep::Day));
        assert!(chat.expired(at(24, 0, 1), Keep::Day));
        // Quiet for 31 minutes with the 30-minute setting; 29 is fine.
        assert!(chat.expired(at(23, 9, 31), Keep::parse("idle-30m")));
        assert!(!chat.expired(at(23, 9, 29), Keep::parse("idle-30m")));
        assert!(!chat.expired(at(23, 10, 59), Keep::parse("idle-2h")));
        assert!(chat.expired(at(24, 0, 1), Keep::parse("idle-2h")));
    }

    #[test]
    fn keeps_the_newest_messages() {
        let mut chat = Chat::default();
        for n in 0..SHOWN + 7 {
            chat.push(Item::answer(&n.to_string(), n as i64));
        }
        assert_eq!(chat.items.len(), SHOWN);
        assert_eq!(chat.items[0].text, "7");
        assert_eq!(chat.last, (SHOWN + 6) as i64);
        let json: serde_json::Value = serde_json::from_str(&chat.history()).unwrap();
        assert_eq!(
            json[0],
            serde_json::json!({"role": "assistant", "text": "7", "at": 7})
        );
    }

    #[test]
    fn hides_secrets_in_output() {
        let output = "ok\nexport GITHUB_TOKEN=ghp_abcdefghijklmnopqrstuvwxyz0123\nAuthorization: Bearer abc.def\n\
                      -----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY-----\nkey sk-ant-api03-abcdefghijklmnop done\npassword: hunter2";
        let masked = mask_secrets(output);
        for secret in ["ghp_abc", "abc.def", "AAAA", "sk-ant", "hunter2"] {
            assert!(!masked.contains(secret), "{secret} left in:\n{masked}");
        }
        assert!(masked.starts_with("ok\n") && masked.contains("[private key hidden]"));
        assert!(masked.contains("key [hidden] done"));
        assert_eq!(
            mask_secrets("Unpacking libreoffice-core ..."),
            "Unpacking libreoffice-core ..."
        );
    }

    #[test]
    fn hides_secrets_after_letters_that_grow_when_lowercased() {
        assert_eq!(mask_secrets("İİİİİİİİtoken"), "İİİİİİİİtoken");
        assert_eq!(
            mask_secrets("İstanbul token: abc"),
            "İstanbul token: [hidden]"
        );
        assert_eq!(
            mask_secrets("ẞ \u{212A}EY Password=x"),
            "ẞ \u{212A}EY Password= [hidden]"
        );
    }

    #[test]
    fn serializes_user_images() {
        let item = Item::said_with_images("what is this?", false, vec!["/tmp/a.png".into()], 42);
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["images"], serde_json::json!(["/tmp/a.png"]));
        let plain = Item::said("hello", false, 43);
        let plain_json = serde_json::to_value(&plain).unwrap();
        assert!(plain_json.get("images").is_none());
    }
}
