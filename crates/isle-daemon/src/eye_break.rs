// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::sync::Arc;

use isle_core::eye_break::{EyeBreakConfig, EyeBreakDay, EyeBreakHistory, EyeBreakView, EyeBreaks};
use log::warn;
use serde::Serialize;
use tokio::sync::Notify;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{fdo, interface};

use crate::clock::{daily_window, days_back, next_midnight, now_ms, today, wait_until};
use crate::store::Store;

/// Days of figures kept, and shown by the island.
const DAYS_KEPT: u32 = 30;
const DAYS_SHOWN: u32 = 7;

/// What the `State` property holds: the cycle plus today's count.
#[derive(Serialize)]
struct State {
    #[serde(flatten)]
    cycle: EyeBreakView,
    today_done: u32,
}

/// The EyeBreak1 D-Bus object. The settings are the extension's, sent anew whenever isled starts; only the days'
/// figures are kept on disk.
pub struct EyeBreakService {
    eyes: EyeBreaks,
    history: EyeBreakHistory,
    store: Store<EyeBreakHistory>,
    /// The day the figures not yet in `history` belong to.
    day: String,
    wake: Arc<Notify>,
}

impl EyeBreakService {
    /// Off until the extension sends its settings; the days' figures from disk.
    pub fn load() -> Self {
        let mut store = Store::new("eye-breaks");
        Self {
            eyes: EyeBreaks::default(),
            history: store.load(),
            store,
            day: today(),
            wake: Arc::default(),
        }
    }

    /// Adds what happened since the last time to its day.
    fn collect(&mut self) {
        let tally = self.eyes.take_tally(now_ms());
        let oldest = days_back(DAYS_KEPT).swap_remove(0);
        self.history.add(&self.day, &tally, &oldest);
        self.day = today();
    }

    /// Pauses or resumes for the quiet hours; when they next begin or end.
    fn sync_quiet(&mut self) -> Option<i64> {
        let now = now_ms();
        let window = self
            .eyes
            .quiet_hours()
            .and_then(|quiet| daily_window(quiet.from, quiet.to, now));
        self.eyes
            .set_quiet(window.filter(|w| w.start <= now).map(|w| w.end), now);
        window.map(|w| if w.start <= now { w.end } else { w.start })
    }

    /// Applies `change`, reschedules the wake-up and publishes the new state. The figures go to disk as the phase
    /// changes, not each time something begins or stops holding breaks.
    async fn change(
        &mut self,
        emitter: &SignalEmitter<'_>,
        change: impl FnOnce(&mut EyeBreaks, i64),
    ) -> fdo::Result<()> {
        let before = self.eyes.view().phase;
        change(&mut self.eyes, now_ms());
        self.sync_quiet();
        if self.eyes.view().phase != before {
            self.collect();
            self.store.save(&self.history);
        }
        self.wake.notify_one();
        Ok(self.state_changed(emitter).await?)
    }
}

#[interface(name = "io.github.zickrian.isle.EyeBreak1")]
impl EyeBreakService {
    /// Takes the extension's settings, a JSON-encoded `EyeBreakConfig`.
    async fn set_config(
        &mut self,
        config: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let config: EyeBreakConfig =
            serde_json::from_str(config).map_err(|err| fdo::Error::InvalidArgs(err.to_string()))?;
        self.change(&emitter, |eyes, now| eyes.set_config(config, now))
            .await
    }

    /// Nobody has been there for `idle_ms`; a negative number says somebody is again.
    async fn set_away(
        &mut self,
        idle_ms: i64,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.change(&emitter, |eyes, now| {
            eyes.set_away((idle_ms >= 0).then(|| now.saturating_sub(idle_ms)), now);
        })
        .await
    }

    /// Whether something (a call, a shared screen) holds breaks back.
    async fn set_held(
        &mut self,
        held: bool,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.change(&emitter, |eyes, now| eyes.set_held(held, now))
            .await
    }

    /// The user stopped typing: a break that is due starts.
    async fn input_paused(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.change(&emitter, EyeBreaks::input_paused).await
    }

    /// Starts a break right away.
    async fn rest_now(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.change(&emitter, EyeBreaks::rest_now).await
    }

    /// Puts the break off by `minutes`.
    async fn snooze(
        &mut self,
        minutes: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.change(&emitter, |eyes, now| eyes.snooze(minutes, now))
            .await
    }

    /// Leaves this break out.
    async fn skip(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.change(&emitter, EyeBreaks::skip).await
    }

    /// No breaks for `minutes`; 0 resumes them.
    async fn pause(
        &mut self,
        minutes: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.change(&emitter, |eyes, now| eyes.pause(minutes, now))
            .await
    }

    /// JSON array of the last seven days' `EyeBreakDay`, today last and up to this moment.
    fn history(&mut self) -> String {
        self.collect();
        let days: Vec<EyeBreakDay> = days_back(DAYS_SHOWN)
            .iter()
            .map(|date| self.history.on(date))
            .collect();
        serde_json::to_string(&days).unwrap_or_default()
    }

    /// Forgets every day's figures.
    async fn clear_history(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.collect();
        self.history = EyeBreakHistory::default();
        self.store.save(&self.history);
        Ok(self.state_changed(&emitter).await?)
    }

    /// JSON `EyeBreakView`, plus `today_done`.
    #[zbus(property)]
    fn state(&self) -> String {
        let state = State {
            cycle: self.eyes.view(),
            today_done: self.history.on(&today()).done,
        };
        serde_json::to_string(&state).unwrap_or_default()
    }

    /// A break ran to its end (not skipped, put off or slept through).
    #[zbus(signal)]
    async fn finished(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Moves the cycle on as each phase runs out, keeps the quiet hours, and closes each day's figures at midnight.
pub async fn run(iface: InterfaceRef<EyeBreakService>) {
    let wake = iface.get().await.wake.clone();
    loop {
        let (phase_end, quiet_change, midnight) = {
            let mut service = iface.get_mut().await;
            let quiet_change = service.sync_quiet();
            // Off, there is nothing to wake for.
            let midnight = next_midnight().filter(|_| service.eyes.is_on());
            (service.eyes.deadline(), quiet_change, midnight)
        };
        let deadline = [phase_end, quiet_change, midnight]
            .into_iter()
            .flatten()
            .min();
        if !wait_until(deadline, &wake).await {
            continue;
        }

        let mut service = iface.get_mut().await;
        let finished = service.eyes.tick(now_ms());
        service.sync_quiet();
        service.collect();
        service.store.save(&service.history);

        let emitter = iface.signal_emitter();
        let result = async {
            // First: the island turns the break into its end in place, before the state says it is over.
            if finished {
                EyeBreakService::finished(emitter).await?;
            }
            service.state_changed(emitter).await
        };
        if let Err(err) = result.await {
            warn!("could not announce the eye break: {err}");
        }
    }
}
