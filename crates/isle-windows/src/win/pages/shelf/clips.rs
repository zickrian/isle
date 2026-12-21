// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use isle_core::clipboard::{Clip, ClipItem, file_name};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, ID2D1Brush, ID2D1RenderTarget,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_AXIS_TAG_WEIGHT, DWRITE_FONT_AXIS_VALUE, DWRITE_WORD_WRAPPING_EMERGENCY_BREAK,
    IDWriteTextLayout1,
};
use windows::core::{Interface, w};
use windows_numerics::{Matrix3x2, Vector2};

use super::{Image, ease_out, faded, progress, segment_checked};
use crate::clips::{self as rules, ago, card_link, card_text, host_of, thumb_size, without_scheme};
use crate::win::pages::{Action, Cx, Rect};
use crate::win::paint::{self, Format, Text};
use crate::win::shelf::previews::{Look, Made};
use crate::win::text::Style;

/// A card (`.isle-clip`): 136 × 103 inside a 2 px border, its corners 12; cards 8 apart (`.isle-clips`).
const CARD: (f64, f64) = (136.0, 103.0);
const BORDER: f64 = 2.0;
const CARD_RADIUS: f64 = 12.0;
const CARD_SPACING: f64 = 8.0;
/// Its top-left corner (`.isle-clip-header`): 7 px down, 9 in, parts 5 apart; the pin 11 px, the program's icon 14, then its name and at
/// the card's end the age (which gives way to the buttons under the pointer).
/// On a picture, a dark pill 5 px in, 3 px round its parts and 7 at its ends.
const HEADER: (f64, f64) = (7.0, 9.0);
const HEADER_SPACING: f64 = 5.0;
const PIN: f64 = 11.0;
const APP_ICON: f64 = 14.0;
const PILL_MARGIN: f64 = 5.0;
const PILL_PADDING: (f64, f64) = (3.0, 7.0);
/// Its body (`.isle-clip-body`): 28 px from the top, 10 at the sides, 8 at the bottom, its lines 2 apart; a file's
/// type icon 28, its name 4 under it.
const BODY: (f64, f64, f64) = (28.0, 10.0, 8.0);
const BODY_SPACING: f64 = 2.0;
const FILE_ICON: f64 = 28.0;
/// A picture's size (`.isle-clip-badge`): 5 px in from its bottom left, 2 px above and below, 6 at its sides.
const BADGE_MARGIN: f64 = 5.0;
const BADGE_PADDING: (f64, f64) = (2.0, 6.0);
/// Its buttons (`.isle-clip-actions`, `.isle-clip-action`): 5 px in from the top right, 4 apart, an 11 px icon with
/// 4 px round it; they fade in with the pointer.
const ACTIONS_PADDING: f64 = 5.0;
const ACTIONS_SPACING: f64 = 4.0;
const ACTION_ICON: f64 = 11.0;
const ACTION_PADDING: f64 = 4.0;
const ACTIONS_FADE: Duration = Duration::from_millis(120);
/// "Copied" and friends over a card: an 18 px icon over its word, 4 px apart, this long (FEEDBACK_MS), then fading.
const FEEDBACK_ICON: f64 = 18.0;
const FEEDBACK: Duration = Duration::from_millis(900);
/// The flash comes in this fast (`_showFlash`'s 120 ms); a card removed shrinks to 90% and fades out this fast
/// before the list goes on without it (clips.js's Remove: 150 ms).
const FEEDBACK_IN: Duration = Duration::from_millis(120);
pub const REMOVE: Duration = Duration::from_millis(150);
const FEEDBACK_FADE: Duration = Duration::from_millis(200);
/// The strip fades out over 18 px at an end with more beyond it (`-st-hfade-offset`).
const FADE: f64 = 18.0;
/// The filters' icons (13 px, 5 px above and below and 7 at their sides) and the bar's buttons: Search's 13 px and the
/// trash's 14, 6 px round (`.isle-button-small`); "Clear all" 5 px above and below, 12 at its sides.
const FILTER_ICON: f64 = 13.0;
const FILTER_PADDING: (f64, f64) = (5.0, 7.0);
const TRASH_ICON: f64 = 14.0;
const SMALL_PADDING: f64 = 6.0;
const CONFIRM_PADDING: (f64, f64) = (5.0, 12.0);
const CONFIRM: Duration = Duration::from_millis(3000);
/// A button that can't be pressed (DISABLED_OPACITY, on glass DISABLED_OPACITY_SEE_THROUGH).
const DISABLED: [f64; 2] = [90.0 / 255.0, 105.0 / 255.0];
/// The kinds a filter shows, their icons and names (FILTERS).
const FILTERS: [(&str, &str); 4] = [
    ("text", "isle-text"),
    ("link", "isle-link"),
    ("image", "isle-image"),
    ("files", "isle-file"),
];
/// Lines kept laid out before they are all let go.
const KEPT: usize = 300;

/// What a click on the Clipboard tab asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum ClipAsk {
    /// A card: its item back on the clipboard.
    Copy(u64),
    /// Pin or unpin it.
    Pin(u64),
    /// Its picture or files onto the Files tab.
    Shelve(u64),
    /// Its words' first line as a reminder.
    Remind(u64),
    Remove(u64),
    /// Show only one kind, or every kind.
    Filter(Option<&'static str>),
    /// The trash: asks before it clears.
    Clear,
    /// "Clear all": every item but the pinned ones.
    ClearAll,
    /// The search button: the field in its place, typed in at once.
    SearchOpen,
    /// The search field (a press in it).
    Search,
}

/// The search (`.isle-shelf-field`): a field 29 px tall in place of its button, 12 px in either side, its 12 px glass
/// at the left 6 px before the words; its button round, its icon 13; 8 px between the controls.
const SEARCH_HEIGHT: f64 = 29.0;
const SEARCH_PADDING: f64 = 12.0;
const SEARCH_ICON: f64 = 12.0;
const SEARCH_ICON_GAP: f64 = 6.0;
const SEARCH_BUTTON_ICON: f64 = 13.0;
const CONTROLS_SPACING: f64 = 8.0;

/// A picture or icon the view wants made, by its key.
#[derive(Debug, Clone, PartialEq)]
pub enum Need {
    /// A program's icon, from its file.
    App(String),
    /// A file type's icon, from a file of that type.
    Type(String),
    /// A picture's card thumbnail, by its hash.
    Thumb(String),
}

impl Need {
    pub fn key(&self) -> String {
        match self {
            Need::App(path) => format!("app:{path}"),
            Need::Type(path) => format!("type:{path}"),
            Need::Thumb(hash) => format!("thumb:{hash}"),
        }
    }
}

/// The card under the pointer, the one before it, and since when (its buttons fade).
#[derive(Default)]
struct Hover {
    now: Option<u64>,
    before: Option<u64>,
    since: Option<Instant>,
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    words: String,
    size: u32,
    weight: u16,
    mono: bool,
    width: u32,
    lines: u8,
}

