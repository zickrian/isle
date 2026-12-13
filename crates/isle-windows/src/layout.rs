// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The island's sizes in each state, in CSS pixels (scaled by the display's DPI before drawing): open, an alert and
//! the assistant as the GNOME island has them on a display without a top bar; closed, as it is in the top bar (a
//! 30 px notch, or a 28 px pill 3 px from the top), the compact island GNOME's users see (gnome-extension/src/
//! controller.js, compact.js, expanded.js and peek.js).

use crate::settings::{Settings, Shape};
use crate::shape::Outline;

/// What the island shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Closed: the clock, or what plays, between a sign on each side.
    Closed,
    /// An alert (a new song, the timer, a notification), grown down from the closed island.
    Alert,
    /// Open on its pages.
    Open,
    /// The assistant: its face, what was heard and answered, the field and the conversation (controller.js's
    /// `'voice'`).
    Voice,
}

/// The assistant's corners (VOICE_RADIUS); like an alert it hangs this far below the top off a top bar
/// (PEEK_TOP_GLASS), with an alert's shoulders, and a pill's from where it floats.
pub const VOICE_RADIUS: f64 = 26.0;
pub const VOICE_TOP: f64 = 6.0;

/// The assistant's size for a view `width` wide and `height` tall below its top (voice.js's `preferredWidth` and
/// `fit`).
pub fn voice(settings: &Settings, width: f64, height: f64) -> Target {
    let pill = settings.shape == Shape::Pill;
    let gap = pill.then_some(PILL_GAP);
    Target {
        width: 2.0 * (width / 2.0).round(),
        height: gap.unwrap_or(VOICE_TOP) + height,
        radius: VOICE_RADIUS,
        shoulder: if pill { 0.0 } else { ALERT_SHOULDER },
        gap,
    }
}

/// The tallest the assistant gets: the conversation at its tallest (voice.js's CHAT_MAX_HEIGHT) below a pill's gap.
pub const VOICE_TALLEST: f64 = PILL_GAP + crate::voice::CHAT_MAX_HEIGHT;

/// The closed notch hangs this deep below the screen's top, as in GNOME's top bar (its 30 px there); its bottom
/// corners and its shoulders too (IN_BAR_RADIUS, IN_BAR_SHOULDER). One height on Windows, Isle's own: Settings
/// has no "Island height" there (docs/platforms.md).
pub const CLOSED_HEIGHT: f64 = 30.0;
pub const CLOSED_RADIUS: f64 = 10.0;
pub const CLOSED_SHOULDER: f64 = 7.0;
/// The clock alone takes this width at least (compact.js's SIZES.inBar); a pill's (PILL_CLOCK.inBar).
pub const CLOSED_CLOCK: f64 = 140.0;
pub const PILL_CLOCK: f64 = 116.0;
/// A pill floats this far below the top open, an alert or the assistant (PILL_OPEN_GAP); closed, this far, and this
/// tall, as in the top bar (PILL_IN_BAR_GAP, PILL_HEIGHT.inBar).
pub const PILL_GAP: f64 = 8.0;
pub const PILL_CLOSED_GAP: f64 = 3.0;
pub const PILL_HEIGHT: f64 = 28.0;
/// An alert: at most this wide, this tall, its shoulders (peek.js, PEEK_SHOULDER). Its corners are a third of its
/// height, as the closed notch's and the assistant's are of theirs: hung from the screen's edge it reads as the
/// notch grown, not as half a capsule. A pill's alert floats, and is the capsule GNOME's is (PEEK_RADIUS).
pub const ALERT_MAX_WIDTH: f64 = 380.0;
/// The narrowest a song's alert gets (CSS px): a short title and artist ("20 Min", "Lil Uzi Vert") keep a
/// notification's room, the cover at the left and the words after it, rather than shrinking to a sliver.
pub const SONG_ALERT_LEAST: f64 = 300.0;

/// An alert's width for what it shows, `content` wide (CSS px, its own widest already kept): a song's at least
/// SONG_ALERT_LEAST.
pub fn alert_width(content: f64, song: bool) -> f64 {
    if song {
        content.max(SONG_ALERT_LEAST)
    } else {
        content
    }
}
/// An alert that asks (a command to run, an agent's permission) is as wide as its words and its buttons on one line
/// need, up to this (decision.rs; peek.js's ACTIONS_WIDTH): the island grows as wide as the alert it shows, never
/// narrower, so nothing of it is cut at the island's edge.
pub const ASKING_MAX_WIDTH: f64 = 560.0;
pub const ALERT_HEIGHT: f64 = 50.0;
pub const ALERT_RADIUS: f64 = 18.0;
pub const PILL_ALERT_RADIUS: f64 = 28.0;
pub const ALERT_SHOULDER: f64 = 13.0;
/// Open: its width, the header of tabs above the page, the page's height, its corners and shoulders
/// (EXPANDED_WIDTH, HEADER_WITHOUT_BAR, PAGE_HEIGHT, EXPANDED_RADIUS, EXPANDED_SHOULDER), and the room round the page
/// (20 px from the sides and the bottom).
pub const OPEN_WIDTH: f64 = 600.0;
pub const HEADER: f64 = 32.0;
pub const PAGE_HEIGHT: f64 = 150.0;
const NOTIFICATION_STEP: f64 = 59.0;
const EXTRA_ROWS: f64 = 3.0;

/// How much taller the Notifications page is with `tall_notifications`: all the rows that fit the display's top
/// half below the island, `EXTRA_ROWS` at most.
pub fn notification_growth(height: f64, available: f64) -> f64 {
    ((available / 2.0 - height) / NOTIFICATION_STEP)
        .floor()
        .clamp(0.0, EXTRA_ROWS)
        * NOTIFICATION_STEP
}

pub fn small_tab(shape: Shape) -> Target {
    Target {
        width: 64.0,
        height: 6.0,
        radius: 3.0,
        shoulder: 0.0,
        gap: (shape == Shape::Pill).then_some(0.0),
    }
}

