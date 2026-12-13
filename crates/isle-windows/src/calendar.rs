// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Calendar page's rules, as GNOME's page has them (gnome-extension/src/pages/calendar.js, calendarRules.js,
//! worldClocks.js, and alerts.js's `meeting`): days and months, what a day lists and how it is written, the days
//! with events, the alert before an event, the world clocks' words, and Isle's own events kept in a file. Nothing
//! here asks Windows, so its tests run anywhere.

use std::collections::HashSet;
use std::io;
use std::path::Path;

use isle_core::calendar::{Calendar, Event, parse};

pub const MINUTE_MS: i64 = 60_000;
pub const DAY_MS: i64 = 24 * 60 * MINUTE_MS;

/// A time on the wall clock: milliseconds since 1970-01-01 00:00 as the clock here reads it, no time zone. A day
/// is always DAY_MS long on it, as calendar.js's `addDays` keeps days whole across a daylight saving change.
pub type Wall = i64;

/// Events of a Windows calendar with no colour of its own (blue), and Isle's own (orange): SYSTEM_COLOR and
/// OWN_COLOR.
pub const SYSTEM_COLOR: [u8; 3] = [10, 132, 255];
pub const OWN_COLOR: [u8; 3] = [255, 159, 10];

/// An event's alarm waits at most this long before looking again (ALARM_NAP_MS): a sleeping computer stops the
/// timers' clock.
pub const ALARM_NAP_MS: i64 = 30_000;

/// An alarm's key is kept until this long after its event's start (REMINDER_LATE_MS); by then a reminder of the
/// desktop's own, seen late, is no longer Isle's to stand in for.
pub const REMINDER_LATE_MS: i64 = 15 * MINUTE_MS;
/// Planned again this long after an event started (its events changed, the computer woke), its alert at the
/// start still comes.
pub const START_GRACE_MS: i64 = 60_000;
/// The alert at an event's start is left out when the one before it came within this of the start: both would
/// say "now" (START_ALERT_GAP_MS).
pub const START_ALERT_GAP_MS: i64 = 30_000;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// A day of the calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    pub day: u32,
}

impl Day {
    /// The day, if the month has it.
    pub fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        ((1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day))
            .then_some(Self { year, month, day })
    }

    /// The first of `year`'s `month`.
    pub fn first(year: i32, month: u32) -> Self {
        Self {
            year,
            month: month.clamp(1, 12),
            day: 1,
        }
    }

    /// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`, as isle-core's).
    pub fn number(self) -> i64 {
        let (month, day) = (i64::from(self.month), i64::from(self.day));
        let year = i64::from(self.year) - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    /// The day `number` days after 1970-01-01 (`civil_from_days`).
    pub fn from_number(number: i64) -> Self {
        let z = number + 719_468;
        let era = z.div_euclid(146_097);
        let day_of_era = z - era * 146_097;
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let mp = (5 * day_of_year + 2) / 153;
        let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (year_of_era + era * 400 + i64::from(month <= 2)) as i32;
        Self { year, month, day }
    }

    /// The day `wall` falls on.
    pub fn of(wall: Wall) -> Self {
        Self::from_number(wall.div_euclid(DAY_MS))
    }

    /// Its midnight on the wall clock.
    pub fn start(self) -> Wall {
        self.number() * DAY_MS
    }

    /// The day `days` later (or earlier).
    pub fn add(self, days: i64) -> Self {
        Self::from_number(self.number() + days)
    }

    /// 0 for Sunday (1970-01-01 was a Thursday).
    pub fn weekday(self) -> u32 {
        (self.number() + 4).rem_euclid(7) as u32
    }

    /// "2026-11-26", as Isle's own events name their day.
    pub fn key(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Reads "2026-11-26".
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('-');
        let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() || year.len() != 4 || month.len() != 2 || day.len() != 2 {
            return None;
        }
        Self::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)
    }
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    }
}

/// The month `step` months from `year`'s `month`.
pub fn add_months(year: i32, month: u32, step: i32) -> (i32, u32) {
    let index = i64::from(year) * 12 + i64::from(month.clamp(1, 12)) - 1 + i64::from(step);
    (index.div_euclid(12) as i32, index.rem_euclid(12) as u32 + 1)
}

/// A wall-clock time from its day and time of day.
pub fn wall(day: Day, hour: u32, minute: u32, second: u32, millis: u32) -> Wall {
    day.start()
        + i64::from(hour) * 3_600_000
        + i64::from(minute) * MINUTE_MS
        + i64::from(second) * 1000
        + i64::from(millis)
}

/// The day and time of day of `at`: hour, minute, second and millisecond.
pub fn civil(at: Wall) -> (Day, u32, u32, u32, u32) {
    let day = Day::of(at);
    let into = (at - day.start()) as u32;
    (
        day,
        into / 3_600_000,
        into / 60_000 % 60,
        into / 1000 % 60,
        into % 1000,
    )
}

/// The month as its header names it: "NOVEMBER" (calendar.js's `%OB`, upper case).
pub fn month_title(month: u32) -> String {
    MONTHS[(month as usize + 11) % 12].to_uppercase()
}

/// The weekdays' letters over the grid, from the week's first day: a letter each, unless that says too little,
/// then two (calendar.js's `_buildMonth`).
pub fn weekday_letters(week_start: u32) -> [String; 7] {
    let names: [&str; 7] = std::array::from_fn(|i| WEEKDAYS[(week_start as usize + i) % 7]);
    let initials = names.map(|name| name.chars().take(1).collect::<String>().to_uppercase());
    let distinct: HashSet<&String> = initials.iter().collect();
    if distinct.len() < 4 {
        names.map(|name| name.chars().take(2).collect::<String>().to_uppercase())
    } else {
        initials
    }
}

/// Days of rest other than Saturday and Sunday, by region (format.js's WEEKENDS); 0 is Sunday.
pub fn weekend(region: &str) -> &'static [u32] {
    match region {
        "AE" | "BH" | "DZ" | "EG" | "IQ" | "JO" | "KW" | "LY" | "OM" | "QA" | "SA" | "SD"
        | "SY" | "YE" | "IL" => &[5, 6],
        "IR" => &[5],
        "AF" => &[4, 5],
        _ => &[0, 6],
    }
}

/// The week's first day from Windows' (LOCALE_IFIRSTDAYOFWEEK: "0" for Monday to "6" for Sunday), 0 for Sunday as
/// GNOME counts; Monday when it can't be read.
pub fn week_start(windows: &str) -> u32 {
    windows
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|&day| day < 7)
        .map_or(1, |day| (day + 1) % 7)
}

/// A month laid out in weeks from `week_start`: the empty cells before its first day, its days, and its weeks
/// (`_renderMonth`).
pub fn grid(year: i32, month: u32, week_start: u32) -> (u32, u32, u32) {
    let first = Day::first(year, month);
    let lead = (first.weekday() + 7 - week_start % 7) % 7;
    let days = days_in_month(year, month);
    (lead, days, (lead + days).div_ceil(7))
}

/// A week's height in CSS pixels: the grid's height shared by its weeks, no taller than MAX_ROW_HEIGHT (21).
pub fn row_height(grid_height: f64, rows: u32) -> f64 {
    21.0f64.min((grid_height / f64::from(rows.max(1))).floor())
}

/// What the page shows: the day picked and the month turned to, each following today until one is chosen. A new
/// day moves the pick along only when today was picked (`_followToday`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct View {
    picked: Option<Day>,
    turned: Option<(i32, u32)>,
}

impl View {
    /// The day whose events are listed.
    pub fn selected(&self, today: Day) -> Day {
        self.picked.unwrap_or(today)
    }

    /// The month shown, as (year, month).
    pub fn month(&self, today: Day) -> (i32, u32) {
        self.turned.unwrap_or_else(|| {
            let day = self.selected(today);
            (day.year, day.month)
        })
    }

    /// Picks `day`, turning to its month (`_select`).
    pub fn select(&mut self, day: Day, today: Day) {
        self.picked = (day != today).then_some(day);
        self.turned = None;
    }

    /// The month before (-1) or after (1) (`_moveMonth`).
    pub fn turn(&mut self, step: i32, today: Day) {
        let (year, month) = self.month(today);
        self.turned = Some(add_months(year, month, step));
    }

    /// Today, in its month (`_goToToday`).
    pub fn go_to_today(&mut self) {
        *self = Self::default();
    }

    /// A new day: today still picked goes on to it, in its month.
    pub fn follow_today(&mut self) {
        if self.picked.is_none() {
            self.turned = None;
        }
    }

