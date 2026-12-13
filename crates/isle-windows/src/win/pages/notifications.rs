// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Notifications page (gnome-extension/src/pages/notifications.js): a heading with Do Not Disturb and Clear (and,
//! while Do Not Disturb is on, what it does), over the notifications in Windows' own list as cards, newest first,
//! scrolling with the wheel. A card shows its app's icon (or the notification's own picture), its title, what it
//! says on up to three lines, its own buttons as far as Isle can press them, and how long ago it came; under the
//! pointer the time gives way to its ×. Clicking a card opens what the notification says to open, else its app.
//!
//! Its tab always shows, as GNOME's does. An Isle Windows shares no notifications with (not signed) offers to read
//! them from Windows' own list, once, with a button; where they can't be read at all (access not given in Windows'
//! privacy settings, a list this Isle doesn't know), the page says so in their place, with the way to Windows'
//! settings when there is one.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LAYER_OPTIONS1_NONE,
    D2D1_LAYER_PARAMETERS1, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, ID2D1Bitmap1, ID2D1Brush,
    ID2D1DeviceContext5, ID2D1RenderTarget,
};
use windows::core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use super::{Action, Cx, Rect, mix};
use crate::layout::PAGE_HEIGHT;
use crate::notifications::{self, Item, List};
use crate::win::graphics::Graphics;
use crate::win::paint::{self, Text, color};
use crate::win::text::{Style, Texts};

/// The heading's row: its parts 8 px apart and 6 px over the list (`.isle-notifications-bar`). Do Not Disturb, a
/// 13 px icon in a round button 6 px round it (`isle-button-round isle-button-small`, `size: 13`); Clear, its word
/// 5 px above and below and 12 at its sides (`.isle-notifications-clear`).
const BAR_SPACING: f64 = 8.0;
const BAR_BELOW: f64 = 6.0;
const BELL_ICON: f64 = 13.0;
const BELL_PADDING: f64 = 6.0;
const CLEAR_PADDING: (f64, f64) = (5.0, 12.0);
/// The header gear's icon (GEAR_ICON in widgets.js): with nothing to clear the bell hangs under it (`underGear`).
const GEAR_ICON: f64 = 15.0;
/// Do Not Disturb's line: a 10 px moon at 130 of 255, 10 px before its words (an icon's gap to its text), 8 px over the list
/// (`.isle-notifications-dnd-note`).
const NOTE_ICON: f64 = 10.0;
const NOTE_ICON_OPACITY: f64 = 130.0 / 255.0;
const NOTE_SPACING: f64 = 10.0;
const NOTE_BELOW: f64 = 8.0;
/// The list: 6 px in from the top and bottom of where it scrolls, which fades 18 px at an end with more past it
/// (`.isle-task-scroll`); its cards 6 px apart, 8 px under the last (`.isle-notification-list`).
const SCROLL_PADDING: f64 = 6.0;
const FADE: f64 = 18.0;
const LIST_SPACING: f64 = 6.0;
const LIST_BELOW: f64 = 8.0;
/// A card: 12 px round (`.isle-notification-row`); its insides 8 px from its top and bottom and 10 from its sides,
/// its parts 10 apart (`.isle-notification`); its texts 2 px apart (`.isle-notification-texts`), what it says on up
/// to three lines (BODY_LINES).
const CARD_RADIUS: f64 = 12.0;
const CARD_PADDING: (f64, f64) = (8.0, 10.0);
const CARD_SPACING: f64 = 10.0;
const TEXTS_SPACING: f64 = 2.0;
const BODY_LINES: u32 = 3;
/// The app's icon: a colour one 20 px; without one, a symbolic 12 px on a 20 px tile 6 px round
/// (`notificationBadge`, `.isle-notification-glyph`).
const BADGE: f64 = 20.0;
const GLYPH: f64 = 12.0;
const GLYPH_RADIUS: f64 = 6.0;
/// The time, 12 px clear of the texts (a row's left and right texts 12 apart) (`.isle-notification-time`); under the pointer the ×, a 10 px icon 4 px round
/// it (`.isle-notification-dismiss`).
const TIME_PADDING: f64 = 12.0;
const DISMISS_ICON: f64 = 10.0;
const DISMISS_PADDING: f64 = 4.0;
/// A notification's own buttons under its words: 6 px over them and 8 between them, each 3 px above and below its
/// word and 10 at its sides (`.isle-notification-actions`, `.isle-notification-action`).
const ACTIONS_TOP: f64 = 6.0;
const ACTIONS_SPACING: f64 = 8.0;
const ACTION_PADDING: (f64, f64) = (3.0, 10.0);
/// Nothing to list: a 24 px bell, 4 px over its words, 4 px between them (`.isle-empty`, `.isle-empty-icon`).
const EMPTY_ICON: f64 = 24.0;
const EMPTY_SPACING: f64 = 4.0;
/// A small pill's word, 5 px above and below and 14 at its sides (`.isle-pill-small`), 4 px more under the words
/// over it than they are apart.
const PILL_PADDING: (f64, f64) = (5.0, 14.0);
const PILL_ABOVE: f64 = 8.0;
/// The greys of the stylesheet's dark palette: #2c2c2e, #3a3a3c; Do Not Disturb on, #5e5ce6 and #6e6cf0, and on glass
/// Windows' accent (`.isle-dnd-toggle:checked`, GNOME's own blue there).
const GREY: [f64; 3] = [
    0x2c as f64 / 255.0,
    0x2c as f64 / 255.0,
    0x2e as f64 / 255.0,
];
const GREY_LIGHT: [f64; 3] = [
    0x3a as f64 / 255.0,
    0x3a as f64 / 255.0,
    0x3c as f64 / 255.0,
];
const INDIGO: [[f64; 3]; 2] = [
    [
        0x5e as f64 / 255.0,
        0x5c as f64 / 255.0,
        0xe6 as f64 / 255.0,
    ],
    [
        0x6e as f64 / 255.0,
        0x6c as f64 / 255.0,
        0xf0 as f64 / 255.0,
    ],
];

