// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The focus timer on Windows: `isle-core`'s Pomodoro (the same as isled's on Linux), its lengths and its progress
//! saved beside Settings (`timer.json`), so a running or paused session outlives a restart, and the words the
//! island shows for it (the Timer page's, timer.js; its alerts', alerts.js).

use std::path::Path;

use isle_core::pomodoro::{Phase, Pomodoro, PomodoroConfig, PomodoroView, TimerState, Transition};
use serde::{Deserialize, Serialize};

/// What the Timer page's steppers set: the lengths of a focus session, a short break and a long break in minutes,
/// and how many focus sessions come before a long break.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Length {
    Work,
    Break,
    LongBreak,
    Sessions,
}

impl Length {
    /// Every one, in the order of their fields on the page.
    pub const ALL: [Length; 4] = [
        Length::Work,
        Length::Break,
        Length::LongBreak,
        Length::Sessions,
    ];

    /// Its place among `ALL`.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The least and the most it takes (timer.js's STEPPERS, and prefs.js for the last two).
    pub fn limits(self) -> (u32, u32) {
        match self {
            Length::Work => (1, 180),
            Length::Break => (1, 60),
            Length::LongBreak => (1, 120),
            Length::Sessions => (1, 12),
        }
    }

    /// Its name on the page.
    pub fn name(self) -> &'static str {
        match self {
            Length::Work => "Work",
            Length::Break => "Break",
            Length::LongBreak => "Long break",
            Length::Sessions => "Sessions",
        }
    }

    /// What `config` has for it.
    pub fn of(self, config: &PomodoroConfig) -> u32 {
        match self {
            Length::Work => config.focus_minutes,
            Length::Break => config.short_break_minutes,
            Length::LongBreak => config.long_break_minutes,
            Length::Sessions => config.sessions_before_long_break,
        }
    }

    fn of_mut(self, config: &mut PomodoroConfig) -> &mut u32 {
        match self {
            Length::Work => &mut config.focus_minutes,
            Length::Break => &mut config.short_break_minutes,
            Length::LongBreak => &mut config.long_break_minutes,
            Length::Sessions => &mut config.sessions_before_long_break,
        }
    }

    /// Whether it holds still from Start until Reset, as the page's steppers do: a phase's length. How many
    /// sessions make a round only counts once a session ends, so it may change meanwhile.
    pub fn held_in_session(self) -> bool {
        self != Length::Sessions
    }
}

/// What starts on its own once the phase before it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auto {
    Breaks,
    Focus,
}

impl Auto {
    pub fn name(self) -> &'static str {
        match self {
            Auto::Breaks => "Auto-start breaks",
            Auto::Focus => "Auto-start focus",
        }
    }

    pub fn of(self, config: &PomodoroConfig) -> bool {
        match self {
            Auto::Breaks => config.auto_start_breaks,
            Auto::Focus => config.auto_start_focus,
        }
    }
}

/// What was typed in a length's field, as the length it sets: digits alone, kept within its limits; nothing for
/// anything else, an empty field too (timerRules.js's `typedMinutes`).
pub fn typed(text: &str, length: Length) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (min, max) = length.limits();
    // More digits than a number holds is more than any limit.
    Some(text.parse::<u32>().unwrap_or(u32::MAX).clamp(min, max))
}

/// What is saved: the lengths and where the timer is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    config: PomodoroConfig,
    state: TimerState,
}

pub struct Timer {
    pomodoro: Pomodoro,
    /// Whether it may be saved: not over a file there but unreadable (held by another program).
    writable: bool,
}

