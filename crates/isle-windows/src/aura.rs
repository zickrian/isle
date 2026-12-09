// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The 'aura' light in numbers, as GNOME draws it (gnome-extension/src/glow.js): light rising from the island's
//! edge, brightest along the bottom and gone by the top of the sides, its colours flowing round. An alert that asks
//! or tells what an agent did glows in it, still (controller.js's ALERT_GLOW_TIME and ALERT_GLOW_LEVEL); one that
//! waits for an answer breathes, one that tells something is done lights up once (island.js). Direct2D draws it
//! from these (win/aura.rs).

use std::time::Duration;

/// Where in its flow, and how bright, the still glow of an alert is drawn (ALERT_GLOW_TIME, ALERT_GLOW_LEVEL).
pub const ALERT_TIME: f64 = 2.2;
pub const ALERT_LEVEL: f64 = 0.3;
/// Its colour stops across the island (STOPS).
pub const STOPS: usize = 24;
/// How fast the colours flow round, in widths a second (FLOW_SPEED).
const FLOW_SPEED: f64 = 0.12;
/// Where the rising mask bends, and how strong it is there (RISE_KNEE, RISE_AT_KNEE).
pub const RISE_KNEE: f64 = 0.55;
pub const RISE_AT_KNEE: f64 = 0.35;
/// It comes in this fast, and goes this fast once its alert is gone (TINT_FADE's 'aura', island.js).
pub const FADE_IN: Duration = Duration::from_millis(300);
pub const FADE_OUT: Duration = Duration::from_millis(500);
/// An alert done: its light this much brighter, settling over this long (PULSE_LEVEL, PULSE_MS).
pub const PULSE_LEVEL: f64 = 0.6;
pub const PULSE: Duration = Duration::from_millis(900);
/// An alert waiting: its light breathes down to this opacity and back, each way this long, this many times, then
/// holds still and bright (BREATH_OPACITY, BREATH_MS, BREATHS).
pub const BREATH_OPACITY: f64 = 140.0 / 255.0;
pub const BREATH: Duration = Duration::from_millis(1400);
pub const BREATHS: u32 = 4;

/// A burst at its height (glow.js's BLOOM): how far up the shape its haze reaches, and how much wider the soft
/// strokes, fuller the haze and brighter the crisp line are.
const BLOOM_REACH: f64 = 0.92;
const BLOOM_STROKE: f64 = 0.6;
const BLOOM_HAZE: f64 = 1.3;
const BLOOM_LINE: f64 = 0.3;
/// A burst at its height: this much more of the light shows halfway up the shape (BLOOM.lift).
const BLOOM_LIFT: f64 = 0.45;

/// How strong the rising mask is at its knee while a burst `bloom` lifts the light up the shape (glow.js's `rim`).
pub fn knee(bloom: f64) -> f64 {
    RISE_AT_KNEE + BLOOM_LIFT * bloom.clamp(0.0, 1.0)
}

/// What a burst `bloom` (0..1: the assistant opening, a file landing) does to the light of a body `reach` pixels
/// tall whose haze rests `rest` deep: how many times wider its soft strokes, how deep its haze, how many times
/// fuller it is, and how much brighter the crisp line (glow.js's `rim`).
pub fn bloomed(bloom: f64, reach: f64, rest: f64) -> (f64, f64, f64, f64) {
    let burst = bloom.clamp(0.0, 1.0);
    (
        1.0 + BLOOM_STROKE * burst,
        rest + (reach * BLOOM_REACH - rest).max(0.0) * burst,
        1.0 + BLOOM_HAZE * burst,
        BLOOM_LINE * burst,
    )
}

/// The light's motion: `time` (s) moves it, `level` (0..1) swells it, `work` (0..1) brightens its streaks, `bloom`
/// (0..1) sends it up through the shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub time: f64,
    pub level: f64,
    pub work: f64,
    pub bloom: f64,
}

/// One flow of colour: where it is (`time`), how bright, and the time of its two streaks (none for the faint one).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flow {
    pub time: f64,
    pub alpha: f64,
    pub streaks: Option<f64>,
}

/// The light in numbers: its faint strokes (`stroke` wide, `steps` of them), its haze (`rise` deep) and crisp
/// `line`, in pixels, and the flows lighting each: faint, hazy with streaks, crisp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rim {
    pub glass: bool,
    pub steps: usize,
    pub stroke: f64,
    pub line: f64,
    pub rise: f64,
    pub work: f64,
    pub flows: [Flow; 3],
}