/// The offer to read Windows' own list, where Windows shares no notifications with this Isle: what is asked, what
/// saying yes does (in full: nothing else happens), and its button.
pub const OFFER: (&str, &str, &str) = (
    "Show your notifications here?",
    "Isle would read Windows\u{2019} own notification list on this PC. Nothing leaves it.",
    "Turn on",
);

/// What a click on the page asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// A card: what the notification opens (else its app), and the notification put away (as GNOME's click opens
    /// it).
    Open(u32),
    /// One of a notification's own buttons, by its place.
    Button(u32, usize),
    /// Read the notifications from Windows' own list from now on (the offer's button).
    TurnOn,
    /// A card's ×.
    Dismiss(u32),
    /// Clear: every notification, as GNOME's Clear does (Windows' Clear all, too).
    Clear,
    /// The bell: Isle's own Do Not Disturb on or off (no app may switch Windows' own).
    DoNotDisturb,
    /// The note while Windows' own Do Not Disturb is on: its settings, where it is switched off.
    WindowsDoNotDisturb,
    /// Windows' privacy settings, where reading notifications is allowed.
    Privacy,
}

/// Whether Isle can read the notifications, and if not, why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Reach {
    /// Not known yet: Windows is being asked.
    #[default]
    Waiting,
    /// Read, and followed as they come and go.
    Reading,
    /// Windows' listener can't be asked (its answer was an error).
    Unsupported,
    /// Not allowed in Windows' privacy settings; or not said yet (the question was put away).
    Denied,
    Unspecified,
    /// Windows shares none with this Isle (no identity), and reading its own list was not turned on: offered.
    Offered,
    /// Turned on, but Windows' list can't be read here (its library or database missing, or not as Isle knows
    /// it); or Windows held it each time Isle looked (it is read again when Windows next writes it).
    Unreadable,
    Held,
}

#[derive(Default)]
pub struct NotificationsPage {
    pub reach: Reach,
    /// Windows' Do Not Disturb, as last read; and Isle's own (Settings' `notifications_muted`), the bell's.
    pub dnd: bool,
    pub muted: bool,
    pub list: RefCell<List>,
    /// Each app's logo as Windows gave it, and decoded on the island's device (none where it won't decode).
    logos: HashMap<String, Arc<Vec<u8>>>,
    decoded: RefCell<HashMap<String, Decoded>>,
    /// How far the list is scrolled (CSS px), and its height and the room it has (pixels), as last drawn.
    scroll: Cell<f64>,
    extent: Cell<(f64, f64)>,
}

impl NotificationsPage {
    /// Its tab always shows: where the notifications can't be read, it says why.
    pub fn available(&self) -> bool {
        true
    }

    /// Something nobody has seen yet: the tab's dot, and the closed island's.
    pub fn news(&self) -> bool {
        self.list.borrow().unseen()
    }

    /// Its times say minutes ("5m"), moved on whenever it is drawn, as GNOME's on each opening: no ticking.
    pub fn ticks(&self) -> bool {
        false
    }

    /// The apps' logos of a new read; those of apps no longer there let go.
    pub fn set_logos(&mut self, logos: HashMap<String, Arc<Vec<u8>>>) {
        self.decoded
            .get_mut()
            .retain(|app, _| logos.contains_key(app));
        self.logos = logos;
    }

    /// The drawing device was made anew (the graphics card reset or replaced): the logos decoded on the old one
    /// are let go of, and decoded again on the new one as they are next drawn.
    pub fn forget_device(&self) {
        self.decoded.borrow_mut().clear();
    }

