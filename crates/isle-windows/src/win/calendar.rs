// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the Calendar page knows on Windows, and what the app does with its clicks.
//!
//! Isle's own events are kept in %APPDATA%\Isle\calendar.json, by isle-core's rules (what a typed line reads as, what
//! is kept). The events of Windows' own calendars (the accounts of its Calendar and Outlook apps) are read with
//! Windows.ApplicationModel.Appointments on a thread of their own, for the month shown, the day picked, and today
//! and tomorrow (for the alerts), and read again when Windows says they changed. Windows asks an app that reads
//! calendars for its package, with the appointments capability: without it, or with calendar access turned off,
//! the page shows Isle's own events and says why under "No events". Windows' additional clocks are the page's world
//! clocks, and its region the week's first day and days of rest, both followed in the registry. An alert comes
//! before each event with a time, and another as it starts, as the GNOME island's, at a time set on Windows' clock
//! (not a wait, which stops while the computer sleeps): nothing runs meanwhile.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use isle_core::calendar::Calendar;
use windows::ApplicationModel::Appointments::{
    AppointmentManager, AppointmentProperties, AppointmentStore, AppointmentStoreAccessType,
    FindAppointmentsOptions,
};
use windows::Foundation::{DateTime, TimeSpan, TypedEventHandler};
use windows::Win32::Foundation::{
    APPMODEL_ERROR_NO_PACKAGE, E_ACCESSDENIED, ERROR_SUCCESS, FILETIME, HWND, LPARAM, SYSTEMTIME,
    WPARAM,
};
use windows::Win32::Globalization::{
    GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK, LOCALE_SISO3166CTRYNAME,
};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME,
    RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::System::Threading::{
    CloseThreadpoolTimer, CreateThreadpoolTimer, PTP_CALLBACK_INSTANCE, PTP_TIMER,
    SetThreadpoolTimer, WaitForThreadpoolTimerCallbacks,
};
use windows::Win32::System::Time::{
    DYNAMIC_TIME_ZONE_INFORMATION, EnumDynamicTimeZoneInformation, FileTimeToSystemTime,
    GetDynamicTimeZoneInformation, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTimeEx,
    TzSpecificLocalTimeToSystemTimeEx,
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    KillTimer, PostMessageW, SW_SHOWNORMAL, SetTimer, WM_APP,
};
use windows::core::{HSTRING, PCWSTR, w};

use isle_core::calendar::parse;

use super::App;
use super::alert::{Alert, Lead};
use super::pages::calendar::{Access, Ask, CalendarPage, City, Editing};
use super::pages::{Action, Kind};
use crate::calendar::{
    self as rules, ALARM_NAP_MS, Appointment, DAY_MS, Day, MINUTE_MS, START_GRACE_MS, SYSTEM_COLOR,
    View, Wall, alarms_done, alert_subtitle, alert_title, events_on, forget, hhmm, next_alarm,
    occurrence,
};
use crate::layout::State;

/// What its work off the island's thread sends the island's window: Windows' calendars, its clocks or its week
/// changed (wParam 0), an event's alarm is due (ALARM_DUE), or a new day has begun (DAY_BEGUN).
pub const MESSAGE: u32 = WM_APP + 9;
const ALARM_DUE: usize = 1;
const DAY_BEGUN: usize = 2;
/// Its timers' ids on the island's window, 16 and 17: the next event's alarm and the next day, waited for so only
/// where Windows' thread pool has no timer for Isle (the alarm then in naps, ALARM_NAP_MS).
pub const TIMERS: [usize; 2] = [16, 17];
const ALARM_TIMER: usize = TIMERS[0];
const DAY_TIMER: usize = TIMERS[1];
/// How late Windows may ring a timer set on its clock, to ring it with others it has then (an alert a second late
/// is not late).
const TIMER_SLACK_MS: u32 = 1000;
/// An event's alert shows this long (REMINDER_DURATION).
const EVENT_ALERT_MS: u32 = 8000;
/// At most this many of Windows' calendars' events are read for the span: a month of a busy calendar, and more.
const MOST_EVENTS: u32 = 2000;

/// The island's window, for the clock timers' thread pool to tell.
static ISLAND: AtomicUsize = AtomicUsize::new(0);

/// A timer of Windows' thread pool set to a time on Windows' clock (UTC), not to a wait: one due while the computer
/// slept rings as it wakes, and one set across a change to or from daylight saving time rings at the hour shown.
/// It tells the island's window MESSAGE with `what`.
struct ClockTimer(PTP_TIMER);

impl ClockTimer {
    fn new(what: usize) -> Option<Self> {
        unsafe { CreateThreadpoolTimer(Some(ring), Some(what as *mut c_void), None) }
            .ok()
            .map(Self)
    }

    /// Rings at `at` on the wall clock here; false when Windows can't tell when that is.
    fn set(&self, at: Wall) -> bool {
        let Some(ticks) = universal(at).filter(|&ticks| ticks >= 0) else {
            return false;
        };
        let due = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        unsafe { SetThreadpoolTimer(self.0, Some(&due), 0, Some(TIMER_SLACK_MS)) };
        true
    }

    fn stop(&self) {
        unsafe { SetThreadpoolTimer(self.0, None, 0, None) };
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

/// A clock timer rang, on a thread of the pool: the island's window is told.
unsafe extern "system" fn ring(_: PTP_CALLBACK_INSTANCE, what: *mut c_void, _: PTP_TIMER) {
    let island = ISLAND.load(Ordering::Relaxed);
    if island != 0 {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(island as *mut _)),
                MESSAGE,
                WPARAM(what as usize),
                LPARAM(0),
            );
        }
    }
}

