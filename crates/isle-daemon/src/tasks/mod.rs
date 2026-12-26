// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

mod eds;
mod hub;
#[cfg(test)]
mod pretend;
mod provider;
mod sp;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};
use std::time::Duration;

use isle_core::tasks::{Can, MAX_LISTS, MAX_TITLE, TitleError, clean, is_day, title};
use log::warn;
use serde::Serialize;
use tokio::sync::{Notify, watch};
use tokio::time::Instant;
use zbus::message::Header;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{Connection, fdo, interface};

use self::hub::{About, Board, Start};
use self::provider::{Provider, TaskError};
use self::sp::SuperProductivity;
use crate::caller::shell_only;
use crate::eds::Target;

/// An id longer than this is no list's or task's.
const MAX_ID: usize = 1024;
/// A list's or an account's name shows cut past this many characters.
const MAX_NAME: usize = 200;
/// The extension waits 25 s for isled: every change is answered before.
const ANSWER: Duration = Duration::from_secs(20);
/// Asked to look again sooner than this, isled lets the servers be: the page asks each time it opens.
const LOOK_AGAIN: Duration = Duration::from_secs(60);
/// Changes this close together are told as one: a list comes in many parts.
const TOGETHER: Duration = Duration::from_millis(30);

/// The tasks of the lists the user turned on, from their online accounts. They are GNOME Shell's alone to read and
/// change: unlike the rest of isled's state they are no property, which any program could read, and `Changed` says
/// only that there is something new.
pub struct TasksService {
    hub: Hub,
    looked: Mutex<Option<Instant>>,
}

/// What the service and the lists' followers share.
#[derive(Clone)]
struct Hub {
    bus: Connection,
    board: Arc<Mutex<Board>>,
    about: Arc<Mutex<HashMap<String, About>>>,
    changed: Arc<Notify>,
    /// Tells the followers that the desktop's accounts changed; listened for once there is a list to follow.
    accounts: Arc<watch::Sender<()>>,
    listening: Arc<Once>,
    sp: SuperProductivity,
}

/// A list there is to turn on, as Settings shows it.
#[derive(Serialize)]
struct Source {
    id: String,
    name: String,
    account: String,
    color: String,
    /// A calendar that takes tasks too, and may well hold none.
    calendar: bool,
    /// Kept on this computer, by GNOME, rather than in an account.
    local: bool,
    #[serde(skip)]
    target: Target,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Hub {
    /// Has the followers told as the desktop's accounts change, and the lists' names read again.
    fn listen(&self) {
        let hub = self.clone();
        self.listening.call_once(|| {
            tokio::spawn(async move {
                let news = Notify::new();
                let names = async {
                    loop {
                        news.notified().await;
                        hub.read_names().await;
                    }
                };
                let told = crate::eds::accounts_changed(&hub.bus, || {
                    hub.accounts.send_replace(());
                    news.notify_one();
                });
                tokio::select! {
                    told = told => if let Err(err) = told {
                        warn!("could not listen to the desktop's accounts: {err}");
                    },
                    () = names => {}
                }
            });
        });
    }

    /// Follows exactly `ids`, starting those not yet followed.
    fn follow(&self, ids: &[String]) {
        for start in lock(&self.board).follow(ids) {
            self.start(start);
        }
        self.changed.notify_one();
    }

    fn start(&self, start: Start) {
        let Some((provider, own)) = Provider::of(&start.id) else {
            return;
        };
        let (hub, number, own) = (self.clone(), start.number, own.to_owned());
        let say = move |event| {
            if lock(&hub.board).apply(number, event) {
                hub.changed.notify_one();
            }
        };
        match provider {
            Provider::Eds => {
                let bus = self.bus.clone();
                let accounts = self.accounts.subscribe();
                tokio::spawn(eds::watch(bus, own, say, start.look, accounts, start.stop));
            }
            // Follows its own, all at once.
            Provider::SuperProductivity => {}
        }
    }

    /// Every list there is to turn on, or `None` when the desktop couldn't say.
    async fn sources(&self) -> Option<Vec<Source>> {
        let lists = crate::eds::task_lists(&self.bus).await?;
        let mut sources: Vec<_> = lists
            .into_iter()
            .map(|(target, calendar)| Source {
                id: Provider::Eds.list_id(&target.uid),
                name: clean(&target.name, MAX_NAME),
                account: clean(&target.account, MAX_NAME),
                color: target.color.clone(),
                calendar,
                local: target.local,
                target,
            })
            .collect();
        // EDS names them in no order: each account's together, always the same.
        sources.sort_by(|a, b| (&a.account, &a.name, &a.id).cmp(&(&b.account, &b.name, &b.id)));
        Some(sources)
    }

    /// Reads the lists' names again.
    async fn read_names(&self) {
        let Some(sources) = self.sources().await else {
            return;
        };
        let about = sources
            .into_iter()
            .map(|source| {
                let about = About {
                    name: source.name,
                    account: source.account,
                    color: source.color,
                };
                (source.id, about)
            })
            .collect();
        let before = std::mem::replace(&mut *lock(&self.about), about);
        if before != *lock(&self.about) {
            self.changed.notify_one();
        }
    }

    /// `list`'s provider and own id, if the user turned it on and it can be changed so now.
    fn may<'a>(
        &self,
        list: &'a str,
        allowed: impl FnOnce(Can) -> bool,
    ) -> Result<(Provider, &'a str), TaskError> {
        let (provider, own) = Provider::of(list).ok_or(TaskError::Gone)?;
        match provider {
            Provider::Eds => lock(&self.board).may(list, allowed)?,
            Provider::SuperProductivity => self.sp.may(own, allowed)?,
        }
        Ok((provider, own))
    }
}

