// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The clipboard history's rules on Windows that need no window. The history itself is isle-core's
//! (`ClipboardHistory`: what is kept, how many, pins), as isled keeps it on Linux; here are what GNOME's clipboard
//! and its cards decide (gnome-extension/src/clipboard.js, clipRules.js, pages/clips.js, format.js), isled's
//! thumbnails' shape (crates/isle-daemon/src/clipboard.rs's `ThumbPlan`), and Windows' own signs that a copy is
//! private.

use std::path::Path;

use isle_core::clipboard::{ClipItem, ClipboardHistory, MAX_PINNED};

/// Clipboard formats a program sets on a copy that must never be kept: a password manager's secret, as
/// `x-kde-passwordManagerHint` on Linux. Windows' own history leaves out copies with the first two, and older
/// programs mark theirs with the third.
pub const PRIVATE_FORMATS: [&str; 3] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "CanIncludeInClipboardHistory",
    "Clipboard Viewer Ignore",
];

/// Programs whose copies are never kept, by their file's name: the password managers on GNOME's list from the start
/// (`clipboard-ignored-apps`), as they are named on Windows.
pub fn default_ignored_apps() -> Vec<String> {
    [
        "KeePassXC.exe",
        "Bitwarden.exe",
        "1Password.exe",
        "Proton Pass.exe",
    ]
    .map(String::from)
    .to_vec()
}

/// Whether a copy from the program at `app` (its file's path) is left out by `ignored` (files' names, any case).
pub fn ignored(app: &str, ignored: &[String]) -> bool {
    let name = app.rsplit(['\\', '/']).next().unwrap_or(app);
    !name.is_empty() && ignored.iter().any(|other| other.eq_ignore_ascii_case(name))
}

/// A copy's words as a reminder's title: their first line with anything on it, without the spaces round it, at
/// most 120 characters (clips.js's "Add to Reminders"); nothing for words that are all blank.
pub fn reminder_title(words: &str) -> Option<String> {
    let line = words.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(line.chars().take(120).collect())
}

/// `ignored` with the program whose file is `name` on it too (once, whatever its letters' case).
pub fn ignore_too(ignored: &[String], name: &str) -> Vec<String> {
    let mut next = ignored.to_vec();
    let name = name.trim();
    if !name.is_empty() && !next.iter().any(|other| other.eq_ignore_ascii_case(name)) {
        next.push(name.to_owned());
    }
    next
}

/// The programs that copied lately, newest first, from the copies' programs' paths (newest copy first): each once
/// (whatever its letters' case), at most `most`; none unknown, on `ignored`, Isle itself (its file `own`), or
/// Windows' own shell (Start, the lock screen, a Store app's frame: no app of the user's; File Explorer is one).
pub fn recent_programs<'a>(
    copied: impl Iterator<Item = &'a str>,
    ignored: &[String],
    own: &str,
    most: usize,
) -> Vec<String> {
    let mut programs: Vec<String> = Vec::new();
    for path in copied {
        let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
        if programs.len() == most {
            break;
        }
        if file.trim().is_empty()
            || file.eq_ignore_ascii_case(own)
            || crate::apps::is_shell(file)
            || crate::apps::is_frame_host(file)
            || self::ignored(path, ignored)
            || programs.iter().any(|have| {
                have.rsplit(['\\', '/'])
                    .next()
                    .is_some_and(|have| have.eq_ignore_ascii_case(file))
            })
        {
            continue;
        }
        programs.push(path.to_owned());
    }
    programs
}

/// A password manager clears what it copied this soon after; the item then leaves the history too, unless pinned
/// (SECRET_CLEARED_MS).
pub const SECRET_CLEARED_MS: i64 = 90_000;

