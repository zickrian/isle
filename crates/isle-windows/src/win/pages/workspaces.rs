// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Compact expanded-notch Workspaces quick launcher.
//!
//! Layout follows the reference design (saved workspaces, overlapping real app icon stacks,
//! one-click play buttons, Create / Manage footer) while strictly inheriting Isle's original
//! `Cx` / `Glass` / `Black` / High Contrast palette, `look::accent()`, typography, and `HOVER`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, ID2D1Bitmap1, ID2D1DeviceContext5,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use super::apps::{faded, scroll_by};
use super::{Action, Cx, HOVER, Rect};
use crate::look;
use crate::win::paint;
use crate::win::text::Style;
use crate::win::workspace::AppIconPixels;
use crate::workspace::{Entry, EntryKind, LaunchProgress, LaunchSummary, Profile};

const PAGE_TOP: f64 = 6.0;
const HEADER_H: f64 = 24.0;
const ROW_H: f64 = 48.0;
const ROW_GAP: f64 = 6.0;
const CARD_R: f64 = 12.0;
const TILE: f64 = 30.0;
const TILE_R: f64 = 8.0;
const FOOT_H: f64 = 28.0;
const MAX_STACK_ICONS: usize = 4;

/// Actions emitted by the Workspaces page inside the expanded notch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Launch(String),
    Cancel,
    Create,
    #[allow(dead_code)]
    Capture,
    Manage,
}

/// Draw state for the optional Workspaces tab.
#[derive(Default)]
pub struct WorkspacesPage {
    pub enabled: bool,
    pub profiles: Vec<Profile>,
    pub progress: Option<LaunchProgress>,
    pub last_summary: Option<LaunchSummary>,
    bitmaps: RefCell<HashMap<String, ID2D1Bitmap1>>,
    scroll: Cell<f64>,
    max_scroll: Cell<f64>,
    view: Cell<f64>,
}

impl WorkspacesPage {
    pub fn available(&self) -> bool {
        self.enabled
    }

    pub fn ticks(&self) -> bool {
        self.progress.is_some()
    }

    pub fn news(&self) -> bool {
        self.progress.is_some()
    }

    pub fn scroll(&self, delta: i32) -> bool {
        scroll_by(&self.scroll, self.max_scroll.get(), self.view.get(), delta)
    }

