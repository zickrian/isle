// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Shelf's light while a file is dragged in (gnome-extension/src/dropLight.js): dark until the file is over the
//! island, it rises from the island's edge, flares in the file's own colour as it lands, then sinks away. Its
//! colours flow round the island's edge as the GNOME island's 'aura' tint (glow.js), which comes and goes over
//! TINT_FADE's 300 and 500 ms (island.js). Times are milliseconds on a clock that only goes forward.

use crate::spring::{Config, Spring, Surge};

/// The system colours it flows in (palette.js), and CYAN.
const BLUE: [f64; 3] = [0x0a as f64 / 255.0, 0x84 as f64 / 255.0, 1.0];
const INDIGO: [f64; 3] = [
    0x5e as f64 / 255.0,
    0x5c as f64 / 255.0,
    0xe6 as f64 / 255.0,
];
const RED: [f64; 3] = [1.0, 0x45 as f64 / 255.0, 0x3a as f64 / 255.0];
const ORANGE: [f64; 3] = [1.0, 0x9f as f64 / 255.0, 0x0a as f64 / 255.0];
const WHITE: [f64; 3] = [1.0, 1.0, 1.0];
const CYAN: [f64; 3] = [0.39, 0.82, 1.0];
const SHELF: [[f64; 3]; 3] = [BLUE, CYAN, INDIGO];
const REFUSED: [[f64; 3]; 3] = [RED, ORANGE, RED];
/// A little bounce on the swell, so the light answers the file like something alive (SWELL).
const SWELL: Config = Config {
    stiffness: 90.0,
    damping: 11.0,
};
/// How high the light bursts up the island (0..1): a breath as a file comes over the zone, more as it is let go,
/// all the way as it lands (BURST).
const BURST_OVER: f64 = 0.3;
const BURST_LANDING: f64 = 0.45;
const BURST_LANDED: f64 = 1.0;
/// A landing kicks the swell this hard, and it may swell this far past full: the light a moment wider (KICK, PEAK).
const KICK: f64 = 9.0;
const PEAK: f64 = 1.4;
/// The swell's spring counts in thousandths: a spring rests within a quarter of its unit (made for pixels).
const UNIT: f64 = 1000.0;
/// The flare stays this long before it sinks; a drop let go waits this long for the file to land; once its colour
/// is gone the light keeps moving this long while it fades; new colours flow in over about three times this (s)
/// (FLARE_MS, LANDING_MS, FADE_MS, COLOR_EASE).
const FLARE_MS: f64 = 700.0;
const LANDING_MS: f64 = 1500.0;
const FADE_MS: f64 = 700.0;
const COLOR_EASE: f64 = 0.12;
/// The tint comes in over this long and goes over this (TINT_FADE's 'aura').
const TINT_IN_MS: f64 = 300.0;
const TINT_OUT_MS: f64 = 500.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Over,
    Full,
    Landing,
    Landed,
}

/// Per state: how bright it rests, how far and how fast (s) it breathes, and how fast it flows (LOOK).
struct Look {
    level: f64,
    breathe: f64,
    period: f64,
    speed: f64,
}

fn look(state: Option<State>) -> Look {
    let (level, breathe, period, speed) = match state {
        Some(State::Full) => (0.2, 0.04, 2.6, 0.6),
        Some(State::Landing) => (0.85, 0.0, 1.0, 2.2),
        Some(State::Landed) => (1.0, 0.0, 1.0, 2.6),
        Some(State::Over) | None => (0.62, 0.06, 1.6, 1.6),
    };
    Look {
        level,
        breathe,
        period,
        speed,
    }
}

/// One of its timers: what happens when it runs out.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Timer {
    /// Off (the landing gave up, or the flare is over).
    Off,
    /// The light stops moving.
    Stop,
}

fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

pub struct DropLight {
    state: Option<State>,
    /// The colours shown, and those they ease towards.
    colors: [[f64; 3]; 3],
    target: [[f64; 3]; 3],
    file_colors: Option<[[f64; 3]; 3]>,
    /// Seconds it has flowed, and how bright it is.
    time: f64,
    level: Spring,
    /// Its burst up the island as its state changes.
    burst: Surge,
    timer: Option<(Timer, f64)>,
    /// Moving, and the last frame's time.
    running: bool,
    last: Option<f64>,
    /// How strong the tint is, fading from `fade.0` to `fade.1` from `fade.2` over `fade.3` ms.
    fade: (f64, f64, f64, f64),
}

impl Default for DropLight {
    fn default() -> Self {
        Self {
            state: None,
            colors: SHELF,
            target: SHELF,
            file_colors: None,
            time: 0.0,
            level: Spring::new(0.0, SWELL),
            burst: Surge::default(),
            timer: None,
            running: false,
            last: None,
            fade: (0.0, 0.0, -1.0e15, 1.0),
        }
    }
}

