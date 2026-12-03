// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Shelf's Phone tab while sharing with a phone (gnome-extension/src/pages/phone.js): the QR code beside it, what
//! to do with it, the phones that ask to connect (Allow or Deny here too), those let in, and what to know about the
//! network; at its foot, how to get through Windows Firewall until a phone has, else the link to send another way.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

use super::clips::{Cut, Words};
use super::{Ask, ease_out, faded};
use crate::share::Trust;
use crate::win::pages::{Action, Cx, Rect};
use crate::win::text::Style;

/// The tallest the code may be (the page's height less its top padding), the white modules round it, its corners
/// (CODE_HEIGHT, QUIET, CODE_RADIUS); 16 px between the tab and the code (`.isle-shelf`'s spacing).
const CODE_HEIGHT: f64 = 144.0;
const QUIET: usize = 2;
const CODE_RADIUS: f64 = 10.0;
const CODE_SPACING: f64 = 16.0;
/// Phones asking shown at once, and rows of any kind (MAX_ASKS_SHOWN, MAX_ROWS); a phone taken off or gone says so
/// this long, then fades (LEAVING_MS, FADE_MS); "Copied" stays this long on its button (COPIED_MS).
const MAX_ASKS: usize = 2;
const MAX_ROWS: usize = 3;
const LEAVING: Duration = Duration::from_millis(3000);
const FADE: Duration = Duration::from_millis(200);
/// Faded, the row folds away this fast, what is under it sliding up (FOLD_MS).
const FOLD: Duration = Duration::from_millis(220);
const COPIED: Duration = Duration::from_millis(1500);
/// Every block 6 px under the one before (`.isle-phone-*`'s padding-bottom); a step's number a 16 px disc 8 px
/// from its words, steps 2 apart; a phone's dot 7 px; × a 10 px cross 4 px round; a row's parts 8 apart.
const BLOCK: f64 = 6.0;
const STEP_DISC: f64 = 16.0;
const STEP_SPACING: f64 = 8.0;
const STEPS_SPACING: f64 = 2.0;
const DOT: f64 = 7.0;
const REMOVE_ICON: f64 = 10.0;
const REMOVE_PADDING: f64 = 4.0;
const ROW_SPACING: f64 = 8.0;
/// A small pill button: 5 px above and below its word, 14 at its sides (`.isle-pill-small`).
const PILL_PADDING: (f64, f64) = (5.0, 14.0);
/// How to connect, one short step a line (STEPS), and what the island says of the network (NETWORK_NOTES).
const STEPS: [&str; 3] = [
    "Same Wi-Fi as this computer, or its hotspot",
    "Scan the code with the camera",
    "Allow it here with the code it shows",
];
/// The signal colours: green, and orange; on glass a quarter towards white.
const GREEN: [[f64; 3]; 2] = [
    [
        0x30 as f64 / 255.0,
        0xd1 as f64 / 255.0,
        0x58 as f64 / 255.0,
    ],
    [100.0 / 255.0, 220.0 / 255.0, 130.0 / 255.0],
];
const ORANGE: [[f64; 3]; 2] = [
    [1.0, 0x9f as f64 / 255.0, 0x0a as f64 / 255.0],
    [1.0, 183.0 / 255.0, 71.0 / 255.0],
];

/// What a click on the phone's parts asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum PhoneAsk {
    /// Files' Phone: share the Shelf with a phone.
    Start,
    Stop,
    /// Allow or deny the phone asking, by its id.
    Answer(String, bool),
    /// Take the phone let in off.
    Remove(String),
    /// The address, for another way to the phone.
    CopyLink,
    /// Windows' list of apps let through its firewall.
    Firewall,
}

/// A phone, as the tab shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct PhoneRow {
    pub id: String,
    pub device: String,
    pub address: String,
    pub code: String,
    /// Here, or away (dim; it can still come back).
    pub here: bool,
}

/// Sharing as the tab shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Sharing {
    pub qr: Vec<String>,
    pub url: String,
    pub trust: Trust,
    /// No phone has got through yet: the firewall may stand in the way.
    pub firewall: bool,
    pub asking: Vec<PhoneRow>,
    pub phones: Vec<PhoneRow>,
}

/// A row saying goodbye: what it says, and since when.
struct Leaving {
    id: String,
    words: String,
    since: Instant,
}

#[derive(Default)]
pub struct PhoneView {
    shown: Option<Sharing>,
    leaving: Vec<Leaving>,
    /// Phones taken off with ×, until no longer listed.
    removing: Vec<String>,
    copied_at: Option<Instant>,
    words: Words,
}

