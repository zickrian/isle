// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The agents' sessions, kept in memory alone while the user wants them on the island.

use std::os::fd::{FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use isle_core::agents::session::{Origin, Phase, Sessions};
use isle_core::agents::signal::Signal;
use log::debug;
use serde::{Deserialize, Serialize};
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::sync::{Notify, watch};
use tokio::task::AbortHandle;

use super::messages::Messages;

/// The longest message a hook sends: its texts are all cut well below this.
const MAX_SENT: usize = 8 * 1024;
/// Steps closer together than this are told as one.
const TOGETHER: Duration = Duration::from_millis(100);

/// What `isled --agent-hook` sends for each step.
#[derive(Debug, Serialize, Deserialize)]
pub struct Sent {
    pub from: Origin,
    pub signal: Signal,
    /// The agent's own process, if the hook found it: the session goes with it.
    #[serde(default)]
    pub agent: Option<u32>,
    /// Where that process's number counts (see `space`); an older hook does not say.
    #[serde(default)]
    pub space: Option<(u64, u64)>,
    /// A prompt that nobody typed: something woke the agent.
    #[serde(default)]
    pub woken: bool,
}

impl Sent {
    /// Read and checked: any program of the user's session can send one.
    pub fn read(json: &str) -> Result<Self, String> {
        if json.len() > MAX_SENT {
            return Err("too long".into());
        }
        let sent: Sent = serde_json::from_str(json).map_err(|err| err.to_string())?;
        Ok(Self {
            from: sent.from.checked()?,
            signal: sent.signal.checked(),
            agent: sent.agent.filter(|&pid| pid > 1),
            space: sent.space,
            woken: sent.woken,
        })
    }
}

/// Now, in ms since the epoch.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// The PID namespace this process is in, as namespaces(7) tells two apart: a number from another, a container's, is
/// some other process here, or none.
pub fn space() -> Option<(u64, u64)> {
    let space = std::fs::metadata("/proc/self/ns/pid").ok()?;
    Some((space.dev(), space.ino()))
}

/// The wait for an agent's process to end.
struct Watch {
    provider: String,
    session: String,
    pid: u32,
    task: AbortHandle,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Default)]
struct State {
    on: bool,
    sessions: Sessions,
    watches: Vec<Watch>,
}

impl State {
    /// Drops the sessions quiet for too long; whether any went, and when to look next.
    fn sweep(&mut self, now: u64) -> (bool, Option<u64>) {
        let watches = &self.watches;
        let swept = self.sessions.sweep(now, |session| {
            let mut watches = watches.iter();
            watches
                .find(|w| w.provider == session.provider && w.session == session.session)
                .map(|watch| watch.pid)
        });
        self.tidy();
        swept
    }

    /// A session gone needs no watch.
    fn tidy(&mut self) {
        let list = self.sessions.list();
        self.watches.retain(|watch| {
            list.iter()
                .any(|s| s.provider == watch.provider && s.session == watch.session)
        });
    }
}

#[derive(Default)]
pub struct Live {
    state: Mutex<State>,
    /// What the user writes to them. Locked after `state`, never before it.
    messages: Mutex<Messages>,
    changed: Notify,
    /// Whether a session's app may ask the user by itself (see app_log.rs).
    app_may_ask: watch::Sender<bool>,
}

impl Live {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn messages(&self) -> MutexGuard<'_, Messages> {
        self.messages.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn on(&self) -> bool {
        self.state().on
    }

    /// Off, nothing is kept. On, the island hears of those there are: it may have only just come.
    pub fn set(&self, on: bool) {
        let mut state = self.state();
        state.on = on;
        if state.sessions.list().is_empty() {
            return;
        }
        if !on {
            state.sessions = Sessions::default();
            state.tidy();
        }
        self.changed.notify_one();
    }

    /// `provider`'s hooks were taken out: nothing would tell how its sessions go on.
    pub fn forget(&self, provider: &str) {
        let mut state = self.state();
        if state.sessions.forget(provider) {
            state.tidy();
            self.changed.notify_one();
        }
    }

    /// The sessions as JSON, for GNOME Shell.
    pub fn json(&self) -> String {
        serde_json::to_string(self.state().sessions.list()).unwrap_or_else(|_| "[]".into())
    }

