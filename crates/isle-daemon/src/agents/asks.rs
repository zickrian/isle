// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the agents ask, waiting for the user's answer on the island.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::Duration;

use isle_core::agents::ask::{Ask, Reply};
use isle_core::agents::session::Origin;
use isle_core::agents::signal::Signal;
use isle_core::agents::{ANSWER_WITHIN, MAX_WAITING, STILL_ASKING};
use tokio::sync::oneshot;
use tokio::time::Instant;
use zbus::fdo;
use zbus::names::UniqueName;

use super::live::Sent;

/// Calls answered whose end is waited for, at most.
const MAX_ANSWERED: usize = 32;

/// Whether GNOME's screen is locked (its ScreenSaver says so); a desktop without one is not. A shell too busy to say
/// within a second can show nothing either.
pub async fn screen_locked(bus: &zbus::Connection) -> bool {
    let call = bus.call_method(
        Some("org.gnome.ScreenSaver"),
        "/org/gnome/ScreenSaver",
        Some("org.gnome.ScreenSaver"),
        "GetActive",
        &(),
    );
    match tokio::time::timeout(Duration::from_secs(1), call).await {
        Ok(Ok(reply)) => reply.body().deserialize::<bool>().unwrap_or(false),
        Ok(Err(_)) => false,
        Err(_) => true,
    }
}

/// Whether the island is there to answer asks, as the extension last said (see `SetPresent`).
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Island {
    /// Never told (an older extension never says): taken as there, as before.
    #[default]
    Unknown,
    /// There, in GNOME Shell on this bus name: the name leaving the bus takes the island with it.
    There(UniqueName<'static>),
    Gone,
}

impl Island {
    /// GNOME Shell's bus name, while it has the island.
    pub fn shell(&self) -> Option<UniqueName<'static>> {
        match self {
            Island::There(shell) => Some(shell.clone()),
            _ => None,
        }
    }
}

/// Which call of which session asks, and since when.
#[derive(Debug, Clone, Default)]
pub struct Turn {
    pub provider: String,
    pub session: String,
    /// The subagent, if one asks.
    pub helper: String,
    pub call: u64,
    /// When its hook started (ms).
    pub at: u64,
}

/// One that waits for the user: where the answer goes, and what is asked if not a permission.
struct Waiting {
    number: u64,
    turn: Turn,
    ask: Option<Ask>,
    /// Codex's server, when it takes the answer after the terminal asks too.
    server: Option<u32>,
    answer: oneshot::Sender<String>,
}

/// A question of Codex's back in its terminal, that the island can still answer.
#[derive(Clone)]
pub struct Kept {
    pub turn: Turn,
    pub ask: Ask,
    pub server: u32,
}

/// Why a reply was not taken.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Nobody waits for it any more.
    Over,
    /// It does not answer what was asked, which goes on waiting.
    Misfit(String),
}

/// What waits for the user, by id; and whether anyone can answer.
pub struct Asks {
    waiting: HashMap<String, Waiting>,
    kept: HashMap<String, Kept>,
    /// Calls the user answered here that are not done yet: their end is not that of another alike.
    answered: Vec<Turn>,
    pub island: Island,
    /// Whether questions and plans come to the island too (see `SetQuestions`).
    questions: bool,
    asked: u64,
    /// In each id, so one from before isled started anew is nobody's now.
    run: u64,
}

impl Default for Asks {
    fn default() -> Self {
        Self {
            waiting: HashMap::new(),
            kept: HashMap::new(),
            answered: Vec::new(),
            island: Island::default(),
            questions: false,
            asked: 0,
            run: RandomState::new().build_hasher().finish(),
        }
    }
}

impl Asks {
    /// The island came, in GNOME Shell on bus name `shell`, or went (`None`): then every ask waiting is
    /// let go, and the AIs ask in their terminals.
    pub fn island(&mut self, shell: Option<UniqueName<'static>>) {
        self.island = match shell {
            Some(shell) => Island::There(shell),
            None => {
                self.let_go(|_| true);
                self.kept.clear();
                Island::Gone
            }
        };
    }