    pub fn sync_icons(
        &self,
        ctx: &ID2D1DeviceContext5,
        icons: &HashMap<String, Option<AppIconPixels>>,
    ) {
        let mut map = self.bitmaps.borrow_mut();
        for (key, maybe) in icons {
            if let Some(px) = maybe
                && !map.contains_key(key)
            {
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
                    ctx.CreateBitmap(
                        D2D_SIZE_U {
                            width: px.width,
                            height: px.height,
                        },
                        Some(px.data.as_ptr().cast()),
                        px.width * 4,
                        &props,
                    )
                } {
                    map.insert(key.clone(), bmp);
                }
            }
        }
    }

    pub fn draw(&self, cx: &Cx, area: Rect) {
        let y = area.y + cx.px(PAGE_TOP);
        let header_h = cx.px(HEADER_H);
        let foot_h = cx.px(FOOT_H);
        let foot_y = area.bottom() - foot_h;

        // Header: "Workspaces" or live launch progress / summary.
        if let Some(p) = &self.progress {
            let cancel_w = cx.px(62.0);
            let cancel_h = cx.px(22.0);
            let cancel_rect = Rect::new(
                area.right() - cancel_w,
                y + (header_h - cancel_h) / 2.0,
                cancel_w,
                cancel_h,
            );
            let text = if p.desktop_total > 1 {
                format!(
                    "Desktop {}/{}: {} ({}/{})",
                    p.desktop_index.max(1),
                    p.desktop_total,
                    p.desktop_name,
                    p.done,
                    p.total
                )
            } else {
                format!(
                    "Launching {} ({}/{})\u{2026}",
                    p.profile_name, p.done, p.total
                )
            };
            let room = (cancel_rect.x - area.x - cx.px(8.0)).max(80.0);
            if let Some(line) = cx.fitted(&text, Style::Small, room) {
                let _ = line.draw(
                    cx.context,
                    area.x,
                    y + (header_h - line.height) / 2.0,
                    cx.white(0.95),
                );
            }
            let lit = cx.hover(cancel_rect, HOVER);
            cx.pill(
                cancel_rect,
                cancel_rect.h / 2.0,
                cx.rgba(look::accent(), 0.28 + 0.1 * lit),
            );
            if let Some(word) = cx.line("Cancel", Style::Tiny) {
                cx.button_word(cancel_rect, &word, cx.white(0.96));
            }
            cx.target(cancel_rect, Action::Workspaces(Ask::Cancel));
        } else {
            let heading = match &self.last_summary {
                Some(s) => s.title(),
                None => "Workspaces".into(),
            };
            let color = match &self.last_summary {
                Some(s) if !s.is_clean() => cx.rgba(look::ORANGE, 0.95),
                Some(_) => cx.rgba(look::GREEN, 0.95),
                None => cx.white(0.95),
            };
            if let Some(line) = cx.fitted(&heading, Style::RowTitle, area.w) {
                let _ = line.draw(
                    cx.context,
                    area.x,
                    y + (header_h - line.height) / 2.0,
                    color,
                );
            }
        }

        // Scrollable profile list.
        let list_top = y + header_h + cx.px(6.0);
        let list_area = Rect::new(
            area.x,
            list_top,
            area.w,
            (foot_y - list_top - cx.px(8.0)).max(0.0),
        );

        if self.profiles.is_empty() {
            self.max_scroll.set(0.0);
            self.scroll.set(0.0);
            let icon_s = cx.px(22.0);
            let (mx, my) = list_area.middle();
            cx.icon(
                "isle-workspaces",
                mx - icon_s / 2.0,
                my - icon_s - cx.px(4.0),
                icon_s,
                0.55,
            );
            if let Some(msg) = cx.fitted(
                "Create a workspace or capture open windows",
                Style::SmallQuiet,
                list_area.w,
            ) {
                let _ = msg.draw(
                    cx.context,
                    mx - msg.width / 2.0,
                    my + cx.px(4.0),
                    cx.white(if cx.glass { 0.72 } else { 0.56 }),
                );
            }
        } else {
            let row_h = cx.px(ROW_H);
            let row_gap = cx.px(ROW_GAP);
            let total_h = self.profiles.len() as f64 * row_h
                + self.profiles.len().saturating_sub(1) as f64 * row_gap;
            let overflow = (total_h - list_area.h).max(0.0);
            self.max_scroll.set(overflow);
            self.view.set(list_area.h);
            let scroll = self.scroll.get().clamp(0.0, overflow);
            self.scroll.set(scroll);

            let bmps = self.bitmaps.borrow();
            let accent = look::accent();
            faded(cx, list_area, scroll > 0.0, scroll < overflow, || {
                let mut row_y = list_area.y - scroll;
                for (idx, profile) in self.profiles.iter().enumerate() {
                    if row_y + row_h < list_area.y {
                        row_y += row_h + row_gap;
                        continue;
                    }
                    if row_y > list_area.bottom() {
                        break;
                    }
                    let row = Rect::new(list_area.x, row_y, list_area.w, row_h);
                    let launching = self
                        .progress
                        .as_ref()
                        .is_some_and(|p| p.profile_id == profile.id);
                    let lit = cx.hover(row, HOVER);
                    let fill = if launching {
                        cx.rgba(accent, 0.16 + 0.06 * lit)
                    } else if cx.glass {
                        cx.white(0.07 + 0.05 * lit)
                    } else {
                        let g = (26.0 + 10.0 * lit) / 255.0;
                        cx.rgba([g, g, (28.0 + 10.0 * lit) / 255.0], 1.0)
                    };
                    let radius = cx.px(CARD_R);
                    cx.pill(row, radius, fill);
                    if launching {
                        let _ = paint::outline_pill(
                            cx.context,
                            [row.x, row.y, row.w, row.h],
                            radius - 0.5,
                            cx.rgba(accent, 0.5),
                            1.0,
                        );
                    } else if cx.glass {
                        let _ = paint::outline_pill(
                            cx.context,
                            [row.x, row.y, row.w, row.h],
                            radius - 0.5,
                            cx.white(0.1),
                            1.0,
                        );
                    } else if idx == 0 && lit == 0.0 {
                        // Subtle resting hairline on first item without forcing a hardcoded tint.
                        let _ = paint::outline_pill(
                            cx.context,
                            [row.x, row.y, row.w, row.h],
                            radius - 0.5,
                            cx.white(0.06),
                            1.0,
                        );
                    }

                    // Rounded workspace icon tile.
                    let tile_s = cx.px(TILE);
                    let tile = Rect::new(
                        row.x + cx.px(10.0),
                        row.y + (row.h - tile_s) / 2.0,
                        tile_s,
                        tile_s,
                    );
                    cx.pill(
                        tile,
                        cx.px(TILE_R),
                        if launching {
                            cx.rgba(accent, 0.25)
                        } else {
                            cx.white(if cx.glass { 0.12 } else { 0.08 })
                        },
                    );
                    let icon_s = cx.px(15.0);
                    let icon_name = if profile.icon.is_empty() {
                        "isle-workspaces"
                    } else {
                        match profile.icon.as_str() {
                            "isle-code" => "isle-code",
                            "isle-globe" => "isle-globe",
                            _ => "isle-workspaces",
                        }
                    };
                    if launching {
                        cx.icons.draw_colored(
                            cx.context,
                            icon_name,
                            tile.x + (tile.w - icon_s) / 2.0,
                            tile.y + (tile.h - icon_s) / 2.0,
                            icon_s,
                            cx.alpha,
                            accent,
                        );
                    } else {
                        cx.icon(
                            icon_name,
                            tile.x + (tile.w - icon_s) / 2.0,
                            tile.y + (tile.h - icon_s) / 2.0,
                            icon_s,
                            0.88,
                        );
                    }

                    // Compact play/launch button on right.
                    let play_s = cx.px(28.0);
                    let play_rect = Rect::new(
                        row.right() - cx.px(10.0) - play_s,
                        row.y + (row.h - play_s) / 2.0,
                        play_s,
                        play_s,
                    );
                    let play_lit = cx.hover(play_rect, HOVER);
                    cx.pill(
                        play_rect,
                        cx.px(8.0),
                        if launching || play_lit > 0.0 {
                            cx.rgba(
                                accent,
                                if launching {
                                    0.35
                                } else {
                                    0.22 + 0.12 * play_lit
                                },
                            )
                        } else {
                            cx.white(if cx.glass { 0.12 } else { 0.09 })
                        },
                    );
                    let play_icon = cx.px(11.0);
                    cx.icon(
                        if launching {
                            "isle-stop-symbolic"
                        } else {
                            "isle-play-symbolic"
                        },
                        play_rect.x + (play_rect.w - play_icon) / 2.0,
                        play_rect.y + (play_rect.h - play_icon) / 2.0,
                        play_icon,
                        0.95,
                    );

                    // Overlapping real app icon stack just left of play button.
                    let stack_entries: Vec<&Entry> = profile
                        .desktops
                        .iter()
                        .flat_map(|g| g.entries.iter())
                        .take(MAX_STACK_ICONS)
                        .collect();
                    let icon_pill = cx.px(20.0);
                    let icon_step = cx.px(15.0);
                    let stack_w = if stack_entries.is_empty() {
                        0.0
                    } else {
                        icon_pill + (stack_entries.len() - 1) as f64 * icon_step
                    };
                    let stack_x = play_rect.x - cx.px(10.0) - stack_w;
                    let stack_y = row.y + (row.h - icon_pill) / 2.0;
                    for (i, entry) in stack_entries.iter().enumerate() {
                        let ix = stack_x + i as f64 * icon_step;
                        let ir = Rect::new(ix, stack_y, icon_pill, icon_pill);
                        cx.pill(ir, cx.px(5.0), cx.rgba([0.1, 0.1, 0.11], 0.92));
                        let _ = paint::outline_pill(
                            cx.context,
                            [ir.x, ir.y, ir.w, ir.h],
                            cx.px(5.0),
                            cx.white(0.14),
                            1.0,
                        );
                        if let Some(bmp) = bmps.get(&entry.target) {
                            let pad = cx.px(2.0);
                            let _ = paint::draw_cover_in(
                                cx.context,
                                bmp,
                                [ir.x + pad, ir.y + pad, ir.w - 2.0 * pad, ir.h - 2.0 * pad],
                                cx.px(3.0),
                                cx.alpha,
                            );
                        } else {
                            let fallback = match entry.kind {
                                EntryKind::Url => "isle-globe",
                                EntryKind::Folder => "isle-folder",
                                EntryKind::File => "isle-file",
                                _ => "isle-apps",
                            };
                            let fs = cx.px(11.0);
                            cx.icon(
                                fallback,
                                ir.x + (ir.w - fs) / 2.0,
                                ir.y + (ir.h - fs) / 2.0,
                                fs,
                                0.72,
                            );
                        }
                    }

                    // Name + metadata left of icon stack.
                    let text_x = tile.right() + cx.px(11.0);
                    let right_bound = if stack_w > 0.0 {
                        stack_x - cx.px(10.0)
                    } else {
                        play_rect.x - cx.px(10.0)
                    };
                    let text_w = (right_bound - text_x).max(48.0);
                    if let Some(title) = cx.fitted(&profile.name, Style::DeviceName, text_w) {
                        let _ = title.draw(cx.context, text_x, row.y + cx.px(8.0), cx.white(0.95));
                    }
                    let meta = profile.summary_meta();
                    if let Some(sub) = cx.fitted(&meta, Style::DeviceStatus, text_w) {
                        let _ = sub.draw(
                            cx.context,
                            text_x,
                            row.y + cx.px(26.0),
                            cx.white(if cx.glass { 0.72 } else { 0.56 }),
                        );
                    }

                    if launching {
                        cx.target(play_rect, Action::Workspaces(Ask::Cancel));
                    } else {
                        cx.target(row, Action::Workspaces(Ask::Launch(profile.id.clone())));
                    }
                    row_y += row_h + row_gap;
                }
            });
        }

        // Bottom bar: + Create workspace | Manage workspaces.
        let half_gap = cx.px(8.0);
        let btn_w = (area.w - half_gap) / 2.0;
        let create_rect = Rect::new(area.x, foot_y, btn_w, foot_h);
        let manage_rect = Rect::new(create_rect.right() + half_gap, foot_y, btn_w, foot_h);

        draw_footer_btn(
            cx,
            create_rect,
            "isle-plus-symbolic",
            "Create workspace",
            Ask::Create,
        );
        draw_footer_btn(
            cx,
            manage_rect,
            "isle-settings",
            "Manage workspaces",
            Ask::Manage,
        );
    }
}

