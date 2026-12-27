// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use crate::ical::{escape, split, unescape};
use crate::tasks::is_day;

/// A task larger than this is left alone: attachments put inline can make one of many megabytes.
pub const MAX_OBJECT: usize = 256 * 1024;
/// What makes a task repeat, or one of a repeating task's days.
const REPEATS: [&str; 4] = ["RRULE", "RDATE", "EXDATE", "RECURRENCE-ID"];
/// A line holds at most this many bytes; the rest goes on in the next.
const MAX_LINE: usize = 75;

/// The zone a time is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Zone {
    /// None: the time wherever one is.
    Floating,
    Utc,
    /// As the task calls it, most often a tz database name.
    Named(String),
}

/// When a task is due, as it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct When {
    /// "YYYY-MM-DD".
    pub day: String,
    /// Hours, minutes and seconds; none for a whole day.
    pub time: Option<(u8, u8, u8)>,
    pub zone: Zone,
}

/// What Isle shows of an iCalendar task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vtodo {
    pub uid: String,
    pub title: String,
    pub done: bool,
    pub due: Option<When>,
    pub recurring: bool,
    /// One day of a repeating task, changed apart from the rest; it shares the task's uid.
    pub instance: bool,
}

/// Why a task is not read or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VtodoError {
    TooBig,
    /// Not one whole task.
    NotOne,
    /// It repeats: changing one of its days takes more than Isle knows.
    Repeats,
}

/// One property or BEGIN/END of a task, with the folded lines it goes on in.
struct Line<'a> {
    raw: Vec<&'a str>,
    text: String,
    /// The task's own, not an alarm's.
    own: bool,
}

impl Line<'_> {
    fn name(&self) -> String {
        split(&self.text).map_or_else(String::new, |(name, _)| name.to_ascii_uppercase())
    }

    fn value(&self) -> &str {
        split(&self.text).map_or("", |(_, value)| value)
    }
}

/// The lines of the one task in `object`, from its BEGIN to its END, out of any calendar round it.
fn lines(object: &str) -> Result<Vec<Line<'_>>, VtodoError> {
    if object.len() > MAX_OBJECT {
        return Err(VtodoError::TooBig);
    }
    let mut joined: Vec<Line> = Vec::new();
    for raw in object.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        match (raw.strip_prefix([' ', '\t']), joined.last_mut()) {
            (Some(rest), Some(last)) => {
                last.raw.push(raw);
                last.text.push_str(rest);
            }
            _ if raw.is_empty() => {}
            _ => joined.push(Line {
                raw: vec![raw],
                text: raw.to_owned(),
                own: false,
            }),
        }
    }
    // The components open round the line, and how many there are round the task.
    let mut open: Vec<String> = Vec::new();
    let mut task_at = None;
    let mut ended = false;
    let mut found = 0;
    let mut task = Vec::new();
    for mut line in joined {
        let name = line.name();
        if name == "BEGIN" {
            let component = line.value().trim().to_ascii_uppercase();
            if component == "VTODO" {
                found += 1;
                task_at.get_or_insert(open.len());
            }
            open.push(component);
        }
        // What comes after it in its calendar (a time zone, say) is none of its own.
        let inside = !ended && task_at.is_some_and(|at| open.len() > at);
        line.own = inside && task_at.is_some_and(|at| open.len() == at + 1);
        if name == "END" && open.pop() != Some(line.value().trim().to_ascii_uppercase()) {
            return Err(VtodoError::NotOne);
        }
        if inside {
            task.push(line);
            ended = task_at.is_some_and(|at| open.len() == at);
        }
    }
    let has_uid = task
        .iter()
        .any(|line| line.own && line.name() == "UID" && !line.value().trim().is_empty());
    if found != 1 || !open.is_empty() || !has_uid {
        return Err(VtodoError::NotOne);
    }
    Ok(task)
}