    /// GNOME Shell's `shell` left the bus: the island it had is gone, not one a newer shell has.
    pub fn left(&mut self, shell: &UniqueName<'_>) {
        if matches!(&self.island, Island::There(there) if there == shell) {
            self.island(None);
        }
    }

    pub fn questions(&self) -> bool {
        self.questions
    }

    /// Off, the ones waiting go back to their terminals, and those there are no longer the island's: their ids.
    pub fn set_questions(&mut self, on: bool) -> Vec<String> {
        self.questions = on;
        if on {
            return Vec::new();
        }
        self.let_go(|waiting| waiting.ask.is_some());
        self.kept.drain().map(|(id, _)| id).collect()
    }

    /// Takes one to wait for its answer: its id, and where that comes. `None` with no island there, or too many
    /// waiting already. With Codex's `server`, a question given back is kept.
    pub fn wait(
        &mut self,
        turn: Turn,
        ask: Option<Ask>,
        server: Option<u32>,
    ) -> Option<(String, oneshot::Receiver<String>)> {
        if self.island == Island::Gone || self.waiting.len() >= MAX_WAITING {
            return None;
        }
        let number = self.asked;
        self.asked += 1;
        let id = format!("{}-{:016x}-{number}", turn.provider, self.run);
        let (answer, answered) = oneshot::channel();
        let waiting = Waiting {
            number,
            turn,
            ask,
            server,
            answer,
        };
        self.waiting.insert(id.clone(), waiting);
        Some((id, answered))
    }

    /// The user's `decision` on permission `id`; nothing for one no longer waiting, or that is no permission. "" gives
    /// a question or a plan back to its terminal too. Whether its agent waited for it.
    pub fn resolve(&mut self, id: &str, decision: &str) -> bool {
        let permission = |waiting: &Waiting| waiting.ask.is_none();
        if decision.is_empty() {
            return self.lapse(id);
        }
        if !self.waiting.get(id).is_some_and(permission) {
            return false;
        }
        if decision != "deny" {
            self.goes_on(id);
        }
        self.give(id, decision.to_owned())
    }

    /// The calls the agent `from` is of still has here, for the user to answer.
    pub fn held(&self, from: &Origin) -> Vec<u64> {
        let turns = self.waiting.values().map(|waiting| &waiting.turn);
        turns
            .filter(|turn| {
                turn.provider == from.provider
                    && turn.session == from.session
                    && turn.helper == from.helper
            })
            .map(|turn| turn.call)
            .collect()
    }

    /// `id` goes back to its agent unanswered; whether it still waited. One Codex's server takes an answer to later is
    /// kept.
    pub fn lapse(&mut self, id: &str) -> bool {
        let Some(waiting) = self.waiting.remove(id) else {
            return false;
        };
        waiting.answer.send(String::new()).ok();
        if let (Some(ask), Some(server)) = (waiting.ask, waiting.server) {
            let turn = waiting.turn;
            // A session asks one at a time: any before it is over. With too many, this one is not kept: the island hears of
            // it, as it would not of another let go.
            self.kept
                .retain(|_, kept| kept.turn.session != turn.session);
            if self.kept.len() < MAX_WAITING {
                self.kept.insert(id.to_owned(), Kept { turn, ask, server });
            }
        }
        true
    }

    /// Whether `id`, back in its terminal, can still be answered here.
    pub fn keeps(&self, id: &str) -> bool {
        self.kept.contains_key(id)
    }

    /// Question `id`, back in its terminal, is over; whether it was there.
    pub fn taken(&mut self, id: &str) -> bool {
        self.kept.remove(id).is_some()
    }

