// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use futures_util::future::join_all;
use log::{debug, warn};
use serde::Serialize;
use zbus::Connection;
use zbus::{OwnedObjectPath, OwnedVariant};

/// Each calendar service EDS has had, newest first.
const FACTORIES: [&str; 2] = [
    "org.gnome.evolution.dataserver.Calendar8",
    "org.gnome.evolution.dataserver.Calendar7",
];
const FACTORY_PATH: &str = "/org/gnome/evolution/dataserver/CalendarFactory";
const FACTORY: &str = "org.gnome.evolution.dataserver.CalendarFactory";
pub const CALENDAR: &str = "org.gnome.evolution.dataserver.Calendar";
const SOURCES: &str = "org.gnome.evolution.dataserver.Sources5";
const SOURCES_PATH: &str = "/org/gnome/evolution/dataserver/SourceManager";
const SOURCE: &str = "org.gnome.evolution.dataserver.Source";
/// Calendars no event can be added to (birthdays from contacts, the weather, a subscribed web
/// calendar), and EDS's own one on this computer, which Isle's own calendar stands for.
const LEFT_OUT: [&str; 4] = ["contacts", "weather", "webcal", "local"];
/// `E_CAL_OPERATION_FLAG_CONFLICT_FAIL` and `…_DISABLE_ITIP_MESSAGE`, for calendar changes.
const OPERATION_CONFLICT_FAIL: u32 = 1;
const OPERATION_NO_INVITATIONS: u32 = 1 << 4;
/// Why a calendar that only reads refuses a change, as the island shows it.
pub const READ_ONLY: &str = "this calendar is read only";
/// The account's server is out of reach: EDS would keep the change and send it some time later.
pub const OFFLINE: &str = "offline";
/// Why a step that ran out of time failed.
pub const TIMED_OUT: &str = "timed out";
/// A change was sent, and no word came back.
pub const UNSURE: &str = "no answer yet · it may still go through";
/// A change waits this long for its server's word.
const WRITE_TIMEOUT: Duration = Duration::from_secs(15);
/// Each step (opening a calendar can reach its server) gives up after this.
const TIMEOUT: Duration = Duration::from_secs(5);
/// Adding an event waits this long for its server: given up on sooner, it may still arrive, and the
/// event kept in Isle too would show twice.
pub const CREATE_TIMEOUT: Duration = Duration::from_secs(30);
/// A calendar's server that doesn't take a connection within this counts as out of reach.
const REACH_TIMEOUT: Duration = Duration::from_secs(3);

/// Whether each calendar takes new events (a subscribed one, such as holidays, doesn't), by uid, as EDS
/// said, and when: yes holds, read only is asked again after `READ_ONLY_FOR`.
static WRITABLE: LazyLock<Mutex<HashMap<String, (bool, Instant)>>> = LazyLock::new(Mutex::default);
/// How long a calendar found read only is left out before EDS is asked again: not long, as one still
/// signing in (just after login) can read as read only for a while.
const READ_ONLY_FOR: Duration = Duration::from_secs(600);
/// GNOME's proxy setting as last read, and when; read again after [`PROXY_FOR`].
static PROXIED: Mutex<Option<(bool, Instant)>> = Mutex::new(None);
const PROXY_FOR: Duration = Duration::from_secs(60);
/// Just opened, a calendar reads as read only until it has reached its server: asked this often, this
/// many times, before that is believed.
const SETTLE_STEP: Duration = Duration::from_millis(500);
const SETTLE_TRIES: u32 = 6;

/// What a source holds: EDS opens events and tasks apart, and says of a server's folder that takes both as two sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Events,
    Tasks,
}

impl Kind {
    /// The factory's method that opens one.
    fn open(self) -> &'static str {
        match self {
            Self::Events => "OpenCalendar",
            Self::Tasks => "OpenTaskList",
        }
    }

    /// The group in a source's key file that says it is one.
    fn group(self) -> &'static str {
        match self {
            Self::Events => "Calendar",
            Self::Tasks => "Task List",
        }
    }

    /// Its objects, as iCalendar calls them.
    fn component(self) -> &'static str {
        match self {
            Self::Events => "VEVENT",
            Self::Tasks => "VTODO",
        }
    }
}

/// Whether an event or a task got to its calendar.
pub enum Created {
    /// There, or already there from an earlier try.
    Yes,
    /// Out of reach (no network, or its server down): not sent, so it can be tried again later.
    Offline,
    /// Turned down (read only, signed out): it can go elsewhere.
    No(zbus::Error),
    /// No answer in time after it was sent: it most likely got there, so it goes nowhere else.
    Unsure,
}

