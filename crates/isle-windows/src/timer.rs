// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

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
    /// The timer as saved at `path`, or a fresh one; and whether it was read whole (or there was none).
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

    /// A preset's work and break minutes, in one change; not while a session holds them. Whether they changed.
    pub fn set_preset(&mut self, (work, rest): (u32, u32)) -> bool {
        if !self.may_set(Length::Work) {
            return false;
        }
        let mut config = self.pomodoro.config().clone();
        if (config.focus_minutes, config.short_break_minutes) == (work, rest) {
            return false;
        }
        config.focus_minutes = work;
        config.short_break_minutes = rest;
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

/// The closed island's time left beside the ring of a timer alone, as `clock` writes it ("17:32"); and how long
/// until it changes, while it runs: just after the half second its rounding turns on.
pub fn time_left(view: &PomodoroView, now_ms: i64) -> (String, Option<i64>) {
    let left = remaining(view, now_ms);
    let next = (view.running && left > 0).then(|| (left - 500).rem_euclid(1000) + 15);
    (clock(left), next)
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

/// One tap sets work and break together (minutes), as "More" lists them; any other pair is "Custom"
/// (timerRules.js's PRESETS).
pub const PRESETS: [(u32, u32); 3] = [(25, 5), (50, 10), (90, 15)];

/// Which preset `config` holds, by its place in `PRESETS`; none for any other pair ("Custom").
pub fn preset_of(config: &PomodoroConfig) -> Option<usize> {
    PRESETS
        .iter()
        .position(|&pair| pair == (config.focus_minutes, config.short_break_minutes))
}

/// Where the timer is among the work sessions before a long break (`roundOf`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Round {
    pub total: u32,
    /// How many are finished.
    pub done: u32,
    /// Whether the one after those is under way or about to be (not on a break).
    pub working: bool,
    /// The one it is in, or just finished, from 1.
    pub now: u32,
}

pub fn round_of(view: &PomodoroView) -> Round {
    let total = view.sessions_before_long_break.max(1);
    let done = view.completed_sessions.min(total);
    let working = matches!(view.phase, Phase::Idle | Phase::Focus);
    let now = if working { done + 1 } else { done.max(1) };
    Round {
        total,
        done,
        working,
        now: now.min(total),
    }
}

/// The line under the round: before a session, its lengths; in one, what comes and when this ends (`ends_at`, a
/// time of day, while it runs) (`roundNote`).
pub fn round_note(view: &PomodoroView, config: &PomodoroConfig, ends_at: Option<&str>) -> String {
    let what = match view.phase {
        Phase::Idle => {
            return format!(
                "{} min focus \u{b7} {} min break",
                config.focus_minutes, config.short_break_minutes
            );
        }
        Phase::Focus => format!("{} min break next", config.short_break_minutes),
        Phase::ShortBreak => "Break".into(),
        Phase::LongBreak => "Long break".into(),
    };
    match ends_at.filter(|_| view.running) {
        Some(at) => format!("{what} \u{b7} ends {at}"),
        None => format!("{what} \u{b7} paused"),
    }
}

/// The time of day `left_ms` from `now` ("20:53", "8:53 PM").
pub fn ends_at(now: crate::clock::Moment, left_ms: i64, twelve: bool) -> String {
    let seconds = i64::from(now.hour) * 3600 + i64::from(now.minute) * 60 + i64::from(now.second);
    let minutes = ((seconds * 1000 + left_ms.max(0)) as f64 / 60_000.0).round() as i64;
    let at = crate::clock::Moment {
        hour: (minutes / 60 % 24) as u32,
        minute: (minutes % 60) as u32,
        ..now
    };
    let (time, half) = crate::clock::time(at, twelve);
    if half.is_empty() {
        time
    } else {
        format!("{time} {half}")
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

    fn view(phase: Phase, running: bool, completed: u32) -> PomodoroView {
        PomodoroView {
            phase,
            running,
            completed_sessions: completed,
            ..idle_view(&PomodoroConfig::default())
        }
    }

    #[test]
    fn a_round_counts_the_session_under_way_or_the_one_just_finished() {
        let round = |phase, done| {
            let round = round_of(&view(phase, true, done));
            (round.now, round.done, round.working)
        };
        assert_eq!(round(Phase::Idle, 0), (1, 0, true));
        assert_eq!(round(Phase::Focus, 1), (2, 1, true));
        assert_eq!(round(Phase::ShortBreak, 2), (2, 2, false));
        assert_eq!(round(Phase::LongBreak, 4), (4, 4, false));
        // More finished than a round holds (Sessions lowered meanwhile) stays within it.
        assert_eq!(round(Phase::Focus, 9), (4, 4, true));
        assert_eq!(round(Phase::ShortBreak, 0), (1, 0, false));
    }

    #[test]
    fn the_note_says_the_lengths_then_what_comes_and_when() {
        let config = PomodoroConfig::default();
        let note = |phase, running, at| round_note(&view(phase, running, 0), &config, at);
        assert_eq!(
            note(Phase::Idle, false, None),
            "25 min focus \u{b7} 5 min break"
        );
        assert_eq!(
            note(Phase::Focus, true, Some("20:53")),
            "5 min break next \u{b7} ends 20:53"
        );
        assert_eq!(
            note(Phase::Focus, false, Some("20:53")),
            "5 min break next \u{b7} paused"
        );
        assert_eq!(
            note(Phase::ShortBreak, true, Some("9:05 PM")),
            "Break \u{b7} ends 9:05 PM"
        );
        assert_eq!(
            note(Phase::LongBreak, false, None),
            "Long break \u{b7} paused"
        );
    }

    #[test]
    fn a_preset_is_a_pair_of_work_and_break() {
        let mut config = PomodoroConfig::default();
        assert_eq!(preset_of(&config), Some(0));
        config.focus_minutes = 90;
        assert_eq!(preset_of(&config), None);
        config.short_break_minutes = 15;
        assert_eq!(preset_of(&config), Some(2));
    }

    #[test]
    fn a_phase_ends_at_a_time_of_day_past_midnight_too() {
        let now = crate::clock::Moment {
            hour: 23,
            minute: 50,
            second: 30,
            weekday: 0,
            day: 1,
            month: 1,
        };
        assert_eq!(ends_at(now, 25 * 60_000, false), "00:16");
        assert_eq!(ends_at(now, 25 * 60_000, true), "12:16 AM");
        assert_eq!(ends_at(now, 0, false), "23:51");
    }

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
        assert!(timer.set_auto(Auto::Focus, false));
        assert!(!timer.set_auto(Auto::Focus, false));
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
    fn the_closed_island_counts_the_time_left_down() {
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
        assert_eq!(time_left(&view(true, 17 * 60_000 + 32_000), 0).0, "17:32");
        assert_eq!(time_left(&view(true, 59_400), 0).0, "0:59");
        assert_eq!(time_left(&view(true, 0), 0), ("0:00".to_owned(), None));
        // Running: it changes just after the next half second; paused, never.
        assert_eq!(time_left(&view(true, 90_000), 0).1, Some(515));
        assert_eq!(time_left(&view(true, 90_000), 515).0, "1:29");
        assert_eq!(
            time_left(&view(false, 90_000), 0),
            ("1:30".to_owned(), None)
        );
    }
}