fn draw_footer_btn(cx: &Cx, rect: Rect, icon: &'static str, word: &str, ask: Ask) {
    let lit = cx.hover(rect, HOVER);
    let fill = if cx.glass {
        cx.white(0.09 + 0.06 * lit)
    } else {
        cx.white(0.07 + 0.06 * lit)
    };
    cx.pill(rect, cx.px(8.0), fill);
    if cx.glass {
        let _ = paint::outline_pill(
            cx.context,
            [rect.x, rect.y, rect.w, rect.h],
            cx.px(8.0),
            cx.white(0.11),
            1.0,
        );
    }
    if let Some(txt) = cx.fitted(word, Style::PillSmall, rect.w - cx.px(28.0)) {
        let icon_s = cx.px(12.0);
        let gap = cx.px(6.0);
        let total_w = icon_s + gap + txt.width;
        let start_x = rect.x + (rect.w - total_w) / 2.0;
        cx.icon(
            icon,
            start_x,
            rect.y + (rect.h - icon_s) / 2.0,
            icon_s,
            0.85,
        );
        let _ = txt.draw(
            cx.context,
            start_x + icon_s + gap,
            rect.y + (rect.h - txt.height) / 2.0,
            cx.white(0.92),
        );
    }
    cx.target(rect, Action::Workspaces(ask));
}