impl Timer {
    /// The timer as saved at `path`, or a fresh one; and whether it was read whole (or there was none). A file that
    /// isn't the timer is moved aside to `timer.json.corrupt`, so the lengths it held are not lost to the next save;
    /// one there but unreadable is never saved over.
    pub fn load(path: &Path) -> (Self, bool) {
        let (mut saved, writable, whole): (Saved, bool, bool) = match std::fs::read(path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(saved) => (saved, true, true),
                Err(_) => (
                    Saved::default(),
                    std::fs::rename(path, path.with_extension("json.corrupt")).is_ok(),
                    false,
                ),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                (Saved::default(), true, true)
            }
            Err(_) => (Saved::default(), false, false),
        };
        // Lengths within the steppers' limits, whatever the file says: a phase of no length would end as it began,
        // again and again.
        for length in Length::ALL {
            let (min, max) = length.limits();
            let value = length.of_mut(&mut saved.config);
            *value = (*value).clamp(min, max);
        }
        let timer = Self {
            pomodoro: Pomodoro::restore(saved.config, saved.state),
            writable,
        };
        (timer, whole)
    }

    /// Saved whole, by way of a file beside it (never half written).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if !self.writable {
            return Ok(());
        }
        let saved = Saved {
            config: self.pomodoro.config().clone(),
            state: self.pomodoro.state(),
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let next = path.with_extension("json.new");
        let mut file = std::fs::File::create(&next)?;
        std::io::Write::write_all(
            &mut file,
            &serde_json::to_vec_pretty(&saved).map_err(std::io::Error::other)?,
        )?;
        // On the disk before it takes the old one's place: a power cut leaves one or the other whole.
        file.sync_all()?;
        drop(file);
        std::fs::rename(next, path)
    }

    pub fn view(&self, now_ms: i64) -> PomodoroView {
        self.pomodoro.view(now_ms)
    }

    pub fn config(&self) -> &PomodoroConfig {
        self.pomodoro.config()
    }

    /// When the running phase ends.
    pub fn deadline(&self) -> Option<i64> {
        self.pomodoro.deadline()
    }

    /// Start, Pause or Resume.
    pub fn toggle(&mut self, now_ms: i64) {
        if self.pomodoro.deadline().is_some() {
            self.pomodoro.pause(now_ms);
        } else {
            self.pomodoro.start(now_ms);
        }
    }

    /// The next phase started, unless one runs already (an alert's Start break, shown late, never pauses the
    /// break the page started meanwhile); whether it started.
    pub fn begin(&mut self, now_ms: i64) -> bool {
        if self.pomodoro.deadline().is_some() {
            return false;
        }
        self.pomodoro.start(now_ms);
        true
    }

    pub fn reset(&mut self) {
        self.pomodoro.stop();
    }

    /// Whether `length` may change now: a phase's length only before a session (the steppers are locked from
    /// Start until Reset).
    pub fn may_set(&self, length: Length) -> bool {
        self.pomodoro.phase() == Phase::Idle || !length.held_in_session()
    }

    /// A length one shorter or longer, within its limits; whether it changed.
    pub fn step(&mut self, length: Length, by: i32) -> bool {
        let next = i64::from(length.of(self.pomodoro.config())) + i64::from(by);
        self.set(length, next.clamp(0, i64::from(u32::MAX)) as u32)
    }

    /// A length as typed, within its limits; whether it changed.
    pub fn set(&mut self, length: Length, value: u32) -> bool {
        if !self.may_set(length) {
            return false;
        }
        let mut config = self.pomodoro.config().clone();
        let (min, max) = length.limits();
        let next = value.clamp(min, max);
        let value = length.of_mut(&mut config);
        if next == *value {
            return false;
        }
        *value = next;
        self.pomodoro.set_config(config);
        true
    }

    /// Whether the next break, or the next focus session, starts on its own; whether that changed. A phase
    /// waiting to be started stays waiting.
    pub fn set_auto(&mut self, auto: Auto, on: bool) -> bool {
        let mut config = self.pomodoro.config().clone();
        let value = match auto {
            Auto::Breaks => &mut config.auto_start_breaks,
            Auto::Focus => &mut config.auto_start_focus,
        };
        if *value == on {
            return false;
        }
        *value = on;
        self.pomodoro.set_config(config);
        true
    }

    /// The lengths and what starts on its own as Isle comes (Settings' "Reset all settings", as GNOME's does for
    /// isled's); a session under way keeps its phase's length. Whether anything changed.
    pub fn reset_lengths(&mut self) -> bool {
        if *self.pomodoro.config() == PomodoroConfig::default() {
            return false;
        }
        self.pomodoro.set_config(PomodoroConfig::default());
        true
    }

    /// The phase that ended by `now_ms`, if one did.
    pub fn tick(&mut self, now_ms: i64) -> Option<Transition> {
        self.pomodoro.tick(now_ms)
    }
}

