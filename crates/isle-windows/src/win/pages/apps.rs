// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Apps page (gnome-extension/src/pages/apps.js): "App Usage" with the period's total and a Today / 7 days /
//! 30 days switch over the list, each app a row with its icon, its name, a bar against the most used, and its time.
//! Nothing timed yet: an empty state in the list's place. Its tab shows while Settings → Pages → Apps is on.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Instant;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, ID2D1Bitmap1, ID2D1Brush, ID2D1RenderTarget,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use super::{Action, Cx, Rect};
use crate::apps::{self, App, Period, Stats};
use crate::win::paint;
use crate::win::text::Style;

/// The page's own room above its parts (`.isle-page`'s 6 px; its sides are the island's 20).
pub const PAGE_TOP: f64 = 6.0;
/// The heading's row: 10 px between its parts, 6 below it (`.isle-apps-bar`).
const BAR_SPACING: f64 = 10.0;
const BAR_BOTTOM: f64 = 6.0;
/// The period switch: 3 px round its segments, 2 between them, each 3 px above and below its word and 10 at its
/// sides (`.isle-segmented`, `.isle-segment`).
const SEGMENTED_PADDING: f64 = 3.0;
const SEGMENTED_SPACING: f64 = 2.0;
const SEGMENT_PADDING: (f64, f64) = (3.0, 10.0);
/// The rows: 2 px above them and 6 below, 8 between (`.isle-apps-scroll`, `.isle-apps-list`).
const LIST_PADDING: (f64, f64) = (2.0, 6.0);
const ROW_SPACING: f64 = 8.0;
/// A scrolled list fades out this far into an edge it has more beyond (`-st-vfade-offset`).
pub const FADE: f64 = 16.0;
/// A row: its icon (18 px), 10 px between its parts, the bar (120 × 4, round at its ends) and the time, at least
/// 44 px and right-aligned (`.isle-apps-row`, `.isle-apps-track`, `.isle-apps-time`).
const ICON: f64 = 18.0;
const ROW_GAP: f64 = 10.0;
const TRACK: (f64, f64) = (120.0, 4.0);
const TIME_WIDTH: f64 = 44.0;
/// The empty state's icon (24 px, 4 px under it) and the room between its lines (`.isle-empty`).
const EMPTY_ICON: f64 = 24.0;
const EMPTY_SPACING: f64 = 4.0;

/// An app's icon as Windows drew it: premultiplied BGRA, `width` × `height`.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Default)]
pub struct AppsPage {
    /// Settings → Pages → Apps: the tab shows, and the app in front is timed.
    pub on: bool,
    /// The glass's tint (Settings), for the switch's three steps of glass.
    pub tint: u8,
    /// Each period's apps, as last kept.
    pub stats: Stats,
    pub period: Period,
    /// The app timed now and since when its time was last kept, so the page counts it up to the moment it shows.
    pub live: Option<(App, Instant)>,
    /// Icons drawn by Windows, waiting to be made bitmaps on the island's device; and those made, by app.
    pub pixels: RefCell<HashMap<String, Pixels>>,
    icons: RefCell<HashMap<String, ID2D1Bitmap1>>,
    /// How far the list is scrolled, the most it can be, and how tall it shows, in pixels (as last drawn).
    scrolled: Cell<f64>,
    most: Cell<f64>,
    view: Cell<f64>,
}

impl AppsPage {
    /// Whether its tab shows: while Settings has it on.
    pub fn available(&self) -> bool {
        self.on
    }

    /// Whether its tab has the dot: never.
    pub fn news(&self) -> bool {
        false
    }

    /// Its times move once a minute, when they are kept, not with the seconds.
    pub fn ticks(&self) -> bool {
        false
    }

    /// The apps of the period shown, the time so far counted in, most used first.
    pub fn shown(&self, now: Instant) -> Vec<isle_core::app_usage::AppTotal> {
        let live = self.live.as_ref().map(|(app, since)| {
            (
                app,
                now.saturating_duration_since(*since).as_millis() as i64,
            )
        });
        apps::with_live(self.stats.period(self.period), live)
    }