/// The tab's own lines of type (sizes and weights the island's styles don't have), each laid out once and kept.
#[derive(Default)]
pub(super) struct Words {
    formats: RefCell<HashMap<(u32, u16, bool), Format>>,
    laid: RefCell<HashMap<Key, Text>>,
}

/// How a line is cut when too long.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Cut {
    End,
    Middle,
}

impl Words {
    pub(super) fn trim(&self) {
        let mut laid = self.laid.borrow_mut();
        laid.clear();
        laid.shrink_to_fit();
    }

    fn format(&self, cx: &Cx, size: f64, weight: u16, mono: bool) -> Option<Format> {
        let key = ((size * cx.scale * 100.0).round() as u32, weight, mono);
        if let Some(format) = self.formats.borrow().get(&key) {
            return Some(format.clone());
        }
        let format = if mono {
            let axes = [DWRITE_FONT_AXIS_VALUE {
                axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
                value: f32::from(weight),
            }];
            unsafe {
                cx.graphics
                    .write
                    .CreateTextFormat(
                        w!("Consolas"),
                        None,
                        &axes,
                        (size * cx.scale) as f32,
                        w!("en-us"),
                    )
                    .ok()?
            }
        } else {
            cx.graphics
                .text((size * cx.scale) as f32, f32::from(weight))
                .ok()?
        };
        self.formats.borrow_mut().insert(key, format.clone());
        Some(format)
    }

    /// `words` at `size` CSS px and `weight` on one line, cut at `cut` past `width` pixels.
    pub(super) fn line(
        &self,
        cx: &Cx,
        words: &str,
        size: f64,
        weight: u16,
        width: f64,
        cut: Cut,
    ) -> Option<Text> {
        self.laid(cx, words, size, weight, false, width, 1, cut)
    }

    /// `words` wrapped to `width` pixels, on at most `lines` lines, the last cut short with "…".
    #[allow(clippy::too_many_arguments)]
    pub(super) fn wrapped(
        &self,
        cx: &Cx,
        words: &str,
        size: f64,
        weight: u16,
        mono: bool,
        width: f64,
        lines: u8,
    ) -> Option<Text> {
        self.laid(cx, words, size, weight, mono, width, lines.max(1), Cut::End)
    }

    #[allow(clippy::too_many_arguments)]
    fn laid(
        &self,
        cx: &Cx,
        words: &str,
        size: f64,
        weight: u16,
        mono: bool,
        width: f64,
        lines: u8,
        cut: Cut,
    ) -> Option<Text> {
        let key = Key {
            words: words.to_owned(),
            size: (size * cx.scale * 100.0).round() as u32,
            weight,
            mono,
            width: width.round().max(1.0) as u32,
            lines: lines + if cut == Cut::Middle { 100 } else { 0 },
        };
        if let Some(text) = self.laid.borrow().get(&key) {
            return Some(text.clone());
        }
        let format = self.format(cx, size, weight, mono)?;
        let width = width.max(1.0);
        let fits = |text: &Text| line_count(text) <= u32::from(lines);
        let mut text = layout(cx, words, &format, width, lines > 1)?;
        if !fits(&text) {
            // The most characters that fit, cut at the end or out of the middle.
            let count = words.chars().count();
            let shortened = |keep: usize| -> String {
                match cut {
                    Cut::End => {
                        let mut kept: String = words.chars().take(keep).collect();
                        kept = kept.trim_end().to_owned();
                        kept.push('\u{2026}');
                        kept
                    }
                    Cut::Middle => crate::shelf::middle_cut(words, count - keep),
                }
            };
            let (mut lo, mut hi) = (0, count.saturating_sub(1));
            while lo < hi {
                let mid = (lo + hi).div_ceil(2);
                match layout(cx, &shortened(mid), &format, width, lines > 1) {
                    Some(candidate) if fits(&candidate) => lo = mid,
                    _ => hi = mid - 1,
                }
            }
            text = layout(cx, &shortened(lo), &format, width, lines > 1)?;
        }
        let mut laid = self.laid.borrow_mut();
        if laid.len() >= KEPT {
            laid.clear();
        }
        laid.insert(key, text.clone());
        Some(text)
    }
}

/// `words` laid out `width` pixels wide: wrapped (breaking inside a word only when it must), or on one line.
fn layout(cx: &Cx, words: &str, format: &Format, width: f64, wrap: bool) -> Option<Text> {
    let wide: Vec<u16> = words.encode_utf16().collect();
    unsafe {
        let layout: IDWriteTextLayout1 = cx
            .graphics
            .write
            .CreateTextLayout(&wide, format, width as f32, 1e5)
            .ok()?
            .cast()
            .ok()?;
        layout
            .SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_EMERGENCY_BREAK
            } else {
                windows::Win32::Graphics::DirectWrite::DWRITE_WORD_WRAPPING_NO_WRAP
            })
            .ok()?;
        let mut metrics = Default::default();
        layout.GetMetrics(&mut metrics).ok()?;
        let mut first = [Default::default(); 1];
        let mut count = 0;
        let _ = layout.GetLineMetrics(Some(&mut first), &mut count);
        Some(Text {
            layout,
            width: f64::from(metrics.widthIncludingTrailingWhitespace).min(width),
            height: f64::from(metrics.height),
            baseline: f64::from(first[0].baseline),
        })
    }
}

/// How many lines `text` takes; one wider than its box counts as one more.
fn line_count(text: &Text) -> u32 {
    let mut count = 0;
    unsafe {
        let _ = text.layout.GetLineMetrics(None, &mut count);
        let mut metrics = Default::default();
        if text.layout.GetMetrics(&mut metrics).is_ok()
            && f64::from(metrics.widthIncludingTrailingWhitespace)
                > f64::from(metrics.layoutWidth) + 0.5
        {
            count += 1;
        }
    }
    count
}

pub struct ClipsView {
    /// Every item, pinned first, then newest.
    items: Vec<ClipItem>,
    /// History is off (in Settings, or with the Shelf left out).
    off: bool,
    filter: Option<&'static str>,
    /// How far the strip is scrolled, and how far it can be (pixels, as last drawn).
    scroll: f64,
    reach: Cell<f64>,
    /// Where the strip was drawn, and its cards' first and last on screen.
    strip: Cell<Rect>,
    shown: Cell<(usize, usize)>,
    images: RefCell<HashMap<String, Image>>,
    /// The programs' names, by their files' paths.
    names: RefCell<HashMap<String, String>>,
    hover: RefCell<Hover>,
    /// "Copied" (or another word) over a card: its item, icon, word and when.
    flash: Option<(u64, &'static str, &'static str, Instant)>,
    /// A card removed, shrinking away until the list goes on without it: its item, since when.
    removing: Option<(u64, Instant)>,
    /// "Clear all" waits for its click until then.
    confirm_until: Option<Instant>,
    /// The time the cards' ages are told at: the page opening (format.js's `ago` as `refreshAges` sets it).
    ages_at: i64,
    /// The search field, and whether it shows (in its button's place): the cards whose text, files' names or app
    /// hold its words show (`matches`).
    pub search: crate::win::field::Field,
    pub searching: bool,
    /// How far this computer's clock is ahead of UTC (ms), for a copy's day.
    offset: i64,
    words: Words,
    /// The card the arrow keys chose (its place among those shown) and the search it was chosen in: marked, and
    /// the one Enter copies, until the search's words change (`_selected`, shown only while the keyboard is used).
    chosen: Option<(usize, String)>,
    /// A card's width and the next one's distance, as last drawn.
    pitch: Cell<(f64, f64)>,
}

