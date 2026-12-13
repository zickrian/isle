// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the Reminders page knows on Windows, and what the app does with its clicks, its fields and its times. The
//! lists are `crate::reminders`' (kept as isled keeps them); those ticked off go once their day is over; a timed
//! reminder due shows as GNOME's reminder alert (alerts.js's `reminder`) on time, the island closed or not, and one
//! due while Isle was off shows as it starts. Nothing here waits on Windows: the lists are small files, read and
//! written at once, on the island's thread. Their times (the next reminder, the next day) are a timer of Windows'
//! thread pool set to a time on Windows' clock, so nothing wakes in between, and one due while the computer slept
//! rings as it wakes.

use std::ffi::c_void;
use std::path::Path;

use isle_core::reminders::Reminders;
use isle_core::todo::TodoList;
use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, SYSTEMTIME, WPARAM};
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory,
    WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    CloseThreadpoolTimer, CreateThreadpoolTimer, PTP_CALLBACK_INSTANCE, PTP_TIMER,
    SetThreadpoolTimer, WaitForThreadpoolTimerCallbacks,
};
use windows::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
    TzSpecificLocalTimeToSystemTime,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_APP};
use windows::core::PWSTR;

use super::App;
use super::alert::{Alert, Lead};
use super::field::Said;
use super::island::now_ms;
use super::pages::Kind;
use super::pages::reminders::{Ask, NEW, RENAME};
use crate::layout::State;
use crate::reminders::Kept;

/// What its work off the island's thread sends the island's window: itself as Isle starts (wParam 0), and its clock
/// timer when it rings (RANG).
pub const MESSAGE: u32 = WM_APP + 7;
const RANG: usize = 1;
/// Its timers' ids on the island's window: 12 and 13.
pub const TIMERS: [usize; 2] = [12, 13];
/// A due reminder waiting for the island to show it (open, showing another alert), and the page's (a ticked
/// reminder done lingering, or folded away). Only where Windows' thread pool has no timer for Isle, the lists'
/// times too, in naps (reminders.js's MAX_NAP_MS: the computer's sleep stops a wait, not the wall clock).
const DUE_TIMER: usize = TIMERS[0];
const PAGE_TIMER: usize = TIMERS[1];
/// A reminder's alert shows this long (alerts.js's REMINDER_DURATION).
const REMINDER_MS: u32 = 8000;
/// How late Windows may ring the clock timer, to ring it with others it has then.
const TIMER_SLACK_MS: u32 = 1000;
const NAP_MS: i64 = 30_000;
const DAY_NAP_MS: i64 = 10 * 60_000;
/// One due and waiting for the island (open, showing another alert) is looked at again this soon; while no one
/// could see it (the computer locked, a full-screen app in front), this often.
const RETRY_MS: i64 = 1_000;
const AWAY_RETRY_MS: i64 = 5_000;
/// A reminder's alert, its id the reminder's own, so two due together wait their turn instead of one replacing the
/// other (alerts.js's `reminder:${id}`). An event's (win/calendar.rs) waits for someone to see it the same way.
const KEY: &str = "reminder";
const STICKY: [&str; 2] = [KEY, "meeting"];
/// No one has touched the keyboard or the pointer for this long: away (controller.js's IDLE_MS). A reminder's
/// alert then stays, looked at again this often.
const IDLE_MS: u32 = 60_000;
const AWAY_LOOK_MS: u32 = 1_000;
/// FILETIME counts from 1601, in tenths of a microsecond; the Unix epoch is this far in.
const EPOCH_TICKS: u64 = 116_444_736_000_000_000;

pub struct Service {
    /// The Reminders page's list (todo.json), and the timed reminders (reminders.json), beside Settings.
    todo: Kept<TodoList>,
    timed: Kept<Reminders>,
    /// Due reminders handed to the island as alerts and not yet seen on it.
    posted: Vec<u64>,
    /// The day it is: its first millisecond.
    today: i64,
    /// A reminder's alert waited on screen while no one was there.
    waited: bool,
    /// The lists' next moment, on Windows' clock.
    clock: Option<ClockTimer>,
}

/// A timer of Windows' thread pool set to a time on Windows' clock, not to a wait: telling the island's window
/// MESSAGE with RANG.
struct ClockTimer(PTP_TIMER);

impl ClockTimer {
    fn new(hwnd: HWND) -> Option<Self> {
        unsafe { CreateThreadpoolTimer(Some(rang), Some(hwnd.0), None) }
            .ok()
            .map(Self)
    }

