// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use isle_core::todo::{TodoItem, TodoList};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, ID2D1Brush, ID2D1RenderTarget,
};
use windows::core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use super::{Action, Cx, Rect};
use crate::look::ORANGE;
use crate::win::field::{Field, FieldLook};
use crate::win::paint;
use crate::win::text::Style;

/// The room above the page's content (`.isle-page`'s padding-top).
const PAGE_TOP: f64 = 6.0;
/// The header (`.isle-reminders-header`): 25 px tall, 8 px between its parts, the count 2 px in from them
/// (`.isle-reminders-count`'s padding-right).
const HEADER: f64 = 25.0;
const HEADER_SPACING: f64 = 8.0;
const COUNT_PADDING: f64 = 2.0;
/// The add button (`.isle-button-round.isle-button-small`): a 13 px icon with 6 px round it, its middle under the
/// header's gear (widgets.js's `underGear`: the gear's icon, GEAR_ICON, ends on the page's edge).
const ADD_ICON: f64 = 13.0;
const ADD_PADDING: f64 = 6.0;
const GEAR_ICON: f64 = 15.0;
/// A row (`.isle-reminder`): at least 24 px tall, its ring 10 px from its title.
const ROW: f64 = 24.0;
const ROW_SPACING: f64 = 10.0;
/// The ring (`.isle-reminder-check`): 10 px inside 2.5 px of padding and a 1.5 px border, 18 across, 3 px down a
/// reminder's row (by its title's first line) and in the middle of the new one's; its dot the 10 px inside.
const RING: f64 = 18.0;
const RING_BORDER: f64 = 1.5;
const RING_TOP: f64 = 3.0;
const DOT: f64 = 10.0;
/// The title (`.isle-reminder-title-box`): 3 px above and below it; 8 px from it to × (`.isle-reminder-content`),
/// a 9 px icon with 3 px round it (`.isle-reminder-remove`), and 6 px past × to the row's end.
const TITLE_PADDING: f64 = 3.0;
const CONTENT_SPACING: f64 = 8.0;
const REMOVE_ICON: f64 = 9.0;
const REMOVE_PADDING: f64 = 3.0;
const CONTENT_END: f64 = 6.0;
/// The hairline under a title (`.isle-reminder-line`) and the strike through a ticked one
/// (`.isle-reminder-strike`).
const LINE: f64 = 1.0;
const STRIKE: f64 = 1.5;
/// "No reminders" sits this much lower than the middle (`.isle-reminders-empty`'s padding-top).
const EMPTY_TOP: f64 = 22.0;
/// The list fades out over this much at an edge that scrolls on (`.isle-reminder-scroll`'s -st-vfade-offset).
const FADE: f64 = 14.0;
/// tasks.js's times (ms): the dot pops into the ring (TICK_MS), the strike is drawn (STRIKE_MS), a ticked one lingers
/// (LINGER_MS) then folds away (LEAVE_MS), a new one opens (ARRIVE_MS); × fades in and out (120).
const TICK_MS: f64 = 200.0;
const STRIKE_MS: f64 = 180.0;
const LINGER_MS: f64 = 900.0;
const LEAVE_MS: f64 = 260.0;
const ARRIVE_MS: f64 = 220.0;
const REVEAL_MS: f64 = 200.0;
const RING_FADE_MS: f64 = 160.0;
const TITLE_FADE_MS: f64 = 200.0;
/// The longest title a field takes: as long as a to-do's may be (isled refuses a longer one).
const MAX_LENGTH: usize = crate::reminders::MAX_TITLE;
/// On glass the title, the count and a ticked ring are white, not orange: what is behind has colours of its own.
const GLASS_ORANGE: [f64; 3] = [1.0; 3];

/// The page's fields: the one adding a reminder, and the one a title becomes while renamed.
pub const NEW: u8 = 0;
pub const RENAME: u8 = 1;

/// What a click on the page asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// A field (NEW, RENAME), pressed into: `win::field` puts the caret there.
    Field(u8),
    /// +: into the new reminder's field, scrolled into view.
    New,
    /// A reminder's ring, on the page or on Home's card: ticked off, or (while it lingers) back on.
    Tick(u64),
    /// A reminder's title: renamed in place.
    Rename(u64),
    /// A reminder's ×.
    Remove(u64),
}