impl Default for ClipsView {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            off: false,
            filter: None,
            scroll: 0.0,
            reach: Cell::new(0.0),
            strip: Cell::default(),
            shown: Cell::new((0, 0)),
            images: RefCell::default(),
            names: RefCell::default(),
            hover: RefCell::default(),
            flash: None,
            removing: None,
            confirm_until: None,
            ages_at: 0,
            search: crate::win::field::Field::new("Search", 200),
            searching: false,
            offset: 0,
            words: Words::default(),
            chosen: None,
            pitch: Cell::default(),
        }
    }
}

/// A card's kind for the filters: its item's.
fn kind(item: &ClipItem) -> &'static str {
    item.clip.kind()
}

impl ClipsView {
    /// The island's device was lost: the cards' bitmaps go back to their pixels.
    pub fn forget_device(&self) {
        for image in self.images.borrow_mut().values_mut() {
            image.forget_device();
        }
    }

    /// Drops cached DirectWrite card layouts and GPU bitmaps while the island is closed and idle.
    pub fn trim_idle(&self) {
        self.words.trim();
        self.forget_device();
    }

    /// The history as it is now (pinned first, then newest), and whether it is off.
    pub fn set(&mut self, items: Vec<ClipItem>, off: bool) {
        // A changed item's flash goes with it.
        if let Some((id, ..)) = self.flash
            && !items.iter().any(|item| item.id == id)
        {
            self.flash = None;
        }
        let hashes: Vec<String> = items
            .iter()
            .filter_map(|item| item.clip.image_hash().map(|hash| format!("thumb:{hash}")))
            .collect();
        self.images
            .borrow_mut()
            .retain(|key, _| !key.starts_with("thumb:") || hashes.contains(key));
        self.items = items;
        self.off = off;
    }

    /// The ages are told from `now` on (the page opened), with the clock `offset` ms ahead of UTC.
    pub fn age_at(&mut self, now: i64, offset: i64) {
        self.ages_at = now;
        self.offset = offset;
    }

    /// The items shown: of the filter's kind, holding the search's words (isled's `Search`: the whole text or the
    /// files' names, any case; or the app it was copied from), at most MAX_CARDS.
    fn shown_items(&self) -> Vec<&ClipItem> {
        let query = self.query();
        self.items
            .iter()
            .filter(|item| {
                self.filter
                    .is_none_or(|kind_wanted| kind(item) == kind_wanted)
                    && (query.is_empty()
                        || item.clip.contains(&query)
                        || item.app_id.to_lowercase().contains(&query))
            })
            .take(rules::MAX_CARDS)
            .collect()
    }

    /// The search's words, lower case, without the spaces round them.
    fn query(&self) -> String {
        if self.searching {
            self.search.edit.text().trim().to_lowercase()
        } else {
            String::new()
        }
    }

    /// The card Enter in the search copies: the one the arrow keys chose, else the first shown.
    pub fn first_shown(&self) -> Option<u64> {
        let shown = self.shown_items();
        shown
            .get(self.chosen_place().unwrap_or(0))
            .or(shown.first())
            .map(|item| item.id)
    }

    /// The place of the card the arrow keys chose, while the search still has the words it was chosen in.
    fn chosen_place(&self) -> Option<usize> {
        let (place, query) = self.chosen.as_ref()?;
        (self.searching && *query == self.query()).then_some(*place)
    }

    /// An arrow key in the search: the card before (-1) or after (1) the one chosen is, the first for the first
    /// press; brought into view (`moveSelection`). Whether anything changed.
    pub fn choose(&mut self, step: i32) -> bool {
        let count = self.shown_items().len();
        if count == 0 {
            return false;
        }
        let place = match self.chosen_place() {
            Some(place) => (place as i64 + i64::from(step)).clamp(0, count as i64 - 1) as usize,
            None => 0,
        };
        let before = (self.chosen_place(), self.scroll);
        self.chosen = Some((place, self.query()));
        let (card, pitch) = self.pitch.get();
        let view = self.strip.get().w;
        if pitch > 0.0 {
            let x = place as f64 * pitch;
            if x < self.scroll {
                self.scroll = x;
            } else if x + card > self.scroll + view {
                self.scroll = x + card - view;
            }
        }
        before != (Some(place), self.scroll)
    }

    /// The search put away, its words gone.
    pub fn close_search(&mut self) {
        self.search.edit.clear();
        self.searching = false;
        self.chosen = None;
    }

    /// How many items are pinned.
    pub fn pinned(&self) -> usize {
        self.items.iter().filter(|item| item.pinned).count()
    }

    /// Shows only `kind`, or every kind; back to the start of the strip.
    pub fn set_filter(&mut self, kind: Option<&'static str>) {
        self.filter = kind;
        self.scroll = 0.0;
    }

    /// `id`'s card shrinks away (its item goes from the list once it has, `removing`).
    pub fn remove_later(&mut self, id: u64) {
        self.removing = Some((id, Instant::now()));
    }

    /// The card shrinking away, if any, gone from the list now.
    pub fn take_removing(&mut self) -> Option<u64> {
        self.removing.take().map(|(id, _)| id)
    }

    /// `word` with `icon` over `id`'s card for a moment.
    pub fn flash(&mut self, id: u64, icon: &'static str, word: &'static str) {
        self.flash = Some((id, icon, word, Instant::now()));
    }

    /// The trash asks: "Clear all" for a few seconds, so one click never wipes it.
    pub fn confirm(&mut self) {
        self.confirm_until = Some(Instant::now() + CONFIRM);
    }

    /// Back to the trash.
    pub fn end_confirm(&mut self) {
        self.confirm_until = None;
    }

    fn confirming(&self, now: Instant) -> bool {
        self.confirm_until.is_some_and(|until| until > now)
    }

    /// A picture or icon made for a key it wanted.
    pub fn set_image(&mut self, made: Made) {
        let image = match made.look {
            Look::Picture { pixels, .. } | Look::Icon(pixels) => Image::Pixels(pixels),
            Look::Nothing => Image::Failed,
        };
        self.images.borrow_mut().insert(made.uri, image);
    }

