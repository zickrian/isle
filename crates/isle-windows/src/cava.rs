// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The seekbar's wave, as sums. GNOME's Isle runs cava (https://github.com/karlstav/cava) and reads its levels
//! (gnome-extension/src/cava.js, cavaCore.js); Windows has no cava, so its levels are worked out here the way cava's
//! own core (cavacore.c) works them out with the config Isle runs it with (`buildConfig` in cavaCore.js): 16 bars,
//! 60 frames a second, autosens on, noise reduction 77, one channel (left and right averaged), from 50 to 10000 Hz,
//! and printed as whole numbers out of 100. Then the wave's height along the played part, as widgets.js's Slider
//! draws it (`waveLevel`, `levelAt` in cavaCore.js; `_drawWave`).

use std::f64::consts::PI;

/// How many levels a frame (LEVELS in cavaCore.js) and frames a second (FRAMERATE).
pub const LEVELS: usize = 16;
pub const FRAMERATE: f64 = 60.0;
/// The seekbar's wave: one swell's length and how far from each end it sinks to nothing, in CSS px (WAVELENGTH,
/// WAVE_ENDS in widgets.js); how much of the way to the newest levels it goes each frame (WAVE_EASE), and how far
/// the swells drift along each frame, in radians (WAVE_STEP).
pub const WAVELENGTH: f64 = 96.0;
pub const WAVE_ENDS: f64 = 28.0;
pub const WAVE_EASE: f64 = 0.25;
pub const WAVE_STEP: f64 = 0.035;

/// `noise_reduction = 77` in Isle's config, as cava takes it (a share).
const NOISE_REDUCTION: f64 = 0.77;
/// cava's defaults, which Isle's config leaves as they are: the lowest and highest frequency shown.
const LOWER_CUT_OFF: f64 = 50.0;
const UPPER_CUT_OFF: f64 = 10000.0;
/// Below this, a bar is read from the longer (bass) transform (cavacore.c's bass_cut_off).
const BASS_CUT_OFF: f64 = 100.0;
/// cava's input is 16-bit: a sample of -1..1 is this many of its steps.
pub const SAMPLE_SCALE: f64 = 32767.0;

/// cava's core for one stream of samples: its state from frame to frame.
pub struct Cava {
    rate: f64,
    /// The newest samples first, as cava keeps them, as many as the bass transform takes.
    input: Vec<f64>,
    bass: Transform,
    treble: Transform,
    /// The last bar read from the bass transform (the rest from the treble one).
    bass_bars: usize,
    /// Each bar's first and last bin, and its equaliser.
    lower: [usize; LEVELS + 1],
    upper: [usize; LEVELS + 1],
    eq: [f64; LEVELS + 1],
    framerate: f64,
    frame_skip: f64,
    sens: f64,
    sens_init: bool,
    peak: [f64; LEVELS],
    fall: [f64; LEVELS],
    previous: [f64; LEVELS],
    memory: [f64; LEVELS],
}