/// How far in from the closed island's ends its signs sit, in pixels, for a body `body` px tall with corners of
/// `corner`, a cover `square` px with corners of `art_radius`: as far as from the top and bottom, and no nearer the
/// corner than its radius less the cover's (compact.js's `_fit`, the row's padding).
pub fn closed_inset(body: f64, corner: f64, square: f64, art_radius: f64) -> f64 {
    ((body - square) / 2.0)
        .round()
        .max((corner - art_radius).round())
        .max(0.0)
}

/// The least room between the closed island's ends and the ink of a word or a thin sign at them (the ring, the
/// minutes, the bars, a glyph, the privacy dots), in CSS px: never cramped against the edge. A cover keeps the
/// island's own inset, which follows its corner.
pub const MIN_INK: f64 = 6.0;

/// How far in from its end a closed end's content starts, in pixels: the island's `inset`, or more, so that ink
/// starting `ink` px inside the content is MIN_INK (at `scale`) from the end; none for a cover (`ink` None).
pub fn end_inset(inset: f64, ink: Option<f64>, scale: f64) -> f64 {
    match ink {
        Some(ink) => inset.max((MIN_INK * scale).round() - ink),
        None => inset,
    }
}

/// The closed island's width, in pixels, for a clock `clock` wide, `gap` between it and each end's content, and
/// its two ends as (inset, content width): both sides as wide as the wider, so the clock stays in the middle.
pub fn closed_width(clock: f64, gap: f64, ends: [(f64, f64); 2]) -> f64 {
    let side = ends
        .iter()
        .map(|(inset, width)| inset + width)
        .fold(0.0, f64::max);
    clock + 2.0 * (side + gap)
}

/// The closed island's right end widened for the timer's minutes left, `words` px wide: the cover's `square` and as
/// much more each side, an even number of pixels, so nothing is cut (compact.js's `_fit`).
pub fn minutes_slot(square: f64, words: f64) -> f64 {
    square + 2.0 * ((words - square) / 2.0).ceil().max(0.0)
}

/// Where the minutes left start so their ink (not their advance) ends at `end`, the island's end less its inset,
/// as far in as the ring's ink opposite begins (compact.js's `InkEndLayout`): `width` their advance, `after` the
/// room their last figure leaves after its ink. Whole pixels.
pub fn minutes_x(end: f64, width: f64, after: f64) -> f64 {
    (end - width + after).round()
}

/// The gap before each of a split pill's capsules (compact.js's `separation`, px(4)).
pub const SPLIT_GAP: f64 = 4.0;
/// Once the island rests split, its capsules part from the first over SPLIT_PART, joined by SPLIT_GOO px at first
/// (island.js's SPLIT_PART_MS and SPLIT_GOO, eased out cubic).
pub const SPLIT_GOO: f64 = 10.0;
pub const SPLIT_PART: std::time::Duration = std::time::Duration::from_millis(320);

/// How far (0 to 1) a split pill's capsules have parted `since` the island came to rest split.
pub fn split_parted(since: std::time::Duration) -> f64 {
    crate::motion::Curve::OutCubic.at(since.as_secs_f64() / SPLIT_PART.as_secs_f64())
}

/// A split pill's capsules after the first, one for each of the `next` activities (the second and third,
/// compact.js's `_secondary` and `_tertiary`): circles `diameter` across, the pill's height, SPLIT_GAP apart,
/// joined as far as `parted` has come. None while Split pills is off, on a notch, or with one activity only (it,
/// its companion, and the clock keep the one capsule).
pub fn split(
    shape: Shape,
    on: bool,
    next: usize,
    diameter: f64,
    scale: f64,
    parted: f64,
) -> Option<crate::shape::Split> {
    (on && next > 0 && shape == Shape::Pill).then(|| crate::shape::Split {
        count: next.min(2),
        diameter,
        space: (SPLIT_GAP * scale).round().max(1.0),
        goo: SPLIT_GOO * scale * (1.0 - parted.clamp(0.0, 1.0)),
    })
}
pub const OPEN_RADIUS: f64 = 32.0;
pub const OPEN_SHOULDER: f64 = 22.0;
pub const PAGE_INSET: f64 = 20.0;
/// A pill's tabs sit this much lower in it, open (PILL_HEADER_TOP).
pub const PILL_HEADER_TOP: f64 = 8.0;
/// Open on the lyrics, the island widens to this (LYRICS_WIDTH in media.js).
pub const LYRICS_WIDTH: f64 = 720.0;

/// Where a size goes, in CSS pixels: the body's width and height (from the top of the screen), its corners'
/// radius, its shoulders, and a pill's gap above it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub shoulder: f64,
    pub gap: Option<f64>,
}

/// The most of its display's width the open island takes: about what a notch's panel takes of a laptop's screen.
pub const OPEN_SHARE: f64 = 0.4;

/// The least of Windows' own (scaled) pixels a display has for the island at its full size: wide enough that the
/// open island is `OPEN_SHARE` of it at most, and room for it at its tallest.
pub const FULL_SIZE_FROM: (f64, f64) = (OPEN_WIDTH / OPEN_SHARE, 720.0);

/// The island fitted to its display, on top of Windows' scale for it. Isle follows that scale as every Windows
/// program does: its type is as large as Windows' own, larger as the user turns the scale up. Where that would
/// make the open island more than `OPEN_SHARE` of the screen's width (a small laptop at a high scale: 1920×1080 at
/// 150%), the island and its type are smaller by as much as the screen falls short, so it keeps its proportion to
/// the screen; never under 70%, where its words would stop being readable (Windows' Text size makes them larger:
/// `zoom`). `width` and `height` are the display's in Windows' own pixels.
pub fn fit(width: f64, height: f64) -> f64 {
    if width <= 0.0 || height <= 0.0 {
        return 1.0;
    }
    (width / FULL_SIZE_FROM.0)
        .min(height / FULL_SIZE_FROM.1)
        .clamp(0.7, 1.0)
}

