// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::cell::Cell;
use std::time::{Duration, Instant};

/// How long the island takes to grow to a new size as Isle comes (ms, to within 1% of it), and the range and step
/// Settings offers (`motion_ms`).
pub const MOTION_MS: u32 = 550;
pub const MOTION_LEAST_MS: u32 = 250;
pub const MOTION_MOST_MS: u32 = 1000;
pub const MOTION_STEP_MS: u32 = 50;

thread_local! {
    /// How many times faster than MOTION_MS the island moves (everything of it moves on its own thread).
    static PACE: Cell<f64> = const { Cell::new(1.0) };
}

/// Has the island take `ms` to grow or shrink: the same motion, played faster or slower.
pub fn set_motion_time(ms: u32) {
    PACE.set(f64::from(MOTION_MS) / f64::from(ms));
}

/// The pace set (1 as Isle comes, 2 twice as fast).
pub fn pace() -> f64 {
    PACE.get()
}

/// `length` of something timed to the island's growth (a view's fade, an icon that waits for its room), at that pace.
pub fn paced(length: Duration) -> Duration {
    length.div_f64(pace())
}

/// The capture button's screenshot waits this long for the island to have closed and its view to have faded.
pub const CAPTURE_WAIT: Duration = Duration::from_millis(450);

/// The old view fades out over FADE_OUT as it slides VIEW_SHIFT CSS px the way the shape moves (down as the island
/// grows, up as it shrinks); the new one fades in over FADE_IN, FADE_IN_DELAY later. All of them `paced`.
pub const VIEW_SHIFT: f64 = 8.0;
const FADE_OUT: Duration = Duration::from_millis(160);
const FADE_IN: Duration = Duration::from_millis(320);
const FADE_IN_DELAY: Duration = Duration::from_millis(120);
const SLIDE_IN: Duration = Duration::from_millis(400);

/// Auto-hide: up into the edge in AUTO_HIDE_UP, speeding up, fading only over the last AUTO_HIDE_FADE_SHARE of it;
/// back down in AUTO_HIDE_DOWN, in at once and slowing as it lands.
const AUTO_HIDE_UP: Duration = Duration::from_millis(260);
const AUTO_HIDE_DOWN: Duration = Duration::from_millis(300);
const AUTO_HIDE_FADE_SHARE: f64 = 0.35;

/// Clutter's easing modes, as island.js uses them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve {
    OutQuad,
    OutCubic,
    InQuad,
    InCubic,
    /// St's style transitions (a background, a border).
    InOutQuad,
    OutBack,
    OutSine,
    InOutSine,
}

impl Curve {
    pub fn at(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Curve::OutQuad => t * (2.0 - t),
            Curve::OutCubic => 1.0 - (1.0 - t).powi(3),
            Curve::InQuad => t * t,
            Curve::InCubic => t * t * t,
            Curve::InOutQuad if t < 0.5 => 2.0 * t * t,
            Curve::InOutQuad => 1.0 - 2.0 * (1.0 - t) * (1.0 - t),
            Curve::OutBack => {
                let (s, u) = (1.70158, t - 1.0);
                u * u * ((s + 1.0) * u + s) + 1.0
            }
            Curve::OutSine => (t * std::f64::consts::FRAC_PI_2).sin(),
            Curve::InOutSine => -0.5 * ((std::f64::consts::PI * t).cos() - 1.0),
        }
    }
}

/// One value eased from `from` to `to`: starting `delay` after `since`, over `length`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ease {
    pub from: f64,
    pub to: f64,
    pub since: Instant,
    pub delay: Duration,
    pub length: Duration,
    pub curve: Curve,
}

impl Ease {
    /// At `value`, still.
    pub fn at_rest(value: f64, now: Instant) -> Self {
        Self {
            from: value,
            to: value,
            since: now,
            delay: Duration::ZERO,
            length: Duration::ZERO,
            curve: Curve::OutQuad,
        }
    }

