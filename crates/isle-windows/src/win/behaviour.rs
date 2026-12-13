// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! How the island behaves beyond opening and closing, as GNOME's Settings sets it: turning to a tab the pointer rests
//! on (`hover-tabs`), tucking the closed island away (`auto-hide`), showing alerts over a full-screen app
//! (`alerts-over-fullscreen`), and following the display in use (`island-monitor`).

use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, KillTimer, SW_SHOWNOACTIVATE, SetTimer, ShowWindow,
};

use super::App;
use crate::layout::State;
use crate::settings::{AutoHide, Monitor};

/// The pointer resting on a tab; the closed island off the pointer a while (auto-hide).
pub const HOVER_TAB_TIMER: usize = 7;
pub const TUCK_TIMER: usize = 8;
/// Brought out over a full-screen app, the island goes back once the pointer has been off it this long while it is
/// closed (a pill hangs clear of the screen's edge: the pointer needs the time to reach it); looked at again each
/// time while it is in use.
pub const UNREVEAL_TIMER: usize = 69;
const UNREVEAL_MS: u32 = 900;
/// A tab turns after the pointer rests on it this long, and not this soon after the island opens (HOVER_TAB_MS,
/// HOVER_TAB_AFTER_OPEN_MS in expanded.js).
const HOVER_TAB_MS: u32 = 150;
const HOVER_TAB_AFTER_OPEN: Duration = Duration::from_millis(400);

impl App {
    /// The pointer moved over the island: with `hover-tabs`, a tab it rests on turns to its page.
    pub(super) fn hover_tab(&mut self, x: i32, y: i32) {
        if !self.settings.hover_tabs || self.island.state != State::Open {
            return;
        }
        let tab = self
            .island
            .tab_under(x, y)
            .filter(|&kind| kind != self.island.page());
        if tab == self.hover_tab {
            return;
        }
        self.hover_tab = tab;
        unsafe {
            match tab {
                Some(_) => {
                    SetTimer(Some(self.island.hwnd), HOVER_TAB_TIMER, HOVER_TAB_MS, None);
                }
                None => {
                    let _ = KillTimer(Some(self.island.hwnd), HOVER_TAB_TIMER);
                }
            }
        }
    }

