// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use serde::{Deserialize, Serialize};

const SECOND_MS: i64 = 1_000;
const MINUTE_MS: i64 = 60 * SECOND_MS;
/// A deadline met this late was slept through: the eyes rested meanwhile.
const SLEPT_MS: i64 = MINUTE_MS;
/// "Not now" goes this far ahead at most.
const PAUSE_MAX_MINUTES: u32 = 2 * 24 * 60;

/// Where the eye breaks are in their cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Turned off in Settings, or not told otherwise yet.
    #[default]
    Off,
    /// Counting to the next break.
    Working,
    /// Nobody at the computer.
    Away,
    /// None wanted for a while: the user's "Not now", or quiet hours.
    Paused,
    /// Time for a break: waits until the keyboard and pointer are let go of, or for what holds it.
    Due,
    /// The break itself.
    Resting,
}

/// Hours of every day without breaks, in minutes past midnight; over midnight when `to` is before `from`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Quiet {
    pub from: u16,
    pub to: u16,
}

/// How often and how long; kept by the extension's settings, which send it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct EyeBreakConfig {
    pub enabled: bool,
    pub every_minutes: u32,
    pub rest_seconds: u32,
    /// Wait until the keyboard and pointer are let go of before a break starts, however long that takes.
    pub wait_for_pause: bool,
    /// Make the first break after `long_every_minutes` at the screen one of `long_rest_minutes`.
    pub long_breaks: bool,
    pub long_every_minutes: u32,
    pub long_rest_minutes: u32,
    pub quiet: Option<Quiet>,
}

impl Default for EyeBreakConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            every_minutes: 20,
            rest_seconds: 20,
            wait_for_pause: true,
            long_breaks: true,
            long_every_minutes: 60,
            long_rest_minutes: 5,
            quiet: None,
        }
    }
}

impl EyeBreakConfig {
    fn every_ms(&self) -> i64 {
        i64::from(self.every_minutes.clamp(5, 120)) * MINUTE_MS
    }

    fn rest_ms(&self) -> i64 {
        i64::from(self.rest_seconds.clamp(10, 120)) * SECOND_MS
    }

    fn long_every_ms(&self) -> i64 {
        i64::from(self.long_every_minutes.clamp(30, 180)) * MINUTE_MS
    }

    fn long_rest_ms(&self) -> i64 {
        i64::from(self.long_rest_minutes.clamp(1, 15)) * MINUTE_MS
    }
}

/// What the island draws.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EyeBreakView {
    pub phase: Phase,
    /// When the phase ends by itself; none while it waits for something else.
    pub ends_at_ms: Option<i64>,
    /// The length of the count the island shows: to the next break, or the break's.
    pub duration_ms: i64,
    /// The break to come, or under way, is a long one.
    pub long: bool,
    /// Something (a call, a shared screen) holds breaks back.
    pub held: bool,
    /// Paused by quiet hours, not by hand.
    pub quiet: bool,
}

/// What happened since it was last taken (see `EyeBreaks::take_tally`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tally {
    pub done: u32,
    pub long_done: u32,
    pub skipped: u32,
    pub put_off: u32,
    pub away: u32,
    pub screen_ms: i64,
    pub longest_ms: i64,
}

/// The cycle itself. Pure: the caller passes the time and acts on what `tick` returns.
#[derive(Debug, Clone, Default)]
pub struct EyeBreaks {
    config: EyeBreakConfig,
    phase: Phase,
    /// When the cycle under way began.
    started_at: i64,
    ends_at: Option<i64>,
    /// Time at the screen since the last long rest: enough of it calls for a long break.
    long_ms: i64,
    /// The break due or under way is a long one.
    long: bool,
    /// The length of the break under way, whatever the settings say meanwhile.
    resting_ms: i64,
    /// How long the break was put off, until it is over.
    put_off_ms: Option<i64>,
    away_since: Option<i64>,
    /// When the count goes on to after a short absence; none for a break already due.
    resume_at: Option<i64>,
    /// A break ran to its end during this absence: it is that one rest, not another.
    rested_away: bool,
    /// When the last break ran to its end. An absence is told of minutes after it began.
    finished_at: Option<i64>,
    paused_until: Option<i64>,
    /// The end of the quiet hours under way, kept when they are resumed by hand: they pause once.
    quiet_until: Option<i64>,
    held: bool,
    /// Time at the screen is counted up to here.
    counted_to: i64,
    /// Time at the screen since the eyes last rested.
    stretch_ms: i64,
    tally: Tally,
}