impl Cava {
    /// For samples at `rate` a second (cava_init).
    pub fn new(rate: u32) -> Self {
        let rate = f64::from(rate.max(1));
        // The transforms' lengths by the rate: 1024 and 2048 at 44.1 and 48 kHz.
        let mut treble_size = 128usize;
        let steps: [(f64, f64, usize); 6] = [
            (8125.0, 16250.0, 2),
            (16250.0, 32500.0, 4),
            (32500.0, 75000.0, 8),
            (75000.0, 150000.0, 16),
            (150000.0, 300000.0, 32),
            (300000.0, f64::INFINITY, 64),
        ];
        for (above, upto, times) in steps {
            if rate > above && rate <= upto {
                treble_size *= times;
            }
        }
        let bass_size = treble_size * 2;
        let bars = LEVELS as f64;
        // The bars spread evenly in the logarithm of their frequency.
        let constant = (LOWER_CUT_OFF / UPPER_CUT_OFF).log10() / (1.0 / (bars + 1.0) - 1.0);
        let mut cut = [0.0f64; LEVELS + 1];
        let mut lower = [0usize; LEVELS + 1];
        let mut upper = [0usize; LEVELS + 1];
        let mut eq = [0.0f64; LEVELS + 1];
        let mut is_bass = [false; LEVELS + 1];
        let mut bass_bar: isize = -1;
        let mut treble_bar: isize = -1;
        let mut first_bar = true;
        for n in 0..=LEVELS {
            let coefficient = -constant + (n as f64 + 1.0) / (bars + 1.0) * constant;
            cut[n] = UPPER_CUT_OFF * 10f64.powf(coefficient);
            if n > 1 && cut[n - 1] >= cut[n] && cut[n - 1] > BASS_CUT_OFF {
                cut[n] = cut[n - 1] + (cut[n - 1] - cut[n - 2]);
            }
            let relative = cut[n] / (rate / 2.0);
            // The transforms' numbers are very large: the equaliser brings them down, and up with the frequency.
            eq[n] = cut[n] / 2f64.powi(18) / (bass_size as f64).log2();
            if cut[n] < BASS_CUT_OFF {
                is_bass[n] = true;
                lower[n] = ((relative * (bass_size / 2) as f64) as usize).min(bass_size / 2);
                bass_bar += 1;
                treble_bar += 1;
                if bass_bar > 0 {
                    first_bar = false;
                }
            } else {
                lower[n] = ((relative * (treble_size / 2) as f64) as usize).min(treble_size / 2);
                treble_bar += 1;
                first_bar = treble_bar - bass_bar == 1;
            }
            if n > 0 {
                if !first_bar {
                    upper[n - 1] = lower[n].saturating_sub(1);
                    // Bars bunched in the bass are pushed up a bin each, while there is room.
                    if lower[n] <= lower[n - 1] {
                        let half = if is_bass[n] { bass_size } else { treble_size } / 2;
                        if lower[n - 1] + 1 < half + 1 {
                            lower[n] = lower[n - 1] + 1;
                            upper[n - 1] = lower[n] - 1;
                        }
                    }
                } else if upper[n - 1] <= lower[n - 1] {
                    upper[n - 1] = lower[n - 1] + 1;
                }
            }
        }
        Self {
            rate,
            input: vec![0.0; bass_size],
            bass: Transform::new(bass_size),
            treble: Transform::new(treble_size),
            bass_bars: (bass_bar + 1).max(0) as usize,
            lower,
            upper,
            eq,
            framerate: 75.0,
            frame_skip: 1.0,
            sens: 1.0,
            sens_init: true,
            peak: [0.0; LEVELS],
            fall: [0.0; LEVELS],
            previous: [0.0; LEVELS],
            memory: [0.0; LEVELS],
        }
    }

    /// One frame: the samples since the last (oldest first, in 16-bit steps), and each bar's level then, as cava
    /// prints it with `ascii_max_range = 100` and cavaCore.js's `parseFrame` reads it: 0 to 1, in hundredths.
    pub fn frame(&mut self, samples: &[f64]) -> [f64; LEVELS] {
        let raw = self.execute(samples);
        raw.map(|level| (level * 100.0).clamp(0.0, 100.0).trunc() / 100.0)
    }

    /// cava_execute: each bar's level, about 0 to 1 once autosens has found the music's loudness.
    fn execute(&mut self, samples: &[f64]) -> [f64; LEVELS] {
        let new = samples.len().min(self.input.len());
        let mut silence = true;
        if new > 0 {
            self.framerate -= self.framerate / 64.0;
            self.framerate += self.rate * self.frame_skip / new as f64 / 64.0;
            self.frame_skip = 1.0;
            let length = self.input.len();
            self.input.copy_within(0..length - new, new);
            for (n, &sample) in samples[..new].iter().enumerate() {
                self.input[new - n - 1] = sample;
                if sample != 0.0 {
                    silence = false;
                }
            }
        } else {
            self.frame_skip += 1.0;
        }
        let bass = self.bass.magnitudes(&self.input);
        let treble = self.treble.magnitudes(&self.input);
        let mut out = [0.0f64; LEVELS];
        for (n, level) in out.iter_mut().enumerate() {
            let spectrum = if n < self.bass_bars { &bass } else { &treble };
            let last = spectrum.len() - 1;
            let from = self.lower[n].min(last);
            let to = self.upper[n].clamp(from, last);
            let sum: f64 = spectrum[from..=to].iter().sum();
            *level = sum / (to - from + 1) as f64 * self.eq[n] * self.sens;
        }
        // Smoothing: a falling bar falls ever faster from its peak (cava's gravity), then is integrated.
        let gravity = ((60.0 / self.framerate).powf(2.5) * 1.54 / NOISE_REDUCTION).max(1.0);
        let mut overshoot = false;
        // Each bar's own state, side by side, as cava keeps it.
        #[allow(clippy::needless_range_loop)]
        for n in 0..LEVELS {
            if out[n] < self.previous[n] && NOISE_REDUCTION > 0.1 {
                out[n] = (self.peak[n] * (1.0 - self.fall[n] * self.fall[n] * gravity)).max(0.0);
                self.fall[n] += 0.028;
            } else {
                self.peak[n] = out[n];
                self.fall[n] = 0.0;
            }
            self.previous[n] = out[n];
            out[n] += self.memory[n] * NOISE_REDUCTION;
            self.memory[n] = out[n];
            if out[n] > 1.0 {
                overshoot = true;
            }
        }
        // Autosens: quieter while a bar overshoots, louder little by little while there is sound.
        if overshoot {
            self.sens *= 0.98;
            self.sens_init = false;
        } else if !silence {
            self.sens *= 1.001;
            if self.sens_init {
                self.sens *= 1.1;
            }
        }
        out
    }
}

