// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/// A tab's icon, the room at its sides, between the icon and the name, and between tabs (TAB_ICON in expanded.js,
/// `.isle-tab`, `.isle-tabs`).
pub const TAB_ICON: f64 = 16.0;
pub const TAB_PADDING: f64 = 10.0;
pub const TAB_LABEL_GAP: f64 = 6.0;
pub const TAB_SPACING: f64 = 2.0;
/// Every tab's height (`.isle-tab`: its 18 px box and 4 px above and below).
pub const TAB_HEIGHT: f64 = 26.0;

/// The gear's icon (GEAR_ICON in widgets.js), 4 px round it its button; the assistant's and capture's the same.
pub const GEAR_ICON: f64 = 15.0;
/// Between the clock's parts (`.isle-header-clock`), and between the status items (`.isle-header-status`).
pub const SPACING: f64 = 8.0;
pub const STATUS_SPACING: f64 = 10.0;
/// The timer's ring; the music's four bars in a row (3 px each, 2 px apart).
pub const RING: f64 = 15.0;
pub const BARS: f64 = 18.0;
/// The page's edges, where the first tab starts and the gear's icon ends.
const INSET: f64 = crate::layout::PAGE_INSET;
/// The least room between the tabs and the status (HEADER_GAP in expanded.js).
const GAP: f64 = 16.0;

/// Whether a tick of the Music page's song times needs only the seekbar's strip drawn again: not while the header
/// counts the seconds too, its timer ring filling while a session runs (then the whole island is drawn, as before).
pub fn tick_draws_strip_only(ring_running: bool) -> bool {
    !ring_running
}

/// How the day is written: "Thu 26 Nov", "Thu 26", or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    Long,
    Short,
    Gone,
}

/// What the header has to show, each as wide as it is drawn (0 or false: not there).
#[derive(Debug, Clone, Copy, Default)]
pub struct Parts {
    pub tabs: usize,
    /// The widest tab's name, its words alone.
    pub longest_name: f64,
    /// The time with its AM or PM.
    pub time: f64,
    pub day_long: f64,
    pub day_short: f64,
    pub ring: bool,
    pub assistant: bool,
    /// The capture button (Settings → Capture button).
    pub capture: bool,
    /// The wallpaper switcher button (Settings → Wallpaper).
    pub wallpaper: bool,
    /// Icon-only tabs (Settings): no tab says its name, the open one too.
    pub icon_only: bool,
    pub bars: bool,
    /// The privacy dots in a row.
    pub dots: f64,
}

/// What of it is shown, and how wide the island is for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub width: f64,
    pub day: Day,
    pub bars: bool,
    pub ring: bool,
    /// The open tab says its name.
    pub name: bool,
    /// The wallpaper button fits in the header.
    pub wallpaper: bool,
}

/// The header's width with `day`, and the bars, the ring and the open tab's name or not.
pub(crate) fn width(parts: &Parts, day: Day, bars: bool, ring: bool, name: bool) -> f64 {
    let tabs = parts.tabs as f64;
    let mut left = tabs * (2.0 * TAB_PADDING + TAB_ICON) + (tabs - 1.0).max(0.0) * TAB_SPACING;
    if name && !parts.icon_only && parts.longest_name > 0.0 {
        left += TAB_LABEL_GAP + parts.longest_name;
    }
    // From the right: the gear, the time, the day, the ring, then the status items (as `draw_header` places them).
    let mut right = GEAR_ICON + SPACING + 4.0 + parts.time;
    right += match day {
        Day::Long if parts.day_long > 0.0 => SPACING + parts.day_long,
        Day::Short if parts.day_short > 0.0 => SPACING + parts.day_short,
        _ => 0.0,
    };
    if ring && parts.ring {
        right += SPACING + RING;
    }
    let mut gap = SPACING;
    if parts.assistant {
        right += SPACING + GEAR_ICON + 8.0;
        gap = STATUS_SPACING;
    }
    if parts.capture {
        right += gap + GEAR_ICON + 8.0;
        gap = STATUS_SPACING;
    }
    if parts.wallpaper {
        right += gap + GEAR_ICON + 8.0;
        gap = STATUS_SPACING;
    }
    if bars && parts.bars {
        right += gap + BARS;
        gap = STATUS_SPACING;
    }
    if parts.dots > 0.0 {
        right += gap + parts.dots;
    }
    2.0 * INSET + left + GAP + right
}