/// A calendar a new event can go to, or a task list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Target {
    pub uid: String,
    pub name: String,
    /// The account it belongs to, e.g. "someone@gmail.com".
    pub account: String,
    /// "#rrggbb", or "" when it has none.
    pub color: String,
    /// Its server's host and port, to tell whether it can be reached; none for one on this computer.
    #[serde(skip)]
    pub server: Option<(String, u16)>,
    /// GNOME's own, in no account.
    #[serde(skip)]
    pub local: bool,
}

/// `step`, or an error once it has taken `TIMEOUT`.
pub async fn timed<T>(step: impl Future<Output = zbus::Result<T>>) -> zbus::Result<T> {
    tokio::time::timeout(TIMEOUT, step)
        .await
        .unwrap_or_else(|_| Err(zbus::Error::Failure(TIMED_OUT.into())))
}

/// A change's own call: out of time, it may still be made, which is not to have failed.
async fn sent<T>(change: impl Future<Output = zbus::Result<T>>) -> zbus::Result<T> {
    match tokio::time::timeout(WRITE_TIMEOUT, change).await {
        Ok(Err(err)) if unanswered(&err) => Err(zbus::Error::Failure(UNSURE.into())),
        Ok(told) => told,
        Err(_) => Err(zbus::Error::Failure(UNSURE.into())),
    }
}

/// Whether `err` tells only that no answer came, EDS gone with the call in hand: what it was asked may be done.
fn unanswered(err: &zbus::Error) -> bool {
    const NONE: [&str; 3] = [
        "org.freedesktop.DBus.Error.NoReply",
        "org.freedesktop.DBus.Error.Timeout",
        "org.freedesktop.DBus.Error.TimedOut",
    ];
    use zbus::DBusError;
    match err {
        zbus::Error::MethodError(name, ..) => NONE.contains(&name.as_str()),
        zbus::Error::FDO(standard) => NONE.contains(&standard.name().as_str()),
        _ => false,
    }
}

/// Opens the calendar `source` for isled: its object path and bus name.
pub async fn open_calendar(bus: &Connection, source: &str) -> zbus::Result<(String, String)> {
    open(bus, Kind::Events, source).await
}

/// Opens `source`, a calendar or a task list, for isled: its object path and bus name.
pub async fn open(bus: &Connection, kind: Kind, source: &str) -> zbus::Result<(String, String)> {
    let mut failure = None;
    for factory in FACTORIES {
        match bus
            .call_method(
                Some(factory),
                FACTORY_PATH,
                Some(FACTORY),
                kind.open(),
                &(source,),
            )
            .await
        {
            Ok(reply) => return reply.body().deserialize::<(String, String)>(),
            Err(err) => failure = Some(err),
        }
    }
    Err(failure.unwrap_or(zbus::Error::Unsupported))
}

/// Lets go of isled's hold on an opened calendar, however using it went; GNOME Shell keeps its own.
pub async fn close_calendar(bus: &Connection, path: &str, name: &str, source: &str) {
    if let Err(err) = timed(bus.call_method(Some(name), path, Some(CALENDAR), "Close", &())).await {
        debug!("could not close calendar {source}: {err}");
    }
}

/// Whether `target`'s server takes a connection now. EDS's own "online" isn't enough: with the network
/// up but the server out of reach, it keeps a new event to send later, and may never.
async fn reachable(target: &Target) -> bool {
    let Some((host, port)) = &target.server else {
        return true;
    };
    // Through a proxy, the server can't be tried directly: EDS's word is taken.
    if proxied().await {
        return true;
    }
    let connect = tokio::net::TcpStream::connect((host.as_str(), *port));
    matches!(
        tokio::time::timeout(REACH_TIMEOUT, connect).await,
        Ok(Ok(_))
    )
}

/// Whether the desktop goes online through a proxy: the login's, or GNOME's own setting (asked at most
/// once every [`PROXY_FOR`]).
async fn proxied() -> bool {
    const VARS: [&str; 4] = ["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"];
    if VARS
        .iter()
        .any(|var| std::env::var_os(var).is_some_and(|value| !value.is_empty()))
    {
        return true;
    }
    let known = *PROXIED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((proxied, at)) = known
        && at.elapsed() < PROXY_FOR
    {
        return proxied;
    }
    let mode = tokio::process::Command::new("gsettings")
        .args(["get", "org.gnome.system.proxy", "mode"])
        .kill_on_drop(true)
        .output();
    let proxied = match tokio::time::timeout(REACH_TIMEOUT, mode).await {
        Ok(Ok(out)) => {
            let mode = String::from_utf8_lossy(&out.stdout);
            matches!(mode.trim(), "'manual'" | "'auto'")
        }
        _ => false,
    };
    *PROXIED.lock().unwrap_or_else(PoisonError::into_inner) = Some((proxied, Instant::now()));
    proxied
}

