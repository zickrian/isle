// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::sync::atomic::{AtomicU32, Ordering};

use crate::settings::Look;

/// RGBA in 0..1.
pub type Rgba = [f64; 4];

/// The rim of light inside the island's edge: its colour, and its alpha at the top and the bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    pub color: [f64; 3],
    pub top: f64,
    pub bottom: f64,
}

/// What the island is drawn with: its fill over what is behind, the rim, and (glass) how what shows through is
/// toned: its lightness taken to `lo + span × l`, deeper below `knee` of the way up by `deep`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    pub fill: Rgba,
    /// An opaque colour as dark as the island looks: for rings and corners drawn over it.
    pub solid: [f64; 3],
    /// Where Windows can blur nothing (no graphics card) but transparency is on: how opaque that colour is drawn
    /// over what is behind, smoked glass without the frost.
    pub haze: f64,
    pub edge: Option<Edge>,
    pub glass: Option<Tone>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    pub lo: f64,
    pub span: f64,
    /// Where the brightest thing behind the glass ends, and how soon it gets there: light l shows as
    /// lo + (top - lo) × (1 - (1 - l)^curve), fitted to GNOME's `deep` and `knee` (theme.js); its colour kept
    /// round that, `colour` times as far from it as it was (GNOME's span × saturation).
    pub top: f64,
    pub curve: f64,
    pub colour: f64,
}

const CLEAR_FILL: Rgba = [0.03, 0.04, 0.05, 0.22];
const CLEAR_SOLID: [f64; 3] = [0.12, 0.13, 0.15];
const CLEAR_EDGE: (f64, f64) = (0.16, 0.1);
const CLEAR_TONE: Tone = Tone {
    lo: 0.03,
    span: 0.64,
    top: 0.337,
    curve: 2.4,
    colour: 0.7,
};
const DARK_FILL: Rgba = [0.02, 0.025, 0.03, 0.3];
pub const DARK_SOLID: [f64; 3] = [0.06, 0.07, 0.07];
const DARK_EDGE: (f64, f64) = (0.07, 0.04);
const DARK_TONE: Tone = Tone {
    lo: 0.0,
    span: 0.48,
    top: 0.36,
    curve: 1.6,
    colour: 0.38,
};
/// Where Windows blurs nothing but lets windows be seen through (no graphics card, Windows 10): how opaque the glass's own colour
/// is over what is behind, from the clearest glass to the darkest.
const FALLBACK_HAZE: (f64, f64) = (0.94, 0.98);
/// A pill on black stands apart from what is behind it with a faint hairline (PILL_EDGE in island.js).
pub const PILL_EDGE: Edge = Edge {
    color: [1.0, 1.0, 1.0],
    top: 0.1,
    bottom: 0.04,
};

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// The island's colours for what goes well, wrong, needs care, or is calm (palette.js): green, red, orange, blue.
pub const GREEN: [f64; 3] = [
    0x30 as f64 / 255.0,
    0xd1 as f64 / 255.0,
    0x58 as f64 / 255.0,
];
pub const RED: [f64; 3] = [1.0, 0x45 as f64 / 255.0, 0x3a as f64 / 255.0];
#[allow(dead_code)]
pub const ORANGE: [f64; 3] = [1.0, 0x9f as f64 / 255.0, 0x0a as f64 / 255.0];

/// Windows 11's own accent as its dark surfaces show it (its blue's "light 2", #4cc2ff), until Windows tells the
/// user's; what is written on it is black there.
const WINDOWS_ACCENT: u32 = 0x4c_c2_ff;
static ACCENT: AtomicU32 = AtomicU32::new(WINDOWS_ACCENT);
static ON_ACCENT: AtomicU32 = AtomicU32::new(0);

/// A fill on a dark surface must be at least this light (its relative luminance), so black words on it read (7:1)
/// and a thin line of it stands out from the black island.
const LIGHT_ENOUGH: f64 = 0.3;

fn unpack(rgb: u32) -> [f64; 3] {
    [rgb >> 16, rgb >> 8, rgb].map(|c| f64::from(c & 0xff) / 255.0)
}

fn pack(rgb: [f64; 3]) -> u32 {
    let [r, g, b] = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u32);
    r << 16 | g << 8 | b
}

