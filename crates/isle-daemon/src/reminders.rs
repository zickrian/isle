// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use isle_core::reminders::{Reminder, Reminders};
use zbus::object_server::SignalEmitter;
use zbus::{fdo, interface};

use crate::clock::now_ms;
use crate::store::Store;

/// The longest delay a reminder takes: a week.
const MAX_DELAY_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// A reminder's text holds at most this many characters; a longer one kept by an older isled shows cut.
const MAX_TEXT: usize = 200;

/// The reminders as published: every one, each text cut to `MAX_TEXT` characters.
fn shown(items: &[Reminder]) -> Vec<Reminder> {
    items
        .iter()
        .map(|item| Reminder {
            text: item.text.chars().take(MAX_TEXT).collect(),
            ..item.clone()
        })
        .collect()
}

/// The reminders D-Bus service, kept on disk so they survive a restart.
pub struct RemindersService {
    reminders: Reminders,
    store: Store<Reminders>,
}

impl RemindersService {
    /// Reads the saved reminders, or starts with none.
    pub fn load() -> Self {
        let mut store = Store::new("reminders");
        let reminders = store.load();
        Self { reminders, store }
    }

    /// The current reminders, for the daemon's own checks.
    pub fn reminders(&self) -> &Reminders {
        &self.reminders
    }
}

#[interface(name = "io.github.zickrian.isle.Reminders1")]
impl RemindersService {
    /// Adds a reminder due `delay_ms` from now and returns its id.
    async fn add(
        &mut self,
        delay_ms: u64,
        text: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<u64> {
        if delay_ms > MAX_DELAY_MS {
            return Err(fdo::Error::InvalidArgs(
                "a reminder is at most a week away".into(),
            ));
        }
        if text.chars().count() > MAX_TEXT {
            return Err(fdo::Error::LimitsExceeded(format!(
                "a reminder's text holds at most {MAX_TEXT} characters"
            )));
        }
        let id = self
            .reminders
            .add(text, now_ms() + delay_ms as i64)
            .ok_or_else(|| fdo::Error::InvalidArgs("a reminder needs text, and room".into()))?;
        self.store.save(&self.reminders);
        self.items_changed(&emitter).await?;
        Ok(id)
    }

    /// Forgets a reminder once it has been shown.
    async fn dismiss(
        &mut self,
        id: u64,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        if self.reminders.dismiss(id) {
            self.store.save(&self.reminders);
            self.items_changed(&emitter).await?;
        }
        Ok(())
    }

    /// JSON array of `{id, text, due_ms}`, soonest first.
    #[zbus(property)]
    fn items(&self) -> String {
        serde_json::to_string(&shown(self.reminders.items())).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_kept_from_before_shows_cut_and_stays_whole() {
        let mut reminders = Reminders::default();
        reminders.add(&"ß".repeat(MAX_TEXT + 9), 5).unwrap();
        let shown = shown(reminders.items());
        assert_eq!(shown[0].text.chars().count(), MAX_TEXT);
        assert_eq!(reminders.items()[0].text.chars().count(), MAX_TEXT + 9);
    }
}
