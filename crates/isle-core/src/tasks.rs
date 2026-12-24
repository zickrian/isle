// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use serde::Serialize;

/// A title holds at most this many characters: a longer one from a server shows cut, a typed one is refused.
pub const MAX_TITLE: usize = 500;
/// A list shows at most this many tasks, so a huge one cannot fill isled's or the shell's memory.
pub const MAX_TASKS: usize = 1000;
/// At most this many lists are followed at once.
pub const MAX_LISTS: usize = 50;

/// When a task is due, in the computer's own time zone.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Due {
    /// "YYYY-MM-DD".
    pub day: String,
    /// "HH:MM"; none for one due any time that day.
    pub time: Option<String>,
}

/// An open task of an online list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Task {
    /// Its id within its list.
    pub id: String,
    pub title: String,
    /// As of the time zone the computer was in when the task was read; `at` tells it in another.
    pub due: Option<Due>,
    /// The moment it is due, in seconds since the Unix epoch, for one due at a time in a zone that is known.
    #[serde(skip)]
    pub at: Option<i64>,
    /// It repeats: shown, but completed only in its own app, which knows how to make the next one.
    pub recurring: bool,
}

/// What a list lets Isle do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Can {
    pub add: bool,
    pub complete: bool,
    pub rename: bool,
    pub remove: bool,
    /// Its tasks can be given another due day.
    pub due: bool,
    /// Its tasks can be timed.
    pub track: bool,
}

/// Whether a list's tasks are there to show, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Loading,
    Ready,
    /// Its server is out of reach: the tasks are those last seen.
    Offline,
    /// Its account wants signing in to again.
    SignedOut,
    /// What opens it is in a keyring that is locked, or isn't there.
    Locked,
    Unavailable,
}

/// A list Isle follows, with its open tasks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskList {
    pub id: String,
    pub name: String,
    pub account: String,
    /// "#rrggbb", or "" when it has none.
    pub color: String,
    pub can: Can,
    pub state: State,
    pub tasks: Vec<Task>,
    /// The task of it being timed now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracked: Option<Tracked>,
}

/// The task being timed: `spent_ms` as of `at_ms` (since the Unix epoch), and going up since.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tracked {
    pub task: String,
    pub title: String,
    /// Its list's, as `TaskList::color`.
    pub color: String,
    pub spent_ms: u64,
    /// 0 without one.
    pub estimate_ms: u64,
    pub at_ms: u64,
}

/// Two readings of one clock may be this far apart: the app counts by its own ticks.
const DRIFT_MS: u64 = 2000;

impl Tracked {
    /// Whether `later` says nothing new: the same task, its time gone on as it was to.
    pub fn foretells(&self, later: &Self) -> bool {
        let by_now = self.spent_ms + later.at_ms.saturating_sub(self.at_ms);
        (&self.task, &self.title, self.estimate_ms)
            == (&later.task, &later.title, later.estimate_ms)
            && by_now.abs_diff(later.spent_ms) <= DRIFT_MS
    }
}

/// Why a typed title is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleError {
    Blank,
    TooLong,
}

/// Puts tasks soonest due first, one due any time that day before those with a time, and those without a date last;
/// alike ones by title, then id, so the order holds however they arrive.
pub fn sort(tasks: &mut [Task]) {
    tasks.sort_by_cached_key(|task| {
        (
            task.due.is_none(),
            task.due.clone(),
            task.title.to_lowercase(),
            task.id.clone(),
        )
    });
}

/// `text` from a server as one line of at most `max` characters, without what could break the line or disguise it.
pub fn clean(text: &str, max: usize) -> String {
    let mut line = String::new();
    let mut count = 0;
    let mut gap = false;
    for c in text.chars().filter(|c| !invisible(*c)) {
        if c.is_whitespace() {
            gap = count > 0;
            continue;
        }
        // Other control characters: gone, not a space.
        if c.is_control() {
            continue;
        }
        if count + usize::from(gap) >= max {
            break;
        }
        if gap {
            line.push(' ');
            count += 1;
            gap = false;
        }
        line.push(c);
        count += 1;
    }
    line
}

/// A title as typed, on one line; refused rather than cut, so nothing typed is lost unseen.
pub fn title(text: &str) -> Result<String, TitleError> {
    let line = clean(text, MAX_TITLE + 1);
    match line.chars().count() {
        0 => Err(TitleError::Blank),
        1..=MAX_TITLE => Ok(line),
        _ => Err(TitleError::TooLong),
    }
}

/// Whether `c` changes how text reads without showing: the marks that turn its direction around, and a few that take
/// no room. The joiners Persian and emoji need are kept.
fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{061c}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}'
    )
}