    pub fn value(&self, now: Instant) -> f64 {
        let gone = now
            .saturating_duration_since(self.since)
            .saturating_sub(self.delay);
        if self.length.is_zero() || gone >= self.length {
            return self.to;
        }
        let t = gone.as_secs_f64() / self.length.as_secs_f64();
        self.from + (self.to - self.from) * self.curve.at(t)
    }

    /// On from where it is at `now` to `to`, starting `delay` from now, over `length`.
    pub fn towards(
        &self,
        to: f64,
        now: Instant,
        delay: Duration,
        length: Duration,
        curve: Curve,
    ) -> Self {
        Self {
            from: self.value(now),
            to,
            since: now,
            delay,
            length,
            curve,
        }
    }

    /// Whether it has got where it goes by `now`.
    pub fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) >= self.delay + self.length
    }

    /// When it gets there.
    pub fn end(&self) -> Instant {
        self.since + self.delay + self.length
    }
}

/// A view's opacity (0 to 1) and how far down it is drawn (CSS px; up is negative).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub alpha: Ease,
    pub y: Ease,
}

impl Motion {
    /// Shown, in its place.
    pub fn shown(now: Instant) -> Self {
        Self {
            alpha: Ease::at_rest(1.0, now),
            y: Ease::at_rest(0.0, now),
        }
    }

    /// Its opacity and offset at `now`.
    pub fn at(&self, now: Instant) -> (f64, f64) {
        (self.alpha.value(now), self.y.value(now))
    }

    pub fn done(&self, now: Instant) -> bool {
        self.alpha.done(now) && self.y.done(now)
    }

    pub fn end(&self) -> Instant {
        self.alpha.end().max(self.y.end())
    }

    /// Going, from where it is at `now`: out, sliding the way the shape moves (`growing`: down).
    fn leave(&self, now: Instant, growing: bool) -> Self {
        let (alpha, y) = self.at(now);
        Self {
            alpha: Ease {
                from: alpha,
                to: 0.0,
                since: now,
                delay: Duration::ZERO,
                length: paced(FADE_OUT),
                curve: Curve::OutQuad,
            },
            y: Ease {
                from: y,
                to: if growing { VIEW_SHIFT } else { -VIEW_SHIFT },
                since: now,
                delay: Duration::ZERO,
                length: paced(FADE_OUT),
                curve: Curve::OutCubic,
            },
        }
    }

    /// Coming: from nothing, a moment after the one it replaces starts going, from the side the shape comes from
    /// (`growing`: above); or, one still going (`back`), at once from where it is, without a blink.
    fn arrive(now: Instant, growing: bool, back: Option<(f64, f64)>) -> Self {
        let ((alpha, y), delay) = match back {
            Some(at) => (at, Duration::ZERO),
            None => (
                (0.0, if growing { -VIEW_SHIFT } else { VIEW_SHIFT }),
                paced(FADE_IN_DELAY),
            ),
        };
        Self {
            alpha: Ease {
                from: alpha,
                to: 1.0,
                since: now,
                delay,
                length: paced(FADE_IN),
                curve: Curve::OutQuad,
            },
            y: Ease {
                from: y,
                to: 0.0,
                since: now,
                delay,
                length: paced(SLIDE_IN),
                curve: Curve::OutCubic,
            },
        }
    }
}

/// The view on show and those still fading out as it came (island.js's `_showView`, a view each: the closed
/// island's, the open one's, an alert's, the assistant's).
#[derive(Debug, Clone)]
pub struct Views<V> {
    pub shown: V,
    pub motion: Motion,
    pub leaving: Vec<(V, Motion)>,
}

impl<V: Copy + PartialEq> Views<V> {
    pub fn new(shown: V, now: Instant) -> Self {
        Self {
            shown,
            motion: Motion::shown(now),
            leaving: Vec::new(),
        }
    }