impl DropLight {
    /// 'over', 'full', 'landing' or 'landed'; `None` while off.
    pub fn state(&self) -> Option<State> {
        self.state
    }

    /// The colours it flows in, or `None` while off.
    #[cfg(test)]
    pub fn colors(&self) -> Option<[[f64; 3]; 3]> {
        self.state.map(|_| self.colors)
    }

    /// The colours as they are, kept as the light fades out.
    pub fn shown_colors(&self) -> [[f64; 3]; 3] {
        self.colors
    }

    /// Seconds it has flowed, and how swollen it is (0..1, and past it as a file lands).
    pub fn motion(&self) -> (f64, f64) {
        (self.time, (self.level.value / UNIT).clamp(0.0, PEAK))
    }

    /// How far up the island it bursts now (0..1).
    pub fn burst(&self) -> f64 {
        self.burst.value
    }

    /// How strong the tint is at `now` (0..1), eased out.
    pub fn strength(&self, now: f64) -> f64 {
        let (from, to, start, length) = self.fade;
        let t = ((now - start) / length).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - t) * (1.0 - t);
        from + (to - from) * eased
    }

    /// Whether it still needs frames: moving, or its tint still fading.
    pub fn busy(&self, now: f64) -> bool {
        self.running || now - self.fade.2 < self.fade.3
    }

    /// The dragged files' colours, or none: the light flows in them, else in the shelf's blues.
    pub fn set_file_colors(&mut self, colors: &[[f64; 3]]) {
        self.file_colors = match colors {
            [] => None,
            [first] => Some([*first, mix(*first, WHITE, 0.5), mix(*first, WHITE, 0.2)]),
            [first, second] => Some([*first, *second, mix(*first, WHITE, 0.5)]),
            [first, second, third, ..] => Some([*first, *second, *third]),
        };
        if self.state == Some(State::Over) {
            self.target = self.file_colors.unwrap_or(SHELF);
        }
    }

    /// A file is dragged over the island: lit only while `over` it; `full` turns it red.
    pub fn approach(&mut self, over: bool, full: bool, now: f64) {
        if matches!(self.state, Some(State::Landing | State::Landed)) {
            return;
        }
        if over {
            let (state, colors) = if full {
                (State::Full, REFUSED)
            } else {
                (State::Over, self.file_colors.unwrap_or(SHELF))
            };
            self.set(state, colors, now);
        } else {
            self.off(now);
        }
    }

    /// Let go over the island: bright until the file lands, or it gives up.
    pub fn release(&mut self, now: f64) {
        self.set(State::Landing, self.file_colors.unwrap_or(SHELF), now);
        self.timer = Some((Timer::Off, now + LANDING_MS));
    }

    /// The file landed: a flare in its colour, then the light sinks.
    pub fn land(&mut self, color: Option<[f64; 3]>, now: f64) {
        let rgb = color.unwrap_or(CYAN);
        self.set(
            State::Landed,
            [rgb, mix(rgb, WHITE, 0.55), mix(rgb, WHITE, 0.2)],
            now,
        );
        // A kick, so it overshoots and settles like a drop hitting water.
        self.level.velocity += KICK * UNIT;
        self.timer = Some((Timer::Off, now + FLARE_MS));
    }

    /// Lets the light sink; it keeps moving while it fades.
    pub fn off(&mut self, now: f64) {
        if self.state.is_none() {
            return;
        }
        self.state = None;
        self.fade_to(0.0, TINT_OUT_MS, now);
        self.timer = Some((Timer::Stop, now + FADE_MS));
    }

    /// Lit afresh or already on, now in `state`.
    fn set(&mut self, state: State, colors: [[f64; 3]; 3], now: f64) {
        self.timer = None;
        let was_on = self.state.is_some();
        if self.state != Some(state) {
            self.burst.kick(match state {
                State::Over => BURST_OVER,
                State::Full => 0.0,
                State::Landing => BURST_LANDING,
                State::Landed => BURST_LANDED,
            });
        }
        self.state = Some(state);
        self.target = colors;
        // Lit afresh, it starts in these colours; already lit, it eases to them.
        if !was_on {
            self.colors = colors;
            self.fade_to(1.0, TINT_IN_MS, now);
        }
        if !self.running {
            self.running = true;
            self.last = None;
        }
    }

    fn fade_to(&mut self, to: f64, length: f64, now: f64) {
        self.fade = (self.strength(now), to, now, length);
    }

    /// A frame at `now`: its timer, the swell's spring and the colours' ease.
    pub fn tick(&mut self, now: f64) {
        if let Some((timer, at)) = self.timer
            && now >= at
        {
            self.timer = None;
            match timer {
                Timer::Off => self.off(now),
                Timer::Stop => {
                    self.running = false;
                    return;
                }
            }
        }
        if !self.running {
            return;
        }
        let dt = self
            .last
            .map(|last| ((now - last) / 1000.0).clamp(0.0, 0.1))
            .unwrap_or(1.0 / 60.0);
        self.last = Some(now);
        let look = look(self.state);
        let breathing = look.breathe
            * (2.0 * std::f64::consts::PI * self.time / look.period / look.speed).sin();
        self.level.set_target(if self.state.is_some() {
            (look.level + breathing) * UNIT
        } else {
            0.0
        });
        self.level.step(dt);
        self.burst.step(dt);
        self.time += dt * look.speed;
        let k = 1.0 - (-dt / COLOR_EASE).exp();
        for (shown, target) in self.colors.iter_mut().zip(self.target) {
            *shown = mix(*shown, target, k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames at 60 a second from `from` to `to` ms.
    fn run(light: &mut DropLight, from: f64, to: f64) {
        let mut now = from;
        while now <= to {
            light.tick(now);
            now += 1000.0 / 60.0;
        }
    }

    #[test]
    fn dark_until_over_then_it_rises() {
        let mut light = DropLight::default();
        light.approach(false, false, 0.0);
        assert_eq!(light.colors(), None);
        assert!(!light.busy(0.0));
        light.approach(true, false, 0.0);
        assert_eq!(light.colors(), Some(SHELF));
        run(&mut light, 0.0, 1500.0);
        let (time, level) = light.motion();
        assert!(time > 1.0 && (0.5..=0.7).contains(&level), "{level}");
        assert!((light.strength(1500.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn it_bursts_up_as_a_file_comes_and_most_as_it_lands() {
        let mut light = DropLight::default();
        light.approach(true, false, 0.0);
        run(&mut light, 0.0, 150.0);
        let over = light.burst();
        assert!(over > 0.1 && over <= BURST_OVER, "{over}");
        run(&mut light, 150.0, 3000.0);
        assert_eq!(light.burst(), 0.0);
        light.land(None, 3000.0);
        run(&mut light, 3000.0, 3150.0);
        assert!(light.burst() > 0.5, "{}", light.burst());
    }

    #[test]
    fn a_full_shelf_glows_red_and_dim() {
        let mut light = DropLight::default();
        light.approach(true, true, 0.0);
        assert_eq!(light.state(), Some(State::Full));
        assert_eq!(light.colors(), Some(REFUSED));
        run(&mut light, 0.0, 2000.0);
        assert!(light.motion().1 < 0.3);
    }

    #[test]
    fn a_landing_flares_then_sinks_and_stops() {
        let mut light = DropLight::default();
        light.set_file_colors(&[[0.9, 0.1, 0.1]]);
        light.approach(true, false, 0.0);
        light.release(100.0);
        assert_eq!(light.state(), Some(State::Landing));
        // It lands before the landing gives up.
        light.land(Some([0.1, 0.9, 0.1]), 300.0);
        assert_eq!(light.state(), Some(State::Landed));
        run(&mut light, 300.0, 500.0);
        // The kick swells it past full for a moment.
        assert!(light.motion().1 > 1.05, "{}", light.motion().1);
        run(&mut light, 500.0, 950.0);
        assert!(light.colors().is_some());
        run(&mut light, 950.0, 1050.0);
        assert_eq!(light.colors(), None);
        assert!(light.busy(1150.0));
        run(&mut light, 1050.0, 1850.0);
        assert!(!light.busy(1850.0));
        assert!(light.strength(1850.0) < 1e-9);
    }

    #[test]
    fn a_landing_that_never_comes_gives_up() {
        let mut light = DropLight::default();
        light.release(0.0);
        run(&mut light, 0.0, 1400.0);
        assert!(light.colors().is_some());
        run(&mut light, 1400.0, 1600.0);
        assert_eq!(light.colors(), None);
        // Over it again later: not while it lands, but once it is off.
        light.approach(true, false, 1700.0);
        assert_eq!(light.state(), Some(State::Over));
    }

    #[test]
    fn files_lend_their_colours() {
        let mut light = DropLight::default();
        light.approach(true, false, 0.0);
        light.set_file_colors(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
        run(&mut light, 0.0, 1000.0);
        let [first, second, third] = light.shown_colors();
        assert!(first[0] > 0.95 && second[1] > 0.95);
        assert!((third[0] - 1.0).abs() < 0.05 && (third[1] - 0.5).abs() < 0.05);
    }
}
