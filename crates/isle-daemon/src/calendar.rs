// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use isle_core::calendar::{AddError, Calendar, Event, Parsed, Send, format_time, parse};
use jiff::civil::Date;
use jiff::tz::{AmbiguousOffset, TimeZone};
use jiff::{Timestamp, ToSpan};
use log::warn;
use tokio::sync::Notify;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{fdo, interface};

use crate::clock::today;
use crate::eds;
use crate::meeting::MeetingLinks;
use crate::store::Store;

/// Longest calendar or event id `MeetingLink` and `AddTo` take.
const MAX_UID: usize = 1024;
/// `AddTo`'s name for Isle's own calendar.
const OWN: &str = "isle";
/// `AddTo` answers within this, inside the extension's 25 s for a D-Bus call: one that gave up first
/// would leave the event to be added again.
const ADD_WITHIN: std::time::Duration = std::time::Duration::from_secs(20);
/// Events kept here while their calendar was out of reach are tried again this often.
const SEND_EVERY: std::time::Duration = std::time::Duration::from_secs(30);
/// A calendar in reach that turns an event down this many times running keeps it here for good.
const MAX_REFUSALS: u32 = 10;
/// Longest reminder `SetAlertMinutes` takes: a day.
const MAX_ALERT_MINUTES: u32 = 24 * 60;
/// An event's properties that make it repeat, or make it one day of a repeating one.
const REPEATS: [&str; 5] = ["RRULE", "RDATE", "EXRULE", "EXDATE", "RECURRENCE-ID"];

/// The D-Bus calendar: Isle's own events, saved to disk, plus meeting links of desktop events.
pub struct CalendarService {
    /// Under a lock of its own, held for a moment: zbus's lock on the service is only ever read, so a
    /// slow `AddTo` never holds up the rest (the preview of a line typed, a ×).
    calendar: Mutex<Calendar>,
    store: Store<Calendar>,
    links: MeetingLinks,
    /// Told when an event starts waiting for its calendar: `send_waiting` sleeps on it while none waits.
    waiting: Arc<Notify>,
    /// Minutes before its start an event sent to a desktop calendar reminds (its VALARM), as the extension's
    /// event alerts say: 0 at the start, -1 for none.
    alert_minutes: AtomicI32,
    /// Serializes desktop edits and deletions from the initial read through the write.
    desktop_change: tokio::sync::Mutex<()>,
}

impl CalendarService {
    /// Loads the saved events, dropping past ones.
    pub fn load() -> Self {
        let mut store = Store::new("calendar");
        let mut calendar: Calendar = store.load();
        if calendar.forget_old(&today()) {
            store.save(&calendar);
        }
        Self {
            calendar: Mutex::new(calendar),
            store,
            links: MeetingLinks::default(),
            waiting: Arc::default(),
            alert_minutes: AtomicI32::new(-1),
            desktop_change: tokio::sync::Mutex::default(),
        }
    }

    /// The reminder written into events sent to desktop calendars, in minutes before the start; `None` for none.
    fn alert_minutes(&self) -> Option<u32> {
        u32::try_from(self.alert_minutes.load(Ordering::Relaxed)).ok()
    }

    /// The events, for the assistant and the agenda; let go of before any wait.
    pub fn calendar(&self) -> MutexGuard<'_, Calendar> {
        self.calendar.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Saves the events and tells the extension they changed.
    async fn changed(&self, emitter: &SignalEmitter<'_>) -> zbus::Result<()> {
        self.store.save(&self.calendar());
        self.events_changed(emitter).await
    }

    /// Adds an event, waiting to be sent where `send` says, if anywhere.
    async fn keep(
        &self,
        date: &str,
        parsed: Parsed,
        send: Option<Send>,
        emitter: &SignalEmitter<'_>,
    ) -> fdo::Result<u64> {
        let id = {
            let mut calendar = self.calendar();
            let waits = send.is_some();
            let id = add_kept(&mut calendar, date, parsed, send, &today())?;
            if waits {
                self.waiting.notify_one();
            }
            id
        };
        self.changed(emitter).await?;
        Ok(id)
    }