/// How light `rgb` is to the eye, 0 (black) to 1 (white): sRGB's relative luminance.
pub fn luminance(rgb: [f64; 3]) -> f64 {
    let [r, g, b] = rgb.map(|c| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// `rgb` as light as an accent must be on the dark island: as it is when light enough (the "light 2" Windows gives
/// for most accents is), else lifted towards white by as little as does it, its hue kept.
pub fn on_dark(rgb: [f64; 3]) -> [f64; 3] {
    let mut lifted = rgb;
    let mut t = 0.0;
    while luminance(lifted) < LIGHT_ENOUGH && t < 1.0 {
        t += 0.05;
        lifted = rgb.map(|c| mix(c, 1.0, t));
    }
    lifted
}

/// Windows' accent as the island shows it now: the user's own colour in the shade Windows' dark surfaces use
/// (buttons to press, sliders, the caret and the selection), told by `set_accent`.
pub fn accent() -> [f64; 3] {
    unpack(ACCENT.load(Ordering::Relaxed))
}

/// The accent under the pointer: a tenth dimmer, as Windows' own accent buttons go.
pub fn accent_hover() -> [f64; 3] {
    accent().map(|c| c * 0.9)
}

/// The colour of words and icons on the accent: black, as Windows writes on it in the dark (a contrast theme's own
/// under one).
pub fn on_accent() -> [f64; 3] {
    unpack(ON_ACCENT.load(Ordering::Relaxed))
}

/// A contrast theme's colours while one is on (Settings → Accessibility → Contrast themes): its window's, which the
/// island is filled with, and its text's, which everything on it is written and drawn in.
static CONTRAST: AtomicU32 = AtomicU32::new(0);
static CONTRAST_INK: AtomicU32 = AtomicU32::new(0);
const ON: u32 = 1 << 31;

/// The contrast theme's ground and ink, while one is on.
pub fn contrast() -> Option<([f64; 3], [f64; 3])> {
    let ground = CONTRAST.load(Ordering::Relaxed);
    (ground & ON != 0).then(|| (unpack(ground), unpack(CONTRAST_INK.load(Ordering::Relaxed))))
}

/// How opaque something meant at `opacity` is drawn: as it is, but under a contrast theme words and icons (anything
/// meant at least half seen) at full strength, as a contrast theme wants its text; faint fills stay faint.
pub fn strength(opacity: f64) -> f64 {
    if opacity >= 0.45 && contrast().is_some() {
        1.0
    } else {
        opacity
    }
}

/// A contrast theme is on with `colours` (its window's and its text's), or none is; whether anything changed.
pub fn set_contrast(colours: Option<([f64; 3], [f64; 3])>) -> bool {
    let (ground, ink) = colours.map_or((0, 0), |(ground, ink)| (pack(ground) | ON, pack(ink)));
    let was = (
        CONTRAST.swap(ground, Ordering::Relaxed),
        CONTRAST_INK.swap(ink, Ordering::Relaxed),
    );
    was != (ground, ink)
}

/// A colour the island draws, as a contrast theme shows it: Isle's greys run from the theme's window colour (black) to
/// its text colour (white).
pub fn themed(rgb: [f64; 3]) -> [f64; 3] {
    let Some((ground, ink)) = contrast() else {
        return rgb;
    };
    let most = rgb.iter().copied().fold(0.0, f64::max);
    let least = rgb.iter().copied().fold(1.0, f64::min);
    if most - least > 0.06 {
        return rgb;
    }
    let light = (rgb[0] + rgb[1] + rgb[2]) / 3.0;
    [0, 1, 2].map(|i| mix(ground[i], ink[i], light))
}

/// The island under a contrast theme: no glass, black with a white line round it, as the theme draws round every
/// window; drawn in the theme's colours (`themed`).
pub fn contrast_paint() -> Paint {
    Paint {
        fill: [0.0, 0.0, 0.0, 1.0],
        solid: [0.0; 3],
        haze: 1.0,
        edge: Some(Edge {
            color: [1.0; 3],
            top: 1.0,
            bottom: 1.0,
        }),
        glass: None,
    }
}

/// Windows' accent is `fill` now (already the shade for dark surfaces; made light enough here if it isn't), what is
/// written on it `ink`; `None` for black. Whether anything changed.
pub fn set_accent(fill: [f64; 3], ink: Option<[f64; 3]>) -> bool {
    let fill = pack(if ink.is_some() { fill } else { on_dark(fill) });
    let ink = ink.map_or(0, pack);
    let was = (
        ACCENT.swap(fill, Ordering::Relaxed),
        ON_ACCENT.swap(ink, Ordering::Relaxed),
    );
    was != (fill, ink)
}

/// The look for `look`, glass at `tint` (0..100). Not one blend, as GNOME's: the smoke's grey comes early, the tone
/// of what shows through late, so along the slider the glass only ever greys and settles.
pub fn paint(look: Look, tint: u8) -> Paint {
    match look {
        Look::Black => Paint {
            fill: [0.0, 0.0, 0.0, 1.0],
            solid: [0.0; 3],
            haze: 1.0,
            edge: None,
            glass: None,
        },
        Look::Glass => {
            let t = f64::from(tint.min(100)) / 100.0;
            let (early, late) = (t.sqrt(), t * t);
            let fill = std::array::from_fn(|i| {
                mix(CLEAR_FILL[i], DARK_FILL[i], if i < 3 { early } else { t })
            });
            let solid = std::array::from_fn(|i| mix(CLEAR_SOLID[i], DARK_SOLID[i], early));
            let edge = Edge {
                color: [1.0; 3],
                top: mix(CLEAR_EDGE.0, DARK_EDGE.0, t),
                bottom: mix(CLEAR_EDGE.1, DARK_EDGE.1, t),
            };
            let tone = Tone {
                lo: mix(CLEAR_TONE.lo, DARK_TONE.lo, late),
                span: mix(CLEAR_TONE.span, DARK_TONE.span, late),
                top: mix(CLEAR_TONE.top, DARK_TONE.top, late),
                curve: mix(CLEAR_TONE.curve, DARK_TONE.curve, late),
                colour: mix(CLEAR_TONE.colour, DARK_TONE.colour, late),
            };
            Paint {
                fill,
                solid,
                haze: mix(FALLBACK_HAZE.0, FALLBACK_HAZE.1, early),
                edge: Some(edge),
                glass: Some(tone),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_ends_where_gnome_s_does() {
        let clear = paint(Look::Glass, 0);
        assert_eq!(clear.fill, CLEAR_FILL);
        assert_eq!(clear.glass, Some(CLEAR_TONE));
        let dark = paint(Look::Glass, 100);
        assert_eq!(dark.fill, DARK_FILL);
        assert_eq!(dark.glass, Some(DARK_TONE));
        assert_eq!(paint(Look::Black, 50).fill, [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_dark_accent_is_lifted_until_it_reads_on_the_island() {
        // Windows' own blue for dark surfaces: as it is.
        let blue = unpack(WINDOWS_ACCENT);
        assert_eq!(on_dark(blue), blue);
        // A navy, a deep red and black itself: lifted, the hue's order kept.
        for dark in [[0.0, 0.1, 0.4], [0.5, 0.0, 0.05], [0.0, 0.0, 0.0]] {
            let lifted = on_dark(dark);
            assert!(luminance(lifted) >= LIGHT_ENOUGH, "{dark:?} -> {lifted:?}");
            assert!(lifted.iter().zip(dark).all(|(l, d)| *l >= d));
        }
        let navy = on_dark([0.0, 0.1, 0.4]);
        assert!(navy[2] > navy[1] && navy[1] > navy[0]);
        // Black on it reads: 7:1 and more.
        assert!((luminance(navy) + 0.05) / 0.05 >= 7.0);
        assert_eq!(unpack(pack([1.0, 0.5, 0.0])), [1.0, 128.0 / 255.0, 0.0]);
    }

    #[test]
    fn a_contrast_theme_is_followed_and_let_go() {
        let (ground, ink) = ([0.0; 3], [1.0, 1.0, 0.0]);
        assert!(set_contrast(Some((ground, ink))));
        assert!(!set_contrast(Some((ground, ink))));
        assert_eq!(contrast(), Some((ground, ink)));
        // Words full strength, faint fills as they are.
        assert_eq!((strength(0.5), strength(0.14)), (1.0, 0.14));
        let paint = contrast_paint();
        assert_eq!((paint.fill[3], paint.glass), (1.0, None));
        // Desert, a light theme: the island its cream, white words its dark grey, a dark button's grey near the
        // cream, the accent and red as they are.
        let (cream, grey) = (unpack(0xff_fa_ef), unpack(0x3d_3d_3d));
        set_contrast(Some((cream, grey)));
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
        assert!(near(themed([0.0; 3]), cream));
        assert!(near(themed([1.0; 3]), grey));
        let button = themed([0.173, 0.173, 0.18]);
        assert!(luminance(button) > 0.6 && luminance(button) < luminance(cream));
        assert_eq!(themed(RED), RED);
        // White words on the island, black words on a white button: each reads at 7:1 or more.
        let ratio = |a: [f64; 3], b: [f64; 3]| {
            let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
            a.max(b) / a.min(b)
        };
        assert!(ratio(themed([1.0; 3]), themed([0.0; 3])) >= 7.0);
        assert!(ratio(themed([1.0; 3]), button) >= 4.5);
        assert!(set_contrast(None));
        assert_eq!(themed([0.3; 3]), [0.3; 3]);
        assert_eq!((contrast(), strength(0.5)), (None, 0.5));
    }

    #[test]
    fn along_the_slider_it_only_settles() {
        let mut last = paint(Look::Glass, 0).glass.unwrap().span;
        for tint in (0..=100).step_by(5) {
            let span = paint(Look::Glass, tint).glass.unwrap().span;
            assert!(span <= last + 1e-12);
            last = span;
        }
    }
}