    /// `view` takes over, unless it shows already; `growing`, the shape grows to it (it comes from above, the
    /// old one goes down).
    pub fn show(&mut self, view: V, growing: bool, now: Instant) {
        if view == self.shown {
            return;
        }
        let back = self
            .leaving
            .iter()
            .find(|(v, m)| *v == view && m.at(now).0 > 0.0)
            .map(|(_, m)| m.at(now));
        self.leaving.retain(|(v, _)| *v != view);
        let previous = std::mem::replace(&mut self.shown, view);
        self.leaving
            .push((previous, self.motion.leave(now, growing)));
        self.motion = Motion::arrive(now, growing, back);
    }

    /// `view` on show at once, in its place, those going gone (animations off).
    pub fn put(&mut self, view: V, now: Instant) {
        self.shown = view;
        self.motion = Motion::shown(now);
        self.leaving.clear();
    }

    /// Forgets those gone.
    pub fn prune(&mut self, now: Instant) {
        self.leaving.retain(|(_, m)| !m.done(now));
    }

    /// When the last of them comes to rest.
    pub fn end(&self) -> Instant {
        self.leaving
            .iter()
            .map(|(_, m)| m.end())
            .fold(self.motion.end(), Instant::max)
    }

    /// Each view to draw with its opacity and offset into `out` (emptied first; nothing is allocated once it has
    /// room), those going first (under) and the one on show last; whether it is the one on show.
    pub fn each_into(&self, now: Instant, out: &mut Vec<(V, f64, f64, bool)>) {
        out.clear();
        out.extend(self.leaving.iter().map(|(v, m)| {
            let (alpha, y) = m.at(now);
            (*v, alpha, y, false)
        }));
        let (alpha, y) = self.motion.at(now);
        out.push((self.shown, alpha, y, true));
    }

    /// Opacity of `view` at `now`, on show or leaving.
    pub fn alpha_of(&self, view: V, now: Instant) -> f64 {
        let mut max = if self.shown == view {
            self.motion.at(now).0
        } else {
            0.0
        };
        for (v, m) in &self.leaving {
            if *v == view {
                max = max.max(m.at(now).0);
            }
        }
        max
    }
}

/// A motion an alert's icon makes once as it appears (widgets.js's MOTIONS): a small hop (a notification, an answer, a
/// new version), once bigger and back (the charging bolt), a bell's sway (a reminder).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IconMotion {
    Bounce,
    Pulse,
    Ring,
    Rise,
    Shake,
}

/// Where the icon is in its motion: its scale, how far across and down (CSS px), and its opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
    pub opacity: f64,
}

const REST: Pose = Pose {
    scale: 1.0,
    x: 0.0,
    y: 0.0,
    opacity: 1.0,
};

/// One step: what it eases to (the scale, across, down, opacity; none keeps it as it is), over how long, how.
type Step = ([Option<f64>; 4], u64, Curve);

/// The icon's motion starts once the island made room (peek.js's RING_DELAY); a rise as the alert fades in
/// (RISE_DELAY), from 5 px below and unseen. Both `paced`.
const MOTION_DELAY: Duration = Duration::from_millis(350);
const RISE_DELAY: Duration = Duration::from_millis(120);

