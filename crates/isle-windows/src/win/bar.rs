// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The top bar: what shows beside the island in the strip kept for it (`space.rs`). The app in front at its left
//! (its own icon and name, no menu); the microphone while an app uses it, the volume, the network, the battery, and
//! the date and time at its right. The strip's own
//! window is behind it (its shade, and the room it keeps); this one is drawn by the compositor, as the island.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, GetWindowThreadProcessId,
    HWND_TOP, IDC_ARROW, LoadCursorW, PostMessageW, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE,
    SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindow, WM_APP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{HSTRING, Interface, Result, w};

use super::connectivity::Network;
use super::graphics::Graphics;
use super::icons::Icons;
use super::pages::{self, Cx, Rect};
use super::text::{Style, Texts};
use super::{App, paint};
use crate::bar::{self, Item};
use crate::battery::Place;
use crate::devices::Battery;
use crate::motion::{Curve, Touches};

/// The app in front was looked up (its thread's answer is waiting): told at the island's window.
pub const MESSAGE: u32 = WM_APP + 0x61;
const WM_MOUSELEAVE: u32 = 0x02A3;

/// The app in front as the bar shows it: its name, and its icon (PNG) if Windows has one.
struct Front {
    id: String,
    name: String,
    logo: Option<Arc<Vec<u8>>>,
}

/// What its thread found: nothing new (Isle itself in front: the app before stays), or the app, none at the desktop.
type Found = Arc<Mutex<Option<Option<Front>>>>;

/// What the bar shows now: drawn again only when it differs.
#[derive(Clone, PartialEq)]
struct Shown {
    /// Where its window is on the screen, and how large.
    at: (i32, i32),
    size: (u32, u32),
    scale: f64,
    app: Option<(String, String)>,
    /// While an app uses the microphone: whether it is muted.
    microphone: Option<bool>,
    volume: Option<(f32, bool)>,
    network: Option<Network>,
    battery: Option<Battery>,
    time: Option<String>,
    hover: Option<Item>,
    pressed: Option<Item>,
}

/// What the parts at the right say now, before Settings' switches.
struct Status {
    microphone: Option<bool>,
    volume: Option<(f32, bool)>,
    network: Network,
    battery: Option<Battery>,
    time: String,
}

/// Wi-Fi's sign with none, one or two of its arcs (`bar::wifi_arcs`).
const WIFI: [&str; 3] = [
    "isle-wifi-0-symbolic",
    "isle-wifi-1-symbolic",
    "isle-wifi-2-symbolic",
];

struct Window {
    hwnd: HWND,
    _target: DesktopWindowTarget,
    visual: SpriteVisual,
    surface: CompositionDrawingSurface,
}

#[derive(Default)]
pub struct Bar {
    window: Option<Window>,
    icons: Icons,
    texts: Option<Texts>,
    shown: Option<Shown>,
    front: Option<Front>,
    /// The app in front's icon as Direct2D draws it, by the app.
    logo: RefCell<Option<(String, ID2D1Bitmap1)>>,
    found: Found,
    asks: Option<Sender<isize>>,
    /// What can be clicked, as last drawn (window px).
    spots: RefCell<Vec<(Rect, Item)>>,
    hover: Option<Item>,
    pressed: Option<Item>,
    /// How its parts answer the pointer, and a sign gives way to another.
    touches: RefCell<Touches>,
    tracking: bool,
    /// The default output's volume, whether it is muted, and its name ("Speakers"), as Windows last told
    /// (`osd.rs`); `None` until read, and again once the default output changed.
    pub(super) volume: Option<Option<(f32, bool, String)>>,
    /// Whether the default microphone is muted, as last read (while an app uses it).
    pub(super) microphone_muted: Option<bool>,
    /// The menu under a sign at the right.
    pub(super) popup: super::bar_menu::Popup,
}

impl Bar {
    /// Away: with the strip gone, or nothing of it wanted.
    pub fn hide(&mut self) {
        self.popup.close();
        if let (Some(window), Some(_)) = (&self.window, self.shown.take()) {
            unsafe {
                let _ = ShowWindow(window.hwnd, SW_HIDE);
            }
        }
    }

