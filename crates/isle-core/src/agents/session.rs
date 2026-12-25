// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The agents' sessions as the island shows them. Pure: signals and the time go in, and the same ones always
//! make the same list. In memory only, and bounded however much an agent sends.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::signal::Signal;
use super::{MAX_PIDS, MAX_PROJECT, MAX_SESSION, PROVIDERS, cut};

const MAX_SESSIONS: usize = 24;
const MAX_STEPS: usize = 12;
const MAX_HELPERS: usize = 16;
const MAX_TASKS: usize = 200;
const MAX_ACCOUNT: usize = 40;
/// A session with nothing going on goes after this (ms).
pub const IDLE_FOR: u64 = 30 * 60 * 1000;
/// One at work but silent this long lost its agent, or word of its end never came (ms).
pub const SILENT_FOR: u64 = 12 * 60 * 60 * 1000;

/// Which session a signal is about, from its hook.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub provider: String,
    /// Which of the user's accounts, by its folder's name ("pro"); empty for the usual one.
    #[serde(default)]
    pub account: String,
    pub session: String,
    /// The subagent it came from; empty for the session itself.
    #[serde(default)]
    pub helper: String,
    pub project: String,
    #[serde(default)]
    pub pids: Vec<u32>,
    /// When its hook started (ms): hooks that run beside the agent may arrive out of order.
    pub at: u64,
}