    /// Whether another day or month shows (the Today button).
    pub fn away(&self, today: Day) -> bool {
        self.selected(today) != today || self.month(today) != (today.year, today.month)
    }

    /// What of Windows' calendars to read: the month shown, the day picked, and today and tomorrow for the alarms
    /// (`_requestRange`).
    pub fn span(&self, today: Day) -> (Wall, Wall) {
        let (year, month) = self.month(today);
        let first = Day::first(year, month);
        let (next_year, next_month) = add_months(year, month, 1);
        let selected = self.selected(today);
        let begin = first.min(selected).min(today);
        let end = Day::first(next_year, next_month)
            .max(selected.add(1))
            .max(today.add(2));
        (begin.start(), end.start())
    }
}

/// One of Windows' calendars' events (one time of a recurring one), as read.
#[derive(Debug, Clone, PartialEq)]
pub struct Appointment {
    /// Its calendar's and its own id, a line each (as GNOME's id names an event).
    pub id: String,
    pub title: String,
    pub start: Wall,
    pub end: Wall,
    pub color: [u8; 3],
    /// Where its meeting is joined (Meet, Zoom, Teams, Webex), if it has one.
    pub link: Option<String>,
    /// Called off by its organiser: listed, but no alert comes for it.
    pub cancelled: bool,
}

/// An event as a day lists it (`_eventsOn`'s).
#[derive(Debug, Clone, PartialEq)]
pub struct Listed<'a> {
    pub title: &'a str,
    pub start: Wall,
    pub end: Option<Wall>,
    pub all_day: bool,
    pub color: [u8; 3],
    /// One of Isle's own: its id, to remove it. None for Windows' calendars' events, which are only to read.
    pub own: Option<u64>,
    /// An own event still waiting to be sent to a calendar: not alerted of, not editable (`pending`).
    pub pending: bool,
    /// Windows' id of it, for its alarm; none for Isle's own.
    pub id: Option<&'a str>,
    pub link: Option<&'a str>,
    /// Whether an alert may come before it.
    pub alarm: bool,
}

/// "HH:MM" in minutes after midnight.
pub fn hhmm(text: &str) -> Option<i64> {
    let (hours, minutes) = text.split_once(':')?;
    let (hours, minutes): (i64, i64) = (hours.parse().ok()?, minutes.parse().ok()?);
    ((0..24).contains(&hours) && (0..60).contains(&minutes)).then_some(hours * 60 + minutes)
}

/// The times picked in the time row (`_add`'s `_quickTime`), as `Parsed::from_fields` takes them: None while
/// none is picked (the typed line's own time is read), else the start and end ("" for all day or no end), or
/// what is wrong with them in GNOME's words. The row being open or closed doesn't matter: a time picked stays
/// until cleared.
pub fn picked_time(
    all_day: bool,
    start: &str,
    end: &str,
) -> Option<Result<(String, String), &'static str>> {
    let (start, end) = (start.trim(), end.trim());
    if all_day {
        return Some(Ok((String::new(), String::new())));
    }
    if start.is_empty() && end.is_empty() {
        return None;
    }
    let (at, to) = (hhmm(start), hhmm(end));
    let field = |minutes: i64| format!("{:02}:{:02}", minutes / 60, minutes % 60);
    let Some(at) = at.filter(|_| end.is_empty() || to.is_some()) else {
        return Some(Err("Use HH:MM in 24-hour time"));
    };
    if to.is_some_and(|to| to <= at) {
        return Some(Err("End time must be after start time"));
    }
    Some(Ok((field(at), to.map(field).unwrap_or_default())))
}

/// The Calendar's controls, in CSS px, the same numbers as GNOME's: fields and the buttons on their rows
/// CONTROL_H tall, words FIELD_INSET in from a field's sides, controls CONTROL_GAP apart, a label LABEL_GAP above
/// its field (its left edge on the field's words), a panel's controls PANEL_PADDING in from its edges.
pub const CONTROL_H: f64 = 28.0;
pub const FIELD_INSET: f64 = 10.0;
pub const CONTROL_GAP: f64 = 8.0;
pub const LABEL_GAP: f64 = 4.0;
pub const PANEL_PADDING: f64 = 8.0;
/// A time field: "09:00" (or its placeholder) and its insets.
pub const TIME_FIELD_W: f64 = 62.0;
/// The day's column: its parts this far apart (`.isle-cal-agenda`).
pub const AGENDA_SPACING: f64 = 5.0;
/// A line of the page's small (11 px) words, held generously: Segoe UI Variable's is about 15 px.
pub const SMALL_LINE: f64 = 22.0;

/// The most the Calendar page makes the open island taller (CSS px), a line of its small words `small` tall: its
/// time row on two lines with its error under it, or its edit form in the whole of the events' room
/// (`page_growth`).
pub fn most_growth(small: f64) -> f64 {
    let time_row =
        TimeRow::height_of(2) + small + CONTROL_GAP - PANEL_PADDING / 2.0 + AGENDA_SPACING;
    time_row.max(form(0.0, small).height).ceil()
}

/// The month's column and the room between it and the day's (CSS px).
pub const MONTH_COLUMN: f64 = 196.0;
pub const COLUMNS_GAP: f64 = 24.0;
/// The add field's words start past its + and end this far before its end (CSS px).
pub const ADD_TEXT: (f64, f64) = (34.0, 12.0);

/// The open island's width (CSS px) for the Calendar page to show its add row whole: the month, then the field
/// with its hint (`placeholder` wide) uncut, the Time button as it reads (`chip`) and Add (`add`), CONTROL_GAP
/// apart, inside the page's 20 px sides. The island grows to it, as for the lyrics, up to its widest; past that
/// the field says the short hint (`SHORT_HINT`).
pub fn page_width(placeholder: f64, chip: f64, add: f64) -> f64 {
    2.0 * crate::layout::PAGE_INSET
        + MONTH_COLUMN
        + COLUMNS_GAP
        + ADD_TEXT.0
        + placeholder
        + ADD_TEXT.1
        + CONTROL_GAP
        + chip
        + CONTROL_GAP
        + add
}

/// The field's hint where the whole one doesn't fit.
pub const SHORT_HINT: &str = "Add an event";

/// A Home Calendar card's month: each day's column this wide at most (CSS px), the grid centred in a wider card.
pub const HOME_COLUMN_MOST: f64 = 36.0;

/// Where the Home Calendar card's month grid goes across a card's inside from `x`, `width` wide (pixels, at
/// `scale`): all of it while seven columns of HOME_COLUMN_MOST fill it, else that much, centred.
pub fn home_grid(x: f64, width: f64, scale: f64) -> (f64, f64) {
    let most = 7.0 * HOME_COLUMN_MOST * scale;
    if width <= most {
        (x, width)
    } else {
        ((x + (width - most) / 2.0).round(), most)
    }
}

/// Where `widths` start, laid left to right from `x`, CONTROL_GAP apart.
pub fn pack(x: f64, widths: &[f64]) -> Vec<f64> {
    let mut at = x;
    widths
        .iter()
        .map(|w| {
            let left = at;
            at += w + CONTROL_GAP;
            left
        })
        .collect()
}

/// The time row's parts as spans (left, width) from its own left edge, `width` wide: Start and its field, End and
/// its field, and "All day" at the right on the same line when it fits, else on a second line under the fields.
/// Every part of a line on one centre line (`line_middle`).
#[derive(Debug, Clone, PartialEq)]
pub struct TimeRow {
    pub fields: Vec<(f64, f64)>,
    pub all_day: (f64, f64),
    /// The line "All day" is on (0 or 1).
    pub all_day_line: usize,
    pub height: f64,
}

impl TimeRow {
    /// The middle of line `line` (0 or 1) from the row's top.
    pub fn line_middle(line: usize) -> f64 {
        PANEL_PADDING + CONTROL_H / 2.0 + line as f64 * (CONTROL_H + CONTROL_GAP)
    }

    /// How tall a row of `lines` lines is.
    pub fn height_of(lines: usize) -> f64 {
        2.0 * PANEL_PADDING
            + lines as f64 * CONTROL_H
            + lines.saturating_sub(1) as f64 * CONTROL_GAP
    }
}

/// The time row `width` wide for its words' widths: "Start", "End" and the "All day" button.
pub fn time_row(width: f64, start: f64, end: f64, all_day: f64) -> TimeRow {
    let widths = [start, TIME_FIELD_W, end, TIME_FIELD_W];
    let fields: Vec<(f64, f64)> = pack(PANEL_PADDING, &widths)
        .into_iter()
        .zip(widths)
        .collect();
    let (x, w) = fields[3];
    let one_line = x + w + CONTROL_GAP + all_day <= width - PANEL_PADDING;
    let all_day_line = usize::from(!one_line);
    TimeRow {
        fields,
        all_day: if one_line {
            (width - PANEL_PADDING - all_day, all_day)
        } else {
            (PANEL_PADDING, all_day)
        },
        all_day_line,
        height: TimeRow::height_of(1 + all_day_line),
    }
}

