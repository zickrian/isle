// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;

use isle_core::calendar::Calendar;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    ID2D1Brush, ID2D1RenderTarget,
};
use windows::Win32::System::Time::DYNAMIC_TIME_ZONE_INFORMATION;
use windows::core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use super::{Action, Cx, Rect};
use crate::calendar::{
    Appointment, CONTROL_GAP, CONTROL_H, Day, FIELD_INSET, HINT, Listed, MINUTE_MS, Mark,
    PANEL_PADDING, TIME_CONTROL_H, TIME_PADDING, TimeRow, View, Wall, busy_days, civil, day_text,
    day_title, events_on, grid, hhmm, month_title, offset_text, range_text, row_height, sky,
    time_row, time_text, weekday_letters,
};
use crate::look;
use crate::package::Status;
use crate::win::calendar::{now_wall, zone_now};
use crate::win::graphics::Graphics;
use crate::win::identity;
use crate::win::paint::{self, Text, color};
use crate::win::text::Style;
use crate::win::text::Texts;

/// The page's own box starts this far under the header (`.isle-page`'s padding), on a page this tall (PAGE_HEIGHT).
/// Laid out from its top, not its middle, so nothing moves while the island grows.
const PAGE_TOP: f64 = 6.0;
const PAGE_HEIGHT: f64 = 150.0;
/// The month's column (`.isle-cal-month`: 196 px, its rows 2 px apart), 24 px from the day's (the page's spacing).
const MONTH_WIDTH: f64 = crate::calendar::MONTH_COLUMN;
const MONTH_SPACING: f64 = 2.0;
const COLUMNS_SPACING: f64 = crate::calendar::COLUMNS_GAP;
/// The grid's height (GRID_HEIGHT); a taller page gives it its extra height.
const GRID_HEIGHT: f64 = 105.0;
/// The month's name and year are a button (`.isle-cal-month-title`: 1 px above and below, 4 at the sides, 6 px
/// corners), its words on the page's edge and its pill 4 px past it, the two 5 px apart (`-month-title-box`).
const TITLE_PADDING: (f64, f64) = (1.0, 4.0);
const TITLE_RADIUS: f64 = 6.0;
const TITLE_SPACING: f64 = 5.0;
const HEADER_BOTTOM: f64 = 2.0;
/// The arrows: an 11 px chevron, 4 px round it (`.isle-cal-arrow`).
const ARROW_ICON: f64 = 11.0;
const ARROW_PADDING: f64 = 4.0;
/// A weekday's letter and a day's cell are 28 px wide (`.isle-cal-weekday`, `.isle-cal-cell`), 1 px under the
/// letters (`.isle-cal-weekdays`).
const CELL: f64 = 28.0;
const WEEKDAYS_BOTTOM: f64 = 1.0;
/// A day's circle: [five weeks, six] (`.isle-cal-day`, `.isle-cal-six-weeks`).
const DAY: [f64; 2] = [19.0, 17.0];
/// From a column's left to where its two-figure days start, the column `cell` wide: the month's name starts
/// there over the first column, on the page and on Home's card, however wide the columns.
fn first_figures(cx: &Cx, cell: f64) -> f64 {
    let figures = cx
        .line("28", style(Type::Day { today: false }))
        .map_or(0.0, |text| text.width);
    ((cell - figures) / 2.0).max(0.0)
}

/// A day with events: a 3 px dot this far above its row's bottom, in the circle's bottom edge (`.isle-cal-dot`).
const DOT: f64 = 3.0;
const DOT_BOTTOM: f64 = 2.0;

/// The day's column: its parts 5 px apart (`.isle-cal-agenda`), its header's 8 (`.isle-cal-day-header`).
const AGENDA_SPACING: f64 = crate::calendar::AGENDA_SPACING;
const HEADER_SPACING: f64 = 8.0;
/// Today: 2 px above and below its word, 9 at its sides (`.isle-cal-today`).
const TODAY_PADDING: (f64, f64) = (2.0, 9.0);
/// The globe: a 13 px icon, 4 px round it (`.isle-cal-world-toggle`), its middle under the header's gear, whose
/// 15 px icon ends on the page's edge (GEAR_ICON, `underGear`); dimmed while off (150 of 255).
const GLOBE_ICON: f64 = 13.0;
const GLOBE_PADDING: f64 = 4.0;
const GEAR_ICON: f64 = 15.0;
const GLOBE_OFF: f64 = 150.0 / 255.0;
/// The add field (CONTROL_H tall, as its buttons): its 13 px + 11 px in, 12 px left at its end; its words where the
/// events' titles start (`.isle-cal-add`, `.isle-task-add-icon`).
const FIELD_ICON: f64 = 13.0;
const FIELD_PADDING: (f64, f64) = (11.0, 12.0);
/// A row: at least 26 px tall (an event's taller for a title on two lines), 7 px corners, 10 px in at the left, 8 at
/// the right (a city's 10), its parts 8 apart; 3 px between rows and 2 under the last (`.isle-cal-event`,
/// `.isle-cal-world-row`, `.isle-cal-events`; `calendar::event_rows`).
const ROW: f64 = crate::calendar::EVENT_ROW;
const ROW_RADIUS: f64 = 7.0;
const ROW_PADDING: (f64, f64) = (10.0, 8.0);
const CITY_PADDING: f64 = 10.0;
const ROW_SPACING: f64 = 8.0;
/// A row's texts at its left and right stay this far apart.
const TEXTS_APART: f64 = 12.0;
const ROWS_SPACING: f64 = crate::calendar::ROWS_SPACING;
/// An event's dot: 7 px, 4 px into its 16 px slot (`.isle-cal-event-dot`); every row's title (and the field's
/// words) start past the slot, at 34.
const BAR: (f64, f64) = (3.0, 14.0);
const BAR_RADIUS: f64 = 2.0;
/// How much of a title's height is the room above its first line's letters and below its last's.
const BAR_LEADING: f64 = 4.0;
/// A row of more lines than one: this much above and below its title.
const ROW_INSET: f64 = 4.0;
/// The line at the time it is now (`.isle-cal-now`): this tall with the rows' spacing under it; its dot 5 px.
const NOW_LINE: f64 = 14.0 + ROWS_SPACING;
const NOW_DOT: f64 = 5.0;
/// The line under a list with events out of sight (`.isle-cal-hidden`).
const HIDDEN_LINE: f64 = 16.0;
const SLOT: f64 = 16.0;
const TITLE_X: f64 = ROW_PADDING.0 + SLOT + ROW_SPACING;
/// The ×: a 10 px icon, 3 px round it (REMOVE_SIZE, `.isle-task-remove`).
const REMOVE: f64 = 16.0;
const REMOVE_ICON: f64 = 10.0;
/// A finished event recedes (130 of 255).
const ENDED: f64 = 130.0 / 255.0;
/// A city's sky: 16 px at 0.9 (`.isle-cal-world-icon`).
const SKY: f64 = 16.0;
/// How long the list takes to ease to an event just added (`_scrollTo`).
const REVEAL: std::time::Duration = std::time::Duration::from_millis(200);

/// A list fades this far at an edge that scrolls on (`.isle-cal-scroll`'s -st-vfade-offset).
const FADE: f64 = 14.0;
/// The strip of cities: a 1 px line over it, 3 px under the line and 2 at the sides; 14 px between cities and 5 between
/// a city and its time (`.isle-cal-world-strip`, `-strip-box`, `-chip`); three named, the rest counted (STRIP_CITIES).
const STRIP_LINE: f64 = 1.0;
const STRIP_PADDING: (f64, f64) = (3.0, 2.0);
const CHIPS_SPACING: f64 = 14.0;
const CHIP_SPACING: f64 = 5.0;
const STRIP_CITIES: usize = 3;
/// Where to add calendars: 4 px above and below its words, 8 at the sides, 8 px corners (`.isle-cal-accounts`).
const ACCOUNTS_PADDING: (f64, f64) = (4.0, 8.0);
const ACCOUNTS_RADIUS: f64 = 8.0;
/// An action button (Time, Add, Accounts, All day, Cancel): its words 4 px from its top and bottom, 8 at its
/// sides, 8 px corners (`.isle-cal-action`); its icon 13 px, 5 px before its words (`.isle-cal-action-content`).
const ACTION_PADDING: (f64, f64) = (4.0, 8.0);
const ACTION_RADIUS: f64 = 8.0;
const ACTION_ICON: f64 = 13.0;
const ACTION_GAP: f64 = 5.0;
/// The time row's corners (`.isle-cal-time-editor`; its parts as `calendar::time_row` places them).
const TIME_RADIUS: f64 = 10.0;
/// "HH:MM" and "YYYY-MM-DD" fields take this many characters.
pub const SHORT_MAX: usize = 10;
/// A time wrong for HH:MM or an end not after the start (`_timeError`), and GNOME's Save button blues.
const TIME_ERROR_INK: [f64; 3] = [1.0, 0x9f as f64 / 255.0, 0x92 as f64 / 255.0];
const PRIMARY: [f64; 3] = [
    0x16 as f64 / 255.0,
    0x57 as f64 / 255.0,
    0xa1 as f64 / 255.0,
];
const PRIMARY_HOVER: [f64; 3] = [
    0x22 as f64 / 255.0,
    0x6f as f64 / 255.0,
    0xc5 as f64 / 255.0,
];

/// Today under the pointer (#ff5f55); today's number when another day is picked (#ff6961, .current-day); on
/// glass the month's name lifted (#ff968d).
const RED_HOVER: [f64; 3] = [1.0, 0x5f as f64 / 255.0, 0x55 as f64 / 255.0];
const CURRENT_RED: [f64; 3] = [1.0, 0x69 as f64 / 255.0, 0x61 as f64 / 255.0];
const GLASS_RED: [f64; 3] = [1.0, 0x96 as f64 / 255.0, 0x8d as f64 / 255.0];

/// The page's type, each `.isle-cal-*` style's size, weight and letter-spacing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Type {
    /// `.isle-cal-month-name`, `.isle-cal-year`, `.isle-cal-weekday`.
    MonthName,
    Year,
    Weekday,
    /// `.isle-cal-day`, today's bolder.
    Day {
        today: bool,
    },
    /// `.isle-cal-day-name`, `.isle-cal-today`, `.isle-cal-add`.
    DayName,
    Button,
    Field,
    /// 13 px, 600: an event's title, a city and its time, "No events" (`.isle-cal-event-title`,
    /// `-world-city`, `-world-time`, `-empty`).
    Title,
    /// 11 px, 500: an event's time, a city's day and offset, a city in the strip (`.isle-cal-event-time`,
    /// `-world-meta`, `-world-chip-city`); and 600, its time there (`-world-chip-time`).
    Small,
    SmallBold,
    /// `.isle-cal-accounts`.
    Link,
    /// `.isle-cal-form-entry`: 12 px, 400 — the edit form's fields.
    Entry,
    /// `.isle-cal-time-entry`: 12 px, 600 — the time row's fields.
    TimeEntry,
}