    /// Whether there is a picture to show by the name `app` (an app's id, or a notification's own picture's name).
    pub fn has_logo(&self, app: &str) -> bool {
        self.logos.contains_key(app)
    }

    /// `app`'s logo on `context`'s device, decoded once (again on another device); one that won't decode isn't
    /// tried again on every frame.
    pub fn logo(&self, context: &ID2D1DeviceContext5, app: &str) -> Option<ID2D1Bitmap1> {
        let bytes = self.logos.get(app)?;
        let device = unsafe { context.GetDevice() }.ok()?.as_raw() as usize;
        let mut decoded = self.decoded.borrow_mut();
        if let Some(kept) = decoded
            .get(app)
            .filter(|kept| Arc::ptr_eq(&kept.bytes, bytes) && kept.device == device)
        {
            return kept.bitmap.clone();
        }
        let bitmap = paint::cover(context, bytes).ok();
        decoded.insert(
            app.to_owned(),
            Decoded {
                bytes: bytes.clone(),
                device,
                bitmap: bitmap.clone(),
            },
        );
        bitmap
    }

    /// The wheel over the page: the list scrolls (St's step: the room's height to the power ⅔, a notch); whether it
    /// moved.
    pub fn wheel(&self, delta: i32, scale: f64) -> bool {
        let (content, room) = self.extent.get();
        let most = (content - room).max(0.0);
        if most <= 0.0 || scale <= 0.0 {
            return false;
        }
        let step = room.max(1.0).powf(2.0 / 3.0);
        let before = self.scroll.get() * scale;
        let after = (before - f64::from(delta) / 120.0 * step).clamp(0.0, most);
        self.scroll.set(after / scale);
        (after - before).abs() > 0.01
    }

    pub fn draw(&self, cx: &Cx, area: Rect) {
        // On screen: seen, as GNOME's opening the page acknowledges them all.
        if cx.live {
            self.list.borrow_mut().see_all();
        }
        // To the page area's edges, as the other pages run (GNOME's page keeps a fixed 560 px; the island's
        // width is Windows' own), and at least PAGE_HEIGHT tall while the island grows round it.
        let area = Rect::new(area.x, area.y, area.w, area.h.max(cx.px(PAGE_HEIGHT)));
        let list = self.list.borrow();
        let reading = self.reach == Reach::Reading;
        let clear = reading && !list.items().is_empty();
        let bar = cx.px(BELL_ICON + 2.0 * BELL_PADDING);
        let middle = area.y + bar / 2.0;
        let mut right = area.right();
        // Clear at the page's right edge, under the gear.
        if clear && let Some(word) = cx.line("Clear", Style::PillSmall) {
            let w = word.width + cx.px(2.0 * CLEAR_PADDING.1);
            let h = word.height + cx.px(2.0 * CLEAR_PADDING.0);
            let rect = Rect::new(right - w, middle - h / 2.0, w, h);
            pill_button(cx, rect);
            let _ = word.draw(
                cx.context,
                rect.x + (w - word.width) / 2.0,
                middle - word.height / 2.0,
                cx.white(1.0),
            );
            cx.target(rect, Action::Notifications(Ask::Clear));
            right = rect.x - cx.px(BAR_SPACING);
        }
        // Do Not Disturb: a bell, a moon on indigo while it is on (on glass on Windows' accent, written on as
        // Windows writes on it); alone, it hangs under the gear.
        let hang = if clear {
            0.0
        } else {
            (bar - cx.px(GEAR_ICON)) / 2.0
        };
        let bell = Rect::new(right - bar + hang, middle - bar / 2.0, bar, bar);
        // Lit for Isle's own, the bell's to switch; Windows' own says so in the note below.
        let lit = self.muted;
        if !lit && !cx.glass {
            let lit = cx.hover(bell, super::HOVER);
            cx.pill(bell, bar / 2.0, cx.control_fill(lit, 1.0));
        } else {
            let fill = cx.hover_fill(bell, |hover| match (lit, cx.glass) {
                (true, false) => cx.rgba(INDIGO[usize::from(hover)], 1.0),
                (true, true) if hover => cx.rgba(crate::look::accent_hover(), 1.0),
                (true, true) => cx.rgba(crate::look::accent(), 1.0),
                (false, _) => grey(cx, hover),
            });
            cx.pill(bell, bar / 2.0, fill);
        }
        let icon = cx.px(BELL_ICON);
        let (x, y) = (bell.x + (bar - icon) / 2.0, middle - icon / 2.0);
        if lit && cx.glass {
            let ink = crate::look::on_accent();
            cx.icons
                .draw_colored(cx.context, "isle-moon", x, y, icon, cx.alpha, ink);
        } else {
            cx.icon(if lit { "isle-moon" } else { "isle-bell" }, x, y, icon, 1.0);
        }
        // The heading, in what is left of the row.
        let heading_room = bell.x - cx.px(BAR_SPACING) - area.x;
        if let Some(heading) = cx.fitted("Notifications", Style::NotificationsHeading, heading_room)
        {
            let _ = heading.draw(
                cx.context,
                area.x,
                middle - heading.height / 2.0,
                cx.white(if cx.glass { 0.73 } else { 1.0 }),
            );
        }
        let mut top = area.y + bar + cx.px(BAR_BELOW);
        if self.muted || self.dnd {
            top = self.draw_note(cx, area, top);
        }
        let column = Rect::new(area.x, top, area.w, (area.bottom() - top).max(0.0));
        match self.reach {
            Reach::Waiting => {}
            Reach::Reading if !list.read() => {}
            Reach::Reading if list.items().is_empty() => empty(
                cx,
                column,
                ("No notifications", "You\u{2019}re all caught up"),
                None,
            ),
            Reach::Reading => self.draw_list(cx, column, list.items()),
            Reach::Offered => empty(
                cx,
                column,
                (OFFER.0, OFFER.1),
                Some((OFFER.2, Action::Notifications(Ask::TurnOn))),
            ),
            Reach::Unreadable => empty(
                cx,
                column,
                (
                    "Isle can\u{2019}t read Windows\u{2019} notification list here",
                    "This Windows keeps it in a way Isle doesn\u{2019}t know yet",
                ),
                None,
            ),
            Reach::Held => empty(
                cx,
                column,
                (
                    "Windows is busy with its notification list",
                    "Isle reads it again as soon as it changes",
                ),
                None,
            ),
            Reach::Unsupported => empty(
                cx,
                column,
                (
                    "Windows didn\u{2019}t let Isle read notifications",
                    "This version of Windows doesn\u{2019}t share them with apps",
                ),
                None,
            ),
            Reach::Denied | Reach::Unspecified => empty(
                cx,
                column,
                (
                    if self.reach == Reach::Denied {
                        "Isle can\u{2019}t read your notifications"
                    } else {
                        "Isle can\u{2019}t read your notifications yet"
                    },
                    "Allow it in Windows\u{2019} privacy settings",
                ),
                Some(("Open Settings", Action::Notifications(Ask::Privacy))),
            ),
        }
        // The bell and Clear are on top of the list as it scrolls under them: said last.
        cx.target(bell, Action::Notifications(Ask::DoNotDisturb));
    }