/// What the island says of the network, by its trust.
fn note(trust: Trust) -> Option<&'static str> {
    match trust {
        Trust::Public => Some("This network looks public \u{b7} use your phone\u{2019}s hotspot"),
        Trust::Open => Some("Open Wi-Fi: others nearby could see the files \u{b7} try a hotspot"),
        Trust::Unknown => Some("Only share on a network you trust"),
        Trust::Home => None,
    }
}

impl PhoneView {
    pub fn sharing(&self) -> bool {
        self.shown.is_some()
    }

    /// Sharing as it stands, or not at all (every row goes at once: a new start shows the steps).
    pub fn set(&mut self, shown: Option<Sharing>) {
        let Some(mut shown) = shown else {
            self.shown = None;
            self.leaving.clear();
            self.removing.clear();
            return;
        };
        let now = Instant::now();
        // A phone that was in and isn't any more says it left.
        if let Some(before) = &self.shown {
            for phone in &before.phones {
                let still = shown.phones.iter().any(|p| p.id == phone.id);
                let saying = self.leaving.iter().any(|l| l.id == phone.id);
                if !still && !saying {
                    self.leaving.push(Leaving {
                        id: phone.id.clone(),
                        words: format!("{} left", phone.device),
                        since: now,
                    });
                }
            }
        }
        self.removing
            .retain(|id| shown.phones.iter().any(|phone| phone.id == *id));
        shown
            .phones
            .retain(|phone| !self.removing.contains(&phone.id));
        // Back while its row says goodbye: a fresh row.
        self.leaving
            .retain(|leaving| !shown.phones.iter().any(|phone| phone.id == leaving.id));
        shown.asking.truncate(MAX_ASKS);
        self.shown = Some(shown);
    }

    /// × on a phone: its row says so in place, then goes.
    pub fn take_off(&mut self, id: &str) {
        let Some(phone) = self
            .shown
            .as_ref()
            .and_then(|shown| shown.phones.iter().find(|phone| phone.id == id))
        else {
            return;
        };
        self.leaving.push(Leaving {
            id: id.to_owned(),
            words: format!("\u{2713} {} disconnected", phone.device),
            since: Instant::now(),
        });
        self.removing.push(id.to_owned());
        if let Some(shown) = &mut self.shown {
            shown.phones.retain(|phone| phone.id != id);
        }
    }

    pub fn copied(&mut self) {
        self.copied_at = Some(Instant::now());
    }

    /// Rows still saying goodbye at `now`.
    fn leaving_now(&self, now: Instant) -> impl Iterator<Item = &Leaving> {
        self.leaving.iter().filter(move |leaving| {
            now.saturating_duration_since(leaving.since) < LEAVING + FADE + FOLD
        })
    }

    /// Whether a row is fading now.
    pub fn animating(&self, now: Instant) -> bool {
        self.leaving.iter().any(|leaving| {
            let gone = now.saturating_duration_since(leaving.since);
            gone >= LEAVING && gone < LEAVING + FADE + FOLD
        })
    }

    /// When a row begins to fade, or "Copied" gives its button back.
    pub fn wake_in(&self, now: Instant) -> Option<Duration> {
        let fades = self.leaving.iter().map(|leaving| leaving.since + LEAVING);
        let gone = self
            .leaving
            .iter()
            .map(|leaving| leaving.since + LEAVING + FADE + FOLD);
        let copied = self.copied_at.map(|at| at + COPIED);
        fades
            .chain(gone)
            .chain(copied)
            .filter(|at| *at > now)
            .min()
            .map(|at| at - now)
    }

    /// The code's side in pixels (as big as fits the page in whole pixels a module), or none while not sharing.
    pub fn code_side(&self, cx: &Cx) -> Option<(f64, usize)> {
        let shown = self.shown.as_ref()?;
        let count = shown.qr.len() + 2 * QUIET;
        if shown.qr.is_empty() {
            return None;
        }
        let module = (cx.px(CODE_HEIGHT) / count as f64).floor().max(1.0);
        Some((module * count as f64, module as usize))
    }

    /// The room the code takes at the page's right: its side and the gap before it.
    pub fn code_room(&self, cx: &Cx) -> f64 {
        self.code_side(cx)
            .map_or(0.0, |(side, _)| side + cx.px(CODE_SPACING))
    }

