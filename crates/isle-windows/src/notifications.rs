// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The notifications the Notifications page lists (gnome-extension/src/pages/notifications.js), as Windows' own
//! notification list has them: newest first, which are new since Isle last looked, which have been seen (shown in
//! an alert, or on the page), and how long ago each came, as GNOME writes it (format.js's `ago`).

use std::collections::HashSet;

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
        items.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then(b.id.cmp(&a.id)));
        items.truncate(KEPT);
        let known: HashSet<u32> = self.items.iter().map(|i| i.id).collect();
        let mut new: Vec<Item> = if self.read {
            items
                .iter()
                .filter(|i| !known.contains(&i.id))
                .cloned()
                .collect()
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
        let before = self.items.len();
        self.items.retain(|i| i.id != id);
        self.items.len() != before
    }

    /// All gone (Clear).
    pub fn clear(&mut self) {
        self.items.clear();
        self.unseen.clear();
    }

    pub fn get(&self, id: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }
}

#[cfg(test)]
mod tests {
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
}