    /// What `session` is at; `None` for one not known.
    pub fn phase(&self, provider: &str, session: &str) -> Option<Phase> {
        let state = self.state();
        let mut list = state.sessions.list().iter();
        list.find(|s| s.provider == provider && s.session == session)
            .map(|s| s.phase)
    }

    /// Takes a session found open, unless its own hooks have told of it.
    pub fn opened(self: &Arc<Self>, sent: Sent) {
        // Looked for and taken at once, or a hook in between would be undone by what is older.
        let state = self.state();
        let mut known = state.sessions.list().iter();
        let (provider, session) = (&sent.from.provider, &sent.from.session);
        if !known.any(|s| s.provider == *provider && s.session == *session) {
            self.take_in(state, sent, &[]);
        }
    }

    /// Takes one step of a session, whose agent has the calls `held` on the island.
    pub fn take(self: &Arc<Self>, sent: Sent, held: &[u64]) {
        self.take_in(self.state(), sent, held);
    }

    fn take_in(self: &Arc<Self>, mut state: MutexGuard<'_, State>, sent: Sent, held: &[u64]) {
        if !state.on {
            return;
        }
        let Sent {
            from,
            signal,
            agent,
            space,
            ..
        } = sent;
        let mut changed = state.sessions.apply_holding(&from, signal, now(), held);
        state.tidy();
        // Told of once its agent had ended: nothing more would say so.
        let dead = agent.is_some_and(|pid| !self.watch(&mut state, &from, pid, space));
        if dead {
            changed |= state.sessions.gone(&from.provider, &from.session, now());
            state.tidy();
            self.messages().over(&from.provider, &from.session);
        }
        if changed {
            self.changed.notify_one();
        }
    }

    /// Whether a session's app may ask the user by itself, as it changes.
    pub fn app_may_ask(&self) -> watch::Receiver<bool> {
        self.app_may_ask.subscribe()
    }

    /// The app of the session it knows as `host` asks by itself, for what it `wants`.
    pub fn app_asked(&self, host: &str, id: &str, wants: &str) {
        if self.state().sessions.app_asked(host, id, wants, now()) {
            self.changed.notify_one();
        }
    }

    /// What an app asked by itself is answered, or taken back.
    pub fn app_answered(&self, id: &str) {
        if self.state().sessions.app_answered(id) {
            self.changed.notify_one();
        }
    }

    /// The user answered what `session` asked in `call` on the island.
    pub fn answered(&self, provider: &str, session: &str, helper: &str, call: u64) {
        if self
            .state()
            .sessions
            .answered(provider, session, helper, call)
        {
            self.changed.notify_one();
        }
    }

    /// Has the session go when process `pid` of `its` namespace ends: an agent killed says nothing. False for one that
    /// has ended already.
    fn watch(
        self: &Arc<Self>,
        state: &mut State,
        from: &Origin,
        pid: u32,
        its: Option<(u64, u64)>,
    ) -> bool {
        let same =
            |provider: &str, session: &str| provider == from.provider && session == from.session;
        let known = |watch: &Watch| same(&watch.provider, &watch.session);
        let listed = state.sessions.list().iter();
        if !listed.clone().any(|s| same(&s.provider, &s.session))
            || state.watches.iter().any(|w| known(w) && w.pid == pid)
        {
            return true;
        }
        // Resumed elsewhere: the process it had is no longer its own.
        state.watches.retain(|watch| !known(watch));
        let here = its.is_some() && its == space();
        if its.is_some() && !here {
            return true;
        }
        let process = match process(pid) {
            Ok(process) => process,
            Err(err) if here && err.raw_os_error() == Some(libc::ESRCH) => return false,
            Err(err) => {
                // Left to go once quiet, as one whose process is not known.
                debug!("could not watch an agent's process: {err}");
                return true;
            }
        };
        let live = Arc::downgrade(self);
        let (provider, session) = (from.provider.clone(), from.session.clone());
        let task = tokio::spawn({
            let (provider, session) = (provider.clone(), session.clone());
            async move {
                if let Err(err) = process.readable().await {
                    debug!("could not wait for an agent's process: {err}");
                    return;
                }
                if let Some(live) = live.upgrade() {
                    live.gone(&provider, &session, pid);
                }
            }
        });
        state.watches.push(Watch {
            provider,
            session,
            pid,
            task: task.abort_handle(),
        });
        true
    }

