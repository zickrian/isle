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
}

impl Hours {
    /// As a Windows time format has it ("h:mm tt", "HH:mm"): 12-hour without an "H", its AM or PM where it has a
    /// "t"; words in quotes ("HH:mm 'Uhr'") are not the format's.
    pub fn of_format(format: &str) -> Self {
        let mut quoted = false;
        let mut hours = Self {
            twelve: true,
            meridiem: false,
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
        let (time, meridiem) = time(at, self.twelve);
        (time, if self.meridiem { meridiem } else { "" })
    }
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
}