    /// Do Not Disturb's words under the heading, in a page `width` wide (pixels): Isle's own (the bell's), or
    /// Windows' own, which only its settings switch (the note leads there).
    fn note(&self, m: Measure, width: f64) -> Option<Text> {
        let room = width - m.px(NOTE_ICON + NOTE_SPACING);
        m.fitted(
            if self.dnd && !self.muted {
                "Windows\u{2019} Do not disturb is on \u{2022} Open its settings"
            } else {
                "Do not disturb: new ones wait here"
            },
            Style::NotificationsNote,
            room,
        )
    }

    /// The page's height (CSS px) with Taller page's "Only as tall as needed", `width` wide (CSS px), at least
    /// `normal` and at most `most`: from its cards' real heights, all of them, or down to the last that fits whole
    /// (`notifications::fitted_page`). Measured as the page draws them, the bar and the note above.
    pub fn fitted_height(
        &self,
        graphics: &Graphics,
        texts: &Texts,
        scale: f64,
        width: f64,
        (normal, most): (f64, f64),
    ) -> f64 {
        let list = self.list.borrow();
        if self.reach != Reach::Reading || !list.read() || list.items().is_empty() {
            return normal;
        }
        let m = Measure {
            graphics,
            texts,
            scale,
        };
        let width = width * scale;
        let mut above = BELL_ICON + 2.0 * BELL_PADDING + BAR_BELOW;
        if (self.muted || self.dnd)
            && let Some(words) = self.note(m, width)
        {
            above += (words.height / scale).max(NOTE_ICON) + NOTE_BELOW;
        }
        let now = crate::win::island::now_ms();
        let cards = list
            .items()
            .iter()
            .map(|item| card(m, item, width, now).height / scale);
        notifications::fitted_page(
            cards,
            above + SCROLL_PADDING,
            LIST_SPACING,
            LIST_BELOW + SCROLL_PADDING,
            normal,
            most,
        )
    }