    /// The pointer rested on a tab: its page, unless the island has only just opened (the tabs were still coming).
    pub(super) fn hover_tab_timer(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), HOVER_TAB_TIMER);
        }
        let Some(kind) = self.hover_tab.take() else {
            return;
        };
        let settled = self
            .opened_at
            .is_some_and(|at| at.elapsed() >= HOVER_TAB_AFTER_OPEN);
        if self.island.state == State::Open && settled {
            self.island.show_page(kind);
            // Wider or narrower for the page now on (the lyrics, Home), as a tab's click does.
            self.island
                .go(&self.graphics, self.island.state, &self.settings);
            self.follow_ticks();
        }
    }

    /// The island opened: when, for the tabs' hover.
    pub(super) fn opened(&mut self) {
        self.opened_at = Some(Instant::now());
        self.hover_tab = None;
    }

    /// The pointer came onto the island (or the strip left of it at the screen's top): tucked away, it comes back
    /// down, and stays while the pointer is on it.
    pub(super) fn pointer_came(&mut self) {
        if std::mem::take(&mut self.tuck_waiting) {
            unsafe {
                let _ = KillTimer(Some(self.island.hwnd), TUCK_TIMER);
            }
        }
        self.untuck();
    }

    /// The pointer is off the island (it left, or the island closed): auto-hide may tuck it away again, and one
    /// brought out over a full-screen app goes back into hiding.
    pub(super) fn pointer_gone(&mut self) {
        if self.lurking {
            return;
        }
        if self.revealed {
            unsafe {
                SetTimer(Some(self.island.hwnd), UNREVEAL_TIMER, UNREVEAL_MS, None);
            }
        }
        self.sync_tuck();
    }

    /// The island brought out over a full-screen app has been left a while: back into hiding once it is closed
    /// with the pointer off it; while it is still in use, looked at again later.
    pub(super) fn unreveal_timer(&mut self) {
        if !self.revealed {
            unsafe {
                let _ = KillTimer(Some(self.island.hwnd), UNREVEAL_TIMER);
            }
            return;
        }
        if self.island.state == State::Closed && !self.pointer_on_island() {
            unsafe {
                let _ = KillTimer(Some(self.island.hwnd), UNREVEAL_TIMER);
            }
            self.revealed = false;
            self.follow_fullscreen();
        }
    }

    /// Waiting over a full-screen app, the island's window is hidden and takes no pointer: the app under it gets
    /// every event at the top edge. Raw mouse motion is asked for only then, to read a push against that edge
    /// (`crate::push`); otherwise a moving mouse costs Isle nothing.
    pub(super) fn listen_for_push(&mut self, on: bool) {
        let device = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x02,
            dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if on {
                self.island.hwnd
            } else {
                HWND::default()
            },
        };
        if let Err(error) =
            unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) }
        {
            super::island::frames::event(&format!("raw mouse input {on}: {error}"));
        }
        self.push = crate::push::Push::default();
    }

    /// A mouse moved while waiting over a full-screen app (WM_INPUT): out on a push up against the screen's top
    /// edge within the island's span (controller.js's `_revealsOverFullscreen`, GNOME's pressure barrier). A
    /// tablet's or a pen's absolute motion can't push past the edge, so only a mouse's or a touchpad's counts.
    pub(super) fn raw_motion(&mut self, input: HRAWINPUT) {
        if !self.lurking {
            return;
        }
        let mut raw = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        let read = unsafe {
            GetRawInputData(
                input,
                RID_INPUT,
                Some((&raw mut raw).cast()),
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        if read == u32::MAX || raw.header.dwType != RIM_TYPEMOUSE.0 {
            return;
        }
        let mouse = unsafe { raw.data.mouse };
        if mouse.usFlags.0 & MOUSE_MOVE_ABSOLUTE.0 != 0 {
            return;
        }
        let Some((x, y)) = Self::cursor() else {
            return;
        };
        let (left, right) = self.island.span();
        let against = y == self.island.display.top && (left..right).contains(&x);
        let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
        if self.push.moved(now, mouse.lLastX, mouse.lLastY, against) {
            super::island::frames::event("pushed at the top edge");
            self.reveal();
        }
    }

    /// Out over the full-screen app while waiting at the screen's edge (pushed there): until the pointer leaves it.
    pub(super) fn reveal(&mut self) {
        if !self.lurking {
            return;
        }
        self.revealed = true;
        self.follow_fullscreen();
        // Out under a pointer that may not move again: its leaving is looked for from now, and its opening on
        // hover waited for (the window was hidden, so the pointer never came onto it).
        unsafe {
            SetTimer(Some(self.island.hwnd), UNREVEAL_TIMER, UNREVEAL_MS, None);
            if self.settings.open_on_hover {
                SetTimer(
                    Some(self.island.hwnd),
                    super::OPEN_TIMER,
                    self.settings.hover_delay_ms.max(1),
                    None,
                );
            }
        }
    }

    /// Settings' wait over with the pointer still off the closed island: up out of sight, if auto-hide still wants
    /// it so.
    pub(super) fn tuck_timer(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), TUCK_TIMER);
        }
        self.tuck_waiting = false;
        if self.lurking {
            return;
        }
        if self.tuck_wanted() && self.island.state == State::Closed && !self.pointer_on_island() {
            self.island.tucked = true;
            self.island
                .go(&self.graphics, State::Closed, &self.settings);
        }
    }

    /// Auto-hide changed, or the window in front moved: "windows" follows the window in front's moves, as the
    /// island does while a full-screen app hides it (leaving full screen is the same window changing size).
    pub(super) fn follow_top(&mut self) {
        let windows = self.settings.auto_hide == AutoHide::Windows;
        self.fullscreen.follow_moves(windows || self.island.hidden);
        self.sync_tuck();
    }

    /// Whether auto-hide wants the closed island away (visibilityRules.js's `autoHide`): always, or while a window
    /// reaches the top of the screen beside it.
    fn tuck_wanted(&self) -> bool {
        match self.settings.auto_hide {
            AutoHide::Off => false,
            AutoHide::Always => true,
            AutoHide::Windows => {
                let (left, right) = self.island.span();
                self.fullscreen.reaches_top(left, right)
            }
        }
    }

    /// Auto-hide as it should be now (controller.js's `_syncAutoHideOf`): back at once when it isn't wanted or the
    /// pointer is on the island; when it is, away after Settings' wait (once: a window dragged along the top doesn't
    /// put it off each time it moves).
    pub(super) fn sync_tuck(&mut self) {
        // Hidden by a full-screen app, the strip at the screen's top stays whatever auto-hide wants.
        if self.lurking {
            return;
        }
        if !self.tuck_wanted() || self.pointer_on_island() {
            if std::mem::take(&mut self.tuck_waiting) {
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), TUCK_TIMER);
                }
            }
            self.untuck();
            return;
        }
        if self.island.tucked || self.tuck_waiting {
            return;
        }
        self.tuck_waiting = true;
        unsafe {
            SetTimer(
                Some(self.island.hwnd),
                TUCK_TIMER,
                self.settings.auto_hide_delay_s.clamp(1, 60) * 1000,
                None,
            );
        }
    }

    /// Back down from tucked away.
    fn untuck(&mut self) {
        if self.island.tucked {
            self.island.tucked = false;
            self.island
                .go(&self.graphics, self.island.state, &self.settings);
        }
    }

    /// An alert while a full-screen app hides the island: with `alerts-over-fullscreen`, the island comes out for
    /// it (and hides again once alerts are done). Whether it is out.
    pub(super) fn surface(&mut self) -> bool {
        if !self.island.hidden {
            return !self.alerts_held();
        }
        if !self.settings.alerts_over_fullscreen {
            return false;
        }
        self.island.hidden = false;
        self.surfaced = true;
        // Waiting at the screen's edge for a push: out whole for the alert.
        if std::mem::take(&mut self.lurking) {
            self.listen_for_push(false);
        }
        self.island.edge = false;
        unsafe {
            let _ = ShowWindow(self.island.hwnd, SW_SHOWNOACTIVATE);
        }
        true
    }

    /// Whether alerts wait now rather than show: hidden by a full-screen app, or out over one for the pointer alone
    /// (`reveal-in-fullscreen`) without Settings asking for alerts there (controller.js's `_syncHeldAlerts`).
    pub(super) fn alerts_held(&self) -> bool {
        self.island.hidden || (self.revealed && !self.settings.alerts_over_fullscreen)
    }

    /// The alerts over a full-screen app are done: the island hides again if the app still is.
    pub(super) fn resurface(&mut self) {
        if self.surfaced && self.island.state == State::Closed {
            self.surfaced = false;
            self.follow_fullscreen();
        }
    }

    /// The window in front changed: with `island-monitor` on "active", the island moves to its display (closed
    /// only: an open one or an alert stays where it is).
    pub(super) fn follow_monitor(&mut self) {
        // Brought to a copy's display (All displays): it stays while it is used, then goes back.
        if self.pointed {
            if self.island.state != State::Closed || self.pointer_on_island() {
                return;
            }
            self.pointed = false;
        }
        let wanted = match self.settings.island_monitor {
            Monitor::Primary => None,
            // On every display, the island itself where the window in use is (mirror.js's `_wantedMonitor`).
            Monitor::Active | Monitor::All => {
                let front = unsafe { GetForegroundWindow() };
                if front.0.is_null() {
                    return;
                }
                let monitor = unsafe { MonitorFromWindow(front, MONITOR_DEFAULTTONULL) };
                if monitor.is_invalid() {
                    return;
                }
                Some(monitor)
            }
        };
        if wanted == self.island.monitor || self.island.state != State::Closed {
            return;
        }
        self.island.monitor = wanted;
        self.replace();
    }
}