    /// Another period: the list from its top.
    pub fn show(&mut self, period: Period) {
        self.period = period;
        self.scrolled.set(0.0);
    }

    /// The island's device was lost: the icons' bitmaps go, made again from their pixels as they are drawn.
    /// `Island::forget_device` calls it.
    pub fn forget_device(&self) {
        self.icons.borrow_mut().clear();
    }

    /// Forgets the icons of apps no longer listed (only those shown are kept).
    pub fn keep_icons(&self, ids: &[String]) {
        self.icons.borrow_mut().retain(|id, _| ids.contains(id));
        self.pixels.borrow_mut().retain(|id, _| ids.contains(id));
    }

    /// Whether `id`'s icon is here or on its way to being made one.
    pub fn has_icon(&self, id: &str) -> bool {
        self.icons.borrow().contains_key(id) || self.pixels.borrow().contains_key(id)
    }

    /// The wheel over the list: up or down by a step (St's: the list's height to the power ⅔ a notch). Whether it
    /// moved.
    pub fn scroll(&mut self, delta: i32) -> bool {
        scroll_by(&self.scrolled, self.most.get(), self.view.get(), delta)
    }

    pub fn draw(&self, cx: &Cx, area: Rect) {
        let glass = Glass::of(cx, self.tint);
        let apps = self.shown(cx.now);
        let total: i64 = apps.iter().map(|app| app.ms.max(0)).sum();
        let top = area.y + cx.px(PAGE_TOP);

        // The switch at the right, the total before it, the heading at the left.
        let segments: Vec<_> = Period::ALL
            .iter()
            .filter_map(|&period| cx.line(period.label(), Style::Segment).map(|t| (period, t)))
            .collect();
        let segment_h = segments
            .first()
            .map_or(0.0, |(_, t)| t.height + cx.px(2.0 * SEGMENT_PADDING.0));
        let switch_w = segments
            .iter()
            .map(|(_, t)| t.width + cx.px(2.0 * SEGMENT_PADDING.1))
            .sum::<f64>()
            + cx.px(
                2.0 * SEGMENTED_PADDING + SEGMENTED_SPACING * (segments.len().max(1) - 1) as f64
            );
        let bar_h = segment_h + cx.px(2.0 * SEGMENTED_PADDING);
        let middle = top + bar_h / 2.0;
        let switch = Rect::new(area.right() - switch_w, top, switch_w, bar_h);
        cx.pill(switch, bar_h / 2.0, glass.channel(cx));
        let mut x = switch.x + cx.px(SEGMENTED_PADDING);
        for (period, word) in &segments {
            let rect = Rect::new(
                x,
                top + cx.px(SEGMENTED_PADDING),
                word.width + cx.px(2.0 * SEGMENT_PADDING.1),
                segment_h,
            );
            let chosen = *period == self.period;
            let hover = !chosen && cx.hovered(rect);
            let lit = cx.hover(rect, super::HOVER);
            if chosen {
                glass.chosen(cx, rect);
            } else if lit > 0.0 {
                cx.pill(rect, rect.h / 2.0, cx.white(glass.hover() * lit));
            }
            let ink = if chosen || hover {
                cx.white(1.0)
            } else {
                cx.white(glass.quiet(0.6, 0.73))
            };
            let _ = word.draw(
                cx.context,
                rect.x + cx.px(SEGMENT_PADDING.1),
                middle - word.height / 2.0,
                ink,
            );
            if !chosen {
                cx.target(rect, Action::Apps(Ask::Period(*period)));
            }
            x += rect.w + cx.px(SEGMENTED_SPACING);
        }
        let mut right = switch.x - cx.px(BAR_SPACING);
        if total > 0 {
            let words = format!("{} {}", apps::hours_minutes(total), self.period.total());
            if let Some(total) = cx.line(&words, Style::AppsTotal) {
                right -= total.width;
                let _ = total.draw(
                    cx.context,
                    right,
                    middle - total.height / 2.0,
                    cx.white(glass.quiet(0.46, 0.64)),
                );
                right -= cx.px(BAR_SPACING);
            }
        }
        if let Some(heading) = cx.fitted("App Usage", Style::AppsHeading, right - area.x) {
            let _ = heading.draw(
                cx.context,
                area.x,
                middle - heading.height / 2.0,
                cx.white(glass.quiet(0.6, 0.73)),
            );
        }

        // The list under it, or the empty state in its place.
        let list_top = top + bar_h + cx.px(BAR_BOTTOM);
        let view = Rect::new(
            area.x,
            list_top,
            area.w,
            (area.bottom() - list_top).max(0.0),
        );
        if apps.is_empty() {
            self.most.set(0.0);
            self.scrolled.set(0.0);
            draw_empty(cx, view, &glass);
            return;
        }
        let row = cx.px(ICON);
        let step = row + cx.px(ROW_SPACING);
        let content =
            cx.px(LIST_PADDING.0 + LIST_PADDING.1) + apps.len() as f64 * step - cx.px(ROW_SPACING);
        let most = (content - view.h).max(0.0);
        self.most.set(most);
        self.view.set(view.h);
        let scrolled = self.scrolled.get().clamp(0.0, most);
        self.scrolled.set(scrolled);
        let longest = apps.iter().map(|app| app.ms).max().unwrap_or(0).max(1);
        faded(cx, view, scrolled > 0.0, scrolled < most, || {
            let mut y = view.y + cx.px(LIST_PADDING.0) - scrolled;
            for app in &apps {
                if y + row >= view.y && y <= view.bottom() {
                    self.draw_row(cx, app, view, y, longest, &glass);
                }
                y += step;
            }
        });
    }