    /// Where `item`'s part is on the screen, as last drawn.
    pub(super) fn button(&self, item: Item) -> Option<RECT> {
        let (x, y) = self.shown.as_ref()?.at;
        let spots = self.spots.borrow();
        let (rect, _) = spots.iter().find(|(_, of)| *of == item)?;
        Some(RECT {
            left: x + rect.x.floor() as i32,
            top: y + rect.y.floor() as i32,
            right: x + rect.right().ceil() as i32,
            bottom: y + rect.bottom().ceil() as i32,
        })
    }

    /// What the device kept is gone with it (graphics.rs's `recover`): made again at the next draw.
    pub fn forget(&mut self) {
        self.popup.forget();
        if let Some(window) = self.window.take() {
            unsafe {
                let _ = DestroyWindow(window.hwnd);
            }
        }
        self.icons.forget();
        self.texts = None;
        self.shown = None;
        *self.logo.borrow_mut() = None;
    }

    /// Asks which app `front` is, on the bar's own thread (the shell's objects want one of their kind).
    fn ask(&mut self, notify: HWND, front: HWND) {
        let asks = self.asks.get_or_insert_with(|| {
            let (asks, inbox) = channel::<isize>();
            let (found, notify) = (self.found.clone(), notify.0 as isize);
            let _ = std::thread::Builder::new()
                .name("isle-bar".into())
                .spawn(move || look(notify, inbox, found));
            asks
        });
        let _ = asks.send(front.0 as isize);
    }

    /// Over `strip` (the strip's window, and where it is), showing `parts` of `status`; made on first use.
    fn show(
        &mut self,
        graphics: &Graphics,
        (owner, strip): (HWND, RECT),
        scale: f64,
        parts: bar::Parts,
        status: Status,
        still: bool,
    ) -> Result<()> {
        if self.window.is_none() {
            self.window = Some(window(graphics, owner)?);
        }
        let Some(window) = &self.window else {
            return Ok(());
        };
        let size = (
            (strip.right - strip.left).max(1) as u32,
            (strip.bottom - strip.top).max(1) as u32,
        );
        let next = Shown {
            at: (strip.left, strip.top),
            size,
            scale,
            app: self
                .front
                .as_ref()
                .filter(|_| parts.app)
                .map(|front| (front.id.clone(), front.name.clone())),
            microphone: status.microphone.filter(|_| parts.microphone),
            volume: status.volume.filter(|_| parts.volume),
            network: parts.network.then_some(status.network),
            battery: status.battery.filter(|_| parts.battery),
            time: parts.clock.then_some(status.time),
            hover: self.hover,
            pressed: self.pressed,
        };
        if self.shown.as_ref() == Some(&next) {
            return Ok(());
        }
        let before = self.shown.as_ref();
        if before.is_none_or(|before| before.size != size) {
            graphics.resize(&window.surface, size.0, size.1)?;
            window.visual.SetSize(windows_numerics::Vector2 {
                x: size.0 as f32,
                y: size.1 as f32,
            })?;
        }
        if before.is_none_or(|before| before.scale != scale) {
            self.texts = Some(Texts::new(scale));
        }
        unsafe {
            let _ = SetWindowPos(
                window.hwnd,
                Some(HWND_TOP),
                strip.left,
                strip.top,
                size.0 as i32,
                size.1 as i32,
                SWP_NOACTIVATE,
            );
            let _ = ShowWindow(window.hwnd, SW_SHOWNOACTIVATE);
        }
        let Some(texts) = &self.texts else {
            return Ok(());
        };
        // The clock's words change each minute: none kept from the last.
        texts.trim();
        self.shown = Some(next);
        self.paint(graphics, still)
    }

    /// Whether something on it, or on its menu, is still on its way: another frame is to follow (`frame`).
    pub fn moving(&self) -> bool {
        let own = self.shown.is_some() && self.touches.borrow().moving();
        own || self.popup.moving()
    }

    /// The next frame of what moves on it and on its menu.
    pub fn frame(&mut self, graphics: &Graphics) {
        if self.shown.is_some() && self.touches.borrow().moving() {
            let still = self.touches.borrow().still();
            let _ = self.paint(graphics, still);
        }
        self.popup.frame(graphics);
    }

