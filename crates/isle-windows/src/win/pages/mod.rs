// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The open island's pages, each the GNOME page of its name (gnome-extension/src/pages), and what they draw with.
//!
//! A page draws itself into the area under the header (`Area`), with `Cx`: the device, the island's type and icons,
//! the scale, the look, how far it has faded in, and where the pointer is. What can be clicked it says as it draws
//! (`Cx::target`), so a click lands on what is on screen, and a hover lights what it is over.

pub mod apps;
pub mod calendar;
pub mod call;
pub mod devices;
pub mod home;
pub mod music;
pub mod notifications;
pub mod reminders;
pub mod shelf;
pub mod timer;
pub mod usage;

use std::cell::RefCell;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext5;

use super::graphics::Graphics;
use super::icons::Icons;
use super::media::Command;
use super::paint::{self, Text, color};
use super::text::{Style, Texts};

/// The pages, in Isle's own order (`page-order`'s description: home, music, notifications, focus, reminders, shelf,
/// calendar, apps, devices, usage), with their tab's icon and name (expanded.js's TABS). The Call's comes first, and
/// only during a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Call,
    Home,
    Music,
    Notifications,
    Timer,
    Reminders,
    Shelf,
    Calendar,
    Apps,
    Devices,
    Usage,
}

impl Kind {
    /// Every page, in order.
    pub const ALL: [Kind; 11] = [
        Kind::Call,
        Kind::Home,
        Kind::Music,
        Kind::Notifications,
        Kind::Timer,
        Kind::Reminders,
        Kind::Shelf,
        Kind::Calendar,
        Kind::Apps,
        Kind::Devices,
        Kind::Usage,
    ];

    /// The tab's icon: drawn in lines, filled while its page is open.
    pub fn icon(self, open: bool) -> &'static str {
        let [lines, filled] = match self {
            Kind::Call => ["isle-phone", "isle-phone-fill"],
            Kind::Home => ["isle-home", "isle-home-fill"],
            Kind::Music => ["isle-music", "isle-music-fill"],
            Kind::Notifications => ["isle-bell", "isle-bell-fill"],
            Kind::Timer => ["isle-timer", "isle-timer-fill"],
            Kind::Reminders => ["isle-tasks", "isle-tasks-fill"],
            Kind::Shelf => ["isle-shelf", "isle-shelf-fill"],
            Kind::Calendar => ["isle-calendar", "isle-calendar-fill"],
            Kind::Apps => ["isle-apps", "isle-apps-fill"],
            Kind::Devices => ["isle-headphones", "isle-headphones-fill"],
            Kind::Usage => ["isle-gauge", "isle-gauge-fill"],
        };
        if open { filled } else { lines }
    }

    /// Its name in Settings' list of pages left out (GNOME's `hidden-pages`), for those that can be.
    pub fn setting(self) -> Option<&'static str> {
        match self {
            Kind::Home => Some("home"),
            Kind::Music => Some("music"),
            Kind::Notifications => Some("notifications"),
            Kind::Timer => Some("focus"),
            Kind::Reminders => Some("reminders"),
            Kind::Shelf => Some("shelf"),
            Kind::Calendar => Some("calendar"),
            _ => None,
        }
    }

    /// Its name in `page-order` (the Call's tab has none: it comes first, and only during a call).
    pub fn order_name(self) -> Option<&'static str> {
        match self {
            Kind::Call => None,
            Kind::Apps => Some("apps"),
            Kind::Devices => Some("devices"),
            Kind::Usage => Some("usage"),
            other => other.setting(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Call => "Call",
            Kind::Home => "Home",
            Kind::Music => "Music",
            Kind::Notifications => "Notifications",
            Kind::Timer => "Timer",
            Kind::Reminders => "Reminders",
            Kind::Shelf => "Shelf",
            Kind::Calendar => "Calendar",
            Kind::Apps => "Apps",
            Kind::Devices => "Devices",
            Kind::Usage => "Usage",
        }
    }
}

