// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The user's own to-dos, events and reminders, summed up for the AI so it can answer
//! "what do I have today?".

use std::fmt::Write;

use isle_core::calendar::Event;
use isle_core::reminders::Reminder;
use isle_core::todo::TodoItem;
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan, ZonedDateTime};
use zbus::object_server::InterfaceRef;

use crate::calendar::CalendarService;
use crate::reminders::RemindersService;
use crate::todo::TodoService;

/// Each list shows at most this many items.
const MAX_ITEMS: usize = 15;
/// A longer title is cut to this many characters.
const MAX_TITLE_CHARS: usize = 100;
/// Events are listed for today and this many days after.
const DAYS_AHEAD: i64 = 6;

/// The services that keep the user's data.
pub struct Sources {
    pub todo: InterfaceRef<TodoService>,
    pub calendar: InterfaceRef<CalendarService>,
    pub reminders: InterfaceRef<RemindersService>,
}

impl Sources {
    /// The summary as of now.
    pub async fn summary(&self) -> String {
        let todo = self.todo.get().await;
        let calendar = self.calendar.get().await;
        let reminders = self.reminders.get().await;
        summary(
            todo.list().items(),
            calendar.calendar().events(),
            reminders.reminders().items(),
            &crate::clock::local_now(),
        )
    }
}

/// Open to-dos, events from today to six days on, and pending reminders, in plain text.
pub fn summary(
    todos: &[TodoItem],
    events: &[Event],
    reminders: &[Reminder],
    now: &ZonedDateTime,
) -> String {
    let mut text = String::new();

    let open = todos.iter().filter(|todo| !todo.done);
    list(
        &mut text,
        "Open to-dos",
        open.map(|todo| format!("[#{}] {}", todo.id, title(&todo.title))),
    );

    let today = now.date();
    let last = today.checked_add(DAYS_AHEAD.days()).unwrap_or(today);
    let mut coming: Vec<(Date, &Event)> = events
        .iter()
        .filter_map(|event| {
            let day = Date::strptime("%Y-%m-%d", &event.date).ok()?;
            (today..=last).contains(&day).then_some((day, event))
        })
        .collect();
    // All-day events (no start) come first in their day.
    coming.sort_by(|(a_day, a), (b_day, b)| (a_day, &a.start).cmp(&(b_day, &b.start)));
    let heading = format!("Calendar, {today} to {last}");
    list(
        &mut text,
        &heading,
        coming.into_iter().map(|(day, event)| {
            let time = match (&event.start, &event.end) {
                (Some(start), Some(end)) => format!("{start}-{end}"),
                (Some(start), None) => start.clone(),
                (None, _) => "all day".into(),
            };
            format!(
                "[#{}] {}, {time}: {}",
                event.id,
                day.strftime("%a %Y-%m-%d"),
                title(&event.title)
            )
        }),
    );

    let timezone = now.time_zone();
    list(
        &mut text,
        "Reminders",
        reminders.iter().filter_map(|reminder| {
            let due = Timestamp::from_millisecond(reminder.due_ms)
                .ok()?
                .to_zoned_datetime(timezone.clone());
            let due = due.strftime("%a %Y-%m-%d %H:%M");
            Some(format!(
                "[#{}] {due}: {}",
                reminder.id,
                title(&reminder.text)
            ))
        }),
    );
    text.truncate(text.trim_end().len());
    text
}

/// Writes a heading and up to [`MAX_ITEMS`] items, or "none".
fn list(text: &mut String, heading: &str, items: impl Iterator<Item = String>) {
    let items: Vec<String> = items.collect();
    if items.is_empty() {
        let _ = writeln!(text, "{heading}: none");
        return;
    }
    let _ = writeln!(text, "{heading}:");
    for item in items.iter().take(MAX_ITEMS) {
        let _ = writeln!(text, "- {item}");
    }
    if items.len() > MAX_ITEMS {
        let _ = writeln!(text, "- and {} more", items.len() - MAX_ITEMS);
    }
}

/// One line, cut to [`MAX_TITLE_CHARS`].
fn title(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(MAX_TITLE_CHARS) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use jiff::tz::{Offset, TimeZone};

    use super::*;

    fn todo(id: u64, title: &str, done: bool) -> TodoItem {
        TodoItem {
            id,
            title: title.into(),
            done,
            done_at_ms: None,
        }
    }

    fn event(id: u64, date: &str, start: Option<&str>, end: Option<&str>, title: &str) -> Event {
        Event {
            id,
            title: title.into(),
            date: date.into(),
            start: start.map(Into::into),
            end: end.map(Into::into),
            send: None,
        }
    }

    /// Wednesday 2026-10-21 10:00 in UTC+7.
    fn now() -> ZonedDateTime {
        let zone = TimeZone::fixed(Offset::constant(7));
        jiff::civil::date(2026, 10, 21)
            .at(10, 0, 0, 0)
            .to_zoned_datetime(zone)
            .unwrap()
    }

    #[test]
    fn says_none_for_empty_lists() {
        assert_eq!(
            summary(&[], &[], &[], &now()),
            "Open to-dos: none\nCalendar, 2026-10-21 to 2026-10-27: none\nReminders: none"
        );
    }

    #[test]
    fn lists_open_todos_the_coming_week_and_reminders_in_local_time() {
        let todos = [todo(1, "Buy milk", false), todo(2, "Done already", true)];
        let events = [
            event(1, "2026-10-20", None, None, "Yesterday"),
            event(2, "2026-10-21", Some("09:00"), Some("09:15"), "Standup"),
            event(3, "2026-10-21", None, None, "Holiday"),
            event(4, "2026-10-27", Some("20:00"), None, "Dinner"),
            event(5, "2026-10-28", None, None, "Too far"),
        ];
        // 2026-10-21 07:30 UTC is 14:30 in UTC+7.
        let due = now().timestamp().as_millisecond() + 4 * 3600 * 1000 + 30 * 60 * 1000;
        let reminders = [Reminder {
            id: 1,
            text: "Tea\nnow".into(),
            due_ms: due,
        }];
        assert_eq!(
            summary(&todos, &events, &reminders, &now()),
            "Open to-dos:\n\
             - [#1] Buy milk\n\
             Calendar, 2026-10-21 to 2026-10-27:\n\
             - [#3] Wed 2026-10-21, all day: Holiday\n\
             - [#2] Wed 2026-10-21, 09:00-09:15: Standup\n\
             - [#4] Tue 2026-10-27, 20:00: Dinner\n\
             Reminders:\n\
             - [#1] Wed 2026-10-21 14:30: Tea now"
        );
    }

    #[test]
    fn caps_long_lists_and_titles() {
        let todos: Vec<TodoItem> = (0..20).map(|id| todo(id, "x", false)).collect();
        let text = summary(&todos, &[], &[], &now());
        assert_eq!(text.matches("] x\n").count(), MAX_ITEMS);
        assert!(text.contains("- and 5 more\n"));
        assert_eq!(title(&"a".repeat(150)), format!("{}…", "a".repeat(100)));
    }
}