impl Type {
    /// Its size (CSS px), weight and letter-spacing (CSS px).
    pub fn spec(self) -> (f64, f32, f64) {
        match self {
            Type::MonthName => (12.0, 700.0, 0.0),
            Type::Year => (12.0, 600.0, 0.0),
            Type::Weekday => (10.0, 600.0, 0.0),
            Type::Day { today } => (11.0, if today { 700.0 } else { 600.0 }, 0.0),
            Type::DayName => (14.0, 600.0, -0.1),
            Type::Button => (11.0, 600.0, 0.0),
            Type::Field => (13.0, 400.0, 0.0),
            Type::Title => (13.0, 600.0, 0.0),
            Type::Small => (11.0, 500.0, 0.0),
            Type::SmallBold => (11.0, 600.0, 0.0),
            Type::Link => (12.0, 400.0, 0.0),
            Type::Entry => (12.0, 400.0, 0.0),
            Type::TimeEntry => (12.0, 600.0, 0.0),
        }
    }
}

fn style(kind: Type) -> Style {
    Style::Calendar(kind)
}

/// What Isle can read of Windows' own calendars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Access {
    /// Still being asked.
    #[default]
    Asking,
    /// Read, and followed as they change.
    Read,
    /// Read, but no account has a calendar.
    NoCalendars,
    /// Turned off in Windows' Settings (Privacy & security → Calendar).
    Denied,
    /// Isle runs without its package, which Windows asks of an app that reads calendars.
    Unavailable,
}

/// One of Windows' additional clocks: its name and its time zone.
#[derive(Debug, Clone, PartialEq)]
pub struct City {
    pub name: String,
    pub zone: DYNAMIC_TIME_ZONE_INFORMATION,
}

/// The edit form in the events' place, for one of Isle's own (`_form`): its fields and what its line says (the
/// calendar's name, or why the last save was refused).
pub struct Editing {
    pub id: u64,
    pub title: crate::win::field::Field,
    pub date: crate::win::field::Field,
    pub start: crate::win::field::Field,
    pub end: crate::win::field::Field,
    pub status: String,
}

#[derive(Default)]
pub struct CalendarPage {
    /// Isle's own events.
    pub own: Calendar,
    /// The field to type an event in, for the day picked (the island takes the keyboard only while it is typed in).
    pub add: crate::win::field::Field,
    /// The time row under the field while it is open (`_editingTime`): Start and End fields, "All day" checked,
    /// and a bad time's message under it (`_quickTime`, `_timeError`).
    pub time_open: bool,
    pub time_start: crate::win::field::Field,
    pub time_end: crate::win::field::Field,
    pub time_all_day: bool,
    pub time_error: Option<String>,
    /// The edit form, or None (`_formKind`).
    pub editing: Option<Editing>,
    /// Windows' calendars' events over the span last read.
    pub system: Vec<Appointment>,
    pub access: Access,
    /// The world clocks, west to east, while Settings shows them.
    pub cities: Vec<City>,
    pub view: View,
    /// The world clocks in place of the day's events.
    pub world: bool,
    /// The week's first day (0 for Sunday), its days' letters from it, and its days of rest, as Windows' region
    /// has them (see `set_week`).
    week_start: u32,
    letters: [String; 7],
    weekend: &'static [u32],
    /// How far the events and the world clocks are scrolled (CSS px).
    pub scroll: f64,
    pub world_scroll: f64,
    /// Easing to an event just added (`_scrollTo`'s 200 ms, ease-out quad): from where, since when.
    scroll_from: Option<(f64, std::time::Instant)>,
    /// The list as last drawn: where, how far it scrolls at most and how tall it is (CSS px), and whether it is
    /// the world clocks'.
    list: Cell<(Rect, f64, f64, bool)>,
    /// Where the day's events start down their list, as last drawn (CSS px): where it rests scrolled.
    tops: RefCell<Vec<f64>>,
    /// How tall the day's events took when last drawn, their titles on one line or two, and how tall `growth` last
    /// made room for (CSS px): the island fits again when they differ (`refit`).
    rows_h: Cell<Option<(usize, f64)>>,
    rows_used: Cell<f64>,
    /// The time row's Start as last typed, and its Start and End when its error was said (`time_typed`).
    start_was: String,
    error_times: (String, String),
    /// The day's header and the strip of cities under the events (with the room before it), as last drawn (CSS
    /// px; neither changes with the page's height): what the edit form has left (`growth`).
    header_h: Cell<f64>,
    strip_h: Cell<f64>,
    /// How much taller the island was last made for the page (`growth`, CSS px).
    pub grown: Cell<f64>,
    /// How many lines the time row took when last drawn (All day under its fields where the column is narrow).
    time_lines: Cell<usize>,
    /// How much taller the add field was last drawn for its title's second line, and how much of that `growth` last
    /// made room for (CSS px): the island fits again when they differ (`refit`).
    title_extra: Cell<f64>,
    title_used: Cell<f64>,
    /// The width its title was held to when last drawn with no time being set (CSS px; `calendar::title_fit`).
    title_narrow: Cell<f64>,
    /// How much taller an empty day's words ("No events", its note) need the list than it is without growing, as last
    /// drawn, and how much of that `growth` last made room for (CSS px): measured, so nothing of them is cut.
    empty_need: Cell<f64>,
    empty_used: Cell<f64>,
}

impl CalendarPage {
    /// A page on today's events, its add field taking a title's most characters, its short fields (the time row's) taking "HH:MM"/"YYYY-MM-DD" at most.
    pub fn new() -> Self {
        let page = Self {
            time_start: crate::win::field::Field::new("", SHORT_MAX),
            time_end: crate::win::field::Field::new("", SHORT_MAX),
            // No more than a title keeps: nothing typed is dropped unseen.
            add: crate::win::field::Field::new("", isle_core::calendar::MAX_TITLE_CHARS),
            ..Self::default()
        };
        page.add.set_placeholder(HINT);
        page
    }

    /// Its field `which` while it is there to type in: 0 the add field, 1 and 2 the time row's, 3 to 6 the edit
    /// form's (title, date, start, end).
    pub fn field_mut(&mut self, which: u8) -> Option<&mut crate::win::field::Field> {
        match which {
            0 => Some(&mut self.add),
            1 if self.time_open => Some(&mut self.time_start),
            2 if self.time_open => Some(&mut self.time_end),
            3..=6 => self.editing.as_mut().map(|form| match which {
                3 => &mut form.title,
                4 => &mut form.date,
                5 => &mut form.start,
                _ => &mut form.end,
            }),
            _ => None,
        }
    }

    /// The time row's Start or End was typed in. A whole start fills End with the next whole hour after it while End
    /// is empty or not after it (`calendar::end_for`); only when Start changed, so moving its caret leaves an End
    /// cleared on purpose alone. A time's error goes once either reads other than when it was said (Add says it again
    /// if it still holds). Whether the error went (the island fits again).
    pub fn time_typed(&mut self) -> bool {
        let start = self.time_start.edit.text();
        if start != self.start_was {
            self.start_was = start.to_owned();
            if let Some(end) = crate::calendar::end_for(start, self.time_end.edit.text()) {
                self.time_end.edit.set_text(&end);
            }
        }
        let (start, end) = (self.time_start.edit.text(), self.time_end.edit.text());
        let edited = (start, end) != (self.error_times.0.as_str(), self.error_times.1.as_str());
        edited && self.time_error.take().is_some()
    }

    /// A time's error under the time row, for the times as they read now (`time_typed`).
    pub fn time_failed(&mut self, error: &str) {
        self.time_error = Some(error.to_owned());
        self.error_times = (
            self.time_start.edit.text().to_owned(),
            self.time_end.edit.text().to_owned(),
        );
    }

    /// Whether its tab shows: always, as Isle's own events need nothing of Windows.
    pub fn available(&self) -> bool {
        true
    }

    /// Whether a time is being set: from the Time row's opening until the event is added or the row is closed with
    /// no time kept, while the add row shows.
    pub fn timing(&self) -> bool {
        let world = self.world && !self.cities.is_empty();
        (self.time_open || self.time_set()) && !world && self.editing.is_none()
    }

    /// The island's width (CSS px) for the add row whole (`calendar::page_width`), `measure` giving a text's width in
    /// CSS px in a style of the page; while a time is being set, wide enough for the Time button's widest caption on
    /// a `twelve`-hour clock and the time row on one line (`calendar::timed_page_width`). What is typed or picked is
    /// never read, so the width holds still as the times are typed.
    pub fn wanted_width(&self, measure: impl Fn(&str, Type) -> f64, twelve: bool) -> f64 {
        let button = |words: &str, icon: bool| {
            2.0 * ACTION_PADDING.1
                + if icon { ACTION_ICON + ACTION_GAP } else { 0.0 }
                + measure(words, Type::Button)
        };
        let (hint, add) = (measure(HINT, Type::Field), button("Add", false));
        if !self.timing() {
            return crate::calendar::page_width(hint, button("Time", true), add);
        }
        let widest = crate::calendar::time_captions(twelve)
            .iter()
            .map(|caption| button(caption, true))
            .fold(0.0, f64::max);
        let row = crate::calendar::time_row_width(
            measure("Start", Type::Small),
            measure("End", Type::Small),
            button("All day", true),
        );
        crate::calendar::timed_page_width(hint, widest, add, row)
    }

    /// Whether `growth` reads its small words' height: only while the time row says an error or the form shows
    /// (measuring them makes a layout).
    pub fn growth_reads_small(&self) -> bool {
        self.editing.is_some() || self.time_error.is_some()
    }

    /// How much taller the open island grows for the page (CSS px) so no event or field is cut: by the time row while
    /// it is open, or by what the edit form needs past the events' room (`calendar::page_growth`), `room` at most.
    pub fn growth(&self, small: f64, room: f64) -> f64 {
        let world = self.world && !self.cities.is_empty();
        let adding = !world && self.editing.is_none();
        let title = if adding { self.title_extra.get() } else { 0.0 };
        self.title_used.set(title);
        self.rows_used
            .set(self.rows_h.get().map_or(0.0, |(_, h)| h));
        self.empty_used.set(self.empty_need.get());
        let time_row = if adding {
            let error = self
                .time_error
                .as_ref()
                .map_or(0.0, |_| TimeRow::error_height(small));
            // The title's further lines take room as the time row does.
            let row = if self.time_open {
                TimeRow::height_of(self.time_lines.get().max(1)) + error + AGENDA_SPACING
            } else {
                0.0
            } + title;
            // The events' room without the row, and what they take.
            let room = PAGE_HEIGHT
                - PAGE_TOP
                - self.header_h.get()
                - AGENDA_SPACING
                - CONTROL_H
                - AGENDA_SPACING
                - self.strip_h.get();
            let today = Day::of(now_wall());
            let events =
                events_on(self.view.selected(today), &self.system, self.own.events()).len();
            if events == 0 {
                // An empty day's words, as measured when last drawn (`draw_empty`).
                self.empty_need.get().clamp(0.0, row)
            } else {
                // As many events as show at once: the island grows for them, and no further.
                crate::calendar::list_growth(row, room, self.rows_content(events))
            }
        } else {
            0.0
        };
        let form = self
            .editing
            .as_ref()
            .map(|_| crate::calendar::form(0.0, small).height);
        let list = PAGE_HEIGHT
            - PAGE_TOP
            - self.header_h.get()
            - AGENDA_SPACING
            - if world { 0.0 } else { self.strip_h.get() };
        crate::calendar::page_growth(time_row, form, list, room)
    }

