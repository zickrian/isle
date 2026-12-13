// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What Settings' About page says of updates on Windows (prefs.js's `updateRows`): where updating stands, when
//! GitHub last answered, and why an update did not go in, in plain words. `win/updates.rs` does the work and
//! `package.rs` has its rules; here are only the words, platform-free and tested on Linux.

/// Why an update did not go in, as Settings says it (prefs.js's `updateFailure`, for what can go wrong on Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// GitHub did not answer, or the download stopped.
    Network,
    /// The release has no checksum yet: its files are still being uploaded.
    NotUploaded,
    /// What came is not what was published (its SHA-256 differs), twice.
    Damaged,
    /// Not signed by the publisher this Isle is signed by.
    Unsigned,
    /// The download could not be written (the disk full, the folder locked).
    Disk,
    /// The setup would not start, or ended without putting the new version in place.
    Setup,
}

impl Why {
    pub fn words(self) -> &'static str {
        match self {
            Why::Network => {
                "Isle couldn\u{2019}t reach GitHub. Check the internet connection, then try again"
            }
            Why::NotUploaded => "That version isn\u{2019}t all on GitHub yet. Try again in a while",
            Why::Damaged => "The download didn\u{2019}t come through whole. Try again",
            Why::Unsigned => {
                "The download isn\u{2019}t signed by Isle\u{2019}s publisher. Nothing was installed"
            }
            Why::Disk => "Isle couldn\u{2019}t save the download. Free some space, then try again",
            Why::Setup => "The setup stopped before it finished. Nothing was changed; try again",
        }
    }
}

/// Where updating stands, for Settings' About page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Updating {
    /// Nothing newer is known.
    #[default]
    Current,
    Out(String),
    Downloading(String),
    Failed(String, Why),
}

/// What Settings knows about updates beyond the switch: where updating stands, whether Isle is asking GitHub now,
/// when GitHub last answered (seconds since 1970, 0 for never), whether its last look reached it, and whether
/// GitHub turned it away for its limit (`limited`: until when, 0 when it didn't say).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateNote {
    pub updating: Updating,
    pub looking: bool,
    pub at: u64,
    pub unreached: bool,
    pub limited: Option<u64>,
}

/// Whether GitHub turned a request away for its rate limit (403 or 429 with `x-ratelimit-remaining` 0, as its API
/// answers 60 unsigned requests an hour from one address): until when (`x-ratelimit-reset`, seconds since 1970),
/// 0 when it didn't say. Any other failure is not a limit.
pub fn rate_limited(status: u16, remaining: Option<&str>, reset: Option<&str>) -> Option<u64> {
    let spent = remaining.is_some_and(|left| left.trim() == "0");
    (matches!(status, 403 | 429) && spent)
        .then(|| reset.and_then(|at| at.trim().parse().ok()).unwrap_or(0))
}

/// The About page's line for a look GitHub turned away for its limit (`until`, 0 when it didn't say), at `now`.
fn limited_words(until: u64, now: u64) -> String {
    let wait = match until.saturating_sub(now).div_ceil(60) {
        _ if until == 0 => "in an hour".to_owned(),
        0 => "now".to_owned(),
        1 => "in a minute".to_owned(),
        minutes => format!("in {minutes} minutes"),
    };
    format!(
        "GitHub limits how often it is asked from one network, and this one reached it. Try again {wait}"
    )
}

/// The About page's update row (prefs.js's `updateRows`): its title, the line under it and its button's word, if
/// it has one. `on` is whether Isle looks for new versions; `now` and `offset` (how far the clock here is ahead of
/// UTC) in seconds.
pub fn update_row(
    note: &UpdateNote,
    on: bool,
    now: u64,
    offset: i64,
) -> (String, String, Option<&'static str>) {
    match &note.updating {
        Updating::Downloading(version) => (
            format!("Updating to Isle {version}\u{2026}"),
            "Downloading and installing; Settings can be closed".into(),
            None,
        ),
        Updating::Failed(version, why) => (
            format!("Couldn\u{2019}t update to Isle {version}"),
            why.words().into(),
            Some("Try again"),
        ),
        // An offer stays with the switch off: it was found, and Update still works.
        Updating::Out(version) => (
            format!("Isle {version} is out"),
            "Your reminders, events and settings stay".into(),
            Some("Update"),
        ),
        Updating::Current if note.looking => (
            "Looking for a new version\u{2026}".into(),
            "Asking GitHub".into(),
            None,
        ),
        Updating::Current if note.unreached && note.limited.is_some() => (
            "Couldn\u{2019}t look for a new version".into(),
            limited_words(note.limited.unwrap_or(0), now),
            Some("Check now"),
        ),
        Updating::Current if note.unreached => (
            "Couldn\u{2019}t look for a new version".into(),
            Why::Network.words().into(),
            Some("Check now"),
        ),
        Updating::Current if note.at == 0 => (
            "Not checked yet".into(),
            if on {
                "Isle asks GitHub once a day".into()
            } else {
                "Isle isn\u{2019}t looking for new versions on its own".into()
            },
            Some("Check now"),
        ),
        Updating::Current => (
            "You\u{2019}re up to date".into(),
            format!(
                "Checked {}{}",
                checked_when(note.at, now, offset),
                if on {
                    ""
                } else {
                    "; Isle isn\u{2019}t looking on its own"
                }
            ),
            Some("Check now"),
        ),
    }
}

