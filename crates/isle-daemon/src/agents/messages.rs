// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the user writes to the agents from the island. Claude Code and OpenCode have an isled waiting for it, one for
//! each session; Codex takes it itself. In memory alone, and never logged.

use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, bail};
use isle_core::agents::message::{CLAUDE_IN_A_ROW, is_thread};
use tokio::sync::oneshot;

use crate::assistant::{Installed, Provider};

/// Sessions with one waiting, at most, and messages kept for one at work.
const MAX_LISTENING: usize = 32;
const MAX_KEPT: usize = 5;
/// Codex puts a message in its session's queue within this.
const QUEUE_WITHIN: Duration = Duration::from_secs(10);

/// When the agent reads a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reads {
    Now,
    /// Once its turn is over.
    Later,
    /// Once the user wrote in its terminal: Codex, stopped there, leaves what is in its queue.
    Next,
}

impl Reads {
    pub fn word(self) -> &'static str {
        match self {
            Reads::Now => "now",
            Reads::Later => "later",
            Reads::Next => "next",
        }
    }
}

struct Session {
    provider: String,
    session: String,
    /// The isled that waits, by number: a newer one takes the place of the last.
    listener: Option<(u64, oneshot::Sender<String>)>,
    kept: Vec<String>,
    /// How many it was given since the user last wrote in its terminal.
    in_a_row: u8,
}

/// The sessions that can be written to.
#[derive(Default)]
pub struct Messages {
    on: bool,
    sessions: Vec<Session>,
    listened: u64,
}

impl Messages {
    /// Whether the user writes to the agents from the island; off, none waits.
    pub fn set(&mut self, on: bool) {
        self.on = on;
        if !on {
            self.sessions.clear();
        }
    }

    pub fn on(&self) -> bool {
        self.on
    }

    fn at(&mut self, provider: &str, session: &str) -> Option<&mut Session> {
        let mut sessions = self.sessions.iter_mut();
        sessions.find(|s| s.provider == provider && s.session == session)
    }

    /// An isled waits for what the user writes to `session`: its number, and where that comes; what was kept comes at
    /// once. `None` with this off, or too many already.
    pub fn listen(
        &mut self,
        provider: &str,
        session: &str,
    ) -> Option<(u64, oneshot::Receiver<String>)> {
        if !self.on {
            return None;
        }
        if self.at(provider, session).is_none() {
            if self.sessions.len() >= MAX_LISTENING {
                // One nobody waits for makes room: killed, it never said it was over. Not one with words kept for it.
                let quiet = |s: &Session| s.listener.is_none() && s.kept.is_empty();
                let quiet = self.sessions.iter().position(quiet)?;
                self.sessions.remove(quiet);
            }
            self.sessions.push(Session {
                provider: provider.to_owned(),
                session: session.to_owned(),
                listener: None,
                kept: Vec::new(),
                in_a_row: 0,
            });
        }
        self.listened += 1;
        let number = self.listened;
        let (give, given) = oneshot::channel();
        let known = self.at(provider, session)?;
        if known.kept.is_empty() {
            known.listener = Some((number, give));
        } else {
            known.listener = None;
            known.in_a_row = known.in_a_row.saturating_add(1);
            give.send(std::mem::take(&mut known.kept).join("\n\n")).ok();
        }
        Some((number, given))
    }

    /// The isled `number` waits no more.
    pub fn left(&mut self, number: u64) {
        for session in &mut self.sessions {
            if session
                .listener
                .as_ref()
                .is_some_and(|(its, _)| *its == number)
            {
                session.listener = None;
            }
        }
    }

    /// The user wrote in the session's own terminal.
    pub fn prompted(&mut self, provider: &str, session: &str) {
        if let Some(known) = self.at(provider, session) {
            known.in_a_row = 0;
        }
    }

    /// The session is over: whoever waits is let go.
    pub fn over(&mut self, provider: &str, session: &str) {
        self.sessions
            .retain(|s| s.provider != provider || s.session != session);
    }

    /// Gives `text` to `session`, `working` or not; or why it can't be, in words for the user.
    pub fn give(
        &mut self,
        provider: &str,
        session: &str,
        text: String,
        working: bool,
    ) -> Result<Reads, &'static str> {
        if !self.on {
            return Err("Messages are off in Settings");
        }
        let Some(known) = self.at(provider, session) else {
            return Err("Write in its terminal first");
        };
        let given = known.in_a_row as usize + usize::from(!known.kept.is_empty());
        if provider == "claude" && given >= CLAUDE_IN_A_ROW as usize {
            return Err("Claude takes 8 in a row; write in its terminal");
        }
        let text = match known.listener.take() {
            Some((_, listener)) => match listener.send(text) {
                Ok(()) => {
                    known.in_a_row = known.in_a_row.saturating_add(1);
                    // Claude Code hears it between two steps; OpenCode puts it after its turn.
                    let after = working && provider == "opencode";
                    return Ok(if after { Reads::Later } else { Reads::Now });
                }
                // It left just now.
                Err(text) => text,
            },
            None => text,
        };
        if !working {
            return Err("Write in its terminal first");
        }
        if known.kept.len() >= MAX_KEPT {
            return Err("Too many wait already");
        }
        known.kept.push(text);
        Ok(Reads::Later)
    }
}