/// The edit form `width` wide, its labels `label` tall: from its top, the title's field, the labels, the Date,
/// Starts and Ends fields (Date takes what the two time fields leave), and its button row; spans and tops from
/// its own left and top.
#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub labels_top: f64,
    pub fields_top: f64,
    pub fields: [(f64, f64); 3],
    pub buttons_top: f64,
    pub height: f64,
}

pub fn form(width: f64, label: f64) -> Form {
    let date = (width - 2.0 * (TIME_FIELD_W + CONTROL_GAP)).max(0.0);
    let widths = [date, TIME_FIELD_W, TIME_FIELD_W];
    let lefts = pack(0.0, &widths);
    let labels_top = CONTROL_H + CONTROL_GAP;
    let fields_top = labels_top + label + LABEL_GAP;
    let buttons_top = fields_top + CONTROL_H + CONTROL_GAP;
    Form {
        labels_top,
        fields_top,
        fields: [
            (lefts[0], widths[0]),
            (lefts[1], widths[1]),
            (lefts[2], widths[2]),
        ],
        buttons_top,
        height: buttons_top + CONTROL_H,
    }
}

/// A control's rect in device pixels (`[x, y, w, h]`) from where it is laid out (`x`, `y`, `w` in device pixels):
/// its edges on whole pixels and every control as tall (CONTROL_H at `scale`, rounded once), however its top
/// rounds, so a field, a button and a toggle side by side or one above another never differ by a pixel.
pub fn control_rect(x: f64, y: f64, w: f64, scale: f64) -> [f64; 4] {
    let left = x.round();
    [
        left,
        y.round(),
        (x + w).round() - left,
        (CONTROL_H * scale).round(),
    ]
}

/// The edit form's parts in device pixels, laid out from `x`, `y` across `w` (device px), its labels `label` tall
/// (device px) at `scale`: the title over the whole width; Date, Starts and Ends under their labels, Starts and
/// Ends equally wide and Ends ending where the title does, Date from the title's left edge; each label at its
/// field's text inset, LABEL_GAP over it; the buttons' row top (its controls as tall as the fields).
#[derive(Debug, Clone, PartialEq)]
pub struct FormRects {
    pub title: [f64; 4],
    pub labels: [(f64, f64); 3],
    pub fields: [[f64; 4]; 3],
    pub buttons_top: f64,
    pub control_h: f64,
}

pub fn form_rects(x: f64, y: f64, w: f64, label: f64, scale: f64) -> FormRects {
    let px = |v: f64| (v * scale).round();
    let title = control_rect(x, y, w, scale);
    let (left, right, h) = (title[0], title[0] + title[2], title[3]);
    let (gap, time) = (px(CONTROL_GAP), px(TIME_FIELD_W));
    let fields_top = title[1] + h + gap + label.round() + px(LABEL_GAP);
    let ends = [right - time, fields_top, time, h];
    let starts = [ends[0] - gap - time, fields_top, time, h];
    let date = [left, fields_top, (starts[0] - gap - left).max(0.0), h];
    let fields = [date, starts, ends];
    FormRects {
        title,
        labels: fields.map(|f| {
            (
                f[0] + px(FIELD_INSET),
                fields_top - px(LABEL_GAP) - label.round(),
            )
        }),
        fields,
        buttons_top: fields_top + h + gap,
        control_h: h,
    }
}

/// How much of the time row's height (`row`, CSS px) the island grows by: only what the day's events (`content`
/// tall) would lose of the room they have without it (`list`); nothing while they still fit (GNOME's rule).
pub fn time_row_growth(row: f64, list: f64, content: f64) -> f64 {
    (content - (list - row)).clamp(0.0, row)
}

/// How much taller the open island grows on the Calendar page (CSS px) so nothing on it is cut: by the time row's
/// room while it is open (`time_row`), so the day's events keep the room they have without it; with the edit form
/// in their place (`form`, its height), by what it needs past that room (`list`). Never past `room`, what the
/// display's top half has left (the Taller page's rule); whole pixels.
pub fn page_growth(time_row: f64, form: Option<f64>, list: f64, room: f64) -> f64 {
    let wanted = match form {
        Some(form) => form - list,
        None => time_row,
    };
    wanted.min(room).max(0.0).ceil()
}

/// Isle's own events on `day`: kept in day order, so found by halving.
fn own_on<'a>(own: &'a [Event], key: &str) -> impl Iterator<Item = &'a Event> {
    let from = own.partition_point(|event| event.date.as_str() < key);
    own[from..]
        .iter()
        .take_while(move |event| event.date == key)
}

/// Each event on `day`, from Windows' calendars and Isle's own: all-day ones first, then by start.
pub fn events_on<'a>(day: Day, system: &'a [Appointment], own: &'a [Event]) -> Vec<Listed<'a>> {
    let (begin, end) = (day.start(), day.add(1).start());
    let mut events: Vec<Listed<'a>> = system
        .iter()
        .filter(|event| event.start < end && (event.end > begin || event.start >= begin))
        .map(|event| Listed {
            title: if event.title.trim().is_empty() {
                "Untitled"
            } else {
                event.title.as_str()
            },
            start: event.start,
            end: Some(event.end),
            all_day: event.start <= begin && event.end >= end,
            color: event.color,
            own: None,
            pending: false,
            id: Some(&event.id),
            link: event.link.as_deref(),
            alarm: !event.cancelled,
        })
        .collect();
    let key = day.key();
    for event in own_on(own, &key) {
        let at = |time: &Option<String>| {
            time.as_deref()
                .and_then(hhmm)
                .map(|m| begin + m * MINUTE_MS)
        };
        let start = at(&event.start);
        events.push(Listed {
            // One kept with no words (its file written by hand) is listed, and alerted of, as Windows' are.
            title: if event.title.trim().is_empty() {
                "Untitled"
            } else {
                event.title.as_str()
            },
            start: start.unwrap_or(begin),
            end: at(&event.end),
            all_day: start.is_none(),
            color: OWN_COLOR,
            own: Some(event.id),
            pending: event.send.is_some(),
            id: None,
            link: None,
            alarm: true,
        });
    }
    // All-day events first, then by start; ties as they came (stable).
    events.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.cmp(&b.start)));
    events
}

/// The days of `year`'s `month` with events, a bit each (bit `d` for day `d`) (`_busyDays`).
pub fn busy_days(year: i32, month: u32, system: &[Appointment], own: &[Event]) -> u64 {
    let first = Day::first(year, month);
    let (next_year, next_month) = add_months(year, month, 1);
    let (begin, end) = (first.start(), Day::first(next_year, next_month).start());
    let mut busy = 0u64;
    for event in system {
        // Each day it touches, within the month; one with no length on the day it is at, as `events_on` lists it.
        let until = event.end.max(event.start + 1);
        let mut day = Day::of(event.start.max(begin));
        while day.start() < end && day.start() < until {
            busy |= 1 << day.day;
            day = day.add(1);
        }
    }
    let prefix = format!("{:04}-{:02}-", first.year, first.month);
    let from = own.partition_point(|event| event.date.as_str() < prefix.as_str());
    for event in own[from..]
        .iter()
        .take_while(|event| event.date.starts_with(&prefix))
    {
        if let Some(day) = Day::parse(&event.date) {
            busy |= 1 << day.day;
        }
    }
    busy
}

/// "09:30", or "9:30 AM" with a 12-hour clock (format.js's `timeOfDay`).
pub fn time_text(at: Wall, twelve: bool) -> String {
    let (_, hour, minute, _, _) = civil(at);
    if twelve {
        let shown = match hour % 12 {
            0 => 12,
            hour => hour,
        };
        format!(
            "{shown}:{minute:02} {}",
            if hour < 12 { "AM" } else { "PM" }
        )
    } else {
        format!("{hour:02}:{minute:02}")
    }
}

/// "09:00 – 10:00", or "9:00 – 10:00 AM": AM or PM once when both have it (`rangeText`).
pub fn range_text(start: Wall, end: Wall, twelve: bool) -> String {
    let (from, to) = (time_text(start, twelve), time_text(end, twelve));
    let mark = |text: &str| -> String {
        text.trim_start_matches(|c: char| c.is_ascii_digit() || c == ':' || c == '.' || c == ' ')
            .to_owned()
    };
    let (a, b) = (mark(&from), mark(&to));
    if !a.is_empty() && a == b {
        format!("{} \u{2013} {to}", from[..from.len() - a.len()].trim())
    } else {
        format!("{from} \u{2013} {to}")
    }
}