/// The island's window, as a number the threads can carry.
#[derive(Clone, Copy)]
struct Window(usize);

impl Window {
    fn tell(self) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as *mut _)), MESSAGE, WPARAM(0), LPARAM(0));
        }
    }
}

/// A week as Windows' region has it: its first day (0 for Sunday) and its days of rest.
type Week = (u32, &'static [u32]);

/// What the threads hand the island: what Windows' calendars allow, their events as last read, Windows' clocks and
/// its week, each taken once.
#[derive(Default)]
struct Shared {
    access: Access,
    events: Option<Vec<Appointment>>,
    cities: Option<Vec<City>>,
    week: Option<Week>,
}

enum Work {
    /// What of Windows' calendars to read, on the wall clock.
    Span(Wall, Wall),
    /// Windows says something in its calendars changed.
    Changed,
    /// Windows' calendars looked at again: access allowed meanwhile in Windows' Settings counts now.
    Again,
    /// Isle's own events, to be written to their file.
    Save(Vec<u8>),
}

/// An event's alarm, as planned: its occurrence (`occurrence`, the alert's id, so the alert at the start takes
/// the place of the one before it), which of its two alarms, and when.
struct Planned {
    id: String,
    phase: rules::Phase,
    at: Wall,
    /// What `next_alarm` remembered it by: `alarmed` keys it done (`alarm_key`).
    key: String,
    title: String,
    start: Wall,
    end: Option<Wall>,
    link: Option<String>,
}

pub struct Service {
    work: Sender<Work>,
    shared: Arc<Mutex<Shared>>,
    /// Isle's own events as loaded, until the page takes them; whether they may be saved (not over a file that
    /// could not be read).
    loaded: Option<Calendar>,
    writable: bool,
    /// The span of Windows' calendars last asked for.
    span: (Wall, Wall),
    /// Windows' additional clocks, shown while Settings says so.
    cities: Vec<City>,
    /// The week's first day and days of rest, as Windows' region has them.
    week: Week,
    /// The alarms gone off (by `occurrence`), and the next one waited for.
    alarmed: HashSet<String>,
    planned: Option<Planned>,
    /// The clock timers for the next alarm and the next day (none where Windows has none for Isle: then the
    /// island's TIMERS).
    alarm: Option<ClockTimer>,
    day: Option<ClockTimer>,
    /// Whether the next day is awaited.
    started: bool,
}

impl Service {
    /// Starts it for the island's window `hwnd`, its files in `dir` (beside Settings).
    pub fn start(hwnd: HWND, dir: &Path) -> Self {
        let path = dir.join("calendar.json");
        let (mut own, writable) = rules::load(&path);
        let today = Day::of(now_wall());
        let span = View::default().span(today);
        let (work, inbox) = channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let window = Window(hwnd.0 as usize);
        ISLAND.store(window.0, Ordering::Relaxed);
        {
            let (again, shared) = (work.clone(), shared.clone());
            let _ = std::thread::Builder::new()
                .name("isle-calendar".into())
                .spawn(move || run(window, inbox, again, shared, path, span));
        }
        {
            let shared = shared.clone();
            let _ = std::thread::Builder::new()
                .name("isle-clocks".into())
                .stack_size(64 * 1024)
                .spawn(move || follow_region(window, shared));
        }
        let mut service = Self {
            work,
            shared,
            loaded: None,
            writable,
            span,
            cities: Vec::new(),
            week: week(),
            alarmed: HashSet::new(),
            planned: None,
            alarm: ClockTimer::new(ALARM_DUE),
            day: ClockTimer::new(DAY_BEGUN),
            started: false,
        };
        if own.forget_old(&today.key()) {
            service.save(&own);
        }
        // The page takes them, and its first alarm is planned, on the first message.
        service.loaded = Some(own);
        window.tell();
        service
    }

    /// Writes Isle's own events, on the calendar's thread.
    fn save(&self, own: &Calendar) {
        if !self.writable {
            return;
        }
        if let Ok(bytes) = serde_json::to_vec(own) {
            let _ = self.work.send(Work::Save(bytes));
        }
    }
}

impl App {
    /// A click on its page.
    pub(super) fn calendar_ask(&mut self, ask: Ask) {
        let today = Day::of(now_wall());
        // Windows' calendars kept away (access turned off in its Settings): looked at again as the page is used,
        // so access allowed meanwhile shows without starting Isle again.
        if self.island.calendar.access == Access::Denied {
            let _ = self.calendar.work.send(Work::Again);
        }
        let page = &mut self.island.calendar;
        match ask {
            Ask::Day(day) => {
                // Picking a day is about its events; another day's start at their top.
                if page.view.selected(today) != day {
                    page.scroll = 0.0;
                }
                page.view.select(day, today);
                page.world = false;
            }
            Ask::Month(step) => page.view.turn(step, today),
            Ask::Today => {
                if page.view.selected(today) != today {
                    page.scroll = 0.0;
                }
                page.view.go_to_today();
                page.world = false;
            }
            // The world clocks in place of the field: what was typed goes with it (`_setShowingWorld`'s
            // `_stopAdding`; the press already took the keyboard back).
            Ask::World | Ask::ShowWorld => {
                page.world = ask == Ask::ShowWorld || !page.world;
                if page.world {
                    page.add.edit.clear();
                }
            }
            // Taken by the island's field (win/field.rs) on the press: the click itself has nothing left to do.
            Ask::Add | Ask::TimeField(_) | Ask::EditField(_) => return,
            // The field's Enter as a click: the line typed, with the times picked.
            Ask::AddEvent => {
                if self.calendar_add() {
                    self.island.calendar.add.edit.clear();
                }
            }
            Ask::Time => {
                // The time row, suggested 9:00–10:00 the first time (or the times the line typed reads as,
                // `_pickTime`); its words then stay the event's title.
                if !page.time_open && !page.time_set() {
                    page.time_start.edit.set_text("09:00");
                    page.time_end.edit.set_text("10:00");
                    let draft = page.add.edit.text().trim().to_owned();
                    if let Some(parsed) = parse(&draft)
                        && let Some(start) = parsed.start
                    {
                        page.add.edit.set_text(&parsed.title);
                        page.time_start
                            .edit
                            .set_text(&isle_core::calendar::format_time(start));
                        page.time_end.edit.set_text(
                            &parsed
                                .end
                                .map(isle_core::calendar::format_time)
                                .unwrap_or_default(),
                        );
                    }
                }
                page.time_open = !page.time_open;
                page.time_error = None;
            }
            // Only with a title to add (the button is dimmed until then).
            Ask::AllDay if !page.add.edit.text().trim().is_empty() => {
                page.time_all_day = !page.time_all_day;
                page.time_error = None;
            }
            Ask::AllDay => return,
            Ask::Edit(id) => {
                let Some(event) = page
                    .own
                    .events()
                    .iter()
                    .find(|event| event.id == id && event.send.is_none())
                else {
                    return;
                };
                let field = |placeholder: &'static str, text: &str, max: usize| {
                    let mut field = super::field::Field::new(placeholder, max);
                    field.edit.set_text(text);
                    field
                };
                let short = super::pages::calendar::SHORT_MAX;
                page.editing = Some(Editing {
                    id,
                    title: field("Title", &event.title, 200),
                    date: field("YYYY-MM-DD", &event.date, short),
                    start: field("All day", event.start.as_deref().unwrap_or(""), short),
                    end: field("Optional", event.end.as_deref().unwrap_or(""), short),
                    status: "Isle Calendar".to_owned(),
                });
                page.time_open = false;
                page.time_error = None;
            }
            Ask::EditCancel => page.editing = None,
            Ask::EditSave => {
                self.calendar_save_edit();
            }
            Ask::Remove(id) => {
                if !page.own.remove(id) {
                    return;
                }
                self.calendar.save(&self.island.calendar.own);
                self.calendar_plan();
            }
            Ask::Accounts => {
                let settings = match page.access {
                    Access::Denied => "ms-settings:privacy-calendar",
                    _ => "ms-settings:emailandaccounts",
                };
                open(settings.to_owned());
                self.island
                    .go(&self.graphics, State::Closed, &self.settings);
                self.follow_ticks();
                return;
            }
            Ask::Join(link) => {
                open(link);
                if self.island.state == State::Alert {
                    self.alert_done();
                }
                return;
            }
            Ask::Row => return,
        }
        self.calendar_span(today);
        self.calendar_changed();
    }

    /// What one of the page's fields said; whether typing in it goes on (calendar.js's `_add` and `_stopAdding`,
    /// `_timeFields`' entries, the edit form's): Enter adds the line — with the times picked in the time row, open
    /// or not — or saves the form, Esc closes the row or the form (clears the field) and gives the keyboard
    /// back; a press elsewhere on the page leaves what is typed, and leaving the page (the island closed,
    /// another tab) clears it (`onDeactivate`).
    pub(super) fn calendar_field(&mut self, which: u8, said: super::field::Said) -> bool {
        use super::field::Said;
        match (which, said) {
            (0..=2, Said::Enter) => {
                if self.calendar_add() {
                    self.island.calendar.add.edit.clear();
                } else {
                    // A bad time's error under the row: the island grows for it.
                    self.calendar_changed();
                }
                true
            }
            (0, Said::Escape) => {
                self.island.calendar.add.edit.clear();
                false
            }
            (1 | 2, Said::Escape) => {
                self.island.calendar.time_open = false;
                self.island.calendar.time_error = None;
                self.calendar_changed();
                false
            }
            // The Time button reads the times typed: the island fits it again (`wanted_width`).
            (1 | 2, Said::Left) => {
                self.calendar_changed();
                false
            }
            (3..=6, Said::Enter) => !self.calendar_save_edit(),
            (3..=6, Said::Escape) => {
                self.island.calendar.editing = None;
                self.calendar_changed();
                false
            }
            (0, Said::Left) => {
                let shown = self.island.state == State::Open
                    && !self.island.hidden
                    && self.island.page() == Kind::Calendar;
                if !shown {
                    self.island.calendar.add.edit.clear();
                }
                false
            }
            (_, _) => false,
        }
    }

    /// Adds the line typed in the page's field to the day picked — with the times picked in the time row, open or
    /// not (`from_fields`), else read by isle-core (its time, if it has one) — and scrolls the list to it
    /// (`_reveal`); whether it was taken (a line with no title or a bad time isn't, its error said under the row).
    fn calendar_add(&mut self) -> bool {
        use isle_core::calendar::Parsed;
        let today = Day::of(now_wall());
        let page = &mut self.island.calendar;
        let typed = page.add.edit.text().trim().to_owned();
        if typed.is_empty() {
            return false;
        }
        let day = page.view.selected(today);
        let added = match crate::calendar::picked_time(
            page.time_all_day,
            page.time_start.edit.text(),
            page.time_end.edit.text(),
        ) {
            None => page.own.add(&day.key(), &typed),
            Some(Ok((start, end))) => Parsed::from_fields(&typed, &start, &end)
                .and_then(|parsed| page.own.add_parsed(&day.key(), parsed)),
            // A bad time opens the row with its error, GNOME's words (`_add`'s check).
            Some(Err(error)) => {
                page.time_open = true;
                page.time_error = Some(error.to_owned());
                return false;
            }
        };
        let Ok(id) = added else {
            return false;
        };
        page.own.forget_old(&today.key());
        page.reveal(day, id);
        page.time_open = false;
        page.time_start.edit.clear();
        page.time_end.edit.clear();
        page.time_all_day = false;
        page.time_error = None;
        self.calendar.save(&self.island.calendar.own);
        self.calendar_plan();
        self.calendar_changed();
        true
    }

    /// Saves the edit form's fields to its event (`from_fields` + `update`); whether it went (the form closes)
    /// or stays open with its error in the status line.
    fn calendar_save_edit(&mut self) -> bool {
        use isle_core::calendar::{AddError, Parsed};
        let today = Day::of(now_wall());
        let page = &mut self.island.calendar;
        let Some(form) = &page.editing else {
            return false;
        };
        let id = form.id;
        let title = form.title.edit.text().trim().to_owned();
        let date = form.date.edit.text().trim().to_owned();
        let start = form.start.edit.text().trim().to_owned();
        let end = form.end.edit.text().trim().to_owned();
        let refused = |page: &mut CalendarPage, error: &str| {
            if let Some(form) = page.editing.as_mut() {
                form.status = error.to_owned();
            }
            false
        };
        // The same check the time row makes first, in its words (`_add`).
        let (at, to) = (hhmm(&start), hhmm(&end));
        if (!start.is_empty() && at.is_none()) || (!end.is_empty() && to.is_none()) {
            return refused(page, "Use HH:MM in 24-hour time");
        }
        if let (Some(at), Some(to)) = (at, to)
            && to <= at
        {
            return refused(page, "End time must be after start time");
        }
        let parsed = match Parsed::from_fields(&title, &start, &end) {
            Ok(parsed) => parsed,
            Err(AddError::NoTitle) => return refused(page, "Give the event a title"),
            Err(_) => return refused(page, "Could not save event"),
        };
        match page.own.update(id, &date, parsed) {
            Ok(true) => {}
            Err(AddError::BadDate) => return refused(page, "Use YYYY-MM-DD for the date"),
            // Gone meanwhile (or refused): the form closes, the list shows what is.
            Ok(false) | Err(_) => {
                page.editing = None;
                self.calendar_changed();
                return true;
            }
        }
        page.editing = None;
        let day = Day::parse(&date);
        self.calendar.save(&self.island.calendar.own);
        self.calendar_plan();
        if let Some(day) = day {
            self.island.calendar.view.select(day, today);
        }
        self.calendar_changed();
        true
    }

    /// The assistant adds an event of Isle's own on `date` ("2026-11-30"), its time read from `text` as a typed
    /// line's is; its id, or why not, in words for the AI.
    pub(super) fn calendar_add_on(&mut self, date: &str, text: &str) -> Result<u64, &'static str> {
        use isle_core::calendar::AddError;
        let today = Day::of(now_wall());
        let page = &mut self.island.calendar;
        let id = page
            .own
            .add(date.trim(), text.trim())
            .map_err(|why| match why {
                AddError::BadDate => "date must be a real day written YYYY-MM-DD",
                AddError::NoTitle => "text must name the event, not only its time",
                AddError::BadTime => "use HH:MM and put the end after the start",
            })?;
        page.own.forget_old(&today.key());
        self.calendar.save(&self.island.calendar.own);
        self.calendar_plan();
        self.calendar_changed();
        Ok(id)
    }

    /// The assistant deletes one of Isle's own events; whether it was there.
    pub(super) fn calendar_remove(&mut self, id: u64) -> bool {
        if !self.island.calendar.own.remove(id) {
            return false;
        }
        self.calendar.save(&self.island.calendar.own);
        self.calendar_plan();
        self.calendar_changed();
        true
    }

    /// Its MESSAGE came: what Windows' calendars, clocks or week hold now, shown if it changed; or one of its clock
    /// timers rang.
    pub(super) fn calendar_message(&mut self, wparam: WPARAM, _lparam: LPARAM) {
        match wparam.0 {
            ALARM_DUE => return self.calendar_alarm(),
            DAY_BEGUN => return self.calendar_day(),
            _ => {}
        }
        let mut changed = false;
        let (access, events, cities, week) = match self.calendar.shared.lock() {
            Ok(mut shared) => (
                shared.access,
                shared.events.take(),
                shared.cities.take(),
                shared.week.take(),
            ),
            Err(_) => return,
        };
        if let Some(week) = week {
            self.calendar.week = week;
        }
        let page = &mut self.island.calendar;
        if let Some(own) = self.calendar.loaded.take() {
            page.own = own;
            changed = true;
        }
        changed |= page.set_week(self.calendar.week.0, self.calendar.week.1);
        if page.access != access {
            page.access = access;
            changed = true;
        }
        if let Some(events) = events.filter(|events| *events != page.system) {
            page.system = events;
            changed = true;
        }
        if let Some(cities) = cities {
            self.calendar.cities = cities;
        }
        changed |= self.calendar_cities();
        if !self.calendar.started {
            self.calendar.started = true;
            self.calendar_next_day();
        }
        self.calendar_plan();
        if changed {
            self.calendar_changed();
        }
    }

    /// One of its TIMERS fired (where Windows' thread pool gave no clock timer): the next event's alarm, or a new
    /// day.
    pub(super) fn calendar_timer(&mut self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), id);
        }
        if id == ALARM_TIMER {
            self.calendar_alarm();
        } else {
            self.calendar_day();
        }
    }

    /// A new day: today picked moves on with it; its events (and tomorrow's) asked for the alarms.
    fn calendar_day(&mut self) {
        self.island.calendar.view.follow_today();
        self.calendar_plan();
        self.calendar_next_day();
        self.calendar_changed();
    }

    /// What the page shows changed: drawn again while it is on the open island (otherwise nothing of it shows; it
    /// is drawn as it is when it does).
    fn calendar_changed(&mut self) {
        if self.island.state == State::Open && self.island.page() == Kind::Calendar {
            self.island.changed(&self.graphics, &self.settings);
        }
    }

    /// Settings changed: the alarms as they say now, the world clocks shown or not.
    pub(super) fn calendar_settings(&mut self) {
        if self.calendar_cities() {
            self.calendar_changed();
        }
        self.calendar_plan();
    }

    /// The world clocks on the page while Settings shows them; with none left, back to the events. Whether they
    /// changed.
    fn calendar_cities(&mut self) -> bool {
        let shown = if self.settings.world_clocks {
            self.calendar.cities.clone()
        } else {
            Vec::new()
        };
        let page = &mut self.island.calendar;
        if page.cities == shown {
            return false;
        }
        if shown.is_empty() {
            page.world = false;
        }
        page.cities = shown;
        true
    }

    /// Asks for what the page shows of Windows' calendars, when that is another span.
    fn calendar_span(&mut self, today: Day) {
        let span = self.island.calendar.view.span(today);
        if span != self.calendar.span {
            self.calendar.span = span;
            let _ = self.calendar.work.send(Work::Span(span.0, span.1));
        }
    }

    /// Waits for the next day (a second into it), on Windows' clock; else as long as that is now.
    fn calendar_next_day(&mut self) {
        let now = now_wall();
        let at = Day::of(now).add(1).start() + 1000;
        if self.calendar.day.as_ref().is_some_and(|day| day.set(at)) {
            return;
        }
        unsafe {
            SetTimer(
                Some(self.island.hwnd),
                DAY_TIMER,
                (at - now).clamp(10, 0x7FFF_FFFF) as u32,
                None,
            );
        }
    }

    /// Waits for the next event's alarm, yesterday's to tomorrow's, to alert of it as Settings says — its lead
    /// before the event and again as it starts (`_scheduleAlarm`): on Windows' clock, or else in naps, planned
    /// again after each.
    pub(super) fn calendar_plan(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), ALARM_TIMER);
        }
        if let Some(alarm) = &self.calendar.alarm {
            alarm.stop();
        }
        self.calendar.planned = None;
        let now = now_wall();
        forget(&mut self.calendar.alarmed, now);
        // Today and tomorrow read, even when the day's timer comes late (the computer slept through midnight).
        let today = Day::of(now);
        self.calendar_span(today);
        if !self.settings.event_alerts {
            return;
        }
        let lead = i64::from(self.settings.event_alert_minutes) * MINUTE_MS;
        let page = &self.island.calendar;
        // Yesterday too: an event whose start is a moment past (the computer slept) still gets its start alert.
        let mut events = events_on(today.add(-1), &page.system, page.own.events());
        events.extend(events_on(today, &page.system, page.own.events()));
        events.extend(events_on(today.add(1), &page.system, page.own.events()));
        let Some(next) = next_alarm(&events, lead, now, &self.calendar.alarmed) else {
            return;
        };
        let planned = Planned {
            id: occurrence(next.event),
            phase: next.phase,
            at: next.at,
            key: next.key,
            title: next.event.title.to_owned(),
            start: next.event.start,
            end: next.event.end,
            link: next.event.link.map(str::to_owned),
        };
        let at = planned.at;
        self.calendar.planned = Some(planned);
        if self
            .calendar
            .alarm
            .as_ref()
            .is_some_and(|alarm| alarm.set(at))
        {
            return;
        }
        let wait = (at - now).clamp(10, ALARM_NAP_MS);
        unsafe {
            SetTimer(Some(self.island.hwnd), ALARM_TIMER, wait as u32, None);
        }
    }

    /// The alarm rang (or its nap is over): its alert if its time has come and it isn't already done or past its
    /// grace (the event began a while ago, as after a sleep), and the next planned.
    fn calendar_alarm(&mut self) {
        let now = now_wall();
        let due = self
            .calendar
            .planned
            .take()
            .filter(|planned| planned.at <= now);
        if let Some(planned) = due
            && planned.start + START_GRACE_MS > now
            && !self.calendar.alarmed.contains(&planned.key)
        {
            self.calendar.alarmed.extend(alarms_done(
                &planned.id,
                planned.phase,
                planned.start,
                now,
            ));
            self.calendar_alert(&planned, now);
        }
        self.calendar_plan();
    }

    /// An event starts soon (or just did): its alert, blue, with Join when it has a meeting link (alerts.js's
    /// `meeting`). Id'd by the event's occurrence, so the alert at its start takes the place of the one before it
    /// on screen or in the queue.
    fn calendar_alert(&mut self, planned: &Planned, now: Wall) {
        let twelve = super::twelve_hour(&self.settings);
        let link = planned.link.as_deref();
        self.post(Alert {
            key: "meeting",
            motion: Some(crate::motion::IconMotion::Bounce),
            id: planned.id.clone(),
            lead: Lead::Icon(if link.is_some() {
                "isle-video-symbolic"
            } else {
                "isle-calendar"
            }),
            title: alert_title(&planned.title, planned.start, now),
            subtitle: alert_subtitle(planned.start, planned.end, twelve, link),
            tone: Some(crate::look::accent()),
            action: planned
                .link
                .clone()
                .map(|link| ("Join", Action::Calendar(Ask::Join(link)))),
            millis: EVENT_ALERT_MS,
            page: Some(Kind::Calendar),
            trail: super::osd::Trail::None,
            ..Default::default()
        });
    }
}

