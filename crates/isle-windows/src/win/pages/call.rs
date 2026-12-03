// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Call page (gnome-extension/src/pages/call.js): the call's window live at the left (you and whoever you call),
//! its app, kind and length beside it, and two round controls under them, Mute and Open. It has a tab only during a
//! call: the first, its phone green.
//!
//! The live window is Windows' own copy of it (a DWM thumbnail), drawn by the compositor straight from what is on
//! screen: nothing is captured, and the copy only exists while the page is shown and settled (while the island moves
//! it waits, dark, as Windows can't move it with the island's frames). Windows draws such a copy over the island's
//! own drawing and can't round its corners, so the live preview's corners are square; under the pointer it dims, the
//! "go to the call" mark showing through. The island stays in screen captures and shared screens while it shows:
//! Windows can leave out only a whole window, and an island missing from a stream each time it opens on a call is
//! worse than a preview seen in it. Settings' "Hide Isle from screen captures" is the user's to turn on.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, ID2D1Bitmap1,
};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE,
    DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DWMWA_EXTENDED_FRAME_BOUNDS,
    DwmGetWindowAttribute, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail,
    DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsWindow, IsWindowVisible};
use windows::core::Interface;

use super::{Action, Cx, Rect};
use crate::call::{PREVIEW_HEIGHT, cover, preview_width};
use crate::win::call::{Icon, Now};
use crate::win::paint;
use crate::win::text::Style;

/// The preview's corners (PREVIEW_RADIUS) and its fill until the window shows (`.isle-call-preview`: #1c1c1e, black
/// at 0.3 on glass); its edge, white at 0.1 (`_repaintCorners`).
const PREVIEW_RADIUS: f64 = 14.0;
const PREVIEW_FILL: [f64; 3] = rgb(0x1c, 0x1c, 0x1e);
/// The app's icon in it while there is no live window (`.isle-call-placeholder`'s 40 px icon).
const PLACEHOLDER_ICON: f64 = 40.0;
/// The mark over it under the pointer: a 16 px "open" icon, 9 px round it, on black at 0.55
/// (`.isle-call-preview-hover`). The live window can't be drawn over: it dims to 0.45 instead, the mark showing
/// through as if over it.
const HOVER_ICON: f64 = 16.0;
const HOVER_PADDING: f64 = 9.0;
const HOVER_SHOWS: u8 = 115;
/// The page's spacing between the preview and the side (22); the head's icon (20) and its gap to the name (8,
/// `.isle-call-head`); 2 px between the side's rows (`.isle-call-side`); 5 between the kind, the dot and the length,
/// and 1 in (`.isle-call-status`).
const SPACING: f64 = 22.0;
const HEAD_ICON: f64 = 20.0;
const HEAD_SPACING: f64 = 8.0;
const SIDE_SPACING: f64 = 2.0;
const STATUS_SPACING: f64 = 5.0;
const STATUS_INSET: f64 = 1.0;
/// The controls: 14 px above them, 18 apart (`.isle-call-controls`); each a 40 px round button with an 18 px icon
/// (`.isle-call-control`), its caption 5 px below it (`.isle-call-control-box`).
const CONTROLS_TOP: f64 = 14.0;
const CONTROLS_SPACING: f64 = 18.0;
const CONTROL: f64 = 40.0;
const CONTROL_ICON: f64 = 18.0;
const CONTROL_SPACING: f64 = 5.0;
/// A control that can't be used is this faint, on black and on glass (DISABLED_OPACITY and
/// DISABLED_OPACITY_SEE_THROUGH in widgets.js).
const DISABLED: [f64; 2] = [90.0 / 255.0, 105.0 / 255.0];
/// Mute while on (`.isle-call-control:checked`): white (#e6e6e6 under the pointer) with a black icon on black; on
/// glass Windows' accent (where GNOME has its own blue), its icon as Windows writes on the accent.
const CHECKED_HOVER: [f64; 3] = rgb(0xe6, 0xe6, 0xe6);