    /// Do Not Disturb's line under the heading; where the list starts after it.
    fn draw_note(&self, cx: &Cx, area: Rect, top: f64) -> f64 {
        let icon = cx.px(NOTE_ICON);
        let windows = self.dnd && !self.muted;
        let Some(words) = self.note(Measure::of(cx), area.w) else {
            return top;
        };
        if windows {
            cx.target(
                Rect::new(
                    area.x,
                    top,
                    icon + cx.px(NOTE_SPACING) + words.width,
                    words.height.max(icon),
                ),
                Action::Notifications(Ask::WindowsDoNotDisturb),
            );
        }
        let height = words.height.max(icon);
        let middle = top + height / 2.0;
        cx.icon(
            "isle-moon",
            area.x,
            middle - icon / 2.0,
            icon,
            NOTE_ICON_OPACITY,
        );
        let _ = words.draw(
            cx.context,
            area.x + icon + cx.px(NOTE_SPACING),
            middle - words.height / 2.0,
            cx.white(if cx.glass { 0.67 } else { 0.5 }),
        );
        top + height + cx.px(NOTE_BELOW)
    }

    /// The cards in `view`, scrolled, faded at an end with more past it.
    fn draw_list(&self, cx: &Cx, view: Rect, items: &[Item]) {
        let now = crate::win::island::now_ms();
        let cards: Vec<Card> = items
            .iter()
            .map(|item| card(Measure::of(cx), item, view.w, now))
            .collect();
        let content = cx.px(SCROLL_PADDING + LIST_BELOW + SCROLL_PADDING)
            + cards.iter().map(|c| c.height).sum::<f64>()
            + cx.px(LIST_SPACING) * cards.len().saturating_sub(1) as f64;
        self.extent.set((content, view.h));
        let most = (content - view.h).max(0.0);
        let offset = (self.scroll.get() * cx.scale).clamp(0.0, most);
        self.scroll.set(offset / cx.scale);
        // More below: the list stops after the last card it shows whole, its fade over the room under it.
        let more = offset < most - 0.5;
        let whole = more
            .then(|| {
                let mut bottom = cx.px(SCROLL_PADDING) - offset;
                let bottoms = cards.iter().map(|card| {
                    bottom += card.height;
                    let at = bottom;
                    bottom += cx.px(LIST_SPACING);
                    at
                });
                crate::notifications::whole_rows(bottoms, view.h, cx.px(LIST_SPACING))
            })
            .flatten();
        let view = Rect::new(view.x, view.y, view.w, whole.unwrap_or(view.h));
        // Its end at the last card shown whole: nothing past it to fade (unless not even one fits whole).
        faded(cx, view, offset > 0.5, more && whole.is_none(), || {
            let mut y = view.y + cx.px(SCROLL_PADDING) - offset;
            for (item, card) in items.iter().zip(&cards) {
                let rect = Rect::new(view.x, y, view.w, card.height);
                if rect.bottom() > view.y && rect.y < view.bottom() {
                    self.draw_card(cx, item, card, rect, view);
                }
                y += card.height + cx.px(LIST_SPACING);
            }
        });
    }