    /// One app's row at `y`: its icon, its name, its bar against the most used, its time.
    fn draw_row(
        &self,
        cx: &Cx,
        app: &isle_core::app_usage::AppTotal,
        view: Rect,
        y: f64,
        longest: i64,
        glass: &Glass,
    ) {
        let row = cx.px(ICON);
        let middle = y + row / 2.0;
        if let Some(icon) = self.icon(cx, &app.id) {
            let _ = paint::draw_cover(cx.context, &icon, view.x, y, row, 0.0, cx.alpha);
        }
        let time = cx.line(&apps::hours_minutes(app.ms), Style::AppsTime);
        let time_w = time
            .as_ref()
            .map_or(cx.px(TIME_WIDTH), |t| t.width.max(cx.px(TIME_WIDTH)));
        if let Some(time) = &time {
            let _ = time.draw(
                cx.context,
                view.right() - time.width,
                middle - time.height / 2.0,
                cx.white(glass.quiet(0.6, 0.73)),
            );
        }
        // The bar: its fill a share of its width against the most used, a sliver at least for a minute beside hours.
        let (track_w, track_h) = (cx.px(TRACK.0), cx.px(TRACK.1));
        let track = Rect::new(
            view.right() - time_w - cx.px(ROW_GAP) - track_w,
            middle - track_h / 2.0,
            track_w,
            track_h,
        );
        cx.pill(track, track_h / 2.0, cx.white(glass.track()));
        let share = app.ms.max(0) as f64 / longest as f64;
        if share > 0.0 {
            let filled = track_h.max((track_w * share).round()).min(track_w);
            cx.pill(
                Rect::new(track.x, track.y, filled, track_h),
                track_h / 2.0,
                cx.white(0.8),
            );
        }
        let name_x = view.x + row + cx.px(ROW_GAP);
        let name_w = track.x - cx.px(ROW_GAP) - name_x;
        if let Some(name) = cx.fitted(&app.name, Style::AppsName, name_w) {
            let _ = name.draw(
                cx.context,
                name_x,
                middle - name.height / 2.0,
                cx.white(0.92),
            );
        }
    }

