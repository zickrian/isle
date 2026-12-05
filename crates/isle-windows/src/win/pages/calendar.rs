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
    Appointment, Day, Listed, View, Wall, busy_days, civil, day_text, day_title, ended, events_on,
    grid, hint, month_title, offset_text, preview, row_height, sky, time_text, weekday_letters,
    when,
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
const MONTH_WIDTH: f64 = 196.0;
const MONTH_SPACING: f64 = 2.0;
const COLUMNS_SPACING: f64 = 24.0;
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
const DOT_BOTTOM: f64 = 1.0;

/// The day's column: its parts 5 px apart (`.isle-cal-agenda`), its header's 8 (`.isle-cal-day-header`).
const AGENDA_SPACING: f64 = 5.0;
const HEADER_SPACING: f64 = 8.0;
/// Today: 2 px above and below its word, 9 at its sides (`.isle-cal-today`).
const TODAY_PADDING: (f64, f64) = (2.0, 9.0);
/// The globe: a 13 px icon, 4 px round it (`.isle-cal-world-toggle`), its middle under the header's gear, whose
/// 15 px icon ends on the page's edge (GEAR_ICON, `underGear`); dimmed while off (150 of 255).
const GLOBE_ICON: f64 = 13.0;
const GLOBE_PADDING: f64 = 4.0;
const GEAR_ICON: f64 = 15.0;
const GLOBE_OFF: f64 = 150.0 / 255.0;
/// The add field: 30 px tall, its 13 px + 11 px in, 12 px left at its end; its words where the events' titles start
/// (`.isle-cal-add`, `.isle-task-add-icon`).
const FIELD_HEIGHT: f64 = 30.0;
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

/// Today under the pointer (#ff5f55); on glass the month's name lifted (#ff968d).
const RED_HOVER: [f64; 3] = [1.0, 0x5f as f64 / 255.0, 0x55 as f64 / 255.0];
const GLASS_RED: [f64; 3] = [1.0, 0x96 as f64 / 255.0, 0x8d as f64 / 255.0];
/// Isle's greys: a button's (#2c2c2e, #3a3a3c under the pointer).
const BUTTON: [f64; 3] = [0.173, 0.173, 0.18];
const BUTTON_HOVER: [f64; 3] = [0.227, 0.227, 0.235];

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

#[derive(Default)]
pub struct CalendarPage {
    /// Isle's own events.
    pub own: Calendar,
    /// The field to type an event in, for the day picked (the island takes the keyboard only while it is typed in).
    pub add: crate::win::field::Field,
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
}

impl CalendarPage {
    /// Whether its tab shows: always, as Isle's own events need nothing of Windows.
    pub fn available(&self) -> bool {
        true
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
        let agenda = Rect::new(page.x + left, page.y, (page.w - left).max(0.0), page.h);
        self.draw_month(cx, month, today);
        self.draw_agenda(cx, agenda, today, now, twelve);
    }