    /// Whether the add field's title took or gave back a line since the island last fitted the page: it fits again.
    pub fn refit(&self) -> bool {
        self.title_extra.get() != self.title_used.get()
            || self.empty_need.get() != self.empty_used.get()
            || self.rows_h.get().map_or(0.0, |(_, h)| h) != self.rows_used.get()
    }

    /// How tall the list wants to be for `events` events (CSS px; as many as show at once, and the line under them
    /// for the rest): as last drawn while it had as many, else each on one line until it is drawn (and the island
    /// fits again, `refit`).
    fn rows_content(&self, events: usize) -> f64 {
        match self.rows_h.get() {
            Some((drawn, content)) if drawn == events => content,
            _ => {
                let shown = events.min(crate::calendar::EVENTS_AT_ONCE);
                let hint = if events > shown { HIDDEN_LINE } else { 0.0 };
                crate::calendar::event_rows(&vec![ROW; shown]).1 + hint
            }
        }
    }

    /// Whether its tab has the dot: never, as GNOME's.
    pub fn news(&self) -> bool {
        false
    }

    /// Whether what it shows moves with the seconds: no. Its world clocks and finished events change with the
    /// minute, when the island draws again for its own clock.
    pub fn ticks(&self) -> bool {
        false
    }

    /// The week as Windows' region has it: its first day (0 for Sunday) and its days of rest. Whether it changed.
    pub fn set_week(&mut self, start: u32, weekend: &'static [u32]) -> bool {
        let letters = weekday_letters(start);
        if (self.week_start, &self.letters, self.weekend) == (start, &letters, weekend) {
            return false;
        }
        self.week_start = start;
        self.letters = letters;
        self.weekend = weekend;
        true
    }

    /// Scrolls the list of `day`'s events just enough to show Isle's own event `id` whole, as laid out last
    /// (`_scrollTo`): one just added, below those shown.
    pub fn reveal(
        &mut self,
        (texts, graphics, scale): (&Texts, &Graphics, f64),
        day: Day,
        id: u64,
        twelve: bool,
    ) {
        let events = events_on(day, &self.system, self.own.events());
        let Some(row) = events.iter().position(|event| event.own == Some(id)) else {
            return;
        };
        let (list, most, height, _) = self.list.get();
        let now = std::time::Instant::now();
        let shown = if self.moving(now) {
            self.shown_scroll(now)
        } else {
            crate::calendar::rows_rest(&self.tops.borrow(), most, self.scroll)
        };
        let rows = lay_out(
            texts,
            graphics,
            scale,
            list.w,
            &events,
            (day, now_wall(), twelve),
        )
        .rows;
        let (tops, _) = crate::calendar::event_rows(&rows);
        let to = crate::calendar::rows_reveal(&tops, shown, (tops[row], rows[row]), height);
        self.scroll_from = ((to - shown).abs() > 0.5).then_some((shown, now));
        self.scroll = to;
    }

    /// Where the events' list is scrolled to on screen at `now`: easing to a revealed event, else where it is.
    fn shown_scroll(&self, now: std::time::Instant) -> f64 {
        match self.scroll_from {
            Some((from, since)) if now.duration_since(since) < REVEAL => {
                let t = now.duration_since(since).as_secs_f64() / REVEAL.as_secs_f64();
                let eased = 1.0 - (1.0 - t) * (1.0 - t);
                from + (self.scroll - from) * eased
            }
            _ => self.scroll,
        }
    }

    /// Whether the list still eases to an event just added (drawn each frame meanwhile).
    pub fn moving(&self, now: std::time::Instant) -> bool {
        self.scroll_from
            .is_some_and(|(_, since)| now.duration_since(since) < REVEAL)
    }

    /// The wheel over the list: it scrolls by what St scrolls a list a notch (its height to the power 2/3,
    /// `st_adjustment_adjust_for_scroll_event`). Whether it moved.
    pub fn wheel(&mut self, delta: i32, x: f64, y: f64) -> bool {
        let (view, most, height, world) = self.list.get();
        if !view.contains(x, y) || most <= 0.0 {
            return false;
        }
        let step = height.max(1.0).powf(2.0 / 3.0) * f64::from(-delta) / 120.0;
        // The wheel takes over from an easing.
        self.scroll_from = None;
        let (scroll, from, to) = if world {
            let from = self.world_scroll.clamp(0.0, most);
            (&mut self.world_scroll, from, (from + step).clamp(0.0, most))
        } else {
            // The day's events a row at a time (`calendar::rows_wheel`).
            let tops = self.tops.borrow();
            let from = crate::calendar::rows_rest(&tops, most, self.scroll);
            let to = crate::calendar::rows_wheel(&tops, most, from, from + step);
            drop(tops);
            (&mut self.scroll, from, to)
        };
        *scroll = to;
        (to - from).abs() > 0.01
    }

    pub fn draw(&self, cx: &Cx, area: Rect, twelve: bool) {
        let now = now_wall();
        let today = Day::of(now);
        let height = cx.px(PAGE_HEIGHT - PAGE_TOP);
        let page = Rect::new(area.x, area.y + cx.px(PAGE_TOP), area.w, height);
        let month = Rect::new(page.x, page.y, cx.px(MONTH_WIDTH), page.h);
        let left = cx.px(MONTH_WIDTH + COLUMNS_SPACING);
        // The day's side as tall as the island has grown for it (`grown`), never past that: a page it slides
        // from or to that is taller doesn't stretch it.
        let grown = (area.h - cx.px(PAGE_TOP)).clamp(height, height + cx.px(self.grown.get()));
        let agenda = Rect::new(page.x + left, page.y, (page.w - left).max(0.0), grown);
        self.draw_month(cx, month, today);
        self.draw_agenda(cx, agenda, today, now, twelve);
    }

    /// The month: its name and year (a click: today) and the arrows, the weekdays' letters, and the grid, centred
    /// in the page's height (`_buildMonth`, `_renderMonth`).
    fn draw_month(&self, cx: &Cx, column: Rect, today: Day) {
        let grid_height = GRID_HEIGHT;
        let (year, month) = self.view.month(today);
        let (Some(name), Some(number)) = (
            cx.line(&month_title(month), style(Type::MonthName)),
            cx.line(&year.to_string(), style(Type::Year)),
        ) else {
            return;
        };
        let letters = &self.letters;
        let letters_height = cx
            .line(&letters[0], style(Type::Weekday))
            .map_or(0.0, |text| line(cx, &text));
        let arrow = cx.px(ARROW_ICON + 2.0 * ARROW_PADDING);
        let header = arrow.max(line(cx, &name) + cx.px(2.0 * TITLE_PADDING.0));
        let weekdays = letters_height + cx.px(WEEKDAYS_BOTTOM);
        let total = header
            + cx.px(HEADER_BOTTOM + MONTH_SPACING)
            + weekdays
            + cx.px(MONTH_SPACING + grid_height);
        let top = column.y + ((column.h - total) / 2.0).max(0.0);

        let left = column.x + first_figures(cx, cx.px(CELL));
        // "NOVEMBER 2026", the pill under the pointer reaching past its words; a click is today.
        let title = Rect::new(
            left - cx.px(TITLE_PADDING.1),
            top,
            name.width + cx.px(TITLE_SPACING + 2.0 * TITLE_PADDING.1) + number.width,
            header,
        );
        let lit = cx.hover(title, super::HOVER);
        if lit > 0.0 {
            cx.pill(
                title,
                cx.px(TITLE_RADIUS),
                cx.white(if cx.glass { 0.1 } else { 0.06 } * lit),
            );
        }
        let red = if cx.glass { GLASS_RED } else { look::RED };
        let _ = name.draw(
            cx.context,
            left,
            top + (header - name.height) / 2.0,
            cx.rgba(red, 1.0),
        );
        let _ = number.draw(
            cx.context,
            left + name.width + cx.px(TITLE_SPACING),
            top + (header - number.height) / 2.0,
            cx.white(if cx.glass { 0.67 } else { 0.5 }),
        );
        cx.target(title, Action::Calendar(Ask::Today));
        // The two arrows 8 px apart, as every control.
        for (at, icon, step) in [
            (2.0, "isle-chevron-left-symbolic", -1),
            (1.0, "isle-chevron-right-symbolic", 1),
        ] {
            let rect = Rect::new(
                column.right() - at * arrow - (at - 1.0) * cx.px(CONTROL_GAP),
                top + (header - arrow) / 2.0,
                arrow,
                arrow,
            );
            flat(
                cx,
                rect,
                icon,
                ARROW_ICON,
                if cx.glass { 0.83 } else { 0.75 },
                Action::Calendar(Ask::Month(step)),
            );
        }

        // The weekdays' letters, the days of rest dimmer.
        let letters_top = top + header + cx.px(HEADER_BOTTOM + MONTH_SPACING);
        let grid_top = letters_top + weekdays + cx.px(MONTH_SPACING);
        let area = Rect::new(column.x, grid_top, cx.px(7.0 * CELL), cx.px(grid_height));
        self.draw_grid(cx, area, today, letters_top, false);
    }

    /// The Home card: "DECEMBER 2026" on the line the other cards' captions sit on, as the Calendar page titles
    /// its month (`home.js`'s `_calendarCard`), over this month's grid.
    pub fn draw_home(&self, cx: &Cx, inner: Rect) {
        let today = Day::of(crate::win::calendar::now_wall());
        // Its columns 36 px at most, the grid in the middle of a wide card.
        let (x, w) = crate::calendar::home_grid(inner.x, inner.w, cx.scale);
        let left = x + first_figures(cx, w / 7.0);
        if let (Some(name), Some(number)) = (
            cx.line(&month_title(today.month), style(Type::MonthName)),
            cx.line(&today.year.to_string(), style(Type::Year)),
        ) {
            let middle = inner.y + cx.px(14.0) / 2.0;
            let red = if cx.glass { GLASS_RED } else { look::RED };
            let _ = name.draw(
                cx.context,
                left,
                middle - name.height / 2.0,
                cx.rgba(red, 1.0),
            );
            let _ = number.draw(
                cx.context,
                left + name.width + cx.px(TITLE_SPACING),
                middle - number.height / 2.0,
                cx.white(if cx.glass { 0.67 } else { 0.5 }),
            );
        }
        let top = inner.y + cx.px(33.0);
        let area = Rect::new(x, top, w, inner.bottom() - top);
        self.draw_grid(
            cx,
            area,
            Day::of(crate::win::calendar::now_wall()),
            inner.y + cx.px(19.0),
            true,
        );
    }