impl IconMotion {
    fn steps(self) -> &'static [Step] {
        use Curve::*;
        match self {
            IconMotion::Bounce => &[
                ([Some(1.18), None, None, None], 140, OutQuad),
                ([Some(1.0), None, None, None], 260, OutBack),
            ],
            IconMotion::Pulse => &[
                ([Some(1.24), None, None, None], 170, OutSine),
                ([Some(1.0), None, None, None], 230, InOutSine),
            ],
            IconMotion::Ring => &[
                ([Some(1.08), Some(-1.6), None, None], 90, OutSine),
                ([None, Some(1.6), None, None], 110, InOutSine),
                ([None, Some(-1.1), None, None], 100, InOutSine),
                ([None, Some(0.6), None, None], 90, InOutSine),
                ([Some(1.0), Some(0.0), None, None], 100, OutSine),
            ],
            IconMotion::Rise => &[([None, None, Some(0.0), Some(1.0)], 380, OutCubic)],
            IconMotion::Shake => &[
                ([None, Some(-3.0), None, None], 60, OutSine),
                ([None, Some(3.0), None, None], 80, InOutSine),
                ([None, Some(-2.0), None, None], 70, InOutSine),
                ([None, Some(0.0), None, None], 60, OutSine),
            ],
        }
    }

    fn delay(self) -> Duration {
        paced(match self {
            IconMotion::Rise => RISE_DELAY,
            _ => MOTION_DELAY,
        })
    }

    /// How long it lasts from the alert showing, its delay too.
    pub fn length(self) -> Duration {
        self.delay()
            + self
                .steps()
                .iter()
                .map(|step| Duration::from_millis(step.1))
                .sum::<Duration>()
    }

    /// Where the icon is `since` its alert showed.
    pub fn pose(self, since: Duration) -> Pose {
        let start = match self {
            IconMotion::Rise => Pose {
                y: 5.0,
                opacity: 0.0,
                ..REST
            },
            _ => REST,
        };
        let mut left = match since.checked_sub(self.delay()) {
            Some(left) => left,
            None => return start,
        };
        let mut at = start;
        for &(to, ms, curve) in self.steps() {
            let length = Duration::from_millis(ms);
            let t = if left >= length {
                1.0
            } else {
                curve.at(left.as_secs_f64() / length.as_secs_f64())
            };
            let step = |from: f64, to: Option<f64>| to.map_or(from, |to| from + (to - from) * t);
            at = Pose {
                scale: step(at.scale, to[0]),
                x: step(at.x, to[1]),
                y: step(at.y, to[2]),
                opacity: step(at.opacity, to[3]),
            };
            if left < length {
                return at;
            }
            left -= length;
        }
        at
    }
}

/// Where a thing under the pointer is drawn (its rectangle in whole pixels): what its light is kept by.
pub type Spot = (i64, i64, i64, i64);

/// The pointer's light on what it is over, eased in and out as GNOME's stylesheet transitions a background or a border
/// (St's `transition-duration`, ease-in-out-quad): each thing by where it is drawn.
#[derive(Debug, Default)]
pub struct Hovers {
    each: Vec<Lit>,
}

#[derive(Debug)]
struct Lit {
    spot: Spot,
    on: bool,
    ease: Ease,
    drawn: bool,
}

impl Hovers {
    /// How lit `spot` is at `now` (0 to 1), the pointer on it (`on`) or not; a change eased over `length` along
    /// `curve`.
    pub fn amount(
        &mut self,
        spot: Spot,
        on: bool,
        length: Duration,
        curve: Curve,
        now: Instant,
    ) -> f64 {
        let to = if on { 1.0 } else { 0.0 };
        if let Some(lit) = self.each.iter_mut().find(|lit| lit.spot == spot) {
            lit.drawn = true;
            if lit.on != on {
                lit.on = on;
                lit.ease = lit.ease.towards(to, now, Duration::ZERO, length, curve);
            }
            return lit.ease.value(now);
        }
        if !on {
            return 0.0;
        }
        let ease = Ease::at_rest(0.0, now).towards(1.0, now, Duration::ZERO, length, curve);
        self.each.push(Lit {
            spot,
            on,
            ease,
            drawn: true,
        });
        ease.value(now)
    }

    /// A frame begins: what was not drawn in the last is forgotten, and what is dark again.
    pub fn begin(&mut self, now: Instant) {
        self.each
            .retain(|lit| lit.drawn && (lit.on || !lit.ease.done(now)));
        for lit in &mut self.each {
            lit.drawn = false;
        }
    }

