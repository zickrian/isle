// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the agents ask, waiting for the user's answer on the island.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::Duration;

use isle_core::agents::ask::{Ask, Reply};
use isle_core::agents::signal::Signal;
use isle_core::agents::{ANSWER_WITHIN, MAX_WAITING, STILL_ASKING};
use tokio::sync::oneshot;
use tokio::time::Instant;
use zbus::fdo;
use zbus::names::UniqueName;

use super::live::Sent;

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
    answer: oneshot::Sender<String>,
}

/// What waits for the user, by id; and whether anyone can answer.
pub struct Asks {
    waiting: HashMap<String, Waiting>,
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

    /// Off, the ones waiting go back to their terminals.
    pub fn set_questions(&mut self, on: bool) {
        self.questions = on;
        if !on {
            self.let_go(|waiting| waiting.ask.is_some());
        }
    }

    /// Takes one to wait for its answer: its id, and where that comes. `None` with no island there, or too many
    /// waiting already.
    pub fn wait(
        &mut self,
        turn: Turn,
        ask: Option<Ask>,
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
            answer,
        };
        self.waiting.insert(id.clone(), waiting);
        Some((id, answered))
    }

    /// The user's `decision` on permission `id`; nothing for one no longer waiting, or that is no permission. "" gives
    /// a question or a plan back to its terminal too.
    pub fn resolve(&mut self, id: &str, decision: &str) {
        let permission = |waiting: &Waiting| waiting.ask.is_none();
        if decision.is_empty() || self.waiting.get(id).is_some_and(permission) {
            self.give(id, decision.to_owned());
        }
    }

    /// The user's `reply`, as JSON, to question or plan `id`: refused, and still waiting, unless it answers just
    /// what was asked. Nothing for one no longer waiting.
    pub fn answer(&mut self, id: &str, reply: &str) -> Result<(), String> {
        let Some(waiting) = self.waiting.get(id) else {
            return Ok(());
        };
        let read: Reply = serde_json::from_str(reply).map_err(|err| err.to_string())?;
        if !waiting.ask.as_ref().is_some_and(|ask| ask.takes(&read)) {
            return Err("no answer to what was asked".into());
        }
        self.give(id, serde_json::to_string(&read).unwrap_or_default());
        Ok(())
    }

    fn give(&mut self, id: &str, answer: String) {
        if let Some(waiting) = self.waiting.remove(id) {
            waiting.answer.send(answer).ok();
        }
    }

    /// No longer waits for `id`; whether it did.
    pub fn over(&mut self, id: &str) -> bool {
        self.waiting.remove(id).is_some()
    }

    /// Lets go of what a step of its session shows to be over: answered in the terminal, or left behind.
    pub fn passed(&mut self, sent: &Sent) {
        let from = &sent.from;
        let its = |turn: &Turn| {
            turn.provider == from.provider && turn.session == from.session && turn.at <= from.at
        };
        match &sent.signal {
            // Two calls alike: the first asked is the first done.
            Signal::ToolDone { call, .. } => {
                let same = self.waiting.iter().filter(|(_, w)| {
                    its(&w.turn) && w.turn.helper == from.helper && w.turn.call == *call
                });
                let first = same.min_by_key(|(_, w)| w.number).map(|(id, _)| id.clone());
                if let Some(id) = first {
                    self.give(&id, String::new());
                }
            }
            Signal::HelperDone { id } => self.let_go(|w| its(&w.turn) && w.turn.helper == *id),
            Signal::Prompted
            | Signal::Stopped { background: false }
            | Signal::Failed { .. }
            | Signal::Interrupted
            | Signal::Ended
                if from.helper.is_empty() =>
            {
                self.let_go(|w| its(&w.turn));
            }
            _ => {}
        }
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

    use isle_core::agents::session::Origin;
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
        let (_, mut first) = asks.wait(Turn::default(), None).unwrap();
        asks.island(Some(shell.clone()));
        let (_, mut second) = asks.wait(Turn::default(), None).unwrap();
        // Another shell leaving the bus changes nothing; this one leaving lets every ask go at once.
        asks.left(&UniqueName::try_from(":1.40").unwrap());
        assert!(first.try_recv().is_err() && asks.waiting.len() == 2);
        asks.left(&shell);
        assert_eq!(first.try_recv().unwrap(), "");
        assert_eq!(second.try_recv().unwrap(), "");
        assert!(asks.waiting.is_empty());
        // Gone: a new ask doesn't wait, until the island is back.
        assert!(asks.wait(Turn::default(), None).is_none());
        asks.island(Some(UniqueName::try_from(":1.77").unwrap()));
        assert!(asks.wait(Turn::default(), None).is_some());
        // Turned off: the same.
        asks.island(None);
        assert!(asks.waiting.is_empty() && asks.island == Island::Gone);
        // At most `MAX_WAITING` at once.
        asks.island(Some(shell));
        for _ in 0..MAX_WAITING {
            assert!(asks.wait(Turn::default(), None).is_some());
        }
        assert!(asks.wait(Turn::default(), None).is_none());
    }

    #[test]
    fn each_gets_its_own_answer_and_only_one_that_fits() {
        let mut asks = Asks::default();
        let (one, mut first) = asks.wait(turn("a", "", 1), question()).unwrap();
        let (two, mut second) = asks.wait(turn("b", "", 1), question()).unwrap();
        let (three, mut permission) = asks.wait(turn("c", "", 1), None).unwrap();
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
        // Answered twice, or one never asked: nothing happens.
        assert!(asks.answer(&two, reply).is_ok() && asks.answer("claude-99", "x").is_ok());
        asks.resolve(&three, "deny");
        assert_eq!(permission.try_recv().unwrap(), "deny");
        assert!(asks.over(&one) && !asks.over(&one));
    }

    #[test]
    fn what_is_answered_in_the_terminal_is_let_go() {
        let mut asks = Asks::default();
        let wait = |asks: &mut Asks, session, helper, call| {
            asks.wait(turn(session, helper, call), question())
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
    fn questions_turned_off_go_back_and_permissions_stay() {
        let mut asks = Asks::default();
        assert!(!asks.questions());
        asks.set_questions(true);
        let (_, mut question) = asks.wait(turn("a", "", 1), question()).unwrap();
        let (_, mut permission) = asks.wait(turn("a", "", 2), None).unwrap();
        asks.set_questions(false);
        assert_eq!(question.try_recv().unwrap(), "");
        assert!(permission.try_recv().is_err());
    }
}
