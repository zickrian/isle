// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::{HashMap, HashSet};

use isle_core::agents::clip;

/// At most this many are kept, the newest; Windows keeps the rest in its own list.
pub const KEPT: usize = 50;

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A notification's own button, as far as Isle can press it for the user: one that opens `link`, or (no link) one
/// that only puts the notification away. What only its app can answer is never listed (see toast.rs).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Button {
    pub label: String,
    pub link: String,
}

/// Buttons that turn something down, never the one to press (alerts.js's DECLINING).
const DECLINING: [&str; 14] = [
    "decline", "reject", "deny", "dismiss", "cancel", "ignore", "hang up", "end call", "not now",
    "close", "tolak", "abaikan", "batal", "tutup",
];

/// The button to press among `buttons`: the last, as GNOME's banner has it, unless it turns something down; then
/// the last that doesn't. None where every one does.
pub fn main_button(buttons: &[Button]) -> Option<usize> {
    buttons.iter().rposition(|button| {
        let label = button.label.trim().to_lowercase();
        !button.link.is_empty()
            && !DECLINING.iter().any(|no| {
                label
                    .strip_prefix(no)
                    .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
            })
    })
}

/// One notification, as a card shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    /// Windows' number for it, to remove it or open it.
    pub id: u32,
    /// The app's own id (its AppUserModelId), to open it and to know its logo; empty when Windows gives none.
    pub app: String,
    pub app_name: String,
    /// On one line: the notification's title, else its app's name.
    pub title: String,
    /// What it says, on one line (the card wraps it).
    pub body: String,
    /// When it came, in Unix milliseconds, and the day that was where Isle is (0 is Sunday; 1 to 12).
    pub at_ms: i64,
    pub weekday: u32,
    pub day: u32,
    pub month: u32,
    /// The picture that leads it, by the name it is kept under: its app's logo (the app's id), or the
    /// notification's own (a sender's face).
    pub logo: String,
    /// What a click on it opens when the notification says so itself (a link Windows hands to an app); empty: its
    /// app is opened.
    pub link: String,
    /// Its own buttons, those Isle can press.
    pub buttons: Vec<Button>,
    /// An alarm, a reminder, a call, or marked urgent by its app: shown though Do Not Disturb is on, in red, longer.
    pub urgent: bool,
}

/// `text` on one line, its runs of spaces and line breaks one space each (as GNOME's `replace(/\s+/g, ' ')`).
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A title or body is cut to this many characters: far more than a card's three lines or an alert's show, and every
/// card and alert lays out all it is given.
const MOST_CHARS: usize = 2000;

/// A notification's title and body from its texts, as Windows' toasts have them: the first is the title, the rest
/// what it says (one line each, joined); no title, its app's name.
pub fn texts(texts: &[String], app_name: &str) -> (String, String) {
    let title = texts.first().map(|t| one_line(t)).unwrap_or_default();
    let body = one_line(&texts.iter().skip(1).cloned().collect::<Vec<_>>().join("\n"));
    let title = if title.is_empty() {
        one_line(app_name)
    } else {
        title
    };
    (clip(&title, MOST_CHARS), clip(&body, MOST_CHARS))
}

/// WinRT's time (100 ns since 1601, UTC) in Unix milliseconds.
pub fn unix_ms(universal: i64) -> i64 {
    (universal - 116_444_736_000_000_000) / 10_000
}

/// How long ago it came, `elapsed_ms` before now: "now", "5m", "2h", within the week its day ("Mon"), older its
/// date ("12 Oct").
pub fn ago(elapsed_ms: i64, weekday: u32, day: u32, month: u32) -> String {
    let minutes = elapsed_ms.div_euclid(60_000);
    if minutes < 1 {
        "now".to_owned()
    } else if minutes < 60 {
        format!("{minutes}m")
    } else if minutes < 24 * 60 {
        format!("{}h", minutes / 60)
    } else if minutes < 6 * 24 * 60 {
        DAYS[weekday as usize % 7].to_owned()
    } else {
        format!("{day} {}", MONTHS[(month as usize + 11) % 12])
    }
}