/// A rectangle in the island's window, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// A square `size` wide round (`cx`, `cy`).
    pub fn around(cx: f64, cy: f64, w: f64, h: f64) -> Self {
        Self::new(cx - w / 2.0, cy - h / 2.0, w, h)
    }

    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    pub fn middle(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// As large again by `by` on every side.
    pub fn grown(&self, by: f64) -> Self {
        Self::new(
            self.x - by,
            self.y - by,
            self.w + 2.0 * by,
            self.h + 2.0 * by,
        )
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// What a click on a page asks for. (The pages still being built ask nothing yet.)
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// A tab: its page.
    Tab(Kind),
    /// The header's gear: Settings.
    Settings,
    Capture,
    /// The alert on show: the page it is about.
    OpenAlert,
    /// An update's alert: download and run the new version's setup.
    Update,
    /// The music: play or pause, the next or previous song, a place in it (a share of the way along).
    Media(Command),
    Seek(f64),
    /// The Music page's lyrics: their toggle, their pin, a line.
    Music(music::Ask),
    Timer(timer::Ask),
    Notifications(notifications::Ask),
    Reminders(reminders::Ask),
    Shelf(shelf::Ask),
    Calendar(calendar::Ask),
    Apps(apps::Ask),
    Devices(devices::Ask),
    Usage(usage::Ask),
    Call(call::Ask),
    /// A button of the alert on show that asks, by its place (decision.rs: armed, answered, then its own action).
    Decide(usize),
    /// An AI agent's ask answered, its window brought up, its Settings (win/agents).
    Agents(super::agents::Ask),
    /// The assistant: its ✦, its face, field and buttons.
    Assistant(super::voice::Ask),
}

/// What a page draws with, for one frame.
pub struct Cx<'a> {
    pub context: &'a ID2D1DeviceContext5,
    pub graphics: &'a Graphics,
    pub icons: &'a Icons,
    pub texts: &'a Texts,
    pub scale: f64,
    /// Glass (the frosted look): its words and buttons a step brighter, as the GNOME island's `.isle-translucent`.
    pub glass: bool,
    /// How far the page has faded in (it and its slide while the island opens or the tabs switch).
    pub alpha: f64,
    /// The pointer, in the window's pixels, while it is on the island; and whether a button is held.
    pub pointer: Option<(f64, f64)>,
    pub now: Instant,
    /// Where the clickable parts are: only those of a page fully shown.
    pub targets: &'a RefCell<Vec<(Rect, Action)>>,
    /// Whether this page is the one settled on screen (its parts can be clicked).
    pub live: bool,
    /// How far down it is drawn from where it is laid out (window px): the view sliding in or out as the island
    /// changes what it shows. What can be clicked moves with it.
    pub shift: f64,
    /// The pointer's light on what it is over, as it eases in and out.
    pub hovers: &'a RefCell<crate::motion::Hovers>,
}