    fn draw_card(&self, cx: &Cx, item: &Item, card: &Card, rect: Rect, view: Rect) {
        // What of it can be clicked: the part in view.
        let top = rect.y.max(view.y);
        let shown = Rect::new(
            rect.x,
            top,
            rect.w,
            (rect.bottom().min(view.bottom()) - top).max(0.0),
        );
        // Lighter under the pointer, eased (the card's 120 ms).
        let hover = cx.hovered(shown);
        let lit = cx.hover(shown, super::HOVER);
        let flat = cx.white(if cx.glass { 0.08 } else { 0.05 } + 0.04 * lit);
        cx.pill(rect, cx.px(CARD_RADIUS), flat);
        cx.target(shown, Action::Notifications(Ask::Open(item.id)));
        let inner = Rect::new(
            rect.x + cx.px(CARD_PADDING.1),
            rect.y + cx.px(CARD_PADDING.0),
            rect.w - cx.px(2.0 * CARD_PADDING.1),
            card.inner,
        );
        // Several lines: from the top, the icon and the time level with the title; one line, all in the middle.
        let at = |height: f64| {
            if card.body.is_some() || !card.buttons.is_empty() {
                inner.y
            } else {
                inner.y + (inner.h - height) / 2.0
            }
        };
        let badge = cx.px(BADGE);
        let badge_y = at(badge);
        match self.logo(cx.context, &item.logo) {
            Some(logo) => draw_logo(cx.context, &logo, inner.x, badge_y, badge, cx.alpha),
            None => {
                let tile = Rect::new(inner.x, badge_y, badge, badge);
                let flat = if cx.glass {
                    cx.white(0.14)
                } else {
                    cx.rgba(GREY, 1.0)
                };
                cx.pill(tile, cx.px(GLYPH_RADIUS), flat);
                let glyph = cx.px(GLYPH);
                cx.icon(
                    "isle-info-symbolic",
                    inner.x + (badge - glyph) / 2.0,
                    badge_y + (badge - glyph) / 2.0,
                    glyph,
                    1.0,
                );
            }
        }
        let texts_x = inner.x + badge + cx.px(CARD_SPACING);
        let texts_h = card.title_height()
            + card
                .body
                .as_ref()
                .map(|b| cx.px(TEXTS_SPACING) + b.height)
                .unwrap_or(0.0)
            + card.actions;
        let mut y = at(texts_h);
        if let Some(title) = &card.title {
            let _ = title.draw(cx.context, texts_x, y, cx.white(1.0));
        }
        y += card.title_height() + cx.px(TEXTS_SPACING);
        if let Some(body) = &card.body {
            clipped(
                cx.context,
                Rect::new(texts_x, y, card.texts, body.height),
                || {
                    let _ = body.draw(
                        cx.context,
                        texts_x,
                        y,
                        cx.white(if cx.glass { 0.7 } else { 0.55 }),
                    );
                },
            );
            y += body.height;
        } else {
            y -= cx.px(TEXTS_SPACING);
        }
        // Its own buttons, on top of the card's own click.
        let actions_y = y + cx.px(ACTIONS_TOP);
        for (index, (word, place)) in card.buttons.iter().enumerate() {
            let rect = Rect::new(texts_x + place.x, actions_y + place.y, place.w, place.h);
            if rect.bottom() <= view.y || rect.y >= view.bottom() {
                continue;
            }
            pill_button(cx, rect);
            let _ = word.draw(
                cx.context,
                rect.x + (rect.w - word.width) / 2.0,
                rect.y + (rect.h - word.height) / 2.0,
                cx.white(1.0),
            );
            cx.target(rect, Action::Notifications(Ask::Button(item.id, index)));
        }
        // The corner: the time, or under the pointer its ×, the two cross-fading over 120 ms (`notify::hover`).
        let dismiss = cx.px(DISMISS_ICON + 2.0 * DISMISS_PADDING);
        let corner_h = card.time_height().max(dismiss);
        let corner_y = at(corner_h);
        let tools = cx.light(
            (shown.x.round() as i64, shown.y.round() as i64, -3, 0),
            hover,
            super::HOVER,
            crate::motion::Curve::OutQuad,
        );
        let faded = |alpha: f64| Cx {
            alpha: cx.alpha * alpha,
            ..*cx
        };
        if tools > 0.0 {
            let cx = &faded(tools);
            let button = Rect::new(
                inner.right() - dismiss,
                corner_y + (corner_h - dismiss) / 2.0,
                dismiss,
                dismiss,
            );
            let lit = cx.hover(button, super::HOVER);
            let flat = if cx.glass {
                cx.white(0.2 + 0.08 * lit)
            } else {
                mix(cx.rgba(GREY_LIGHT, 1.0), cx.white(0.12), lit)
            };
            cx.pill(button, dismiss / 2.0, flat);
            let icon = cx.px(DISMISS_ICON);
            cx.icon(
                "isle-close-symbolic",
                button.x + (dismiss - icon) / 2.0,
                button.y + (dismiss - icon) / 2.0,
                icon,
                if cx.glass { 0.8 } else { 0.7 },
            );
            if hover {
                cx.target(button, Action::Notifications(Ask::Dismiss(item.id)));
            }
        }
        if tools < 1.0
            && let Some(time) = &card.time
        {
            let cx = &faded(1.0 - tools);
            let _ = time.draw(
                cx.context,
                inner.right() - time.width,
                corner_y + (corner_h - time.height) / 2.0,
                cx.white(if cx.glass { 0.64 } else { 0.46 }),
            );
        }
    }
}

/// An app's logo decoded: from which bytes, on which device, and the picture.
struct Decoded {
    bytes: Arc<Vec<u8>>,
    device: usize,
    bitmap: Option<ID2D1Bitmap1>,
}

/// A card laid out: its height, its insides' height, its texts' width, and its words (none where they would not
/// lay out: the card keeps its place, so the list still adds up).
struct Card {
    height: f64,
    inner: f64,
    texts: f64,
    title: Option<Text>,
    body: Option<Text>,
    time: Option<Text>,
    /// Its buttons: each one's word, and where it is from the row's left and top, with its size.
    buttons: Vec<(Text, Rect)>,
    /// The buttons' rows' height, with the room over them (0 without any).
    actions: f64,
}

impl Card {
    fn title_height(&self) -> f64 {
        self.title.as_ref().map(|t| t.height).unwrap_or(0.0)
    }

    fn time_height(&self) -> f64 {
        self.time.as_ref().map(|t| t.height).unwrap_or(0.0)
    }
}

/// What a card's size is measured with: the island's words at its scale, whether drawn or not (the page's height
/// is fitted before it is drawn, `NotificationsPage::fitted_height`).
#[derive(Clone, Copy)]
struct Measure<'a> {
    graphics: &'a Graphics,
    texts: &'a Texts,
    scale: f64,
}

