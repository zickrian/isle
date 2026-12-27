// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Super Productivity's tasks, each project a list, and the task it is timing. Its local API tells of nothing by
//! itself, so it is asked: every few seconds while the page is open or a task is being timed, and else only as the
//! extension sees it open, close or lose the focus.

mod client;
#[cfg(test)]
mod pretend;
mod token;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use isle_core::super_productivity::{self as sp, Item, NO_PROJECT, Project, Status};
use isle_core::tasks::{Can, State, TaskList, Tracked};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use oo7::Secret;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::{Notify, oneshot};
use ureq::http::Method;
use zbus::Connection;

use self::client::{PORT, Trouble};
use super::hub::{moved_to, settle};
use super::provider::{Provider, TaskError};
use crate::assistant::keyring::{self, Changes};

/// Asked this often with the page open.
const OPEN: Duration = Duration::from_secs(5);
/// And with a task being timed, for it to end or be another.
const TIMING: Duration = Duration::from_secs(15);
/// While it starts, or the keyring does, asked after 2 s, 4 s, 8 s...: this many times.
const TRIES: u32 = 5;
/// So many answers missed in a row change nothing on show: it was only slow.
const PATIENCE: u32 = 2;
/// The one list there is before any of its own were read. No project's id has a space.
const ITSELF: &str = "not read";

/// Super Productivity, followed while it is turned on.
#[derive(Clone)]
pub struct SuperProductivity(Arc<Shared>);

struct Shared {
    port: u16,
    bus: Connection,
    known: Mutex<Known>,
    /// Kept while it works, so the keyring is not asked each time.
    token: Mutex<Option<Secret>>,
    watching: AtomicBool,
    /// The task being timed shows on the closed island.
    timer: AtomicBool,
    look: Notify,
    changed: Arc<Notify>,
}

#[derive(Default)]
struct Known {
    /// Dropped to stop its follower; `None` while it is turned off.
    stop: Option<oneshot::Sender<()>>,
    now: Now,
}

/// What it last said.
#[derive(Clone, PartialEq)]
struct Now {
    state: State,
    lists: Vec<TaskList>,
    /// With its list's own id.
    tracked: Option<(String, Tracked)>,
}

