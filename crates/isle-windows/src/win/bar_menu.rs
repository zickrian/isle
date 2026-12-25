// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The top bar's menus (`crate::quick` has what each holds and where): under a sign at the right, a card in the
//! island's own look (Black, or Glass as light as the island's) that does the job in place, as GNOME's Quick
//! Settings do: the volume's slider and mute, the microphone's users and mute, Wi-Fi's switch and the networks
//! nearby, the battery's time; the page of Windows' Settings for the rest last. Its window takes the keyboard while
//! open (Tab, the arrows, Enter, Escape) and closes as another is used or a press lands elsewhere; closed, it costs
//! nothing.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT,
    TrackMouseEvent, VK_DOWN, VK_ESCAPE, VK_LBUTTON, VK_LEFT, VK_RBUTTON, VK_RETURN, VK_RIGHT,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowRect, HWND_TOPMOST,
    IDC_ARROW, KillTimer, LoadCursorW, RegisterClassExW, SW_HIDE, SW_SHOW, SWP_NOACTIVATE,
    SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, WA_INACTIVE, WM_ACTIVATE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Interface, PCWSTR, Result, w};

use super::connectivity::Network;
use super::graphics::Graphics;
use super::icons::Icons;
use super::pages::{Cx, HOVER, Rect, mix};
use super::quick::{Found, Work};
use super::text::{Style, Texts};
use super::{App, paint};
use crate::bar::{self, Item};
use crate::battery::Place;
use crate::devices::Battery;
use crate::look;
use crate::motion::{Curve, Spot, Touches};
use crate::quick::{self, Act, BatteryState, Control, Menu, NetworkState, Sign};
use crate::settings::Look;
use crate::shape::Outline;

const WM_MOUSELEAVE: u32 = 0x02A3;
const CLASS: PCWSTR = w!("IsleBarMenu");
/// While open: whether a press landed elsewhere, or Escape.
const WATCH_TIMER: usize = 1;
const WATCH_MS: u32 = 50;
/// The head: from the card's edge to the sign, the sign's room, and the sign's size.
const HEAD: (f64, f64, f64) = (12.0, 30.0, 18.0);
/// A line's light under the pointer: how round.
const ROW_RADIUS: f64 = 8.0;

/// The apps using the microphone (each its name and its icon's key), and whether it is muted.
type Users = (Vec<(String, String)>, Option<bool>);
/// The apps' icons: as drawn, and as read (PNG), by key.
type Pictures<'a> = (
    &'a RefCell<HashMap<String, ID2D1Bitmap1>>,
    &'a HashMap<String, Arc<Vec<u8>>>,
);

/// The sign in the card's head, as its part of the bar shows it.
#[derive(Clone, PartialEq)]
enum Head {
    Microphone(bool),
    Volume(f32, bool),
    Network(Network),
    Battery(Option<Battery>),
}

/// What is open: whose card, what it holds, its sign, and its button in the bar (screen px).
#[derive(Clone, PartialEq)]
struct Open {
    item: Item,
    menu: Menu,
    head: Head,
    button: RECT,
    scale: f64,
    look: (Look, u8),
    /// The line under the pointer, and the one the keyboard is on.
    hover: Option<usize>,
    focus: Option<usize>,
    /// The line pressed (the slider's by its speaker).
    pressed: Option<usize>,
}

#[derive(Default)]
pub struct Popup {
    window: Option<Window>,
    icons: Icons,
    texts: Option<Texts>,
    scale: f64,
    open: Option<Open>,
    /// What is drawn now: drawn again only when it differs.
    drawn: Option<Open>,
    /// Its lines as last drawn (window px), and the slider's track (its left and right).
    rows: RefCell<Vec<Rect>>,
    track: (f64, f64),
    /// How its lines answer the pointer, a sign gives way to another, the slider follows Windows.
    touches: RefCell<Touches>,
    tracking: bool,
    /// The output's volume while the slider is held: set as it moves, with no look-up each time.
    sliding: Option<IAudioEndpointVolume>,
    /// What its thread last found for each card, kept for the next time it opens.
    network: Option<NetworkState>,
    battery: Option<BatteryState>,
    microphone: Option<Users>,
    /// The apps' icons as Direct2D draws them, by key.
    bitmaps: RefCell<HashMap<String, ID2D1Bitmap1>>,
    logos: HashMap<String, Arc<Vec<u8>>>,
    quick: super::quick::Quick,
}

impl Popup {
    pub fn item(&self) -> Option<Item> {
        self.open.as_ref().map(|open| open.item)
    }

    pub fn close(&mut self) {
        self.sliding = None;
        if self.open.take().is_some()
            && let Some(window) = &self.window
        {
            unsafe {
                let _ = ReleaseCapture();
                let _ = KillTimer(Some(window.hwnd), WATCH_TIMER);
                let _ = ShowWindow(window.hwnd, SW_HIDE);
            }
        }
        self.drawn = None;
        *self.touches.borrow_mut() = Touches::default();
    }