const fn rgb(r: u8, g: u8, b: u8) -> [f64; 3] {
    [r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0]
}

/// The call's green (`.isle-call-icon`, `.isle-call-duration`, `.isle-tab-call`): #30d158, #64dc82 on glass.
pub fn green(glass: bool) -> [f64; 3] {
    if glass {
        rgb(0x64, 0xdc, 0x82)
    } else {
        crate::look::GREEN
    }
}

/// A muted call's microphone (`.isle-call-muted`): #ff453a, #ff968d on glass.
pub fn red(glass: bool) -> [f64; 3] {
    if glass {
        rgb(0xff, 0x96, 0x8d)
    } else {
        crate::look::RED
    }
}

/// What a click on the page asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Mute or unmute the microphone.
    Mute,
    /// Back to the call: its window to the front, the island closed.
    Open,
}

/// Windows' live copy of the call's window on the island.
struct Live {
    id: isize,
    source: isize,
}

pub struct CallPage {
    /// The call, while one is on.
    pub view: Option<Now>,
    /// Settings → Live preview.
    pub preview: bool,
    island: HWND,
    live: RefCell<Option<Live>>,
    /// Whether the frame being drawn placed the live copy (else it goes once the frame is done).
    placed: Cell<bool>,
    /// The app's icon on the island's device: which icon, on which device.
    icon: RefCell<Option<(u64, usize, ID2D1Bitmap1)>>,
}

impl CallPage {
    /// The drawing device was made anew (the graphics card reset or replaced): the app's icon made on the old one is
    /// let go of, and made again on the new one as it is next drawn.
    pub fn forget_device(&self) {
        self.icon.replace(None);
    }

    pub fn new(island: HWND, preview: bool) -> Self {
        Self {
            view: None,
            preview,
            island,
            live: RefCell::default(),
            placed: Cell::new(false),
            icon: RefCell::default(),
        }
    }

    /// Its tab shows only during a call.
    pub fn available(&self) -> bool {
        self.view.is_some()
    }

    /// The call's length moves with the seconds.
    pub fn ticks(&self) -> bool {
        self.view.is_some()
    }

    /// Until just after the call's length turns its next second (`_tick`).
    pub fn next_tick(&self) -> Option<Duration> {
        let call = self.view.as_ref()?;
        let into = call.since.elapsed().as_millis() % 1000;
        Some(Duration::from_millis((1000 - into) as u64 + 10))
    }

    /// A frame was drawn: the live copy goes unless the page placed it (it only exists while shown).
    pub fn settle(&self) {
        if !self.placed.replace(false) {
            self.hide();
        }
    }

    fn hide(&self) {
        if let Some(live) = self.live.borrow_mut().take() {
            unsafe {
                let _ = DwmUnregisterThumbnail(live.id);
            }
        }
    }