/// The notifications as last read, and which of them nobody has seen yet.
#[derive(Debug, Default)]
pub struct List {
    items: Vec<Item>,
    unseen: HashSet<u32>,
    /// Whether Windows' list has been read once: those there at the first read came before Isle looked.
    read: bool,
    /// Those put away here (number and arrival) that Windows' list still held at the last read: a read made before
    /// Windows let them go must neither bring them back nor make them new.
    gone: HashSet<(u32, i64)>,
}

impl List {
    /// Newest first, at most KEPT.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Whether Windows' list has been read yet (before, there is nothing to say: not even that it is empty).
    pub fn read(&self) -> bool {
        self.read
    }

    /// A new read of Windows' list; the ones new since the last, oldest first (each an alert, in the order they
    /// came). At the first read none is new: they were there before Isle.
    pub fn update(&mut self, mut items: Vec<Item>) -> Vec<Item> {
        self.gone
            .retain(|gone| items.iter().any(|i| (i.id, i.at_ms) == *gone));
        items.retain(|i| !self.gone.contains(&(i.id, i.at_ms)));
        items.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then(b.id.cmp(&a.id)));
        items.truncate(KEPT);
        let known: HashMap<u32, i64> = self.items.iter().map(|i| (i.id, i.at_ms)).collect();
        // A full list ends on its oldest: one older than that was there already, under it, and comes up only as a
        // newer one goes (cleared in Windows' own list).
        let floor = (self.items.len() >= KEPT)
            .then(|| self.items.last().map(|i| (i.at_ms, i.id)))
            .flatten();
        // One whose number is known but that came again since (an app replacing its own, Windows keeping the
        // number) is new too: Windows shows it again.
        let fresh = |i: &Item| match known.get(&i.id) {
            Some(&at) => i.at_ms > at,
            None => floor.is_none_or(|floor| (i.at_ms, i.id) > floor),
        };
        let mut new: Vec<Item> = if self.read {
            items.iter().filter(|i| fresh(i)).cloned().collect()
        } else {
            Vec::new()
        };
        new.reverse();
        self.read = true;
        self.unseen.extend(new.iter().map(|i| i.id));
        let present: HashSet<u32> = items.iter().map(|i| i.id).collect();
        self.unseen.retain(|id| present.contains(id));
        self.items = items;
        new
    }

    /// Whether some have not been seen (the tab's dot, the closed island's).
    pub fn unseen(&self) -> bool {
        !self.unseen.is_empty()
    }

    /// How many have not been seen.
    pub fn unseen_count(&self) -> usize {
        self.unseen.len()
    }

    /// `id` was seen (its alert shown, or Windows showed its own banner).
    pub fn see(&mut self, id: u32) {
        self.unseen.remove(&id);
    }

    /// All seen (the page on screen); whether that changed anything.
    pub fn see_all(&mut self) -> bool {
        let any = !self.unseen.is_empty();
        self.unseen.clear();
        any
    }

    /// `id` is gone (opened or put away from the page): taken off at once, before Windows says so.
    pub fn remove(&mut self, id: u32) -> bool {
        self.unseen.remove(&id);
        let Some(at) = self.items.iter().position(|i| i.id == id) else {
            return false;
        };
        let item = self.items.remove(at);
        self.gone.insert((item.id, item.at_ms));
        true
    }

    /// All gone (Clear).
    pub fn clear(&mut self) {
        self.gone
            .extend(self.items.drain(..).map(|i| (i.id, i.at_ms)));
        self.unseen.clear();
    }

    pub fn get(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }
}

/// `items` (newest first) as the list shows them (notificationRules.js's `listOrder`): urgent ones first, newest
/// first within each kind.
pub fn list_order(items: &[Item]) -> Vec<&Item> {
    let (urgent, rest): (Vec<&Item>, Vec<&Item>) = items.iter().partition(|item| item.urgent);
    urgent.into_iter().chain(rest).collect()
}

