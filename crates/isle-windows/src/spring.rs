// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/// Stiffness and damping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    pub stiffness: f64,
    pub damping: f64,
}

/// A spring that overshoots (about 3.5%, its peak at about 0.37 s): the island's size once, now only what the
/// tests hold the spring's sums to. The island goes straight to its size (GENTLE).
#[cfg(test)]
pub const ISLAND: Config = Config {
    stiffness: 155.0,
    damping: 18.0,
};
/// As fast, without overshoot: for corner and shoulder radii.
pub const GENTLE: Config = Config {
    stiffness: 155.0,
    damping: 25.0,
};

/// GENTLE `pace` times as fast: the same curve played faster or slower (stiffness by the pace's square, damping by
/// the pace), so it never overshoots at any pace.
pub fn gentle(pace: f64) -> Config {
    Config {
        stiffness: GENTLE.stiffness * pace * pace,
        damping: GENTLE.damping * pace,
    }
}

const MAX_STEP: f64 = 1.0 / 240.0;
const MAX_FRAME: f64 = 0.25;
/// At rest within a quarter pixel and slower than 2 px/s: closer is invisible.
const REST_DISTANCE: f64 = 0.25;
const REST_SPEED: f64 = 2.0;

/// How long a frame steps the springs by: the time since the frame before while frames come one after another
/// (spring.js's SpringDriver steps by the real time, and a new target mid-flight keeps its clock).
pub fn frame_step(since_last: Option<f64>) -> f64 {
    since_last
        .filter(|&gap| (0.0..=MAX_FRAME).contains(&gap))
        .unwrap_or(1.0 / 60.0)
}

/// One value pulled toward its target by a damped spring.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f64,
    pub target: f64,
    pub velocity: f64,
    pub config: Config,
}

impl Spring {
    pub fn new(value: f64, config: Config) -> Self {
        let value = if value.is_finite() { value } else { 0.0 };
        Self {
            value,
            target: value,
            velocity: 0.0,
            config,
        }
    }

    /// A new target, keeping the velocity it has. One that is no number (a size or level worked out from one) is
    /// not taken: the spring would never come to rest, and the island would be drawn every frame.
    pub fn set_target(&mut self, target: f64) {
        if target.is_finite() {
            self.target = target;
        }
    }

    /// At `config`'s pace from here on: one on its way goes on along the same curve, so its velocity is that much
    /// faster or slower too (a fast one's kept by a slow spring would carry it past its target).
    pub fn set_pace(&mut self, config: Config) {
        if config != self.config {
            self.velocity *= config.damping / self.config.damping;
            self.config = config;
        }
    }

    /// Straight to `value`, at rest (where it is, for one that is no number).
    pub fn reset(&mut self, value: f64) {
        let value = if value.is_finite() { value } else { self.value };
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn settled(&self) -> bool {
        (self.value - self.target).abs() < REST_DISTANCE && self.velocity.abs() < REST_SPEED
    }

    /// On by `dt` seconds; whether it is at rest.
    pub fn step(&mut self, dt: f64) -> bool {
        let mut left = dt.clamp(0.0, MAX_FRAME);
        while left > 0.0 && !self.settled() {
            let h = left.min(MAX_STEP);
            let acceleration = -self.config.stiffness * (self.value - self.target)
                - self.config.damping * self.velocity;
            self.velocity += acceleration * h;
            self.value += self.velocity * h;
            left -= h;
        }
        if self.settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return true;
        }
        false
    }
}

/// A burst of light (spring.js's `Surge`): it rises fast to the strength it was kicked with, then sinks slowly.
/// Stepped by its owner's frames; at rest it is 0.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Surge {
    kick: f64,
    pub value: f64,
}

/// How fast (per second) a burst rises and sinks.
const SURGE_ATTACK: f64 = 16.0;
const SURGE_RELEASE: f64 = 2.6;

impl Surge {
    /// Starts a burst `strength` (0..1) high, never lower than one still rising.
    pub fn kick(&mut self, strength: f64) {
        self.kick = self.kick.max(strength.clamp(0.0, 1.0));
    }