    pub fn draw(&self, cx: &Cx, area: Rect) {
        let Some(call) = &self.view else {
            return;
        };
        let frame = if self.preview {
            frame_of(call.window)
        } else {
            None
        };
        let wide = preview_width(frame.map(|f| f.size()));
        let tall = PREVIEW_HEIGHT;
        let (_, middle) = area.middle();
        let preview = Rect::new(
            area.x.round(),
            (middle - cx.px(tall) / 2.0).round(),
            cx.px(wide).round(),
            cx.px(tall).round(),
        );
        let reachable = exists(call.window);
        let hovered = reachable && cx.hovered(preview);
        let radius = cx.px(PREVIEW_RADIUS);
        let fill = if cx.glass {
            cx.rgba([0.0; 3], 0.3)
        } else {
            cx.rgba(PREVIEW_FILL, 1.0)
        };
        cx.pill(preview, radius, fill);
        // The live copy, once the page is settled; until then the window waits, dark.
        let live = frame.is_some_and(|frame| cx.live && self.place(&frame, preview, hovered));
        if frame.is_none() || (cx.live && !live) {
            let size = cx.px(PLACEHOLDER_ICON);
            let (x, y) = preview.middle();
            self.app_icon(cx, call, x - size / 2.0, y - size / 2.0, size);
        }
        if hovered {
            let (x, y) = preview.middle();
            let mark = cx.px(HOVER_ICON + 2.0 * HOVER_PADDING);
            let _ = paint::circle(cx.context, x, y, mark / 2.0, cx.rgba([0.0; 3], 0.55));
            let icon = cx.px(HOVER_ICON);
            cx.icon(
                "isle-open-symbolic",
                x - icon / 2.0,
                y - icon / 2.0,
                icon,
                1.0,
            );
        }
        let _ = paint::outline_pill(
            cx.context,
            [preview.x, preview.y, preview.w, preview.h],
            radius,
            cx.white(0.1),
            cx.scale,
        );
        if reachable {
            cx.target(preview, Action::Call(Ask::Open));
        }
        self.draw_side(cx, call, area, preview.right() + cx.px(SPACING), reachable);
    }

    /// The app, the kind and length, and the controls, centred down the side.
    fn draw_side(&self, cx: &Cx, call: &Now, area: Rect, x: f64, reachable: bool) {
        let width = (area.right() - x).max(1.0);
        let head_icon = cx.px(HEAD_ICON);
        let elapsed = cx.now.saturating_duration_since(call.since).as_millis() as i64;
        let (Some(name), Some(kind), Some(dot), Some(length)) = (
            cx.fitted(
                &call.name,
                Style::TrackTitle,
                (width - head_icon - cx.px(HEAD_SPACING)).max(1.0),
            ),
            cx.line(
                if call.video {
                    "Video call"
                } else {
                    "Voice call"
                },
                Style::TrackSubtitle,
            ),
            cx.line("\u{b7}", Style::TrackSubtitle),
            cx.line(&crate::timer::clock(elapsed), Style::RowTitle),
        ) else {
            return;
        };
        let captions = [
            cx.line(if call.muted { "Muted" } else { "Mute" }, Style::Caption),
            cx.line("Open", Style::Caption),
        ];
        let caption_height = captions
            .iter()
            .flatten()
            .map(|c| c.height)
            .fold(0.0, f64::max);
        let head = name.height.max(head_icon);
        let status = kind.height.max(length.height);
        let control = cx.px(CONTROL);
        let total = head
            + cx.px(SIDE_SPACING)
            + status
            + cx.px(SIDE_SPACING + CONTROLS_TOP)
            + control
            + cx.px(CONTROL_SPACING)
            + caption_height;
        let mut y = (area.middle().1 - total / 2.0).round();
        self.app_icon(cx, call, x, y + (head - head_icon) / 2.0, head_icon);
        let _ = name.draw(
            cx.context,
            x + head_icon + cx.px(HEAD_SPACING),
            y + (head - name.height) / 2.0,
            cx.white(1.0),
        );
        y += head + cx.px(SIDE_SPACING);
        let quiet = cx.white(if cx.glass { 0.7 } else { 0.55 });
        let mut at = x + cx.px(STATUS_INSET);
        let _ = kind.draw(cx.context, at, y, quiet);
        at += kind.width + cx.px(STATUS_SPACING);
        let _ = dot.draw(cx.context, at, y, quiet);
        at += dot.width + cx.px(STATUS_SPACING);
        let _ = length.draw(cx.context, at, y, cx.rgba(green(cx.glass), 1.0));
        y += status + cx.px(SIDE_SPACING + CONTROLS_TOP);
        let mut at = x;
        let controls = [
            (
                if call.muted {
                    "isle-mic-off-symbolic"
                } else {
                    "isle-mic-symbolic"
                },
                call.muted,
                true,
                Ask::Mute,
            ),
            ("isle-open-symbolic", false, reachable, Ask::Open),
        ];
        let ink = cx.white(if cx.glass { 0.73 } else { 0.6 });
        for ((icon, checked, enabled, ask), caption) in controls.into_iter().zip(captions) {
            let box_width = control.max(caption.as_ref().map(|c| c.width).unwrap_or(0.0));
            let rect = Rect::new(at + (box_width - control) / 2.0, y, control, control);
            control_button(cx, rect, icon, checked, enabled, ask);
            if let Some(caption) = caption {
                let _ = caption.draw(
                    cx.context,
                    at + (box_width - caption.width) / 2.0,
                    y + control + cx.px(CONTROL_SPACING),
                    ink,
                );
            }
            at += box_width + cx.px(CONTROLS_SPACING);
        }
    }