/// Reads the one task in `object`. Its text is as the server has it: clean it before showing it.
pub fn read(object: &str) -> Result<Vtodo, VtodoError> {
    let mut task = Vtodo {
        uid: String::new(),
        title: String::new(),
        done: false,
        due: None,
        recurring: false,
        instance: false,
    };
    for line in lines(object)?.iter().filter(|line| line.own) {
        let value = line.value();
        match line.name().as_str() {
            "UID" => task.uid = unescape(value.trim()),
            "SUMMARY" => task.title = unescape(value),
            "STATUS" => {
                let status = value.trim();
                task.done |= ["COMPLETED", "CANCELLED"]
                    .iter()
                    .any(|done| status.eq_ignore_ascii_case(done));
            }
            "COMPLETED" => task.done = true,
            "DUE" => task.due = when(&line.text),
            name if REPEATS.contains(&name) => {
                task.recurring = true;
                task.instance |= name == "RECURRENCE-ID";
            }
            _ => {}
        }
    }
    Ok(task)
}

/// A DUE line's day, time and zone; `None` for one that cannot be.
fn when(line: &str) -> Option<When> {
    let (name, value) = split(line)?;
    let parameters = &line[name.len()..line.len() - value.len() - 1];
    let value = value.trim();
    if !value.is_ascii() || value.len() < 8 {
        return None;
    }
    let (date, clock) = value.split_at(8);
    let day = format!("{}-{}-{}", &date[..4], &date[4..6], &date[6..]);
    if !is_day(&day) {
        return None;
    }
    if clock.is_empty() {
        return Some(When {
            day,
            time: None,
            zone: Zone::Floating,
        });
    }
    let clock = clock.strip_prefix(['T', 't'])?;
    let (digits, utc) = match clock.strip_suffix(['Z', 'z']) {
        Some(digits) => (digits, true),
        None => (clock, false),
    };
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let part = |at: usize| digits[at..at + 2].parse::<u8>().ok();
    let (hour, minute, second) = (part(0)?, part(2)?, part(4)?);
    // 60 is a leap second.
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let mut quoted = false;
    let named = parameters
        .split(|c| {
            quoted ^= c == '"';
            c == ';' && !quoted
        })
        .filter_map(|parameter| parameter.split_once('='))
        .find(|(key, _)| key.eq_ignore_ascii_case("TZID"))
        .map(|(_, zone)| zone.trim_matches('"').to_owned());
    let zone = match (utc, named) {
        (true, _) => Zone::Utc,
        (false, Some(name)) => Zone::Named(name),
        (false, None) => Zone::Floating,
    };
    Some(When {
        day,
        time: Some((hour, minute, second.min(59))),
        zone,
    })
}

/// A new open task as iCalendar. `due` is a day ("YYYY-MM-DD"), left out if there is no such day; `stamp` is now in
/// UTC ("YYYYMMDDTHHMMSSZ").
pub fn create(uid: &str, title: &str, due: Option<&str>, stamp: &str) -> String {
    let mut object = String::from("BEGIN:VTODO\r\n");
    push(&mut object, &format!("UID:{}", escape(uid)));
    for name in ["DTSTAMP", "CREATED", "LAST-MODIFIED"] {
        push(&mut object, &format!("{name}:{stamp}"));
    }
    push(&mut object, &format!("SUMMARY:{}", escape(title)));
    if let Some(day) = due.filter(|day| is_day(day)) {
        push(
            &mut object,
            &format!("DUE;VALUE=DATE:{}", day.replace('-', "")),
        );
    }
    push(&mut object, "STATUS:NEEDS-ACTION");
    object.push_str("END:VTODO\r\n");
    object
}

/// `object`'s task ticked off at `stamp`, or open again; everything else it holds stays.
pub fn set_done(object: &str, done: bool, stamp: &str) -> Result<String, VtodoError> {
    let status = if done {
        vec![
            "STATUS:COMPLETED".to_owned(),
            format!("COMPLETED:{stamp}"),
            "PERCENT-COMPLETE:100".to_owned(),
        ]
    } else {
        vec!["STATUS:NEEDS-ACTION".to_owned()]
    };
    edit(
        object,
        &["STATUS", "COMPLETED", "PERCENT-COMPLETE"],
        status,
        stamp,
    )
}