impl EyeBreaks {
    /// Applies new settings. The same again (the extension sends them anew after a lock) changes nothing.
    pub fn set_config(&mut self, config: EyeBreakConfig, now: i64) {
        if config == self.config {
            return;
        }
        self.count(now);
        let was_on = self.config.enabled;
        self.config = config;
        if !self.config.enabled {
            self.paused_until = None;
            self.quiet_until = None;
            self.enter(Phase::Off, None);
        } else if !was_on {
            self.long_ms = 0;
            self.stretch_ms = 0;
            self.restart(now);
        } else if self.put_off_ms.is_none() {
            let ends_at = Some((self.started_at + self.config.every_ms()).max(now));
            match self.phase {
                Phase::Working => self.ends_at = ends_at,
                Phase::Away => self.resume_at = ends_at,
                _ => {}
            }
        }
    }

    /// Whether there is anything to keep time for.
    pub fn is_on(&self) -> bool {
        self.config.enabled
    }

    /// The hours of the day set for no breaks, if any.
    pub fn quiet_hours(&self) -> Option<Quiet> {
        self.config.quiet.filter(|_| self.config.enabled)
    }

    /// When something happens by itself, for scheduling a wake-up.
    pub fn deadline(&self) -> Option<i64> {
        self.ends_at
    }

    /// A snapshot for the island.
    pub fn view(&self) -> EyeBreakView {
        EyeBreakView {
            phase: self.phase,
            ends_at_ms: self.ends_at,
            duration_ms: match self.phase {
                Phase::Resting => self.resting_ms,
                _ => self.put_off_ms.unwrap_or(self.config.every_ms()),
            },
            long: match self.phase {
                Phase::Working => self.ends_at.is_some_and(|at| self.long_at(at)),
                Phase::Due | Phase::Resting => self.long,
                Phase::Off | Phase::Away | Phase::Paused => false,
            },
            held: self.held,
            quiet: self.phase == Phase::Paused && self.ends_at == self.quiet_until,
        }
    }

    /// Moves on if the deadline passed; true when a break was just finished whole.
    pub fn tick(&mut self, now: i64) -> bool {
        let Some(ends_at) = self.ends_at.filter(|&at| now >= at) else {
            return false;
        };
        let slept = now - ends_at > SLEPT_MS;
        // Suspended, nobody was looking.
        self.count(if slept { ends_at } else { now });
        self.counted_to = now;
        if slept {
            self.rested(now - ends_at);
        }
        match self.phase {
            Phase::Resting => {
                if !slept {
                    self.tally.done += 1;
                    self.tally.long_done += u32::from(self.long);
                    self.rested_away = self.away_since.is_some();
                    self.finished_at = Some(now);
                    self.rested(self.resting_ms);
                }
                self.restart(now);
                return !slept;
            }
            Phase::Working if !slept => self.fall_due(now),
            Phase::Working | Phase::Due | Phase::Paused => self.restart(now),
            Phase::Off | Phase::Away => self.ends_at = None,
        }
        false
    }

    /// Nobody is there since `since`, or somebody is again (`None`). Away as long as a break is a break; a break
    /// under way runs on, as leaving the desk is what a long one asks for.
    pub fn set_away(&mut self, since: Option<i64>, now: i64) {
        match (since, self.away_since) {
            (Some(since), None) => {
                self.count(since.min(now));
                self.away_since = Some(since);
                self.rested_away = self.finished_at.is_some_and(|at| at > since);
                if matches!(self.phase, Phase::Working | Phase::Due) {
                    self.resume_at = self.ends_at.filter(|_| self.phase == Phase::Working);
                    self.phase = Phase::Away;
                    self.ends_at = None;
                }
            }
            (None, Some(since)) => {
                self.count(now);
                self.away_since = None;
                let rested = now - since >= self.config.rest_ms();
                if rested {
                    self.rested(now - since);
                }
                if self.phase != Phase::Away {
                    return;
                }
                if rested {
                    self.tally.away += u32::from(!self.rested_away);
                    self.restart(now);
                } else {
                    // A glance at the lock screen: the count goes on as if nothing happened.
                    let ends_at = self.resume_at.unwrap_or(now);
                    self.enter(Phase::Working, Some(ends_at.max(now)));
                }
            }
            _ => {}
        }
    }

    /// A call, a shared screen or the like begins or ends. One that begins takes a break under way off the screen;
    /// it is due again afterwards, unless it was taken by hand during a pause.
    pub fn set_held(&mut self, held: bool, now: i64) {
        if held == self.held {
            return;
        }
        self.count(now);
        self.held = held;
        match self.phase {
            Phase::Resting if held && self.paused_until.is_some_and(|until| until > now) => {
                self.restart(now);
            }
            Phase::Due | Phase::Resting if held => self.enter(Phase::Due, None),
            Phase::Due if !self.config.wait_for_pause => self.rest(now),
            _ => {}
        }
    }

