// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Home page's rules, platform-free: a card for each page picked in Settings → Pages → Home whose tab is on, in
//! one row in the tabs' order, and how wide the open island is for them. Home is the one page that may make the island wider than its share of the screen
//! (`layout::OPEN_SHARE`): as wide as its cards need, within the display, whole cards left out from the end of the
//! order where they don't fit (never clipped, shrunk or scrolled). Drawn by `win/pages/home.rs`.

use crate::layout::{OPEN_WIDTH, PAGE_INSET};

/// Each card's least and preferred widths, in CSS pixels (homeRules.js's WIDTHS): never narrower than its least (a
/// card that doesn't fit goes whole), grown towards its preferred as the room allows. A regular card's 10 px
/// padding leaves it 132 px inside: a caption and its count, the timer's two buttons, a battery's 100% beside a
/// device's name; the calendar's month needs seven days of 20 px; the music card, the seekbar between both times
/// and the three buttons.
pub const CARD: [f64; 2] = [152.0, 168.0];
pub const CALENDAR: [f64; 2] = [164.0, 176.0];
pub const MUSIC: [f64; 2] = [224.0, 256.0];
/// The room between cards, their corners and the room inside them.
pub const GAP: f64 = 8.0;
pub const RADIUS: f64 = 12.0;
pub const PADDING: f64 = 10.0;
/// The least room left between the open island (shoulders and all) and the display's sides, together (twice
/// homeRules.js's SIDE_ROOM).
pub const EDGE: f64 = 32.0;

/// The widest Home may make the island on a display `display` CSS pixels wide, with `shoulder` on each side
/// (homeRules.js's `islandRoom`). The springs' overshoot past it is held at the window's edge (`Island::outline`).
pub fn widest(display: f64, shoulder: f64) -> f64 {
    let most = display - EDGE - 2.0 * shoulder;
    2.0 * (most / 2.0).floor()
}

/// How wide the island's window is for Home on a display `display` CSS pixels wide, the island's shoulders
/// `shoulder` (none on a pill): room for the row the cards Settings lets Home show make at their preferred widths,
/// within the display's widest; the shoulders and the springs' overshoot; never wider than the display. Made once
/// for those cards, whichever of them come and go (a song's).
pub fn window(cards: &[[f64; 2]], display: f64, shoulder: f64) -> f64 {
    let body = preferred_row(cards)
        .max(OPEN_WIDTH)
        .min(self::widest(display, shoulder));
    ((body + 2.0 * shoulder) * crate::layout::OVERSHOOT + 2.0).min(display)
}

/// How wide the row of `cards` is at their least, with the page's room at each side.
pub fn row(cards: &[[f64; 2]]) -> f64 {
    2.0 * PAGE_INSET
        + cards.iter().map(|[least, _]| least).sum::<f64>()
        + GAP * cards.len().saturating_sub(1) as f64
}

/// How Home lays out `cards` (in the tabs' order): how wide the island is, and how many cards go in each row, top
/// to bottom (homeRules.js's `homeLayout`). One row; more only where the cards don't fit `widest` at their least,
/// as few as do, as even as can be (an earlier row taking the extra card: 5 in two rows are 3 + 2). Cards are left
/// out, from the end, only past `most_rows`, the rows the display's height allows (the Taller page's limit: its top
/// half). The island as wide as its widest row with its cards at their preferred widths (within `widest`),
/// at least the open island's own width and the header's (`header`); even, so it is centred to the pixel.
pub fn rows(cards: &[[f64; 2]], header: f64, widest: f64, most_rows: usize) -> (f64, Vec<usize>) {
    let most_rows = most_rows.max(1);
    let fits = |count: usize, rows: usize| {
        let mut at = 0;
        balanced(count, rows).iter().all(|&n| {
            let chunk = &cards[at..at + n];
            at += n;
            n <= 1 || row(chunk) <= widest
        })
    };
    // The fewest rows `count` cards take, each fitting.
    let layout = |count: usize| (1..=count.max(1)).find(|&rows| fits(count, rows));
    // Too many rows for the display: as many cards as its rows hold, the rest left out from the end.
    let kept = (0..=cards.len())
        .rev()
        .find(|&count| layout(count).is_some_and(|rows| rows <= most_rows))
        .unwrap_or(0);
    let counts = balanced(kept, layout(kept).unwrap_or(1));
    let mut at = 0;
    let widest_row = counts
        .iter()
        .map(|&n| {
            let chunk = &cards[at..at + n];
            at += n;
            preferred_row(chunk)
        })
        .fold(0.0, f64::max);
    let wanted = widest_row.max(OPEN_WIDTH).max(header);
    let width = 2.0 * (wanted.min(widest.max(OPEN_WIDTH)) / 2.0).ceil();
    (width, counts)
}

