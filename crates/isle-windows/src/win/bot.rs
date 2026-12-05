// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The assistant's character drawn with Direct2D, stroke for stroke as GNOME's Cairo draws it (bot.js `paint`,
//! `_paintBody`, `_paintParts`, `_eye`; botIcon.js `_paint`, `_paintBadge`): a soft body lit from the top left,
//! shaded round the far side, its own colours' parts over it, the island's glow caught along its bottom, a glint,
//! a rim of light, and two eyes on a turning head.
//!
//! It is drawn straight onto the island, never into a box of its own, so a hop or a shake is never cut off at its
//! box (what botIcon.js's ROOM grows its box for on GNOME). Each frame's gradients are kept by their colours, so a
//! bot at rest makes no new ones: only its outline is traced again.

use std::cell::RefCell;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_FILL_MODE_WINDING, D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL,
    D2D1_BRUSH_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES1, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    ID2D1DeviceContext5, ID2D1Factory1, ID2D1Geometry, ID2D1GradientStopCollection,
    ID2D1PathGeometry, ID2D1RenderTarget, ID2D1StrokeStyle1,
};
use windows::core::{Interface, Result};
use windows_numerics::{Matrix3x2, Vector2};

use super::pages::{Cx, Rect};
use crate::bot::{Badge, Bot, EyePose, Glyph, Icon, Pose, SAMPLES, Shades, shapes};

/// Gradients kept between frames, by their stops; past this many the oldest goes.
const KEPT: usize = 24;

/// What drawing the bot keeps between frames: gradients by their stops, the round-capped stroke, and the last
/// body outline traced (by its points), so a bot at rest traces nothing anew.
#[derive(Default)]
struct Kept {
    gradients: Vec<([u32; 12], ID2D1GradientStopCollection)>,
    round: Option<ID2D1StrokeStyle1>,
    outline: Option<(Vec<u32>, ID2D1PathGeometry)>,
}

thread_local! {
    static KEPT_FOR: RefCell<Kept> = RefCell::default();
}

/// The island's device was lost: what was kept for it goes, made again on the new one as the bot is drawn.
/// `Island::forget_device` calls it.
pub fn forget_device() {
    KEPT_FOR.with(|kept| *kept.borrow_mut() = Kept::default());
}

/// Draws `bot` `rect.w` pixels square with its box's top left at `rect`'s, faded with the page.
pub fn draw(cx: &Cx, rect: Rect, bot: &Bot) {
    let pose = bot.pose(rect.w);
    faded(cx, || {
        let _ = paint(
            cx.context,
            &pose,
            Matrix3x2::translation(rect.x as f32, rect.y as f32),
        );
    });
}

/// Draws a still copy (`Icon`) `rect.w` pixels square at `rect`: with `body` (pixels) its body that big against the
/// box's right end, as botIcon.js does for the conversation's faces and alerts; then its `badge` on its top left
/// corner, ringed in `ring` (the island's colour, so it stands off the body).
pub fn draw_icon(
    cx: &Cx,
    rect: Rect,
    icon: &Icon,
    body: Option<f64>,
    badge: Option<(Badge, [f64; 3])>,
) {
    let size = rect.w;
    let bot = &icon.bot;
    let mut place = Matrix3x2::translation(rect.x as f32, rect.y as f32);
    if let Some(body) = body {
        // Its body's box scaled to `body`, against the end and centred, on whole pixels so its edges stay sharp.
        let (x, y, width, height) = bot.bounds(size);
        let scale = body / width.max(height).max(1e-6);
        place = Matrix3x2::translation(-x as f32, -y as f32)
            * Matrix3x2::scale(scale as f32, scale as f32)
            * Matrix3x2::translation(
                (size - width * scale) as f32,
                ((size - height * scale) / 2.0).round() as f32,
            )
            * place;
    }
    let pose = bot.pose(size);
    faded(cx, || {
        let _ = paint(cx.context, &pose, place);
        if let Some((badge, ring)) = badge {
            let _ = paint_badge(cx.context, place, size, cx.scale, badge, ring);
        }
    });
}

