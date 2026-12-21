// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The top bar's parts and measures (CSS px): what `win/bar.rs` draws beside the island.

use crate::settings::Settings;

/// From the screen's edge to the first part, between the parts at the right, and round a part for its light.
pub const EDGE: f64 = 14.0;
pub const GAP: f64 = 16.0;
pub const PAD: f64 = 6.0;
/// The app in front's icon, and from it to its name.
pub const APP_ICON: f64 = 16.0;
pub const APP_GAP: f64 = 8.0;
/// The microphone's, the volume's and the network's signs.
pub const SIGN: f64 = 15.0;
/// Wi-Fi's arcs that the signal does not reach, under the lit ones.
pub const ARCS_OFF: f64 = 0.3;
/// The pointer's light on a part that can be clicked.
pub const SPOT_HEIGHT: f64 = 22.0;
pub const SPOT_RADIUS: f64 = 6.0;
pub const HOVER: f64 = 0.14;
/// The words and signs, and a sign that says "none" (no network).
pub const INK: f64 = 0.94;
pub const INK_OFF: f64 = 0.6;
/// The middle of the bar left to the island, each side of the display's middle: the app's name stops before it.
const ISLAND_HALF: f64 = 190.0;

/// A part that can be clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Microphone,
    Volume,
    Network,
    Battery,
    Clock,
}

/// Which parts show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts {
    pub app: bool,
    pub microphone: bool,
    pub volume: bool,
    pub network: bool,
    pub battery: bool,
    pub clock: bool,
}

impl Parts {
    pub fn any(self) -> bool {
        self.app || self.microphone || self.volume || self.network || self.battery || self.clock
    }
}

/// The parts Settings has on: none without the strip kept for the island, or with the bar off.
pub fn parts(settings: &Settings) -> Parts {
    let on = crate::panel::bar_shown(settings);
    Parts {
        app: on && settings.bar_app,
        microphone: on && settings.bar_microphone,
        volume: on && settings.bar_volume,
        network: on && settings.bar_network,
        battery: on && settings.bar_battery,
        clock: on && settings.bar_clock,
    }
}

/// "Sat, Dec 19  1:20 PM": the day, then the time as the island writes it.
pub fn clock(day: &str, time: &str, meridiem: &str) -> String {
    if meridiem.is_empty() {
        format!("{day}  {time}")
    } else {
        format!("{day}  {time} {meridiem}")
    }
}

/// Where the app's name must end, in pixels from the left of a bar `width` pixels wide.
pub fn name_room(width: f64, scale: f64) -> f64 {
    width / 2.0 - ISLAND_HALF * scale
}

/// Where the parts at the right start (their left edges, in pixels), given left to right with their widths: from
/// the bar's right edge inwards, `GAP` apart. A part whose light would reach the island's room is left out, and
/// those inside it with it, so the clock and the battery stay when the bar is short of room (a large Text size).
pub fn place_right(width: f64, scale: f64, parts: &[(Item, f64)]) -> Vec<(Item, f64)> {
    let stop = width / 2.0 + ISLAND_HALF * scale;
    let mut right = width - EDGE * scale;
    let mut placed = Vec::new();
    for &(item, wide) in parts.iter().rev() {
        let left = right - wide;
        if left - PAD * scale < stop {
            break;
        }
        placed.push((item, left));
        right = left - GAP * scale;
    }
    placed.reverse();
    placed
}

/// Wi-Fi's arcs lit (0 to 3, the dot always) for Windows' signal bars (0 to 5); all of them while Windows gives
/// no figure, as the sign was before it showed the signal.
pub fn wifi_arcs(bars: Option<u8>) -> u8 {
    match bars.map(|bars| bars.min(5)) {
        None | Some(5) => 3,
        Some(0) => 0,
        Some(1 | 2) => 1,
        Some(_) => 2,
    }
}

/// The volume's sign: the speaker with a wave a third of the volume, as its alert has it; slashed while muted or
/// at nothing.
pub fn speaker(level: f32, muted: bool) -> &'static str {
    let speaker = crate::osd::volume(level, muted, "")
        .speaker
        .unwrap_or_default();
    match (speaker.muted, speaker.waves) {
        (true, _) => "isle-speaker-off-symbolic",
        (false, 0 | 1) => "isle-speaker-1-symbolic",
        (false, 2) => "isle-speaker-2-symbolic",
        (false, _) => "isle-speaker-3-symbolic",
    }
}