    /// Draws what it shows; `still`, with Windows' animation effects off.
    fn paint(&self, graphics: &Graphics, still: bool) -> Result<()> {
        let (Some(window), Some(texts), Some(shown)) = (&self.window, &self.texts, &self.shown)
        else {
            return Ok(());
        };
        let now = std::time::Instant::now();
        {
            let held = self
                .spots
                .borrow()
                .iter()
                .find_map(|(rect, item)| (shown.pressed == Some(*item)).then(|| rect.spot()));
            let mut touches = self.touches.borrow_mut();
            touches.begin(now, still);
            touches.hold(held, shown.hover == shown.pressed, now);
        }
        let targets = RefCell::default();
        let touches = &self.touches;
        let (icons, front, logo, spots) = (&self.icons, &self.front, &self.logo, &self.spots);
        let surface = window.surface.clone();
        graphics.draw(&surface, |context| {
            let cx = Cx {
                context,
                graphics,
                icons,
                texts,
                scale: shown.scale,
                glass: false,
                alpha: 1.0,
                pointer: None,
                now,
                targets: &targets,
                live: false,
                shift: 0.0,
                touches,
            };
            let mut spots = spots.borrow_mut();
            spots.clear();
            draw(&cx, shown, front.as_ref(), logo, &mut spots);
        })
    }

    fn at(&self, x: f64, y: f64) -> Option<Item> {
        self.spots
            .borrow()
            .iter()
            .find(|(rect, _)| rect.contains(x, y))
            .map(|&(_, item)| item)
    }
}

/// Draws the bar's parts across its window, and notes what can be clicked.
fn draw(
    cx: &Cx,
    shown: &Shown,
    front: Option<&Front>,
    logo: &RefCell<Option<(String, ID2D1Bitmap1)>>,
    spots: &mut Vec<(Rect, Item)>,
) {
    let (width, height) = (f64::from(shown.size.0), f64::from(shown.size.1));
    let middle = height / 2.0;
    // Words and signs over whatever the strip is shaded: white, a soft dark under them (as Crystal's on GNOME).
    let words = |text: &super::paint::Text, x: f64| {
        let y = (middle - text.height / 2.0).round();
        let _ = text.draw(cx.context, x, y + cx.px(1.0), cx.rgba([0.0; 3], 0.35));
        let _ = text.draw(cx.context, x, y, cx.white(bar::INK));
    };
    // The app in front, from the left edge, never reaching the island.
    if let (Some((id, name)), Some(front)) = (&shown.app, front) {
        let mut x = cx.px(bar::EDGE);
        let size = cx.px(bar::APP_ICON);
        let mut kept = logo.borrow_mut();
        if kept.as_ref().is_none_or(|(of, _)| of != id) {
            *kept = front
                .logo
                .as_ref()
                .and_then(|png| paint::cover(cx.context, png).ok())
                .map(|bitmap| (id.clone(), bitmap));
        }
        if let Some((_, bitmap)) = kept.as_ref() {
            let _ = paint::draw_cover(cx.context, bitmap, x, middle - size / 2.0, size, 0.0, 1.0);
            x += size + cx.px(bar::APP_GAP);
        }
        let room = bar::name_room(width, cx.scale) - x;
        if room > 0.0
            && let Ok(text) = cx.texts.fitted(cx.graphics, name, Style::Small, room)
        {
            words(&text, x);
        }
    }
    // At the right, as wide as each is, placed from the right edge inwards (`bar::place_right`).
    let sign = cx.px(bar::SIGN);
    let clock = shown
        .time
        .as_ref()
        .and_then(|time| cx.line(time, Style::Small));
    let mut wanted = Vec::new();
    if shown.microphone.is_some() {
        wanted.push((Item::Microphone, sign));
    }
    if shown.volume.is_some() {
        wanted.push((Item::Volume, sign));
    }
    if shown.network.is_some() {
        wanted.push((Item::Network, sign));
    }
    if shown.battery.is_some() {
        wanted.push((Item::Battery, super::battery::width(cx, Place::Home)));
    }
    if let Some(text) = &clock {
        wanted.push((Item::Clock, text.width));
    }
    let placed = bar::place_right(width, cx.scale, &wanted);
    let kept = &wanted[wanted.len() - placed.len()..];
    let pad = cx.px(bar::PAD);
    let top = middle - sign / 2.0;
    for (&(item, left), &(_, wide)) in placed.iter().zip(kept) {
        let rect = Rect::new(
            left - pad,
            middle - cx.px(bar::SPOT_HEIGHT) / 2.0,
            wide + 2.0 * pad,
            cx.px(bar::SPOT_HEIGHT),
        );
        let over = shown.hover == Some(item);
        let lit = cx.light(rect.spot(), over, pages::HOVER, Curve::InOutQuad);
        if lit > 0.0 {
            cx.pill(rect, cx.px(bar::SPOT_RADIUS), cx.white(bar::HOVER * lit));
        }
        spots.push((rect, item));
        let at = Rect::new(left, top, sign, sign);
        cx.pressed(rect, wide, || match item {
            Item::Clock => {
                if let Some(text) = &clock {
                    words(text, left);
                }
            }
            Item::Battery => {
                if let Some(battery) = shown.battery {
                    // Charging while on the charger and not yet full, as the Devices page has it.
                    let charging = battery.plugged && !battery.full;
                    super::battery::draw(cx, Place::Home, battery.percent, charging, left, middle);
                }
            }
            Item::Network => {
                if let Some(network) = shown.network {
                    draw_network(cx, network, left, top, sign);
                }
            }
            Item::Volume => {
                if let Some((level, muted)) = shown.volume {
                    cx.swapped(at, bar::speaker(level, muted), bar::INK);
                }
            }
            Item::Microphone => {
                super::bar_menu::microphone_sign(cx, shown.microphone.unwrap_or(false), at);
            }
        });
    }
}