/// Opens a link or one of Windows' Settings pages, on a thread of its own: starting the browser never holds the
/// island up.
fn open(link: String) {
    let _ = std::thread::Builder::new()
        .name("isle-open".into())
        .spawn(move || unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let _ = ShellExecuteW(
                None,
                w!("open"),
                &HSTRING::from(link),
                None,
                None,
                SW_SHOWNORMAL,
            );
            if com {
                CoUninitialize();
            }
        });
}

/// One of Windows' locale's values, for the user's own locale.
fn locale(kind: u32) -> String {
    let mut buffer = [0u16; 16];
    let length = unsafe { GetLocaleInfoEx(PCWSTR::null(), kind, Some(&mut buffer)) };
    let length = (length.max(1) as usize - 1).min(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

/// Whether Isle runs with its package (Windows reads calendars only for an app that has one).
fn packaged() -> bool {
    let mut length = 0u32;
    unsafe { GetCurrentPackageFullName(&mut length, None) != APPMODEL_ERROR_NO_PACKAGE }
}

/// The calendar's thread: Windows' calendars asked for once, read for the span asked and again as they change,
/// and Isle's own events written to their file.
fn run(
    window: Window,
    inbox: Receiver<Work>,
    again: Sender<Work>,
    shared: Arc<Mutex<Shared>>,
    path: PathBuf,
    mut span: (Wall, Wall),
) {
    let ready = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let mut store = if ready {
        open_store(&again, &shared, window)
    } else {
        None
    };
    if let Some(store) = &store {
        read(store, span, &shared, window);
    }
    // Turned down: asked again as the page asks for another span (another month, a new day) or is used while
    // they are kept away, so access allowed meanwhile in Windows' Settings counts without starting Isle again.
    let retry = ready && store.is_none() && packaged();
    while let Ok(first) = inbox.recv() {
        // All that came meanwhile, at once: one read, one write.
        let (mut stale, mut asked, mut save) = (false, false, None);
        for work in std::iter::once(first).chain(inbox.try_iter()) {
            match work {
                Work::Span(begin, end) => {
                    stale |= (begin, end) != span;
                    asked = true;
                    span = (begin, end);
                }
                Work::Changed => stale = true,
                Work::Again => (stale, asked) = (true, true),
                Work::Save(bytes) => save = Some(bytes),
            }
        }
        if let Some(bytes) = save {
            let _ = rules::write(&path, &bytes);
        }
        if retry && asked && store.is_none() {
            store = open_store(&again, &shared, window);
            stale |= store.is_some();
        }
        if let (true, Some(store)) = (stale, &store) {
            read(store, span, &shared, window);
        }
    }
}

/// Windows' calendars, read only, followed as they change; or why not.
fn open_store(
    again: &Sender<Work>,
    shared: &Mutex<Shared>,
    window: Window,
) -> Option<AppointmentStore> {
    let found = if packaged() {
        AppointmentManager::RequestStoreAsync(AppointmentStoreAccessType::AllCalendarsReadOnly)
            .and_then(|request| request.join())
            .map_err(|_| Access::Denied)
    } else {
        Err(Access::Unavailable)
    };
    match found {
        Ok(store) => {
            let changed = again.clone();
            let _ = store.StoreChanged(&TypedEventHandler::new(move |_, _| {
                let _ = changed.send(Work::Changed);
                Ok(())
            }));
            // Changes are told only while Windows tracks them for Isle.
            if let Ok(tracker) = store.ChangeTracker() {
                let _ = tracker.Enable();
            }
            Some(store)
        }
        Err(access) => {
            if let Ok(mut shared) = shared.lock() {
                shared.access = access;
            }
            window.tell();
            None
        }
    }
}

/// Reads the span's events, and hands them to the island.
fn read(store: &AppointmentStore, span: (Wall, Wall), shared: &Mutex<Shared>, window: Window) {
    let (access, events) = match fetch(store, span) {
        Ok(found) => found,
        // Calendar access turned off since: nothing of them is shown.
        Err(err) if err.code() == E_ACCESSDENIED => (Access::Denied, Vec::new()),
        // Windows' calendar service failing for a moment: what was read stays, until it changes again.
        Err(_) => return,
    };
    // What changed is taken in: Windows keeps no list of it for Isle.
    if let Ok(reader) = store.ChangeTracker().and_then(|t| t.GetChangeReader()) {
        let _ = reader.AcceptChanges();
    }
    if let Ok(mut shared) = shared.lock() {
        shared.access = access;
        shared.events = Some(events);
    }
    window.tell();
}

/// The calendars' colours, and the events of the span, each with its colour and its meeting link (looked for as
/// isled looks: the meeting's own link, the event's address, its place, its notes).
fn fetch(
    store: &AppointmentStore,
    (begin, end): (Wall, Wall),
) -> windows::core::Result<(Access, Vec<Appointment>)> {
    let mut colors = HashMap::new();
    let mut any = false;
    for calendar in store.FindAppointmentCalendarsAsync()?.join()? {
        if calendar.IsHidden().unwrap_or(false) {
            continue;
        }
        any = true;
        if let (Ok(id), Ok(color)) = (calendar.LocalId(), calendar.DisplayColor()) {
            colors.insert(id.to_string_lossy(), [color.R, color.G, color.B]);
        }
    }
    if !any {
        return Ok((Access::NoCalendars, Vec::new()));
    }
    let options = FindAppointmentsOptions::new()?;
    let wanted = options.FetchProperties()?;
    for property in [
        AppointmentProperties::Subject()?,
        AppointmentProperties::StartTime()?,
        AppointmentProperties::Duration()?,
        AppointmentProperties::AllDay()?,
        AppointmentProperties::Location()?,
        AppointmentProperties::Details()?,
        AppointmentProperties::OnlineMeetingLink()?,
        AppointmentProperties::Uri()?,
        AppointmentProperties::IsCanceledMeeting()?,
    ] {
        wanted.Append(&property)?;
    }
    options.SetMaxCount(MOST_EVENTS)?;
    let (Some(from), Some(to)) = (universal(begin), universal(end)) else {
        return Ok((Access::Read, Vec::new()));
    };
    let found = store
        .FindAppointmentsAsyncWithOptions(
            DateTime {
                universal_time: from,
            },
            TimeSpan {
                duration: (to - from).max(0),
            },
            &options,
        )?
        .join()?;
    let text = |value: windows::core::Result<HSTRING>| {
        value.map(|t| t.to_string_lossy()).unwrap_or_default()
    };
    let zone = here();
    let mut events = Vec::new();
    for item in found {
        let Ok(start) = item.StartTime() else {
            continue;
        };
        let length = item.Duration().map_or(0, |d| d.duration).max(0);
        let (Some(first), Some(last)) = (
            wall_of_universal(&zone, start.universal_time),
            wall_of_universal(&zone, start.universal_time.saturating_add(length)),
        ) else {
            continue;
        };
        let (start, end) = if item.AllDay().unwrap_or(false) {
            // Whole days from the midnight nearest its start, whatever zone it was made in.
            let day = Day::of(first + DAY_MS / 2);
            let days = ((length as f64 / (DAY_MS as f64 * 10_000.0)).round() as i64).max(1);
            (day.start(), day.add(days).start())
        } else {
            (first, last.max(first))
        };
        let calendar = text(item.CalendarId());
        let uri = item
            .Uri()
            .and_then(|uri| uri.AbsoluteUri())
            .map(|t| t.to_string_lossy())
            .unwrap_or_default();
        let texts = [
            text(item.OnlineMeetingLink()),
            uri,
            text(item.Location()),
            text(item.Details()),
        ];
        events.push(Appointment {
            id: format!("{calendar}\n{}", text(item.LocalId())),
            title: text(item.Subject()),
            start,
            end,
            color: colors.get(&calendar).copied().unwrap_or(SYSTEM_COLOR),
            link: rules::meeting_link(texts.iter().map(String::as_str)),
            cancelled: item.IsCanceledMeeting().unwrap_or(false),
        });
    }
    Ok((Access::Read, events))
}

/// Windows' additional clocks (Settings → Time & language → Date & time → Additional clocks) and its week (Time &
/// language → Language & region → Regional format), read now and again whenever something under Control Panel in
/// the registry changes (where both are, and where the additional clocks' key appears once the first is set);
/// the island told only when they changed.
fn follow_region(window: Window, shared: Arc<Mutex<Shared>>) {
    let mut key = HKEY::default();
    let watched = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Control Panel"),
            None,
            KEY_NOTIFY,
            &mut key,
        )
    } == ERROR_SUCCESS;
    let mut told: Option<(Vec<City>, Week)> = None;
    loop {
        let cities = read_cities(told.as_ref().map_or(&[], |(cities, _)| cities.as_slice()));
        let now = (cities, week());
        if told.as_ref() != Some(&now) {
            if let Ok(mut shared) = shared.lock() {
                shared.cities = Some(now.0.clone());
                shared.week = Some(now.1);
            }
            window.tell();
            told = Some(now);
        }
        // Until something under it changes: a clock turned on or off, renamed, or moved to another city; the
        // week's first day, or the region.
        let waited = watched
            && unsafe {
                RegNotifyChangeKeyValue(
                    key,
                    true,
                    REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                    None,
                    false,
                )
            } == ERROR_SUCCESS;
        if !waited {
            return;
        }
    }
}