/// The parts a tick moves: the dot, the strike, the ring's colour, the title's, and how long each takes.
const DOT_PART: usize = 0;
const STRIKE_PART: usize = 1;
const RING_PART: usize = 2;
const TITLE_PART: usize = 3;
const PART_MS: [f64; 4] = [TICK_MS, STRIKE_MS, RING_FADE_MS, TITLE_FADE_MS];

/// The colour of a ticked ring on this look: orange on black, white on glass.
pub fn orange(glass: bool) -> [f64; 3] {
    if glass { GLASS_ORANGE } else { ORANGE }
}

/// A ticked reminder as the Home card draws it: each part of its tick (0 unticked, 1 ticked) and how far it has
/// folded away (0 while it lingers, 1 gone).
#[derive(Debug, Clone, Copy, Default)]
pub struct Ticked {
    pub dot: f64,
    pub strike: f64,
    pub ring: f64,
    pub title: f64,
    pub folded: f64,
}

/// A ring ticked (`on`) or unticked, when, and where each part was then (0 unticked, 1 ticked).
#[derive(Debug, Clone, Copy)]
struct Tick {
    id: u64,
    on: bool,
    at: Instant,
    from: [f64; 4],
}

impl Tick {
    fn ms(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.at).as_secs_f64() * 1000.0
    }

    /// Part `part` now: the dot pops past 1 a little as it comes (EASE_OUT_BACK), the rest ease out.
    fn part(&self, part: usize, now: Instant) -> f64 {
        let p = (self.ms(now) / PART_MS[part]).clamp(0.0, 1.0);
        let from = self.from[part];
        if self.on {
            let eased = if part == DOT_PART {
                ease_out_back(p)
            } else {
                ease_out_quad(p)
            };
            from + (1.0 - from) * eased
        } else {
            from * (1.0 - ease_out_quad(p))
        }
    }

    /// Lingered long enough: folding away, too late to undo.
    fn folding(&self, now: Instant) -> bool {
        self.on && self.ms(now) >= LINGER_MS
    }

    /// How far it has folded away: 0 while it lingers, 1 once gone.
    fn folded(&self, now: Instant) -> f64 {
        if !self.on {
            return 0.0;
        }
        ease_out_quad(((self.ms(now) - LINGER_MS) / LEAVE_MS).clamp(0.0, 1.0))
    }
}

/// A row laid out: its reminder (none for the new one's), its title's height, its whole height and as it opens or
/// folds.
struct Row<'a> {
    item: Option<&'a TodoItem>,
    /// Deleted: still drawn as it folds away, nothing on it clickable.
    deleted: bool,
    text: f64,
    natural: f64,
    height: f64,
    opacity: f64,
}

pub struct RemindersPage {
    /// Those still to do, oldest first, and the words when there are none.
    items: Vec<TodoItem>,
    empty: &'static str,
    ticks: Vec<Tick>,
    /// Those added while the page is on screen, opening, and since when.
    arrivals: Vec<(u64, Instant)>,
    /// Those deleted, folding away from where they stood as a ticked one does, and since when.
    deleted: Vec<(usize, TodoItem, Instant)>,
    pub new: Field,
    /// Why Enter added nothing from `new` (the list full), said under it until there is room or it is cleared.
    pub refused: Option<&'static str>,
    pub rename: Option<(u64, Field)>,
    /// Whether the page is on screen (one added then opens in; on first showing, all are there).
    showing: bool,
    /// The reminder whose row the pointer is on.
    hovered: Option<u64>,
    /// How far the list is scrolled (pixels), and easing to the new row from where it was, since when.
    scroll: Cell<f64>,
    reveal: Cell<Option<(f64, Instant)>>,
    /// As last drawn: each reminder's row (for the pointer), the list's box and how far it scrolls at most.
    rows: RefCell<Vec<(u64, Rect)>>,
    list: Cell<Option<(Rect, f64)>>,
    /// Each reminder's title height as laid out, measured once rather than on every frame however long the list
    /// is: by its id, with the title it had, at the width, scale and size it was laid out at.
    heights: RefCell<Heights>,
}

#[derive(Default)]
struct Heights {
    laid: (u64, u64),
    of: HashMap<u64, (String, f64)>,
}