impl TasksService {
    pub fn new(bus: Connection) -> Self {
        let changed = Arc::default();
        Self {
            hub: Hub {
                sp: SuperProductivity::new(bus.clone(), Arc::clone(&changed)),
                bus,
                board: Arc::default(),
                about: Arc::default(),
                changed,
                accounts: Arc::new(watch::channel(()).0),
                listening: Arc::new(Once::new()),
            },
            looked: Mutex::default(),
        }
    }
}

/// Sees a change through, also when it takes longer than the extension waits: then it is told as unsure, and goes on.
async fn seen_through(
    change: impl Future<Output = Result<(), TaskError>> + Send + 'static,
) -> Result<(), TaskError> {
    match tokio::time::timeout(ANSWER, tokio::spawn(change)).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err(TaskError::Failed),
        Err(_) => Err(TaskError::Unsure),
    }
}

/// A title as typed, or why it is refused.
fn typed(text: &str) -> fdo::Result<String> {
    title(text).map_err(|err| {
        fdo::Error::InvalidArgs(match err {
            TitleError::Blank => "a task needs a title".into(),
            TitleError::TooLong => format!("a title holds at most {MAX_TITLE} characters"),
        })
    })
}

/// A due day as asked for, none for "", or why it is refused.
fn due_day(text: &str) -> fdo::Result<Option<&str>> {
    let day = (!text.is_empty()).then_some(text);
    if day.is_some_and(|day| !is_day(day)) {
        return Err(fdo::Error::InvalidArgs("a due day is YYYY-MM-DD".into()));
    }
    Ok(day)
}

/// Refuses ids no list or task could have.
fn check_ids(ids: &[&str]) -> fdo::Result<()> {
    if ids.iter().any(|id| id.is_empty() || id.len() > MAX_ID) {
        return Err(fdo::Error::InvalidArgs(
            "a list and a task id are needed".into(),
        ));
    }
    Ok(())
}

#[interface(name = "io.github.zickrian.isle.Tasks1")]
impl TasksService {
    /// The lists there are to turn on, as JSON `[{id, name, account, color, calendar, local}]`: their names only, none
    /// is opened. Anyone's to ask, as Settings is not GNOME Shell, and EDS tells anyone as much.
    async fn sources(&self) -> fdo::Result<String> {
        let sources = self.hub.sources().await.ok_or(TaskError::TimedOut)?;
        serde_json::to_string(&sources)
            .map_err(|err| fdo::Error::Failed(format!("could not write the lists: {err}")))
    }

