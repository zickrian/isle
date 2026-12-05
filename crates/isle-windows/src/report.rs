// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Settings' "Copy a bug report" (isled's `--report` on Linux): what helps find a problem on someone else's
//! computer, as a few lines of text to paste into an issue. Only what describes the computer and how Isle is set:
//! Isle's version and build, Windows' build, the displays, the graphics card, Windows' own preferences that change
//! how Isle draws, which AIs are installed, and Isle's settings that change what it does. Nothing of the user's:
//! no names of files, no clipboard, no notification, reminder or event, no conversation, not which AI is signed in,
//! and the user's folder and name are taken out of whatever text Windows hands over (`scrub`). Platform-free: the
//! facts are gathered by `win/report.rs`.

use crate::package::Status;
use crate::settings::{AutoHide, Look, Monitor, Settings, Shape};

/// Where a report is pasted.
pub const ISSUES: &str = "https://github.com/zickrian/isle/issues/new";

/// A display: its size in its own pixels, Windows' scale for it in percent, how often it is drawn a second (0 if
/// Windows doesn't say), and whether it is the main one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display {
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    pub hz: u32,
    pub main: bool,
}

/// What Windows and Isle say of themselves.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub version: &'static str,
    /// Where Isle stands with its package identity (a signed build's alone has one).
    pub identity: Option<Status>,
    /// Windows' release ("25H2") and build ("26200.7171"), as it names them.
    pub release: String,
    pub build: String,
    pub displays: Vec<Display>,
    /// The graphics card Isle draws with, as its driver names it, and whether that is Windows' software renderer.
    pub graphics: String,
    pub software: bool,
    /// Whether Windows gave Isle its blur for Glass at all (`None` on the software renderer, which has none to
    /// give), and whether it blurs behind the island now.
    pub blur: Option<bool>,
    pub blurring: bool,
    /// Windows' preferences: dark mode for apps, animation effects, transparency effects, a contrast theme.
    pub dark: bool,
    pub animations: bool,
    pub transparency: bool,
    pub contrast: bool,
    /// The AIs installed, by name.
    pub ais: Vec<&'static str>,
    /// Isle's own memory (private, megabytes) and how long it has run (seconds).
    pub memory_mb: f64,
    pub running_s: u64,
    /// Where updating stands, in Settings' own words.
    pub update: String,
    /// What went wrong in this run (`troubles`), and the error the last run that ended on one ended on.
    pub troubles: Vec<String>,
    pub stopped: String,
    /// The user's folder and name, taken out of the text.
    pub profile: String,
    pub user: String,
}

/// How many of the latest troubles a report tells: enough to see a pattern, too few to matter in memory.
const TROUBLES: usize = 8;

/// Something that went wrong in this run, as it went (`trouble`): when, what, and how often in a row.
struct Trouble {
    at: std::time::Instant,
    what: String,
    times: u32,
}

static TROUBLE: std::sync::Mutex<std::collections::VecDeque<Trouble>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

/// Notes that something went wrong (a file not written, the graphics device lost, an update not installed), for
/// the next bug report: kept in memory only, the latest few; the same again counted rather than kept twice.
/// Plain words of Isle's own, never something the user typed or copied.
pub fn trouble(what: &str) {
    add(
        &mut TROUBLE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        what,
    );
}

/// `what` noted in `troubles` (`trouble`'s list, or a test's own).
fn add(troubles: &mut std::collections::VecDeque<Trouble>, what: &str) {
    let now = std::time::Instant::now();
    if let Some(last) = troubles.back_mut().filter(|last| last.what == what) {
        last.at = now;
        last.times += 1;
        return;
    }
    if troubles.len() == TROUBLES {
        troubles.pop_front();
    }
    troubles.push_back(Trouble {
        at: now,
        what: what.to_owned(),
        times: 1,
    });
}

/// A part of Isle (the thread named `part`) stopped on an error, `line` (what and where in Isle's code), while Isle
/// went on: noted as a trouble, never as the error a run ended on.
pub fn part_stopped(part: Option<&str>, line: &str) {
    trouble(&format!(
        "{} stopped: {line}",
        part.unwrap_or("A part of Isle")
    ));
}

/// Runs `clear` if the thread it lives on unwinds from a panic: a worker's "one at a time" mark cleared, so what it
/// did can be started again rather than wait for a thread that is gone.
pub struct OnPanic<F: FnMut()>(pub F);