    /// Rings at `at` (epoch ms).
    fn set(&self, at: i64) {
        let ticks = (at.max(0) as u64) * 10_000 + EPOCH_TICKS;
        let due = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        unsafe { SetThreadpoolTimer(self.0, Some(&due), 0, Some(TIMER_SLACK_MS)) };
    }
}

impl Drop for ClockTimer {
    fn drop(&mut self) {
        unsafe {
            SetThreadpoolTimer(self.0, None, 0, None);
            WaitForThreadpoolTimerCallbacks(self.0, true);
            CloseThreadpoolTimer(self.0);
        }
    }
}

/// The clock timer rang, on a thread of the pool.
unsafe extern "system" fn rang(_: PTP_CALLBACK_INSTANCE, window: *mut c_void, _: PTP_TIMER) {
    unsafe {
        let _ = PostMessageW(Some(HWND(window)), MESSAGE, WPARAM(RANG), LPARAM(0));
    }
}

impl Service {
    /// Starts it for the island's window `hwnd`, its files in `dir` (beside Settings): the lists read, those
    /// ticked off before today gone (as isled drops them as it starts).
    pub fn start(hwnd: HWND, dir: &Path) -> Self {
        let today = start_of_day(now_ms());
        let mut todo = Kept::<TodoList>::load(dir.join("todo.json"));
        if todo.value.drop_done_before(today) {
            let _ = todo.save();
        }
        let timed = Kept::load(dir.join("reminders.json"));
        // Shown once the island is up: the list on its page, and any reminder due while Isle was off.
        unsafe {
            let _ = PostMessageW(Some(hwnd), MESSAGE, WPARAM(0), LPARAM(0));
        }
        Self {
            todo,
            timed,
            posted: Vec::new(),
            today,
            waited: false,
            clock: ClockTimer::new(hwnd),
        }
    }
}

impl App {
    /// A click on its page.
    pub(super) fn reminders_ask(&mut self, ask: Ask) {
        match ask {
            // The press already put the caret where it landed (`win::field`).
            Ask::Field(_) => {}
            Ask::New => {
                self.focus_field((Kind::Reminders, NEW));
                self.island.reminders.reveal_new();
                self.redraw();
            }
            Ask::Tick(id) => {
                if self.island.reminders.tick(id) {
                    self.reminders_page_timer();
                    self.redraw();
                }
            }
            Ask::Rename(id) => {
                // Windows keeping the keyboard elsewhere, the title stays as it is.
                if self.island.reminders.start_rename(id)
                    && !self.focus_field((Kind::Reminders, RENAME))
                {
                    self.island.reminders.rename = None;
                }
                self.redraw();
            }
            Ask::Remove(id) => {
                // Once: a double click would ask to delete what is gone already.
                if self.reminders.todo.value.remove(id) {
                    self.reminders_saved();
                }
            }
            Ask::Done(id) => {
                if self.reminders.todo.value.set_done(id, true, now_ms()) {
                    self.reminders_saved();
                }
            }
        }
    }

    /// Its MESSAGE came: Isle has started, or its clock timer rang.
    pub(super) fn reminders_message(&mut self, wparam: WPARAM, _lparam: LPARAM) {
        if wparam.0 != RANG {
            self.reminders_show();
        }
        self.reminders_tick();
    }

    /// One of its TIMERS fired.
    pub(super) fn reminders_timer(&mut self, id: usize) {
        if id == DUE_TIMER {
            self.reminders_tick();
        } else {
            self.reminders_folded();
        }
    }

