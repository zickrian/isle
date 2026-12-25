// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::HashSet;
use std::io::Cursor;
use std::path::PathBuf;

use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageFormat};
use isle_core::clipboard::content_hash;
use serde::{Deserialize, Serialize};

/// Pictures one request takes, at most (as the field takes, voice.js `MAX_IMAGES`).
pub const MAX_IMAGES: usize = 4;
/// Largest pasted picture accepted, in bytes of PNG (as the clipboard's, and voice.js `MAX_IMAGE_BYTES`).
const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
/// Largest pasted picture accepted, in pixels.
const MAX_IMAGE_PIXELS: u64 = 40_000_000;
/// The longest side a picture is sent at: the most Claude looks at (its high-resolution limit); a bigger one only
/// costs upload and is scaled down by the AI anyway.
const SENT_EDGE: u32 = 2576;
/// The largest PNG sent: 5 MB once base64-encoded, the strictest per-image limit Claude documents (on Amazon Bedrock;
/// its own API takes 10 MB).
const SENT_BYTES: usize = 5_000_000 / 4 * 3;
/// The bubble's thumbnail: its 96×72 px frame (stylesheet.css `.isle-chat-image`) at 2×.
const THUMB: (u32, u32) = (192, 144);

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
    /// The pictures pasted with a request, as sent: absolute paths to PNGs in `ChatImages`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    /// Their thumbnails, in the same order, which the island draws.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thumbs: Vec<String>,
    /// A command that ran, or was asked for: the command and how it went (done, failed, denied, stopped).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub status: String,
    /// When, in milliseconds since 1970.
    pub at: i64,
}

impl Item {
    /// The user's words, typed or spoken, with the pictures pasted with them.
    pub fn said(text: &str, spoken: bool, images: &[Saved], at: i64) -> Self {
        let path = |path: &PathBuf| path.to_string_lossy().into_owned();
        Self {
            role: Role::User,
            text: text.to_owned(),
            spoken,
            images: images.iter().map(|saved| path(&saved.image)).collect(),
            thumbs: images.iter().map(|saved| path(&saved.thumb)).collect(),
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
            thumbs: Vec::new(),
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
            thumbs: Vec::new(),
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

/// A pasted picture as it will be sent, and its thumbnail, before it is saved.
pub struct Pasted {
    hash: String,
    png: Vec<u8>,
    thumb: Vec<u8>,
}

/// Reads the pictures pasted with one request: at most `MAX_IMAGES`, each a PNG within the limits, scaled to what
/// is sent. Blocks (decoding, scaling); nothing is saved yet.
pub fn prepare_images(images: &[Vec<u8>]) -> anyhow::Result<Vec<Pasted>> {
    anyhow::ensure!(
        images.len() <= MAX_IMAGES,
        "A request takes at most {MAX_IMAGES} pictures"
    );
    images.iter().map(|bytes| prepare_image(bytes)).collect()
}

fn prepare_image(bytes: &[u8]) -> anyhow::Result<Pasted> {
    anyhow::ensure!(!bytes.is_empty(), "The picture is empty");
    anyhow::ensure!(
        bytes.len() <= MAX_IMAGE_BYTES,
        "The picture is over {} MB",
        MAX_IMAGE_BYTES / 1024 / 1024
    );
    let unreadable = |_| anyhow::anyhow!("The picture isn’t a readable PNG");
    let (width, height) = image::ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png)
        .into_dimensions()
        .map_err(unreadable)?;
    let pixels = u64::from(width) * u64::from(height);
    anyhow::ensure!(
        pixels > 0 && pixels <= MAX_IMAGE_PIXELS,
        "A {width}×{height} picture is too large"
    );
    let image = image::load_from_memory_with_format(bytes, ImageFormat::Png).map_err(unreadable)?;
    let png = fit_for_sending(&image, bytes)?;
    let thumb = thumbnail(&image, bytes)?;
    Ok(Pasted {
        hash: content_hash(&png),
        png,
        thumb,
    })
}

/// The PNG to send: the pasted one when it is within `SENT_EDGE` and `SENT_BYTES`, else the picture scaled down
/// until it is.
fn fit_for_sending(image: &DynamicImage, pasted: &[u8]) -> anyhow::Result<Vec<u8>> {
    let longest = image.width().max(image.height());
    if longest <= SENT_EDGE && pasted.len() <= SENT_BYTES {
        return Ok(pasted.to_vec());
    }
    let mut edge = longest.min(SENT_EDGE);
    loop {
        let png = if edge == longest {
            encode(image)?
        } else {
            encode(&image.resize(edge, edge, FilterType::Triangle))?
        };
        // A picture of pure noise may never fit: by 512 px it is as small as is still worth sending.
        if png.len() <= SENT_BYTES || edge <= 512 {
            return Ok(png);
        }
        edge = edge * 3 / 4;
    }
}

/// The bubble's thumbnail: the picture's middle filling `THUMB`, never scaled up; a smaller one as it is.
fn thumbnail(image: &DynamicImage, pasted: &[u8]) -> anyhow::Result<Vec<u8>> {
    let (width, height) = image.dimensions();
    if width <= THUMB.0 && height <= THUMB.1 {
        return Ok(pasted.to_vec());
    }
    encode(&image.resize_to_fill(
        THUMB.0.min(width),
        THUMB.1.min(height),
        FilterType::Triangle,
    ))
}

fn encode(image: &DynamicImage) -> anyhow::Result<Vec<u8>> {
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png)?;
    Ok(bytes.into_inner())
}

/// A saved picture: the PNG sent and its thumbnail.
pub struct Saved {
    pub image: PathBuf,
    pub thumb: PathBuf,
}

/// Where pasted pictures live until no conversation refers to them (`~/.local/share/isle/chat-images`):
/// `<hash>.png`, as sent, and `<hash>.thumb.png`, the bubble's.
pub struct ChatImages {
    dir: PathBuf,
}

impl ChatImages {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn image(&self, hash: &str) -> PathBuf {
        self.dir.join(format!("{hash}.png"))
    }