/// The most of Windows' Text size (Accessibility → Text size, up to 225%) the island takes up: past half as large
/// again, the open island would cover most of a laptop's screen for a strip that sits over everything.
pub const TEXT_MOST: f64 = 1.5;

/// How much larger the island is drawn for Windows' Text size `text` (1 to 2.25): all of it together, its words and
/// the shapes that hold them, so nothing in it is laid out anew; at most `TEXT_MOST`, and only as far as the display
/// (`width` × `height` of the island's own pixels, its scale and fit already taken) still holds the island's window
/// at its largest (`room`). Never smaller than without.
pub fn zoom(text: f64, width: f64, height: f64, room: (f64, f64)) -> f64 {
    if room.0 <= 0.0 || room.1 <= 0.0 || !text.is_finite() {
        return 1.0;
    }
    let holds = (width / room.0).min(height / room.1);
    text.clamp(1.0, TEXT_MOST).min(holds).max(1.0)
}

/// The island's scale on a display `display` of physical pixels at Windows' scale `dpi` and Text size `text`, its
/// window at its largest `room` (CSS px): Windows' scale fitted to the display (`fit`), then larger with the Text
/// size as far as the display holds it (`zoom`).
pub fn scale(dpi: f64, display: (f64, f64), text: f64, room: (f64, f64)) -> f64 {
    let scale = dpi * fit(display.0 / dpi, display.1 / dpi);
    scale * zoom(text, display.0 / scale, display.1 / scale, room)
}

/// The island's window in CSS px on a display `display` CSS px wide and tall: `room`, and with Home on (`home`, its
/// cards' widths as Settings lets it show them) as wide as Home can grow with them (`crate::home::window`) and as
/// tall as the rows they take within the display's top half; made once for them, whichever come and go.
pub fn window(settings: &Settings, display: (f64, f64), home: Option<&[[f64; 2]]>) -> (f64, f64) {
    let (w, h) = room(settings);
    let Some(cards) = home else {
        return (w, h);
    };
    let shoulder = match settings.shape {
        Shape::Pill => 0.0,
        Shape::Notch => OPEN_SHOULDER,
    };
    let open = target(State::Open, settings, 0.0).height;
    let most = crate::home::most_rows(display.1 / 2.0 - open, PAGE_HEIGHT);
    let widest = crate::home::widest(display.0, shoulder);
    let rows = crate::home::rows(cards, 0.0, widest, most).1.len();
    let tall = (open + crate::home::rows_height(rows, PAGE_HEIGHT)) * OVERSHOOT + 2.0;
    (
        w.max(crate::home::window(cards, display.0, shoulder)),
        h.max(tall),
    )
}

/// The window `window` CSS px at `scale` in whole pixels on a display `display` px: an even width, so the island's
/// middle is on a whole pixel, never past the display's (Home as wide as the display, a scale's rounding).
pub fn pixels(window: (f64, f64), scale: f64, display: (f64, f64)) -> (i32, i32) {
    let even = |px: f64| 2 * (px / 2.0).ceil() as i32;
    (
        even(window.0 * scale).min(2 * (display.0 / 2.0).floor() as i32),
        (window.1 * scale).ceil() as i32,
    )
}

/// Below the closed notch in the space kept for it: a window's top edge is this far under the island, as under
/// GNOME's top bar, rather than against it.
pub const NOTCH_SPACE_GAP: f64 = 4.0;

/// How tall the top of the display kept for the island is (Settings' "Its own space"): the closed notch and a
/// little under it, or the pill with as much room below it as above, so a window's top edge never touches it.
pub fn space_height(settings: &Settings) -> f64 {
    match settings.shape {
        Shape::Pill => 2.0 * PILL_CLOSED_GAP + PILL_HEIGHT,
        Shape::Notch => CLOSED_HEIGHT + NOTCH_SPACE_GAP,
    }
}

/// The size `state` takes with `settings`, `content` the width its contents ask for (the closed island's and an
/// alert's grow with what they show; the open island's is fixed, and wider only for a page that asks: the lyrics).
pub fn target(state: State, settings: &Settings, content: f64) -> Target {
    let pill = settings.shape == Shape::Pill;
    match state {
        State::Closed if pill => Target {
            width: content.max(PILL_CLOCK),
            height: PILL_CLOSED_GAP + PILL_HEIGHT,
            radius: PILL_HEIGHT / 2.0,
            shoulder: 0.0,
            gap: Some(PILL_CLOSED_GAP),
        },
        State::Closed => Target {
            width: content.max(CLOSED_CLOCK),
            height: CLOSED_HEIGHT,
            radius: CLOSED_RADIUS,
            shoulder: CLOSED_SHOULDER,
            gap: None,
        },
        State::Alert => {
            let gap = pill.then_some(PILL_GAP);
            Target {
                // Each alert keeps to its own widest as it measures itself (alert.rs, decision.rs).
                width: content.min(ASKING_MAX_WIDTH),
                height: gap.unwrap_or(0.0) + ALERT_HEIGHT,
                radius: if pill {
                    PILL_ALERT_RADIUS
                } else {
                    ALERT_RADIUS
                },
                shoulder: if pill { 0.0 } else { ALERT_SHOULDER },
                gap,
            }
        }
        State::Voice => voice(
            settings,
            content.max(crate::voice::LISTENING_WIDTH),
            crate::voice::MIN_HEIGHT,
        ),
        State::Open => {
            let gap = pill.then_some(PILL_GAP);
            let header = if pill {
                PILL_GAP + PILL_HEADER_TOP + HEADER
            } else {
                HEADER
            };
            Target {
                width: content.max(OPEN_WIDTH),
                height: header + PAGE_HEIGHT + PAGE_INSET,
                radius: OPEN_RADIUS,
                shoulder: if pill { 0.0 } else { OPEN_SHOULDER },
                gap,
            }
        }
    }
}