/// `draw` within a layer at the page's fade, unless it is fully shown.
fn faded(cx: &Cx, draw: impl FnOnce()) {
    if cx.alpha >= 0.999 {
        draw();
        return;
    }
    if cx.alpha <= 0.001 {
        return;
    }
    unsafe {
        cx.context.PushLayer(
            &D2D1_LAYER_PARAMETERS1 {
                contentBounds: infinite(),
                geometricMask: std::mem::ManuallyDrop::new(None),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: cx.alpha as f32,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            },
            None,
        );
    }
    draw();
    unsafe { cx.context.PopLayer() };
}

fn infinite() -> D2D_RECT_F {
    D2D_RECT_F {
        left: -1e6,
        top: -1e6,
        right: 1e6,
        bottom: 1e6,
    }
}

fn point(x: f64, y: f64) -> Vector2 {
    Vector2 {
        x: x as f32,
        y: y as f32,
    }
}

fn rgba([r, g, b]: [f64; 3], a: f64) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32,
        g: g as f32,
        b: b as f32,
        a: a as f32,
    }
}

/// A rotation by `angle` radians, as Cairo's `rotate` (x towards y).
fn rotation(angle: f64) -> Matrix3x2 {
    let (s, c) = (angle.sin() as f32, angle.cos() as f32);
    Matrix3x2 {
        m11: c,
        m12: s,
        m21: -s,
        m22: c,
        m31: 0.0,
        m32: 0.0,
    }
}

/// Paints `pose` with `place` taking its box's top left to where it goes on the island (`Bot.paint`).
fn paint(context: &ID2D1DeviceContext5, pose: &Pose, place: Matrix3x2) -> Result<()> {
    unsafe {
        let mut before = Matrix3x2::default();
        context.GetTransform(&mut before);
        let body = Matrix3x2::scale(pose.scale.0 as f32, pose.scale.1 as f32)
            * Matrix3x2::translation(pose.centre.0 as f32, pose.centre.1 as f32)
            * place
            * before;
        context.SetTransform(&body);
        let drawn = paint_body(context, pose).and_then(|()| {
            for eye in &pose.eyes {
                paint_eye(context, body, eye, pose.eye_color)?;
            }
            Ok(())
        });
        context.SetTransform(&before);
        drawn
    }
}

/// The body's outline, a smooth curve through its points (`_trace`), kept while its points stay the same.
fn outline(context: &ID2D1DeviceContext5, points: &[(f64, f64); SAMPLES]) -> Result<ID2D1Geometry> {
    let key: Vec<u32> = points
        .iter()
        .flat_map(|&(x, y)| [(x as f32).to_bits(), (y as f32).to_bits()])
        .collect();
    if let Some(kept) = KEPT_FOR.with(|k| {
        k.borrow()
            .outline
            .as_ref()
            .filter(|(at, _)| *at == key)
            .map(|(_, g)| g.clone())
    }) {
        return kept.cast();
    }
    let path = unsafe {
        let factory = context.GetFactory()?;
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        sink.SetFillMode(D2D1_FILL_MODE_WINDING);
        let p = |i: usize| points[i % SAMPLES];
        sink.BeginFigure(point(p(0).0, p(0).1), D2D1_FIGURE_BEGIN_FILLED);
        for i in 0..SAMPLES {
            let (a, b, c, d) = (p(i + SAMPLES - 1), p(i), p(i + 1), p(i + 2));
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: point(b.0 + (c.0 - a.0) / 6.0, b.1 + (c.1 - a.1) / 6.0),
                point2: point(c.0 - (d.0 - b.0) / 6.0, c.1 - (d.1 - b.1) / 6.0),
                point3: point(c.0, c.1),
            });
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        path
    };
    KEPT_FOR.with(|k| k.borrow_mut().outline = Some((key, path.clone())));
    path.cast()
}

/// The gradient through `stops` (offset, colour, alpha), kept for the next frame.
fn gradient(
    context: &ID2D1DeviceContext5,
    stops: &[(f64, [f64; 3], f64)],
) -> Result<ID2D1GradientStopCollection> {
    let mut key = [0u32; 12];
    for (i, (offset, [r, g, b], a)) in stops.iter().enumerate().take(3) {
        let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        key[4 * i] = byte(*offset) << 24 | byte(*r) << 16 | byte(*g) << 8 | byte(*b);
        key[4 * i + 1] = byte(*a);
        key[4 * i + 2] = 1;
    }
    if let Some(kept) = KEPT_FOR.with(|k| {
        k.borrow()
            .gradients
            .iter()
            .find(|(at, _)| *at == key)
            .map(|(_, g)| g.clone())
    }) {
        return Ok(kept);
    }
    let stops: Vec<D2D1_GRADIENT_STOP> = stops
        .iter()
        .map(|&(position, color, alpha)| D2D1_GRADIENT_STOP {
            position: position as f32,
            color: rgba(color, alpha),
        })
        .collect();
    // Cairo blends its stops as they are written (sRGB): gamma 2.2, and padded past its ends as Cairo's are.
    let collection = unsafe {
        let target: ID2D1RenderTarget = context.cast()?;
        target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?
    };
    KEPT_FOR.with(|k| {
        let mut k = k.borrow_mut();
        if k.gradients.len() >= KEPT {
            k.gradients.remove(0);
        }
        k.gradients.push((key, collection.clone()));
    });
    Ok(collection)
}

