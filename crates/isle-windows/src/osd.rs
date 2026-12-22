// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::time::{Duration, Instant};

use crate::motion::paced;

/// How long a level or Caps Lock alert shows (OSD_DURATION), and the network's (STATUS_DURATION).
pub const OSD_MS: u32 = 1500;
pub const STATUS_MS: u32 = 2600;
/// A level bar is this wide (`new LevelBar({width: 72})` in peek.js); a new one grows after this long, for this long
/// (LEVEL_DELAY in peek.js, `paced`; `_grow`), and one updating in place glides for this long (LevelBar's `level`).
pub const LEVEL_WIDTH: f64 = 72.0;
const LEVEL_DELAY: Duration = Duration::from_millis(200);
const LEVEL_GROW: Duration = Duration::from_millis(500);
const LEVEL_GLIDE: Duration = Duration::from_millis(160);
/// A speaker's wave comes or goes in this long, the waves of a new alert this far apart (WAVE_MS, WAVE_STAGGER_MS).
const WAVE: Duration = Duration::from_millis(180);
const WAVE_STAGGER: Duration = Duration::from_millis(70);
/// A wave starts this small, growing out from the speaker's cone (`set_scale(0.6, 0.6)`).
pub const WAVE_SMALL: f64 = 0.6;
/// The longest any of it moves for, from when it was shown.
pub fn moves_for() -> Duration {
    paced(LEVEL_DELAY) + LEVEL_GROW + Duration::from_millis(60)
}

/// A level an alert shows (`osd` in alerts.js): what it is, where, how much, and the speaker for the volume.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub title: &'static str,
    pub subtitle: String,
    /// 0 to 1.
    pub level: f64,
    pub text: String,
    pub speaker: Option<Speaker>,
}

/// The speaker's state (VolumeGlyph): a wave per third of the volume, slashed when muted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Speaker {
    pub waves: u8,
    pub muted: bool,
}

impl Speaker {
    /// The waves that show: none while muted.
    fn shown(self) -> u8 {
        if self.muted { 0 } else { self.waves }
    }
}

/// The volume of the output `device` (its name as Windows shows it, "Speakers"), `scalar` 0 to 1. GNOME is told
/// 0 while muted, and slashes the speaker at 0 too (gsd-media-keys' OSD, GNOME's `audio-volume-muted` icon).
pub fn volume(scalar: f32, muted: bool, device: &str) -> Reading {
    let level = if muted || scalar.is_nan() {
        0.0
    } else {
        f64::from(scalar).clamp(0.0, 1.0)
    };
    Reading {
        title: "Volume",
        subtitle: device.trim().to_owned(),
        level,
        text: percent(level * 100.0),
        speaker: Some(Speaker {
            waves: (level * 3.0).ceil() as u8,
            muted: muted || level <= 0.0,
        }),
    }
}

/// A brightness change this large at once is a key's or a slider's: Windows changing it by itself with the light
/// around moves it a point or two at a time.
const BRIGHTNESS_STEP: u8 = 4;

/// Whether a brightness change (`before` to `now`, 0 to 100) is the user's own, and so shown: any, unless Windows
/// changes the brightness by itself with the light around (`adaptive`).
pub fn brightness_is_users(adaptive: bool, input: bool, before: Option<u8>, now: u8) -> bool {
    !adaptive || input || before.is_some_and(|before| before.abs_diff(now) >= BRIGHTNESS_STEP)
}

/// The built-in display's brightness, `percent` 0 to 100; GNOME names no display, so it is the built-in one
/// (OSD_PLACES), as Windows' brightness is only ever a laptop's own screen's.
pub fn brightness(percent_now: u8) -> Reading {
    let level = f64::from(percent_now.min(100)) / 100.0;
    Reading {
        title: "Brightness",
        subtitle: "Built-in Display".to_owned(),
        level,
        text: percent(level * 100.0),
        speaker: None,
    }
}

/// "42%", rounded (`percentText`).
pub fn percent(value: f64) -> String {
    format!("{}%", value.round().max(0.0))
}