    /// Whether something on it is still on its way: another frame is to follow (`frame`).
    pub fn moving(&self) -> bool {
        self.drawn.is_some() && self.touches.borrow().moving()
    }

    /// The next frame of what moves on it.
    pub fn frame(&mut self, graphics: &Graphics) {
        if self.moving() {
            let still = self.touches.borrow().still();
            let _ = self.paint(graphics, still);
        }
    }

    /// What the device kept is gone with it: closed, made again when next opened.
    pub fn forget(&mut self) {
        self.close();
        if let Some(window) = self.window.take() {
            unsafe {
                let _ = DestroyWindow(window.hwnd);
            }
        }
        self.icons.forget();
        self.bitmaps.borrow_mut().clear();
        self.texts = None;
    }

    /// Under its button, `top` its top (screen px) within the display's `left`..`right`; made on first use, and
    /// given the keyboard as it comes; `still`, with Windows' animation effects off.
    fn show(
        &mut self,
        graphics: &Graphics,
        (left, right): (i32, i32),
        top: i32,
        still: bool,
    ) -> Result<()> {
        let Some(open) = self.open.clone() else {
            return Ok(());
        };
        if self.drawn.as_ref() == Some(&open) {
            return Ok(());
        }
        let scale = open.scale;
        if self.scale != scale || self.texts.is_none() {
            self.texts = Some(Texts::new(scale));
            self.scale = scale;
        }
        if self.window.is_none() {
            self.window = Some(window(graphics)?);
        }
        let (Some(window), Some(texts)) = (&mut self.window, &self.texts) else {
            return Ok(());
        };
        let size = (
            (quick::WIDTH * scale).round() as u32,
            (open.menu.height() * scale).round() as u32,
        );
        if window.size != size {
            graphics.resize(&window.surface, size.0, size.1)?;
            graphics.resize(&window.mask, size.0, size.1)?;
            let extent = windows_numerics::Vector2 {
                x: size.0 as f32,
                y: size.1 as f32,
            };
            window.visual.SetSize(extent)?;
            if let Some(glass) = &window.glass {
                glass.SetSize(extent)?;
            }
            window.size = size;
        }
        let edge = (quick::BELOW * scale).round() as i32;
        let (x, y) = quick::place(
            (open.button.left, open.button.right),
            size.0 as i32,
            (left, right),
            top - edge,
            edge,
        );
        let fresh = self.drawn.is_none();
        unsafe {
            let _ = SetWindowPos(
                window.hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                size.0 as i32,
                size.1 as i32,
                SWP_NOACTIVATE,
            );
            if fresh {
                let _ = ShowWindow(window.hwnd, SW_SHOW);
                // The keyboard's: Windows allows it, the click that opened it being Isle's. Refused, the pointer
                // still works and Escape still closes it (the watch).
                let _ = SetForegroundWindow(window.hwnd);
                SetTimer(Some(window.hwnd), WATCH_TIMER, WATCH_MS, None);
            }
        }
        let body = window.body(open.look.0);
        let (card, radius) = card(size, scale);
        if let Some(glass) = &window.glass {
            glass.SetIsVisible(body == Body::Blur)?;
            if body == Body::Blur {
                graphics.draw(&window.mask, |context| {
                    let _ = paint::glass_mask(context, &outline(card, radius), scale);
                })?;
            }
        }
        // The level's words change as the slider moves: none kept from the last.
        texts.trim();
        self.track = quick::track(card[2], scale);
        self.drawn = Some(open);
        self.paint(graphics, still)
    }

    /// Draws the card as it is open.
    fn paint(&self, graphics: &Graphics, still: bool) -> Result<()> {
        let (Some(window), Some(texts), Some(open)) = (&self.window, &self.texts, &self.drawn)
        else {
            return Ok(());
        };
        let now = std::time::Instant::now();
        {
            let held = match open.pressed {
                _ if self.sliding.is_some() => Some(SLIDER),
                pressed => pressed.map(line_spot),
            };
            let mut touches = self.touches.borrow_mut();
            touches.begin(now, still);
            touches.hold(held, open.hover == open.pressed, now);
        }
        let scale = open.scale;
        let (look, light) = open.look;
        let body = window.body(look);
        let (card, radius) = card(window.size, scale);
        let targets = RefCell::default();
        let touches = &self.touches;
        let (icons, rows, held) = (&self.icons, &self.rows, window.held);
        let (bitmaps, logos) = (&self.bitmaps, &self.logos);
        let surface = window.surface.clone();
        graphics.draw(&surface, |context| {
            let cx = Cx {
                context,
                graphics,
                icons,
                texts,
                scale,
                glass: look == Look::Glass,
                alpha: 1.0,
                pointer: None,
                now,
                targets: &targets,
                live: false,
                shift: 0.0,
                touches,
            };
            draw_body(&cx, (look, light), (body, held), card, radius);
            let mut rows = rows.borrow_mut();
            rows.clear();
            draw(&cx, open, card[2], &mut rows, (bitmaps, logos));
        })
    }

