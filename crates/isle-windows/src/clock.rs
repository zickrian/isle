// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The island's clock as words, as the GNOME island writes it (gnome-extension/src/format.js): "18:06", or "6:06"
//! and "PM" beside it with a 12-hour clock; the day as "Thu 26", and in the open island's header "Thu 26 Nov".

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A moment as the clock needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub hour: u32,
    pub minute: u32,
    /// 0 unless the clock shows seconds (so a minute's moments are one).
    pub second: u32,
    /// 0 for Sunday.
    pub weekday: u32,
    pub day: u32,
    /// 1 to 12.
    pub month: u32,
}

/// The time, and "AM" or "PM" with a 12-hour clock (empty with a 24-hour one).
pub fn time(at: Moment, twelve: bool) -> (String, &'static str) {
    if twelve {
        let hour = match at.hour % 12 {
            0 => 12,
            hour => hour,
        };
        (
            format!("{hour}:{:02}", at.minute),
            if at.hour < 12 { "AM" } else { "PM" },
        )
    } else {
        (format!("{:02}:{:02}", at.hour, at.minute), "")
    }
}

/// How the island's clocks are written: 12- or 24-hour, and with a 12-hour clock whether AM or PM shows beside them
/// (a time in a list keeps it always: "8:00" alone could be morning or evening).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hours {
    pub twelve: bool,
    pub meridiem: bool,
    /// Its seconds too ("6:06:07"; Settings → Seconds).
    pub seconds: bool,
}

impl Hours {
    /// As a Windows time format has it ("h:mm tt", "HH:mm"): 12-hour without an "H", its AM or PM where it has a
    /// "t"; words in quotes ("HH:mm 'Uhr'") are not the format's.
    pub fn of_format(format: &str) -> Self {
        let mut quoted = false;
        let mut hours = Self {
            twelve: true,
            meridiem: false,
            seconds: false,
        };
        for c in format.chars() {
            match c {
                '\'' => quoted = !quoted,
                'H' if !quoted => hours.twelve = false,
                't' if !quoted => hours.meridiem = true,
                _ => {}
            }
        }
        hours.meridiem &= hours.twelve;
        hours
    }

    /// The time, and its AM or PM where it shows.
    pub fn time(self, at: Moment) -> (String, &'static str) {
        let (mut time, meridiem) = time(at, self.twelve);
        if self.seconds {
            time.push_str(&format!(":{:02}", at.second));
        }
        (time, if self.meridiem { meridiem } else { "" })
    }
}

/// Whether the clock shows seconds (Settings → Seconds, GNOME's `clock-seconds`): as the taskbar's own clock,
/// always, or never.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Seconds {
    #[default]
    System,
    Show,
    Hide,
}

impl Seconds {
    /// With the taskbar's clock showing seconds or not (`system`).
    pub fn shown(self, system: bool) -> bool {
        match self {
            Seconds::System => system,
            Seconds::Show => true,
            Seconds::Hide => false,
        }
    }
}

/// Milliseconds from `second` and `ms` past the minute to the clock's next tick: the next second while it shows
/// seconds, else the next minute; 50 ms past it, so the tick never comes a moment early.
pub fn next_tick_ms(seconds: bool, second: u32, ms: u32) -> u32 {
    let at = second * 1000 + ms;
    let period = if seconds { 1000 } else { 60_000 };
    period - at % period + 50
}