/// When a listed event is, on the `day` shown: "All day", its start, its start and end, or "until" when it began
/// on an earlier day (`_eventRow`).
pub fn when(event: &Listed, day: Day, twelve: bool) -> String {
    if event.all_day {
        return "All day".into();
    }
    let begin = day.start();
    if event.start < begin {
        return match event.end {
            Some(end) => format!("until {}", time_text(end, twelve)),
            None => time_text(event.start, twelve),
        };
    }
    match event.end {
        Some(end) if end > event.start && end < day.add(1).start() => {
            range_text(event.start, end, twelve)
        }
        _ => time_text(event.start, twelve),
    }
}

/// Today's events still to come or under way at `now`, at most `most` (the Home card's): those all day first, as
/// the day lists them.
#[cfg(test)]
pub fn upcoming<'a, 'b>(events: &'b [Listed<'a>], now: Wall, most: usize) -> Vec<&'b Listed<'a>> {
    events
        .iter()
        .filter(|event| !ended(event, now))
        .take(most)
        .collect()
}

/// The Home card's day: its weekday ("Saturday") and its date ("12 December").
#[cfg(test)]
pub fn home_day(day: Day) -> (String, String) {
    (
        WEEKDAYS[day.weekday() as usize % 7].to_owned(),
        format!("{} {}", day.day, MONTHS[(day.month as usize + 11) % 12]),
    )
}

/// Whether a listed event is over: it recedes (`_eventRow`'s `over`).
pub fn ended(event: &Listed, now: Wall) -> bool {
    !event.all_day && event.end.unwrap_or(event.start) < now
}

/// The day over its events: "Today, 26 November", "Thursday, 3 December" (`_renderDayHeader`).
pub fn day_title(day: Day, today: Day) -> String {
    let name = match day.number() - today.number() {
        -1 => "Yesterday",
        0 => "Today",
        1 => "Tomorrow",
        _ => WEEKDAYS[day.weekday() as usize],
    };
    format!(
        "{name}, {} {}",
        day.day,
        MONTHS[(day.month as usize + 11) % 12]
    )
}

/// The add field's hint, with no other calendar to add to than Isle's own: a lunch written as the clock is set and
/// as isle-core reads it. Short enough that the page needs no more than the usual open island (`page_width`).
pub fn hint(twelve: bool) -> &'static str {
    if twelve {
        "New event \u{00b7} \u{201c}Lunch 1 PM\u{201d}"
    } else {
        "New event \u{00b7} \u{201c}Lunch 12:30\u{201d}"
    }
}

/// When the line typed takes place, as isle-core reads it: "All day", "8:00 PM", "9:00 – 9:15 AM"; nothing without
/// a title yet (`_previewLine`).
pub fn preview(typed: &str, day: Day, twelve: bool) -> String {
    let Some(event) = parse(typed.trim()) else {
        return String::new();
    };
    let at = |m: u32| day.start() + i64::from(m) * MINUTE_MS;
    match (event.start, event.end) {
        (None, _) => "All day".into(),
        (Some(start), Some(end)) => range_text(at(start), at(end), twelve),
        (Some(start), None) => time_text(at(start), twelve),
    }
}

/// An event's occurrence as its alarms know it: Isle's own id ("isle:" and its id), Windows' id (or the title)
/// for a calendar event, and its start (`occurrenceKey`).
pub fn occurrence(event: &Listed) -> String {
    let id = match event.own {
        Some(id) => format!("isle:{id}"),
        None => event.id.unwrap_or(event.title).to_owned(),
    };
    format!("{id}@{}", event.start)
}

/// One of an occurrence's two alarms (`alarmKey`'s `phase`): `lead` before the event's start, or as it starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Advance,
    Start,
}

impl Phase {
    /// Its word in an alarm key.
    fn name(self) -> &'static str {
        match self {
            Phase::Advance => "advance",
            Phase::Start => "start",
        }
    }
}

/// The key `phase`'s alarm of `occurrence` (see `occurrence`) is remembered by (`alarmKey`).
pub fn alarm_key(occurrence: &str, phase: Phase) -> String {
    format!("{}:{occurrence}", phase.name())
}

/// Forgets the alarms of events long enough begun that a reminder of the desktop's own is no longer Isle's to
/// stand in for (`_scheduleAlarm`'s cleanup: each key until `REMINDER_LATE_MS` past the start).
pub fn forget(alarmed: &mut HashSet<String>, now: Wall) {
    alarmed.retain(|key| {
        key.rsplit_once('@')
            .and_then(|(_, start)| start.parse::<Wall>().ok())
            .is_some_and(|start| start + REMINDER_LATE_MS >= now)
    });
}

/// The next alarm due among `events` (`nextEventAlarm`); none when there is none.
pub struct Alarm<'a, 'b> {
    pub event: &'b Listed<'a>,
    /// 'advance' `lead` before an event with a time (never with a lead of 0, or once it has started), or 'start'
    /// at its start.
    pub phase: Phase,
    /// When it goes, on the wall clock.
    pub at: Wall,
    /// What it is remembered by once gone (`alarm_key`).
    pub key: String,
}

/// The next alarm due among `events`, or None: one already in `alarmed` is done, and nothing comes of an event
/// whose start is `START_GRACE_MS` past (a computer that slept).
pub fn next_alarm<'a, 'b>(
    events: &'b [Listed<'a>],
    lead: Wall,
    now: Wall,
    alarmed: &HashSet<String>,
) -> Option<Alarm<'a, 'b>> {
    let mut next: Option<Alarm<'a, 'b>> = None;
    for event in events {
        if event.all_day || event.pending || !event.alarm {
            continue;
        }
        let phases: &[Phase] = if lead > 0 && event.start > now {
            &[Phase::Advance, Phase::Start]
        } else {
            &[Phase::Start]
        };
        for &phase in phases {
            let at = match phase {
                Phase::Advance => event.start - lead,
                Phase::Start => event.start,
            };
            let key = alarm_key(&occurrence(event), phase);
            if event.start + START_GRACE_MS <= now || alarmed.contains(&key) {
                continue;
            }
            if next.as_ref().is_none_or(|next| at < next.at) {
                next = Some(Alarm {
                    event,
                    phase,
                    at,
                    key,
                });
            }
        }
    }
    next
}

/// The alarms done as `occurrence`'s `phase` alarm goes at `now` (see `alarm_key`, `alarmsDone`): that one, and
/// the one at its start too when the one before came within `START_ALERT_GAP_MS` of it.
pub fn alarms_done(occurrence: &str, phase: Phase, start: Wall, now: Wall) -> Vec<String> {
    let mut done = vec![alarm_key(occurrence, phase)];
    if phase == Phase::Advance && start - now < START_ALERT_GAP_MS {
        done.push(alarm_key(occurrence, Phase::Start));
    }
    done
}

/// An event's alert: "Standup in 5 min", or "Standup now" (alerts.js's `meeting`).
pub fn alert_title(title: &str, start: Wall, now: Wall) -> String {
    let minutes = ((start - now) as f64 / MINUTE_MS as f64).round().max(0.0) as i64;
    if minutes > 0 {
        format!("{title} in {minutes} min")
    } else {
        format!("{title} now")
    }
}

/// Under it: its times, and the meeting's service when it has a link ("9:00 AM – 9:30 AM · Zoom").
pub fn alert_subtitle(start: Wall, end: Option<Wall>, twelve: bool, link: Option<&str>) -> String {
    let span = match end {
        Some(end) => format!(
            "{} \u{2013} {}",
            time_text(start, twelve),
            time_text(end, twelve)
        ),
        None => time_text(start, twelve),
    };
    match link.and_then(meeting_service) {
        Some(service) => format!("{span} \u{00b7} {service}"),
        None => span,
    }
}

/// The meeting service a link goes to, by its host (alerts.js's `meetingService`).
pub fn meeting_service(link: &str) -> Option<&'static str> {
    let rest = link.strip_prefix("https://")?;
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if host == "meet.google.com" {
        Some("Google Meet")
    } else if host.ends_with("zoom.us") {
        Some("Zoom")
    } else if host.starts_with("teams.") {
        Some("Microsoft Teams")
    } else if host.ends_with("webex.com") {
        Some("Webex")
    } else {
        None
    }
}