impl Default for RemindersPage {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            empty: "No reminders \u{00b7} add one with +",
            ticks: Vec::new(),
            arrivals: Vec::new(),
            deleted: Vec::new(),
            new: Field::new("New reminder", MAX_LENGTH),
            refused: None,
            rename: None,
            showing: false,
            hovered: None,
            scroll: Cell::new(0.0),
            reveal: Cell::new(None),
            rows: RefCell::default(),
            list: Cell::new(None),
            heights: RefCell::default(),
        }
    }
}

impl RemindersPage {
    /// Whether its tab shows: always, as GNOME's (the list is Isle's own).
    pub fn available(&self) -> bool {
        true
    }

    /// Whether its tab has the dot: never, as GNOME's.
    pub fn news(&self) -> bool {
        false
    }

    /// How reminder `id`'s tick stands at `now`, the same on the Home card as on the page; none while unticked.
    pub fn ticked(&self, id: u64, now: Instant) -> Option<Ticked> {
        let tick = self.ticks.iter().find(|tick| tick.id == id)?;
        Some(Ticked {
            dot: tick.part(DOT_PART, now),
            strike: tick.part(STRIKE_PART, now),
            ring: tick.part(RING_PART, now),
            title: tick.part(TITLE_PART, now),
            folded: tick.folded(now),
        })
    }

    /// Those still to do, oldest first.
    pub fn open_items(&self) -> &[TodoItem] {
        &self.items
    }

    /// Whether what it shows moves with the seconds while it is open.
    pub fn ticks(&self) -> bool {
        false
    }

    /// The list as kept: its open reminders shown; one new since, opening in while the page is on screen.
    pub fn set_list(&mut self, list: &TodoList) {
        let open = crate::reminders::open(list);
        let now = Instant::now();
        let has = |id: u64| open.iter().any(|item| item.id == id);
        if self.showing {
            for item in &open {
                if !self.items.iter().any(|i| i.id == item.id) {
                    self.arrivals.push((item.id, now));
                }
            }
        }
        self.deleted
            .retain(|(_, item, at)| !has(item.id) && since(*at, now) < LEAVE_MS);
        let folding = |id: u64| self.deleted.iter().any(|(_, item, _)| item.id == id);
        self.ticks.retain(|tick| has(tick.id) || folding(tick.id));
        self.arrivals
            .retain(|(id, at)| has(*id) && since(*at, now) < ARRIVE_MS);
        if self.rename.as_ref().is_some_and(|(id, _)| !has(*id)) {
            self.rename = None;
        }
        self.heights
            .borrow_mut()
            .of
            .retain(|id, _| open.iter().any(|item| item.id == *id));
        self.items = open;
        self.empty = crate::reminders::empty_words(list);
        self.refused = self.refused.and(crate::reminders::add_refused(list));
    }

    /// Reminder `id` is deleted (`set_list` takes it off the list): its row folds away from where it is.
    pub fn fold_away(&mut self, id: u64) {
        if let Some(place) = self.items.iter().position(|item| item.id == id) {
            let item = self.items[place].clone();
            self.deleted.push((place, item, Instant::now()));
        }
    }

    /// The page came on screen.
    pub fn shown(&mut self) {
        self.showing = true;
    }

    /// The page went: those ticked are done now, the new reminder's field empty, nothing left moving (tasks.js's
    /// `onDeactivate`). The ones ticked.
    pub fn leave(&mut self) -> Vec<u64> {
        let done = self
            .ticks
            .iter()
            .filter(|tick| tick.on)
            .map(|tick| tick.id)
            .collect();
        self.ticks.clear();
        self.arrivals.clear();
        self.deleted.clear();
        self.reveal.set(None);
        self.hovered = None;
        self.rows.borrow_mut().clear();
        self.new.edit.clear();
        self.rename = None;
        self.showing = false;
        done
    }

    pub fn field_mut(&mut self, which: u8) -> Option<&mut Field> {
        match which {
            NEW => Some(&mut self.new),
            RENAME => self.rename.as_mut().map(|(_, field)| field),
            _ => None,
        }
    }

    /// A tap on a ring: ticked, or back on while it lingers; nothing once it folds away. Whether it changed.
    pub fn tick(&mut self, id: u64) -> bool {
        if !self.items.iter().any(|item| item.id == id) {
            return false;
        }
        let now = Instant::now();
        let at = self.ticks.iter().position(|tick| tick.id == id);
        let (on, from) = match at.map(|at| self.ticks[at]) {
            Some(tick) if tick.folding(now) => return false,
            Some(tick) => (
                !tick.on,
                std::array::from_fn(|part| tick.part(part, now).clamp(0.0, 1.0)),
            ),
            None => (true, [0.0; 4]),
        };
        if let Some(at) = at {
            self.ticks.remove(at);
        }
        self.ticks.push(Tick {
            id,
            on,
            at: now,
            from,
        });
        true
    }

