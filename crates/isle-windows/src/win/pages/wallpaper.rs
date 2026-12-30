// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Compact expanded-notch Wallpaper quick switcher.
//!
//! Layout follows the reference carousel design while strictly inheriting Isle's original
//! `Cx` / `Glass` / `Black` / High Contrast palette, `look::accent()`, typography, and `HOVER`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1,
    ID2D1Bitmap1, ID2D1DeviceContext5,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use super::apps::{faded, scroll_by};
use super::{Action, Cx, HOVER, Rect};
use crate::look;
use crate::motion::Curve;
use crate::wallpaper::WallpaperItem;
use crate::win::paint;
use crate::win::text::Style;
use crate::win::wallpaper::ThumbPixels;

const PAGE_TOP: f64 = 6.0;
const HEADER_H: f64 = 24.0;
const HEADER_GAP: f64 = 6.0;
const HERO_H: f64 = 66.0;
const HERO_THUMB_W: f64 = 112.0;
const ROW_GAP: f64 = 8.0;
const FILTER_H: f64 = 24.0;
const FILTER_GAP: f64 = 7.0;
const CAROUSEL_H: f64 = 68.0;
const CAROUSEL_VISIBLE: usize = 5;
const ARROW_W: f64 = 24.0;
const FOOT_H: f64 = 30.0;
/// Exact natural content height (CSS px) required so header, hero card, filter pills,
/// horizontal carousel, and footer action bar are all visible simultaneously with zero scrolling.
#[cfg(test)]
const NATURAL_HEIGHT: f64 = PAGE_TOP
    + HEADER_H
    + HEADER_GAP
    + HERO_H
    + ROW_GAP
    + FILTER_H
    + FILTER_GAP
    + CAROUSEL_H
    + ROW_GAP
    + FOOT_H;
const EDGE_FADE: f64 = 22.0;
const SCROLL_ANIM: Duration = Duration::from_millis(180);
const DRAG_THRESHOLD: f64 = 5.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Select(String),
    ToggleFav(PathBuf),
    FilterFavourites(bool),
    Prev,
    Next,
    Apply,
    Browse,
}

#[derive(Default)]
pub struct WallpaperPanel {
    pub open: bool,
    pub show_favourites: bool,
    pub favourites_tab: bool,
    pub current: Option<WallpaperItem>,
    pub current_is_fav: bool,
    pub items: Vec<WallpaperItem>,
    pub selected_key: Option<String>,
    pub status: Option<(String, bool)>,
    scroll_x: Cell<f64>,
    target_x: Cell<f64>,
    max_scroll_x: Cell<f64>,
    anim_from_x: Cell<f64>,
    anim_at: Cell<Option<Instant>>,
    tile_step: Cell<f64>,
    v_scroll: Cell<f64>,
    v_max_scroll: Cell<f64>,
    v_view: Cell<f64>,
    strip_rect: Cell<Rect>,
    drag_active: Cell<bool>,
    drag_moved: Cell<bool>,
    drag_start_x: Cell<f64>,
    drag_origin_scroll: Cell<f64>,
    bitmaps: RefCell<HashMap<String, ID2D1Bitmap1>>,
}