/// How wide the row of `cards` is at their preferred widths, with the page's room at each side.
fn preferred_row(cards: &[[f64; 2]]) -> f64 {
    2.0 * PAGE_INSET
        + cards.iter().map(|[_, preferred]| preferred).sum::<f64>()
        + GAP * cards.len().saturating_sub(1) as f64
}

/// `count` cards in `rows` rows, as even as can be, an earlier row taking the extra one; no empty row.
pub fn balanced(count: usize, rows: usize) -> Vec<usize> {
    let rows = rows.clamp(1, count.max(1));
    (0..rows)
        .map(|at| count / rows + usize::from(at < count % rows))
        .filter(|&n| n > 0)
        .collect()
}

/// How much taller the open island is for `rows` rows of cards (`page` tall each, GAP between them).
pub fn rows_height(rows: usize, page: f64) -> f64 {
    rows.saturating_sub(1) as f64 * (page + GAP)
}

/// How many rows of cards `page` tall the display allows, `room` the height its top half has left past the open
/// island's own (the Taller page's limit).
pub fn most_rows(room: f64, page: f64) -> usize {
    1 + (room.max(0.0) / (page + GAP)).floor() as usize
}

/// The cards' widths across `room` (whole pixels, `gap` between them; `cards` their least and preferred, in the
/// same pixels) (homeRules.js's `placeCards`): each grown towards its preferred first, in even shares, then what
/// is left shared out, so the row reaches both sides exactly.
pub fn place(cards: &[[f64; 2]], room: f64, gap: f64) -> Vec<f64> {
    let mut sizes: Vec<f64> = cards.iter().map(|[least, _]| least.round()).collect();
    let natural = sizes.iter().sum::<f64>() + gap * cards.len().saturating_sub(1) as f64;
    let mut over = room - natural;
    let mut growing: Vec<usize> = (0..cards.len()).collect();
    while over > 0.0 && !growing.is_empty() {
        let share = (over / growing.len() as f64).floor();
        if share == 0.0 {
            break;
        }
        for &at in &growing {
            let take = share.min(cards[at][1].round() - sizes[at]).max(0.0);
            sizes[at] += take;
            over -= take;
        }
        growing.retain(|&at| sizes[at] < cards[at][1].round());
    }
    let count = sizes.len();
    for (at, size) in sizes.iter_mut().enumerate() {
        let extra = (over / (count - at) as f64).round();
        over -= extra;
        *size += extra;
    }
    sizes
}

/// The most of `words` that fit before an ellipsis, as `fits` says of a line: "the first words…", ending after a
/// whole word; none when not even the first word does.
pub fn words_before_ellipsis(words: &[&str], fits: impl Fn(&str) -> bool) -> Option<String> {
    (1..=words.len())
        .rev()
        .map(|take| format!("{}\u{2026}", words[..take].join(" ")))
        .find(|line| fits(line))
}

/// Which page the island opens on: a call's while there is one, the Notifications page while notifications came
/// unseen, else Home (when it is turned on; else the page last shown).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landing {
    Call,
    Notifications,
    Home,
    Kept,
}

pub fn landing(home: bool, call: bool, unseen: bool) -> Landing {
    match () {
        _ if call => Landing::Call,
        _ if unseen => Landing::Notifications,
        _ if home => Landing::Home,
        _ => Landing::Kept,
    }
}