impl Measure<'_> {
    fn of<'a>(cx: &'a Cx) -> Measure<'a> {
        Measure {
            graphics: cx.graphics,
            texts: cx.texts,
            scale: cx.scale,
        }
    }

    fn px(&self, v: f64) -> f64 {
        v * self.scale
    }

    fn line(&self, words: &str, style: Style) -> Option<Text> {
        self.texts.line(self.graphics, words, style).ok()
    }

    fn fitted(&self, words: &str, style: Style, width: f64) -> Option<Text> {
        self.texts.fitted(self.graphics, words, style, width).ok()
    }
}

fn card(m: Measure, item: &Item, width: f64, now: i64) -> Card {
    let time_words = notifications::ago(now - item.at_ms, item.weekday, item.day, item.month);
    let time = m.line(&time_words, Style::NotificationTime);
    let dismiss = m.px(DISMISS_ICON + 2.0 * DISMISS_PADDING);
    let time_w = time.as_ref().map(|t| t.width).unwrap_or(0.0);
    let corner_w = (time_w + m.px(TIME_PADDING)).max(dismiss);
    let texts =
        (width - m.px(2.0 * CARD_PADDING.1 + BADGE + 2.0 * CARD_SPACING) - corner_w).max(m.px(1.0));
    let title = m.fitted(&item.title, Style::NotificationTitle, texts);
    let body = (!item.body.is_empty())
        .then(|| {
            m.texts
                .clamped(
                    m.graphics,
                    &item.body,
                    Style::NotificationBody,
                    texts,
                    BODY_LINES,
                )
                .ok()
        })
        .flatten();
    // Its buttons whole, never cut: those that don't fit go on to a line below.
    let mut buttons = Vec::new();
    let (mut x, mut y, mut row) = (0.0, 0.0, 0.0f64);
    for button in &item.buttons {
        let Some(word) = m.fitted(
            &button.label,
            Style::PillSmall,
            texts - m.px(2.0 * ACTION_PADDING.1),
        ) else {
            continue;
        };
        let w = word.width + m.px(2.0 * ACTION_PADDING.1);
        let h = word.height + m.px(2.0 * ACTION_PADDING.0);
        if x > 0.0 && x + w > texts + 0.5 {
            x = 0.0;
            y += row + m.px(ACTIONS_SPACING);
            row = 0.0;
        }
        buttons.push((word, Rect::new(x, y, w, h)));
        x += w + m.px(ACTIONS_SPACING);
        row = row.max(h);
    }
    let actions = if buttons.is_empty() {
        0.0
    } else {
        m.px(ACTIONS_TOP) + y + row
    };
    let mut card = Card {
        height: 0.0,
        inner: 0.0,
        texts,
        title,
        body,
        time,
        buttons,
        actions,
    };
    let texts_h = card.title_height()
        + card
            .body
            .as_ref()
            .map(|b| m.px(TEXTS_SPACING) + b.height)
            .unwrap_or(0.0)
        + card.actions;
    card.inner = m
        .px(BADGE)
        .max(texts_h)
        .max(card.time_height().max(dismiss));
    card.height = card.inner + m.px(2.0 * CARD_PADDING.0);
    card
}

/// A pill button (`.isle-button-round`, `.isle-pill-small`): grey on black, frosted on glass.
fn pill_button(cx: &Cx, rect: Rect) {
    let lit = cx.hover(rect, super::HOVER);
    let flat = if cx.glass {
        mix(grey(cx, false), grey(cx, true), lit)
    } else {
        cx.control_fill(lit, 1.0)
    };
    cx.pill(rect, rect.h / 2.0, flat);
}

/// A button's grey, lighter under the pointer.
fn grey(cx: &Cx, hover: bool) -> windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
    match (cx.glass, hover) {
        (true, false) => cx.white(0.14),
        (true, true) => cx.white(0.2),
        (false, false) => cx.rgba(GREY, 1.0),
        (false, true) => cx.rgba(GREY_LIGHT, 1.0),
    }
}

