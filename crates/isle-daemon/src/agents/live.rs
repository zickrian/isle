// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The agents' sessions, kept in memory alone while the user wants them on the island.

use std::os::fd::{FromRawFd, OwnedFd, RawFd};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use isle_core::agents::session::{Origin, Phase, Sessions};
use isle_core::agents::signal::Signal;
use log::debug;
use serde::{Deserialize, Serialize};
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::sync::Notify;
use tokio::task::AbortHandle;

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
    changed: Notify,
}

impl Live {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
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

    /// Takes one step of a session.
    pub fn take(self: &Arc<Self>, sent: Sent) {
        let mut state = self.state();
        if !state.on {
            return;
        }
        let Sent {
            from,
            signal,
            agent,
            ..
        } = sent;
        let changed = state.sessions.apply(&from, signal, now());
        state.tidy();
        if let Some(pid) = agent {
            self.watch(&mut state, &from, pid);
        }
        if changed {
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

    /// Has the session go when process `pid` ends: an agent killed says nothing.
    fn watch(self: &Arc<Self>, state: &mut State, from: &Origin, pid: u32) {
        let same =
            |provider: &str, session: &str| provider == from.provider && session == from.session;
        let known = |watch: &Watch| same(&watch.provider, &watch.session);
        let listed = state.sessions.list().iter();
        if !listed.clone().any(|s| same(&s.provider, &s.session))
            || state.watches.iter().any(|w| known(w) && w.pid == pid)
        {
            return;
        }
        // Resumed elsewhere: the process it had is no longer its own.
        state.watches.retain(|watch| !known(watch));
        let live = Arc::downgrade(self);
        let (provider, session) = (from.provider.clone(), from.session.clone());
        let task = tokio::spawn({
            let (provider, session) = (provider.clone(), session.clone());
            async move {
                if let Err(err) = ended(pid).await {
                    // Left to go once quiet, as one whose process is not known.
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
    }

    fn gone(&self, provider: &str, session: &str, pid: u32) {
        let mut state = self.state();
        let its = |w: &Watch| w.provider == provider && w.session == session && w.pid == pid;
        // Resumed in another process just now: that one is watched instead.
        if state.watches.iter().any(its) && state.sessions.gone(provider, session, now()) {
            state.tidy();
            self.changed.notify_one();
        }
    }

    /// Waits until the sessions change, or some go for being quiet too long.
    pub async fn next_change(&self) {
        loop {
            let (went, next) = {
                let mut state = self.state();
                let swept = state.sessions.sweep(now());
                state.tidy();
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
    let pid = libc::pid_t::try_from(pid).map_err(std::io::Error::other)?;
    // SAFETY: takes two integers and returns a new descriptor (closed on exec), or -1.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the descriptor was just made, and nothing else owns it.
    let fd = unsafe { OwnedFd::from_raw_fd(fd as RawFd) };
    // SAFETY: the descriptor is owned by what this makes, so it stays open and the same for as long.
    let process = unsafe { AsyncFd::register_with_interest(fd, Interest::READABLE)? };
    process.readable().await.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        live.take(sent("a", Signal::Prompted, Some(std::process::id())));
        assert_eq!(live.json(), "[]");
        live.set(true);
        live.take(sent("a", Signal::Prompted, Some(std::process::id())));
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
        live.take(sent("a", Signal::Prompted, None));
        assert!(told().await && !told().await);
        live.set(true);
        assert!(told().await);
    }

    #[tokio::test]
    async fn sessions_go_with_their_hooks() {
        let live = on();
        live.take(sent("a", Signal::Prompted, Some(std::process::id())));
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
        live.take(sent("a", Signal::Prompted, Some(agent.id())));
        live.take(sent("b", Signal::Prompted, Some(std::process::id())));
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
        // Past the most Linux gives: as one seen from another container.
        live.take(sent("a", Signal::Prompted, Some(i32::MAX as u32)));
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(live.json().contains(r#""session":"a""#));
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
                live.take(sent(
                    "a",
                    Signal::Tool {
                        id,
                        label,
                        asks: Vec::new(),
                    },
                    None,
                ));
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
