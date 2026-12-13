// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Alerts: what the island grows down to show for a moment (gnome-extension/src/peek.js): a round badge with an
//! icon (or the song's cover) at the left, a title and a line under it, and a button at the right when there is
//! something to do. One shows at a time; one with the same key replaces it, others wait their turn. One that asks
//! (several buttons, a command, the assistant beside it) is laid out as a dialog (`decision`).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::decision::{self, Decision, Holes};
use super::osd::{self, Trail};
use super::pages::{Action, Cx, Kind, Rect};
use super::paint;
use super::text::Style;
use crate::motion::{Curve, IconMotion};

/// As much room left of the badge as above and below it; more at the right end, where words or a button end, clear
/// of the corner's curve; between the parts (`.isle-peek-row`). The badge (32, `.isle-peek-icon`), its icon (16),
/// a cover's corners (8), and the widest an alert gets (MAX_WIDTH).
const PADDING: f64 = 9.0;
const END_PADDING: f64 = 14.0;
const SPACING: f64 = 10.0;
const BADGE: f64 = 32.0;
const BADGE_ICON: f64 = 16.0;
const COVER_RADIUS: f64 = 8.0;
pub const MAX_WIDTH: f64 = crate::layout::ALERT_MAX_WIDTH;
/// A level's ring round the badge (peek.js's Ring: 32 px, its line 3, its track 0.18 of its colour, half as bright
/// again on glass) and the lit badge inside it (`.isle-peek-ring-badge`, 22 px).
const RING_LINE: f64 = 3.0;
const RING_TRACK: f64 = 0.18;
const RING_BADGE: f64 = 22.0;
/// A logo inside the ring (an AI plan's): 12 px (ringIconSize).
const RING_ICON: f64 = 12.0;
/// The part below the screen's top: the badge and its room above and below (HEIGHT).
pub const HEIGHT: f64 = BADGE + 2.0 * PADDING;
/// Its button (`.isle-pill-small`): 5 px above and below its word, 14 at its sides.
const BUTTON_PADDING: (f64, f64) = (5.0, 14.0);
/// At most this many wait their turn (those waiting on an answer aside: they never drop out).
const WAITING: usize = 4;

/// What leads an alert.
#[derive(Debug, Clone, PartialEq)]
pub enum Lead {
    /// One of Isle's icons on the badge, in the alert's colour.
    Icon(&'static str),
    /// A new song: its cover, or its player's logo (`app`) while it has none (`art`).
    Song { app: String, art: SongArt },
    /// A level as a ring round a small lit badge with one of Isle's icons (`size` px), and the level's figure at
    /// the right end ("42%"): an alert's `ring`, `ringIconSize` and `value` in peek.js.
    Ring {
        icon: &'static str,
        size: f64,
        level: f64,
        value: Option<String>,
    },
    /// A level as a ring round a smaller lit badge, its icon in its own colours (an AI plan's logo), and the level
    /// as a figure at the right end ("86%"; peek.js's ring and value).
    Gauge {
        icon: &'static str,
        share: f64,
        value: String,
    },
    /// The speaker whose waves follow the volume (VolumeGlyph in widgets.js).
    Volume(crate::osd::Glyph),
    /// An app's own colour logo (a notification's app, by its id), standing alone at APP_ICON with no badge, as
    /// GNOME's colour app icons do (peek.js's `appIcon`).
    App(String),
}

/// A song's alert's picture: its cover, the player's logo while the cover is not in, or the cover fading in over the
/// logo since it came (SONG_FADE), in the same square: nothing moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SongArt {
    Cover,
    Logo,
    Coming(Instant),
}

/// How long a song's cover takes to fade in over its player's logo.
pub const SONG_FADE: std::time::Duration = std::time::Duration::from_millis(160);

/// An app's logo in place of the badge (peek.js: `icon_size` 28).
const APP_ICON: f64 = 28.0;

