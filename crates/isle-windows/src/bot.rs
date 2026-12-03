// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The assistant's character as numbers, the GNOME one's (gnome-extension/src/bot.js): its shapes, each 128 points
//! round its outline so any two morph point by point; its colours (Natural, Isle's, or one of the user's own) and
//! the glow it brings; its eyes and expressions, blinks, glances and gestures (a nod, a shake, a hop), moved on by
//! `Bot::step`. What it looks like at a moment is a `Pose`, which `win/bot.rs` draws with Direct2D.
//!
//! Shapes and expressions after bloub (MIT, © 2026 Jérémy Perret, github.com/jeremy-prt/bloub); the object shapes
//! after open-bot-avatar (MIT, © 2026 Dominik Scholz, github.com/DominikScholz/open-bot-avatar), read from the very
//! file the GNOME extension ships (botMascots.js), so both draw the same ones.

use std::f64::consts::PI;
use std::sync::LazyLock;

/// Each shape is this many points round its outline, from its right, clockwise (SAMPLES in bot.js).
pub const SAMPLES: usize = 128;

/// Three calm colours, violet to blue to cyan: the island's light with the white bot (CLASSIC_GLOW).
pub const CLASSIC_GLOW: [[f64; 3]; 3] = [[0.56, 0.4, 1.0], [0.27, 0.56, 1.0], [0.22, 0.84, 0.96]];

/// Room past its box, as a part of its size, that a hop or a shake may take (ROOM in botIcon.js). Isle on Windows
/// draws the bot straight onto the island, never into a box of its own, so nothing cuts it: callers that clip it to
/// a rectangle grow the rectangle by this much.
pub const ROOM: f64 = 0.12;

/// The angle of each sample, its cosine and sine.
struct Trig {
    cos: [f64; SAMPLES],
    sin: [f64; SAMPLES],
}

static TRIG: LazyLock<Trig> = LazyLock::new(|| Trig {
    cos: std::array::from_fn(|i| (i as f64 / SAMPLES as f64 * 2.0 * PI).cos()),
    sin: std::array::from_fn(|i| (i as f64 / SAMPLES as f64 * 2.0 * PI).sin()),
});

/// Scales `radii` so the farthest reaches `peak` (`normalize`).
fn normalize(radii: [f64; SAMPLES], peak: f64) -> [f64; SAMPLES] {
    let most = radii.iter().copied().fold(f64::MIN, f64::max).max(1e-9);
    radii.map(|r| r * peak / most)
}

/// The farthest point along each angle that any of `circles` (x, y, r) reaches: bumps without path booleans
/// (`unionOfCircles`).
fn union_of_circles(circles: &[(f64, f64, f64)]) -> [f64; SAMPLES] {
    let t = &*TRIG;
    std::array::from_fn(|i| {
        circles
            .iter()
            .map(|&(x, y, r)| {
                let b = t.cos[i] * x + t.sin[i] * y;
                let disc = b * b - (x * x + y * y - r * r);
                if disc < 0.0 { 0.0 } else { b + disc.sqrt() }
            })
            .fold(0.0, f64::max)
    })
}

/// Where a ray from the centre at each angle leaves the closed polygon `points` (`fromPolygon`).
fn from_polygon(points: &[(f64, f64)]) -> [f64; SAMPLES] {
    let t = &*TRIG;
    std::array::from_fn(|k| {
        let mut best = 0.0;
        for i in 0..points.len() {
            let (ax, ay) = points[i];
            let (bx, by) = points[(i + 1) % points.len()];
            let (ex, ey) = (bx - ax, by - ay);
            let den = t.cos[k] * ey - t.sin[k] * ex;
            if den.abs() < 1e-9 {
                continue;
            }
            let along = (ax * ey - ay * ex) / den;
            let u = (ax * t.sin[k] - ay * t.cos[k]) / den;
            if along > best && (0.0..=1.0).contains(&u) {
                best = along;
            }
        }
        best
    })
}

/// The outline round two circles: the big one's arc, then the small one's (`hullOfCircles`).
fn hull_of_circles(x1: f64, y1: f64, r1: f64, x2: f64, y2: f64, r2: f64) -> Vec<(f64, f64)> {
    let base = (y2 - y1).atan2(x2 - x1);
    let distance = (x2 - x1).hypot(y2 - y1);
    let distance = if distance == 0.0 { 1e-6 } else { distance };
    let spread = ((r1 - r2) / distance).clamp(-1.0, 1.0).acos();
    let mut points = Vec::with_capacity(98);
    for i in 0..=48 {
        let a = base + spread + (2.0 * PI - 2.0 * spread) * f64::from(i) / 48.0;
        points.push((x1 + a.cos() * r1, y1 + a.sin() * r1));
    }
    for i in 0..=48 {
        let a = base - spread + 2.0 * spread * f64::from(i) / 48.0;
        points.push((x2 + a.cos() * r2, y2 + a.sin() * r2));
    }
    points
}

/// A regular polygon `radius` across, its corners rounded by `round` (`roundedPolygon`).
fn rounded_polygon(sides: usize, radius: f64, round: f64) -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    for i in 0..sides {
        let a = i as f64 / sides as f64 * 2.0 * PI;
        let (cx, cy) = (a.cos() * (radius - round), a.sin() * (radius - round));
        let (from, to) = (a - PI / sides as f64, a + PI / sides as f64);
        for k in 0..=10 {
            let b = from + (to - from) * f64::from(k) / 10.0;
            points.push((cx + b.cos() * round, cy + b.sin() * round));
        }
    }
    points
}

/// A ghost: round on top, straight sides, three soft scallops along the bottom (`ghost`).
fn ghost() -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    for i in 0..=32 {
        let a = PI + PI * f64::from(i) / 32.0;
        points.push((a.cos(), -0.08 + a.sin()));
    }
    for i in 0..=48 {
        let u = f64::from(i) / 48.0;
        points.push((1.0 - 2.0 * u, 0.74 + 0.17 * (3.0 * PI * u).sin().abs()));
    }
    points
}

/// A shape's outline from its radius at each angle: x, y for each of SAMPLES points, in body radii (`outlineOf`).
fn outline_of(radii: [f64; SAMPLES]) -> Vec<f64> {
    let t = &*TRIG;
    (0..2 * SAMPLES)
        .map(|i| {
            radii[i >> 1]
                * if i % 2 == 1 {
                    t.sin[i >> 1]
                } else {
                    t.cos[i >> 1]
                }
        })
        .collect()
}

/// Where the eyes sit on a shape (across and down, in body radii) and how big, so they stay well inside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub x: f64,
    pub y: f64,
    pub size: f64,
}

const WHOLE: Fit = Fit {
    x: 0.0,
    y: 0.0,
    size: 1.0,
};

/// One of an object's own colours: closed paths (x, y in body radii) painted over the body, within it.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub color: [f64; 3],
    pub paths: Vec<Vec<f64>>,
}

/// An object's own colours (Settings → Colour → Natural): its face's fills the body, then each part.
#[derive(Debug, Clone, PartialEq)]
pub struct Natural {
    pub face: [f64; 3],
    pub parts: Vec<Part>,
}

/// A shape to pick from: its id (`bot-shape`'s value), its name, its outline and where its eyes go.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub id: String,
    pub label: String,
    pub outline: Vec<f64>,
    pub eyes: Fit,
    pub natural: Option<Natural>,
}

