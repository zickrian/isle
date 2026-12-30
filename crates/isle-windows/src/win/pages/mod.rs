// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

pub mod apps;
pub mod calendar;
pub mod call;
pub mod devices;
pub mod home;
pub mod music;
pub mod notifications;
pub mod reminders;
pub mod shelf;
pub mod system;
pub mod timer;
pub mod usage;
pub mod workspaces;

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
/// calendar, apps, devices, usage, system), with their tab's icon and name (expanded.js's TABS).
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
    System,
    Workspaces,
}

impl Kind {
    /// Every page, in order.
    pub const ALL: [Kind; 13] = [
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
        Kind::System,
        Kind::Workspaces,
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
            Kind::System => ["isle-laptop-symbolic", "isle-laptop-fill"],
            Kind::Workspaces => ["isle-workspaces", "isle-workspaces-fill"],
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
            Kind::System => Some("system"),
            Kind::Workspaces => Some("workspaces"),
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
            Kind::System => "System",
            Kind::Workspaces => "Workspaces",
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

    /// What is drawn here is known by it (`crate::motion::Touches`).
    pub fn spot(&self) -> crate::motion::Spot {
        let whole = |v: f64| v.round() as i64;
        (whole(self.x), whole(self.y), whole(self.w), whole(self.h))
    }

    /// How much of its width `over` covers (0 to 1).
    pub fn covered(&self, over: Rect) -> f64 {
        let shared = self.right().min(over.right()) - self.x.max(over.x);
        (shared / self.w.max(1.0)).clamp(0.0, 1.0)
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
    Workspaces(workspaces::Ask),
    /// A button of the alert on show that asks, by its place (decision.rs: armed, answered, then its own action).
    Decide(usize),
    /// An AI agent's ask answered, its window brought up, its Settings (win/agents).
    Agents(super::agents::Ask),
    /// The assistant: its ✦, its face, field and buttons.
    Assistant(super::voice::Ask),
}

/// What a page draws with, for one frame.
#[derive(Clone, Copy)]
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
    /// The small motions of what is touched: the pointer's light, a press, an icon giving way to another.
    pub touches: &'a RefCell<crate::motion::Touches>,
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

/// How long the pointer's light takes to come and go on a button or a pill (`.isle-button`, `.isle-pill`, the output
/// and call buttons, a day, a tile, a segment, a card), on a tab (`.isle-tab`), and on a reminder's ring.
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
        self.light(
            rect.spot(),
            self.hovered(rect),
            length,
            crate::motion::Curve::InOutQuad,
        )
    }

    /// How far what is at `rect` is turned on (0 to 1), eased as the pointer's light on it is.
    pub fn turned(&self, rect: Rect, on: bool) -> f64 {
        // A spot of its own beside the light's: no rectangle is this tall.
        let (x, y, w, h) = rect.spot();
        self.light((x, y, w, -h), on, HOVER, crate::motion::Curve::InOutQuad)
    }

    /// How lit `spot` is (0 to 1), `on` or not, a change eased over `length` along `curve`: for what is kept by
    /// something other than where it is drawn (a tab, which widens as it opens).
    pub fn light(
        &self,
        spot: crate::motion::Spot,
        on: bool,
        length: Duration,
        curve: crate::motion::Curve,
    ) -> f64 {
        self.touches
            .borrow_mut()
            .light(spot, on, length, curve, self.now)
    }

    /// Whether Windows' animation effects are off: nothing eases.
    pub fn still(&self) -> bool {
        self.touches.borrow().still()
    }

    /// Draws what the button at `rect` holds, `extent` pixels on its longer side: drawn in a little while it is
    /// pressed. The button's own ground, and where it is hit, stay as they are.
    pub fn pressed(&self, rect: Rect, extent: f64, draw: impl FnOnce()) {
        self.pressed_by(rect.spot(), rect.middle(), extent, draw);
    }

    /// The same of a button known by `spot` rather than by where it is, about its middle (`x`, `y`).
    pub fn pressed_by(
        &self,
        spot: crate::motion::Spot,
        (x, y): (f64, f64),
        extent: f64,
        draw: impl FnOnce(),
    ) {
        let pressed = self.touches.borrow_mut().pressed(spot, self.now);
        let scale = crate::motion::press_scale(extent / self.scale, pressed);
        paint::scaled(self.context, x, y, scale, draw);
    }