/// glow.js's `rim`, for a body `height` pixels down from the screen's top with its sides from `top`, at `scale`.
/// On glass the light keeps to the edge: a haze a touch fuller, a brighter rim, finer steps inwards.
pub fn rim(height: f64, top: f64, motion: Motion, strength: f64, scale: f64, glass: bool) -> Rim {
    let Motion {
        time,
        level,
        work,
        bloom,
    } = motion;
    let (mist, bright) = if glass { (1.05, 1.3) } else { (1.0, 1.0) };
    let steps = if glass { 6 } else { 3 };
    let reach = (height - top).max(0.0);
    let rest = (52.0 * scale).min(reach * 0.5) * (0.75 + 0.5 * level);
    let (wider, rise, fuller, brighter) = bloomed(bloom, reach, rest);
    Rim {
        glass,
        steps,
        work,
        stroke: (22.0 + 16.0 * level) * scale * wider,
        line: 2.5 * scale,
        rise,
        flows: [
            Flow {
                time,
                alpha: (0.1 + 0.08 * level) * strength * 3.0 / steps as f64,
                streaks: None,
            },
            Flow {
                time: time * 0.8 + 2.0,
                alpha: ((0.32 + 0.24 * level) * fuller * strength * mist).min(1.0),
                streaks: Some(time),
            },
            Flow {
                time: time * 1.4,
                alpha: ((0.46 + 0.3 * level + 0.14 * work + brighter) * strength * bright).min(1.0),
                streaks: Some(time + 3.0),
            },
        ],
    }
}

/// Where the two streaks are at `time` (s), as shares of the width: one going right, one left.
fn streak_at(time: f64) -> (f64, f64) {
    (
        (time * 0.11).rem_euclid(1.0),
        1.0 - (time * 0.075 + 0.4).rem_euclid(1.0),
    )
}

/// A soft bump of brightness `width` wide (0..1) centred on `at`, wrapping round.
fn bump(x: f64, at: f64, width: f64) -> f64 {
    let d = ((x - at).rem_euclid(1.0) + 1.5).rem_euclid(1.0) - 0.5;
    (-(d * d) / (2.0 * width * width)).exp()
}

/// How strongly a colour lights: blues and cyan as they are, lighter ones (yellow, green) less.
pub fn weight([r, g, b]: [f64; 3]) -> f64 {
    let linear = |c: f64| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lightness = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
    (0.56 / lightness.max(0.05)).min(1.0)
}

/// glow.js's `flow`: the stops of a left-to-right gradient of `colors` (each [r, g, b, a] at a share of the
/// width), flowing with `flow.time`; its streaks brighter with `work`; on glass each colour lit by its weight.
pub fn stops(colors: &[[f64; 3]], flow: &Flow, work: f64, glass: bool) -> Vec<(f64, [f64; 4])> {
    if colors.is_empty() {
        return Vec::new();
    }
    let count = colors.len();
    let weights: Vec<f64> = colors
        .iter()
        .map(|&color| if glass { weight(color) } else { 1.0 })
        .collect();
    let (a, b) = flow.streaks.map(streak_at).unwrap_or((0.0, 0.0));
    (0..=STOPS)
        .map(|i| {
            let x = i as f64 / STOPS as f64;
            let at = (x + flow.time * FLOW_SPEED) * count as f64;
            let index = at.floor();
            let mix = at - index;
            let index = (index as i64).rem_euclid(count as i64) as usize;
            let next = (index + 1) % count;
            let (from, to) = (colors[index], colors[next]);
            let balance = weights[index] + (weights[next] - weights[index]) * mix;
            let swell = match flow.streaks {
                None => 1.0,
                Some(_) => {
                    0.62 + (0.55 + 0.75 * work) * bump(x, a, 0.09)
                        + (0.4 + 0.55 * work) * bump(x, b, 0.13)
                }
            };
            let channel = |c: usize| from[c] + (to[c] - from[c]) * mix;
            (
                x,
                [
                    channel(0),
                    channel(1),
                    channel(2),
                    (flow.alpha * swell * balance).min(1.0),
                ],
            )
        })
        .collect()
}