    /// What it wants made and hasn't: the programs' icons and the file types' of every card, and the thumbnails of
    /// the cards on screen and those either side (only these are kept).
    pub fn needs(&self) -> Vec<Need> {
        let images = self.images.borrow();
        let shown = self.shown_items();
        let (first, last) = self.shown.get();
        let mut needs = Vec::new();
        for (index, item) in shown.iter().enumerate() {
            if !item.app_id.is_empty() {
                needs.push(Need::App(item.app_id.clone()));
            }
            match &item.clip {
                Clip::Files { uris } => {
                    if let Some(path) = uris
                        .first()
                        .and_then(|uri| crate::shelf::path_from_uri(uri))
                    {
                        needs.push(Need::Type(path));
                    }
                }
                Clip::Image { hash, .. } if index + 1 >= first && index <= last + 1 => {
                    needs.push(Need::Thumb(hash.clone()));
                }
                _ => {}
            }
        }
        needs.retain(|need| !images.contains_key(&need.key()));
        needs.dedup();
        needs
    }

    /// The wheel over the strip moves it sideways once it overflows (`scrollSideways`): a step and a half each notch,
    /// a step a sixth of the strip. Whether it moved.
    pub fn wheel(&mut self, delta: i32, x: f64, y: f64) -> bool {
        let strip = self.strip.get();
        let reach = self.reach.get();
        if !strip.contains(x, y) || reach <= 0.0 {
            return false;
        }
        let step = strip.w / 6.0 * 1.5;
        let notches = f64::from(delta) / 120.0;
        let next = (self.scroll - notches * step).clamp(0.0, reach);
        let moved = next != self.scroll;
        self.scroll = next;
        moved
    }

    /// Whether something on it moves by itself now: a card's buttons fading, a flash fading.
    pub fn animating(&self, now: Instant) -> bool {
        let fading_buttons = self
            .hover
            .borrow()
            .since
            .is_some_and(|since| now.saturating_duration_since(since) < ACTIONS_FADE);
        let fading_flash = self.flash.is_some_and(|(.., at)| {
            let gone = now.saturating_duration_since(at);
            gone < FEEDBACK_IN || (gone >= FEEDBACK && gone < FEEDBACK + FEEDBACK_FADE)
        });
        let leaving = self
            .removing
            .is_some_and(|(_, since)| now.saturating_duration_since(since) < REMOVE);
        fading_buttons || fading_flash || leaving
    }

    /// How long until something on it changes by itself: a flash begins to fade, "Clear all" gives way to the trash.
    pub fn wake_in(&self, now: Instant) -> Option<Duration> {
        let flash = self
            .flash
            .map(|(.., at)| at + FEEDBACK)
            .filter(|at| *at > now);
        let confirm = self.confirm_until.filter(|at| *at > now);
        flash.into_iter().chain(confirm).min().map(|at| at - now)
    }

    /// The bar's controls after the tabs, from `left` to `right`, centred on `middle`: the filters, and at the end
    /// the trash or "Clear all".
    pub fn draw_controls(&self, cx: &Cx, left: f64, right: f64, middle: f64, height: f64) {
        // The filters: a segmented control of icons, as tall as the tabs.
        let segment = (
            cx.px(FILTER_ICON + 2.0 * FILTER_PADDING.1),
            cx.px(FILTER_ICON + 2.0 * FILTER_PADDING.0),
        );
        let padding = (height - segment.1) / 2.0;
        let width = 2.0 * padding
            + FILTERS.len() as f64 * segment.0
            + (FILTERS.len() - 1) as f64 * cx.px(2.0);
        let control = Rect::new(left, middle - height / 2.0, width, height);
        let channel = if cx.glass {
            cx.white(0.08)
        } else {
            cx.rgba([0.11, 0.11, 0.118], 1.0)
        };
        cx.pill(control, height / 2.0, channel);
        let mut x = control.x + padding;
        for (kind, icon) in FILTERS {
            let rect = Rect::new(x, middle - segment.1 / 2.0, segment.0, segment.1);
            let checked = self.filter == Some(kind);
            if checked {
                segment_checked(cx, rect);
            } else {
                // Lit under the pointer, eased (`.isle-segment`'s 120 ms).
                let lit = cx.hover(rect, crate::win::pages::HOVER);
                if lit > 0.0 {
                    cx.pill(
                        rect,
                        rect.h / 2.0,
                        cx.white(if cx.glass { 0.08 } else { 0.05 } * lit),
                    );
                }
            }
            // Drawn white; the ones not chosen dimmed while one is.
            let opacity = if self.filter.is_none() || checked {
                1.0
            } else {
                130.0 / 255.0
            };
            let size = cx.px(FILTER_ICON);
            let (mx, my) = rect.middle();
            cx.icon(icon, mx - size / 2.0, my - size / 2.0, size, opacity);
            let next = if checked { None } else { Some(kind) };
            cx.target(rect, Action::Shelf(super::Ask::Clip(ClipAsk::Filter(next))));
            x += segment.0 + cx.px(2.0);
        }
        let filters_right = control.right();
        // The trash, or "Clear all" while it waits for its click; the search before it.
        let end_left = self.draw_end(cx, right, middle);
        let gap = cx.px(CONTROLS_SPACING);
        if self.searching {
            let h = cx.px(SEARCH_HEIGHT);
            let field = Rect::new(
                filters_right + gap,
                middle - h / 2.0,
                (end_left - gap - (filters_right + gap)).max(0.0),
                h,
            );
            let mut look = crate::win::field::FieldLook::entry(
                cx.glass,
                Style::SmallQuiet,
                (
                    SEARCH_PADDING + SEARCH_ICON + SEARCH_ICON_GAP,
                    SEARCH_PADDING,
                ),
            );
            look.indent = 0.0;
            self.search.draw(cx, field, &look);
            let icon = cx.px(SEARCH_ICON);
            cx.icon(
                "isle-search",
                field.x + cx.px(SEARCH_PADDING),
                middle - icon / 2.0,
                icon,
                if cx.glass { 0.72 } else { 0.55 },
            );
            cx.target(field, Action::Shelf(super::Ask::Clip(ClipAsk::Search)));
        } else {
            let size = cx.px(SEARCH_BUTTON_ICON + 2.0 * SMALL_PADDING);
            let rect = Rect::new(end_left - gap - size, middle - size / 2.0, size, size);
            cx.pill(rect, size / 2.0, button_fill(cx, rect, true));
            let icon = cx.px(SEARCH_BUTTON_ICON);
            let (mx, my) = rect.middle();
            cx.icon("isle-search", mx - icon / 2.0, my - icon / 2.0, icon, 1.0);
            cx.target(rect, Action::Shelf(super::Ask::Clip(ClipAsk::SearchOpen)));
        }
    }