    fn draw_grid(&self, cx: &Cx, area: Rect, today: Day, letters_top: f64, home: bool) {
        let (year, month) = if home {
            (today.year, today.month)
        } else {
            self.view.month(today)
        };
        let selected = if home {
            today
        } else {
            self.view.selected(today)
        };
        let (lead, days, rows) = grid(year, month, self.week_start);
        let six = rows > 5;
        let row = if home {
            (area.h / f64::from(rows)).min(cx.px(19.0))
        } else {
            cx.px(row_height(GRID_HEIGHT, rows))
        };
        let letters = &self.letters;
        let cell = area.w / 7.0;
        for (i, letter) in letters.iter().enumerate() {
            let rest = self.weekend.contains(&((self.week_start + i as u32) % 7));
            let ink = match (cx.glass, rest) {
                (false, false) => 0.55,
                (false, true) => 0.5,
                (true, false) => 0.7,
                (true, true) => 0.67,
            };
            if let Some(text) = cx.line(letter, style(Type::Weekday)) {
                let x = area.x + cell * i as f64 + (cell - text.width) / 2.0;
                let _ = text.draw(cx.context, x, letters_top, cx.white(ink));
            }
        }

        // The days: today red, the day picked grey, a dot under a day with events.
        let grid_top = area.y;
        let busy = busy_days(year, month, &self.system, self.own.events());
        let side = cx.px(DAY[usize::from(six)]).min(row);
        let dot = cx.px(if home { 2.0 } else { DOT });
        // Inside the day's circle, at its bottom, under the number (GNOME's .isle-cal-dot).
        let dot_bottom = cx.px(if home { 1.0 } else { DOT_BOTTOM });
        for number in 1..=days {
            let Some(date) = Day::new(year, month, number) else {
                continue;
            };
            let index = lead + number - 1;
            let cell_rect = Rect::new(
                area.x + cell * f64::from(index % 7),
                grid_top + row * f64::from(index / 7),
                cell,
                row,
            );
            let (mx, my) = cell_rect.middle();
            let circle = Rect::around(mx, my, side, side);
            let is_today = date == today;
            let picked = !is_today && date == selected;
            // Another day picked: today's number red and bold, no circle (`.current-day`). On Home nothing is
            // picked (selected is today), so today keeps its circle.
            let current = is_today && date != selected;
            // Lit under the pointer, eased (`.isle-cal-day`'s 120 ms).
            let fill = if home {
                cx.rgba(look::RED, if is_today { 1.0 } else { 0.0 })
            } else {
                cx.hover_fill(circle, |hover| {
                    if is_today && !current {
                        cx.rgba(if hover { RED_HOVER } else { look::RED }, 1.0)
                    } else if picked {
                        cx.white(if cx.glass { 0.26 } else { 0.22 })
                    } else if hover {
                        cx.white(if cx.glass { 0.16 } else { 0.12 })
                    } else {
                        cx.white(0.0)
                    }
                })
            };
            if let Some(fill) = Some(fill).filter(|fill| fill.a > 0.0) {
                cx.pill(circle, side / 2.0, fill);
            }
            let rest = !is_today && !picked && self.weekend.contains(&date.weekday());
            if let Some(text) = cx.line(&number.to_string(), style(Type::Day { today: is_today })) {
                let ink = if current {
                    cx.rgba(if cx.glass { GLASS_RED } else { CURRENT_RED }, 1.0)
                } else if rest {
                    cx.white(if cx.glass { 0.7 } else { 0.55 })
                } else {
                    cx.white(1.0)
                };
                let _ = text.draw(
                    cx.context,
                    mx - text.width / 2.0,
                    my - text.height / 2.0,
                    ink,
                );
            }
            if busy & (1 << number) != 0 {
                let ink = if is_today && !current {
                    cx.white(1.0)
                } else {
                    cx.white(if cx.glass { 0.68 } else { 0.55 })
                };
                cx.pill(
                    Rect::new(mx - dot / 2.0, circle.bottom() - dot_bottom - dot, dot, dot),
                    dot / 2.0,
                    ink,
                );
            }
            if !home {
                cx.target(circle, Action::Calendar(Ask::Day(date)));
            }
        }
    }

    /// The day's side: its header, the add field, the events (or the world clocks), and the strip of cities
    /// (`_buildAgenda`).
    fn draw_agenda(&self, cx: &Cx, column: Rect, today: Day, now: Wall, twelve: bool) {
        let cities = !self.cities.is_empty();
        let world = self.world && cities;
        let selected = self.view.selected(today);

        // The header: the day (or "World Clocks"), Today while another day or month shows, the globe, and
        // Accounts — Windows' own calendars are its accounts' — at the right (`_renderDayHeader`).
        let mut right = column.right();
        let accounts = (!world)
            .then(|| self.action(cx, "Accounts", Some("isle-calendar")))
            .flatten();
        if let Some((_, w, _)) = &accounts {
            right -= w + cx.px(HEADER_SPACING);
        }
        let globe = cx.px(GLOBE_ICON + 2.0 * GLOBE_PADDING);
        if cities {
            right -= globe + cx.px(HEADER_SPACING);
        }
        let today_button = (!world && self.view.away(today))
            .then(|| cx.line("Today", style(Type::Button)))
            .flatten()
            .map(|word| {
                let w = word.width + cx.px(2.0 * TODAY_PADDING.1);
                let h = line(cx, &word) + cx.px(2.0 * TODAY_PADDING.0);
                right -= w;
                let rect = Rect::new(right, 0.0, w, h);
                right -= cx.px(HEADER_SPACING);
                (word, rect)
            });
        let name = if world {
            "World Clocks".to_owned()
        } else {
            day_title(selected, today)
        };
        let title = cx.fitted(&name, style(Type::DayName), (right - column.x).max(1.0));
        let mut header = title.as_ref().map_or(0.0, |t| line(cx, t));
        if let Some((_, rect)) = &today_button {
            header = header.max(rect.h);
        }
        if let Some((_, _, h)) = &accounts {
            header = header.max(*h);
        }
        if cities {
            header = header.max(globe);
        }
        let middle = column.y + header / 2.0;
        if let Some(title) = title {
            let _ = title.draw(
                cx.context,
                column.x,
                middle - title.height / 2.0,
                cx.white(1.0),
            );
        }
        if let Some((word, rect)) = today_button {
            let rect = Rect::new(rect.x, middle - rect.h / 2.0, rect.w, rect.h);
            let lit = cx.hover(rect, super::HOVER);
            let flat = if cx.glass {
                cx.white(0.14 + 0.06 * lit)
            } else {
                cx.control_fill(lit, 1.0)
            };
            cx.pill(rect, rect.h / 2.0, flat);
            let _ = word.draw(
                cx.context,
                rect.x + (rect.w - word.width) / 2.0,
                middle - word.height / 2.0,
                cx.white(1.0),
            );
            cx.target(rect, Action::Calendar(Ask::Today));
        }
        if cities {
            // Hung past the page's edge so its middle is the gear's.
            let hang = (globe - cx.px(GEAR_ICON)) / 2.0;
            let rect = Rect::new(
                column.right() - globe + hang.max(0.0),
                middle - globe / 2.0,
                globe,
                globe,
            );
            // Lit under the pointer, eased (`.isle-cal-world-toggle`'s 120 ms).
            let lit = cx.hover(rect, super::HOVER);
            if world && !cx.glass {
                cx.pill(rect, rect.h / 2.0, cx.white(0.18));
            } else {
                let shade = |hover: bool| match (hover, world) {
                    (true, _) if cx.glass => 0.16,
                    (_, true) => 0.18,
                    (true, false) => 0.1,
                    (false, false) => 0.0,
                };
                let fill = shade(false) + (shade(true) - shade(false)) * lit;
                if let Some(fill) = Some(fill).filter(|&fill| fill > 0.0) {
                    cx.pill(rect, rect.h / 2.0, cx.white(fill));
                }
            }
            let icon = cx.px(GLOBE_ICON);
            cx.icon(
                "isle-globe",
                rect.x + (rect.w - icon) / 2.0,
                rect.y + (rect.h - icon) / 2.0,
                icon,
                if world { 1.0 } else { GLOBE_OFF },
            );
            cx.target(rect, Action::Calendar(Ask::World));
        }
        if let Some((text, w, h)) = accounts {
            let rect = Rect::new(column.right() - w, middle - h / 2.0, w, h);
            self.draw_action(
                cx,
                rect,
                &text,
                Some("isle-calendar"),
                false,
                false,
                Action::Calendar(Ask::Accounts),
            );
        }
        self.header_h.set(header / cx.scale);
        let mut y = column.y + header + cx.px(AGENDA_SPACING);

        // The add field (`.isle-cal-add`): typed in on a click (the island's field takes the keys); its words are the
        // title as typed, never read for a time.
        if !world && self.editing.is_none() {
            let clock = Some("isle-clock-symbolic");
            // Add is there from the start, dimmed until there is a title to add.
            let titled = !self.add.edit.text().trim().is_empty();
            let add = self.control(cx, "Add", None);
            let field_w = |time: &Option<(Text, f64, f64)>| {
                let buttons: f64 = add
                    .iter()
                    .chain(time)
                    .map(|(_, w, _)| w + cx.px(CONTROL_GAP))
                    .sum();
                (column.w - buttons).max(0.0)
            };
            // The time picked on its button while the field keeps its hint's room (the page widens for its widest
            // caption while a time is set, `wanted_width`); else "Time".
            let mut time = self.control(cx, &self.time_caption(selected, twelve), clock);
            let hint_w = cx.line(HINT, style(Type::Field)).map_or(0.0, |t| t.width);
            if field_w(&time) - cx.px(TITLE_X + FIELD_PADDING.1) < hint_w {
                time = self.control(cx, "Time", clock);
            }
            // On whole pixels, the field and its buttons as tall (`calendar::control_rect`).
            let snapped = |x: f64, w: f64| {
                let [x, y, w, h] = crate::calendar::control_rect(x, y, w, CONTROL_H, cx.scale);
                Rect::new(x, y, w, h)
            };
            let mut field = snapped(column.x, field_w(&time));
            let mut look = crate::win::field::FieldLook::entry(
                cx.glass,
                style(Type::Field),
                (TITLE_X, FIELD_PADDING.1),
            );
            // Its words where the hint's are, past the + (the hint is not set in, as StEntry's is).
            look.indent = 0.0;
            // The title wraps onto TITLE_LINES at most and is never cut: longer, it scrolls to the caret.
            look.scrolls = true;
            let widest = crate::calendar::time_captions(twelve)
                .iter()
                .filter_map(|caption| self.control(cx, caption, clock))
                .map(|(_, w, _)| w)
                .fold(0.0, f64::max);
            let shown = time.as_ref().map_or(0.0, |(_, w, _)| *w);
            let fit = field.w - (widest - shown).max(0.0);
            let timing = self.timing();
            if !timing {
                self.title_narrow.set(fit / cx.scale);
            }
            look.wrap = Some((
                crate::calendar::TITLE_LINES,
                crate::calendar::title_fit(fit, timing, self.title_narrow.get() * cx.scale),
            ));
            let one = cx
                .line("", style(Type::Field))
                .map_or(0.0, |text| text.height);
            let extra = (self.add.lines(cx, field.w, &look) - 1) as f64 * one;
            field.h += extra;
            self.title_extra.set(extra / cx.scale);
            self.add.draw(cx, field, &look);
            let icon = cx.px(FIELD_ICON);
            // Down the field's middle, however many lines the title takes.
            cx.icon(
                "isle-plus-symbolic",
                field.x + cx.px(FIELD_PADDING.0),
                field.y + (field.h - icon) / 2.0,
                icon,
                if cx.glass { 0.67 } else { 0.5 },
            );
            cx.target(field, Action::Calendar(Ask::Add));
            // The buttons' middles are the field's (`y_align: CENTER`).
            let mut bx = field.right() + cx.px(CONTROL_GAP);
            if let Some((text, w, _)) = time {
                let rect = snapped(bx, w);
                self.draw_action(
                    cx,
                    rect,
                    &text,
                    clock,
                    self.time_open,
                    false,
                    Action::Calendar(Ask::Time),
                );
                bx += w + cx.px(CONTROL_GAP);
            }
            if let Some((text, w, _)) = add {
                let rect = snapped(bx, w);
                if titled {
                    self.draw_action(
                        cx,
                        rect,
                        &text,
                        None,
                        false,
                        true,
                        Action::Calendar(Ask::AddEvent),
                    );
                } else {
                    cx.pill(rect, cx.px(ACTION_RADIUS), cx.rgba(PRIMARY, 0.4));
                    let _ = text.draw(
                        cx.context,
                        rect.x + (rect.w - text.width) / 2.0,
                        rect.y + (rect.h - text.height) / 2.0,
                        cx.white(0.5),
                    );
                }
            }
            y = field.bottom() + cx.px(AGENDA_SPACING);

            // The time row under it while open (`_timeEditor`), its error said under the row.
            if self.time_open {
                y = self.draw_time_row(cx, Rect::new(column.x, y, column.w, 0.0), y);
            }
        } else {
            self.title_extra.set(0.0);
        }

        // The strip of cities at the foot, while the events show.
        let mut bottom = column.bottom();
        if cities && !world {
            let height = cx
                .line(&self.cities[0].name, style(Type::Small))
                .map_or(0.0, |text| line(cx, &text))
                + cx.px(STRIP_LINE + STRIP_PADDING.0);
            let strip = Rect::new(column.x, bottom - height, column.w, height);
            self.draw_strip(cx, strip, twelve);
            bottom = strip.y - cx.px(AGENDA_SPACING);
            self.strip_h
                .set((height + cx.px(AGENDA_SPACING)) / cx.scale);
        } else {
            self.strip_h.set(0.0);
        }
        let list = Rect::new(column.x, y, column.w, (bottom - y).max(0.0));
        if world {
            self.draw_world(cx, list, now, today, twelve);
        } else {
            self.draw_events(cx, list, selected, now, twelve);
        }
    }

