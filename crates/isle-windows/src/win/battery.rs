// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE;

use super::pages::{Cx, Rect};
use super::paint;
use super::text::Style;
use crate::battery::{self, Fill, Place};

/// Segoe UI's figures are this tall per pixel of its size (its cap height): the figure is centred on its ink.
const FIGURE_INK: f64 = 0.7;
/// The bolt's square per pixel of the figure's size: its ink (0.79 of the square) as tall as the figures.
const BOLT: f64 = 0.9;
/// The outline and the empty cap, and the plain level.
const EDGE: f64 = 0.4;
const PLAIN: f64 = 0.92;

/// How wide a battery is in pixels: its body, the gap and its cap.
pub fn width(cx: &Cx, place: Place) -> f64 {
    battery::shape(place, cx.scale).width
}

/// A battery at `percent` with its figure inside and the bolt while `charging`, its left at `x`, about `middle`.
pub fn draw(cx: &Cx, place: Place, percent: f64, charging: bool, x: f64, middle: f64) {
    let shape = battery::shape(place, cx.scale);
    let level = battery::shown(percent);
    let (w, h) = shape.body;
    let (x, top) = (x.round(), (middle - h / 2.0).round());
    let middle = top + h / 2.0;
    let edge = cx.white(EDGE);
    let _ = paint::outline_pill(
        cx.context,
        [x, top, w, h],
        shape.radius - shape.line / 2.0,
        edge,
        shape.line,
    );
    let fill = match battery::fill(level, charging) {
        Fill::Charging => cx.rgba(crate::look::GREEN, 1.0),
        Fill::Low => cx.rgba(crate::look::RED, 1.0),
        Fill::Plain => cx.white(PLAIN),
    };
    let (ix, iy, iw, ih) = shape.inner;
    let inner = Rect::new(x + ix, top + iy, iw, ih);
    let split = inner.x + battery::filled(iw, level);
    if level > 0 {
        clipped(cx, (inner.x, split), (top, top + h), || {
            cx.pill(inner, shape.inner_radius, fill)
        });
    }
    // The cap, round only at its outer end; as the level when full.
    let (cap_x, cap_w, cap_h) = shape.cap;
    let cap_x = x + cap_x;
    let cap_ink = if level >= 100 { fill } else { edge };
    clipped(cx, (cap_x, cap_x + cap_w), (top, top + h), || {
        cx.pill(
            Rect::new(cap_x - cap_w, middle - cap_h / 2.0, 2.0 * cap_w, cap_h),
            cap_w,
            cap_ink,
        )
    });

    // The figure, and the bolt after it, centred in the body together; cut out of the level, white past it.
    let Some(figure) = cx.line(&level.to_string(), Style::Battery(place)) else {
        return;
    };
    let size = cx.px(place.figure());
    let bolt = if charging { size * BOLT } else { 0.0 };
    let left = (inner.x + (inner.w - figure.width - bolt) / 2.0).round();
    let figure_y = middle + size * FIGURE_INK / 2.0 - figure.baseline;
    // Cut out in the island's own dark: black, or the darkest glass.
    let cut = if cx.glass {
        crate::look::DARK_SOLID
    } else {
        [0.0; 3]
    };
    let ink = |rgb: [f64; 3]| {
        let _ = figure.draw(cx.context, left, figure_y, cx.rgba(rgb, 1.0));
        if charging {
            let at = (left + figure.width, middle - bolt / 2.0);
            cx.icons
                .draw_colored(cx.context, "isle-bolt", at.0, at.1, bolt, cx.alpha, rgb);
        }
    };
    if level > 0 {
        clipped(cx, (x, split), (top, top + h), || ink(cut));
    }
    if level < 100 {
        clipped(cx, (split, x + w), (top, top + h), || ink([1.0; 3]));
    }
}

/// `draw` within `left`..`right` and `top`..`bottom`.
fn clipped(cx: &Cx, (left, right): (f64, f64), (top, bottom): (f64, f64), draw: impl FnOnce()) {
    unsafe {
        cx.context.PushAxisAlignedClip(
            &D2D_RECT_F {
                left: left as f32,
                top: top as f32,
                right: right as f32,
                bottom: bottom as f32,
            },
            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
    }
    draw();
    unsafe { cx.context.PopAxisAlignedClip() };
}
