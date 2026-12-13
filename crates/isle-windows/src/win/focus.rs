// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Do Not Disturb while focusing, as Windows lets Isle do it (see crate::focus): while a focus session is under
//! way, Isle's own alerts that GNOME's Do Not Disturb would hold back wait instead of showing.

use super::App;
use super::alert::{Alert, Lead};
use super::island::now_ms;
use super::pages::Action;
use super::pages::notifications::Ask;

impl App {
    /// The first focus session asking for quiet while Windows' own Do not disturb is off: said once, quietly, that
    /// other apps' banners still show, with Windows' notification settings a click away. Isle can't switch Windows'
    /// own (see crate::focus), so it says where it is.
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
            subtitle: "Turn on Do not disturb in Windows".into(),
            action: Some(("Open", Action::Notifications(Ask::WindowsDoNotDisturb))),
            millis: 8000,
            ..Alert::default()
        });
    }
    /// Whether an alert that isn't urgent stays off the island now (GNOME's `this._notifications.dnd` in
    /// `_postSystemAlert` and `_onNowPlaying`): the network, Caps Lock, a new song, and a notification's banner
    /// unless it is critical. The volume and brightness, the timer's own alerts, reminders and calendar events
    /// still show, as on GNOME. Under Windows' Do Not Disturb, Isle's own (the Notifications page's bell), or a
    /// focus session that asks for it.
    pub(super) fn quiet(&self) -> bool {
        self.settings.notifications_muted
            || self.windows_holds()
            || crate::focus::quiet(self.settings.focus_dnd, &self.timer.view(now_ms()))
    }

    /// Whether Windows' notifications' mode holds alerts back now. Not the alarms only Windows turns on by itself
    /// while something is full screen, when Settings brings alerts out over it (`alerts-over-fullscreen`): that is
    /// what the setting asks for. Do Not Disturb the user turned on still holds them.
    pub(super) fn windows_holds(&self) -> bool {
        super::notifications::do_not_disturb()
            && !(self.settings.alerts_over_fullscreen
                && self.island.hidden
                && super::notifications::alarms_only())
    }
}