/// How the header fits an island at least `least` wide (its page's own width) and at most `most` (the widest its window
/// lets it be). The island widens first.
pub fn fit(parts: &Parts, least: f64, most: f64) -> Fit {
    let most = most.max(least);
    let tries = [
        (Day::Long, true, true, true, true),
        (Day::Short, true, true, true, true),
        (Day::Gone, true, true, true, true),
        (Day::Gone, false, true, true, true),
        (Day::Gone, false, false, true, true),
        (Day::Gone, false, false, false, true),
        (Day::Gone, false, false, false, false),
    ];
    let mut fitted = None;
    for (day, bars, ring, name, wallpaper) in tries {
        let candidate = Parts {
            wallpaper: parts.wallpaper && wallpaper,
            ..*parts
        };
        let needs = width(&candidate, day, bars, ring, name);
        fitted = Some(Fit {
            width: needs.ceil().clamp(least, most),
            day,
            bars,
            ring,
            name: name && !parts.icon_only,
            wallpaper: candidate.wallpaper,
        });
        if needs <= most {
            break;
        }
    }
    fitted.unwrap_or(Fit {
        width: least,
        day: Day::Gone,
        bars: false,
        ring: false,
        name: false,
        wallpaper: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_timer_ring_is_drawn_with_each_tick() {
        // The Music page's tick drew only the seekbar's strip, and the header's timer ring stood still until
        // something else drew the island: with a session running, the whole island is drawn again.
        assert!(!tick_draws_strip_only(true));
        assert!(tick_draws_strip_only(false));
    }

    /// About as Segoe UI Variable measures them at 13 px: "Notifications", "10:25 PM", "Wed 30 Sep", "Wed 30".
    fn parts(tabs: usize) -> Parts {
        Parts {
            tabs,
            longest_name: 82.0,
            time: 58.0,
            day_long: 70.0,
            day_short: 44.0,
            ring: false,
            assistant: true,
            capture: false,
            wallpaper: false,
            icon_only: false,
            bars: false,
            dots: 0.0,
        }
    }

    #[test]
    fn a_few_tabs_fit_the_island_as_it_is() {
        let fit = fit(&parts(5), 600.0, 720.0);
        assert_eq!(
            fit,
            Fit {
                width: 600.0,
                day: Day::Long,
                bars: true,
                ring: true,
                name: true,
                wallpaper: false,
            }
        );
    }

    #[test]
    fn the_island_widens_before_anything_goes() {
        // Eight tabs with the day written out: wider than 600, within the window.
        let fit = fit(&parts(8), 600.0, 720.0);
        assert!(fit.width > 600.0 && fit.width <= 720.0, "{fit:?}");
        assert_eq!((fit.day, fit.name), (Day::Long, true));
    }

    #[test]
    fn what_matters_least_gives_way_first() {
        // Every tab there is, a session on, a song, the camera and the microphone in use.
        let crowded = Parts {
            ring: true,
            capture: true,
            bars: true,
            dots: 22.0,
            ..parts(10)
        };
        let all = fit(&crowded, 600.0, 2000.0);
        assert_eq!(
            (all.day, all.bars, all.ring, all.name),
            (Day::Long, true, true, true)
        );
        let mut last = all.width;
        let mut seen = Vec::new();
        // Less and less room: each step takes away one more thing, never puts one back, and always fits.
        let bare = width(&crowded, Day::Gone, false, false, false).ceil() as usize;
        for most in (bare..=all.width as usize).rev().step_by(10) {
            let fit = fit(&crowded, 600.0, most as f64);
            assert!(fit.width <= most as f64, "{most}: {fit:?}");
            assert!(
                width(&crowded, fit.day, fit.bars, fit.ring, fit.name) <= most as f64,
                "{most}: {fit:?} overlaps"
            );
            assert!(fit.width <= last);
            last = fit.width;
            let state = (fit.day, fit.bars, fit.ring, fit.name);
            if seen.last() != Some(&state) {
                seen.push(state);
            }
        }
        assert_eq!(
            seen,
            [
                (Day::Long, true, true, true),
                (Day::Short, true, true, true),
                (Day::Gone, true, true, true),
                (Day::Gone, false, true, true),
                (Day::Gone, false, false, true),
                (Day::Gone, false, false, false),
            ][..seen.len()]
        );
        // At the narrowest it can be, ten tabs still show the time, the assistant, the gear and the dots.
        let least = fit(&crowded, 600.0, bare as f64);
        assert!(width(&crowded, least.day, least.bars, least.ring, least.name) <= bare as f64);
        // Without the capture button (as it comes), they fit the island's own 600, as before it.
        let plain = Parts {
            capture: false,
            ..crowded
        };
        let least = fit(&plain, 600.0, 600.0);
        assert!(width(&plain, least.day, least.bars, least.ring, least.name) <= 600.0);
    }

    #[test]
    fn property_fit_never_exceeds_max_or_drops_below_min() {
        let mut rng = 0x151E_0007_u64;
        let mut next = || {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            rng
        };
        for _ in 0..300 {
            let tabs = (next() % 10 + 1) as usize;
            let p = Parts {
                tabs,
                longest_name: (next() % 120) as f64,
                time: 40.0 + (next() % 40) as f64,
                day_long: 50.0 + (next() % 40) as f64,
                day_short: 30.0 + (next() % 30) as f64,
                ring: (next() & 1) == 1,
                assistant: (next() & 1) == 1,
                capture: (next() & 1) == 1,
                wallpaper: (next() & 1) == 1,
                icon_only: (next() & 1) == 1,
                bars: (next() & 1) == 1,
                dots: (next() % 30) as f64,
            };
            let least = 400.0 + (next() % 300) as f64;
            let most = least + (next() % 800) as f64;
            let f = fit(&p, least, most);
            assert!(f.width >= least && f.width <= most);
        }
    }

    #[test]
    fn icon_only_tabs_keep_the_island_narrow_and_never_say_a_name() {
        // Every tab there is (eleven with Home and a call), a session, a song, the camera and the microphone, the
        // capture button and the assistant.
        let crowded = Parts {
            ring: true,
            capture: true,
            bars: true,
            dots: 22.0,
            ..parts(11)
        };
        let named = fit(&crowded, 600.0, 720.0);
        let icons = fit(
            &Parts {
                icon_only: true,
                ..crowded
            },
            600.0,
            720.0,
        );
        // No name, the open tab's either; what the named header shows takes less room without the names.
        let icon_parts = Parts {
            icon_only: true,
            ..crowded
        };
        assert!(!icons.name);
        assert!(
            width(&icon_parts, named.day, named.bars, named.ring, false)
                <= width(&crowded, named.day, named.bars, named.ring, named.name)
        );
        // What it says it shows fits the width it takes: nothing overlaps.
        assert!(width(&icon_parts, icons.day, icons.bars, icons.ring, icons.name) <= icons.width);
        // Five tabs: the island's own 600, with the long day, the bars and the ring.
        let few = fit(
            &Parts {
                icon_only: true,
                ..parts(5)
            },
            600.0,
            720.0,
        );
        assert_eq!((few.width, few.day, few.name), (600.0, Day::Long, false));
        // Off: as before, the open tab named.
        assert!(fit(&parts(5), 600.0, 720.0).name);
    }

    #[test]
    fn icon_only_tabs_keep_their_size_and_only_lose_the_name() {
        // Every tab as it is (its icon 10 px in): the open one's pill round its icon alone, no gap, no name, so
        // the header is narrower by exactly the longest name and its gap.
        let named = parts(8);
        let icons = Parts {
            icon_only: true,
            ..named
        };
        assert_eq!(
            width(&named, Day::Long, true, true, true) - width(&icons, Day::Long, true, true, true),
            TAB_LABEL_GAP + named.longest_name
        );
        assert_eq!(
            width(&icons, Day::Long, true, true, true),
            width(&named, Day::Long, true, true, false)
        );
        // Eight tabs and the assistant: the island's own 600 with the day written out, where the named tabs widen
        // it.
        assert_eq!(
            (
                fit(&icons, 600.0, 720.0).width,
                fit(&icons, 600.0, 720.0).day
            ),
            (600.0, Day::Long)
        );
        assert!(fit(&named, 600.0, 720.0).width > 600.0);
        // The lyrics' 720 stays the lyrics' 720.
        assert_eq!(fit(&icons, 720.0, 720.0).width, 720.0);
    }

    #[test]
    fn wallpaper_button_adds_its_own_header_space() {
        let off = parts(5);
        let on = Parts {
            wallpaper: true,
            ..off
        };
        assert_eq!(
            width(&on, Day::Long, true, true, true) - width(&off, Day::Long, true, true, true),
            STATUS_SPACING + GEAR_ICON + 8.0
        );
        // When extremely crowded (all 12 tabs + assistant + capture + wallpaper + dots), wallpaper yields last.
        let crowded = Parts {
            tabs: 12,
            assistant: true,
            capture: true,
            wallpaper: true,
            bars: true,
            ring: true,
            dots: 22.0,
            ..off
        };
        let tight = fit(&crowded, 600.0, 720.0);
        let check = Parts {
            wallpaper: tight.wallpaper,
            ..crowded
        };
        assert!(width(&check, tight.day, tight.bars, tight.ring, tight.name) <= tight.width);
    }
}