/// The network's sign `size` pixels square at (`x`, `y`): Wi-Fi lit as far as its signal reaches over its whole
/// sign faint, a cable, or Wi-Fi struck through with none.
pub(super) fn draw_network(cx: &Cx, network: Network, x: f64, y: f64, size: f64) {
    match network {
        Network::Wireless(arcs) if usize::from(arcs) < WIFI.len() => {
            cx.icon("isle-wifi-symbolic", x, y, size, bar::ARCS_OFF);
            cx.icon(WIFI[usize::from(arcs)], x, y, size, bar::INK);
        }
        Network::Wireless(_) => cx.icon("isle-wifi-symbolic", x, y, size, bar::INK),
        Network::Wired => cx.icon("isle-ethernet-symbolic", x, y, size, bar::INK),
        Network::None => cx.icon("isle-wifi-off-symbolic", x, y, size, bar::INK_OFF),
    }
}

/// The bar's thread: which app each window asked of is, with its icon.
fn look(notify: isize, inbox: std::sync::mpsc::Receiver<isize>, found: Found) {
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_err() {
            return;
        }
    }
    let own = unsafe { GetCurrentProcessId() };
    let mut names = super::apps::Names::default();
    let mut logos: HashMap<String, Option<Arc<Vec<u8>>>> = HashMap::new();
    let mut waiting: Option<isize> = None;
    loop {
        let Some(mut window) = waiting.take().or_else(|| inbox.recv().ok()) else {
            return;
        };
        // Only the last asked matters.
        while let Ok(later) = inbox.try_recv() {
            window = later;
        }
        let mut window = HWND(window as *mut _);
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        let class = super::apps::class_name(window);
        let front = match bar::front_step(pid == own, crate::apps::shell_part(&class)) {
            bar::FrontStep::Keep => continue,
            bar::FrontStep::Clear => None,
            bar::FrontStep::Look => {
                let mut app = super::apps::identify(window, own, &mut names);
                // A window not named yet (a Store app's frame before its app is in it, a splash before the app's
                // window) is looked at again a few times, unless another window comes meanwhile.
                let mut tries = 0;
                while app.is_none() && tries < bar::FRAME_TRIES {
                    std::thread::sleep(std::time::Duration::from_millis(bar::FRAME_WAIT_MS));
                    if let Ok(later) = inbox.try_recv() {
                        waiting = Some(later);
                        break;
                    }
                    // A Store app started cold puts up a frame of its own first and is then shown in another
                    // without Windows saying a window came to the front again: the one in front now is looked at.
                    let now = unsafe { GetForegroundWindow() };
                    if now != window && !now.0.is_null() {
                        let mut now_pid = 0u32;
                        unsafe { GetWindowThreadProcessId(now, Some(&mut now_pid)) };
                        let now_class = super::apps::class_name(now);
                        if bar::front_step(now_pid == own, crate::apps::shell_part(&now_class))
                            == bar::FrontStep::Look
                        {
                            window = now;
                        }
                    }
                    app = super::apps::identify(window, own, &mut names);
                    tries += 1;
                }
                // Nothing to name it by: the app before stays rather than none.
                let Some(app) = app else {
                    continue;
                };
                let logo = logos
                    .entry(app.id.clone())
                    .or_insert_with(|| {
                        // A program is named by its path; an app by its id in Windows' list of apps.
                        if app.id.contains(":\\") {
                            super::notifications::shell_logo(&app.id)
                        } else {
                            super::notifications::start_menu_logo(&app.id)
                        }
                    })
                    .clone();
                Some(Front {
                    id: app.id,
                    name: app.name,
                    logo,
                })
            }
        };
        if let Ok(mut found) = found.lock() {
            *found = Some(front);
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(notify as *mut _)), MESSAGE, WPARAM(0), LPARAM(0));
        }
    }
}