    /// The line at (`x`, `y`) of the window.
    fn at(&self, x: f64, y: f64) -> Option<usize> {
        self.rows.borrow().iter().position(|row| row.contains(x, y))
    }

    /// The slider's line, if the card has one.
    fn slider(&self) -> Option<usize> {
        let open = self.open.as_ref()?;
        open.menu
            .controls
            .iter()
            .position(|control| matches!(control, Control::Slider { .. }))
    }
}

/// What the motions of the card's `line`th line are known by, and those of its slider.
fn line_spot(line: usize) -> Spot {
    (-1, line as i64, 0, 0)
}
const SLIDER: Spot = (-2, 0, 0, 0);

/// The card in a window of `size`, and how round it is.
fn card(size: (u32, u32), scale: f64) -> ([f64; 4], f64) {
    let card = [0.0, 0.0, f64::from(size.0), f64::from(size.1)];
    (card, quick::RADIUS * scale)
}

/// The card's head (the sign, what it is, its state), a line, then its lines.
fn draw(cx: &Cx, open: &Open, width: f64, rows: &mut Vec<Rect>, (bitmaps, logos): Pictures) {
    let pad = cx.px(quick::PAD);
    let (edge, room, sign) = (cx.px(HEAD.0), cx.px(HEAD.1), cx.px(HEAD.2));
    let (soft, faint) = if cx.glass { (0.73, 0.2) } else { (0.6, 0.12) };
    let head = cx.px(quick::HEAD);
    let middle = pad + head / 2.0;
    let (x, y) = (edge + (room - sign) / 2.0, middle - sign / 2.0);
    match &open.head {
        Head::Battery(Some(battery)) => {
            let place = Place::Home;
            let wide = super::battery::width(cx, place);
            let charging = battery.plugged && !battery.full;
            let left = edge + (room - wide).max(0.0) / 2.0;
            super::battery::draw(cx, place, battery.percent, charging, left, middle);
        }
        Head::Battery(None) => {}
        Head::Volume(level, muted) => {
            let at = Rect::new(x, y, sign, sign);
            cx.swapped(at, bar::speaker(*level, *muted), bar::INK);
        }
        Head::Microphone(muted) => microphone_sign(cx, *muted, Rect::new(x, y, sign, sign)),
        Head::Network(network) => super::bar::draw_network(cx, *network, x, y, sign),
    }
    let text_x = edge + room + cx.px(8.0);
    let fit = width - text_x - edge;
    if let (Some(title), Some(state)) = (
        cx.fitted(&open.menu.title, Style::PeekTitle, fit),
        cx.fitted(&open.menu.state, Style::SmallQuiet, fit),
    ) {
        let gap = cx.px(2.0);
        let top = (middle - (title.height + gap + state.height) / 2.0).round();
        let _ = title.draw(cx.context, text_x, top, cx.white(bar::INK));
        let _ = state.draw(cx.context, text_x, top + title.height + gap, cx.white(soft));
    }
    let line = cx.px(quick::LINE);
    cx.pill(
        Rect::new(
            edge,
            (pad + head + line / 2.0).floor(),
            width - 2.0 * edge,
            cx.px(1.0).max(1.0),
        ),
        0.0,
        cx.white(faint),
    );
    let inset = cx.px(quick::INSET);
    let lit_most = if cx.glass { 0.16 } else { 0.1 };
    for (i, (control, (top, tall))) in open
        .menu
        .controls
        .iter()
        .zip(open.menu.layout())
        .enumerate()
    {
        let (top, tall) = (cx.px(top), cx.px(tall));
        let row = Rect::new(pad, top, width - 2.0 * pad, tall);
        rows.push(row);
        let spot = line_spot(i);
        let over = control.act().is_some() && open.hover == Some(i);
        let lit = cx.light(spot, over, HOVER, Curve::InOutQuad);
        if lit > 0.0 {
            cx.pill(row, cx.px(ROW_RADIUS), cx.white(lit_most * lit));
        }
        if open.focus == Some(i) {
            let _ = paint::outline_pill(
                cx.context,
                [row.x, row.y, row.w, row.h],
                cx.px(ROW_RADIUS),
                cx.white(0.55),
                cx.px(1.5),
            );
        }
        let middle = top + tall / 2.0;
        // Pressed, what the line holds dims (the slider's speaker answers instead).
        let cx = &match control {
            Control::Slider { .. } => *cx,
            _ => cx.dimmed_by(spot),
        };
        let word = |words: &str, style: Style, x: f64, room: f64, ink: f64, y: Option<f64>| {
            if let Some(text) = cx.fitted(words, style, room) {
                let y = y.unwrap_or((middle - text.height / 2.0).round());
                let _ = text.draw(cx.context, x, y, cx.white(ink));
                Some(text.height)
            } else {
                None
            }
        };
        match control {
            Control::Slider { level, muted } => {
                let speaker = bar::speaker(*level as f32, *muted);
                let at = Rect::new(row.x + inset, middle - sign / 2.0, sign, sign);
                cx.pressed_by(spot, at.middle(), sign, || {
                    cx.swapped(at, speaker, bar::INK)
                });
                let (left, right) = quick::track(width, cx.scale);
                let thick = cx.px(quick::TRACK);
                let thumb = cx.px(quick::THUMB);
                let shown = if *muted { 0.0 } else { *level };
                let to = (right - left) * shown;
                let at = left + cx.touches.borrow_mut().glide(SLIDER, to, cx.scale, cx.now);
                cx.pill(
                    Rect::new(left, middle - thick / 2.0, right - left, thick),
                    thick / 2.0,
                    cx.white(faint + 0.1),
                );
                cx.pill(
                    Rect::new(left, middle - thick / 2.0, at - left, thick),
                    thick / 2.0,
                    cx.white(bar::INK),
                );
                cx.pill(
                    Rect::new(at - thumb / 2.0, middle - thumb / 2.0, thumb, thumb),
                    thumb / 2.0,
                    cx.white(1.0),
                );
            }
            Control::Switch { label, on, .. } => {
                let (knob_w, knob_h) = (cx.px(quick::KNOB.0), cx.px(quick::KNOB.1));
                let knob_x = row.right() - inset - knob_w;
                word(
                    label,
                    Style::SmallQuiet,
                    row.x + inset,
                    knob_x - row.x - 2.0 * inset,
                    bar::INK,
                    None,
                );
                let track = Rect::new(knob_x, middle - knob_h / 2.0, knob_w, knob_h);
                // Its knob slides across as its track fills.
                let slid = cx.turned(track, *on);
                let rest = faint + 0.1;
                cx.pill(track, knob_h / 2.0, cx.white(rest + (0.9 - rest) * slid));
                let dot = knob_h - cx.px(6.0);
                let dot_x = knob_x + cx.px(3.0) + (knob_w - cx.px(6.0) - dot) * slid;
                cx.pill(
                    Rect::new(dot_x, middle - dot / 2.0, dot, dot),
                    dot / 2.0,
                    mix(cx.white(0.9), cx.rgba([0.0; 3], 0.85), slid),
                );
            }
            Control::Fact(words) => {
                word(
                    words,
                    Style::SmallQuiet,
                    row.x + inset,
                    row.w - 2.0 * inset,
                    soft,
                    None,
                );
            }
            Control::Entry {
                sign: what,
                name,
                detail,
                ..
            } => {
                let sign_y = middle - sign / 2.0;
                match what {
                    Sign::WiFi(arcs) => super::bar::draw_network(
                        cx,
                        Network::Wireless(*arcs),
                        row.x + inset,
                        sign_y,
                        sign,
                    ),
                    Sign::App(key) => {
                        let mut kept = bitmaps.borrow_mut();
                        if !kept.contains_key(key)
                            && let Some(bitmap) = logos
                                .get(key)
                                .and_then(|png| paint::cover(cx.context, png).ok())
                        {
                            kept.insert(key.clone(), bitmap);
                        }
                        match kept.get(key) {
                            Some(bitmap) => {
                                let _ = paint::draw_cover(
                                    cx.context,
                                    bitmap,
                                    row.x + inset,
                                    sign_y,
                                    sign,
                                    0.0,
                                    1.0,
                                );
                            }
                            None => {
                                let at = Rect::new(row.x + inset, sign_y, sign, sign);
                                microphone_sign(cx, false, at);
                            }
                        }
                    }
                }
                let text_x = row.x + inset + sign + cx.px(10.0);
                let room = row.right() - inset - text_x;
                let title = cx.fitted(name, Style::RowTitle, room);
                let under = cx.fitted(detail, Style::RowBody, room);
                if let (Some(title), Some(under)) = (title, under) {
                    let gap = cx.px(1.0);
                    let y = (middle - (title.height + gap + under.height) / 2.0).round();
                    let _ = title.draw(cx.context, text_x, y, cx.white(bar::INK));
                    let _ = under.draw(cx.context, text_x, y + title.height + gap, cx.white(soft));
                }
            }
            Control::Open(label, _) => {
                word(
                    label,
                    Style::SmallQuiet,
                    row.x + inset,
                    row.w - 2.0 * inset,
                    bar::INK + (1.0 - bar::INK) * lit,
                    None,
                );
            }
        }
    }
}