/// The outline of an island `width` × `height` at `target`'s corners, centred in a window `room` wide, in pixels
/// at `scale`.
pub fn outline(
    width: f64,
    height: f64,
    radius: f64,
    shoulder: f64,
    gap: Option<f64>,
    room: f64,
    scale: f64,
) -> Outline {
    // In whole pixels, as far each side of the window's middle: its edges sharp, and the same left and right.
    let middle = (room / 2.0).round();
    let half = (width * scale / 2.0).round();
    Outline {
        left: middle - half,
        right: middle + half,
        bottom: (height * scale).round(),
        radius: radius * scale,
        shoulder: shoulder * scale,
        pill: gap.map(|gap| (gap * scale, radius * scale)),
        split: None,
    }
}

/// The widest and tallest the island ever gets with `settings`, in CSS pixels, shoulders included: the window's
/// size, so it is made once and never resized while the island moves (springs overshoot a little: room for it).
/// How much past its size the window leaves room for the springs' overshoot.
pub const OVERSHOOT: f64 = 1.06;

pub fn room(settings: &Settings) -> (f64, f64) {
    // Open at its widest: on the lyrics.
    let open = target(State::Open, settings, LYRICS_WIDTH);
    let overshoot = OVERSHOOT;
    // The Calendar page grows for its time row or edit form; the assistant's conversation is taller still.
    let tallest = open.height + crate::calendar::most_growth(crate::calendar::SMALL_LINE);
    let tallest = if settings.voice_assistant {
        tallest.max(VOICE_TALLEST)
    } else {
        tallest
    };
    let tallest = if settings.tall_notifications {
        tallest.max(open.height + EXTRA_ROWS * NOTIFICATION_STEP)
    } else {
        tallest
    };
    let widest = open.width.max(crate::voice::ANSWER_WIDTH);
    (
        (widest + 2.0 * OPEN_SHOULDER) * overshoot + 2.0,
        tallest * overshoot + 2.0,
    )
}

/// How far below its display's top (`top`) the island's window hangs, in pixels: from where the work area begins,
/// below the toolbars other apps keep at the top, but never below the start of Isle's own strip (`own`, which
/// Windows puts below theirs: the island hangs in it). A closed pill (`pill`: its scale) that fits in their strip
/// with its gap above and below, as GNOME's pill sits in its top bar (PILL_IN_BAR_GAP), sits in the middle of it
/// instead, as far from its top as from its bottom to the pixel (a pixel more on one side, at most); opened, it grows
/// down from there as from the screen's top.
pub fn below_bars(top: i32, work_top: i32, own: Option<i32>, pill: Option<f64>) -> i32 {
    let kept = (own.map_or(work_top, |own| own.min(work_top)) - top).max(0);
    match pill {
        Some(scale)
            if own.is_none()
                && f64::from(kept) >= (2.0 * PILL_CLOSED_GAP + PILL_HEIGHT) * scale =>
        {
            // The closed pill in the window, as `outline` draws it: its top at its gap, its bottom on a whole pixel.
            let (pill_top, pill_bottom) = (
                PILL_CLOSED_GAP * scale,
                ((PILL_CLOSED_GAP + PILL_HEIGHT) * scale).round(),
            );
            ((f64::from(kept) - pill_top - pill_bottom) / 2.0).round() as i32
        }
        _ => kept,
    }
}

/// Whether Esc is taken to close the island: while it is open and showing however it was opened, unless the
/// island has the keys itself (`own_keys`: opened from the keyboard, a field typed in, a shortcut recorded), where
/// Esc reaches what has them. Closed, an alert or the assistant: Esc stays the app's in front.
pub fn escape_closes(state: State, hidden: bool, own_keys: bool) -> bool {
    state == State::Open && !hidden && !own_keys
}