/// A real transform of a fixed length, with cava's Hann window.
struct Transform {
    size: usize,
    window: Vec<f64>,
    /// The bit-reversed order, and the turns (cos, sin) for each step.
    order: Vec<usize>,
    turns: Vec<(f64, f64)>,
    re: Vec<f64>,
    im: Vec<f64>,
}

impl Transform {
    fn new(size: usize) -> Self {
        let bits = size.trailing_zeros();
        let order = (0..size)
            .map(|i| i.reverse_bits() >> (usize::BITS - bits))
            .collect();
        let turns = (0..size / 2)
            .map(|k| {
                let angle = -2.0 * PI * k as f64 / size as f64;
                (angle.cos(), angle.sin())
            })
            .collect();
        let window = (0..size)
            .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f64 / (size as f64 - 1.0)).cos()))
            .collect();
        Self {
            size,
            window,
            order,
            turns,
            re: vec![0.0; size],
            im: vec![0.0; size],
        }
    }

    /// The first `size` of `input`, windowed, transformed: each bin's magnitude, from 0 to half the length.
    fn magnitudes(&mut self, input: &[f64]) -> Vec<f64> {
        let n = self.size;
        for i in 0..n {
            let at = self.order[i];
            self.re[at] = input.get(i).copied().unwrap_or(0.0) * self.window[i];
            self.im[at] = 0.0;
        }
        let mut span = 2;
        while span <= n {
            let half = span / 2;
            let stride = n / span;
            for start in (0..n).step_by(span) {
                for k in 0..half {
                    let (cos, sin) = self.turns[k * stride];
                    let (a, b) = (start + k, start + k + half);
                    let re = self.re[b] * cos - self.im[b] * sin;
                    let im = self.re[b] * sin + self.im[b] * cos;
                    self.re[b] = self.re[a] - re;
                    self.im[b] = self.im[a] - im;
                    self.re[a] += re;
                    self.im[a] += im;
                }
            }
            span *= 2;
        }
        (0..=n / 2).map(|k| self.re[k].hypot(self.im[k])).collect()
    }
}

/// How high the wave stands at `t` (0..1 along the played part), 0..1 (`waveLevel` in cavaCore.js): as loud as the
/// music is overall, shaped along the way by its bands; silence is flat.
pub fn wave_level(levels: &[f64], t: f64) -> f64 {
    if levels.is_empty() {
        return 0.0;
    }
    let loudest = levels.iter().copied().fold(0.0f64, f64::max).sqrt();
    if loudest < 0.1 {
        return 0.0;
    }
    (0.8 * loudest + 0.35 * level_at(levels, t).max(0.0).sqrt()).min(1.0)
}

/// The level at `t` (0..1), between the two nearest of `levels` (`levelAt`).
pub fn level_at(levels: &[f64], t: f64) -> f64 {
    if levels.is_empty() {
        return 0.0;
    }
    let at = t.clamp(0.0, 1.0) * (levels.len() - 1) as f64;
    let i = at.floor() as usize;
    let next = levels[(i + 1).min(levels.len() - 1)];
    levels[i] + (next - levels[i]) * (at - i as f64)
}

/// How far up its room the wave stands `x` along a played part `span` long (both in the same pixels), with the
/// swells `ends` from each end and `wavelength` long, drifted by `phase`: 0..1 (`_drawWave` in widgets.js).
pub fn wave_height(
    levels: &[f64],
    x: f64,
    span: f64,
    ends: f64,
    wavelength: f64,
    phase: f64,
) -> f64 {
    // Eased to nothing at the ends, not cut.
    let near = 1f64.min(x / ends).min((span - x) / ends).max(0.0);
    let taper = near * near * near * (near * (near * 6.0 - 15.0) + 10.0);
    let swell = 0.55 + 0.45 * ((2.0 * PI * x) / wavelength - phase).sin();
    let t = if span > 0.0 { x / span } else { 0.0 };
    taper * swell * wave_level(levels, t)
}

/// The wave's levels `levels` eased towards cava's newest `target` over `dt` seconds: WAVE_EASE of the way each
/// frame at 60 a second, as GNOME eases each frame it gets, whatever the display's rate here.
pub fn ease_levels(levels: &mut [f64; LEVELS], target: &[f64; LEVELS], dt: f64) {
    let k = 1.0 - (1.0 - WAVE_EASE).powf((dt * FRAMERATE).max(0.0));
    for (level, target) in levels.iter_mut().zip(target) {
        *level += (target - *level) * k;
    }
}