impl WallpaperPanel {
    pub fn upload_thumb(&self, context: &ID2D1DeviceContext5, key: &str, thumb: &ThumbPixels) {
        if self.bitmaps.borrow().contains_key(key) {
            return;
        }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            ..Default::default()
        };
        if let Ok(bmp) = unsafe {
            context.CreateBitmap(
                D2D_SIZE_U {
                    width: thumb.width,
                    height: thumb.height,
                },
                Some(thumb.data.as_ptr().cast()),
                thumb.width * 4,
                &props,
            )
        } {
            self.bitmaps.borrow_mut().insert(key.to_owned(), bmp);
        }
    }

    #[allow(dead_code)]
    pub fn clear_bitmaps(&self) {
        self.bitmaps.borrow_mut().clear();
    }

    pub fn sync_thumbs(
        &self,
        context: &ID2D1DeviceContext5,
        thumbs: &HashMap<String, Option<ThumbPixels>>,
    ) {
        if let Some(ref cur) = self.current
            && let Some(Some(px)) = thumbs.get(&cur.key)
        {
            self.upload_thumb(context, &cur.key, px);
        }
        for item in &self.items {
            if let Some(Some(px)) = thumbs.get(&item.key) {
                self.upload_thumb(context, &item.key, px);
            }
        }
    }

    pub fn reset_scroll(&self) {
        self.scroll_x.set(0.0);
        self.target_x.set(0.0);
        self.max_scroll_x.set(0.0);
        self.anim_at.set(None);
        self.v_scroll.set(0.0);
        self.v_max_scroll.set(0.0);
    }

    pub fn moving(&self, now: Instant) -> bool {
        self.anim_at
            .get()
            .is_some_and(|at| now.duration_since(at) < SCROLL_ANIM)
    }

    fn current_scroll_x(&self, now: Instant) -> f64 {
        let max = self.max_scroll_x.get();
        let target = self.target_x.get().clamp(0.0, max);
        self.target_x.set(target);
        if let Some(at) = self.anim_at.get() {
            let t = (now.duration_since(at).as_secs_f64() / SCROLL_ANIM.as_secs_f64()).min(1.0);
            let from = self.anim_from_x.get();
            let eased = from + (target - from) * Curve::OutCubic.at(t);
            if t >= 1.0 {
                self.anim_at.set(None);
                self.scroll_x.set(target);
                return target;
            }
            self.scroll_x.set(eased.clamp(0.0, max));
            return self.scroll_x.get();
        }
        let clamped = self.scroll_x.get().clamp(0.0, max);
        self.scroll_x.set(clamped);
        clamped
    }

    fn animate_to_x(&self, next: f64, now: Instant) {
        let max = self.max_scroll_x.get();
        let cur = self.current_scroll_x(now);
        let clamped = next.clamp(0.0, max);
        self.anim_from_x.set(cur);
        self.target_x.set(clamped);
        if (clamped - cur).abs() > 0.25 {
            self.anim_at.set(Some(now));
        } else {
            self.scroll_x.set(clamped);
            self.anim_at.set(None);
        }
    }

    pub fn step(&self, delta: isize, now: Instant) {
        if self.items.len() <= CAROUSEL_VISIBLE {
            self.reset_scroll();
            return;
        }
        let step = self.tile_step.get().max(1.0);
        let cur = self.target_x.get();
        self.animate_to_x(cur + delta as f64 * step, now);
    }

    /// Scrolls horizontally only as needed to keep `key` fully visible in the carousel strip.
    pub fn ensure_visible(&self, key: &str, now: Instant) {
        let Some(idx) = self.items.iter().position(|i| i.key == key) else {
            return;
        };
        let strip = self.strip_rect.get();
        let step = self.tile_step.get();
        if strip.w <= 1.0 || step <= 1.0 {
            return;
        }
        let item_left = idx as f64 * step;
        let item_right = item_left + step;
        let cur = self.target_x.get();
        if item_left < cur {
            self.animate_to_x(item_left, now);
        } else if item_right > cur + strip.w {
            self.animate_to_x(item_right - strip.w, now);
        }
    }

    /// Begins a potential click-and-drag pan inside the carousel strip.
    pub fn press(&self, x: f64, y: f64) -> bool {
        let strip = self.strip_rect.get();
        if strip.w > 0.0 && strip.contains(x, y) && self.max_scroll_x.get() > 0.5 {
            self.drag_active.set(true);
            self.drag_moved.set(false);
            self.drag_start_x.set(x);
            self.drag_origin_scroll.set(self.scroll_x.get());
            true
        } else {
            false
        }
    }

    /// Updates horizontal carousel scroll while dragging. Returns `true` when panning moved.
    pub fn drag_move(&self, x: f64) -> bool {
        if !self.drag_active.get() {
            return false;
        }
        let dx = x - self.drag_start_x.get();
        if !self.drag_moved.get() && dx.abs() < DRAG_THRESHOLD {
            return false;
        }
        self.drag_moved.set(true);
        let max = self.max_scroll_x.get();
        let next = (self.drag_origin_scroll.get() - dx).clamp(0.0, max);
        self.scroll_x.set(next);
        self.target_x.set(next);
        self.anim_at.set(None);
        true
    }

    /// Ends drag interaction. Returns `true` if a real drag happened (caller suppresses click).
    pub fn release(&self) -> bool {
        let was_drag = self.drag_active.replace(false) && self.drag_moved.replace(false);
        self.drag_moved.set(false);
        was_drag
    }

    /// Handles vertical (`WM_MOUSEWHEEL`) and horizontal (`WM_MOUSEHWHEEL`) wheel/touchpad gestures.
    /// Returns `true` when consumed so events never fall through to Shelf or collapse the notch.
    pub fn wheel(&self, delta: i32, horizontal: bool, x: f64, y: f64, now: Instant) -> bool {
        let strip = self.strip_rect.get();
        let over_carousel = strip.w > 0.0 && strip.contains(x, y);
        let has_h_overflow = self.max_scroll_x.get() > 0.5;
        let has_v_overflow = self.v_max_scroll.get() > 0.5;

        if horizontal || over_carousel || (!has_v_overflow && has_h_overflow) {
            if has_h_overflow {
                let step = self.tile_step.get().max(64.0);
                // Positive WM_MOUSEHWHEEL scrolls right; negative WM_MOUSEWHEEL scrolls down/right.
                let signed = if horizontal {
                    f64::from(delta)
                } else {
                    -f64::from(delta)
                };
                let by = signed / 120.0 * step * 1.1;
                let cur = self.target_x.get();
                self.animate_to_x(cur + by, now);
            }
            return true;
        }

        if has_v_overflow {
            let _ = scroll_by(
                &self.v_scroll,
                self.v_max_scroll.get(),
                self.v_view.get(),
                delta,
            );
            return true;
        }
        true
    }

    /// Returns items currently visible in the horizontal carousel (plus small lookahead) for lazy
    /// thumbnail decoding without loading entire large collections eagerly.
    pub fn visible_items(&self) -> Vec<WallpaperItem> {
        if self.items.is_empty() {
            return Vec::new();
        }
        let step = self.tile_step.get().max(1.0);
        let start = (self.target_x.get() / step).floor().max(0.0) as usize;
        let from = start.saturating_sub(2);
        let to = (start + CAROUSEL_VISIBLE + 4).min(self.items.len());
        self.items[from..to].to_vec()
    }

    pub fn selected_item(&self) -> Option<&WallpaperItem> {
        if let Some(ref key) = self.selected_key
            && let Some(found) = self.items.iter().find(|i| &i.key == key)
        {
            return Some(found);
        }
        self.items.first().or(self.current.as_ref())
    }

    pub fn draw(&self, cx: &Cx, area: Rect) {
        let gap = cx.px(ROW_GAP);
        let header_h = cx.px(HEADER_H);
        let hero_h = cx.px(HERO_H).min((area.h * 0.34).max(cx.px(44.0)));
        let filt_h = cx.px(FILTER_H);
        let car_h = cx.px(CAROUSEL_H);
        let foot_h = cx.px(FOOT_H);
        let natural_h = cx.px(PAGE_TOP)
            + header_h
            + cx.px(HEADER_GAP)
            + hero_h
            + gap
            + filt_h
            + cx.px(FILTER_GAP)
            + car_h
            + gap
            + foot_h;
        let v_max = (natural_h - area.h).max(0.0);
        self.v_max_scroll.set(v_max);
        self.v_view.set(area.h);
        let v_scroll = self.v_scroll.get().clamp(0.0, v_max);
        self.v_scroll.set(v_scroll);

        let draw_inner = || {
            let mut y = area.y + cx.px(PAGE_TOP) - v_scroll;

            // Header: "Wallpapers" + optional live status on right.
            if let Some(line) = cx.fitted("Wallpapers", Style::RowTitle, area.w * 0.5) {
                let _ = line.draw(
                    cx.context,
                    area.x,
                    y + (header_h - line.height) / 2.0,
                    cx.white(0.95),
                );
            }
            if let Some((ref msg, ok)) = self.status {
                let col = if ok {
                    cx.rgba(look::GREEN, 0.92)
                } else {
                    cx.rgba(look::RED, 0.92)
                };
                if let Some(line) = cx.fitted(msg, Style::Tiny, area.w * 0.5) {
                    let _ = line.draw(
                        cx.context,
                        area.right() - line.width,
                        y + (header_h - line.height) / 2.0,
                        col,
                    );
                }
            }
            y += header_h + cx.px(HEADER_GAP);

            // Current wallpaper hero card matching Isle's card treatment.
            let hero = Rect::new(area.x, y, area.w, hero_h);
            let card_fill = if cx.glass {
                cx.white(0.08)
            } else {
                cx.rgba([28.0 / 255.0, 28.0 / 255.0, 30.0 / 255.0], 1.0)
            };
            let card_r = cx.px(10.0);
            cx.pill(hero, card_r, card_fill);
            if cx.glass {
                let _ = paint::outline_pill(
                    cx.context,
                    [hero.x, hero.y, hero.w, hero.h],
                    card_r - 0.5,
                    cx.white(0.1),
                    1.0,
                );
            }
            let pad = cx.px(6.0);
            let thumb_w = cx.px(HERO_THUMB_W);
            let thumb_rect = Rect::new(hero.x + pad, hero.y + pad, thumb_w, hero.h - 2.0 * pad);
            let cur_item = self.current.as_ref().or_else(|| self.selected_item());
            draw_thumb(cx, thumb_rect, cx.px(6.0), cur_item, &self.bitmaps.borrow());

            let fav_size = cx.px(26.0);
            let fav_rect = Rect::new(
                hero.right() - pad - fav_size,
                hero.y + (hero.h - fav_size) / 2.0,
                fav_size,
                fav_size,
            );
            let text_x = thumb_rect.right() + cx.px(10.0);
            let text_w = (fav_rect.x - text_x - cx.px(6.0)).max(40.0);
            if let Some(item) = cur_item {
                if let Some(lbl) = cx.fitted("Current wallpaper", Style::Tiny, text_w) {
                    let _ = lbl.draw(
                        cx.context,
                        text_x,
                        hero.y + cx.px(7.0),
                        cx.white(if cx.glass { 0.65 } else { 0.5 }),
                    );
                }
                if let Some(name) = cx.fitted(&item.name, Style::Small, text_w) {
                    let _ = name.draw(cx.context, text_x, hero.y + cx.px(22.0), cx.white(0.95));
                }
                let detail = item.resolution_text().unwrap_or_else(|| item.detail_line());
                if let Some(meta) = cx.fitted(&detail, Style::Tiny, text_w) {
                    let _ = meta.draw(
                        cx.context,
                        text_x,
                        hero.y + cx.px(38.0),
                        cx.white(if cx.glass { 0.65 } else { 0.5 }),
                    );
                }
                let lit = cx.hover(fav_rect, HOVER);
                cx.pill(fav_rect, fav_rect.h / 2.0, cx.white(0.06 + 0.08 * lit));
                let icon_s = cx.px(13.0);
                if self.current_is_fav {
                    let accent = look::accent();
                    cx.icons.draw_colored(
                        cx.context,
                        "isle-heart-fill",
                        fav_rect.x + (fav_rect.w - icon_s) / 2.0,
                        fav_rect.y + (fav_rect.h - icon_s) / 2.0,
                        icon_s,
                        cx.alpha,
                        accent,
                    );
                } else {
                    cx.icon(
                        "isle-heart",
                        fav_rect.x + (fav_rect.w - icon_s) / 2.0,
                        fav_rect.y + (fav_rect.h - icon_s) / 2.0,
                        icon_s,
                        0.78,
                    );
                }
                cx.target(
                    fav_rect,
                    Action::WallpaperQuick(Ask::ToggleFav(item.path.clone())),
                );
            } else if let Some(msg) =
                cx.fitted("No wallpaper detected yet", Style::SmallQuiet, text_w)
            {
                let _ = msg.draw(
                    cx.context,
                    text_x,
                    hero.y + (hero.h - msg.height) / 2.0,
                    cx.white(0.6),
                );
            }
            y += hero_h + gap;

            // Segmented filter pills: Recently used | Favourites + subtle collection range indicator.
            let rec_rect = Rect::new(area.x, y, cx.px(100.0), filt_h);
            draw_filter_pill(
                cx,
                rec_rect,
                "Recently used",
                !self.favourites_tab,
                Ask::FilterFavourites(false),
            );
            if self.show_favourites {
                let fav_tab_rect = Rect::new(rec_rect.right() + cx.px(6.0), y, cx.px(88.0), filt_h);
                draw_filter_pill(
                    cx,
                    fav_tab_rect,
                    "Favourites",
                    self.favourites_tab,
                    Ask::FilterFavourites(true),
                );
            }
            let scroll_x_preview = self.current_scroll_x(cx.now);
            if self.items.len() > CAROUSEL_VISIBLE {
                let step = self.tile_step.get().max(1.0);
                let first = (scroll_x_preview / step).round() as usize + 1;
                let last = (first + CAROUSEL_VISIBLE - 1).min(self.items.len());
                let counter = format!("{first}\u{2013}{last} of {}", self.items.len());
                if let Some(line) = cx.line(&counter, Style::Tiny) {
                    let _ = line.draw(
                        cx.context,
                        area.right() - line.width,
                        y + (filt_h - line.height) / 2.0,
                        cx.white(if cx.glass { 0.6 } else { 0.48 }),
                    );
                }
            }
            y += filt_h + cx.px(FILTER_GAP);

            // Bottom action bar position (follows natural height when scrolling vertically).
            let foot_y = if v_max > 0.5 {
                y + car_h + gap
            } else {
                area.bottom() - foot_h
            };

            // Horizontal thumbnail carousel with < and > arrows.
            let car_h = if v_max > 0.5 {
                car_h
            } else {
                car_h.min((foot_y - y - gap).max(cx.px(32.0)))
            };
            let arrow_w = cx.px(ARROW_W);
            let prev_rect = Rect::new(area.x, y, arrow_w, car_h);
            let next_rect = Rect::new(area.right() - arrow_w, y, arrow_w, car_h);
            let strip_x = prev_rect.right() + cx.px(4.0);
            let strip_w = (next_rect.x - strip_x - cx.px(4.0)).max(80.0);
            let strip = Rect::new(strip_x, y, strip_w, car_h);
            self.strip_rect.set(strip);

            let tile_gap = cx.px(6.0);
            let tile_w =
                (strip_w - tile_gap * (CAROUSEL_VISIBLE - 1) as f64) / CAROUSEL_VISIBLE as f64;
            let step = tile_w + tile_gap;
            self.tile_step.set(step);
            let content_w = if self.items.is_empty() {
                0.0
            } else {
                self.items.len() as f64 * tile_w
                    + self.items.len().saturating_sub(1) as f64 * tile_gap
            };
            let max_x = (content_w - strip_w).max(0.0);
            self.max_scroll_x.set(max_x);
            let scroll_x = self.current_scroll_x(cx.now);

            let can_prev = scroll_x > 0.5;
            let can_next = scroll_x < max_x - 0.5;
            draw_arrow(
                cx,
                prev_rect,
                "isle-chevron-left-symbolic",
                can_prev,
                Ask::Prev,
            );
            draw_arrow(
                cx,
                next_rect,
                "isle-chevron-right-symbolic",
                can_next,
                Ask::Next,
            );

            if self.items.is_empty() {
                let hint = if self.favourites_tab {
                    "No favourite wallpapers yet"
                } else {
                    "Click Browse collection to add a folder"
                };
                if let Some(msg) = cx.fitted(hint, Style::SmallQuiet, strip_w) {
                    let _ = msg.draw(
                        cx.context,
                        strip_x + (strip_w - msg.width) / 2.0,
                        y + (car_h - msg.height) / 2.0,
                        cx.white(if cx.glass { 0.65 } else { 0.5 }),
                    );
                }
            } else {
                let first_idx = (scroll_x / step).floor().max(0.0) as usize;
                let last_idx = ((scroll_x + strip_w) / step).ceil().max(0.0) as usize;
                let selected = self
                    .selected_key
                    .as_deref()
                    .or_else(|| self.items.first().map(|i| i.key.as_str()));
                let bmps = self.bitmaps.borrow();
                unsafe {
                    cx.context.PushAxisAlignedClip(
                        &D2D_RECT_F {
                            left: strip.x as f32,
                            top: strip.y as f32,
                            right: strip.right() as f32,
                            bottom: strip.bottom() as f32,
                        },
                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                }
                let end = last_idx.min(self.items.len().saturating_sub(1));
                for (idx, item) in self.items.iter().enumerate().take(end + 1).skip(first_idx) {
                    let tr = Rect::new(strip_x + idx as f64 * step - scroll_x, y, tile_w, car_h);
                    let is_sel = selected == Some(item.key.as_str());
                    draw_thumb(cx, tr, cx.px(7.0), Some(item), &bmps);
                    let lit = cx.hover(tr, HOVER);
                    if is_sel {
                        let _ = paint::outline_pill(
                            cx.context,
                            [tr.x, tr.y, tr.w, tr.h],
                            cx.px(7.0),
                            cx.rgba(look::accent(), 1.0),
                            cx.px(2.0).max(1.5),
                        );
                    } else if lit > 0.0 {
                        let _ = paint::outline_pill(
                            cx.context,
                            [tr.x, tr.y, tr.w, tr.h],
                            cx.px(7.0),
                            cx.white(0.35 * lit),
                            1.0,
                        );
                    }
                    // Only hit-test the visible portion inside the carousel strip.
                    let hit_left = tr.x.max(strip.x);
                    let hit_right = tr.right().min(strip.right());
                    if hit_right > hit_left {
                        cx.target(
                            Rect::new(hit_left, tr.y, hit_right - hit_left, tr.h),
                            Action::WallpaperQuick(Ask::Select(item.key.clone())),
                        );
                    }
                }
                // Edge fade masks on clipped carousel strip when more items lie past either end.
                let fade_w = cx.px(EDGE_FADE).min(strip.w * 0.14);
                let left_fade = scroll_x > 1.0;
                let right_fade = scroll_x < max_x - 1.0;
                if left_fade || right_fade {
                    let bg_rgb = if cx.glass {
                        [0.08, 0.08, 0.09]
                    } else {
                        [0.0, 0.0, 0.0]
                    };
                    if left_fade {
                        let _ = paint::sideways_pill(
                            cx.context,
                            [strip.x, strip.y, fade_w, strip.h],
                            0.0,
                            (0.0, 1.0),
                            (
                                paint::color(
                                    bg_rgb[0],
                                    bg_rgb[1],
                                    bg_rgb[2],
                                    if cx.glass { 0.45 } else { 0.72 },
                                ),
                                paint::color(bg_rgb[0], bg_rgb[1], bg_rgb[2], 0.0),
                            ),
                        );
                    }
                    if right_fade {
                        let _ = paint::sideways_pill(
                            cx.context,
                            [strip.right() - fade_w, strip.y, fade_w, strip.h],
                            0.0,
                            (0.0, 1.0),
                            (
                                paint::color(bg_rgb[0], bg_rgb[1], bg_rgb[2], 0.0),
                                paint::color(
                                    bg_rgb[0],
                                    bg_rgb[1],
                                    bg_rgb[2],
                                    if cx.glass { 0.45 } else { 0.72 },
                                ),
                            ),
                        );
                    }
                }
                unsafe { cx.context.PopAxisAlignedClip() };
            }

            // Bottom 2-button bar: Apply (Isle accent) | Browse collection.
            let half_gap = cx.px(8.0);
            let btn_w = (area.w - half_gap) / 2.0;
            let apply_rect = Rect::new(area.x, foot_y, btn_w, foot_h);
            let browse_rect = Rect::new(apply_rect.right() + half_gap, foot_y, btn_w, foot_h);

            let a_lit = cx.hover(apply_rect, HOVER);
            let accent = if a_lit > 0.0 {
                look::accent_hover()
            } else {
                look::accent()
            };
            cx.pill(apply_rect, cx.px(8.0), cx.rgba(accent, 1.0));
            if let Some(txt) = cx.line("Apply", Style::PillSmall) {
                cx.button_word(apply_rect, &txt, cx.rgba(look::on_accent(), 1.0));
            }
            cx.target(apply_rect, Action::WallpaperQuick(Ask::Apply));

            let b_lit = cx.hover(browse_rect, HOVER);
            let b_fill = if cx.glass {
                cx.white(0.11 + 0.07 * b_lit)
            } else {
                cx.white(0.08 + 0.07 * b_lit)
            };
            cx.pill(browse_rect, cx.px(8.0), b_fill);
            if cx.glass {
                let _ = paint::outline_pill(
                    cx.context,
                    [browse_rect.x, browse_rect.y, browse_rect.w, browse_rect.h],
                    cx.px(8.0),
                    cx.white(0.12),
                    1.0,
                );
            }
            if let Some(txt) = cx.line("Browse collection", Style::PillSmall) {
                cx.button_word(browse_rect, &txt, cx.white(0.92));
            }
            cx.target(browse_rect, Action::WallpaperQuick(Ask::Browse));
        };

        if v_max > 0.5 {
            faded(cx, area, v_scroll > 0.0, v_scroll < v_max, draw_inner);
        } else {
            draw_inner();
        }
    }
}