    /// The day's events, scrolled — or the edit form in their place (`_syncListShown`); "No events" when it has
    /// none.
    fn draw_events(&self, cx: &Cx, list: Rect, day: Day, now: Wall, twelve: bool) {
        if self.editing.is_some() {
            self.list.set((list, 0.0, list.h / cx.scale, false));
            self.draw_form(cx, list);
            return;
        }
        let events = events_on(day, &self.system, self.own.events());
        if events.is_empty() {
            self.list.set((list, 0.0, list.h / cx.scale, false));
            self.draw_empty(cx, list, day == Day::of(now));
            return;
        }
        let laid = lay_out(
            cx.texts,
            cx.graphics,
            cx.scale,
            list.w,
            &events,
            (day, now, twelve),
        );
        let (tops, content) = crate::calendar::event_rows(&laid.rows);
        // As many as show at once, and under them a line for those out of sight, held while there are more.
        let more = events.len() > crate::calendar::EVENTS_AT_ONCE;
        let hint = if more { HIDDEN_LINE } else { 0.0 };
        let cap = if more {
            tops[crate::calendar::EVENTS_AT_ONCE] - ROWS_SPACING + crate::calendar::ROWS_BOTTOM
        } else {
            content
        };
        self.rows_h.set(Some((events.len(), cap + hint)));
        let list = Rect::new(
            list.x,
            list.y,
            list.w,
            (list.h - cx.px(hint)).min(cx.px(cap)).max(0.0),
        );
        // At rest at a row's top (`calendar::rows_most`); only easing to an event just added passes between.
        let height = list.h / cx.scale;
        let most = crate::calendar::rows_most(&tops, content, height);
        self.list.set((list, most, height, false));
        let scroll = if self.moving(cx.now) {
            self.shown_scroll(cx.now).clamp(0.0, most)
        } else {
            crate::calendar::rows_rest(&tops, most, self.scroll)
        };
        // Faded only where a row is cut: at the top while easing between rows, at the foot while one crosses it
        // (the line under the list says there are more).
        let foot = scroll + height;
        let fades = (
            !crate::calendar::at_row(&tops, scroll),
            tops.iter()
                .zip(&laid.rows)
                .any(|(top, row)| *top < foot - 0.5 && top + row > foot + 0.5),
        );
        if more {
            let hidden = crate::calendar::hidden_rows(&tops, &laid.rows, scroll, scroll + height);
            if let Some(words) = crate::calendar::hidden_text(hidden)
                .and_then(|words| cx.line(&words, style(Type::Small)))
            {
                let (middle, _) = list.middle();
                let _ = words.draw(
                    cx.context,
                    middle - words.width / 2.0,
                    list.bottom() + (cx.px(hint) - words.height) / 2.0,
                    cx.white(if cx.glass { 0.62 } else { 0.45 }),
                );
            }
        }
        let slots = slots(&events);
        let offset = cx.px(scroll);
        scrolled(cx, list, fades, || {
            for (at, (event, top)) in events.iter().zip(&tops).enumerate() {
                // The line at the time it is now lies over the first event not yet begun, or under the last.
                let lead = if laid.line == Some(at) { NOW_LINE } else { 0.0 };
                let last = at + 1 == events.len() && laid.line == Some(events.len());
                let trail = if last { NOW_LINE } else { 0.0 };
                let slot = Rect::new(
                    list.x,
                    list.y - offset + cx.px(*top),
                    list.w,
                    cx.px(laid.rows[at]),
                );
                if slot.bottom() <= list.y || slot.y >= list.bottom() {
                    continue;
                }
                let rect = Rect::new(
                    slot.x,
                    slot.y + cx.px(lead),
                    slot.w,
                    slot.h - cx.px(lead + trail),
                );
                if lead > 0.0 {
                    self.draw_now(
                        cx,
                        Rect::new(slot.x, slot.y, slot.w, cx.px(NOW_LINE)),
                        &laid,
                        now,
                        twelve,
                        0.0,
                    );
                }
                if last {
                    self.draw_now(
                        cx,
                        Rect::new(slot.x, rect.bottom(), slot.w, cx.px(NOW_LINE)),
                        &laid,
                        now,
                        twelve,
                        ROWS_SPACING,
                    );
                }
                self.draw_event(cx, rect, list, event, (&laid, at), slots);
            }
        });
        self.tops.replace(tops);
    }

    /// The time it is now among today's events: in the times' column, a dot on the events' bars, and a line from
    /// it to the list's edge (`_nowLine`); `down` under the row before it.
    fn draw_now(&self, cx: &Cx, slot: Rect, laid: &Laid, now: Wall, twelve: bool, down: f64) {
        let red = cx.rgba(if cx.glass { GLASS_RED } else { look::RED }, 1.0);
        // Between the rows it lies between: the room under it is the rows' own spacing.
        let middle = (slot.y + cx.px(down) + (slot.h - cx.px(ROWS_SPACING)) / 2.0).round();
        let x = slot.x + cx.px(ROW_PADDING.0);
        if let Some(time) = cx.line(&time_text(now, twelve), style(Type::SmallBold)) {
            let _ = time.draw(cx.context, x, middle - time.height / 2.0, red);
        }
        let bar = x + laid.at + cx.px(ROW_SPACING);
        let dot = cx.px(NOW_DOT);
        let centre = bar + cx.px(BAR.0) / 2.0;
        cx.pill(
            Rect::new(centre - dot / 2.0, middle - dot / 2.0, dot, dot),
            dot / 2.0,
            red,
        );
        let rule = cx.px(1.0).max(1.0);
        cx.pill(
            Rect::new(centre, middle - rule / 2.0, slot.right() - centre, rule),
            0.0,
            red,
        );
    }