    /// `id`'s icon as a bitmap on the island's device, made from Windows' pixels the first time it shows.
    fn icon(&self, cx: &Cx, id: &str) -> Option<ID2D1Bitmap1> {
        if let Some(bitmap) = self.icons.borrow().get(id) {
            return Some(bitmap.clone());
        }
        // The pixels stay: a new device, after the old one was lost, has the icon made again from them.
        let pixels = self.pixels.borrow();
        let pixels = pixels.get(id)?;
        let bitmap = unsafe {
            cx.context.CreateBitmap(
                D2D_SIZE_U {
                    width: pixels.width,
                    height: pixels.height,
                },
                Some(pixels.data.as_ptr().cast()),
                pixels.width * 4,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                    colorContext: std::mem::ManuallyDrop::new(None),
                },
            )
        }
        .ok()?;
        self.icons
            .borrow_mut()
            .insert(id.to_owned(), bitmap.clone());
        Some(bitmap)
    }
}

/// Nothing timed yet: its icon, "No usage yet" and a hint, in the middle of the list's room.
fn draw_empty(cx: &Cx, view: Rect, glass: &Glass) {
    let (Some(title), Some(hint)) = (
        cx.line("No usage yet", Style::Title),
        cx.line("Time in the app in front shows up here", Style::Hint),
    ) else {
        return;
    };
    let icon = cx.px(EMPTY_ICON);
    let spacing = cx.px(EMPTY_SPACING);
    let height = icon + cx.px(4.0) + spacing + title.height + spacing + hint.height;
    let (middle_x, middle_y) = view.middle();
    let mut y = middle_y - height / 2.0;
    cx.icon(
        "isle-apps",
        middle_x - icon / 2.0,
        y,
        icon,
        glass.quiet(0.35, 0.56),
    );
    y += icon + cx.px(4.0) + spacing;
    let _ = title.draw(cx.context, middle_x - title.width / 2.0, y, cx.white(1.0));
    y += title.height + spacing;
    let _ = hint.draw(
        cx.context,
        middle_x - hint.width / 2.0,
        y,
        cx.white(glass.quiet(0.5, 0.67)),
    );
}

/// The island's look as the stylesheet tells its controls apart: black, glass, and glass in its middle and dark
/// thirds (`isle-translucent`, `isle-glass-mid` from tint 34, `isle-glass-dark` from 67).
pub struct Glass {
    pub on: bool,
    pub mid: bool,
    pub dark: bool,
}

impl Glass {
    pub fn of(cx: &Cx, tint: u8) -> Self {
        Self {
            on: cx.glass,
            mid: cx.glass && (34..67).contains(&tint),
            dark: cx.glass && tint >= 67,
        }
    }

    /// A grey word's opacity: `black`'s, or `glass`'s a step brighter.
    pub fn quiet(&self, black: f64, glass: f64) -> f64 {
        if self.on { glass } else { black }
    }

    /// The switch's channel (`.isle-segmented`): #1c1c1e, or frosted.
    fn channel(&self, cx: &Cx) -> D2D1_COLOR_F {
        match (self.on, self.dark) {
            (false, _) => cx.rgba(
                [
                    0x1c as f64 / 255.0,
                    0x1c as f64 / 255.0,
                    0x1e as f64 / 255.0,
                ],
                1.0,
            ),
            (true, false) => cx.white(0.08),
            (true, true) => cx.white(0.07),
        }
    }

    /// A segment under the pointer (`.isle-segment:hover`).
    fn hover(&self) -> f64 {
        match (self.on, self.dark) {
            (false, _) => 0.05,
            (true, false) => 0.08,
            (true, true) => 0.06,
        }
    }