    /// The trash, or "Clear all" while it waits for its click, at `right`; where it starts.
    fn draw_end(&self, cx: &Cx, right: f64, middle: f64) -> f64 {
        if self.confirming(cx.now) {
            let Some(label) = cx.line("Clear all", Style::Small) else {
                return right;
            };
            let w = label.width + cx.px(2.0 * CONFIRM_PADDING.1);
            let h = label.height.max(cx.px(14.5)) + cx.px(2.0 * CONFIRM_PADDING.0);
            let rect = Rect::new(right - w, middle - h / 2.0, w, h);
            let fill = button_fill(cx, rect, true);
            cx.pill(rect, h / 2.0, fill);
            let _ = label.draw(
                cx.context,
                rect.x + (w - label.width) / 2.0,
                middle - label.height / 2.0,
                cx.white(1.0),
            );
            cx.target(rect, Action::Shelf(super::Ask::Clip(ClipAsk::ClearAll)));
            rect.x
        } else {
            let size = cx.px(TRASH_ICON + 2.0 * SMALL_PADDING);
            let rect = Rect::new(right - size, middle - size / 2.0, size, size);
            let enabled = self.items.iter().any(|item| !item.pinned);
            let cx = if enabled {
                faded(cx, 1.0)
            } else {
                faded(cx, DISABLED[usize::from(cx.glass)])
            };
            cx.pill(rect, size / 2.0, button_fill(&cx, rect, enabled));
            let icon = cx.px(TRASH_ICON);
            let (mx, my) = rect.middle();
            cx.icon("isle-trash", mx - icon / 2.0, my - icon / 2.0, icon, 1.0);
            if enabled {
                cx.target(rect, Action::Shelf(super::Ask::Clip(ClipAsk::Clear)));
            }
            rect.x
        }
    }

