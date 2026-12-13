// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The push that brings the island out over a full-screen app (`reveal-in-fullscreen`), as GNOME's hot corner
//! reads one (Layout.PressureBarrier): the pointer held at the screen's top edge over the island and moved on
//! upwards, PRESSURE of motion within WINDOW_MS. Merely touching the edge does nothing: the app under it keeps every
//! event there (its own toolbar may come down for that pointer).

/// Upward motion (Windows' raw mouse units) that makes a push, and the time it must come within.
const PRESSURE: i32 = 100;
const WINDOW_MS: u64 = 1000;
/// One motion counts at most this much, so a single fling doesn't make a push alone (`Math.min(15, distance)`).
const STEP_MOST: i32 = 15;

/// The motion against the edge so far.
#[derive(Debug, Default, Clone)]
pub struct Push {
    /// Whether the pointer was already against the edge at the last motion.
    against: bool,
    /// The upward steps within the last WINDOW_MS: when (ms) and how far.
    steps: Vec<(u64, i32)>,
    /// Pushed already: nothing more until the pointer leaves the edge.
    spent: bool,
}

impl Push {
    /// The mouse moved by (`dx`, `dy`) (raw units, up negative) at `now` (ms), the pointer then `against` the
    /// screen's top edge within the island's span. Whether that made a push.
    pub fn moved(&mut self, now: u64, dx: i32, dy: i32, against: bool) -> bool {
        if !against {
            self.against = false;
            self.spent = false;
            self.steps.clear();
            return false;
        }
        // The motion that brought it to the edge isn't pressure yet.
        if !std::mem::replace(&mut self.against, true) || self.spent {
            return false;
        }
        let up = dy.saturating_neg();
        // Along the edge more than into it: not pushing (`_getDistanceAlongBarrier` > across).
        if up <= 0 || dx.saturating_abs() > up {
            return false;
        }
        self.steps
            .retain(|&(at, _)| now.saturating_sub(at) < WINDOW_MS);
        self.steps.push((now, up.min(STEP_MOST)));
        if self.steps.iter().map(|&(_, step)| step).sum::<i32>() < PRESSURE {
            return false;
        }
        self.spent = true;
        self.steps.clear();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `steps` upward motions of `dy` each, `gap` ms apart from `start`, all against the edge: when it pushed.
    fn push_up(push: &mut Push, start: u64, steps: u64, gap: u64, dy: i32) -> Option<u64> {
        (0..steps)
            .map(|i| start + i * gap)
            .find(|&at| push.moved(at, 0, dy, true))
    }

    #[test]
    fn a_push_up_against_the_edge_brings_the_island_out_once() {
        let mut push = Push::default();
        // Arriving at the edge: nothing.
        assert!(!push.moved(0, 0, -40, true));
        // 10 units every 16 ms: the tenth after arriving makes 100.
        assert_eq!(push_up(&mut push, 16, 20, 16, -10), Some(16 + 9 * 16));
        // Still pushing after: once is enough until the pointer leaves the edge.
        assert_eq!(push_up(&mut push, 400, 30, 16, -10), None);
        assert!(!push.moved(900, 0, 30, false));
        assert!(!push.moved(916, 0, -30, true));
        assert_eq!(push_up(&mut push, 932, 20, 16, -10), Some(932 + 9 * 16));
    }

    #[test]
    fn resting_at_the_edge_or_moving_along_it_is_no_push() {
        let mut push = Push::default();
        assert!(!push.moved(0, 0, -5, true));
        // Along the edge, however far: the app's toolbar is what the pointer is after.
        for i in 1..200 {
            assert!(!push.moved(i * 8, 20, -3, true));
        }
        // Down and away.
        assert!(!push.moved(2000, 0, 10, true));
        // Away from the island's span in between: it starts again, the arrival not counted.
        assert_eq!(push_up(&mut push, 3000, 6, 16, -15), None);
        assert!(!push.moved(3200, 0, -15, false));
        assert!(!push.moved(3216, 0, -15, true));
        assert_eq!(push_up(&mut push, 3232, 6, 16, -15), None);
        assert_eq!(push_up(&mut push, 3400, 1, 16, -15), Some(3400));
    }

    #[test]
    fn a_slow_drift_or_one_fling_is_no_push() {
        let mut push = Push::default();
        assert!(!push.moved(0, 0, -1, true));
        // 10 units every 150 ms: never 100 within a second.
        assert_eq!(push_up(&mut push, 150, 40, 150, -10), None);
        // One big fling counts 15.
        let mut push = Push::default();
        assert!(!push.moved(0, 0, -1, true));
        assert!(!push.moved(10, 0, -500, true));
        // Six more of 15 within the second: 105.
        assert_eq!(push_up(&mut push, 20, 6, 10, -15), Some(70));
    }
}