/// Round-capped lines (the smiling eye's arc, the badge's glyph).
fn round_caps(context: &ID2D1DeviceContext5) -> Result<ID2D1StrokeStyle1> {
    if let Some(kept) = KEPT_FOR.with(|k| k.borrow().round.clone()) {
        return Ok(kept);
    }
    let style = unsafe {
        let factory: ID2D1Factory1 = context.GetFactory()?.cast()?;
        factory.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                ..Default::default()
            },
            None,
        )?
    };
    KEPT_FOR.with(|k| k.borrow_mut().round = Some(style.clone()));
    Ok(style)
}

/// A body's light: from (-0.38, -0.42) radii out to a circle 1.35 radii round (-0.1, -0.1), its lit side, itself,
/// then its shade (bot.js's RadialGradient), at `alpha`.
fn lit(
    context: &ID2D1DeviceContext5,
    radius: f64,
    shades: &Shades,
    alpha: f64,
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1RadialGradientBrush> {
    let stops = gradient(
        context,
        &[
            (0.0, shades.light, 1.0),
            (0.45, shades.base, 1.0),
            (1.0, shades.shade, 1.0),
        ],
    )?;
    unsafe {
        context.CreateRadialGradientBrush(
            &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: point(-0.1 * radius, -0.1 * radius),
                gradientOriginOffset: point(-0.28 * radius, -0.32 * radius),
                radiusX: (1.35 * radius) as f32,
                radiusY: (1.35 * radius) as f32,
            },
            Some(&D2D1_BRUSH_PROPERTIES {
                opacity: alpha as f32,
                transform: Matrix3x2::identity(),
            }),
            &stops,
        )
    }
}

/// A soft, lit body: light from the top left, a shade round the far side, its own colours' parts, the island's
/// glow caught along its bottom, a glint, and a rim of light (`_paintBody`).
fn paint_body(context: &ID2D1DeviceContext5, pose: &Pose) -> Result<()> {
    let r = pose.radius;
    let shape = outline(context, &pose.outline)?;
    unsafe {
        context.FillGeometry(&shape, &lit(context, r, &pose.body, 1.0)?, None);
        let mut parameters = D2D1_LAYER_PARAMETERS1 {
            contentBounds: infinite(),
            geometricMask: std::mem::ManuallyDrop::new(Some(shape.clone())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        context.PushLayer(&parameters, None);
        // Direct2D holds its own references while the layer is pushed: these are let go, or each frame would
        // keep one more alive.
        std::mem::ManuallyDrop::drop(&mut parameters.geometricMask);
        std::mem::ManuallyDrop::drop(&mut parameters.opacityBrush);
        let inside = paint_parts(context, pose).and_then(|()| {
            let cover = D2D_RECT_F {
                left: (-2.0 * r) as f32,
                top: (-2.0 * r) as f32,
                right: (2.0 * r) as f32,
                bottom: (2.0 * r) as f32,
            };
            // The glow's light on its lower edge, and a rim of light round a dark body so it reads on black.
            let caught = gradient(
                context,
                &[
                    (0.0, pose.glow, 0.0),
                    (1.0, pose.glow, if pose.dark { 0.55 } else { 0.32 }),
                ],
            )?;
            let brush = context.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: point(0.0, 0.35 * r),
                    endPoint: point(0.0, 1.15 * r),
                },
                None,
                &caught,
            )?;
            context.FillRectangle(&cover, &brush);
            let glint = gradient(
                context,
                &[
                    (0.0, [1.0; 3], if pose.dark { 0.32 } else { 0.6 }),
                    (1.0, [1.0; 3], 0.0),
                ],
            )?;
            let brush = context.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: point(-0.42 * r, -0.5 * r),
                    gradientOriginOffset: point(0.0, 0.0),
                    radiusX: (0.42 * r) as f32,
                    radiusY: (0.42 * r) as f32,
                },
                None,
                &glint,
            )?;
            context.FillRectangle(&cover, &brush);
            Ok(())
        });
        context.PopLayer();
        inside?;
        let rim = gradient(
            context,
            &[
                (0.0, [1.0; 3], if pose.dark { 0.35 } else { 0.5 }),
                (0.5, [1.0; 3], if pose.dark { 0.08 } else { 0.0 }),
                (1.0, pose.glow, if pose.dark { 0.6 } else { 0.25 }),
            ],
        )?;
        let brush = context.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: point(0.0, -r),
                endPoint: point(0.0, r),
            },
            None,
            &rim,
        )?;
        context.DrawGeometry(&shape, &brush, (r / 15.0).max(0.8) as f32, None);
    }
    Ok(())
}