impl<F: FnMut()> Drop for OnPanic<F> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            (self.0)();
        }
    }
}

/// A file of Isle's at `path` that couldn't be read as it started, by its name alone (its folder is the user's).
pub fn unreadable(path: &std::path::Path) {
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    trouble(&format!(
        "{name} couldn\u{2019}t be read; Isle started without it"
    ));
}

/// The troubles noted, oldest first: "12 min ago: The settings couldn't be saved (3 times)".
pub fn troubles() -> Vec<String> {
    told(
        &TROUBLE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

/// `troubles` as `troubles` tells them.
fn told(troubles: &std::collections::VecDeque<Trouble>) -> Vec<String> {
    troubles
        .iter()
        .map(|trouble| {
            let ago = match lasted(trouble.at.elapsed().as_secs()) {
                under if under.starts_with("under") => "just now".to_owned(),
                ago => format!("{ago} ago"),
            };
            let times = if trouble.times > 1 {
                format!(" ({} times)", trouble.times)
            } else {
                String::new()
            };
            format!("{ago}: {}{times}", trouble.what)
        })
        .collect()
}

/// `text` without the user's folder (as `%USERPROFILE%`) and name (as `%USERNAME%`), whatever their letters' case.
/// A name shorter than three letters is left: it would be found inside other words.
pub fn scrub(text: &str, profile: &str, user: &str) -> String {
    let without = |text: &str, what: &str, with: &str| {
        if what.is_empty() {
            return text.to_owned();
        }
        let (lower, what) = (text.to_lowercase(), what.to_lowercase());
        // Lower-casing may change a letter's length: then nothing is found by place, and the text is left out.
        if lower.len() != text.len() {
            return if lower.contains(&what) {
                with.to_owned()
            } else {
                text.to_owned()
            };
        }
        let mut out = String::with_capacity(text.len());
        let mut from = 0;
        while let Some(at) = lower[from..].find(&what) {
            out.push_str(&text[from..from + at]);
            out.push_str(with);
            from += at + what.len();
        }
        out.push_str(&text[from..]);
        out
    };
    let text = without(text, profile.trim_end_matches(['\\', '/']), "%USERPROFILE%");
    if user.chars().count() < 3 {
        return text;
    }
    without(&text, user, "%USERNAME%")
}

/// "3 h 12 min", "12 min", "under a minute".
fn lasted(seconds: u64) -> String {
    match (seconds / 3600, seconds / 60 % 60) {
        (0, 0) => "under a minute".into(),
        (0, minutes) => format!("{minutes} min"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

fn on(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// The report: a line for each thing, in the order a reader asks for them.
pub fn text(facts: &Facts, settings: &Settings) -> String {
    let clean = |text: &str| scrub(text, &facts.profile, &facts.user);
    let build = match facts.identity {
        Some(Status::Present) => "signed, with its package identity",
        Some(Status::Unsigned) => "not signed",
        Some(Status::Refused) => "signed, Windows gave it no package identity",
        Some(Status::NotInstalled) => "not installed by its setup",
        None => "build unknown",
    };
    let displays: Vec<String> = facts
        .displays
        .iter()
        .map(|d| {
            let hz = if d.hz > 1 {
                format!(", {} Hz", d.hz)
            } else {
                String::new()
            };
            format!(
                "{}\u{d7}{} at {}%{hz}{}",
                d.width,
                d.height,
                d.scale,
                if d.main && facts.displays.len() > 1 {
                    " (main)"
                } else {
                    ""
                }
            )
        })
        .collect();
    let island = [
        match settings.look {
            Look::Black => "black".to_owned(),
            Look::Glass => format!(
                "glass {}{}",
                settings.glass_tint,
                match (facts.blur, facts.blurring) {
                    (None, _) => "",
                    (Some(false), _) => " (not blurred: Windows gave no blur)",
                    (Some(true), false) =>
                        " (not blurred now: transparency effects off, energy saver on or a remote session)",
                    (Some(true), true) => " (blurred)",
                }
            ),
        },
        match settings.shape {
            Shape::Notch => "notch",
            Shape::Pill => "pill",
        }
        .to_owned(),
        if settings.reserve_top {
            "its own space"
        } else {
            "over windows"
        }
        .to_owned(),
        match settings.auto_hide {
            AutoHide::Off => "auto-hide off",
            AutoHide::Always => "auto-hide always",
            AutoHide::Windows => "auto-hide with a window at the top",
        }
        .to_owned(),
        match settings.island_monitor {
            Monitor::Primary => "main display",
            Monitor::Active => "display in use",
            Monitor::All => "all displays",
        }
        .to_owned(),
        format!("open on hover {}", on(settings.open_on_hover)),
        format!("hide in full screen {}", on(settings.hide_in_fullscreen)),
    ];
    let pages_off = if settings.hidden_pages.is_empty() {
        "none".to_owned()
    } else {
        settings.hidden_pages.join(", ")
    };
    let ais = if facts.ais.is_empty() {
        "none".to_owned()
    } else {
        facts.ais.join(", ")
    };
    let provider = match settings.voice_provider.as_str() {
        "" | "auto" => "automatic",
        other => other,
    };
    let windows = match (facts.release.is_empty(), facts.build.is_empty()) {
        (true, true) => "Windows (version unknown)".to_owned(),
        (true, false) => format!("Windows, build {}", facts.build),
        (false, true) => format!("Windows {}", facts.release),
        (false, false) => format!("Windows {}, build {}", facts.release, facts.build),
    };
    let lines = [
        format!("Isle {} for Windows ({build})", facts.version),
        windows,
        format!(
            "Displays: {}",
            if displays.is_empty() {
                "unknown".to_owned()
            } else {
                displays.join("; ")
            }
        ),
        format!(
            "Graphics: {}{}",
            if facts.graphics.is_empty() {
                "unknown".to_owned()
            } else {
                clean(&facts.graphics)
            },
            if facts.software {
                " (software: no blur behind the island)"
            } else {
                ""
            }
        ),
        format!(
            "Windows\u{2019} own: {} mode, animations {}, transparency {}, contrast theme {}",
            if facts.dark { "dark" } else { "light" },
            on(facts.animations),
            on(facts.transparency),
            on(facts.contrast)
        ),
        format!("Island: {}", island.join(", ")),
        format!("Pages off: {pages_off}"),
        format!(
            "Assistant: {}, AI {provider}; installed: {ais}",
            on(settings.voice_assistant)
        ),
        format!(
            "AI Usage {}, clipboard history {}, calls {}, looks for updates {}",
            on(settings.usage_enabled),
            on(settings.clipboard_history),
            on(settings.call_activity),
            on(settings.check_updates)
        ),
        format!("Updates: {}", clean(&facts.update)),
        format!(
            "Isle now: {:.1} MB of its own, running {}",
            facts.memory_mb,
            lasted(facts.running_s)
        ),
    ];
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    if !facts.stopped.is_empty() {
        text.push_str(&format!("Last run ended on: {}\r\n", clean(&facts.stopped)));
    }
    if facts.troubles.is_empty() {
        text.push_str("Errors this run: none\r\n");
    } else {
        text.push_str("Errors this run:\r\n");
        for trouble in &facts.troubles {
            text.push_str(&format!("  {}\r\n", clean(trouble)));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worker_that_stops_on_an_error_lets_the_next_one_start_and_is_noted() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let busy = Arc::new(AtomicBool::new(true));
        let mark = busy.clone();
        let worker = std::thread::spawn(move || {
            let _gone = OnPanic(|| mark.store(false, Ordering::Release));
            panic!("a worker's own error");
        });
        assert!(worker.join().is_err());
        assert!(!busy.load(Ordering::Acquire));
        // One that ends as it should is left to clear its own, as it always did.
        let mark = busy.clone();
        busy.store(true, Ordering::Release);
        std::thread::spawn(move || {
            let _gone = OnPanic(|| mark.store(false, Ordering::Release));
        })
        .join()
        .unwrap();
        assert!(busy.load(Ordering::Acquire));
        part_stopped(Some("isle-clipboard"), "an error at src/x.rs:1");
        assert!(
            troubles()
                .iter()
                .any(|line| line.ends_with("isle-clipboard stopped: an error at src/x.rs:1"))
        );
    }

    #[test]
    fn the_users_folder_and_name_never_leave() {
        let profile = r"C:\Users\Budi Santoso";
        let scrubbed = scrub(
            r"c:\users\budi santoso\AppData\Local\Isle\updates\setup.log, by BUDI SANTOSO",
            profile,
            "Budi Santoso",
        );
        assert_eq!(
            scrubbed,
            r"%USERPROFILE%\AppData\Local\Isle\updates\setup.log, by %USERNAME%"
        );
        // A two-letter name is left alone (it is inside other words), the folder still goes.
        assert_eq!(
            scrub(r"C:\Users\al\x and also normal", r"C:\Users\al\", "al"),
            r"%USERPROFILE%\x and also normal"
        );
        assert_eq!(scrub("nothing here", "", ""), "nothing here");
    }

    #[test]
    fn a_report_says_the_computer_and_the_settings_and_nothing_of_the_user() {
        let mut settings = Settings {
            clipboard_ignored_apps: vec!["Secret.exe".into()],
            ..Settings::default()
        };
        settings
            .shortcuts
            .insert("music".into(), "Ctrl+Alt+M".into());
        let facts = Facts {
            version: "1.8.0",
            identity: Some(Status::Unsigned),
            release: "25H2".into(),
            build: "26200.7171".into(),
            displays: vec![
                Display {
                    width: 1920,
                    height: 1080,
                    scale: 150,
                    hz: 60,
                    main: true,
                },
                Display {
                    width: 2560,
                    height: 1440,
                    scale: 100,
                    hz: 144,
                    main: false,
                },
            ],
            graphics: "Budi's GPU".into(),
            dark: true,
            animations: true,
            ais: vec!["Claude Code", "Codex"],
            memory_mb: 14.23,
            running_s: 3 * 3600 + 12 * 60,
            update: r"Couldn't save C:\Users\Budi\x".into(),
            troubles: vec![r"just now: Couldn't write c:\users\budi\AppData\x (2 times)".into()],
            stopped: r"index out of bounds at C:\Users\Budi\src\x.rs:3".into(),
            profile: r"C:\Users\Budi".into(),
            user: "Budi".into(),
            ..Facts::default()
        };
        let report = text(&facts, &settings);
        assert!(report.starts_with("Isle 1.8.0 for Windows (not signed)\r\n"));
        assert!(report.contains("Windows 25H2, build 26200.7171"));
        assert!(report.contains(
            "Displays: 1920\u{d7}1080 at 150%, 60 Hz (main); 2560\u{d7}1440 at 100%, 144 Hz"
        ));
        assert!(report.contains("installed: Claude Code, Codex"));
        assert!(report.contains("running 3 h 12 min"));
        assert!(report.contains("14.2 MB"));
        assert!(!report.contains("Budi"));
        assert!(report.contains("%USERNAME%'s GPU"));
        assert!(!report.contains("Secret.exe") && !report.contains("Ctrl+Alt+M"));
        assert_eq!(lasted(20), "under a minute");
        assert_eq!(lasted(125), "2 min");
        assert!(report.contains("Last run ended on: index out of bounds at %USERPROFILE%\\src"));
        assert!(
            report
                .contains("Errors this run:\r\n  just now: Couldn't write %USERPROFILE%\\AppData")
        );
        let quiet = text(&Facts::default(), &Settings::default());
        assert!(quiet.ends_with("Errors this run: none\r\n") && !quiet.contains("Last run"));
    }

    #[test]
    fn glass_says_whether_windows_blurs_behind_it() {
        let settings = Settings {
            look: Look::Glass,
            ..Settings::default()
        };
        let island = |blur, blurring| {
            let facts = Facts {
                blur,
                blurring,
                ..Facts::default()
            };
            let report = text(&facts, &settings);
            report
                .lines()
                .find(|line| line.starts_with("Island: "))
                .unwrap_or_default()
                .to_owned()
        };
        assert!(island(Some(true), true).contains("glass 0 (blurred)"));
        assert!(island(Some(true), false).contains("(not blurred now: transparency effects off"));
        assert!(island(Some(false), false).contains("(not blurred: Windows gave no blur)"));
        // The software renderer's line says it already.
        assert!(island(None, false).contains("glass 0,"));
    }

    #[test]
    fn troubles_are_the_latest_few_and_the_same_again_is_counted() {
        // A list of the test's own: other tests note troubles in Isle's list as they run alongside.
        let mut list = std::collections::VecDeque::new();
        for _ in 0..3 {
            add(&mut list, "Test: the same");
        }
        for n in 0..TROUBLES {
            add(&mut list, &format!("Test: number {n}"));
        }
        let noted = told(&list);
        assert_eq!(noted.len(), TROUBLES);
        assert_eq!(noted[0], "just now: Test: number 0");
        add(&mut list, "Test: again");
        add(&mut list, "Test: again");
        assert_eq!(
            told(&list).last().unwrap(),
            "just now: Test: again (2 times)"
        );
    }
}
