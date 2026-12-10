// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The island's 'aura' light, as gnome-extension/src/glow.js's `paintRim` draws it: light rising from the island's
//! edge, brightest along the bottom and gone by the top of the sides, its colours flowing round, with two brighter
//! streaks passing each other. GNOME draws it with a shader on the island and with Cairo in Settings; here Direct2D
//! draws the Cairo version, the island's shape keeping it inside.

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_PRIMITIVE_BLEND_ADD,
    D2D1_PRIMITIVE_BLEND_SOURCE_OVER, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, ID2D1Brush,
    ID2D1DeviceContext5, ID2D1LinearGradientBrush, ID2D1PathGeometry, ID2D1RenderTarget,
};
use windows::core::{Interface, Result};
use windows_numerics::{Matrix3x2, Vector2};

/// Stops in each flowing gradient (STOPS), and how fast the colours flow round (FLOW_SPEED, widths a second).
const STOPS: usize = 24;
const FLOW_SPEED: f64 = 0.12;
/// Where the rising mask bends (RISE_KNEE).
const RISE_KNEE: f32 = 0.55;

/// The box the light rises in, in pixels: its sides, its top (below a pill's gap), its bottom corners' radius, and
/// its bottom.
pub struct Box {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub radius: f64,
    pub height: f64,
}

/// One flow of colour: its time, its alpha, and the time its streaks are at (none for the faint strokes).
struct Flow {
    time: f64,
    alpha: f64,
    streaks: Option<f64>,
}

/// Paints the light in `colors` at `time` (s) and `level` (0..1, how swollen), `bloom` (0..1) of a burst up through
/// the shape, faded to `strength`; `glass` keeps it
/// to the edge, as on GNOME's glass; `scale` is the display's.
#[allow(clippy::too_many_arguments)]
pub fn paint(
    context: &ID2D1DeviceContext5,
    shape: &Box,
    colors: &[[f64; 3]; 3],
    (time, level, bloom): (f64, f64, f64),
    strength: f64,
    glass: bool,
    scale: f64,
) -> Result<()> {
    if strength <= 0.0 || shape.right <= shape.left || shape.height <= shape.top {
        return Ok(());
    }
    // On glass the light keeps to the edge: a haze a touch fuller, a brighter rim, finer steps, and each colour lit
    // by its own lightness so stacked light never burns to white (`rim`).
    let (mist, bright, steps) = if glass { (1.05, 1.3, 6) } else { (1.0, 1.0, 3) };
    let reach = (shape.height - shape.top).max(0.0);
    let rest = (52.0 * scale).min(reach * 0.5) * (0.75 + 0.5 * level);
    let (wider, rise, fuller, brighter) = crate::aura::bloomed(bloom, reach, rest);
    let stroke = (22.0 + 16.0 * level) * scale * wider;
    let line = 2.5 * scale;
    let flows = [
        Flow {
            time,
            alpha: (0.1 + 0.08 * level) * strength * 3.0 / f64::from(steps),
            streaks: None,
        },
        Flow {
            time: time * 0.8 + 2.0,
            alpha: ((0.32 + 0.24 * level) * fuller * strength * mist).min(1.0),
            streaks: Some(time),
        },
        Flow {
            time: time * 1.4,
            alpha: ((0.46 + 0.3 * level + brighter) * strength * bright).min(1.0),
            streaks: Some(time + 3.0),
        },
    ];
    unsafe {
        let sides = sides(context, shape)?;
        let rising = vertical(
            context,
            shape.top,
            shape.height,
            &[
                (0.0, 0.0),
                (RISE_KNEE, crate::aura::knee(bloom) as f32),
                (1.0, 1.0),
            ],
        )?;
        let rising: ID2D1Brush = rising.cast()?;
        // Rising from the bottom: gone by the top of the sides.
        let mut parameters = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F {
                left: -1e6,
                top: -1e6,
                right: 1e6,
                bottom: 1e6,
            },
            geometricMask: std::mem::ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(Some(rising)),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        context.PushLayer(&parameters, None);
        // Direct2D holds its own references while the layer is pushed: these are let go, or each frame would
        // keep one more alive.
        std::mem::ManuallyDrop::drop(&mut parameters.geometricMask);
        std::mem::ManuallyDrop::drop(&mut parameters.opacityBrush);
        // Light adds up, as Cairo's ADD.
        context.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
        // Faint strokes, each narrower, so the edge glows softly inwards.
        let faint = flow(context, colors, shape, &flows[0], glass)?;
        for i in 0..steps {
            let width = stroke * (1.0 - f64::from(i) / f64::from(steps));
            context.DrawGeometry(&sides, &faint, width as f32, None);
        }
        // A haze along the bottom, deeper as it swells, with two brighter streaks passing each other: drawn a
        // pixel's band at a time, each as bright as it is low.
        let haze = flow(context, colors, shape, &flows[1], glass)?;
        let band = scale.max(1.0);
        let mut y = shape.height - rise;
        while y < shape.height && rise > 0.0 {
            let t = ((y + band / 2.0 - (shape.height - rise)) / rise).clamp(0.0, 1.0);
            haze.SetOpacity(t as f32);
            context.FillRectangle(
                &D2D_RECT_F {
                    left: shape.left as f32,
                    top: y as f32,
                    right: shape.right as f32,
                    bottom: (y + band).min(shape.height) as f32,
                },
                &haze,
            );
            y += band;
        }
        // A crisp line of light at the very edge.
        let crisp = flow(context, colors, shape, &flows[2], glass)?;
        context.DrawGeometry(&sides, &crisp, line as f32, None);
        context.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
        context.PopLayer();
    }
    Ok(())
}