/// The objects, in botMascots.js's order (and `bot-shape`'s choices after the round ones).
const MASCOT_IDS: [&str; 17] = [
    "cat",
    "bunny",
    "bull",
    "star",
    "shield",
    "rocket",
    "chat",
    "lightbulb",
    "brain",
    "book",
    "mug",
    "magnifier",
    "controller",
    "witch-hat",
    "paint-brush",
    "sprout",
    "watering-can",
];

/// botMascots.js itself, as the GNOME extension ships it.
static MASCOTS_JS: &str = include_str!("../../../gnome-extension/src/botMascots.js");

/// Every shape, in Settings' order: the round ones, then the objects (`SHAPES`).
static SHAPES: LazyLock<Vec<Shape>> = LazyLock::new(|| {
    let round = |id: &str, label: &str, eyes: Fit, radii: [f64; SAMPLES]| Shape {
        id: id.into(),
        label: label.into(),
        outline: outline_of(radii),
        eyes,
        natural: None,
    };
    let t = &*TRIG;
    let angle = |i: usize| i as f64 / SAMPLES as f64 * 2.0 * PI;
    let mut shapes = vec![
        round("circle", "Circle", WHOLE, [1.0; SAMPLES]),
        round(
            "pebble",
            "Pebble",
            Fit {
                y: -0.03,
                size: 0.94,
                ..WHOLE
            },
            normalize(
                std::array::from_fn(|i| {
                    let a = angle(i);
                    1.0 + 0.075 * (2.0 * a + 0.5).cos() + 0.035 * (3.0 * a + 2.1).cos()
                }),
                1.02,
            ),
        ),
        round(
            "squircle",
            "Squircle",
            WHOLE,
            normalize(
                std::array::from_fn(|i| {
                    (t.cos[i].abs().powf(4.2) + t.sin[i].abs().powf(4.2)).powf(-1.0 / 4.2)
                }),
                1.1,
            ),
        ),
        round(
            "capsule",
            "Capsule",
            Fit {
                size: 0.95,
                ..WHOLE
            },
            normalize(
                from_polygon(&hull_of_circles(-0.42, 0.0, 0.62, 0.42, 0.0, 0.62)),
                1.08,
            ),
        ),
        round(
            "cloud",
            "Cloud",
            Fit {
                y: 0.15,
                size: 0.9,
                ..WHOLE
            },
            normalize(
                union_of_circles(&[
                    (-0.44, 0.2, 0.54),
                    (0.46, 0.2, 0.5),
                    (0.02, 0.3, 0.6),
                    (-0.24, -0.3, 0.48),
                    (0.3, -0.24, 0.44),
                ]),
                1.06,
            ),
        ),
        round(
            "hexagon",
            "Hexagon",
            Fit {
                size: 0.95,
                ..WHOLE
            },
            normalize(from_polygon(&rounded_polygon(6, 1.04, 0.26)), 1.04),
        ),
        round(
            "drop",
            "Drop",
            Fit {
                y: 0.28,
                size: 0.68,
                ..WHOLE
            },
            normalize(
                from_polygon(&hull_of_circles(0.0, 0.28, 0.66, 0.0, -0.96, 0.05)),
                1.06,
            ),
        ),
        round(
            "ghost",
            "Ghost",
            Fit {
                y: 0.02,
                size: 0.9,
                ..WHOLE
            },
            normalize(from_polygon(&ghost()), 1.04),
        ),
    ];
    shapes.extend(mascots(MASCOTS_JS));
    shapes
});

/// The shapes to pick from, in order.
pub fn shapes() -> &'static [Shape] {
    &SHAPES
}

/// The shape called `id`, else the circle.
pub fn shape(id: &str) -> &'static Shape {
    let shapes = shapes();
    shapes.iter().find(|s| s.id == id).unwrap_or(&shapes[0])
}