/// The first meeting link in an event's texts, looked for text by text (isled's meeting.rs, `find_link`).
pub fn meeting_link<'a>(texts: impl IntoIterator<Item = &'a str>) -> Option<String> {
    texts
        .into_iter()
        .find_map(|text| links(text).find(|link| is_meeting(link)))
}

/// Each `https://` address in a text (plain, or in the HTML a calendar puts in its notes).
fn links(text: &str) -> impl Iterator<Item = String> + '_ {
    text.match_indices("https://").map(|(at, _)| {
        let rest = &text[at..];
        let end = rest
            .find(|c: char| c.is_whitespace() || c.is_control() || "<>\"'`|\\".contains(c))
            .unwrap_or(rest.len());
        rest[..end]
            .trim_end_matches(['.', ',', ';', ':', ')', ']', '}', '!', '?'])
            .replace("&amp;", "&")
    })
}

/// Whether a link joins a meeting on a service Isle knows (isled's `is_meeting`).
fn is_meeting(link: &str) -> bool {
    let Some(rest) = link.strip_prefix("https://") else {
        return false;
    };
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(host_end);
    // No `user@host`, which could pass one host off as another.
    if host.contains('@') {
        return false;
    }
    let host = host
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let on = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
    let has_path = |prefixes: &[&str]| prefixes.iter().any(|prefix| path.starts_with(prefix));
    match host.as_str() {
        "meet.google.com" => path.len() > 1,
        "teams.microsoft.com" => has_path(&["/l/meetup-join/", "/meet/"]),
        "teams.live.com" => path.len() > 1,
        _ if on("zoom.us") => has_path(&["/j/", "/my/", "/w/"]),
        _ if on("webex.com") => host != "webex.com" && path.len() > 1,
        _ => false,
    }
}

/// "+2h", "−6h", "+5:30h": how far a city is ahead of here, in minutes; "" when the same (worldClocks.js's
/// `offsetText`).
pub fn offset_text(minutes: i64) -> String {
    if minutes == 0 {
        return String::new();
    }
    let sign = if minutes > 0 { '+' } else { '\u{2212}' };
    let abs = minutes.abs();
    if abs % 60 != 0 {
        format!("{sign}{}:{:02}h", abs / 60, abs % 60)
    } else {
        format!("{sign}{}h", abs / 60)
    }
}

/// "Tomorrow" or "Yesterday" when a city's date is not the date here (`dayText`).
pub fn day_text(there: Day, here: Day) -> &'static str {
    match there.cmp(&here) {
        std::cmp::Ordering::Greater => "Tomorrow",
        std::cmp::Ordering::Less => "Yesterday",
        std::cmp::Ordering::Equal => "",
    }
}

/// A city's sky at `hour`, as its row shows it: day, evening (16:00 to 18:59) or night (19:00 to 5:59) (`skyIcon`).
pub fn sky(hour: u32) -> &'static str {
    if !(6..19).contains(&hour) {
        "isle-moon"
    } else if hour >= 16 {
        "isle-sunset-symbolic"
    } else {
        "isle-sun-symbolic"
    }
}

/// Isle's own events from `path`, and whether changes may be saved there: not when the file is there but could
/// not be read (saving would replace what was never seen). A file that isn't the events is moved aside to
/// `calendar.json.corrupt`, as isled's store does, and the events start afresh.
pub fn load(path: &Path) -> (Calendar, bool) {
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(calendar) => (calendar, true),
            Err(_) => {
                crate::report::unreadable(path);
                let aside = path.with_extension("json.corrupt");
                (Calendar::default(), std::fs::rename(path, aside).is_ok())
            }
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => (Calendar::default(), true),
        Err(_) => {
            crate::report::unreadable(path);
            (Calendar::default(), false)
        }
    }
}