    /// The lists worth turning on: those that can be changed, but for calendars and lists on this computer that hold
    /// no task. Opens each. Fails when none is and some could not be opened: they may be, asked again later.
    async fn suggest(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        shell_only(connection, &header).await?;
        let sources = self.hub.sources().await.ok_or(TaskError::TimedOut)?;
        // A few at a time: some have to send all they hold.
        let turns = tokio::sync::Semaphore::new(8);
        let asked = sources.iter().take(MAX_LISTS).map(async |source| {
            let _turn = turns.acquire().await;
            let worth = match Provider::of(&source.id) {
                Some((Provider::Eds, _)) => {
                    let must_hold = source.calendar || source.local;
                    eds::worth(&self.hub.bus, &source.target, must_hold).await?
                }
                Some((Provider::SuperProductivity, _)) | None => false,
            };
            Ok::<_, zbus::Error>(worth.then(|| source.id.clone()))
        });
        let worth = tokio::time::timeout(ANSWER, futures_util::future::join_all(asked))
            .await
            .map_err(|_| TaskError::TimedOut)?;
        let unseen = worth.iter().any(Result::is_err);
        let worth: Vec<String> = worth.into_iter().flatten().flatten().collect();
        if worth.is_empty() && unseen {
            return Err(TaskError::Failed.into());
        }
        Ok(worth)
    }

    /// Follows exactly these lists, in this order; the others are let go of.
    async fn set_lists(
        &self,
        lists: Vec<String>,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        if lists.iter().any(|list| {
            list.len() > MAX_ID || !matches!(Provider::of(list), Some((Provider::Eds, _)))
        }) {
            return Err(fdo::Error::InvalidArgs("no such list".into()));
        }
        self.hub.follow(&lists);
        if !lists.is_empty() {
            self.hub.listen();
            let hub = self.hub.clone();
            tokio::spawn(async move { hub.read_names().await });
        }
        Ok(())
    }