    /// Those ticked that have lingered and folded away, to be done now; those unticked, settled, forgotten.
    pub fn folded_away(&mut self) -> Vec<u64> {
        let now = Instant::now();
        let gone: Vec<u64> = self
            .ticks
            .iter()
            .filter(|tick| tick.on && tick.ms(now) >= LINGER_MS + LEAVE_MS)
            .map(|tick| tick.id)
            .collect();
        self.ticks
            .retain(|tick| !gone.contains(&tick.id) && (tick.on || tick.ms(now) < TICK_MS));
        gone
    }

    /// How long until the next ticked one starts folding away or is gone.
    pub fn next_moment(&self) -> Option<Duration> {
        let now = Instant::now();
        self.ticks
            .iter()
            .filter(|tick| tick.on)
            .map(|tick| {
                let ms = tick.ms(now);
                if ms < LINGER_MS {
                    LINGER_MS - ms
                } else {
                    (LINGER_MS + LEAVE_MS - ms).max(0.0)
                }
            })
            .min_by(f64::total_cmp)
            .map(|ms| Duration::from_secs_f64(ms / 1000.0))
    }

    /// Renaming `id`: its title becomes a field holding it, all selected. One at a time, and not once ticked.
    pub fn start_rename(&mut self, id: u64) -> bool {
        if self.rename.is_some() || self.ticks.iter().any(|tick| tick.id == id && tick.on) {
            return false;
        }
        let Some(item) = self.items.iter().find(|item| item.id == id) else {
            return false;
        };
        let mut field = Field::new("", MAX_LENGTH);
        field.edit.set_text(&item.title);
        field.edit.select_all();
        self.rename = Some((id, field));
        true
    }

    /// Eases the list down to the new reminder's row.
    pub fn reveal_new(&self) {
        self.reveal.set(Some((self.scroll.get(), Instant::now())));
    }

    /// The wheel over the list: a notch scrolls it as far as GNOME's lists go (St's `page_size^(2/3)`). Whether
    /// it moved.
    pub fn wheel(&mut self, delta: i32, x: f64, y: f64) -> bool {
        let Some((list, max)) = self.list.get() else {
            return false;
        };
        if !list.contains(x, y) || max <= 0.0 {
            return false;
        }
        self.reveal.set(None);
        let before = self.scroll.get();
        let after = (before - f64::from(delta) / 120.0 * list.h.powf(2.0 / 3.0)).clamp(0.0, max);
        self.scroll.set(after);
        (after - before).abs() > 0.01
    }

    /// The pointer moved (or left): whether it is on another reminder's row now (its × fades in, the last one's
    /// out).
    pub fn hover_moved(&mut self, at: Option<(f64, f64)>) -> bool {
        let row = at.and_then(|(x, y)| {
            self.rows
                .borrow()
                .iter()
                .find(|(_, rect)| rect.contains(x, y))
                .map(|(id, _)| *id)
        });
        std::mem::replace(&mut self.hovered, row) != row
    }

    /// Whether something on it moves of its own just now (a ring ticked, a row opening or folding, the list
    /// easing): drawn each frame meanwhile.
    pub fn animating(&self, now: Instant) -> bool {
        self.arrivals
            .iter()
            .any(|(_, at)| since(*at, now) < ARRIVE_MS)
            || self.ticks.iter().any(|tick| {
                let ms = tick.ms(now);
                ms < TICK_MS || (tick.on && (LINGER_MS..LINGER_MS + LEAVE_MS).contains(&ms))
            })
            || self
                .deleted
                .iter()
                .any(|(.., at)| since(*at, now) < LEAVE_MS)
            || self
                .reveal
                .get()
                .is_some_and(|(_, at)| since(at, now) < REVEAL_MS)
    }

