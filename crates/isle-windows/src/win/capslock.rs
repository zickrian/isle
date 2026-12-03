// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Caps Lock turned on or off (`alert-caps-lock`, GNOME's `capsLock` alert in alerts.js).
//!
//! Isle never receives keystrokes: no keyboard hook, no raw input, nothing a game's anti-cheat or an antivirus
//! would take for a key logger. Windows tells no one when Caps Lock toggles, so Isle asks it for the toggle alone
//! (`GetKeyState(VK_CAPITAL)`'s low bit; Windows brings a thread that isn't reading keys up to date with the
//! keyboard's state each time it asks) four times a second, while the alert is on, the island isn't hidden in
//! full screen and the session isn't locked; once a second while nothing is typed or moved, as no key can have
//! turned it then (the first key after such a rest is seen within that second). The timer may be put off by up
//! to its tolerance so Windows can wake for it together with its own; each check is two calls into Windows and
//! a comparison, some microseconds: at most 4 of the computer's many thousand wake-ups a second, 1 at rest,
//! nothing at all during a game.

use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetCoalescableTimer};

use super::App;
use super::alert::{Alert, Lead};
use super::osd::Trail;
use crate::osd::OSD_MS;

/// Its timer's id on the island's window, how often it looks, and how late Windows may make it to share a wake-up;
/// then the same with no input for RESTS_AFTER_MS.
pub const TIMER: usize = 60;
const EVERY_MS: u32 = 250;
const TOLERANCE_MS: u32 = 50;
const RESTING_MS: u32 = 1000;
const RESTING_TOLERANCE_MS: u32 = 250;
const RESTS_AFTER_MS: u32 = 2000;

/// What Caps Lock was at the last look, while it is looked at; and whether it is looked at at rest's pace.
#[derive(Default)]
pub struct CapsLock {
    on: Option<bool>,
    resting: bool,
}

/// Whether Caps Lock is on now.
fn on() -> bool {
    unsafe { GetKeyState(i32::from(VK_CAPITAL.0)) & 1 != 0 }
}

impl App {
    /// Looks at Caps Lock while its alert is on and the island can show it; not at all otherwise (nor on the lock
    /// screen: back at the desktop it is read afresh, a change made meanwhile not told).
    pub(super) fn follow_caps_lock(&mut self) {
        let wanted = self.settings.alert_caps_lock && !self.island.hidden && !self.session_locked;
        if wanted == self.caps_lock.on.is_some() {
            return;
        }
        let hwnd = Some(self.island.hwnd);
        unsafe {
            if wanted {
                // As it is now: only a change from here is told.
                self.caps_lock.on = Some(on());
                self.caps_lock.resting = false;
                SetCoalescableTimer(hwnd, TIMER, EVERY_MS, None, TOLERANCE_MS);
            } else {
                self.caps_lock.on = None;
                let _ = KillTimer(hwnd, TIMER);
            }
        }
    }

    /// Its TIMER: a look at Caps Lock, and its alert if it changed (unless a focus session holds alerts back, as
    /// GNOME's Do Not Disturb does).
    pub(super) fn caps_lock_timer(&mut self) {
        let now = on();
        let Some(before) = self.caps_lock.on.replace(now) else {
            return;
        };
        // Nothing typed or moved for a while: looked at a quarter as often, until something is again.
        let resting = super::apps::idle_ms() >= RESTS_AFTER_MS;
        if resting != self.caps_lock.resting {
            self.caps_lock.resting = resting;
            let (every, tolerance) = if resting {
                (RESTING_MS, RESTING_TOLERANCE_MS)
            } else {
                (EVERY_MS, TOLERANCE_MS)
            };
            unsafe {
                SetCoalescableTimer(Some(self.island.hwnd), TIMER, every, None, tolerance);
            }
        }
        if now == before || self.quiet() {
            return;
        }
        self.post_now(Alert {
            key: "keyboard",
            motion: now.then_some(crate::motion::IconMotion::Rise),
            lead: Lead::Icon("isle-capslock-symbolic"),
            title: "Caps Lock".to_owned(),
            subtitle: String::new(),
            tone: None,
            action: None,
            millis: OSD_MS,
            page: None,
            trail: Trail::Status(crate::osd::caps_lock(now)),
            ..Default::default()
        });
    }
}
