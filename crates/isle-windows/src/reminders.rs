// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Reminders on Windows, kept as isled keeps them on Linux (crates/isle-daemon/src/todo.rs, reminders.rs and
//! store.rs), with `isle-core`'s rules: the list the Reminders page shows (`isle_core::todo`), those ticked off
//! dropped once their day is over; and the timed reminders the assistant sets ("remind me in ten minutes",
//! `isle_core::reminders`), kept until they were on screen, so one due while Isle was off shows once it is back.
//! Each list is its own JSON file beside Settings, in the same form as isled's, written whole to a new file that
//! then takes the old one's place: a crash leaves the old list or the new, never half of one.

use std::io;
use std::path::{Path, PathBuf};

use isle_core::reminders::{Reminder, Reminders};
use isle_core::todo::{TodoItem, TodoList};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// A reminder is at most a week away (MAX_DELAY_MS in isled's reminders.rs).
pub const MAX_DELAY_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// A list kept in a file: read once at start, written whole after each change.
pub struct Kept<T> {
    path: PathBuf,
    pub value: T,
    /// The file is there but couldn't be read (or put aside): saving would replace what was never seen, so it
    /// waits until Isle starts again (isled's `read_only`).
    read_only: bool,
}

impl<T: Serialize + DeserializeOwned + Default> Kept<T> {
    /// What `path` holds; none yet, an empty list. One that isn't a list is put aside as `<name>.json.corrupt`
    /// (as isled does), and the list starts empty.
    pub fn load(path: PathBuf) -> Self {
        let (value, read_only) = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(value) => (value, false),
                Err(_) => {
                    crate::report::unreadable(&path);
                    let aside = path.with_extension("json.corrupt");
                    (T::default(), std::fs::rename(&path, aside).is_err())
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => (T::default(), false),
            Err(_) => {
                crate::report::unreadable(&path);
                (T::default(), true)
            }
        };
        Self {
            path,
            value,
            read_only,
        }
    }

    /// Writes it to a new file beside the old, then puts that in the old one's place.
    pub fn save(&self) -> io::Result<()> {
        if self.read_only {
            return Ok(());
        }
        write_whole(&self.path, &self.value)
    }
}

fn write_whole<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    bytes.push(b'\n');
    let next = path.with_extension("json.new");
    std::fs::write(&next, bytes)?;
    std::fs::rename(next, path)
}

/// A to-do's title holds at most this many characters, as isled's (its todo.rs); a longer one kept from before
/// loads, and shows cut.
pub const MAX_TITLE: usize = 200;
/// The list holds at most this many to-dos, as isled's; more kept from before stay.
pub const MAX_TASKS: usize = 500;
/// A timed reminder's text holds at most this many characters, as isled's (its reminders.rs).
pub const MAX_TEXT: usize = 200;

/// Adds a to-do titled `title` (isled's `Todo1.Add`): its id, or why not, in words for the assistant.
pub fn add_todo(list: &mut TodoList, title: &str) -> Result<u64, String> {
    if title.trim().chars().count() > MAX_TITLE {
        return Err(format!(
            "a to-do's title holds at most {MAX_TITLE} characters"
        ));
    }
    if list.items().len() >= MAX_TASKS {
        return Err(format!(
            "the list holds {MAX_TASKS} to-dos; remove one to add another"
        ));
    }
    list.add(title)
        .ok_or_else(|| "text must say what the to-do is".to_owned())
}

/// What the page says under its field after Enter added nothing there (the field keeps what was typed): the list
/// is full. Those ticked off today still count until the day is over, so only removing one makes room.
pub fn add_refused(list: &TodoList) -> Option<&'static str> {
    (list.items().len() >= MAX_TASKS).then_some("The list is full: remove one to add another")
}

/// Renames to-do `id` (isled's `Todo1.Rename`); whether it was.
pub fn rename_todo(list: &mut TodoList, id: u64, title: &str) -> bool {
    title.trim().chars().count() <= MAX_TITLE && list.rename(id, title)
}

/// What the page lists: those still to do, oldest first (tasks.js's `_update`).
pub fn open(list: &TodoList) -> Vec<TodoItem> {
    let mut open: Vec<TodoItem> = list
        .items()
        .iter()
        .filter(|i| !i.done)
        .map(|item| TodoItem {
            title: item.title.chars().take(MAX_TITLE).collect(),
            ..item.clone()
        })
        .collect();
    open.sort_by_key(|item| item.id);
    open
}

/// The words in the empty page's middle: "All done" while some were ticked off today, else "No reminders".
pub fn empty_words(list: &TodoList) -> &'static str {
    if list.items().iter().any(|item| item.done) {
        "All done"
    } else {
        "No reminders"
    }
}

/// The timed reminders due at `now`, soonest first.
pub fn due(reminders: &Reminders, now: i64) -> impl Iterator<Item = &Reminder> {
    reminders.items().iter().filter(move |r| r.due_ms <= now)
}

/// When the next timed reminder after `now` is due.
pub fn next_due(reminders: &Reminders, now: i64) -> Option<i64> {
    reminders
        .items()
        .iter()
        .map(|r| r.due_ms)
        .find(|&due| due > now)
}