    pub fn draw(&self, cx: &Cx, area: Rect) {
        let header = Rect::new(area.x, area.y + cx.px(PAGE_TOP), area.w, cx.px(HEADER));
        self.draw_header(cx, header);
        let list = Rect::new(
            area.x,
            header.bottom(),
            area.w,
            (area.bottom() - header.bottom()).max(0.0),
        );
        let rows = self.layout(cx, list.w);
        let total: f64 = rows.iter().map(|row| row.height).sum();
        let max = (total - list.h).max(0.0);
        let scroll = match self.reveal.get() {
            Some((from, at)) => {
                let p = since(at, cx.now) / REVEAL_MS;
                if p >= 1.0 {
                    self.reveal.set(None);
                    max
                } else {
                    from + (max - from) * ease_out_quad(p)
                }
            }
            None => self.scroll.get(),
        }
        .clamp(0.0, max);
        self.scroll.set(scroll);
        self.list.set(cx.live.then_some((list, max)));
        let mut boxes = Vec::new();
        faded(cx, list, scroll > 0.5, scroll < max - 0.5, || {
            let mut y = list.y - scroll;
            for row in &rows {
                if y + row.height > list.y && y < list.bottom() {
                    self.draw_row(cx, row, list, y, &mut boxes);
                }
                y += row.height;
            }
        });
        *self.rows.borrow_mut() = if cx.live { boxes } else { Vec::new() };
        // Once the last one deleted has folded away.
        if self.items.is_empty()
            && rows.len() == 1
            && let Some(words) = cx.line(self.empty, Style::RemindersEmpty)
        {
            let room = cx.px(EMPTY_TOP) + words.height;
            let _ = words.draw(
                cx.context,
                list.x + (list.w - words.width) / 2.0,
                list.y + (list.h - room) / 2.0 + cx.px(EMPTY_TOP),
                cx.white(if cx.glass { 0.7 } else { 0.55 }),
            );
        }
    }

    /// "Reminders" at the left, the count of those open and + at the right.
    fn draw_header(&self, cx: &Cx, header: Rect) {
        let orange = if cx.glass { GLASS_ORANGE } else { ORANGE };
        let (_, middle) = header.middle();
        if let Some(title) = cx.line("Reminders", Style::RemindersTitle) {
            let _ = title.draw(
                cx.context,
                header.x,
                middle - title.height / 2.0,
                cx.rgba(orange, 1.0),
            );
        }
        let size = cx.px(ADD_ICON + 2.0 * ADD_PADDING);
        let hang = ((size - cx.px(GEAR_ICON)) / 2.0).max(0.0);
        let add = Rect::new(
            header.right() - size + hang,
            middle - size / 2.0,
            size,
            size,
        );
        cx.round_button(
            add,
            "isle-plus-symbolic",
            ADD_ICON,
            Action::Reminders(Ask::New),
        );
        if let Some(count) = cx.line(&self.items.len().to_string(), Style::RemindersCount) {
            let right = header.right() - size - cx.px(HEADER_SPACING + COUNT_PADDING);
            let _ = count.draw(
                cx.context,
                right - count.width,
                middle - count.height / 2.0,
                cx.rgba(orange, 1.0),
            );
        }
    }

