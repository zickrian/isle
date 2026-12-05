// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The 'aura' light along the island's edges (gnome-extension/src/glow.js's `paintRim`, which GNOME draws in Cairo
//! for Settings and in a shader on the island), drawn by Direct2D on a layer of its own over the island's shape.
//! GNOME draws it under the alert, so a button is never tinted by it: here it is drawn round the buttons, and
//! shows through one only as much as that button lets it (a frosted one on glass).

use std::mem::ManuallyDrop;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_FILL_MODE_ALTERNATE, D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_PRIMITIVE_BLEND_ADD,
    D2D1_PRIMITIVE_BLEND_SOURCE_OVER, D2D1_ROUNDED_RECT, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
    ID2D1Brush, ID2D1DeviceContext5, ID2D1Geometry, ID2D1LinearGradientBrush, ID2D1RenderTarget,
};
use windows::core::{Interface, Result};
use windows_numerics::{Matrix3x2, Vector2};

use super::decision::Holes;
use crate::aura::{self, Motion, RISE_AT_KNEE, RISE_KNEE};

/// The island's body the light rises along, in pixels: its sides from `top` (the screen's top, or a pill's), its
/// bottom, and the bottom corners' radius.
#[derive(Debug, Clone, Copy)]
pub struct Body {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
    pub radius: f64,
}

/// Draws the light of `colors` along `body`, inside `shape`, round `holes`, at `opacity`.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    context: &ID2D1DeviceContext5,
    shape: &ID2D1Geometry,
    body: Body,
    colors: &[[f64; 3]],
    motion: Motion,
    strength: f64,
    glass: bool,
    scale: f64,
    holes: &Holes,
    opacity: f64,
) -> Result<()> {
    if opacity <= 0.0 || strength <= 0.0 || body.bottom <= body.top {
        return Ok(());
    }
    let rim = aura::rim(body.bottom, body.top, motion, strength, scale, glass);
    let factory = unsafe { context.GetFactory()? };
    // The light's path: up both sides and along the bottom, round its corners.
    let sides = unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        let r = body.radius.max(0.0).min((body.right - body.left) / 2.0);
        let point = |x: f64, y: f64| Vector2 {
            x: x as f32,
            y: y as f32,
        };
        let arc = |x: f64, y: f64| D2D1_ARC_SEGMENT {
            point: point(x, y),
            size: D2D_SIZE_F {
                width: r as f32,
                height: r as f32,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        sink.BeginFigure(point(body.left, body.top), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddLine(point(body.left, body.bottom - r));
        sink.AddArc(&arc(body.left + r, body.bottom));
        sink.AddLine(point(body.right - r, body.bottom));
        sink.AddArc(&arc(body.right, body.bottom - r));
        sink.AddLine(point(body.right, body.top));
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;
        path
    };
    let flows: Vec<ID2D1LinearGradientBrush> = rim
        .flows
        .iter()
        .map(|flow| {
            let stops: Vec<D2D1_GRADIENT_STOP> = aura::stops(colors, flow, rim.work, glass)
                .into_iter()
                .map(|(position, [r, g, b, a])| D2D1_GRADIENT_STOP {
                    position: position as f32,
                    color: color(r, g, b, a),
                })
                .collect();
            gradient(context, &stops, (body.left, 0.0), (body.right, 0.0))
        })
        .collect::<Result<_>>()?;
    // Rising from the bottom: gone by the top of the sides.
    let rising = gradient(
        context,
        &[
            stop(0.0, 0.0),
            stop(RISE_KNEE as f32, RISE_AT_KNEE as f32),
            stop(1.0, 1.0),
        ],
        (0.0, body.top),
        (0.0, body.bottom),
    )?;
    let light = || unsafe {
        context.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
        // Faint strokes, each narrower, so the edge glows softly inwards.
        for i in 0..rim.steps {
            let width = rim.stroke * (1.0 - i as f64 / rim.steps as f64);
            context.DrawGeometry(&sides, &flows[0], width as f32, None);
        }
        // A haze along the bottom, deeper as it swells, with its two brighter streaks: strips of the flow, each as
        // bright as the haze is there (two pixels each: soft light needs no finer).
        let strip = (2.0 * scale).max(1.0);
        let mut y = body.bottom - rim.rise;
        while y < body.bottom {
            let next = (y + strip).min(body.bottom);
            let share = ((y + next) / 2.0 - (body.bottom - rim.rise)) / rim.rise.max(1.0);
            flows[1].SetOpacity(share.clamp(0.0, 1.0) as f32);
            context.FillRectangle(
                &D2D_RECT_F {
                    left: (body.left - rim.stroke) as f32,
                    top: y as f32,
                    right: (body.right + rim.stroke) as f32,
                    bottom: next as f32,
                },
                &flows[1],
            );
            y = next;
        }
        // A crisp line of light at the very edge.
        context.DrawGeometry(&sides, &flows[2], rim.line as f32, None);
        context.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
    };
    // In the shape, round the buttons; through each as much as it lets the light through.
    let mut parts: Vec<Option<ID2D1Geometry>> = vec![Some(shape.clone())];
    let mut through = Vec::new();
    for &(rect, open) in holes {
        let hole: ID2D1Geometry = unsafe {
            factory
                .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: rect.x as f32,
                        top: rect.y as f32,
                        right: rect.right() as f32,
                        bottom: rect.bottom() as f32,
                    },
                    radiusX: (rect.h / 2.0) as f32,
                    radiusY: (rect.h / 2.0) as f32,
                })?
                .cast()?
        };
        if open > 0.0 {
            through.push((hole.clone(), open));
        }
        parts.push(Some(hole));
    }
    let around: ID2D1Geometry = unsafe {
        factory
            .CreateGeometryGroup(D2D1_FILL_MODE_ALTERNATE, &parts)?
            .cast()?
    };
    let rising: ID2D1Brush = rising.cast()?;
    layer(context, &around, &rising, opacity, light);
    for (hole, open) in through {
        layer(context, &hole, &rising, opacity * open, light);
    }
    Ok(())
}