/// The objects in botMascots.js, read as the JavaScript literal it is (unquoted keys, single quotes, trailing
/// commas) turned JSON; any that cannot be read are left out rather than guessed.
fn mascots(js: &str) -> Vec<Shape> {
    let Some(start) = js.find("export const MASCOTS = ") else {
        return Vec::new();
    };
    let body = &js[start + "export const MASCOTS = ".len()..];
    let body = body.trim_end().trim_end_matches(';');
    let json = js_to_json(body);
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&json) else {
        return Vec::new();
    };
    let number = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0);
    let numbers = |v: &serde_json::Value| -> Vec<f64> {
        v.as_array()
            .map(|a| a.iter().map(number).collect())
            .unwrap_or_default()
    };
    MASCOT_IDS
        .iter()
        .filter_map(|id| {
            let m = value.get(*id)?;
            let outline = numbers(&m["outline"]);
            if outline.len() != 2 * SAMPLES {
                return None;
            }
            let eyes = &m["eyes"];
            let natural = m.get("natural").map(|n| Natural {
                face: hex(n["face"].as_str().unwrap_or_default()).unwrap_or([1.0; 3]),
                parts: n["parts"]
                    .as_array()
                    .map(|parts| {
                        parts
                            .iter()
                            .map(|p| Part {
                                color: hex(p["color"].as_str().unwrap_or_default())
                                    .unwrap_or([1.0; 3]),
                                paths: p["paths"]
                                    .as_array()
                                    .map(|paths| paths.iter().map(numbers).collect())
                                    .unwrap_or_default(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            });
            Some(Shape {
                id: (*id).into(),
                label: m["label"].as_str().unwrap_or(id).into(),
                outline,
                eyes: Fit {
                    x: eyes.get("x").map_or(0.0, number),
                    y: eyes.get("y").map_or(0.0, number),
                    size: eyes.get("size").map_or(1.0, number),
                },
                natural,
            })
        })
        .collect()
}

/// A JavaScript object literal as JSON: keys quoted, single-quoted strings double-quoted, trailing commas gone.
fn js_to_json(js: &str) -> String {
    let mut out = String::with_capacity(js.len() + js.len() / 8);
    let chars: Vec<char> = js.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\'' | '"' => {
                // A string, written with double quotes whatever it had.
                out.push('"');
                i += 1;
                while i < chars.len() && chars[i] != c {
                    if chars[i] == '"' {
                        out.push('\\');
                    }
                    out.push(chars[i]);
                    i += 1;
                }
                out.push('"');
            }
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            ',' => {
                // A comma with only space before the next } or ] is JavaScript's own, not JSON's.
                let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
                if !matches!(next, Some('}') | Some(']')) {
                    out.push(',');
                }
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let from = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let word: String = chars[from..i].iter().collect();
                let next = chars[i..].iter().find(|c| !c.is_whitespace());
                if next == Some(&':') {
                    out.push('"');
                    out.push_str(&word);
                    out.push('"');
                } else {
                    out.push_str(&word);
                }
                continue;
            }
            c => out.push(c),
        }
        i += 1;
    }
    out
}

/// '#rrggbb' to RGB in 0..1; `None` for anything else.
pub fn hex(value: &str) -> Option<[f64; 3]> {
    let digits = value.strip_prefix('#')?;
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let at = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).map(|v| f64::from(v) / 255.0);
    Some([at(0).ok()?, at(2).ok()?, at(4).ok()?])
}

/// `rgb` as '#rrggbb'.
pub fn to_hex(rgb: [f64; 3]) -> String {
    let [r, g, b] = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// `a` moved towards `b` by `t`.
fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Perceived brightness (Rec. 709 weights).
fn luminance([r, g, b]: [f64; 3]) -> f64 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// A colour to pick from: its id (`bot-color`'s value), its name, the body, and the three colours the island glows
/// with beside it (COLORS).
pub struct Color {
    pub id: &'static str,
    pub label: &'static str,
    pub body: &'static str,
    glow: [&'static str; 3],
}

/// Cloud glows in CLASSIC_GLOW, written here as its hex.
pub const COLORS: [Color; 11] = [
    Color {
        id: "cloud",
        label: "Cloud",
        body: "#f5f5f8",
        glow: ["", "", ""],
    },
    Color {
        id: "ink",
        label: "Ink",
        body: "#2a2a33",
        glow: ["#7f8cff", "#b9c2ff", "#5fb4ff"],
    },
    Color {
        id: "peach",
        label: "Peach",
        body: "#ffb48f",
        glow: ["#ff7a59", "#ffb36b", "#ff8fa3"],
    },
    Color {
        id: "coral",
        label: "Coral",
        body: "#ff6f61",
        glow: ["#ff4d6d", "#ff7a45", "#ffb347"],
    },
    Color {
        id: "amber",
        label: "Amber",
        body: "#ffc94a",
        glow: ["#ff9f0a", "#ffd60a", "#ff7a2f"],
    },
    Color {
        id: "mint",
        label: "Mint",
        body: "#63e2ad",
        glow: ["#30d158", "#5fe0c0", "#b4f05a"],
    },
    Color {
        id: "teal",
        label: "Teal",
        body: "#2fc6b8",
        glow: ["#30c8d8", "#30d1a0", "#4f9dff"],
    },
    Color {
        id: "sky",
        label: "Sky",
        body: "#5eaaff",
        glow: ["#4f7dff", "#3fb6ff", "#6fe3ff"],
    },
    Color {
        id: "lavender",
        label: "Lavender",
        body: "#ab8eff",
        glow: ["#8f66ff", "#c77dff", "#5e7bff"],
    },
    Color {
        id: "rose",
        label: "Rose",
        body: "#ff80b8",
        glow: ["#ff5fa2", "#c86bff", "#ff8a7a"],
    },
    Color {
        id: "graphite",
        label: "Graphite",
        body: "#8f909c",
        glow: ["#a0a8c0", "#d6dae6", "#7d8bb0"],
    },
];

impl Color {
    /// Its three glow colours.
    fn glow(&self) -> [[f64; 3]; 3] {
        if self.id == "cloud" {
            return CLASSIC_GLOW;
        }
        self.glow.map(|g| hex(g).unwrap_or([1.0; 3]))
    }
}

/// `bot-color` for a shape's own colours (NATURAL).
pub const NATURAL: &str = "natural";

/// Three glow colours around `base`: its hue and its two neighbours, bright enough to light the edge
/// (`glowAround`).
fn glow_around(base: [f64; 3]) -> [[f64; 3]; 3] {
    let [r, g, b] = base;
    let most = r.max(g).max(b);
    let least = r.min(g).min(b);
    if most - least < 0.08 {
        return CLASSIC_GLOW;
    }
    // A turn of the colour wheel, done on the RGB cube's grey axis, keeps it simple and smooth.
    let turn = |degrees: f64| {
        let a = degrees * PI / 180.0;
        let (c, s) = (a.cos(), a.sin());
        let k = (1.0 - c) / 3.0;
        let q = (1.0f64 / 3.0).sqrt() * s;
        let m = [
            [c + k, k - q, k + q],
            [k + q, c + k, k - q],
            [k - q, k + q, c + k],
        ];
        let out: [f64; 3] = std::array::from_fn(|i| m[i][0] * r + m[i][1] * g + m[i][2] * b);
        let top = out.iter().copied().fold(1e-3, f64::max);
        out.map(|v| (0.25 + 0.75 * v / top).clamp(0.0, 1.0))
    };
    [turn(-28.0), turn(0.0), turn(30.0)]
}

/// A body colour's lit side, itself, and its shade (`shades`): light from the top left, a shade that keeps the
/// colour (cool grey for white).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shades {
    pub light: [f64; 3],
    pub base: [f64; 3],
    pub shade: [f64; 3],
}

fn shades(base: [f64; 3]) -> Shades {
    let dark = luminance(base) < 0.42;
    Shades {
        base,
        light: mix(base, [1.0; 3], if dark { 0.22 } else { 0.55 }),
        shade: if base.iter().all(|&v| v > 0.9) {
            [0.74, 0.76, 0.84]
        } else {
            mix(base, [0.0, 0.0, 0.04], if dark { 0.35 } else { 0.3 })
        },
    }
}

/// How the bot looks (`paletteFor`): its body's shades, its eyes, the glow; with Natural, the shape's own colours,
/// `parts` (one shade each, in the order of the shape's `natural.parts`) to paint over the body.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub body: Shades,
    pub eyes: [f64; 3],
    pub glow: [[f64; 3]; 3],
    pub dark: bool,
    pub parts: Vec<Shades>,
    /// The shape `parts` were made for (an index into `shapes()`), with Natural.
    pub parts_of: Option<usize>,
}

/// The palette for `bot-color` `color`, `bot-glow` `glow` and `bot-shape` `shape`.
pub fn palette_for(color: &str, glow: &str, shape: &str) -> Palette {
    let at = shapes().iter().position(|s| s.id == shape);
    let natural = (color == NATURAL)
        .then(|| at.and_then(|i| shapes()[i].natural.as_ref()))
        .flatten();
    let preset = COLORS.iter().find(|c| c.id == color);
    let cloud = hex(COLORS[0].body).unwrap_or([1.0; 3]);
    let base = match (natural, preset) {
        (Some(natural), _) => natural.face,
        (None, Some(preset)) => hex(preset.body).unwrap_or(cloud),
        (None, None) => hex(color).unwrap_or(cloud),
    };
    let dark = luminance(base) < 0.42;
    let glow = if glow == "classic" {
        CLASSIC_GLOW
    } else if let Some(own) = hex(glow) {
        glow_around(own)
    } else {
        preset.map_or_else(|| glow_around(base), Color::glow)
    };
    Palette {
        body: shades(base),
        eyes: if dark {
            [0.96, 0.96, 0.98]
        } else {
            [0.07, 0.07, 0.09]
        },
        glow,
        dark,
        parts: natural
            .map(|n| n.parts.iter().map(|p| shades(p.color)).collect())
            .unwrap_or_default(),
        parts_of: natural.and(at),
    }
}

/// One eye: its width and height (eye units), tilt (degrees), how open, and `curve`: 0 a capsule, 1 a smiling arc.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Eye {
    w: f64,
    h: f64,
    tilt: f64,
    open: f64,
    curve: f64,
}

/// The head's turn and how far apart the eyes sit (degrees), and the eyes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Expression {
    yaw: f64,
    pitch: f64,
    roll: f64,
    split: f64,
    eyes: [Eye; 2],
}

/// Two matching eyes, the second's tilt mirrored (`pair`).
const fn pair(w: f64, h: f64, open: f64, curve: f64) -> [Eye; 2] {
    let eye = Eye {
        w,
        h,
        tilt: 0.0,
        open,
        curve,
    };
    [eye, eye]
}

const fn expression(yaw: f64, pitch: f64, roll: f64, split: f64, eyes: [Eye; 2]) -> Expression {
    Expression {
        yaw,
        pitch,
        roll,
        split,
        eyes,
    }
}

/// EXPRESSIONS, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Attentive,
    Surprised,
    Curious,
    Happy,
    Joy,
    Focused,
    Confused,
    Sad,
    Sleepy,
}

