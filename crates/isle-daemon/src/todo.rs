// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::sync::Arc;

use isle_core::todo::{TodoItem, TodoList};
use log::warn;
use tokio::sync::Notify;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{fdo, interface};

use crate::clock::{next_midnight, now_ms, start_of_today, wait_until};
use crate::store::Store;

/// The to-do list on the bus, saved to disk after every change.
pub struct TodoService {
    list: TodoList,
    store: Store<TodoList>,
    wake: Arc<Notify>,
}

impl TodoService {
    /// Loads the saved list, dropping tasks finished before today.
    pub fn load() -> Self {
        let mut store = Store::new("todo");
        let mut list: TodoList = store.load();
        if list.drop_done_before(start_of_today()) {
            store.save(&list);
        }
        Self {
            list,
            store,
            wake: Arc::default(),
        }
    }

    /// The current list, for the assistant to read.
    pub fn list(&self) -> &TodoList {
        &self.list
    }

    /// Saves the list, rearms the midnight wait and tells the extension.
    async fn changed(&self, emitter: &SignalEmitter<'_>) -> zbus::Result<()> {
        self.store.save(&self.list);
        self.wake.notify_one();
        self.items_changed(emitter).await
    }
}

/// A task's title holds at most this many characters; a longer one kept by an older isled shows cut.
const MAX_TITLE: usize = 200;
/// The list holds at most this many tasks; one kept beyond it by an older isled stays.
const MAX_TASKS: usize = 500;

/// Refuses a title longer than `MAX_TITLE`.
fn check_title(title: &str) -> fdo::Result<()> {
    if title.trim().chars().count() > MAX_TITLE {
        return Err(fdo::Error::LimitsExceeded(format!(
            "a title holds at most {MAX_TITLE} characters"
        )));
    }
    Ok(())
}

/// The tasks as published: every one, each title cut to `MAX_TITLE` characters.
fn shown(items: &[TodoItem]) -> Vec<TodoItem> {
    items
        .iter()
        .map(|item| TodoItem {
            title: item.title.chars().take(MAX_TITLE).collect(),
            ..item.clone()
        })
        .collect()
}

/// The error for a task id that is not on the list.
fn not_found(id: u64) -> fdo::Error {
    fdo::Error::InvalidArgs(format!("no task with id {id}"))
}

#[interface(name = "io.github.zickrian.isle.Todo1")]
impl TodoService {
    /// Adds a task and returns its id.
    async fn add(
        &mut self,
        text: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<u64> {
        check_title(text)?;
        if self.list.items().len() >= MAX_TASKS {
            return Err(fdo::Error::LimitsExceeded(
                "the list is full; remove one to add another".into(),
            ));
        }
        let id = self
            .list
            .add(text)
            .ok_or_else(|| fdo::Error::InvalidArgs("a task needs a title".into()))?;
        self.changed(&emitter).await?;
        Ok(id)
    }

    /// Ticks a task off, or back on.
    async fn set_done(
        &mut self,
        id: u64,
        done: bool,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        if !self.list.set_done(id, done, now_ms()) {
            return Err(not_found(id));
        }
        Ok(self.changed(&emitter).await?)
    }

    /// Renames a task; a blank title is refused.
    async fn rename(
        &mut self,
        id: u64,
        title: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        check_title(title)?;
        if !self.list.rename(id, title) {
            return Err(fdo::Error::InvalidArgs(format!(
                "cannot rename task {id} to `{title}`"
            )));
        }
        Ok(self.changed(&emitter).await?)
    }

    /// Deletes a task.
    async fn remove(
        &mut self,
        id: u64,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        if !self.list.remove(id) {
            return Err(not_found(id));
        }
        Ok(self.changed(&emitter).await?)
    }

    /// Deletes every finished task.
    async fn clear_done(
        &mut self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.list.clear_done();
        Ok(self.changed(&emitter).await?)
    }

    /// JSON array of `TodoItem`.
    #[zbus(property)]
    fn items(&self) -> String {
        serde_json::to_string(&shown(self.list.items())).unwrap_or_default()
    }
}

/// Clears yesterday's finished tasks at midnight.
pub async fn run(iface: InterfaceRef<TodoService>) {
    let wake = iface.get().await.wake.clone();
    loop {
        if !wait_until(next_midnight(), &wake).await {
            continue;
        }
        let mut service = iface.get_mut().await;
        if !service.list.drop_done_before(start_of_today()) {
            continue;
        }
        if let Err(err) = service.changed(iface.signal_emitter()).await {
            warn!("could not clear yesterday's tasks: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_over_the_cap_are_refused_as_a_limit() {
        assert!(check_title(&"a".repeat(MAX_TITLE)).is_ok());
        // Characters, not bytes: 200 emoji fit.
        assert!(check_title(&"🎵".repeat(MAX_TITLE)).is_ok());
        assert!(matches!(
            check_title(&"a".repeat(MAX_TITLE + 1)),
            Err(fdo::Error::LimitsExceeded(_))
        ));
    }

    #[test]
    fn a_long_title_kept_from_before_shows_cut_and_stays_whole() {
        let mut list = TodoList::default();
        list.add(&"é".repeat(MAX_TITLE + 50));
        list.add("Short");
        let shown = shown(list.items());
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0].title.chars().count(), MAX_TITLE);
        assert_eq!(shown[1].title, "Short");
        assert_eq!(list.items()[0].title.chars().count(), MAX_TITLE + 50);
    }
}