/// A timed reminder `delay_ms` from `now` (isled's `Reminders1.Add`); none when blank, longer than MAX_TEXT, full,
/// or more than a week away.
pub fn remind(reminders: &mut Reminders, text: &str, delay_ms: i64, now: i64) -> Option<u64> {
    if !(0..=MAX_DELAY_MS).contains(&delay_ms) || text.chars().count() > MAX_TEXT {
        return None;
    }
    reminders.add(text, now + delay_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_dos_and_reminders_hold_what_isled_s_do() {
        let mut list = TodoList::default();
        assert!(add_todo(&mut list, &"\u{df}".repeat(MAX_TITLE + 1)).is_err());
        let id = add_todo(&mut list, &"\u{df}".repeat(MAX_TITLE)).unwrap();
        assert!(!rename_todo(&mut list, id, &"x".repeat(MAX_TITLE + 1)));
        assert!(add_todo(&mut list, " ").is_err());
        for n in 1..MAX_TASKS {
            add_todo(&mut list, &format!("task {n}")).unwrap();
        }
        assert_eq!(
            add_todo(&mut list, "one more").unwrap_err(),
            "the list holds 500 to-dos; remove one to add another"
        );
        // The page says why under its field, which keeps what was typed; room again, it says nothing.
        assert_eq!(
            add_refused(&list),
            Some("The list is full: remove one to add another")
        );
        assert!(list.remove(id));
        assert_eq!(add_refused(&list), None);
        // A longer title kept from before (an older Isle's file) loads, and shows cut.
        let old: TodoList = serde_json::from_str(&format!(
            r#"{{"items":[{{"id":1,"title":"{}","done":false}}],"next_id":1}}"#,
            "y".repeat(5000)
        ))
        .unwrap();
        assert_eq!(old.items()[0].title.len(), 5000);
        assert_eq!(open(&old)[0].title.chars().count(), MAX_TITLE);
        let mut reminders = Reminders::default();
        assert_eq!(
            remind(&mut reminders, &"z".repeat(MAX_TEXT + 1), 1000, 0),
            None
        );
        assert!(remind(&mut reminders, &"z".repeat(MAX_TEXT), 1000, 0).is_some());
    }

    /// A fresh, empty folder for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "isle-windows-reminders-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_list_is_saved_and_read_back() {
        let dir = scratch("saved");
        let path = dir.join("todo.json");
        let mut kept = Kept::<TodoList>::load(path.clone());
        assert!(kept.value.items().is_empty());
        kept.value.add("Water the plants");
        kept.save().unwrap();
        // Nothing left beside it.
        assert!(!dir.join("todo.json.new").exists());
        let again = Kept::<TodoList>::load(path);
        assert_eq!(again.value.items()[0].title, "Water the plants");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn isled_s_files_read_as_they_are() {
        let dir = scratch("isled");
        let path = dir.join("reminders.json");
        std::fs::write(
            &path,
            r#"{"items":[{"id":4,"text":"Tea","due_ms":1000}],"next_id":4}"#,
        )
        .unwrap();
        let kept = Kept::<Reminders>::load(path);
        assert_eq!(kept.value.items()[0].text, "Tea");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_broken_file_is_put_aside_not_overwritten() {
        let dir = scratch("broken");
        let path = dir.join("todo.json");
        std::fs::write(&path, "{ not a list").unwrap();
        let mut kept = Kept::<TodoList>::load(path.clone());
        assert!(kept.value.items().is_empty());
        assert_eq!(
            std::fs::read_to_string(dir.join("todo.json.corrupt")).unwrap(),
            "{ not a list"
        );
        // The bug report says so.
        assert!(crate::report::troubles().iter().any(|line| {
            line.ends_with("todo.json couldn\u{2019}t be read; Isle started without it")
        }));
        kept.value.add("New");
        kept.save().unwrap();
        assert_eq!(Kept::<TodoList>::load(path).value.items().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_page_lists_what_is_still_to_do_oldest_first() {
        let mut list = TodoList::default();
        let first = list.add("First").unwrap();
        let second = list.add("Second").unwrap();
        list.add("Third");
        assert_eq!(empty_words(&list), "No reminders");
        list.set_done(second, true, 5);
        let titles: Vec<String> = open(&list).into_iter().map(|i| i.title).collect();
        assert_eq!(titles, ["First", "Third"]);
        assert_eq!(empty_words(&list), "All done");
        list.remove(first);
        list.set_done(second, false, 6);
        assert_eq!(empty_words(&list), "No reminders");
    }

    #[test]
    fn timed_reminders_come_due_in_turn() {
        let mut reminders = Reminders::default();
        let now = 10_000;
        let tea = remind(&mut reminders, "Tea", 60_000, now).unwrap();
        let call = remind(&mut reminders, "Call", 0, now).unwrap();
        assert_eq!(remind(&mut reminders, "Later", MAX_DELAY_MS + 1, now), None);
        assert_eq!(remind(&mut reminders, "Before", -1, now), None);
        let due_now: Vec<u64> = due(&reminders, now).map(|r| r.id).collect();
        assert_eq!(due_now, [call]);
        assert_eq!(next_due(&reminders, now), Some(now + 60_000));
        reminders.dismiss(call);
        assert_eq!(
            due(&reminders, now + 60_000).next().map(|r| r.id),
            Some(tea)
        );
        assert_eq!(next_due(&reminders, now + 60_000), None);
    }
}