/// Adds `ical` (one VEVENT or VTODO, as `kind` says) to `target`, unless its server is out of reach; `sending` is
/// called as the server is handed it, and `within` is how long to wait for its word then (`CREATE_TIMEOUT`).
pub async fn create_object(
    bus: &Connection,
    kind: Kind,
    target: &Target,
    ical: &str,
    within: Duration,
    sending: impl FnOnce(),
) -> Created {
    if !reachable(target).await {
        return Created::Offline;
    }
    let source = target.uid.as_str();
    let (path, name) = match timed(open(bus, kind, source)).await {
        Ok(opened) => opened,
        Err(err) => return Created::No(err),
    };
    let (path, name) = (path.as_str(), name.as_str());
    let online = async {
        timed(bus.call_method(Some(name), path, Some(CALENDAR), "Open", &())).await?;
        match flag(bus, name, path, "Online").await {
            // An event is tried all the same: it is kept in Isle if it fails. A task has nowhere else to be, and one
            // queued unseen would be added twice.
            Err(_) if kind == Kind::Events => Ok(true),
            told => told,
        }
    };
    let created = match online.await {
        Err(err) => Created::No(err),
        // Offline, EDS would only queue it, to send who knows when: it is kept in Isle instead.
        Ok(false) => Created::Offline,
        Ok(true) => {
            sending();
            let objects = (vec![ical], 0u32);
            let create =
                bus.call_method(Some(name), path, Some(CALENDAR), "CreateObjects", &objects);
            match tokio::time::timeout(within, create).await {
                Ok(Ok(_)) => Created::Yes,
                // Sent before, with no word back: it got there.
                Ok(Err(err)) if is_cal_error(&err, CalError::AlreadyExists) => Created::Yes,
                // An event is not left at that: Isle would rather show it twice than lose it.
                Ok(Err(err)) if kind == Kind::Tasks && unanswered(&err) => Created::Unsure,
                Ok(Err(err)) => Created::No(err),
                Err(_) => Created::Unsure,
            }
        }
    };
    close_calendar(bus, path, name, source).await;
    created
}

/// Takes event `uid` out of calendar `source`, if it is there: one sent while it was deleted in Isle.
pub async fn remove_event(bus: &Connection, source: &str, uid: &str) {
    let removed = async {
        let (path, name) = timed(open_calendar(bus, source)).await?;
        let (path, name) = (path.as_str(), name.as_str());
        let calendar = Some(CALENDAR);
        let result = async {
            timed(bus.call_method(Some(name), path, calendar, "Open", &())).await?;
            let args = (vec![(uid, "")], "all", 0u32);
            timed(bus.call_method(Some(name), path, calendar, "RemoveObjects", &args)).await
        }
        .await;
        close_calendar(bus, path, name, source).await;
        result.map(drop)
    };
    match removed.await {
        Ok(()) => {}
        Err(err) if is_cal_error(&err, CalError::NotFound) => {}
        Err(err) => warn!("could not take event {uid} out of calendar {source}: {err}"),
    }
}

/// Updates or removes one event or task on a writable calendar, after checking the original object.
pub async fn change_object<E: From<zbus::Error>>(
    bus: &Connection,
    kind: Kind,
    source: &str,
    uid: &str,
    change: impl FnOnce(&str) -> Result<Option<String>, E>,
) -> Result<(), E> {
    let (path, name) = timed(open(bus, kind, source)).await?;
    let (path, name) = (path.as_str(), name.as_str());
    let calendar = Some(CALENDAR);
    let result = async {
        timed(bus.call_method(Some(name), path, calendar, "Open", &())).await?;
        if !flag(bus, name, path, "Writable").await? {
            return Err(zbus::Error::Failure(READ_ONLY.into()).into());
        }
        if kind == Kind::Tasks && !flag(bus, name, path, "Online").await? {
            return Err(zbus::Error::Failure(OFFLINE.into()).into());
        }
        let object: String =
            timed(bus.call_method(Some(name), path, calendar, "GetObject", &(uid, "")))
                .await?
                .body()
                .deserialize()?;
        // Ask the provider to fail on conflicts and leave invitations alone.
        let flags = OPERATION_CONFLICT_FAIL | OPERATION_NO_INVITATIONS;
        if let Some(updated) = change(&object)? {
            let args = (vec![component(&updated, kind)], "this", flags);
            sent(bus.call_method(Some(name), path, calendar, "ModifyObjects", &args)).await?;
        } else {
            let args = (vec![(uid, "")], "this", flags);
            sent(bus.call_method(Some(name), path, calendar, "RemoveObjects", &args)).await?;
        }
        Ok(())
    }
    .await;
    close_calendar(bus, path, name, source).await;
    result
}