/// Draws `draw` on a layer within `mask`, faded by `rising` and `opacity`.
fn layer(
    context: &ID2D1DeviceContext5,
    mask: &ID2D1Geometry,
    rising: &ID2D1Brush,
    opacity: f64,
    draw: impl Fn(),
) {
    let mut parameters = D2D1_LAYER_PARAMETERS1 {
        contentBounds: D2D_RECT_F {
            left: -1e6,
            top: -1e6,
            right: 1e6,
            bottom: 1e6,
        },
        geometricMask: ManuallyDrop::new(Some(mask.clone())),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: opacity.clamp(0.0, 1.0) as f32,
        opacityBrush: ManuallyDrop::new(Some(rising.clone())),
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
    };
    unsafe {
        context.PushLayer(&parameters, None);
        // Direct2D holds its own references while the layer is pushed.
        ManuallyDrop::drop(&mut parameters.geometricMask);
        ManuallyDrop::drop(&mut parameters.opacityBrush);
    }
    draw();
    unsafe { context.PopLayer() };
}

fn color(r: f64, g: f64, b: f64, a: f64) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32,
        g: g as f32,
        b: b as f32,
        a: a as f32,
    }
}

/// A stop of black at `alpha`: a mask's.
fn stop(position: f32, alpha: f32) -> D2D1_GRADIENT_STOP {
    D2D1_GRADIENT_STOP {
        position,
        color: D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: alpha,
        },
    }
}

/// A linear gradient of `stops` from `from` to `to`.
fn gradient(
    context: &ID2D1DeviceContext5,
    stops: &[D2D1_GRADIENT_STOP],
    from: (f64, f64),
    to: (f64, f64),
) -> Result<ID2D1LinearGradientBrush> {
    unsafe {
        let target: ID2D1RenderTarget = context.cast()?;
        let collection =
            target.CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        context.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    x: from.0 as f32,
                    y: from.1 as f32,
                },
                endPoint: Vector2 {
                    x: to.0 as f32,
                    y: to.1 as f32,
                },
            },
            None,
            &collection,
        )
    }
}