    /// The user's `reply`, as JSON, to question or plan `id`: refused, and still waiting, unless it answers just
    /// what was asked. One back in its terminal is returned, for Codex's server to be given the reply, and stays until
    /// that took it (see `taken`): not taken, it can be answered again.
    pub fn answer(&mut self, id: &str, reply: &str) -> Result<Option<(Kept, Reply)>, Refused> {
        let waiting = self.waiting.get(id).map(|waiting| waiting.ask.as_ref());
        let Some(ask) = waiting.or_else(|| self.kept.get(id).map(|kept| Some(&kept.ask))) else {
            return Err(Refused::Over);
        };
        let misfit = |err: serde_json::Error| Refused::Misfit(err.to_string());
        let read: Reply = serde_json::from_str(reply).map_err(misfit)?;
        if !ask.is_some_and(|ask| ask.takes(&read)) {
            return Err(Refused::Misfit("no answer to what was asked".into()));
        }
        if let Some(kept) = self.kept.get(id) {
            return Ok(Some((kept.clone(), read)));
        }
        self.goes_on(id);
        self.give(id, serde_json::to_string(&read).unwrap_or_default());
        Ok(None)
    }

    /// The call of `id`, answered here, says so once done. Not Codex's question, which the answer stops.
    fn goes_on(&mut self, id: &str) {
        let Some(waiting) = self.waiting.get(id) else {
            return;
        };
        if waiting.turn.provider == "codex" && waiting.ask.is_some() {
            return;
        }
        if self.answered.len() >= MAX_ANSWERED {
            self.answered.remove(0);
        }
        self.answered.push(waiting.turn.clone());
    }

    /// Whether it was still waited for.
    fn give(&mut self, id: &str, answer: String) -> bool {
        let waiting = self.waiting.remove(id);
        waiting.is_some_and(|waiting| waiting.answer.send(answer).is_ok())
    }

    /// No longer waits for `id`; whether it did.
    pub fn over(&mut self, id: &str) -> bool {
        self.waiting.remove(id).is_some()
    }

    /// Lets go of what a step of its session shows to be over: answered in the terminal, or left behind. The ids of
    /// those kept that are.
    pub fn passed(&mut self, sent: &Sent) -> Vec<String> {
        let from = &sent.from;
        let its = |turn: &Turn| {
            turn.provider == from.provider && turn.session == from.session && turn.at <= from.at
        };
        match &sent.signal {
            // Two calls alike: the first asked is the first done.
            Signal::ToolDone { call, .. } => {
                let mut answered = self.answered.iter();
                let own =
                    answered.position(|t| its(t) && t.helper == from.helper && t.call == *call);
                if let Some(own) = own {
                    self.answered.remove(own);
                    return Vec::new();
                }
                let same = self.waiting.iter().filter(|(_, w)| {
                    its(&w.turn) && w.turn.helper == from.helper && w.turn.call == *call
                });
                let first = same.min_by_key(|(_, w)| w.number).map(|(id, _)| id.clone());
                if let Some(id) = first {
                    self.give(&id, String::new());
                }
                return self.forget(|kept| its(&kept.turn) && kept.turn.call == *call);
            }
            Signal::HelperDone { id } => self.let_go(|w| its(&w.turn) && w.turn.helper == *id),
            Signal::Prompted
            | Signal::Stopped {
                background: false, ..
            }
            | Signal::Failed { .. }
            | Signal::Interrupted
            | Signal::Ended
                if from.helper.is_empty() =>
            {
                self.let_go(|w| its(&w.turn));
                self.answered.retain(|turn| !its(turn));
                return self.forget(|kept| its(&kept.turn));
            }
            _ => {}
        }
        Vec::new()
    }

    fn forget(&mut self, matches: impl Fn(&Kept) -> bool) -> Vec<String> {
        let over = self.kept.extract_if(|_, kept| matches(kept));
        over.map(|(id, _)| id).collect()
    }

    /// Gives those that match back to their agents, unanswered.
    fn let_go(&mut self, matches: impl Fn(&Waiting) -> bool) {
        for (_, waiting) in self.waiting.extract_if(|_, waiting| matches(waiting)) {
            waiting.answer.send(String::new()).ok();
        }
    }
}