/// The microphone's sign in its square `at`: in the privacy dot's orange while heard, struck through while muted.
pub(super) fn microphone_sign(cx: &Cx, muted: bool, at: Rect) {
    let name = if muted { MIC_OFF } else { "isle-mic-symbolic" };
    cx.sign(at, name, at.middle(), |name, shown| {
        if name == MIC_OFF {
            cx.icon(name, at.x, at.y, at.w, bar::INK * shown);
            return;
        }
        let orange = crate::privacy::rgb(crate::privacy::COLORS[1][usize::from(cx.glass)]);
        cx.icons
            .draw_colored(cx.context, name, at.x, at.y, at.w, cx.alpha * shown, orange);
    });
}
const MIC_OFF: &str = "isle-mic-off-symbolic";

unsafe extern "system" fn menu_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let at = || {
        let x = (lparam.0 & 0xFFFF) as i16;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16;
        (f64::from(x), f64::from(y))
    };
    match message {
        WM_MOUSEMOVE => {
            let (x, y) = at();
            super::with_app(|app| {
                if app.bar.popup.sliding.is_some() {
                    app.bar_menu_slide(x);
                    return;
                }
                let popup = &mut app.bar.popup;
                if !std::mem::replace(&mut popup.tracking, true) {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut track);
                    }
                }
                let hover = popup.at(x, y);
                if let Some(open) = &mut popup.open {
                    open.hover = hover;
                    // Let go elsewhere, where no message comes from: nothing is held any more.
                    if wparam.0 & super::field::LEFT_HELD == 0 {
                        open.pressed = None;
                    }
                }
                app.bar_menu_follow();
            });
        }
        WM_MOUSELEAVE => {
            super::with_app(|app| {
                app.bar.popup.tracking = false;
                if let Some(open) = &mut app.bar.popup.open {
                    open.hover = None;
                }
                app.bar_menu_follow();
            });
        }
        WM_LBUTTONDOWN => {
            let (x, y) = at();
            super::with_app(|app| {
                let popup = &mut app.bar.popup;
                let row = popup.at(x, y);
                let on_track = row.is_some()
                    && row == popup.slider()
                    && x >= popup.track.0 - app.island.scale() * 6.0;
                if let Some(open) = &mut popup.open {
                    open.pressed = row.filter(|_| !on_track);
                }
                let Some(row) = row.filter(|row| Some(*row) == popup.slider()) else {
                    app.bar_menu_follow();
                    return;
                };
                // On the speaker: muted, or heard again; on the track, held and moved with the pointer.
                if !on_track {
                    let muted = matches!(
                        popup
                            .open
                            .as_ref()
                            .and_then(|open| open.menu.controls.get(row)),
                        Some(Control::Slider { muted: true, .. })
                    );
                    app.bar_menu_act(Act::Mute(!muted));
                    return;
                }
                popup.sliding = super::audio::default_volume();
                if popup.sliding.is_some() {
                    unsafe {
                        SetCapture(hwnd);
                    }
                    app.bar_menu_slide(x);
                }
            });
        }
        WM_LBUTTONUP => {
            let (x, y) = at();
            super::with_app(|app| {
                let popup = &mut app.bar.popup;
                if popup.sliding.take().is_some() {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    return;
                }
                // A click is a press and its release on the same line.
                let row = popup.at(x, y);
                let act = popup.open.as_mut().and_then(|open| {
                    let pressed = open.pressed.take();
                    let row = row.filter(|_| row == pressed)?;
                    open.menu.controls.get(row)?.act()
                });
                match act {
                    Some(act) => app.bar_menu_act(act),
                    None => app.bar_menu_follow(),
                }
            });
        }
        WM_MOUSEWHEEL => {
            let delta = f64::from((wparam.0 >> 16) as u16 as i16);
            super::with_app(|app| {
                if app.bar.popup.item() == Some(Item::Volume) {
                    app.bar_volume_wheel(delta);
                }
            });
        }
        WM_KEYDOWN => {
            let key = wparam.0 as u16;
            super::with_app(|app| app.bar_menu_key(key));
        }
        WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
            // Another window taken up (a click on another app, Alt+Tab): away, as GNOME's menus go.
            super::with_app(|app| app.bar.popup.close());
        }
        WM_TIMER if wparam.0 == WATCH_TIMER => {
            let down = |key: u16| unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
            let pressed = down(VK_LBUTTON.0) || down(VK_RBUTTON.0);
            let escape = down(VK_ESCAPE.0);
            if pressed || escape {
                let mut point = POINT::default();
                let _ = unsafe { GetCursorPos(&mut point) };
                let within = |rect: RECT| {
                    (rect.left..rect.right).contains(&point.x)
                        && (rect.top..rect.bottom).contains(&point.y)
                };
                let mut own = RECT::default();
                let _ = unsafe { GetWindowRect(hwnd, &mut own) };
                super::with_app(|app| {
                    // A press on the menu is its own; one on its button is the bar's (it closes it).
                    let button = app.bar.popup.open.as_ref().map(|open| open.button);
                    if escape || !(within(own) || button.is_some_and(within)) {
                        app.bar.popup.close();
                    }
                });
            }
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}