/// The view of a timer not yet started with `config`: a whole focus session.
pub fn idle_view(config: &PomodoroConfig) -> PomodoroView {
    Pomodoro::new(config.clone()).view(0)
}

/// Time left at `now_ms`, counted from its end while it runs.
pub fn remaining(view: &PomodoroView, now_ms: i64) -> i64 {
    match (view.running, view.ends_at_ms) {
        (true, Some(ends)) => (ends - now_ms).max(0),
        _ => view.remaining_ms,
    }
}

/// The closed island's minutes left beside the ring of a timer alone (compact.js's `_refreshRing`): whole minutes,
/// rounded up ("1m" in the last minute); and how long until they change, while it runs (just after, as GNOME's 50 ms).
pub fn minutes_left(view: &PomodoroView, now_ms: i64) -> (String, Option<i64>) {
    let left = remaining(view, now_ms);
    let minutes = format!("{}m", (left + 59_999) / 60_000);
    let next = (view.running && left > 0).then(|| (left - 1) % 60_000 + 1 + 50);
    (minutes, next)
}

/// "25:00", "4:59", "1:00:00": to the nearest second (format.js's `duration`).
pub fn clock(ms: i64) -> String {
    let total = ((ms.max(0) as f64) / 1000.0).round() as i64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The phase's name inside the ring (timer.js's PHASES).
pub fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Idle | Phase::Focus => "Focus",
        Phase::ShortBreak => "Break",
        Phase::LongBreak => "Long break",
    }
}