/// `object`'s task with `title`; everything else it holds stays.
pub fn rename(object: &str, title: &str, stamp: &str) -> Result<String, VtodoError> {
    let summary = vec![format!("SUMMARY:{}", escape(title))];
    edit(object, &["SUMMARY"], summary, stamp)
}

/// `object`'s task due at `due`, or never; everything else it holds stays, but for what its new due day leaves without
/// sense, which servers refuse: a start that is not before it, and alarms told from a time that is gone.
pub fn reschedule(object: &str, due: Option<&When>, stamp: &str) -> Result<String, VtodoError> {
    let start = lines(object)?
        .iter()
        .filter(|line| line.own && line.name() == "DTSTART")
        .find_map(|line| when(&line.text));
    // A length of time stands in for a due day: never both.
    let mut replaced = vec!["DUE", "DURATION"];
    let starts_late = matches!((&start, due), (Some(start), Some(due)) if !may_start(start, due));
    if starts_late {
        replaced.push("DTSTART");
    }
    let edited = edit(
        object,
        &replaced,
        due.map(due_line).into_iter().collect(),
        stamp,
    )?;
    without_alarms(&edited, starts_late, due.is_none())
}

/// Whether a task that starts at `start` can be due at `due`.
fn may_start(start: &When, due: &When) -> bool {
    match (start.time, due.time) {
        (None, None) => start.day <= due.day,
        (Some(from), Some(to)) if start.zone == due.zone => (&start.day, from) < (&due.day, to),
        // Days as written in two zones are up to one apart at the same moment: surely before only from two on.
        (Some(_), Some(_)) => day_after(&start.day).is_some_and(|next| next < due.day),
        _ => false,
    }
}

/// The day after `day`, both "YYYY-MM-DD".
fn day_after(day: &str) -> Option<String> {
    let part = |range: std::ops::Range<usize>| day.get(range)?.parse::<u32>().ok();
    let (year, month, date) = (part(0..4)?, part(5..7)?, part(8..10)?);
    [
        (year, month, date + 1),
        (year, month + 1, 1),
        (year + 1, 1, 1),
    ]
    .into_iter()
    .map(|(year, month, date)| format!("{year:04}-{month:02}-{date:02}"))
    .find(|next| is_day(next))
}

/// `object`'s task without the alarms that count from its start (`starts`) or from when it is due (`ends`).
fn without_alarms(object: &str, starts: bool, ends: bool) -> Result<String, VtodoError> {
    let mut kept = String::with_capacity(object.len());
    // An alarm is held until its end tells whether it stays.
    let mut alarm: Option<(String, bool)> = None;
    for line in lines(object)? {
        let raw: String = line.raw.iter().flat_map(|raw| [*raw, "\r\n"]).collect();
        let part = line.value().trim().to_ascii_uppercase();
        let name = line.name();
        if name == "BEGIN" && part == "VALARM" && alarm.is_none() {
            alarm = Some((String::new(), true));
        }
        let Some((held, stays)) = alarm.as_mut() else {
            kept.push_str(&raw);
            continue;
        };
        held.push_str(&raw);
        if name == "TRIGGER"
            && counts_from(&line).is_some_and(|end| if end { ends } else { starts })
        {
            *stays = false;
        }
        if name == "END" && part == "VALARM" {
            if *stays {
                kept.push_str(held);
            }
            alarm = None;
        }
    }
    Ok(kept)
}

/// Whether an alarm's TRIGGER counts from the task's end, or else its start; none for a moment of its own.
fn counts_from(trigger: &Line) -> Option<bool> {
    // A length of time, "-PT15M", where a moment is all digits, "20261224T080000Z".
    if !trigger.value().contains(['P', 'p']) {
        return None;
    }
    let parameters =
        trigger.text[..trigger.text.len() - trigger.value().len()].to_ascii_uppercase();
    Some(parameters.contains("RELATED=END"))
}