impl Look {
    fn expression(self) -> Expression {
        match self {
            Look::Attentive => expression(3.0, 4.0, 0.0, 16.0, pair(0.22, 0.44, 1.0, 0.0)),
            Look::Surprised => expression(0.0, -2.0, 0.0, 17.5, pair(0.32, 0.5, 1.0, 0.0)),
            Look::Curious => expression(8.0, -5.0, -5.0, 16.0, pair(0.22, 0.42, 1.0, 0.0)),
            Look::Happy => expression(2.0, 7.0, 0.0, 17.0, pair(0.3, 0.27, 1.0, 1.0)),
            Look::Joy => expression(0.0, 8.0, 0.0, 17.5, pair(0.34, 0.3, 1.0, 1.0)),
            Look::Focused => expression(0.0, -4.0, 0.0, 15.5, pair(0.23, 0.42, 0.64, 0.0)),
            Look::Confused => {
                let eye = |open| Eye {
                    w: 0.22,
                    h: 0.44,
                    tilt: 0.0,
                    open,
                    curve: 0.0,
                };
                expression(-6.0, 2.0, 7.0, 16.0, [eye(1.0), eye(0.66)])
            }
            Look::Sad => expression(2.0, -9.0, 0.0, 15.5, pair(0.22, 0.42, 0.6, 0.0)),
            Look::Sleepy => expression(3.0, -7.0, -2.0, 16.0, pair(0.22, 0.42, 0.4, 0.0)),
        }
    }
}

/// Moves made on cue (GESTURES): a yes, a no, a little hop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Nod,
    Shake,
    Hop,
}

impl Gesture {
    /// How long it lasts (s).
    fn length(self) -> f64 {
        match self {
            Gesture::Nod => 0.7,
            Gesture::Shake => 0.62,
            Gesture::Hop => 0.6,
        }
    }

    /// Its move `t` seconds in, added to `out`.
    fn apply(self, t: f64, out: &mut Turn) {
        match self {
            Gesture::Nod => out.pitch -= 11.0 * (t * 2.0 * PI / 0.34).sin() * (1.0 - t / 0.7),
            Gesture::Shake => out.yaw += 14.0 * (t * 2.0 * PI / 0.24).sin() * (1.0 - t / 0.62),
            Gesture::Hop => {
                let up = (PI * t / 0.36).sin().max(0.0);
                if t < 0.36 {
                    out.lift += up;
                }
                // Landing: squashed a moment, then back.
                out.squash += if t >= 0.36 {
                    0.09 * (PI * (t - 0.36) / 0.24).sin()
                } else {
                    -0.05 * up
                };
            }
        }
    }
}

/// What it is doing (`setForm`): each new form pops in behind a blink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Listening,
    Typing,
    Thinking,
    Searching,
    Asking,
    Running,
    Reply,
    Success,
    Confused,
    Error,
    /// A still copy's resting form (botIcon.js's default).
    Attentive,
}

impl Form {
    /// Forms whose eyes go where the form says, not to the pointer (OWN_GAZE).
    fn own_gaze(self) -> bool {
        matches!(
            self,
            Form::Thinking
                | Form::Searching
                | Form::Running
                | Form::Asking
                | Form::Error
                | Form::Confused
        )
    }
}

/// The head's turn as drawn this frame, gestures and all.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Turn {
    yaw: f64,
    pitch: f64,
    roll: f64,
    split: f64,
    lift: f64,
    squash: f64,
}

/// The head's radius and the eyes' ball and unit, as parts of the drawing's size (HEAD, EYE_BALL, EYE_UNIT).
const HEAD: f64 = 15.0 / 36.0;
const EYE_BALL: f64 = 17.3 / 15.0;
const EYE_UNIT: f64 = 20.3 / 15.0;
const LOOK_TURN: (f64, f64) = (12.0, 10.0);
const MAX_TURN: (f64, f64) = (20.0, 16.0);
/// How much the eyes narrow and tilt as the head turns (FORESHORTEN, EYE_ROLL).
const FORESHORTEN: f64 = 0.3;
const EYE_ROLL: f64 = 0.4;
/// How fast (per second) a new expression and a new shape take over (MORPH_RATE).
const MORPH_RATE: f64 = 10.0;
/// How fast a shape's own colours fade in once it has its shape, and out as another is picked (PARTS_IN_RATE,
/// PARTS_OUT_RATE).
const PARTS_IN_RATE: f64 = 4.0;
const PARTS_OUT_RATE: f64 = 8.0;
/// A blink, and how much of it closes the eye (BLINK_S, BLINK_CLOSING); a smile, a surprise, and how long before
/// it gets sleepy (SMILE_S, SURPRISE_S, SLEEPY_S).
const BLINK_S: f64 = 0.18;
const BLINK_CLOSING: f64 = 0.45;
const SMILE_S: f64 = 1.6;
const SURPRISE_S: f64 = 0.9;
const SLEEPY_S: f64 = 8.0;
/// How the eyes move to a new spot: quick, a touch past it, then settled (SACCADE).
const SACCADE: (f64, f64) = (420.0, 25.0);
/// After its smile it reads its answer along, this long (READ_S); a pause this long after it heard you earns a nod
/// (HEARD_PAUSE_S).
const READ_S: f64 = 2.4;
const HEARD_PAUSE_S: f64 = 0.5;
const RAD: f64 = PI / 180.0;

/// 0 to 1, a little past 1 before it settles (`easeOutBack`).
fn ease_out_back(x: f64) -> f64 {
    1.0 + 2.2 * (x - 1.0).powi(3) + 1.2 * (x - 1.0).powi(2)
}

/// Turns `u` towards `v` by `angle` (radians), and `v` along (`rotate`).
fn rotate(u: &mut [f64; 3], v: &mut [f64; 3], angle: f64) {
    let (c, s) = (angle.cos(), angle.sin());
    for i in 0..3 {
        let (x, y) = (u[i], v[i]);
        u[i] = x * c + y * s;
        v[i] = y * c - x * s;
    }
}

/// A small, steady source of the randomness the eyes need (where they glance, when they blink).
#[derive(Debug, Clone)]
struct Random(u64);