/// Its own colours' other parts (Settings → Colour → Natural), within the body, lit as it is (`_paintParts`): the
/// ones going first, then the ones coming.
fn paint_parts(context: &ID2D1DeviceContext5, pose: &Pose) -> Result<()> {
    let r = pose.radius;
    for (of, shades, alpha) in &pose.parts {
        if *alpha <= 0.0 {
            continue;
        }
        let Some(natural) = shapes().get(*of).and_then(|s| s.natural.as_ref()) else {
            continue;
        };
        for (part, shades) in natural.parts.iter().zip(shades) {
            let path = unsafe {
                let factory = context.GetFactory()?;
                let path = factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.SetFillMode(D2D1_FILL_MODE_WINDING);
                for points in &part.paths {
                    if points.len() < 4 {
                        continue;
                    }
                    sink.BeginFigure(
                        point(r * points[0], r * points[1]),
                        D2D1_FIGURE_BEGIN_FILLED,
                    );
                    for xy in points[2..].as_chunks::<2>().0 {
                        sink.AddLine(point(r * xy[0], r * xy[1]));
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
                sink.Close()?;
                path
            };
            unsafe {
                context.FillGeometry(&path, &lit(context, r, shades, *alpha)?, None);
            }
        }
    }
    Ok(())
}

/// One eye of `eye`'s shape lying on the head, turned and foreshortened; it squashes shut to blink, and a smiling
/// eye is an arc (`_eye`).
fn paint_eye(
    context: &ID2D1DeviceContext5,
    body: Matrix3x2,
    eye: &EyePose,
    color: [f64; 3],
) -> Result<()> {
    let (w, h) = (eye.w, eye.h);
    let here = rotation(eye.tilt)
        * Matrix3x2::scale(eye.scale.0 as f32, eye.scale.1 as f32)
        * rotation(eye.roll)
        * Matrix3x2::translation(eye.centre.0 as f32, eye.centre.1 as f32)
        * body;
    unsafe {
        context.SetTransform(&here);
        // Sleepy or set on something: an upper lid down over the eye, its bottom still round.
        let lidded = eye.open < 0.99;
        if lidded {
            let factory = context.GetFactory()?;
            let lid = factory.CreateRectangleGeometry(&D2D_RECT_F {
                left: -w as f32,
                top: (h / 2.0 - h * eye.open) as f32,
                right: w as f32,
                bottom: (h / 2.0 + 1.0) as f32,
            })?;
            let mut parameters = D2D1_LAYER_PARAMETERS1 {
                contentBounds: infinite(),
                geometricMask: std::mem::ManuallyDrop::new(Some(lid.cast()?)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            context.PushLayer(&parameters, None);
            // Direct2D holds its own references while the layer is pushed: these are let go, or each frame would
            // keep one more alive.
            std::mem::ManuallyDrop::drop(&mut parameters.geometricMask);
            std::mem::ManuallyDrop::drop(&mut parameters.opacityBrush);
        }
        let drawn = (|| -> Result<()> {
            if eye.curve < 0.98 {
                let rr = w.min(h) / 2.0;
                let alpha = if eye.curve > 0.02 {
                    1.0 - eye.curve
                } else {
                    1.0
                };
                let brush = context.CreateSolidColorBrush(&rgba(color, alpha), None)?;
                context.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: (-w / 2.0) as f32,
                            top: (-h / 2.0) as f32,
                            right: (w / 2.0) as f32,
                            bottom: (h / 2.0) as f32,
                        },
                        radiusX: rr as f32,
                        radiusY: rr as f32,
                    },
                    &brush,
                );
            }
            if eye.curve > 0.02 {
                // ^ : a thick arc, its ends rounded, rising from where the eye's bottom was.
                let arc = w / 2.0;
                let cy = arc * 0.55 + (1.0 - eye.lid) * arc * 0.3;
                let (from, to) = (std::f64::consts::PI * 1.18, std::f64::consts::PI * 1.82);
                let factory = context.GetFactory()?;
                let path = factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(
                    point(arc * from.cos(), cy + arc * from.sin()),
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: point(arc * to.cos(), cy + arc * to.sin()),
                    size: D2D_SIZE_F {
                        width: arc as f32,
                        height: arc as f32,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                let alpha = if eye.curve < 0.98 { eye.curve } else { 1.0 };
                let brush = context.CreateSolidColorBrush(&rgba(color, alpha), None)?;
                context.DrawGeometry(
                    &path,
                    &brush,
                    (w * 0.42).max(1.0) as f32,
                    &round_caps(context)?,
                );
            }
            Ok(())
        })();
        if lidded {
            context.PopLayer();
        }
        drawn
    }
}

/// A small disc on the top left corner in the badge's colour, ringed in `ring` so it stands off the body, with its
/// glyph in white (`_paintBadge`). On GNOME glass cuts the ring out of the bot; on Windows the island is one
/// drawing, so the ring is the island's own colour as it looks (`look::Paint::solid`).
fn paint_badge(
    context: &ID2D1DeviceContext5,
    place: Matrix3x2,
    size: f64,
    scale: f64,
    badge: Badge,
    ring: [f64; 3],
) -> Result<()> {
    unsafe {
        let mut before = Matrix3x2::default();
        context.GetTransform(&mut before);
        context.SetTransform(&(place * before));
        let drawn = (|| -> Result<()> {
            // Its size in CSS pixels, as botIcon.js counts it.
            let r = (size / scale * 0.17).max(4.0) * scale;
            let (x, y) = (r + 0.5 * scale, r + 0.5 * scale);
            let disc = |radius: f64| D2D1_ELLIPSE {
                point: point(x, y),
                radiusX: radius as f32,
                radiusY: radius as f32,
            };
            let brush = context.CreateSolidColorBrush(&rgba(ring, 1.0), None)?;
            context.FillEllipse(&disc(r + 1.5 * scale), &brush);
            let brush = context.CreateSolidColorBrush(&rgba(badge.color, 1.0), None)?;
            context.FillEllipse(&disc(r), &brush);
            let white = context.CreateSolidColorBrush(&rgba([1.0; 3], 1.0), None)?;
            let line = (1.4 * scale).max(r * 0.32);
            let caps = round_caps(context)?;
            let s = r * 0.42;
            let stroke = |points: &[(f64, f64)]| -> Result<()> {
                let factory = context.GetFactory()?;
                let path = factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(point(points[0].0, points[0].1), D2D1_FIGURE_BEGIN_FILLED);
                for &(px, py) in &points[1..] {
                    sink.AddLine(point(px, py));
                }
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                context.DrawGeometry(&path, &white, line as f32, &caps);
                Ok(())
            };
            match badge.glyph {
                Glyph::Bang => {
                    stroke(&[(x, y - s * 1.1), (x, y + s * 0.25)])?;
                    context.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: point(x, y + s * 1.05),
                            radiusX: (line * 0.55) as f32,
                            radiusY: (line * 0.55) as f32,
                        },
                        &white,
                    );
                }
                Glyph::Check => stroke(&[
                    (x - s, y + s * 0.05),
                    (x - s * 0.25, y + s * 0.8),
                    (x + s * 1.05, y - s * 0.7),
                ])?,
                Glyph::Cross => {
                    stroke(&[(x - s * 0.8, y - s * 0.8), (x + s * 0.8, y + s * 0.8)])?;
                    stroke(&[(x + s * 0.8, y - s * 0.8), (x - s * 0.8, y + s * 0.8)])?;
                }
            }
            Ok(())
        })();
        context.SetTransform(&before);
        drawn
    }
}