    /// The code, black on white, at the top right of `area`, each module whole pixels so it is sharp at any scale.
    pub fn draw_code(&self, cx: &Cx, area: Rect) {
        let (Some(shown), Some((side, module))) = (&self.shown, self.code_side(cx)) else {
            return;
        };
        let (x, y) = ((area.right() - side).round(), area.y.round());
        let module = module as f64;
        let radius = cx.px(CODE_RADIUS).min(QUIET as f64 * module);
        // Black on white under a contrast theme too: a phone's camera reads it so, and not every one inverted.
        crate::win::paint::as_is(|| {
            cx.pill(Rect::new(x, y, side, side), radius, cx.rgba([1.0; 3], 1.0))
        });
        let Ok(black) = (unsafe {
            cx.context
                .CreateSolidColorBrush(&cx.rgba([0.0; 3], 1.0), None)
        }) else {
            return;
        };
        for (row, line) in shown.qr.iter().enumerate() {
            let top = y + (QUIET + row) as f64 * module;
            let bytes = line.as_bytes();
            let mut column = 0;
            // A run of dark modules as one rectangle.
            while column < bytes.len() {
                if bytes[column] != b'1' {
                    column += 1;
                    continue;
                }
                let start = column;
                while column < bytes.len() && bytes[column] == b'1' {
                    column += 1;
                }
                let left = x + (QUIET + start) as f64 * module;
                unsafe {
                    cx.context.FillRectangle(
                        &D2D_RECT_F {
                            left: left as f32,
                            top: top as f32,
                            right: (left + (column - start) as f64 * module) as f32,
                            bottom: (top + module) as f32,
                        },
                        &black,
                    );
                }
            }
        }
    }

    /// The tab's column: the title, the steps or the rows, the network's note; at its foot, the firewall or the
    /// link.
    pub fn draw(&self, cx: &Cx, view: Rect) {
        let Some(shown) = &self.shown else {
            return;
        };
        let glass = usize::from(cx.glass);
        let block = cx.px(BLOCK);
        let leaving: Vec<&Leaving> = self.leaving_now(cx.now).collect();
        let asks = shown.asking.len();
        let phones = shown.phones.len() + leaving.len();
        let connected = asks + phones > 0;
        let mut y = view.y;
        // Asked, the rows say it all; with three phones in, the title makes room.
        if asks == 0
            && phones < MAX_ROWS
            && let Some(title) = cx.line("Scan with your phone", Style::Title)
        {
            let _ = title.draw(cx.context, view.x, y, cx.white(1.0));
            y += title.height + block;
        }
        let warn = matches!(shown.trust, Trust::Public | Trust::Open);
        if !connected {
            // Three numbered steps, the first a warning on a network to avoid.
            let disc = cx.px(STEP_DISC);
            let text_x = view.x + disc + cx.px(STEP_SPACING);
            for (index, step) in STEPS.iter().enumerate() {
                let (words, ink) = if index == 0 && warn {
                    (
                        note(shown.trust).unwrap_or(step),
                        cx.rgba(ORANGE[glass], 1.0),
                    )
                } else {
                    (*step, cx.white(if cx.glass { 0.9 } else { 0.82 }))
                };
                cx.pill(
                    Rect::new(view.x, y, disc, disc),
                    disc / 2.0,
                    cx.white(if cx.glass { 0.2 } else { 0.14 }),
                );
                if let Some(digit) =
                    self.words
                        .line(cx, &(index + 1).to_string(), 10.0, 700, disc, Cut::End)
                {
                    let _ = digit.draw(
                        cx.context,
                        view.x + (disc - digit.width) / 2.0,
                        y + (disc - digit.height) / 2.0 + cx.px(0.5),
                        cx.white(1.0),
                    );
                }
                let height =
                    match self
                        .words
                        .wrapped(cx, words, 12.0, 400, false, view.right() - text_x, 2)
                    {
                        Some(text) => {
                            let _ = text.draw(cx.context, text_x, y, ink);
                            text.height.max(disc)
                        }
                        None => disc,
                    };
                y += height + cx.px(STEPS_SPACING);
            }
            y += block - cx.px(STEPS_SPACING);
        }
        let mut rows = 0;
        for ask in &shown.asking {
            if rows >= MAX_ROWS {
                break;
            }
            y = self.draw_ask(cx, view, y, ask) + block;
            rows += 1;
        }
        for phone in &shown.phones {
            if rows >= MAX_ROWS {
                break;
            }
            y = self.draw_phone(cx, view, y, phone) + block;
            rows += 1;
        }
        for leaving in leaving {
            if rows >= MAX_ROWS {
                break;
            }
            let gone = cx.now.saturating_duration_since(leaving.since);
            let opacity = if gone < LEAVING {
                1.0
            } else {
                (1.0 - ease_out((gone - LEAVING).as_secs_f64() / FADE.as_secs_f64())).max(0.0)
            };
            // Faded, it folds: its room shrinks, what is under it sliding up.
            let room = if gone < LEAVING + FADE {
                1.0
            } else {
                1.0 - ease_out((gone - LEAVING - FADE).as_secs_f64() / FOLD.as_secs_f64())
            };
            let dim = faded(cx, opacity);
            let x = view.x + cx.px(DOT + ROW_SPACING);
            if let Some(text) =
                self.words
                    .wrapped(&dim, &leaving.words, 12.0, 400, false, view.right() - x, 2)
            {
                if opacity > 0.0 {
                    let _ = text.draw(
                        dim.context,
                        x,
                        y,
                        dim.white(if dim.glass { 0.7 } else { 0.55 }),
                    );
                }
                y += (text.height + block) * room.clamp(0.0, 1.0);
            }
            rows += 1;
        }
        if connected
            && rows < MAX_ROWS
            && let Some(words) = note(shown.trust)
        {
            let size = cx.px(12.0);
            let x = view.x + size + cx.px(6.0);
            let ink = cx.rgba(ORANGE[glass], 1.0);
            cx.icons.draw_colored(
                cx.context,
                "isle-warning-symbolic",
                view.x,
                y + cx.px(1.0),
                size,
                cx.alpha,
                ORANGE[glass],
            );
            if let Some(text) = self
                .words
                .wrapped(cx, words, 12.0, 400, false, view.right() - x, 2)
            {
                let _ = text.draw(cx.context, x, y, ink);
            }
        }
        if !connected {
            self.draw_foot(cx, view, shown);
        }
    }