    /// Adds an event to `calendar`, as `AddTo` says.
    async fn place_event(
        &self,
        calendar: &str,
        date: &str,
        parsed: Parsed,
        connection: &zbus::Connection,
        emitter: &SignalEmitter<'_>,
    ) -> fdo::Result<String> {
        if calendar == OWN {
            self.keep(date, parsed, None, emitter).await?;
            return Ok(String::new());
        }
        if calendar.len() > MAX_UID {
            return Err(fdo::Error::InvalidArgs("no such calendar".into()));
        }
        let day = Date::strptime("%Y-%m-%d", date)
            .map_err(|_| fdo::Error::InvalidArgs(format!("`{date}` is not a date (YYYY-MM-DD)")))?;
        // One iCalendar uid for every calendar tried, and every later try: it never lands twice.
        let uid = new_uid(Timestamp::now());
        // None for a time that day doesn't have (a daylight saving gap): kept in Isle's own.
        let ical = ical_event(
            day,
            &parsed,
            &crate::clock::zone(),
            Timestamp::now(),
            &uid,
            self.alert_minutes(),
        );
        // How far it got, for when time runs out mid-way.
        let progress = Mutex::new(Progress::default());
        let progress = || progress.lock().unwrap_or_else(PoisonError::into_inner);
        // Where it went, or the first calendar out of reach (where it waits to go), if any.
        let attempt = async {
            // Not waiting on whether each is read only: the one picked is tried, and turns it down if so;
            // among the rest, one already known to (a holiday calendar) is passed over.
            let mut targets = eds::accounts_calendars(connection)
                .await
                .unwrap_or_default();
            if let Some(picked) = targets.iter().position(|target| target.uid == calendar) {
                targets = vec![targets.swap_remove(picked)];
            } else {
                targets.retain(|target| !eds::known_read_only(&target.uid));
            }
            let Some(ical) = ical.as_deref() else {
                return Err(None);
            };
            place(&targets, |target| {
                let target = target.clone();
                async move {
                    {
                        let mut now = progress();
                        now.trying = Some(target.uid.clone());
                        now.sending = false;
                    }
                    let sending = || progress().sending = true;
                    let created = eds::create_event(connection, &target, ical, sending).await;
                    let mut now = progress();
                    if !matches!(created, eds::Created::Yes | eds::Created::Unsure) {
                        now.trying = None;
                    }
                    if matches!(created, eds::Created::Offline) {
                        now.out_of_reach.get_or_insert_with(|| target.uid.clone());
                    }
                    created
                }
            })
            .await
        };
        let send = match tokio::time::timeout(ADD_WITHIN, attempt).await {
            Ok(Ok(uid)) => return Ok(uid),
            Ok(Err(out_of_reach)) => out_of_reach.map(|calendar| Send { calendar, uid }),
            Err(_) => match out_of_time(std::mem::take(&mut *progress()), uid) {
                Ok(calendar) => return Ok(calendar),
                Err(send) => send,
            },
        };
        self.keep(date, parsed, send, emitter).await?;
        Ok(String::new())
    }
}

/// Adds an event to Isle's own, and forgets the old ones; an error when that takes the new one too, rather than an
/// id of nothing.
fn add_kept(
    calendar: &mut Calendar,
    date: &str,
    parsed: Parsed,
    send: Option<Send>,
    today: &str,
) -> fdo::Result<u64> {
    let id = calendar
        .add_parsed(date, parsed)
        .map_err(|error| invalid_event(error, date))?;
    calendar.set_send(id, send);
    calendar.forget_old(today);
    if !calendar.events().iter().any(|event| event.id == id) {
        return Err(fdo::Error::InvalidArgs(format!(
            "`{date}` is too long ago to keep an event"
        )));
    }
    Ok(id)
}

/// Why an event's details were turned down, in isled's words.
fn invalid_event(error: AddError, date: &str) -> fdo::Error {
    fdo::Error::InvalidArgs(match error {
        AddError::BadDate => format!("`{date}` is not a date (YYYY-MM-DD)"),
        AddError::NoTitle => "an event needs a title".into(),
        AddError::BadTime => "use HH:MM and put the end after the start".into(),
    })
}