/// The week as Windows' region has it: its first day (0 for Sunday) and its days of rest.
fn week() -> Week {
    (
        rules::week_start(&locale(LOCALE_IFIRSTDAYOFWEEK)),
        rules::weekend(&locale(LOCALE_SISO3166CTRYNAME)),
    )
}

/// The additional clocks turned on: their names and zones, west to east as GNOME lists its cities. A zone the
/// clocks `before` had is kept, not looked for again among Windows' zones.
fn read_cities(before: &[City]) -> Vec<City> {
    let mut cities = Vec::new();
    for number in 1..=2 {
        let path = HSTRING::from(format!(
            "Control Panel\\TimeDate\\AdditionalClocks\\{number}"
        ));
        let mut enabled = 0u32;
        let mut size = size_of::<u32>() as u32;
        let on = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &path,
                w!("Enable"),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut enabled).cast()),
                Some(&mut size),
            )
        } == ERROR_SUCCESS
            && enabled != 0;
        if !on {
            continue;
        }
        let Some(zone) = registry_text(&path, w!("TzRegKeyName")).and_then(|key| {
            before
                .iter()
                .map(|city| city.zone)
                .find(|zone| zone_key(zone).eq_ignore_ascii_case(&key))
                .or_else(|| find_zone(&key))
        }) else {
            continue;
        };
        let name = registry_text(&path, w!("DisplayName"))
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| format!("Clock {number}"));
        cities.push(City { name, zone });
    }
    let now = now_wall();
    cities.sort_by_key(|city| zone_now(&city.zone).map_or(0, |there| there - now));
    cities
}