    /// What one of its fields said; whether typing in it goes on (tasks.js's `_add`, `_stopAdding` and the
    /// rename's `finish`).
    pub(super) fn reminders_field(&mut self, which: u8, said: Said) -> bool {
        match (which, said) {
            // Enter adds it and leaves the field ready for the next.
            (NEW, Said::Enter) => {
                let title = self.island.reminders.new.edit.text().trim().to_owned();
                if title.is_empty() {
                    return true;
                }
                if crate::reminders::add_todo(&mut self.reminders.todo.value, &title).is_ok() {
                    self.island.reminders.new.edit.clear();
                    self.reminders_saved();
                    self.island.reminders.reveal_new();
                } else {
                    // Not added (the list full): what was typed stays, to add once there is room, and the page
                    // says why.
                    self.island.reminders.refused =
                        crate::reminders::add_refused(&self.reminders.todo.value);
                    self.island.reminders.reveal_new();
                }
                true
            }
            // Esc clears it and gives the keyboard back; a press elsewhere leaves what is typed.
            (NEW, Said::Escape) => {
                self.island.reminders.new.edit.clear();
                self.island.reminders.refused = None;
                false
            }
            (RENAME, said) => {
                let Some((id, field)) = self.island.reminders.rename.take() else {
                    return false;
                };
                // Enter or a press elsewhere keeps the new name (as in Files); Esc, the old.
                let title = field.edit.text().trim().to_owned();
                let renamed = said != Said::Escape
                    && !title.is_empty()
                    && self
                        .reminders
                        .todo
                        .value
                        .items()
                        .iter()
                        .any(|item| item.id == id && item.title != title)
                    && crate::reminders::rename_todo(&mut self.reminders.todo.value, id, &title);
                if renamed {
                    self.reminders.save_todo();
                }
                self.reminders_show();
                false
            }
            _ => false,
        }
    }

    /// A reminder added from elsewhere (a copy on the Shelf); whether it was (not one without words).
    pub(super) fn reminders_add(&mut self, title: &str) -> bool {
        let added = crate::reminders::add_todo(&mut self.reminders.todo.value, title).is_ok();
        if added {
            self.reminders_saved();
        }
        added
    }

    /// The page came on screen.
    pub(super) fn reminders_shown(&mut self) {
        self.island.reminders.shown();
    }