/// An ended phase's alert: its title and line, and the button that starts what is next when it waits to be
/// started (alerts.js's `pomodoroFinished`).
pub fn finished(
    transition: Transition,
    view: &PomodoroView,
) -> (String, String, Option<&'static str>) {
    let waiting = !view.running;
    let minutes = (view.duration_ms as f64 / 60_000.0).round() as i64;
    if transition.finished == Phase::Focus {
        return (
            "Focus session done".into(),
            if waiting {
                "Take a break when you\u{2019}re ready".into()
            } else {
                format!("Enjoy a {minutes}-minute break")
            },
            waiting.then_some("Start break"),
        );
    }
    let title = match transition.next {
        Phase::Focus => "Break is over",
        Phase::Idle => "Ready to focus",
        Phase::ShortBreak => "Short break",
        Phase::LongBreak => "Long break",
    };
    (
        title.into(),
        if waiting {
            "Ready for another focus session?".into()
        } else {
            format!("{minutes} minutes of focus")
        },
        waiting.then_some("Start focus"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_rounds_to_the_second() {
        assert_eq!(clock(25 * 60_000), "25:00");
        assert_eq!(clock(299_400), "4:59");
        assert_eq!(clock(299_600), "5:00");
        assert_eq!(clock(3_600_000), "1:00:00");
        assert_eq!(clock(-5), "0:00");
    }

    #[test]
    fn steps_only_before_a_session_and_within_limits() {
        let mut timer = Timer {
            pomodoro: Pomodoro::new(PomodoroConfig::default()),
            writable: true,
        };
        assert!(timer.step(Length::Work, 1));
        assert_eq!(timer.config().focus_minutes, 26);
        for _ in 0..100 {
            timer.step(Length::Break, -1);
        }
        assert_eq!(timer.config().short_break_minutes, 1);
        timer.toggle(0);
        assert!(!timer.step(Length::Work, 1));
        assert_eq!(timer.config().focus_minutes, 26);
        // In a session a phase's length holds still; how many sessions make a round, and what starts on its own,
        // may still change.
        assert!(!timer.set(Length::LongBreak, 30));
        assert!(timer.step(Length::Sessions, -1));
        assert_eq!(timer.config().sessions_before_long_break, 3);
        assert!(timer.set_auto(Auto::Focus, true));
        assert!(!timer.set_auto(Auto::Focus, true));
        timer.reset();
        assert!(timer.set(Length::LongBreak, 500));
        assert_eq!(timer.config().long_break_minutes, 120);
        assert!(timer.reset_lengths());
        assert_eq!(*timer.config(), PomodoroConfig::default());
        assert!(!timer.reset_lengths());
    }

    #[test]
    fn a_typed_length_is_digits_within_its_limits() {
        assert_eq!(typed("50", Length::Work), Some(50));
        assert_eq!(typed(" 7 ", Length::Break), Some(7));
        assert_eq!(typed("0", Length::Work), Some(1));
        assert_eq!(typed("999", Length::Break), Some(60));
        assert_eq!(typed("99999999999999999999", Length::Sessions), Some(12));
        assert_eq!(typed("", Length::Work), None);
        assert_eq!(typed("2.5", Length::Work), None);
        assert_eq!(typed("-3", Length::Work), None);
        assert_eq!(Length::ALL.map(Length::index), [0, 1, 2, 3]);
    }

    #[test]
    fn saved_and_loaded_mid_session() {
        let dir = std::env::temp_dir().join(format!("isle-timer-test-{}", std::process::id()));
        let path = dir.join("timer.json");
        let (mut timer, whole) = Timer::load(&path);
        assert!(whole);
        timer.toggle(1_000);
        timer.save(&path).unwrap();
        let (again, _) = Timer::load(&path);
        assert_eq!(again.deadline(), Some(1_000 + 25 * 60_000));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_timer_file_not_read_whole_keeps_its_lengths_aside() {
        let dir = std::env::temp_dir().join(format!("isle-timer-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("timer.json");
        let cut = r#"{"config": {"focus_minutes": 50, "short_break_m"#;
        std::fs::write(&path, cut).unwrap();
        let (mut timer, whole) = Timer::load(&path);
        assert!(!whole);
        assert_eq!(*timer.config(), PomodoroConfig::default());
        timer.toggle(0);
        timer.save(&path).unwrap();
        assert_eq!(
            std::fs::read_to_string(path.with_extension("json.corrupt")).unwrap(),
            cut
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let saved = std::fs::read(&path).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
            if std::fs::read(&path).is_err() {
                let (timer, whole) = Timer::load(&path);
                assert!(!whole);
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
                timer.save(&path).unwrap();
                assert_eq!(std::fs::read(&path).unwrap(), saved);
            }
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_finished_focus_offers_the_break() {
        let mut timer = Timer {
            pomodoro: Pomodoro::new(PomodoroConfig {
                auto_start_breaks: false,
                ..Default::default()
            }),
            writable: true,
        };
        timer.toggle(0);
        let transition = timer.tick(25 * 60_000).unwrap();
        let (title, _, button) = finished(transition, &timer.view(25 * 60_000));
        assert_eq!(title, "Focus session done");
        assert_eq!(button, Some("Start break"));
    }

    #[test]
    fn the_closed_island_counts_whole_minutes_up() {
        let view = |running: bool, left: i64| PomodoroView {
            phase: Phase::Focus,
            running,
            ends_at_ms: running.then_some(left),
            started_at_ms: Some(0),
            remaining_ms: left,
            duration_ms: 25 * 60_000,
            completed_sessions: 0,
            sessions_before_long_break: 4,
        };
        // 24:59 left is "25m", a minute on the dot "1m", its last second "1m", none left "0m".
        assert_eq!(minutes_left(&view(true, 24 * 60_000 + 59_000), 0).0, "25m");
        assert_eq!(minutes_left(&view(true, 60_000), 0).0, "1m");
        assert_eq!(minutes_left(&view(true, 1_000), 0).0, "1m");
        assert_eq!(minutes_left(&view(true, 0), 0).0, "0m");
        // Running: they change just after the next whole minute left; paused, never.
        assert_eq!(minutes_left(&view(true, 90_000), 0).1, Some(30_050));
        assert_eq!(minutes_left(&view(true, 60_000), 0).1, Some(60_050));
        assert_eq!(minutes_left(&view(true, 90_000), 30_050).0, "1m");
        assert_eq!(
            minutes_left(&view(false, 90_000), 0),
            ("2m".to_owned(), None)
        );
    }
}