/// A text value of the registry key `path` (under the user's own).
fn registry_text(path: &HSTRING, value: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 260];
    let mut size = size_of_val(&buffer) as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path,
            value,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (read == ERROR_SUCCESS).then(|| {
        let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..length])
    })
}

/// Windows' time zone named `key` ("Tokyo Standard Time").
fn find_zone(key: &str) -> Option<DYNAMIC_TIME_ZONE_INFORMATION> {
    (0..u32::MAX)
        .map(|index| {
            let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
            let found = unsafe { EnumDynamicTimeZoneInformation(index, &mut zone) } == 0;
            (found, zone)
        })
        .take_while(|(found, _)| *found)
        .map(|(_, zone)| zone)
        .find(|zone| zone_key(zone).eq_ignore_ascii_case(key))
}

/// A zone's name in the registry ("Tokyo Standard Time").
fn zone_key(zone: &DYNAMIC_TIME_ZONE_INFORMATION) -> String {
    let name = &zone.TimeZoneKeyName;
    let length = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    String::from_utf16_lossy(&name[..length])
}

/// The time zone here, with its daylight saving time for each year (an event in another year than this is read
/// with that year's rules).
fn here() -> DYNAMIC_TIME_ZONE_INFORMATION {
    let mut zone = DYNAMIC_TIME_ZONE_INFORMATION::default();
    unsafe { GetDynamicTimeZoneInformation(&mut zone) };
    zone
}