/// `a` turning into `b` as `t` goes from 0 to 1.
pub fn mix(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f64) -> D2D1_COLOR_F {
    let t = t.clamp(0.0, 1.0) as f32;
    D2D1_COLOR_F {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// How long the pointer's light takes to come and go on a button or a pill (`.isle-button`, `.isle-pill`, the
/// output and call buttons, a day, a tile, a segment, a card), on a tab (`.isle-tab`), and on a reminder's ring
/// (`.isle-reminder-check`).
pub const HOVER: Duration = Duration::from_millis(120);
pub const HOVER_TAB: Duration = Duration::from_millis(150);
pub const HOVER_RING: Duration = Duration::from_millis(160);

impl Cx<'_> {
    /// `v` CSS pixels in the window's.
    pub fn px(&self, v: f64) -> f64 {
        v * self.scale
    }

    /// White at `opacity`, faded with the page; under a contrast theme words at full strength (`look::strength`),
    /// in its text colour (`paint::shown`).
    pub fn white(&self, opacity: f64) -> D2D1_COLOR_F {
        color(1.0, 1.0, 1.0, crate::look::strength(opacity) * self.alpha)
    }

    pub fn rgba(&self, [r, g, b]: [f64; 3], opacity: f64) -> D2D1_COLOR_F {
        color(r, g, b, opacity * self.alpha)
    }

    pub fn line(&self, words: &str, style: Style) -> Option<Text> {
        self.texts.line(self.graphics, words, style).ok()
    }

    pub fn fitted(&self, words: &str, style: Style, width: f64) -> Option<Text> {
        self.texts.fitted(self.graphics, words, style, width).ok()
    }

    /// `name`'s white icon at `opacity`; under a contrast theme at full strength, in its text colour
    /// (`Icons::draw`).
    pub fn icon(&self, name: &'static str, x: f64, y: f64, size: f64, opacity: f64) {
        let opacity = crate::look::strength(opacity) * self.alpha;
        self.icons.draw(self.context, name, x, y, size, opacity);
    }

    /// Says `rect` asks for `action` when clicked (only on the page settled on screen).
    pub fn target(&self, rect: Rect, action: Action) {
        if self.live {
            self.targets.borrow_mut().push((
                Rect::new(rect.x, rect.y + self.shift, rect.w, rect.h),
                action,
            ));
        }
    }

    /// How lit `rect` is by the pointer (0 to 1): its background or border eases in and out over `length`, as
    /// GNOME's stylesheet transitions them; what is drawn over it (an icon, words) changes at once.
    pub fn hover(&self, rect: Rect, length: Duration) -> f64 {
        let spot = (
            rect.x.round() as i64,
            rect.y.round() as i64,
            rect.w.round() as i64,
            rect.h.round() as i64,
        );
        self.light(
            spot,
            self.hovered(rect),
            length,
            crate::motion::Curve::InOutQuad,
        )
    }

    /// How lit `spot` is (0 to 1), `on` or not, a change eased over `length` along `curve`: for what is kept by
    /// something other than where it is drawn (a tab, which widens as it opens), or eases as a widget's own
    /// property rather than its style.
    pub fn light(
        &self,
        spot: crate::motion::Spot,
        on: bool,
        length: Duration,
        curve: crate::motion::Curve,
    ) -> f64 {
        self.hovers
            .borrow_mut()
            .amount(spot, on, length, curve, self.now)
    }

    /// `rect`'s background as the pointer lights it: `fill(false)` turning into `fill(true)` as it eases in, and
    /// back (`.isle-button`'s 120 ms).
    pub fn hover_fill(&self, rect: Rect, fill: impl Fn(bool) -> D2D1_COLOR_F) -> D2D1_COLOR_F {
        mix(fill(false), fill(true), self.hover(rect, HOVER))
    }

    /// Whether the pointer is over `rect`.
    pub fn hovered(&self, rect: Rect) -> bool {
        self.live
            && self
                .pointer
                .is_some_and(|(x, y)| rect.contains(x, y - self.shift))
    }

    /// A round control's fill on black: #2c2c2e, #3a3a3c under the pointer (`lit` 0 to 1), at `opacity`.
    pub fn control_fill(&self, lit: f64, opacity: f64) -> D2D1_COLOR_F {
        self.rgba(
            [0.173 + 0.054 * lit, 0.173 + 0.054 * lit, 0.18 + 0.055 * lit],
            opacity,
        )
    }

    /// A segmented control's checked segment on black (`.isle-segment:checked`): #4a4a4d at its top to #3a3a3c
    /// at its bottom.
    pub fn chip(&self, rect: Rect, radius: f64) {
        let grey = |v: u8, b: u8| {
            let v = f64::from(v) / 255.0;
            self.rgba([v, v, f64::from(b) / 255.0], 1.0)
        };
        let _ = paint::gradient_pill(
            self.context,
            [rect.x, rect.y, rect.w, rect.h],
            radius,
            grey(0x4a, 0x4d),
            grey(0x3a, 0x3c),
        );
    }

    /// A rounded rectangle filled in `fill`.
    pub fn pill(&self, rect: Rect, radius: f64, fill: D2D1_COLOR_F) {
        let _ = paint::pill(self.context, rect.x, rect.y, rect.w, rect.h, radius, fill);
    }

    /// A round button (`.isle-button-round`): dark grey, or frosted on glass, lighter under the pointer; its icon
    /// in the middle.
    pub fn round_button(&self, rect: Rect, icon: &'static str, icon_size: f64, action: Action) {
        let lit = self.hover(rect, HOVER);
        let fill = if self.glass {
            self.white(0.14 + 0.06 * lit)
        } else {
            let grey = 0.173 + (0.227 - 0.173) * lit;
            self.rgba([grey, grey, grey + 0.007], 1.0)
        };
        self.pill(rect, rect.h.min(rect.w) / 2.0, fill);
        let size = self.px(icon_size);
        let (cx, cy) = rect.middle();
        self.icon(icon, cx - size / 2.0, cy - size / 2.0, size, 1.0);
        self.target(rect, action);
    }

    /// A flat icon button (`.isle-button-flat`): no fill until the pointer is on it; its icon at `opacity`, white
    /// under the pointer.
    #[allow(clippy::too_many_arguments)]
    pub fn flat_button(
        &self,
        rect: Rect,
        icon: &'static str,
        icon_size: f64,
        opacity: f64,
        enabled: bool,
        action: Action,
    ) {
        let hover = enabled && self.hovered(rect);
        let lit = if enabled {
            self.hover(rect, HOVER)
        } else {
            0.0
        };
        if lit > 0.0 {
            self.pill(
                rect,
                rect.h.min(rect.w) / 2.0,
                self.white(if self.glass { 0.16 } else { 0.1 } * lit),
            );
        }
        let size = self.px(icon_size);
        let (cx, cy) = rect.middle();
        let opacity = if !enabled {
            opacity * 0.4
        } else if hover {
            1.0
        } else {
            opacity
        };
        self.icon(icon, cx - size / 2.0, cy - size / 2.0, size, opacity);
        if enabled {
            self.target(rect, action);
        }
    }
}