    /// An event's row: when it starts, its calendar's colour as a bar, its title whole, how long it lasts (or
    /// "now"), and a pencil and × for Isle's own while the pointer is on it (`_eventRow`).
    fn draw_event(
        &self,
        cx: &Cx,
        rect: Rect,
        list: Rect,
        event: &Listed,
        (laid, at): (&Laid, usize),
        (has_edits, has_actions): (bool, bool),
    ) {
        let mark = laid.marks[at];
        let fade = if mark == Mark::Over { ENDED } else { 1.0 };
        cx.pill(
            rect,
            cx.px(ROW_RADIUS),
            cx.white(if cx.glass { 0.08 } else { 0.07 } * fade),
        );
        let (_, middle) = rect.middle();
        let (starts, ends, title) = &laid.texts[at];
        let left = rect.x + cx.px(ROW_PADDING.0);
        let dim = if cx.glass { 0.77 } else { 0.65 } * fade;
        if let Some(starts) = starts {
            let _ = starts.draw(
                cx.context,
                left,
                middle - starts.height / 2.0,
                cx.white(dim),
            );
        }
        // Its calendar's colour; one kept in Isle until its calendar is in reach, only the bar's outline. As tall
        // as the title beside it: one on three lines has it from its first line's top to its last line's foot.
        let tall = title
            .as_ref()
            .map_or(0.0, |title| title.height - cx.px(BAR_LEADING))
            .max(cx.px(BAR.1));
        let bar = Rect::new(
            left + laid.at + cx.px(ROW_SPACING),
            middle - tall / 2.0,
            cx.px(BAR.0),
            tall,
        );
        let ink = cx.rgba(rgb(event.color), fade);
        if event.pending {
            let _ = paint::outline_pill(
                cx.context,
                [bar.x, bar.y, bar.w, bar.h],
                cx.px(BAR_RADIUS),
                ink,
                cx.scale,
            );
        } else {
            cx.pill(bar, cx.px(BAR_RADIUS), ink);
        }
        let mut right = rect.right() - cx.px(ROW_PADDING.1);
        // The action slots, from the right: the ×, the pencil beside it (each kept for every row once any needs
        // it, so the rows' ends stay in one column).
        let mut slot = |has: bool| {
            has.then(|| {
                right -= cx.px(REMOVE);
                let rect = Rect::new(
                    right,
                    middle - cx.px(REMOVE) / 2.0,
                    cx.px(REMOVE),
                    cx.px(REMOVE),
                );
                right -= cx.px(ROW_SPACING);
                rect
            })
        };
        let remove = slot(has_actions);
        let edit = slot(has_edits);
        if let Some(ends) = ends {
            let ink = if mark == Mark::Now {
                cx.rgba(super::call::green(cx.glass), 1.0)
            } else {
                cx.white(dim)
            };
            let _ = ends.draw(
                cx.context,
                right - ends.width,
                middle - ends.height / 2.0,
                ink,
            );
        }
        if let Some(title) = title {
            let _ = title.draw(
                cx.context,
                bar.right() + cx.px(ROW_SPACING),
                middle - title.height / 2.0,
                cx.white(fade),
            );
        }
        // Isle's own: the pencil (not for one still waiting to be sent) and the × while the pointer is on the
        // row; Windows' calendars' are to read, not to open.
        let (Some(id), Some(remove)) = (event.own, remove) else {
            return;
        };
        let Some(shown) = within(rect, list) else {
            return;
        };
        // Its actions left to right: the pencil (only one that can be edited), the ×.
        let actions: Vec<(Rect, &'static str)> = [
            edit.filter(|_| editable(event))
                .map(|rect| (rect, "isle-edit-symbolic")),
            Some((remove, "isle-close-symbolic")),
        ]
        .into_iter()
        .flatten()
        .collect();
        if cx.hovered(shown) {
            for &(button, name) in &actions {
                let lit = if within(button, list).is_some() {
                    cx.hover(button, super::HOVER)
                } else {
                    0.0
                };
                if lit > 0.0 {
                    cx.pill(
                        button,
                        button.h / 2.0,
                        cx.white(if cx.glass { 0.16 } else { 0.12 } * fade * lit),
                    );
                }
                let icon = cx.px(REMOVE_ICON);
                cx.icon(
                    name,
                    button.x + (button.w - icon) / 2.0,
                    button.y + (button.h - icon) / 2.0,
                    icon,
                    if cx.glass { 0.8 } else { 0.7 } * fade,
                );
            }
        }
        // The row round its actions lights them as parts of its own, so the pointer anywhere on the row shows
        // them, and onto one lights that too.
        let mut around = Vec::with_capacity(6);
        let mut x = rect.x;
        for &(button, _) in &actions {
            around.push(Rect::new(x, rect.y, button.x - x, rect.h));
            around.push(Rect::new(button.x, rect.y, button.w, button.y - rect.y));
            around.push(Rect::new(
                button.x,
                button.bottom(),
                button.w,
                rect.bottom() - button.bottom(),
            ));
            x = button.right();
        }
        around.push(Rect::new(x, rect.y, rect.right() - x, rect.h));
        for part in around {
            if let Some(part) = within(part, list) {
                cx.target(part, Action::Calendar(Ask::Row));
            }
        }
        if let Some(edit) = edit
            .filter(|_| editable(event))
            .and_then(|edit| within(edit, list))
        {
            cx.target(edit, Action::Calendar(Ask::Edit(id)));
        }
        if let Some(remove) = within(remove, list) {
            cx.target(remove, Action::Calendar(Ask::Remove(id)));
        }
    }

    /// The Time button's caption (`_syncQuickTime`): "Time" until a time is picked, "All day", "Check time" for
    /// a bad one, or the time picked ("9:00", "9:00 AM – 10:00 AM").
    fn time_caption(&self, day: Day, twelve: bool) -> String {
        if self.time_all_day {
            return "All day".to_owned();
        }
        let start = self.time_start.edit.text().trim();
        let end = self.time_end.edit.text().trim();
        if start.is_empty() && end.is_empty() {
            return "Time".to_owned();
        }
        let (from, to) = (hhmm(start), hhmm(end));
        if from.is_none() || (!end.is_empty() && to.is_none_or(|to| to <= from.unwrap())) {
            return "Check time".to_owned();
        }
        let at = |m: i64| day.start() + m * MINUTE_MS;
        match to {
            Some(to) => range_text(at(from.unwrap()), at(to), twelve),
            None => time_text(at(from.unwrap()), twelve),
        }
    }

    /// Whether a time (or all day) was picked in the row already (`_quickTime !== null`).
    pub fn time_set(&self) -> bool {
        self.time_all_day
            || !self.time_start.edit.text().trim().is_empty()
            || !self.time_end.edit.text().trim().is_empty()
    }

    /// An `.isle-cal-action`'s text and size for `caption` (`icon` 13 px before the words, 5 px between).
    fn action(
        &self,
        cx: &Cx,
        caption: &str,
        icon: Option<&'static str>,
    ) -> Option<(Text, f64, f64)> {
        let text = cx.line(caption, style(Type::Button))?;
        let w = cx.px(2.0 * ACTION_PADDING.1)
            + icon.map_or(0.0, |_| cx.px(ACTION_ICON + ACTION_GAP))
            + text.width;
        let h = line(cx, &text) + cx.px(2.0 * ACTION_PADDING.0);
        Some((text, w, h))
    }

    /// An `.isle-cal-action` (or `.isle-cal-primary`) button: lit under the pointer (or `checked`), its icon and
    /// words centred, `action` its click.
    #[allow(clippy::too_many_arguments)]
    fn draw_action(
        &self,
        cx: &Cx,
        rect: Rect,
        text: &Text,
        icon: Option<&'static str>,
        checked: bool,
        primary: bool,
        action: Action,
    ) {
        let lit = cx
            .hover(rect, super::HOVER)
            .max(if checked { 1.0 } else { 0.0 });
        if primary {
            cx.pill(
                rect,
                cx.px(ACTION_RADIUS),
                cx.rgba(if lit > 0.0 { PRIMARY_HOVER } else { PRIMARY }, 1.0),
            );
        } else {
            cx.pill(rect, cx.px(ACTION_RADIUS), cx.white(0.09 + 0.09 * lit));
        }
        let icon_w = icon.map_or(0.0, |_| cx.px(ACTION_ICON + ACTION_GAP));
        let mut x = rect.x + (rect.w - icon_w - text.width) / 2.0;
        if let Some(name) = icon {
            let side = cx.px(ACTION_ICON);
            cx.icon(
                name,
                x,
                rect.y + (rect.h - side) / 2.0,
                side,
                match (primary, checked, name) {
                    (true, ..) | (false, true, _) => 1.0,
                    // A toggle's tick while off: faint.
                    (false, false, "isle-check-symbolic") => 0.35,
                    _ => 0.88,
                },
            );
            x += icon_w;
        }
        let _ = text.draw(
            cx.context,
            x,
            rect.y + (rect.h - text.height) / 2.0,
            cx.white(if primary { 1.0 } else { 0.88 }),
        );
        cx.target(rect, action);
    }

    /// A button on a row of fields (`.isle-cal-action` at CONTROL_H): its words, width and height.
    fn control(
        &self,
        cx: &Cx,
        caption: &str,
        icon: Option<&'static str>,
    ) -> Option<(Text, f64, f64)> {
        let (text, w, _) = self.action(cx, caption, icon)?;
        Some((text, w, cx.px(CONTROL_H)))
    }

    /// The time row under the field (`_timeEditor`, `calendar::time_row`): Start and End with their fields, and "All
    /// day" at the right (under them where the column is too narrow). Its error under it.
    fn draw_time_row(&self, cx: &Cx, column: Rect, top: f64) -> f64 {
        let entry = cx.px(TIME_CONTROL_H);
        let error_h = self
            .time_error
            .as_ref()
            .and_then(|_| cx.line("x", style(Type::Small)))
            .map_or(0.0, |t| {
                cx.px(TimeRow::error_height(line(cx, &t) / cx.scale))
            });
        let words = |caption: &str| cx.line(caption, style(Type::Small));
        let (start, end) = (words("Start"), words("End"));
        // All day: a toggle with a tick, faint while off, whole while on.
        let check = Some("isle-check-symbolic");
        let all_day = self.control(cx, "All day", check);
        let css = |text: &Option<Text>| text.as_ref().map_or(0.0, |t| t.width / cx.scale);
        let layout = time_row(
            column.w / cx.scale,
            css(&start),
            css(&end),
            all_day.as_ref().map_or(0.0, |b| b.1 / cx.scale),
        );
        self.time_lines.set(1 + layout.all_day_line);
        let row = Rect::new(column.x, top, column.w, cx.px(layout.height) + error_h);
        cx.pill(
            row,
            cx.px(TIME_RADIUS),
            cx.white(if cx.glass { 0.06 } else { 0.05 }),
        );
        let middle = |line: usize| row.y + cx.px(TimeRow::line_middle(line));
        // On whole pixels, every control of the row as tall (`calendar::control_rect`).
        let span = |(x, w): (f64, f64), line: usize| {
            let [x, y, w, h] = crate::calendar::control_rect(
                row.x + cx.px(x),
                middle(line) - entry / 2.0,
                cx.px(w),
                TIME_CONTROL_H,
                cx.scale,
            );
            Rect::new(x, y, w, h)
        };
        let label = |text: &Option<Text>, (x, _): (f64, f64)| {
            if let Some(text) = text {
                let _ = text.draw(
                    cx.context,
                    row.x + cx.px(x),
                    middle(0) - text.height / 2.0,
                    cx.white(0.72),
                );
            }
        };
        let look = crate::win::field::FieldLook::entry(
            cx.glass,
            style(Type::TimeEntry),
            (FIELD_INSET, FIELD_INSET),
        );
        if !self.time_all_day {
            self.time_start.set_placeholder("HH:MM");
            self.time_end.set_placeholder("Optional");
            label(&start, layout.fields[0]);
            label(&end, layout.fields[2]);
            for (field, which, at) in [
                (&self.time_start, 0u8, layout.fields[1]),
                (&self.time_end, 1u8, layout.fields[3]),
            ] {
                let rect = span(at, 0);
                field.draw(cx, rect, &look);
                cx.target(rect, Action::Calendar(Ask::TimeField(which)));
            }
        }
        if let Some((text, _, _)) = &all_day {
            let rect = span(layout.all_day, layout.all_day_line);
            // Only once there is a title to add: until then dimmed, not clickable.
            if self.titled() {
                self.draw_action(
                    cx,
                    rect,
                    text,
                    check,
                    self.time_all_day,
                    false,
                    Action::Calendar(Ask::AllDay),
                );
            } else {
                self.draw_disabled(cx, rect, text, check);
            }
        }
        if let Some(error) = &self.time_error
            && let Some(text) = cx.line(error, style(Type::Small))
        {
            let _ = text.draw(
                cx.context,
                row.x + cx.px(PANEL_PADDING),
                row.y + cx.px(layout.height - TIME_PADDING / 2.0),
                cx.rgba(TIME_ERROR_INK, 1.0),
            );
        }
        row.bottom() + cx.px(AGENDA_SPACING)
    }

