// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use crate::shape::Outline;

/// A run of the sprite's columns (or rows): the first, how many, and the pixels they cover on the island. One that
/// covers more pixels than it has is stretched: an edge is the same all along its straight part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub cell: u32,
    pub cells: u32,
    pub at: i32,
    pub length: i32,
}

/// What runs along an outline's edge, worked out pixel by pixel as a shader would: the corners whole, the straight
/// parts one pixel long, to be stretched.
pub struct Sprite {
    pub width: u32,
    pub height: u32,
    /// White, premultiplied: four bytes a pixel, each its strength.
    pub pixels: Vec<u8>,
    pub columns: Vec<Band>,
    pub rows: Vec<Band>,
}

/// The pixels from `low` to `high`: the first `near` and the last `far` one by one, what is between as one cell.
fn bands(low: f64, high: f64, near: f64, far: f64) -> Vec<Band> {
    let (from, to) = (low.floor() as i32, high.ceil() as i32);
    let (near, far) = (near.ceil() as i32 + 1, far.ceil() as i32 + 1);
    let band = |cell: i32, cells: i32, at: i32, length: i32| Band {
        cell: cell as u32,
        cells: cells as u32,
        at,
        length,
    };
    if to - from <= near + far + 1 {
        return vec![band(0, (to - from).max(0), from, (to - from).max(0))];
    }
    vec![
        band(0, near, from, near),
        band(near, 1, from + near, to - from - near - far),
        band(near + 1, far, to - far, far),
    ]
}

/// The middle of each cell of `bands`, on the island.
fn middles(bands: &[Band]) -> Vec<f64> {
    bands
        .iter()
        .flat_map(|band| (0..band.cells).map(move |i| f64::from(band.at + i as i32) + 0.5))
        .collect()
}

/// `level` (0..1, of how many pixels in it is and which way the edge faces there) along `outline`'s edge, down to
/// `reach` pixels in; its outermost pixels as much as the outline covers them.
pub fn sprite(outline: &Outline, reach: f64, level: impl Fn(f64, (f64, f64)) -> f64) -> Sprite {
    let o = outline.fitted();
    let (left, top, right, bottom) = o.bounds();
    let round = o.radius.max(reach);
    let crown = o.pill.map_or(o.shoulder, |(_, crown)| crown).max(reach);
    // A split pill's ends are anywhere along it: all of it, small as it is.
    let side = match o.split {
        Some(_) => right - left,
        None => o.shoulder + round.max(crown),
    };
    let columns = bands(left, right, side, side);
    let rows = bands(top, bottom, crown, round);
    let (xs, ys) = (middles(&columns), middles(&rows));
    let mut pixels = vec![0; 4 * xs.len() * ys.len()];
    let places = ys.iter().flat_map(|&y| xs.iter().map(move |&x| (x, y)));
    for (pixel, (x, y)) in pixels.as_chunks_mut().0.iter_mut().zip(places) {
        let depth = o.depth(x, y);
        if depth <= -0.5 || depth >= reach {
            continue;
        }
        let (dx, dy) = (depth - o.depth(x + 1.0, y), depth - o.depth(x, y + 1.0));
        let long = (dx * dx + dy * dy).sqrt().max(1e-6);
        let alpha = level(depth.max(0.0), (dx / long, dy / long)) * (depth + 0.5).min(1.0);
        *pixel = [(alpha.clamp(0.0, 1.0) * 255.0).round() as u8; 4];
    }
    Sprite {
        width: xs.len() as u32,
        height: ys.len() as u32,
        pixels,
        columns,
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look;
    use crate::shape::Split;

    /// The sprite's strength at a pixel of the island, its stretched parts stretched.
    fn at(sprite: &Sprite, x: i32, y: i32) -> u8 {
        let cell = |bands: &[Band], at: i32| {
            bands
                .iter()
                .find(|band| (band.at..band.at + band.length).contains(&at))
                .map(|band| {
                    let into = (at - band.at) as u32 * band.cells / band.length as u32;
                    band.cell + into
                })
        };
        match (cell(&sprite.columns, x), cell(&sprite.rows, y)) {
            (Some(x), Some(y)) => sprite.pixels[(4 * (y * sprite.width + x)) as usize],
            _ => 0,
        }
    }

    fn lit(outline: &Outline, scale: f64) -> Sprite {
        sprite(outline, look::EDGE_REACH * scale, |depth, out| {
            look::edge_light(depth, out, scale)
        })
    }

    #[test]
    fn a_stretched_edge_is_what_each_of_its_pixels_would_be() {
        let scale = 1.5;
        let notch = Outline {
            left: 40.3,
            right: 1000.3,
            bottom: 420.6,
            radius: 48.0,
            shoulder: 33.0,
            pill: None,
            split: None,
        };
        let pill = Outline {
            shoulder: 0.0,
            pill: Some((12.0, 48.0)),
            ..notch
        };
        for outline in [notch, pill] {
            let sprite = lit(&outline, scale);
            assert!(sprite.columns.len() == 3 && sprite.rows.len() == 3);
            for (x, y) in [(300, 419), (700, 417), (41, 200), (43, 260), (998, 300)] {
                let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                let out = match (x, y) {
                    (_, 400..) => (0.0, 1.0),
                    (..100, _) => (-1.0, 0.0),
                    _ => (1.0, 0.0),
                };
                let own = look::edge_light(outline.depth(px, py), out, scale);
                let shown = f64::from(at(&sprite, x, y)) / 255.0;
                assert!((shown - own).abs() < 0.003, "{x},{y}: {shown} {own}");
            }
        }
    }

    #[test]
    fn nothing_is_lit_outside_the_glass_nor_along_the_screens_edge() {
        let notch = Outline {
            left: 40.0,
            right: 192.0,
            bottom: 30.0,
            radius: 16.0,
            shoulder: 10.0,
            pill: None,
            split: None,
        };
        let sprite = lit(&notch, 1.0);
        // The top row in the middle: the screen's edge, not the glass's.
        assert!(at(&sprite, 116, 0) == 0 && at(&sprite, 116, 29) > 60);
        // Past the body and past its round corner.
        assert_eq!((at(&sprite, 36, 25), at(&sprite, 41, 29)), (0, 0));
        // The line runs on along the shoulder, up to the screen's top.
        assert!(at(&sprite, 37, 3) > 5);
    }

    #[test]
    fn a_split_pill_is_lit_round_each_capsule() {
        let split = Outline {
            left: 0.0,
            right: 150.0,
            bottom: 36.0,
            radius: 14.0,
            shoulder: 0.0,
            pill: Some((8.0, 14.0)),
            split: Some(Split {
                count: 1,
                diameter: 28.0,
                space: 4.0,
                goo: 0.0,
            }),
        };
        // A line down each side of the gap (118 to 122), nothing in it.
        let sprite = lit(&split, 1.0);
        assert!(at(&sprite, 117, 22) > 10 && at(&sprite, 122, 22) > 10);
        assert_eq!(at(&sprite, 120, 22), 0);
    }
}
