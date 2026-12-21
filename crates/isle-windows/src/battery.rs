// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use crate::devices::LOW_BATTERY;

/// Where a battery shows, and its body there (CSS px): a Devices page card, and Home's Devices card (#135).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    Card,
    Home,
}

impl Place {
    fn body(self) -> (f64, f64) {
        match self {
            Place::Card => (30.0, 14.0),
            Place::Home => (26.0, 12.0),
        }
    }

    /// The figure's size in CSS px: 0.62 of the body's height.
    pub fn figure(self) -> f64 {
        self.body().1 * 0.62
    }
}

/// The level as the figure inside says it: rounded, 0 to 100.
pub fn shown(percent: f64) -> u8 {
    percent.round().clamp(0.0, 100.0) as u8
}

/// What the level is filled in: green while charging, red when low on its own power, else white.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    Charging,
    Low,
    Plain,
}

pub fn fill(shown: u8, charging: bool) -> Fill {
    if charging {
        Fill::Charging
    } else if shown <= LOW_BATTERY {
        Fill::Low
    } else {
        Fill::Plain
    }
}

/// A battery's parts in pixels at `scale`, from its left and its body's top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub body: (f64, f64),
    pub radius: f64,
    pub line: f64,
    /// Inside the outline: where the level fills, its corners.
    pub inner: (f64, f64, f64, f64),
    pub inner_radius: f64,
    /// The cap: its left, width and height (centred on the body's middle).
    pub cap: (f64, f64, f64),
    /// Body, gap and cap.
    pub width: f64,
}

pub fn shape(place: Place, scale: f64) -> Shape {
    let (w, h) = place.body();
    let (w, h) = (w * scale, h * scale);
    let line = 1.5 * scale;
    let radius = 0.3 * h;
    let cap_left = w + scale;
    let cap_w = 0.1 * h;
    Shape {
        body: (w, h),
        radius,
        line,
        inner: (line, line, w - 2.0 * line, h - 2.0 * line),
        inner_radius: (radius - line).max(0.0),
        cap: (cap_left, cap_w, 0.38 * h),
        width: cap_left + cap_w,
    }
}

/// How far from the inner left the level is filled, in pixels: in proportion, all of it at 100.
pub fn filled(inner_width: f64, shown: u8) -> f64 {
    inner_width * f64::from(shown.min(100)) / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_figure_is_the_rounded_level_within_0_to_100() {
        let cases = [
            (0.0, 0),
            (4.6, 5),
            (20.0, 20),
            (20.4, 20),
            (20.5, 21),
            (99.4, 99),
            (100.0, 100),
            (104.0, 100),
            (-3.0, 0),
        ];
        for (percent, figure) in cases {
            assert_eq!(shown(percent), figure, "{percent}");
        }
        assert_eq!(shown(f64::NAN), 0);
    }

    #[test]
    fn green_while_charging_red_when_low_else_white() {
        assert_eq!(fill(5, true), Fill::Charging);
        assert_eq!(fill(100, true), Fill::Charging);
        assert_eq!(fill(0, false), Fill::Low);
        assert_eq!(fill(20, false), Fill::Low);
        assert_eq!(fill(21, false), Fill::Plain);
        assert_eq!(fill(100, false), Fill::Plain);
    }

    #[test]
    fn the_fill_is_in_proportion_and_whole_at_100() {
        let inner = shape(Place::Card, 1.0).inner.2;
        assert_eq!(filled(inner, 0), 0.0);
        assert_eq!(filled(inner, 50), inner / 2.0);
        assert_eq!(filled(inner, 100), inner);
        for level in [5, 20, 21, 99] {
            let ratio = filled(inner, level) / inner;
            assert!((ratio - f64::from(level) / 100.0).abs() < 1e-9);
        }
    }

    #[test]
    fn its_parts_keep_the_design_s_proportions_at_each_scale() {
        for place in [Place::Card, Place::Home] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let s = shape(place, scale);
                let (w, h) = s.body;
                let at = format!("{place:?} {scale}");
                assert!((w / h - 2.2).abs() < 0.1, "{at}: {w} x {h}");
                assert!((s.radius - 0.3 * h).abs() < 1e-9, "{at}");
                assert_eq!(s.line, 1.5 * scale, "{at}");
                // The inside sits within the outline, rounded as the body is less the line.
                let (x, y, iw, ih) = s.inner;
                assert!(x == s.line && y == s.line && x + iw == w - s.line && y + ih == h - s.line);
                assert_eq!(s.inner_radius, s.radius - s.line, "{at}");
                // The cap a pixel after the body, 0.38 of its height, 0.1 of it wide.
                let (cx, cw, ch) = s.cap;
                assert_eq!(cx, w + scale, "{at}");
                assert!(
                    (ch - 0.38 * h).abs() < 1e-9 && (cw - 0.1 * h).abs() < 1e-9,
                    "{at}"
                );
                assert_eq!(s.width, cx + cw, "{at}");
                assert!((place.figure() * scale - 0.62 * h).abs() < 1e-9, "{at}");
            }
        }
        assert_eq!(shape(Place::Card, 1.0).body, (30.0, 14.0));
        assert_eq!(shape(Place::Home, 1.0).body, (26.0, 12.0));
    }
}