    /// The rows at the list's `width`: each reminder's (as tall as its title wraps), then the new one's.
    fn layout(&self, cx: &Cx, width: f64) -> Vec<Row<'_>> {
        let now = cx.now;
        let title_width = self.title_width(cx, width);
        let line = cx
            .line("", Style::ReminderTitle)
            .map(|t| t.height)
            .unwrap_or(cx.px(16.0));
        let least = cx.px(ROW).max(cx.px(RING_TOP + RING));
        let mut heights = self.heights.borrow_mut();
        let laid = (
            title_width.round() as u64,
            (cx.scale * 1000.0).round() as u64,
        );
        if heights.laid != laid {
            heights.laid = laid;
            heights.of.clear();
        }
        // Each, and how far it has folded away since it was deleted.
        let mut shown: Vec<(&TodoItem, f64)> = self.items.iter().map(|item| (item, 0.0)).collect();
        // The last one first: each place is from the list as the ones before it had left it.
        for (place, item, at) in self.deleted.iter().rev() {
            let folded = ease_out_quad((since(*at, now) / LEAVE_MS).min(1.0));
            if folded < 1.0 && !cx.still() {
                shown.insert((*place).min(shown.len()), (item, folded));
            }
        }
        let mut rows = Vec::with_capacity(shown.len() + 1);
        for (item, folded) in shown {
            let renamed = self.rename.as_ref().is_some_and(|(id, _)| *id == item.id);
            let text = if renamed {
                line
            } else {
                match heights.of.get(&item.id) {
                    Some((title, height)) if *title == item.title => *height,
                    _ => {
                        let height = cx
                            .texts
                            .wrapped(cx.graphics, &item.title, Style::ReminderTitle, title_width)
                            .map_or(line, |t| t.height);
                        heights.of.insert(item.id, (item.title.clone(), height));
                        height
                    }
                }
            };
            let content =
                (text + cx.px(2.0 * TITLE_PADDING)).max(cx.px(REMOVE_ICON + 2.0 * REMOVE_PADDING));
            let natural = least.max(content + cx.px(LINE));
            let (mut factor, mut opacity) = (1.0 - folded, 1.0 - folded);
            let arrival = self.arrivals.iter().find(|(id, _)| *id == item.id);
            if let Some((_, at)) = arrival.filter(|_| !cx.still()) {
                let opened = ease_out_quad((since(*at, now) / ARRIVE_MS).clamp(0.0, 1.0));
                factor *= opened;
                opacity *= opened;
            }
            if let Some(tick) = self.ticks.iter().find(|tick| tick.id == item.id) {
                let folded = tick.folded(now);
                factor *= 1.0 - folded;
                opacity *= 1.0 - folded;
            }
            rows.push(Row {
                item: Some(item),
                deleted: folded > 0.0,
                text,
                natural,
                height: natural * factor,
                opacity,
            });
        }
        // The new one's field, and under it why Enter added nothing.
        let note = self
            .refused
            .and_then(|words| cx.line(words, Style::Hint))
            .map_or(0.0, |words| words.height);
        let natural = cx.px(ROW).max(line) + note;
        rows.push(Row {
            item: None,
            deleted: false,
            text: line,
            natural,
            height: natural,
            opacity: 1.0,
        });
        rows
    }

    /// A title's room: the row less its ring and the gap after it, the gap to ×, × and the end.
    fn title_width(&self, cx: &Cx, width: f64) -> f64 {
        (width
            - cx.px(RING
                + ROW_SPACING
                + CONTENT_SPACING
                + REMOVE_ICON
                + 2.0 * REMOVE_PADDING
                + CONTENT_END))
        .max(1.0)
    }

    /// One row at `y`, within the list, faded and cut as it opens or folds; its box noted in `boxes`.
    fn draw_row(&self, cx: &Cx, row: &Row, list: Rect, y: f64, boxes: &mut Vec<(u64, Rect)>) {
        let cx = &Cx {
            alpha: cx.alpha * row.opacity,
            live: cx.live && !row.deleted,
            ..*cx
        };
        let ring = Rect::new(list.x, y + cx.px(RING_TOP), cx.px(RING), cx.px(RING));
        let title_x = list.x + cx.px(RING + ROW_SPACING);
        let look = FieldLook::reminder(cx.glass, Style::ReminderTitle);
        let Some(item) = row.item else {
            // The new reminder's row: a faint ring and the field, as tall as the row less the note under it.
            let note = self.refused.and_then(|words| cx.line(words, Style::Hint));
            let tall = row.natural - note.as_ref().map_or(0.0, |words| words.height);
            let ring = Rect::new(
                list.x,
                y + (tall - cx.px(RING)) / 2.0,
                cx.px(RING),
                cx.px(RING),
            );
            draw_ring(
                cx,
                ring,
                ([1.0; 3], if cx.glass { 0.22 } else { 0.14 }),
                0.0,
            );
            let field = Rect::new(
                title_x,
                y,
                list.right() - cx.px(CONTENT_END) - title_x,
                tall,
            );
            self.new.draw(cx, field, &look);
            target_in(cx, field, list, Action::Reminders(Ask::Field(NEW)));
            if let Some(words) = note {
                let _ = words.draw(
                    cx.context,
                    title_x,
                    field.bottom(),
                    cx.white(if cx.glass { 0.7 } else { 0.55 }),
                );
            }
            return;
        };
        let whole = Rect::new(list.x, y, list.w, row.height);
        boxes.push((item.id, clip_rect(whole, list)));
        cut(cx, whole, row.height < row.natural, || {
            let tick = self.ticks.iter().find(|tick| tick.id == item.id);
            let part = |part: usize| tick.map(|t| t.part(part, cx.now)).unwrap_or(0.0);
            // The ring: brighter under the pointer (its border eased over 160 ms, `.isle-reminder-check`), orange
            // once ticked, its dot popping in.
            let lit = cx.hover(ring, super::HOVER_RING);
            let (rest, under) = if cx.glass { (0.46, 0.7) } else { (0.32, 0.6) };
            let border = rest + (under - rest) * lit;
            cx.pressed(ring, ring.w, || {
                draw_ring(
                    cx,
                    ring,
                    mix(([1.0; 3], border), (orange(cx.glass), 1.0), part(RING_PART)),
                    part(DOT_PART),
                );
            });
            target_in(cx, ring, list, Action::Reminders(Ask::Tick(item.id)));
            // The title, in the middle of the row above its hairline.
            let content = row.natural - cx.px(LINE);
            let box_height = row.text + cx.px(2.0 * TITLE_PADDING);
            let box_y = y + (content - box_height) / 2.0;
            let width = self.title_width(cx, list.w);
            let words = Rect::new(title_x, box_y + cx.px(TITLE_PADDING), width, row.text);
            match &self.rename {
                Some((id, field)) if *id == item.id => {
                    field.draw(cx, words, &look);
                    target_in(cx, words, list, Action::Reminders(Ask::Field(RENAME)));
                }
                // Laid out only for the rows on screen.
                _ => {
                    if let Ok(title) =
                        cx.texts
                            .wrapped(cx.graphics, &item.title, Style::ReminderTitle, width)
                    {
                        let done = if cx.glass { 0.58 } else { 0.38 };
                        let (rgb, opacity) =
                            mix(([1.0; 3], 1.0), ([1.0; 3], done), part(TITLE_PART));
                        let _ = title.draw(cx.context, words.x, words.y, cx.rgba(rgb, opacity));
                        // Struck from the left, as wide as the words (or the box, cut short).
                        let strike = part(STRIKE_PART);
                        if strike > 0.001 {
                            cx.pill(
                                Rect::new(
                                    title_x,
                                    box_y + box_height / 2.0 - cx.px(STRIKE) / 2.0,
                                    title.width.min(width) * strike.min(1.0),
                                    cx.px(STRIKE),
                                ),
                                0.0,
                                cx.white(if cx.glass { 0.6 } else { 0.45 }),
                            );
                        }
                    }
                    target_in(cx, words, list, Action::Reminders(Ask::Rename(item.id)));
                }
            }
            // ×, shown while the pointer is on the row; there to be clicked all the same, as GNOME's.
            let size = cx.px(REMOVE_ICON + 2.0 * REMOVE_PADDING);
            let remove = Rect::new(
                list.right() - cx.px(CONTENT_END) - size,
                y + (content - size) / 2.0,
                size,
                size,
            );
            let shown = cx.light(
                (-9, item.id as i64, 0, 0),
                cx.hovered(clip_rect(whole, list)),
                super::HOVER,
                crate::motion::Curve::OutQuad,
            );
            if shown > 0.0 {
                let dim = Cx {
                    alpha: cx.alpha * shown,
                    ..*cx
                };
                let lit = cx.hover(remove, super::HOVER);
                if lit > 0.0 {
                    dim.pill(
                        remove,
                        size / 2.0,
                        dim.white(if cx.glass { 0.16 } else { 0.1 } * lit),
                    );
                }
                let rest = if cx.glass { 0.67 } else { 0.5 };
                let ink = rest + (1.0 - rest) * lit;
                dim.button_icon(remove, "isle-close-symbolic", cx.px(REMOVE_ICON), ink);
            }
            target_in(cx, remove, list, Action::Reminders(Ask::Remove(item.id)));
            // The hairline, from the title to the row's end.
            cx.pill(
                Rect::new(
                    title_x,
                    y + row.natural - cx.px(LINE),
                    list.right() - title_x,
                    cx.px(LINE),
                ),
                0.0,
                cx.white(if cx.glass { 0.16 } else { 0.1 }),
            );
        });
    }
}