/// "today", "yesterday", or the day ("27 Nov") GitHub last answered, by the clock here (prefs.js's
/// `checkedWhen`).
fn checked_when(at: u64, now: u64, offset: i64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let local = |secs: u64| (secs as i64).saturating_add(offset);
    let day = |secs: u64| local(secs).div_euclid(86_400);
    match day(now) - day(at) {
        days if days <= 0 => "today".into(),
        1 => "yesterday".into(),
        _ => {
            let (_, day, month) = crate::clips::civil(local(at).saturating_mul(1000));
            format!("{day} {}", MONTHS[(month.clamp(1, 12) - 1) as usize])
        }
    }
}

/// How soon "Check now" may ask GitHub again (it allows 60 looks an hour from one address, shared with everything
/// else there): within it, Settings says what the last look found.
pub const LOOK_NOW_EVERY: u64 = 60;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_spent_limit_is_a_rate_limit() {
        assert_eq!(
            rate_limited(403, Some("0"), Some("1795957200")),
            Some(1_795_957_200)
        );
        assert_eq!(rate_limited(429, Some("0"), None), Some(0));
        // A 403 with requests left (a blocked token, a forbidden repository), or none said: not the limit.
        assert_eq!(rate_limited(403, Some("12"), Some("1795957200")), None);
        assert_eq!(rate_limited(403, None, None), None);
        assert_eq!(rate_limited(500, Some("0"), Some("1")), None);
    }

    #[test]
    fn settings_says_where_updating_stands() {
        // 2026-11-29 12:00 UTC; the clock here seven hours ahead.
        let now = 1_795_953_600;
        let offset = 7 * 3600;
        let row = |note: &UpdateNote, on| update_row(note, on, now, offset);
        let mut note = UpdateNote::default();
        assert_eq!(row(&note, true).0, "Not checked yet");
        assert_eq!(row(&note, true).2, Some("Check now"));
        note.at = now - 3600;
        assert_eq!(
            row(&note, true),
            (
                "You\u{2019}re up to date".into(),
                "Checked today".into(),
                Some("Check now")
            )
        );
        // 18:00 here the day before.
        note.at = now - 25 * 3600;
        assert_eq!(row(&note, true).1, "Checked yesterday");
        note.at = now - 10 * 86_400;
        assert_eq!(row(&note, true).1, "Checked 19 Nov");
        assert!(row(&note, false).1.ends_with("looking on its own"));
        note.unreached = true;
        assert_eq!(row(&note, true).0, "Couldn\u{2019}t look for a new version");
        assert!(row(&note, true).1.contains("internet connection"));
        // Turned away for GitHub's limit: said so, with when to try again, not the internet connection.
        note.limited = Some(now + 23 * 60 - 10);
        let (title, why, button) = row(&note, true);
        assert_eq!(title, "Couldn\u{2019}t look for a new version");
        assert!(why.starts_with("GitHub limits how often"), "{why}");
        assert!(why.ends_with("Try again in 23 minutes"), "{why}");
        assert_eq!(button, Some("Check now"));
        note.limited = Some(0);
        assert!(row(&note, true).1.ends_with("in an hour"));
        note.limited = Some(now - 5);
        assert!(row(&note, true).1.ends_with("Try again now"));
        note.limited = None;
        note.looking = true;
        assert_eq!(row(&note, true).2, None);
        note.updating = Updating::Out("1.9.0".into());
        assert_eq!(
            (row(&note, true).0.as_str(), row(&note, true).2),
            ("Isle 1.9.0 is out", Some("Update"))
        );
        note.updating = Updating::Downloading("1.9.0".into());
        assert_eq!(row(&note, true).2, None);
        note.updating = Updating::Failed("1.9.0".into(), Why::Damaged);
        let (title, why, button) = row(&note, true);
        assert_eq!(title, "Couldn\u{2019}t update to Isle 1.9.0");
        assert!(why.starts_with("The download didn"));
        assert_eq!(button, Some("Try again"));
    }
}