fn draw_filter_pill(cx: &Cx, rect: Rect, word: &str, active: bool, ask: Ask) {
    let lit = cx.hover(rect, HOVER);
    let accent = look::accent();
    let fill = if active {
        cx.rgba(accent, 0.18 + 0.06 * lit)
    } else {
        cx.white(0.05 + 0.06 * lit)
    };
    cx.pill(rect, rect.h / 2.0, fill);
    if active {
        let _ = paint::outline_pill(
            cx.context,
            [rect.x, rect.y, rect.w, rect.h],
            rect.h / 2.0,
            cx.rgba(accent, 0.55),
            1.0,
        );
    }
    if let Some(txt) = cx.line(word, Style::Tiny) {
        cx.button_word(
            rect,
            &txt,
            if active {
                cx.white(0.98)
            } else {
                cx.white(if cx.glass { 0.72 } else { 0.6 })
            },
        );
    }
    cx.target(rect, Action::WallpaperQuick(ask));
}

fn draw_arrow(cx: &Cx, rect: Rect, icon: &'static str, enabled: bool, ask: Ask) {
    let lit = if enabled { cx.hover(rect, HOVER) } else { 0.0 };
    if lit > 0.0 {
        cx.pill(rect, cx.px(6.0), cx.white(0.08 * lit));
    }
    let s = cx.px(13.0);
    cx.icon(
        icon,
        rect.x + (rect.w - s) / 2.0,
        rect.y + (rect.h - s) / 2.0,
        s,
        if enabled { 0.6 + 0.35 * lit } else { 0.22 },
    );
    if enabled {
        cx.target(rect, Action::WallpaperQuick(ask));
    }
}