impl App {
    /// A click on a sign at the right: its card under it (what its thread knows asked for again), away if it was
    /// open.
    pub(super) fn bar_menu_press(&mut self, item: Item) {
        if self.bar.popup.item() == Some(item) {
            self.bar.popup.close();
            return;
        }
        self.bar.popup.close();
        let Some(button) = self.bar.button(item) else {
            return;
        };
        self.bar.popup.open = Some(Open {
            item,
            menu: quick::volume_menu(0.0, false, ""),
            head: Head::Battery(None),
            button,
            scale: self.island.scale(),
            look: (self.settings.look, self.settings.glass_light),
            hover: None,
            focus: None,
            pressed: None,
        });
        self.bar_menu_refresh(true);
        self.bar_menu_follow();
    }

    /// What the open card shows is asked of its thread again (Windows said something changed); `scan`, Wi-Fi is
    /// asked to look for networks too.
    pub(super) fn bar_menu_refresh(&mut self, scan: bool) {
        let work = match self.bar.popup.item() {
            Some(Item::Network) => Work::Network { scan },
            Some(Item::Battery) => Work::Battery,
            Some(Item::Microphone) => Work::Microphone(self.devices.microphone_apps()),
            _ => return,
        };
        let notify = self.island.hwnd;
        self.bar.popup.quick.ask(notify, work);
    }