/// In place of the list: an icon, a title and a hint centred (GNOME's `.isle-empty`), and a pill under them when
/// there is something to do.
fn empty(cx: &Cx, column: Rect, (title, hint): (&str, &str), pill: Option<(&str, Action)>) {
    let (Some(title), Some(hint)) = (
        cx.fitted(title, Style::Title, column.w),
        cx.fitted(hint, Style::Hint, column.w),
    ) else {
        return;
    };
    let icon = cx.px(EMPTY_ICON);
    let spacing = cx.px(EMPTY_SPACING);
    let pill =
        pill.and_then(|(word, action)| cx.line(word, Style::PillSmall).map(|word| (word, action)));
    let pill_h = pill
        .as_ref()
        .map(|(word, _)| word.height + cx.px(2.0 * PILL_PADDING.0));
    let height = icon
        + cx.px(4.0)
        + spacing
        + title.height
        + spacing
        + hint.height
        + pill_h.map(|h| cx.px(PILL_ABOVE) + h).unwrap_or(0.0);
    let (middle_x, middle_y) = column.middle();
    let mut y = middle_y - height / 2.0;
    cx.icon(
        "isle-bell",
        middle_x - icon / 2.0,
        y,
        icon,
        if cx.glass { 0.56 } else { 0.35 },
    );
    y += icon + cx.px(4.0) + spacing;
    let _ = title.draw(cx.context, middle_x - title.width / 2.0, y, cx.white(1.0));
    y += title.height + spacing;
    let _ = hint.draw(
        cx.context,
        middle_x - hint.width / 2.0,
        y,
        cx.white(if cx.glass { 0.67 } else { 0.5 }),
    );
    y += hint.height;
    if let (Some((word, action)), Some(h)) = (pill, pill_h) {
        let w = word.width + cx.px(2.0 * PILL_PADDING.1);
        let rect = Rect::new(middle_x - w / 2.0, y + cx.px(PILL_ABOVE), w, h);
        pill_button(cx, rect);
        let _ = word.draw(
            cx.context,
            rect.x + (w - word.width) / 2.0,
            rect.y + (h - word.height) / 2.0,
            cx.white(1.0),
        );
        cx.target(rect, action);
    }
}

/// An app's logo as it is (no crop, no plate: an app's colour icon stands alone, as GNOME's), `size` pixels square.
pub fn draw_logo(
    context: &ID2D1DeviceContext5,
    logo: &ID2D1Bitmap1,
    x: f64,
    y: f64,
    size: f64,
    opacity: f64,
) {
    unsafe {
        context.DrawBitmap(
            logo,
            Some(&D2D_RECT_F {
                left: x as f32,
                top: y as f32,
                right: (x + size) as f32,
                bottom: (y + size) as f32,
            }),
            opacity.clamp(0.0, 1.0) as f32,
            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
            None,
            None,
        );
    }
}

/// Draws `draw` cut to `rect`.
fn clipped(context: &ID2D1DeviceContext5, rect: Rect, draw: impl FnOnce()) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    unsafe {
        context.PushAxisAlignedClip(
            &D2D_RECT_F {
                left: rect.x as f32,
                top: rect.y as f32,
                right: rect.right() as f32,
                bottom: rect.bottom() as f32,
            },
            D2D1_ANTIALIAS_MODE_ALIASED,
        );
        draw();
        context.PopAxisAlignedClip();
    }
}

/// Draws `draw` kept within `view`, fading out over FADE at its top and bottom where `top` and `bottom` say there is
/// more past them (St's `-st-vfade-offset`).
fn faded(cx: &Cx, view: Rect, top: bool, bottom: bool, draw: impl FnOnce()) {
    if view.h <= 0.0 {
        return;
    }
    let fade = (cx.px(FADE) / view.h).min(0.5) as f32;
    let alpha = |faded: bool| if faded { 0.0 } else { 1.0 };
    let stops = [
        (0.0, alpha(top)),
        (fade, 1.0),
        (1.0 - fade, 1.0),
        (1.0, alpha(bottom)),
    ]
    .map(|(position, a)| D2D1_GRADIENT_STOP {
        position,
        color: color(1.0, 1.0, 1.0, a),
    });
    let brush: Option<ID2D1Brush> = unsafe {
        cx.context
            .cast::<ID2D1RenderTarget>()
            .and_then(|target| {
                target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            })
            .and_then(|collection| {
                cx.context.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 {
                            x: 0.0,
                            y: view.y as f32,
                        },
                        endPoint: Vector2 {
                            x: 0.0,
                            y: view.bottom() as f32,
                        },
                    },
                    None,
                    &collection,
                )
            })
            .and_then(|brush| brush.cast())
            .ok()
    };
    let mut layer = D2D1_LAYER_PARAMETERS1 {
        contentBounds: D2D_RECT_F {
            left: view.x as f32 - 1.0,
            top: view.y as f32,
            right: view.right() as f32 + 1.0,
            bottom: view.bottom() as f32,
        },
        geometricMask: std::mem::ManuallyDrop::new(None),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: 1.0,
        opacityBrush: std::mem::ManuallyDrop::new(brush),
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
    };
    unsafe {
        cx.context.PushLayer(&layer, None);
        draw();
        cx.context.PopLayer();
        // The layer took its own reference to the brush: this one is let go.
        std::mem::ManuallyDrop::drop(&mut layer.opacityBrush);
    }
}
