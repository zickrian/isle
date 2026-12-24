// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

mod eds;
mod hub;
#[cfg(test)]
mod pretend;
mod provider;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use isle_core::tasks::{Can, MAX_LISTS, MAX_TITLE, TitleError, is_day, title};
use log::warn;
use serde::Serialize;
use tokio::sync::Notify;
use tokio::time::Instant;
use zbus::message::Header;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{Connection, fdo, interface};

use self::hub::{About, Board, Start};
use self::provider::{Provider, TaskError};
use crate::caller::shell_only;

/// An id longer than this is no list's or task's.
const MAX_ID: usize = 1024;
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
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Hub {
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
                tokio::spawn(eds::watch(bus, own, say, start.look, start.stop));
            }
        }
    }

    /// Every list there is to turn on, or `None` when the desktop couldn't say.
    async fn sources(&self) -> Option<Vec<Source>> {
        let lists = crate::eds::task_lists(&self.bus).await?;
        let sources = lists.into_iter().map(|(target, calendar)| Source {
            id: Provider::Eds.list_id(&target.uid),
            name: target.name,
            account: target.account,
            color: target.color,
            calendar,
        });
        Some(sources.collect())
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
        lock(&self.board).may(list, allowed)?;
        Provider::of(list).ok_or(TaskError::Gone)
    }
}

impl TasksService {
    pub fn new(bus: Connection) -> Self {
        Self {
            hub: Hub {
                bus,
                board: Arc::default(),
                about: Arc::default(),
                changed: Arc::default(),
            },
            looked: Mutex::default(),
        }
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
    /// The lists there are to turn on, as JSON `[{id, name, account, color, calendar}]`: their names only, none is
    /// opened.
    async fn sources(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<String> {
        shell_only(connection, &header).await?;
        let sources = self.hub.sources().await.ok_or(TaskError::TimedOut)?;
        serde_json::to_string(&sources)
            .map_err(|err| fdo::Error::Failed(format!("could not write the lists: {err}")))
    }

    /// The lists worth turning on: those that can be changed, but for calendars that hold no task. Opens each.
    async fn suggest(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        shell_only(connection, &header).await?;
        let sources = self.hub.sources().await.ok_or(TaskError::TimedOut)?;
        let asked = sources.iter().take(MAX_LISTS).map(async |source| {
            let worth = match Provider::of(&source.id) {
                Some((Provider::Eds, uid)) => eds::worth(&self.hub.bus, uid, source.calendar).await,
                None => false,
            };
            worth.then(|| source.id.clone())
        });
        let worth = futures_util::future::join_all(asked).await;
        Ok(worth.into_iter().flatten().collect())
    }

    /// Follows exactly these lists, in this order; the others are let go of.
    async fn set_lists(
        &self,
        lists: Vec<String>,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        if lists
            .iter()
            .any(|list| list.len() > MAX_ID || Provider::of(list).is_none())
        {
            return Err(fdo::Error::InvalidArgs("no such list".into()));
        }
        self.hub.follow(&lists);
        if !lists.is_empty() {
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
        let lists = lock(&self.hub.board).lists(&about);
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
        let due = (!due.is_empty()).then_some(due);
        if due.is_some_and(|due| !is_day(due)) {
            return Err(fdo::Error::InvalidArgs("a due day is YYYY-MM-DD".into()));
        }
        match self.hub.may(list, |can| can.add)? {
            (Provider::Eds, uid) => eds::add(&self.hub.bus, uid, &title, due).await?,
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
            (Provider::Eds, uid) => eds::set_done(&self.hub.bus, uid, task, done).await?,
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
            (Provider::Eds, uid) => eds::rename(&self.hub.bus, uid, task, &title).await?,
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
            (Provider::Eds, uid) => eds::remove(&self.hub.bus, uid, task).await?,
        }
        Ok(())
    }

    /// Has the followed lists' servers asked for news, at most once a minute.
    async fn refresh(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        shell_only(connection, &header).await?;
        let now = Instant::now();
        let mut looked = lock(&self.looked);
        if looked.is_none_or(|at| now.duration_since(at) >= LOOK_AGAIN)
            && lock(&self.hub.board).look_again()
        {
            *looked = Some(now);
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
            B: serde::Serialize + zbus::zvariant::DynamicType,
        {
            let to = self.isled.unique_name().unwrap().as_str();
            from.call_method(Some(to), PATH, Some(NAME), method, body)
                .await
                .map_err(|err| match err {
                    zbus::Error::MethodError(name, words, _) => {
                        (name.to_string(), words.unwrap_or_default())
                    }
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
        denied(desk.call(from, "Sources", &()).await);
        denied(desk.call(from, "Suggest", &()).await);
        denied(desk.call(from, "Refresh", &()).await);
        denied(desk.call(from, "SetLists", &(vec!["eds:home"],)).await);
        denied(desk.call(from, "Add", &("eds:home", "x", "")).await);
        denied(desk.call(from, "SetDone", &("eds:home", "a", true)).await);
        denied(desk.call(from, "Rename", &("eds:home", "a", "x")).await);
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
            json!([{"id": "eds:home", "name": "Home", "account": "Home", "color": "", "calendar": false}])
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
            .unwrap()
            .member("Changed")
            .unwrap()
            .build();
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
        server.lock().unwrap().read_only = true;
        assert!(suggested().await.is_empty());
    }
}