    /// The chosen segment, raised: lit from above on black, frosted on glass, with a soft shadow beneath but on
    /// dark glass (`.isle-segment:checked`).
    fn chosen(&self, cx: &Cx, rect: Rect) {
        let radius = rect.h / 2.0;
        let shadow = match (self.on, self.mid, self.dark) {
            (false, ..) => Some((1.0, 0.55)),
            (true, _, true) => None,
            (true, true, false) => Some((1.0, 0.2)),
            (true, false, false) => Some((1.0, 0.3)),
        };
        if let Some((drop, alpha)) = shadow {
            cx.pill(
                Rect::new(rect.x, rect.y + cx.px(drop), rect.w, rect.h),
                radius,
                cx.rgba([0.0, 0.0, 0.0], alpha * 0.5),
            );
        }
        if self.on {
            let fill = if self.dark {
                0.16
            } else if self.mid {
                0.19
            } else {
                0.24
            };
            cx.pill(rect, radius, cx.white(fill));
        } else {
            let _ = paint::gradient_pill(
                cx.context,
                [rect.x, rect.y, rect.w, rect.h],
                radius,
                cx.rgba(
                    [
                        0x4a as f64 / 255.0,
                        0x4a as f64 / 255.0,
                        0x4d as f64 / 255.0,
                    ],
                    1.0,
                ),
                cx.rgba(
                    [
                        0x3a as f64 / 255.0,
                        0x3a as f64 / 255.0,
                        0x3c as f64 / 255.0,
                    ],
                    1.0,
                ),
            );
        }
    }

    /// The bar's track (`.isle-apps-track`).
    fn track(&self) -> f64 {
        match (self.on, self.dark) {
            (false, _) => 0.1,
            (true, false) => 0.16,
            (true, true) => 0.12,
        }
    }
}

/// `scrolled` moved by a wheel's `delta` (120 a notch) within 0 to `most`, a notch the view's height to the power ⅔
/// as St scrolls; whether it moved.
pub fn scroll_by(scrolled: &Cell<f64>, most: f64, view: f64, delta: i32) -> bool {
    let before = scrolled.get();
    let step = view.max(1.0).powf(2.0 / 3.0);
    let next = (before - f64::from(delta) / 120.0 * step).clamp(0.0, most.max(0.0));
    scrolled.set(next);
    (next - before).abs() > 0.01
}

/// Draws `draw` cut to `view`, faded out over FADE pixels at an edge the list goes on past (St's vfade).
pub fn faded(cx: &Cx, view: Rect, top: bool, bottom: bool, draw: impl FnOnce()) {
    if view.h <= 0.0 || view.w <= 0.0 {
        return;
    }
    let fade = (cx.px(FADE) / view.h).min(0.5) as f32;
    let brush: Option<ID2D1Brush> = (top || bottom)
        .then(|| unsafe {
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: paint::color(0.0, 0.0, 0.0, if top { 0.0 } else { 1.0 }),
                },
                D2D1_GRADIENT_STOP {
                    position: fade,
                    color: paint::color(0.0, 0.0, 0.0, 1.0),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0 - fade,
                    color: paint::color(0.0, 0.0, 0.0, 1.0),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: paint::color(0.0, 0.0, 0.0, if bottom { 0.0 } else { 1.0 }),
                },
            ];
            let target: ID2D1RenderTarget = cx.context.cast().ok()?;
            let collection = target
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .ok()?;
            cx.context
                .CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 {
                            X: view.x as f32,
                            Y: view.y as f32,
                        },
                        endPoint: Vector2 {
                            X: view.x as f32,
                            Y: view.bottom() as f32,
                        },
                    },
                    None,
                    &collection,
                )
                .ok()?
                .cast()
                .ok()
        })
        .flatten();
    let parameters = D2D1_LAYER_PARAMETERS1 {
        contentBounds: D2D_RECT_F {
            left: view.x as f32,
            top: view.y as f32,
            right: view.right() as f32,
            bottom: view.bottom() as f32,
        },
        geometricMask: std::mem::ManuallyDrop::new(None),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: 1.0,
        opacityBrush: std::mem::ManuallyDrop::new(brush),
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
    };
    unsafe {
        cx.context.PushLayer(&parameters, None);
        draw();
        cx.context.PopLayer();
    }
    // The layer's brush was lent for the drawing; its reference goes now.
    drop(std::mem::ManuallyDrop::into_inner(parameters.opacityBrush));
}

/// What a click on the page asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// Today, 7 days or 30 days.
    Period(Period),
}