/// Milliseconds from `at` to `now`.
fn since(at: Instant, now: Instant) -> f64 {
    now.saturating_duration_since(at).as_secs_f64() * 1000.0
}

/// Clutter's EASE_OUT_QUAD and EASE_OUT_BACK.
fn ease_out_quad(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * (2.0 - t)
}

fn ease_out_back(t: f64) -> f64 {
    let s = 1.70158;
    let p = t.clamp(0.0, 1.0) - 1.0;
    p * p * ((s + 1.0) * p + s) + 1.0
}

/// `a` (a colour and its opacity) `t` of the way to `b`.
fn mix(a: ([f64; 3], f64), b: ([f64; 3], f64), t: f64) -> ([f64; 3], f64) {
    let t = t.clamp(0.0, 1.0);
    (
        std::array::from_fn(|i| a.0[i] + (b.0[i] - a.0[i]) * t),
        a.1 + (b.1 - a.1) * t,
    )
}

/// The ring in `rect`, its border in `color`, its orange dot at `dot` of its size.
fn draw_ring(cx: &Cx, rect: Rect, (rgb, opacity): ([f64; 3], f64), dot: f64) {
    let (x, y) = rect.middle();
    let line = cx.px(RING_BORDER);
    let _ = paint::ring(
        cx.context,
        x,
        y,
        rect.w / 2.0 - line / 2.0,
        line,
        0.0,
        cx.rgba(rgb, 0.0),
        cx.rgba(rgb, opacity),
    );
    if dot > 0.001 {
        let _ = paint::circle(
            cx.context,
            x,
            y,
            cx.px(DOT) / 2.0 * dot,
            cx.rgba(orange(cx.glass), 1.0),
        );
    }
}