/// Whether `text` is a day there is, as "YYYY-MM-DD".
pub fn is_day(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let number = |from: usize, to: usize| {
        bytes[from..to].iter().try_fold(0_u32, |sum, byte| {
            byte.is_ascii_digit()
                .then(|| sum * 10 + u32::from(byte - b'0'))
        })
    };
    let (Some(year), Some(month), Some(day)) = (number(0, 4), number(5, 7), number(8, 10)) else {
        return false;
    };
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => return false,
    };
    year > 0 && (1..=days).contains(&day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str, title: &str, day: &str, time: &str) -> Task {
        let due = (!day.is_empty()).then(|| Due {
            day: day.into(),
            time: (!time.is_empty()).then(|| time.into()),
        });
        Task {
            id: id.into(),
            title: title.into(),
            due,
            at: None,
            recurring: false,
        }
    }

    #[test]
    fn the_soonest_due_come_first_and_those_without_a_date_last() {
        let mut tasks = [
            task("a", "Someday", "", ""),
            task("b", "Call at four", "2026-12-24", "16:00"),
            task("c", "Next year", "2027-01-02", ""),
            task("d", "Any time today", "2026-12-24", ""),
            task("e", "Overdue", "2026-12-20", ""),
        ];
        sort(&mut tasks);
        let order: Vec<_> = tasks.iter().map(|task| task.id.as_str()).collect();
        assert_eq!(order, ["e", "d", "b", "c", "a"]);
    }

    #[test]
    fn tasks_due_alike_keep_one_order_however_they_arrive() {
        let mut one = [
            task("2", "b", "", ""),
            task("1", "b", "", ""),
            task("3", "A", "", ""),
        ];
        let mut other = [one[2].clone(), one[0].clone(), one[1].clone()];
        sort(&mut one);
        sort(&mut other);
        assert_eq!(one, other);
        assert_eq!(one[0].id, "3");
    }

    #[test]
    fn a_servers_text_loses_what_could_disguise_it() {
        // A right-to-left override would show "exe.gpj" as "jpg.exe".
        assert_eq!(clean("Pay \u{202e}exe\u{2069}", 50), "Pay exe");
        assert_eq!(clean("  two\r\n\tlines\0 ", 50), "two lines");
        assert_eq!(clean("\u{feff}\u{200b}", 50), "");
    }

    #[test]
    fn text_keeps_what_scripts_and_emoji_need() {
        // Joiners shape Persian words and join emoji into one.
        for text in ["می\u{200c}خواهم", "👩\u{200d}💻 ship it", "Café Ñandú"] {
            assert_eq!(clean(text, 50), text);
        }
    }

    #[test]
    fn long_text_is_cut_by_characters() {
        assert_eq!(clean("ñañaña", 3), "ñañ");
        assert_eq!(
            clean(&"é".repeat(MAX_TITLE + 9), MAX_TITLE).chars().count(),
            MAX_TITLE
        );
    }

    #[test]
    fn a_typed_title_is_trimmed_or_refused_never_cut() {
        assert_eq!(title("  Buy milk "), Ok("Buy milk".into()));
        assert_eq!(title(" \u{202e}\n"), Err(TitleError::Blank));
        assert_eq!(
            title(&"é".repeat(MAX_TITLE)).unwrap().chars().count(),
            MAX_TITLE
        );
        assert_eq!(title(&"é".repeat(MAX_TITLE + 1)), Err(TitleError::TooLong));
    }

    #[test]
    fn only_real_days_pass() {
        for day in ["2026-12-24", "2028-02-29"] {
            assert!(is_day(day), "{day}");
        }
        for day in [
            "",
            "2026-02-29",
            "2026-13-01",
            "2026-1-01",
            "26-01-01",
            "2026-12-24T10",
            "2026-00-10",
            "２026-12-24",
        ] {
            assert!(!is_day(day), "{day}");
        }
    }

    #[test]
    fn a_list_is_published_with_only_what_shows() {
        let list = TaskList {
            id: "eds:x".into(),
            name: "Home".into(),
            account: "me".into(),
            color: "#4285f4".into(),
            can: Can::default(),
            state: State::SignedOut,
            tasks: vec![task("a", "Milk", "", "")],
            tracked: None,
        };
        let json = serde_json::to_value(&list).unwrap();
        assert_eq!(json["state"], "signed-out");
        assert_eq!(json["can"]["add"], false);
        assert_eq!(
            json["tasks"][0],
            serde_json::json!({"id": "a", "title": "Milk", "due": null, "recurring": false})
        );
    }

    #[test]
    fn time_gone_on_as_foretold_is_no_news() {
        let was = Tracked {
            task: "a".into(),
            title: "Write".into(),
            color: String::new(),
            spent_ms: 1000,
            estimate_ms: 0,
            at_ms: 50_000,
        };
        let now = |spent_ms, at_ms| Tracked {
            spent_ms,
            at_ms,
            ..was.clone()
        };
        assert!(was.foretells(&now(16_000, 65_000)));
        assert!(was.foretells(&now(14_500, 65_000)));
        // Idle time taken off, or time added by hand.
        assert!(!was.foretells(&now(2_000, 65_000)));
        assert!(!was.foretells(&now(60_000, 65_000)));
        let renamed = Tracked {
            title: "Read".into(),
            ..now(16_000, 65_000)
        };
        assert!(!was.foretells(&renamed));
    }
}
