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

    /// On from where it is at `now` to `to`, as `touch` moves.
    fn answer(&self, to: f64, now: Instant, touch: Touch) -> Self {
        self.towards(to, now, Duration::ZERO, touch.length, touch.curve)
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

/// A motion that answers a touch: how long it takes and along what curve. Fixed, whatever speed the island opens at:
/// a button is a button at every speed. None goes past its end. The GNOME island's are the same (motion.js's `TOUCH`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touch {
    pub length: Duration,
    pub curve: Curve,
}

const fn touch(ms: u64, curve: Curve) -> Touch {
    Touch {
        length: Duration::from_millis(ms),
        curve,
    }
}

/// A press: quick to go down, slower to come back.
const PRESS: Touch = touch(80, Curve::OutQuad);
const RELEASE: Touch = touch(200, Curve::OutCubic);
/// An icon giving way to another: the old one goes, then the new one comes.
const ICON_OUT: Touch = touch(70, Curve::InQuad);
pub const ICON_IN: Touch = touch(170, Curve::OutCubic);
/// Something small coming in, or going: a tab's dot, a new card.
pub const APPEAR: Touch = touch(180, Curve::OutCubic);
/// Something going to a new place: the lit ground of a choice, a row making room, a slider's value.
pub const MOVE: Touch = touch(220, Curve::OutCubic);

/// How far what a button holds draws in under a press, from edge to edge (CSS px), and the most of its size that
/// takes: an icon and a long word move by about the same.
const PRESS_DEPTH: f64 = 4.0;
const PRESS_MOST: f64 = 0.16;
/// How strong a pressed row, card or tile is drawn: never scaled, as its text and pictures would shiver.
const PRESS_DIM: f64 = 185.0 / 255.0;
/// How small an icon is as it gives way to another, and as the other comes.
const SWAP_SCALE: f64 = 0.6;
/// A slider's new value fewer CSS px away than this is a tick of what plays, not a jump to glide over; nor is one set
/// before the slider has been on screen this long, which is where it starts.
const GLIDE_FROM: f64 = 4.0;
const GLIDE_AFTER: Duration = Duration::from_millis(300);

/// How large what a button holds is drawn, `extent` CSS px on its longer side, `pressed` 0 to 1.
pub fn press_scale(extent: f64, pressed: f64) -> f64 {
    1.0 - PRESS_MOST.min(PRESS_DEPTH / extent.max(1.0)) * pressed
}

/// How strong a row, card or tile is drawn, `pressed` 0 to 1.
pub fn press_dim(pressed: f64) -> f64 {
    1.0 - (1.0 - PRESS_DIM) * pressed
}

/// How large an icon is drawn, `shown` 0 to 1 as it goes or comes.
pub fn swap_scale(shown: f64) -> f64 {
    SWAP_SCALE + (1.0 - SWAP_SCALE) * shown
}

/// A box in the window's pixels: its left, top, width and height.
pub type Box4 = [f64; 4];

/// What a thing that answers a touch is known by: where it is drawn (its rectangle in whole pixels), or a name of its
/// own for one that moves (a negative first number, another for each kind of thing in the same window).
pub type Spot = (i64, i64, i64, i64);

/// One thing in motion, `what` it is and how far along; forgotten once a frame goes by without it.
#[derive(Debug)]
struct Kept<T> {
    spot: Spot,
    what: T,
    ease: Ease,
    drawn: bool,
}

/// An icon on show, and whether it is on its way out.
#[derive(Debug)]
struct Sign {
    name: &'static str,
    leaving: bool,
}

/// The lit ground of a row of choices: the one chosen, where it set out from, where it is, how lit.
#[derive(Debug)]
struct Ground {
    chosen: Option<i64>,
    from: Box4,
    at: Box4,
    lit: Ease,
}

/// A slider's value: what it was told, where the glide there set out from, and since when it shows.
#[derive(Debug)]
struct Glide {
    to: f64,
    from: f64,
    since: Instant,
}