/// The event or task alone out of `object`: EDS 3.56 hands it back in its VCALENDAR, and `ModifyObjects` refuses one
/// so wrapped as an invalid object (every CalDAV calendar, Google's included).
fn component(object: &str, kind: Kind) -> &str {
    let name = kind.component();
    let Some(start) = object.find(&format!("BEGIN:{name}")) else {
        return object;
    };
    let last = format!("END:{name}");
    let end = object[start..]
        .find(&last)
        .map_or(object.len(), |at| start + at + last.len());
    &object[start..end]
}

/// Calendar errors isled tells apart (`E_CAL_CLIENT_ERROR`'s codes).
#[derive(Clone, Copy)]
pub enum CalError {
    NotFound = 1,
    AlreadyExists = 4,
}

/// Whether `err` is EDS's calendar error `code`. It reaches D-Bus by its code alone
/// (`…_e_2dcal_2dclient_2derror_2dquark.Code4`), its words in the user's language.
pub fn is_cal_error(err: &zbus::Error, code: CalError) -> bool {
    matches!(err, zbus::Error::MethodError(name, ..) if cal_error_named(name.as_str(), code))
}

/// Whether the D-Bus error `name` is EDS's calendar error `code` (see `is_cal_error`).
fn cal_error_named(name: &str, code: CalError) -> bool {
    let named = match code {
        CalError::NotFound => "ObjectNotFound",
        CalError::AlreadyExists => "ObjectIdAlreadyExists",
    };
    name.ends_with(&format!(
        "_e_2dcal_2dclient_2derror_2dquark.Code{}",
        code as u32
    )) || name.ends_with(named)
}

/// A yes-or-no property of the opened calendar at `path` ("Online", "Writable").
pub async fn flag(bus: &Connection, name: &str, path: &str, property: &str) -> zbus::Result<bool> {
    let properties = Some("org.freedesktop.DBus.Properties");
    let reply =
        timed(bus.call_method(Some(name), path, properties, "Get", &(CALENDAR, property))).await?;
    let value: OwnedVariant = reply.body().deserialize()?;
    bool::try_from(&*value)
}

/// The desktop's calendars a new event can go to, to choose from, by account and name: read only ones
/// left out (asking may take a few seconds). `None` when EDS couldn't be asked (not running yet).
pub async fn calendars(bus: &Connection) -> Option<Vec<Target>> {
    let found = accounts_calendars(bus).await?;
    let writable = join_all(found.iter().map(|target| writable(bus, target))).await;
    let found = found.into_iter().zip(writable);
    Some(
        found
            .filter_map(|(target, writable)| writable.then_some(target))
            .collect(),
    )
}

/// The desktop's calendars, read only ones too, at once: the one picked turns an event down itself if so.
/// `None` when EDS couldn't be asked (not running yet), rather than no calendars.
pub async fn accounts_calendars(bus: &Connection) -> Option<Vec<Target>> {
    match timed(sources(bus)).await {
        Ok(sources) => Some(targets(&sources, Kind::Events)),
        Err(err) => {
            debug!("could not list the desktop's calendars: {err}");
            None
        }
    }
}

/// The desktop's task lists, read only ones too, each with whether it is a calendar as well (a server's folder that
/// takes both). `None` when EDS couldn't be asked.
pub async fn task_lists(bus: &Connection) -> Option<Vec<(Target, bool)>> {
    match timed(sources(bus)).await {
        Ok(sources) => Some(lists(&sources)),
        Err(err) => {
            debug!("could not list the desktop's task lists: {err}");
            None
        }
    }
}

/// Whether EDS has said `uid` only reads (a subscribed holiday calendar), as isled knows now: such a
/// one is passed over at once, never asked again here.
pub fn known_read_only(uid: &str) -> bool {
    let known = WRITABLE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(uid)
        .copied();
    known.is_some_and(|(writable, at)| !writable && at.elapsed() < READ_ONLY_FOR)
}

