// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Calendar page (gnome-extension/src/pages/calendar.js): the month at the left, its name in red over the
//! weekdays' letters and the days (today a red circle, the day picked a grey one, a dot under each day with events);
//! at the right the day picked, Today when another day or month shows, the globe; the field to add an event; the
//! day's events, Windows' calendars' in their colours and Isle's own in orange with a × to remove them; and the world
//! clocks, a strip under the events and in full in their place.

use std::cell::Cell;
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
    Appointment, CONTROL_GAP, CONTROL_H, Day, FIELD_INSET, Listed, MINUTE_MS, PANEL_PADDING,
    TimeRow, View, Wall, busy_days, civil, day_text, day_title, ended, events_on, grid, hhmm, hint,
    month_title, offset_text, preview, range_text, row_height, sky, time_row, time_text,
    weekday_letters, when,
};
use crate::look;
use crate::package::Status;
use crate::win::calendar::{now_wall, zone_now};
use crate::win::identity;
use crate::win::paint::{Text, color};
use crate::win::text::Style;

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
/// corners), its words on the page's edge and its pill 4 px past it, the two 5 px apart (`-month-title-box`); 2 px
/// under the header (`.isle-cal-month-header`).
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
/// The preview's room from the typed words (`.isle-cal-preview`'s margin).
const PREVIEW_GAP: f64 = 8.0;
const FIELD_ICON: f64 = 13.0;
const FIELD_PADDING: (f64, f64) = (11.0, 12.0);
/// A row: at least 26 px tall, 7 px corners, 10 px in at the left, 8 at the right (a city's 10), its parts 8 apart;
/// 3 px between rows and 2 under the last (`.isle-cal-event`, `.isle-cal-world-row`, `.isle-cal-events`).
const ROW: f64 = 26.0;
const ROW_RADIUS: f64 = 7.0;
const ROW_PADDING: (f64, f64) = (10.0, 8.0);
const CITY_PADDING: f64 = 10.0;
const ROW_SPACING: f64 = 8.0;
/// A row's texts at its left and right stay this far apart.
const TEXTS_APART: f64 = 12.0;
const ROWS_SPACING: f64 = 3.0;
const ROWS_BOTTOM: f64 = 2.0;
/// An event's dot: 7 px, 4 px into its 16 px slot (`.isle-cal-event-dot`); every row's title (and the field's
/// words) start past the slot, at 34.
const EVENT_DOT: f64 = 7.0;
const DOT_LEFT: f64 = 4.0;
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
/// The strip of cities: a 1 px line over it, 3 px under the line and 2 at the sides; 14 px between cities and 5
/// between a city and its time (`.isle-cal-world-strip`, `-strip-box`, `-chip`); three named, the rest counted
/// (STRIP_CITIES).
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
    /// `.isle-cal-preview`: how a typed line reads, at the field's end.
    Preview,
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
            Type::Preview => (12.0, 500.0, 0.0),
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
    /// The day's header and the strip of cities under the events (with the room before it), as last drawn (CSS
    /// px; neither changes with the page's height): what the edit form has left (`growth`).
    header_h: Cell<f64>,
    strip_h: Cell<f64>,
    /// How much taller the island was last made for the page (`growth`, CSS px).
    pub grown: Cell<f64>,
    /// How many lines the time row took when last drawn (All day under its fields where the column is narrow).
    time_lines: Cell<usize>,
}