/// The small motions of what is drawn and touched, each thing by its spot: the pointer's light on it and what is on or
/// off, its press, its icon, a choice's lit ground, a slider's value. Each goes on from where it is when it is turned
/// back, and one first drawn is where it belongs already.
#[derive(Debug, Default)]
pub struct Touches {
    /// Windows' animation effects are off: everything is at once where it goes.
    still: bool,
    /// When the frame being drawn, or the last one drawn, began.
    frame: Option<Instant>,
    /// What the pointer holds: where it is, and whether the pointer is still on it.
    held: Option<(Spot, bool)>,
    lights: Vec<Kept<bool>>,
    /// Each press, and since when it is let go.
    presses: Vec<Kept<Option<Instant>>>,
    signs: Vec<Kept<Sign>>,
    grounds: Vec<Kept<Ground>>,
    glides: Vec<Kept<Glide>>,
}

/// `spot`'s among `each`, drawn now.
fn found<T>(each: &mut [Kept<T>], spot: Spot) -> Option<&mut Kept<T>> {
    let kept = each.iter_mut().find(|kept| kept.spot == spot)?;
    kept.drawn = true;
    Some(kept)
}

fn keep<T>(each: &mut Vec<Kept<T>>, spot: Spot, what: T, ease: Ease) {
    each.push(Kept {
        spot,
        what,
        ease,
        drawn: true,
    });
}

/// Forgets those the last frame did not draw.
fn forget<T>(each: &mut Vec<Kept<T>>) {
    each.retain_mut(|kept| std::mem::take(&mut kept.drawn));
}

/// Whether two icons are one sign: the speaker with a wave more or less is the same one, louder.
fn same_sign(a: &str, b: &str) -> bool {
    let waves =
        |name: &str| name.starts_with("isle-speaker-") && name != "isle-speaker-off-symbolic";
    a == b || (waves(a) && waves(b))
}

impl Touches {
    /// A frame begins at `now`: what the last one did not draw is forgotten. `still`: Windows' animations are off.
    pub fn begin(&mut self, now: Instant, still: bool) {
        self.still = still;
        self.frame = Some(now);
        forget(&mut self.lights);
        forget(&mut self.presses);
        forget(&mut self.signs);
        forget(&mut self.grounds);
        forget(&mut self.glides);
    }

    /// Whether Windows' animation effects are off.
    pub fn still(&self) -> bool {
        self.still
    }

    /// How lit `spot` is at `now` (0 to 1), `on` or not; a change eased over `length` along `curve`.
    pub fn light(
        &mut self,
        spot: Spot,
        on: bool,
        length: Duration,
        curve: Curve,
        now: Instant,
    ) -> f64 {
        let to = if on { 1.0 } else { 0.0 };
        let length = if self.still { Duration::ZERO } else { length };
        match found(&mut self.lights, spot) {
            Some(lit) => {
                if lit.what != on {
                    lit.what = on;
                    lit.ease = lit.ease.towards(to, now, Duration::ZERO, length, curve);
                }
                lit.ease.value(now)
            }
            None => {
                keep(&mut self.lights, spot, on, Ease::at_rest(to, now));
                to
            }
        }
    }

    /// The pointer holds `spot`, or nothing now; `over`, it is on it still (off it, the press comes back until the
    /// pointer does). Whether there is something new to draw.
    pub fn hold(&mut self, spot: Option<Spot>, over: bool, now: Instant) -> bool {
        let held = spot.map(|spot| (spot, over));
        let was = std::mem::replace(&mut self.held, held);
        if was == held || self.still {
            return false;
        }
        if let Some((spot, true)) = was {
            self.press(spot, false, now);
        }
        if let Some((spot, true)) = held {
            self.press(spot, true, now);
        }
        true
    }

    /// `spot` pressed or let go. The shortest click still goes all the way down before it comes back.
    pub fn press(&mut self, spot: Spot, down: bool, now: Instant) {
        if self.still {
            return;
        }
        match found(&mut self.presses, spot) {
            Some(press) if down => {
                if press.what.take().is_some() {
                    press.ease = press.ease.answer(1.0, now, PRESS);
                }
            }
            Some(press) => {
                press.what.get_or_insert(now);
            }
            None if down => {
                let ease = Ease::at_rest(0.0, now).answer(1.0, now, PRESS);
                keep(&mut self.presses, spot, None, ease);
            }
            None => {}
        }
    }