/// The word over each card of a list in `list_order`, by its place, from whether each is `urgent`
/// (notificationRules.js's `groupCaptions`): "Now" over the first that is not, in a list that holds both kinds;
/// urgent ones need no word, they are red. (Windows tells no low urgency apart: there is no "Earlier".)
pub fn captions(urgent: &[bool]) -> Vec<Option<&'static str>> {
    let mixed = urgent.contains(&true) && urgent.contains(&false);
    urgent
        .iter()
        .enumerate()
        .map(|(at, &is)| (mixed && !is && (at == 0 || urgent[at - 1])).then_some("Now"))
        .collect()
}

/// A card or an alert dragged aside to put it away (pages/notifications.js's swipe and alertSwipeRules.js): it
/// follows the pointer after `SWIPE_START` of mostly sideways travel (CSS px), fading by `SWIPE_FADE` over its
/// whole width.
pub const SWIPE_START: f64 = 10.0;
pub const SWIPE_FADE: f64 = 0.65;
/// A card goes, let go past this share of its width to the right; an alert, past this share either way.
pub const CARD_SHARE: f64 = 0.5;
pub const ALERT_SHARE: f64 = 0.4;

/// Whether a drag that has come (`dx`, `dy`) from its press is a swipe yet: none before `SWIPE_START * scale`,
/// then `Some(true)` for one mostly sideways (to the right only, unless `both`), `Some(false)` for any other
/// (a scroll, a click that slipped).
pub fn swipe_starts(dx: f64, dy: f64, scale: f64, both: bool) -> Option<bool> {
    if dx.hypot(dy) < SWIPE_START * scale {
        return None;
    }
    Some(dx.abs() >= dy.abs() && (both || dx > 0.0))
}

/// Whether what is `width` wide, let go `x` aside, goes: past `share` of its width.
pub fn swiped_out(x: f64, width: f64, share: f64) -> bool {
    width > 0.0 && x.abs() >= width * share
}

/// How much of it shows (0 to 1) held `x` aside.
pub fn swipe_opacity(x: f64, width: f64) -> f64 {
    let share = if width > 0.0 {
        (x.abs() / width).min(1.0)
    } else {
        0.0
    };
    1.0 - SWIPE_FADE * share
}

/// How much of the Notifications list shows when there is more below it, `bottoms` its cards' bottoms (each card its
/// own height, one line or three) from the top of where it scrolls, scrolled as it is, and `view` that room.
pub fn whole_rows(bottoms: impl IntoIterator<Item = f64>, view: f64, after: f64) -> Option<f64> {
    bottoms
        .into_iter()
        .filter(|&bottom| bottom > 0.0 && bottom <= view + 0.5)
        .fold(None, |_, bottom| Some(bottom))
        .map(|last: f64| (last + after).min(view))
}