/// Caps Lock's short state at the alert's right end (`capsLock`).
pub fn caps_lock(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

/// Whether the network went from connected to not (isled's network watch; only losing it is told, alerts.js's
/// `system`). `before` is none just after waking from sleep, which drops the connection until it is back.
pub fn went_offline(before: Option<bool>, now: bool) -> bool {
    before == Some(true) && !now
}

/// Eased out, quickly then settling (Clutter's EASE_OUT_CUBIC).
pub fn ease_out_cubic(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// EASE_OUT_QUAD.
pub fn ease_out_quad(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * (2.0 - t)
}

/// EASE_IN_QUAD.
pub fn ease_in_quad(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t
}

/// How far through `length` it is `elapsed` after `delay`, 0 to 1.
fn progress(elapsed: Duration, delay: Duration, length: Duration) -> f64 {
    elapsed.saturating_sub(delay).as_secs_f64() / length.as_secs_f64()
}

/// A level bar's fill as it moves (LevelBar): grown from empty for an alert just shown, else gliding from where it
/// was.
#[derive(Debug, Clone, PartialEq)]
pub struct Fill {
    pub to: f64,
    pub from: f64,
    pub since: Instant,
    /// A new alert (not one updating in place).
    pub fresh: bool,
}

impl Fill {
    /// Its level at `now`, 0 to 1.
    pub fn at(&self, now: Instant) -> f64 {
        let elapsed = now.saturating_duration_since(self.since);
        let t = if self.fresh {
            ease_out_cubic(progress(elapsed, paced(LEVEL_DELAY), LEVEL_GROW))
        } else {
            ease_out_quad(progress(elapsed, Duration::ZERO, LEVEL_GLIDE))
        };
        (self.from + (self.to - self.from) * t).clamp(0.0, 1.0)
    }
}

/// The volume's speaker as it moves (VolumeGlyph): its waves coming and going, the speaker slashed or not.
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub now: Speaker,
    pub was: Speaker,
    pub since: Instant,
    /// A new alert: the speaker as it is at once, its waves coming in one after another.
    pub fresh: bool,
}

impl Glyph {
    /// The speaker's opacity and the slashed speaker's, at `now`.
    pub fn bodies(&self, now: Instant) -> (f64, f64) {
        let target = if self.now.muted { 0.0 } else { 1.0 };
        let body = if self.fresh || self.now.muted == self.was.muted {
            target
        } else {
            let t = ease_out_quad(progress(
                now.saturating_duration_since(self.since),
                Duration::ZERO,
                WAVE,
            ));
            (1.0 - target) + (target - (1.0 - target)) * t
        };
        (body, 1.0 - body)
    }

    /// Wave `index`'s (0 to 2) opacity and scale at `now`.
    pub fn wave(&self, index: u8, now: Instant) -> (f64, f64) {
        let on = index < self.now.shown();
        let was = !self.fresh && index < self.was.shown();
        let rest = |on: bool| if on { (1.0, 1.0) } else { (0.0, WAVE_SMALL) };
        if on == was {
            return rest(on);
        }
        let delay = if on && self.fresh {
            WAVE_STAGGER * u32::from(index)
        } else {
            Duration::ZERO
        };
        let t = progress(now.saturating_duration_since(self.since), delay, WAVE);
        let eased = if on {
            ease_out_cubic(t)
        } else {
            ease_in_quad(t)
        };
        let (from, to) = (rest(was), rest(on));
        (
            from.0 + (to.0 - from.0) * eased,
            from.1 + (to.1 - from.1) * eased,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volume_that_is_no_number_reads_as_none() {
        for wrong in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let reading = volume(wrong, false, "Speakers");
            assert!((0.0..=1.0).contains(&reading.level), "{wrong}");
        }
    }

    #[test]
    fn volume_reads_as_gnome_says_it() {
        let loud = volume(0.42, false, " Speakers ");
        assert_eq!(loud.title, "Volume");
        assert_eq!(loud.subtitle, "Speakers");
        assert_eq!(loud.text, "42%");
        assert_eq!(
            loud.speaker,
            Some(Speaker {
                waves: 2,
                muted: false
            })
        );
        // Muted: at 0, slashed; a third or less is one wave, all of it three.
        let muted = volume(0.8, true, "Headphones");
        assert_eq!((muted.level, muted.text.as_str()), (0.0, "0%"));
        assert!(muted.speaker.unwrap().muted);
        assert!(volume(0.0, false, "").speaker.unwrap().muted);
        assert_eq!(volume(0.2, false, "").speaker.unwrap().waves, 1);
        assert_eq!(volume(1.0, false, "").speaker.unwrap().waves, 3);
        assert_eq!(volume(1.4, false, "").level, 1.0);
    }

    #[test]
    fn a_brightness_key_shows_also_where_windows_sets_the_brightness_itself() {
        // Windows leaves the brightness alone: every change is the user's.
        assert!(brightness_is_users(false, false, Some(50), 51));
        // It follows the light around: a drift of a point or two is not shown, one with the pointer in use is, and
        // so is a key's step, whether or not Windows counted the key as input.
        assert!(!brightness_is_users(true, false, Some(50), 51));
        assert!(!brightness_is_users(true, false, Some(50), 48));
        assert!(brightness_is_users(true, true, Some(50), 51));
        assert!(brightness_is_users(true, false, Some(50), 60));
        assert!(brightness_is_users(true, false, Some(50), 44));
        // The first one heard has nothing to step from.
        assert!(!brightness_is_users(true, false, None, 80));
    }

    #[test]
    fn brightness_is_the_built_in_display() {
        let reading = brightness(65);
        assert_eq!(
            (
                reading.title,
                reading.subtitle.as_str(),
                reading.text.as_str()
            ),
            ("Brightness", "Built-in Display", "65%")
        );
        assert_eq!(brightness(250).level, 1.0);
        assert_eq!(percent(49.5), "50%");
        assert_eq!(caps_lock(true), "On");
    }

    #[test]
    fn only_losing_the_network_is_told() {
        assert!(went_offline(Some(true), false));
        assert!(!went_offline(Some(false), true));
        assert!(!went_offline(Some(true), true));
        // Waking from sleep: the first reading is not compared.
        assert!(!went_offline(None, false));
    }

    #[test]
    fn a_new_level_grows_after_its_delay_and_an_update_glides() {
        let start = Instant::now();
        let fresh = Fill {
            to: 0.8,
            from: 0.0,
            since: start,
            fresh: true,
        };
        assert_eq!(fresh.at(start + Duration::from_millis(150)), 0.0);
        assert!(fresh.at(start + Duration::from_millis(450)) > 0.4);
        assert_eq!(fresh.at(start + Duration::from_millis(700)), 0.8);
        let glide = Fill {
            to: 0.3,
            from: 0.8,
            since: start,
            fresh: false,
        };
        assert!(glide.at(start + Duration::from_millis(80)) < 0.8);
        assert!((glide.at(start + Duration::from_millis(160)) - 0.3).abs() < 1e-9);
    }

    #[test]
    fn a_new_level_waits_for_the_island_at_its_speed() {
        let start = Instant::now();
        let fresh = Fill {
            to: 0.8,
            from: 0.0,
            since: start,
            fresh: true,
        };
        assert_eq!(moves_for(), Duration::from_millis(760));
        crate::motion::set_motion_time(1000);
        assert_eq!(fresh.at(start + Duration::from_millis(360)), 0.0);
        assert!(fresh.at(start + Duration::from_millis(400)) > 0.0);
        assert_eq!(fresh.at(start + moves_for()), 0.8);
        crate::motion::set_motion_time(crate::motion::MOTION_MS);
    }

    #[test]
    fn waves_come_in_turn_and_go_together() {
        let start = Instant::now();
        let full = Speaker {
            waves: 3,
            muted: false,
        };
        let fresh = Glyph {
            now: full,
            was: Speaker::default(),
            since: start,
            fresh: true,
        };
        // The third waits for the two before it.
        let at = start + Duration::from_millis(100);
        assert!(fresh.wave(0, at).0 > 0.0);
        assert_eq!(fresh.wave(2, at), (0.0, WAVE_SMALL));
        assert_eq!(
            fresh.wave(2, start + Duration::from_millis(400)),
            (1.0, 1.0)
        );
        assert_eq!(fresh.bodies(start), (1.0, 0.0));
        // Muted while shown: the waves go and the slashed speaker comes, together.
        let muted = Glyph {
            now: Speaker {
                waves: 3,
                muted: true,
            },
            was: full,
            since: start,
            fresh: false,
        };
        let half = start + Duration::from_millis(90);
        assert!(muted.wave(2, half).0 > 0.0 && muted.wave(2, half).0 < 1.0);
        assert!(muted.bodies(half).1 > 0.0);
        assert_eq!(muted.bodies(start + WAVE), (0.0, 1.0));
        assert_eq!(muted.wave(0, start + WAVE), (0.0, WAVE_SMALL));
    }
}