/// The bar's window: owned by the strip's (so always over it, and under what covers the strip: an app gone full
/// screen), no frame, never taking the keyboard, out of the taskbar and Alt+Tab, drawn only by the compositor.
fn window(graphics: &Graphics, owner: HWND) -> Result<Window> {
    let hwnd = unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("IsleBar");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(bar_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!("Isle top bar"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            Some(owner),
            None,
            Some(instance.into()),
            None,
        )?
    };
    let interop: ICompositorDesktopInterop = graphics.compositor.cast()?;
    let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
    let surface = graphics.surface(1, 1)?;
    let visual = graphics.compositor.CreateSpriteVisual()?;
    let brush = graphics
        .compositor
        .CreateSurfaceBrushWithSurface(&surface)?;
    brush.SetStretch(CompositionStretch::None)?;
    brush.SetHorizontalAlignmentRatio(0.0)?;
    brush.SetVerticalAlignmentRatio(0.0)?;
    visual.SetBrush(&brush)?;
    target.SetRoot(&visual)?;
    Ok(Window {
        hwnd,
        _target: target,
        visual,
        surface,
    })
}

unsafe extern "system" fn bar_proc(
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
                if !std::mem::replace(&mut app.bar.tracking, true) {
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
                let hover = app.bar.at(x, y);
                // Let go elsewhere, where no message comes from: nothing is held any more.
                let held = wparam.0 & super::field::LEFT_HELD != 0;
                let pressed = app.bar.pressed.filter(|_| held);
                if (hover, pressed) != (app.bar.hover, app.bar.pressed) {
                    (app.bar.hover, app.bar.pressed) = (hover, pressed);
                    app.bar_follow();
                }
            });
        }
        WM_MOUSELEAVE => {
            super::with_app(|app| {
                app.bar.tracking = false;
                if app.bar.hover.take().is_some() {
                    app.bar_follow();
                }
            });
        }
        WM_LBUTTONDOWN => {
            let (x, y) = at();
            super::with_app(|app| {
                app.bar.pressed = app.bar.at(x, y);
                app.bar_follow();
            });
        }
        WM_LBUTTONUP => {
            let (x, y) = at();
            super::with_app(|app| {
                if app.bar.pressed.take().is_some() {
                    app.bar_follow();
                }
                if let Some(item) = app.bar.at(x, y) {
                    app.bar_press(item);
                }
            });
        }
        // The wheel over the volume's sign: louder or softer (its place is the screen's).
        WM_MOUSEWHEEL => {
            let delta = f64::from((wparam.0 >> 16) as u16 as i16);
            let (x, y) = at();
            super::with_app(|app| {
                let Some((left, top)) = app.bar.shown.as_ref().map(|shown| shown.at) else {
                    return;
                };
                let here = app.bar.at(x - f64::from(left), y - f64::from(top));
                if here == Some(Item::Volume) {
                    app.bar_volume_wheel(delta);
                }
            });
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}