/// Whether text is only a picture's address, which yields to the picture copied with it (a browser's Copy Image).
pub fn only_address(text: &str) -> bool {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    ["http:", "https:", "data:", "file:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
        && !text.contains(char::is_whitespace)
}

/// Text worth keeping: not only spaces and nothing else (`text.replaceAll('\0', '').trim()`).
pub fn has_text(text: &str) -> bool {
    !text.replace('\0', "").trim().is_empty()
}

/// The history saved at `path` (none yet, an empty one), whether it may be saved there, and whether the pictures it
/// doesn't name may be tidied away. One that isn't a history is moved aside to `clipboard.json.corrupt` and the
/// history starts empty; while that is kept, no picture is tidied (they may be those it named). One there but
/// unreadable (held by another program) is neither saved over nor tidied after. More pinned than MAX_PINNED (a file
/// written by hand): the newest stay pinned, the rest are copies again, to be let go as any are.
pub fn load(path: &Path) -> (ClipboardHistory, bool, bool) {
    let aside = path.with_extension("json.corrupt");
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<ClipboardHistory>(&bytes) {
            Ok(mut history) => {
                let over: Vec<u64> = history
                    .items()
                    .iter()
                    .filter(|item| item.pinned)
                    .skip(MAX_PINNED)
                    .map(|item| item.id)
                    .collect();
                for id in over {
                    let _ = history.set_pinned(id, false);
                }
                (history, true, !aside.exists())
            }
            Err(_) => {
                crate::report::trouble(UNREAD);
                (
                    ClipboardHistory::default(),
                    std::fs::rename(path, aside).is_ok(),
                    false,
                )
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            (ClipboardHistory::default(), true, !aside.exists())
        }
        Err(_) => {
            crate::report::trouble(UNREAD);
            (ClipboardHistory::default(), false, false)
        }
    }
}

/// The bug report's line for a start that could not read the history (not for later starts that read it, while one
/// set aside before is kept).
const UNREAD: &str =
    "The clipboard history couldn\u{2019}t be read; its pictures are kept as they are";

/// The history as saved: JSON, as isled's store keeps it.
pub fn to_json(history: &ClipboardHistory) -> Option<String> {
    serde_json::to_string(history).ok()
}

/// Every item, pinned first, then the rest newest first (as isled sends them).
pub fn ordered(items: &[ClipItem]) -> Vec<&ClipItem> {
    items
        .iter()
        .filter(|item| item.pinned)
        .chain(items.iter().filter(|item| !item.pinned))
        .collect()
}

/// At most this many cards (isled keeps 20 recent items and up to 10 pinned ones: MAX_CARDS).
pub const MAX_CARDS: usize = 30;

/// "now", "5m", "2h", within the week its day ("Mon"), older the date ("12 Oct") (format.js's `ago`); `day` is the
/// copy's local weekday (0 Sunday), day of the month and month (1..12).
pub fn ago(at_ms: i64, now_ms: i64, day: (u32, u32, u32)) -> String {
    const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let minutes = (now_ms - at_ms).div_euclid(60_000);
    if minutes < 1 {
        "now".into()
    } else if minutes < 60 {
        format!("{minutes}m")
    } else if minutes < 24 * 60 {
        format!("{}h", minutes / 60)
    } else if minutes < 6 * 24 * 60 {
        WEEKDAYS[(day.0 % 7) as usize].into()
    } else {
        format!("{} {}", day.1, MONTHS[(day.2.clamp(1, 12) - 1) as usize])
    }
}

/// Days since 1970-01-01 of a date (proleptic Gregorian).
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let month = i64::from(month);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The weekday (0 Sunday), day of the month and month (1..12) of a time `ms` after 1970 began, as read where it was.
pub fn civil(ms: i64) -> (u32, u32, u32) {
    let days = ms.div_euclid(86_400_000);
    let weekday = (days + 4).rem_euclid(7) as u32;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (weekday, day, month)
}

/// Whether text looks like code: braces or a semicolon at a line's end, arrows, tags, indents, or a keyword
/// (clips.js's CODE_PATTERN).
pub fn is_code(text: &str) -> bool {
    text.contains("=>")
        || text.lines().any(|line| {
            line.trim_end().ends_with(['{', '}', ';'])
                || indented(line)
                || has_tag(line)
                || has_keyword(line)
        })
}

/// Two spaces or more, then something (`^\s{2,}\S`).
fn indented(line: &str) -> bool {
    let rest = line.trim_start();
    !rest.is_empty() && line.len() - rest.len() >= 2
}

/// `<tag>` or `</tag>`: a letter, then letters, digits, `_` or `-`.
fn has_tag(line: &str) -> bool {
    let bytes = line.as_bytes();
    (0..bytes.len()).any(|start| {
        if bytes[start] != b'<' {
            return false;
        }
        let mut i = start + 1;
        if bytes.get(i) == Some(&b'/') {
            i += 1;
        }
        if !bytes.get(i).is_some_and(u8::is_ascii_lowercase) {
            return false;
        }
        i += 1;
        while bytes
            .get(i)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
        {
            i += 1;
        }
        bytes.get(i) == Some(&b'>')
    })
}

/// One of the keywords, as a whole word.
fn has_keyword(line: &str) -> bool {
    line.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|word| ["function", "const", "def", "class", "import", "return"].contains(&word))
}

