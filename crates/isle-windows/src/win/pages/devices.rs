// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Devices page (gnome-extension/src/pages/devices.js): the connected Bluetooth devices, a card each and every
//! card alike: the device's icon on a tile, its name and "Connected" (or "Low battery"), then its battery filled to
//! the level, and the level. Up to three, a row each across the page; from four, two side by side (an odd last one
//! across both), three rows to the page and the rest scrolling. Its tab shows while Settings → Pages → Devices is on
//! and a device is connected.

use std::cell::Cell;

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE;

use super::apps::{Glass, PAGE_TOP, faded, scroll_by};
use super::{Cx, Rect};
use crate::devices::{Device, LOW_BATTERY};
use crate::look;
use crate::win::paint;
use crate::win::text::Style;

/// The room between cards, and a card's height (GAP, CARD_HEIGHT); three rows of them show at once (ROWS_SHOWN).
const GAP: f64 = 8.0;
const CARD_HEIGHT: f64 = 52.0;
const ROWS_SHOWN: usize = 3;
/// A card: its corners, and its paddings, gap between parts, tile, tile's corners, icon, the room between its
/// name and status, and its level's least width, as it is and denser with three rows (`.isle-device-card`,
/// `.isle-device-tile`, `.isle-device-icon`, `.isle-device-texts`, `.isle-device-level`, `.isle-devices-dense`).
const CARD_RADIUS: f64 = 12.0;
struct Card {
    left: f64,
    right: f64,
    spacing: f64,
    tile: f64,
    tile_radius: f64,
    icon: f64,
    texts: f64,
    level: f64,
    name: Style,
    status: Style,
    figure: Style,
}
const CARD: Card = Card {
    left: 10.0,
    right: 14.0,
    spacing: 12.0,
    tile: 32.0,
    tile_radius: 8.0,
    icon: 16.0,
    texts: 2.0,
    level: 34.0,
    name: Style::DeviceName,
    status: Style::DeviceStatus,
    figure: Style::DeviceLevel,
};
const DENSE: Card = Card {
    left: 7.0,
    right: 12.0,
    spacing: 10.0,
    tile: 28.0,
    tile_radius: 7.0,
    icon: 14.0,
    texts: 0.0,
    level: 32.0,
    name: Style::DeviceNameDense,
    status: Style::DeviceStatusDense,
    figure: Style::DeviceLevelDense,
};
/// The status's dot (6 px, 6 before its word), the battery and the level 8 apart (`.isle-device-dot`,
/// `.isle-device-status`, `.isle-device-power`).
const DOT: f64 = 6.0;
const STATUS_SPACING: f64 = 6.0;
const POWER_SPACING: f64 = 8.0;
/// The battery: its body 22 × 11 inside 1 px of room and a 1 px edge, its corners 4 (the fill's 2), its nub 2 × 4
/// a pixel after it (`.isle-device-battery-body`, `-fill`, `-nub`, `.isle-device-battery`).
const BODY: (f64, f64) = (22.0, 11.0);
const BODY_ROOM: f64 = 2.0;
const BODY_RADIUS: f64 = 4.0;
const FILL_RADIUS: f64 = 2.0;
const NUB: (f64, f64) = (2.0, 4.0);
const NUB_SPACING: f64 = 1.0;
/// Green and red, and on glass their lighter tones (`#isleIsland.isle-translucent .isle-device-...`).
const GREEN_GLASS: [f64; 3] = [
    0x6f as f64 / 255.0,
    0xe0 as f64 / 255.0,
    0x8f as f64 / 255.0,
];
const RED_GLASS: [f64; 3] = [1.0, 0x96 as f64 / 255.0, 0x8d as f64 / 255.0];

#[derive(Default)]
pub struct DevicesPage {
    /// Settings → Pages → Devices.
    pub on: bool,
    /// The glass's tint (Settings): dark glass makes the cards' fill its own.
    pub tint: u8,
    /// The connected devices, in the order they came.
    pub devices: Vec<Device>,
    /// How far the cards are scrolled, the most they can be, and how tall they show, in pixels (as last drawn).
    scrolled: Cell<f64>,
    most: Cell<f64>,
    view: Cell<f64>,
}

