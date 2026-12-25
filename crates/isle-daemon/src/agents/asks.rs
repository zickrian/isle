// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the agents ask, waiting for the user's answer on the island.

use std::collections::HashMap;
use std::time::Duration;

use isle_core::agents::{ANSWER_WITHIN, MAX_WAITING, STILL_ASKING};
use tokio::sync::oneshot;
use tokio::time::Instant;
use zbus::fdo;
use zbus::names::UniqueName;

/// Whether GNOME's screen is locked (its ScreenSaver says so within a second); unknown counts as not.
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
        _ => false,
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

/// Permissions waiting for the user, by id, and where each answer goes; and whether anyone can answer.
#[derive(Default)]
pub struct Asks {
    pub waiting: HashMap<String, oneshot::Sender<String>>,
    pub island: Island,
}

impl Asks {
    /// The island came, in GNOME Shell on bus name `shell`, or went (`None`): then every ask waiting is
    /// let go, and the AIs ask in their terminals.
    pub fn island(&mut self, shell: Option<UniqueName<'static>>) {
        self.island = match shell {
            Some(shell) => Island::There(shell),
            None => {
                for (_, answer) in self.waiting.drain() {
                    answer.send(String::new()).ok();
                }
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

    /// Takes ask `id` to wait for `answer`; false with no island there, or too many waiting already.
    pub fn wait(&mut self, id: String, answer: oneshot::Sender<String>) -> bool {
        if self.island == Island::Gone || self.waiting.len() >= MAX_WAITING {
            return false;
        }
        self.waiting.insert(id, answer);
        true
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

    #[test]
    fn asks_wait_only_while_the_island_is_there() {
        let shell = UniqueName::try_from(":1.12").unwrap();
        let mut asks = Asks::default();
        // Never told (an older extension): asks wait, as before.
        let (answer, mut first) = oneshot::channel();
        assert!(asks.wait("claude-0".into(), answer));
        asks.island(Some(shell.clone()));
        let (answer, mut second) = oneshot::channel();
        assert!(asks.wait("codex-1".into(), answer));
        // Another shell leaving the bus changes nothing; this one leaving lets every ask go at once.
        asks.left(&UniqueName::try_from(":1.40").unwrap());
        assert!(first.try_recv().is_err() && asks.waiting.len() == 2);
        asks.left(&shell);
        assert_eq!(first.try_recv().unwrap(), "");
        assert_eq!(second.try_recv().unwrap(), "");
        assert!(asks.waiting.is_empty());
        // Gone: a new ask doesn't wait, until the island is back.
        let (answer, _) = oneshot::channel();
        assert!(!asks.wait("codex-2".into(), answer));
        asks.island(Some(UniqueName::try_from(":1.77").unwrap()));
        let (answer, _) = oneshot::channel();
        assert!(asks.wait("codex-3".into(), answer));
        // Turned off: the same.
        asks.island(None);
        assert!(asks.waiting.is_empty() && asks.island == Island::Gone);
        // At most `MAX_WAITING` at once.
        asks.island(Some(shell));
        for number in 0..MAX_WAITING {
            assert!(asks.wait(format!("claude-{number}"), oneshot::channel().0));
        }
        assert!(!asks.wait("claude-x".into(), oneshot::channel().0));
    }
}
