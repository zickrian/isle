// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Lightweight Isle-native Direct2D popup menu and modal dialog overlays.
//!
//! Shared by Wallpaper Gallery and Workspace Manager so zero legacy Win32 `CreatePopupMenu` /
//! `MessageBoxW` controls appear inside Isle's custom themed windows.

use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext5};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP};

use super::graphics::Graphics;
use super::icons::Icons;
use super::pages::Rect;
use super::paint::{self, Text, color};
use super::settings_window::{self, Palette};
use crate::look;

const ITEM_H: f64 = 32.0;
const SEP_H: f64 = 9.0;
const PAD_Y: f64 = 5.0;
const PAD_X: f64 = 5.0;
const RADIUS: f64 = 8.0;

#[derive(Debug, Clone)]
pub enum MenuEntry {
    Item {
        id: usize,
        label: String,
        icon: Option<&'static str>,
        checked: bool,
        destructive: bool,
    },
    /// Horizontal divider line between menu groups (shared by themed popup menus).
    #[allow(dead_code)]
    Separator,
}

#[derive(Debug, Clone)]
pub struct PopupMenu {
    pub entries: Vec<MenuEntry>,
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub min_w: f64,
    pub hover: Option<usize>,
    pub rect: Rect,
    pub item_rects: Vec<(Rect, usize)>,
    pub max_visible_h: f64,
    pub scroll: f64,
    pub max_scroll: f64,
}