    /// The page went (another tab, the island closed): those ticked are done now, nothing left half way.
    pub(super) fn reminders_left(&mut self) {
        let done = self.island.reminders.leave();
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), PAGE_TIMER);
        }
        let now = now_ms();
        let mut changed = false;
        for id in done {
            changed |= self.reminders.todo.value.set_done(id, true, now);
        }
        if changed {
            self.reminders_saved();
        }
    }

    /// A timed reminder `delay_ms` from now: "remind me in ten minutes to…", as the assistant asks isled
    /// (`Reminders1.Add`). Nothing else sets one, on GNOME as here. Its id; none when blank, when fifty wait
    /// already, or more than a week away.
    pub(super) fn remind(&mut self, text: &str, delay_ms: i64) -> Option<u64> {
        let id =
            crate::reminders::remind(&mut self.reminders.timed.value, text, delay_ms, now_ms())?;
        let _ = self.reminders.timed.save();
        self.reminders_tick();
        Some(id)
    }

    /// The assistant cancels a timed reminder; whether it was there.
    pub(super) fn reminder_cancel(&mut self, id: u64) -> bool {
        if !self.reminders.timed.value.dismiss(id) {
            return false;
        }
        let _ = self.reminders.timed.save();
        self.reminders_tick();
        true
    }

    /// The assistant adds a to-do; its id, or why not.
    pub(super) fn todo_add(&mut self, title: &str) -> Result<u64, String> {
        let id = crate::reminders::add_todo(&mut self.reminders.todo.value, title)?;
        self.reminders_saved();
        Ok(id)
    }

    /// The assistant ticks a to-do off; whether it was there, and open.
    pub(super) fn todo_done(&mut self, id: u64) -> bool {
        let done = self.reminders.todo.value.set_done(id, true, now_ms());
        if done {
            self.reminders_saved();
        }
        done
    }

    /// The assistant deletes a to-do; whether it was there.
    pub(super) fn todo_remove(&mut self, id: u64) -> bool {
        let removed = self.reminders.todo.value.remove(id);
        if removed {
            self.reminders_saved();
        }
        removed
    }

    /// The alert on show is a reminder and no one is there to see it: it stays, its time not running (alerts.js's
    /// `sticky`, controller.js's `_timeAlert`), looked at again in a moment; once someone is back, it has its whole
    /// time again. None when it may go.
    pub(super) fn reminder_waits(&mut self) -> Option<u32> {
        let reminder = self.island.state == State::Alert
            && self
                .island
                .alerts
                .shown
                .as_ref()
                .is_some_and(|alert| STICKY.contains(&alert.key));
        if !reminder {
            self.reminders.waited = false;
            return None;
        }
        if away() {
            self.reminders.waited = true;
            return Some(AWAY_LOOK_MS);
        }
        std::mem::take(&mut self.reminders.waited).then_some(REMINDER_MS)
    }

    /// The list changed: saved, and shown.
    fn reminders_saved(&mut self) {
        self.reminders.save_todo();
        self.reminders_show();
    }

    fn reminders_show(&mut self) {
        self.island.reminders.set_list(&self.reminders.todo.value);
        self.island.changed(&self.graphics, &self.settings);
    }

    /// Those ticked that folded away are done (tasks.js's SetDone after LEAVE_MS); the next one awaited.
    fn reminders_folded(&mut self) {
        let gone = self.island.reminders.folded_away();
        let now = now_ms();
        let mut changed = false;
        for id in gone {
            changed |= self.reminders.todo.value.set_done(id, true, now);
        }
        if changed {
            self.reminders_saved();
        }
        self.reminders_page_timer();
    }

    /// The page's timer for the next ticked reminder to fold away or be gone (frames are drawn meanwhile).
    fn reminders_page_timer(&mut self) {
        let hwnd = self.island.hwnd;
        unsafe {
            match self.island.reminders.next_moment() {
                Some(wait) => {
                    SetTimer(
                        Some(hwnd),
                        PAGE_TIMER,
                        (wait.as_millis() as u32).max(10),
                        None,
                    );
                }
                None => {
                    let _ = KillTimer(Some(hwnd), PAGE_TIMER);
                }
            }
        }
    }

    /// The lists' time came: a new day drops yesterday's ticked ones (isled's midnight), a timed reminder due shows.
    pub(super) fn reminders_tick(&mut self) {
        let now = now_ms();
        let today = start_of_day(now);
        if today != self.reminders.today {
            self.reminders.today = today;
            if self.reminders.todo.value.drop_done_before(today) {
                self.reminders_saved();
            }
        }
        self.reminders_alerts(now);
        self.reminders_wake(now);
    }

    /// Each due reminder handed to the island as an alert, and kept until it was on screen (isled keeps it until
    /// the island says so: reminders.js's `done`), so one that couldn't show (the island open, hidden by a game,
    /// or many due at once) shows later.
    fn reminders_alerts(&mut self, now: i64) {
        // One handed over is on show: seen now, with GNOME's chime (its `onShown`).
        if let Some(id) = self.reminder_on_show()
            && let Some(at) = self
                .reminders
                .posted
                .iter()
                .position(|posted| *posted == id)
        {
            self.reminders.posted.remove(at);
            self.reminder_seen(id);
        }
        // Open, the island let go of the alerts waiting; closed, it had none left to show: those handed to it
        // are handed again.
        if self.island.state != State::Alert {
            self.reminders.posted.clear();
        }
        // Open, the page is there to see; the computer locked, or a full-screen app in front with Settings
        // keeping alerts off it, no one would see it.
        if self.island.state == State::Open || self.unseen() {
            return;
        }
        let due: Vec<(u64, String)> = crate::reminders::due(&self.reminders.timed.value, now)
            .filter(|r| !self.reminders.posted.contains(&r.id))
            .map(|r| {
                (
                    r.id,
                    r.text.chars().take(crate::reminders::MAX_TEXT).collect(),
                )
            })
            .collect();
        for (id, text) in due {
            self.post(Alert {
                key: KEY,
                id: id.to_string(),
                lead: Lead::Icon("isle-bell"),
                // A bell ringing (alerts.js's `reminder`).
                motion: Some(crate::motion::IconMotion::Ring),
                title: text,
                // Its words are the point: two lines, as a meeting's title.
                title_lines: 2,
                subtitle: "Reminder".to_owned(),
                tone: None,
                action: None,
                millis: REMINDER_MS,
                page: None,
                trail: super::osd::Trail::None,
                ..Default::default()
            });
            if self.reminder_on_show() == Some(id) {
                self.reminder_seen(id);
            } else {
                self.reminders.posted.push(id);
            }
        }
    }

    /// The timed reminder whose alert is on show, if one is.
    fn reminder_on_show(&self) -> Option<u64> {
        (self.island.state == State::Alert)
            .then_some(self.island.alerts.shown.as_ref())
            .flatten()
            .filter(|alert| alert.key == KEY)
            .and_then(|alert| alert.id.parse().ok())
    }

    /// A timed reminder's alert came on screen: kept no longer, and GNOME's chime (`chimes`) plays.
    fn reminder_seen(&mut self, id: u64) {
        self.reminders.seen(id);
        self.chime();
    }

    /// Whether no one could see an alert now: the computer locked, or a full-screen app in front of the island
    /// with Settings keeping alerts off it.
    fn unseen(&self) -> bool {
        (self.island.hidden && !self.settings.alerts_over_fullscreen) || locked()
    }

    /// Its times: the clock timer for the lists' next moment (the next reminder due, the day's end), and while one
    /// due waits for the island, a look again in a moment.
    fn reminders_wake(&mut self, now: i64) {
        let timed = &self.reminders.timed.value;
        let next_day = next_day(self.reminders.today);
        let at = crate::reminders::next_due(timed, now).map_or(next_day, |due| due.min(next_day));
        let waiting =
            !self.reminders.posted.is_empty() || crate::reminders::due(timed, now).next().is_some();
        let retry = waiting.then(|| {
            if self.unseen() {
                AWAY_RETRY_MS
            } else {
                RETRY_MS
            }
        });
        let nap = match &self.reminders.clock {
            Some(clock) => {
                clock.set(at);
                None
            }
            None => Some(match crate::reminders::next_due(timed, now) {
                Some(_) => (at - now + 50).min(NAP_MS),
                None => (at - now).min(DAY_NAP_MS),
            }),
        };
        let wait = retry.into_iter().chain(nap).min();
        unsafe {
            match wait {
                Some(wait) => {
                    SetTimer(
                        Some(self.island.hwnd),
                        DUE_TIMER,
                        wait.clamp(10, i64::from(u32::MAX)) as u32,
                        None,
                    );
                }
                None => {
                    let _ = KillTimer(Some(self.island.hwnd), DUE_TIMER);
                }
            }
        }
    }
}