    fn thumb(&self, hash: &str) -> PathBuf {
        self.dir.join(format!("{hash}.thumb.png"))
    }

    /// Saves the pictures of a request. Called once the conversation they join is the current one: `prune`
    /// keeps only what a conversation refers to.
    pub fn save(&self, pasted: &[Pasted]) -> std::io::Result<Vec<Saved>> {
        if !pasted.is_empty() {
            crate::store::create_private_dir(&self.dir)?;
        }
        pasted
            .iter()
            .map(|picture| {
                let saved = Saved {
                    image: self.image(&picture.hash),
                    thumb: self.thumb(&picture.hash),
                };
                crate::store::write_private(&saved.image, &picture.png)?;
                crate::store::write_private(&saved.thumb, &picture.thumb)?;
                Ok(saved)
            })
            .collect()
    }

    /// Deletes every picture `chats` do not refer to, with its thumbnail.
    pub fn prune(&self, chats: &[&Chat]) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let kept: HashSet<&str> = chats
            .iter()
            .flat_map(|chat| chat.items.iter())
            .flat_map(|item| item.images.iter().map(String::as_str))
            .collect();
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let image = match name.strip_suffix(".thumb.png") {
                Some(hash) => self.image(hash),
                None => path.clone(),
            };
            if !kept.contains(image.to_string_lossy().as_ref()) {
                std::fs::remove_file(&path).ok();
            }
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
        if key_begins(line) {
            // Whole on one line (in JSON, say), it ends there too.
            in_key = !key_ends(line);
            out.push_str("[private key hidden]\n");
            continue;
        }
        if in_key {
            in_key = !key_ends(line);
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

/// Whether a private key starts on `line`.
fn key_begins(line: &str) -> bool {
    line.contains("-----BEGIN") && line.contains("PRIVATE KEY")
}

/// Whether a private key ends on `line`.
fn key_ends(line: &str) -> bool {
    line.contains("-----END") && line.contains("PRIVATE KEY")
}

/// Whether `text` stops in the middle of a private key: what follows it is still secret.
pub fn in_private_key(text: &str) -> bool {
    text.lines().fold(false, |inside, line| {
        (inside || key_begins(line)) && !key_ends(line)
    })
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
    // Keys that announce themselves: GitHub, OpenAI, Anthropic, AWS, Slack. Also in `KEY=…`, JSON or a URL.
    let separator = |c: char| matches!(c, ' ' | '\t' | '=' | ':' | ',' | '"' | '\'' | '`');
    line.split_inclusive(separator)
        .map(|part| {
            let word = part.strip_suffix(separator).unwrap_or(part);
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
                format!("[hidden]{}", &part[word.len()..])
            } else {
                part.to_owned()
            }
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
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
        chat.push(Item::said("halo", false, &[], at(23, 9, 0)));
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
    fn hides_known_keys_wherever_a_word_starts() {
        let key = "sk-ant-api03-abcdefghijklmnop";
        for (line, masked) in [
            ("KEY={}", "KEY=[hidden]"),
            ("key:{} x", "key:[hidden] x"),
            ("{\"key\":\"{}\",\"n\":1}", "{\"key\":\"[hidden]\",\"n\":1}"),
            ("a\t{}\tb", "a\t[hidden]\tb"),
            ("'{}',b", "'[hidden]',b"),
        ] {
            assert_eq!(mask_secrets(&line.replace("{}", key)), masked);
        }
        let plain = "a  b\t\"c\": 'd', e=f ";
        assert_eq!(mask_secrets(plain), plain);
    }

    #[test]
    fn a_private_key_on_one_line_hides_only_that_line() {
        let text =
            "{\"k\": \"-----BEGIN PRIVATE KEY-----\\nAAAA\\n-----END PRIVATE KEY-----\"}\nnext";
        assert_eq!(mask_secrets(text), "[private key hidden]\nnext");
        assert!(!in_private_key(text));
        assert!(in_private_key("x\n-----BEGIN PRIVATE KEY-----\nAAAA"));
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
        let saved = Saved {
            image: "/tmp/a.png".into(),
            thumb: "/tmp/a.thumb.png".into(),
        };
        let item = Item::said("what is this?", false, &[saved], 42);
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["images"], serde_json::json!(["/tmp/a.png"]));
        assert_eq!(json["thumbs"], serde_json::json!(["/tmp/a.thumb.png"]));
        let plain = Item::said("hello", false, &[], 43);
        let plain_json = serde_json::to_value(&plain).unwrap();
        assert!(plain_json.get("images").is_none());
        assert!(plain_json.get("thumbs").is_none());
    }

    /// A `width`×`height` PNG: one colour, or noise that compresses badly.
    pub(crate) fn png(width: u32, height: u32, noisy: bool) -> Vec<u8> {
        let mut seed = 0x2545_f491_u32;
        let picture = image::RgbImage::from_fn(width, height, |_, _| {
            if !noisy {
                return image::Rgb([200, 40, 40]);
            }
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let [r, g, b, _] = seed.to_le_bytes();
            image::Rgb([r, g, b])
        });
        encode(&DynamicImage::ImageRgb8(picture)).unwrap()
    }

    fn size(png: &[u8]) -> (u32, u32) {
        image::load_from_memory(png).unwrap().dimensions()
    }

    #[test]
    fn a_request_takes_at_most_four_pictures() {
        let picture = png(4, 3, false);
        assert_eq!(prepare_images(&vec![picture.clone(); 4]).unwrap().len(), 4);
        let five = prepare_images(&vec![picture; 5]).err().unwrap();
        assert!(format!("{five}").contains("at most 4"), "{five}");
    }

    #[test]
    fn what_is_not_a_png_is_refused() {
        assert!(prepare_images(&[b"GIF89a".to_vec()]).is_err());
        assert!(prepare_images(&[Vec::new()]).is_err());
    }

    #[test]
    fn a_small_picture_goes_as_pasted() {
        let picture = png(800, 600, false);
        let pasted = prepare_images(std::slice::from_ref(&picture)).unwrap();
        assert_eq!(pasted[0].png, picture);
        assert_eq!(size(&pasted[0].thumb), THUMB);
    }

    #[test]
    fn a_screen_bigger_than_the_ai_reads_is_scaled_down() {
        let pasted = &prepare_images(&[png(2800, 1400, false)]).unwrap()[0];
        assert_eq!(size(&pasted.png), (2576, 1288));
        assert_eq!(size(&pasted.thumb), THUMB);
    }

    #[test]
    fn a_picture_too_heavy_to_send_shrinks_until_it_fits() {
        let picture = png(1280, 1080, true);
        assert!(picture.len() > SENT_BYTES, "{} bytes", picture.len());
        let pasted = &prepare_images(&[picture]).unwrap()[0];
        assert!(pasted.png.len() <= SENT_BYTES, "{} bytes", pasted.png.len());
        assert_eq!(size(&pasted.png), (960, 810));
    }

    #[test]
    fn a_thin_strip_keeps_its_pixels_in_the_thumbnail() {
        let pasted = &prepare_images(&[png(1900, 50, false)]).unwrap()[0];
        assert_eq!(size(&pasted.thumb), (192, 50));
    }
}
