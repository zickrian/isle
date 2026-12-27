// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use isle_core::tasks::{Can, Due, MAX_TITLE, State, Task, clean, sort};
use isle_core::vtodo::{self, When, Zone};
use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use log::debug;
use tokio::sync::{Notify, oneshot, watch as latest};
use zbus::message::Type;
use zbus::{Connection, MatchRule, Message, MessageStream};
use zbus::{OwnedObjectPath, OwnedVariant};

use super::hub::{MAX_HELD, due_in, moved_to};
use super::provider::{Event, TaskError};
use crate::eds::{
    Account, CALENDAR, CalError, Created, Kind, OFFLINE, READ_ONLY, TIMED_OUT, Target, UNSURE,
    account, change_object, close_calendar, create_object, flag, is_cal_error, open,
    settled_writable, task_lists, timed,
};

const VIEW: &str = "org.gnome.evolution.dataserver.CalendarView";
/// What is left to do: a done task leaves the view, so isled never holds a list's history.
const OPEN: &str = "(not (is-completed?))";
/// Ids longer than this are no server's.
const MAX_ID: usize = 1024;
/// A list that can't be followed is tried again after this, then twice as long each time up to the longest. After
/// that, and for one whose account is gone or signed out, only when asked (the page opens) or as its account changes:
/// nothing is polled for.
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// A list that says nothing for this long before all its tasks are in is opened again.
const SILENCE: Duration = Duration::from_secs(60);

/// A new task waits this long for its server's word: less than the 25 s the extension waits for isled's.
const ADD_TIMEOUT: Duration = Duration::from_secs(15);

/// What a follower holds open in EDS, to let go of however it ends.
#[derive(Default)]
struct Held {
    /// The list's object path and bus name.
    list: Option<(String, String)>,
    view: Option<OwnedObjectPath>,
}

impl Held {
    async fn let_go(self, bus: &Connection, uid: &str) {
        let Some((path, name)) = self.list else {
            return;
        };
        if let Some(view) = self.view {
            for method in ["Stop", "Dispose"] {
                let _ = timed(bus.call_method(Some(name.as_str()), &view, Some(VIEW), method, &()))
                    .await
                    .inspect_err(|_| debug!("a task view was gone before it was closed"));
            }
        }
        close_calendar(bus, &path, &name, uid).await;
    }
}

/// Follows list `uid` until `stop` closes, telling `say` all that comes of it; `look` has it ask the server now,
/// `accounts` tells that the desktop's accounts changed.
pub async fn watch(
    bus: Connection,
    uid: String,
    say: impl Fn(Event) + Send + Sync,
    look: Arc<Notify>,
    mut accounts: latest::Receiver<()>,
    mut stop: oneshot::Receiver<()>,
) {
    let mut wait = FIRST_WAIT;
    loop {
        let mut held = Held::default();
        let mut worked = false;
        let ended = tokio::select! {
            ended = follow(&bus, &uid, &say, &look, &mut accounts, &mut held, &mut worked) => Some(ended),
            _ = &mut stop => None,
        };
        held.let_go(&bus, &uid).await;
        let Some(ended) = ended else {
            return;
        };
        // Its kind only: EDS's words can name the account.
        debug!(
            "a task list stopped: {:?}",
            ended.err().map(TaskError::from)
        );
        let stands = account(&bus, &uid).await;
        say(Event::State(if stands == Account::SignedOut {
            State::SignedOut
        } else {
            State::Unavailable
        }));
        if worked {
            wait = FIRST_WAIT;
        }
        let asked = tokio::select! {
            () = tokio::time::sleep(wait), if stands == Account::Fine && wait <= LONGEST_WAIT => false,
            () = look.notified() => true,
            () = other_account(&bus, &uid, &mut accounts, stands) => true,
            _ = &mut stop => return,
        };
        wait = if asked { FIRST_WAIT } else { wait * 2 };
    }
}

/// Waits until `uid`'s account stands otherwise than `before`. Trying a list makes EDS connect, which changes its
/// accounts too: only a real difference counts, or a failing list would be tried without end.
async fn other_account(
    bus: &Connection,
    uid: &str,
    accounts: &mut latest::Receiver<()>,
    before: Account,
) {
    while accounts.changed().await.is_ok() {
        if account(bus, uid).await != before {
            return;
        }
    }
    std::future::pending::<()>().await;
}

