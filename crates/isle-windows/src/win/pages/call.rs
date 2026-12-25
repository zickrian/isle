// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, ID2D1Bitmap1,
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

use super::{Action, Cx, HOVER, Rect, mix};
use crate::call::{PREVIEW_HEIGHT, cover, preview_width};
use crate::motion::Curve;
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
/// (`.isle-call-preview-hover`).
const HOVER_ICON: f64 = 16.0;
const HOVER_PADDING: f64 = 9.0;
const HOVER_SHOWS: f64 = 115.0 / 255.0;
/// The window drawn as its frame: a 16 px bar, three 5 px dots 4 apart from 9 px in (`.isle-call-frame-bar`, `-dot`).
const FRAME_BAR: f64 = 16.0;
const FRAME_DOT: f64 = 5.0;
const FRAME_SPACING: f64 = 4.0;
const FRAME_PADDING: f64 = 9.0;
/// The page's spacing between the preview and the side (22); 12 px at least between the name and the length
/// (`.isle-call-head`); 2 px between the side's rows (`.isle-call-side`).
const SPACING: f64 = 22.0;
const HEAD_SPACING: f64 = 12.0;
const SIDE_SPACING: f64 = 2.0;
/// The controls: 16 px above them (`.isle-call-controls`); each a 26 px pill, 12 px in at its ends, a 14 px icon
/// and its caption 6 apart (`.isle-call-control`, `-control-box`).
const CONTROLS_TOP: f64 = 16.0;
const CONTROL: f64 = 26.0;
const CONTROL_PADDING: f64 = 12.0;
const CONTROL_ICON: f64 = 14.0;
const CONTROL_SPACING: f64 = 6.0;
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
        // Under the pointer it darkens behind a sign that it opens; pressed, a little more.
        let over = reachable && cx.hovered(preview);
        let lit = cx.light(preview.spot(), over, HOVER, Curve::InOutQuad);
        let content = &cx.dimmed(preview);
        let radius = cx.px(PREVIEW_RADIUS);
        let fill = if cx.glass {
            cx.rgba([0.0; 3], 0.3)
        } else {
            cx.rgba(PREVIEW_FILL, 1.0)
        };
        cx.pill(preview, radius, fill);
        // The live copy, once the page is settled; until then the window waits, dark.
        let live = frame.is_some_and(|frame| {
            let shows = 1.0 - (1.0 - HOVER_SHOWS) * lit;
            cx.live && self.place(&frame, preview, shows * content.alpha / cx.alpha.max(0.01))
        });
        if frame.is_none() || (cx.live && !live) {
            self.draw_frame(content, call, preview, radius);
        }
        if lit > 0.0 {
            let (x, y) = preview.middle();
            let mark = cx.px(HOVER_ICON + 2.0 * HOVER_PADDING);
            let _ = paint::circle(cx.context, x, y, mark / 2.0, cx.rgba([0.0; 3], 0.55 * lit));
            let icon = cx.px(HOVER_ICON);
            let (left, top) = (x - icon / 2.0, y - icon / 2.0);
            content.icon("isle-open-symbolic", left, top, icon, lit);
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

    /// The call's name with its length opposite it, the kind and app below, then Mute and Open call, centred down
    /// the side.
    fn draw_side(&self, cx: &Cx, call: &Now, area: Rect, x: f64, reachable: bool) {
        let width = (area.right() - x).max(1.0);
        let elapsed = cx.now.saturating_duration_since(call.since).as_millis() as i64;
        let Some(length) = cx.line(&crate::timer::clock(elapsed), Style::CallName) else {
            return;
        };
        // The length keeps the room its widest figures take, so the name never moves with the seconds.
        let (Some(name), Some(kind)) = (
            cx.fitted(
                &call.name,
                Style::CallName,
                (width - length.width.ceil() - cx.px(HEAD_SPACING)).max(1.0),
            ),
            cx.fitted(
                &crate::call::kind(call.video, &call.name, &call.app),
                Style::Caption,
                width,
            ),
        ) else {
            return;
        };
        let head = name.height.max(length.height);
        let control = cx.px(CONTROL);
        let total = head + cx.px(SIDE_SPACING) + kind.height + cx.px(CONTROLS_TOP) + control;
        let mut y = (area.middle().1 - total / 2.0).round();
        let _ = name.draw(cx.context, x, y + (head - name.height) / 2.0, cx.white(1.0));
        let _ = length.draw(
            cx.context,
            area.right() - length.width,
            y + (head - length.height) / 2.0,
            cx.rgba(green(cx.glass), 1.0),
        );
        y += head + cx.px(SIDE_SPACING);
        let quiet = cx.white(if cx.glass { 0.7 } else { 0.55 });
        let _ = kind.draw(cx.context, x, y, quiet);
        y += kind.height + cx.px(CONTROLS_TOP);
        // Mute where the name starts, Open call under the length.
        let mute = Control {
            icon: if call.muted {
                "isle-mic-off-symbolic"
            } else {
                "isle-mic-symbolic"
            },
            caption: if call.muted { "Muted" } else { "Mute" },
            paint: if call.muted {
                Paint::Checked
            } else {
                Paint::Plain
            },
            enabled: true,
            ask: Ask::Mute,
        };
        let open = Control {
            icon: "isle-open-symbolic",
            caption: "Open call",
            paint: Paint::Green,
            enabled: reachable,
            ask: Ask::Open,
        };
        let top = y.round();
        // As wide muted as not: nothing of it moves as it is turned.
        let wide = Control::width(cx, "Muted");
        mute.draw(cx, Rect::new(x, top, wide, control));
        let wide = Control::width(cx, open.caption);
        open.draw(cx, Rect::new(area.right() - wide, top, wide, control));
    }

    /// The call's window with no live copy of it: drawn as its frame, a bar with three dots over the app's icon
    /// (`.isle-call-frame-bar`, `-dot`).
    fn draw_frame(&self, cx: &Cx, call: &Now, preview: Rect, radius: f64) {
        let bar = cx.px(FRAME_BAR).round();
        // The bar keeps the preview's corners at its top: the preview's own shape, cut off under the bar.
        unsafe {
            cx.context.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: preview.x as f32,
                    top: preview.y as f32,
                    right: preview.right() as f32,
                    bottom: (preview.y + bar) as f32,
                },
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
        }
        cx.pill(preview, radius, cx.white(0.08));
        unsafe { cx.context.PopAxisAlignedClip() };
        let dot = cx.px(FRAME_DOT);
        for at in 0..3 {
            let _ = paint::circle(
                cx.context,
                preview.x
                    + cx.px(FRAME_PADDING)
                    + dot / 2.0
                    + f64::from(at) * (dot + cx.px(FRAME_SPACING)),
                preview.y + bar / 2.0,
                dot / 2.0,
                cx.white(0.4),
            );
        }
        let size = cx.px(PLACEHOLDER_ICON);
        let (x, _) = preview.middle();
        let y = preview.y + bar + (preview.h - bar) / 2.0;
        self.app_icon(cx, call, x - size / 2.0, y - size / 2.0, size);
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
    /// pointer to `shows` of itself. Whether it is there.
    fn place(&self, frame: &Frame, rect: Rect, shows: f64) -> bool {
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
            opacity: (255.0 * shows).round() as u8,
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

/// How a control is filled: grey, white while on (the accent on glass), or the call's green.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Paint {
    Plain,
    Checked,
    Green,
}

/// A labelled pill (`.isle-call-control`): its icon, then its caption.
struct Control {
    icon: &'static str,
    caption: &'static str,
    paint: Paint,
    enabled: bool,
    ask: Ask,
}

impl Control {
    /// As wide as its icon and caption with CONTROL_PADDING either side, whole pixels.
    fn width(cx: &Cx, caption: &str) -> f64 {
        let caption = cx
            .line(caption, Style::Small)
            .map_or(0.0, |text| text.width);
        (cx.px(2.0 * CONTROL_PADDING + CONTROL_ICON + CONTROL_SPACING) + caption).ceil()
    }

    fn draw(&self, cx: &Cx, rect: Rect) {
        let glass = cx.glass;
        let enabled = self.enabled;
        // One that can't be used is grey, whatever it is while it can.
        let paint = if enabled { self.paint } else { Paint::Plain };
        let fill = |paint: Paint, hover: bool| match (paint, glass, hover && enabled) {
            (Paint::Checked, false, false) => cx.rgba([1.0; 3], 1.0),
            (Paint::Checked, false, true) => cx.rgba(CHECKED_HOVER, 1.0),
            (Paint::Checked, true, false) => cx.rgba(crate::look::accent(), 1.0),
            (Paint::Checked, true, true) => cx.rgba(crate::look::accent_hover(), 1.0),
            (Paint::Green, false, false) => cx.rgba(green(false), 1.0),
            (Paint::Green, false, true) => cx.rgba(rgb(0x5c, 0xdb, 0x7a), 1.0),
            (Paint::Green, true, false) => cx.rgba(green(true), 1.0),
            (Paint::Green, true, true) => cx.rgba(rgb(0x84, 0xe5, 0x9c), 1.0),
            (Paint::Plain, true, false) => cx.white(0.14),
            (Paint::Plain, true, true) => cx.white(0.2),
            (Paint::Plain, false, false) => cx.rgba([0.173, 0.173, 0.18], 1.0),
            (Paint::Plain, false, true) => cx.rgba([0.227, 0.227, 0.235], 1.0),
        };
        let own = match self.paint {
            Paint::Plain => Paint::Checked,
            on => on,
        };
        let turned = cx.turned(rect, paint != Paint::Plain);
        let flat = cx.hover_fill(rect, |hover| {
            mix(fill(Paint::Plain, hover), fill(own, hover), turned)
        });
        cx.pill(rect, rect.h / 2.0, flat);
        // What is written on it: black on white and on green, Windows' own on its accent, else white (faint while
        // it can't be used).
        let ink = match (paint, glass) {
            (Paint::Plain, _) => [1.0; 3],
            (Paint::Checked, true) => crate::look::on_accent(),
            _ => [0.0; 3],
        };
        let shows = if enabled {
            1.0
        } else if glass {
            0.5
        } else {
            0.4
        };
        let size = cx.px(CONTROL_ICON);
        let (_, middle) = rect.middle();
        let caption = cx.line(self.caption, Style::Small);
        let lead = size + cx.px(CONTROL_SPACING);
        let content = lead + caption.as_ref().map_or(0.0, |caption| caption.width);
        let x = rect.x + (rect.w - content) / 2.0;
        cx.pressed(rect, content, || {
            cx.sign(rect, self.icon, (x + size / 2.0, middle), |icon, shown| {
                let opacity = cx.alpha * shows * shown;
                let top = middle - size / 2.0;
                cx.icons
                    .draw_colored(cx.context, icon, x, top, size, opacity, ink);
            });
            if let Some(caption) = &caption {
                let top = middle - caption.height / 2.0;
                let _ = caption.draw(cx.context, x + lead, top, cx.rgba(ink, shows));
            }
        });
        if enabled {
            cx.target(rect, Action::Call(self.ask.clone()));
        }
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