    /// The month: its name and year (a click: today) and the arrows, the weekdays' letters, and the grid, centred
    /// in the page's height (`_buildMonth`, `_renderMonth`).
    fn draw_month(&self, cx: &Cx, column: Rect, today: Day) {
        let grid_height = GRID_HEIGHT;
        let (year, month) = self.view.month(today);
        let selected = self.view.selected(today);
        let (lead, days, rows) = grid(year, month, self.week_start);
        let six = rows > 5;
        let row = cx.px(row_height(grid_height, rows));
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
        for (at, icon, step) in [
            (2.0, "isle-chevron-left-symbolic", -1),
            (1.0, "isle-chevron-right-symbolic", 1),
        ] {
            let rect = Rect::new(
                column.right() - at * arrow,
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
        let cell = cx.px(CELL);
        for (i, letter) in letters.iter().enumerate() {
            let rest = self.weekend.contains(&((self.week_start + i as u32) % 7));
            let ink = match (cx.glass, rest) {
                (false, false) => 0.55,
                (false, true) => 0.5,
                (true, false) => 0.7,
                (true, true) => 0.67,
            };
            if let Some(text) = cx.line(letter, style(Type::Weekday)) {
                let x = column.x + cell * i as f64 + (cell - text.width) / 2.0;
                let _ = text.draw(cx.context, x, letters_top, cx.white(ink));
            }
        }

        // The days: today red, the day picked grey, a dot under a day with events.
        let grid_top = letters_top + weekdays + cx.px(MONTH_SPACING);
        let busy = busy_days(year, month, &self.system, self.own.events());
        let side = cx.px(DAY[usize::from(six)]);
        let dot = cx.px(DOT);
        let dot_bottom = cx.px(DOT_BOTTOM);
        for number in 1..=days {
            let Some(date) = Day::new(year, month, number) else {
                continue;
            };
            let index = lead + number - 1;
            let cell_rect = Rect::new(
                column.x + cell * f64::from(index % 7),
                grid_top + row * f64::from(index / 7),
                cell,
                row,
            );
            let (mx, my) = cell_rect.middle();
            let circle = Rect::around(mx, my, side, side);
            let is_today = date == today;
            let picked = !is_today && date == selected;
            // Lit under the pointer, eased (`.isle-cal-day`'s 120 ms).
            let fill = cx.hover_fill(circle, |hover| {
                if is_today {
                    cx.rgba(if hover { RED_HOVER } else { look::RED }, 1.0)
                } else if picked {
                    cx.white(if cx.glass { 0.26 } else { 0.22 })
                } else if hover {
                    cx.white(if cx.glass { 0.16 } else { 0.12 })
                } else {
                    cx.white(0.0)
                }
            });
            if let Some(fill) = Some(fill).filter(|fill| fill.a > 0.0) {
                cx.pill(circle, side / 2.0, fill);
            }
            let rest = !is_today && !picked && self.weekend.contains(&date.weekday());
            if let Some(text) = cx.line(&number.to_string(), style(Type::Day { today: is_today })) {
                let ink = if rest {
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
                let ink = if is_today {
                    cx.white(1.0)
                } else {
                    cx.white(if cx.glass { 0.68 } else { 0.55 })
                };
                cx.pill(
                    Rect::new(
                        mx - dot / 2.0,
                        cell_rect.bottom() - dot_bottom - dot,
                        dot,
                        dot,
                    ),
                    dot / 2.0,
                    ink,
                );
            }
            cx.target(circle, Action::Calendar(Ask::Day(date)));
        }
    }

    /// The day's side: its header, the add field, the events (or the world clocks), and the strip of cities
    /// (`_buildAgenda`).
    fn draw_agenda(&self, cx: &Cx, column: Rect, today: Day, now: Wall, twelve: bool) {
        let cities = !self.cities.is_empty();
        let world = self.world && cities;
        let selected = self.view.selected(today);

        // The header: the day (or "World Clocks"), Today while another day or month shows, the globe.
        let mut right = column.right();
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
            let fill = cx.hover_fill(rect, |hover| match (cx.glass, hover) {
                (true, false) => cx.white(0.14),
                (true, true) => cx.white(0.2),
                (false, false) => cx.rgba(BUTTON, 1.0),
                (false, true) => cx.rgba(BUTTON_HOVER, 1.0),
            });
            cx.pill(rect, rect.h / 2.0, fill);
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
            let shade = |hover: bool| match (hover, world) {
                (true, _) if cx.glass => 0.16,
                (_, true) => 0.18,
                (true, false) => 0.1,
                (false, false) => 0.0,
            };
            let lit = cx.hover(rect, super::HOVER);
            let fill = shade(false) + (shade(true) - shade(false)) * lit;
            if let Some(fill) = Some(fill).filter(|&fill| fill > 0.0) {
                cx.pill(rect, rect.h / 2.0, cx.white(fill));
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
        let mut y = column.y + header + cx.px(AGENDA_SPACING);

        // The add field (`.isle-cal-add`): typed in on a click (the island's field takes the keys); how the line
        // reads ("8:00 PM") at its end as it is typed (`_previewLine`).
        if !world {
            let field = Rect::new(column.x, y, column.w, cx.px(FIELD_HEIGHT));
            self.add.set_placeholder(hint(twelve));
            let typed = self.add.edit.text();
            let preview = (!typed.trim().is_empty())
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
            y = field.bottom() + cx.px(AGENDA_SPACING);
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
        }
        let list = Rect::new(column.x, y, column.w, (bottom - y).max(0.0));
        if world {
            self.draw_world(cx, list, now, today, twelve);
        } else {
            self.draw_events(cx, list, selected, now, twelve);
        }
    }

    /// The day's events, scrolled; "No events" when it has none.
    fn draw_events(&self, cx: &Cx, list: Rect, day: Day, now: Wall, twelve: bool) {
        let events = events_on(day, &self.system, self.own.events());
        if events.is_empty() {
            self.list.set((list, 0.0, list.h / cx.scale, false));
            self.draw_empty(cx, list);
            return;
        }
        // With Isle's own events (×) among them, the others keep the ×'s room, so all their times line up.
        let removable = events.iter().any(|event| event.own.is_some());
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
                    self.draw_event(cx, rect, list, event, (day, now, twelve), removable);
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

    /// An event's row: its calendar's colour as a dot, its title, when it is, and a × for Isle's own while the
    /// pointer is on it (`_eventRow`).
    fn draw_event(
        &self,
        cx: &Cx,
        rect: Rect,
        list: Rect,
        event: &Listed,
        (day, now, twelve): (Day, Wall, bool),
        removable: bool,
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
        let remove = removable.then(|| {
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
            right -= cx.px(ROW_SPACING);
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
        // Isle's own: the × while the pointer is on the row; Windows' calendars' are to read, not to open.
        let (Some(id), Some(remove)) = (event.own, remove) else {
            return;
        };
        let Some(shown) = within(rect, list) else {
            return;
        };
        if cx.hovered(shown) {
            let lit = if within(remove, list).is_some() {
                cx.hover(remove, super::HOVER)
            } else {
                0.0
            };
            if lit > 0.0 {
                cx.pill(
                    remove,
                    remove.h / 2.0,
                    cx.white(if cx.glass { 0.16 } else { 0.12 } * fade * lit),
                );
            }
            let icon = cx.px(REMOVE_ICON);
            cx.icon(
                "isle-close-symbolic",
                remove.x + (remove.w - icon) / 2.0,
                remove.y + (remove.h - icon) / 2.0,
                icon,
                if cx.glass { 0.8 } else { 0.7 } * fade,
            );
        }
        // The row round its × lights it as a part of its own, so the pointer anywhere on the row shows the ×, and
        // onto the × lights that too.
        let around = [
            Rect::new(rect.x, rect.y, remove.x - rect.x, rect.h),
            Rect::new(remove.x, rect.y, remove.w, remove.y - rect.y),
            Rect::new(
                remove.x,
                remove.bottom(),
                remove.w,
                rect.bottom() - remove.bottom(),
            ),
            Rect::new(
                remove.right(),
                rect.y,
                rect.right() - remove.right(),
                rect.h,
            ),
        ];
        for part in around {
            if let Some(part) = within(part, list) {
                cx.target(part, Action::Calendar(Ask::Row));
            }
        }
        if let Some(remove) = within(remove, list) {
            cx.target(remove, Action::Calendar(Ask::Remove(id)));
        }
    }

    /// "No events", and under it what keeps Windows' calendars away, if anything: where to add one, where to let
    /// Isle read them, or that they can't be read here.
    fn draw_empty(&self, cx: &Cx, list: Rect) {
        let Some(empty) = cx.line("No events", style(Type::Title)) else {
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
                cx.pill(
                    rect,
                    cx.px(ROW_RADIUS),
                    cx.white(if cx.glass { 0.08 } else { 0.07 }),
                );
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