impl DevicesPage {
    /// Whether its tab shows: once turned on, and only while a device is connected.
    pub fn available(&self) -> bool {
        self.on && !self.devices.is_empty()
    }

    /// Whether its tab has the dot: never.
    pub fn news(&self) -> bool {
        false
    }

    /// It changes only as a device or its battery does.
    pub fn ticks(&self) -> bool {
        false
    }

    /// The wheel over the cards: up or down by a step. Whether they moved.
    pub fn scroll(&mut self, delta: i32) -> bool {
        scroll_by(&self.scrolled, self.most.get(), self.view.get(), delta)
    }

    pub fn draw(&self, cx: &Cx, area: Rect) {
        let count = self.devices.len();
        if count == 0 {
            return;
        }
        let glass = Glass::of(cx, self.tint);
        let view = Rect::new(
            area.x,
            area.y + cx.px(PAGE_TOP),
            area.w,
            (area.h - cx.px(PAGE_TOP)).max(0.0),
        );
        // Up to three a row each, then two side by side; three rows to the page share its height, 52 px at most.
        let columns = if count <= 3 { 1 } else { 2 };
        let rows = count.div_ceil(columns);
        let gap = cx.px(GAP);
        let row = if rows < ROWS_SHOWN {
            cx.px(CARD_HEIGHT)
        } else {
            cx.px(CARD_HEIGHT)
                .min(((view.h - gap * (ROWS_SHOWN - 1) as f64) / ROWS_SHOWN as f64).floor())
        };
        let card = if rows >= ROWS_SHOWN { &DENSE } else { &CARD };
        let content = rows as f64 * row + (rows - 1) as f64 * gap;
        let most = (content - view.h).max(0.0);
        self.most.set(most);
        self.view.set(view.h);
        let scrolled = self.scrolled.get().clamp(0.0, most);
        self.scrolled.set(scrolled);
        let full = count / columns * columns;
        faded(cx, view, scrolled > 0.0, scrolled < most, || {
            for (index, device) in self.devices.iter().enumerate() {
                // An odd last one has the row to itself.
                let mates = if index < full { columns } else { count - full };
                let cell = (view.w - gap * (mates - 1) as f64) / mates as f64;
                let x = (view.x + (index % columns) as f64 * (cell + gap)).round();
                let y = view.y + (index / columns) as f64 * (row + gap) - scrolled;
                if y + row < view.y || y > view.bottom() {
                    continue;
                }
                let right = (view.x + (index % columns) as f64 * (cell + gap) + cell).round();
                draw_card(cx, device, Rect::new(x, y, right - x, row), card, &glass);
            }
        });
    }
}