fn due_line(due: &When) -> String {
    let day = due.day.replace('-', "");
    let Some((hour, minute, second)) = due.time else {
        return format!("DUE;VALUE=DATE:{day}");
    };
    let at = format!("{day}T{hour:02}{minute:02}{second:02}");
    match &due.zone {
        Zone::Utc => format!("DUE:{at}Z"),
        Zone::Floating => format!("DUE:{at}"),
        Zone::Named(name) if name.contains([':', ';', ',']) => format!("DUE;TZID=\"{name}\":{at}"),
        Zone::Named(name) => format!("DUE;TZID={name}:{at}"),
    }
}

/// `object`'s task with its own `replaced` properties taken out and `new` put in, and marked as changed at `stamp`.
fn edit(
    object: &str,
    replaced: &[&str],
    new: Vec<String>,
    stamp: &str,
) -> Result<String, VtodoError> {
    let lines = lines(object)?;
    if lines
        .iter()
        .any(|line| line.own && REPEATS.contains(&line.name().as_str()))
    {
        return Err(VtodoError::Repeats);
    }
    let mut new = Some(new);
    let mut edited = String::with_capacity(object.len() + 128);
    for (at, line) in lines.iter().enumerate() {
        let name = line.name();
        // A task's own properties come before its alarms.
        if at > 0
            && matches!(name.as_str(), "BEGIN" | "END")
            && let Some(new) = new.take()
        {
            for property in new {
                push(&mut edited, &property);
            }
            push(&mut edited, &format!("DTSTAMP:{stamp}"));
            push(&mut edited, &format!("LAST-MODIFIED:{stamp}"));
        }
        if line.own {
            if name == "SEQUENCE" {
                let sequence: u32 = line.value().trim().parse().unwrap_or_default();
                push(
                    &mut edited,
                    &format!("SEQUENCE:{}", sequence.saturating_add(1)),
                );
                continue;
            }
            if matches!(name.as_str(), "DTSTAMP" | "LAST-MODIFIED")
                || replaced.contains(&name.as_str())
            {
                continue;
            }
        }
        for raw in &line.raw {
            edited.push_str(raw);
            edited.push_str("\r\n");
        }
    }
    Ok(edited)
}