#[interface(name = "io.github.zickrian.isle.Calendar1")]
impl CalendarService {
    /// Adds an event on `date` ("YYYY-MM-DD") from a line of text such as
    /// "Lunch 12:30" or "Standup 9:00-9:15"; returns its id.
    async fn add(
        &self,
        date: &str,
        text: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<u64> {
        let parsed = parse(text).ok_or_else(|| invalid_event(AddError::NoTitle, date))?;
        self.keep(date, parsed, None, &emitter).await
    }

    /// Adds an event to `calendar` ("isle" for Isle's own, "" for the first that takes it), else keeps it in
    /// Isle's own, waiting to be sent if its calendar is out of reach. Returns the calendar's uid, or "".
    async fn add_to(
        &self,
        calendar: &str,
        date: &str,
        text: &str,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<String> {
        let parsed = parse(text).ok_or_else(|| invalid_event(AddError::NoTitle, date))?;
        self.place_event(calendar, date, parsed, connection, &emitter)
            .await
    }

    /// As `AddTo`, the title and times given apart (the Calendar page's time picker): `start` and `end`
    /// "HH:MM" or "" (no start: all day), the title kept whole, times in it too.
    // A D-Bus method: its arguments are the interface's.
    #[allow(clippy::too_many_arguments)]
    async fn add_details(
        &self,
        calendar: &str,
        date: &str,
        title: &str,
        start: &str,
        end: &str,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<String> {
        let parsed =
            Parsed::from_fields(title, start, end).map_err(|error| invalid_event(error, date))?;
        self.place_event(calendar, date, parsed, connection, &emitter)
            .await
    }

    /// Changes one of Isle's own events, keeping its id; arguments as `AddDetails`. Not one waiting to be
    /// sent: it goes as it was added.
    async fn update(
        &self,
        id: u64,
        date: &str,
        title: &str,
        start: &str,
        end: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let parsed =
            Parsed::from_fields(title, start, end).map_err(|error| invalid_event(error, date))?;
        if !self
            .calendar()
            .update(id, date, parsed)
            .map_err(|error| invalid_event(error, date))?
        {
            return Err(fdo::Error::InvalidArgs(
                "the event is gone or waiting to be sent".into(),
            ));
        }
        Ok(self.changed(&emitter).await?)
    }

    /// Changes a desktop calendar's event through Evolution Data Server: its title, and with a `date` its
    /// day and times ("" keeps them); everything else it holds stays (see `edit_ical`).
    // A D-Bus method: its arguments are the interface's.
    #[allow(clippy::too_many_arguments)]
    async fn edit_desktop(
        &self,
        source: &str,
        uid: &str,
        title: &str,
        date: &str,
        start: &str,
        end: &str,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> fdo::Result<()> {
        validate_desktop_ids(source, uid)?;
        let parsed =
            Parsed::from_fields(title, start, end).map_err(|error| invalid_event(error, date))?;
        let schedule = if date.is_empty() {
            None
        } else {
            let day = Date::strptime("%Y-%m-%d", date)
                .map_err(|_| invalid_event(AddError::BadDate, date))?;
            Some(
                ical_schedule(day, &parsed, &crate::clock::zone()).ok_or_else(|| {
                    fdo::Error::InvalidArgs("that time doesn't exist that day".into())
                })?,
            )
        };
        let _change = self.desktop_change.lock().await;
        eds::change_event(connection, source, uid, |object| {
            edit_ical(object, &parsed.title, schedule.as_deref(), Timestamp::now()).map(Some)
        })
        .await
        .map_err(|err| {
            fdo::Error::Failed(match err {
                // The calendar's service waited on its account (a sign-in it needs again, say).
                zbus::Error::Failure(words) if words == "timed out" => {
                    "the calendar didn't answer · check Online Accounts".into()
                }
                // isled's own words: a repeating event, a calendar that only reads.
                zbus::Error::Failure(words) => words,
                err => {
                    warn!("could not change event {uid} in calendar {source}: {err}");
                    "couldn't save · check the calendar's access".into()
                }
            })
        })
    }

    /// Removes a non-repeating event from its writable desktop calendar.
    async fn remove_desktop(
        &self,
        source: &str,
        uid: &str,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> fdo::Result<()> {
        validate_desktop_ids(source, uid)?;
        let _change = self.desktop_change.lock().await;
        eds::change_event(connection, source, uid, |object| {
            validate_removal(object)?;
            Ok(None)
        })
        .await
        .map_err(|err| {
            fdo::Error::Failed(match err {
                // The calendar's service waited on its account (a sign-in it needs again, say).
                zbus::Error::Failure(words) if words == "timed out" => {
                    "the calendar didn't answer · check Online Accounts".into()
                }
                zbus::Error::Failure(words) => words,
                err => {
                    warn!("could not remove event {uid} from calendar {source}: {err}");
                    "couldn't delete · check the calendar's access".into()
                }
            })
        })
    }

    /// How many minutes before its start an event sent to a desktop calendar reminds (a phone syncing the account
    /// reminds then too): 0 as it starts, -1 for none. Not kept: the extension says it again whenever isled appears.
    fn set_alert_minutes(&self, minutes: i32) -> fdo::Result<()> {
        if minutes < -1 || minutes.unsigned_abs() > MAX_ALERT_MINUTES {
            return Err(fdo::Error::InvalidArgs(format!(
                "-1 for none, else at most {MAX_ALERT_MINUTES} minutes"
            )));
        }
        self.alert_minutes.store(minutes, Ordering::Relaxed);
        Ok(())
    }

    /// JSON `[{uid, name, account, color}]` of the calendars that take new events, by account and name.
    /// Fails while Evolution Data Server can't be asked, so that is never taken for no accounts.
    async fn calendars(
        &self,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> fdo::Result<String> {
        let found = eds::calendars(connection)
            .await
            .ok_or_else(|| fdo::Error::Failed("Evolution Data Server can't be asked yet".into()))?;
        Ok(serde_json::to_string(&found).unwrap_or_else(|_| "[]".into()))
    }

    /// JSON object of every desktop calendar's colour ("#rrggbb") by uid, read only ones too.
    async fn colors(&self, #[zbus(connection)] connection: &zbus::Connection) -> String {
        serde_json::to_string(&eds::colors(connection).await).unwrap_or_else(|_| "{}".into())
    }

    /// How `Add` reads a line of text, without adding it: JSON `{title, start, end}`, times as "HH:MM" or
    /// null (all day; no end). Fails when no title is left.
    fn parse(&self, text: &str) -> fdo::Result<String> {
        let parsed =
            parse(text).ok_or_else(|| fdo::Error::InvalidArgs("an event needs a title".into()))?;
        Ok(serde_json::json!({
            "title": parsed.title,
            "start": parsed.start.map(format_time),
            "end": parsed.end.map(format_time),
        })
        .to_string())
    }

    /// Deletes one of Isle's own events.
    async fn remove(
        &self,
        id: u64,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let send = {
            let mut calendar = self.calendar();
            let send = (calendar.events().iter())
                .find(|event| event.id == id)
                .and_then(|event| event.send.clone());
            if !calendar.remove(id) {
                return Err(fdo::Error::InvalidArgs(format!("no event with id {id}")));
            }
            send
        };
        // One waiting to be sent may have got there on a try that had no word back: out of there too.
        if let Some(to) = send {
            let bus = connection.clone();
            tokio::spawn(async move { eds::remove_event(&bus, &to.calendar, &to.uid).await });
        }
        Ok(self.changed(&emitter).await?)
    }

    /// The meeting link (Meet, Zoom, Teams, Webex) of a desktop calendar's event, or "".
    /// Calls here wait for a lookup in Evolution Data Server, at most a few seconds.
    async fn meeting_link(
        &self,
        source_uid: &str,
        event_uid: &str,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> fdo::Result<String> {
        let fits = |uid: &str| !uid.is_empty() && uid.len() <= MAX_UID;
        if !fits(source_uid) || !fits(event_uid) {
            return Err(fdo::Error::InvalidArgs(
                "a calendar and an event id are needed".into(),
            ));
        }
        Ok(self.links.get(connection, source_uid, event_uid).await)
    }

    /// JSON array of `Event`, by day and start time.
    #[zbus(property)]
    fn events(&self) -> String {
        serde_json::to_string(self.calendar().events()).unwrap_or_default()
    }
}

/// How far `AddTo` got: the calendar being sent to, whether its server has the event in hand, and the
/// first calendar found out of reach.
#[derive(Default)]
struct Progress {
    trying: Option<String>,
    sending: bool,
    out_of_reach: Option<String>,
}

/// Where event `uid` goes when `AddTo` runs out of time: the calendar whose server had it in hand, or else
/// (the error) Isle's own, waiting for the calendar it was going to or found out of reach.
fn out_of_time(progress: Progress, uid: String) -> Result<String, Option<Send>> {
    match progress.trying {
        Some(calendar) if progress.sending => Ok(calendar),
        trying => Err(trying
            .or(progress.out_of_reach)
            .map(|calendar| Send { calendar, uid })),
    }
}

/// Every [`SEND_EVERY`] while any wait, sends the events waiting for their calendar, with their first uid so
/// none lands twice; one that got there leaves Isle's own, one whose calendar went or keeps refusing stays.
pub async fn send_waiting(own: InterfaceRef<CalendarService>, bus: zbus::Connection) {
    let mut refusals: HashMap<u64, u32> = HashMap::new();
    let wake = own.get().await.waiting.clone();
    loop {
        // No timer while none waits: the first to start waiting wakes this.
        if own.get().await.calendar().waiting().next().is_none() {
            wake.notified().await;
        }
        tokio::time::sleep(SEND_EVERY).await;
        let (waiting, alert): (Vec<Event>, Option<u32>) = {
            let service = own.get().await;
            let waiting = service.calendar().waiting().cloned().collect();
            (waiting, service.alert_minutes())
        };
        if waiting.is_empty() {
            continue;
        }
        // Evolution Data Server not there (yet): no word on any calendar. One read only (not just
        // seeming so while signing in) turns each try down, until it stays in Isle's own.
        let Some(targets) = eds::accounts_calendars(&bus).await else {
            continue;
        };
        let send = |target: &eds::Target, ical: String| {
            let (bus, target) = (bus.clone(), target.clone());
            async move { eds::create_event(&bus, &target, &ical, || ()).await }
        };
        for (id, sent) in send_round(&waiting, &targets, alert, &mut refusals, send).await {
            let emitter = own.signal_emitter().clone();
            let service = own.get().await;
            let there = {
                let mut calendar = service.calendar();
                if sent {
                    calendar.remove(id)
                } else {
                    calendar.set_send(id, None)
                }
            };
            if there && let Err(err) = service.changed(&emitter).await {
                warn!("could not save the calendar: {err}");
            }
            drop(service);
            // Deleted in Isle while it went: out of its calendar too.
            let sent_to = waiting.iter().find(|event| event.id == id);
            if sent
                && !there
                && let Some(to) = sent_to.and_then(|event| event.send.as_ref())
            {
                eds::remove_event(&bus, &to.calendar, &to.uid).await;
            }
        }
    }
}

/// Sends an event to `targets` in turn with `send`, until one has it: that one's uid, or else (as the
/// error) the first one out of reach, where it is to wait to go, if any.
async fn place<F, Fut>(targets: &[eds::Target], mut send: F) -> Result<String, Option<String>>
where
    F: FnMut(&eds::Target) -> Fut,
    Fut: Future<Output = eds::Created>,
{
    let mut out_of_reach = None;
    for target in targets {
        match send(target).await {
            eds::Created::Yes | eds::Created::Unsure => return Ok(target.uid.clone()),
            eds::Created::Offline => {
                out_of_reach.get_or_insert_with(|| target.uid.clone());
            }
            // Read only, signed out: the next, or Isle's own.
            eds::Created::No(err) => {
                warn!("could not add the event to calendar {}: {err}", target.uid)
            }
        }
    }
    Err(out_of_reach)
}

/// One round of sending `waiting`: each settled event's id and whether it got there, or stays for good
/// (its calendar gone, or refused `MAX_REFUSALS` times running); the rest wait for the next round.
async fn send_round<F, Fut>(
    waiting: &[Event],
    targets: &[eds::Target],
    alert: Option<u32>,
    refusals: &mut HashMap<u64, u32>,
    mut send: F,
) -> Vec<(u64, bool)>
where
    F: FnMut(&eds::Target, String) -> Fut,
    Fut: Future<Output = eds::Created>,
{
    let mut settled = Vec::new();
    for event in waiting {
        let Some(to) = &event.send else {
            continue;
        };
        let sent = match targets.iter().find(|target| target.uid == to.calendar) {
            // Its account removed, or the calendar read only now.
            None => Some(false),
            Some(target) => match ical_of(event, &to.uid, alert) {
                None => Some(false),
                Some(ical) => match send(target, ical).await {
                    eds::Created::Yes => Some(true),
                    // Its uid makes the next try say whether it got there.
                    eds::Created::Offline | eds::Created::Unsure => None,
                    eds::Created::No(err) => {
                        warn!("could not send event {} to {}: {err}", event.id, target.uid);
                        let refused = refusals.entry(event.id).or_default();
                        *refused += 1;
                        (*refused >= MAX_REFUSALS).then_some(false)
                    }
                },
            },
        };
        if let Some(sent) = sent {
            refusals.remove(&event.id);
            settled.push((event.id, sent));
        }
    }
    settled
}

/// A new event's iCalendar uid.
fn new_uid(now: Timestamp) -> String {
    format!("isle-{}-{}", now.as_nanosecond(), std::process::id())
}

/// One of Isle's own events as iCalendar with `uid`, as `ical_event` makes it from its line of text.
fn ical_of(event: &Event, uid: &str, alert: Option<u32>) -> Option<String> {
    let day = Date::strptime("%Y-%m-%d", &event.date).ok()?;
    let minutes = |time: &String| {
        let (hours, minutes) = time.split_once(':')?;
        Some(hours.parse::<u32>().ok()? * 60 + minutes.parse::<u32>().ok()?)
    };
    let parsed = Parsed {
        title: event.title.clone(),
        start: event.start.as_ref().and_then(minutes),
        end: event.end.as_ref().and_then(minutes),
    };
    ical_event(
        day,
        &parsed,
        &crate::clock::zone(),
        Timestamp::now(),
        uid,
        alert,
    )
}

/// An event as iCalendar for a desktop calendar: all day, or from its start in `zone` to its end (an hour on without
/// one), in UTC; one with a time reminds `alert` minutes before it (0: as it starts).
fn ical_event(
    day: Date,
    event: &Parsed,
    zone: &TimeZone,
    now: Timestamp,
    uid: &str,
    alert: Option<u32>,
) -> Option<String> {
    let when = ical_schedule(day, event, zone)?;
    // An all-day event has no start to remind before.
    let trigger = match alert.filter(|_| event.start.is_some()) {
        None => None,
        Some(0) => Some("PT0S".to_owned()),
        Some(minutes) => Some(format!("-PT{minutes}M")),
    };
    let reminder = trigger.map_or_else(String::new, |trigger| {
        format!(
            "BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:{trigger}\r\nDESCRIPTION:{}\r\nEND:VALARM\r\n",
            escape(&event.title)
        )
    });
    Some(format!(
        "BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:{}\r\n{when}\r\nSUMMARY:{}\r\n{reminder}END:VEVENT\r\n",
        now.strftime("%Y%m%dT%H%M%SZ"),
        escape(&event.title)
    ))
}

/// When `event` on `day` takes place, as iCalendar's DTSTART and DTEND lines (see `ical_event`).
fn ical_schedule(day: Date, event: &Parsed, zone: &TimeZone) -> Option<String> {
    let stamp = |at: Timestamp| at.strftime("%Y%m%dT%H%M%SZ").to_string();
    let at = |minutes: u32| {
        let hour = i8::try_from(minutes / 60).ok()?;
        let minute = i8::try_from(minutes % 60).ok()?;
        let local = day.at(hour, minute, 0, 0);
        let ambiguous = zone.to_ambiguous_timestamp(local);
        // A time skipped by a daylight saving change doesn't exist; one made ambiguous takes the earlier.
        if matches!(ambiguous.offset(), AmbiguousOffset::Gap { .. }) {
            return None;
        }
        ambiguous.earlier().ok()
    };
    Some(match event.start {
        Some(start) => {
            let from = at(start)?;
            let to = event
                .end
                .and_then(at)
                .or_else(|| from.checked_add(1.hour()).ok())?;
            format!("DTSTART:{}\r\nDTEND:{}", stamp(from), stamp(to))
        }
        None => format!(
            "DTSTART;VALUE=DATE:{}\r\nDTEND;VALUE=DATE:{}",
            day.strftime("%Y%m%d"),
            day.tomorrow().ok()?.strftime("%Y%m%d")
        ),
    })
}

fn validate_desktop_ids(source: &str, uid: &str) -> fdo::Result<()> {
    if [source, uid]
        .iter()
        .any(|id| id.is_empty() || id.len() > MAX_UID)
    {
        return Err(fdo::Error::InvalidArgs(
            "a calendar and an event id are needed".into(),
        ));
    }
    Ok(())
}

fn validate_removal(object: &str) -> zbus::Result<()> {
    // Unfold content lines so a folded recurrence property is checked too.
    let unfolded = object
        .replace("\r\n ", "")
        .replace("\r\n\t", "")
        .replace("\n ", "")
        .replace("\n\t", "");
    let mut starts = 0;
    let mut ends = 0;
    // The parts the line is in, innermost last: only the event's own properties say it repeats (its time zone's
    // rules for summer time have an RRULE too).
    let mut parts: Vec<String> = Vec::new();
    for line in unfolded.lines() {
        let (name, value) = line.split_once(':').unwrap_or((line, ""));
        let property = name.split(';').next().unwrap_or_default();
        if property.eq_ignore_ascii_case("BEGIN") {
            parts.push(value.trim().to_ascii_uppercase());
        } else if property.eq_ignore_ascii_case("END") {
            parts.pop();
        }
        if parts.last().is_some_and(|part| part == "VEVENT")
            && REPEATS
                .iter()
                .any(|name| property.eq_ignore_ascii_case(name))
        {
            return Err(zbus::Error::Failure(
                "delete a repeating event in your calendar app".into(),
            ));
        }
        starts += usize::from(line.eq_ignore_ascii_case("BEGIN:VEVENT"));
        ends += usize::from(line.eq_ignore_ascii_case("END:VEVENT"));
    }
    if starts != 1 || ends != 1 {
        return Err(zbus::Error::Failure(
            "the calendar sent back no single event".into(),
        ));
    }
    Ok(())
}

/// `object` (a desktop calendar's VEVENT) with `title`, and with `schedule` its new times; everything else it holds
/// stays (attendees, meeting links, reminders, a server's own properties).
fn edit_ical(
    object: &str,
    title: &str,
    schedule: Option<&str>,
    now: Timestamp,
) -> zbus::Result<String> {
    let mut edited = String::new();
    let mut push = |line: &str| {
        edited.push_str(line);
        edited.push_str("\r\n");
    };
    // How deep in BEGIN/END the line is, and the depth of the event's own properties while inside it.
    let mut depth = 0;
    let mut inside = None;
    let mut events = 0;
    let mut sequence = None;
    // A replaced property's folded lines (those starting with a space or tab) go with it.
    let mut dropping = false;
    for line in object.lines() {
        if line.starts_with([' ', '\t']) {
            if !dropping {
                push(line);
            }
            continue;
        }
        let (name, value) = line.split_once(':').unwrap_or((line, ""));
        let property = name
            .split(';')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let own = inside == Some(depth);
        if own && REPEATS.contains(&property.as_str()) {
            return Err(zbus::Error::Failure(
                "edit a repeating event in your calendar app".into(),
            ));
        }
        if own && property == "SEQUENCE" {
            sequence = Some(value.trim().parse::<u32>().unwrap_or_default());
        }
        dropping = own
            && (matches!(
                property.as_str(),
                "SUMMARY" | "DTSTAMP" | "LAST-MODIFIED" | "SEQUENCE"
            ) || (schedule.is_some()
                && matches!(property.as_str(), "DTSTART" | "DTEND" | "DURATION")));
        if dropping {
            continue;
        }
        if own && line.eq_ignore_ascii_case("END:VEVENT") {
            let stamp = now.strftime("%Y%m%dT%H%M%SZ");
            push(&format!("SUMMARY:{}", escape(title)));
            if let Some(schedule) = schedule {
                push(schedule);
            }
            push(&format!("DTSTAMP:{stamp}"));
            push(&format!("LAST-MODIFIED:{stamp}"));
            match (sequence, schedule) {
                (sequence, Some(_)) => {
                    push(&format!("SEQUENCE:{}", sequence.unwrap_or_default() + 1))
                }
                (Some(sequence), None) => push(&format!("SEQUENCE:{sequence}")),
                (None, None) => {}
            }
            inside = None;
        }
        match property.as_str() {
            "BEGIN" => {
                depth += 1;
                if value.eq_ignore_ascii_case("VEVENT") {
                    events += 1;
                    inside = Some(depth);
                }
            }
            "END" => depth -= 1,
            _ => {}
        }
        push(line);
    }
    if events != 1 || depth != 0 || inside.is_some() {
        return Err(zbus::Error::Failure(
            "the calendar sent back no single event".into(),
        ));
    }
    Ok(edited)
}

/// Text as an iCalendar value: backslashes, commas, semicolons and line breaks escaped.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use jiff::tz::Offset;

    use super::*;

    #[test]
    fn editing_desktop_events_keeps_the_uid_and_nested_metadata() {
        let original = concat!(
            "BEGIN:VEVENT\r\nUID:shared-1\r\nSUMMARY;LANGUAGE=en:Original\r\n title\r\n",
            "DTSTART;TZID=Europe/Paris:20261212T120000\r\nDURATION:PT1H\r\n",
            "ATTENDEE;CN=Ada:mailto:ada@example.test\r\nURL:https://example.test/agenda\r\n",
            "BEGIN:VALARM\r\nSUMMARY:Reminder\r\nTRIGGER:-PT30M\r\nEND:VALARM\r\nEND:VEVENT\r\n"
        );
        let title_only = edit_ical(original, "New, title", None, Timestamp::now()).unwrap();
        assert!(title_only.contains("SUMMARY:New\\, title\r\n"));
        assert!(title_only.contains("DTSTART;TZID=Europe/Paris:20261212T120000\r\nDURATION:PT1H"));

        let times = "DTSTART:20261213T130000Z\r\nDTEND:20261213T140000Z";
        let updated = edit_ical(original, "New title", Some(times), Timestamp::now()).unwrap();
        for retained in [
            "UID:shared-1",
            "ATTENDEE;CN=Ada",
            "URL:https://example.test/agenda",
            "SUMMARY:Reminder",
            "TRIGGER:-PT30M",
            times,
        ] {
            assert!(updated.contains(retained), "missing {retained}");
        }
        for replaced in ["LANGUAGE=en", "\r\n title\r\n", "DURATION:", "TZID="] {
            assert!(!updated.contains(replaced), "retained {replaced}");
        }
        let repeating = original.replace("DURATION:PT1H", "RRULE:FREQ=DAILY");
        assert!(edit_ical(&repeating, "New title", Some(times), Timestamp::now()).is_err());
    }

    #[test]
    fn out_of_time_an_event_is_kept_unless_its_server_had_it() {
        let at = |trying: Option<&str>, sending, out_of_reach: Option<&str>| Progress {
            trying: trying.map(str::to_owned),
            sending,
            out_of_reach: out_of_reach.map(str::to_owned),
        };
        let send = |calendar: &str| {
            Some(Send {
                calendar: calendar.into(),
                uid: "u".into(),
            })
        };
        assert_eq!(
            out_of_time(at(Some("work"), true, None), "u".into()),
            Ok("work".into())
        );
        // Still asking whether its server is there: it waits to go there.
        let progress = at(Some("work"), false, Some("home"));
        assert_eq!(out_of_time(progress, "u".into()), Err(send("work")));
        assert_eq!(
            out_of_time(at(None, false, Some("home")), "u".into()),
            Err(send("home"))
        );
        assert_eq!(out_of_time(at(None, false, None), "u".into()), Err(None));
    }

    #[test]
    fn only_a_single_non_repeating_event_can_be_deleted() {
        let single = "BEGIN:VEVENT\r\nUID:test\r\nEND:VEVENT\r\n";
        assert!(validate_removal(single).is_ok());
        assert!(validate_removal(&single.repeat(2)).is_err());
        assert!(validate_removal("BEGIN:VEVENT\r\nUID:test").is_err());
        for property in [
            "RRULE:FREQ=DAILY",
            "rdate:20261218",
            "RECURRENCE-\r\n ID:20261218",
        ] {
            let repeating = single.replace("UID:test", &format!("UID:test\r\n{property}"));
            assert!(validate_removal(&repeating).is_err());
        }
        // Its time zone changes to summer time every year; the event is once.
        let zoned = format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VTIMEZONE\r\nBEGIN:DAYLIGHT\r\nRRULE:FREQ=YEARLY\r\n\
             END:DAYLIGHT\r\nEND:VTIMEZONE\r\n{single}END:VCALENDAR\r\n"
        );
        assert!(validate_removal(&zoned).is_ok());
        let repeating = zoned.replace("UID:test", "UID:test\r\nRRULE:FREQ=DAILY");
        assert!(validate_removal(&repeating).is_err());
    }

    #[test]
    fn an_event_too_old_to_keep_is_an_error() {
        let mut calendar = Calendar::default();
        let mut add = |date| {
            let parsed = parse("Lunch 12:30").unwrap();
            add_kept(&mut calendar, date, parsed, None, "2026-12-25")
        };
        assert!(add("2026-12-24").is_ok());
        assert!(add("2016-12-24").is_err());
        assert_eq!(calendar.events().len(), 1);
    }

    fn event(text: &str) -> String {
        event_reminding(text, None)
    }

    /// `text` as iCalendar for the 28th in Jakarta, reminding `alert` minutes before, if at all.
    fn event_reminding(text: &str, alert: Option<u32>) -> String {
        let jakarta = TimeZone::fixed(Offset::constant(7));
        let now = jiff::civil::date(2026, 10, 27)
            .at(2, 0, 0, 0)
            .to_zoned_datetime(TimeZone::UTC)
            .unwrap()
            .timestamp();
        let day = jiff::civil::date(2026, 10, 28);
        ical_event(
            day,
            &parse(text).unwrap(),
            &jakarta,
            now,
            "isle-test",
            alert,
        )
        .unwrap()
    }

    fn target(uid: &str) -> eds::Target {
        eds::Target {
            uid: uid.into(),
            name: uid.into(),
            account: "me".into(),
            color: String::new(),
            server: None,
        }
    }

    fn refused() -> eds::Created {
        eds::Created::No(zbus::Error::Failure("read only".into()))
    }

    /// Where an event goes among calendars "a" and "b", each answering as `outcome` says.
    async fn place_with(outcome: fn(&str) -> eds::Created) -> Result<String, Option<String>> {
        let targets = [target("a"), target("b")];
        place(&targets, |target| std::future::ready(outcome(&target.uid))).await
    }

    #[tokio::test]
    async fn an_event_goes_to_the_first_calendar_that_takes_it() {
        assert_eq!(place_with(|_| eds::Created::Yes).await, Ok("a".into()));
        // Sent with no answer in time: most likely there, never sent twice.
        assert_eq!(place_with(|_| eds::Created::Unsure).await, Ok("a".into()));
        let a_refuses = |uid: &str| {
            if uid == "a" {
                refused()
            } else {
                eds::Created::Yes
            }
        };
        assert_eq!(place_with(a_refuses).await, Ok("b".into()));
        // Out of reach: it waits to go to the first one out of reach.
        assert_eq!(
            place_with(|_| eds::Created::Offline).await,
            Err(Some("a".into()))
        );
        let a_refuses_b_offline = |uid: &str| {
            if uid == "a" {
                refused()
            } else {
                eds::Created::Offline
            }
        };
        assert_eq!(place_with(a_refuses_b_offline).await, Err(Some("b".into())));
        assert_eq!(place_with(|_| refused()).await, Err(None));
        let none = place(&[], |_| std::future::ready(eds::Created::Yes)).await;
        assert_eq!(none, Err(None));
    }

    /// One round of sending `waiting` to `targets`, each send answering `outcome`.
    async fn round(
        waiting: &[Event],
        targets: &[eds::Target],
        refusals: &mut HashMap<u64, u32>,
        outcome: fn() -> eds::Created,
    ) -> Vec<(u64, bool)> {
        send_round(waiting, targets, None, refusals, |_, _| {
            std::future::ready(outcome())
        })
        .await
    }

    #[tokio::test]
    async fn waiting_events_are_sent_once_in_reach_and_given_up_on_for_cause() {
        let mut calendar = Calendar::default();
        let id = calendar.add("2026-10-28", "Lunch 12:00").unwrap();
        let send = Send {
            calendar: "a".into(),
            uid: "isle-1".into(),
        };
        calendar.set_send(id, Some(send));
        let waiting: Vec<Event> = calendar.waiting().cloned().collect();
        let targets = [target("a")];
        let mut refusals = HashMap::new();
        // Still out of reach, or no word back: tried again next round.
        let offline = round(&waiting, &targets, &mut refusals, || eds::Created::Offline).await;
        assert_eq!(offline, []);
        let unsure = round(&waiting, &targets, &mut refusals, || eds::Created::Unsure).await;
        assert_eq!(unsure, []);
        let sent = round(&waiting, &targets, &mut refusals, || eds::Created::Yes).await;
        assert_eq!(sent, [(id, true)]);
        // Turned down: given up on only after MAX_REFUSALS times running.
        for _ in 1..MAX_REFUSALS {
            assert_eq!(round(&waiting, &targets, &mut refusals, refused).await, []);
        }
        let given_up = round(&waiting, &targets, &mut refusals, refused).await;
        assert_eq!(given_up, [(id, false)]);
        // Its calendar gone (account removed, read only now): kept here for good, nothing sent.
        let calls = std::cell::Cell::new(0);
        let gone = send_round(
            &waiting,
            &[target("b")],
            None,
            &mut HashMap::new(),
            |_, _| {
                calls.set(calls.get() + 1);
                std::future::ready(eds::Created::Yes)
            },
        )
        .await;
        assert_eq!((gone, calls.get()), (vec![(id, false)], 0));
    }

    #[test]
    fn a_kept_event_is_sent_as_its_line_was_read() {
        let mut calendar = Calendar::default();
        let id = calendar.add("2026-10-28", "Shift 1800 - 2200").unwrap();
        let event = calendar.events().iter().find(|e| e.id == id).unwrap();
        let ical = ical_of(event, "isle-1", None).unwrap();
        assert!(ical.contains("UID:isle-1\r\n"), "{ical}");
        assert!(ical.contains("SUMMARY:Shift\r\n"), "{ical}");
        let day = calendar.add("2026-10-28", "Holiday").unwrap();
        let event = calendar.events().iter().find(|e| e.id == day).unwrap();
        assert!(
            ical_of(event, "isle-2", None)
                .unwrap()
                .contains("DTSTART;VALUE=DATE:20261028\r\n")
        );
    }

    #[test]
    fn a_timed_event_is_in_utc() {
        let ical = event("Standup 9:00-9:15");
        assert!(
            ical.contains("DTSTART:20261028T020000Z\r\nDTEND:20261028T021500Z"),
            "{ical}"
        );
        assert!(ical.contains("SUMMARY:Standup\r\n"), "{ical}");
        assert!(ical.contains("UID:isle-test\r\n"), "{ical}");
    }

    #[test]
    fn without_an_end_it_lasts_an_hour() {
        assert!(
            event("Dinner 8:00 pm").contains("DTSTART:20261028T130000Z\r\nDTEND:20261028T140000Z")
        );
    }

    #[test]
    fn without_a_time_it_takes_the_day() {
        let ical = event("Holiday");
        assert!(
            ical.contains("DTSTART;VALUE=DATE:20261028\r\nDTEND;VALUE=DATE:20261029"),
            "{ical}"
        );
    }

    #[test]
    fn a_timed_event_reminds_as_the_alerts_say() {
        let ical = event_reminding("Standup 9:00-9:15", Some(5));
        assert!(
            ical.ends_with(
                "SUMMARY:Standup\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT5M\r\n\
                 DESCRIPTION:Standup\r\nEND:VALARM\r\nEND:VEVENT\r\n"
            ),
            "{ical}"
        );
        // Event alerts off: no reminder; an all-day event has no start to remind before.
        assert!(!event("Standup 9:00").contains("VALARM"));
        assert!(!event_reminding("Holiday", Some(5)).contains("VALARM"));
        // A kept event sent later reminds too.
        let mut calendar = Calendar::default();
        let id = calendar.add("2026-10-28", "Lunch, Raka 12:00").unwrap();
        let kept = calendar.events().iter().find(|e| e.id == id).unwrap();
        let ical = ical_of(kept, "isle-1", Some(15)).unwrap();
        assert!(
            ical.contains("TRIGGER:-PT15M\r\nDESCRIPTION:Lunch\\, Raka\r\n"),
            "{ical}"
        );
    }

    #[test]
    fn an_alert_at_the_start_reminds_at_the_start() {
        assert!(
            event_reminding("Standup 9:00", Some(0))
                .contains("BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:PT0S\r\n"),
            "{}",
            event_reminding("Standup 9:00", Some(0))
        );
    }

    #[test]
    fn an_edited_event_is_stamped_and_its_new_times_sequenced() {
        let original = concat!(
            "BEGIN:VEVENT\r\nUID:shared-1\r\nDTSTAMP:20261201T080000Z\r\nSEQUENCE:2\r\n",
            "LAST-MODIFIED:20261201T080000Z\r\nSUMMARY:Dinner\r\nDTSTART:20261212T120000Z\r\n",
            "BEGIN:VALARM\r\nTRIGGER:-PT5M\r\nEND:VALARM\r\nEND:VEVENT\r\n"
        );
        let now = "2026-12-13T09:30:00Z".parse().unwrap();
        let times = "DTSTART:20261213T130000Z\r\nDTEND:20261213T140000Z";
        let moved = edit_ical(original, "Dinner", Some(times), now).unwrap();
        for stamped in [
            "DTSTAMP:20261213T093000Z",
            "LAST-MODIFIED:20261213T093000Z",
            "SEQUENCE:3",
        ] {
            assert_eq!(moved.matches(stamped).count(), 1, "{stamped} in {moved}");
        }
        assert!(!moved.contains("20261201T080000Z"), "{moved}");
        // A new title alone isn't a new schedule: stamped, the sequence kept.
        let renamed = edit_ical(original, "Supper", None, now).unwrap();
        assert!(
            renamed.contains("SEQUENCE:2\r\n") && !renamed.contains("SEQUENCE:3"),
            "{renamed}"
        );
        assert!(
            renamed.contains("LAST-MODIFIED:20261213T093000Z"),
            "{renamed}"
        );
        // None before: the first revision.
        let plain = original.replace("SEQUENCE:2\r\n", "");
        assert!(
            edit_ical(&plain, "Dinner", Some(times), now)
                .unwrap()
                .contains("SEQUENCE:1\r\n")
        );
    }

    #[test]
    fn the_title_is_escaped() {
        assert!(event("Lunch; Raka, Dina 12:00").contains("SUMMARY:Lunch\\; Raka\\, Dina\r\n"));
    }
}