/// The time on the wall clock here now.
pub(crate) fn now_wall() -> Wall {
    let time = unsafe { GetLocalTime() };
    wall_of(&time).unwrap_or(0)
}

/// The time on `zone`'s clocks now, if Windows can tell.
pub(crate) fn zone_now(zone: &DYNAMIC_TIME_ZONE_INFORMATION) -> Option<Wall> {
    let universal = unsafe { GetSystemTime() };
    let mut there = SYSTEMTIME::default();
    unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(zone), &universal, &mut there) }.ok()?;
    wall_of(&there)
}

fn wall_of(time: &SYSTEMTIME) -> Option<Wall> {
    let day = Day::new(
        i32::from(time.wYear),
        u32::from(time.wMonth),
        u32::from(time.wDay),
    )?;
    Some(rules::wall(
        day,
        u32::from(time.wHour),
        u32::from(time.wMinute),
        u32::from(time.wSecond),
        u32::from(time.wMilliseconds),
    ))
}

/// A time in WinRT's count (100 ns since 1601, universal) on the wall clock of `zone` (here's).
fn wall_of_universal(zone: &DYNAMIC_TIME_ZONE_INFORMATION, ticks: i64) -> Option<Wall> {
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut universal, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&file, &mut universal).ok()?;
        SystemTimeToTzSpecificLocalTimeEx(Some(zone), &universal, &mut here).ok()?;
    }
    wall_of(&here)
}

/// A wall-clock time here in WinRT's count (also FILETIME's).
fn universal(at: Wall) -> Option<i64> {
    let (day, hour, minute, second, millis) = rules::civil(at);
    let zone = here();
    let local = SYSTEMTIME {
        wYear: u16::try_from(day.year).ok()?,
        wMonth: day.month as u16,
        wDayOfWeek: day.weekday() as u16,
        wDay: day.day as u16,
        wHour: hour as u16,
        wMinute: minute as u16,
        wSecond: second as u16,
        wMilliseconds: millis as u16,
    };
    let mut universal = SYSTEMTIME::default();
    let mut file = FILETIME::default();
    unsafe {
        TzSpecificLocalTimeToSystemTimeEx(Some(&zone), &local, &mut universal).ok()?;
        SystemTimeToFileTime(&universal, &mut file).ok()?;
    }
    Some((i64::from(file.dwHighDateTime) << 32) | i64::from(file.dwLowDateTime))
}