    pub fn draw(&self, cx: &Cx, view: Rect) {
        self.strip.set(view);
        let shown = self.shown_items();
        if shown.is_empty() {
            self.reach.set(0.0);
            self.draw_empty(cx, view);
            return;
        }
        let pitch = cx.px(CARD.0 + 2.0 * BORDER + CARD_SPACING);
        let card = (cx.px(CARD.0 + 2.0 * BORDER), cx.px(CARD.1 + 2.0 * BORDER));
        self.pitch.set((card.0, pitch));
        let chosen = self.chosen_place().filter(|_| self.search.focused());
        let content = shown.len() as f64 * pitch - cx.px(CARD_SPACING);
        let reach = (content - view.w).max(0.0);
        self.reach.set(reach);
        let scroll = self.scroll.min(reach);
        // The cards on screen.
        let first = (scroll / pitch).floor().max(0.0) as usize;
        let last = (((scroll + view.w) / pitch).ceil() as usize).min(shown.len().saturating_sub(1));
        self.shown.set((first, last));
        // Thumbnails far off screen are let go: only those near it are kept.
        {
            let near: Vec<String> = shown
                .iter()
                .enumerate()
                .filter(|(index, _)| index + 2 >= first && *index <= last + 2)
                .filter_map(|(_, item)| item.clip.image_hash().map(|hash| format!("thumb:{hash}")))
                .collect();
            self.images
                .borrow_mut()
                .retain(|key, _| !key.starts_with("thumb:") || near.contains(key));
        }
        // The card under the pointer (its buttons fade in).
        let hovered = (first..=last).find_map(|index| {
            let rect = Rect::new(
                view.x - scroll + index as f64 * pitch,
                view.y,
                card.0,
                card.1,
            );
            cx.hovered(meet(rect, view)).then(|| shown[index].id)
        });
        {
            let mut hover = self.hover.borrow_mut();
            if hover.now != hovered {
                hover.before = hover.now.take();
                hover.now = hovered;
                hover.since = Some(cx.now);
            }
        }
        unsafe {
            cx.context.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: view.x as f32,
                    top: view.y as f32,
                    right: view.right() as f32,
                    bottom: view.bottom() as f32,
                },
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
        }
        let faded_ends = fade_layer(cx, view, scroll > 0.5, scroll < reach - 0.5);
        for (index, item) in shown.iter().enumerate().take(last + 1).skip(first) {
            let rect = Rect::new(
                view.x - scroll + index as f64 * pitch,
                view.y,
                card.0,
                card.1,
            );
            match self.removing.filter(|(id, _)| *id == item.id) {
                // Removed: shrinking about its middle and fading, nothing on it clickable.
                Some((_, since)) => {
                    let t = (cx.now.saturating_duration_since(since).as_secs_f64()
                        / REMOVE.as_secs_f64())
                    .min(1.0);
                    let eased = ease_out(t);
                    let k = 1.0 - 0.1 * eased;
                    let (mx, my) = rect.middle();
                    let mut before = Matrix3x2::default();
                    unsafe {
                        cx.context.GetTransform(&mut before);
                        cx.context.SetTransform(
                            &(Matrix3x2 {
                                m11: k as f32,
                                m12: 0.0,
                                m21: 0.0,
                                m22: k as f32,
                                m31: (mx - k * mx) as f32,
                                m32: (my - k * my) as f32,
                            } * before),
                        );
                    }
                    let ghost = Cx {
                        live: false,
                        ..faded(cx, 1.0 - eased)
                    };
                    self.draw_card(&ghost, rect, view, item);
                    unsafe {
                        cx.context.SetTransform(&before);
                    }
                }
                None => self.draw_card(cx, rect, view, item),
            }
            // The card the arrow keys chose: its border white (`.isle-clip:selected`).
            if chosen == Some(index) {
                let _ = crate::win::paint::outline_pill(
                    cx.context,
                    [rect.x, rect.y, rect.w, rect.h],
                    cx.px(CARD_RADIUS),
                    cx.white(1.0),
                    cx.px(BORDER),
                );
            }
        }
        unsafe {
            if faded_ends {
                cx.context.PopLayer();
            }
            cx.context.PopAxisAlignedClip();
        }
    }

    /// Why there are no cards: no match, history off, or nothing yet (`_updateEmpty`).
    fn draw_empty(&self, cx: &Cx, view: Rect) {
        let (icon, title, hint) = if self.filter.is_some() || !self.query().is_empty() {
            (
                "isle-search",
                "Nothing found",
                "Try other words or another filter",
            )
        } else if self.off {
            (
                "isle-clipboard",
                "Clipboard history is off",
                "Turn it on in Settings \u{2192} Pages \u{2192} Clipboard",
            )
        } else {
            (
                "isle-clipboard",
                "Nothing copied yet",
                "Text, links, images and files you copy show up here",
            )
        };
        let (Some(title), Some(hint)) = (cx.line(title, Style::Title), cx.line(hint, Style::Hint))
        else {
            return;
        };
        let size = cx.px(24.0);
        let spacing = cx.px(4.0);
        let height = size + 2.0 * spacing + title.height + spacing + hint.height;
        let (mx, my) = view.middle();
        let mut y = my - height / 2.0;
        cx.icon(
            icon,
            mx - size / 2.0,
            y,
            size,
            if cx.glass { 0.56 } else { 0.35 },
        );
        y += size + 2.0 * spacing;
        let _ = title.draw(cx.context, mx - title.width / 2.0, y, cx.white(1.0));
        y += title.height + spacing;
        let _ = hint.draw(
            cx.context,
            mx - hint.width / 2.0,
            y,
            cx.white(if cx.glass { 0.67 } else { 0.5 }),
        );
    }

    /// One card: its body, its corner, its buttons, and a flash over it.
    fn draw_card(&self, cx: &Cx, card: Rect, view: Rect, item: &ClipItem) {
        let fill = cx.hover_fill(meet(card, view), |hover| match (cx.glass, hover) {
            (true, false) => cx.white(0.08),
            (true, true) => cx.white(0.12),
            (false, false) => cx.rgba([0.11, 0.11, 0.118], 1.0),
            (false, true) => cx.rgba(
                [
                    0x24 as f64 / 255.0,
                    0x24 as f64 / 255.0,
                    0x26 as f64 / 255.0,
                ],
                1.0,
            ),
        });
        cx.pill(card, cx.px(CARD_RADIUS), fill);
        cx.target(
            meet(card, view),
            Action::Shelf(super::Ask::Clip(ClipAsk::Copy(item.id))),
        );
        let inner = Rect::new(
            card.x + cx.px(BORDER),
            card.y + cx.px(BORDER),
            cx.px(CARD.0),
            cx.px(CARD.1),
        );
        let picture = matches!(item.clip, Clip::Image { .. });
        match &item.clip {
            Clip::Image {
                hash,
                width,
                height,
            } => self.draw_picture(cx, inner, hash, *width, *height),
            Clip::Files { uris } => self.draw_files(cx, inner, uris),
            Clip::Link { text } => self.draw_link(cx, inner, text),
            Clip::Text { .. } => self.draw_text(cx, inner, &item.clip.preview()),
        }
        self.draw_header(cx, inner, item, picture);
        self.draw_actions(cx, inner, view, item);
        self.draw_flash(cx, inner, item.id);
    }

    /// A picture: its thumbnail filling the card (or at its own pixels in the middle, never blown up), its size at
    /// the bottom left.
    #[allow(clippy::too_many_arguments)]
    fn draw_picture(&self, cx: &Cx, inner: Rect, hash: &str, width: u32, height: u32) {
        let grey = if cx.glass {
            cx.white(0.1)
        } else {
            cx.rgba([0.173, 0.173, 0.18], 1.0)
        };
        cx.pill(inner, cx.px(CARD_RADIUS), grey);
        let bitmap = self
            .images
            .borrow_mut()
            .get_mut(&format!("thumb:{hash}"))
            .and_then(|image| image.bitmap(cx.context));
        if let Some(bitmap) = bitmap {
            let size = unsafe { bitmap.GetPixelSize() };
            match thumb_size(size.width, size.height, cx.scale) {
                None => {
                    // Covering the card's rounded rectangle: drawn through it.
                    let _ = cover(cx, &bitmap, inner, cx.px(CARD_RADIUS));
                }
                Some((w, h)) => {
                    let (w, h) = (cx.px(w), cx.px(h));
                    let (mx, my) = inner.middle();
                    let _ = cover(
                        cx,
                        &bitmap,
                        meet(Rect::new(mx - w / 2.0, my - h / 2.0, w, h), inner),
                        0.0,
                    );
                }
            }
        }
        if width > 0
            && height > 0
            && let Some(label) = self.words.line(
                cx,
                &format!("{width}\u{d7}{height}"),
                11.0,
                600,
                cx.px(CARD.0),
                Cut::End,
            )
        {
            let badge = Rect::new(
                inner.x + cx.px(BADGE_MARGIN),
                inner.bottom() - cx.px(BADGE_MARGIN) - label.height - cx.px(2.0 * BADGE_PADDING.0),
                label.width + cx.px(2.0 * BADGE_PADDING.1),
                label.height + cx.px(2.0 * BADGE_PADDING.0),
            );
            cx.pill(badge, badge.h / 2.0, cx.rgba([0.0; 3], 0.6));
            let _ = label.draw(
                cx.context,
                badge.x + cx.px(BADGE_PADDING.1),
                badge.y + cx.px(BADGE_PADDING.0),
                cx.white(1.0),
            );
        }
    }

    /// The body's box: under the corner's room, in from the sides and the bottom.
    fn body(cx: &Cx, inner: Rect) -> Rect {
        Rect::new(
            inner.x + cx.px(BODY.1),
            inner.y + cx.px(BODY.0),
            inner.w - cx.px(2.0 * BODY.1),
            inner.h - cx.px(BODY.0 + BODY.2),
        )
    }

    /// Files: the first one's type icon and name, and how many more.
    fn draw_files(&self, cx: &Cx, inner: Rect, uris: &[String]) {
        let body = Self::body(cx, inner);
        let size = cx.px(FILE_ICON);
        let first = uris
            .first()
            .and_then(|uri| crate::shelf::path_from_uri(uri));
        let icon = first.as_ref().and_then(|path| {
            self.images
                .borrow_mut()
                .get_mut(&format!("type:{path}"))
                .and_then(|image| image.bitmap(cx.context))
        });
        match icon {
            Some(bitmap) => {
                let _ = paint::draw_cover(cx.context, &bitmap, body.x, body.y, size, 0.0, cx.alpha);
            }
            None => cx.icon("isle-file", body.x, body.y, size, 0.7),
        }
        // Only the first is named: a copy of a whole folder may hold a hundred thousand.
        let name = uris.first().map(|uri| file_name(uri)).unwrap_or_default();
        let mut y = body.y + size + cx.px(BODY_SPACING + 4.0);
        if let Some(name) = self.words.line(cx, &name, 12.0, 600, body.w, Cut::Middle) {
            let _ = name.draw(cx.context, body.x, y, cx.white(1.0));
            y += name.height + cx.px(BODY_SPACING);
        }
        if uris.len() > 1
            && let Some(more) = cx.fitted(
                &format!("+{} more", uris.len() - 1),
                Style::SmallQuiet,
                body.w,
            )
        {
            let _ = more.draw(
                cx.context,
                body.x,
                y,
                cx.white(if cx.glass { 0.67 } else { 0.5 }),
            );
        }
    }

    /// A link: its site, and its address under it in as many lines as fit.
    fn draw_link(&self, cx: &Cx, inner: Rect, link: &str) {
        let body = Self::body(cx, inner);
        let link = card_link(link);
        let Some(host) = self
            .words
            .line(cx, &host_of(link), 13.0, 700, body.w, Cut::End)
        else {
            return;
        };
        let _ = host.draw(cx.context, body.x, body.y, cx.white(1.0));
        let top = body.y + host.height + cx.px(BODY_SPACING);
        let lines = self.lines_in(cx, 12.0, false, body.bottom() - top);
        if lines > 0
            && let Some(url) =
                self.words
                    .wrapped(cx, without_scheme(link), 12.0, 400, false, body.w, lines)
        {
            let _ = url.draw(
                cx.context,
                body.x,
                top,
                cx.white(if cx.glass { 0.7 } else { 0.55 }),
            );
        }
    }

    /// Text: as much as fits, code in a monospace face.
    fn draw_text(&self, cx: &Cx, inner: Rect, preview: &str) {
        let body = Self::body(cx, inner);
        let (shown, code) = card_text(preview);
        let lines = self.lines_in(cx, 12.0, code, body.h);
        if lines > 0
            && let Some(text) = self
                .words
                .wrapped(cx, &shown, 12.0, 400, code, body.w, lines)
        {
            let _ = text.draw(cx.context, body.x, body.y, cx.white(1.0));
        }
    }

    /// How many lines of `size` CSS px fit in `height` pixels.
    fn lines_in(&self, cx: &Cx, size: f64, mono: bool, height: f64) -> u8 {
        let line = self
            .words
            .line(cx, "Ag", size, 400, 1e4, Cut::End)
            .filter(|_| !mono)
            .or_else(|| {
                let format = self.words.format(cx, size, 400, true)?;
                layout(cx, "Ag", &format, 1e4, false)
            })
            .map(|text| text.height)
            .unwrap_or(size * cx.scale * 1.21);
        (height / line.max(1.0)).floor().clamp(0.0, 20.0) as u8
    }

    /// Along the top: the pin, the icon and name of the program it was copied from, and the age at the card's end
    /// (giving way to the buttons under the pointer). On a picture, the icon and the age on a dark pill in the corner.
    fn draw_header(&self, cx: &Cx, inner: Rect, item: &ClipItem, picture: bool) {
        let day = rules::civil(item.at_ms + self.offset);
        let age = ago(item.at_ms, self.ages_at.max(item.at_ms), day);
        let Some(age) = cx.line(&age, Style::SmallQuiet) else {
            return;
        };
        let app = (!item.app_id.is_empty())
            .then(|| {
                self.images
                    .borrow_mut()
                    .get_mut(&format!("app:{}", item.app_id))
                    .and_then(|image| image.bitmap(cx.context))
            })
            .flatten();
        let named = app.is_some() && !picture;
        let spacing = cx.px(HEADER_SPACING);
        let mut width = age.width;
        if item.pinned {
            width += cx.px(PIN) + spacing;
        }
        if app.is_some() {
            width += cx.px(APP_ICON) + spacing;
        }
        let row = age.height.max(cx.px(APP_ICON));
        let (mut x, middle) = if picture {
            let pill = Rect::new(
                inner.x + cx.px(PILL_MARGIN),
                inner.y + cx.px(PILL_MARGIN),
                width + cx.px(2.0 * PILL_PADDING.1),
                row + cx.px(2.0 * PILL_PADDING.0),
            );
            cx.pill(pill, pill.h / 2.0, cx.rgba([0.0; 3], 0.6));
            (pill.x + cx.px(PILL_PADDING.1), pill.y + pill.h / 2.0)
        } else {
            (
                inner.x + cx.px(HEADER.1),
                inner.y + cx.px(HEADER.0) + row / 2.0,
            )
        };
        if item.pinned {
            let size = cx.px(PIN);
            cx.icon("isle-pin-fill", x, middle - size / 2.0, size, 1.0);
            x += size + spacing;
        }
        if let Some(app) = app {
            let size = cx.px(APP_ICON);
            let _ = paint::draw_cover(
                cx.context,
                &app,
                x,
                middle - size / 2.0,
                size,
                0.0,
                cx.alpha,
            );
            x += size + spacing;
        }
        if picture {
            let _ = age.draw(cx.context, x, middle - age.height / 2.0, cx.white(0.8));
            return;
        }
        let quiet = if cx.glass { 0.67 } else { 0.5 };
        if !named {
            let _ = age.draw(cx.context, x, middle - age.height / 2.0, cx.white(quiet));
            return;
        }
        // The name up to the age, or to the buttons while they show; the age fades as they come.
        let shown = self.actions_shown(cx, item);
        let right = inner.right() - cx.px(HEADER.1);
        let buttons = 3.0 * cx.px(ACTION_ICON + 2.0 * ACTION_PADDING)
            + 2.0 * cx.px(ACTIONS_SPACING)
            + cx.px(ACTIONS_PADDING)
            - cx.px(HEADER.1);
        let taken = if shown > 0.0 {
            buttons.max(age.width)
        } else {
            age.width
        };
        if let Some(name) = cx.fitted(
            &self.app_name(&item.app_id),
            Style::SmallQuiet,
            (right - taken - spacing - x).max(1.0),
        ) {
            let _ = name.draw(
                cx.context,
                x,
                middle - name.height / 2.0,
                cx.white(if cx.glass { 0.76 } else { 0.6 }),
            );
        }
        let _ = age.draw(
            cx.context,
            right - age.width,
            middle - age.height / 2.0,
            cx.white(quiet * (1.0 - shown)),
        );
    }

    /// How much of a card's buttons shows: faded in with the pointer on it, out as it leaves.
    fn actions_shown(&self, cx: &Cx, item: &ClipItem) -> f64 {
        let hover = self.hover.borrow();
        let t = hover
            .since
            .map(|since| ease_out(progress(cx.now, since, ACTIONS_FADE)))
            .unwrap_or(1.0);
        if hover.now == Some(item.id) {
            t
        } else if hover.before == Some(item.id) {
            1.0 - t
        } else {
            0.0
        }
    }

    /// The name of the program at `path`, as Windows describes it (else its file's name), looked up once.
    fn app_name(&self, path: &str) -> String {
        if let Some(name) = self.names.borrow().get(path) {
            return name.clone();
        }
        let name = crate::win::apps::description(path)
            .filter(|name| !name.trim().is_empty())
            .or_else(|| {
                std::path::Path::new(path)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        self.names
            .borrow_mut()
            .insert(path.to_owned(), name.clone());
        name
    }

    /// Pin, the hand-off to Files (a picture or files) or to Reminders (words, a link) and × at the top right,
    /// faded in with the pointer.
    fn draw_actions(&self, cx: &Cx, inner: Rect, view: Rect, item: &ClipItem) {
        let opacity = self.actions_shown(cx, item);
        let mut buttons: Vec<(&'static str, ClipAsk)> = vec![(
            if item.pinned {
                "isle-pin-fill"
            } else {
                "isle-pin"
            },
            ClipAsk::Pin(item.id),
        )];
        if matches!(item.clip, Clip::Image { .. } | Clip::Files { .. }) {
            buttons.push(("isle-shelf", ClipAsk::Shelve(item.id)));
        } else {
            buttons.push(("isle-tasks", ClipAsk::Remind(item.id)));
        }
        buttons.push(("isle-close-symbolic", ClipAsk::Remove(item.id)));
        let size = cx.px(ACTION_ICON + 2.0 * ACTION_PADDING);
        let mut x = inner.right() - cx.px(ACTIONS_PADDING) - size;
        let y = inner.y + cx.px(ACTIONS_PADDING);
        let cx = faded(cx, opacity);
        for (icon, ask) in buttons.into_iter().rev() {
            let rect = Rect::new(x, y, size, size);
            if opacity > 0.0 {
                let fill = cx.hover_fill(rect, |lit| match (cx.glass, lit) {
                    (true, false) => cx.white(0.2),
                    (true, true) => cx.white(0.28),
                    (false, false) => cx.rgba(
                        [
                            0x3a as f64 / 255.0,
                            0x3a as f64 / 255.0,
                            0x3c as f64 / 255.0,
                        ],
                        1.0,
                    ),
                    (false, true) => cx.rgba(
                        [
                            0x4a as f64 / 255.0,
                            0x4a as f64 / 255.0,
                            0x4c as f64 / 255.0,
                        ],
                        1.0,
                    ),
                });
                cx.pill(rect, size / 2.0, fill);
                let glyph = cx.px(ACTION_ICON);
                let (mx, my) = rect.middle();
                cx.icon(icon, mx - glyph / 2.0, my - glyph / 2.0, glyph, 1.0);
            }
            if view.contains(rect.x, rect.y)
                && view.contains(rect.right() - 0.5, rect.bottom() - 0.5)
            {
                cx.target(rect, Action::Shelf(super::Ask::Clip(ask)));
            }
            x -= size + cx.px(ACTIONS_SPACING);
        }
    }

    /// "Copied" (or another word) over the card, for a moment, then fading.
    fn draw_flash(&self, cx: &Cx, inner: Rect, id: u64) {
        let Some((_, icon, word, at)) = self.flash.filter(|(flashed, ..)| *flashed == id) else {
            return;
        };
        let gone = cx.now.saturating_duration_since(at);
        let opacity = if gone < FEEDBACK_IN {
            ease_out(gone.as_secs_f64() / FEEDBACK_IN.as_secs_f64())
        } else if gone < FEEDBACK {
            1.0
        } else {
            1.0 - ease_out((gone - FEEDBACK).as_secs_f64() / FEEDBACK_FADE.as_secs_f64())
        };
        if opacity <= 0.0 {
            return;
        }
        let cx = faded(cx, opacity);
        let back = if cx.glass {
            cx.rgba([20.0 / 255.0, 20.0 / 255.0, 26.0 / 255.0], 0.9)
        } else {
            cx.rgba([28.0 / 255.0, 28.0 / 255.0, 30.0 / 255.0], 0.95)
        };
        cx.pill(inner, cx.px(CARD_RADIUS), back);
        let size = cx.px(FEEDBACK_ICON);
        let label = self
            .words
            .line(&cx, word, 12.0, 700, inner.w - cx.px(8.0), Cut::End);
        let height = size + label.as_ref().map_or(0.0, |l| cx.px(4.0) + l.height);
        let (mx, my) = inner.middle();
        let top = my - height / 2.0;
        cx.icon(icon, mx - size / 2.0, top, size, 1.0);
        if let Some(label) = label {
            let _ = label.draw(
                cx.context,
                mx - label.width / 2.0,
                top + size + cx.px(4.0),
                cx.white(1.0),
            );
        }
    }
}