/// Puts `text` in the queue of Codex's session `thread`, which reads it once its turn is over.
pub async fn to_codex(thread: &str, text: &str) -> anyhow::Result<()> {
    if !is_thread(thread) {
        bail!("not a session of Codex");
    }
    let program = Provider::Codex
        .program()
        .context("Codex is not installed")?;
    let mut queue = tokio::process::Command::new(program);
    // In one argument each: words that begin with a dash are no option.
    queue
        .args([
            "queue",
            &format!("--thread={thread}"),
            &format!("--message={text}"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let done = tokio::time::timeout(QUEUE_WITHIN, queue.status()).await;
    let status = done.context("Codex took too long")??;
    if !status.success() {
        bail!("Codex said no ({status})");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on() -> Messages {
        let mut messages = Messages::default();
        messages.set(true);
        messages
    }

    fn say(messages: &mut Messages, text: &str, working: bool) -> Result<Reads, &'static str> {
        messages.give("claude", "s", text.to_owned(), working)
    }

    #[test]
    fn the_latest_to_wait_hears_it_once() {
        let mut messages = on();
        let (_, mut first) = messages.listen("claude", "s").unwrap();
        let (_, mut other) = messages.listen("claude", "t").unwrap();
        let (_, mut second) = messages.listen("claude", "s").unwrap();
        assert!(first.try_recv().is_err());
        assert_eq!(say(&mut messages, "hi", false), Ok(Reads::Now));
        assert_eq!(second.try_recv().unwrap(), "hi");
        assert!(other.try_recv().is_err());
        assert!(say(&mut messages, "again", false).is_err());
    }

    #[test]
    fn one_at_work_with_none_waiting_hears_it_after() {
        let mut messages = on();
        let (number, _given) = messages.listen("claude", "s").unwrap();
        messages.left(number);
        assert_eq!(say(&mut messages, "a", true), Ok(Reads::Later));
        assert_eq!(say(&mut messages, "b", true), Ok(Reads::Later));
        let (_, mut given) = messages.listen("claude", "s").unwrap();
        assert_eq!(given.try_recv().unwrap(), "a\n\nb");
        let (_, mut given) = messages.listen("claude", "s").unwrap();
        assert!(given.try_recv().is_err());
        // One gone with nobody told yet is as none.
        drop(given);
        assert_eq!(say(&mut messages, "c", true), Ok(Reads::Later));
    }

    #[test]
    fn it_stays_small_whatever_comes() {
        let mut messages = on();
        let (number, _) = messages.listen("claude", "s").unwrap();
        messages.left(number);
        for _ in 0..MAX_KEPT {
            say(&mut messages, "x", true).unwrap();
        }
        assert!(say(&mut messages, "x", true).is_err());
        // What was kept for it stays, however many come; once heard, it makes room.
        let others: Vec<_> = (1..MAX_LISTENING)
            .map(|i| messages.listen("opencode", &format!("before {i}")).unwrap())
            .collect();
        assert!(messages.listen("opencode", "more").is_none());
        let (_, mut heard) = messages.listen("claude", "s").unwrap();
        assert!(heard.try_recv().unwrap().starts_with("x\n\nx"));
        for (number, _) in others {
            messages.left(number);
        }
        let _waiting: Vec<_> = (0..MAX_LISTENING)
            .map(|i| messages.listen("opencode", &i.to_string()).unwrap())
            .collect();
        assert_eq!(messages.sessions.len(), MAX_LISTENING);
        assert!(messages.listen("opencode", "more").is_none());
        messages.over("opencode", "1");
        assert!(messages.listen("opencode", "more").is_some());
    }

    #[test]
    fn claude_is_not_given_what_it_would_not_answer() {
        let mut messages = on();
        for _ in 0..CLAUDE_IN_A_ROW {
            let (_, mut given) = messages.listen("claude", "s").unwrap();
            say(&mut messages, "x", false).unwrap();
            assert!(given.try_recv().is_ok());
        }
        let _given = messages.listen("claude", "s").unwrap();
        assert!(
            say(&mut messages, "x", false)
                .unwrap_err()
                .contains("terminal")
        );
        messages.prompted("claude", "s");
        let _given = messages.listen("claude", "s").unwrap();
        assert!(say(&mut messages, "x", false).is_ok());
    }

    #[test]
    fn opencode_at_work_reads_it_after_its_turn() {
        let mut messages = on();
        for (working, reads) in [(true, Reads::Later), (false, Reads::Now)] {
            let (_, mut given) = messages.listen("opencode", "s").unwrap();
            assert_eq!(
                messages.give("opencode", "s", "hi".into(), working),
                Ok(reads)
            );
            assert_eq!(given.try_recv().unwrap(), "hi");
        }
    }

    #[test]
    fn off_nobody_waits() {
        let mut messages = on();
        let (_, mut given) = messages.listen("claude", "s").unwrap();
        messages.set(false);
        assert!(given.try_recv().is_err());
        assert!(messages.listen("claude", "s").is_none());
        assert!(say(&mut messages, "x", true).is_err());
    }

    #[tokio::test]
    async fn only_a_session_of_codex_is_queued_to() {
        for thread in ["--help", "a name", ""] {
            assert!(to_codex(thread, "x").await.is_err());
        }
    }
}