impl Random {
    /// 0 to 1.
    fn next(&mut self) -> f64 {
        // xorshift64*: plenty for glances, and no crate.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The character's life (`Bot`): where it looks, its expression, blinks, gestures and shape, moved on by `step`.
#[derive(Debug, Clone)]
pub struct Bot {
    /// Its own clock (s), and the voice heard (0..1).
    pub time: f64,
    pub level: f64,
    palette: Palette,
    /// The body's and eyes' colours as drawn: they move to a new palette's as a new shape does.
    shown: Shades,
    shown_eyes: [f64; 3],
    /// Natural's parts going (another colour picked), drawn fading out.
    leaving: Option<Palette>,
    parts_out: f64,
    outline: Vec<f64>,
    goal: usize,
    fit: Fit,
    goal_fit: Fit,
    /// Turning into the shape `goal` (GNOME tells by the eyes' fit being another object, whatever its values).
    morphing: bool,
    parts_in: f64,
    form: Form,
    form_at: f64,
    last: f64,
    gaze: (f64, f64, f64, f64),
    glance: (f64, f64),
    jitter: (f64, f64, f64),
    next_glance: f64,
    look_at: f64,
    blink_at: f64,
    next_blink: f64,
    surprise_at: f64,
    heard: bool,
    voice_at: f64,
    spoke_at: f64,
    speaking: f64,
    gesture: Option<(Gesture, f64)>,
    expression: Expression,
    random: Random,
}

impl Bot {
    /// Starts in `shape`, in `palette`.
    pub fn new(shape: &str, palette: Palette) -> Self {
        let at = shapes().iter().position(|s| s.id == shape).unwrap_or(0);
        let s = &shapes()[at];
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
            | 1;
        let mut bot = Self {
            time: 0.0,
            level: 0.0,
            shown: palette.body,
            shown_eyes: palette.eyes,
            palette,
            leaving: None,
            parts_out: 0.0,
            outline: s.outline.clone(),
            goal: at,
            fit: s.eyes,
            goal_fit: s.eyes,
            morphing: false,
            parts_in: 1.0,
            form: Form::Listening,
            form_at: 0.0,
            last: 0.0,
            gaze: (0.0, 0.0, 0.0, 0.0),
            glance: (0.0, 0.0),
            jitter: (0.0, 0.0, 0.0),
            next_glance: 0.0,
            look_at: -10.0,
            blink_at: -1.0,
            next_blink: 1.2,
            surprise_at: -SURPRISE_S,
            heard: false,
            voice_at: 0.0,
            spoke_at: -10.0,
            speaking: 0.0,
            gesture: None,
            expression: Look::Attentive.expression(),
            random: Random(seed),
        };
        bot.restart();
        bot
    }

    /// Starts the clock over, as the view does when it opens again (`restart`).
    pub fn restart(&mut self) {
        self.time = 0.0;
        self.level = 0.0;
        self.form = Form::Listening;
        self.form_at = 0.0;
        self.last = 0.0;
        self.gaze = (0.0, 0.0, 0.0, 0.0);
        self.glance = (0.0, 0.0);
        self.jitter = (0.0, 0.0, 0.0);
        self.next_glance = 0.0;
        self.look_at = -10.0;
        self.blink_at = -1.0;
        self.next_blink = 1.2;
        self.surprise_at = -SURPRISE_S;
        self.heard = false;
        self.voice_at = 0.0;
        self.spoke_at = -10.0;
        self.speaking = 0.0;
        self.gesture = None;
        self.expression = Look::Attentive.expression();
    }

    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    /// New colours: the body's and the eyes' move to them; Natural's parts fade out and in.
    pub fn set_palette(&mut self, palette: Palette) {
        let before = std::mem::replace(&mut self.palette, palette);
        // The same shape's own colours again (another glow, say): they stay as they are.
        if before.parts_of == self.palette.parts_of {
            return;
        }
        if before.parts_of == Some(self.goal) && self.parts_in > 0.0 {
            self.parts_out = self.parts_in;
            self.leaving = Some(before);
        }
        self.parts_in = 0.0;
    }

    /// A new shape, morphed to; a blink hides the change.
    pub fn set_shape(&mut self, shape: &str) {
        let at = shapes().iter().position(|s| s.id == shape).unwrap_or(0);
        if at == self.goal {
            return;
        }
        self.goal = at;
        self.goal_fit = shapes()[at].eyes;
        self.morphing = true;
        self.parts_in = 0.0;
        self.blink();
    }

    pub fn form(&self) -> Form {
        self.form
    }

    /// What it does now; a new form pops in behind a blink, and success hops.
    pub fn set_form(&mut self, form: Form) {
        if form == self.form {
            return;
        }
        self.form = form;
        self.form_at = self.time;
        self.heard = false;
        self.blink();
        if form == Form::Success {
            self.gesture(Gesture::Hop);
        }
    }

    pub fn gesture(&mut self, gesture: Gesture) {
        self.gesture = Some((gesture, self.time));
    }

    /// Never blinks on its own: for a still copy (`holdEyes`).
    pub fn hold_eyes(&mut self) {
        self.next_blink = f64::INFINITY;
    }

    /// Blinks now, unless a blink is already under way.
    pub fn blink(&mut self) {
        if self.time - self.blink_at > BLINK_S {
            self.blink_at = self.time;
        }
    }

    /// Whether the form decides where it looks rather than the pointer (`looksOnItsOwn`).
    pub fn looks_on_its_own(&self) -> bool {
        self.form.own_gaze() || self.reading(self.time)
    }

    /// Whether a gesture or a blink is under way at its own `time`: a still copy draws frames only then.
    pub fn busy(&self) -> bool {
        let blinking = self.time - self.blink_at < 2.0 * BLINK_S;
        let gesturing = self
            .gesture
            .is_some_and(|(g, at)| self.time - at <= g.length());
        blinking || gesturing
    }

    /// Reading its answer along, once it has smiled at you.
    fn reading(&self, time: f64) -> bool {
        let since = time - self.form_at;
        self.form == Form::Reply && since > SMILE_S && since < SMILE_S + READ_S
    }

    /// Moves it on to `time` (s). `look` is where to look, x and y in -1..1, or `None` to look about on its own;
    /// `level` (0..1) is the voice heard.
    pub fn step(&mut self, time: f64, look: Option<(f64, f64)>, level: f64) {
        let dt = (time - self.last).clamp(0.0, 0.1);
        self.last = time;
        self.time = time;
        self.level = level;
        if look.is_some() {
            self.look_at = time;
        }
        let target = look.unwrap_or_else(|| self.target(time));
        // Tiny flicks now and then, as eyes do even when they rest on something.
        if time >= self.jitter.2 {
            self.jitter.0 = (self.random.next() * 2.0 - 1.0) * 0.05;
            self.jitter.1 = (self.random.next() * 2.0 - 1.0) * 0.04;
            self.jitter.2 = time + 0.35 + self.random.next() * 0.6;
        }
        // Quick to turn, a touch past, then settled: a saccade, on a spring.
        if target.0.is_finite() && target.1.is_finite() {
            let (stiffness, damping) = SACCADE;
            let (x, y, vx, vy) = self.gaze;
            let vx = vx + ((target.0 + self.jitter.0 - x) * stiffness - vx * damping) * dt;
            let vy = vy + ((target.1 + self.jitter.1 - y) * stiffness - vy * damping) * dt;
            self.gaze = (x + vx * dt, y + vy * dt, vx, vy);
        }
        self.hear(time, dt, level);

        let goal = self.expression_at(time).expression();
        let morph = 1.0 - (-dt * MORPH_RATE).exp();
        let e = &mut self.expression;
        e.yaw += (goal.yaw - e.yaw) * morph;
        e.pitch += (goal.pitch - e.pitch) * morph;
        e.roll += (goal.roll - e.roll) * morph;
        e.split += (goal.split - e.split) * morph;
        for (eye, goal) in e.eyes.iter_mut().zip(goal.eyes) {
            eye.w += (goal.w - eye.w) * morph;
            eye.h += (goal.h - eye.h) * morph;
            eye.tilt += (goal.tilt - eye.tilt) * morph;
            eye.open += (goal.open - eye.open) * morph;
            eye.curve += (goal.curve - eye.curve) * morph;
        }
        if self.morphing {
            let goal_outline = &shapes()[self.goal].outline;
            for (point, goal) in self.outline.iter_mut().zip(goal_outline) {
                *point += (goal - *point) * morph;
            }
            let (f, g) = (self.fit, self.goal_fit);
            self.fit = Fit {
                x: f.x + (g.x - f.x) * morph,
                y: f.y + (g.y - f.y) * morph,
                size: f.size + (g.size - f.size) * morph,
            };
            // There, to a thousandth of the body: the shape and its eyes are the new one's.
            let close = (self.fit.x - g.x).abs()
                + (self.fit.y - g.y).abs()
                + (self.fit.size - g.size).abs()
                < 1e-3
                && self
                    .outline
                    .iter()
                    .zip(goal_outline)
                    .all(|(a, b)| (a - b).abs() < 1e-3);
            if close {
                self.outline.copy_from_slice(goal_outline);
                self.fit = g;
                self.morphing = false;
            }
        } else if self.parts_in < 1.0 {
            // In its new shape: the parts of its own colours come in on it, never over a shape still turning.
            self.parts_in = (self.parts_in + dt * PARTS_IN_RATE).min(1.0);
        }
        if self.leaving.is_some() {
            self.parts_out = (self.parts_out - dt * PARTS_OUT_RATE).max(0.0);
            if self.parts_out == 0.0 {
                self.leaving = None;
            }
        }
        self.shown = Shades {
            light: mix(self.shown.light, self.palette.body.light, morph),
            base: mix(self.shown.base, self.palette.body.base, morph),
            shade: mix(self.shown.shade, self.palette.body.shade, morph),
        };
        self.shown_eyes = mix(self.shown_eyes, self.palette.eyes, morph);

        if time >= self.next_blink {
            self.blink_at = time;
            // Now and then a double blink; slow and far apart when sleepy.
            let sleepy = self.expression.eyes[0].open < 0.7;
            let r = self.random.next();
            self.next_blink = time
                + if sleepy {
                    3.5 + r * 3.0
                } else if r < 0.18 {
                    0.26
                } else {
                    1.9 + self.random.next() * 2.7
                };
        }
        if self.gesture.is_some_and(|(g, at)| time - at > g.length()) {
            self.gesture = None;
        }
    }

    /// Listening: perks up at the first word, bounces with each syllable, leans in while you speak, and nods once
    /// when you pause (`_hear`).
    fn hear(&mut self, time: f64, dt: f64, level: f64) {
        if self.form != Form::Listening {
            self.speaking = 0.0;
            return;
        }
        if level > 0.12 {
            self.voice_at = time;
        }
        if level > 0.3 {
            if !self.heard {
                self.surprise_at = time;
            }
            self.heard = true;
            self.spoke_at = time;
        }
        let rate = if level > 0.2 { 6.0 } else { 1.5 };
        let speaking = if level > 0.2 { 1.0 } else { 0.0 };
        self.speaking += (speaking - self.speaking) * (1.0 - (-dt * rate).exp());
        let paused = time - self.spoke_at;
        if self.heard
            && paused > HEARD_PAUSE_S
            && paused - dt <= HEARD_PAUSE_S
            && self.gesture.is_none()
        {
            self.gesture(Gesture::Nod);
        }
    }

    /// The expression for the form at `time` (`_expressionAt`).
    fn expression_at(&self, time: f64) -> Look {
        let since = time - self.form_at;
        // Nothing going on for a while: no looking at things, no voice, no new form.
        let idle = time - self.form_at.max(self.look_at).max(self.voice_at) > SLEEPY_S;
        match self.form {
            Form::Listening if time - self.surprise_at < SURPRISE_S => Look::Surprised,
            Form::Listening if idle => Look::Sleepy,
            Form::Thinking => Look::Curious,
            Form::Running => Look::Focused,
            Form::Success if since < SMILE_S => Look::Joy,
            Form::Reply if since < SMILE_S => Look::Happy,
            Form::Reply if idle => Look::Sleepy,
            Form::Confused => Look::Confused,
            Form::Error => Look::Sad,
            _ => Look::Attentive,
        }
    }

    /// Where the eyes look on their own, for the form at `time` (`_target`).
    fn target(&mut self, time: f64) -> (f64, f64) {
        match self.form {
            // Thinking looks where its expression turns the head, swaying a little.
            Form::Thinking => return (0.3 * (time * 1.3).sin(), -0.15),
            // Reading along, line after line: a sweep left to right, then back.
            Form::Searching => {
                return (0.9 * (time * 2.2).sin(), 0.15 + 0.1 * (time * 0.7).sin());
            }
            // Waiting on you: at the buttons below, glancing back now and then.
            Form::Asking => {
                let back = (time * 0.5).sin() > 0.85;
                return if back { (0.0, 0.0) } else { (0.55, 0.55) };
            }
            // Following the work: slowly along, as if watching lines go by.
            Form::Running => return (0.25 * (time * 0.9).sin(), 0.35),
            Form::Error => return (0.15 * (time * 0.8).sin(), 0.1),
            Form::Confused => return (0.12 * (time * 1.6).sin(), 0.0),
            _ => {}
        }
        // Its answer, line by line: along the first, back, along the second.
        if self.reading(time) {
            let at = (time - self.form_at - SMILE_S) / READ_S * 2.0;
            let line = at.floor().min(1.0);
            let along = at - at.floor();
            return (-0.2 + 0.85 * (along / 0.8).min(1.0), 0.18 + 0.22 * line);
        }
        if time >= self.next_glance {
            self.glance = (
                (self.random.next() * 2.0 - 1.0) * 0.8,
                (self.random.next() * 2.0 - 1.0) * 0.5,
            );
            self.next_glance = time + 1.0 + self.random.next() * 2.2;
        }
        self.glance
    }

    /// The box its body takes, at rest in the shape it is turning to, when drawn `size` big: x, y, width, height
    /// (`bounds`).
    pub fn bounds(&self, size: f64) -> (f64, f64, f64, f64) {
        let radius = size * HEAD;
        let outline = &shapes()[self.goal].outline;
        let (mut left, mut right, mut top, mut bottom) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for point in outline.as_chunks::<2>().0 {
            let (x, y) = (radius * point[0], radius * point[1]);
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
        (
            size / 2.0 + left,
            size / 2.0 + top,
            right - left,
            bottom - top,
        )
    }

    /// How it looks now, drawn `size` big with its box's top left at the origin (`paint`).
    pub fn pose(&self, size: f64) -> Pose {
        let radius = size * HEAD;
        let since = self.time - self.form_at;
        let pop = ease_out_back((since / 0.3).min(1.0));
        let (gx, gy, _, _) = self.gaze;
        let e = &self.expression;
        let t = self.time * 2.0 * PI;
        // The expression's turn, plus where it looks, leaning in as you speak, and a slow sway as if it breathed.
        let mut turn = Turn {
            yaw: e.yaw
                + gx * LOOK_TURN.0
                + 2.2 * (t / 11.3 + 0.4).sin()
                + 0.7 * (t / 3.7 + 2.1).sin(),
            pitch: e.pitch - gy * LOOK_TURN.1
                + 1.7 * (t / 9.1 + 1.3).sin()
                + 0.5 * (t / 4.3 + 0.7).sin()
                - 4.0 * self.speaking,
            roll: e.roll + 0.9 * (t / 13.7 + 3.2).sin(),
            split: e.split,
            lift: 0.0,
            squash: 0.0,
        };
        if let Some((gesture, at)) = self.gesture {
            gesture.apply(self.time - at, &mut turn);
        }
        turn.yaw = turn.yaw.clamp(-MAX_TURN.0, MAX_TURN.0);
        turn.pitch = turn.pitch.clamp(-MAX_TURN.1, MAX_TURN.1);

        // Each syllable a little bounce: taller as the voice rises, a breath's sway otherwise.
        let voice = if self.form == Form::Listening {
            self.level
        } else {
            0.0
        };
        let breath = 0.006 * (t / 3.4).sin();
        let stretch = 1.0 + breath + 0.05 * voice - turn.squash;
        let widen = 1.0 - 0.5 * (stretch - 1.0);
        let scale = (0.88 + 0.12 * pop) * (1.0 + 0.03 * voice);

        let outline = std::array::from_fn(|i| {
            (
                radius * self.outline[2 * i],
                radius * self.outline[2 * i + 1],
            )
        });
        let current = self
            .palette
            .parts_of
            .filter(|&of| of == self.goal && !self.palette.parts.is_empty())
            .map(|of| (of, self.palette.parts.clone(), self.parts_in));
        let leaving = self
            .leaving
            .as_ref()
            .and_then(|p| p.parts_of.map(|of| (of, p.parts.clone(), self.parts_out)));
        Pose {
            centre: (
                size / 2.0 + gx * radius * 0.087,
                size / 2.0 + gy * radius * 0.067 - turn.lift * radius * 0.16,
            ),
            scale: (scale * widen, scale * stretch),
            radius,
            outline,
            body: self.shown,
            eye_color: self.shown_eyes,
            glow: self.palette.glow[1],
            dark: self.palette.dark,
            parts: leaving.into_iter().chain(current).collect(),
            eyes: self.eyes(radius, &turn),
        }
    }

    /// The eyes, placed on a ball turned with the head, narrowing as they turn away (`_paintEyes`, `_eye`).
    fn eyes(&self, radius: f64, turn: &Turn) -> [EyePose; 2] {
        let mut forward = [0.0, 0.0, 1.0];
        let mut across = [1.0, 0.0, 0.0];
        let mut up = [0.0, 1.0, 0.0];
        rotate(&mut forward, &mut across, turn.yaw * RAD);
        rotate(&mut up, &mut forward, turn.pitch * RAD);
        rotate(&mut across, &mut up, turn.roll * RAD);
        let ball = radius * EYE_BALL * self.fit.size;
        let (across0, shift) = (radius * self.fit.x, radius * self.fit.y);
        let unit = radius * EYE_UNIT * self.fit.size;
        let since = self.time - self.blink_at;
        std::array::from_fn(|index| {
            let mut at = forward;
            let mut side = across;
            let sign = if index == 1 { 1.0 } else { -1.0 };
            rotate(&mut at, &mut side, turn.split * sign * RAD);
            let eye = self.expression.eyes[index];
            let length = if eye.open < 0.7 {
                2.0 * BLINK_S
            } else {
                BLINK_S
            };
            let mut lid = 1.0;
            if since >= 0.0 && since < length {
                let at = since / length;
                lid = if at < BLINK_CLOSING {
                    1.0 - at / BLINK_CLOSING
                } else {
                    (at - BLINK_CLOSING) / (1.0 - BLINK_CLOSING)
                };
            }
            let listening = if self.form == Form::Listening {
                1.0 + 0.28 * self.level
            } else {
                1.0
            };
            let angle = side[1].atan2(side[0]);
            let across1 = side[0].hypot(side[1]);
            let up1 = (-angle.sin() * up[0] + angle.cos() * up[1]).abs();
            EyePose {
                centre: (at[0] * ball + across0, at[1] * ball + shift),
                roll: angle * EYE_ROLL,
                scale: (
                    1.0 - FORESHORTEN * (1.0 - across1),
                    1.0 - FORESHORTEN * (1.0 - up1),
                ),
                tilt: eye.tilt * RAD,
                w: unit * eye.w,
                h: unit * eye.h * listening * (0.08 + 0.92 * lid),
                open: eye.open.clamp(0.12, 1.0),
                curve: eye.curve,
                lid,
            }
        })
    }
}

/// The bot at a moment, ready to draw: everything is in pixels of a drawing `size` big, the body's points and the
/// eyes round the body's centre (`centre`, from the box's top left), drawn scaled by `scale` there.
#[derive(Debug, Clone)]
pub struct Pose {
    pub centre: (f64, f64),
    pub scale: (f64, f64),
    pub radius: f64,
    pub outline: [(f64, f64); SAMPLES],
    pub body: Shades,
    pub eye_color: [f64; 3],
    /// The glow's middle colour, caught along its bottom edge and its rim.
    pub glow: [f64; 3],
    pub dark: bool,
    /// Natural's parts to paint: the shape they belong to, their shades, how opaque (one going, one coming).
    pub parts: Vec<(usize, Vec<Shades>, f64)>,
    pub eyes: [EyePose; 2],
}

/// One eye as drawn (`_eye`): at `centre`, turned by `roll`, narrowed by `scale`, then tilted by `tilt`; `w` by
/// `h`, its upper lid down to `open`, a capsule turning into a smiling arc as `curve` goes to 1; `lid` is the
/// blink (1 open).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EyePose {
    pub centre: (f64, f64),
    pub roll: f64,
    pub scale: (f64, f64),
    pub tilt: f64,
    pub w: f64,
    pub h: f64,
    pub open: f64,
    pub curve: f64,
    pub lid: f64,
}

/// A small copy of the bot that holds still (botIcon.js's BotIcon): for alerts and the conversation's faces. It
/// moves only for a moment when told to, so it costs no frames otherwise.
#[derive(Debug, Clone)]
pub struct Icon {
    pub bot: Bot,
    /// Where its eyes turn: a random glance, picked while it is alive.
    glance: (f64, f64),
    /// A gesture or blink playing: the bot's time it began at, and how long it lasts (s).
    playing: Option<(f64, f64)>,
}

/// How long a gesture plays, and how long it settles into a new pose (GESTURE_MS, SETTLE_S); while at work it
/// blinks and glances this often (ALIVE_MS).
pub const GESTURE_S: f64 = 0.75;
const SETTLE_S: f64 = 0.7;
pub const ALIVE_MS: u32 = 2600;

impl Icon {
    pub fn new(shape: &str, palette: Palette) -> Self {
        let mut bot = Bot::new(shape, palette);
        bot.hold_eyes();
        let mut icon = Self {
            bot,
            glance: (0.12, 0.06),
            playing: None,
        };
        icon.settle();
        icon
    }

    /// Another look, settled into at once.
    pub fn set_look(&mut self, shape: &str, palette: Palette) {
        self.bot.set_palette(palette);
        self.bot.set_shape(shape);
        self.settle();
    }

    /// Another form (success, error, asking…), settled into at once.
    pub fn set_form(&mut self, form: Form) {
        self.bot.set_form(form);
        self.settle();
    }

    /// Runs its own clock on, without drawing, until the new shape and expression have taken over (`_settle`).
    fn settle(&mut self) {
        let from = self.bot.time;
        let mut t = 1.0 / 30.0;
        while t <= SETTLE_S {
            self.bot.step(from + t, Some(self.glance), 0.0);
            t += 1.0 / 30.0;
        }
    }

    /// Plays `gesture` once (or, with none, a blink and a new glance as it does while alive), for `seconds`.
    pub fn play(&mut self, gesture: Option<Gesture>, seconds: f64) {
        match gesture {
            Some(gesture) => self.bot.gesture(gesture),
            None => {
                self.glance = (
                    self.bot.random.next() * 1.2 - 0.6,
                    self.bot.random.next() * 0.6 - 0.2,
                );
                self.bot.blink();
            }
        }
        self.playing = Some((self.bot.time, seconds));
    }

    /// Moves it `elapsed` seconds into what plays; whether it still plays (else it holds still, drawn no more).
    pub fn tick(&mut self, elapsed: f64) -> bool {
        let Some((from, seconds)) = self.playing else {
            return false;
        };
        let elapsed = elapsed.min(seconds);
        self.bot.step(from + elapsed, Some(self.glance), 0.0);
        if elapsed >= seconds {
            self.playing = None;
        }
        self.playing.is_some()
    }

    /// Whether a gesture or glance is playing.
    pub fn playing(&self) -> bool {
        self.playing.is_some()
    }
}

/// The corner badge an icon may carry (`_paintBadge`): a disc in its colour with a glyph.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Badge {
    pub color: [f64; 3],
    pub glyph: Glyph,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Bang,
    Check,
    Cross,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_is_there_in_gnome_s_order() {
        let ids: Vec<&str> = shapes().iter().map(|s| s.id.as_str()).collect();
        let round = [
            "circle", "pebble", "squircle", "capsule", "cloud", "hexagon", "drop", "ghost",
        ];
        assert_eq!(&ids[..8], round);
        assert_eq!(&ids[8..], MASCOT_IDS);
        for shape in shapes() {
            assert_eq!(shape.outline.len(), 2 * SAMPLES, "{}", shape.id);
            assert!(shape.outline.iter().all(|v| v.is_finite()), "{}", shape.id);
        }
        // The objects as botMascots.js has them, read from the file itself.
        let cat = shape("cat");
        assert_eq!(cat.label, "Cat");
        assert_eq!(
            cat.eyes,
            Fit {
                x: -0.084,
                y: -0.153,
                size: 0.71
            }
        );
        assert_eq!(cat.outline[..2], [0.795, -0.016]);
        let natural = cat.natural.as_ref().unwrap();
        assert_eq!(to_hex(natural.face), "#f4a650");
        assert_eq!(natural.parts.len(), 3);
        assert_eq!(shape("witch-hat").label, "Witch hat");
        assert_eq!(shape("star").natural.as_ref().unwrap().parts.len(), 0);
        assert_eq!(shape("no-such").id, "circle");
    }

    #[test]
    fn round_shapes_reach_their_peak() {
        let peak = |id: &str| {
            shape(id)
                .outline
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| p[0].hypot(p[1]))
                .fold(0.0, f64::max)
        };
        assert!((peak("circle") - 1.0).abs() < 1e-9);
        assert!((peak("squircle") - 1.1).abs() < 1e-9);
        assert!((peak("ghost") - 1.04).abs() < 1e-9);
        // The circle's first point is at its right, then clockwise (down on screen).
        let circle = &shape("circle").outline;
        assert!((circle[0] - 1.0).abs() < 1e-9 && circle[1].abs() < 1e-9);
        assert!(circle[3] > 0.0);
    }

