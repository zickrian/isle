// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, ZonedDateTime};

use tokio::sync::Notify;

/// Longest single sleep. Tokio sleeps on the monotonic clock, which stops during suspend: waits are
/// re-checked on waking from it (`resumed`), and at least this often in case that was missed.
const MAX_NAP: Duration = Duration::from_secs(60 * 60);

/// Wakes every wait to re-check the wall clock.
static RESUMED: Notify = Notify::const_new();

/// The computer woke from suspend: deadlines passed meanwhile are due now.
pub fn resumed() {
    RESUMED.notify_waiters();
}

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// Waits until the wall-clock `deadline` passes or `wake` is notified.
/// Returns whether it passed; on `false`, re-read the state and call again.
pub async fn wait_until(deadline: Option<i64>, wake: &Notify) -> bool {
    let notified = wake.notified();
    let Some(deadline) = deadline else {
        notified.await;
        return false;
    };
    let remaining = deadline - now_ms();
    if remaining <= 0 {
        return true;
    }
    let nap = Duration::from_millis(remaining as u64).min(MAX_NAP);
    tokio::select! {
        () = tokio::time::sleep(nap) => now_ms() >= deadline,
        () = RESUMED.notified() => now_ms() >= deadline,
        () = notified => false,
    }
}

/// The computer's own time zone, as the system has it set.
pub(crate) fn zone() -> TimeZone {
    TimeZone::system()
}

/// The time now in the local time zone.
pub(crate) fn local_now() -> ZonedDateTime {
    ZonedDateTime::now()
}

/// Today's date in local time.
pub(crate) fn local_today() -> Date {
    local_now().date()
}

/// The local date a file time (or any `SystemTime`) falls on.
pub(crate) fn local_date(time: SystemTime) -> Option<Date> {
    Some(
        Timestamp::try_from(time)
            .ok()?
            .to_zoned_datetime(zone())
            .date(),
    )
}

/// Today's date in local time, e.g. "2026-10-20".
pub fn today() -> String {
    local_today().to_string()
}

/// The last `count` days in local time, oldest first and today last.
pub fn days_back(count: u32) -> Vec<String> {
    let today = local_today();
    (0..count)
        .rev()
        .map(|back| today.saturating_sub(i64::from(back).days()).to_string())
        .collect()
}

/// Start of today in local time, in milliseconds since the Unix epoch.
pub fn start_of_today() -> i64 {
    local_midnight(local_today()).unwrap_or(0)
}

/// The coming midnight in local time, for refreshing "today" figures.
pub fn next_midnight() -> Option<i64> {
    local_midnight(local_today().tomorrow().ok()?)
}

/// Local midnight starting `date`, in milliseconds since the Unix epoch.
pub(crate) fn local_midnight(date: Date) -> Option<i64> {
    // Times made ambiguous by daylight saving changes take the earlier; where the clock skips midnight
    // (Chile, Cuba, Lebanon), the day starts at its first time that exists.
    Some(
        date.to_zoned_datetime(zone())
            .ok()?
            .start_of_day()
            .ok()?
            .timestamp()
            .as_millisecond(),
    )
}

/// A stretch of time, in milliseconds since the Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub start: i64,
    pub end: i64,
}

/// The hours from `from` to `to` (minutes past local midnight, over it when `to` comes first) under way at `now`, or
/// the next ones; none when both are the same.
pub fn daily_window(from: u16, to: u16, now: i64) -> Option<Window> {
    if from == to {
        return None;
    }
    let day = Timestamp::from_millisecond(now)
        .ok()?
        .to_zoned_datetime(zone())
        .date();
    (-1..=1)
        .filter_map(|ahead| {
            let start = day.saturating_add(ahead.days());
            let end = if to < from {
                start.tomorrow().ok()?
            } else {
                start
            };
            Some(Window {
                start: local_minute(start, from)?,
                end: local_minute(end, to)?,
            })
        })
        .find(|window| window.end > now)
}

/// `minute` past midnight on `date` in local time, as clocks show it.
fn local_minute(date: Date, minute: u16) -> Option<i64> {
    let (hour, minute) = (
        i8::try_from(minute / 60).ok()?,
        i8::try_from(minute % 60).ok()?,
    );
    let time = jiff::civil::Time::new(hour, minute, 0, 0).ok()?;
    let zoned = date.to_datetime(time).to_zoned_datetime(zone()).ok()?;
    Some(zoned.timestamp().as_millisecond())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_hours_run_over_midnight() {
        let day: Date = "2026-12-25".parse().unwrap();
        let at = |date: Date, hour: u16| local_minute(date, hour * 60).unwrap();
        let night = Window {
            start: at(day, 22),
            end: at(day.tomorrow().unwrap(), 7),
        };
        // Before they begin, during, and after midnight.
        for now in [at(day, 12), at(day, 23), at(day.tomorrow().unwrap(), 6)] {
            assert_eq!(daily_window(22 * 60, 7 * 60, now), Some(night));
        }
        let noon = daily_window(12 * 60, 13 * 60, at(day, 14)).unwrap();
        assert_eq!(noon.start, at(day.tomorrow().unwrap(), 12));
        assert_eq!(daily_window(60, 60, at(day, 0)), None);
        assert_eq!(daily_window(60, 9_999, at(day, 0)), None);
    }

    #[test]
    fn a_day_whose_midnight_is_skipped_still_starts() {
        // Chile skips 00:00-01:00 on 6 September 2026; run with TZ=America/Santiago to see the gap.
        let day = jiff::civil::date(2026, 9, 6);
        let start = local_midnight(day).unwrap();
        let before = local_midnight(day.yesterday().unwrap()).unwrap();
        assert!(start > before);
    }

    #[test]
    fn midnight_where_the_clock_skips_it_is_the_first_time_that_exists() {
        let santiago = TimeZone::get("America/Santiago").unwrap();
        let start = jiff::civil::date(2026, 9, 6)
            .to_zoned_datetime(santiago.clone())
            .unwrap()
            .start_of_day()
            .unwrap();
        assert_eq!((start.hour(), start.minute()), (1, 0));
        let before = jiff::civil::date(2026, 9, 5)
            .to_zoned_datetime(santiago)
            .unwrap()
            .start_of_day()
            .unwrap();
        assert_eq!((before.hour(), before.minute()), (0, 0));
    }
}
