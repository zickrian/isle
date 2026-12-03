// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The wheel over an alert (controller.js's `_onAlertScroll`): turned down it puts the alert away, turned up it
//! opens it. A mouse's notch counts at once; a touchpad's swipe comes as many small turns, added up until they make
//! one and a half notches (ALERT_SWIPE), and then the rest of that swipe is spent, however far it goes, so one
//! swipe never puts the alert away and opens the next.

/// One notch of a mouse's wheel, as Windows counts it (WHEEL_DELTA).
pub const NOTCH: i32 = 120;
/// A touchpad's swipe counts once past this (ALERT_SWIPE: 1.5 of GNOME's smooth steps).
const ENOUGH: i32 = NOTCH * 3 / 2;
/// Turns closer together than this are one swipe (SWIPE_GAP_MS).
const GAP_MS: u64 = 180;

/// What a turn of the wheel does to the alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// Not yet anything (a swipe adding up), or nothing more (the rest of a swipe that counted).
    Nothing,
    /// Turned down: the alert goes up and away.
    Away,
    /// Turned up: the alert opens.
    Open,
}

/// A swipe under way.
#[derive(Debug, Default, Clone, Copy)]
pub struct Swipe {
    /// When its last turn came (ms), how far it went (Windows' units, up positive), and whether it counted.
    last: Option<u64>,
    sum: i32,
    spent: bool,
}

impl Swipe {
    /// Whether a swipe that already counted goes on at `now`: its turns are spent wherever they land.
    pub fn spent(&self, now: u64) -> bool {
        self.spent
            && self
                .last
                .is_some_and(|last| now.saturating_sub(last) <= GAP_MS)
    }

    /// The wheel turned by `delta` (WM_MOUSEWHEEL's, up positive) at `now` (ms).
    pub fn turn(&mut self, delta: i32, now: u64) -> Turn {
        if self
            .last
            .is_none_or(|last| now.saturating_sub(last) > GAP_MS)
        {
            *self = Self::default();
        }
        self.last = Some(now);
        if self.spent || delta == 0 {
            return Turn::Nothing;
        }
        self.sum = self.sum.saturating_add(delta);
        // A whole notch at once is a mouse's: it counts as it comes.
        if self.sum.abs() < ENOUGH && delta.abs() < NOTCH {
            return Turn::Nothing;
        }
        self.spent = true;
        if self.sum < 0 { Turn::Away } else { Turn::Open }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_counts_at_once_and_the_rest_of_the_spin_is_spent() {
        let mut swipe = Swipe::default();
        assert_eq!(swipe.turn(-NOTCH, 1000), Turn::Away);
        assert!(swipe.spent(1100));
        assert_eq!(swipe.turn(-NOTCH, 1100), Turn::Nothing);
        // Each turn keeps the spin going.
        assert!(swipe.spent(1250));
        assert!(!swipe.spent(1400));
        assert_eq!(swipe.turn(NOTCH, 1400), Turn::Open);
    }

    #[test]
    fn a_touchpad_swipe_adds_up_and_counts_once() {
        let mut swipe = Swipe::default();
        let turns: Vec<Turn> = (0..12).map(|n| swipe.turn(30, 2000 + n * 16)).collect();
        // 30 at a time: the sixth makes 180.
        assert_eq!(turns.iter().filter(|t| **t == Turn::Open).count(), 1);
        assert_eq!(turns[5], Turn::Open);
        // A pause, and a short swipe the other way: not enough.
        assert_eq!(swipe.turn(-40, 3000), Turn::Nothing);
        assert_eq!(swipe.turn(-40, 3010), Turn::Nothing);
        // Too late to be part of it: starts again.
        assert_eq!(swipe.turn(-40, 3300), Turn::Nothing);
        assert_eq!(swipe.turn(0, 3310), Turn::Nothing);
    }
}