impl Service {
    /// The to-dos and the timed reminders, for the assistant to tell the AI of.
    pub(super) fn lists(&self) -> (&TodoList, &Reminders) {
        (&self.todo.value, &self.timed.value)
    }

    fn save_todo(&self) {
        let _ = self.todo.save();
    }

    /// A timed reminder was on screen: kept no longer (isled's `Dismiss`).
    fn seen(&mut self, id: u64) {
        if self.timed.value.dismiss(id) {
            let _ = self.timed.save();
        }
    }
}

/// Whether no one is there: nothing touched for IDLE_MS, or the computer locked.
fn away() -> bool {
    let mut input = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let idle = unsafe {
        GetLastInputInfo(&mut input).as_bool()
            && GetTickCount().wrapping_sub(input.dwTime) >= IDLE_MS
    };
    idle || locked()
}

/// Whether the computer is locked, as Windows' session says.
fn locked() -> bool {
    let mut buffer = PWSTR::null();
    let mut bytes = 0u32;
    unsafe {
        if WTSQuerySessionInformationW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        )
        .is_err()
            || buffer.is_null()
        {
            return false;
        }
        let info = buffer.0 as *const WTSINFOEXW;
        let locked = bytes as usize >= size_of::<WTSINFOEXW>()
            && (*info).Level == 1
            && (*info).Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
        WTSFreeMemory(buffer.0.cast());
        locked
    }
}

/// The first millisecond of the day `at` (epoch ms) falls on, by Windows' time zone and its summer time rules (as
/// isled's `start_of_today`); the day in UTC should Windows not say.
fn start_of_day(at: i64) -> i64 {
    let fallback = at - at.rem_euclid(86_400_000);
    let ticks = (at.max(0) as u64) * 10_000 + EPOCH_TICKS;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut utc, mut local, mut back) = (
        SYSTEMTIME::default(),
        SYSTEMTIME::default(),
        SYSTEMTIME::default(),
    );
    let mut midnight = FILETIME::default();
    unsafe {
        if FileTimeToSystemTime(&file, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
        {
            return fallback;
        }
        local.wHour = 0;
        local.wMinute = 0;
        local.wSecond = 0;
        local.wMilliseconds = 0;
        if TzSpecificLocalTimeToSystemTime(None, &local, &mut back).is_err()
            || SystemTimeToFileTime(&back, &mut midnight).is_err()
        {
            return fallback;
        }
    }
    let ticks = (u64::from(midnight.dwHighDateTime) << 32) | u64::from(midnight.dwLowDateTime);
    (ticks.saturating_sub(EPOCH_TICKS) / 10_000) as i64
}

/// The day after the one starting at `today`: a day is 23 to 25 hours long, so 25 hours on is always in it.
fn next_day(today: i64) -> i64 {
    start_of_day(today + 25 * 3_600_000)
}