    /// How far down `spot` is pressed at `now` (0 to 1).
    pub fn pressed(&mut self, spot: Spot, now: Instant) -> f64 {
        let Some(press) = found(&mut self.presses, spot).filter(|_| !self.still) else {
            return 0.0;
        };
        if let Some(let_go) = press.what
            && press.ease.to == 1.0
            && press.ease.done(now)
        {
            let from = let_go.max(press.ease.end());
            press.ease = press.ease.answer(0.0, from, RELEASE);
        }
        press.ease.value(now)
    }

    /// The icon to draw at `spot`, which is to show `name`, and how much of it (0 to 1): the old one goes, then the
    /// new one comes. One at a time, so however fast it is changed it ends on the last.
    pub fn sign(&mut self, spot: Spot, name: &'static str, now: Instant) -> (&'static str, f64) {
        let still = self.still;
        let Some(kept) = found(&mut self.signs, spot) else {
            let sign = Sign {
                name,
                leaving: false,
            };
            keep(&mut self.signs, spot, sign, Ease::at_rest(1.0, now));
            return (name, 1.0);
        };
        let sign = &mut kept.what;
        if still {
            *sign = Sign {
                name,
                leaving: false,
            };
            kept.ease = Ease::at_rest(1.0, now);
        } else if sign.leaving {
            if kept.ease.done(now) {
                let gone = kept.ease.end();
                *sign = Sign {
                    name,
                    leaving: false,
                };
                kept.ease = kept.ease.answer(1.0, gone, ICON_IN);
            }
        } else if same_sign(sign.name, name) {
            sign.name = name;
        } else {
            sign.leaving = true;
            kept.ease = kept.ease.answer(0.0, now, ICON_OUT);
        }
        (sign.name, kept.ease.value(now))
    }

    /// Where the lit ground of the choices `spot` is at `now`, and how lit (0 to 1), `chosen` being the one chosen now
    /// and its box (which may itself be on its way somewhere). None while none has been chosen.
    pub fn ground(
        &mut self,
        spot: Spot,
        chosen: Option<(i64, Box4)>,
        now: Instant,
    ) -> Option<(Box4, f64)> {
        let still = self.still;
        let which = chosen.map(|(which, _)| which);
        let Some(kept) = found(&mut self.grounds, spot) else {
            let at = chosen.map_or([0.0; 4], |(_, at)| at);
            let ground = Ground {
                chosen: which,
                from: at,
                at,
                lit: Ease::at_rest(if chosen.is_some() { 1.0 } else { 0.0 }, now),
            };
            keep(&mut self.grounds, spot, ground, Ease::at_rest(1.0, now));
            return chosen.map(|(_, at)| (at, 1.0));
        };
        let ground = &mut kept.what;
        if ground.chosen != which {
            // Lit again from nothing, it is where it belongs.
            let slides = !still && which.is_some() && ground.lit.value(now) > 0.0;
            if ground.chosen.is_some() != which.is_some() {
                let to = if which.is_some() { 1.0 } else { 0.0 };
                ground.lit = if still {
                    Ease::at_rest(to, now)
                } else {
                    ground.lit.answer(to, now, APPEAR)
                };
            }
            ground.chosen = which;
            ground.from = ground.at;
            kept.ease = if slides {
                Ease::at_rest(0.0, now).answer(1.0, now, MOVE)
            } else {
                Ease::at_rest(1.0, now)
            };
        }
        if let Some((_, to)) = chosen {
            let along = kept.ease.value(now);
            ground.at = if kept.ease.done(now) {
                to
            } else {
                std::array::from_fn(|i| ground.from[i] + (to[i] - ground.from[i]) * along)
            };
        }
        let lit = ground.lit.value(now);
        (lit > 0.0).then_some((ground.at, lit))
    }