    /// The app's icon `size` pixels square, or the phone when it has none (`gicon ?? isle-phone-symbolic`).
    fn app_icon(&self, cx: &Cx, call: &Now, x: f64, y: f64, size: f64) {
        match call.icon.as_ref().and_then(|icon| self.bitmap(cx, icon)) {
            Some(bitmap) => {
                let _ = paint::draw_cover(cx.context, &bitmap, x, y, size, 0.0, cx.alpha);
            }
            None => cx.icon("isle-phone-symbolic", x, y, size, 1.0),
        }
    }

    /// `icon` on the island's device, made once per icon (again on another device).
    fn bitmap(&self, cx: &Cx, icon: &Arc<Icon>) -> Option<ID2D1Bitmap1> {
        let device = unsafe { cx.context.GetDevice() }.ok()?.as_raw() as usize;
        if let Some((id, on, bitmap)) = &*self.icon.borrow()
            && *id == icon.id
            && *on == device
        {
            return Some(bitmap.clone());
        }
        let properties = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            ..Default::default()
        };
        let bitmap = unsafe {
            cx.context.CreateBitmap(
                D2D_SIZE_U {
                    width: icon.width,
                    height: icon.height,
                },
                Some(icon.pixels.as_ptr().cast()),
                icon.width * 4,
                &properties,
            )
        }
        .ok()?;
        *self.icon.borrow_mut() = Some((icon.id, device, bitmap.clone()));
        Some(bitmap)
    }

    /// Windows' live copy of the call's window in `rect`, filling it from the window's middle; dimmed under the
    /// pointer. Whether it is there.
    fn place(&self, frame: &Frame, rect: Rect, hovered: bool) -> bool {
        let mut live = self.live.borrow_mut();
        if live.as_ref().is_some_and(|l| l.source != frame.window) {
            drop(live);
            self.hide();
            live = self.live.borrow_mut();
        }
        if live.is_none() {
            let Ok(id) =
                (unsafe { DwmRegisterThumbnail(self.island, HWND(frame.window as *mut _)) })
            else {
                return false;
            };
            *live = Some(Live {
                id,
                source: frame.window,
            });
        }
        let Some(thumbnail) = live.as_ref() else {
            return false;
        };
        // Windows' copy is measured as its app sees itself: a program unaware of the display's scale draws at its
        // own size, smaller than the window measures on screen.
        let (sx, sy) = match unsafe { DwmQueryThumbnailSourceSize(thumbnail.id) } {
            Ok(size) if size.cx > 0 && size.cy > 0 => (
                f64::from(size.cx) / f64::from(frame.outer.0.max(1)),
                f64::from(size.cy) / f64::from(frame.outer.1.max(1)),
            ),
            _ => (1.0, 1.0),
        };
        let [left, top, right, bottom] = cover(
            [
                f64::from(frame.within.left) * sx,
                f64::from(frame.within.top) * sy,
                f64::from(frame.within.right) * sx,
                f64::from(frame.within.bottom) * sy,
            ],
            rect.w / rect.h.max(1.0),
        );
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_RECTSOURCE
                | DWM_TNP_OPACITY
                | DWM_TNP_VISIBLE
                | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: RECT {
                left: rect.x.round() as i32,
                top: rect.y.round() as i32,
                right: rect.right().round() as i32,
                bottom: rect.bottom().round() as i32,
            },
            rcSource: RECT {
                left: left.round() as i32,
                top: top.round() as i32,
                right: right.round() as i32,
                bottom: bottom.round() as i32,
            },
            opacity: if hovered { HOVER_SHOWS } else { 255 },
            fVisible: true.into(),
            fSourceClientAreaOnly: false.into(),
        };
        let shown = unsafe { DwmUpdateThumbnailProperties(thumbnail.id, &properties) }.is_ok();
        self.placed.set(shown);
        shown
    }
}