/// How far the light has come in, `since` it was lit: eased out over FADE_IN (TINT_FADE, ease-out-quad).
pub fn strength(since: Duration) -> f64 {
    let t = (since.as_secs_f64() / FADE_IN.as_secs_f64()).clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

/// The level of an alert's light `since` it was lit: a done one a moment brighter, settling (`pulseTint`).
pub fn level(since: Duration, pulses: bool) -> f64 {
    if !pulses || since >= PULSE {
        return ALERT_LEVEL;
    }
    let left = 1.0 - since.as_secs_f64() / PULSE.as_secs_f64();
    ALERT_LEVEL + PULSE_LEVEL * left * left
}

/// Whether the light still changes `since` it was lit (its fade in, a done one's pulse); a breath is the
/// compositor's alone.
pub fn moving(since: Duration, pulses: bool) -> bool {
    since < FADE_IN || (pulses && since < PULSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_still_light_is_gnome_s() {
        let motion = Motion {
            time: ALERT_TIME,
            level: ALERT_LEVEL,
            work: 0.0,
            bloom: 0.0,
        };
        let black = rim(120.0, 0.0, motion, 1.0, 1.0, false);
        assert_eq!(black.steps, 3);
        assert!((black.stroke - 26.8).abs() < 1e-9);
        assert!((black.rise - 52.0 * 0.9).abs() < 1e-9);
        assert!((black.flows[1].alpha - 0.392).abs() < 1e-9);
        let glass = rim(120.0, 0.0, motion, 1.0, 2.0, true);
        assert_eq!((glass.steps, glass.line), (6, 5.0));
        assert!(glass.flows[2].alpha <= 1.0);
        // A short alert: the haze half its height at most.
        assert!((rim(40.0, 8.0, motion, 1.0, 1.0, false).rise - 16.0 * 0.9).abs() < 1e-9);
        // A burst: the haze most of the way up, the strokes wider, nothing brighter than full.
        let burst = rim(
            120.0,
            0.0,
            Motion {
                bloom: 1.0,
                ..motion
            },
            1.0,
            1.0,
            false,
        );
        assert!((burst.rise - 120.0 * 0.92).abs() < 1e-9);
        assert!((burst.stroke - 26.8 * 1.6).abs() < 1e-9);
        assert!(burst.flows.iter().all(|flow| flow.alpha <= 1.0));
        assert_eq!(bloomed(0.0, 120.0, 46.8), (1.0, 46.8, 1.0, 0.0));
        assert_eq!(knee(0.0), RISE_AT_KNEE);
        assert!((knee(1.0) - 0.8).abs() < 1e-9);
    }

    #[test]
    fn its_colours_flow_across() {
        let colors = [[1.0, 0.62, 0.04], [1.0, 0.42, 0.25], [1.0, 0.8, 0.3]];
        let flow = Flow {
            time: 0.0,
            alpha: 0.5,
            streaks: None,
        };
        let stops = stops(&colors, &flow, 0.0, false);
        assert_eq!(stops.len(), STOPS + 1);
        assert_eq!(stops[0].1, [1.0, 0.62, 0.04, 0.5]);
        assert_eq!(stops[STOPS].0, 1.0);
        // On glass the lighter colours light less; the streaks swell it but never past 1.
        assert!(weight([1.0, 0.8, 0.3]) < 1.0 && weight([0.05, 0.1, 0.9]) == 1.0);
        let streaked = Flow {
            time: 1.0,
            alpha: 0.9,
            streaks: Some(1.0),
        };
        assert!(
            super::stops(&colors, &streaked, 1.0, true)
                .iter()
                .all(|(_, c)| c[3] <= 1.0)
        );
        assert!(super::stops(&[], &flow, 0.0, false).is_empty());
    }

    #[test]
    fn it_comes_in_and_a_done_one_pulses() {
        assert_eq!(strength(Duration::ZERO), 0.0);
        assert_eq!(strength(FADE_IN), 1.0);
        assert!((level(Duration::ZERO, true) - 0.9).abs() < 1e-9);
        assert_eq!(level(Duration::ZERO, false), ALERT_LEVEL);
        assert_eq!(level(PULSE, true), ALERT_LEVEL);
        assert!(
            moving(Duration::from_millis(500), true) && !moving(Duration::from_millis(500), false)
        );
    }
}