    /// The user let go of the keyboard and pointer: a due break starts.
    pub fn input_paused(&mut self, now: i64) {
        if self.phase == Phase::Due && !self.held {
            self.count(now);
            self.rest(now);
        }
    }

    /// "Rest now", whatever holds breaks back; a pause goes on after it. It is the break that was to come, so a long
    /// one where the island says the next is.
    pub fn rest_now(&mut self, now: i64) {
        if self.phase != Phase::Off && self.phase != Phase::Resting {
            self.count(now);
            self.long = self.view().long || self.long_at(now);
            self.rest(now);
        }
    }

    /// Puts the break off by `minutes`, as often as the user likes.
    pub fn snooze(&mut self, minutes: u32, now: i64) {
        if !matches!(self.phase, Phase::Due | Phase::Resting) {
            return;
        }
        self.count(now);
        self.tally.put_off += 1;
        let length = i64::from(minutes.clamp(1, PAUSE_MAX_MINUTES)) * MINUTE_MS;
        self.put_off_ms = Some(length);
        self.enter(Phase::Working, Some(now + length));
    }

    /// Leaves this break out; the next comes a whole cycle later.
    pub fn skip(&mut self, now: i64) {
        if matches!(self.phase, Phase::Due | Phase::Resting) {
            self.count(now);
            self.tally.skipped += 1;
            self.restart(now);
        }
    }

    /// No breaks for `minutes`; 0 resumes them, quiet hours or not.
    pub fn pause(&mut self, minutes: u32, now: i64) {
        if self.phase == Phase::Off {
            return;
        }
        self.count(now);
        self.paused_until = (minutes > 0)
            .then(|| now + i64::from(minutes.min(PAUSE_MAX_MINUTES)) * MINUTE_MS)
            // Quiet hours under way go on to their end.
            .map(|until| until.max(self.paused_until.filter(|_| self.view().quiet).unwrap_or(0)));
        self.restart(now);
    }

    /// The quiet hours under way end at `until`, or there are none now. Each pauses once: resumed by hand, breaks
    /// come until the next.
    pub fn set_quiet(&mut self, until: Option<i64>, now: i64) {
        if self.phase == Phase::Off || until == self.quiet_until {
            return;
        }
        self.count(now);
        let was_quiet = self.quiet_until.is_some() && self.paused_until == self.quiet_until;
        self.quiet_until = until;
        if was_quiet {
            self.paused_until = None;
        }
        if until.is_some() {
            self.paused_until = self.paused_until.max(until);
        }
        if was_quiet || until.is_some() {
            self.restart(now);
        }
    }

    /// What happened since the last time, time at the screen up to `now` included.
    pub fn take_tally(&mut self, now: i64) -> Tally {
        self.count(now);
        std::mem::take(&mut self.tally)
    }

    /// Whether a break at `at` is a long one, with someone at the screen until then.
    fn long_at(&self, at: i64) -> bool {
        let ahead = (at - self.counted_to).max(0);
        self.config.long_breaks && self.long_ms + ahead >= self.config.long_every_ms()
    }

    /// Counts the time at the screen until `now` by how things stood so far.
    fn count(&mut self, now: i64) {
        let time = (now - self.counted_to).max(0);
        self.counted_to = self.counted_to.max(now);
        if self.away_since.is_some()
            || matches!(self.phase, Phase::Off | Phase::Away | Phase::Resting)
        {
            return;
        }
        self.tally.screen_ms += time;
        self.stretch_ms += time;
        self.long_ms += time;
        self.tally.longest_ms = self.tally.longest_ms.max(self.stretch_ms);
    }

    /// The eyes rested for `length`; long enough, that was the long break too.
    fn rested(&mut self, length: i64) {
        self.stretch_ms = 0;
        if length >= self.config.long_rest_ms() {
            self.long_ms = 0;
        }
    }

    fn fall_due(&mut self, now: i64) {
        self.long = self.long_at(now);
        if !self.held && !self.config.wait_for_pause {
            self.rest(now);
            return;
        }
        self.phase = Phase::Due;
        self.ends_at = None;
    }

    fn rest(&mut self, now: i64) {
        self.resting_ms = if self.long {
            self.config.long_rest_ms()
        } else {
            self.config.rest_ms()
        };
        self.phase = Phase::Resting;
        self.ends_at = Some(now + self.resting_ms);
    }