/// The user's answer, or "" if none comes in time or one of `watched` leaves the bus: the hook asking (the
/// AI moved on), or GNOME Shell with the island.
pub async fn wait_for_answer(
    dbus: Option<&fdo::DBusProxy<'_>>,
    watched: &[UniqueName<'static>],
    mut answered: oneshot::Receiver<String>,
) -> String {
    let deadline = Instant::now() + ANSWER_WITHIN;
    loop {
        tokio::select! {
            answer = &mut answered => return answer.unwrap_or_default(),
            () = tokio::time::sleep(STILL_ASKING) => {
                if Instant::now() >= deadline {
                    return String::new();
                }
                for name in watched {
                    if !on_bus(dbus, name).await {
                        return String::new();
                    }
                }
            }
        }
    }
}

/// Whether `name` is still on the bus; true when that can't be told.
pub async fn on_bus(dbus: Option<&fdo::DBusProxy<'_>>, name: &UniqueName<'_>) -> bool {
    match dbus {
        Some(dbus) => dbus
            .name_has_owner(name.as_ref().into())
            .await
            .unwrap_or(true),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    fn turn(session: &str, helper: &str, call: u64) -> Turn {
        Turn {
            provider: "claude".into(),
            session: session.into(),
            helper: helper.into(),
            call,
            at: 10,
        }
    }

    fn question() -> Option<Ask> {
        let input = json!({"questions": [{"question": "Which?", "options": [{"label": "a"}, {"label": "b"}]}]});
        Ask::of("AskUserQuestion", &input)
    }

    fn sent(session: &str, helper: &str, at: u64, signal: Signal) -> Sent {
        Sent {
            from: Origin {
                provider: "claude".into(),
                session: session.into(),
                helper: helper.into(),
                at,
                ..Origin::default()
            },
            signal,
            agent: None,
            space: None,
            woken: false,
        }
    }

    fn done(call: u64) -> Signal {
        Signal::ToolDone {
            id: "t".into(),
            failed: false,
            call,
        }
    }

    #[test]
    fn asks_wait_only_while_the_island_is_there() {
        let shell = UniqueName::try_from(":1.12").unwrap();
        let mut asks = Asks::default();
        // Never told (an older extension): asks wait, as before.
        let (_, mut first) = asks.wait(Turn::default(), None, None).unwrap();
        asks.island(Some(shell.clone()));
        let (_, mut second) = asks.wait(Turn::default(), None, None).unwrap();
        // Another shell leaving the bus changes nothing; this one leaving lets every ask go at once.
        asks.left(&UniqueName::try_from(":1.40").unwrap());
        assert!(first.try_recv().is_err() && asks.waiting.len() == 2);
        asks.left(&shell);
        assert_eq!(first.try_recv().unwrap(), "");
        assert_eq!(second.try_recv().unwrap(), "");
        assert!(asks.waiting.is_empty());
        // Gone: a new ask doesn't wait, until the island is back.
        assert!(asks.wait(Turn::default(), None, None).is_none());
        asks.island(Some(UniqueName::try_from(":1.77").unwrap()));
        assert!(asks.wait(Turn::default(), None, None).is_some());
        // Turned off: the same.
        asks.island(None);
        assert!(asks.waiting.is_empty() && asks.island == Island::Gone);
        // At most `MAX_WAITING` at once.
        asks.island(Some(shell));
        for _ in 0..MAX_WAITING {
            assert!(asks.wait(Turn::default(), None, None).is_some());
        }
        assert!(asks.wait(Turn::default(), None, None).is_none());
    }

    #[test]
    fn each_gets_its_own_answer_and_only_one_that_fits() {
        let mut asks = Asks::default();
        let (one, mut first) = asks.wait(turn("a", "", 1), question(), None).unwrap();
        let (two, mut second) = asks.wait(turn("b", "", 1), question(), None).unwrap();
        let (three, mut permission) = asks.wait(turn("c", "", 1), None, None).unwrap();
        for bad in [
            "",
            "allow",
            r#"{"kind":"approve"}"#,
            r#"{"kind":"answers","answers":[{"picked":[2]}]}"#,
        ] {
            assert!(asks.answer(&two, bad).is_err(), "{bad}");
        }
        // One kind's answer never settles the other.
        asks.resolve(&two, "allow");
        assert!(asks.answer(&three, r#"{"kind":"approve"}"#).is_err());
        assert!(second.try_recv().is_err() && permission.try_recv().is_err());
        let reply = r#"{"kind":"answers","answers":[{"picked":[1]}]}"#;
        asks.answer(&two, reply).unwrap();
        assert!(second.try_recv().unwrap().contains("[1]"));
        assert!(first.try_recv().is_err());
        // Answered twice, or one never asked: whoever answers hears that nobody took it.
        for over in [two.as_str(), "claude-99"] {
            assert!(matches!(asks.answer(over, reply), Err(Refused::Over)));
        }
        asks.resolve(&three, "deny");
        assert_eq!(permission.try_recv().unwrap(), "deny");
        assert!(asks.over(&one) && !asks.over(&one));
    }

    #[test]
    fn what_is_answered_in_the_terminal_is_let_go() {
        let mut asks = Asks::default();
        let wait = |asks: &mut Asks, session, helper, call| {
            asks.wait(turn(session, helper, call), question(), None)
                .unwrap()
                .1
        };
        let mut first = wait(&mut asks, "a", "", 1);
        let mut alike = wait(&mut asks, "a", "", 1);
        let mut helpers = wait(&mut asks, "a", "h", 1);
        let mut other = wait(&mut asks, "b", "", 1);
        // Another call, one from before it was asked, or another session's: none of them.
        for step in [
            sent("a", "", 20, done(2)),
            sent("a", "", 9, done(1)),
            sent("c", "", 20, done(1)),
            sent("a", "", 9, Signal::Prompted),
        ] {
            asks.passed(&step);
        }
        assert_eq!(asks.waiting.len(), 4);
        asks.passed(&sent("a", "", 20, done(1)));
        assert_eq!(first.try_recv().unwrap(), "");
        assert!(alike.try_recv().is_err() && helpers.try_recv().is_err());
        asks.passed(&sent("a", "", 20, Signal::HelperDone { id: "h".into() }));
        assert_eq!(helpers.try_recv().unwrap(), "");
        asks.passed(&sent("a", "", 20, Signal::Interrupted));
        assert_eq!(alike.try_recv().unwrap(), "");
        assert!(other.try_recv().is_err());
    }

    #[test]
    fn what_codex_asks_in_its_terminal_can_still_be_answered() {
        let mut asks = Asks::default();
        let reply = r#"{"kind":"answers","answers":[{"picked":[1]}]}"#;
        let back = |asks: &mut Asks, session: &str| {
            let (id, mut given) = asks
                .wait(turn(session, "", 1), question(), Some(7))
                .unwrap();
            asks.resolve(&id, "");
            assert_eq!(given.try_recv().unwrap(), "");
            id
        };
        let first = back(&mut asks, "a");
        assert!(asks.answer(&first, r#"{"kind":"approve"}"#).is_err() && asks.keeps(&first));
        let (kept, _) = asks.answer(&first, reply).unwrap().unwrap();
        assert_eq!((kept.server, kept.turn.session.as_str()), (7, "a"));
        // Until Codex takes it, it can be answered again.
        assert!(asks.keeps(&first) && asks.answer(&first, reply).unwrap().is_some());
        assert!(asks.taken(&first) && !asks.taken(&first));
        assert!(asks.answer(&first, reply).is_err());
        // Over in its terminal: answered, or left. Steps from before it, or of another session, are neither.
        let second = back(&mut asks, "a");
        for step in [
            sent("a", "", 9, done(1)),
            sent("a", "", 20, done(2)),
            sent("b", "", 20, Signal::Interrupted),
        ] {
            assert!(asks.passed(&step).is_empty());
        }
        assert_eq!(asks.passed(&sent("a", "", 20, done(1))), [second]);
        let third = back(&mut asks, "a");
        let stopped = sent("a", "", 20, Signal::Interrupted);
        assert_eq!(asks.passed(&stopped), [third]);
        // The next one it asks takes its place, and few are kept.
        let (old, new) = (back(&mut asks, "a"), back(&mut asks, "a"));
        assert!(!asks.keeps(&old) && asks.keeps(&new));
        for i in 1..MAX_WAITING {
            let id = back(&mut asks, &i.to_string());
            assert!(asks.keeps(&id));
        }
        let more = back(&mut asks, "more");
        assert!(asks.keeps(&new) && !asks.keeps(&more));
        assert_eq!(asks.set_questions(false).len(), MAX_WAITING);
        // One nobody else can answer is not.
        let (id, _) = asks.wait(turn("a", "", 1), question(), None).unwrap();
        asks.resolve(&id, "");
        assert!(!asks.keeps(&id));
        // Over while it waited: nothing to keep.
        let (id, _) = asks.wait(turn("a", "", 1), question(), Some(7)).unwrap();
        asks.passed(&stopped);
        assert!(!asks.lapse(&id) && !asks.keeps(&id));
        let id = back(&mut asks, "a");
        asks.island(None);
        assert!(!asks.keeps(&id));
    }

    #[test]
    fn one_answered_here_ends_no_other() {
        let mut asks = Asks::default();
        let reply = r#"{"kind":"answers","answers":[{"picked":[1]}]}"#;
        // Two questions at once, and two commands alike: the end of the one answered lets go of neither other.
        let (first, _) = asks.wait(turn("a", "", 1), question(), None).unwrap();
        let (_, mut second) = asks.wait(turn("a", "", 3), question(), None).unwrap();
        asks.answer(&first, reply).unwrap();
        asks.passed(&sent("a", "", 20, done(1)));
        assert!(second.try_recv().is_err());
        let (one, _) = asks.wait(turn("a", "", 2), None, None).unwrap();
        let (_, mut other) = asks.wait(turn("a", "", 2), None, None).unwrap();
        asks.resolve(&one, "allow");
        asks.passed(&sent("a", "", 20, done(2)));
        assert!(other.try_recv().is_err());
        asks.passed(&sent("a", "", 20, done(2)));
        assert_eq!(other.try_recv().unwrap(), "");
        // One stopped never says it is done: forgotten with its turn.
        let (one, _) = asks.wait(turn("a", "", 2), None, None).unwrap();
        asks.resolve(&one, "allow");
        asks.passed(&sent("a", "", 20, Signal::Interrupted));
        assert!(asks.answered.is_empty());
    }

    #[test]
    fn a_decision_says_whether_anyone_waited_for_it() {
        let mut asks = Asks::default();
        let (id, _given) = asks.wait(turn("a", "", 1), None, None).unwrap();
        assert!(asks.resolve(&id, "allow"));
        // Its agent has it already, or left.
        assert!(!asks.resolve(&id, "allow") && !asks.resolve(&id, ""));
        let (id, given) = asks.wait(turn("a", "", 1), None, None).unwrap();
        drop(given);
        assert!(!asks.resolve(&id, "allow"));
        // A question takes no permission's answer.
        let (id, _given) = asks.wait(turn("a", "", 2), question(), None).unwrap();
        assert!(!asks.resolve(&id, "allow") && asks.resolve(&id, ""));
    }

    #[test]
    fn it_knows_what_an_agent_still_has_on_the_island() {
        let mut asks = Asks::default();
        let from = |session: &str, helper: &str| sent(session, helper, 20, done(9)).from;
        let (id, _given) = asks.wait(turn("a", "", 1), None, None).unwrap();
        let _other = asks.wait(turn("a", "h", 2), None, None).unwrap();
        assert_eq!(asks.held(&from("a", "")), [1]);
        assert_eq!(asks.held(&from("a", "h")), [2]);
        assert!(asks.held(&from("b", "")).is_empty());
        asks.resolve(&id, "");
        assert!(asks.held(&from("a", "")).is_empty());
    }

    #[test]
    fn questions_turned_off_go_back_and_permissions_stay() {
        let mut asks = Asks::default();
        assert!(!asks.questions());
        asks.set_questions(true);
        let (_, mut question) = asks.wait(turn("a", "", 1), question(), None).unwrap();
        let (_, mut permission) = asks.wait(turn("a", "", 2), None, None).unwrap();
        asks.set_questions(false);
        assert_eq!(question.try_recv().unwrap(), "");
        assert!(permission.try_recv().is_err());
    }
}