/// Every desktop calendar's colour ("#rrggbb"), by uid, read only ones too; none without EDS.
pub async fn colors(bus: &Connection) -> HashMap<String, String> {
    let sources = timed(sources(bus)).await.unwrap_or_default();
    sources
        .iter()
        .filter_map(|(uid, data)| {
            let file = key_file(data);
            let color = value(&file, "Calendar", "Color");
            (!color.is_empty()).then(|| (uid.clone(), color.to_owned()))
        })
        .collect()
}

/// Whether `target` takes new events, as EDS says once open; one that can't be asked is taken to. Read only
/// is believed only from a server that answers: out of reach, EDS calls every calendar read only.
async fn writable(bus: &Connection, target: &Target) -> bool {
    let uid = target.uid.as_str();
    let known = WRITABLE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(uid)
        .copied();
    if let Some((writable, at)) = known
        && (writable || at.elapsed() < READ_ONLY_FOR)
    {
        return writable;
    }
    let Ok((path, name)) = timed(open_calendar(bus, uid)).await else {
        return true;
    };
    let answer = settled_writable(bus, target, &name, &path).await;
    close_calendar(bus, &path, &name, uid).await;
    if let Some(answer) = answer {
        WRITABLE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(uid.to_owned(), (answer, Instant::now()));
    }
    answer.unwrap_or(true)
}

/// Whether the calendar or list opened at `path` can be changed, or `None` when that can't be told now.
pub async fn settled_writable(
    bus: &Connection,
    target: &Target,
    name: &str,
    path: &str,
) -> Option<bool> {
    let writable = || async { flag(bus, name, path, "Writable").await.ok() };
    let mut answer = writable().await;
    // Not open yet, a calendar reads as read only until it is.
    if answer == Some(false) {
        let open = bus.call_method(Some(name), path, Some(CALENDAR), "Open", &());
        answer = None;
        if reachable(target).await && timed(open).await.is_ok() {
            for _ in 0..SETTLE_TRIES {
                answer = writable().await;
                if answer != Some(false) {
                    break;
                }
                tokio::time::sleep(SETTLE_STEP).await;
            }
        }
    }
    answer
}

/// How a source's account stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Account {
    /// There is no such source (any more).
    Missing,
    /// It wants signing in to again.
    SignedOut,
    Fine,
}

/// How `uid`'s account stands, as EDS last found; `Fine` when it can't say.
pub async fn account(bus: &Connection, uid: &str) -> Account {
    let Ok(sources) = timed(source_properties(bus)).await else {
        return Account::Fine;
    };
    let mut found = sources
        .iter()
        .filter(|source| text(source, "UID").as_deref() == Some(uid));
    match found.next().map(|source| text(source, "ConnectionStatus")) {
        None => Account::Missing,
        Some(Some(status)) if status == "awaiting-credentials" => Account::SignedOut,
        Some(_) => Account::Fine,
    }
}

/// Calls `say` whenever the desktop's accounts change (one added, removed or signed in to), until the bus goes.
pub async fn accounts_changed(bus: &Connection, say: impl Fn()) -> zbus::Result<()> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(SOURCES)
        .path_namespace(SOURCES_PATH)
        .build()?;
    let mut changes = zbus::MessageStream::for_match_rule(rule, bus, None).await?;
    while futures_util::StreamExt::next(&mut changes).await.is_some() {
        // An account comes with all its lists at once, and connecting takes several steps: told once.
        while tokio::time::timeout(SETTLE_STEP, futures_util::StreamExt::next(&mut changes))
            .await
            .is_ok_and(|change| change.is_some())
        {}
        say();
    }
    Ok(())
}

/// Every EDS source: its uid and its key file.
async fn sources(bus: &Connection) -> zbus::Result<HashMap<String, String>> {
    let sources = source_properties(bus).await?;
    Ok(sources
        .iter()
        .filter_map(|source| Some((text(source, "UID")?, text(source, "Data")?)))
        .collect())
}

/// A text property among `properties`.
fn text(properties: &HashMap<String, OwnedVariant>, name: &str) -> Option<String> {
    <&str>::try_from(&**properties.get(name)?)
        .ok()
        .map(str::to_owned)
}