    #[test]
    fn palettes_are_gnome_s() {
        let cloud = palette_for("cloud", "match", "circle");
        assert_eq!(cloud.glow, CLASSIC_GLOW);
        assert!(!cloud.dark);
        // White's shade is a cool grey; its eyes dark.
        assert_eq!(cloud.body.shade, [0.74, 0.76, 0.84]);
        assert_eq!(cloud.eyes, [0.07, 0.07, 0.09]);
        let ink = palette_for("ink", "match", "circle");
        assert!(ink.dark);
        assert_eq!(ink.eyes, [0.96, 0.96, 0.98]);
        assert_eq!(to_hex(ink.glow[0]), "#7f8cff");
        assert_eq!(palette_for("ink", "classic", "circle").glow, CLASSIC_GLOW);
        // A colour of the user's own glows round its hue; a grey round nothing, so Classic.
        let own = palette_for("#ff0000", "match", "circle");
        assert_eq!(to_hex(own.body.base), "#ff0000");
        assert_ne!(own.glow, CLASSIC_GLOW);
        assert_eq!(palette_for("#808080", "match", "circle").glow, CLASSIC_GLOW);
        // Natural: an object's own colours; a round shape is Cloud.
        let cat = palette_for(NATURAL, "match", "cat");
        assert_eq!(to_hex(cat.body.base), "#f4a650");
        assert_eq!(cat.parts.len(), 3);
        assert_eq!(
            cat.parts_of,
            Some(shapes().iter().position(|s| s.id == "cat").unwrap())
        );
        let round = palette_for(NATURAL, "match", "circle");
        assert_eq!(to_hex(round.body.base), "#f5f5f8");
        assert!(round.parts.is_empty() && round.parts_of.is_none());
        // Anything unknown is Cloud.
        assert_eq!(
            to_hex(palette_for("teal-ish", "x", "circle").body.base),
            "#f5f5f8"
        );
    }