    /// Its thread found something: kept, and the card drawn with it.
    pub(super) fn bar_menu_found(&mut self) {
        let popup = &mut self.bar.popup;
        for found in popup.quick.take() {
            match found {
                Found::Network(state) => popup.network = Some(state),
                Found::Battery(state) => popup.battery = Some(state),
                Found::Microphone(apps, muted) => {
                    for (_, key) in &apps {
                        if !popup.logos.contains_key(key)
                            && let Some(logo) = popup.quick.logo(key)
                        {
                            popup.logos.insert(key.clone(), logo);
                        }
                    }
                    self.bar.microphone_muted = muted;
                    popup.microphone = Some((apps, muted));
                }
            }
        }
        self.bar_follow();
    }

    /// The open card as it should be now (what its part says, the island's look may have changed): drawn again
    /// only if it differs; away with the bar or its part (the microphone's once no app uses it).
    pub(super) fn bar_menu_follow(&mut self) {
        let Some(item) = self.bar.popup.item() else {
            return;
        };
        let parts = bar::parts(&self.settings);
        let strip = self.space.strip().filter(|_| match item {
            Item::Microphone => parts.microphone && self.devices.microphone(),
            Item::Volume => parts.volume,
            Item::Network => parts.network,
            Item::Battery => parts.battery,
            Item::Clock => false,
        });
        let popup = &self.bar.popup;
        let network = self.online.network();
        let battery = super::devices::read_battery();
        let volume = self.bar.volume.clone().flatten();
        let built = match item {
            Item::Volume => volume.as_ref().map(|(level, muted, device)| {
                (
                    quick::volume_menu(*level, *muted, device),
                    Head::Volume(*level, *muted),
                )
            }),
            Item::Microphone => {
                let (apps, muted) = popup.microphone.clone().unwrap_or_default();
                let muted_now = muted.unwrap_or(false);
                Some((
                    quick::microphone_menu(&apps, muted),
                    Head::Microphone(muted_now),
                ))
            }
            Item::Network => {
                // Until its thread has answered, what the bar knows.
                let state = popup.network.clone().unwrap_or_else(|| NetworkState {
                    wifi_arcs: match network {
                        Network::Wireless(arcs) => Some(arcs),
                        _ => None,
                    },
                    online: network != Network::None,
                    ..NetworkState::default()
                });
                Some((quick::network_menu(&state), Head::Network(network)))
            }
            Item::Battery => {
                let state = popup.battery.or_else(|| {
                    battery.map(|b| BatteryState {
                        percent: b.percent.round().clamp(0.0, 100.0) as u8,
                        plugged: b.plugged,
                        charging: b.plugged && !b.full,
                        ..BatteryState::default()
                    })
                });
                state.map(|state| (quick::battery_menu(&state), Head::Battery(battery)))
            }
            Item::Clock => None,
        };
        let (Some((_, strip)), Some((menu, head))) = (strip, built) else {
            self.bar.popup.close();
            return;
        };
        let scale = self.island.scale();
        let display = self.island.display;
        let edge = (quick::BELOW * scale).round() as i32;
        let top = strip.bottom + edge;
        // As tall as the display leaves it below the bar.
        let room = f64::from(display.bottom - top - edge) / scale;
        let menu = menu.fit(room);
        if let Some(open) = &mut self.bar.popup.open {
            if open.menu.controls.len() != menu.controls.len() {
                open.focus = None;
                open.hover = None;
            }
            open.menu = menu;
            open.head = head;
            open.scale = scale;
            open.look = (self.settings.look, self.settings.glass_light);
        }
        let shown = self.bar.popup.show(
            &self.graphics,
            (display.left, display.right),
            top,
            !self.island.animations,
        );
        if shown.is_err() {
            self.bar.popup.close();
        }
    }