/// What the bar does with a window come to the front.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrontStep {
    /// The app before stays: Isle's own window (a card, Settings), or the shell's for a moment.
    Keep,
    /// No app: the desktop is in front.
    Clear,
    /// Looked up: the app it belongs to.
    Look,
}

/// What the bar does with a window come to the front: `own` when it is Isle's, `part` the shell's it is.
pub fn front_step(own: bool, part: Option<crate::apps::ShellPart>) -> FrontStep {
    use crate::apps::ShellPart;
    match (own, part) {
        (true, _) | (_, Some(ShellPart::Passing)) => FrontStep::Keep,
        (false, Some(ShellPart::Desktop)) => FrontStep::Clear,
        (false, None) => FrontStep::Look,
    }
}

/// A window come to the front that can't be named yet (a Store app's frame before its app is in it, Settings
/// started cold) is looked at this many times more, this far apart, following the window then in front, before
/// the bar gives up on it (and keeps the app before). A newer window ends the wait at once.
pub const FRAME_TRIES: u32 = 30;
pub const FRAME_WAIT_MS: u64 = 120;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_show_only_in_the_kept_strip_with_the_bar_on() {
        let none = Parts {
            app: false,
            microphone: false,
            volume: false,
            network: false,
            battery: false,
            clock: false,
        };
        // The strip not kept: nothing, though each part is on.
        let plain = Settings {
            reserve_top: false,
            ..Settings::default()
        };
        assert_eq!(parts(&plain), none);
        let kept = Settings {
            reserve_top: true,
            top_bar: true,
            ..Settings::default()
        };
        assert!(parts(&kept).any());
        assert_eq!(
            parts(&Settings {
                top_bar: false,
                ..kept.clone()
            }),
            none
        );
        let one = parts(&Settings {
            bar_app: false,
            bar_microphone: false,
            bar_volume: false,
            bar_network: false,
            bar_battery: false,
            ..kept.clone()
        });
        assert!(one.clock && one.any() && !one.app && !one.network && !one.battery);
        assert!(!one.volume && !one.microphone);
        let sound = parts(&Settings {
            bar_clock: false,
            bar_microphone: false,
            ..kept
        });
        assert!(sound.volume && !sound.microphone && !sound.clock);
    }

    #[test]
    fn the_app_in_front_stays_through_isle_and_the_shell_and_goes_with_the_desktop() {
        use crate::apps::ShellPart;
        assert_eq!(front_step(true, None), FrontStep::Keep);
        assert_eq!(front_step(false, Some(ShellPart::Passing)), FrontStep::Keep);
        assert_eq!(
            front_step(false, Some(ShellPart::Desktop)),
            FrontStep::Clear
        );
        assert_eq!(front_step(false, None), FrontStep::Look);
        // A frame waited for long enough for a cold Settings' app to come in (a newer window ends the wait).
        let waited = u64::from(FRAME_TRIES) * FRAME_WAIT_MS;
        assert!((3000..=5000).contains(&waited), "{waited}");
    }

    #[test]
    fn the_clock_as_the_island_writes_it() {
        assert_eq!(clock("Sat, Dec 19", "1:20", "PM"), "Sat, Dec 19  1:20 PM");
        assert_eq!(clock("Sat, Dec 19", "13:20", ""), "Sat, Dec 19  13:20");
    }

    #[test]
    fn wifi_lights_an_arc_for_each_step_of_the_signal() {
        let arcs: Vec<u8> = (0..=6).map(|bars| wifi_arcs(Some(bars))).collect();
        assert_eq!(arcs, [0, 1, 1, 2, 2, 3, 3]);
        assert_eq!(wifi_arcs(None), 3);
    }

    #[test]
    fn the_speaker_says_how_loud_and_when_muted() {
        assert_eq!(speaker(0.0, false), "isle-speaker-off-symbolic");
        assert_eq!(speaker(0.8, true), "isle-speaker-off-symbolic");
        assert_eq!(speaker(f32::NAN, false), "isle-speaker-off-symbolic");
        assert_eq!(speaker(0.01, false), "isle-speaker-1-symbolic");
        assert_eq!(speaker(0.33, false), "isle-speaker-1-symbolic");
        assert_eq!(speaker(0.5, false), "isle-speaker-2-symbolic");
        assert_eq!(speaker(1.0, false), "isle-speaker-3-symbolic");
    }

    /// The right's parts as drawn: the microphone, the volume and the network signs, the battery (Home's, 26 + 1 +
    /// 1.2 px) and a clock about 130 px wide at 100%.
    fn right_parts(scale: f64) -> Vec<(Item, f64)> {
        let sign = SIGN * scale;
        vec![
            (Item::Microphone, sign),
            (Item::Volume, sign),
            (Item::Network, sign),
            (Item::Battery, 28.2 * scale),
            (Item::Clock, 130.0 * scale),
        ]
    }

    #[test]
    fn the_right_s_parts_line_up_from_the_edge_and_never_touch() {
        let placed = place_right(1920.0, 1.0, &right_parts(1.0));
        let items: Vec<Item> = placed.iter().map(|(item, _)| *item).collect();
        assert_eq!(
            items,
            [
                Item::Microphone,
                Item::Volume,
                Item::Network,
                Item::Battery,
                Item::Clock
            ]
        );
        // The clock ends at the edge's distance from the right; each part GAP from the next.
        let (_, clock) = placed[4];
        assert_eq!(clock + 130.0, 1920.0 - EDGE);
        let widths = right_parts(1.0);
        for i in 0..4 {
            let end = placed[i].1 + widths[i].1;
            assert_eq!(placed[i + 1].1 - end, GAP, "{:?}", placed[i].0);
        }
    }

    #[test]
    fn at_every_scale_the_parts_stay_whole_apart_and_clear_of_the_island() {
        // Displays at Windows' scales of 100% to 175% and Text sizes up to its largest, at the scale the island
        // takes on them (the bar is drawn at the island's).
        let cases = [
            ((1366.0, 768.0), 1.0, 1.0),
            ((1366.0, 768.0), 1.0, 2.25),
            ((1920.0, 1080.0), 1.25, 1.0),
            ((1920.0, 1080.0), 1.5, 1.0),
            ((1920.0, 1080.0), 1.5, 2.25),
            ((2560.0, 1440.0), 1.75, 1.0),
            ((2880.0, 1800.0), 1.75, 2.25),
        ];
        let cases = cases.map(|(display, dpi, text)| {
            let settings = Settings::default();
            let css = (display.0 / dpi, display.1 / dpi);
            let room = crate::layout::window(&settings, css, None);
            (display.0, crate::layout::scale(dpi, display, text, room))
        });
        for (width, scale) in cases {
            let wanted = right_parts(scale);
            let placed = place_right(width, scale, &wanted);
            let at = format!("{width} at {scale}");
            assert!(!placed.is_empty(), "{at}");
            // Whatever is left out is from the inside: the clock always stays.
            assert_eq!(placed.last().unwrap().0, Item::Clock, "{at}");
            let kept = &wanted[wanted.len() - placed.len()..];
            for (i, ((item, left), (of, wide))) in placed.iter().zip(kept).enumerate() {
                assert_eq!(item, of, "{at}");
                // Its light (PAD round it) within the bar's right half past the island, and off the next one's.
                assert!(
                    left - PAD * scale >= width / 2.0 + ISLAND_HALF * scale,
                    "{at}"
                );
                assert!(left + wide + PAD * scale <= width, "{at}");
                if let Some((_, next)) = placed.get(i + 1) {
                    assert!(left + wide + PAD * scale < next - PAD * scale, "{at}");
                }
            }
        }
        // Short of room, the innermost goes first.
        let short = place_right(900.0, 1.0, &right_parts(1.0));
        assert_eq!(short.first().map(|(item, _)| *item), Some(Item::Volume));
        assert_eq!(short.len(), 4);
        // Each part placed on 1920 px at 100% to 175% (with no Large text).
        for scale in [1.0, 1.25, 1.5, 1.75] {
            assert_eq!(
                place_right(1920.0, scale, &right_parts(scale)).len(),
                5,
                "{scale}"
            );
        }
    }

    #[test]
    fn the_name_stops_before_the_island() {
        assert_eq!(name_room(1600.0, 1.0), 610.0);
        assert!(name_room(1600.0, 1.5) < name_room(1600.0, 1.0));
    }
}