/// A round button's grey, or its frosted fill on glass (`.isle-button-round`, `.isle-pill-small`), lighter under the
/// pointer.
fn button_fill(cx: &Cx, rect: Rect, enabled: bool) -> D2D1_COLOR_F {
    cx.hover_fill(rect, |hover| match (cx.glass, hover && enabled) {
        (true, false) => cx.white(0.14),
        (true, true) => cx.white(0.2),
        (false, false) => cx.rgba([0.173, 0.173, 0.18], 1.0),
        (false, true) => cx.rgba([0.227, 0.227, 0.235], 1.0),
    })
}

/// `bitmap` covering `rect`, its corners `radius`, cut to its middle.
fn cover(
    cx: &Cx,
    bitmap: &windows::Win32::Graphics::Direct2D::ID2D1Bitmap1,
    rect: Rect,
    radius: f64,
) -> windows::core::Result<()> {
    use windows::Win32::Graphics::Direct2D::{
        D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BRUSH_PROPERTIES,
        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_ROUNDED_RECT,
    };
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return Ok(());
    }
    unsafe {
        let pixels = bitmap.GetPixelSize();
        let (w, h) = (
            f64::from(pixels.width.max(1)),
            f64::from(pixels.height.max(1)),
        );
        let k = (rect.w / w).max(rect.h / h);
        let (dx, dy) = (
            rect.x - (w * k - rect.w) / 2.0,
            rect.y - (h * k - rect.h) / 2.0,
        );
        let brush = cx.context.CreateBitmapBrush(
            bitmap,
            Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
            }),
            Some(&D2D1_BRUSH_PROPERTIES {
                opacity: cx.alpha as f32,
                transform: Matrix3x2 {
                    m11: k as f32,
                    m12: 0.0,
                    m21: 0.0,
                    m22: k as f32,
                    m31: dx as f32,
                    m32: dy as f32,
                },
            }),
        )?;
        cx.context.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.x as f32,
                    top: rect.y as f32,
                    right: rect.right() as f32,
                    bottom: rect.bottom() as f32,
                },
                radiusX: radius as f32,
                radiusY: radius as f32,
            },
            &brush,
        );
    }
    Ok(())
}