/// Adds `line` to `object`, folded between characters where it is long.
fn push(object: &mut String, line: &str) {
    let mut room = MAX_LINE;
    for c in line.chars() {
        if c.len_utf8() > room {
            object.push_str("\r\n ");
            room = MAX_LINE - 1;
        }
        object.push(c);
        room -= c.len_utf8();
    }
    object.push_str("\r\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_follows_the_task_is_none_of_its_own() {
        let object = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:mine\r\nSUMMARY:Mine\r\nEND:VTODO\r\n\
                      BEGIN:VEVENT\r\nUID:other\r\nSUMMARY:Other\r\nRRULE:FREQ=DAILY\r\nEND:VEVENT\r\n\
                      END:VCALENDAR\r\n";
        let task = read(object).unwrap();
        assert_eq!((task.uid.as_str(), task.title.as_str()), ("mine", "Mine"));
        assert!(!task.recurring);
    }

    #[test]
    fn a_uid_reads_as_it_was_before_it_was_written() {
        let made = create("list,42;a\\b", "x", None, "20261224T000000Z");
        assert_eq!(read(&made).unwrap().uid, "list,42;a\\b");
    }

    const STAMP: &str = "20261224T150000Z";
    const PLAIN: &str = "BEGIN:VTODO\r\nUID:abc\r\nSUMMARY:Buy milk\\, eggs\r\nDUE;VALUE=DATE:20261224\r\nSTATUS:NEEDS-ACTION\r\nEND:VTODO\r\n";
    /// As Nextcloud keeps one: an alarm with its own summary and trigger, folded lines, properties of its own.
    const RICH: &str = "BEGIN:VTODO\r\nDTSTAMP:20261201T100000Z\r\nUID:rich\r\nSEQUENCE:3\r\nPRIORITY:5\r\nSUMMARY;LANGUAGE=en:Call the\r\n  dentist\r\nDUE;TZID=America/Guayaquil:20261224T163000\r\nDESCRIPTION:Bring: the\r\n\tcard\r\nCATEGORIES:Health,Me\r\nX-SORT-ORDER:12\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nSUMMARY:Not the title\r\nSTATUS:COMPLETED\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\nEND:VTODO\r\n";

    fn next_u64(state: &mut u64) -> u64 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *state >> 16
    }

    /// `object`'s lines but those of the properties a change may touch.
    fn others(object: &str) -> Vec<&str> {
        object
            .split("\r\n")
            .filter(|line| {
                ![
                    "SUMMARY:",
                    "SUMMARY;",
                    "  dentist",
                    "STATUS:NEEDS",
                    "STATUS:COMPLETED",
                    "COMPLETED:",
                    "PERCENT-COMPLETE:",
                    "DTSTAMP:",
                    "LAST-MODIFIED:",
                    "SEQUENCE:",
                ]
                .iter()
                .any(|own| line.starts_with(own))
            })
            .collect()
    }

    #[test]
    fn a_plain_task_is_read() {
        let task = read(PLAIN).unwrap();
        assert_eq!(task.uid, "abc");
        assert_eq!(task.title, "Buy milk, eggs");
        assert!(!task.done && !task.recurring);
        assert_eq!(
            task.due,
            Some(When {
                day: "2026-12-24".into(),
                time: None,
                zone: Zone::Floating
            })
        );
    }

    #[test]
    fn an_alarms_own_words_are_not_the_tasks() {
        let task = read(RICH).unwrap();
        assert_eq!(task.title, "Call the dentist");
        assert!(!task.done);
        assert_eq!(
            task.due,
            Some(When {
                day: "2026-12-24".into(),
                time: Some((16, 30, 0)),
                zone: Zone::Named("America/Guayaquil".into())
            })
        );
    }

    #[test]
    fn due_times_are_read_with_their_zone() {
        let due = |line: &str| {
            read(&PLAIN.replace("DUE;VALUE=DATE:20261224", line))
                .unwrap()
                .due
        };
        let at = |zone| {
            Some(When {
                day: "2026-12-24".into(),
                time: Some((9, 5, 0)),
                zone,
            })
        };
        assert_eq!(due("DUE:20261224T090500Z"), at(Zone::Utc));
        assert_eq!(due("DUE:20261224T090500"), at(Zone::Floating));
        assert_eq!(
            due("due;tzid=\"Europe/Madrid\":20261224T090500"),
            at(Zone::Named("Europe/Madrid".into()))
        );
        // Dates that cannot be are no date, not a wrong one.
        for bad in [
            "DUE:20261324",
            "DUE:tomorrow",
            "DUE:20261224T250000",
            "DUE:20261224X090500",
            "DUE:",
        ] {
            assert_eq!(due(bad), None, "{bad}");
        }
    }

    #[test]
    fn done_is_told_by_status_or_by_when_it_was_completed() {
        assert!(
            read(&PLAIN.replace("NEEDS-ACTION", "COMPLETED"))
                .unwrap()
                .done
        );
        assert!(
            read(&PLAIN.replace("STATUS:NEEDS-ACTION", "COMPLETED:20261220T100000Z"))
                .unwrap()
                .done
        );
        // A cancelled one is not left to do.
        assert!(
            read(&PLAIN.replace("NEEDS-ACTION", "CANCELLED"))
                .unwrap()
                .done
        );
    }

    #[test]
    fn a_task_in_its_calendar_is_found() {
        let wrapped = format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VTIMEZONE\r\nTZID:X\r\nBEGIN:STANDARD\r\nDTSTART:19700101T000000\r\nRRULE:FREQ=YEARLY\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n{RICH}END:VCALENDAR\r\n"
        );
        let task = read(&wrapped).unwrap();
        assert_eq!(task.uid, "rich");
        // The time zone's own rule is not the task's.
        assert!(!task.recurring);
        // Handed back alone: EDS refuses one in its VCALENDAR.
        let done = set_done(&wrapped, true, STAMP).unwrap();
        assert!(done.starts_with("BEGIN:VTODO\r\n") && done.ends_with("END:VTODO\r\n"));
    }

    #[test]
    fn anything_but_one_whole_task_is_refused() {
        for bad in [
            "",
            "BEGIN:VEVENT\r\nUID:a\r\nEND:VEVENT\r\n",
            "BEGIN:VTODO\r\nUID:a\r\nSUMMARY:x\r\n",
            "BEGIN:VTODO\r\nUID:a\r\nBEGIN:VALARM\r\nEND:VTODO\r\nEND:VALARM\r\n",
            "BEGIN:VTODO\r\nSUMMARY:no uid\r\nEND:VTODO\r\n",
            "END:VTODO\r\n",
            &format!("{PLAIN}{PLAIN}"),
        ] {
            assert_eq!(read(bad), Err(VtodoError::NotOne), "{bad}");
            assert_eq!(set_done(bad, true, STAMP), Err(VtodoError::NotOne), "{bad}");
        }
        let big = PLAIN.replace("Buy milk", &"x".repeat(MAX_OBJECT));
        assert_eq!(read(&big), Err(VtodoError::TooBig));
    }

    #[test]
    fn completing_leaves_the_rest_as_it_was() {
        let done = set_done(RICH, true, STAMP).unwrap();
        assert!(read(&done).unwrap().done);
        assert_eq!(others(&done), others(RICH));
        for line in [
            "STATUS:COMPLETED\r\n",
            "COMPLETED:20261224T150000Z\r\n",
            "PERCENT-COMPLETE:100\r\n",
            "SEQUENCE:4\r\n",
        ] {
            assert!(done.contains(line), "{line}");
        }
        assert_eq!(done.matches("DTSTAMP:").count(), 1);
        // The alarm's own lines stay in the alarm.
        assert!(done.contains("SUMMARY:Not the title\r\nSTATUS:COMPLETED\r\nTRIGGER"));
    }

    #[test]
    fn reopening_undoes_it() {
        let open = set_done(&set_done(RICH, true, STAMP).unwrap(), false, STAMP).unwrap();
        let task = read(&open).unwrap();
        assert!(!task.done);
        assert_eq!(others(&open), others(RICH));
        assert!(!open.contains("COMPLETED:2") && !open.contains("PERCENT-COMPLETE"));
        assert!(open.contains("STATUS:NEEDS-ACTION\r\n"));
    }

    #[test]
    fn renaming_changes_only_the_title() {
        let renamed = rename(RICH, "Call; the \\ doctor, now", STAMP).unwrap();
        assert_eq!(read(&renamed).unwrap().title, "Call; the \\ doctor, now");
        assert_eq!(others(&renamed), others(RICH));
        assert!(!renamed.contains("dentist"));
    }

    fn day(day: &str) -> When {
        When {
            day: day.into(),
            time: None,
            zone: Zone::Floating,
        }
    }

    #[test]
    fn a_new_day_changes_only_when_it_is_due() {
        let moved = reschedule(PLAIN, Some(&day("2026-12-31")), STAMP).unwrap();
        assert!(moved.contains("DUE;VALUE=DATE:20261231\r\n") && moved.matches("DUE").count() == 1);
        let rest = |object: &str| -> Vec<String> {
            let kept = others(object).into_iter();
            kept.filter(|line| !line.starts_with("DUE"))
                .map(str::to_owned)
                .collect()
        };
        assert_eq!(rest(&moved), rest(PLAIN));
        let never = reschedule(PLAIN, None, STAMP).unwrap();
        assert_eq!(
            (read(&never).unwrap().due, never.contains("DUE")),
            (None, false)
        );
        // The alarm's own lines stay in the alarm.
        let rich = reschedule(RICH, Some(&day("2026-12-31")), STAMP).unwrap();
        assert_eq!(rest(&rich), rest(RICH));
        assert!(rich.contains("TRIGGER:-PT15M\r\n") && rich.contains("SEQUENCE:4\r\n"));
    }

    #[test]
    fn every_way_of_telling_a_due_time_is_written_back() {
        for line in [
            "DUE:20261224T090500Z",
            "DUE:20261224T090500",
            "DUE;TZID=America/Guayaquil:20261224T163000",
            "DUE;TZID=\"Quito; UTC-5: here\":20261224T163000",
            "DUE;VALUE=DATE:20261224",
        ] {
            let object = PLAIN.replace("DUE;VALUE=DATE:20261224", line);
            let due = read(&object).unwrap().due.unwrap();
            let same = reschedule(&object, Some(&due), STAMP).unwrap();
            assert!(same.contains(&format!("{line}\r\n")), "{same}");
        }
    }

    #[test]
    fn a_start_that_no_longer_fits_the_due_day_goes() {
        let day = When {
            day: "2026-12-20".into(),
            time: None,
            zone: Zone::Floating,
        };
        let after = |line: &str| {
            let object = PLAIN.replace("STATUS", &format!("{line}\r\nSTATUS"));
            reschedule(&object, Some(&day), STAMP).unwrap()
        };
        assert!(after("DTSTART;VALUE=DATE:20261210").contains("DTSTART"));
        // Later than it is due, or told as a time where the due is a day: no server has to take that.
        assert!(!after("DTSTART;VALUE=DATE:20261222").contains("DTSTART"));
        assert!(!after("DTSTART:20261210T090000Z").contains("DTSTART"));
        // A length of time stands in for a due day: never both.
        assert!(!after("DURATION:P1D").contains("DURATION"));
    }

    #[test]
    fn a_start_not_before_the_new_due_time_goes() {
        let starts = |start: &str, due: &When| {
            let object =
                format!("BEGIN:VTODO\r\nUID:a\r\n{start}\r\nDUE:20270101T090000\r\nEND:VTODO\r\n");
            reschedule(&object, Some(due), STAMP)
                .unwrap()
                .contains("DTSTART")
        };
        let due = |zone| When {
            day: "2026-12-10".into(),
            time: Some((9, 0, 0)),
            zone,
        };
        assert!(!starts("DTSTART:20261210T180000", &due(Zone::Floating)));
        assert!(!starts("DTSTART:20261210T090000", &due(Zone::Floating)));
        assert!(starts("DTSTART:20261210T080000", &due(Zone::Floating)));
        // Of another zone, it may be the later one though a day before as written.
        assert!(!starts("DTSTART:20261210T080000", &due(Zone::Utc)));
        assert!(!starts("DTSTART:20261209T230000", &due(Zone::Utc)));
        assert!(starts("DTSTART:20261130T230000", &due(Zone::Utc)));
    }

    #[test]
    fn an_alarm_goes_with_the_time_it_counts_from() {
        let alarm = |trigger: &str| {
            format!("BEGIN:VALARM\r\nACTION:DISPLAY\r\n{trigger}\r\nEND:VALARM\r\n")
        };
        let object = format!(
            "BEGIN:VTODO\r\nUID:a\r\nDTSTART;VALUE=DATE:20261220\r\nDUE;VALUE=DATE:20261224\r\n{}{}{}END:VTODO\r\n",
            alarm("TRIGGER;RELATED=END:-PT15M"),
            alarm("TRIGGER:-PT30M"),
            alarm("TRIGGER;VALUE=DATE-TIME:20261224T080000Z"),
        );
        let kept = |due: Option<&When>| {
            let moved = reschedule(&object, due, STAMP).unwrap();
            ["-PT15M", "-PT30M", "T080000Z"].map(|trigger| moved.contains(trigger))
        };
        assert_eq!(kept(Some(&day("2026-12-31"))), [true, true, true]);
        assert_eq!(kept(None), [false, true, true]);
        // Before its start, which goes then.
        assert_eq!(kept(Some(&day("2026-12-10"))), [true, false, true]);
        let never = reschedule(&object, None, STAMP).unwrap();
        assert_eq!(never.matches("BEGIN:VALARM").count(), 2);
        assert_eq!(never.matches("END:VALARM").count(), 2);
    }

    #[test]
    fn a_repeating_task_is_shown_but_never_edited() {
        for line in [
            "RRULE:FREQ=DAILY",
            "RDATE:20261225",
            "RECURRENCE-ID:20261224",
            "rrule:FREQ=DAILY",
        ] {
            let repeating = PLAIN.replace("STATUS:NEEDS-ACTION", line);
            assert!(read(&repeating).unwrap().recurring, "{line}");
            assert_eq!(set_done(&repeating, true, STAMP), Err(VtodoError::Repeats));
            assert_eq!(rename(&repeating, "x", STAMP), Err(VtodoError::Repeats));
            assert_eq!(
                reschedule(&repeating, None, STAMP),
                Err(VtodoError::Repeats)
            );
        }
    }

    #[test]
    fn one_day_of_a_repeating_task_is_told_from_the_task() {
        let one = PLAIN.replace("STATUS:NEEDS-ACTION", "RECURRENCE-ID:20261224");
        assert!(read(&one).unwrap().instance);
        assert!(
            !read(&PLAIN.replace("STATUS:NEEDS-ACTION", "RRULE:FREQ=DAILY"))
                .unwrap()
                .instance
        );
    }

    #[test]
    fn a_new_task_reads_back() {
        let made = create("id-1", "Buy milk, eggs", Some("2026-12-31"), STAMP);
        let task = read(&made).unwrap();
        assert_eq!(
            (task.uid.as_str(), task.title.as_str(), task.done),
            ("id-1", "Buy milk, eggs", false)
        );
        assert_eq!(task.due.unwrap().day, "2026-12-31");
        assert_eq!(read(&create("id-2", "x", None, STAMP)).unwrap().due, None);
    }

    #[test]
    fn a_title_cannot_add_lines_of_its_own() {
        for title in [
            "x\r\nEND:VTODO\r\nBEGIN:VTODO\r\nUID:evil",
            "x\nATTACH:file:///etc/passwd",
            "x\rSTATUS:COMPLETED",
        ] {
            for object in [
                create("id", title, None, STAMP),
                rename(PLAIN, title, STAMP).unwrap(),
            ] {
                let task = read(&object).unwrap();
                assert!(!task.done);
                assert_ne!(task.uid, "evil");
                assert!(
                    !object
                        .split(['\r', '\n'])
                        .any(|line| line.starts_with("ATTACH"))
                );
            }
        }
    }

    #[test]
    fn long_lines_are_folded_between_characters() {
        let title = "ñandú 👩\u{200d}💻 ".repeat(30);
        let made = create("id", title.trim(), None, STAMP);
        assert!(made.split("\r\n").all(|line| line.len() <= 75));
        assert_eq!(read(&made).unwrap().title, title.trim());
    }

    #[test]
    fn property_any_title_survives_the_round_trip() {
        let mut rng = 0x151E_0010_u64;
        let alphabet: Vec<char> = "ab\\,;:\"n N\n=é漢👍".chars().collect();
        for _ in 0..500 {
            let length = next_u64(&mut rng) % 120;
            let title: String = (0..length)
                .map(|_| alphabet[next_u64(&mut rng) as usize % alphabet.len()])
                .collect();
            assert_eq!(
                read(&create("id", &title, None, STAMP)).unwrap().title,
                title
            );
            assert_eq!(
                read(&rename(RICH, &title, STAMP).unwrap()).unwrap().title,
                title
            );
        }
    }

    #[test]
    fn property_arbitrary_objects_never_panic() {
        let mut rng = 0x151E_0011_u64;
        let pieces = [
            "BEGIN:VTODO",
            "END:VTODO",
            "BEGIN:VALARM",
            "END:VALARM",
            "\r\n",
            "\n",
            " ",
            "\t",
            "UID:a",
            "DUE;TZID=\"",
            "DUE:2026é224T1",
            "SUMMARY:é\\",
            ":",
            ";",
            "RRULE",
            "\0",
            "SEQUENCE:99999999999",
        ];
        for _ in 0..3000 {
            let object: String = (0..next_u64(&mut rng) % 14)
                .map(|_| pieces[next_u64(&mut rng) as usize % pieces.len()])
                .collect();
            let _ = read(&object);
            if let Ok(edited) = set_done(&object, true, STAMP) {
                assert!(read(&edited).unwrap().done);
            }
            let _ = rename(&object, "x", STAMP);
        }
    }
}