    /// When the last light still easing settles, if any is.
    pub fn end(&self, now: Instant) -> Option<Instant> {
        self.each
            .iter()
            .filter(|lit| !lit.ease.done(now))
            .map(|lit| lit.ease.end())
            .max()
    }
}

/// Auto-hide's lift: how far up the island is drawn, as a share of its height (1: all of it above the screen's
/// edge), and its opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lift {
    pub up: bool,
    pub lift: Ease,
    pub opacity: Ease,
}

impl Lift {
    /// Down, shown.
    pub fn down(now: Instant) -> Self {
        Self {
            up: false,
            lift: Ease::at_rest(0.0, now),
            opacity: Ease::at_rest(1.0, now),
        }
    }

    /// Up or down at once (animations off).
    pub fn put(up: bool, now: Instant) -> Self {
        Self {
            up,
            lift: Ease::at_rest(if up { 1.0 } else { 0.0 }, now),
            opacity: Ease::at_rest(if up { 0.0 } else { 1.0 }, now),
        }
    }

    /// Up into the edge or back down, from where it is at `now`.
    pub fn towards(&self, up: bool, now: Instant) -> Self {
        let (lift, opacity) = self.at(now);
        let length = if up { AUTO_HIDE_UP } else { AUTO_HIDE_DOWN };
        let fade = Duration::from_millis(
            (length.as_millis() as f64 * AUTO_HIDE_FADE_SHARE).round() as u64,
        );
        Self {
            up,
            lift: Ease {
                from: lift,
                to: if up { 1.0 } else { 0.0 },
                since: now,
                delay: Duration::ZERO,
                length,
                curve: if up { Curve::InCubic } else { Curve::OutCubic },
            },
            opacity: Ease {
                from: opacity,
                to: if up { 0.0 } else { 1.0 },
                since: now,
                delay: if up { length - fade } else { Duration::ZERO },
                length: fade,
                curve: if up { Curve::InQuad } else { Curve::OutQuad },
            },
        }
    }

    pub fn at(&self, now: Instant) -> (f64, f64) {
        (self.lift.value(now), self.opacity.value(now))
    }

    pub fn done(&self, now: Instant) -> bool {
        self.lift.done(now) && self.opacity.done(now)
    }

    /// All the way up and out of sight.
    pub fn away(&self, now: Instant) -> bool {
        self.up && self.done(now)
    }

