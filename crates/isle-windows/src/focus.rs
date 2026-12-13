// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Do Not Disturb while focusing (gnome-extension/src/focusMode.js, focusRules.js), as far as Windows lets Isle go.
//! On GNOME a focus session turns Do Not Disturb on, and GNOME then holds back notifications' banners and the
//! island's own alerts that aren't urgent (the network, Caps Lock, a new song: `_postSystemAlert`, `_onNowPlaying`
//! in controller.js). Windows 11 lets an app start and stop its Focus (and with it Do Not Disturb) only with a
//! token Microsoft grants (FocusSessionManager's TryStartFocusSession and DeactivateFocus are a Limited Access
//! Feature), so Isle can't switch Windows' own; what it can do is hold back those same alerts of its own while a
//! focus session is under way. There is nothing to give back afterwards: the session over, they come again.

use isle_core::pomodoro::{Phase, PomodoroView};

/// The focus session under way, by when it started (epoch ms; 0 when that isn't known), or none (`focusSession`):
/// a focus phase waiting for "Start focus" after a break is none yet; one paused part way still is.
pub fn session(view: &PomodoroView) -> Option<i64> {
    if view.phase != Phase::Focus {
        return None;
    }
    if let Some(started) = view.started_at_ms.filter(|&at| at != 0) {
        return Some(started);
    }
    (view.running || view.remaining_ms < view.duration_ms).then_some(0)
}

/// Whether Isle's alerts that aren't urgent wait now: Settings asks for it and a focus session is under way.
pub fn quiet(wanted: bool, view: &PomodoroView) -> bool {
    wanted && session(view).is_some()
}

/// Whether to say, once ever, that other apps can still show banners: a focus session asking for quiet is under way
/// (`wanted`), Windows' own Do not disturb is off (`windows_quiet`), and it wasn't said before (`said`).
pub fn hint_due(wanted: bool, said: bool, windows_quiet: bool, view: &PomodoroView) -> bool {
    quiet(wanted, view) && !said && !windows_quiet
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(phase: Phase, running: bool, started: Option<i64>, remaining: i64) -> PomodoroView {
        PomodoroView {
            phase,
            running,
            ends_at_ms: None,
            started_at_ms: started,
            remaining_ms: remaining,
            duration_ms: 1_500_000,
            completed_sessions: 0,
            sessions_before_long_break: 4,
        }
    }

    #[test]
    fn a_focus_session_is_quiet_while_it_is_under_way() {
        assert_eq!(
            session(&view(Phase::Focus, true, Some(42), 1_000)),
            Some(42)
        );
        // Paused part way: still the session.
        assert_eq!(
            session(&view(Phase::Focus, false, None, 1_000_000)),
            Some(0)
        );
        // Waiting for "Start focus" after a break: not yet.
        assert_eq!(session(&view(Phase::Focus, false, None, 1_500_000)), None);
        assert_eq!(
            session(&view(Phase::ShortBreak, true, Some(1), 1_000)),
            None
        );
        assert_eq!(session(&view(Phase::Idle, false, None, 0)), None);
        assert!(quiet(true, &view(Phase::Focus, true, Some(1), 10)));
        assert!(!quiet(false, &view(Phase::Focus, true, Some(1), 10)));
    }

    #[test]
    fn the_do_not_disturb_hint_comes_once_for_a_focus_session_with_windows_own_off() {
        let focusing = view(Phase::Focus, true, Some(1), 10);
        assert!(hint_due(true, false, false, &focusing));
        // Said already, Windows' own on, or Settings not asking for quiet: never.
        assert!(!hint_due(true, true, false, &focusing));
        assert!(!hint_due(true, false, true, &focusing));
        assert!(!hint_due(false, false, false, &focusing));
        // A break, or focus not started yet: not a focus session.
        assert!(!hint_due(
            true,
            false,
            false,
            &view(Phase::ShortBreak, true, Some(1), 10)
        ));
        assert!(!hint_due(
            true,
            false,
            false,
            &view(Phase::Focus, false, None, 1_500_000)
        ));
    }
}
