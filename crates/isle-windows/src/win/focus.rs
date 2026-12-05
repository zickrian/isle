// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Do Not Disturb while focusing, as Windows lets Isle do it (see crate::focus): while a focus session is under
//! way, Isle's own alerts that GNOME's Do Not Disturb would hold back wait instead of showing.

use super::App;
use super::island::now_ms;

impl App {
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