/// Writes `bytes` to `path` whole or not at all: beside it first, then moved over it.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("json.new");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u32, day: u32) -> Day {
        Day::new(year, month, day).unwrap()
    }

    fn at(d: Day, hour: u32, minute: u32) -> Wall {
        wall(d, hour, minute, 0, 0)
    }

    fn appointment(title: &str, start: Wall, end: Wall) -> Appointment {
        Appointment {
            id: format!("cal\n{title}"),
            title: title.into(),
            start,
            end,
            color: SYSTEM_COLOR,
            link: None,
            cancelled: false,
        }
    }

    #[test]
    fn home_lists_the_next_two_events_not_yet_over() {
        let today = day(2026, 12, 12);
        assert_eq!(
            home_day(today),
            ("Saturday".to_owned(), "12 December".to_owned())
        );
        let system = vec![
            appointment("Stand-up", at(today, 9, 0), at(today, 9, 15)),
            appointment("Lunch", at(today, 12, 0), at(today, 13, 0)),
            appointment("Review", at(today, 15, 0), at(today, 16, 0)),
            appointment("Drinks", at(today, 18, 0), at(today, 19, 0)),
        ];
        let events = events_on(today, &system, &[]);
        let titles = |now| {
            upcoming(&events, now, 2)
                .iter()
                .map(|e| e.title)
                .collect::<Vec<_>>()
        };
        // Lunch under way still shows; the stand-up is over.
        assert_eq!(titles(at(today, 12, 30)), ["Lunch", "Review"]);
        assert_eq!(titles(at(today, 18, 30)), ["Drinks"]);
        assert!(titles(at(today, 20, 0)).is_empty());
    }

    fn own(calendar: &mut Calendar, date: &str, text: &str) -> u64 {
        calendar.add(date, text).unwrap()
    }

    #[test]
    fn days_count_as_the_calendar_does() {
        assert_eq!(day(1970, 1, 1).number(), 0);
        assert_eq!(day(2026, 10, 21).number(), 20_747);
        for n in [-800_000, -1, 0, 59, 60, 20_747, 2_000_000] {
            assert_eq!(Day::from_number(n).number(), n);
        }
        assert_eq!(day(2026, 11, 26).weekday(), 4);
        assert_eq!(day(2026, 11, 29).weekday(), 0);
        assert_eq!(day(2024, 2, 28).add(1), day(2024, 2, 29));
        assert_eq!(day(2026, 12, 31).add(1), day(2027, 1, 1));
        assert!(Day::new(2026, 2, 29).is_none());
        assert_eq!(Day::parse("2026-11-26"), Some(day(2026, 11, 26)));
        assert_eq!(Day::parse("2026-11-6"), None);
        assert_eq!(day(2026, 3, 9).key(), "2026-03-09");
        assert_eq!(add_months(2026, 12, 1), (2027, 1));
        assert_eq!(add_months(2026, 1, -1), (2025, 12));
        assert_eq!(add_months(2026, 5, -17), (2024, 12));
        let noon = at(day(2026, 11, 26), 12, 34);
        assert_eq!(civil(noon), (day(2026, 11, 26), 12, 34, 0, 0));
        assert_eq!(Day::of(day(1969, 12, 31).start() + 5), day(1969, 12, 31));
    }

    #[test]
    fn months_lay_out_from_the_week_s_first_day() {
        // November 2026 starts on a Sunday.
        assert_eq!(grid(2026, 11, 0), (0, 30, 5));
        assert_eq!(grid(2026, 11, 1), (6, 30, 6));
        // February 2026 starts on a Sunday: four whole weeks from Sunday.
        assert_eq!(grid(2026, 2, 0), (0, 28, 4));
        assert_eq!(row_height(105.0, 5), 21.0);
        assert_eq!(row_height(105.0, 6), 17.0);
        assert_eq!(row_height(105.0, 4), 21.0);
        assert_eq!(week_start("0"), 1);
        assert_eq!(week_start("6"), 0);
        assert_eq!(week_start("x"), 1);
        assert_eq!(weekday_letters(1).join(""), "MTWTFSS");
        assert_eq!(weekday_letters(0)[0], "S");
        assert_eq!(weekend("SA"), &[5, 6]);
        assert_eq!(weekend("US"), &[0, 6]);
        assert_eq!(month_title(11), "NOVEMBER");
    }

    #[test]
    fn the_view_follows_today_until_another_day_is_picked() {
        let today = day(2026, 11, 26);
        let mut view = View::default();
        assert_eq!(view.selected(today), today);
        assert!(!view.away(today));
        view.turn(1, today);
        assert_eq!(view.month(today), (2026, 12));
        assert_eq!(view.selected(today), today);
        assert!(view.away(today));
        view.select(day(2026, 12, 3), today);
        assert_eq!(view.month(today), (2026, 12));
        // A new day: another day picked stays picked.
        let tomorrow = today.add(1);
        view.follow_today();
        assert_eq!(view.selected(tomorrow), day(2026, 12, 3));
        view.go_to_today();
        view.turn(-1, today);
        // Today picked moves on with the day, its month with it.
        view.follow_today();
        assert_eq!(view.month(tomorrow), (2026, 11));
        assert_eq!(view.selected(tomorrow), tomorrow);
        // Picking today itself follows it too.
        view.select(today, today);
        assert_eq!(view.selected(tomorrow), tomorrow);
        let (begin, end) = View::default().span(day(2026, 11, 30));
        assert_eq!(Day::of(begin), day(2026, 11, 1));
        assert_eq!(Day::of(end), day(2026, 12, 2));
    }

    #[test]
    fn a_day_lists_all_day_events_first_then_by_time() {
        let d = day(2026, 11, 26);
        let mut calendar = Calendar::default();
        let lunch = own(&mut calendar, "2026-11-26", "Lunch 12:30-13:30");
        own(&mut calendar, "2026-11-26", "Holiday");
        own(&mut calendar, "2026-11-27", "Elsewhere 9:00");
        let system = vec![
            appointment("Standup", at(d, 9, 0), at(d, 9, 15)),
            appointment("Trip", d.add(-1).start(), d.add(2).start()),
            appointment("Late", at(d.add(-1), 22, 0), at(d, 1, 0)),
            appointment("", at(d, 18, 0), at(d.add(1), 1, 0)),
            appointment("Yesterday", at(d.add(-1), 9, 0), at(d.add(-1), 10, 0)),
        ];
        let events = events_on(d, &system, calendar.events());
        let titles: Vec<_> = events.iter().map(|e| e.title).collect();
        assert_eq!(
            titles,
            ["Trip", "Holiday", "Late", "Standup", "Lunch", "Untitled"]
        );
        let whens: Vec<_> = events.iter().map(|e| when(e, d, false)).collect();
        assert_eq!(
            whens,
            [
                "All day",
                "All day",
                "until 01:00",
                "09:00 \u{2013} 09:15",
                "12:30 \u{2013} 13:30",
                "18:00"
            ]
        );
        assert_eq!(events[4].own, Some(lunch));
        assert_eq!(events[4].color, OWN_COLOR);
        assert!(ended(&events[2], at(d, 2, 0)));
        assert!(!ended(&events[0], at(d, 23, 0)));
        let busy = busy_days(2026, 11, &system, calendar.events());
        let days: Vec<u32> = (1..=30).filter(|d| busy & (1 << d) != 0).collect();
        assert_eq!(days, [25, 26, 27]);
        // A trip from October into November marks November's days only from the 1st.
        let long = [appointment(
            "Long",
            day(2026, 10, 30).start(),
            day(2026, 11, 3).start(),
        )];
        let busy = busy_days(2026, 11, &long, &[]);
        assert_eq!((1..=30).filter(|d| busy & (1 << d) != 0).count(), 2);
        // One with no length at midnight is listed on its day, and its day has the dot.
        let due = [appointment("Due", d.start(), d.start())];
        assert_eq!(events_on(d, &due, &[]).len(), 1);
        assert_eq!(busy_days(2026, 11, &due, &[]), 1 << 26);
        // One of Isle's own with no words is "Untitled", as Windows' are.
        let blank: Calendar = serde_json::from_str(
            r#"{"events":[{"id":1,"title":" ","date":"2026-11-26","start":"09:00","end":null}],"next_id":1}"#,
        )
        .unwrap();
        assert_eq!(events_on(d, &[], blank.events())[0].title, "Untitled");
    }

    #[test]
    fn times_read_as_the_clock_is_set() {
        let d = day(2026, 11, 26);
        assert_eq!(time_text(at(d, 9, 5), false), "09:05");
        assert_eq!(time_text(at(d, 9, 5), true), "9:05 AM");
        assert_eq!(time_text(at(d, 0, 0), true), "12:00 AM");
        assert_eq!(time_text(at(d, 12, 0), true), "12:00 PM");
        assert_eq!(
            range_text(at(d, 9, 0), at(d, 10, 0), true),
            "9:00 \u{2013} 10:00 AM"
        );
        assert_eq!(
            range_text(at(d, 11, 0), at(d, 13, 0), true),
            "11:00 AM \u{2013} 1:00 PM"
        );
        assert_eq!(
            range_text(at(d, 9, 0), at(d, 10, 0), false),
            "09:00 \u{2013} 10:00"
        );
        assert_eq!(day_title(d, d), "Today, 26 November");
        assert_eq!(day_title(d.add(1), d), "Tomorrow, 27 November");
        assert_eq!(day_title(d.add(-1), d), "Yesterday, 25 November");
        assert_eq!(day_title(d.add(7), d), "Thursday, 3 December");
        assert_eq!(hint(true), "New event \u{00b7} \u{201c}Lunch 1 PM\u{201d}");
        assert_eq!(
            hint(false),
            "New event \u{00b7} \u{201c}Lunch 12:30\u{201d}"
        );
        // The hint's own example reads as it says.
        assert_eq!(preview("Lunch 1 PM", d, true), "1:00 PM");
        assert_eq!(preview("Lunch 12:30", d, false), "12:30");
        assert_eq!(preview("Dinner 8pm", d, true), "8:00 PM");
        assert_eq!(preview("Trip", d, false), "All day");
        assert_eq!(preview("9:00", d, false), "");
    }

    #[test]
    fn an_event_alerts_before_it_and_again_as_it_starts() {
        let d = day(2026, 11, 26);
        let lead = 5 * MINUTE_MS;
        let system = [
            appointment("Standup", at(d, 9, 0), at(d, 9, 15)),
            appointment("Review", at(d, 10, 0), at(d, 11, 0)),
        ];
        let events = events_on(d, &system, &[]);
        let first = next_alarm(&events, lead, at(d, 8, 0), &HashSet::new()).unwrap();
        assert_eq!(first.event.title, "Standup");
        assert_eq!(first.phase, Phase::Advance);
        assert_eq!(first.at, at(d, 8, 55));
        // Once alerted before: at its start, before the next event's.
        let mut alarmed = HashSet::from([first.key.clone()]);
        let second = next_alarm(&events, lead, at(d, 8, 55), &alarmed).unwrap();
        assert_eq!(second.event.title, "Standup");
        assert_eq!(second.phase, Phase::Start);
        assert_eq!(second.at, at(d, 9, 0));
        // Both done: nothing more; all-day events never alert.
        alarmed.insert(second.key.clone());
        let standup = &events[..1];
        assert!(next_alarm(standup, lead, at(d, 9, 0), &alarmed).is_none());
        let day_off = [appointment("Day off", at(d, 0, 0), at(d.add(1), 0, 0))];
        assert!(
            next_alarm(
                &events_on(d, &day_off, &[]),
                lead,
                at(d, 8, 0),
                &HashSet::new()
            )
            .is_none()
        );
        // Planned again a moment after the start (the events changed, the computer woke): the start's alert still
        // comes, a minute past it no more does.
        let before = HashSet::from([first.key.clone()]);
        assert_eq!(
            next_alarm(standup, lead, at(d, 9, 0) + 5_000, &before)
                .unwrap()
                .phase,
            Phase::Start
        );
        assert!(next_alarm(standup, lead, at(d, 9, 0) + MINUTE_MS, &before).is_none());
    }

    #[test]
    fn the_alert_at_the_start_is_left_out_when_the_one_before_came_as_it_started() {
        let d = day(2026, 11, 26);
        let system = [appointment("Standup", at(d, 9, 0), at(d, 9, 15))];
        let events = events_on(d, &system, &[]);
        let standup = occurrence(&events[0]);
        // A minute's lead: a minute apart, both come.
        assert_eq!(
            alarms_done(&standup, Phase::Advance, at(d, 9, 0), at(d, 8, 59)),
            [alarm_key(&standup, Phase::Advance)]
        );
        // Late (the computer slept, or Isle started then): it already said "now".
        assert_eq!(
            alarms_done(&standup, Phase::Advance, at(d, 9, 0), at(d, 9, 0) - 1_000),
            [
                alarm_key(&standup, Phase::Advance),
                alarm_key(&standup, Phase::Start)
            ]
        );
        assert_eq!(
            alarms_done(&standup, Phase::Start, at(d, 9, 0), at(d, 9, 0)),
            [alarm_key(&standup, Phase::Start)]
        );
    }

    #[test]
    fn a_lead_of_zero_alerts_only_as_an_event_starts() {
        let d = day(2026, 11, 26);
        let mut calendar = Calendar::default();
        // Two of Isle's own at the same start: each its own alarm key.
        let id = own(&mut calendar, "2026-11-26", "Standup 10:00-10:15");
        let id2 = own(&mut calendar, "2026-11-26", "Review 10:00-10:30");
        let events = events_on(d, &[], calendar.events());
        assert_eq!(events[0].own, Some(id));
        let first = next_alarm(&events, 0, at(d, 8, 0), &HashSet::new()).unwrap();
        assert_eq!(first.phase, Phase::Start);
        assert_eq!(first.at, at(d, 10, 0));
        assert_eq!(first.key, format!("start:isle:{id}@{}", at(d, 10, 0)));
        // A moment after the start the other still comes, a minute past it neither does.
        let alarmed = HashSet::from([first.key.clone()]);
        let second = next_alarm(&events, 30 * MINUTE_MS, at(d, 10, 0) + 100, &alarmed).unwrap();
        assert_eq!(second.event.own, Some(id2));
        assert_eq!(second.phase, Phase::Start);
        assert!(
            next_alarm(
                &events[1..],
                30 * MINUTE_MS,
                at(d, 10, 0) + MINUTE_MS,
                &HashSet::new()
            )
            .is_none()
        );
    }

    #[test]
    fn alarms_come_once_for_events_still_to_start() {
        let d = day(2026, 11, 26);
        let system = vec![
            appointment("Standup", at(d, 9, 0), at(d, 9, 15)),
            appointment("Review", at(d, 11, 0), at(d, 12, 0)),
            Appointment {
                cancelled: true,
                ..appointment("Off", at(d, 10, 0), at(d, 10, 30))
            },
        ];
        let events = events_on(d, &system, &[]);
        let mut alarmed = HashSet::new();
        // Isle started at 10:32: the standup and the cancelled one past, Review's advance next.
        let next = next_alarm(&events, 5 * MINUTE_MS, at(d, 10, 32), &alarmed).unwrap();
        assert_eq!(next.event.title, "Review");
        assert_eq!(next.phase, Phase::Advance);
        alarmed.extend(alarms_done(
            &occurrence(next.event),
            next.phase,
            next.event.start,
            at(d, 10, 55),
        ));
        // The advance done: its start's is next, then nothing.
        let second = next_alarm(&events, 5 * MINUTE_MS, at(d, 10, 55), &alarmed).unwrap();
        assert_eq!(second.phase, Phase::Start);
        alarmed.insert(second.key.clone());
        assert!(next_alarm(&events, 5 * MINUTE_MS, at(d, 10, 55), &alarmed).is_none());
        // Its keys outlive the start by a quarter of an hour, no more.
        forget(&mut alarmed, at(d, 11, 15));
        assert!(!alarmed.is_empty());
        forget(&mut alarmed, at(d, 11, 16));
        assert!(alarmed.is_empty());
        assert_eq!(
            alert_title("Review", at(d, 11, 0), at(d, 10, 55)),
            "Review in 5 min"
        );
        assert_eq!(
            alert_title("Review", at(d, 11, 0), at(d, 10, 59) + 50_000),
            "Review now"
        );
        assert_eq!(
            alert_subtitle(
                at(d, 9, 0),
                Some(at(d, 9, 30)),
                true,
                Some("https://zoom.us/j/1")
            ),
            "9:00 AM \u{2013} 9:30 AM \u{00b7} Zoom"
        );
        assert_eq!(alert_subtitle(at(d, 19, 0), None, false, None), "19:00");
    }

    #[test]
    fn meeting_links_as_isled_finds_them() {
        assert_eq!(
            meeting_link([
                "",
                "Room 4",
                "<a href=\"https://zoom.us/j/1?a=1&amp;b=2\">Join</a>."
            ]),
            Some("https://zoom.us/j/1?a=1&b=2".into())
        );
        assert_eq!(
            meeting_link([
                "https://meet.google.com/abc-defg-hij",
                "https://zoom.us/j/2"
            ]),
            Some("https://meet.google.com/abc-defg-hij".into())
        );
        assert_eq!(
            meeting_link([
                "https://meet.google.com@evil.example/abc https://notzoom.us/j/1",
                "http://meet.google.com/abc-defg-hij https://teams.microsoft.com/v2/"
            ]),
            None
        );
        assert_eq!(
            meeting_service("https://acme.webex.com/meet/jo"),
            Some("Webex")
        );
        assert_eq!(
            meeting_service("https://teams.microsoft.com/l/meetup-join/x"),
            Some("Microsoft Teams")
        );
        assert_eq!(meeting_service("https://example.com"), None);
    }

    #[test]
    fn world_clocks_say_how_far_ahead() {
        assert_eq!(offset_text(0), "");
        assert_eq!(offset_text(120), "+2h");
        assert_eq!(offset_text(-360), "\u{2212}6h");
        assert_eq!(offset_text(330), "+5:30h");
        let d = day(2026, 11, 26);
        assert_eq!(day_text(d.add(1), d), "Tomorrow");
        assert_eq!(day_text(d.add(-1), d), "Yesterday");
        assert_eq!(day_text(d, d), "");
        assert_eq!(sky(5), "isle-moon");
        assert_eq!(sky(6), "isle-sun-symbolic");
        assert_eq!(sky(16), "isle-sunset-symbolic");
        assert_eq!(sky(19), "isle-moon");
    }

    #[test]
    fn own_events_are_kept_whole_and_a_bad_file_is_set_aside() {
        let dir =
            std::env::temp_dir().join(format!("isle-windows-calendar-{}", std::process::id()));
        let path = dir.join("calendar.json");
        let (mut calendar, writable) = load(&path);
        assert!(writable && calendar.events().is_empty());
        own(&mut calendar, "2026-11-26", "Dinner 19:00");
        write(&path, &serde_json::to_vec(&calendar).unwrap()).unwrap();
        let (again, writable) = load(&path);
        assert!(writable);
        assert_eq!(again.events(), calendar.events());
        std::fs::write(&path, b"not json").unwrap();
        let (fresh, writable) = load(&path);
        assert!(writable && fresh.events().is_empty());
        assert!(dir.join("calendar.json.corrupt").exists());
        assert!(crate::report::troubles().iter().any(|line| {
            line.ends_with("calendar.json couldn\u{2019}t be read; Isle started without it")
        }));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_time_picked_is_used_until_cleared() {
        // Nothing picked: the typed line's own time is read.
        assert_eq!(picked_time(false, "", ""), None);
        // Picked, whether the row is still open or not.
        assert_eq!(
            picked_time(false, "09:00", "10:00"),
            Some(Ok(("09:00".to_owned(), "10:00".to_owned())))
        );
        assert_eq!(
            picked_time(false, " 9:05 ", ""),
            Some(Ok(("09:05".to_owned(), String::new())))
        );
        assert_eq!(
            picked_time(true, "09:00", "10:00"),
            Some(Ok((String::new(), String::new())))
        );
        assert_eq!(
            picked_time(false, "9", ""),
            Some(Err("Use HH:MM in 24-hour time"))
        );
        assert_eq!(
            picked_time(false, "10:00", "09:30"),
            Some(Err("End time must be after start time"))
        );
    }

    #[test]
    fn the_page_grows_so_no_event_is_cut_under_the_time_row_or_the_form() {
        // The time row open: as much taller as it takes, so the events keep their room.
        assert_eq!(page_growth(39.0, None, 0.0, 400.0), 39.0);
        // Closed: as it is.
        assert_eq!(page_growth(0.0, None, 0.0, 400.0), 0.0);
        // The edit form fits the list's room: as it is; taller: by the difference, in whole pixels.
        assert_eq!(page_growth(0.0, Some(98.0), 106.0, 400.0), 0.0);
        assert_eq!(page_growth(0.0, Some(118.5), 106.0, 400.0), 13.0);
        // Never past the display's top half, and never shorter.
        assert_eq!(page_growth(39.0, None, 0.0, 20.0), 20.0);
        assert_eq!(page_growth(39.0, None, 0.0, -5.0), 0.0);
    }

    /// Spans that sit apart: each one's right edge `gap` or more before the next's left.
    fn apart(spans: &[(f64, f64)], gap: f64) -> bool {
        spans
            .windows(2)
            .all(|pair| pair[0].0 + pair[0].1 + gap <= pair[1].0 + 1e-9)
    }

    #[test]
    fn the_time_row_and_the_form_keep_their_parts_apart_and_in_line() {
        // The narrowest the day's column gets (600 px island: 560 less the month and its gap), and the words as
        // Segoe draws them at 12 px, with a button's 8 px each side.
        let width = 560.0 - 196.0 - 24.0;
        let row = time_row(width, 27.0, 21.0, 58.0);
        // Every part CONTROL_GAP or more from the next, PANEL_PADDING or more in from the row's sides.
        assert!(apart(&row.fields, CONTROL_GAP));
        let last = *row.fields.last().unwrap();
        assert!(row.fields[0].0 >= PANEL_PADDING);
        // One line at the narrowest day's column: All day at the right, clear of the fields, on their centre line.
        assert_eq!(row.all_day_line, 0);
        assert!(
            last.0 + last.1 + CONTROL_GAP <= row.all_day.0,
            "the fields clear of All day"
        );
        assert!(row.all_day.0 + row.all_day.1 <= width - PANEL_PADDING + 1e-9);
        assert_eq!(row.height, TimeRow::height_of(1));
        // Too narrow for that (larger type): All day on a second line under the fields.
        let narrow = time_row(260.0, 27.0, 21.0, 58.0);
        assert_eq!(narrow.all_day_line, 1);
        assert_eq!(narrow.all_day.0, PANEL_PADDING);
        assert_eq!(narrow.height, TimeRow::height_of(2));
        assert_eq!(
            TimeRow::line_middle(1) - TimeRow::line_middle(0),
            CONTROL_H + CONTROL_GAP
        );
        // A time field holds "09:00" (about 32 px) with its words FIELD_INSET from both sides.
        const { assert!(TIME_FIELD_W - 2.0 * FIELD_INSET >= 34.0) };

        let form = form(width, 15.0);
        assert!(apart(&form.fields, CONTROL_GAP));
        let (x, w) = form.fields[2];
        assert_eq!(x + w, width, "Ends ends at the column's edge");
        // Labels 4 px over their fields, rows CONTROL_GAP apart, nothing overlapping.
        assert_eq!(form.fields_top - form.labels_top - 15.0, LABEL_GAP);
        assert_eq!(form.labels_top, CONTROL_H + CONTROL_GAP);
        assert_eq!(form.buttons_top, form.fields_top + CONTROL_H + CONTROL_GAP);
        assert_eq!(form.height, form.buttons_top + CONTROL_H);
        // The Date field holds "2026-12-13" (about 64 px) and its insets.
        assert!(form.fields[0].1 - 2.0 * FIELD_INSET >= 64.0);
    }

    #[test]
    fn the_calendar_is_as_wide_as_the_other_pages_until_its_row_needs_more() {
        use crate::layout::{LYRICS_WIDTH, OPEN_WIDTH};
        // As Segoe UI Variable draws them (CSS px, measured in the VM at 128%; a larger scale picks a tighter
        // optical size, so no wider there): either hint at 13 px about 146, the Time button's words at 11 px with
        // its 8 px sides, the clock's 13 and 5 px gap, and Add.
        let button = |words: f64, icon: bool| 16.0 + if icon { 18.0 } else { 0.0 } + words;
        let (hint, add) = (146.0, button(20.0, false));
        // What the island asks of it (island.rs's `header_fit`), on whole pixels at each scale.
        let island = |wanted: f64, scale: f64| {
            ((wanted * scale).ceil() / scale)
                .ceil()
                .clamp(OPEN_WIDTH, LYRICS_WIDTH)
        };
        for scale in [1.0, 1.25, 1.5] {
            // "Time": no wider than the other pages, with room to spare.
            let wanted = page_width(hint, button(24.0, true), add);
            assert!(wanted <= OPEN_WIDTH - 30.0, "{wanted}");
            assert_eq!(island(wanted, scale), OPEN_WIDTH);
            // A range picked ("9:00 AM – 10:00 AM", about 95): wider for it, within the widest.
            let picked = island(page_width(hint, button(95.0, true), add), scale);
            assert!(picked > OPEN_WIDTH && picked <= LYRICS_WIDTH, "{picked}");
        }
        // The hint the old page asked for (205 px, with the range's room) made it wider than the rest.
        assert!(page_width(205.0, button(104.0, true), add) > OPEN_WIDTH);
        // A hint too long for the widest: the short one fits at 600.
        assert!(page_width(80.0, button(104.0, true), add) <= OPEN_WIDTH);
    }

    #[test]
    fn a_title_with_a_time_picked_is_saved_at_that_time_never_all_day() {
        // Typed "Lunch", Time 12:00–13:00, Add: what `calendar_add` hands isle-core.
        let (start, end) = picked_time(false, "12:00", "13:00").unwrap().unwrap();
        let parsed = isle_core::calendar::Parsed::from_fields("Lunch", &start, &end).unwrap();
        let mut calendar = Calendar::default();
        let id = calendar.add_parsed("2026-12-13", parsed).unwrap();
        let event = calendar.events().iter().find(|e| e.id == id).unwrap();
        assert_eq!(event.title, "Lunch");
        assert_eq!(event.start.as_deref(), Some("12:00"));
        assert_eq!(event.end.as_deref(), Some("13:00"));
    }

    #[test]
    fn the_home_month_keeps_its_columns_narrow_and_centred() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            // A card of a 3 + 2 row's second row, about 420 px inside: the grid 7 × 36, in its middle.
            let (x, w) = home_grid(100.0, 420.0 * scale, scale);
            assert_eq!(w, 7.0 * HOME_COLUMN_MOST * scale);
            assert!(((x - 100.0) - (100.0 + 420.0 * scale - (x + w))).abs() <= 1.0);
            // A card no wider than that: as before.
            assert_eq!(
                home_grid(100.0, 200.0 * scale, scale),
                (100.0, 200.0 * scale)
            );
        }
    }

    #[test]
    fn the_time_row_grows_the_island_only_by_what_the_events_lose() {
        // 84 px for the events without the row, the row 49 tall.
        // Two events (55 px) in the 35 px the row leaves: 20 px more.
        assert_eq!(time_row_growth(49.0, 84.0, 55.0), 20.0);
        // One (26 px): room enough, nothing more.
        assert_eq!(time_row_growth(49.0, 84.0, 26.0), 0.0);
        // None: nothing more.
        assert_eq!(time_row_growth(49.0, 84.0, 0.0), 0.0);
        // Many: the row's height at most (the list scrolls as without it).
        assert_eq!(time_row_growth(49.0, 84.0, 300.0), 49.0);
    }

    #[test]
    fn the_edit_form_lines_up_to_the_pixel() {
        // At every scale, from a page whose edges fall between pixels, the form's controls are as tall as each
        // other (and as the time row's and the buttons'), and its edges line up.
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for (x, y, w) in [
                (343.0, 84.0, 562.0),
                (343.4, 84.6, 561.3),
                (520.75, 101.5, 700.2),
            ] {
                let label = (14.0 * scale + 0.3_f64).round();
                let f = form_rects(x, y, w, label, scale);
                let h = (CONTROL_H * scale).round();
                let at = format!("{scale} {x} {y} {w}");
                assert!(
                    f.fields.iter().all(|r| r[3] == h) && f.title[3] == h,
                    "{at}"
                );
                assert_eq!(f.control_h, h, "{at}");
                assert_eq!(control_rect(x + 7.3, y + 0.5, 60.0, scale)[3], h, "{at}");
                // Whole pixels everywhere.
                assert!(
                    f.fields
                        .iter()
                        .chain([&f.title])
                        .flatten()
                        .all(|v| v.fract() == 0.0),
                    "{at}"
                );
                let [date, starts, ends] = f.fields;
                // Title, Date on one left edge; Ends and the title on one right edge (the page's inset).
                assert_eq!(date[0], f.title[0], "{at}");
                assert_eq!(ends[0] + ends[2], f.title[0] + f.title[2], "{at}");
                assert_eq!((x + w).round(), f.title[0] + f.title[2], "{at}");
                // Starts and Ends as wide, CONTROL_GAP apart and after Date.
                assert_eq!(starts[2], ends[2], "{at}");
                let gap = (CONTROL_GAP * scale).round();
                assert_eq!(starts[0] + starts[2] + gap, ends[0], "{at}");
                assert_eq!(date[0] + date[2] + gap, starts[0], "{at}");
                // Each label at its field's text inset, LABEL_GAP over it.
                for (field, (lx, ly)) in f.fields.iter().zip(f.labels) {
                    assert_eq!(lx, field[0] + (FIELD_INSET * scale).round(), "{at}");
                    assert_eq!(ly + label + (LABEL_GAP * scale).round(), field[1], "{at}");
                }
                // The buttons' row CONTROL_GAP under the fields.
                assert_eq!(f.buttons_top, date[1] + h + gap, "{at}");
            }
        }
    }
}
