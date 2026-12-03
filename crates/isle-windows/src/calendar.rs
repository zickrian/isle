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
    /// Windows' id of it, for its alarm; none for Isle's own.
    pub id: Option<&'a str>,
    pub link: Option<&'a str>,
    /// Whether an alert may come before it.
    pub alarm: bool,
}

/// "HH:MM" in minutes after midnight.
fn hhmm(text: &str) -> Option<i64> {
    let (hours, minutes) = text.split_once(':')?;
    let (hours, minutes): (i64, i64) = (hours.parse().ok()?, minutes.parse().ok()?);
    ((0..24).contains(&hours) && (0..60).contains(&minutes)).then_some(hours * 60 + minutes)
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

/// The add field's hint, with no other calendar to add to than Isle's own: an evening written as the clock is set.
pub fn hint(twelve: bool) -> &'static str {
    if twelve {
        "Add event \u{00b7} e.g. Dinner 8:00 PM"
    } else {
        "Add event \u{00b7} e.g. Dinner 20:00"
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

/// An event's time as its alarm knows it: Windows' id (or the title) and its start (`occurrenceKey`).
pub fn occurrence(event: &Listed) -> String {
    format!("{}@{}", event.id.unwrap_or(event.title), event.start)
}

/// Forgets the alarms of events begun by `now`.
pub fn forget(alarmed: &mut HashSet<String>, now: Wall) {
    alarmed.retain(|key| {
        key.rsplit_once('@')
            .and_then(|(_, start)| start.parse::<Wall>().ok())
            .is_some_and(|start| start >= now)
    });
}

/// The next event with a time to alert of, `lead` before it: still to start, not yet alerted (`_scheduleAlarm`).
pub fn next_alarm<'a, 'b>(
    events: &'b [Listed<'a>],
    now: Wall,
    alarmed: &HashSet<String>,
) -> Option<&'b Listed<'a>> {
    events
        .iter()
        .filter(|event| {
            !event.all_day
                && event.alarm
                && event.start > now
                && !alarmed.contains(&occurrence(event))
        })
        .min_by_key(|event| event.start)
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
        assert_eq!(hint(true), "Add event \u{00b7} e.g. Dinner 8:00 PM");
        assert_eq!(hint(false), "Add event \u{00b7} e.g. Dinner 20:00");
        assert_eq!(preview("Dinner 8pm", d, true), "8:00 PM");
        assert_eq!(preview("Trip", d, false), "All day");
        assert_eq!(preview("9:00", d, false), "");
    }

    #[test]
    fn alarms_come_once_before_events_still_to_start() {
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
        // Isle started at 9:02: the standup has begun, too late to remind of it.
        let next = next_alarm(&events, at(d, 9, 2), &alarmed).unwrap();
        assert_eq!(next.title, "Review");
        alarmed.insert(occurrence(next));
        assert!(next_alarm(&events, at(d, 9, 2), &alarmed).is_none());
        forget(&mut alarmed, at(d, 11, 1));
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
}