/// Follows the list until EDS goes or fails; `worked` once its tasks are in.
async fn follow(
    bus: &Connection,
    uid: &str,
    say: &(impl Fn(Event) + Send + Sync),
    look: &Notify,
    accounts: &mut latest::Receiver<()>,
    held: &mut Held,
    worked: &mut bool,
) -> zbus::Result<()> {
    let (path, name) = held
        .list
        .insert(timed(open(bus, Kind::Tasks, uid)).await?)
        .clone();
    let (path, name) = (path.as_str(), name.as_str());
    // Listened to before anything is asked: nothing is missed between.
    let signals = || MatchRule::builder().msg_type(Type::Signal);
    let owner = signals()
        .sender("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, name)
        .build()?;
    let mut owner = MessageStream::for_match_rule(owner, bus, None).await?;
    let properties = signals()
        .sender(name)
        .path(path)
        .member("PropertiesChanged")
        .build()?;
    let mut properties = MessageStream::for_match_rule(properties, bus, None).await?;
    timed(bus.call_method(Some(name), path, Some(CALENDAR), "Open", &())).await?;
    say(Event::Can(can(flag(bus, name, path, "Writable").await?)));
    let mut online = flag(bus, name, path, "Online").await?;
    let view: OwnedObjectPath =
        timed(bus.call_method(Some(name), path, Some(CALENDAR), "GetView", &(OPEN,)))
            .await?
            .body()
            .deserialize()?;
    let view = held.view.insert(view).clone();
    let changes = signals().sender(name).path(&view).interface(VIEW).build()?;
    let mut changes = MessageStream::for_match_rule(changes, bus, None).await?;
    // Not waited for: what it brings comes as signals, which must be read meanwhile.
    let mut start = std::pin::pin!(bus.call_method(Some(name), &view, Some(VIEW), "Start", &()));
    let mut started = false;
    let mut silence = std::pin::pin!(tokio::time::sleep(SILENCE));

    // Every task until the view says that was all; then each change as it comes.
    let mut first = Some(Vec::new());
    loop {
        tokio::select! {
            answer = &mut start, if !started => {
                answer?;
                started = true;
            }
            () = &mut silence, if first.is_some() => {
                return Err(zbus::Error::Failure(TIMED_OUT.into()));
            }
            Ok(()) = accounts.changed() => {
                if first.is_none() {
                    say(Event::State(state(bus, uid, online).await));
                }
            }
            change = changes.next() => {
                let change = change.ok_or(zbus::Error::InterfaceNotFound)??;
                silence.as_mut().reset(tokio::time::Instant::now() + SILENCE);
                match take(&change, &mut first) {
                    Taken::News(events) => events.into_iter().for_each(say),
                    Taken::Broken => {
                        return Err(zbus::Error::Failure("the tasks came only in part".into()));
                    }
                    Taken::Complete(tasks) => {
                        say(Event::All(tasks));
                        *worked = true;
                        say(Event::State(state(bus, uid, online).await));
                    }
                }
            }
            change = properties.next() => {
                let change = change.ok_or(zbus::Error::InterfaceNotFound)??;
                let (_, changed, _): (String, std::collections::HashMap<String, OwnedVariant>, Vec<String>) =
                    change.body().deserialize()?;
                let now = |name: &str| changed.get(name).and_then(|value| bool::try_from(&**value).ok());
                if let Some(writable) = now("Writable") {
                    say(Event::Can(can(writable)));
                }
                if let Some(now) = now("Online") {
                    online = now;
                    if first.is_none() {
                        say(Event::State(state(bus, uid, online).await));
                    }
                }
            }
            change = owner.next() => {
                change.ok_or(zbus::Error::InterfaceNotFound)??;
                return Err(zbus::Error::Failure("the calendar service went away".into()));
            }
            () = look.notified() => ask(bus, name, path, CALENDAR, "Refresh"),
        }
    }
}

/// Calls `method` without waiting for its answer: what it brings comes as signals, which must be read meanwhile.
fn ask(bus: &Connection, name: &str, path: &str, interface: &'static str, method: &'static str) {
    let (bus, name, path) = (bus.clone(), name.to_owned(), path.to_owned());
    tokio::spawn(async move {
        let asked = bus.call_method(Some(name), path, Some(interface), method, &());
        if timed(asked).await.is_err() {
            debug!("a task list did not answer {method}");
        }
    });
}

/// What to say of a list that is or isn't in reach of its server.
async fn state(bus: &Connection, uid: &str, online: bool) -> State {
    // "Online" is the network's word, not the account's: signed out, EDS goes on showing what it has.
    if account(bus, uid).await == Account::SignedOut {
        State::SignedOut
    } else if online {
        State::Ready
    } else {
        State::Offline
    }
}

/// EDS allows all of it or none.
fn can(writable: bool) -> Can {
    Can {
        add: writable,
        complete: writable,
        rename: writable,
        remove: writable,
        due: writable,
        track: false,
    }
}

/// What came of a view's signal.
enum Taken {
    News(Vec<Event>),
    /// Every task it holds now.
    Complete(Vec<Task>),
    /// It ended before all were told.
    Broken,
}

/// Whether a view's `Complete` tells of an error, by name.
fn ended_badly(complete: &Message) -> bool {
    let body = complete.body();
    body.deserialize::<(String, String)>()
        .is_ok_and(|(error, _)| !error.is_empty())
}

/// Reads a view's signal. Until the view is complete, its tasks are gathered in `first`.
fn take(change: &Message, first: &mut Option<Vec<Task>>) -> Taken {
    let header = change.header();
    let member = header.member().map_or("", |member| member.as_str());
    let texts = || {
        change
            .body()
            .deserialize::<Vec<String>>()
            .unwrap_or_default()
    };
    match member {
        "ObjectsAdded" | "ObjectsModified" => {
            let (open, gone) = sort_out(&texts(), &crate::clock::zone());
            if let Some(first) = first {
                first.retain(|task| !gone.contains(&task.id));
                first.extend(open);
                // However many a server sends, the soonest due are kept.
                if first.len() > 2 * MAX_HELD {
                    sort(first);
                    first.truncate(MAX_HELD);
                }
                return Taken::News(Vec::new());
            }
            let mut news = Vec::new();
            if !open.is_empty() {
                news.push(Event::Upsert(open));
            }
            if !gone.is_empty() {
                news.push(Event::Remove(gone));
            }
            Taken::News(news)
        }
        "ObjectsRemoved" => {
            // "uid\nday" is one day of a repeating task, which itself stays.
            let gone: Vec<_> = texts()
                .into_iter()
                .filter(|id| !id.contains('\n'))
                .collect();
            if let Some(first) = first {
                first.retain(|task| !gone.contains(&task.id));
                return Taken::News(Vec::new());
            }
            Taken::News(if gone.is_empty() {
                Vec::new()
            } else {
                vec![Event::Remove(gone)]
            })
        }
        // Out of an error, it is not all there is.
        "Complete" if first.is_some() && ended_badly(change) => Taken::Broken,
        "Complete" => match first.take() {
            Some(tasks) => Taken::Complete(tasks),
            None => Taken::News(Vec::new()),
        },
        _ => Taken::News(Vec::new()),
    }
}

/// The open tasks among a server's `objects`, fit to show, and the ids of those done. What doesn't read as a task is
/// passed over.
fn sort_out(objects: &[String], zone: &TimeZone) -> (Vec<Task>, Vec<String>) {
    let (mut open, mut gone) = (Vec::new(), Vec::new());
    for task in objects.iter().filter_map(|object| vtodo::read(object).ok()) {
        // One with a line break would read as a day of another (see `ObjectsRemoved`).
        let odd = task.uid.len() > MAX_ID || task.uid.contains(char::is_control);
        if task.instance || odd {
            continue;
        }
        if task.done {
            gone.push(task.uid);
            continue;
        }
        let mut title = clean(&task.title, MAX_TITLE);
        if title.is_empty() {
            title = "Untitled".into();
        }
        let (due, at) = task
            .due
            .map(|when| local_due(&when, zone))
            .map_or((None, None), |(due, at)| (Some(due), at));
        open.push(Task {
            id: task.uid,
            title,
            due,
            at,
            recurring: task.recurring,
        });
    }
    (open, gone)
}

/// When a task is due by the computer's `zone`, and the moment itself if it is one; a time in a zone nobody knows is
/// taken as written.
fn local_due(when: &When, zone: &TimeZone) -> (Due, Option<i64>) {
    let from = match &when.zone {
        Zone::Floating => None,
        Zone::Utc => Some(TimeZone::UTC),
        Zone::Named(name) => known_zone(name),
    };
    let at = from.zip(when.time).and_then(|(from, (hour, minute, _))| {
        let written: DateTime = format!("{}T{hour:02}:{minute:02}", when.day).parse().ok()?;
        let at = from.to_ambiguous_timestamp(written).compatible().ok()?;
        Some(at.as_second())
    });
    let written = || Due {
        day: when.day.clone(),
        time: when
            .time
            .map(|(hour, minute, _)| format!("{hour:02}:{minute:02}")),
    };
    let due = at.and_then(|at| due_in(at, zone)).unwrap_or_else(written);
    (due, at)
}

/// `due` on another `day`, as the user in `zone` sees it: its time there, and the zone it is written in, stay.
fn on_day(due: Option<When>, day: &str, zone: &TimeZone) -> When {
    let written = When {
        day: day.to_owned(),
        time: due.as_ref().and_then(|due| due.time),
        zone: due.as_ref().map_or(Zone::Floating, |due| due.zone.clone()),
    };
    let moved = || {
        let due = due.as_ref()?;
        let from = match &due.zone {
            Zone::Floating => return None,
            Zone::Utc => TimeZone::UTC,
            Zone::Named(name) => known_zone(name)?,
        };
        let there = moved_to(local_due(due, zone).1?.checked_mul(1000)?, day, zone)?
            .to_zoned_datetime(from)
            .datetime();
        Some(When {
            day: there.date().to_string(),
            time: Some((there.hour() as u8, there.minute() as u8, due.time?.2)),
            zone: due.zone.clone(),
        })
    };
    moved().unwrap_or(written)
}

/// The time zone called `name`, or by its end: some write "/their.site/Europe/Madrid".
fn known_zone(name: &str) -> Option<TimeZone> {
    // A server's word: no real one is longer.
    const MAX_ZONE: usize = 255;
    if name.len() > MAX_ZONE {
        return None;
    }
    let ends = name.rmatch_indices('/').map(|(at, _)| &name[at + 1..]);
    std::iter::once(name)
        // "Europe/Madrid", "America/Argentina/Ushuaia".
        .chain(ends.filter(|end| end.contains('/')).take(2))
        .find_map(|end| TimeZone::get(end).ok())
}

/// Whether list `target` is worth turning on: it can be changed, as far as can be told now, and, if it `must_hold`
/// one, has a task, done or not. An error when it could not be opened to see.
pub async fn worth(bus: &Connection, target: &Target, must_hold: bool) -> zbus::Result<bool> {
    let uid = target.uid.as_str();
    let mut held = Held::default();
    let worth = async {
        let (path, name) = held
            .list
            .insert(timed(open(bus, Kind::Tasks, uid)).await?)
            .clone();
        let (path, name) = (path.as_str(), name.as_str());
        timed(bus.call_method(Some(name), path, Some(CALENDAR), "Open", &())).await?;
        if settled_writable(bus, target, name, path).await == Some(false) {
            return Ok(false);
        }
        if !must_hold {
            return Ok(true);
        }
        let all =
            timed(bus.call_method(Some(name), path, Some(CALENDAR), "GetObjectList", &("#t",)))
                .await?;
        Ok::<_, zbus::Error>(!all.body().deserialize::<Vec<String>>()?.is_empty())
    }
    .await;
    held.let_go(bus, uid).await;
    worth
}

/// Now, as iCalendar has it.
fn stamp() -> String {
    Timestamp::now().strftime("%Y%m%dT%H%M%SZ").to_string()
}

/// Adds a task to list `uid`, due on a day ("YYYY-MM-DD") or never.
pub async fn add(
    bus: &Connection,
    uid: &str,
    title: &str,
    due: Option<&str>,
) -> Result<(), TaskError> {
    add_within(bus, uid, title, due, ADD_TIMEOUT).await
}

/// As `add`, waiting `within` for the server's word.
async fn add_within(
    bus: &Connection,
    uid: &str,
    title: &str,
    due: Option<&str>,
    within: Duration,
) -> Result<(), TaskError> {
    let lists = task_lists(bus).await.ok_or(TaskError::TimedOut)?;
    let (target, _) = lists
        .into_iter()
        .find(|(target, _)| target.uid == uid)
        .ok_or(TaskError::Gone)?;
    let object = vtodo::create(
        &crate::calendar::new_uid(Timestamp::now()),
        title,
        due,
        &stamp(),
    );
    match create_object(bus, Kind::Tasks, &target, &object, within, || ()).await {
        Created::Yes => Ok(()),
        Created::Offline => Err(TaskError::Offline),
        Created::Unsure => Err(TaskError::Unsure),
        Created::No(err) => Err(err.into()),
    }
}

/// Ticks a task off, or opens it again.
pub async fn set_done(bus: &Connection, uid: &str, id: &str, done: bool) -> Result<(), TaskError> {
    change_object(bus, Kind::Tasks, uid, id, |object| {
        Ok(Some(vtodo::set_done(object, done, &stamp())?))
    })
    .await
}

/// Gives a task a new title.
pub async fn rename(bus: &Connection, uid: &str, id: &str, title: &str) -> Result<(), TaskError> {
    change_object(bus, Kind::Tasks, uid, id, |object| {
        Ok(Some(vtodo::rename(object, title, &stamp())?))
    })
    .await
}

/// Has a task due on another day of the user's, in `zone`, at the time it has; or never.
pub async fn set_due(
    bus: &Connection,
    uid: &str,
    id: &str,
    day: Option<&str>,
    zone: &TimeZone,
) -> Result<(), TaskError> {
    change_object(bus, Kind::Tasks, uid, id, |object| {
        let due = match day {
            Some(day) => Some(on_day(vtodo::read(object)?.due, day, zone)),
            None => None,
        };
        Ok(Some(vtodo::reschedule(object, due.as_ref(), &stamp())?))
    })
    .await
}

/// Deletes a task from its account.
pub async fn remove(bus: &Connection, uid: &str, id: &str) -> Result<(), TaskError> {
    change_object(bus, Kind::Tasks, uid, id, |object| {
        if vtodo::read(object)?.recurring {
            return Err(TaskError::Repeats);
        }
        Ok(None)
    })
    .await
}

impl From<zbus::Error> for TaskError {
    fn from(error: zbus::Error) -> Self {
        use zbus::DBusError;
        match &error {
            zbus::Error::Failure(words) if words == READ_ONLY => Self::ReadOnly,
            zbus::Error::Failure(words) if words == OFFLINE => Self::Offline,
            zbus::Error::Failure(words) if words == TIMED_OUT => Self::TimedOut,
            zbus::Error::Failure(words) if words == UNSURE => Self::Unsure,
            _ if is_cal_error(&error, CalError::NotFound) => Self::Gone,
            zbus::Error::MethodError(name, ..) => of_name(name.as_str()),
            // One D-Bus itself defines (`NoReply`, say).
            zbus::Error::FDO(standard) => of_name(standard.name().as_str()),
            _ => Self::Failed,
        }
    }
}

/// What the D-Bus error `name` says of a change. EDS's own reach D-Bus by their code alone, or by name; its words
/// are in the user's language.
fn of_name(name: &str) -> TaskError {
    // `E_CLIENT_ERROR`'s, which calendar errors (`…_2dcal_2dclient…`) have codes alike.
    const CLIENT: &str = "._e_2dclient_2derror_2dquark.Code";
    let code = name
        .split_once(CLIENT)
        .and_then(|(_, code)| code.parse::<u32>().ok());
    match code {
        Some(4 | 5) => return TaskError::SignedOut,
        Some(6 | 7) => return TaskError::Offline,
        Some(8) => return TaskError::ReadOnly,
        Some(21) => return TaskError::Conflict,
        _ => {}
    }
    match name.rsplit('.').next().unwrap_or_default() {
        "AuthenticationFailed" | "AuthenticationRequired" => TaskError::SignedOut,
        "RepositoryOffline" | "OfflineUnavailable" => TaskError::Offline,
        "PermissionDenied" => TaskError::ReadOnly,
        "OutOfSync" => TaskError::Conflict,
        "ObjectNotFound" => TaskError::Gone,
        "NoReply" | "Timeout" | "TimedOut" => TaskError::TimedOut,
        _ if name.ends_with("_e_2dcal_2dclient_2derror_2dquark.Code1") => TaskError::Gone,
        _ => TaskError::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUAYAQUIL: &str = "America/Guayaquil";

    fn due(line: &str, zone: &str) -> Option<Due> {
        let object = format!("BEGIN:VTODO\r\nUID:a\r\nSUMMARY:x\r\n{line}\r\nEND:VTODO\r\n");
        let when = vtodo::read(&object).unwrap().due?;
        Some(local_due(&when, &TimeZone::get(zone).unwrap()).0)
    }

    fn at(day: &str, time: &str) -> Option<Due> {
        let time = (!time.is_empty()).then(|| time.to_owned());
        Some(Due {
            day: day.into(),
            time,
        })
    }

    #[test]
    fn due_times_show_in_the_computers_zone() {
        // Two in the morning in UTC is the evening before in Ecuador.
        assert_eq!(
            due("DUE:20261225T020000Z", GUAYAQUIL),
            at("2026-12-24", "21:00")
        );
        assert_eq!(
            due("DUE;TZID=Europe/Madrid:20261224T090500", GUAYAQUIL),
            at("2026-12-24", "03:05")
        );
        // EDS's own way of naming a zone.
        assert_eq!(
            due(
                "DUE;TZID=/freeassociation.sourceforge.net/Europe/Madrid:20261224T090500",
                GUAYAQUIL
            ),
            at("2026-12-24", "03:05")
        );
    }

    #[test]
    fn another_day_keeps_the_time_the_user_sees() {
        let zone = TimeZone::get(GUAYAQUIL).unwrap();
        let moved = |line: &str, day: &str| {
            let object = format!("BEGIN:VTODO\r\nUID:a\r\nSUMMARY:x\r\n{line}\r\nEND:VTODO\r\n");
            let when = on_day(vtodo::read(&object).unwrap().due, day, &zone);
            (local_due(&when, &zone).0, when)
        };
        for (line, time) in [
            // 21:00 the evening before there: the day picked is the one seen, not the one written.
            ("DUE:20261225T020000Z", "21:00"),
            ("DUE;TZID=Europe/Madrid:20261224T090500", "03:05"),
            ("DUE;TZID=My Office:20261224T090500", "09:05"),
            ("DUE:20261224T090500", "09:05"),
            ("DUE;VALUE=DATE:20261224", ""),
            ("PRIORITY:1", ""),
        ] {
            let (due, _) = moved(line, "2027-07-01");
            // Madrid's clocks have changed by July, Guayaquil's have not: what is seen holds.
            assert_eq!(Some(due), at("2027-07-01", time), "{line}");
        }
        let (_, when) = moved("DUE:20261225T020000Z", "2026-12-30");
        assert_eq!((when.day.as_str(), when.zone), ("2026-12-31", Zone::Utc));
    }

    #[test]
    fn a_day_or_a_time_of_no_known_zone_stays_as_written() {
        assert_eq!(
            due("DUE;VALUE=DATE:20261224", GUAYAQUIL),
            at("2026-12-24", "")
        );
        assert_eq!(
            due("DUE:20261224T090500", GUAYAQUIL),
            at("2026-12-24", "09:05")
        );
        assert_eq!(
            due("DUE;TZID=My Office:20261224T090500", GUAYAQUIL),
            at("2026-12-24", "09:05")
        );
    }

    #[test]
    fn done_tasks_and_single_days_of_repeating_ones_are_not_shown() {
        let object = |uid: &str, line: &str| {
            format!("BEGIN:VTODO\r\nUID:{uid}\r\nSUMMARY: \u{202e}\r\n{line}\r\nEND:VTODO\r\n")
        };
        let (open, gone) = sort_out(
            &[
                object("open", "PRIORITY:1"),
                object("done", "STATUS:COMPLETED"),
                object("daily", "RRULE:FREQ=DAILY"),
                object("daily", "RECURRENCE-ID:20261224"),
                "junk".into(),
            ],
            &TimeZone::UTC,
        );
        let shown: Vec<_> = open
            .iter()
            .map(|task| (task.id.as_str(), task.title.as_str(), task.recurring))
            .collect();
        assert_eq!(
            shown,
            [("open", "Untitled", false), ("daily", "Untitled", true)]
        );
        assert_eq!(gone, ["done"]);
    }

    #[test]
    fn errors_are_told_by_their_code() {
        let quark = |of: &str, code: u32| {
            format!("org.gtk.GDBus.UnmappedGError.Quark._e_2d{of}client_2derror_2dquark.Code{code}")
        };
        assert_eq!(of_name(&quark("cal_2d", 1)), TaskError::Gone);
        assert_eq!(of_name(&quark("", 21)), TaskError::Conflict);
        assert_eq!(of_name(&quark("", 6)), TaskError::Offline);
        assert_eq!(of_name(&quark("", 8)), TaskError::ReadOnly);
        assert_eq!(of_name(&quark("", 4)), TaskError::SignedOut);
        // The other family's code of the same number is something else.
        assert_eq!(of_name(&quark("", 1)), TaskError::Failed);
        assert_eq!(of_name(&quark("", 2)), TaskError::Failed);
        assert_eq!(
            of_name("org.freedesktop.DBus.Error.NoReply"),
            TaskError::TimedOut
        );
    }
}

/// The follower against a pretend EDS on a private bus. Skipped where `dbus-daemon` is missing.
#[cfg(test)]
mod bus_tests {
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    use super::super::pretend::{
        Bus, VIEW, View, ViewSignals, calls, holding, object, private_bus, serve,
    };
    use super::*;

    /// A follower of the list, and all it says.
    struct Followed {
        news: UnboundedReceiver<Event>,
        stop: Option<oneshot::Sender<()>>,
        look: Arc<Notify>,
        accounts: latest::Sender<()>,
        task: tokio::task::JoinHandle<()>,
    }

    async fn follow_list(bus: &Bus, uid: &str) -> Followed {
        let (say, news) = unbounded_channel();
        let (stop, stopped) = oneshot::channel();
        let look = Arc::new(Notify::new());
        let (accounts, changed) = latest::channel(());
        let (isled, uid, looks) = (bus.connect().await, uid.to_owned(), look.clone());
        let task = tokio::spawn(async move {
            watch(
                isled,
                uid,
                move |event| drop(say.send(event)),
                looks,
                changed,
                stopped,
            )
            .await;
        });
        Followed {
            news,
            stop: Some(stop),
            look,
            accounts,
            task,
        }
    }

    impl Followed {
        /// The next thing said for which `wanted` gives something.
        async fn next<T>(&mut self, wanted: impl Fn(Event) -> Option<T>) -> T {
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    if let Some(found) = wanted(self.news.recv().await.unwrap()) {
                        return found;
                    }
                }
            })
            .await
            .expect("not said in time")
        }

        async fn state(&mut self, wanted: State) {
            self.next(|event| (event == Event::State(wanted)).then_some(()))
                .await;
        }

        async fn all(&mut self) -> Vec<String> {
            self.next(|event| match event {
                Event::All(tasks) => Some(tasks.into_iter().map(|task| task.title).collect()),
                _ => None,
            })
            .await
        }
    }

    #[test]
    fn no_reply_is_told_as_no_answer() {
        // The errors D-Bus itself defines come apart from EDS's own.
        let error = zbus::Error::from(zbus::fdo::Error::NoReply("gone".into()));
        assert!(matches!(TaskError::from(error), TaskError::TimedOut));
    }

    #[tokio::test]
    async fn a_list_is_followed_as_it_changes() {
        let bus = private_bus!();
        let server = holding(&["a", "b", "c"]);
        let eds = serve(&bus, &server).await;
        let mut list = follow_list(&bus, "home").await;
        // Whole, in one go, and only then ready.
        assert_eq!(list.all().await, ["a", "b", "c"]);
        list.state(State::Ready).await;
        assert_eq!(calls(&server, "GetView"), ["GetView (not (is-completed?))"]);

        let view = eds
            .object_server()
            .interface::<_, View>(VIEW)
            .await
            .unwrap();
        let emitter = view.signal_emitter();
        emitter
            .objects_added(vec![object("d", "New")])
            .await
            .unwrap();
        let titles =
            |tasks: Vec<Task>| tasks.into_iter().map(|task| task.title).collect::<Vec<_>>();
        let upsert = |event| match event {
            Event::Upsert(tasks) => Some(titles(tasks)),
            _ => None,
        };
        assert_eq!(list.next(upsert).await, ["New"]);
        emitter
            .objects_modified(vec![object("a", "Renamed")])
            .await
            .unwrap();
        assert_eq!(list.next(upsert).await, ["Renamed"]);
        // One day of a repeating task goes by the uid and that day: the task stays.
        emitter
            .objects_removed(vec!["b\n20261224".into(), "c".into()])
            .await
            .unwrap();
        let removed = |event| match event {
            Event::Remove(ids) => Some(ids),
            _ => None,
        };
        assert_eq!(list.next(removed).await, ["c"]);
    }

    #[tokio::test]
    async fn stopping_lets_go_of_the_list() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        let _eds = serve(&bus, &server).await;
        let mut list = follow_list(&bus, "home").await;
        list.state(State::Ready).await;
        list.look.notify_one();
        for _ in 0..50 {
            if !calls(&server, "Refresh").is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(calls(&server, "Refresh").len(), 1);
        drop(list.stop.take());
        tokio::time::timeout(Duration::from_secs(5), &mut list.task)
            .await
            .unwrap()
            .unwrap();
        for call in ["Stop", "Dispose", "Close"] {
            assert_eq!(calls(&server, call).len(), 1, "{call}");
        }
    }

    #[tokio::test]
    async fn a_restarted_eds_is_followed_again() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        let eds = serve(&bus, &server).await;
        let mut list = follow_list(&bus, "home").await;
        assert_eq!(list.all().await, ["a"]);
        eds.close().await.unwrap();
        list.state(State::Unavailable).await;
        let server = holding(&["b"]);
        let _eds = serve(&bus, &server).await;
        assert_eq!(list.all().await, ["b"]);
        list.state(State::Ready).await;
    }

    #[tokio::test]
    async fn a_list_that_only_reads_says_so_and_refuses_changes() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        server.lock().unwrap().read_only = true;
        let _eds = serve(&bus, &server).await;
        let mut list = follow_list(&bus, "home").await;
        let can = list
            .next(|event| {
                if let Event::Can(can) = event {
                    Some(can)
                } else {
                    None
                }
            })
            .await;
        assert_eq!(can, Can::default());
        // Asked anyway, isled itself refuses.
        let isled = bus.connect().await;
        assert_eq!(
            set_done(&isled, "home", "a", true).await,
            Err(TaskError::ReadOnly)
        );
        assert!(calls(&server, "Modify").is_empty());
    }

    #[tokio::test]
    async fn an_account_to_sign_in_to_again_is_told_from_no_network() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        server.lock().unwrap().offline = true;
        let _eds = serve(&bus, &server).await;
        let mut list = follow_list(&bus, "home").await;
        list.state(State::SignedOut).await;
    }

    #[tokio::test]
    async fn an_account_signed_out_is_told_though_the_network_is_there() {
        let bus = private_bus!();
        let server = holding(&["Kept"]);
        let _eds = serve(&bus, &server).await;
        let mut followed = follow_list(&bus, "home").await;
        followed.state(State::Ready).await;
        server.lock().unwrap().signed_out = true;
        followed.accounts.send_replace(());
        followed.state(State::SignedOut).await;
        server.lock().unwrap().signed_out = false;
        followed.accounts.send_replace(());
        followed.state(State::Ready).await;
    }

    #[tokio::test]
    async fn a_view_that_cannot_start_is_no_endless_loading_and_is_tried_again() {
        let bus = private_bus!();
        let server = holding(&["Late"]);
        server.lock().unwrap().no_start = true;
        let _eds = serve(&bus, &server).await;
        let mut followed = follow_list(&bus, "home").await;
        followed.state(State::Unavailable).await;
        server.lock().unwrap().no_start = false;
        assert_eq!(followed.all().await, ["Late"]);
        followed.state(State::Ready).await;
    }

    #[tokio::test]
    async fn a_view_that_ends_with_an_error_is_not_taken_for_all_there_is() {
        let bus = private_bus!();
        let server = holding(&["Half"]);
        server.lock().unwrap().half = true;
        let _eds = serve(&bus, &server).await;
        let mut followed = follow_list(&bus, "home").await;
        followed.state(State::Unavailable).await;
        server.lock().unwrap().half = false;
        assert_eq!(followed.all().await, ["Half"]);
    }

    #[tokio::test]
    async fn a_list_that_went_offline_refuses_changes_instead_of_queueing_them() {
        let bus = private_bus!();
        let server = holding(&["Kept"]);
        server.lock().unwrap().offline = true;
        let _eds = serve(&bus, &server).await;
        let client = bus.connect().await;
        assert!(matches!(
            remove(&client, "home", "Kept").await,
            Err(TaskError::Offline)
        ));
        assert!(calls(&server, "RemoveObjects").is_empty());
    }

    #[test]
    fn a_zone_is_looked_for_by_its_last_parts_only() {
        assert!(known_zone("/their.site/2026/Europe/Madrid").is_some());
        assert!(known_zone(&"a/".repeat(100_000)).is_none());
        assert!(known_zone(&format!("{}Europe/Madrid", "x/".repeat(1000))).is_none());
    }

    #[test]
    fn an_id_that_could_pass_for_one_day_of_another_task_is_passed_over() {
        let object = "BEGIN:VTODO\r\nUID:a\\n20261224\r\nSUMMARY:x\r\nEND:VTODO\r\n";
        assert!(sort_out(&[object.into()], &TimeZone::UTC).0.is_empty());
    }

    #[tokio::test]
    async fn a_list_signed_out_is_tried_again_only_once_its_account_is_back() {
        let bus = private_bus!();
        let server = holding(&["Back"]);
        {
            let mut server = server.lock().unwrap();
            (server.no_start, server.signed_out) = (true, true);
        }
        let _eds = serve(&bus, &server).await;
        let mut followed = follow_list(&bus, "home").await;
        followed.state(State::SignedOut).await;
        // Other accounts' changes are none of its own.
        followed.accounts.send_replace(());
        tokio::time::sleep(FIRST_WAIT + Duration::from_millis(300)).await;
        assert_eq!(calls(&server, "OpenTaskList").len(), 1);
        {
            let mut server = server.lock().unwrap();
            (server.no_start, server.signed_out) = (false, false);
        }
        followed.accounts.send_replace(());
        assert_eq!(followed.all().await, ["Back"]);
    }

    #[tokio::test]
    async fn changes_reach_the_list_keeping_what_isle_does_not_know() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        let _eds = serve(&bus, &server).await;
        let isled = bus.connect().await;
        set_done(&isled, "home", "a", true).await.unwrap();
        rename(&isled, "home", "a", "Other; name").await.unwrap();
        let sent = calls(&server, "Modify");
        // Alone, for that one task, failing on a conflict.
        assert!(
            sent[0].starts_with("Modify this 17 BEGIN:VTODO\r\n"),
            "{}",
            sent[0]
        );
        assert!(sent[0].contains("X-OWN:kept") && sent[0].contains("STATUS:COMPLETED"));
        assert!(sent[1].contains("SUMMARY:Other\\; name\r\n"));
        remove(&isled, "home", "a").await.unwrap();
        assert_eq!(calls(&server, "Remove"), ["Remove this a"]);
        add(&isled, "home", "Buy milk", Some("2026-12-31"))
            .await
            .unwrap();
        let made = &calls(&server, "Create")[0];
        assert!(
            made.contains("SUMMARY:Buy milk\r\nDUE;VALUE=DATE:20261231\r\n"),
            "{made}"
        );
        // Each let go of what it opened.
        assert_eq!(calls(&server, "Close").len(), 4);
    }

    #[tokio::test]
    async fn refusals_say_why() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        server.lock().unwrap().objects.push((
            "daily".into(),
            object("daily", "x").replace("X-OWN:kept", "RRULE:FREQ=DAILY"),
        ));
        let _eds = serve(&bus, &server).await;
        let isled = bus.connect().await;
        for change in [
            set_done(&isled, "home", "daily", true).await,
            remove(&isled, "home", "daily").await,
        ] {
            assert_eq!(change, Err(TaskError::Repeats));
        }
        server.lock().unwrap().fails = Some("conflict");
        assert_eq!(
            set_done(&isled, "home", "a", true).await,
            Err(TaskError::Conflict)
        );
        server.lock().unwrap().fails = Some("denied");
        assert_eq!(
            set_done(&isled, "home", "a", true).await,
            Err(TaskError::ReadOnly)
        );
        assert_eq!(
            add(&isled, "unknown", "x", None).await,
            Err(TaskError::Gone)
        );
    }

    #[tokio::test]
    async fn a_new_task_with_no_answer_is_sent_once_and_left_unsure() {
        let bus = private_bus!();
        let server = holding(&[]);
        server.lock().unwrap().hangs = true;
        let _eds = serve(&bus, &server).await;
        let isled = bus.connect().await;
        // A shorter wait than the real one: the same path.
        let added = add_within(&isled, "home", "x", None, Duration::from_millis(300)).await;
        assert_eq!(added, Err(TaskError::Unsure));
        assert_eq!(calls(&server, "Create").len(), 1);
    }

    #[tokio::test]
    async fn one_eds_went_away_with_is_left_unsure() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        server.lock().unwrap().fails = Some("no reply");
        let _eds = serve(&bus, &server).await;
        let isled = bus.connect().await;
        let added = add(&isled, "home", "x", None).await;
        assert_eq!(added, Err(TaskError::Unsure));
        let removed = remove(&isled, "home", "a").await;
        assert_eq!(removed, Err(TaskError::Unsure));
    }

    #[tokio::test]
    async fn none_is_sent_without_knowing_that_its_server_is_there() {
        let bus = private_bus!();
        let server = holding(&[]);
        server.lock().unwrap().fails = Some("online");
        let _eds = serve(&bus, &server).await;
        let isled = bus.connect().await;
        assert!(add(&isled, "home", "x", None).await.is_err());
        assert!(calls(&server, "Create").is_empty());
    }

    /// The desktop's own lists, only read, told by numbers alone:
    /// `cargo test -p isle-daemon real_lists -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "reads the desktop's own task lists"]
    async fn real_lists_are_followed() {
        let bus = Connection::session().await.unwrap();
        for (at, (target, calendar)) in task_lists(&bus).await.unwrap().iter().enumerate() {
            let (say, mut news) = unbounded_channel();
            let (stop, stopped) = oneshot::channel();
            let (uid, own) = (target.uid.clone(), bus.clone());
            let started = std::time::Instant::now();
            let task = tokio::spawn(async move {
                watch(
                    own,
                    uid,
                    move |event| drop(say.send(event)),
                    Arc::default(),
                    latest::channel(()).1,
                    stopped,
                )
                .await;
            });
            let (mut can, mut tasks) = (None, None);
            let state = loop {
                let event = tokio::time::timeout(Duration::from_secs(8), news.recv()).await;
                match event.expect("silent").unwrap() {
                    Event::Can(now) => can = Some(now.add),
                    Event::All(all) => tasks = Some(all),
                    Event::State(state) => break state,
                    Event::Upsert(_) | Event::Remove(_) => {}
                }
            };
            let took = started.elapsed().as_millis();
            // Opened and closed again beside the follower, which must not notice.
            let worth = worth(&bus, target, *calendar)
                .await
                .is_ok_and(|worth| worth);
            assert!(news.try_recv().is_err());
            drop(stop);
            tokio::time::timeout(Duration::from_secs(5), task)
                .await
                .unwrap()
                .unwrap();
            let tasks = tasks.unwrap_or_default();
            println!(
                "list {at}: {state:?} editable {can:?} worth {worth} open {} dated {} timed {} in {took} ms",
                tasks.len(),
                tasks.iter().filter(|task| task.due.is_some()).count(),
                tasks
                    .iter()
                    .filter(|task| task.due.as_ref().is_some_and(|due| due.time.is_some()))
                    .count(),
            );
        }
    }
}