impl Origin {
    /// Checked and cut to size: any program of the session can send one.
    pub fn checked(mut self) -> Result<Self, String> {
        if !PROVIDERS.contains(&self.provider.as_str()) {
            return Err(format!("unknown provider `{}`", cut(&self.provider, 40)));
        }
        // Told from the others by its id, so one too long is no session, rather than another's once cut.
        let whole = |id: &str| id.len() <= MAX_SESSION && id.chars().all(|c| c.is_ascii_graphic());
        if self.session.is_empty() || !whole(&self.session) || !whole(&self.helper) {
            return Err("not a session's id".into());
        }
        self.account = cut(&self.account, MAX_ACCOUNT);
        self.project = cut(&self.project, MAX_PROJECT);
        self.pids.retain(|&pid| pid > 1);
        self.pids.truncate(MAX_PIDS);
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Idle,
    Working,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    #[serde(skip)]
    id: String,
    pub label: String,
    pub started: u64,
    pub ended: Option<u64>,
    pub failed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Helper {
    #[serde(skip)]
    id: String,
    pub name: String,
    pub doing: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Session {
    pub provider: String,
    pub account: String,
    pub session: String,
    pub project: String,
    pub pids: Vec<u32>,
    pub phase: Phase,
    /// Since when it is in this phase (ms).
    pub since: u64,
    pub why: String,
    pub compacting: bool,
    pub steps: VecDeque<Step>,
    pub helpers: Vec<Helper>,
    pub done: u16,
    pub total: u16,
    #[serde(skip)]
    tasks: Vec<(String, bool)>,
    /// What was over before word of its start came.
    #[serde(skip)]
    early: VecDeque<String>,
    #[serde(skip)]
    seen: u64,
}

#[derive(Debug, Default)]
pub struct Sessions {
    list: Vec<Session>,
    /// Sessions that ended, and when: a signal from before then does not bring one back.
    ended: VecDeque<(String, String, u64)>,
}

impl Sessions {
    pub fn list(&self) -> &[Session] {
        &self.list
    }

    /// Takes one signal at `now` (ms); whether anything to show changed.
    pub fn apply(&mut self, from: &Origin, signal: Signal, now: u64) -> bool {
        if from.session.is_empty() {
            return false;
        }
        // A clock from elsewhere never puts a session in the future.
        let when = from.at.min(now);
        let same =
            |provider: &str, session: &str| provider == from.provider && session == from.session;
        if self
            .ended
            .iter()
            .any(|(provider, session, at)| same(provider, session) && when <= *at)
        {
            return false;
        }
        let at = self.list.iter().position(|s| same(&s.provider, &s.session));
        if signal == Signal::Ended && from.helper.is_empty() {
            if self.ended.len() == MAX_SESSIONS {
                self.ended.pop_front();
            }
            self.ended
                .push_back((from.provider.clone(), from.session.clone(), when));
            return at.map(|at| self.list.remove(at)).is_some();
        }
        let fresh = at.is_none();
        let at = match at {
            Some(at) => at,
            None => {
                if self.list.len() >= MAX_SESSIONS {
                    // The one quiet for longest makes room; one at work goes only when all are.
                    let quiet = (0..self.list.len())
                        .min_by_key(|&i| (self.list[i].phase == Phase::Working, self.list[i].seen));
                    self.list.remove(quiet.unwrap_or_default());
                }
                self.list.push(Session::new(from, when));
                self.list.len() - 1
            }
        };
        let session = &mut self.list[at];
        let before = session.clone();
        session.seen = now;
        if !from.pids.is_empty() {
            session.pids.clone_from(&from.pids);
        }
        if !from.project.is_empty() && from.helper.is_empty() {
            session.project.clone_from(&from.project);
        }
        session.take(&from.helper, signal, when);
        let mut shown = session.clone();
        shown.seen = before.seen;
        fresh || shown != before
    }

    /// The agent's process is gone, whatever its hooks said.
    pub fn gone(&mut self, provider: &str, session: &str) -> bool {
        let had = self.list.len();
        self.list
            .retain(|s| s.provider != provider || s.session != session);
        self.list.len() != had
    }

    /// Drops the sessions quiet for too long; whether any went, and when to look next.
    pub fn sweep(&mut self, now: u64) -> (bool, Option<u64>) {
        let had = self.list.len();
        self.list.retain(|s| s.goes_at() > now);
        let next = self.list.iter().map(Session::goes_at).min();
        (self.list.len() != had, next)
    }
}

impl Session {
    fn new(from: &Origin, now: u64) -> Self {
        Self {
            provider: from.provider.clone(),
            account: from.account.clone(),
            session: from.session.clone(),
            project: from.project.clone(),
            pids: from.pids.clone(),
            phase: Phase::Idle,
            since: now,
            why: String::new(),
            compacting: false,
            steps: VecDeque::new(),
            helpers: Vec::new(),
            done: 0,
            total: 0,
            tasks: Vec::new(),
            early: VecDeque::new(),
            seen: now,
        }
    }

    /// When it goes, if nothing more is heard of it (ms).
    fn goes_at(&self) -> u64 {
        self.seen
            + if self.phase == Phase::Working {
                SILENT_FOR
            } else {
                IDLE_FOR
            }
    }

    fn enter(&mut self, phase: Phase, now: u64) {
        if self.phase != phase {
            self.phase = phase;
            self.since = now;
        }
        if phase != Phase::Working {
            self.compacting = false;
            for step in self.steps.iter_mut().filter(|step| step.ended.is_none()) {
                step.ended = Some(now);
            }
        }
        if phase != Phase::Failed {
            self.why.clear();
        }
    }

    fn take(&mut self, helper: &str, signal: Signal, now: u64) {
        if !helper.is_empty() {
            return self.take_from_helper(helper, signal);
        }
        let turns = matches!(
            signal,
            Signal::Prompted
                | Signal::Tool { .. }
                | Signal::Helper { .. }
                | Signal::Compacting
                | Signal::Stopped { .. }
                | Signal::Failed { .. }
                | Signal::Interrupted
        );
        // Origin before the phase it is in: late, and already over.
        if turns && now < self.since {
            return;
        }
        match signal {
            Signal::Started => {}
            Signal::Prompted => {
                // A finished list of tasks belongs to what was asked before.
                if self.total > 0 && self.done == self.total {
                    self.tasks.clear();
                    (self.done, self.total) = (0, 0);
                }
                self.steps.clear();
                self.phase = Phase::Idle;
                self.enter(Phase::Working, now);
            }
            Signal::Tool { id, label } => {
                if self.was_early(&id) {
                    return;
                }
                self.enter(Phase::Working, now);
                if self.steps.len() == MAX_STEPS {
                    self.steps.pop_front();
                }
                self.steps.push_back(Step {
                    id,
                    label,
                    started: now,
                    ended: None,
                    failed: false,
                });
            }
            Signal::ToolDone { id, failed, .. } => {
                if let Some(step) = self
                    .steps
                    .iter_mut()
                    .find(|step| step.id == id && step.ended.is_none())
                {
                    step.ended = Some(now);
                    step.failed = failed;
                } else if !self.steps.iter().any(|step| step.id == id) {
                    self.remember(id);
                }
            }
            Signal::Helper { id, name } => self.helper(id, name),
            Signal::HelperDone { id } => self.helper_done(id),
            Signal::Task { id } => self.task(id, false),
            Signal::TaskDone { id } => self.task(id, true),
            Signal::Progress { done, total } => {
                self.tasks.clear();
                (self.done, self.total) = (done.min(total), total);
            }
            Signal::Compacting => self.compacting = true,
            Signal::Compacted => self.compacting = false,
            // Still at work while a subagent or a command goes on behind it.
            Signal::Stopped { background: true } => {}
            Signal::Stopped { background: false } => {
                self.helpers.clear();
                self.enter(Phase::Done, now);
            }
            Signal::Failed { why } => {
                self.enter(Phase::Failed, now);
                self.why = why;
            }
            Signal::Interrupted => {
                self.helpers.clear();
                self.enter(Phase::Idle, now);
            }
            Signal::Ended => {}
        }
    }

    /// A subagent reports under its session: only what it does itself changes, never the session's phase.
    fn take_from_helper(&mut self, id: &str, signal: Signal) {
        match signal {
            Signal::Helper { id, name } => self.helper(id, name),
            Signal::HelperDone { id } => self.helper_done(id),
            Signal::Tool { label, .. } => {
                if let Some(helper) = self.helpers.iter_mut().find(|helper| helper.id == id) {
                    helper.doing = label;
                }
            }
            Signal::Task { id } => self.task(id, false),
            Signal::TaskDone { id } => self.task(id, true),
            _ => {}
        }
    }

    fn remember(&mut self, id: String) {
        if self.early.len() == MAX_STEPS {
            self.early.pop_front();
        }
        self.early.push_back(id);
    }

    fn was_early(&mut self, id: &str) -> bool {
        let at = self.early.iter().position(|early| early == id);
        at.and_then(|at| self.early.remove(at)).is_some()
    }

    fn helper_done(&mut self, id: String) {
        let had = self.helpers.len();
        self.helpers.retain(|helper| helper.id != id);
        if self.helpers.len() == had {
            self.remember(id);
        }
    }

    fn helper(&mut self, id: String, name: String) {
        if self.was_early(&id) {
            return;
        }
        if self.helpers.len() < MAX_HELPERS && !self.helpers.iter().any(|helper| helper.id == id) {
            self.helpers.push(Helper {
                id,
                name,
                doing: String::new(),
            });
        }
    }

    fn task(&mut self, id: String, done: bool) {
        if let Some(task) = self.tasks.iter_mut().find(|task| task.0 == id) {
            task.1 |= done;
        } else if self.tasks.len() < MAX_TASKS {
            self.tasks.push((id, done));
        }
        self.total = self.tasks.len() as u16;
        self.done = self.tasks.iter().filter(|task| task.1).count() as u16;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(session: &str, helper: &str) -> Origin {
        Origin {
            provider: "claude".into(),
            account: String::new(),
            session: session.into(),
            helper: helper.into(),
            project: "isle".into(),
            pids: vec![7],
            at: u64::MAX,
        }
    }
    fn tool(id: &str) -> Signal {
        Signal::Tool {
            id: id.into(),
            label: format!("Running {id}"),
        }
    }
    fn done(id: &str) -> Signal {
        Signal::ToolDone {
            id: id.into(),
            failed: false,
            call: 0,
        }
    }

    #[test]
    fn a_turn_goes_from_working_to_done() {
        let mut all = Sessions::default();
        assert!(all.apply(&from("a", ""), Signal::Started, 1));
        assert_eq!(all.list()[0].phase, Phase::Idle);
        assert!(all.apply(&from("a", ""), Signal::Prompted, 2));
        assert!(all.apply(&from("a", ""), tool("1"), 3));
        assert!(all.apply(&from("a", ""), done("1"), 9));
        assert_eq!(
            (all.list()[0].phase, all.list()[0].since),
            (Phase::Working, 2)
        );
        assert_eq!(all.list()[0].steps[0].ended, Some(9));
        assert!(all.apply(&from("a", ""), Signal::Stopped { background: false }, 10));
        assert_eq!(
            (all.list()[0].phase, all.list()[0].since),
            (Phase::Done, 10)
        );
        assert!(all.apply(&from("a", ""), Signal::Ended, 11));
        assert!(all.list().is_empty());
    }

    #[test]
    fn a_subagent_never_ends_or_wakes_its_session() {
        let mut all = Sessions::default();
        all.apply(&from("a", ""), Signal::Prompted, 1);
        all.apply(
            &from("a", "h"),
            Signal::Helper {
                id: "h".into(),
                name: "Explore".into(),
            },
            2,
        );
        all.apply(&from("a", "h"), tool("x"), 3);
        for signal in [
            Signal::Failed {
                why: "rate_limit".into(),
            },
            Signal::Stopped { background: false },
            Signal::Interrupted,
            Signal::Ended,
        ] {
            all.apply(&from("a", "h"), signal, 4);
        }
        let session = &all.list()[0];
        assert_eq!((session.phase, session.steps.len()), (Phase::Working, 0));
        assert_eq!(session.helpers[0].doing, "Running x");
        // The turn ends with it still at work behind: so does the session.
        all.apply(&from("a", ""), Signal::Stopped { background: true }, 5);
        assert_eq!(all.list()[0].phase, Phase::Working);
    }

    #[test]
    fn a_late_or_repeated_signal_changes_nothing() {
        let mut all = Sessions::default();
        all.apply(&from("a", ""), Signal::Prompted, 1);
        all.apply(&from("a", ""), tool("1"), 2);
        all.apply(&from("a", ""), Signal::Stopped { background: false }, 3);
        assert!(!all.apply(&from("a", ""), done("1"), 4));
        assert!(!all.apply(&from("a", ""), Signal::Stopped { background: false }, 5));
        assert_eq!(all.list()[0].since, 3);
        assert!(!all.apply(&from("", ""), Signal::Prompted, 6));
    }

    #[test]
    fn hooks_that_arrive_out_of_order_end_the_same() {
        let sent = |at: u64| Origin {
            at,
            ..from("a", "")
        };
        let mut all = Sessions::default();
        all.apply(&sent(1), Signal::Prompted, 50);
        all.apply(&sent(4), done("1"), 50);
        all.apply(&sent(3), tool("1"), 50);
        assert!(all.list()[0].steps.is_empty());
        all.apply(&sent(6), Signal::HelperDone { id: "h".into() }, 50);
        all.apply(
            &sent(5),
            Signal::Helper {
                id: "h".into(),
                name: "x".into(),
            },
            50,
        );
        assert!(all.list()[0].helpers.is_empty());
        all.apply(&sent(9), Signal::Stopped { background: false }, 50);
        assert!(!all.apply(&sent(8), tool("2"), 51));
        assert!(!all.apply(&sent(2), Signal::Prompted, 51));
        assert_eq!((all.list()[0].phase, all.list()[0].since), (Phase::Done, 9));
        all.apply(&sent(12), Signal::Ended, 60);
        assert!(!all.apply(&sent(11), tool("3"), 61));
        assert!(all.list().is_empty());
        // Resumed later, the same session is back.
        assert!(all.apply(&sent(70), Signal::Started, 71));
    }

    #[test]
    fn tasks_are_counted_and_a_finished_list_goes_with_the_next_prompt() {
        let mut all = Sessions::default();
        all.apply(&from("a", ""), Signal::Prompted, 1);
        for id in ["1", "2", "1"] {
            all.apply(&from("a", ""), Signal::Task { id: id.into() }, 2);
        }
        all.apply(&from("a", ""), Signal::TaskDone { id: "1".into() }, 3);
        assert_eq!((all.list()[0].done, all.list()[0].total), (1, 2));
        all.apply(&from("a", ""), Signal::TaskDone { id: "2".into() }, 4);
        all.apply(&from("a", ""), Signal::Prompted, 5);
        assert_eq!((all.list()[0].done, all.list()[0].total), (0, 0));
    }

    #[test]
    fn however_much_is_sent_it_stays_small() {
        let mut all = Sessions::default();
        for n in 0..500_u64 {
            let session = from(&format!("s{}", n % 60), "");
            all.apply(&session, tool(&n.to_string()), n);
            all.apply(
                &session,
                Signal::Helper {
                    id: n.to_string(),
                    name: "x".into(),
                },
                n,
            );
        }
        for n in 0..500_u64 {
            all.apply(&from("s59", ""), tool(&n.to_string()), 1000 + n);
            all.apply(
                &from("s59", ""),
                Signal::Helper {
                    id: format!("h{n}"),
                    name: "x".into(),
                },
                1000 + n,
            );
            all.apply(
                &from("s59", ""),
                Signal::Task { id: n.to_string() },
                1000 + n,
            );
        }
        assert_eq!(all.list().len(), MAX_SESSIONS);
        let last = all.list().iter().find(|s| s.session == "s59").unwrap();
        assert_eq!(
            (last.steps.len(), last.helpers.len(), last.total),
            (MAX_STEPS, MAX_HELPERS, MAX_TASKS as u16)
        );
    }

    #[test]
    fn only_a_session_of_an_agent_isle_knows_gets_in() {
        let long = "x".repeat(MAX_SESSION + 1);
        for (provider, session, helper) in [
            ("vim", "a", ""),
            ("claude", "", ""),
            ("claude", &long, ""),
            ("claude", "a", &long),
            ("claude", "a\u{202e}b", ""),
            ("claude", "a b", ""),
        ] {
            let origin = Origin {
                provider: provider.into(),
                ..from(session, helper)
            };
            assert!(origin.checked().is_err(), "{provider} {session} {helper}");
        }
        let origin = Origin {
            account: long.clone(),
            project: format!("a\n{long}"),
            pids: (0..99).collect(),
            ..from("a", "")
        };
        let origin = origin.checked().unwrap();
        assert_eq!(origin.account.chars().count(), MAX_ACCOUNT);
        assert!(origin.project.starts_with("a x") && origin.project.chars().count() == MAX_PROJECT);
        assert_eq!((origin.pids.len(), origin.pids[0]), (MAX_PIDS, 2));
    }

    #[test]
    fn a_quiet_session_goes_long_before_one_at_work() {
        let mut all = Sessions::default();
        all.apply(&from("quiet", ""), Signal::Started, 0);
        all.apply(&from("busy", ""), Signal::Prompted, 0);
        assert_eq!(all.sweep(IDLE_FOR - 1), (false, Some(IDLE_FOR)));
        assert_eq!(all.sweep(IDLE_FOR), (true, Some(SILENT_FOR)));
        assert_eq!(all.list()[0].session, "busy");
        assert!(!all.sweep(SILENT_FOR - 1).0);
        assert!(all.gone("claude", "busy"));
        assert!(!all.gone("claude", "busy"));
    }
}