/// What EDS says of each of its sources.
async fn source_properties(bus: &Connection) -> zbus::Result<Vec<HashMap<String, OwnedVariant>>> {
    type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedVariant>>>;
    let objects: Objects = bus
        .call_method(
            Some(SOURCES),
            SOURCES_PATH,
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .await?
        .body()
        .deserialize()?;
    Ok(objects
        .into_values()
        .filter_map(|mut interfaces| interfaces.remove(SOURCE))
        .collect())
}

/// A key file's groups and their keys; translated keys ("DisplayName[de]") are left out.
type KeyFile<'a> = HashMap<&'a str, HashMap<&'a str, &'a str>>;

fn key_file(data: &str) -> KeyFile<'_> {
    let mut groups = KeyFile::new();
    let mut group = None;
    for line in data.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            group = Some(name);
            groups.entry(name).or_default();
        } else if let (Some(group), Some((key, value))) = (group, line.split_once('='))
            && !key.contains('[')
            && !line.starts_with('#')
        {
            groups
                .entry(group)
                .or_default()
                .insert(key.trim(), value.trim());
        }
    }
    groups
}

/// The value of `key` in `group`, or "".
fn value<'a>(file: &KeyFile<'a>, group: &str, key: &str) -> &'a str {
    file.get(group)
        .and_then(|group| group.get(key))
        .copied()
        .unwrap_or("")
}

/// The task lists among `sources` (uid → key file), each with whether the same folder is a calendar too.
fn lists(sources: &HashMap<String, String>) -> Vec<(Target, bool)> {
    let folder = |file: &KeyFile| {
        let path = value(file, "WebDAV Backend", "ResourcePath");
        let host = value(file, "Authentication", "Host");
        (!path.is_empty()).then(|| (host.to_owned(), path.trim_end_matches('/').to_owned()))
    };
    let calendars: HashSet<(String, String)> = sources
        .values()
        .map(|data| key_file(data))
        .filter(|file| file.contains_key(Kind::Events.group()))
        .filter_map(|file| folder(&file))
        .collect();
    targets(sources, Kind::Tasks)
        .into_iter()
        .map(|target| {
            let shared = folder(&key_file(&sources[&target.uid]))
                .is_some_and(|folder| calendars.contains(&folder));
            (target, shared)
        })
        .collect()
}