    /// Whether the add field has a title: All day and Add take a click only then.
    fn titled(&self) -> bool {
        !self.add.edit.text().trim().is_empty()
    }

    /// A button that takes no click now: dimmed (GNOME's 130 of 255), its icon and words centred.
    fn draw_disabled(&self, cx: &Cx, rect: Rect, text: &Text, icon: Option<&'static str>) {
        let faint = 130.0 / 255.0;
        cx.pill(rect, cx.px(ACTION_RADIUS), cx.white(0.09 * faint));
        let icon_w = icon.map_or(0.0, |_| cx.px(ACTION_ICON + ACTION_GAP));
        let mut x = rect.x + (rect.w - icon_w - text.width) / 2.0;
        if let Some(name) = icon {
            let side = cx.px(ACTION_ICON);
            cx.icon(name, x, rect.y + (rect.h - side) / 2.0, side, 0.35 * faint);
            x += icon_w;
        }
        let _ = text.draw(
            cx.context,
            x,
            rect.y + (rect.h - text.height) / 2.0,
            cx.white(0.88 * faint),
        );
    }

    /// The edit form in the events' place (`_form`, `calendar::form`): the title, a row of Date (what room is left),
    /// Starts and Ends with their labels over their words.
    fn draw_form(&self, cx: &Cx, list: Rect) {
        let Some(form) = &self.editing else {
            return;
        };
        let look = crate::win::field::FieldLook::entry(
            cx.glass,
            style(Type::Entry),
            (FIELD_INSET, FIELD_INSET),
        );
        let label_h = cx
            .line("Date", style(Type::Small))
            .map_or(cx.px(14.0), |t| line(cx, &t));
        // On whole pixels, every control as tall, the columns lined up (`calendar::form_rects`).
        let layout = crate::calendar::form_rects(list.x, list.y, list.w, label_h, cx.scale);
        let rect = |[x, y, w, h]: [f64; 4]| Rect::new(x, y, w, h);
        let title = rect(layout.title);
        form.title.draw(cx, title, &look);
        cx.target(title, Action::Calendar(Ask::EditField(0)));
        for (((caption, field, which), at), (lx, ly)) in [
            ("Date", &form.date, 1u8),
            ("Starts", &form.start, 2u8),
            ("Ends", &form.end, 3u8),
        ]
        .into_iter()
        .zip(layout.fields)
        .zip(layout.labels)
        {
            if let Some(words) = cx.line(caption, style(Type::Small)) {
                let _ = words.draw(cx.context, lx, ly, cx.white(0.72));
            }
            let rect = rect(at);
            field.draw(cx, rect, &look);
            cx.target(rect, Action::Calendar(Ask::EditField(which)));
        }
        // Cancel and Save changes at the right, CONTROL_GAP apart, Save ending where the title does; the calendar's
        // name (or why it refused) at the left, on their centre line.
        let (y, entry_h) = (layout.buttons_top, layout.control_h);
        let mut right = title.right();
        let mut drawn = Vec::new();
        for (caption, primary, action) in [
            ("Save changes", true, Action::Calendar(Ask::EditSave)),
            ("Cancel", false, Action::Calendar(Ask::EditCancel)),
        ] {
            if let Some((text, w, _)) = self.control(cx, caption, None) {
                let w = w.round();
                right -= w;
                drawn.push((text, Rect::new(right, y, w, entry_h), primary, action));
                right -= cx.px(CONTROL_GAP).round();
            }
        }
        let room = (right - cx.px(CONTROL_GAP) - list.x).max(1.0);
        if let Some(text) = cx.fitted(&form.status, style(Type::Small), room) {
            let _ = text.draw(
                cx.context,
                title.x + cx.px(FIELD_INSET).round(),
                (y + (entry_h - text.height) / 2.0).round(),
                cx.white(0.72),
            );
        }
        for (text, rect, primary, action) in drawn {
            self.draw_action(cx, rect, &text, None, false, primary, action);
        }
    }

    /// No events (or its calendars can't be read): "No events" and why, where a click fixes it
    /// (`.isle-empty`).
    fn draw_empty(&self, cx: &Cx, list: Rect, today: bool) {
        let title = if today {
            "No events today"
        } else {
            "No events"
        };
        let Some(empty) = cx.line(title, style(Type::Title)) else {
            return;
        };
        let note = match self.access {
            Access::NoCalendars => Some(("Add calendars in Email & accounts", true)),
            Access::Denied => Some(("Allow calendar access in Privacy & security", true)),
            // Without Isle's identity: a build that isn't signed, or a copy not installed by its setup.
            Access::Unavailable if identity::status() == Status::Unsigned => {
                Some(("Windows\u{2019} calendars need a signed Isle", false))
            }
            Access::Unavailable => {
                Some(("Windows\u{2019} calendars are not available here", false))
            }
            // Nothing in the way: what to do next.
            Access::Asking | Access::Read => Some(("Type a title above, then Add", false)),
        };
        let note =
            note.and_then(|(words, link)| cx.line(words, style(Type::Link)).map(|t| (t, link)));
        let padding = (cx.px(ACCOUNTS_PADDING.0), cx.px(ACCOUNTS_PADDING.1));
        let height = line(cx, &empty)
            + note
                .as_ref()
                .map_or(0.0, |(text, _)| line(cx, text) + 2.0 * padding.0);
        let (middle, _) = list.middle();
        // What the island must grow by for them (with the room under them the list keeps), the growth it has now left
        // out; centred in the list, never above it (over the time row).
        let need = ((height + cx.px(2.0 * ACCOUNTS_PADDING.1) - list.h) / cx.scale
            + self.grown.get())
        .ceil();
        if need != self.empty_need.get() {
            self.empty_need.set(need);
        }
        let mut y = list.y + ((list.h - height) / 2.0).max(0.0);
        let _ = empty.draw(
            cx.context,
            middle - empty.width / 2.0,
            y,
            cx.white(if cx.glass { 0.7 } else { 0.55 }),
        );
        y += line(cx, &empty);
        let Some((text, link)) = note else {
            return;
        };
        let rect = Rect::new(
            middle - text.width / 2.0 - padding.1,
            y,
            text.width + 2.0 * padding.1,
            line(cx, &text) + 2.0 * padding.0,
        );
        let ink = if link {
            let lit = cx.hover(rect, super::HOVER);
            if lit > 0.0 {
                cx.pill(
                    rect,
                    cx.px(ACCOUNTS_RADIUS),
                    cx.white(if cx.glass { 0.12 } else { 0.08 } * lit),
                );
            }
            cx.target(rect, Action::Calendar(Ask::Accounts));
            // A link, in Windows' accent as its own links are.
            cx.rgba(look::accent(), 1.0)
        } else {
            // Nothing to click: written as a hint (`.isle-empty-hint`).
            cx.white(if cx.glass { 0.67 } else { 0.5 })
        };
        let _ = text.draw(cx.context, rect.x + padding.1, rect.y + padding.0, ink);
    }

    /// The world clocks in full: a row per city, its sky, its name, its day when not today's and how far ahead,
    /// and its time (`_buildWorld`, `_tickWorld`).
    fn draw_world(&self, cx: &Cx, list: Rect, now: Wall, today: Day, twelve: bool) {
        let content = crate::calendar::event_rows(&vec![ROW; self.cities.len()]).1;
        // Kept for the wheel.
        let content = cx.px(content);
        let most = (content - list.h).max(0.0);
        self.list
            .set((list, most / cx.scale, list.h / cx.scale, true));
        let scroll = cx.px(self.world_scroll).clamp(0.0, most);
        let step = cx.px(ROW + ROWS_SPACING);
        scrolled(cx, list, (scroll > 0.5, scroll < most - 0.5), || {
            for (i, city) in self.cities.iter().enumerate() {
                let rect = Rect::new(
                    list.x,
                    list.y - scroll + step * i as f64,
                    list.w,
                    cx.px(ROW),
                );
                if rect.bottom() <= list.y || rect.y >= list.bottom() {
                    continue;
                }
                let there = zone_now(&city.zone).unwrap_or(now);
                let (there_day, hour, ..) = civil(there);
                let flat = cx.white(if cx.glass { 0.08 } else { 0.07 });
                cx.pill(rect, cx.px(ROW_RADIUS), flat);
                let (_, middle) = rect.middle();
                let icon = cx.px(SKY);
                cx.icon(
                    sky(hour),
                    rect.x + cx.px(CITY_PADDING),
                    middle - icon / 2.0,
                    icon,
                    0.9,
                );
                let mut right = rect.right() - cx.px(CITY_PADDING);
                if let Some(time) = cx.line(&time_text(there, twelve), style(Type::Title)) {
                    right -= time.width;
                    let _ = time.draw(cx.context, right, middle - time.height / 2.0, cx.white(1.0));
                }
                right -= cx.px(ROW_SPACING);
                let ahead = offset_text(((there - now) as f64 / 60_000.0).round() as i64);
                let meta = [day_text(there_day, today), ahead.as_str()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" \u{00b7} ");
                if let Some(meta) = (!meta.is_empty())
                    .then(|| cx.line(&meta, style(Type::Small)))
                    .flatten()
                {
                    right -= meta.width;
                    let _ = meta.draw(
                        cx.context,
                        right,
                        middle - meta.height / 2.0,
                        cx.white(if cx.glass { 0.7 } else { 0.55 }),
                    );
                }
                right -= cx.px(ROW_SPACING);
                let name_x = rect.x + cx.px(TITLE_X);
                if let Some(name) =
                    cx.fitted(&city.name, style(Type::Title), (right - name_x).max(1.0))
                {
                    let _ = name.draw(
                        cx.context,
                        name_x,
                        middle - name.height / 2.0,
                        cx.white(1.0),
                    );
                }
            }
        });
    }