/// The default output's volume, whether it is muted, and its name; none without an output.
fn read_volume() -> Option<(f32, bool, String)> {
    let volume = super::audio::volume()?;
    let name = super::audio::outputs()
        .into_iter()
        .find(|output| output.active)
        .map(|output| output.name)
        .unwrap_or_default();
    Some((volume.level as f32, volume.muted, name))
}

/// Opens `link` as Windows would (one of its own pages).
pub(super) fn open(link: &str) {
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(link),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

impl App {
    /// The bar as it should be now: over the strip while it is kept and the bar is on, showing the parts Settings
    /// has on; else away. Asked again whenever one of them may have changed (drawn only if it has).
    pub(super) fn bar_follow(&mut self) {
        let parts = bar::parts(&self.settings);
        let strip = self.space.strip().filter(|_| parts.any());
        let Some(strip) = strip else {
            self.bar.hide();
            return;
        };
        if parts.network {
            self.online.watch();
        }
        // The volume as Windows tells it (osd.rs's watch), read once first.
        if parts.volume {
            self.osd.watch();
            if self.bar.volume.is_none() {
                self.bar.volume = Some(read_volume());
            }
        }
        if parts.app && self.bar.asks.is_none() {
            self.bar_front();
        }
        let hours = super::hours(&self.settings);
        let at = super::now(hours);
        let (time, meridiem) = hours.time(at);
        let time = bar::clock(&crate::clock::bar_day(at), &time, meridiem);
        let status = Status {
            microphone: self
                .devices
                .microphone()
                .then(|| self.bar.microphone_muted.unwrap_or(false)),
            volume: self
                .bar
                .volume
                .clone()
                .flatten()
                .map(|(level, muted, _)| (level, muted)),
            network: self.online.network(),
            battery: parts.battery.then(super::devices::read_battery).flatten(),
            time,
        };
        let scale = self.island.scale();
        if self
            .bar
            .show(
                &self.graphics,
                strip,
                scale,
                parts,
                status,
                !self.island.animations,
            )
            .is_err()
        {
            self.bar.hide();
        }
        self.bar_menu_follow();
    }

    /// Another window came to the front: the bar's app is looked up again.
    pub(super) fn bar_front(&mut self) {
        self.bar_front_is(unsafe { GetForegroundWindow() });
    }

    /// `front` came to the front, as Windows told it (asked later, the one in front may be another already).
    pub(super) fn bar_front_is(&mut self, front: HWND) {
        if bar::parts(&self.settings).app && self.space.strip().is_some() {
            self.bar.ask(self.island.hwnd, front);
        }
    }

    /// With the desktop in front (Win+D), Windows puts it over every window that is not always on top, the strip
    /// and the bar among them: both raised over it again, not taking the keyboard. A full-screen app is never under
    /// them this way: only the desktop in front raises them.
    pub(super) fn bar_over_desktop(&mut self) {
        let front = unsafe { GetForegroundWindow() };
        let desktop = crate::apps::shell_part(&super::apps::class_name(front))
            == Some(crate::apps::ShellPart::Desktop);
        if !desktop {
            return;
        }
        self.space.raise();
        if let (Some(window), Some(_)) = (&self.bar.window, &self.bar.shown) {
            unsafe {
                let _ = SetWindowPos(
                    window.hwnd,
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        }
    }

    /// The bar's thread has the app in front.
    pub(super) fn bar_message(&mut self) {
        let found = self
            .bar
            .found
            .lock()
            .ok()
            .and_then(|mut found| found.take());
        if let Some(front) = found {
            self.bar.front = front;
            self.bar_follow();
        }
    }

    /// A part of the bar clicked: a sign opens its menu (`bar_menu.rs`), the date and time the island on its
    /// Calendar page.
    fn bar_press(&mut self, item: Item) {
        match item {
            Item::Microphone | Item::Volume | Item::Network | Item::Battery => {
                self.bar_menu_press(item)
            }
            Item::Clock => {
                self.bar.popup.close();
                if self.island.available().contains(&pages::Kind::Calendar) {
                    self.open_on(pages::Kind::Calendar);
                } else {
                    self.open();
                }
            }
        }
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        if let Some(window) = self.window.take() {
            unsafe {
                let _ = DestroyWindow(window.hwnd);
            }
        }
    }
}