impl Drop for CallPage {
    fn drop(&mut self) {
        self.hide();
    }
}

/// A round control with its icon (`.isle-call-control`): Mute white (accent on glass) while on.
fn control_button(cx: &Cx, rect: Rect, icon: &'static str, checked: bool, enabled: bool, ask: Ask) {
    let faint = if enabled {
        1.0
    } else {
        DISABLED[usize::from(cx.glass)]
    };
    let fill = cx.hover_fill(rect, |hover| match (checked, cx.glass, hover && enabled) {
        (true, false, false) => cx.rgba([1.0; 3], faint),
        (true, false, true) => cx.rgba(CHECKED_HOVER, faint),
        (true, true, false) => cx.rgba(crate::look::accent(), faint),
        (true, true, true) => cx.rgba(crate::look::accent_hover(), faint),
        (false, true, false) => cx.white(0.14 * faint),
        (false, true, true) => cx.white(0.2 * faint),
        (false, false, false) => cx.rgba([0.173, 0.173, 0.18], faint),
        (false, false, true) => cx.rgba([0.227, 0.227, 0.235], faint),
    });
    cx.pill(rect, rect.h / 2.0, fill);
    let size = cx.px(CONTROL_ICON);
    let (x, y) = rect.middle();
    let (x, y) = (x - size / 2.0, y - size / 2.0);
    if checked {
        let ink = if cx.glass {
            crate::look::on_accent()
        } else {
            [0.0; 3]
        };
        cx.icons
            .draw_colored(cx.context, icon, x, y, size, cx.alpha * faint, ink);
    } else {
        cx.icon(icon, x, y, size, faint);
    }
    if enabled {
        cx.target(rect, Action::Call(ask));
    }
}

/// The call's window as the preview takes it: its frame (without its shadow) within the window's own rectangle,
/// where Windows' copy of it is measured from, and that rectangle's size, all in the screen's pixels.
#[derive(Clone, Copy)]
struct Frame {
    window: isize,
    within: RECT,
    outer: (i32, i32),
}

impl Frame {
    fn size(&self) -> (f64, f64) {
        (
            f64::from(self.within.right - self.within.left),
            f64::from(self.within.bottom - self.within.top),
        )
    }
}

fn exists(window: isize) -> bool {
    window != 0 && unsafe { IsWindow(Some(HWND(window as *mut _))) }.as_bool()
}

/// The call's window, while it is there, shown and not minimized (a window hidden or minimized has no live
/// picture: one put away to the notification area, say).
fn frame_of(window: isize) -> Option<Frame> {
    if !exists(window) {
        return None;
    }
    let hwnd = HWND(window as *mut _);
    unsafe {
        if IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let mut outer = RECT::default();
        GetWindowRect(hwnd, &mut outer).ok()?;
        let mut frame = outer;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut frame).cast(),
            size_of::<RECT>() as u32,
        );
        let within = RECT {
            left: frame.left - outer.left,
            top: frame.top - outer.top,
            right: frame.right - outer.left,
            bottom: frame.bottom - outer.top,
        };
        (within.right > within.left && within.bottom > within.top).then_some(Frame {
            window,
            within,
            outer: (outer.right - outer.left, outer.bottom - outer.top),
        })
    }
}