/// `rect` within `bounds`.
fn clip_rect(rect: Rect, bounds: Rect) -> Rect {
    let x = rect.x.max(bounds.x);
    let y = rect.y.max(bounds.y);
    Rect::new(
        x,
        y,
        (rect.right().min(bounds.right()) - x).max(0.0),
        (rect.bottom().min(bounds.bottom()) - y).max(0.0),
    )
}

/// `rect` clickable for `action`, as much of it as shows in the list.
fn target_in(cx: &Cx, rect: Rect, list: Rect, action: Action) {
    let shown = clip_rect(rect, list);
    if shown.w > 0.0 && shown.h > 0.0 {
        cx.target(shown, action);
    }
}

/// Draws `draw` cut to `rect` when `cut` (a row opening or folding: its parts keep their places, cut below).
fn cut(cx: &Cx, rect: Rect, cut: bool, draw: impl FnOnce()) {
    if !cut {
        draw();
        return;
    }
    unsafe {
        cx.context.PushAxisAlignedClip(
            &D2D_RECT_F {
                left: rect.x as f32,
                top: rect.y as f32,
                right: rect.right() as f32,
                bottom: rect.bottom() as f32,
            },
            D2D1_ANTIALIAS_MODE_ALIASED,
        );
        draw();
        cx.context.PopAxisAlignedClip();
    }
}

/// Draws `draw` within the list, fading out over FADE at the top when it is scrolled down and at the bottom when
/// there is more below (St's fade effect).
fn faded(cx: &Cx, list: Rect, top: bool, bottom: bool, draw: impl FnOnce()) {
    let brush = (top || bottom)
        .then(|| fade_brush(cx, list, top, bottom).ok())
        .flatten();
    unsafe {
        let parameters = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F {
                left: list.x as f32,
                top: list.y as f32,
                right: list.right() as f32,
                bottom: list.bottom() as f32,
            },
            geometricMask: std::mem::ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(brush),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        cx.context.PushLayer(&parameters, None);
        draw();
        cx.context.PopLayer();
        // Lent to the layer while it was drawn; ours to let go of now.
        drop(std::mem::ManuallyDrop::into_inner(parameters.opacityBrush));
    }
}

/// Opaque down the list, clear at an edge that fades.
fn fade_brush(cx: &Cx, list: Rect, top: bool, bottom: bool) -> windows::core::Result<ID2D1Brush> {
    let edge = (cx.px(FADE) / list.h.max(1.0)).min(0.5) as f32;
    let alpha = |a: f32| D2D1_COLOR_F {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a,
    };
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: alpha(if top { 0.0 } else { 1.0 }),
        },
        D2D1_GRADIENT_STOP {
            position: edge,
            color: alpha(1.0),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0 - edge,
            color: alpha(1.0),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: alpha(if bottom { 0.0 } else { 1.0 }),
        },
    ];
    unsafe {
        let target: ID2D1RenderTarget = cx.context.cast()?;
        let collection =
            target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        cx.context
            .CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        x: list.x as f32,
                        y: list.y as f32,
                    },
                    endPoint: Vector2 {
                        x: list.x as f32,
                        y: list.bottom() as f32,
                    },
                },
                None,
                &collection,
            )?
            .cast()
    }
}