/// One device's card in `rect`: its tile and icon, its name and status, its battery and level at the right.
fn draw_card(cx: &Cx, device: &Device, rect: Rect, card: &Card, glass: &Glass) {
    let flat = cx.white(match (glass.on, glass.dark) {
        (true, true) => 0.1,
        (true, false) => 0.08,
        (false, _) => 0.07,
    });
    cx.pill(rect, cx.px(CARD_RADIUS), flat);
    let middle = rect.y + rect.h / 2.0;
    let percent = device.battery;
    let low = percent.is_some_and(|level| level <= LOW_BATTERY);
    let tone = |black: [f64; 3], glass_tone: [f64; 3]| if glass.on { glass_tone } else { black };
    let green = tone(look::GREEN, GREEN_GLASS);
    let red = tone(look::RED, RED_GLASS);

    // The tile and the device's icon on it.
    let tile = cx.px(card.tile);
    let tile_rect = Rect::new(rect.x + cx.px(card.left), middle - tile / 2.0, tile, tile);
    let flat = cx.white(if glass.dark { 0.1 } else { 0.14 });
    cx.pill(tile_rect, cx.px(card.tile_radius), flat);
    let icon = cx.px(card.icon);
    let (tx, ty) = tile_rect.middle();
    cx.icon(device.icon, tx - icon / 2.0, ty - icon / 2.0, icon, 1.0);

    // The battery and the level at the right end (or "No battery info" in their place); the name gives way.
    let end = rect.right() - cx.px(card.right);
    let quiet = cx.white(glass.quiet(0.55, 0.7));
    let power_left = match percent {
        Some(level) => {
            let figure = cx.line(&format!("{level}%"), card.figure);
            let figure_w = figure
                .as_ref()
                .map_or(cx.px(card.level), |f| f.width.max(cx.px(card.level)));
            if let Some(figure) = &figure {
                let _ = figure.draw(
                    cx.context,
                    end - figure.width,
                    middle - figure.height / 2.0,
                    if low {
                        cx.rgba(red, 1.0)
                    } else {
                        cx.white(1.0)
                    },
                );
            }
            let nub_x = end - figure_w - cx.px(POWER_SPACING) - cx.px(NUB.0);
            let body_w = cx.px(BODY.0 + 2.0 * BODY_ROOM);
            let body_h = cx.px(BODY.1 + 2.0 * BODY_ROOM);
            let body_x = nub_x - cx.px(NUB_SPACING) - body_w;
            let body_y = middle - body_h / 2.0;
            let edge = cx.white(glass.quiet(0.45, 0.6));
            let _ = paint::outline_pill(
                cx.context,
                [body_x, body_y, body_w, body_h],
                cx.px(BODY_RADIUS),
                edge,
                cx.scale,
            );
            // Filled from the left to the level, a sliver at least so a nearly flat battery shows its red.
            let inside = cx.px(BODY.0);
            let filled = (inside / 8.0)
                .round()
                .max((inside * f64::from(level.min(100)) / 100.0).round());
            cx.pill(
                Rect::new(
                    body_x + cx.px(BODY_ROOM),
                    body_y + cx.px(BODY_ROOM),
                    filled,
                    cx.px(BODY.1),
                ),
                cx.px(FILL_RADIUS),
                cx.rgba(if low { red } else { green }, 1.0),
            );
            // The nub, round only at its outer end.
            let nub_h = cx.px(NUB.1);
            unsafe {
                cx.context.PushAxisAlignedClip(
                    &D2D_RECT_F {
                        left: nub_x as f32,
                        top: (middle - nub_h / 2.0) as f32,
                        right: (nub_x + cx.px(NUB.0)) as f32,
                        bottom: (middle + nub_h / 2.0) as f32,
                    },
                    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                );
            }
            cx.pill(
                Rect::new(
                    nub_x - cx.px(1.0),
                    middle - nub_h / 2.0,
                    cx.px(NUB.0 + 1.0),
                    nub_h,
                ),
                cx.px(1.0),
                edge,
            );
            unsafe { cx.context.PopAxisAlignedClip() };
            body_x
        }
        None => match cx.line("No battery info", card.status) {
            Some(none) => {
                let _ = none.draw(
                    cx.context,
                    end - none.width,
                    middle - none.height / 2.0,
                    quiet,
                );
                end - none.width
            }
            None => end,
        },
    };

    // Its name, and "Connected" (or "Low battery" in red) after a dot.
    let texts_x = tile_rect.right() + cx.px(card.spacing);
    let texts_w = (power_left - cx.px(card.spacing) - texts_x).max(0.0);
    let name = cx.fitted(&device.name, card.name, texts_w);
    let status = cx.line(if low { "Low battery" } else { "Connected" }, card.status);
    let (Some(name), Some(status)) = (name, status) else {
        return;
    };
    let status_h = status.height.max(cx.px(DOT));
    let top = middle - (name.height + cx.px(card.texts) + status_h) / 2.0;
    let _ = name.draw(cx.context, texts_x, top, cx.white(1.0));
    let status_middle = top + name.height + cx.px(card.texts) + status_h / 2.0;
    let dot = cx.px(DOT);
    let _ = paint::circle(
        cx.context,
        texts_x + dot / 2.0,
        status_middle,
        dot / 2.0,
        cx.rgba(if low { red } else { green }, 1.0),
    );
    let status_x = texts_x + dot + cx.px(STATUS_SPACING);
    let _ = status.draw(
        cx.context,
        status_x,
        status_middle - status.height / 2.0,
        if low { cx.rgba(red, 1.0) } else { quiet },
    );
}

/// What a click on the page asks for: nothing (its cards are only to read).
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {}