    /// Where the slider `spot` is drawn at `now`, told to be `to` pixels along: there at once under the user's own
    /// hand, or for a tick; gliding there over a jump (`scale`: the window's pixels to a CSS px).
    pub fn glide(&mut self, spot: Spot, to: f64, scale: f64, now: Instant) -> f64 {
        let at_once = self.still || self.held.is_some_and(|(held, _)| held == spot);
        let Some(kept) = found(&mut self.glides, spot) else {
            let glide = Glide {
                to,
                from: to,
                since: now,
            };
            keep(&mut self.glides, spot, glide, Ease::at_rest(1.0, now));
            return to;
        };
        let glide = &mut kept.what;
        let along = |glide: &Glide, ease: &Ease| {
            if ease.done(now) {
                glide.to
            } else {
                glide.from + (glide.to - glide.from) * ease.value(now)
            }
        };
        let jumps = (to - glide.to).abs() >= GLIDE_FROM * scale
            && now.saturating_duration_since(glide.since) >= GLIDE_AFTER;
        if at_once {
            kept.ease = Ease::at_rest(1.0, now);
        } else if jumps {
            glide.from = along(glide, &kept.ease);
            kept.ease = Ease::at_rest(0.0, now).answer(1.0, now, MOVE);
        }
        glide.to = to;
        along(glide, &kept.ease)
    }

    /// When the last of those the frame drew settles, if any is still on its way at `now`.
    pub fn end(&self, now: Instant) -> Option<Instant> {
        fn last<T>(each: &[Kept<T>], end: impl Fn(&Kept<T>) -> Instant) -> Option<Instant> {
            each.iter().filter(|kept| kept.drawn).map(end).max()
        }
        [
            last(&self.lights, |lit| lit.ease.end()),
            // Let go while still going down, it comes back after; an icon gone, the new one comes.
            last(&self.presses, |press| {
                let back = press.what.is_some() && press.ease.to == 1.0;
                press.ease.end() + if back { RELEASE.length } else { Duration::ZERO }
            }),
            last(&self.signs, |sign| {
                let next = sign.what.leaving;
                sign.ease.end() + if next { ICON_IN.length } else { Duration::ZERO }
            }),
            last(&self.grounds, |ground| {
                ground.ease.end().max(ground.what.lit.end())
            }),
            last(&self.glides, |glide| glide.ease.end()),
        ]
        .into_iter()
        .flatten()
        .max()
        .filter(|end| *end > now)
    }

    /// Whether the last frame drew something still on its way: another is to follow.
    pub fn moving(&self) -> bool {
        self.frame.is_some_and(|frame| self.end(frame).is_some())
    }
}

/// A row of things whose places changed: each that stayed slides over from where it stood, each new one fades in.
#[derive(Debug, Clone)]
pub struct Reflow<K> {
    /// Each one's place before, or between two if it was on its way.
    was: Vec<(K, f64)>,
    since: Instant,
}

impl<K: PartialEq> Reflow<K> {
    /// The row was `before`, itself perhaps still on its way (`last`), until `now`.
    pub fn new(before: Vec<K>, last: Option<&Self>, now: Instant) -> Self {
        let was = before
            .into_iter()
            .enumerate()
            .map(|(index, key)| {
                let place = last.map_or(index as f64, |last| last.place(&key, index, now).0);
                (key, place)
            })
            .collect();
        Self { was, since: now }
    }

    /// Where `key`, now the `index`th, is drawn at `now` (in places), and how strong (0 to 1).
    pub fn place(&self, key: &K, index: usize, now: Instant) -> (f64, f64) {
        let gone = now.saturating_duration_since(self.since).as_secs_f64();
        let along = |touch: Touch| touch.curve.at(gone / touch.length.as_secs_f64());
        let to = index as f64;
        match self.was.iter().find(|(was, _)| was == key) {
            Some((_, from)) => (from + (to - from) * along(MOVE), 1.0),
            None => (to, along(APPEAR)),
        }
    }