/// "+2 more" under a list of `shown` out of `total`; none when all show.
pub fn more(total: usize, shown: usize) -> Option<String> {
    (total > shown).then(|| format!("+{} more", total - shown))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{OPEN_SHOULDER, fit as display_fit};

    /// Every page's card, in Isle's own order, as a user with every page on and a song playing has them.
    fn all() -> Vec<[f64; 2]> {
        vec![MUSIC, CARD, CARD, CARD, CALENDAR, CARD, CARD, CARD]
    }

    /// The island's CSS width of a `width` × `height` display at Windows' `percent` scale, as `Island::place`
    /// works it out.
    fn display(width: f64, height: f64, percent: f64) -> f64 {
        let dpi = percent / 100.0;
        width / (dpi * display_fit(width / dpi, height / dpi))
    }

    #[test]
    fn cards_grow_to_their_preferred_first_and_reach_both_edges() {
        // Room for every card at its preferred and more: each at its preferred, then the rest shared out.
        let cards = [MUSIC, CARD, CALENDAR];
        assert_eq!(
            place(&cards, 256.0 + 168.0 + 176.0 + 16.0, 8.0),
            [256.0, 168.0, 176.0]
        );
        assert_eq!(
            place(&cards, 256.0 + 168.0 + 176.0 + 16.0 + 30.0, 8.0),
            [266.0, 178.0, 186.0]
        );
        // Less: grown in even shares, none past its preferred, none under its least.
        assert_eq!(place(&[CARD, CARD], 560.0, 8.0), [276.0, 276.0]);
        assert_eq!(
            place(&cards, 224.0 + 152.0 + 164.0 + 16.0 + 30.0, 8.0),
            [234.0, 162.0, 174.0]
        );
        assert_eq!(
            place(&cards, 224.0 + 152.0 + 164.0 + 16.0, 8.0),
            [224.0, 152.0, 164.0]
        );
        // At every scale, whole pixels, both edges reached exactly.
        for scale in [1.0_f64, 1.25, 1.5, 1.75, 2.0] {
            for count in 1..=all().len() {
                let cards: Vec<[f64; 2]> = all()[..count]
                    .iter()
                    .map(|[least, preferred]| [least * scale, preferred * scale])
                    .collect();
                let gap = (GAP * scale).round();
                let room = ((row(&all()[..count]) - 2.0 * PAGE_INSET + 143.0) * scale).round();
                let widths = place(&cards, room, gap);
                assert_eq!(widths.iter().sum::<f64>() + gap * (count - 1) as f64, room);
                assert!(widths.iter().all(|w| w.fract() == 0.0));
                assert!(
                    widths
                        .iter()
                        .zip(&cards)
                        .all(|(w, [least, _])| *w >= least.round())
                );
            }
        }
    }

    /// Each row's cards from `counts`.
    fn chunks<'a>(cards: &'a [[f64; 2]], counts: &[usize]) -> Vec<&'a [[f64; 2]]> {
        let mut at = 0;
        counts
            .iter()
            .map(|&n| {
                at += n;
                &cards[at - n..at]
            })
            .collect()
    }

    #[test]
    fn home_wraps_its_cards_into_rows_within_every_display_and_never_squeezes_one() {
        let sizes = [
            (1280.0, 720.0),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (2560.0, 1440.0),
            (3440.0, 1440.0),
            (3840.0, 2160.0),
        ];
        for (w, h) in sizes {
            for percent in [100.0, 125.0, 150.0, 175.0, 200.0] {
                let screen = display(w, h, percent);
                for shoulder in [OPEN_SHOULDER, 0.0] {
                    let most = widest(screen, shoulder);
                    for count in 1..=all().len() {
                        let cards = &all()[..count];
                        let (width, counts) = rows(cards, 640.0, most, 4);
                        let at = format!("{w}x{h} {percent}% {count} cards shoulder {shoulder}");
                        // Even, at least the open island's width, 16 px clear of the display's sides.
                        assert_eq!(width % 2.0, 0.0, "{at}");
                        assert!(width >= OPEN_WIDTH, "{at}");
                        assert!(
                            width + 2.0 * shoulder <= screen - EDGE + 1.0,
                            "{at}: {width} on {screen}"
                        );
                        // Every card shown, in order, the rows as even as can be, the earlier ones fuller.
                        assert_eq!(counts.iter().sum::<usize>(), count, "{at}");
                        assert!(
                            counts
                                .windows(2)
                                .all(|pair| pair[0] >= pair[1] && pair[0] - pair[1] <= 1)
                        );
                        // One row wherever the cards fit it at their least; more only when they must, and
                        // then as few as fit.
                        if row(cards) <= most {
                            assert_eq!(counts.len(), 1, "{at}");
                        } else {
                            let fewer = balanced(count, counts.len() - 1);
                            assert!(
                                chunks(cards, &fewer).iter().any(|chunk| row(chunk) > most),
                                "{at}: {counts:?}"
                            );
                        }
                        // Each row whole, each card at least its least, the row filling the width.
                        for chunk in chunks(cards, &counts) {
                            assert!(row(chunk) <= width, "{at}");
                            let inner = width - 2.0 * PAGE_INSET;
                            let placed = place(chunk, inner, GAP);
                            assert!(
                                placed.iter().zip(chunk).all(|(w, [least, _])| w >= least),
                                "{at}"
                            );
                            assert_eq!(
                                placed.iter().sum::<f64>() + GAP * (chunk.len() - 1) as f64,
                                inner
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_small_display_gets_a_second_row_and_cards_go_only_past_its_height() {
        let notch = |w, h, percent, most| {
            rows(
                &all(),
                640.0,
                widest(display(w, h, percent), OPEN_SHOULDER),
                most,
            )
        };
        // Eight cards: one row where the display holds them at their least (1396 px), the island as wide as the row
        // at their preferred widths (1536 px) or the display's widest.
        assert_eq!(notch(3840.0, 2160.0, 150.0, 4), (1536.0, vec![8]));
        assert_eq!(notch(1920.0, 1080.0, 100.0, 4), (1536.0, vec![8]));
        // 1500 CSS px (Windows' 150% capped to the island's share): still one row, as wide as the display allows.
        for (w, h, percent) in [(1920.0, 1080.0, 150.0), (1366.0, 768.0, 100.0)] {
            assert_eq!(notch(w, h, percent, 4), (1424.0, vec![8]));
        }
        // Narrower (1200): two rows of four, the island as wide as the first at its preferred widths (Music and
        // three: 824 px); with room for one row only, as many as it holds, the rest left out from the end.
        assert_eq!(rows(&all(), 640.0, 1200.0, 4), (824.0, vec![4, 4]));
        assert_eq!(rows(&all(), 640.0, 1200.0, 1), (1184.0, vec![6]));
        // Rows as even as can be, the earlier one taking the extra card.
        assert_eq!(balanced(7, 2), vec![4, 3]);
        assert_eq!(balanced(2, 3), vec![1, 1]);
        // The island taller by a page and the gap for each row past the first; as many rows as the half display has.
        assert_eq!(rows_height(2, 150.0), 158.0);
        assert_eq!(most_rows(157.0, 150.0), 1);
        assert_eq!(most_rows(158.0, 150.0), 2);
        // Fewer cards than 600 holds: the island keeps its own width; a wider header: as wide as it.
        assert_eq!(rows(&[CARD], 0.0, 1500.0, 4), (600.0, vec![1]));
        assert_eq!(rows(&[CARD, CARD], 701.0, 1500.0, 4).0, 702.0);
    }

    #[test]
    fn the_window_is_only_as_wide_as_home_can_grow() {
        let shoulder = OPEN_SHOULDER;
        for (w, h) in [
            (1280.0, 720.0),
            (1366.0, 768.0),
            (1920.0, 1080.0),
            (3840.0, 2160.0),
        ] {
            for percent in [100.0, 150.0] {
                let screen = display(w, h, percent);
                for count in 1..=all().len() {
                    let cards = &all()[..count];
                    let window = window(cards, screen, shoulder);
                    let at = format!("{w}x{h} {percent}% {count}");
                    assert!(window <= screen, "{at}");
                    // Room for Home with any of the cards, in any order (a song's card comes and goes).
                    for skip in 0..count {
                        let some: Vec<[f64; 2]> = (0..count)
                            .filter(|&i| i != skip)
                            .map(|i| cards[i])
                            .collect();
                        for some in [&some[..], cards] {
                            let (body, _) = rows(some, 0.0, widest(screen, shoulder), 1);
                            assert!(window >= body + 2.0 * shoulder, "{at}");
                        }
                    }
                }
            }
        }
        // Every card: room for their row at its preferred widths (1536 px) and the shoulders where the display has
        // it; else the display's own width.
        assert_eq!(
            window(&all(), display(3840.0, 2160.0, 150.0), shoulder).round(),
            1677.0
        );
        assert_eq!(
            window(&all(), display(1366.0, 768.0, 100.0), shoulder).round(),
            1500.0
        );
        // Two cards: their row at its preferred widths (472 px) is under the open island's 600: that, and the
        // shoulders.
        assert_eq!(window(&[MUSIC, CARD], 2560.0, shoulder).round(), 685.0);
    }

    #[test]
    fn the_cards_go_in_one_row_until_the_display_runs_out() {
        let cards = |n: usize| vec![CARD; n];
        let counts = |n: usize, widest: f64| rows(&cards(n), 0.0, widest, 4).1;
        // As many as the display holds at their least, all in one row: no most a row.
        for n in 1..=8 {
            assert_eq!(counts(n, 3000.0), vec![n]);
        }
        // Too narrow for them in one: as few rows as fit, balanced, the earlier taking the extra card. Five cards
        // at least take 40 + 5 × 152 + 4 × 8 = 832: in 831, two rows of three and two.
        assert_eq!(counts(5, 831.0), vec![3, 2]);
        assert_eq!(counts(5, 832.0), vec![5]);
        assert_eq!(counts(8, 671.0), vec![3, 3, 2]);
        // As wide as the row at its cards' preferred widths, within the display.
        assert_eq!(
            rows(&cards(8), 0.0, 3000.0, 4).0,
            2.0 * PAGE_INSET + 8.0 * 168.0 + 7.0 * GAP
        );
        assert_eq!(rows(&cards(8), 0.0, 1400.0, 4).0, 1400.0);
        // Home's own four (Notifications, Timer, Reminders, Calendar): one row, 744 wide where the display allows.
        let picked = [CARD, CARD, CARD, CALENDAR];
        assert_eq!(rows(&picked, 0.0, 3000.0, 4), (744.0, vec![4]));
        // Past the display's height for a second row: the first row's cards, the rest left out.
        assert_eq!(rows(&cards(8), 0.0, 671.0, 1).1, vec![3]);
        // The window as wide as all the cards' preferred widths make a row.
        assert_eq!(
            window(&all(), 3000.0, 0.0).round(),
            ((2.0 * PAGE_INSET + 256.0 + 176.0 + 6.0 * 168.0 + 7.0 * GAP)
                * crate::layout::OVERSHOOT
                + 2.0)
                .round()
        );
    }

    #[test]
    fn a_line_cut_short_ends_after_a_whole_word() {
        // Ten letters fit: "Build of…" (9), never "Build of Pi…".
        let fits = |line: &str| line.chars().count() <= 10;
        assert_eq!(
            words_before_ellipsis(&["Build", "of", "Pipeline", "done"], fits).as_deref(),
            Some("Build of\u{2026}")
        );
        assert_eq!(words_before_ellipsis(&["Unbreakablewords"], fits), None);
    }

    #[test]
    fn a_card_lists_a_few_and_says_how_many_more() {
        assert_eq!(more(5, 3).as_deref(), Some("+2 more"));
        assert_eq!(more(3, 3), None);
    }

    #[test]
    fn the_island_opens_on_home_unless_a_call_or_unseen_notifications_say_otherwise() {
        assert_eq!(landing(true, false, false), Landing::Home);
        assert_eq!(landing(true, true, true), Landing::Call);
        assert_eq!(landing(true, false, true), Landing::Notifications);
        assert_eq!(landing(false, false, false), Landing::Kept);
    }
}