    /// A phone asking: its code, what it is and where from; Deny and Allow answer this phone. The row's bottom.
    fn draw_ask(&self, cx: &Cx, view: Rect, y: f64, ask: &PhoneRow) -> f64 {
        let deny = pill_width(cx, "Deny");
        let allow = pill_width(cx, "Allow");
        let spacing = cx.px(ROW_SPACING);
        let words_width = (view.w - deny - allow - 2.0 * spacing).max(1.0);
        let code = self.words.line(
            cx,
            &format!("Code {}", ask.code),
            13.0,
            700,
            words_width,
            Cut::End,
        );
        let what = self.words.wrapped(
            cx,
            &format!("{} \u{b7} {}", ask.device, ask.address),
            12.0,
            400,
            false,
            words_width,
            2,
        );
        let height =
            code.as_ref().map_or(0.0, |t| t.height) + what.as_ref().map_or(0.0, |t| t.height);
        let pill = pill_height(cx);
        let row = height.max(pill);
        let mut top = y + (row - height) / 2.0;
        if let Some(code) = code {
            let _ = code.draw(cx.context, view.x, top, cx.white(1.0));
            top += code.height;
        }
        if let Some(what) = what {
            let _ = what.draw(
                cx.context,
                view.x,
                top,
                cx.white(if cx.glass { 0.7 } else { 0.55 }),
            );
        }
        let middle = y + row / 2.0;
        let allow_rect = Rect::new(view.right() - allow, middle - pill / 2.0, allow, pill);
        let deny_rect = Rect::new(
            allow_rect.x - spacing - deny,
            middle - pill / 2.0,
            deny,
            pill,
        );
        pill_button(cx, deny_rect, "Deny", false);
        pill_button(cx, allow_rect, "Allow", true);
        cx.target(
            deny_rect,
            Action::Shelf(Ask::Phone(PhoneAsk::Answer(ask.id.clone(), false))),
        );
        cx.target(
            allow_rect,
            Action::Shelf(Ask::Phone(PhoneAsk::Answer(ask.id.clone(), true))),
        );
        y + row
    }