    /// The cities at a glance, under a line: each with its time, three at most and the rest counted; a click
    /// shows them in full.
    fn draw_strip(&self, cx: &Cx, strip: Rect, twelve: bool) {
        let hover = cx.hovered(strip);
        cx.pill(
            Rect::new(strip.x, strip.y, strip.w, cx.px(STRIP_LINE)),
            0.0,
            cx.white(if cx.glass { 0.16 } else { 0.1 }),
        );
        let top = strip.y + cx.px(STRIP_LINE + STRIP_PADDING.0);
        let height = strip.bottom() - top;
        let city_ink = cx.white(match (cx.glass, hover) {
            (true, _) => 0.7,
            (false, true) => 0.8,
            (false, false) => 0.55,
        });
        let inner = Rect::new(
            strip.x + cx.px(STRIP_PADDING.1),
            strip.y,
            (strip.w - cx.px(2.0 * STRIP_PADDING.1)).max(0.0),
            strip.h,
        );
        let mut x = inner.x;
        let mut words: Vec<(Text, bool)> = Vec::new();
        for city in self.cities.iter().take(STRIP_CITIES) {
            let time = zone_now(&city.zone).map(|there| time_text(there, twelve));
            if let Some(name) = cx.line(&city.name, style(Type::Small)) {
                words.push((name, false));
            }
            if let Some(time) = time.and_then(|time| cx.line(&time, style(Type::SmallBold))) {
                words.push((time, true));
            }
        }
        if self.cities.len() > STRIP_CITIES {
            let more = format!("+{}", self.cities.len() - STRIP_CITIES);
            if let Some(more) = cx.line(&more, style(Type::Small)) {
                words.push((more, false));
            }
        }
        clipped(cx, inner, || {
            for (text, time) in &words {
                let ink = if *time { cx.white(1.0) } else { city_ink };
                let _ = text.draw(cx.context, x, top + (height - text.height) / 2.0, ink);
                x += text.width + cx.px(if *time { CHIPS_SPACING } else { CHIP_SPACING });
            }
        });
        cx.target(strip, Action::Calendar(Ask::ShowWorld));
    }
}

/// What a click on the page asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// A day of the month: its events.
    Day(Day),
    /// The month before (-1) or after (1).
    Month(i32),
    /// Back to today, in its month: the month's name, or Today.
    Today,
    /// The globe: the world clocks in place of the day's events, or back.
    World,
    /// The strip of cities: the world clocks.
    ShowWorld,
    /// The add field: an event typed for the day picked. (Taken by the island's field once it types.)
    Add,
    /// The button that adds what was typed, with the times picked (the field's Enter).
    AddEvent,
    /// The Time button: the time row under the field, or back.
    Time,
    /// The time row's "All day": the event takes the whole day.
    AllDay,
    /// A time row's field: Start (0) or End (1). (Taken by the island's field.)
    TimeField(u8),
    /// A row's pencil: the edit form for one of Isle's own.
    Edit(u64),
    /// An edit form's field: its title (0), date (1), start (2) or end (3). (Taken by the island's field.)
    EditField(u8),
    /// The edit form's Cancel and Save changes.
    EditCancel,
    EditSave,
    /// The × of one of Isle's own events.
    Remove(u64),
    /// Windows' Settings, where calendars are added or let be read.
    Accounts,
    /// An event's alert's Join: its meeting.
    Join(String),
    /// A row of Isle's own: under the pointer it shows its ×, a click does nothing.
    Row,
}

/// A text's line as St lays it out: its height in whole CSS pixels.
/// Whether the day's rows keep a pencil's slot and a ×'s (each for every row once any needs it, so the times stay
/// in one column; `hasEdits`, `hasActions`).
fn slots(events: &[Listed]) -> (bool, bool) {
    (
        events.iter().any(editable),
        events.iter().any(|event| event.own.is_some()),
    )
}

/// The day's events laid out in a list: each row's height (CSS px; the line at the time it is now taking NOW_LINE
/// more over the row it lies before, or under the last), its words, its mark, the times' column's width (pixels)
/// and where the line lies.
struct Laid {
    rows: Vec<f64>,
    texts: Vec<(Option<Text>, Option<Text>, Option<Text>)>,
    marks: Vec<Mark>,
    at: f64,
    line: Option<usize>,
}

/// `events` in a list `width` pixels wide: when each starts, its row's end, and its title whole on as many lines
/// as it takes between them (`_eventRow`; never ending in "…").
fn lay_out(
    texts: &Texts,
    graphics: &Graphics,
    scale: f64,
    width: f64,
    events: &[Listed],
    (day, now, twelve): (Day, Wall, bool),
) -> Laid {
    let px = |v: f64| v * scale;
    let small = |words: &str, kind: Type| {
        (!words.is_empty())
            .then(|| texts.line(graphics, words, style(kind)).ok())
            .flatten()
    };
    // Today's against the time it is; another day's only as they are.
    let (marks, line) = if day == Day::of(now) {
        crate::calendar::agenda_marks(events, now)
    } else {
        (vec![Mark::Plain; events.len()], None)
    };
    // The times in one column: as wide as "All day", or the widest time of day.
    let widest = time_text(crate::calendar::wall(day, 22, 48, 0, 0), twelve);
    let at = ["All day", &widest]
        .iter()
        .filter_map(|words| small(words, Type::Small))
        .map(|text| text.width.ceil())
        .fold(0.0, f64::max);
    let (has_edits, has_actions) = slots(events);
    let slots = f64::from(u8::from(has_edits) + u8::from(has_actions));
    let left = px(ROW_PADDING.0) + at + px(ROW_SPACING + BAR.0 + ROW_SPACING);
    let mut rows = Vec::with_capacity(events.len());
    let mut all = Vec::with_capacity(events.len());
    for (index, (event, &mark)) in events.iter().zip(&marks).enumerate() {
        let starts = small(&crate::calendar::starts(event, day, twelve), Type::Small);
        let kind = if mark == Mark::Now {
            Type::SmallBold
        } else {
            Type::Small
        };
        let ends = small(
            &crate::calendar::row_end(event, mark, day, now, twelve),
            kind,
        );
        let mut right = width - px(ROW_PADDING.1) - slots * px(REMOVE + ROW_SPACING);
        if let Some(ends) = &ends {
            right -= ends.width + px(TEXTS_APART);
        }
        let title = texts
            .wrapped(
                graphics,
                event.title,
                style(Type::Title),
                (right - left).max(1.0),
            )
            .ok();
        let title_h = title.as_ref().map_or(0.0, |title| title.height / scale);
        // Two lines and more: the row's own padding round them.
        // A title on more lines than one: the row's own room above and below it.
        let row = crate::calendar::event_row(if title_h > ROW {
            title_h + 2.0 * ROW_INSET
        } else {
            title_h
        })
        .ceil();
        let line_here =
            line == Some(index) || (index + 1 == events.len() && line == Some(events.len()));
        rows.push(row + if line_here { NOW_LINE } else { 0.0 });
        all.push((starts, ends, title));
    }
    Laid {
        rows,
        texts: all,
        marks,
        at,
        line,
    }
}

fn line(cx: &Cx, text: &Text) -> f64 {
    cx.px((text.height / cx.scale).ceil())
}

/// An event's colour, 0 to 255, as 0 to 1.
fn rgb([r, g, b]: [u8; 3]) -> [f64; 3] {
    [r, g, b].map(|c| f64::from(c) / 255.0)
}

/// Whether `event` is one of Isle's own that can be edited (`editable`): not one still waiting to be sent.
fn editable(event: &Listed) -> bool {
    event.own.is_some() && !event.pending
}

/// `rect` cut to `to`, if any of it is left.
fn within(rect: Rect, to: Rect) -> Option<Rect> {
    let (x0, y0) = (rect.x.max(to.x), rect.y.max(to.y));
    let (x1, y1) = (rect.right().min(to.right()), rect.bottom().min(to.bottom()));
    (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// An icon button with no fill until the pointer is on it (`.isle-button-flat`; `.isle-button:hover`).
fn flat(cx: &Cx, rect: Rect, icon: &'static str, size: f64, opacity: f64, action: Action) {
    let lit = cx.hover(rect, super::HOVER);
    if lit > 0.0 {
        cx.pill(
            rect,
            rect.h.min(rect.w) / 2.0,
            cx.white(if cx.glass { 0.16 } else { 0.12 } * lit),
        );
    }
    let side = cx.px(size);
    let (mx, my) = rect.middle();
    cx.icon(icon, mx - side / 2.0, my - side / 2.0, side, opacity);
    cx.target(rect, action);
}

/// Draws `draw` cut to `rect`.
fn clipped(cx: &Cx, rect: Rect, draw: impl FnOnce()) {
    unsafe {
        cx.context.PushAxisAlignedClip(
            &D2D_RECT_F {
                left: rect.x as f32,
                top: rect.y as f32,
                right: rect.right() as f32,
                bottom: rect.bottom() as f32,
            },
            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
    }
    draw();
    unsafe { cx.context.PopAxisAlignedClip() };
}

/// Draws a list cut to `view`, fading out over FADE at its top or its foot (`above`, `below`: a row cut there, more
/// beyond it) instead of being cut sharp (`-st-vfade-offset`).
fn scrolled(cx: &Cx, view: Rect, (above, below): (bool, bool), draw: impl FnOnce()) {
    if view.w <= 0.0 || view.h <= 0.0 {
        return;
    }
    let brush = if above || below {
        fade_brush(cx, view, above, below).ok()
    } else {
        None
    };
    let parameters = D2D1_LAYER_PARAMETERS1 {
        contentBounds: D2D_RECT_F {
            left: view.x as f32,
            top: view.y as f32,
            right: view.right() as f32,
            bottom: view.bottom() as f32,
        },
        geometricMask: ManuallyDrop::new(None),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: 1.0,
        opacityBrush: ManuallyDrop::new(brush),
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
    };
    unsafe { cx.context.PushLayer(&parameters, None) };
    draw();
    unsafe { cx.context.PopLayer() };
    // Ours to let go of once the layer is done with it.
    drop(ManuallyDrop::into_inner(parameters.opacityBrush));
}

/// Clear at an edge that scrolls on, whole FADE pixels in.
fn fade_brush(cx: &Cx, view: Rect, above: bool, below: bool) -> windows::core::Result<ID2D1Brush> {
    let part = (cx.px(FADE) / view.h).min(0.5) as f32;
    let (clear, whole) = (color(0.0, 0.0, 0.0, 0.0), color(0.0, 0.0, 0.0, 1.0));
    let stop = |position: f32, color| D2D1_GRADIENT_STOP { position, color };
    let mut stops = vec![stop(0.0, if above { clear } else { whole })];
    if above {
        stops.push(stop(part, whole));
    }
    if below {
        stops.push(stop(1.0 - part, whole));
    }
    stops.push(stop(1.0, if below { clear } else { whole }));
    unsafe {
        let target: ID2D1RenderTarget = cx.context.cast()?;
        let collection =
            target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let brush = cx.context.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    x: view.x as f32,
                    y: view.y as f32,
                },
                endPoint: Vector2 {
                    x: view.x as f32,
                    y: view.bottom() as f32,
                },
            },
            None,
            &collection,
        )?;
        brush.cast()
    }
}
