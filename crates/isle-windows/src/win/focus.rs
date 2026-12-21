// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use super::App;
use super::alert::{Alert, Lead};
use super::island::now_ms;
use super::pages::Action;
use super::pages::notifications::Ask;

impl App {
    /// The first focus session asking for quiet while Windows' own Do not disturb is off: said once, quietly, that
    /// other apps' banners still show, with Windows' notification settings a click away.
    pub(super) fn focus_hint(&mut self) {
        if !crate::focus::hint_due(
            self.settings.focus_dnd,
            self.settings.focus_dnd_hinted,
            super::notifications::do_not_disturb(),
            &self.timer.view(now_ms()),
        ) {
            return;
        }
        self.adopt(crate::settings::Settings {
            focus_dnd_hinted: true,
            ..self.settings.clone()
        });
        self.post(Alert {
            key: "focus-dnd",
            lead: Lead::Icon("isle-moon"),
            title: "Other apps can still show banners".into(),
            subtitle: format!(
                "Turn on {} in Windows",
                crate::system::quiet(super::is_eleven()).0
            ),
            action: Some(("Open", Action::Notifications(Ask::DoNotDisturb))),
            millis: 8000,
            ..Alert::default()
        });
    }
    /// Whether an alert that isn't urgent stays off the island now (GNOME's `this._notifications.dnd` in
    /// `_postSystemAlert` and `_onNowPlaying`): the network, Caps Lock, a new song.
    pub(super) fn quiet(&self) -> bool {
        self.windows_holds()
            || crate::focus::quiet(self.settings.focus_dnd, &self.timer.view(now_ms()))
    }

    /// Whether Windows' notifications' mode holds alerts back now.
    pub(super) fn windows_holds(&self) -> bool {
        super::notifications::do_not_disturb()
            && !(self.settings.alerts_over_fullscreen
                && self.island.hidden
                && super::notifications::alarms_only())
    }
}