impl CalendarPage {
    /// A page on today's events, its short fields (the time row's) taking "HH:MM"/"YYYY-MM-DD" at most.
    pub fn new() -> Self {
        Self {
            time_start: crate::win::field::Field::new("", SHORT_MAX),
            time_end: crate::win::field::Field::new("", SHORT_MAX),
            ..Self::default()
        }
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

    /// Whether its tab shows: always, as Isle's own events need nothing of Windows.
    pub fn available(&self) -> bool {
        true
    }

    /// The island's width (CSS px) for the add row whole (`calendar::page_width`), `measure` giving a text's width
    /// in CSS px in a style of the page. The Time button as it reads now (`_syncNeededWidth`): "Time" asks for no
    /// more than the usual island; a range picked may widen it.
    pub fn wanted_width(&self, twelve: bool, measure: impl Fn(&str, Type) -> f64) -> f64 {
        let button = |words: &str, icon: bool| {
            2.0 * ACTION_PADDING.1
                + if icon { ACTION_ICON + ACTION_GAP } else { 0.0 }
                + measure(words, Type::Button)
        };
        crate::calendar::page_width(
            measure(hint(twelve), Type::Field),
            button(
                &self.time_caption(self.view.selected(Day::of(now_wall())), twelve),
                true,
            ),
            button("Add", false),
        )
    }

    /// Whether `growth` reads its small words' height: only while the time row says an error or the form shows
    /// (measuring them makes a layout).
    pub fn growth_reads_small(&self) -> bool {
        self.editing.is_some() || self.time_error.is_some()
    }

    /// How much taller the open island grows for the page (CSS px) so no event or field is cut: by the time row
    /// while it is open, or by what the edit form needs past the events' room (`calendar::page_growth`), `room` at
    /// most. `small`: a line of its small words, as tall as the time row's error and the form's labels (CSS px).
    pub fn growth(&self, small: f64, room: f64) -> f64 {
        let world = self.world && !self.cities.is_empty();
        let time_row = if self.time_open && !world && self.editing.is_none() {
            let error = self
                .time_error
                .as_ref()
                .map_or(0.0, |_| small + CONTROL_GAP - PANEL_PADDING / 2.0);
            let row = TimeRow::height_of(self.time_lines.get().max(1)) + error + AGENDA_SPACING;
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
            let content = if events == 0 {
                0.0
            } else {
                events as f64 * (ROW + ROWS_SPACING) - ROWS_SPACING + ROWS_BOTTOM
            };
            crate::calendar::time_row_growth(row, room, content)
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
    pub fn reveal(&mut self, day: Day, id: u64) {
        let events = events_on(day, &self.system, self.own.events());
        let Some(row) = events.iter().position(|event| event.own == Some(id)) else {
            return;
        };
        let (_, _, height, _) = self.list.get();
        let top = row as f64 * (ROW + ROWS_SPACING);
        let to = self.scroll.max(top + ROW - height).min(top).max(0.0);
        if (to - self.scroll).abs() > 0.5 {
            self.scroll_from = Some((
                self.shown_scroll(std::time::Instant::now()),
                std::time::Instant::now(),
            ));
        }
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
        let scroll = if world {
            &mut self.world_scroll
        } else {
            &mut self.scroll
        };
        let from = scroll.clamp(0.0, most);
        *scroll = (from + step).clamp(0.0, most);
        (*scroll - from).abs() > 0.01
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

        // "NOVEMBER 2026", the pill under the pointer reaching past its words; a click is today.
        let title = Rect::new(
            column.x - cx.px(TITLE_PADDING.1),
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
            column.x,
            top + (header - name.height) / 2.0,
            cx.rgba(red, 1.0),
        );
        let _ = number.draw(
            cx.context,
            column.x + name.width + cx.px(TITLE_SPACING),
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
        if let (Some(name), Some(number)) = (
            cx.line(&month_title(today.month), style(Type::MonthName)),
            cx.line(&today.year.to_string(), style(Type::Year)),
        ) {
            let middle = inner.y + cx.px(14.0) / 2.0;
            let red = if cx.glass { GLASS_RED } else { look::RED };
            let _ = name.draw(
                cx.context,
                inner.x,
                middle - name.height / 2.0,
                cx.rgba(red, 1.0),
            );
            let _ = number.draw(
                cx.context,
                inner.x + name.width + cx.px(TITLE_SPACING),
                middle - number.height / 2.0,
                cx.white(if cx.glass { 0.67 } else { 0.5 }),
            );
        }
        let top = inner.y + cx.px(33.0);
        // Its columns 36 px at most, the grid in the middle of a wide card; the caption row spans the card.
        let (x, w) = crate::calendar::home_grid(inner.x, inner.w, cx.scale);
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

        // The add field (`.isle-cal-add`): typed in on a click (the island's field takes the keys); how the line
        // reads ("8:00 PM") at its end as it is typed (`_previewLine`). At its right the Time button, and Add
        // while it has words (`_addRow`).
        if !world && self.editing.is_none() {
            let typed = self.add.edit.text();
            let caption = self.time_caption(selected, twelve);
            let time = self.control(cx, &caption, Some("isle-clock-symbolic"));
            // Add is there from the start, dimmed until there is a title to add.
            let titled = !typed.trim().is_empty();
            let add = self.control(cx, "Add", None);
            let mut x = column.right();
            if let Some((_, w, _)) = &add {
                x -= w + cx.px(CONTROL_GAP);
            }
            if let Some((_, w, _)) = &time {
                x -= w + cx.px(CONTROL_GAP);
            }
            // On whole pixels, the field and its buttons as tall (`calendar::control_rect`).
            let snapped = |x: f64, w: f64| {
                let [x, y, w, h] = crate::calendar::control_rect(x, y, w, cx.scale);
                Rect::new(x, y, w, h)
            };
            let field = snapped(column.x, (x - column.x).max(0.0));
            // The whole hint where it fits (the island grows for it, `wanted_width`), else the short one.
            let whole = hint(twelve);
            let room = field.w - cx.px(TITLE_X + FIELD_PADDING.1);
            let fits = cx
                .line(whole, style(Type::Field))
                .is_some_and(|t| t.width <= room);
            self.add.set_placeholder(if fits {
                whole
            } else {
                crate::calendar::SHORT_HINT
            });
            let typed = self.add.edit.text();
            // A time picked is what the event gets, so the line's own reading isn't shown (`_previewLine`).
            let preview = (!typed.trim().is_empty() && !self.time_set())
                .then(|| preview(typed, selected, twelve))
                .filter(|p| !p.is_empty())
                .and_then(|p| cx.line(&p, style(Type::Preview)));
            let mut look = crate::win::field::FieldLook::entry(
                cx.glass,
                style(Type::Field),
                (
                    TITLE_X,
                    FIELD_PADDING.1
                        + preview
                            .as_ref()
                            .map_or(0.0, |p| p.width / cx.scale + PREVIEW_GAP),
                ),
            );
            // Its words where the hint's are, past the + (the hint is not set in, as StEntry's is).
            look.indent = 0.0;
            self.add.draw(cx, field, &look);
            let icon = cx.px(FIELD_ICON);
            cx.icon(
                "isle-plus-symbolic",
                field.x + cx.px(FIELD_PADDING.0),
                field.y + (field.h - icon) / 2.0,
                icon,
                if cx.glass { 0.67 } else { 0.5 },
            );
            if let Some(preview) = preview {
                let _ = preview.draw(
                    cx.context,
                    field.right() - cx.px(FIELD_PADDING.1) - preview.width,
                    field.y + (field.h - preview.height) / 2.0,
                    cx.white(if cx.glass { 0.7 } else { 0.55 }),
                );
            }
            cx.target(field, Action::Calendar(Ask::Add));
            // The buttons' middles are the field's (`y_align: CENTER`).
            let mut bx = field.right() + cx.px(CONTROL_GAP);
            if let Some((text, w, _)) = time {
                let rect = snapped(bx, w);
                self.draw_action(
                    cx,
                    rect,
                    &text,
                    Some("isle-clock-symbolic"),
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
            self.draw_empty(cx, list);
            return;
        }
        // Keep the same action slots in each row so their times line up: a pencil for one editable, a × for one
        // of Isle's own (`hasEdits`, `hasActions`).
        let has_edits = events.iter().any(|event| editable(event));
        let has_actions = events.iter().any(|event| event.own.is_some());
        let scroll = self.place_list(cx, list, events.len(), self.shown_scroll(cx.now), false);
        let step = cx.px(ROW + ROWS_SPACING);
        scrolled(cx, list, scroll, || {
            for (i, event) in events.iter().enumerate() {
                let rect = Rect::new(
                    list.x,
                    list.y - scroll.0 + step * i as f64,
                    list.w,
                    cx.px(ROW),
                );
                if rect.bottom() > list.y && rect.y < list.bottom() {
                    self.draw_event(
                        cx,
                        rect,
                        list,
                        event,
                        (day, now, twelve),
                        (has_edits, has_actions),
                    );
                }
            }
        });
    }

    /// Where the list is scrolled to (pixels) and how far it can go, for `rows` rows in `list`; kept for the wheel.
    fn place_list(&self, cx: &Cx, list: Rect, rows: usize, scroll: f64, world: bool) -> (f64, f64) {
        let content = cx.px(rows as f64 * (ROW + ROWS_SPACING) - ROWS_SPACING + ROWS_BOTTOM);
        let most = (content - list.h).max(0.0);
        self.list
            .set((list, most / cx.scale, list.h / cx.scale, world));
        (cx.px(scroll).clamp(0.0, most), most)
    }

    /// An event's row: its calendar's colour as a dot, its title, when it is, and a pencil and × for Isle's own
    /// while the pointer is on it (`_eventRow`).
    fn draw_event(
        &self,
        cx: &Cx,
        rect: Rect,
        list: Rect,
        event: &Listed,
        (day, now, twelve): (Day, Wall, bool),
        (has_edits, has_actions): (bool, bool),
    ) {
        let fade = if ended(event, now) { ENDED } else { 1.0 };
        cx.pill(
            rect,
            cx.px(ROW_RADIUS),
            cx.white(if cx.glass { 0.08 } else { 0.07 } * fade),
        );
        let (_, middle) = rect.middle();
        let dot = cx.px(EVENT_DOT);
        cx.pill(
            Rect::new(
                rect.x + cx.px(ROW_PADDING.0 + DOT_LEFT),
                middle - dot / 2.0,
                dot,
                dot,
            ),
            dot / 2.0,
            cx.rgba(rgb(event.color), fade),
        );
        let mut right = rect.right() - cx.px(ROW_PADDING.1);
        // The action slots, from the right: the ×, the pencil beside it (each kept for every row once any needs
        // it, so the times stay in one column).
        let remove = has_actions.then(|| {
            right -= cx.px(REMOVE);
            let rect = Rect::new(
                right,
                middle - cx.px(REMOVE) / 2.0,
                cx.px(REMOVE),
                cx.px(REMOVE),
            );
            right -= cx.px(ROW_SPACING);
            rect
        });
        let edit = has_edits.then(|| {
            right -= cx.px(REMOVE);
            let rect = Rect::new(
                right,
                middle - cx.px(REMOVE) / 2.0,
                cx.px(REMOVE),
                cx.px(REMOVE),
            );
            right -= cx.px(ROW_SPACING);
            rect
        });
        if let Some(time) = cx.line(&when(event, day, twelve), style(Type::Small)) {
            right -= time.width;
            let _ = time.draw(
                cx.context,
                right,
                middle - time.height / 2.0,
                cx.white(if cx.glass { 0.77 } else { 0.65 } * fade),
            );
            // The title cut short before it comes within 12 px of the time.
            right -= cx.px(TEXTS_APART);
        }
        let title_x = rect.x + cx.px(TITLE_X);
        if let Some(title) = cx.fitted(event.title, style(Type::Title), (right - title_x).max(1.0))
        {
            let _ = title.draw(
                cx.context,
                title_x,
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

    /// The time row under the field (`_timeEditor`, `calendar::time_row`): Start and End with their fields, and
    /// "All day" at the right (under them where the column is too narrow). Its error under it. Where what is under
    /// it resumes.
    fn draw_time_row(&self, cx: &Cx, column: Rect, top: f64) -> f64 {
        let entry = cx.px(CONTROL_H);
        let gap = cx.px(CONTROL_GAP);
        let error_h = self
            .time_error
            .as_ref()
            .and_then(|_| cx.line("x", style(Type::Small)))
            .map_or(0.0, |t| line(cx, &t) + gap - cx.px(PANEL_PADDING) / 2.0);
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
        // On whole pixels, as tall as the add field and its buttons (`calendar::control_rect`).
        let span = |(x, w): (f64, f64), line: usize| {
            let [x, y, w, h] = crate::calendar::control_rect(
                row.x + cx.px(x),
                middle(line) - entry / 2.0,
                cx.px(w),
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
                row.y + cx.px(layout.height) - cx.px(PANEL_PADDING) / 2.0,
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
    /// Starts and Ends with their labels over their words, then what its line says with Cancel and Save changes at
    /// the right.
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
    fn draw_empty(&self, cx: &Cx, list: Rect) {
        // A day Isle can read with nothing on it says what to do next.
        let title = if self.access == Access::Read {
            "No events \u{00b7} add one above"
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
            Access::Asking | Access::Read => None,
        };
        let note =
            note.and_then(|(words, link)| cx.line(words, style(Type::Link)).map(|t| (t, link)));
        let padding = (cx.px(ACCOUNTS_PADDING.0), cx.px(ACCOUNTS_PADDING.1));
        let height = line(cx, &empty)
            + note
                .as_ref()
                .map_or(0.0, |(text, _)| line(cx, text) + 2.0 * padding.0);
        let (middle, _) = list.middle();
        let mut y = list.y + (list.h - height) / 2.0;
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
        let scroll = self.place_list(cx, list, self.cities.len(), self.world_scroll, true);
        let step = cx.px(ROW + ROWS_SPACING);
        scrolled(cx, list, scroll, || {
            for (i, city) in self.cities.iter().enumerate() {
                let rect = Rect::new(
                    list.x,
                    list.y - scroll.0 + step * i as f64,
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

/// Draws a list within `view`, scrolled to `scroll.0` of at most `scroll.1` (pixels): fading out over FADE at an
/// edge with more beyond it, instead of being cut (`-st-vfade-offset`).
fn scrolled(cx: &Cx, view: Rect, (scroll, most): (f64, f64), draw: impl FnOnce()) {
    if view.w <= 0.0 || view.h <= 0.0 {
        return;
    }
    let (above, below) = (scroll > 0.5, scroll < most - 0.5);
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