/// The light's path: up both sides and along the bottom, round its corners (`traceSides`).
fn sides(context: &ID2D1DeviceContext5, shape: &Box) -> Result<ID2D1PathGeometry> {
    let point = |x: f64, y: f64| Vector2 {
        x: x as f32,
        y: y as f32,
    };
    let r = shape
        .radius
        .max(0.0)
        .min((shape.right - shape.left) / 2.0)
        .min(shape.height - shape.top);
    let arc = |x: f64, y: f64| D2D1_ARC_SEGMENT {
        point: point(x, y),
        size: windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F {
            width: r as f32,
            height: r as f32,
        },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
        arcSize: D2D1_ARC_SIZE_SMALL,
    };
    unsafe {
        let path = context.GetFactory()?.CreatePathGeometry()?;
        let sink = path.Open()?;
        sink.BeginFigure(point(shape.left, shape.top), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddLine(point(shape.left, shape.height - r));
        sink.AddArc(&arc(shape.left + r, shape.height));
        sink.AddLine(point(shape.right - r, shape.height));
        sink.AddArc(&arc(shape.right, shape.height - r));
        sink.AddLine(point(shape.right, shape.top));
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;
        Ok(path)
    }
}

/// A brush of black from `top` to `bottom` whose alpha goes through `stops` (position, alpha): a mask.
fn vertical(
    context: &ID2D1DeviceContext5,
    top: f64,
    bottom: f64,
    stops: &[(f32, f32)],
) -> Result<ID2D1LinearGradientBrush> {
    let stops: Vec<D2D1_GRADIENT_STOP> = stops
        .iter()
        .map(|&(position, alpha)| D2D1_GRADIENT_STOP {
            position,
            color: D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: alpha,
            },
        })
        .collect();
    unsafe {
        let target: ID2D1RenderTarget = context.cast()?;
        let collection =
            target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        context.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    x: 0.0,
                    y: top as f32,
                },
                endPoint: Vector2 {
                    x: 0.0,
                    y: bottom as f32,
                },
            },
            None,
            &collection,
        )
    }
}

/// Where the two streaks are at `time` (s), as shares of the width: one going right, one left (`streakAt`).
fn streak_at(time: f64) -> (f64, f64) {
    (
        (time * 0.11).rem_euclid(1.0),
        1.0 - (time * 0.075 + 0.4).rem_euclid(1.0),
    )
}

/// A soft bump of brightness `width` wide centred on `at`, wrapping round (`bump`).
fn bump(x: f64, at: f64, width: f64) -> f64 {
    let d = (((x - at) % 1.0 + 1.5) % 1.0 - 0.5).abs();
    (-(d * d) / (2.0 * width * width)).exp()
}

/// How strongly a colour lights: blues as they are, lighter ones (yellow, green) less (`weight`).
fn weight([r, g, b]: [f64; 3]) -> f64 {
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

/// A left-to-right gradient of `colors`, flowing with its time; its streaks two brighter places going opposite
/// ways; on glass each colour dimmed by its lightness (`flow`).
fn flow(
    context: &ID2D1DeviceContext5,
    colors: &[[f64; 3]; 3],
    shape: &Box,
    flow: &Flow,
    balanced: bool,
) -> Result<ID2D1LinearGradientBrush> {
    let count = colors.len();
    let weights = colors.map(|color| if balanced { weight(color) } else { 1.0 });
    let (a, b) = flow.streaks.map(streak_at).unwrap_or((0.0, 0.0));
    let stops: Vec<D2D1_GRADIENT_STOP> = (0..=STOPS)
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
                Some(_) => 0.62 + 0.55 * bump(x, a, 0.09) + 0.4 * bump(x, b, 0.13),
            };
            let channel = |k: usize| (from[k] + (to[k] - from[k]) * mix) as f32;
            D2D1_GRADIENT_STOP {
                position: x as f32,
                color: D2D1_COLOR_F {
                    r: channel(0),
                    g: channel(1),
                    b: channel(2),
                    a: (flow.alpha * swell * balance).min(1.0) as f32,
                },
            }
        })
        .collect();
    unsafe {
        let target: ID2D1RenderTarget = context.cast()?;
        let collection =
            target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        context.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    x: shape.left as f32,
                    y: 0.0,
                },
                endPoint: Vector2 {
                    x: shape.right as f32,
                    y: 0.0,
                },
            },
            None,
            &collection,
        )
    }
}