    /// The followed lists with their open tasks, as JSON (see `isle_core::tasks::TaskList`).
    async fn get(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<String> {
        shell_only(connection, &header).await?;
        let about = lock(&self.hub.about).clone();
        let zone = crate::clock::zone();
        let mut lists = lock(&self.hub.board).lists(&about, &zone);
        lists.extend(self.hub.sp.lists(&zone));
        serde_json::to_string(&lists)
            .map_err(|err| fdo::Error::Failed(format!("could not write the tasks: {err}")))
    }

    /// Adds a task to `list`, due on `due` ("YYYY-MM-DD") or, with "", never.
    async fn add(
        &self,
        list: &str,
        title: &str,
        due: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        check_ids(&[list])?;
        let title = typed(title)?;
        let due = due_day(due)?;
        match self.hub.may(list, |can| can.add)? {
            (Provider::Eds, uid) => {
                let (bus, uid) = (self.hub.bus.clone(), uid.to_owned());
                let due = due.map(str::to_owned);
                seen_through(async move { eds::add(&bus, &uid, &title, due.as_deref()).await })
                    .await?;
            }
            (Provider::SuperProductivity, own) => {
                let (sp, own) = (self.hub.sp.clone(), own.to_owned());
                let due = due.map(str::to_owned);
                seen_through(async move { sp.add(&own, &title, due.as_deref()).await }).await?;
            }
        }
        Ok(())
    }

    /// Ticks a task off, or opens it again.
    async fn set_done(
        &self,
        list: &str,
        task: &str,
        done: bool,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        check_ids(&[list, task])?;
        match self.hub.may(list, |can| can.complete)? {
            (Provider::Eds, uid) => {
                let (bus, uid, task) = (self.hub.bus.clone(), uid.to_owned(), task.to_owned());
                seen_through(async move { eds::set_done(&bus, &uid, &task, done).await }).await?;
            }
            (Provider::SuperProductivity, _) => {
                let (sp, task) = (self.hub.sp.clone(), task.to_owned());
                seen_through(async move { sp.set_done(&task, done).await }).await?;
            }
        }
        Ok(())
    }

    /// Gives a task a new title.
    async fn rename(
        &self,
        list: &str,
        task: &str,
        title: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        check_ids(&[list, task])?;
        let title = typed(title)?;
        match self.hub.may(list, |can| can.rename)? {
            (Provider::Eds, uid) => {
                let (bus, uid, task) = (self.hub.bus.clone(), uid.to_owned(), task.to_owned());
                seen_through(async move { eds::rename(&bus, &uid, &task, &title).await }).await?;
            }
            (Provider::SuperProductivity, _) => {
                let (sp, task) = (self.hub.sp.clone(), task.to_owned());
                seen_through(async move { sp.rename(&task, &title).await }).await?;
            }
        }
        Ok(())
    }

    /// Has a task due on `due` ("YYYY-MM-DD") at the time it has, or, with "", never.
    async fn set_due(
        &self,
        list: &str,
        task: &str,
        due: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        check_ids(&[list, task])?;
        let due = due_day(due)?.map(str::to_owned);
        let zone = crate::clock::zone();
        match self.hub.may(list, |can| can.due)? {
            (Provider::Eds, uid) => {
                let (bus, uid, task) = (self.hub.bus.clone(), uid.to_owned(), task.to_owned());
                seen_through(async move {
                    eds::set_due(&bus, &uid, &task, due.as_deref(), &zone).await
                })
                .await?;
            }
            (Provider::SuperProductivity, _) => {
                let (sp, task) = (self.hub.sp.clone(), task.to_owned());
                seen_through(async move { sp.set_due(&task, due.as_deref(), &zone).await }).await?;
            }
        }
        Ok(())
    }

    /// Deletes a task from its account.
    async fn remove(
        &self,
        list: &str,
        task: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        check_ids(&[list, task])?;
        match self.hub.may(list, |can| can.remove)? {
            (Provider::Eds, uid) => {
                let (bus, uid, task) = (self.hub.bus.clone(), uid.to_owned(), task.to_owned());
                seen_through(async move { eds::remove(&bus, &uid, &task).await }).await?;
            }
            (Provider::SuperProductivity, _) => {
                let (sp, task) = (self.hub.sp.clone(), task.to_owned());
                seen_through(async move { sp.remove(&task).await }).await?;
            }
        }
        Ok(())
    }

    /// Shows Super Productivity's projects too, as lists after the others; or stops. Its access token is read from
    /// the keyring, where Settings put it: it never comes this way. `timer`: the task it times shows on the closed
    /// island, so it is asked for with the page closed too.
    async fn set_super_productivity(
        &self,
        on: bool,
        timer: bool,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        self.hub.sp.show_timer(timer);
        self.hub.sp.turn(on);
        Ok(())
    }

    /// Whether the tasks are on show: Super Productivity, which tells of nothing by itself, is asked every few seconds
    /// while they are.
    async fn set_watching(
        &self,
        watching: bool,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        self.hub.sp.watch(watching);
        Ok(())
    }

    /// Super Productivity opened, closed or was just used: it is asked what is new, once.
    async fn look(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        self.hub.sp.look();
        Ok(())
    }

    /// Starts timing a task where it is kept, in place of any other timed there.
    async fn start_tracking(
        &self,
        list: &str,
        task: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        check_ids(&[list, task])?;
        self.hub.may(list, |can| can.track)?;
        let (sp, task) = (self.hub.sp.clone(), task.to_owned());
        seen_through(async move { sp.start(&task).await }).await?;
        Ok(())
    }

    /// Stops timing a task, if it is still the one being timed.
    async fn stop_tracking(
        &self,
        list: &str,
        task: &str,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        check_ids(&[list, task])?;
        self.hub.may(list, |can| can.track)?;
        let (sp, task) = (self.hub.sp.clone(), task.to_owned());
        seen_through(async move { sp.stop(&task).await }).await?;
        Ok(())
    }

    /// Has the followed lists' servers asked for news, at most once a minute; those that fail, each time.
    async fn refresh(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        self.hub.sp.look();
        let now = Instant::now();
        let mut looked = lock(&self.looked);
        let all = looked.is_none_or(|at| now.duration_since(at) >= LOOK_AGAIN);
        lock(&self.hub.board).look_again(all);
        if all {
            *looked = Some(now);
            // The time zone may be another by now, and the tasks due at another time by it.
            self.hub.changed.notify_one();
            let hub = self.hub.clone();
            tokio::spawn(async move { hub.read_names().await });
        }
        Ok(())
    }

    /// Something in `Get` is new.
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Tells the extension of changes, until isled stops.
pub async fn run(iface: InterfaceRef<TasksService>) {
    let changed = iface.get().await.hub.changed.clone();
    loop {
        changed.notified().await;
        tokio::time::sleep(TOGETHER).await;
        if let Err(err) = TasksService::changed(iface.signal_emitter()).await {
            warn!("could not tell of new tasks: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use futures_util::StreamExt;
    use serde_json::{Value, json};
    use zbus::Connection;

    use super::pretend::{Bus, calls, holding, private_bus, serve};
    use super::*;

    const PATH: &str = "/isle";
    const NAME: &str = "io.github.zickrian.isle.Tasks1";

    /// isled with the service, and GNOME Shell and another program beside it.
    struct Desk {
        isled: Connection,
        shell: Connection,
        other: Connection,
    }

    impl Desk {
        async fn new(bus: &Bus) -> Self {
            let isled = bus.connect().await;
            isled
                .object_server()
                .at(PATH, TasksService::new(isled.clone()))
                .await
                .unwrap();
            tokio::spawn(run(isled.object_server().interface(PATH).await.unwrap()));
            let shell = bus.connect().await;
            shell.request_name("org.gnome.Shell").await.unwrap();
            Self {
                isled,
                shell,
                other: bus.connect().await,
            }
        }

        async fn call<B>(
            &self,
            from: &Connection,
            method: &str,
            body: &B,
        ) -> Result<zbus::Message, (String, String)>
        where
            B: serde::Serialize + zbus::wire::DynamicType,
        {
            use zbus::DBusError;

            let to = self.isled.unique_name().unwrap().as_str();
            from.call_method(Some(to), PATH, Some(NAME), method, body)
                .await
                .map_err(|err| match err {
                    zbus::Error::MethodError(name, words, _) => {
                        (name.to_string(), words.unwrap_or_default())
                    }
                    zbus::Error::FDO(err) => (
                        err.name().to_string(),
                        err.description().unwrap_or_default().to_owned(),
                    ),
                    err => panic!("{err}"),
                })
        }

        async fn lists(&self) -> Value {
            let reply = self.call(&self.shell, "Get", &()).await.unwrap();
            serde_json::from_str(&reply.body().deserialize::<String>().unwrap()).unwrap()
        }

        /// The lists once `wanted` holds of them.
        async fn once(&self, wanted: impl Fn(&Value) -> bool) -> Value {
            for _ in 0..100 {
                let lists = self.lists().await;
                if wanted(&lists) {
                    return lists;
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
            panic!("not in time: {}", self.lists().await);
        }
    }

    #[tokio::test]
    async fn only_gnome_shell_reads_or_changes_tasks() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        let _eds = serve(&bus, &server).await;
        let desk = Desk::new(&bus).await;
        let denied = |answer: Result<zbus::Message, (String, String)>| {
            assert_eq!(
                answer.unwrap_err().0,
                "org.freedesktop.DBus.Error.AccessDenied"
            );
        };
        let from = &desk.other;
        denied(desk.call(from, "Get", &()).await);
        denied(desk.call(from, "Suggest", &()).await);
        denied(desk.call(from, "Refresh", &()).await);
        denied(desk.call(from, "SetLists", &(vec!["eds:home"],)).await);
        denied(desk.call(from, "Add", &("eds:home", "x", "")).await);
        denied(desk.call(from, "SetDone", &("eds:home", "a", true)).await);
        denied(desk.call(from, "Rename", &("eds:home", "a", "x")).await);
        denied(desk.call(from, "SetDue", &("eds:home", "a", "")).await);
        denied(desk.call(from, "Remove", &("eds:home", "a")).await);
        assert!(server.lock().unwrap().calls.is_empty());
    }

    #[tokio::test]
    async fn nothing_is_opened_until_a_list_is_chosen() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        let _eds = serve(&bus, &server).await;
        let desk = Desk::new(&bus).await;
        let reply = desk.call(&desk.shell, "Sources", &()).await.unwrap();
        let sources: Value =
            serde_json::from_str(&reply.body().deserialize::<String>().unwrap()).unwrap();
        assert_eq!(
            sources,
            json!([{"id": "eds:home", "name": "Home", "account": "Home", "color": "", "calendar": false, "local": true}])
        );
        assert_eq!(desk.lists().await, json!([]));
        assert!(server.lock().unwrap().calls.is_empty());
    }

    #[tokio::test]
    async fn a_chosen_list_shows_and_tells_of_its_changes() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        let _eds = serve(&bus, &server).await;
        let desk = Desk::new(&bus).await;
        let rule = zbus::MatchRule::builder()
            .interface(NAME)
            .member("Changed")
            .build()
            .unwrap();
        let mut changed = zbus::MessageStream::for_match_rule(rule, &desk.other, None)
            .await
            .unwrap();
        desk.call(&desk.shell, "SetLists", &(vec!["eds:home"],))
            .await
            .unwrap();
        let lists = desk
            .once(|lists| lists[0]["state"] == "ready" && lists[0]["name"] == "Home")
            .await;
        assert_eq!(lists[0]["tasks"][0]["title"], "a");
        // Told to all, so it says nothing but that.
        let told = tokio::time::timeout(Duration::from_secs(2), changed.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(told.body().is_empty());

        desk.call(&desk.shell, "SetDone", &("eds:home", "a", true))
            .await
            .unwrap();
        desk.call(
            &desk.shell,
            "Add",
            &("eds:home", " Buy milk ", "2026-12-31"),
        )
        .await
        .unwrap();
        assert!(calls(&server, "Create")[0].contains("SUMMARY:Buy milk\r\n"));
        assert_eq!(calls(&server, "Modify").len(), 1);
        desk.call(&desk.shell, "SetDue", &("eds:home", "a", "2026-12-31"))
            .await
            .unwrap();
        assert!(calls(&server, "Modify")[1].contains("DUE;VALUE=DATE:20261231"));

        desk.call(&desk.shell, "SetLists", &(Vec::<&str>::new(),))
            .await
            .unwrap();
        assert_eq!(desk.lists().await, json!([]));
    }

    #[tokio::test]
    async fn what_is_asked_is_checked_first() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        let _eds = serve(&bus, &server).await;
        let desk = Desk::new(&bus).await;
        let shell = &desk.shell;
        desk.call(shell, "SetLists", &(vec!["eds:home"],))
            .await
            .unwrap();
        desk.once(|lists| lists[0]["state"] == "ready").await;
        let invalid = |answer: Result<zbus::Message, (String, String)>| {
            assert_eq!(
                answer.unwrap_err().0,
                "org.freedesktop.DBus.Error.InvalidArgs"
            );
        };
        invalid(desk.call(shell, "SetLists", &(vec!["other:home"],)).await);
        invalid(
            desk.call(
                shell,
                "SetLists",
                &(vec![format!("eds:{}", "x".repeat(2000))],),
            )
            .await,
        );
        invalid(desk.call(shell, "Add", &("eds:home", " ", "")).await);
        invalid(
            desk.call(shell, "Add", &("eds:home", "x".repeat(501), ""))
                .await,
        );
        invalid(
            desk.call(shell, "Add", &("eds:home", "x", "tomorrow"))
                .await,
        );
        invalid(desk.call(shell, "Rename", &("eds:home", "a", "\n")).await);
        invalid(
            desk.call(shell, "SetDue", &("eds:home", "a", "2026-02-30"))
                .await,
        );
        invalid(desk.call(shell, "SetDue", &("eds:home", "", "")).await);
        invalid(desk.call(shell, "SetDone", &("eds:home", "", true)).await);
        // A list there is, but not one the user turned on.
        let (_, words) = desk
            .call(shell, "Remove", &("eds:work", "a"))
            .await
            .unwrap_err();
        assert_eq!(words, "it's no longer in the list");
        assert!(
            calls(&server, "Modify").is_empty()
                && calls(&server, "Create").is_empty()
                && calls(&server, "Remove").is_empty()
        );
    }

    #[tokio::test]
    async fn looking_again_is_held_to_once_a_minute() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        let _eds = serve(&bus, &server).await;
        let desk = Desk::new(&bus).await;
        desk.call(&desk.shell, "SetLists", &(vec!["eds:home"],))
            .await
            .unwrap();
        desk.once(|lists| lists[0]["state"] == "ready").await;
        for _ in 0..3 {
            desk.call(&desk.shell, "Refresh", &()).await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(calls(&server, "Refresh").len(), 1);
    }

    #[tokio::test]
    async fn lists_worth_turning_on_are_those_that_can_be_changed() {
        let bus = private_bus!();
        let server = holding(&["a"]);
        let _eds = serve(&bus, &server).await;
        let desk = Desk::new(&bus).await;
        let suggested = async || {
            let reply = desk.call(&desk.shell, "Suggest", &()).await.unwrap();
            reply.body().deserialize::<Vec<String>>().unwrap()
        };
        assert_eq!(suggested().await, ["eds:home"]);
        // One on this computer that holds nothing is every GNOME's, not one the user keeps.
        let held = std::mem::take(&mut server.lock().unwrap().objects);
        assert!(suggested().await.is_empty());
        server.lock().unwrap().objects = held;
        server.lock().unwrap().read_only = true;
        assert!(suggested().await.is_empty());
        // One that can't be opened yet is no answer: the extension asks again.
        server.lock().unwrap().fails = Some("open");
        assert!(desk.call(&desk.shell, "Suggest", &()).await.is_err());
    }
}