impl Lead {
    /// How wide what leads is: the badge, or an app's logo.
    fn width(&self) -> f64 {
        match self {
            Lead::App(_) => APP_ICON,
            _ => BADGE,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    /// Another alert with the same key (and id) replaces this one.
    pub key: &'static str,
    /// Its own among others of its key: an agent's session, an ask's number.
    pub id: String,
    pub lead: Lead,
    pub title: String,
    /// The most lines its title may take before it is cut (`titleLines`); the island widens and grows by the line.
    pub title_lines: usize,
    pub subtitle: String,
    /// Its colour (the badge and its icon); none is neutral: white on grey.
    pub tone: Option<[f64; 3]>,
    /// A button at the right end: its word, and what it does.
    pub action: Option<(&'static str, Action)>,
    /// How long it shows (ms).
    pub millis: u32,
    /// The page a click on it opens.
    pub page: Option<Kind>,
    /// What one that asks has more: its buttons, a command, the assistant, its light.
    pub decision: Option<Box<Decision>>,
    /// What ends it at the right when it has no button nor figure: a level, or a short state (peek.js's accessory).
    pub trail: Trail,
    /// The motion its icon makes once as it appears (alerts.js's `motion`), and since when it showed (kept while
    /// it updates in place: the same key and title).
    pub motion: Option<IconMotion>,
    pub showed: Option<Instant>,
}

impl Default for Alert {
    fn default() -> Self {
        Self {
            key: "",
            id: String::new(),
            lead: Lead::Icon("isle-info-symbolic"),
            title: String::new(),
            title_lines: 1,
            subtitle: String::new(),
            tone: None,
            action: None,
            millis: 4000,
            page: None,
            decision: None,
            trail: Trail::None,
            motion: None,
            showed: None,
        }
    }
}

impl Alert {
    fn same(&self, other: &Alert) -> bool {
        self.key == other.key && self.id == other.id
    }

    /// Whether it only passes (the volume and brightness, Caps Lock: GNOME's `transient`): stale by the time the
    /// island could show it, so it never waits its turn behind the open island or a full-screen app.
    pub fn passing(&self) -> bool {
        matches!(self.key, super::osd::KEY | "keyboard")
    }

    /// Whether it waits on the user's answer: opening the island keeps it for later, and it never drops out.
    pub fn waits(&self) -> bool {
        self.decision
            .as_ref()
            .is_some_and(|d| d.waits && d.answered.is_none())
    }

    /// It came on screen: its buttons are armed a moment from now, and its icon makes its motion.
    fn shown(&mut self) {
        if let Some(decision) = &mut self.decision {
            decision.shown_at = Some(Instant::now());
        }
        self.showed = Some(Instant::now());
    }

    /// Whether its icon is still in its motion, or its ring sweeping.
    pub fn moving(&self) -> bool {
        let ring = matches!(self.lead, Lead::Ring { .. } | Lead::Gauge { .. });
        self.showed.is_some_and(|at| {
            self.motion
                .is_some_and(|motion| at.elapsed() < motion.length())
                || (ring && at.elapsed() < SWEEP_DELAY + SWEEP)
        })
    }
}

/// The alert on show and those waiting.
#[derive(Default)]
pub struct Alerts {
    pub shown: Option<Alert>,
    waiting: VecDeque<Alert>,
    /// The wheel's swipe over the alert on show.
    swipe: crate::swipe::Swipe,
}

impl Alerts {
    /// `alert` shows now if none does or it replaces the one on show (same key); otherwise it waits. Whether it
    /// shows now.
    pub fn post(&mut self, mut alert: Alert) -> bool {
        match &self.shown {
            Some(shown) if !shown.same(&alert) => {
                self.wait(alert);
                false
            }
            shown => {
                // Updating the one on show in place (its words the same): its icon's motion isn't played again.
                let showed = shown
                    .as_ref()
                    .filter(|shown| shown.title == alert.title)
                    .and_then(|shown| shown.showed);
                alert.shown();
                if showed.is_some() {
                    alert.showed = showed;
                }
                self.shown = Some(alert);
                true
            }
        }
    }

    /// `alert` waits its turn, after those waiting (one of its key replaced); past WAITING, the oldest that does
    /// not wait on an answer drops out.
    pub fn wait(&mut self, alert: Alert) {
        self.waiting.retain(|a| !a.same(&alert));
        if self.waiting.len() >= WAITING
            && let Some(old) = self.waiting.iter().position(|a| !a.waits())
        {
            self.waiting.remove(old);
        }
        self.waiting.push_back(alert);
    }

    /// The one on show goes back first in line, to show again after (an agent's ask, as another asks or the island
    /// opens).
    pub fn shelve(&mut self) {
        if let Some(shown) = self.shown.take() {
            self.waiting.push_front(shown);
        }
    }

    /// Makes way for one that shows at once (GNOME's 'instant' priority): the one on show waits first in line to
    /// come back, unless `passing` says it was a passing one itself (the volume), which is gone.
    pub fn shelve_unless(&mut self, passing: impl Fn(&Alert) -> bool) {
        if let Some(shown) = self.shown.take().filter(|shown| !passing(shown)) {
            self.waiting.retain(|a| !a.same(&shown));
            self.waiting.push_front(shown);
        }
    }

    /// The one on show is done: the next, if any.
    pub fn next(&mut self) -> Option<&Alert> {
        self.shown = self.waiting.pop_front();
        if let Some(shown) = &mut self.shown {
            shown.shown();
        }
        self.shown.as_ref()
    }

    /// Whether any waits its turn.
    pub fn any_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Takes `key`'s alert `id` away, on show or waiting; whether it was the one on show (it is gone from there too).
    pub fn remove(&mut self, key: &str, id: &str) -> bool {
        self.waiting.retain(|a| !(a.key == key && a.id == id));
        let shown = self
            .shown
            .as_ref()
            .is_some_and(|a| a.key == key && a.id == id);
        if shown {
            self.shown = None;
        }
        shown
    }

    /// Those of `key` (on show first, then waiting), for what they hold.
    pub fn of(&self, key: &str) -> impl Iterator<Item = &Alert> {
        self.shown
            .iter()
            .chain(self.waiting.iter())
            .filter(move |a| a.key == key)
    }

    /// Forgets them all (the island opened, or hid), but those waiting on an answer: they wait their turn, the one
    /// on show first.
    pub fn clear(&mut self) {
        self.shelve();
        self.waiting.retain(Alert::waits);
    }
}

/// The widest its title and line may be, and its button's size, in pixels.
struct Measure {
    texts: f64,
    button: Option<(f64, f64)>,
    /// The width of what ends it otherwise (a level, a state).
    trail: Option<f64>,
    /// Its title over more than one line.
    lines: usize,
}

fn measure(cx: &Cx, alert: &Alert) -> Measure {
    let button = alert.action.as_ref().and_then(|(word, _)| {
        cx.line(word, Style::PeekButton).map(|w| {
            (
                w.width + cx.px(2.0 * BUTTON_PADDING.1),
                w.height + cx.px(2.0 * BUTTON_PADDING.0),
            )
        })
    });
    // A figure takes the button's place at the right end (`.isle-peek-value`).
    let button = button.or_else(|| {
        value(alert)
            .and_then(|value| cx.line(value, Style::PeekValue))
            .map(|v| (v.width, v.height))
    });
    // Without either, a level or a state does (`setAlert` in peek.js).
    let trail = button
        .is_none()
        .then(|| osd::trail_width(cx, &alert.trail))
        .flatten();
    let room = cx.px(MAX_WIDTH - PADDING - alert.lead.width() - SPACING - END_PADDING)
        - button
            .map(|(w, _)| w)
            .or(trail)
            .map(|w| w + cx.px(SPACING))
            .unwrap_or(0.0);
    let (title, lines) = decision::plain_title(cx, alert);
    let title = title.map(|t| t.width).unwrap_or(0.0);
    let subtitle = cx
        .line(&alert.subtitle, Style::PeekSubtitle)
        .map(|t| t.width)
        .unwrap_or(0.0);
    Measure {
        texts: if lines > 1 {
            room
        } else {
            title.max(subtitle).min(room).ceil()
        },
        button,
        trail,
        lines,
    }
}

/// The figure at its right end, if it has one.
fn value(alert: &Alert) -> Option<&str> {
    match &alert.lead {
        Lead::Ring { value, .. } => value.as_deref(),
        Lead::Gauge { value, .. } => Some(value),
        _ => None,
    }
}

/// How wide and tall `alert` is, in CSS pixels: as its content asks, up to MAX_WIDTH, HEIGHT tall and a line more
/// for each more line of its title; one that asks as decision.rs lays it out.
pub fn size(cx: &Cx, alert: &Alert) -> (f64, f64) {
    if decision::decides(cx, alert) {
        return decision::size(cx, alert);
    }
    let at = measure(cx, alert);
    if at.lines > 1 {
        let (title, _) = decision::plain_title(cx, alert);
        let line = title.map(|t| t.height / at.lines as f64).unwrap_or(0.0);
        return (
            MAX_WIDTH,
            (HEIGHT + (at.lines - 1) as f64 * line / cx.scale).ceil(),
        );
    }
    let pixels = cx.px(PADDING + alert.lead.width() + SPACING + END_PADDING)
        + at.texts
        + at.button
            .map(|(w, _)| w)
            .or(at.trail)
            .map(|w| w + cx.px(SPACING))
            .unwrap_or(0.0);
    let width = (pixels / cx.scale).min(MAX_WIDTH).ceil();
    (
        crate::layout::alert_width(width, matches!(alert.lead, Lead::Song { .. })),
        HEIGHT,
    )
}

/// Draws `alert` in its body, `body` the island's part below the screen's top (or a pill's gap), with `cover` the
/// picture that leads it: the song's cover, or the app's logo. What its buttons cover of the island's light under it (one that asks).
pub fn draw(
    cx: &Cx,
    alert: &Alert,
    body: Rect,
    cover: Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap1>,
    logo: Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap1>,
) -> Holes {
    if decision::decides(cx, alert) {
        return decision::draw(cx, alert, body, |x, y| {
            badge(cx, alert, x, y, (cover, logo))
        });
    }
    let at = measure(cx, alert);
    // The whole alert opens its page; its button, said after, is on top of it.
    cx.target(body, Action::OpenAlert);
    let (_, middle) = body.middle();
    let x = body.x + cx.px(PADDING);
    let lead = cx.px(alert.lead.width());
    badge(cx, alert, x, middle - lead / 2.0, (cover, logo));
    let texts_x = x + lead + cx.px(SPACING);
    let title = if at.lines > 1 {
        decision::plain_title(cx, alert).0
    } else {
        cx.fitted(&alert.title, Style::PeekTitle, at.texts)
    };
    let subtitle = (!alert.subtitle.is_empty())
        .then(|| cx.fitted(&alert.subtitle, Style::PeekSubtitle, at.texts))
        .flatten();
    let height = title.as_ref().map(|t| t.height).unwrap_or(0.0)
        + subtitle.as_ref().map(|t| t.height).unwrap_or(0.0);
    let mut ty = middle - height / 2.0;
    if let Some(title) = title {
        let _ = title.draw(cx.context, texts_x, ty, cx.white(1.0));
        ty += title.height;
    }
    if let Some(subtitle) = subtitle {
        // A step brighter on glass (`.isle-translucent .isle-peek-subtitle`).
        let quiet = if cx.glass { 0.67 } else { 0.5 };
        let _ = subtitle.draw(cx.context, texts_x, ty, cx.white(quiet));
    }
    if let (Some((word, action)), Some((w, h))) = (&alert.action, at.button) {
        let rect = Rect::new(
            body.right() - cx.px(END_PADDING) - w,
            middle - h / 2.0,
            w,
            h,
        );
        // A meeting's Join is the one to press (alerts.js's `primary`): in the accent (`.isle-pill-accent`), which
        // is Windows' own, written on as Windows writes on it.
        let accent = matches!(
            action,
            Action::Calendar(super::pages::calendar::Ask::Join(_))
        );
        let fill = cx.hover_fill(rect, |hover| match (accent, cx.glass, hover) {
            (true, _, false) => cx.rgba(crate::look::accent(), 1.0),
            (true, _, true) => cx.rgba(crate::look::accent_hover(), 1.0),
            (false, true, false) => cx.white(0.14),
            (false, true, true) => cx.white(0.2),
            (false, false, false) => cx.rgba([0.173, 0.173, 0.18], 1.0),
            (false, false, true) => cx.rgba([0.227, 0.227, 0.235], 1.0),
        });
        cx.pill(rect, h / 2.0, fill);
        if let Some(word) = cx.line(word, Style::PeekButton) {
            let ink = if accent {
                cx.rgba(crate::look::on_accent(), 1.0)
            } else {
                cx.white(1.0)
            };
            let _ = word.draw(
                cx.context,
                rect.x + (w - word.width) / 2.0,
                middle - word.height / 2.0,
                ink,
            );
        }
        cx.target(rect, action.clone());
    } else if let Some(value) = value(alert) {
        // Counting up with the sweep, its room kept: right-aligned as the whole figure is.
        let whole = cx.line(value, Style::PeekValue);
        let now =
            counted(value, sweep(alert, cx.now).0).and_then(|v| cx.line(&v, Style::PeekValue));
        if let (Some(whole), Some(now)) = (whole, now) {
            let _ = now.draw(
                cx.context,
                body.right() - cx.px(END_PADDING) - whole.width.max(now.width),
                middle - now.height / 2.0,
                cx.white(1.0),
            );
        }
    } else if let Some(w) = at.trail {
        let rgb = alert.tone.unwrap_or([1.0, 1.0, 1.0]);
        let neutral = alert.tone.is_none();
        osd::draw_trail(
            cx,
            &alert.trail,
            (rgb, neutral),
            body.right() - cx.px(END_PADDING) - w,
            middle,
        );
    }
    Holes::new()
}

/// A new alert's ring sweeps from empty to its level once the island made room (SWEEP_DELAY), over SWEEP, eased
/// out cubically, as its badge pops in from POP_FROM of its size over POP (ease-out-back); its figure counts up
/// with it (widgets.js's `fillTo`, peek.js's `_syncCount`).
const SWEEP_DELAY: Duration = Duration::from_millis(350);
const SWEEP: Duration = Duration::from_millis(1000);
const POP: Duration = Duration::from_millis(450);
const POP_FROM: f64 = 0.6;

/// How far a ring alert's sweep has come (0 to 1), and its badge's size (to 1).
fn sweep(alert: &Alert, now: Instant) -> (f64, f64) {
    let Some(at) = alert.showed else {
        return (1.0, 1.0);
    };
    let gone = now
        .saturating_duration_since(at)
        .saturating_sub(SWEEP_DELAY);
    let part = |length: Duration| (gone.as_secs_f64() / length.as_secs_f64()).min(1.0);
    (
        Curve::OutCubic.at(part(SWEEP)),
        POP_FROM + (1.0 - POP_FROM) * Curve::OutBack.at(part(POP)),
    )
}

/// The ring's figure as it counts up with the sweep ("64%" is "  7%" a moment in, in figure spaces so it keeps
/// its width), none before it starts (it would read as empty); other figures as they are.
fn counted(value: &str, swept: f64) -> Option<String> {
    let Some(number) = value
        .strip_suffix('%')
        .and_then(|digits| digits.parse::<u32>().ok())
    else {
        return Some(value.to_owned());
    };
    let shown = (f64::from(number) * swept).round().min(f64::from(number)) as u32;
    if shown == 0 {
        return None;
    }
    let digits = value.len() - 1;
    Some(format!("{shown:\u{2007}>digits$}%"))
}

/// Draws `draw` (the alert's icon, centred on `middle`) where its motion has it now: bigger, across, down, faded;
/// `grown`, as its badge has popped in.
fn posed(cx: &Cx, alert: &Alert, (mx, my): (f64, f64), grown: f64, draw: impl FnOnce(&Cx)) {
    let pose = alert
        .motion
        .zip(alert.showed)
        .map(|(motion, at)| motion.pose(cx.now.saturating_duration_since(at)))
        .unwrap_or(crate::motion::Pose {
            scale: 1.0,
            x: 0.0,
            y: 0.0,
            opacity: 1.0,
        });
    let pose = crate::motion::Pose {
        scale: pose.scale * grown,
        ..pose
    };
    if pose.scale == 1.0 && pose.x == 0.0 && pose.y == 0.0 && pose.opacity == 1.0 {
        return draw(cx);
    }
    let faded = Cx {
        alpha: cx.alpha * pose.opacity,
        ..*cx
    };
    use windows_numerics::Matrix3x2;
    unsafe {
        let mut before = Matrix3x2::default();
        cx.context.GetTransform(&mut before);
        let (x, y) = (cx.px(pose.x), cx.px(pose.y));
        let place = Matrix3x2::translation(-mx as f32, -my as f32)
            * Matrix3x2::scale(pose.scale as f32, pose.scale as f32)
            * Matrix3x2::translation((mx + x) as f32, (my + y) as f32);
        cx.context.SetTransform(&(place * before));
        draw(&faded);
        cx.context.SetTransform(&before);
    }
}

/// The badge at (`x`, `y`): the song's cover (or its player's `logo`), an app's logo, or the alert's icon lit from
/// the top in its colour. `cover`: the song's cover, or the app's logo for an app's alert.
fn badge(
    cx: &Cx,
    alert: &Alert,
    x: f64,
    y: f64,
    (cover, logo): (
        Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap1>,
        Option<&windows::Win32::Graphics::Direct2D::ID2D1Bitmap1>,
    ),
) {
    let badge = cx.px(alert.lead.width());
    // A song's cover fading in over its player's logo: how far.
    let song_cover = |art: &SongArt| match art {
        SongArt::Cover => 1.0,
        SongArt::Logo => 0.0,
        SongArt::Coming(at) => {
            (cx.now.saturating_duration_since(*at).as_secs_f64() / SONG_FADE.as_secs_f64()).min(1.0)
        }
    };
    if let Lead::Song { art, .. } = &alert.lead {
        let shown = if cover.is_some() {
            song_cover(art)
        } else {
            0.0
        };
        if shown < 1.0
            && let Some(logo) = logo
        {
            super::pages::notifications::draw_logo(
                cx.context,
                logo,
                x,
                y,
                badge,
                cx.alpha * (1.0 - shown),
            );
        }
        if let Some(cover) = cover.filter(|_| shown > 0.0) {
            let _ = paint::draw_cover(
                cx.context,
                cover,
                x,
                y,
                badge,
                cx.px(COVER_RADIUS),
                cx.alpha * shown,
            );
        }
        if shown > 0.0 || logo.is_some() {
            return;
        }
    }
    match (&alert.lead, cover) {
        (Lead::App(_), Some(logo)) => {
            super::pages::notifications::draw_logo(cx.context, logo, x, y, badge, cx.alpha);
        }
        (
            Lead::Ring {
                icon, size, level, ..
            },
            _,
        ) => {
            let (rx, ry, grown) = ring(cx, alert, x + badge / 2.0, y + badge / 2.0, *level);
            let glyph = cx.px(*size);
            let (ix, iy) = (rx - glyph / 2.0, ry - glyph / 2.0);
            posed(cx, alert, (rx, ry), grown, |cx| match alert.tone {
                Some(rgb) => cx
                    .icons
                    .draw_colored(cx.context, icon, ix, iy, glyph, cx.alpha, rgb),
                None => cx.icon(icon, ix, iy, glyph, 1.0),
            });
        }
        (Lead::Gauge { icon, share, .. }, _) => {
            // The logo in its own colours.
            let (rx, ry, grown) = ring(cx, alert, x + badge / 2.0, y + badge / 2.0, *share);
            let glyph = cx.px(RING_ICON);
            posed(cx, alert, (rx, ry), grown, |cx| {
                cx.icon(icon, rx - glyph / 2.0, ry - glyph / 2.0, glyph, 1.0)
            });
        }
        (lead, _) => {
            // Lit from the top in the alert's colour, grey when neutral or behind a mark in its own colour; a
            // hairline along its top.
            let (rgb, top, bottom) = match alert.tone.filter(|_| !coloured_mark(lead)) {
                Some(rgb) => (rgb, 0.34, 0.16),
                None => ([1.0, 1.0, 1.0], 0.16, 0.08),
            };
            let _ = paint::gradient_pill(
                cx.context,
                [x, y, badge, badge],
                badge / 2.0,
                cx.rgba(rgb, top),
                cx.rgba(rgb, bottom),
            );
            let _ = paint::outline_pill(
                cx.context,
                [x, y, badge, badge],
                badge / 2.0,
                cx.white(0.06),
                cx.scale,
            );
            let name = match lead {
                Lead::Icon(name)
                | Lead::Ring { icon: name, .. }
                | Lead::Gauge { icon: name, .. } => name,
                Lead::Song { .. } | Lead::Volume(_) => "isle-music",
                Lead::App(_) => "isle-info-symbolic",
            };
            let size = cx.px(BADGE_ICON);
            let (ix, iy) = (x + (badge - size) / 2.0, y + (badge - size) / 2.0);
            let middle = (x + badge / 2.0, y + badge / 2.0);
            match (lead, alert.tone) {
                // The volume's speaker, always neutral: white (`osd` in alerts.js).
                (Lead::Volume(glyph), _) => osd::draw_glyph(cx, glyph, ix, iy, size),
                // An AI's mark in its own colours, as GNOME leaves a logo its own.
                (_, Some(_)) if crate::usage::is_mark(name) => {
                    posed(cx, alert, middle, 1.0, |cx| {
                        cx.icon(name, ix, iy, size, 1.0)
                    })
                }
                (_, Some(rgb)) => posed(cx, alert, middle, 1.0, |cx| {
                    cx.icons
                        .draw_colored(cx.context, name, ix, iy, size, cx.alpha, rgb)
                }),
                (_, None) => posed(cx, alert, middle, 1.0, |cx| {
                    cx.icon(name, ix, iy, size, 1.0)
                }),
            }
        }
    }
}

/// Whether `lead` shows an AI's mark drawn in its own colour (`usage::coloured_mark`).
fn coloured_mark(lead: &Lead) -> bool {
    match lead {
        Lead::Icon(name) | Lead::Gauge { icon: name, .. } | Lead::Ring { icon: name, .. } => {
            crate::usage::coloured_mark(name)
        }
        _ => false,
    }
}

/// A level's ring round (`rx`, `ry`) in the alert's colour (white when neutral), sweeping to it as a new alert
/// shows, its badge inside lit from the top as the others are and popping in; its middle, and how far the badge
/// has grown.
fn ring(cx: &Cx, alert: &Alert, rx: f64, ry: f64, level: f64) -> (f64, f64, f64) {
    let (swept, grown) = sweep(alert, cx.now);
    let rgb = alert.tone.unwrap_or([1.0, 1.0, 1.0]);
    let badge = cx.px(BADGE);
    let line = cx.px(RING_LINE);
    let track = RING_TRACK * if cx.glass { 1.5 } else { 1.0 };
    let _ = paint::ring(
        cx.context,
        rx,
        ry,
        badge / 2.0 - line / 2.0,
        line,
        level.clamp(0.0, 1.0) * swept,
        cx.rgba(rgb, 1.0),
        cx.rgba(rgb, track),
    );
    let inner = cx.px(RING_BADGE) * grown;
    // The badge in the ring's colour, grey when neutral or behind a mark in its own colour.
    let (lit, top, bottom) = if alert.tone.is_some() && !coloured_mark(&alert.lead) {
        (rgb, 0.34, 0.16)
    } else {
        ([1.0, 1.0, 1.0], 0.16, 0.08)
    };
    let _ = paint::gradient_pill(
        cx.context,
        [rx - inner / 2.0, ry - inner / 2.0, inner, inner],
        inner / 2.0,
        cx.rgba(lit, top),
        cx.rgba(lit, bottom),
    );
    (rx, ry, grown)
}

impl super::App {
    /// The wheel over the alert on show (controller.js's `_onAlertScroll`, `swipe.rs`): turned down, as a page
    /// scrolls on, the alert goes up and away; turned up, it opens, as a click on it does. One that waits on an
    /// answer stays: it has its buttons. Whether the wheel's turn was the alert's (also the rest of a swipe that
    /// counted, wherever it lands now).
    pub(super) fn alert_wheel(&mut self, delta: i32) -> bool {
        use crate::swipe::Turn;
        let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
        let swipe = &mut self.island.alerts.swipe;
        if self.island.state != crate::layout::State::Alert {
            // The alert went with the swipe: its rest is spent too, however long it goes on.
            let spent = swipe.spent(now);
            if spent {
                swipe.turn(delta, now);
            }
            return spent;
        }
        let waits = self.island.alerts.shown.as_ref().is_some_and(Alert::waits);
        if waits {
            return true;
        }
        match swipe.turn(delta, now) {
            Turn::Nothing => {}
            Turn::Away => self.alert_done(),
            Turn::Open => self.act(Action::OpenAlert),
        }
        true
    }
}