    /// Puts it out at once.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Advances by `dt` seconds; returns its value (0..1).
    pub fn step(&mut self, dt: f64) -> f64 {
        let seconds = dt.clamp(0.0, MAX_FRAME);
        self.value += (self.kick - self.value) * (1.0 - (-seconds * SURGE_ATTACK).exp());
        self.kick *= (-seconds * SURGE_RELEASE).exp();
        if self.kick < 0.002 && self.value < 0.002 {
            self.reset();
        }
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_island_overshoots_a_little_then_rests() {
        let mut spring = Spring::new(0.0, ISLAND);
        spring.set_target(100.0);
        let (mut peak, mut t) = (0.0f64, 0.0);
        while !spring.step(1.0 / 60.0) {
            peak = peak.max(spring.value);
            t += 1.0 / 60.0;
        }
        assert!(peak > 102.0 && peak < 106.0, "peak {peak}");
        assert!(t > 0.4 && t < 0.9, "at rest after {t} s");
        assert_eq!(spring.value, 100.0);
    }

    #[test]
    fn gentle_never_overshoots() {
        let mut spring = Spring::new(0.0, GENTLE);
        spring.set_target(10.0);
        for _ in 0..120 {
            spring.step(1.0 / 60.0);
            assert!(spring.value <= 10.0 + 1e-9);
        }
    }

    /// How long a spring at `config` takes to within 1% of its way (s), checked on every frame to only ever come
    /// closer.
    fn time_to_99(config: Config) -> f64 {
        let mut spring = Spring::new(0.0, config);
        spring.set_target(500.0);
        let (mut t, mut last, mut reached) = (0.0, 0.0, None);
        while !spring.step(1.0 / 240.0) {
            t += 1.0 / 240.0;
            assert!(spring.value >= last && spring.value <= 500.0, "at {t} s");
            last = spring.value;
            reached = reached.or((last >= 495.0).then_some(t));
        }
        reached.unwrap()
    }

    #[test]
    fn at_any_speed_the_island_goes_straight_there_in_the_time_said() {
        assert_eq!(gentle(1.0), GENTLE);
        let usual = time_to_99(GENTLE);
        assert!((0.52..=0.56).contains(&usual), "{usual} s");
        for ms in [250.0, 550.0, 1000.0] {
            let time = time_to_99(gentle(550.0 / ms));
            assert!((time / usual - ms / 550.0).abs() < 0.03, "{ms}: {time} s");
        }
    }

    #[test]
    fn a_new_speed_on_the_way_never_carries_it_past() {
        for (before, after) in [(2.2, 0.55), (0.55, 2.2)] {
            let mut spring = Spring::new(0.0, gentle(before));
            spring.set_target(500.0);
            for _ in 0..8 {
                spring.step(1.0 / 60.0);
            }
            spring.set_pace(gentle(after));
            let mut last = spring.value;
            while !spring.step(1.0 / 60.0) {
                assert!(spring.value >= last && spring.value <= 500.0);
                last = spring.value;
            }
        }
    }

    #[test]
    fn frames_step_by_the_time_that_passed() {
        // At 144 Hz a frame is 6.9 ms: a new target mid-flight (an answer growing the assistant) must not step the
        // next one by a 60 Hz frame, which jolted the shape ahead by more than twice as far.
        assert_eq!(frame_step(Some(1.0 / 144.0)), 1.0 / 144.0);
        assert_eq!(frame_step(Some(0.03)), 0.03);
        // The first frame after a rest, or after frames stopped (hidden by a full-screen app): a 60 Hz one.
        assert_eq!(frame_step(None), 1.0 / 60.0);
        assert_eq!(frame_step(Some(2.0)), 1.0 / 60.0);
    }

    #[test]
    fn a_long_frame_never_flies_off() {
        let mut spring = Spring::new(0.0, ISLAND);
        spring.set_target(50.0);
        spring.step(5.0);
        assert!(spring.value.is_finite() && spring.value <= 60.0);
    }

    #[test]
    fn a_target_that_is_no_number_never_keeps_it_moving() {
        // A frame for each the screen draws, for as long as it moves: one never at rest would draw for ever.
        for wrong in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut spring = Spring::new(10.0, ISLAND);
            spring.set_target(wrong);
            assert!(spring.step(1.0 / 60.0), "{wrong}");
            assert_eq!(spring.value, 10.0);
            spring.reset(wrong);
            assert!(spring.step(1.0 / 60.0) && spring.value == 10.0);
            assert!(Spring::new(wrong, ISLAND).value.is_finite());
        }
    }

    #[test]
    fn a_surge_rises_fast_sinks_slowly_and_rests_at_nothing() {
        let mut surge = Surge::default();
        surge.kick(1.0);
        for _ in 0..9 {
            surge.step(1.0 / 60.0);
        }
        let peak = surge.value;
        assert!(peak > 0.5 && peak <= 1.0, "{peak}");
        for _ in 0..60 {
            surge.step(1.0 / 60.0);
        }
        assert!(surge.value < peak / 2.0 && surge.value > 0.0);
        for _ in 0..240 {
            surge.step(1.0 / 60.0);
        }
        assert_eq!(surge, Surge::default());
    }
}