    /// A line of the card used: done in place, or Windows' page opened.
    fn bar_menu_act(&mut self, act: Act) {
        match act {
            Act::Mute(muted) => {
                super::audio::set_muted(muted);
                if let Some(Some((_, now, _))) = &mut self.bar.volume {
                    *now = muted;
                }
            }
            Act::MicrophoneMute(muted) => {
                super::audio::set_microphone_muted(muted);
                self.bar.microphone_muted = Some(muted);
                if let Some((_, now)) = &mut self.bar.popup.microphone {
                    *now = Some(muted);
                }
            }
            Act::WiFi(on) => {
                if let Some(state) = &mut self.bar.popup.network {
                    state.radio = Some(on);
                }
                let notify = self.island.hwnd;
                self.bar.popup.quick.ask(notify, Work::WiFi(on));
            }
            Act::Join(name) => {
                let known = self.bar.popup.network.as_ref().is_some_and(|state| {
                    state
                        .nearby
                        .iter()
                        .flatten()
                        .any(|network| network.name == name && network.known)
                });
                let notify = self.island.hwnd;
                self.bar.popup.quick.ask(notify, Work::Join(name, known));
            }
            Act::Open(page) => {
                self.bar.popup.close();
                super::bar::open(page);
                return;
            }
        }
        self.bar_follow();
    }

    /// The slider held at `x` (window px): the volume set there at once.
    fn bar_menu_slide(&mut self, x: f64) {
        let level = quick::level_at(x, self.bar.popup.track);
        if let Some(volume) = &self.bar.popup.sliding {
            super::audio::set_level_on(volume, level);
        }
        self.bar_volume_set(level);
    }

    /// The volume now `level`, as the bar and the card show it (Windows tells the same a moment later).
    fn bar_volume_set(&mut self, level: f64) {
        if let Some(Some((now, muted, _))) = &mut self.bar.volume {
            *now = level as f32;
            if level > 0.0 {
                *muted = false;
            }
        }
        self.bar_follow();
    }

    /// The wheel turned `delta` over the volume's sign or card: louder or softer by Windows' steps.
    pub(super) fn bar_volume_wheel(&mut self, delta: f64) {
        let Some(Some((level, ..))) = &self.bar.volume else {
            return;
        };
        let level = quick::stepped(f64::from(*level), delta);
        super::audio::set_level(level);
        self.bar_volume_set(level);
    }

    /// A key pressed while the card has the keyboard.
    fn bar_menu_key(&mut self, key: u16) {
        let Some(open) = &self.bar.popup.open else {
            return;
        };
        let focus = open.focus;
        let control = focus.and_then(|at| open.menu.controls.get(at)).cloned();
        let back = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
        let moved = match key {
            k if k == VK_ESCAPE.0 => {
                self.bar.popup.close();
                return;
            }
            k if k == VK_TAB.0 => open.menu.next_focus(focus, !back),
            k if k == VK_DOWN.0 => open.menu.next_focus(focus, true),
            k if k == VK_UP.0 => open.menu.next_focus(focus, false),
            k if k == VK_LEFT.0 || k == VK_RIGHT.0 => {
                if matches!(control, Some(Control::Slider { .. })) {
                    let notch = if k == VK_RIGHT.0 {
                        quick::NOTCH
                    } else {
                        -quick::NOTCH
                    };
                    self.bar_volume_wheel(notch);
                }
                return;
            }
            k if k == VK_RETURN.0 || k == VK_SPACE.0 => {
                if let Some(act) = control.and_then(|control| control.act()) {
                    self.bar_menu_act(act);
                }
                return;
            }
            _ => return,
        };
        if let Some(open) = &mut self.bar.popup.open {
            open.focus = moved;
        }
        self.bar_menu_follow();
    }
}

struct Window {
    hwnd: HWND,
    _target: DesktopWindowTarget,
    /// What is behind the card, blurred (Glass, where Windows gives that), cut to `mask`.
    glass: Option<SpriteVisual>,
    /// Whether that blur holds bright things down by itself (`glass::brush`).
    held: bool,
    mask: CompositionDrawingSurface,
    visual: SpriteVisual,
    surface: CompositionDrawingSurface,
    size: (u32, u32),
}