    fn gone(&self, provider: &str, session: &str, pid: u32) {
        let mut state = self.state();
        let its = |w: &Watch| w.provider == provider && w.session == session && w.pid == pid;
        // Resumed in another process just now: that one is watched instead.
        if state.watches.iter().any(its) && state.sessions.gone(provider, session, now()) {
            state.tidy();
            // Resumed, it keeps its id: what was written to the one that died is not for it.
            self.messages().over(provider, session);
            self.changed.notify_one();
        }
    }

    /// Waits until the sessions change, or some go for being quiet too long.
    pub async fn next_change(&self) {
        loop {
            let (went, next) = {
                let mut state = self.state();
                let swept = state.sweep(now());
                let may = state.sessions.app_may_ask();
                self.app_may_ask
                    .send_if_modified(|on| std::mem::replace(on, may) != may);
                swept
            };
            if went {
                return;
            }
            let quiet = async {
                match next {
                    // A little past it, so it is over by then.
                    Some(at) => {
                        let left = at.saturating_sub(now()) + 50;
                        tokio::time::sleep(Duration::from_millis(left)).await;
                    }
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = self.changed.notified() => {
                    tokio::time::sleep(TOGETHER).await;
                    return;
                }
                () = quiet => {}
            }
        }
    }
}

/// Resolves when process `pid` ends, without looking again and again; an error if it can't be told, as for one
/// already gone or in a container of its own.
pub async fn ended(pid: u32) -> std::io::Result<()> {
    process(pid)?.readable().await.map(drop)
}

/// Process `pid`, readable once it ends (see pidfd_open(2)); `ESRCH` when there is none.
fn process(pid: u32) -> std::io::Result<AsyncFd<OwnedFd>> {
    let pid = libc::pid_t::try_from(pid).map_err(std::io::Error::other)?;
    // SAFETY: takes two integers and returns a new descriptor (closed on exec), or -1.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the descriptor was just made, and nothing else owns it.
    let fd = unsafe { OwnedFd::from_raw_fd(fd as RawFd) };
    // SAFETY: the descriptor is owned by what this makes, so it stays open and the same for as long.
    unsafe { Ok(AsyncFd::register_with_interest(fd, Interest::READABLE)?) }
}

#[cfg(test)]
mod tests {
    use super::*;

    use isle_core::agents::session::IDLE_FOR;

    fn sent(session: &str, signal: Signal, agent: Option<u32>) -> Sent {
        let from = Origin {
            provider: "claude".into(),
            session: session.into(),
            project: "isle".into(),
            at: now(),
            ..Origin::default()
        };
        Sent {
            from,
            signal,
            agent,
            space: space(),
            woken: false,
        }
    }

    fn on() -> Arc<Live> {
        let live = Arc::new(Live::default());
        live.set(true);
        live
    }

