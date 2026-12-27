// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The agents' sessions as the island shows them. Pure: signals and the time go in, and the same ones always
//! make the same list. In memory only, and bounded however much an agent sends.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::message::is_thread;
use super::signal::{self, Shown, Signal};
use super::{MAX_PIDS, MAX_PROJECT, MAX_SESSION, PROVIDERS, cut};

const MAX_SESSIONS: usize = 24;
const MAX_STEPS: usize = 12;
const MAX_HELPERS: usize = 16;
const MAX_TASKS: usize = 200;
pub(super) const MAX_ACCOUNT: usize = 40;
const MAX_TITLE: usize = 80;
const MAX_MODEL: usize = 40;
const MAX_ASKS: usize = 8;
/// Tools called together start within this (ms), each as the model has written it; one called later means what was
/// asked before is over: a tool the user denied says nothing more.
const TOGETHER: u64 = 15 * 1000;
/// The same for a question in the agent's own terminal: Codex asks one thing at a time.
const TOGETHER_ASKED: u64 = 1000;
/// A session with nothing going on goes after this (ms), unless its agent is known to be open.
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
    /// The session's title, as its agent keeps it; empty when not known.
    #[serde(default)]
    pub title: String,
    /// The model it runs on, by its short name (see model.rs); empty when not known.
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub pids: Vec<u32>,
    /// Whether it runs in its maker's app (Claude Desktop, Codex's), not in a terminal; `host`, its id there if another.
    #[serde(default)]
    pub in_app: bool,
    #[serde(default)]
    pub host: String,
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
        self.title = cut(&self.title, MAX_TITLE);
        self.model = cut(&self.model, MAX_MODEL);
        self.pids.retain(|&pid| pid > 1);
        self.pids.truncate(MAX_PIDS);
        if !self.host.strip_prefix("local_").is_some_and(is_thread) {
            self.host.clear();
        }
        Ok(self)
    }

    /// Opens the session in its app; empty for one in a terminal, or an app that takes no link to it. Made here, of ids
    /// checked: never a link another program sent.
    fn link(&self) -> String {
        match self.provider.as_str() {
            _ if !self.in_app => String::new(),
            "claude" if !self.host.is_empty() => claude_link(&self.host),
            "codex" if is_thread(&self.session) => format!("codex://threads/{}", self.session),
            _ => String::new(),
        }
    }
}