/// Fades what follows out over FADE px at the strip's ends with more beyond them; whether a layer was pushed (popped
/// by the caller).
fn fade_layer(cx: &Cx, view: Rect, left: bool, right: bool) -> bool {
    if !left && !right {
        return false;
    }
    let edge = (cx.px(FADE) / view.w.max(1.0)) as f32;
    let alpha = |a: f32| D2D1_COLOR_F {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a,
    };
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: alpha(if left { 0.0 } else { 1.0 }),
        },
        D2D1_GRADIENT_STOP {
            position: edge.min(0.5),
            color: alpha(1.0),
        },
        D2D1_GRADIENT_STOP {
            position: (1.0 - edge).max(0.5),
            color: alpha(1.0),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: alpha(if right { 0.0 } else { 1.0 }),
        },
    ];
    unsafe {
        let Ok(target) = cx.context.cast::<ID2D1RenderTarget>() else {
            return false;
        };
        let Ok(collection) =
            target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        else {
            return false;
        };
        let Ok(brush) = cx.context.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    x: view.x as f32,
                    y: 0.0,
                },
                endPoint: Vector2 {
                    x: view.right() as f32,
                    y: 0.0,
                },
            },
            None,
            &collection,
        ) else {
            return false;
        };
        let Ok(brush) = brush.cast::<ID2D1Brush>() else {
            return false;
        };
        let mut parameters = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F {
                left: -1e6,
                top: -1e6,
                right: 1e6,
                bottom: 1e6,
            },
            geometricMask: std::mem::ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(Some(brush)),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        cx.context.PushLayer(&parameters, None);
        // Direct2D holds its own references while the layer is pushed: these are let go, or each frame would
        // keep one more alive.
        std::mem::ManuallyDrop::drop(&mut parameters.geometricMask);
        std::mem::ManuallyDrop::drop(&mut parameters.opacityBrush);
    }
    true
}

/// Where `a` and `b` overlap (nothing, if they don't).
fn meet(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect::new(
        x,
        y,
        (a.right().min(b.right()) - x).max(0.0),
        (a.bottom().min(b.bottom()) - y).max(0.0),
    )
}