    /// A new cycle, or what is left of a pause.
    fn restart(&mut self, now: i64) {
        self.started_at = now;
        self.put_off_ms = None;
        self.paused_until = self.paused_until.filter(|&until| until > now);
        match self.paused_until {
            Some(until) => self.enter(Phase::Paused, Some(until)),
            None => self.enter(Phase::Working, Some(now + self.config.every_ms())),
        }
    }

    /// Away, only "off" and "paused" show; any other phase waits for the user to be back.
    fn enter(&mut self, phase: Phase, ends_at: Option<i64>) {
        let waits = self.away_since.is_some() && !matches!(phase, Phase::Off | Phase::Paused);
        if waits {
            self.resume_at = ends_at;
        }
        self.phase = if waits { Phase::Away } else { phase };
        self.ends_at = if waits { None } else { ends_at };
    }
}

/// One day's breaks and time at the screen, counted while eye breaks are on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EyeBreakDay {
    /// Local date, e.g. "2026-12-25".
    pub date: String,
    /// Breaks finished, long ones included.
    pub done: u32,
    pub long_done: u32,
    pub skipped: u32,
    pub put_off: u32,
    /// Times away from the computer long enough to count as a break.
    pub away: u32,
    pub screen_ms: i64,
    /// The longest time at the screen without a rest.
    pub longest_ms: i64,
}

/// The last days, oldest first; days without anything are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EyeBreakHistory {
    pub days: Vec<EyeBreakDay>,
}

impl EyeBreakHistory {
    /// Adds what happened on `date`, and forgets the days before `oldest`.
    pub fn add(&mut self, date: &str, tally: &Tally, oldest: &str) {
        self.days.retain(|day| day.date.as_str() >= oldest);
        if *tally == Tally::default() {
            return;
        }
        let mut day = self.on(date);
        day.done += tally.done;
        day.long_done += tally.long_done;
        day.skipped += tally.skipped;
        day.put_off += tally.put_off;
        day.away += tally.away;
        day.screen_ms += tally.screen_ms;
        day.longest_ms = day.longest_ms.max(tally.longest_ms);
        self.days.retain(|kept| kept.date != date);
        self.days.push(day);
        self.days.sort_by(|a, b| a.date.cmp(&b.date));
    }