fn draw_thumb(
    cx: &Cx,
    rect: Rect,
    radius: f64,
    item: Option<&WallpaperItem>,
    bitmaps: &HashMap<String, ID2D1Bitmap1>,
) {
    cx.pill(rect, radius, cx.white(0.06));
    let Some(item) = item else {
        return;
    };
    let Some(bmp) = bitmaps.get(&item.key) else {
        let icon_s = cx.px(15.0).min(rect.h * 0.5);
        if item.cloud_only {
            cx.icons.draw_colored(
                cx.context,
                "isle-cloud",
                rect.x + (rect.w - icon_s) / 2.0,
                rect.y + (rect.h - icon_s) / 2.0,
                icon_s,
                0.85,
                look::accent(),
            );
        } else if item.missing {
            cx.icon(
                "isle-warning-symbolic",
                rect.x + (rect.w - icon_s) / 2.0,
                rect.y + (rect.h - icon_s) / 2.0,
                icon_s,
                0.55,
            );
        } else {
            cx.icon(
                "isle-image",
                rect.x + (rect.w - icon_s) / 2.0,
                rect.y + (rect.h - icon_s) / 2.0,
                icon_s,
                0.35,
            );
        }
        return;
    };
    let _ = paint::draw_cover_in(
        cx.context,
        bmp,
        [rect.x, rect.y, rect.w, rect.h],
        radius,
        cx.alpha,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_items(count: usize) -> Vec<WallpaperItem> {
        (0..count)
            .map(|i| WallpaperItem {
                path: PathBuf::from(format!("C:\\walls\\img_{i}.png")),
                key: format!("c:\\walls\\img_{i}.png"),
                name: format!("img_{i}.png"),
                folder: "C:\\walls".into(),
                file_size: 1024,
                width: Some(1920),
                height: Some(1080),
                modified_secs: 0,
                cloud_only: false,
                missing: false,
            })
            .collect()
    }

    #[test]
    fn expanded_height_fits_all_content_without_vertical_scroll() {
        let allocated = crate::layout::PAGE_HEIGHT + crate::layout::WALLPAPER_GROWTH;
        assert_eq!(NATURAL_HEIGHT, crate::layout::WALLPAPER_PAGE_HEIGHT);
        assert!(
            allocated >= NATURAL_HEIGHT,
            "allocated height {allocated} < natural wallpaper panel height {NATURAL_HEIGHT}"
        );
        // Keep vertical footprint tight — no excessive empty space.
        assert!(allocated - NATURAL_HEIGHT <= 4.0);
    }

    #[test]
    fn wheel_scrolls_and_clamps_bounds_for_large_collections() {
        for count in [5, 20, 100, 500] {
            let panel = WallpaperPanel::default();
            let mut panel = panel;
            panel.items = sample_items(count);
            panel.tile_step.set(80.0);
            panel.strip_rect.set(Rect::new(0.0, 100.0, 314.0, 48.0));
            panel
                .max_scroll_x
                .set((count - CAROUSEL_VISIBLE) as f64 * 80.0);
            let now = Instant::now();

            // Wheel up at start clamps at 0.
            assert!(panel.wheel(120, false, 100.0, 120.0, now));
            assert_eq!(panel.target_x.get(), 0.0);

            // Wheel down advances forward (or stays 0 when all items already fit).
            assert!(panel.wheel(-120, false, 100.0, 120.0, now));
            if count > CAROUSEL_VISIBLE {
                assert!(panel.target_x.get() > 0.0);
            } else {
                assert_eq!(panel.target_x.get(), 0.0);
            }

            // Horizontal wheel right advances further (or stays clamped at end).
            let prev = panel.target_x.get();
            assert!(panel.wheel(120, true, 100.0, 120.0, now));
            if count > CAROUSEL_VISIBLE + 1 {
                assert!(panel.target_x.get() > prev);
            } else {
                assert_eq!(panel.target_x.get(), panel.max_scroll_x.get());
            }

            // Drag panning works cleanly for overflowing collections.
            if count > CAROUSEL_VISIBLE {
                panel.reset_scroll();
                panel
                    .max_scroll_x
                    .set((count - CAROUSEL_VISIBLE) as f64 * 80.0);
                assert!(panel.press(200.0, 120.0));
                assert!(panel.drag_move(120.0));
                assert!(panel.target_x.get() > 0.0);
                assert!(panel.release());
            }

            // Huge scroll clamps cleanly to max_scroll_x.
            panel.wheel(-120 * 1000, false, 100.0, 120.0, now);
            assert_eq!(panel.target_x.get(), panel.max_scroll_x.get());

            // Switching tabs resets scroll bounds cleanly.
            panel.reset_scroll();
            assert_eq!(panel.target_x.get(), 0.0);
        }
    }
}