    pub fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) < MOVE.length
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

    const SPOT: Spot = (10, 10, 40, 20);

    /// The pointer's light on SPOT at `now`, as a page asks for it.
    fn light(touches: &mut Touches, on: bool, now: Instant) -> f64 {
        touches.light(SPOT, on, ms(120), Curve::InOutQuad, now)
    }

    #[test]
    fn the_pointer_s_light_eases_in_and_out() {
        let start = Instant::now();
        let mut touches = Touches::default();
        assert_eq!(light(&mut touches, false, start), 0.0);
        assert_eq!(light(&mut touches, true, start), 0.0);
        assert_eq!(light(&mut touches, true, start + ms(60)), 0.5);
        assert_eq!(light(&mut touches, true, start + ms(120)), 1.0);
        assert_eq!(touches.end(start + ms(120)), None);
        // Off: from where it is, back to nothing.
        let off = start + ms(200);
        assert_eq!(light(&mut touches, false, off), 1.0);
        assert!(light(&mut touches, false, off + ms(30)) > 0.8);
        assert_eq!(touches.end(off + ms(30)), Some(off + ms(120)));
        // Something no longer drawn is forgotten.
        touches.begin(off + ms(130), false);
        touches.begin(off + ms(140), false);
        assert!(touches.lights.is_empty());
    }

    #[test]
    fn one_first_drawn_on_is_on_already_each_time_its_page_opens() {
        let start = Instant::now();
        let mut touches = Touches::default();
        for opened in [start, start + ms(5000)] {
            touches.begin(opened, false);
            assert_eq!(light(&mut touches, true, opened), 1.0);
            assert_eq!(touches.end(opened), None);
            assert!(!touches.moving());
            // The page left: a frame goes by without it.
            touches.begin(opened + ms(1000), false);
        }
    }

    #[test]
    fn a_touch_is_answered_the_same_at_every_speed_with_no_bounce() {
        set_motion_time(MOTION_MOST_MS);
        assert_eq!((PRESS.length, RELEASE.length), (ms(80), ms(200)));
        for touch in [PRESS, RELEASE, ICON_OUT, ICON_IN, APPEAR, MOVE] {
            assert!(touch.length >= ms(60) && touch.length <= ms(250));
            let steps = (0..=100).map(|n| touch.curve.at(f64::from(n) / 100.0));
            assert!(steps.clone().all(|at| (0.0..=1.0).contains(&at)));
            assert!(steps.clone().zip(steps.skip(1)).all(|(a, b)| a <= b));
        }
        assert!(ICON_OUT.length + ICON_IN.length <= ms(250));
        set_motion_time(MOTION_MS);
    }

    #[test]
    fn a_press_moves_a_small_icon_and_a_long_word_by_about_as_much() {
        for extent in [0.0, 1.0, 8.0, 13.0, 16.0, 22.0, 40.0, 80.0, 300.0] {
            let scale = press_scale(extent, 1.0);
            assert!((0.84 - 1e-9..1.0).contains(&scale), "{extent}: {scale}");
            assert!(extent * (1.0 - scale) <= 4.0 + 1e-9, "{extent}");
            assert_eq!(press_scale(extent, 0.0), 1.0);
        }
        assert_eq!((press_dim(0.0), press_dim(1.0)), (1.0, PRESS_DIM));
    }

    #[test]
    fn a_press_goes_down_and_comes_back_once_let_go() {
        let start = Instant::now();
        let mut touches = Touches::default();
        assert!(touches.hold(Some(SPOT), true, start));
        assert!(!touches.hold(Some(SPOT), true, start + ms(5)));
        assert_eq!(touches.pressed(SPOT, start), 0.0);
        assert!((touches.pressed(SPOT, start + ms(40)) - 0.75).abs() < 1e-9);
        // Held, it stays down and nothing moves.
        assert_eq!(touches.pressed(SPOT, start + ms(900)), 1.0);
        assert_eq!(touches.end(start + ms(900)), None);
        let let_go = start + ms(1000);
        assert!(touches.hold(None, false, let_go));
        assert_eq!(touches.pressed(SPOT, let_go), 1.0);
        assert_eq!(touches.end(let_go), Some(let_go + ms(200)));
        let back = touches.pressed(SPOT, let_go + ms(100));
        assert!(back > 0.0 && back < 0.5);
        assert_eq!(touches.pressed(SPOT, let_go + ms(200)), 0.0);
        assert_eq!(touches.end(let_go + ms(200)), None);
    }

    #[test]
    fn the_shortest_click_goes_all_the_way_down_first() {
        let start = Instant::now();
        let mut touches = Touches::default();
        // Down and up before a single frame.
        touches.hold(Some(SPOT), true, start);
        touches.hold(None, false, start + ms(1));
        touches.begin(start + ms(8), false);
        assert!(touches.pressed(SPOT, start + ms(8)) > 0.0);
        assert_eq!(touches.end(start + ms(8)), Some(start + ms(280)));
        assert_eq!(touches.pressed(SPOT, start + ms(80)), 1.0);
        assert!(touches.pressed(SPOT, start + ms(100)) < 1.0);
        assert_eq!(touches.pressed(SPOT, start + ms(280)), 0.0);
    }

    #[test]
    fn a_press_taken_up_again_goes_on_from_where_it_is() {
        let start = Instant::now();
        let mut touches = Touches::default();
        touches.hold(Some(SPOT), true, start);
        touches.pressed(SPOT, start + ms(80));
        // Off the button with the button held: back; on it again: down from there, with no jump.
        touches.hold(Some(SPOT), false, start + ms(80));
        let then = start + ms(130);
        let on_its_way = touches.pressed(SPOT, then);
        assert!(on_its_way > 0.0 && on_its_way < 1.0);
        touches.hold(Some(SPOT), true, then);
        assert_eq!(touches.pressed(SPOT, then), on_its_way);
        assert!(touches.pressed(SPOT, then + ms(20)) > on_its_way);
        assert_eq!(touches.pressed(SPOT, then + ms(80)), 1.0);
    }

    #[test]
    fn a_press_on_what_draws_none_asks_for_no_frames() {
        let start = Instant::now();
        let mut touches = Touches::default();
        touches.hold(Some(SPOT), true, start);
        touches.begin(start + ms(8), false);
        assert_eq!(touches.end(start + ms(8)), None);
        assert!(!touches.moving());
    }

    #[test]
    fn an_icon_gives_way_to_another_and_ends_on_the_last() {
        let start = Instant::now();
        let mut touches = Touches::default();
        assert_eq!(touches.sign(SPOT, "play", start), ("play", 1.0));
        assert_eq!(touches.sign(SPOT, "pause", start), ("play", 1.0));
        assert_eq!(touches.end(start), Some(start + ms(240)));
        let (name, shown) = touches.sign(SPOT, "pause", start + ms(50));
        assert!(name == "play" && shown < 0.5);
        assert_eq!(touches.sign(SPOT, "pause", start + ms(70)), ("pause", 0.0));
        assert_eq!(touches.sign(SPOT, "pause", start + ms(240)), ("pause", 1.0));
        // Toggled each 10 ms, whatever it shows on the way, it comes to rest on the last one asked for.
        let again = start + ms(1000);
        for n in 0..31 {
            let name = if n % 2 == 0 { "play" } else { "pause" };
            touches.sign(SPOT, name, again + ms(10 * n));
        }
        let mut now = again + ms(300);
        while let Some(end) = touches.end(now) {
            now = end;
            touches.sign(SPOT, "play", now);
        }
        assert_eq!(touches.sign(SPOT, "play", now), ("play", 1.0));
        assert!(now <= again + ms(600));
    }

    #[test]
    fn a_speaker_s_wave_more_or_less_changes_in_place() {
        let start = Instant::now();
        let mut touches = Touches::default();
        touches.sign(SPOT, "isle-speaker-1-symbolic", start);
        let louder = touches.sign(SPOT, "isle-speaker-2-symbolic", start + ms(10));
        assert_eq!(louder, ("isle-speaker-2-symbolic", 1.0));
        let muted = touches.sign(SPOT, "isle-speaker-off-symbolic", start + ms(40));
        assert_eq!(muted, ("isle-speaker-2-symbolic", 1.0));
        assert!(touches.end(start + ms(40)).is_some());
    }

    #[test]
    fn a_choice_s_ground_slides_to_the_new_one_from_where_it_is() {
        let start = Instant::now();
        let mut touches = Touches::default();
        let (one, two) = ([3.0, 3.0, 60.0, 23.0], [70.0, 3.0, 44.0, 23.0]);
        let mut at = |chosen, now| touches.ground(SPOT, chosen, now);
        assert_eq!(at(Some((0, one)), start), Some((one, 1.0)));
        assert_eq!(at(Some((1, two)), start), Some((one, 1.0)));
        let (then, half) = (start + ms(60), at(Some((1, two)), start + ms(60)));
        let (between, _) = half.unwrap();
        assert!(between[0] > 3.0 && between[0] < 70.0 && between[2] < 60.0);
        // Turned back on the way: from there, landing exactly.
        assert_eq!(at(Some((0, one)), then), half);
        assert_eq!(at(Some((0, one)), then + ms(220)), Some((one, 1.0)));
        // The one chosen widens: the ground at rest goes with it.
        let wider = [3.0, 3.0, 80.0, 23.0];
        assert_eq!(at(Some((0, wider)), then + ms(300)), Some((wider, 1.0)));
        // None chosen: it fades where it is; another chosen once it is gone comes in at its own place.
        let none = then + ms(400);
        assert_eq!(at(None, none), Some((wider, 1.0)));
        assert_eq!(at(None, none + ms(180)), None);
        assert_eq!(at(Some((1, two)), none + ms(200)), None);
        let (there, lit) = at(Some((1, two)), none + ms(250)).unwrap();
        assert!(there == two && lit > 0.0 && lit < 1.0);
    }

    #[test]
    fn a_slider_glides_over_a_jump_and_never_under_the_hand() {
        let start = Instant::now();
        let mut touches = Touches::default();
        let shown = start + ms(400);
        assert_eq!(touches.glide(SPOT, 20.0, 1.0, start), 20.0);
        // Where it starts as it shows, and a tick: at once.
        assert_eq!(touches.glide(SPOT, 90.0, 1.0, start + ms(20)), 90.0);
        assert_eq!(touches.glide(SPOT, 92.0, 1.0, shown), 92.0);
        assert_eq!(touches.end(shown), None);
        // A jump from outside: there in 220 ms, a tick meanwhile taken along.
        assert_eq!(touches.glide(SPOT, 10.0, 1.0, shown), 92.0);
        let on_its_way = touches.glide(SPOT, 11.0, 1.0, shown + ms(60));
        assert!(on_its_way > 11.0 && on_its_way < 92.0);
        assert_eq!(touches.glide(SPOT, 11.0, 1.0, shown + ms(220)), 11.0);
        // Held, it is under the pointer.
        let held = shown + ms(500);
        touches.hold(Some(SPOT), true, held);
        assert_eq!(touches.glide(SPOT, 70.0, 1.0, held), 70.0);
        assert_eq!(touches.glide(SPOT, 30.0, 1.0, held + ms(8)), 30.0);
        // Off the slider with the button still held too.
        touches.hold(Some(SPOT), false, held + ms(16));
        assert_eq!(touches.glide(SPOT, 0.0, 1.0, held + ms(16)), 0.0);
    }

    #[test]
    fn with_animations_off_everything_is_at_once_where_it_goes() {
        let start = Instant::now();
        let then = start + ms(1000);
        let mut touches = Touches::default();
        touches.begin(start, true);
        light(&mut touches, false, start);
        touches.sign(SPOT, "play", start);
        touches.ground(SPOT, Some((0, [0.0; 4])), start);
        touches.glide(SPOT, 0.0, 1.0, start);
        assert!(!touches.hold(Some(SPOT), true, then));
        assert_eq!(touches.pressed(SPOT, then), 0.0);
        assert!(!touches.hold(None, false, then));
        assert_eq!(light(&mut touches, true, then), 1.0);
        assert_eq!(touches.sign(SPOT, "pause", then), ("pause", 1.0));
        let there = [9.0, 9.0, 9.0, 9.0];
        assert_eq!(
            touches.ground(SPOT, Some((1, there)), then),
            Some((there, 1.0))
        );
        assert_eq!(touches.ground(SPOT, None, then), None);
        assert_eq!(touches.glide(SPOT, 200.0, 1.0, then), 200.0);
        assert_eq!(touches.end(then), None);
    }

    #[test]
    fn a_row_slides_together_as_one_goes_or_comes() {
        let start = Instant::now();
        let gone = Reflow::new(vec!["a", "b", "c"], None, start);
        // "a" went: the others slide a place over, from where they stood.
        assert_eq!(gone.place(&"b", 0, start), (1.0, 1.0));
        assert_eq!(gone.place(&"b", 0, start + ms(220)), (0.0, 1.0));
        assert!(!gone.moving(start + ms(220)));
        // "z" comes in front while they slide: from where they are, the new one fading in at its place.
        let then = start + ms(60);
        let (b, _) = gone.place(&"b", 0, then);
        let come = Reflow::new(vec!["b", "c"], Some(&gone), then);
        assert_eq!(come.place(&"b", 1, then), (b, 1.0));
        assert_eq!(come.place(&"z", 0, then), (0.0, 0.0));
        assert_eq!(come.place(&"z", 0, then + ms(180)), (0.0, 1.0));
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