impl Default for Now {
    fn default() -> Self {
        Self {
            state: State::Loading,
            lists: Vec::new(),
            tracked: None,
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SuperProductivity {
    /// `changed` is told of all that is new.
    pub fn new(bus: Connection, changed: Arc<Notify>) -> Self {
        Self::at(PORT, bus, changed)
    }

    fn at(port: u16, bus: Connection, changed: Arc<Notify>) -> Self {
        Self(Arc::new(Shared {
            port,
            bus,
            known: Mutex::default(),
            token: Mutex::default(),
            watching: AtomicBool::new(false),
            timer: AtomicBool::new(false),
            look: Notify::new(),
            changed,
        }))
    }

    /// Follows it, or stops and forgets all of it.
    pub fn turn(&self, on: bool) {
        let mut known = lock(&self.0.known);
        if on == known.stop.is_some() {
            return;
        }
        *known = Known::default();
        *lock(&self.0.token) = None;
        if on {
            let (stop, stopped) = oneshot::channel();
            known.stop = Some(stop);
            tokio::spawn(self.clone().follow(stopped));
        } else {
            // The page says so again once it is on.
            self.0.watching.store(false, Ordering::Relaxed);
        }
        drop(known);
        self.0.changed.notify_one();
    }

    /// Whether its tasks are on show, which keeps them fresh.
    pub fn watch(&self, watching: bool) {
        self.0.watching.store(watching, Ordering::Relaxed);
        if watching {
            self.look();
        }
    }

    /// Whether the task it times shows with the page closed too: asked for meanwhile, or else not at all.
    pub fn show_timer(&self, shows: bool) {
        if self.0.timer.swap(shows, Ordering::Relaxed) != shows {
            self.look();
        }
    }

    /// Has it asked now.
    pub fn look(&self) {
        self.0.look.notify_one();
    }

    /// Its projects as lists; one of its own name, telling its state, before any were read. None while it is off.
    pub fn lists(&self, zone: &TimeZone) -> Vec<TaskList> {
        let known = lock(&self.0.known);
        if known.stop.is_none() {
            return Vec::new();
        }
        let Now {
            state,
            mut lists,
            tracked,
        } = known.now.clone();
        drop(known);
        if lists.is_empty() {
            lists.push(TaskList {
                id: Provider::SuperProductivity.list_id(ITSELF),
                name: sp::NAME.into(),
                account: sp::NAME.into(),
                color: String::new(),
                can: Can::default(),
                state,
                tasks: Vec::new(),
                tracked: None,
            });
        }
        for list in &mut lists {
            list.state = state;
            settle(&mut list.tasks, zone);
        }
        if let Some((own, tracked)) = tracked {
            let id = Provider::SuperProductivity.list_id(&own);
            let at = lists.iter().position(|list| list.id == id);
            // One in a project put away since is told all the same, in no colour.
            let color = at.map_or(String::new(), |at| lists[at].color.clone());
            lists[at.unwrap_or(0)].tracked = Some(Tracked { color, ..tracked });
        }
        lists
    }

    /// Whether list `own` can be changed so now, or why not.
    pub fn may(&self, own: &str, allowed: impl FnOnce(Can) -> bool) -> Result<(), TaskError> {
        let known = lock(&self.0.known);
        match known.now.state {
            _ if known.stop.is_none() => return Err(TaskError::Gone),
            State::Ready => {}
            State::Offline => return Err(TaskError::NotOpen),
            State::SignedOut => return Err(TaskError::Token),
            State::Locked => return Err(TaskError::Locked),
            State::Loading | State::Unavailable => return Err(TaskError::Failed),
        }
        let id = Provider::SuperProductivity.list_id(own);
        match known.now.lists.iter().find(|list| list.id == id) {
            Some(list) if allowed(list.can) => Ok(()),
            Some(_) => Err(TaskError::ReadOnly),
            None => Err(TaskError::Gone),
        }
    }

    async fn follow(self, mut stop: oneshot::Receiver<()>) {
        let keyring = Changes::of(&self.0.bus, &[keyring::ITEMS, keyring::KEYRINGS]).await;
        let mut whole = true;
        let mut tries = 0;
        loop {
            // Stopped before all: another may follow already, and what comes is for it.
            let read = tokio::select! {
                biased;
                _ = &mut stop => return,
                read = self.read(whole) => read,
            };
            let pause = self.take(read, &mut tries);
            whole = tokio::select! {
                biased;
                _ = &mut stop => return,
                () = self.0.look.notified() => {
                    tries = 0;
                    true
                }
                () = tokio::time::sleep(pause.unwrap_or_default()), if pause.is_some() => {
                    // Timed with the page closed, only that is asked for; all of it if the last answer was missed.
                    tries > 0
                        || self.0.watching.load(Ordering::Relaxed)
                        || lock(&self.0.known).now.state != State::Ready
                }
                // The token put there, replaced or taken away; or its keyring unlocked.
                () = keyring.next() => {
                    *lock(&self.0.token) = None;
                    true
                }
            };
        }
    }

    /// Takes in what was `read`; returns how long until it is asked again, if it is.
    fn take(&self, read: Result<Now, Trouble>, tries: &mut u32) -> Option<Duration> {
        let mut known = lock(&self.0.known);
        // Turned off meanwhile.
        known.stop.as_ref()?;
        let mut now = known.now.clone();
        let mut starts = false;
        match read {
            Ok(read) => {
                let told = now.tracked.take();
                now = read;
                // Read again each few seconds: told again only if its time is another than the extension counts.
                if let (Some((list, old)), Some((own, new))) = (told, &now.tracked)
                    && list == *own
                    && old.foretells(new)
                {
                    now.tracked = Some((list, old));
                }
                *tries = 0;
            }
            Err(Trouble::Failed) if now.state == State::Ready && *tries < PATIENCE => starts = true,
            Err(trouble) => {
                now.tracked = None;
                now.state = match trouble {
                    Trouble::Token => State::SignedOut,
                    Trouble::Locked => State::Locked,
                    Trouble::Closed => State::Offline,
                    Trouble::Starting => State::Loading,
                    Trouble::Gone | Trouble::Unsure | Trouble::Failed => State::Unavailable,
                };
                starts = trouble != Trouble::Token && *tries < TRIES;
            }
        }
        let timing = now.tracked.is_some();
        let ready = now.state == State::Ready;
        if known.now != now {
            known.now = now;
            self.0.changed.notify_one();
        }
        if starts {
            *tries += 1;
            return Some(Duration::from_secs(1 << *tries));
        }
        if self.0.watching.load(Ordering::Relaxed) {
            Some(OPEN)
        } else {
            (ready && timing && self.0.timer.load(Ordering::Relaxed)).then_some(TIMING)
        }
    }

    /// Asks it for the task being timed, and for the `whole` of its lists.
    async fn read(&self, whole: bool) -> Result<Now, Trouble> {
        let status: Status = self.ask(Method::GET, "/status", None).await?;
        let tracked = status.tracked(Timestamp::now().as_millisecond().unsigned_abs());
        let lists = if whole {
            let projects: Vec<Value> = self.ask(Method::GET, "/projects", None).await?;
            let items: Vec<Value> = self.ask(Method::GET, "/tasks", None).await?;
            sp::lists(
                &sp::readable::<Project>(projects),
                &sp::readable::<Item>(items),
                |own| Provider::SuperProductivity.list_id(own),
            )
        } else {
            lock(&self.0.known).now.lists.clone()
        };
        Ok(Now {
            state: State::Ready,
            lists,
            tracked,
        })
    }

    async fn ask<T: DeserializeOwned + Send + 'static>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T, Trouble> {
        let kept = lock(&self.0.token).clone();
        let token = match kept {
            Some(token) => token,
            None => {
                let token = token::read(&self.0.bus).await?;
                *lock(&self.0.token) = Some(token.clone());
                token
            }
        };
        let (port, path) = (self.0.port, path.to_owned());
        let asked = tokio::task::spawn_blocking(move || {
            client::ask(port, &token, method, &path, body.as_ref())
        });
        let answer = asked.await.unwrap_or(Err(Trouble::Failed));
        if matches!(answer, Err(Trouble::Token)) {
            // Another may be in the keyring by the next time.
            *lock(&self.0.token) = None;
        }
        answer
    }

    /// Makes a change, and has what came of it read.
    async fn change(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<(), TaskError> {
        let changed = self.ask::<Value>(method, path, body).await;
        self.look();
        changed.map(drop).map_err(TaskError::from)
    }

    /// Its title is taken as typed: "+project" or "#tag" in it is no command, as the app would have it.
    pub async fn add(&self, own: &str, title: &str, due: Option<&str>) -> Result<(), TaskError> {
        let mut task = json!({"title": title, "projectId": own, "isIgnoreShortSyntax": true});
        if own == NO_PROJECT {
            return Err(TaskError::ReadOnly);
        }
        if let Some(due) = due {
            task["dueDay"] = due.into();
        }
        self.change(Method::POST, "/tasks", Some(task)).await
    }

    pub async fn set_done(&self, task: &str, done: bool) -> Result<(), TaskError> {
        let done = json!({"isDone": done});
        self.change(Method::PATCH, &path(task, "")?, Some(done))
            .await
    }

    pub async fn rename(&self, task: &str, title: &str) -> Result<(), TaskError> {
        let title = json!({"title": title, "isIgnoreShortSyntax": true});
        self.change(Method::PATCH, &path(task, "")?, Some(title))
            .await
    }

    /// Has a task due on another day of the user's, in `zone`, at the time it has there now; or never.
    pub async fn set_due(
        &self,
        task: &str,
        day: Option<&str>,
        zone: &TimeZone,
    ) -> Result<(), TaskError> {
        let path = path(task, "")?;
        let item: Item = self.ask(Method::GET, &path, None).await?;
        let due = match (item.moment(), day) {
            (None, day) => json!({"dueDay": day}),
            (Some(_), None) => json!({"dueDay": null, "dueWithTime": null}),
            (Some(at), Some(day)) => {
                let at = moved_to(at, day, zone).ok_or(TaskError::Failed)?;
                json!({"dueWithTime": at.as_millisecond()})
            }
        };
        self.change(Method::PATCH, &path, Some(due)).await
    }

    /// Deletes a task, but for one with subtasks, which would go with it unseen.
    pub async fn remove(&self, task: &str) -> Result<(), TaskError> {
        let path = path(task, "")?;
        let item: Item = self.ask(Method::GET, &path, None).await?;
        if !item.sub_task_ids.is_empty() {
            return Err(TaskError::Parent);
        }
        self.change(Method::DELETE, &path, None).await
    }

    /// Starts timing a task, unless another device times one: it would be taken from there.
    pub async fn start(&self, task: &str) -> Result<(), TaskError> {
        let path = path(task, "/start")?;
        let status: Status = self.ask(Method::GET, "/status", None).await?;
        if status.elsewhere().is_some() {
            return Err(TaskError::Elsewhere);
        }
        self.change(Method::POST, &path, None).await
    }

    /// Stops timing `task`; one it has gone on to since is let be.
    pub async fn stop(&self, task: &str) -> Result<(), TaskError> {
        let status: Status = self.ask(Method::GET, "/status", None).await?;
        if status
            .tracked(0)
            .is_none_or(|(_, tracked)| tracked.task != task)
        {
            self.look();
            return Ok(());
        }
        self.change(Method::POST, "/task-control/stop", None).await
    }
}

/// `task`'s address, with `rest` after it.
fn path(task: &str, rest: &str) -> Result<String, TaskError> {
    if sp::is_id(task) {
        Ok(format!("/tasks/{task}{rest}"))
    } else {
        Err(TaskError::Gone)
    }
}

impl From<Trouble> for TaskError {
    fn from(trouble: Trouble) -> Self {
        match trouble {
            Trouble::Closed | Trouble::Starting => Self::NotOpen,
            Trouble::Token => Self::Token,
            Trouble::Locked => Self::Locked,
            Trouble::Gone => Self::Gone,
            Trouble::Unsure => Self::Unsure,
            Trouble::Failed => Self::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::pretend::{Bus, private_bus};
    use super::pretend::App;
    use super::*;

    /// An app with one project and one task, timed if `timing`.
    fn app(timing: bool) -> App {
        App::with(move |request| {
            let task = json!({"id": "a", "title": "Write", "projectId": "p", "timeSpent": 1000, "subTaskIds": []});
            let parent = json!({"id": "b", "title": "Big", "projectId": "p", "subTaskIds": ["c"]});
            let data = match request.split(' ').take(2).collect::<Vec<_>>()[..] {
                ["GET", "/status"] => {
                    json!({"currentTask": if timing { task } else { Value::Null }, "trackingOnOtherDevice": null})
                }
                ["GET", "/projects"] => {
                    json!([{"id": "p", "title": "Isle", "theme": {"primary": "#112233"}}])
                }
                ["GET", "/tasks"] => json!([task, parent]),
                ["GET", "/tasks/b"] => parent,
                ["GET", "/tasks/a"] => task,
                _ => json!({}),
            };
            (
                200,
                String::new(),
                json!({"ok": true, "data": data}).to_string(),
            )
        })
    }

    async fn on(bus: &Bus, port: u16, token: Option<&str>) -> SuperProductivity {
        let sp = SuperProductivity::at(port, bus.connect().await, Arc::default());
        sp.turn(true);
        // As if the keyring had it: there is none on a private bus.
        *lock(&sp.0.token) = token.map(Secret::text);
        sp
    }

    async fn once(sp: &SuperProductivity, wanted: impl Fn(&[TaskList]) -> bool) -> Vec<TaskList> {
        for _ in 0..200 {
            let lists = sp.lists(&TimeZone::UTC);
            if wanted(&lists) {
                return lists;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("never so: {:?}", sp.lists(&TimeZone::UTC));
    }

    #[tokio::test]
    async fn its_projects_are_lists_and_the_timed_task_is_told() {
        let bus = private_bus!();
        let app = app(true);
        let sp = on(&bus, app.port, Some("good")).await;
        let lists = once(&sp, |lists| lists[0].state == State::Ready).await;
        assert_eq!((lists[0].id.as_str(), lists[0].tasks.len()), ("sp:p", 2));
        let tracked = lists[0].tracked.as_ref().unwrap();
        assert_eq!(
            (tracked.title.as_str(), tracked.color.as_str()),
            ("Write", "#112233")
        );
        assert!(sp.may("p", |can| can.track).is_ok());
        assert_eq!(sp.may("other", |_| true), Err(TaskError::Gone));
        sp.turn(false);
        assert!(sp.lists(&TimeZone::UTC).is_empty());
        assert_eq!(sp.may("p", |_| true), Err(TaskError::Gone));
    }

    #[tokio::test]
    async fn at_rest_it_is_not_asked_until_told_to_look() {
        let bus = private_bus!();
        let app = app(false);
        let sp = on(&bus, app.port, Some("good")).await;
        once(&sp, |lists| lists[0].state == State::Ready).await;
        tokio::time::pause();
        tokio::time::sleep(Duration::from_secs(3600)).await;
        tokio::time::resume();
        assert_eq!(app.asked().len(), 3);
        sp.look();
        for _ in 0..100 {
            if app.asked().len() == 6 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("asked {} times", app.asked().len());
    }

    #[tokio::test]
    async fn a_timed_task_that_does_not_show_is_not_asked_for() {
        let bus = private_bus!();
        let app = app(true);
        let sp = on(&bus, app.port, Some("good")).await;
        once(&sp, |lists| lists[0].tracked.is_some()).await;
        assert_eq!(sp.take(sp.read(false).await, &mut 0), None);
        sp.show_timer(true);
        assert_eq!(sp.take(sp.read(false).await, &mut 0), Some(TIMING));
        sp.watch(true);
        assert_eq!(sp.take(sp.read(false).await, &mut 0), Some(OPEN));
    }

    #[tokio::test]
    async fn turned_off_and_on_again_it_is_not_still_watched() {
        let bus = private_bus!();
        let app = app(false);
        let sp = on(&bus, app.port, Some("good")).await;
        sp.watch(true);
        sp.turn(false);
        // The page closed meanwhile, with nothing to say of it.
        sp.turn(true);
        assert!(!sp.0.watching.load(Ordering::Relaxed));
    }

    #[tokio::test]
    async fn without_a_token_or_the_app_it_says_so() {
        let bus = private_bus!();
        let app = app(false);
        let sp = on(&bus, app.port, None).await;
        // No keyring on this bus.
        let lists = once(&sp, |lists| lists[0].state == State::Locked).await;
        assert_eq!(lists[0].name, "Super Productivity");
        assert_eq!(sp.may(ITSELF, |_| true), Err(TaskError::Locked));
        assert!(app.asked().is_empty());
        let refuses = App::answering(401, r#"{"ok":false,"error":{"code":"UNAUTHORIZED"}}"#);
        let sp = on(&bus, refuses.port, Some("old")).await;
        once(&sp, |lists| lists[0].state == State::SignedOut).await;
        assert_eq!(sp.may(ITSELF, |_| true), Err(TaskError::Token));
        // Nothing of ours listens on port 1.
        let sp = on(&bus, 1, Some("good")).await;
        once(&sp, |lists| lists[0].state == State::Offline).await;
        assert_eq!(sp.may(ITSELF, |_| true), Err(TaskError::NotOpen));
    }

    #[tokio::test]
    async fn changes_go_out_as_the_app_takes_them() {
        let bus = private_bus!();
        let app = app(true);
        let sp = on(&bus, app.port, Some("good")).await;
        sp.add("p", "Call #mum +home", Some("2026-12-24"))
            .await
            .unwrap();
        sp.set_done("a", true).await.unwrap();
        sp.rename("a", "New").await.unwrap();
        sp.remove("a").await.unwrap();
        sp.start("a").await.unwrap();
        sp.stop("a").await.unwrap();
        assert_eq!(sp.remove("b").await, Err(TaskError::Parent));
        assert_eq!(sp.start("../status").await, Err(TaskError::Gone));
        let changes: Vec<_> = app
            .asked()
            .into_iter()
            .filter(|request| !request.starts_with("GET"))
            .map(|request| {
                let line = request.lines().next().unwrap().replace(" HTTP/1.1", "");
                format!("{line} {}", request.split("\r\n\r\n").nth(1).unwrap())
            })
            .collect();
        assert_eq!(
            changes,
            [
                r##"POST /tasks {"title":"Call #mum +home","projectId":"p","isIgnoreShortSyntax":true,"dueDay":"2026-12-24"}"##,
                r#"PATCH /tasks/a {"isDone":true}"#,
                r#"PATCH /tasks/a {"title":"New","isIgnoreShortSyntax":true}"#,
                "DELETE /tasks/a ",
                "POST /tasks/a/start ",
                "POST /task-control/stop ",
            ]
        );
    }

    #[tokio::test]
    async fn another_day_keeps_the_time_a_task_has_there() {
        let bus = private_bus!();
        // 16:30 in Guayaquil on the 24th.
        let app = App::with(|request| {
            let task = if request.contains("/tasks/timed") {
                json!({"id": "timed", "dueWithTime": 1_798_147_800_000_i64})
            } else {
                json!({"id": "plain", "dueDay": "2026-12-24"})
            };
            let body = json!({"ok": true, "data": task}).to_string();
            (200, String::new(), body)
        });
        let sp = SuperProductivity::at(app.port, bus.connect().await, Arc::default());
        *lock(&sp.0.token) = Some(Secret::text("good"));
        let zone = TimeZone::get("America/Guayaquil").unwrap();
        for (task, day) in [
            ("plain", Some("2026-12-31")),
            ("plain", None),
            ("timed", Some("2026-12-25")),
            ("timed", None),
        ] {
            sp.set_due(task, day, &zone).await.unwrap();
        }
        assert_eq!(sp.set_due("../x", None, &zone).await, Err(TaskError::Gone));
        let sent: Vec<_> = app
            .asked()
            .into_iter()
            .filter(|request| request.starts_with("PATCH"))
            .map(|request| request.split("\r\n\r\n").nth(1).unwrap().to_owned())
            .collect();
        assert_eq!(
            sent,
            [
                r#"{"dueDay":"2026-12-31"}"#,
                r#"{"dueDay":null}"#,
                r#"{"dueWithTime":1798234200000}"#,
                r#"{"dueDay":null,"dueWithTime":null}"#,
            ]
        );
    }

    #[tokio::test]
    async fn a_task_timed_on_another_device_is_not_taken_from_it() {
        let bus = private_bus!();
        let app = App::answering(
            200,
            r#"{"ok":true,"data":{"trackingOnOtherDevice":{"taskId":"a","deviceLabel":"Phone"}}}"#,
        );
        let sp = SuperProductivity::at(app.port, bus.connect().await, Arc::default());
        *lock(&sp.0.token) = Some(Secret::text("good"));
        assert_eq!(sp.start("a").await, Err(TaskError::Elsewhere));
        assert!(app.asked().iter().all(|request| request.starts_with("GET")));
    }

    #[tokio::test]
    async fn one_answer_missed_takes_nothing_off_the_island() {
        let bus = private_bus!();
        let sp = SuperProductivity::at(1, bus.connect().await, Arc::default());
        lock(&sp.0.known).stop = Some(oneshot::channel().0);
        let tracked = Tracked {
            task: "a".into(),
            title: "Write".into(),
            color: String::new(),
            spent_ms: 0,
            estimate_ms: 0,
            at_ms: 0,
        };
        let now = Now {
            state: State::Ready,
            lists: Vec::new(),
            tracked: Some(("p".into(), tracked)),
        };
        let mut tries = 0;
        sp.take(Ok(now), &mut tries);
        for (state, timed) in [
            (State::Ready, true),
            (State::Ready, true),
            (State::Unavailable, false),
        ] {
            assert!(sp.take(Err(Trouble::Failed), &mut tries).is_some());
            let known = lock(&sp.0.known).now.clone();
            assert_eq!((known.state, known.tracked.is_some()), (state, timed));
        }
    }

    #[tokio::test]
    async fn only_the_task_it_was_asked_of_is_stopped() {
        let bus = private_bus!();
        let app = app(true);
        let sp = on(&bus, app.port, Some("good")).await;
        // Another is timed there by now.
        sp.stop("b").await.unwrap();
        assert!(
            !app.asked()
                .iter()
                .any(|request| request.starts_with("POST"))
        );
        sp.stop("a").await.unwrap();
        assert!(
            app.asked()
                .iter()
                .any(|request| request.starts_with("POST /task-control/stop"))
        );
    }

    #[tokio::test]
    async fn a_keyring_telling_much_at_once_does_not_hold_the_bus_up() {
        let bus = private_bus!();
        let sp = on(&bus, 1, None).await;
        once(&sp, |lists| lists[0].state != State::Loading).await;
        let other = bus.connect().await;
        for _ in 0..300 {
            other
                .emit_signal(None::<&str>, "/x", keyring::ITEMS, "ItemChanged", &())
                .await
                .unwrap();
        }
        let asked = sp.0.bus.call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "GetId",
            &(),
        );
        let answer = tokio::time::timeout(Duration::from_secs(3), asked).await;
        assert!(answer.expect("no answer").is_ok());
    }

    #[tokio::test]
    async fn lists_missed_once_are_read_again() {
        let bus = private_bus!();
        let reads = std::sync::atomic::AtomicUsize::new(0);
        let app = App::with(move |request| {
            let lists = request.starts_with("GET /tasks");
            if lists && reads.fetch_add(1, Ordering::Relaxed) == 1 {
                return (500, String::new(), String::new());
            }
            let data = if request.starts_with("GET /status") {
                json!({})
            } else {
                json!([])
            };
            (
                200,
                String::new(),
                json!({"ok": true, "data": data}).to_string(),
            )
        });
        let sp = on(&bus, app.port, Some("good")).await;
        once(&sp, |lists| lists[0].state == State::Ready).await;
        sp.look();
        tokio::time::sleep(Duration::from_millis(3000)).await;
        let lists = app
            .asked()
            .iter()
            .filter(|asked| asked.starts_with("GET /tasks"))
            .count();
        assert_eq!(lists, 3);
    }
}