/// `time` with every digit a 0: what the clock is measured as, so its width holds while its digits change.
pub fn steady(time: &str) -> String {
    time.chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

/// "Thu 26", before the time on the closed island, and in the open island's header where "Thu 26 Nov" has no room.
pub fn short_day(at: Moment) -> String {
    format!("{} {}", DAYS[at.weekday as usize % 7], at.day)
}

/// "Thu 26 Nov", in the open island's header.
pub fn long_day(at: Moment) -> String {
    format!(
        "{} {} {}",
        DAYS[at.weekday as usize % 7],
        at.day,
        MONTHS[(at.month as usize + 11) % 12]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVENING: Moment = Moment {
        hour: 18,
        minute: 6,
        second: 0,
        weekday: 4,
        day: 26,
        month: 11,
    };

    #[test]
    fn as_gnome_writes_it() {
        assert_eq!(time(EVENING, false), ("18:06".to_owned(), ""));
        assert_eq!(time(EVENING, true), ("6:06".to_owned(), "PM"));
        assert_eq!(
            time(
                Moment {
                    hour: 0,
                    minute: 5,
                    ..EVENING
                },
                true
            ),
            ("12:05".to_owned(), "AM")
        );
        assert_eq!(
            time(
                Moment {
                    hour: 7,
                    minute: 5,
                    ..EVENING
                },
                false
            ),
            ("07:05".to_owned(), "")
        );
        assert_eq!(short_day(EVENING), "Thu 26");
        assert_eq!(long_day(EVENING), "Thu 26 Nov");
    }

    #[test]
    fn windows_formats_say_the_hours_and_whether_am_or_pm_shows() {
        let hours = |format| {
            let hours = Hours::of_format(format);
            (hours.twelve, hours.meridiem)
        };
        assert_eq!(hours("h:mm tt"), (true, true));
        assert_eq!(hours("hh:mm:ss tt"), (true, true));
        assert_eq!(hours("tt h:mm"), (true, true));
        assert_eq!(hours("h:mm"), (true, false));
        assert_eq!(hours("HH:mm"), (false, false));
        assert_eq!(hours("H:mm:ss"), (false, false));
        assert_eq!(hours("HH:mm 'Uhr'"), (false, false));
        assert_eq!(hours("h:mm 'heute'"), (true, false));
        assert_eq!(
            Hours::of_format("h:mm").time(EVENING),
            ("6:06".to_owned(), "")
        );
        assert_eq!(
            Hours::of_format("h:mm tt").time(EVENING),
            ("6:06".to_owned(), "PM")
        );
        assert_eq!(
            Hours::of_format("HH:mm").time(EVENING),
            ("18:06".to_owned(), "")
        );
    }

    #[test]
    fn seconds_show_only_when_said_and_the_clock_ticks_each_second_then() {
        let at = Moment {
            second: 7,
            ..EVENING
        };
        let mut hours = Hours::of_format("h:mm tt");
        assert!(!hours.seconds);
        assert_eq!(hours.time(at), ("6:06".to_owned(), "PM"));
        hours.seconds = true;
        assert_eq!(hours.time(at), ("6:06:07".to_owned(), "PM"));
        let day = Hours {
            twelve: false,
            meridiem: false,
            seconds: true,
        };
        assert_eq!(day.time(at), ("18:06:07".to_owned(), ""));
        // As system: as the taskbar's own clock has it; else as said.
        assert!(Seconds::System.shown(true) && !Seconds::System.shown(false));
        assert!(Seconds::Show.shown(false) && !Seconds::Hide.shown(true));
        // The next tick: at the next second while they show, else at the next minute (50 ms past it).
        assert_eq!(next_tick_ms(true, 41, 300), 750);
        assert_eq!(next_tick_ms(false, 41, 300), 18_750);
        assert_eq!(next_tick_ms(false, 0, 0), 60_050);
    }

    #[test]
    fn the_clock_is_as_wide_whatever_its_seconds_say() {
        // Measured as its widest digits: every second of a minute (and every minute of an hour) the same width, so
        // the island never jumps; only another number of digits ("9:59:59" to "10:00:00") changes it.
        assert_eq!(steady("12:34:56"), steady("12:34:07"));
        assert_eq!(steady("12:34:56"), steady("10:11:11"));
        assert_eq!(steady("12:34:56"), "00:00:00");
        assert_ne!(steady("9:59:59"), steady("10:00:00"));
    }
}