/// The calendars among `sources` (uid → key file) that take new events, or the task lists, each with its account.
fn targets(sources: &HashMap<String, String>, kind: Kind) -> Vec<Target> {
    let group = kind.group();
    let files: HashMap<&str, KeyFile> = sources
        .iter()
        .map(|(uid, data)| (uid.as_str(), key_file(data)))
        .collect();
    let mut found: Vec<Target> = files
        .iter()
        .filter_map(|(uid, file)| {
            let backend = value(file, group, "BackendName");
            let enabled = |group| value(file, group, "Enabled") != "false";
            if !file.contains_key(group)
                || (kind == Kind::Events && LEFT_OUT.contains(&backend))
                || !enabled("Data Source")
                || !enabled(group)
            {
                return None;
            }
            let name = value(file, "Data Source", "DisplayName");
            // An account's calendars hang from its collection, itself turned off with the account's
            // calendars in Online Accounts.
            let parent = files.get(value(file, "Data Source", "Parent"));
            if parent.is_some_and(|parent| {
                value(parent, "Data Source", "Enabled") == "false"
                    || value(parent, "Collection", "CalendarEnabled") == "false"
            }) {
                return None;
            }
            let account = [
                parent.map(|parent| value(parent, "Collection", "Identity")),
                parent.map(|parent| value(parent, "Data Source", "DisplayName")),
                Some(value(file, "Authentication", "User")),
            ]
            .into_iter()
            .flatten()
            .find(|account| !account.is_empty())
            .unwrap_or(name);
            let host = value(file, "Authentication", "Host");
            let port = value(file, "Authentication", "Port").parse().unwrap_or(0);
            Some(Target {
                uid: (*uid).to_owned(),
                name: name.to_owned(),
                account: account.to_owned(),
                color: value(file, group, "Color").to_owned(),
                server: (!host.is_empty())
                    .then(|| (host.to_owned(), if port == 0 { 443 } else { port })),
                local: backend == "local",
            })
        })
        .collect();
    // By account, each one's own calendar (named after it) first: the one events go to unless picked.
    found.sort_by_key(|target| {
        (
            target.account.clone(),
            target.name != target.account,
            target.name.clone(),
            target.uid.clone(),
        )
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_sends_the_event_alone_out_of_its_vcalendar() {
        let event = "BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Lunch\r\nEND:VEVENT";
        let wrapped = format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VTIMEZONE\r\nTZID:Asia/Jakarta\r\nEND:VTIMEZONE\r\n{event}\r\nEND:VCALENDAR"
        );
        assert_eq!(component(&wrapped, Kind::Events), event);
        assert_eq!(component(event, Kind::Events), event);
        assert_eq!(component("not a calendar", Kind::Events), "not a calendar");
    }

    #[test]
    fn calendar_errors_are_told_by_their_code() {
        // As EDS 3.52 (GNOME 46) answers.
        let quark = "org.gtk.GDBus.UnmappedGError.Quark._e_2dcal_2dclient_2derror_2dquark";
        let (exists, not_found) = (format!("{quark}.Code4"), format!("{quark}.Code1"));
        assert!(cal_error_named(&exists, CalError::AlreadyExists));
        assert!(!cal_error_named(&exists, CalError::NotFound));
        assert!(cal_error_named(&not_found, CalError::NotFound));
        assert!(!cal_error_named(
            &format!("{quark}.Code14"),
            CalError::AlreadyExists
        ));
        let named = "org.gnome.evolution.dataserver.Calendar.ObjectIdAlreadyExists";
        assert!(cal_error_named(named, CalError::AlreadyExists));
        assert!(!cal_error_named(
            "org.freedesktop.DBus.Error.Failed",
            CalError::NotFound
        ));
    }

    const GOOGLE_ACCOUNT: &str = "[Data Source]\nDisplayName=someone@gmail.com\nEnabled=true\nParent=\n\
        [Collection]\nBackendName=google\nCalendarEnabled=true\nIdentity=someone@gmail.com\n";
    const GOOGLE_CALENDAR: &str = "[Data Source]\nDisplayName=someone@gmail.com\nEnabled=true\nParent=acct\n\
        [Authentication]\nHost=apidata.googleusercontent.com\nPort=443\nUser=someone@gmail.com\n\
        [Calendar]\nBackendName=caldav\nColor=#9fe1e7\nSelected=true\n";
    const BIRTHDAYS: &str = "[Data Source]\nDisplayName[de]=Geburtstage\nDisplayName=Birthdays\nEnabled=true\n\
        [Calendar]\nBackendName=contacts\n";
    const PERSONAL: &str =
        "[Data Source]\nDisplayName=Personal\nEnabled=true\n[Calendar]\nBackendName=local\n";

    fn events(sources: &HashMap<String, String>) -> Vec<Target> {
        targets(sources, Kind::Events)
    }

    fn sources(entries: &[(&str, &str)]) -> HashMap<String, String> {
        entries
            .iter()
            .map(|(uid, data)| ((*uid).to_owned(), (*data).to_owned()))
            .collect()
    }

    #[test]
    fn an_accounts_calendar_is_offered_with_its_account() {
        let found = events(&sources(&[
            ("acct", GOOGLE_ACCOUNT),
            ("cal", GOOGLE_CALENDAR),
            ("birthdays", BIRTHDAYS),
            ("system-calendar", PERSONAL),
        ]));
        assert_eq!(
            found,
            [Target {
                uid: "cal".into(),
                name: "someone@gmail.com".into(),
                account: "someone@gmail.com".into(),
                color: "#9fe1e7".into(),
                server: Some(("apidata.googleusercontent.com".into(), 443)),
                local: false,
            }]
        );
    }

    #[test]
    fn calendars_turned_off_are_left_out() {
        let off = GOOGLE_ACCOUNT.replace("CalendarEnabled=true", "CalendarEnabled=false");
        assert!(events(&sources(&[("acct", &off), ("cal", GOOGLE_CALENDAR)])).is_empty());
        let disabled = GOOGLE_CALENDAR.replace("Enabled=true", "Enabled=false");
        assert!(events(&sources(&[("acct", GOOGLE_ACCOUNT), ("cal", &disabled)])).is_empty());
    }

    #[test]
    fn several_accounts_come_in_order() {
        let work = GOOGLE_ACCOUNT.replace("someone@gmail.com", "me@work.com");
        let work_calendar = GOOGLE_CALENDAR
            .replace("Parent=acct", "Parent=work")
            .replace("someone@gmail.com", "Team");
        let found = events(&sources(&[
            ("work", &work),
            ("team", &work_calendar),
            ("acct", GOOGLE_ACCOUNT),
            ("cal", GOOGLE_CALENDAR),
        ]));
        let order: Vec<_> = found
            .iter()
            .map(|t| (t.account.as_str(), t.name.as_str()))
            .collect();
        assert_eq!(
            order,
            [
                ("me@work.com", "Team"),
                ("someone@gmail.com", "someone@gmail.com")
            ]
        );
    }

    #[test]
    fn an_accounts_own_calendar_comes_before_its_others() {
        let holidays = GOOGLE_CALENDAR.replace(
            "DisplayName=someone@gmail.com",
            "DisplayName=Holidays in Indonesia",
        );
        let found = events(&sources(&[
            ("acct", GOOGLE_ACCOUNT),
            ("cal", GOOGLE_CALENDAR),
            ("hol", &holidays),
        ]));
        let order: Vec<_> = found.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(order, ["someone@gmail.com", "Holidays in Indonesia"]);
    }

    const LIST: &str = "[Data Source]\nDisplayName=My Tasks\nEnabled=true\nParent=acct\n\
        [Task List]\nBackendName=gtasks\nColor=#4285f4\n";
    const NEXTCLOUD: &str = "[Data Source]\nDisplayName=Personal\nEnabled=true\nParent=acct\n\
        [Authentication]\nHost=cloud.example.org\nPort=443\n\
        [WebDAV Backend]\nResourcePath=/dav/personal/\n[Task List]\nBackendName=caldav\n";

    #[test]
    fn task_lists_are_told_from_calendars() {
        let on_this_computer = PERSONAL.replace("[Calendar]", "[Task List]");
        let sources = sources(&[
            ("acct", GOOGLE_ACCOUNT),
            ("cal", GOOGLE_CALENDAR),
            ("list", LIST),
            ("system-task-list", &on_this_computer),
        ]);
        let found = lists(&sources);
        let order: Vec<_> = found
            .iter()
            .map(|(t, _)| (t.uid.as_str(), t.color.as_str()))
            .collect();
        // The desktop's own list too: Isle keeps no other copy of it, as it does of events.
        assert_eq!(order, [("system-task-list", ""), ("list", "#4285f4")]);
        assert_eq!(found[1].0.account, "someone@gmail.com");
        assert_eq!(targets(&sources, Kind::Events).len(), 1);
    }

    #[test]
    fn an_account_turned_off_offers_no_lists() {
        let off = GOOGLE_ACCOUNT.replace("CalendarEnabled=true", "CalendarEnabled=false");
        assert!(lists(&sources(&[("acct", &off), ("list", LIST)])).is_empty());
        let disabled = LIST.replace("Enabled=true", "Enabled=false");
        assert!(lists(&sources(&[("acct", GOOGLE_ACCOUNT), ("list", &disabled)])).is_empty());
    }

    #[test]
    fn a_list_that_is_a_calendar_as_well_says_so() {
        let calendar = NEXTCLOUD.replace("[Task List]", "[Calendar]");
        let other = NEXTCLOUD.replace("/dav/personal/", "/dav/tasks/");
        let elsewhere = other
            .replace("[Task List]", "[Calendar]")
            .replace("cloud.example.org", "other.example.org");
        let found = lists(&sources(&[
            ("a", NEXTCLOUD),
            ("a-calendar", &calendar),
            ("b", &other),
            ("b-elsewhere", &elsewhere),
        ]));
        let shared: Vec<_> = found
            .iter()
            .map(|(t, shared)| (t.uid.as_str(), *shared))
            .collect();
        assert_eq!(shared, [("a", true), ("b", false)]);
    }

    #[test]
    fn a_task_is_sent_alone_too() {
        let task = "BEGIN:VTODO\r\nUID:a\r\nEND:VTODO";
        assert_eq!(
            component(
                &format!("BEGIN:VCALENDAR\r\n{task}\r\nEND:VCALENDAR"),
                Kind::Tasks
            ),
            task
        );
    }

    #[tokio::test]
    async fn a_server_is_reachable_only_while_it_listens() {
        let at = |port| Target {
            uid: "cal".into(),
            name: "Calendar".into(),
            account: "me".into(),
            color: String::new(),
            server: Some(("127.0.0.1".into(), port)),
            local: false,
        };
        // A port just let go may be taken at once by another test running beside this one: tried on another.
        let mut target = at(0);
        let mut refused = false;
        for _ in 0..5 {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            target = at(listener.local_addr().unwrap().port());
            assert!(reachable(&target).await);
            drop(listener);
            if !reachable(&target).await {
                refused = true;
                break;
            }
        }
        assert!(refused, "a closed port still answered");
        assert!(
            reachable(&Target {
                server: None,
                ..target
            })
            .await
        );
    }

    #[test]
    fn translated_names_are_not_taken_for_the_name() {
        let file = key_file(BIRTHDAYS);
        assert_eq!(file["Data Source"]["DisplayName"], "Birthdays");
    }
}