    /// `date`'s figures, all zero for a day without any.
    pub fn on(&self, date: &str) -> EyeBreakDay {
        self.days
            .iter()
            .find(|day| day.date == date)
            .cloned()
            .unwrap_or_else(|| EyeBreakDay {
                date: date.to_owned(),
                ..EyeBreakDay::default()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: i64 = 20 * MINUTE_MS;
    const REST: i64 = 20 * SECOND_MS;
    const LONG_REST: i64 = 5 * MINUTE_MS;

    fn on() -> EyeBreakConfig {
        EyeBreakConfig {
            enabled: true,
            ..EyeBreakConfig::default()
        }
    }

    fn started() -> EyeBreaks {
        let mut eyes = EyeBreaks::default();
        eyes.set_config(on(), 0);
        eyes
    }

    fn due() -> EyeBreaks {
        let mut eyes = started();
        eyes.tick(EVERY);
        assert_eq!(eyes.view().phase, Phase::Due);
        eyes
    }

    /// Takes the breaks that come, each at once, until one is long; when it began.
    fn long_break(eyes: &mut EyeBreaks) -> i64 {
        for _ in 0..10 {
            let at = eyes.deadline().unwrap();
            eyes.tick(at);
            eyes.input_paused(at);
            if eyes.view().long {
                return at;
            }
            assert!(eyes.tick(eyes.deadline().unwrap()));
        }
        panic!("no long break came");
    }

    #[test]
    fn off_until_turned_on() {
        let mut eyes = EyeBreaks::default();
        assert_eq!(eyes.view().phase, Phase::Off);
        assert_eq!(eyes.deadline(), None);
        eyes.rest_now(0);
        eyes.pause(60, 0);
        eyes.set_quiet(Some(9), 0);
        assert_eq!(eyes.view().phase, Phase::Off);
        eyes.set_config(on(), 5);
        assert_eq!(eyes.deadline(), Some(EVERY + 5));
        // Nothing was counted before.
        assert_eq!(eyes.take_tally(5), Tally::default());
    }

    #[test]
    fn a_break_waits_for_a_pause_then_runs_and_counts() {
        let mut eyes = due();
        eyes.input_paused(EVERY + 4_000);
        assert_eq!(eyes.view().phase, Phase::Resting);
        let end = EVERY + 4_000 + REST;
        assert_eq!(eyes.deadline(), Some(end));
        assert!(eyes.tick(end));
        assert_eq!(eyes.view().phase, Phase::Working);
        assert_eq!(eyes.deadline(), Some(end + EVERY));
        assert_eq!(eyes.take_tally(end).done, 1);
        assert_eq!(eyes.take_tally(end).done, 0);
    }

    #[test]
    fn a_due_break_waits_as_long_as_someone_types() {
        let mut eyes = due();
        assert_eq!(eyes.deadline(), None);
        assert!(!eyes.tick(3 * EVERY));
        assert_eq!(eyes.view().phase, Phase::Due);
        eyes.input_paused(3 * EVERY);
        assert_eq!(eyes.view().phase, Phase::Resting);
    }

    #[test]
    fn rest_now_is_the_longer_break_when_that_is_the_next() {
        let mut eyes = started();
        for _ in 0..2 {
            let at = eyes.deadline().unwrap();
            eyes.tick(at);
            eyes.input_paused(at);
            assert!(eyes.tick(eyes.deadline().unwrap()));
        }
        // The page says "Longer break at …": not twenty seconds, ten minutes early.
        assert!(eyes.view().long);
        eyes.rest_now(eyes.deadline().unwrap() - 10 * MINUTE_MS);
        assert!(eyes.view().long);
        assert_eq!(eyes.view().duration_ms, LONG_REST);
    }

    #[test]
    fn four_minutes_away_each_time_do_not_bring_the_long_break_early() {
        let mut eyes = started();
        let mut now = 0;
        for _ in 0..14 {
            now += MINUTE_MS;
            eyes.set_away(Some(now), now);
            now += 4 * MINUTE_MS;
            eyes.set_away(None, now);
        }
        // Seventy minutes on the clock, fourteen worked.
        assert!(!eyes.view().long);
    }

    #[test]
    fn told_not_to_wait_a_held_one_starts_as_the_call_ends() {
        let mut eyes = EyeBreaks::default();
        let config = EyeBreakConfig {
            wait_for_pause: false,
            ..on()
        };
        eyes.set_config(config, 0);
        eyes.set_held(true, 10);
        eyes.tick(EVERY);
        assert_eq!(eyes.view().phase, Phase::Due);
        eyes.set_held(false, 2 * EVERY);
        assert_eq!(eyes.view().phase, Phase::Resting);
    }

    #[test]
    fn it_starts_at_once_when_told_not_to_wait() {
        let mut eyes = EyeBreaks::default();
        eyes.set_config(
            EyeBreakConfig {
                wait_for_pause: false,
                ..on()
            },
            0,
        );
        eyes.tick(EVERY);
        assert_eq!(eyes.view().phase, Phase::Resting);
    }

    #[test]
    fn an_hour_at_the_screen_ends_in_a_long_break() {
        let mut eyes = started();
        let began = long_break(&mut eyes);
        // The third: two short ones came before it.
        assert_eq!(began, 3 * EVERY + 2 * REST);
        assert_eq!(eyes.view().duration_ms, LONG_REST);
        assert!(eyes.tick(began + LONG_REST));
        assert!(!eyes.view().long);
        let tally = eyes.take_tally(began + LONG_REST);
        assert_eq!((tally.done, tally.long_done), (3, 1));
    }

    #[test]
    fn a_skipped_long_break_comes_back_and_a_long_absence_is_one() {
        let mut eyes = started();
        let began = long_break(&mut eyes);
        eyes.skip(began);
        assert!(eyes.view().long);
        eyes.set_away(Some(began), began);
        eyes.set_away(None, began + LONG_REST);
        assert!(!eyes.view().long);
    }

    #[test]
    fn no_long_breaks_when_told_so() {
        let mut eyes = EyeBreaks::default();
        eyes.set_config(
            EyeBreakConfig {
                long_breaks: false,
                ..on()
            },
            0,
        );
        for _ in 0..6 {
            let at = eyes.deadline().unwrap();
            eyes.tick(at);
            eyes.input_paused(at);
            assert!(!eyes.view().long);
            eyes.tick(eyes.deadline().unwrap());
        }
    }

    #[test]
    fn a_break_over_before_the_absence_is_told_of_is_the_same_rest() {
        let mut eyes = due();
        eyes.input_paused(EVERY);
        assert!(eyes.tick(EVERY + REST));
        // Told of three minutes later: away since the break came up.
        eyes.set_away(Some(EVERY), EVERY + 3 * MINUTE_MS);
        eyes.set_away(None, EVERY + 10 * MINUTE_MS);
        let tally = eyes.take_tally(EVERY + 10 * MINUTE_MS);
        assert_eq!((tally.done, tally.away), (1, 0));
        // The next absence is one of its own.
        eyes.set_away(Some(EVERY + 11 * MINUTE_MS), EVERY + 14 * MINUTE_MS);
        eyes.set_away(None, EVERY + 20 * MINUTE_MS);
        assert_eq!(eyes.take_tally(EVERY + 20 * MINUTE_MS).away, 1);
    }

    #[test]
    fn leaving_the_desk_does_not_end_a_long_break() {
        let mut eyes = started();
        let began = long_break(&mut eyes);
        eyes.set_away(Some(began), began + 3 * MINUTE_MS);
        assert_eq!(eyes.view().phase, Phase::Resting);
        assert!(eyes.tick(began + LONG_REST));
        assert_eq!(eyes.view().phase, Phase::Away);
        eyes.set_away(None, began + 2 * LONG_REST);
        assert_eq!(eyes.view().phase, Phase::Working);
        assert_eq!(eyes.take_tally(began + 2 * LONG_REST).long_done, 1);
    }

    #[test]
    fn a_break_taken_away_from_the_desk_is_one_rest() {
        let mut eyes = started();
        let began = long_break(&mut eyes);
        eyes.take_tally(began);
        eyes.set_away(Some(began + 1), began + 3 * MINUTE_MS);
        assert!(eyes.tick(began + LONG_REST));
        eyes.set_away(None, began + 7 * MINUTE_MS);
        let tally = eyes.take_tally(began + 7 * MINUTE_MS);
        assert_eq!((tally.done, tally.away), (1, 0));
        // The next absence counts again.
        let left = began + 10 * MINUTE_MS;
        eyes.set_away(Some(left), left);
        eyes.set_away(None, left + LONG_REST);
        assert_eq!(eyes.take_tally(left + LONG_REST).away, 1);
    }

    #[test]
    fn a_short_absence_keeps_a_break_put_off() {
        let mut eyes = due();
        eyes.snooze(45, EVERY);
        let back = EVERY + MINUTE_MS + 5_000;
        eyes.set_away(Some(EVERY + MINUTE_MS), EVERY + MINUTE_MS);
        eyes.set_away(None, back);
        assert_eq!(eyes.view().phase, Phase::Working);
        assert_eq!(eyes.deadline(), Some(EVERY + 45 * MINUTE_MS));
        assert_eq!(eyes.view().duration_ms, 45 * MINUTE_MS);
    }

    #[test]
    fn a_due_break_is_due_again_after_a_short_absence() {
        let mut eyes = due();
        eyes.set_away(Some(EVERY + 1), EVERY + 1);
        eyes.set_away(None, EVERY + 5_000);
        assert_eq!(eyes.deadline(), Some(EVERY + 5_000));
    }

    #[test]
    fn a_new_rhythm_set_while_away_holds_on_return() {
        let mut eyes = started();
        eyes.set_away(Some(MINUTE_MS), MINUTE_MS);
        let every_minutes = 30;
        eyes.set_config(
            EyeBreakConfig {
                every_minutes,
                ..on()
            },
            MINUTE_MS + 1,
        );
        eyes.set_away(None, MINUTE_MS + 2);
        assert_eq!(eyes.deadline(), Some(30 * MINUTE_MS));
    }

    #[test]
    fn a_call_over_a_break_taken_by_hand_leaves_the_pause_on() {
        let mut eyes = started();
        eyes.pause(120, 0);
        eyes.rest_now(MINUTE_MS);
        eyes.set_held(true, MINUTE_MS + 1);
        assert_eq!(eyes.view().phase, Phase::Paused);
        eyes.set_held(false, 2 * MINUTE_MS);
        assert_eq!(eyes.view().phase, Phase::Paused);
        assert_eq!(eyes.deadline(), Some(120 * MINUTE_MS));
    }

    #[test]
    fn a_call_holds_a_break_until_it_ends() {
        let mut eyes = started();
        eyes.set_held(true, 10);
        eyes.tick(EVERY);
        assert_eq!((eyes.view().phase, eyes.deadline()), (Phase::Due, None));
        eyes.input_paused(EVERY + 1);
        assert_eq!(eyes.view().phase, Phase::Due);
        eyes.set_held(false, 2 * EVERY);
        assert_eq!(eyes.view().phase, Phase::Due);
        eyes.input_paused(2 * EVERY + 1);
        assert_eq!(eyes.view().phase, Phase::Resting);
    }

    #[test]
    fn a_call_takes_a_break_under_way_off_the_screen() {
        let mut eyes = due();
        eyes.input_paused(EVERY);
        eyes.set_held(true, EVERY + 1);
        assert_eq!((eyes.view().phase, eyes.deadline()), (Phase::Due, None));
    }

    #[test]
    fn rest_now_goes_over_what_holds_breaks() {
        let mut eyes = started();
        eyes.set_held(true, 0);
        eyes.rest_now(10);
        assert_eq!(eyes.view().phase, Phase::Resting);
        // Said again, or let go (the page it was started from closes), it stays.
        eyes.set_held(true, 11);
        eyes.set_held(false, 12);
        eyes.rest_now(13);
        assert_eq!(eyes.deadline(), Some(10 + REST));
        assert_eq!(eyes.view().phase, Phase::Resting);
    }

    #[test]
    fn away_long_enough_counts_as_rest() {
        let mut eyes = started();
        eyes.set_away(Some(5 * MINUTE_MS), 8 * MINUTE_MS);
        assert_eq!(eyes.view().phase, Phase::Away);
        eyes.set_away(None, 9 * MINUTE_MS);
        assert_eq!(eyes.deadline(), Some(9 * MINUTE_MS + EVERY));
        assert_eq!(eyes.take_tally(9 * MINUTE_MS).away, 1);
    }

    #[test]
    fn a_short_absence_keeps_the_count() {
        let mut eyes = started();
        eyes.set_away(Some(5 * MINUTE_MS), 5 * MINUTE_MS);
        eyes.set_away(None, 5 * MINUTE_MS + 3_000);
        assert_eq!(eyes.view().phase, Phase::Working);
        assert_eq!(eyes.deadline(), Some(EVERY));
    }

    #[test]
    fn off_it_keeps_no_hours() {
        let quiet = Some(Quiet { from: 60, to: 120 });
        let mut eyes = EyeBreaks::default();
        eyes.set_config(EyeBreakConfig { quiet, ..on() }, 0);
        assert_eq!(eyes.quiet_hours(), quiet);
        eyes.set_config(
            EyeBreakConfig {
                quiet,
                ..EyeBreakConfig::default()
            },
            0,
        );
        assert_eq!(eyes.quiet_hours(), None);
        assert!(!eyes.is_on() && eyes.deadline().is_none());
    }

    #[test]
    fn nothing_comes_up_while_away() {
        let mut eyes = started();
        eyes.set_away(Some(MINUTE_MS), MINUTE_MS);
        eyes.tick(3 * EVERY);
        assert_eq!((eyes.view().phase, eyes.deadline()), (Phase::Away, None));
        // Turned off and on by then, it still waits for the user.
        eyes.set_config(EyeBreakConfig::default(), 3 * EVERY);
        eyes.set_config(on(), 3 * EVERY);
        assert_eq!(eyes.view().phase, Phase::Away);
    }

    #[test]
    fn a_computer_that_slept_starts_afresh() {
        let mut eyes = started();
        let woke = EVERY + SLEPT_MS + 1;
        assert!(!eyes.tick(woke));
        assert_eq!(eyes.view().phase, Phase::Working);
        assert_eq!(eyes.deadline(), Some(woke + EVERY));
        // Nor is a break it slept through counted, or the time asleep.
        eyes.rest_now(woke);
        assert!(!eyes.tick(woke + REST + SLEPT_MS + 1));
        let tally = eyes.take_tally(woke + REST + SLEPT_MS + 1);
        assert_eq!((tally.done, tally.screen_ms), (0, EVERY));
    }

    #[test]
    fn a_break_can_be_put_off_as_often_and_as_long_as_wanted() {
        let mut eyes = due();
        let mut now = EVERY;
        for minutes in [5, 5, 45] {
            eyes.snooze(minutes, now);
            assert_eq!(eyes.view().phase, Phase::Working);
            now += i64::from(minutes) * MINUTE_MS;
            assert_eq!(eyes.deadline(), Some(now));
            assert_eq!(eyes.view().duration_ms, i64::from(minutes) * MINUTE_MS);
            eyes.tick(now);
            assert_eq!(eyes.view().phase, Phase::Due);
        }
        eyes.skip(now);
        assert_eq!(eyes.view().duration_ms, EVERY);
        let tally = eyes.take_tally(now);
        assert_eq!((tally.put_off, tally.skipped, tally.done), (3, 1, 0));
    }

    #[test]
    fn paused_until_its_time_or_resumed() {
        let mut eyes = started();
        eyes.pause(60, 0);
        assert_eq!(eyes.view().phase, Phase::Paused);
        assert!(!eyes.view().quiet);
        eyes.tick(60 * MINUTE_MS);
        assert_eq!(eyes.view().phase, Phase::Working);
        eyes.pause(60, 0);
        eyes.pause(0, 7);
        assert_eq!(eyes.deadline(), Some(7 + EVERY));
    }

    #[test]
    fn a_break_taken_by_hand_leaves_the_pause_on() {
        let mut eyes = started();
        eyes.pause(60, 0);
        eyes.rest_now(MINUTE_MS);
        assert!(eyes.tick(MINUTE_MS + REST));
        assert_eq!(eyes.view().phase, Phase::Paused);
        assert_eq!(eyes.deadline(), Some(60 * MINUTE_MS));
    }

    #[test]
    fn quiet_hours_pause_once_and_can_be_resumed() {
        let end = 8 * 60 * MINUTE_MS;
        let mut eyes = started();
        eyes.set_quiet(Some(end), 10);
        assert!(eyes.view().quiet);
        assert_eq!(eyes.deadline(), Some(end));
        eyes.pause(0, 20);
        eyes.set_quiet(Some(end), 30);
        assert_eq!(eyes.view().phase, Phase::Working);
        // The next night they are back.
        eyes.set_quiet(None, end);
        eyes.set_quiet(Some(4 * end), 3 * end);
        assert!(eyes.view().quiet);
        // Taken out of Settings, they end at once.
        eyes.set_quiet(None, 3 * end + 1);
        assert_eq!(eyes.view().phase, Phase::Working);
    }

    #[test]
    fn quiet_hours_and_a_pause_by_hand_last_as_long_as_the_longer() {
        let mut eyes = started();
        eyes.pause(120, 0);
        eyes.set_quiet(Some(60 * MINUTE_MS), 0);
        assert_eq!(eyes.deadline(), Some(120 * MINUTE_MS));
        eyes.set_quiet(None, 60 * MINUTE_MS);
        assert_eq!(eyes.view().phase, Phase::Paused);

        let mut eyes = started();
        eyes.set_quiet(Some(60 * MINUTE_MS), 0);
        eyes.pause(15, 0);
        assert_eq!(eyes.deadline(), Some(60 * MINUTE_MS));
    }

    #[test]
    fn time_at_the_screen_leaves_out_breaks_and_absences() {
        let mut eyes = due();
        eyes.input_paused(EVERY);
        eyes.tick(EVERY + REST);
        let back = EVERY + REST;
        // Noticed three minutes after the last key.
        eyes.set_away(Some(back + 2 * MINUTE_MS), back + 5 * MINUTE_MS);
        eyes.set_away(None, back + 30 * MINUTE_MS);
        let tally = eyes.take_tally(back + 31 * MINUTE_MS);
        assert_eq!(tally.screen_ms, EVERY + 3 * MINUTE_MS);
        assert_eq!(tally.longest_ms, EVERY);
    }

    #[test]
    fn the_same_settings_again_change_nothing_and_new_ones_keep_the_time_served() {
        let mut eyes = started();
        eyes.set_config(on(), 10 * MINUTE_MS);
        assert_eq!(eyes.deadline(), Some(EVERY));
        for (every_minutes, ends_at) in [
            (30, 30 * MINUTE_MS),
            // Shorter than the time served: due now, not in the past.
            (5, 10 * MINUTE_MS),
        ] {
            eyes.set_config(
                EyeBreakConfig {
                    every_minutes,
                    ..on()
                },
                10 * MINUTE_MS,
            );
            assert_eq!(eyes.deadline(), Some(ends_at));
        }
    }

    #[test]
    fn lengths_out_of_range_are_kept_to_it() {
        let config = EyeBreakConfig {
            every_minutes: 0,
            rest_seconds: 9_999,
            long_every_minutes: 0,
            long_rest_minutes: 9_999,
            ..on()
        };
        assert_eq!(config.every_ms(), 5 * MINUTE_MS);
        assert_eq!(config.rest_ms(), 120 * SECOND_MS);
        assert_eq!(config.long_every_ms(), 30 * MINUTE_MS);
        assert_eq!(config.long_rest_ms(), 15 * MINUTE_MS);
    }

    #[test]
    fn history_adds_up_each_day_and_forgets_the_old() {
        let mut history = EyeBreakHistory::default();
        let tally = |done, longest_ms| Tally {
            done,
            longest_ms,
            screen_ms: 10,
            ..Tally::default()
        };
        history.add("2026-12-24", &tally(1, 5), "2026-11-25");
        history.add("2026-12-25", &tally(2, 9), "2026-11-26");
        history.add("2026-12-25", &tally(1, 4), "2026-11-26");
        let day = history.on("2026-12-25");
        assert_eq!((day.done, day.longest_ms, day.screen_ms), (3, 9, 20));
        assert_eq!(history.on("2026-12-26").done, 0);
        history.add("2027-01-24", &Tally::default(), "2026-12-25");
        assert_eq!(history.days.len(), 1);
    }
}