    /// What the row, card or tile at `rect` is drawn with: fainter while it is pressed, never scaled.
    pub fn dimmed(&self, rect: Rect) -> Self {
        self.dimmed_by(rect.spot())
    }

    /// The same of a row known by `spot`.
    pub fn dimmed_by(&self, spot: crate::motion::Spot) -> Self {
        let pressed = self.touches.borrow_mut().pressed(spot, self.now);
        Self {
            alpha: self.alpha * crate::motion::press_dim(pressed),
            ..*self
        }
    }

    /// Draws the sign of the button at `rect`, `name`, centred on (`x`, `y`): with the icon and the opacity `draw` is
    /// given, the one before giving way to it as it changes.
    pub fn sign(
        &self,
        rect: Rect,
        name: &'static str,
        (x, y): (f64, f64),
        draw: impl FnOnce(&'static str, f64),
    ) {
        let (name, shown) = self.touches.borrow_mut().sign(rect.spot(), name, self.now);
        let scale = crate::motion::swap_scale(shown);
        paint::scaled(self.context, x, y, scale, || draw(name, shown));
    }

    /// The icon `name` in its square `at`, at `opacity`: the one before gives way to it as it changes.
    pub fn swapped(&self, at: Rect, name: &'static str, opacity: f64) {
        self.sign(at, name, at.middle(), |name, shown| {
            self.icon(name, at.x, at.y, at.w, opacity * shown);
        });
    }

    /// Where the lit ground of the row of choices `spot` is drawn: under the one `chosen` (its number and place), or
    /// on its way there from the last; and what to draw it with (it fades as none is chosen).
    pub fn ground(
        &self,
        spot: crate::motion::Spot,
        chosen: Option<(usize, Rect)>,
    ) -> Option<(Self, Rect)> {
        let chosen = chosen.map(|(which, at)| (which as i64, [at.x, at.y, at.w, at.h]));
        let mut touches = self.touches.borrow_mut();
        let ([x, y, w, h], lit) = touches.ground(spot, chosen, self.now)?;
        let cx = Self {
            alpha: self.alpha * lit,
            ..*self
        };
        Some((cx, Rect::new(x, y, w, h)))
    }

    /// How far along (pixels) the slider hit at `rect` is drawn, its value `to`: gliding there as that is changed
    /// from outside, at once under the pointer that holds it.
    pub fn glide(&self, rect: Rect, to: f64) -> f64 {
        let mut touches = self.touches.borrow_mut();
        touches.glide(rect.spot(), to, self.scale, self.now)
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
        self.button_icon(rect, icon, self.px(icon_size), 1.0);
        self.target(rect, action);
    }

    /// The icon in the middle of the button at `rect`, `size` pixels at `opacity`: drawn in under a press, giving way
    /// to another as it changes.
    pub fn button_icon(&self, rect: Rect, icon: &'static str, size: f64, opacity: f64) {
        let (x, y) = rect.middle();
        self.pressed(rect, size, || {
            self.sign(rect, icon, (x, y), |icon, shown| {
                let (left, top) = (x - size / 2.0, y - size / 2.0);
                self.icon(icon, left, top, size, opacity * shown);
            });
        });
    }

    /// `word` in the middle of the button at `rect`, in `ink`: drawn in under a press.
    pub fn button_word(&self, rect: Rect, word: &Text, ink: D2D1_COLOR_F) {
        let (x, y) = rect.middle();
        self.pressed(rect, word.width, || {
            let (left, top) = (x - word.width / 2.0, y - word.height / 2.0);
            let _ = word.draw(self.context, left, top, ink);
        });
    }

    /// `word` of the segment at `rect`: white as far as the lit `ground` is under it or while the pointer is on it,
    /// else `quiet`.
    pub fn segment_word(&self, rect: Rect, word: &Text, quiet: f64, ground: Option<Rect>) {
        let lit = if self.hovered(rect) {
            1.0
        } else {
            ground.map_or(0.0, |ground| rect.covered(ground))
        };
        self.button_word(rect, word, self.white(quiet + (1.0 - quiet) * lit));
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
        let opacity = if !enabled {
            opacity * 0.4
        } else if hover {
            1.0
        } else {
            opacity
        };
        self.button_icon(rect, icon, self.px(icon_size), opacity);
        if enabled {
            self.target(rect, action);
        }
    }
}