/// How the card's body is painted.
#[derive(Clone, Copy, PartialEq)]
enum Body {
    Black,
    /// Glass over Windows' blur.
    Blur,
    /// Glass with no blur to give but transparency on: smoked.
    Smoke,
    /// Glass with transparency off: its solid colour.
    Solid,
}

impl Window {
    /// How a body of `look` is painted in this window now.
    fn body(&self, look: Look) -> Body {
        match (look, super::island::backdrop_on()) {
            (Look::Glass, true) if self.glass.is_some() => Body::Blur,
            (Look::Glass, true) => Body::Smoke,
            (Look::Glass, false) => Body::Solid,
            _ => Body::Black,
        }
    }
}

/// The card at `x`, `y`, `wide` × `tall`, as an outline.
fn outline([x, y, wide, tall]: [f64; 4], radius: f64) -> Outline {
    Outline {
        left: x,
        right: x + wide,
        bottom: y + tall,
        radius,
        shoulder: 0.0,
        pill: Some((y, radius)),
        split: None,
    }
}

/// The card's body: black, or glass as the island's (over Windows' blur, smoked without it, solid with
/// transparency off), a line of light round it.
fn draw_body(
    cx: &Cx,
    (look, light): (Look, u8),
    (body, held): (Body, bool),
    card: [f64; 4],
    radius: f64,
) {
    let paint = look::paint_at(look, light);
    let [x, y, wide, tall] = card;
    let rect = Rect::new(x, y, wide, tall);
    let [r, g, b] = paint.solid;
    match (body, paint.glass) {
        (Body::Blur, Some(tone)) => {
            // What shows through, toned down as the island's glass tones it.
            let span = if held { 1.0 } else { tone.span };
            cx.pill(rect, radius, cx.rgba([0.0; 3], 1.0 - span));
            cx.pill(rect, radius, cx.rgba([1.0; 3], tone.lo));
            let [r, g, b, a] = paint.fill;
            cx.pill(rect, radius, cx.rgba([r, g, b], a));
        }
        (Body::Smoke, _) => cx.pill(rect, radius, cx.rgba([r, g, b], paint.haze)),
        (Body::Solid, _) => cx.pill(rect, radius, cx.rgba([r, g, b], 1.0)),
        _ => cx.pill(rect, radius, cx.rgba([0.0; 3], 1.0)),
    }
    let _ = if paint.light > 0.0 {
        paint::glass_edge(cx.context, &outline(card, radius), paint.light, cx.scale)
    } else {
        paint::outline_pill(cx.context, card, radius, cx.rgba([1.0; 3], 0.14), cx.scale)
    };
}

/// The menu's window: over other windows, no frame, never taking the keyboard, out of the taskbar and Alt+Tab,
/// drawn only by the compositor; what is behind its card blurred where Windows gives that.
fn window(graphics: &Graphics) -> Result<Window> {
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None)?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(menu_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("Isle top bar menu"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )?
    };
    let compositor = &graphics.compositor;
    let interop: ICompositorDesktopInterop = compositor.cast()?;
    let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
    let sprite = |surface: &CompositionDrawingSurface| -> Result<_> {
        let brush = compositor.CreateSurfaceBrushWithSurface(surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        Ok(brush)
    };
    let surface = graphics.surface(1, 1)?;
    let visual = compositor.CreateSpriteVisual()?;
    visual.SetBrush(&sprite(&surface)?)?;
    let root = compositor.CreateContainerVisual()?;
    root.Children()?.InsertAtTop(&visual)?;
    // The glass: Windows' blur of what is behind, cut to the card, toned as the island's. None to give without a
    // graphics card or before Windows 11.
    let mask = graphics.surface(1, 1)?;
    let able = !graphics.software() && super::is_eleven();
    let glass = look::paint(Look::Glass)
        .glass
        .filter(|_| able)
        .and_then(|tone| {
            let curve = [tone.curve, tone.top - tone.lo, tone.colour].map(|c| c as f32);
            let glass = compositor.CreateSpriteVisual().ok()?;
            let (brush, held) =
                super::glass::brush(compositor, &sprite(&mask).ok()?, curve).ok()?;
            glass.SetBrush(&brush).ok()?;
            glass.SetIsVisible(false).ok()?;
            root.Children().ok()?.InsertAtBottom(&glass).ok()?;
            Some((glass, held))
        });
    let held = glass.as_ref().is_some_and(|(_, held)| *held);
    let glass = glass.map(|(glass, _)| glass);
    target.SetRoot(&root)?;
    Ok(Window {
        hwnd,
        _target: target,
        glass,
        held,
        mask,
        visual,
        surface,
        size: (1, 1),
    })
}