    #[test]
    fn a_hop_lifts_and_lands() {
        let mut bot = Bot::new("circle", palette_for("cloud", "match", "circle"));
        bot.set_form(Form::Success);
        let mut highest = 0.0f64;
        let mut t = 0.0;
        while t < 0.7 {
            bot.step(t, None, 0.0);
            let lifted = 50.0 - bot.pose(100.0).centre.1;
            highest = highest.max(lifted);
            t += 1.0 / 60.0;
        }
        // Lifted by up to 0.16 of its radius, within the room drawn round it.
        assert!(highest > 0.0 && highest <= 100.0 * HEAD * 0.16 + 100.0 * HEAD * 0.067 + 1e-6);
        assert!(highest < 100.0 * ROOM + 100.0 * HEAD * 0.067);
        bot.step(1.0, None, 0.0);
        assert!(!bot.busy() || bot.time - bot.blink_at < 2.0 * BLINK_S);
    }

    #[test]
    fn shapes_morph_into_each_other() {
        let mut bot = Bot::new("circle", palette_for("cloud", "match", "circle"));
        bot.set_shape("cat");
        for frame in 1..=120 {
            bot.step(f64::from(frame) / 60.0, None, 0.0);
        }
        assert_eq!(bot.fit, shape("cat").eyes);
        assert_eq!(bot.outline, shape("cat").outline);
        // Natural's parts fade in once the shape is there.
        bot.set_palette(palette_for(NATURAL, "match", "cat"));
        assert_eq!(bot.pose(36.0).parts[0].2, 0.0);
        for frame in 121..=200 {
            bot.step(f64::from(frame) / 60.0, None, 0.0);
        }
        assert_eq!(bot.pose(36.0).parts[0].2, 1.0);
        // Another colour: they fade out.
        bot.set_palette(palette_for("sky", "match", "cat"));
        let pose = bot.pose(36.0);
        assert_eq!(pose.parts.len(), 1);
        assert_eq!(pose.parts[0].2, 1.0);
    }