/// `rect` (left, top, right, bottom) moved, and cut to `area`'s size where larger, so all of it is inside `area`:
/// a window kept from a larger display, or made taller than the screen, opens whole within the work area.
pub fn inside(rect: [i32; 4], area: [i32; 4]) -> [i32; 4] {
    let width = (rect[2] - rect[0]).min(area[2] - area[0]);
    let height = (rect[3] - rect[1]).min(area[3] - area[1]);
    let left = rect[0].min(area[2] - width).max(area[0]);
    let top = rect[1].min(area[3] - height).max(area[1]);
    [left, top, left + width, top + height]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esc_closes_the_open_island_however_it_was_opened_but_not_a_field_being_typed_in() {
        assert!(escape_closes(State::Open, false, false));
        // Its keys its own (opened from the keyboard, a field focused): Esc goes there.
        assert!(!escape_closes(State::Open, false, true));
        // Closed, an alert, the assistant, or hidden behind a full-screen app: never taken from the app in front.
        for state in [State::Closed, State::Alert, State::Voice] {
            assert!(!escape_closes(state, false, false));
        }
        assert!(!escape_closes(State::Open, true, false));
    }

    #[test]
    fn a_kept_window_taller_than_the_work_area_is_fitted_into_it() {
        // Kept 1106 px tall, the work area 964: as tall as it, moved up into it, its left and width as kept.
        let work = [0, 44, 1920, 1008];
        assert_eq!(inside([300, 36, 1590, 1142], work), [300, 44, 1590, 1008]);
        // One that fits stays where it was; one hanging off the right comes back in.
        assert_eq!(inside([300, 80, 1590, 1000], work), [300, 80, 1590, 1000]);
        assert_eq!(inside([1500, 100, 2400, 700], work), [1020, 100, 1920, 700]);
    }

    #[test]
    fn the_island_hangs_below_other_apps_toolbars_but_not_its_own_strip() {
        // Nothing kept at the top: at the top, on the main display and on one above it, notch or pill.
        assert_eq!(below_bars(0, 0, None, None), 0);
        assert_eq!(below_bars(-1080, -1080, None, None), 0);
        assert_eq!(below_bars(0, 0, None, Some(1.0)), 0);
        // A 48 px toolbar, then also Isle's own 34 px strip below it, then the strip alone.
        assert_eq!(below_bars(0, 48, None, None), 48);
        assert_eq!(below_bars(-1080, -1032, None, None), 48);
        assert_eq!(below_bars(0, 82, Some(48), None), 48);
        assert_eq!(below_bars(0, 34, Some(0), None), 0);
        // The strip set before Windows has moved the work area: no further down than either says.
        assert_eq!(below_bars(0, 0, Some(48), None), 0);
        // A pill keeps to its own strip below a toolbar it would fit in.
        assert_eq!(below_bars(0, 82, Some(48), Some(1.0)), 48);
    }

    #[test]
    fn a_closed_pill_sits_in_the_middle_of_a_toolbar_it_fits_in() {
        // The pill's top and bottom in the window at `scale`, as `outline` draws it; the room above and below it in
        // a toolbar `kept` tall.
        let gaps = |kept: i32, scale: f64| {
            let below = below_bars(0, kept, None, Some(scale));
            let top = f64::from(below) + PILL_CLOSED_GAP * scale;
            let bottom = f64::from(below) + ((PILL_CLOSED_GAP + PILL_HEIGHT) * scale).round();
            (below, top, f64::from(kept) - bottom)
        };
        // 48 px: 28 tall, 10 above and below.
        assert_eq!(gaps(48, 1.0), (7, 10.0, 10.0));
        // An odd room left: a pixel more on one side, never more.
        assert_eq!(gaps(49, 1.0), (8, 11.0, 10.0));
        // Just room for its 3 px each side: at the toolbar's top, as it hangs from the screen's.
        assert_eq!(gaps(34, 1.0), (0, 3.0, 3.0));
        // At 150% on a 1920 × 1080 laptop (1.28): 36 is too small, 48 and 64 hold it.
        assert_eq!(below_bars(0, 36, None, Some(1.28)), 36);
        for kept in [48, 64] {
            let (_, above, below) = gaps(kept, 1.28);
            assert!((above - below).abs() <= 1.0, "{kept}: {above} {below}");
            assert!(above >= PILL_CLOSED_GAP * 1.28);
        }
        // Too small: under it, as the notch always is.
        assert_eq!(below_bars(0, 30, None, Some(1.0)), 30);
        assert_eq!(below_bars(0, 48, None, None), 48);
        assert_eq!(below_bars(-1080, -1032, None, Some(1.0)), 7);
    }

    #[test]
    fn text_size_grows_the_island_as_far_as_the_screen_holds_it() {
        let room = room(&Settings::default());
        // A 1920×1080 laptop at 150% (1280×720 of the island's pixels) up to 4K at 150%.
        assert_eq!(zoom(1.0, 1280.0, 720.0, room), 1.0);
        assert_eq!(zoom(1.25, 2560.0, 1440.0, room), 1.25);
        assert_eq!(zoom(2.25, 2560.0, 1440.0, room), TEXT_MOST);
        // Each size fits its screen, the window at its largest included.
        for (w, h) in [
            (1280.0, 720.0),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (896.0, 504.0),
        ] {
            for text in [1.0, 1.5, 2.25] {
                let z = zoom(text, w, h, room);
                assert!((1.0..=TEXT_MOST).contains(&z), "{w} {text}: {z}");
                assert!(
                    z == 1.0 || (room.0 * z <= w + 1e-9 && room.1 * z <= h + 1e-9),
                    "{w} {text}: {z}"
                );
            }
        }
        assert_eq!(zoom(f64::NAN, 1280.0, 720.0, room), 1.0);
    }

    #[test]
    fn sizes_are_gnome_s() {
        let mut settings = Settings::default();
        let closed = target(State::Closed, &settings, 0.0);
        assert_eq!(
            (closed.width, closed.height, closed.radius, closed.shoulder),
            (140.0, 30.0, 10.0, 7.0)
        );
        let open = target(State::Open, &settings, 0.0);
        assert_eq!(
            (open.width, open.height, open.radius, open.shoulder),
            (600.0, 202.0, 32.0, 22.0)
        );
        settings.shape = Shape::Pill;
        let pill = target(State::Closed, &settings, 0.0);
        assert_eq!((pill.width, pill.height, pill.radius), (116.0, 31.0, 14.0));
        assert_eq!(target(State::Open, &settings, 0.0).gap, Some(8.0));
    }

    #[test]
    fn the_outline_is_whole_pixels_and_even_each_side() {
        for scale in [1.0, 1.25, 1.5, 1.75] {
            for width in [140.0, 151.3, 152.0, 600.0] {
                let o = outline(width, 30.4, 10.0, 7.0, None, 801.0, scale);
                assert_eq!(o.left.fract(), 0.0);
                assert_eq!(o.right.fract(), 0.0);
                assert_eq!(o.bottom.fract(), 0.0);
                assert_eq!(o.left + o.right, 2.0 * (801.0f64 / 2.0).round());
            }
        }
    }

    #[test]
    fn the_window_holds_every_state() {
        {
            for shape in [Shape::Notch, Shape::Pill] {
                let settings = Settings {
                    shape,
                    ..Settings::default()
                };
                let (w, h) = room(&settings);
                let lyrics = target(State::Open, &settings, LYRICS_WIDTH);
                assert!(lyrics.width + 2.0 * lyrics.shoulder <= w);
                for state in [State::Closed, State::Alert, State::Open, State::Voice] {
                    let t = target(state, &settings, 400.0);
                    assert!(
                        t.width + 2.0 * t.shoulder <= w && t.height <= h,
                        "{state:?} {shape:?}"
                    );
                }
                // The assistant at its widest and with its conversation at its tallest.
                let t = voice(
                    &settings,
                    crate::voice::ANSWER_WIDTH,
                    crate::voice::CHAT_MAX_HEIGHT,
                );
                assert!(t.width + 2.0 * t.shoulder <= w && t.height <= h);
                assert_eq!(
                    (t.radius, t.shoulder),
                    (26.0, if shape == Shape::Pill { 0.0 } else { 13.0 })
                );
            }
        }
    }

    #[test]
    fn the_island_follows_windows_scale_and_keeps_its_share_of_the_screen() {
        // The open island's share of the display's width, at Windows' scale `dpi` on a display `width` pixels wide.
        let share = |width: f64, height: f64, dpi: f64| {
            OPEN_WIDTH * dpi * fit(width / dpi, height / dpi) / width
        };
        // Where the island fits its share, Windows' scale alone sizes it, and its type is Windows' own size: a
        // 1920×1080 laptop at 100% and 125%, larger laptops at their usual scales, monitors.
        for (width, height, dpi) in [
            (1920.0, 1080.0, 1.0),
            (1920.0, 1080.0, 1.25),
            (2560.0, 1600.0, 1.5),
            (2256.0, 1504.0, 1.5),
            (3840.0, 2160.0, 2.5),
            (2560.0, 1440.0, 1.0),
            (3440.0, 1440.0, 1.0),
            (7680.0, 4320.0, 1.5),
        ] {
            assert_eq!(fit(width / dpi, height / dpi), 1.0, "{width} at {dpi}");
            assert!(share(width, height, dpi) <= OPEN_SHARE + 1e-9);
        }
        // GNOME's share on the same display at 100%.
        assert!((share(1920.0, 1080.0, 1.0) - 0.3125).abs() < 1e-9);
        // A small screen at a high scale: smaller by as much as it falls short, the same share of the screen.
        for (width, height, dpi) in [
            (1920.0, 1080.0, 1.5),
            (1366.0, 768.0, 1.0),
            (2880.0, 1800.0, 2.0),
        ] {
            let share = share(width, height, dpi);
            assert!(
                (share - OPEN_SHARE).abs() < 1e-9,
                "{width} at {dpi}: {share}"
            );
        }
        assert!((fit(1280.0, 720.0) - 1280.0 / 1500.0).abs() < 1e-9);
        // A wide low display is held by its height.
        assert!((fit(2560.0, 648.0) - 0.9).abs() < 1e-9);
        // Never so small its words can't be read (1920×1080 at 200%); nothing for no screen.
        assert_eq!(fit(960.0, 540.0), 0.7);
        assert_eq!(fit(800.0, 480.0), 0.7);
        assert_eq!(fit(0.0, 0.0), 1.0);
        // The open island on the lyrics, its widest, fits the smallest full-size screen with room to spare.
        let widest =
            target(State::Open, &Settings::default(), LYRICS_WIDTH).width + 2.0 * OPEN_SHOULDER;
        assert!(widest < FULL_SIZE_FROM.0 * 0.62);
    }

    #[test]
    fn a_window_under_the_island_s_own_space_never_touches_it() {
        let mut settings = Settings::default();
        let notch = target(State::Closed, &settings, 0.0);
        assert!(space_height(&settings) >= notch.height + 3.0);
        settings.shape = Shape::Pill;
        let pill = target(State::Closed, &settings, 0.0);
        assert!(space_height(&settings) >= pill.height + 3.0);
    }

    #[test]
    fn the_island_is_as_wide_as_the_alert_it_shows() {
        let settings = Settings::default();
        // A plain alert at its widest, and one that asks at its own: neither is cut by a narrower island.
        for content in [ALERT_MAX_WIDTH, 440.0, ASKING_MAX_WIDTH] {
            assert_eq!(target(State::Alert, &settings, content).width, content);
        }
        assert_eq!(
            target(State::Alert, &settings, 2000.0).width,
            ASKING_MAX_WIDTH
        );
        // The window holds it, shoulders included.
        assert!(ASKING_MAX_WIDTH + 2.0 * ALERT_SHOULDER <= room(&settings).0);
    }

    #[test]
    fn corners_are_a_third_of_the_height_hung_from_the_edge() {
        let settings = Settings::default();
        let third = |state| {
            let t = target(state, &settings, 0.0);
            t.radius / t.height
        };
        for state in [State::Closed, State::Alert, State::Voice] {
            assert!((0.3..=0.4).contains(&third(state)), "{state:?}");
        }
        // A pill's alert floats: a capsule.
        let pill = Settings {
            shape: Shape::Pill,
            ..Settings::default()
        };
        assert_eq!(target(State::Alert, &pill, 0.0).radius, PILL_ALERT_RADIUS);
    }

    #[test]
    fn the_taller_page_grows_into_the_displays_top_half() {
        // The open island's height (notch): all the rows the display's top half has room for, EXTRA_ROWS at most
        // (with "Only as tall as needed" the most its cards may take, `notifications::fitted_page`).
        let height = HEADER + PAGE_HEIGHT + PAGE_INSET;
        assert_eq!(notification_growth(height, 1080.0), 177.0);
        assert_eq!(notification_growth(height, 522.0), 59.0);
        assert_eq!(notification_growth(height, 640.0), 118.0);
        assert_eq!(notification_growth(height, 460.0), 0.0);
    }

    #[test]
    fn the_next_activities_split_off_in_pills_of_their_own() {
        let split = |shape, on, next| split(shape, on, next, 28.0, 1.0, 1.0);
        // Off, or on with one activity only, or a notch: no capsule.
        assert_eq!(split(Shape::Pill, false, 1), None);
        assert_eq!(split(Shape::Pill, true, 0), None);
        assert_eq!(split(Shape::Notch, true, 2), None);
        // A second activity: one circle as wide as the pill is tall, 4 px past the first; a third: two.
        let one = split(Shape::Pill, true, 1).unwrap();
        assert_eq!((one.count, one.diameter, one.space), (1, 28.0, 4.0));
        assert_eq!(one.width(), 32.0);
        assert_eq!(split(Shape::Pill, true, 2).unwrap().width(), 64.0);
        // Never more than three pills in all.
        assert_eq!(split(Shape::Pill, true, 3).unwrap().count, 2);
        // The gap in whole pixels at 150%.
        assert_eq!(
            super::split(Shape::Pill, true, 1, 42.0, 1.5, 1.0)
                .unwrap()
                .space,
            6.0
        );
    }

    #[test]
    fn split_capsules_part_rather_than_pop_in() {
        use std::time::Duration;
        let goo = |ms| {
            split(
                Shape::Pill,
                true,
                1,
                28.0,
                1.0,
                split_parted(Duration::from_millis(ms)),
            )
            .unwrap()
            .goo
        };
        // Joined by GNOME's 10 px as the island comes to rest, thinning fast at first, gone at 320 ms.
        assert_eq!(goo(0), SPLIT_GOO);
        assert!(goo(40) < goo(20) && goo(20) < SPLIT_GOO);
        assert!(goo(160) < 2.0);
        assert_eq!(goo(320), 0.0);
        assert_eq!(goo(1000), 0.0);
    }

    #[test]
    fn a_timer_alone_has_its_ring_and_its_minutes_as_far_from_each_end() {
        // Notch (30 px body, corners 10) and pill (28 px, round); the ring fills the cover's square from the inset,
        // the minutes' ink ends the inset before the other end. "25m" and "9m" as Segoe draws them at 13.5 px: the
        // advance, and the room after the last figure's ink.
        for (body, corner, art, at_100) in [(30.0, 10.0, 24.0, 4.0), (28.0, 14.0, 22.0, 8.0)] {
            assert_eq!(closed_inset(body, corner, art, 6.0), at_100);
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let px = |v: f64| v * scale;
                let inset = closed_inset(px(body), px(corner), (px(art)).round(), px(6.0));
                let square = px(art).round();
                for (width, after) in [(px(24.3), px(0.9)), (px(15.8), px(0.6))] {
                    let island = (0.0, px(180.0).round());
                    let slot = minutes_slot(square, width);
                    let side = square.max(slot);
                    assert!(slot >= width && (slot - square) % 2.0 == 0.0);
                    // The ring's ink from the left end; the minutes' from the right end.
                    let left = inset;
                    let x = minutes_x(island.1 - inset, width, after);
                    let right = island.1 - (x + width - after);
                    assert!(
                        (left - right).abs() <= 1.0,
                        "{body} at {scale}: {left} vs {right}"
                    );
                    // The minutes stay in their end: never past the ring's room toward the clock.
                    assert!(x >= island.1 - inset - side - 1.0);
                }
            }
        }
    }

    #[test]
    fn the_closed_island_keeps_every_sign_clear_of_its_ends_and_of_the_clock() {
        // Each closed state's two ends, in CSS px: (content width, where its ink starts inside it at the island's
        // end, None for a cover), on a notch (inset 4 at 100%) and a pill (8). The clock 60 wide, 28 to each side.
        let art = 24.0;
        let minutes = minutes_slot(art, 24.3);
        // An end: its content width and where its ink starts, as above.
        type End = Option<(f64, Option<f64>)>;
        let states: [(&str, End, End); 8] = [
            ("idle", None, None),
            ("music", Some((art, None)), Some((18.0, Some(0.0)))),
            (
                "timer alone",
                Some((art, Some(0.0))),
                Some((minutes, Some(0.0))),
            ),
            ("music and timer", Some((art, None)), Some((art, Some(0.0)))),
            ("a call", Some((art, Some(4.5))), Some((art, Some(4.5)))),
            ("call, music, timer split", Some((art, Some(4.5))), None),
            (
                "unseen and the phone",
                Some((art, Some(9.0))),
                Some((art, Some(8.5))),
            ),
            ("a camera on, nothing else", None, Some((art, Some(0.0)))),
        ];
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let px = |v: f64| v * scale;
            for inset in [4.0, 8.0] {
                let inset = px(inset).round();
                let end = |side: Option<(f64, Option<f64>)>| {
                    side.map_or((inset, 0.0), |(w, ink)| {
                        (end_inset(inset, ink.map(px), scale), px(w))
                    })
                };
                for (name, left, right) in states {
                    let ends = [end(left), end(right)];
                    let clock = px(60.0);
                    let gap = px(28.0);
                    let width = closed_width(clock, gap, ends);
                    let clock_left = (width - clock) / 2.0;
                    for (side, (at, w)) in [left, right].into_iter().zip(ends) {
                        let at_scale = format!("{name} at {scale}, inset {inset}");
                        // Ink at least 6 px (scaled, whole) from the end, a cover at the island's inset.
                        if let Some((_, Some(ink))) = side {
                            assert!(
                                at + px(ink) >= (MIN_INK * scale).round() - 1e-9,
                                "{at_scale}"
                            );
                        }
                        if let Some((_, None)) = side {
                            assert_eq!(at, inset, "{at_scale}");
                        }
                        // Never into the clock's room: its gap kept.
                        assert!(at + w + gap <= clock_left + 1e-9, "{at_scale}");
                    }
                }
            }
        }
    }

    /// Every display, Windows scale, Text size and the settings that change the island's size: the island and its
    /// window within the screen, every page's tallest and widest within the window, the header never over itself,
    /// Home's cards never under their least.
    #[test]
    fn every_page_fits_its_window_and_the_screen_at_every_scale_and_text_size() {
        use crate::header;
        use crate::home::{self, CALENDAR, CARD, MUSIC};
        // Home's cards: all of them (a song on), or Settings' own four.
        let all = vec![MUSIC, CARD, CARD, CARD, CALENDAR, CARD, CARD, CARD];
        let picked = vec![CARD, CARD, CARD, CALENDAR];
        // Each page's least width: the island's own, the Calendar's add row and the lyrics at their widest.
        let pages = [OPEN_WIDTH, LYRICS_WIDTH];
        let mut checked = 0;
        for (logical_w, logical_h) in [
            (1280.0_f64, 720.0_f64),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (1920.0, 1200.0),
            (2560.0, 1440.0),
            (3840.0, 2160.0),
        ] {
            for percent in [100.0, 125.0, 150.0, 175.0, 200.0] {
                let dpi = percent / 100.0;
                let display = ((logical_w * dpi).round(), (logical_h * dpi).round());
                for text in [1.0, 1.25, 1.5] {
                    for shape in [Shape::Notch, Shape::Pill] {
                        for (voice, tall) in [(true, true), (false, false), (true, false)] {
                            for (home, few, icon_only) in [
                                (Some(&all), false, false),
                                (Some(&all), false, true),
                                (Some(&picked), true, false),
                                (None, true, true),
                            ] {
                                let settings = Settings {
                                    shape,
                                    voice_assistant: voice,
                                    tall_notifications: tall,
                                    icon_only_tabs: icon_only,
                                    ..Settings::default()
                                };
                                let at = format!(
                                    "{logical_w}x{logical_h} {percent}% text {text} {shape:?} voice {voice} \
                                     tall {tall} home {} few {few} icons {icon_only}",
                                    home.is_some()
                                );
                                let scale = scale(dpi, display, text, room(&settings));
                                let screen = (display.0 / scale, display.1 / scale);
                                let (w, h) = window(&settings, screen, home.map(|c| &c[..]));
                                // The window within the screen.
                                let px = pixels((w, h), scale, display);
                                assert!(
                                    f64::from(px.0) <= display.0 && f64::from(px.1) <= display.1,
                                    "{at}: window {px:?} on {display:?}"
                                );
                                let shoulder = if shape == Shape::Pill {
                                    0.0
                                } else {
                                    OPEN_SHOULDER
                                };
                                let open = target(State::Open, &settings, 0.0);
                                let half = screen.1 / 2.0;
                                // Each page's tallest, as `Island::target_for` grows it, held with the springs'
                                // overshoot.
                                let mut tallest = vec![("open", open.height)];
                                tallest.push((
                                    "calendar",
                                    open.height
                                        + crate::calendar::page_growth(
                                            0.0,
                                            Some(crate::calendar::most_growth(
                                                crate::calendar::SMALL_LINE,
                                            )),
                                            0.0,
                                            half - open.height,
                                        ),
                                ));
                                if tall {
                                    tallest.push((
                                        "notifications",
                                        open.height + notification_growth(open.height, screen.1),
                                    ));
                                }
                                if voice {
                                    tallest.push(("assistant", VOICE_TALLEST));
                                }
                                let tabs = if few { 4 } else { 11 };
                                let parts = header::Parts {
                                    tabs,
                                    longest_name: 84.0,
                                    time: 66.0,
                                    day_long: 76.0,
                                    day_short: 46.0,
                                    ring: true,
                                    assistant: voice,
                                    capture: !few,
                                    icon_only,
                                    bars: true,
                                    dots: 2.0 * crate::privacy::DOT + crate::privacy::DOT_SPACING,
                                };
                                let mut widest = vec![
                                    ("alert", ASKING_MAX_WIDTH + 2.0 * ALERT_SHOULDER),
                                    (
                                        "assistant",
                                        crate::voice::ANSWER_WIDTH + 2.0 * ALERT_SHOULDER,
                                    ),
                                ];
                                for least in pages {
                                    let fit = header::fit(&parts, least, LYRICS_WIDTH);
                                    assert!(
                                        header::width(
                                            &parts, fit.day, fit.bars, fit.ring, fit.name
                                        ) <= fit.width,
                                        "{at}: header over itself at {least}: {fit:?}"
                                    );
                                    widest.push(("page", fit.width + 2.0 * shoulder));
                                }
                                if let Some(cards) = home {
                                    // Home as `Island::home_layout` and `home_widest` lay it out.
                                    let most_rows =
                                        home::most_rows(half - open.height, PAGE_HEIGHT);
                                    let room_w = f64::from(px.0) / scale - 2.0 * shoulder;
                                    let widest_home = home::widest(screen.0, shoulder)
                                        .min(2.0 * (room_w / 2.0).floor());
                                    let (width, counts) =
                                        home::rows(cards, 0.0, widest_home, most_rows);
                                    // Whole cards left out only past the rows the display's top half holds.
                                    assert!(
                                        counts.iter().sum::<usize>() == cards.len()
                                            || counts.len() == most_rows,
                                        "{at}: Home left cards out: {counts:?}"
                                    );
                                    let fit =
                                        header::fit(&parts, width, widest_home.max(OPEN_WIDTH));
                                    assert!(
                                        header::width(
                                            &parts, fit.day, fit.bars, fit.ring, fit.name
                                        ) <= fit.width,
                                        "{at}: Home's header over itself: {fit:?}"
                                    );
                                    let mut start = 0;
                                    for &n in &counts {
                                        let row = &cards[start..start + n];
                                        start += n;
                                        let placed = home::place(
                                            row,
                                            fit.width - 2.0 * PAGE_INSET,
                                            home::GAP,
                                        );
                                        assert!(
                                            placed
                                                .iter()
                                                .zip(row)
                                                .all(|(w, [least, _])| w >= least),
                                            "{at}: a Home card under its least: {placed:?}"
                                        );
                                    }
                                    widest.push(("home", fit.width + 2.0 * shoulder));
                                    tallest.push((
                                        "home",
                                        open.height + home::rows_height(counts.len(), PAGE_HEIGHT),
                                    ));
                                }
                                for (page, width) in widest {
                                    // Within the window, and clear of the screen's sides.
                                    assert!(width <= w, "{at}: {page} {width} wider than {w}");
                                    assert!(
                                        width <= screen.0 - home::EDGE,
                                        "{at}: {page} {width} off a {} screen",
                                        screen.0
                                    );
                                }
                                for (page, height) in tallest {
                                    assert!(
                                        height * OVERSHOOT <= h + 1e-9,
                                        "{at}: {page} {height} cut by a {h} window"
                                    );
                                }
                                checked += 1;
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(checked, 6 * 5 * 3 * 2 * 3 * 4);
    }

    #[test]
    fn a_song_alert_keeps_a_notifications_width() {
        // A short song: as wide as a notification's alert, not its words.
        assert_eq!(alert_width(186.0, true), SONG_ALERT_LEAST);
        // A long one: as wide as it is, up to the alerts' widest as before.
        assert_eq!(alert_width(ALERT_MAX_WIDTH, true), ALERT_MAX_WIDTH);
        const { assert!(SONG_ALERT_LEAST < ALERT_MAX_WIDTH) };
        // Every other alert as its words make it.
        assert_eq!(alert_width(186.0, false), 186.0);
    }
}