/// The Notifications page's height (CSS px) with Taller page's "Only as tall as needed", from its cards' real heights
/// (`cards`, newest first, each one line or three): the first starts `start` down the page, the rest `spacing` apart.
pub fn fitted_page(
    cards: impl IntoIterator<Item = f64>,
    start: f64,
    spacing: f64,
    end: f64,
    normal: f64,
    most: f64,
) -> f64 {
    let mut whole = None;
    let mut top = start;
    for height in cards {
        let bottom = top + height;
        if bottom > most {
            return whole.unwrap_or(most).max(normal).ceil();
        }
        whole = Some(bottom);
        top = bottom + spacing;
    }
    let Some(last) = whole else {
        return normal;
    };
    // The room under the last card only where it fits too; else the list ends on it, scrolling that little more.
    let all = last + end;
    (if all <= most { all } else { last }).max(normal).ceil()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_taller_page_ends_on_its_last_whole_card() {
        // Cards of one, two and three lines (44, 62 and 80 px), 6 apart, the first 37 down the page, 14 under the
        // last; the page 150 tall as the others, 327 at most (three rows more).
        let fit = |cards: &[f64]| fitted_page(cards.iter().copied(), 37.0, 6.0, 14.0, 150.0, 327.0);
        // None, or a few that fit the page as it is: as tall as the others.
        assert_eq!(fit(&[]), 150.0);
        assert_eq!(fit(&[44.0, 44.0]), 150.0);
        // More than the page: as tall as they need, the room under the last and no more.
        assert_eq!(
            fit(&[80.0, 62.0, 44.0]),
            37.0 + 80.0 + 6.0 + 62.0 + 6.0 + 44.0 + 14.0
        );
        // Running on (the VM's list: a three-line card, then two-line ones, then a three-line one that won't fit): the
        // page ends on the third card's bottom, so the island ends its 20 px inset under it, where the row estimate.
        assert_eq!(
            fit(&[80.0, 62.0, 62.0, 80.0, 44.0]),
            37.0 + 80.0 + 2.0 * (6.0 + 62.0)
        );
        // The list's own room past the last card only where it fits: else the page ends on the card.
        assert_eq!(
            fit(&[80.0, 62.0, 62.0, 62.0]),
            37.0 + 80.0 + 3.0 * (6.0 + 62.0)
        );
        // Not even one whole in all the room: all of it.
        assert_eq!(fit(&[400.0]), 327.0);
        // A huge card past a small one: the page never shorter than the others.
        assert_eq!(fit(&[44.0, 400.0]), 150.0);
        // Only the cards up to the most are measured.
        let mut measured = 0;
        let many = std::iter::repeat_with(|| {
            measured += 1;
            62.0
        })
        .take(50);
        fitted_page(many, 37.0, 6.0, 14.0, 150.0, 327.0);
        assert_eq!(measured, 5);
    }

    #[test]
    fn the_list_ends_on_a_whole_card() {
        // Cards of one, three and two lines (44, 80 and 62 px), 6 apart, from 6 in: bottoms 50, 136, 204, 254.
        let bottoms = [50.0, 136.0, 204.0, 254.0];
        assert_eq!(whole_rows(bottoms, 220.0, 6.0), Some(210.0));
        // The three-line card the last that fits: the list ends under it, not on a sliver of the next.
        assert_eq!(whole_rows(bottoms, 200.0, 6.0), Some(142.0));
        // Scrolled so the first is half gone above: the rest whole below.
        assert_eq!(whole_rows([-10.0, 76.0, 144.0], 120.0, 6.0), Some(82.0));
        // A card ending on the room's last pixel, rounded a little short, is whole.
        assert_eq!(whole_rows(bottoms, 203.7, 6.0), Some(203.7));
        // Not even one whole: none (all the room shows, faded).
        assert_eq!(whole_rows([300.0], 180.0, 6.0), None);
    }

    use super::*;

    fn item(id: u32, at_ms: i64) -> Item {
        Item {
            id,
            app: "App".into(),
            app_name: "App".into(),
            title: format!("{id}"),
            body: String::new(),
            at_ms,
            weekday: 1,
            day: 12,
            month: 10,
            ..Item::default()
        }
    }

    #[test]
    fn the_button_to_press_is_the_last_that_does_something() {
        let button = |label: &str, link: &str| Button {
            label: label.into(),
            link: link.into(),
        };
        let open = button("Open", "https://a");
        assert_eq!(main_button(&[]), None);
        assert_eq!(main_button(&[button("Dismiss", "")]), None);
        assert_eq!(main_button(&[open.clone(), button("Dismiss", "")]), Some(0));
        assert_eq!(main_button(&[button("Dismiss", ""), open.clone()]), Some(1));
        // "Decline" turns down though it opens a link; "Declined calls" is no declining.
        assert_eq!(
            main_button(&[open.clone(), button("Decline", "tel:x")]),
            Some(0)
        );
        assert_eq!(
            main_button(&[open, button("Declined calls", "tel:x")]),
            Some(1)
        );
    }

    #[test]
    fn ago_as_gnome_writes_it() {
        assert_eq!(ago(-5_000, 1, 12, 10), "now");
        assert_eq!(ago(59_999, 1, 12, 10), "now");
        assert_eq!(ago(5 * 60_000 + 10, 1, 12, 10), "5m");
        assert_eq!(ago(59 * 60_000, 1, 12, 10), "59m");
        assert_eq!(ago(2 * 3_600_000 + 1, 1, 12, 10), "2h");
        assert_eq!(ago(30 * 3_600_000, 1, 12, 10), "Mon");
        assert_eq!(ago(7 * 24 * 3_600_000, 1, 12, 10), "12 Oct");
    }

    #[test]
    fn texts_on_one_line_with_the_app_for_a_title() {
        let (title, body) = texts(
            &["Ann  Lee\n".into(), "See you\nat  six".into(), "ok".into()],
            "Chat",
        );
        assert_eq!(title, "Ann Lee");
        assert_eq!(body, "See you at six ok");
        assert_eq!(texts(&[], "Chat"), ("Chat".into(), String::new()));
        assert_eq!(texts(&[" ".into()], "Chat").0, "Chat");
    }

    #[test]
    fn a_huge_notification_is_cut_before_anything_lays_it_out() {
        let huge = "\u{0627}\u{0651}\u{1F600} ".repeat(250_000);
        let (title, body) = texts(&[huge.clone(), huge.clone()], "Chat");
        assert!(title.chars().count() <= MOST_CHARS);
        assert!(body.chars().count() <= MOST_CHARS);
        assert!(huge.starts_with(title.trim_end_matches('\u{2026}')));
        let (title, _) = texts(&[], &huge);
        assert!(title.chars().count() <= MOST_CHARS);
    }

    #[test]
    fn winrt_time_in_unix_milliseconds() {
        assert_eq!(unix_ms(116_444_736_000_000_000), 0);
        assert_eq!(unix_ms(116_444_736_000_000_000 + 10_000 * 1_500), 1_500);
    }

    #[test]
    fn newest_first_and_only_those_since_the_first_read_are_new() {
        let mut list = List::default();
        assert!(!list.read());
        // There before Isle looked: listed, not new, not unseen.
        assert!(list.update(vec![item(1, 100), item(2, 300)]).is_empty());
        assert!(list.read());
        assert_eq!(list.items()[0].id, 2);
        assert!(!list.unseen());
        // Two more came: new, the older first; unseen until seen.
        let new = list.update(vec![item(1, 100), item(2, 300), item(4, 500), item(3, 400)]);
        assert_eq!(new.iter().map(|i| i.id).collect::<Vec<_>>(), [3, 4]);
        assert!(list.unseen());
        list.see(3);
        assert!(list.unseen());
        // Gone from Windows' list: no longer unseen.
        list.update(vec![item(1, 100), item(2, 300), item(3, 400)]);
        assert!(!list.unseen());
        list.update(vec![item(1, 100), item(5, 600)]);
        assert!(list.see_all());
        assert!(!list.see_all());
    }

    #[test]
    fn urgent_ones_first_and_now_over_the_rest_only_when_mixed() {
        let urgent = |id, at| Item {
            urgent: true,
            ..item(id, at)
        };
        let items = [item(4, 400), urgent(3, 300), item(2, 200), urgent(1, 100)];
        let order: Vec<u32> = list_order(&items).iter().map(|i| i.id).collect();
        assert_eq!(order, [3, 1, 4, 2]);
        assert_eq!(
            captions(&[true, true, false, false]),
            [None, None, Some("Now"), None]
        );
        assert_eq!(captions(&[false, false]), [None, None]);
        assert_eq!(captions(&[true]), [None]);
        assert!(captions(&[]).is_empty());
    }

    #[test]
    fn a_swipe_starts_sideways_and_goes_past_its_share() {
        assert_eq!(swipe_starts(6.0, 2.0, 1.0, false), None);
        assert_eq!(swipe_starts(12.0, 3.0, 1.0, false), Some(true));
        assert_eq!(swipe_starts(-12.0, 3.0, 1.0, false), Some(false));
        assert_eq!(swipe_starts(-12.0, 3.0, 1.0, true), Some(true));
        assert_eq!(swipe_starts(3.0, 12.0, 1.0, true), Some(false));
        // At 150%, 12 px is not far enough yet.
        assert_eq!(swipe_starts(12.0, 0.0, 1.5, false), None);
        assert!(swiped_out(200.0, 400.0, CARD_SHARE) && !swiped_out(199.0, 400.0, CARD_SHARE));
        assert!(swiped_out(-160.0, 400.0, ALERT_SHARE) && !swiped_out(100.0, 0.0, ALERT_SHARE));
        assert_eq!(swipe_opacity(0.0, 400.0), 1.0);
        assert!((swipe_opacity(-400.0, 400.0) - 0.35).abs() < 1e-9);
        assert!((swipe_opacity(900.0, 400.0) - 0.35).abs() < 1e-9);
    }

    #[test]
    fn keeps_the_newest_fifty() {
        let mut list = List::default();
        list.update((0..80).map(|i| item(i, i64::from(i))).collect());
        assert_eq!(list.items().len(), KEPT);
        assert_eq!(list.items()[0].id, 79);
        assert_eq!(list.items()[KEPT - 1].id, 30);
    }

    #[test]
    fn removed_at_once() {
        let mut list = List::default();
        list.update(vec![item(1, 100)]);
        list.update(vec![item(1, 100), item(2, 200)]);
        assert!(list.remove(2));
        assert!(!list.unseen());
        assert!(!list.remove(2));
        assert!(list.get(1).is_some());
        list.clear();
        assert!(list.items().is_empty());
    }

    #[test]
    fn one_from_under_a_full_list_is_not_a_new_notification() {
        // Windows holds 60; the list keeps the newest 50 (10 to 59).
        let windows = |gone: &[u32]| -> Vec<Item> {
            (0..60)
                .filter(|i| !gone.contains(i))
                .map(|i| item(i, 1000 + i64::from(i)))
                .collect()
        };
        let mut list = List::default();
        list.update(windows(&[]));
        assert_eq!(list.items()[KEPT - 1].id, 10);
        // The newest cleared in Windows' own list: 9 comes up from under the list, no new notification.
        assert!(list.update(windows(&[59])).is_empty());
        assert_eq!(list.items()[KEPT - 1].id, 9);
        assert!(!list.unseen());
        // A new one still is, full as the list is.
        let mut more = windows(&[59]);
        more.push(item(60, 2000));
        let new = list.update(more);
        assert_eq!(new.iter().map(|i| i.id).collect::<Vec<_>>(), [60]);
    }

    #[test]
    fn put_away_here_stays_away_while_a_read_still_holds_it() {
        let mut list = List::default();
        list.update(vec![item(1, 100)]);
        list.update(vec![item(1, 100), item(2, 200)]);
        list.see(2);
        assert!(list.remove(2));
        // A read made before Windows let it go: neither back on the page nor new again.
        assert!(list.update(vec![item(1, 100), item(2, 200)]).is_empty());
        assert!(list.get(2).is_none() && !list.unseen());
        // Gone from Windows' list too, then a new one under the same number: in, and new.
        list.update(vec![item(1, 100)]);
        let new = list.update(vec![item(1, 100), item(2, 300)]);
        assert_eq!(new.iter().map(|i| i.id).collect::<Vec<_>>(), [2]);
        // Clear: none of them back from a read made before Windows cleared its list.
        list.clear();
        assert!(list.update(vec![item(1, 100), item(2, 300)]).is_empty());
        assert!(list.items().is_empty() && !list.unseen());
    }

    #[test]
    fn a_notification_replaced_under_its_number_comes_again() {
        let mut list = List::default();
        list.update(vec![item(1, 100)]);
        list.update(vec![item(1, 100), item(2, 200)]);
        list.see(2);
        // The app replaced it (a newer arrival, new words), Windows keeping its number: new again, shown as it is now.
        let replaced = Item {
            title: "Three new messages".into(),
            ..item(2, 500)
        };
        let new = list.update(vec![item(1, 100), replaced.clone()]);
        assert_eq!(new, [replaced]);
        assert!(list.unseen());
        assert_eq!(list.get(2).unwrap().title, "Three new messages");
        // Only its words changed (a download's progress), not when it came: the page shows them, no alert.
        let progress = Item {
            body: "80%".into(),
            ..item(2, 500)
        };
        assert!(list.update(vec![item(1, 100), progress]).is_empty());
        assert_eq!(list.get(2).unwrap().body, "80%");
    }
}