    #[test]
    fn eyes_blink_and_smile() {
        let mut bot = Bot::new("circle", palette_for("cloud", "match", "circle"));
        bot.hold_eyes();
        bot.step(0.5, Some((0.0, 0.0)), 0.0);
        let open = bot.pose(36.0).eyes[0].h;
        bot.blink();
        bot.step(0.5 + BLINK_S * BLINK_CLOSING, Some((0.0, 0.0)), 0.0);
        assert!(bot.pose(36.0).eyes[0].h < open * 0.2);
        bot.set_form(Form::Reply);
        for frame in 0..60 {
            bot.step(1.0 + f64::from(frame) / 60.0, None, 0.0);
        }
        assert!(bot.pose(36.0).eyes[0].curve > 0.9);
    }

    #[test]
    fn a_still_icon_plays_and_stops() {
        let mut icon = Icon::new("drop", palette_for("mint", "match", "drop"));
        assert!(!icon.playing());
        icon.play(Some(Gesture::Shake), GESTURE_S);
        assert!(icon.tick(0.3));
        assert!(!icon.tick(1.0));
        assert!(!icon.playing());
    }

    #[test]
    fn javascript_literals_read_as_json() {
        let json = js_to_json("{a: {b: 'x', 'c-d': [1, 2,],}, // note\n e: -0.5,}");
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["a"]["b"], "x");
        assert_eq!(value["a"]["c-d"][1], 2);
        assert_eq!(value["e"], -0.5);
    }
}