    #[tokio::test]
    async fn nothing_is_kept_unless_wanted() {
        let live = Arc::new(Live::default());
        live.take(sent("a", Signal::Prompted, Some(std::process::id())), &[]);
        assert_eq!(live.json(), "[]");
        live.set(true);
        live.take(sent("a", Signal::Prompted, Some(std::process::id())), &[]);
        assert!(live.json().contains(r#""phase":"working""#));
        assert_eq!(live.state().watches.len(), 1);
        live.set(false);
        assert_eq!(live.json(), "[]");
        assert!(live.state().watches.is_empty());
    }

    #[tokio::test]
    async fn an_island_back_hears_of_the_sessions_there_are() {
        let live = on();
        let told = async || {
            tokio::time::timeout(Duration::from_millis(300), live.next_change())
                .await
                .is_ok()
        };
        assert!(!told().await);
        live.take(sent("a", Signal::Prompted, None), &[]);
        assert!(told().await && !told().await);
        live.set(true);
        assert!(told().await);
    }

    #[tokio::test]
    async fn sessions_go_with_their_hooks() {
        let live = on();
        live.take(sent("a", Signal::Prompted, Some(std::process::id())), &[]);
        live.forget("codex");
        assert_ne!(live.json(), "[]");
        live.forget("claude");
        assert_eq!(live.json(), "[]");
        assert!(live.state().watches.is_empty());
    }

    #[tokio::test]
    async fn a_session_goes_with_its_agent() {
        let live = on();
        let mut agent = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        live.take(sent("a", Signal::Prompted, Some(agent.id())), &[]);
        live.take(sent("b", Signal::Prompted, Some(std::process::id())), &[]);
        live.next_change().await;
        agent.kill().unwrap();
        tokio::time::timeout(Duration::from_secs(5), live.next_change())
            .await
            .unwrap();
        agent.wait().unwrap();
        let left = live.json();
        assert!(!left.contains(r#""session":"a""#) && left.contains(r#""session":"b""#));
        assert_eq!(live.state().watches.len(), 1);
    }

    #[tokio::test]
    async fn one_whose_process_cannot_be_watched_stays() {
        let live = on();
        // Past the most Linux gives: as one seen from another container, or told by an older hook.
        for (session, space) in [("a", Some((0, 0))), ("b", None)] {
            live.take(
                Sent {
                    space,
                    ..sent(session, Signal::Prompted, Some(i32::MAX as u32))
                },
                &[],
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(live.json().contains(&format!(r#""session":"{session}""#)));
        }
        assert!(live.state().watches.is_empty());
        // Its number is another process's here, whose end is not the agent's.
        live.take(
            Sent {
                space: Some((0, 0)),
                ..sent("c", Signal::Prompted, Some(std::process::id()))
            },
            &[],
        );
        assert!(live.state().watches.is_empty());
    }

    #[tokio::test]
    async fn one_whose_agent_is_already_dead_goes_at_once() {
        let live = on();
        let mut agent = std::process::Command::new("true").spawn().unwrap();
        agent.wait().unwrap();
        live.take(sent("a", Signal::Prompted, Some(agent.id())), &[]);
        assert_eq!(live.json(), "[]");
    }

    #[tokio::test]
    async fn words_kept_for_a_session_go_with_its_agent() {
        let live = on();
        live.messages().set(true);
        let mut agent = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        live.take(sent("a", Signal::Prompted, Some(agent.id())), &[]);
        let (number, _) = live.messages().listen("claude", "a").unwrap();
        live.messages().left(number);
        let kept = live.messages().give("claude", "a", "old".into(), true);
        assert!(kept.is_ok());
        live.next_change().await;
        agent.kill().unwrap();
        agent.wait().unwrap();
        tokio::time::timeout(Duration::from_secs(5), live.next_change())
            .await
            .unwrap();
        // Resumed, it has the same id.
        let (_, mut given) = live.messages().listen("claude", "a").unwrap();
        assert!(given.try_recv().is_err());
    }

    #[tokio::test]
    async fn a_quiet_session_stays_while_its_agent_is_open() {
        let live = on();
        live.take(sent("open", Signal::Started, Some(std::process::id())), &[]);
        live.take(sent("unknown", Signal::Started, None), &[]);
        assert!(live.state().sweep(now() + 2 * IDLE_FOR).0);
        assert!(live.phase("claude", "open").is_some());
        assert!(live.phase("claude", "unknown").is_none());
    }

    #[tokio::test]
    async fn many_steps_are_told_together() {
        let live = on();
        let counted = async {
            let mut told = 0;
            loop {
                live.next_change().await;
                told += 1;
                if live.json().contains("999") {
                    return told;
                }
            }
        };
        let steps = async {
            for number in 0..1000 {
                let (id, label) = (number.to_string(), format!("Editing {number}"));
                live.take(
                    sent(
                        "a",
                        Signal::Tool {
                            id,
                            label,
                            asks: Vec::new(),
                        },
                        None,
                    ),
                    &[],
                );
                if number % 50 == 0 {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }
        };
        let (told, ()) = tokio::join!(counted, steps);
        assert!(told <= 5, "told {told} times");
    }

    #[test]
    fn only_a_whole_step_is_read() {
        let json = serde_json::to_string(&sent("a", Signal::Prompted, Some(1))).unwrap();
        // Init is no agent.
        assert_eq!(Sent::read(&json).unwrap().agent, None);
        assert!(Sent::read(&json.replace("claude", "vim")).is_err());
        assert!(Sent::read("{}").is_err());
        assert!(Sent::read(&json.replace("isle", &"x".repeat(MAX_SENT))).is_err());
    }
}