/// The swells' drift after `dt` seconds more: WAVE_STEP a frame at 60 a second.
pub fn drift(phase: f64, dt: f64) -> f64 {
    (phase + WAVE_STEP * FRAMERATE * dt.max(0.0)).rem_euclid(2.0 * PI)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f64, count: usize, start: usize, loudness: f64) -> Vec<f64> {
        (start..start + count)
            .map(|i| (2.0 * PI * hz * i as f64 / f64::from(rate)).sin() * loudness * SAMPLE_SCALE)
            .collect()
    }

    #[test]
    fn bars_cover_the_spectrum_in_order_without_gaps() {
        let cava = Cava::new(48000);
        assert_eq!(cava.bass.size, 2048);
        assert_eq!(cava.treble.size, 1024);
        // 50, 70 and 97 Hz are bass; the rest from the treble transform.
        assert_eq!(cava.bass_bars, 3);
        for n in 0..LEVELS {
            assert!(cava.lower[n] <= cava.upper[n], "bar {n}");
        }
        for n in cava.bass_bars + 1..LEVELS {
            assert_eq!(cava.upper[n - 1] + 1, cava.lower[n], "bar {n}");
        }
        assert!(Cava::new(44100).bass.size == 2048 && Cava::new(96000).bass.size == 4096);
    }

    #[test]
    fn silence_stays_flat() {
        let mut cava = Cava::new(48000);
        for _ in 0..120 {
            let levels = cava.frame(&[0.0; 800]);
            assert!(levels.iter().all(|&l| l == 0.0));
        }
        assert_eq!(wave_level(&[0.0; LEVELS], 0.5), 0.0);
    }

    #[test]
    fn a_tone_lights_its_own_bar_and_autosens_keeps_it_in_range() {
        let rate = 48000;
        let mut cava = Cava::new(rate);
        let mut levels = [0.0; LEVELS];
        // Ten seconds of 1 kHz, a frame's worth at a time: 1 kHz is in the tenth bar (987 to 1375 Hz).
        for frame in 0..600 {
            levels = cava.frame(&sine(rate, 1000.0, 800, frame * 800, 0.5));
        }
        let loudest = (0..LEVELS)
            .max_by(|&a, &b| levels[a].total_cmp(&levels[b]))
            .unwrap();
        assert_eq!(loudest, 9, "{levels:?}");
        assert!(
            levels[loudest] > 0.5 && levels[loudest] <= 1.0,
            "{levels:?}"
        );
        assert!(levels[0] < 0.2 && levels[LEVELS - 1] < 0.2, "{levels:?}");
        // Quiet again, the bars fall back to nothing.
        for _ in 0..240 {
            levels = cava.frame(&[0.0; 800]);
        }
        assert!(levels.iter().all(|&l| l < 0.02), "{levels:?}");
    }

    #[test]
    fn the_wave_follows_cava_core_js() {
        // waveLevel([0.25 everywhere], t) = 0.8·0.5 + 0.35·0.5 = 0.575.
        assert!((wave_level(&[0.25; LEVELS], 0.3) - 0.575).abs() < 1e-9);
        // Quieter than 0.01 at the loudest: flat.
        assert_eq!(wave_level(&[0.009; LEVELS], 0.5), 0.0);
        let mut ramp = [0.0; LEVELS];
        for (i, level) in ramp.iter_mut().enumerate() {
            *level = i as f64 / 15.0;
        }
        assert!((level_at(&ramp, 0.5) - 0.5).abs() < 1e-9);
        assert_eq!(level_at(&ramp, 2.0), 1.0);
        assert!(wave_level(&ramp, 1.0) <= 1.0);
        // Nothing at either end of the played part, where it meets the line's round ends.
        assert_eq!(wave_height(&ramp, 0.0, 200.0, 28.0, 96.0, 0.0), 0.0);
        assert_eq!(wave_height(&ramp, 200.0, 200.0, 28.0, 96.0, 0.0), 0.0);
        assert!(wave_height(&[0.5; LEVELS], 100.0, 200.0, 28.0, 96.0, 0.0) > 0.0);
    }

    #[test]
    fn easing_is_the_same_at_any_frame_rate() {
        let target = [1.0; LEVELS];
        let mut at_60 = [0.0; LEVELS];
        for _ in 0..6 {
            ease_levels(&mut at_60, &target, 1.0 / 60.0);
        }
        let mut at_144 = [0.0; LEVELS];
        for _ in 0..12 {
            ease_levels(&mut at_144, &target, 1.0 / 120.0);
        }
        assert!((at_60[0] - at_144[0]).abs() < 1e-9);
        assert!((at_60[0] - (1.0 - 0.75f64.powi(6))).abs() < 1e-9);
        assert!((drift(0.0, 1.0 / 60.0) - WAVE_STEP).abs() < 1e-12);
    }
}