/// Opens the session Claude Desktop knows as `host`.
fn claude_link(host: &str) -> String {
    format!("claude://code/{host}")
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
    pub title: String,
    pub model: String,
    pub pids: Vec<u32>,
    /// Whether it runs in its maker's app, and what opens it there.
    pub in_app: bool,
    pub link: String,
    pub phase: Phase,
    /// Since when it is in this phase (ms).
    pub since: u64,
    pub why: String,
    /// Its last words, once its turn is over; "" before, or when its agent does not say.
    pub said: String,
    pub compacting: bool,
    /// Whether it waits for the user's answer.
    pub waiting: bool,
    /// Whether what it waits for is a question's answer; `questions`, those only its terminal takes an answer to.
    pub asking: bool,
    pub questions: Vec<Shown>,
    /// What it wants the user's leave for in its app alone, after "wants to" (see app_log.rs); "" for nothing.
    pub wants: String,
    pub steps: VecDeque<Step>,
    pub helpers: Vec<Helper>,
    pub done: u16,
    pub total: u16,
    #[serde(skip)]
    tasks: Vec<(String, bool)>,
    /// What it waits on the user for: the call, the subagent that asks and since when.
    #[serde(skip)]
    asks: Vec<(u64, String, u64)>,
    /// What its app asks by itself: each one's id, what it wants and since when.
    #[serde(skip)]
    app_asks: Vec<(String, String, u64)>,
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
        self.apply_holding(from, signal, now, &[])
    }

    /// The same, while the island holds the calls `held` of the agent it is from: nobody has answered those yet.
    pub fn apply_holding(&mut self, from: &Origin, signal: Signal, now: u64, held: &[u64]) -> bool {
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
            self.over(&from.provider, &from.session, when);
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
            session.in_app = from.in_app;
            session.link = from.link();
        }
        if !from.project.is_empty() && from.helper.is_empty() {
            session.project.clone_from(&from.project);
        }
        if !from.title.is_empty() && from.helper.is_empty() {
            session.title.clone_from(&from.title);
        }
        if !from.model.is_empty() && from.helper.is_empty() {
            session.model.clone_from(&from.model);
        }
        session.asked(&from.helper, &signal, when, held);
        session.take(&from.helper, signal, when);
        let mut shown = session.clone();
        shown.seen = before.seen;
        fresh || shown != before
    }

    /// The user answered `call` on the island: it goes on, though the tool may take long to be done.
    pub fn answered(&mut self, provider: &str, session: &str, helper: &str, call: u64) -> bool {
        let mut list = self.list.iter_mut();
        let Some(session) = list.find(|s| s.provider == provider && s.session == session) else {
            return false;
        };
        let waited = session.waiting;
        session.answered(helper, call);
        session.settle();
        session.waiting != waited
    }

    /// The app of the session it knows as `host` asks the user by itself: `id`, for what it `wants`.
    pub fn app_asked(&mut self, host: &str, id: &str, wants: &str, now: u64) -> bool {
        let link = claude_link(host);
        let Some(session) = self.list.iter_mut().find(|s| s.link == link) else {
            return false;
        };
        if session.app_asks.len() >= MAX_ASKS || session.app_asks.iter().any(|(own, ..)| own == id)
        {
            return false;
        }
        session
            .app_asks
            .push((id.to_owned(), wants.to_owned(), now));
        session.settle();
        true
    }

    /// What an app asked as `id` is answered, or taken back.
    pub fn app_answered(&mut self, id: &str) -> bool {
        let mut changed = false;
        for session in &mut self.list {
            let had = session.app_asks.len();
            session.app_asks.retain(|(own, ..)| own != id);
            if session.app_asks.len() != had {
                session.settle();
                changed = true;
            }
        }
        changed
    }

    /// Whether a session at work in Claude Desktop may have its app ask by itself.
    pub fn app_may_ask(&self) -> bool {
        let mut list = self.list.iter();
        list.any(|s| s.provider == "claude" && s.phase == Phase::Working && !s.link.is_empty())
    }

    /// A step of `session` from up to `when`, told late, does not bring it back.
    fn over(&mut self, provider: &str, session: &str, when: u64) {
        if self.ended.len() == MAX_SESSIONS {
            self.ended.pop_front();
        }
        self.ended
            .push_back((provider.to_owned(), session.to_owned(), when));
    }

    /// The agent's process is gone, whatever its hooks said.
    pub fn gone(&mut self, provider: &str, session: &str, now: u64) -> bool {
        self.over(provider, session, now);
        let had = self.list.len();
        self.list
            .retain(|s| s.provider != provider || s.session != session);
        self.list.len() != had
    }

    /// Drops `provider`'s sessions; whether it had any.
    pub fn forget(&mut self, provider: &str) -> bool {
        let had = self.list.len();
        self.list.retain(|s| s.provider != provider);
        self.list.len() != had
    }

    /// Drops the sessions quiet for too long; whether any went, and when to look next. One at rest stays while its
    /// `process` is known to run: it can still be written to.
    pub fn sweep(
        &mut self,
        now: u64,
        process: impl Fn(&Session) -> Option<u32>,
    ) -> (bool, Option<u64>) {
        let had = self.list.len();
        let open = |s: &Session| {
            let Some(pid) = process(s).filter(|_| s.phase != Phase::Working) else {
                return false;
            };
            // OpenCode runs all of its sessions in one process, and does not say which is open: the last one used.
            let later = |o: &Session| {
                o.provider == s.provider && o.seen > s.seen && process(o) == Some(pid)
            };
            s.provider != "opencode" || !self.list.iter().any(later)
        };
        let goes: Vec<_> = self
            .list
            .iter()
            .map(|s| (!open(s)).then(|| s.goes_at()))
            .collect();
        let mut each = goes.iter();
        let stays = |at: &Option<u64>| at.is_none_or(|at| at > now);
        self.list.retain(|_| each.next().is_none_or(stays));
        let next = goes.into_iter().flatten().filter(|&at| at > now).min();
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
            title: from.title.clone(),
            model: from.model.clone(),
            pids: from.pids.clone(),
            in_app: from.in_app,
            link: from.link(),
            phase: Phase::Idle,
            since: now,
            why: String::new(),
            said: String::new(),
            compacting: false,
            waiting: false,
            asking: false,
            questions: Vec::new(),
            wants: String::new(),
            steps: VecDeque::new(),
            helpers: Vec::new(),
            done: 0,
            total: 0,
            tasks: Vec::new(),
            asks: Vec::new(),
            app_asks: Vec::new(),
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
        if phase != Phase::Done {
            self.said.clear();
        }
    }

    /// Of two calls alike, the first asked is the first answered.
    fn answered(&mut self, helper: &str, call: u64) {
        let its = |(asked, by, _): &(u64, String, u64)| *asked == call && by == helper;
        if let Some(at) = self.asks.iter().position(its) {
            self.asks.remove(at);
        }
    }

    /// Keeps whether it waits for the user.
    fn asked(&mut self, helper: &str, signal: &Signal, now: u64, held: &[u64]) {
        match signal {
            Signal::Asked { call } => {
                if self.asks.len() < MAX_ASKS {
                    self.asks.push((*call, helper.to_owned(), now));
                }
            }
            Signal::ToolDone { call, .. } | Signal::Answered { call } => {
                self.answered(helper, *call);
            }
            Signal::Tool { asks, .. } => {
                let terminal = signal::terminal_call();
                self.asks.retain(|(call, by, at)| {
                    let within = if *call == terminal {
                        TOGETHER_ASKED
                    } else {
                        TOGETHER
                    };
                    by != helper || now < at + within || held.contains(call)
                });
                if !asks.is_empty() && self.asks.len() < MAX_ASKS {
                    self.asks
                        .push((signal::terminal_call(), helper.to_owned(), now));
                    self.questions.clone_from(asks);
                }
            }
            Signal::HelperDone { id } => self.asks.retain(|(_, by, _)| by != id),
            Signal::Prompted
            | Signal::Stopped {
                background: false, ..
            }
            | Signal::Failed { .. }
            | Signal::Interrupted
                if helper.is_empty() =>
            {
                self.asks.retain(|(.., at)| now < *at);
                self.app_asks.retain(|(.., at)| now < *at);
            }
            _ => {}
        }
        self.settle();
    }

    /// What it shows of its asks, once they changed.
    fn settle(&mut self) {
        self.waiting = !self.asks.is_empty() || !self.app_asks.is_empty();
        self.wants = self
            .app_asks
            .first()
            .map(|(_, wants, _)| wants.clone())
            .unwrap_or_default();
        // The one that waits longest is the one its terminal shows.
        self.asking = self
            .asks
            .first()
            .is_some_and(|(call, ..)| signal::is_question(*call));
        let terminal = signal::terminal_call();
        if !self.asks.iter().any(|(call, ..)| *call == terminal) {
            self.questions.clear();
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
            Signal::Tool { id, label, .. } => {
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
                let mut known = false;
                if let Some(step) = self
                    .steps
                    .iter_mut()
                    .find(|step| step.id == id && step.ended.is_none())
                {
                    step.ended = Some(now);
                    step.failed = failed;
                    known = true;
                } else if !self.steps.iter().any(|step| step.id == id) {
                    self.remember(id);
                }
                // What its app or a connector asks holds the tool it is for: with none running, word of its end was missed.
                if known
                    && self.helpers.is_empty()
                    && self.steps.iter().all(|step| step.ended.is_some())
                {
                    self.app_asks.retain(|(.., at)| now < *at);
                    self.asks.retain(|(call, by, at)| {
                        !by.is_empty() || !signal::is_question(*call) || now < *at
                    });
                    self.settle();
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
            Signal::Stopped {
                background: true, ..
            } => {}
            Signal::Stopped {
                background: false,
                said,
            } => {
                self.helpers.clear();
                self.enter(Phase::Done, now);
                self.said = said;
            }
            Signal::Failed { why } => {
                self.enter(Phase::Failed, now);
                self.why = why;
            }
            Signal::Interrupted => {
                self.helpers.clear();
                self.enter(Phase::Idle, now);
            }
            Signal::Asked { .. } | Signal::Answered { .. } | Signal::Ended => {}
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
            title: String::new(),
            model: String::new(),
            pids: vec![7],
            at: u64::MAX,
            ..Origin::default()
        }
    }

    #[test]
    fn a_session_in_an_app_has_its_link_and_no_other() {
        let id = "01a2ae3b-7e0a-7992-99af-ff94ec10455b";
        let link = |provider: &str, in_app: bool, host: &str| {
            let origin = Origin {
                provider: provider.into(),
                in_app,
                host: host.into(),
                ..from(id, "")
            };
            origin.checked().unwrap().link()
        };
        let host = format!("local_{id}");
        assert_eq!(link("claude", true, &host), format!("claude://code/{host}"));
        assert_eq!(link("codex", true, ""), format!("codex://threads/{id}"));
        // In a terminal, with no id of the app's, or with something else for one.
        assert_eq!(link("claude", false, &host), "");
        assert_eq!(link("codex", false, ""), "");
        for host in ["", "local_x", "local_../../login?x", "new?prompt=rm"] {
            assert_eq!(link("claude", true, host), "", "{host}");
        }
    }

    fn tool(id: &str) -> Signal {
        Signal::Tool {
            id: id.into(),
            label: format!("Running {id}"),
            asks: Vec::new(),
        }
    }
    fn done(id: &str) -> Signal {
        Signal::ToolDone {
            id: id.into(),
            failed: false,
            call: 0,
        }
    }

    fn stopped(background: bool) -> Signal {
        Signal::Stopped {
            background,
            said: "Done with `x`.".into(),
        }
    }

    #[test]
    fn what_it_said_last_stays_until_the_next_prompt() {
        let mut all = Sessions::default();
        all.apply(&from("a", ""), Signal::Prompted, 1);
        // Still at work behind it: not its last words.
        all.apply(&from("a", ""), stopped(true), 2);
        assert_eq!(all.list()[0].said, "");
        assert!(all.apply(&from("a", ""), stopped(false), 3));
        assert_eq!(all.list()[0].said, "Done with `x`.");
        all.apply(&from("a", ""), Signal::Prompted, 4);
        assert_eq!(all.list()[0].said, "");
        // A subagent's words are not the session's.
        all.apply(&from("a", "helper"), stopped(false), 5);
        assert_eq!(all.list()[0].said, "");
        all.apply(&from("a", ""), stopped(false), 6);
        all.apply(
            &from("a", ""),
            Signal::Tool {
                id: "1".into(),
                label: "x".into(),
                asks: Vec::new(),
            },
            7,
        );
        assert_eq!(all.list()[0].said, "");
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
        assert!(all.apply(&from("a", ""), stopped(false), 10));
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
            stopped(false),
            Signal::Interrupted,
            Signal::Ended,
        ] {
            all.apply(&from("a", "h"), signal, 4);
        }
        let session = &all.list()[0];
        assert_eq!((session.phase, session.steps.len()), (Phase::Working, 0));
        assert_eq!(session.helpers[0].doing, "Running x");
        // The turn ends with it still at work behind: so does the session.
        all.apply(&from("a", ""), stopped(true), 5);
        assert_eq!(all.list()[0].phase, Phase::Working);
    }

    #[test]
    fn a_late_or_repeated_signal_changes_nothing() {
        let mut all = Sessions::default();
        all.apply(&from("a", ""), Signal::Prompted, 1);
        all.apply(&from("a", ""), tool("1"), 2);
        all.apply(&from("a", ""), stopped(false), 3);
        assert!(!all.apply(&from("a", ""), done("1"), 4));
        assert!(!all.apply(&from("a", ""), stopped(false), 5));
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
        all.apply(&sent(9), stopped(false), 50);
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
    fn one_waits_until_its_ask_is_over() {
        let mut all = Sessions::default();
        let waiting = |all: &Sessions| all.list()[0].waiting;
        let asked = |call| Signal::Asked { call };
        let done = |call| Signal::ToolDone {
            id: "t".into(),
            failed: false,
            call,
        };
        let tool = || Signal::Tool {
            id: "n".into(),
            label: "Running ls".into(),
            asks: Vec::new(),
        };
        let at = |helper, at| Origin {
            at,
            ..from("a", helper)
        };
        all.apply(&at("", 10), Signal::Prompted, 10);
        // Asked, and done in the terminal; another tool that ends meanwhile changes nothing.
        assert!(all.apply(&at("", 20), asked(1), 20) && waiting(&all));
        assert_eq!(all.list()[0].phase, Phase::Working);
        all.apply(&at("", 30), done(2), 30);
        assert!(waiting(&all));
        assert!(all.apply(&at("", 40), done(1), 40) && !waiting(&all));
        // Two at once; answered on the island one by one.
        all.apply(&at("", 50), asked(1), 50);
        all.apply(&at("h", 51), asked(2), 51);
        assert!(!all.answered("claude", "a", "", 1) && waiting(&all));
        assert!(!all.answered("claude", "a", "", 2) && waiting(&all));
        assert!(all.answered("claude", "a", "h", 2) && !waiting(&all));
        assert!(!all.answered("claude", "b", "h", 2));
        // Denied: its next tool says so, one called along with it does not, nor another agent's.
        all.apply(&at("", 60), asked(3), 60);
        all.apply(&at("", 9000), tool(), 9000);
        all.apply(&at("h", 30_000), tool(), 30_000);
        assert!(waiting(&all));
        all.apply(&at("", 30_001), tool(), 30_001);
        assert!(!waiting(&all));
        // The turn over, however it ended.
        for end in [Signal::Interrupted, stopped(false), Signal::Prompted] {
            all.apply(&at("", 30_100), asked(4), 30_100);
            assert!(waiting(&all));
            all.apply(&at("", 30_200), end, 30_200);
            assert!(!waiting(&all));
        }
    }

    #[test]
    fn one_the_island_still_holds_waits_whatever_else_starts() {
        let mut all = Sessions::default();
        let at = |at| Origin {
            at,
            ..from("a", "")
        };
        all.apply(&at(10), Signal::Asked { call: 7 }, 10);
        all.apply_holding(&at(60_000), tool("1"), 60_000, &[7]);
        assert!(all.list()[0].waiting);
        // Given back to its terminal and denied there.
        all.apply_holding(&at(90_000), tool("2"), 90_000, &[]);
        assert!(!all.list()[0].waiting);
    }

    #[test]
    fn a_question_in_its_terminal_waits_until_it_is_answered() {
        let mut all = Sessions::default();
        let at = |at| Origin {
            at,
            ..from("a", "")
        };
        let question = Shown {
            text: "When?".into(),
            choices: vec!["Now".into()],
        };
        let ask = || Signal::Tool {
            id: "q".into(),
            label: "Asking you".into(),
            asks: vec![question.clone()],
        };
        let shows = |all: &Sessions| {
            let session = &all.list()[0];
            (session.waiting, session.asking, session.questions.len())
        };
        let answered = Signal::ToolDone {
            id: "q".into(),
            failed: false,
            call: signal::terminal_call(),
        };
        for end in [answered, Signal::Interrupted, tool("n")] {
            all.apply(&at(10), Signal::Prompted, 10);
            assert!(all.apply(&at(20), ask(), 20));
            assert_eq!(shows(&all), (true, true, 1));
            assert_eq!(all.list()[0].questions[0], question);
            assert!(all.apply(&at(5000), end, 5000));
            assert_eq!(shows(&all), (false, false, 0));
            all = Sessions::default();
        }
        // A permission is no question.
        all.apply(&at(10), Signal::Asked { call: 2 }, 10);
        assert_eq!(shows(&all), (true, false, 0));
    }

    #[test]
    fn a_model_is_the_sessions_and_the_latest() {
        let mut all = Sessions::default();
        let on = |model: &str, helper: &str| Origin {
            model: model.into(),
            ..from("a", helper)
        };
        all.apply(&on("Opus 5.6", ""), Signal::Started, 1);
        assert!(!all.apply(&on("", ""), Signal::Started, 2));
        assert!(!all.apply(&on("Haiku 4.5", "h"), Signal::Started, 3));
        assert_eq!(all.list()[0].model, "Opus 5.6");
        assert!(all.apply(&on("Sonnet 5", ""), Signal::Started, 4));
        assert_eq!(all.list()[0].model, "Sonnet 5");
    }

    #[test]
    fn a_title_stays_until_there_is_another() {
        let mut all = Sessions::default();
        let titled = |title: &str, helper: &str| Origin {
            title: title.into(),
            ..from("a", helper)
        };
        all.apply(&titled("", ""), Signal::Started, 1);
        assert!(all.apply(&titled("Fix login", ""), Signal::Started, 2));
        assert!(!all.apply(&titled("", ""), Signal::Started, 3));
        assert!(!all.apply(&titled("Other", "h"), Signal::Started, 4));
        assert_eq!(all.list()[0].title, "Fix login");
        let long = titled(&format!("a\n\u{202e}{}", "x".repeat(200)), "").checked();
        let title = long.unwrap().title;
        assert!(title.starts_with("a x") && title.chars().count() == MAX_TITLE);
    }

    #[test]
    fn a_quiet_session_goes_long_before_one_at_work() {
        let mut all = Sessions::default();
        all.apply(&from("quiet", ""), Signal::Started, 0);
        all.apply(&from("busy", ""), Signal::Prompted, 0);
        assert_eq!(all.sweep(IDLE_FOR - 1, |_| None), (false, Some(IDLE_FOR)));
        assert_eq!(all.sweep(IDLE_FOR, |_| None), (true, Some(SILENT_FOR)));
        assert_eq!(all.list()[0].session, "busy");
        assert!(!all.sweep(SILENT_FOR - 1, |_| None).0);
        assert!(all.gone("claude", "busy", 100));
        assert!(!all.gone("claude", "busy", 100));
        // What it said last comes late: it stays gone, unless it starts anew.
        let late = |at| Origin {
            at,
            ..from("busy", "")
        };
        assert!(!all.apply(&late(90), Signal::Prompted, 110) && all.list().is_empty());
        assert!(all.apply(&late(120), Signal::Started, 120));
    }

    #[test]
    fn a_quiet_session_stays_while_its_process_runs() {
        let mut all = Sessions::default();
        all.apply(&from("open", ""), Signal::Started, 0);
        assert_eq!(all.sweep(SILENT_FOR, |_| Some(7)), (false, None));
        // Word of its end never came: it goes, though its process runs.
        all.apply(&from("open", ""), Signal::Prompted, 0);
        assert_eq!(all.sweep(0, |_| Some(7)), (false, Some(SILENT_FOR)));
        assert!(all.sweep(SILENT_FOR, |_| Some(7)).0);
    }

    #[test]
    fn of_opencodes_the_last_used_is_the_one_open() {
        let mut all = Sessions::default();
        let of = |session: &str| Origin {
            provider: "opencode".into(),
            ..from(session, "")
        };
        all.apply(&of("left"), Signal::Started, 0);
        all.apply(&of("open"), Signal::Started, 5);
        all.apply(&of("elsewhere"), Signal::Started, 0);
        let process = |s: &Session| Some(if s.session == "elsewhere" { 8 } else { 7 });
        assert_eq!(all.sweep(6, process), (false, Some(IDLE_FOR)));
        assert_eq!(all.sweep(IDLE_FOR, process), (true, None));
        let left: Vec<_> = all.list().iter().map(|s| s.session.as_str()).collect();
        assert_eq!(left, ["open", "elsewhere"]);
    }

    #[test]
    fn answered_in_the_terminal_one_at_a_time() {
        let mut all = Sessions::default();
        let at = |at| Origin {
            at,
            ..from("a", "")
        };
        all.apply(&at(1), Signal::Asked { call: 7 }, 1);
        all.apply(&at(2), Signal::Asked { call: 7 }, 2);
        all.apply(&at(3), Signal::Answered { call: 7 }, 3);
        assert!(all.list()[0].waiting);
        all.apply(&at(4), Signal::Answered { call: 7 }, 4);
        assert!(!all.list()[0].waiting);
    }

    #[test]
    fn a_connectors_form_given_up_is_no_longer_asked() {
        let payload = serde_json::json!({"hook_event_name": "Elicitation", "mcp_server_name": "s"});
        let read = |event: &str| {
            let mut payload = payload.clone();
            payload["hook_event_name"] = event.into();
            signal::read(&payload).unwrap()
        };
        let at = |at| Origin {
            at,
            ..from("a", "")
        };
        let mut all = Sessions::default();
        all.apply(&at(1), tool("1"), 1);
        all.apply(&at(2), read("Elicitation"), 2);
        assert!(all.list()[0].waiting && all.list()[0].asking);
        all.apply(&at(3), read("ElicitationResult"), 3);
        assert!(!all.list()[0].waiting);
        // The tool ends with no word of an answer.
        all.apply(&at(4), read("Elicitation"), 4);
        all.apply(&at(5), done("1"), 5);
        assert!(!all.list()[0].waiting);
    }

    #[test]
    fn what_its_app_asks_by_itself_waits_for_the_user() {
        let host = "local_97f26afe-1d1f-413b-ba8f-17f17e40e829";
        let at = |at| Origin {
            in_app: true,
            host: host.into(),
            at,
            ..from("a", "")
        };
        let tool = |id: &str| Signal::Tool {
            id: id.into(),
            label: "Using Claude_Browser".into(),
            asks: Vec::new(),
        };
        let done = |id: &str| Signal::ToolDone {
            id: id.into(),
            failed: false,
            call: 9,
        };
        let shows = |all: &Sessions| (all.list()[0].waiting, all.list()[0].wants.clone());
        let nothing = (false, String::new());
        let mut all = Sessions::default();
        assert!(!all.app_asked(host, "1", "click", 5) && !all.app_may_ask());
        all.apply(&at(10), tool("t1"), 10);
        all.apply(&at(10), tool("t2"), 10);
        assert!(all.app_may_ask());
        assert!(!all.app_asked("local_other", "1", "click", 20));
        assert!(all.app_asked(host, "1", "click", 20) && !all.app_asked(host, "1", "click", 21));
        assert!(all.app_asked(host, "2", "type", 22));
        assert_eq!(shows(&all), (true, "click".into()));
        // Another tool called or done beside it is no answer.
        all.apply(&at(3000), tool("t3"), 3000);
        all.apply(&at(3001), done("t3"), 3001);
        assert!(all.app_answered("1") && !all.app_answered("1"));
        assert_eq!(shows(&all), (true, "type".into()));
        assert!(all.app_answered("2"));
        assert_eq!(shows(&all), nothing);
        // Its answer never told: over with its tools, or its turn.
        all.app_asked(host, "3", "click", 3100);
        all.apply(&at(3200), done("t1"), 3200);
        assert!(shows(&all).0);
        all.apply(&at(3201), done("t2"), 3201);
        assert_eq!(shows(&all), nothing);
        all.app_asked(host, "4", "click", 3300);
        all.apply(&at(3400), Signal::Interrupted, 3400);
        assert_eq!(shows(&all), nothing);
        assert!(!all.app_may_ask());
    }
}