impl PopupMenu {
    pub fn new(anchor_x: f64, anchor_y: f64, min_w: f64, entries: Vec<MenuEntry>) -> Self {
        Self {
            entries,
            anchor_x,
            anchor_y,
            min_w,
            hover: None,
            rect: Rect::default(),
            item_rects: Vec::new(),
            max_visible_h: 320.0,
            scroll: 0.0,
            max_scroll: 0.0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        icons: &Icons,
        pal: Palette,
        win_w: f64,
        win_h: f64,
        s: f64,
    ) {
        let dark = settings_window::dark_mode();
        let contrast = settings_window::high_contrast();
        let has_icons = self
            .entries
            .iter()
            .any(|e| matches!(e, MenuEntry::Item { icon: Some(_), .. }));
        let has_checks = self
            .entries
            .iter()
            .any(|e| matches!(e, MenuEntry::Item { checked: true, .. }));
        let lead_w = if has_icons || has_checks {
            24.0 * s
        } else {
            0.0
        };

        let fmt = graphics.system_text((12.5 * s) as f32, 400.0).ok();
        let mut widest = self.min_w * s;
        let mut total_h = PAD_Y * 2.0 * s;
        for entry in &self.entries {
            match entry {
                MenuEntry::Item { label, .. } => {
                    let tw = fmt
                        .as_ref()
                        .and_then(|f| Text::new(graphics, label, f, 0.0).ok())
                        .map_or(label.chars().count() as f64 * 7.0 * s, |t| t.width);
                    widest = widest.max(PAD_X * 2.0 * s + lead_w + tw + 26.0 * s);
                    total_h += ITEM_H * s;
                }
                MenuEntry::Separator => total_h += SEP_H * s,
            }
        }
        let max_w = (win_w - 16.0 * s).max(120.0 * s);
        let menu_w = widest.clamp(140.0 * s, max_w.min(340.0 * s));
        let max_h = (win_h - 24.0 * s).min(360.0 * s).max(60.0 * s);
        self.max_visible_h = max_h;
        let menu_h = total_h.min(max_h);
        self.max_scroll = (total_h - menu_h).max(0.0);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);

        // Position anchored inside the window without clipping off-screen.
        let mut mx = self.anchor_x;
        let mut my = self.anchor_y;
        if mx + menu_w > win_w - 8.0 * s {
            mx = (win_w - menu_w - 8.0 * s).max(8.0 * s);
        }
        if mx < 8.0 * s {
            mx = 8.0 * s;
        }
        if my + menu_h > win_h - 8.0 * s {
            my = (self.anchor_y - menu_h).max(8.0 * s);
            if my + menu_h > win_h - 8.0 * s {
                my = (win_h - menu_h - 8.0 * s).max(8.0 * s);
            }
        }
        if my < 8.0 * s {
            my = 8.0 * s;
        }
        let r = Rect::new(mx, my, menu_w, menu_h);
        self.rect = r;

        // Soft elevation shadow.
        let shadow_a = if contrast {
            0.0
        } else if dark {
            0.42
        } else {
            0.16
        };
        if shadow_a > 0.0 {
            let _ = paint::pill(
                ctx,
                r.x - 1.0 * s,
                r.y + 4.0 * s,
                r.w + 2.0 * s,
                r.h + 2.0 * s,
                (RADIUS + 2.0) * s,
                color(0.0, 0.0, 0.0, shadow_a),
            );
        }
        // Opaque base derived from Isle's theme palette so background content never bleeds through.
        let surface_bg = if contrast {
            pal.background
        } else if dark {
            color(0.165, 0.165, 0.165, 1.0)
        } else {
            color(0.985, 0.985, 0.985, 1.0)
        };
        let _ = paint::pill(ctx, r.x, r.y, r.w, r.h, RADIUS * s, surface_bg);
        let border = if contrast {
            pal.text
        } else if dark {
            color(1.0, 1.0, 1.0, 0.12)
        } else {
            color(0.0, 0.0, 0.0, 0.12)
        };
        let _ = paint::outline_pill(ctx, [r.x, r.y, r.w, r.h], RADIUS * s, border, 1.0);

        self.item_rects.clear();
        let danger = color(look::RED[0], look::RED[1], look::RED[2], 1.0);
        unsafe {
            ctx.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: r.x as f32,
                    top: (r.y + 2.0 * s) as f32,
                    right: r.right() as f32,
                    bottom: (r.bottom() - 2.0 * s) as f32,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
        let mut cy = r.y + PAD_Y * s - self.scroll;
        for entry in &self.entries {
            match entry {
                MenuEntry::Separator => {
                    let ly = cy + (SEP_H * s) / 2.0;
                    let _ = paint::pill(
                        ctx,
                        r.x + 10.0 * s,
                        ly,
                        r.w - 20.0 * s,
                        1.0,
                        0.0,
                        pal.separator,
                    );
                    cy += SEP_H * s;
                }
                MenuEntry::Item {
                    id,
                    label,
                    icon,
                    checked,
                    destructive,
                } => {
                    let ir = Rect::new(r.x + PAD_X * s, cy, r.w - PAD_X * 2.0 * s, ITEM_H * s);
                    let hot = self.hover == Some(*id);
                    if hot {
                        let fill = if *destructive && !contrast {
                            color(look::RED[0], look::RED[1], look::RED[2], 0.16)
                        } else if contrast {
                            pal.nav_on
                        } else if dark {
                            color(1.0, 1.0, 1.0, 0.09)
                        } else {
                            color(0.0, 0.0, 0.0, 0.06)
                        };
                        let _ = paint::pill(ctx, ir.x, ir.y, ir.w, ir.h, 5.0 * s, fill);
                    }
                    let fg: D2D1_COLOR_F = if hot && contrast {
                        pal.on_accent
                    } else if *destructive && !contrast {
                        danger
                    } else {
                        pal.text
                    };
                    if *checked {
                        let bar_h = 14.0 * s;
                        let _ = paint::pill(
                            ctx,
                            ir.x + 2.0 * s,
                            ir.y + (ir.h - bar_h) / 2.0,
                            3.0 * s,
                            bar_h,
                            1.5 * s,
                            pal.accent,
                        );
                    }
                    let icon_s = 14.0 * s;
                    if let Some(name) = icon {
                        let ic = if *destructive && !contrast {
                            danger
                        } else if *checked {
                            pal.accent
                        } else {
                            fg
                        };
                        icons.draw_colored(
                            ctx,
                            name,
                            ir.x + 10.0 * s,
                            ir.y + (ir.h - icon_s) / 2.0,
                            icon_s,
                            if *destructive || *checked { 0.96 } else { 0.85 },
                            [f64::from(ic.r), f64::from(ic.g), f64::from(ic.b)],
                        );
                    } else if *checked {
                        icons.draw_colored(
                            ctx,
                            "isle-check-symbolic",
                            ir.x + 10.0 * s,
                            ir.y + (ir.h - icon_s) / 2.0,
                            icon_s,
                            1.0,
                            [
                                f64::from(pal.accent.r),
                                f64::from(pal.accent.g),
                                f64::from(pal.accent.b),
                            ],
                        );
                    }
                    let tx = ir.x + 10.0 * s + lead_w;
                    let tw = (ir.right() - tx - 10.0 * s).max(12.0);
                    if let Some(ref f) = fmt
                        && let Ok(line) = Text::fitted(graphics, label, f, 0.0, tw)
                    {
                        let _ = line.draw(ctx, tx, ir.y + (ir.h - line.height) / 2.0, fg);
                    }
                    self.item_rects.push((ir, *id));
                    cy += ITEM_H * s;
                }
            }
        }
        unsafe { ctx.PopAxisAlignedClip() };
    }

    pub fn on_move(&mut self, x: f64, y: f64) -> bool {
        let next = self
            .item_rects
            .iter()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, id)| *id);
        let changed = next != self.hover;
        self.hover = next;
        changed
    }

    pub fn on_wheel(&mut self, delta: i32, s: f64) -> bool {
        if self.max_scroll <= 0.5 {
            return false;
        }
        let prev = self.scroll;
        self.scroll =
            (self.scroll - f64::from(delta) / 120.0 * ITEM_H * s).clamp(0.0, self.max_scroll);
        (self.scroll - prev).abs() > 0.1
    }

    /// Returns `Some(id)` when an item is clicked, `None` when clicked outside (caller closes).
    pub fn click(&self, x: f64, y: f64) -> Option<usize> {
        self.item_rects
            .iter()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, id)| *id)
    }

    /// Handles Up/Down/Enter/Escape. Returns `(handled, picked_id, close)`.
    pub fn on_key(&mut self, vk: u16) -> (bool, Option<usize>, bool) {
        let ids: Vec<usize> = self
            .entries
            .iter()
            .filter_map(|e| match e {
                MenuEntry::Item { id, .. } => Some(*id),
                MenuEntry::Separator => None,
            })
            .collect();
        match vk {
            v if v == VK_ESCAPE.0 => (true, None, true),
            v if v == VK_DOWN.0 => {
                if !ids.is_empty() {
                    let cur = self.hover.and_then(|h| ids.iter().position(|&id| id == h));
                    let next = cur.map_or(0, |i| (i + 1) % ids.len());
                    self.hover = Some(ids[next]);
                }
                (true, None, false)
            }
            v if v == VK_UP.0 => {
                if !ids.is_empty() {
                    let cur = self.hover.and_then(|h| ids.iter().position(|&id| id == h));
                    let next = cur.map_or(ids.len() - 1, |i| (i + ids.len() - 1) % ids.len());
                    self.hover = Some(ids[next]);
                }
                (true, None, false)
            }
            v if v == VK_RETURN.0 => (true, self.hover, true),
            _ => (true, None, false),
        }
    }
}