    /// A phone let in: a green dot (grey and dim while away), what it is and where, × to take it off. Its bottom.
    fn draw_phone(&self, cx: &Cx, view: Rect, y: f64, phone: &PhoneRow) -> f64 {
        let glass = usize::from(cx.glass);
        let size = cx.px(REMOVE_ICON + 2.0 * REMOVE_PADDING);
        let spacing = cx.px(ROW_SPACING);
        let x = view.x + cx.px(DOT) + spacing;
        let width = (view.right() - size - spacing - x).max(1.0);
        let words = if phone.here {
            format!("{} \u{b7} {}", phone.device, phone.address)
        } else {
            format!("{} \u{b7} {} \u{b7} away", phone.device, phone.address)
        };
        let weight = if phone.here { 600 } else { 400 };
        let text = self
            .words
            .wrapped(cx, &words, 12.0, weight, false, width, 2);
        let row = text.as_ref().map_or(0.0, |t| t.height).max(size);
        let middle = y + row / 2.0;
        let dot = cx.px(DOT);
        let fill = if phone.here {
            cx.rgba(GREEN[glass], 1.0)
        } else {
            cx.white(0.35)
        };
        cx.pill(
            Rect::new(view.x, middle - dot / 2.0, dot, dot),
            dot / 2.0,
            fill,
        );
        if let Some(text) = text {
            let ink = if phone.here {
                cx.white(1.0)
            } else {
                cx.white(if cx.glass { 0.7 } else { 0.55 })
            };
            let _ = text.draw(cx.context, x, middle - text.height / 2.0, ink);
        }
        let remove = Rect::new(view.right() - size, middle - size / 2.0, size, size);
        let fill = cx.hover_fill(remove, |lit| match (cx.glass, lit) {
            (true, false) => cx.white(0.14),
            (true, true) => cx.white(0.22),
            (false, false) => cx.rgba([0.173, 0.173, 0.18], 1.0),
            (false, true) => cx.rgba([0.227, 0.227, 0.235], 1.0),
        });
        cx.pill(remove, size / 2.0, fill);
        let icon = cx.px(REMOVE_ICON);
        let (mx, my) = remove.middle();
        cx.icon(
            "isle-close-symbolic",
            mx - icon / 2.0,
            my - icon / 2.0,
            icon,
            1.0,
        );
        cx.target(
            remove,
            Action::Shelf(Ask::Phone(PhoneAsk::Remove(phone.id.clone()))),
        );
        y + row
    }

    /// At the foot before a phone is in: until one gets through, the firewall Windows asks about the first time;
    /// then the link to send another way.
    fn draw_foot(&self, cx: &Cx, view: Rect, shown: &Sharing) {
        let copied = self.copied_at.is_some_and(|at| at + COPIED > cx.now);
        let (words, button, ask) = if shown.firewall {
            (
                "Phone can\u{2019}t connect? Let Isle through Windows Firewall",
                "Open",
                PhoneAsk::Firewall,
            )
        } else {
            (
                "Can\u{2019}t scan? Send the link another way",
                if copied { "Copied" } else { "Copy link" },
                PhoneAsk::CopyLink,
            )
        };
        let width = pill_width(cx, button);
        let pill = pill_height(cx);
        let spacing = cx.px(ROW_SPACING);
        let text = self.words.wrapped(
            cx,
            words,
            12.0,
            400,
            false,
            (view.w - width - spacing).max(1.0),
            2,
        );
        let row = text.as_ref().map_or(0.0, |t| t.height).max(pill);
        let top = view.bottom() - row;
        let middle = top + row / 2.0;
        if let Some(text) = text {
            let _ = text.draw(
                cx.context,
                view.x,
                middle - text.height / 2.0,
                cx.white(if cx.glass { 0.7 } else { 0.55 }),
            );
        }
        let rect = Rect::new(view.right() - width, middle - pill / 2.0, width, pill);
        pill_button(cx, rect, button, false);
        cx.target(rect, Action::Shelf(Ask::Phone(ask)));
    }
}

/// A small pill's width for `word`.
pub(super) fn pill_width(cx: &Cx, word: &str) -> f64 {
    cx.line(word, Style::Small).map_or(0.0, |t| t.width) + cx.px(2.0 * PILL_PADDING.1)
}

/// A small pill's height: 25 px wherever it is.
pub(super) fn pill_height(cx: &Cx) -> f64 {
    cx.line("Ag", Style::Small)
        .map_or(cx.px(15.0), |t| t.height)
        + cx.px(2.0 * PILL_PADDING.0)
}

/// A small pill with `word` (`.isle-pill-small`); `white` is the one to press (`.isle-pill-white`).
pub(super) fn pill_button(cx: &Cx, rect: Rect, word: &str, white: bool) {
    let (fill, ink) = if white {
        (
            cx.hover_fill(rect, |hover| cx.white(if hover { 0.86 } else { 1.0 })),
            cx.rgba([0.0; 3], 1.0),
        )
    } else {
        let fill = cx.hover_fill(rect, |hover| match (cx.glass, hover) {
            (true, false) => cx.white(0.14),
            (true, true) => cx.white(0.2),
            (false, false) => cx.rgba([0.173, 0.173, 0.18], 1.0),
            (false, true) => cx.rgba([0.227, 0.227, 0.235], 1.0),
        });
        (fill, cx.white(1.0))
    };
    cx.pill(rect, rect.h / 2.0, fill);
    if let Some(label) = cx.line(word, Style::Small) {
        let _ = label.draw(
            cx.context,
            rect.x + (rect.w - label.width) / 2.0,
            rect.y + (rect.h - label.height) / 2.0,
            ink,
        );
    }
}