    pub fn end(&self) -> Instant {
        self.lift.end().max(self.opacity.end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_view_takes_over_as_gnome_s_does() {
        let start = Instant::now();
        let mut views = Views::new("closed", start);
        views.show("open", true, start);
        // The old one: out over 160 ms, sliding 8 px down.
        let old = |at| views.leaving[0].1.at(at);
        assert_eq!(old(start), (1.0, 0.0));
        assert_eq!(old(start + ms(160)), (0.0, VIEW_SHIFT));
        // The new one: nothing for 120 ms, 8 px up; in by 440 ms, in its place by 520 ms.
        assert_eq!(views.motion.at(start + ms(100)), (0.0, -VIEW_SHIFT));
        assert_eq!(views.motion.at(start + ms(440)).0, 1.0);
        assert!(views.motion.at(start + ms(440)).1 < 0.0);
        assert_eq!(views.motion.at(start + ms(520)), (1.0, 0.0));
        assert_eq!(views.end(), start + ms(520));
        // Shrinking, the other way round.
        let mut views = Views::new("open", start);
        views.show("closed", false, start);
        assert_eq!(views.leaving[0].1.at(start + ms(160)).1, -VIEW_SHIFT);
        assert_eq!(views.motion.at(start).1, VIEW_SHIFT);
    }

    #[test]
    fn as_isle_comes_everything_lasts_as_it_did() {
        set_motion_time(MOTION_MS);
        for length in [
            FADE_OUT,
            FADE_IN,
            FADE_IN_DELAY,
            SLIDE_IN,
            MOTION_DELAY,
            CAPTURE_WAIT,
        ] {
            assert_eq!(paced(length), length);
        }
    }

    #[test]
    fn views_and_icons_keep_step_with_the_island_s_speed() {
        for (time, times) in [(275, 0.5), (1000, 1000.0 / 550.0)] {
            set_motion_time(time);
            let start = Instant::now();
            let mut views = Views::new("closed", start);
            views.show("open", true, start);
            let after = |n: f64| start + Duration::from_secs_f64(n * times / 1000.0);
            assert!(views.leaving[0].1.at(after(159.0)).0 > 0.0);
            assert_eq!(views.leaving[0].1.at(after(160.1)).0, 0.0);
            assert_eq!(views.motion.at(after(119.0)).0, 0.0);
            assert!(views.motion.at(after(439.0)).0 < 1.0);
            assert_eq!(views.motion.at(after(440.1)).0, 1.0);
            assert_eq!(views.motion.at(after(520.1)).1, 0.0);
            // An icon waits for its room, then moves as long as it always does; auto-hide keeps its own time.
            let wait = IconMotion::Bounce.length() - ms(400);
            assert!((wait.as_secs_f64() - 0.35 * times).abs() < 1e-6);
            assert_eq!(
                Lift::down(start).towards(true, start).end(),
                start + ms(260)
            );
        }
        set_motion_time(MOTION_MS);
    }

    #[test]
    fn a_capture_waits_for_the_view_to_have_faded_at_any_speed() {
        for time in (MOTION_LEAST_MS..=MOTION_MOST_MS).step_by(MOTION_STEP_MS as usize) {
            set_motion_time(time);
            let start = Instant::now();
            let mut views = Views::new("open", start);
            views.show("closed", false, start);
            let faded = views.motion.alpha.end().max(views.leaving[0].1.end());
            assert!(
                start + ms(paced(CAPTURE_WAIT).as_millis() as u64) >= faded,
                "{time}"
            );
        }
        set_motion_time(MOTION_MS);
    }

    #[test]
    fn one_still_going_comes_back_from_where_it_is() {
        let start = Instant::now();
        let mut views = Views::new("closed", start);
        views.show("open", true, start);
        let then = start + ms(80);
        let (alpha, y) = views.leaving[0].1.at(then);
        assert!(alpha > 0.0 && alpha < 1.0);
        views.show("closed", false, then);
        // No delay, no blink: from its opacity and offset.
        assert_eq!(views.motion.at(then), (alpha, y));
        assert!(views.motion.at(then + ms(10)).0 > alpha);
        // The open one, just started (still unseen), goes from nothing.
        assert_eq!(views.leaving.len(), 1);
        assert_eq!(views.leaving[0].0, "open");
        assert_eq!(views.leaving[0].1.at(then).0, 0.0);
    }

    #[test]
    fn the_same_view_again_changes_nothing() {
        let start = Instant::now();
        let mut views = Views::new("alert", start);
        views.show("alert", true, start);
        assert!(views.leaving.is_empty());
        assert!(views.end() <= start);
    }

    #[test]
    fn those_gone_are_forgotten() {
        let start = Instant::now();
        let mut views = Views::new("a", start);
        views.show("b", true, start);
        views.show("c", true, start + ms(50));
        assert_eq!(views.leaving.len(), 2);
        views.prune(start + ms(300));
        assert!(views.leaving.is_empty());
        assert_eq!(views.alpha_of("c", start + ms(600)), 1.0);
    }

    #[test]
    fn the_pointer_s_light_eases_in_and_out() {
        let start = Instant::now();
        let mut hovers = Hovers::default();
        let spot = (10, 10, 40, 20);
        assert_eq!(
            hovers.amount(spot, true, ms(120), Curve::InOutQuad, start),
            0.0
        );
        assert_eq!(
            hovers.amount(spot, true, ms(120), Curve::InOutQuad, start + ms(60)),
            0.5
        );
        assert_eq!(
            hovers.amount(spot, true, ms(120), Curve::InOutQuad, start + ms(120)),
            1.0
        );
        assert_eq!(hovers.end(start + ms(120)), None);
        // Off: from where it is, back to nothing.
        let off = start + ms(200);
        assert_eq!(
            hovers.amount(spot, false, ms(120), Curve::InOutQuad, off),
            1.0
        );
        assert!(hovers.amount(spot, false, ms(120), Curve::InOutQuad, off + ms(30)) > 0.8);
        assert_eq!(hovers.end(off + ms(30)), Some(off + ms(120)));
        // Something never lit isn't kept; something no longer drawn is forgotten.
        assert_eq!(
            hovers.amount((0, 0, 1, 1), false, ms(120), Curve::InOutQuad, off),
            0.0
        );
        hovers.begin(off + ms(130));
        hovers.begin(off + ms(140));
        assert!(hovers.each.is_empty());
    }

    #[test]
    fn an_alert_s_icon_moves_once_then_rests() {
        for motion in [
            IconMotion::Bounce,
            IconMotion::Pulse,
            IconMotion::Ring,
            IconMotion::Rise,
            IconMotion::Shake,
        ] {
            assert_eq!(motion.pose(motion.length()), REST, "{motion:?}");
            assert_eq!(motion.pose(Duration::from_secs(5)), REST, "{motion:?}");
        }
        // A hop: still until the island made room, bigger 140 ms on, a little past 1 on its way back.
        assert_eq!(IconMotion::Bounce.pose(ms(300)), REST);
        assert!((IconMotion::Bounce.pose(ms(490)).scale - 1.18).abs() < 1e-9);
        let back = (0..260).map(|n| IconMotion::Bounce.pose(ms(490 + n)).scale);
        assert!(back.fold(f64::MAX, f64::min) < 1.0);
        // A bell sways side to side, bigger at first, keeping its size as it sways.
        let sway = IconMotion::Ring.pose(ms(350 + 90 + 55));
        assert_eq!(sway.scale, 1.08);
        assert!(sway.x.abs() < 1.6);
        // Rising: from 5 px below and unseen, as the alert fades in.
        assert_eq!(IconMotion::Rise.pose(ms(0)).y, 5.0);
        assert_eq!(IconMotion::Rise.pose(ms(0)).opacity, 0.0);
        assert_eq!(IconMotion::Rise.length(), ms(500));
    }

    #[test]
    fn auto_hide_goes_up_then_fades_and_comes_down_at_once() {
        let start = Instant::now();
        let up = Lift::down(start).towards(true, start);
        // Fading only over the last 35% (91 ms of 260).
        assert_eq!(up.at(start + ms(169)).1, 1.0);
        assert!(up.at(start + ms(200)).1 < 1.0);
        assert!(up.at(start + ms(130)).0 < 0.2, "speeds up into the edge");
        assert_eq!(up.at(start + ms(260)), (1.0, 0.0));
        assert!(up.away(start + ms(260)));
        assert!(!up.away(start + ms(259)));
        // Down: shown over the first 105 ms of 300, slowing as it lands.
        let down = up.towards(false, start + ms(260));
        let at = |n: u64| down.at(start + ms(260 + n));
        assert!(at(50).1 > 0.5);
        assert_eq!(at(105).1, 1.0);
        assert!(at(150).0 < 0.2);
        assert_eq!(at(300), (0.0, 1.0));
    }

    #[test]
    fn auto_hide_turned_back_mid_way_goes_on_from_there() {
        let start = Instant::now();
        let up = Lift::down(start).towards(true, start);
        let then = start + ms(200);
        let (lift, opacity) = up.at(then);
        let down = up.towards(false, then);
        assert_eq!(down.at(then), (lift, opacity));
        assert!(!down.up);
    }
}