/// A text card's words: code as it is but a blank first line; else its runs of spaces and lines as one space; at
/// most 160 characters (clips.js).
pub fn card_text(preview: &str) -> (String, bool) {
    let code = is_code(preview);
    let shown = if code {
        // Leading blank lines waste the card (`/^\s*\n/`).
        match preview.find('\n') {
            Some(end) if preview[..end].trim().is_empty() => preview[end + 1..].to_owned(),
            _ => preview.to_owned(),
        }
    } else {
        preview.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    (shown.chars().take(160).collect(), code)
}

/// A link card is drawn from at most this many characters of its address: more than its lines show. A line too long
/// is cut by laying it out again and again, each time half as much shorter, and a link may be half a megabyte.
const CARD_LINK_CHARS: usize = 1000;

/// What a link card is drawn from: the address without the spaces round it, at most CARD_LINK_CHARS.
pub fn card_link(text: &str) -> &str {
    let text = text.trim();
    text.char_indices()
        .nth(CARD_LINK_CHARS)
        .map_or(text, |(end, _)| &text[..end])
}

/// A link card's site name: the address's host; the whole address if it has none.
pub fn host_of(url: &str) -> String {
    let url = url.trim();
    let Some((_, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = if host.starts_with('[') {
        host.split_inclusive(']').next().unwrap_or(host)
    } else {
        host.split(':').next().unwrap_or(host)
    };
    if host.is_empty() {
        url.to_owned()
    } else {
        host.to_owned()
    }
}

/// A link card's address, without its `http://` or `https://`.
pub fn without_scheme(url: &str) -> &str {
    let lower = url.to_ascii_lowercase();
    for scheme in ["https://", "http://"] {
        if lower.starts_with(scheme) {
            return &url[scheme.len()..];
        }
    }
    url
}

/// The thumbnail's size: the card's picture (136 CSS px wide, about 105 tall) at twice its pixels (THUMB_WIDTH,
/// THUMB_HEIGHT in isled's clipboard.rs).
pub const THUMB: (u32, u32) = (272, 216);

/// What of an image becomes its thumbnail, as isled makes it: its middle cut to the card's shape and scaled to
/// `THUMB`, or, for an image too small or thin to fill that, its middle at its own pixels (isled's `ThumbPlan`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThumbPlan {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// Whether the cut is scaled to the full thumbnail size.
    pub scaled: bool,
}

impl ThumbPlan {
    pub fn new(width: u32, height: u32) -> Self {
        let (tw, th) = THUMB;
        let (cut_width, cut_height, scaled) = if width >= tw && height >= th {
            // Wider than the card: all its height; else all its width.
            let (w, h) = (u64::from(width), u64::from(height));
            let (tw, th) = (u64::from(tw), u64::from(th));
            if w * th > h * tw {
                (((h * tw + th / 2) / th).min(w) as u32, height, true)
            } else {
                (width, ((w * th + tw / 2) / tw).min(h) as u32, true)
            }
        } else {
            (width.min(tw), height.min(th), false)
        };
        Self {
            x: (width - cut_width) / 2,
            y: (height - cut_height) / 2,
            width: cut_width,
            height: cut_height,
            scaled,
        }
    }

    /// The thumbnail's size in pixels.
    pub fn size(&self) -> (u32, u32) {
        if self.scaled {
            THUMB
        } else {
            (self.width, self.height)
        }
    }
}

/// The card's picture in CSS px (clipRules.js's CARD_PICTURE); thumbnails are made at twice that.
pub const CARD_PICTURE: (f64, f64) = (136.0, 108.0);

/// How a `width`×`height` thumbnail shows on a card at `density` screen pixels per CSS px (clipRules.js's
/// `thumbSize`): `None` to cover the card, when it has the pixels for that; else its size in CSS px, one of its
/// pixels per screen pixel, never blown up (past 2× shown as at 2×).
pub fn thumb_size(width: u32, height: u32, density: f64) -> Option<(f64, f64)> {
    if width == 0 || height == 0 {
        return None;
    }
    let (w, h) = (f64::from(width), f64::from(height));
    let scale = density.clamp(1.0, 2.0);
    let cover = (CARD_PICTURE.0 / w).max(CARD_PICTURE.1 / h);
    if cover * scale <= 1.0 + 1e-6 {
        return None;
    }
    Some((w / scale, h / scale))
}

/// The name a clipboard picture put on the Files tab takes: "Clipboard image 2026-11-26 at 14.05.09.png", " 2",
/// " 3"… when one of that second is there (clips.js's `_shelveImage`); `stamp` is (year, month, day, hour, minute,
/// second).
pub fn shelved_name(stamp: (u32, u32, u32, u32, u32, u32), n: usize) -> String {
    let (year, month, day, hour, minute, second) = stamp;
    let more = if n > 1 {
        format!(" {n}")
    } else {
        String::new()
    };
    format!(
        "Clipboard image {year:04}-{month:02}-{day:02} at {hour:02}.{minute:02}.{second:02}{more}.png"
    )
}

#[cfg(test)]
mod tests {
    use isle_core::clipboard::Clip;

    use super::*;

    #[test]
    fn a_history_not_read_whole_is_kept_and_no_picture_is_tidied() {
        let dir =
            std::env::temp_dir().join(format!("isle-windows-clips-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clipboard.json");
        let flags = |(history, may_save, may_tidy): (ClipboardHistory, bool, bool)| {
            assert!(history.items().is_empty());
            (may_save, may_tidy)
        };
        assert_eq!(flags(load(&path)), (true, true));
        let cut = r#"{"items":[{"pinned":true"#;
        std::fs::write(&path, cut).unwrap();
        assert_eq!(flags(load(&path)), (true, false));
        assert_eq!(
            std::fs::read_to_string(path.with_extension("json.corrupt")).unwrap(),
            cut
        );
        assert!(
            crate::report::troubles()
                .iter()
                .any(|line| line.contains(UNREAD))
        );
        // A history saved since: still no picture tidied while the one set aside is kept, and the report does not
        // say again that it could not be read.
        std::fs::write(&path, to_json(&ClipboardHistory::default()).unwrap()).unwrap();
        let before = crate::report::troubles();
        assert_eq!(flags(load(&path)), (true, false));
        assert_eq!(crate::report::troubles(), before);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
            if std::fs::read(&path).is_err() {
                assert_eq!(flags(load(&path)), (false, false));
            }
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_history_with_more_pinned_than_kept_loads_with_the_newest_pinned() {
        use isle_core::clipboard::MAX_UNPINNED;
        let dir =
            std::env::temp_dir().join(format!("isle-windows-clips-pins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clipboard.json");
        // Written by hand, or by an Isle before the cap: 35 pinned, the newest first; the oldest shows the same
        // picture as the newest, which stays.
        let items: Vec<serde_json::Value> = (0..35)
            .map(|n| {
                let hash = if n == 0 || n == 34 {
                    "same".to_owned()
                } else {
                    format!("picture {n}")
                };
                serde_json::json!({"id": 35 - n, "app_id": "", "at_ms": 35 - n, "pinned": true,
                    "clip": {"kind": "image", "hash": hash, "width": 1, "height": 1}})
            })
            .collect();
        let json = serde_json::json!({"items": items, "next_id": 35});
        std::fs::write(&path, json.to_string()).unwrap();
        let (mut loaded, _, _) = load(&path);
        let pinned: Vec<bool> = loaded.items().iter().map(|item| item.pinned).collect();
        assert_eq!(pinned[..MAX_PINNED], [true; MAX_PINNED]);
        assert!(pinned[MAX_PINNED..].iter().all(|pinned| !pinned));
        // The rest are copies again, the oldest of them let go as any are; a picture still shown stays on disk.
        let gone = loaded.prune();
        assert_eq!(loaded.items().len(), MAX_PINNED + MAX_UNPINNED);
        assert_eq!(gone.len(), 35 - MAX_PINNED - MAX_UNPINNED - 1);
        assert!(!gone.contains(&"same".to_owned()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ages_read_as_gnome_writes_them() {
        let now = 10 * 24 * 3_600_000;
        let day = (1, 12, 10);
        assert_eq!(ago(now - 30_000, now, day), "now");
        assert_eq!(ago(now - 5 * 60_000, now, day), "5m");
        assert_eq!(ago(now - 3 * 3_600_000, now, day), "3h");
        assert_eq!(ago(now - 2 * 24 * 3_600_000, now, day), "Mon");
        assert_eq!(ago(now - 8 * 24 * 3_600_000, now, day), "12 Oct");
    }

    #[test]
    fn dates_from_times() {
        // Thursday 26 November 2026.
        let ms = days_from_civil(2026, 11, 26) * 86_400_000 + 13 * 3_600_000;
        assert_eq!(civil(ms), (4, 26, 11));
        assert_eq!(civil(0), (4, 1, 1));
        assert_eq!(civil(days_from_civil(2024, 2, 29) * 86_400_000), (4, 29, 2));
    }

    #[test]
    fn code_is_told_from_prose() {
        assert!(is_code("fn main() {\n    println!();\n}"));
        assert!(is_code("const x = 1"));
        assert!(is_code("a => b"));
        assert!(is_code("<div>hi</div>"));
        assert!(is_code("  indented"));
        assert!(!is_code("Meet at noon; bring the slides"));
        assert!(!is_code("The constant gardener"));
        assert!(!is_code("a < b and c > d"));
    }

    #[test]
    fn a_card_shows_its_text_tidily() {
        assert_eq!(card_text(" two   words \n here ").0, "two words here");
        let (code, is) = card_text("  \nlet x = 1;\n  y();");
        assert!(is);
        assert_eq!(code, "let x = 1;\n  y();");
        assert_eq!(card_text(&"x".repeat(400)).0.chars().count(), 160);
    }

    #[test]
    fn links_show_their_site() {
        assert_eq!(host_of("https://user@example.org:8080/a?b"), "example.org");
        assert_eq!(host_of("http://[::1]:80/x"), "[::1]");
        assert_eq!(host_of("not a link"), "not a link");
        assert_eq!(without_scheme("HTTPS://example.org/a"), "example.org/a");
        assert_eq!(without_scheme("ftp://x"), "ftp://x");
    }

    #[test]
    fn a_link_card_lays_out_no_more_than_it_can_show() {
        assert_eq!(
            card_link(" https://example.org/a "),
            "https://example.org/a"
        );
        // As long a link as the history keeps: no space in it, so all of it would be the card's host.
        let huge = format!(
            "https://{}",
            "\u{e9}x".repeat(isle_core::clipboard::MAX_TEXT_BYTES / 4)
        );
        let link = isle_core::clipboard::Clip::from_text(&huge).unwrap();
        let shown = card_link(link.text().unwrap());
        assert_eq!(shown.chars().count(), CARD_LINK_CHARS);
        assert!(huge.starts_with(shown));
        assert!(host_of(shown).chars().count() < CARD_LINK_CHARS);
    }

    #[test]
    fn thumbnails_are_cut_as_isled_cuts_them() {
        let plan = |w, h| {
            let p = ThumbPlan::new(w, h);
            (p.x, p.y, p.width, p.height, p.size())
        };
        assert_eq!(plan(1920, 1080), (280, 0, 1360, 1080, (272, 216)));
        assert_eq!(plan(417, 290), (26, 0, 365, 290, (272, 216)));
        assert_eq!(plan(1913, 56), (820, 0, 272, 56, (272, 56)));
        assert_eq!(plan(100, 2000), (0, 892, 100, 216, (100, 216)));
        assert_eq!(plan(600, 3000), (0, 1262, 600, 476, (272, 216)));
        assert_eq!(plan(32, 32), (0, 0, 32, 32, (32, 32)));
    }

    #[test]
    fn thumbnails_cover_the_card_only_with_the_pixels_for_it() {
        assert_eq!(thumb_size(272, 216, 2.0), None);
        assert_eq!(thumb_size(272, 216, 1.0), None);
        assert_eq!(thumb_size(272, 56, 1.0), Some((272.0, 56.0)));
        assert_eq!(thumb_size(272, 56, 2.0), Some((136.0, 28.0)));
        assert_eq!(thumb_size(32, 32, 3.0), Some((16.0, 16.0)));
        assert_eq!(thumb_size(0, 10, 1.0), None);
    }

    #[test]
    fn private_copies_and_their_programs_are_left_out() {
        let list = default_ignored_apps();
        assert!(ignored(r"C:\Program Files\KeePassXC\keepassxc.exe", &list));
        assert!(!ignored(r"C:\Windows\notepad.exe", &list));
        assert!(!ignored("", &list));
        let more = ignore_too(&list, "notepad.EXE");
        assert!(ignored(r"C:\Windows\notepad.exe", &more));
        assert_eq!(ignore_too(&more, "Notepad.exe"), more);
        assert_eq!(ignore_too(&more, "  "), more);
        assert_eq!(
            reminder_title("\n   \n  Call the bank  \nthen lunch").as_deref(),
            Some("Call the bank")
        );
        assert_eq!(reminder_title(" \n\t"), None);
        assert_eq!(reminder_title(&"x".repeat(300)).unwrap().len(), 120);
        let copied = [
            r"C:\Windows\notepad.exe",
            "",
            r"C:\Tools\NOTEPAD.EXE",
            r"C:\Program Files\KeePassXC\keepassxc.exe",
            r"C:\Apps\code.exe",
            r"C:\Program Files\Isle\isle.exe",
            r"C:\Windows\explorer.exe",
            r"C:\Windows\System32\ApplicationFrameHost.exe",
            r"C:\Apps\word.exe",
        ];
        assert_eq!(
            recent_programs(copied.into_iter(), &list, "Isle.exe", 4),
            [
                r"C:\Windows\notepad.exe",
                r"C:\Apps\code.exe",
                r"C:\Windows\explorer.exe",
                r"C:\Apps\word.exe"
            ]
        );
        assert!(only_address("https://example.org/cat.png"));
        assert!(!only_address("see https://example.org"));
        assert!(!has_text(" \0\n"));
    }

    #[test]
    fn pinned_first_then_newest() {
        let mut history = ClipboardHistory::default();
        let a = history.add(Clip::from_text("a").unwrap(), "", 1).id;
        history.add(Clip::from_text("b").unwrap(), "", 2);
        history.set_pinned(a, true).unwrap();
        let order: Vec<u64> = ordered(history.items()).iter().map(|i| i.id).collect();
        assert_eq!(order[0], a);
        assert_eq!(
            shelved_name((2026, 11, 26, 9, 5, 7), 2),
            "Clipboard image 2026-11-26 at 09.05.07 2.png"
        );
    }
}
