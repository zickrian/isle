// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use isle_core::tasks::{Can, Due, MAX_LISTS, MAX_TASKS, State, Task, TaskList, sort};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tokio::sync::{Notify, oneshot};

use super::provider::{Event, TaskError};

/// What a list is called, as its provider says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    pub name: String,
    pub account: String,
    pub color: String,
}

/// A list to start following: its provider reports under `number` until `stop` closes.
pub struct Start {
    pub number: u64,
    pub id: String,
    pub stop: oneshot::Receiver<()>,
    /// Asks it to look again now.
    pub look: Arc<Notify>,
}

/// The most open tasks isled keeps of a list; it tells of the first `MAX_TASKS`, soonest due, and of the rest as those
/// are done.
pub const MAX_HELD: usize = 10_000;

/// The lists the user chose, as their providers last said; it knows nothing of who those are.
#[derive(Default)]
pub struct Board {
    entries: Vec<Entry>,
    /// Numbers never repeat, so news from a list's earlier follower is told from its new one's.
    last: u64,
}

struct Entry {
    number: u64,
    id: String,
    can: Can,
    state: State,
    tasks: HashMap<String, Task>,
    look: Arc<Notify>,
    /// Dropped with the entry, which stops its follower.
    _stop: oneshot::Sender<()>,
}

impl Board {
    /// Follows exactly these lists, in this order; returns those to start. The rest stop.
    pub fn follow(&mut self, ids: &[String]) -> Vec<Start> {
        let mut seen = HashSet::new();
        let mut before: HashMap<String, Entry> = std::mem::take(&mut self.entries)
            .into_iter()
            .map(|entry| (entry.id.clone(), entry))
            .collect();
        let mut started = Vec::new();
        for id in ids.iter().filter(|id| seen.insert(*id)).take(MAX_LISTS) {
            if let Some(entry) = before.remove(id) {
                self.entries.push(entry);
                continue;
            }
            self.last += 1;
            let (stop, stopped) = oneshot::channel();
            let look = Arc::new(Notify::new());
            started.push(Start {
                number: self.last,
                id: id.clone(),
                stop: stopped,
                look: look.clone(),
            });
            self.entries.push(Entry {
                number: self.last,
                id: id.clone(),
                can: Can::default(),
                state: State::Loading,
                tasks: HashMap::new(),
                look,
                _stop: stop,
            });
        }
        started
    }

    /// Takes in what follower `number` says; returns whether anything shown changed.
    pub fn apply(&mut self, number: u64, event: Event) -> bool {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.number == number) else {
            return false;
        };
        match event {
            Event::State(state) => std::mem::replace(&mut entry.state, state) != state,
            Event::Can(can) => std::mem::replace(&mut entry.can, can) != can,
            Event::All(tasks) => {
                let before = std::mem::take(&mut entry.tasks);
                entry.put(tasks);
                entry.tasks != before
            }
            Event::Upsert(tasks) => entry.put(tasks),
            Event::Remove(ids) => {
                let before = entry.tasks.len();
                for id in ids {
                    entry.tasks.remove(&id);
                }
                entry.tasks.len() != before
            }
        }
    }

    /// Whether `list` can be changed so now, or why not.
    pub fn may(&self, list: &str, allowed: impl FnOnce(Can) -> bool) -> Result<(), TaskError> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.id == list)
            .ok_or(TaskError::Gone)?;
        match entry.state {
            State::Ready if allowed(entry.can) => Ok(()),
            State::Ready => Err(TaskError::ReadOnly),
            State::Offline => Err(TaskError::Offline),
            State::SignedOut => Err(TaskError::SignedOut),
            State::Locked => Err(TaskError::Locked),
            State::Loading | State::Unavailable => Err(TaskError::TimedOut),
        }
    }

    /// Every list with its tasks in order, named as in `about` and due by the clock of `zone`.
    pub fn lists(&self, about: &HashMap<String, About>, zone: &TimeZone) -> Vec<TaskList> {
        self.entries
            .iter()
            .map(|entry| {
                let About {
                    name,
                    account,
                    color,
                } = about.get(&entry.id).cloned().unwrap_or_default();
                let mut tasks = entry.tasks.values().cloned().collect();
                settle(&mut tasks, zone);
                TaskList {
                    id: entry.id.clone(),
                    name,
                    account,
                    color,
                    can: entry.can,
                    state: entry.state,
                    tasks,
                    tracked: None,
                }
            })
            .collect()
    }

    /// Has the providers of the lists that fail look again now, and with `all` the others' too.
    pub fn look_again(&self, all: bool) {
        for entry in &self.entries {
            if all || !matches!(entry.state, State::Ready | State::Loading) {
                entry.look.notify_one();
            }
        }
    }
}

/// Puts `tasks` in order, due by the clock of `zone`, and leaves out what is past the most a list shows.
pub fn settle(tasks: &mut Vec<Task>, zone: &TimeZone) {
    for task in &mut *tasks {
        if let Some(due) = task.at.and_then(|at| due_in(at, zone)) {
            task.due = Some(due);
        }
    }
    sort(tasks);
    tasks.truncate(MAX_TASKS);
}

/// The moment `at` (seconds since the Unix epoch) on the clock of `zone`.
pub fn due_in(at: i64, zone: &TimeZone) -> Option<Due> {
    let local = Timestamp::from_second(at)
        .ok()?
        .to_zoned_datetime(zone.clone());
    Some(Due {
        day: local.strftime("%Y-%m-%d").to_string(),
        time: Some(local.strftime("%H:%M").to_string()),
    })
}

/// The moment `at` (milliseconds since the Unix epoch) put on another `day` ("YYYY-MM-DD"), at the same time by the
/// clock of `zone`.
pub fn moved_to(at: i64, day: &str, zone: &TimeZone) -> Option<Timestamp> {
    let time = Timestamp::from_millisecond(at)
        .ok()?
        .to_zoned_datetime(zone.clone())
        .datetime()
        .time();
    let day: jiff::civil::Date = day.parse().ok()?;
    zone.to_ambiguous_timestamp(day.to_datetime(time))
        .compatible()
        .ok()
}

impl Entry {
    /// Adds or replaces `tasks`, keeping the soonest due of more than a list keeps; returns whether any was news.
    fn put(&mut self, tasks: Vec<Task>) -> bool {
        let mut news = false;
        for task in tasks {
            if self.tasks.get(&task.id) != Some(&task) {
                self.tasks.insert(task.id.clone(), task);
                news = true;
            }
        }
        if self.tasks.len() > MAX_HELD {
            let mut all: Vec<_> = self.tasks.drain().map(|(_, task)| task).collect();
            sort(&mut all);
            all.truncate(MAX_HELD);
            self.tasks = all
                .into_iter()
                .map(|task| (task.id.clone(), task))
                .collect();
        }
        news
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str, day: &str) -> Task {
        Task {
            id: id.into(),
            title: format!("Task {id}"),
            due: Some(Due {
                day: day.into(),
                time: None,
            }),
            at: None,
            recurring: false,
        }
    }

    fn ids(lists: &[&str]) -> Vec<String> {
        lists.iter().map(|id| (*id).to_owned()).collect()
    }

    fn shown(board: &Board, list: &str) -> Vec<String> {
        let lists = board.lists(&HashMap::new(), &TimeZone::UTC);
        let list = lists.iter().find(|each| each.id == list).unwrap();
        list.tasks.iter().map(|task| task.id.clone()).collect()
    }

    const ALL: Can = Can {
        due: true,
        add: true,
        complete: true,
        rename: true,
        remove: true,
        track: false,
    };

    #[test]
    fn only_lists_not_yet_followed_are_started() {
        let mut board = Board::default();
        let started = board.follow(&ids(&["eds:a", "eds:b"]));
        assert_eq!(
            started.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["eds:a", "eds:b"]
        );
        let mut started_b = started;
        let mut b = started_b.pop().unwrap();
        assert!(board.follow(&ids(&["eds:b", "eds:a"])).is_empty());
        // Taken out: its follower is told to stop.
        assert!(
            b.stop
                .try_recv()
                .is_err_and(|err| err == oneshot::error::TryRecvError::Empty)
        );
        board.follow(&ids(&["eds:a"]));
        assert!(
            b.stop
                .try_recv()
                .is_err_and(|err| err == oneshot::error::TryRecvError::Closed)
        );
    }

    #[test]
    fn lists_keep_the_order_they_were_chosen_in_once_each() {
        let mut board = Board::default();
        board.follow(&ids(&["eds:b", "eds:a", "eds:b"]));
        let order: Vec<_> = board
            .lists(&HashMap::new(), &TimeZone::UTC)
            .into_iter()
            .map(|list| list.id)
            .collect();
        assert_eq!(order, ["eds:b", "eds:a"]);
        let many: Vec<_> = (0..MAX_LISTS + 5).map(|n| format!("eds:{n}")).collect();
        board.follow(&many);
        assert_eq!(
            board.lists(&HashMap::new(), &TimeZone::UTC).len(),
            MAX_LISTS
        );
    }

    #[test]
    fn tasks_come_change_and_go() {
        let mut board = Board::default();
        let number = board.follow(&ids(&["eds:a"]))[0].number;
        board.apply(
            number,
            Event::All(vec![task("1", "2026-12-30"), task("2", "2026-12-25")]),
        );
        assert_eq!(shown(&board, "eds:a"), ["2", "1"]);
        board.apply(
            number,
            Event::Upsert(vec![task("1", "2026-12-01"), task("3", "2026-12-26")]),
        );
        assert_eq!(shown(&board, "eds:a"), ["1", "2", "3"]);
        board.apply(number, Event::Remove(vec!["2".into(), "unknown".into()]));
        assert_eq!(shown(&board, "eds:a"), ["1", "3"]);
        board.apply(number, Event::All(vec![task("9", "2026-12-01")]));
        assert_eq!(shown(&board, "eds:a"), ["9"]);
    }

    #[test]
    fn news_of_a_list_taken_out_is_ignored() {
        let mut board = Board::default();
        let old = board.follow(&ids(&["eds:a"]))[0].number;
        board.follow(&[]);
        assert!(!board.apply(old, Event::All(vec![task("1", "2026-12-30")])));
        assert!(board.lists(&HashMap::new(), &TimeZone::UTC).is_empty());
        // Chosen again: what its earlier follower still had to say is not taken for the new one's.
        board.follow(&ids(&["eds:a"]));
        assert!(!board.apply(old, Event::All(vec![task("1", "2026-12-30")])));
        assert!(shown(&board, "eds:a").is_empty());
    }

    #[test]
    fn one_list_out_of_reach_leaves_the_others_be() {
        let mut board = Board::default();
        let numbers: Vec<_> = board
            .follow(&ids(&["eds:a", "eds:b"]))
            .iter()
            .map(|s| s.number)
            .collect();
        for number in &numbers {
            board.apply(*number, Event::Can(ALL));
            board.apply(*number, Event::State(State::Ready));
            board.apply(*number, Event::All(vec![task("1", "2026-12-30")]));
        }
        board.apply(numbers[0], Event::State(State::Offline));
        // Its tasks stay to be read, but not to be changed.
        assert_eq!(shown(&board, "eds:a"), ["1"]);
        assert_eq!(
            board.may("eds:a", |can| can.complete),
            Err(TaskError::Offline)
        );
        assert_eq!(board.may("eds:b", |can| can.complete), Ok(()));
    }

    #[test]
    fn what_a_list_does_not_allow_is_refused() {
        let mut board = Board::default();
        let number = board.follow(&ids(&["eds:a"]))[0].number;
        // Not known yet: refused, rather than tried.
        assert_eq!(board.may("eds:a", |can| can.add), Err(TaskError::TimedOut));
        board.apply(number, Event::State(State::Ready));
        assert_eq!(board.may("eds:a", |can| can.add), Err(TaskError::ReadOnly));
        board.apply(number, Event::State(State::SignedOut));
        assert_eq!(board.may("eds:a", |can| can.add), Err(TaskError::SignedOut));
        // Never chosen: isled changes no list the user did not turn on.
        assert_eq!(board.may("eds:other", |can| can.add), Err(TaskError::Gone));
    }

    #[test]
    fn a_huge_list_stops_growing() {
        let mut board = Board::default();
        let number = board.follow(&ids(&["eds:a"]))[0].number;
        let many = |from: usize| {
            (from..from + MAX_TASKS)
                .map(|n| task(&n.to_string(), "2026-12-30"))
                .collect()
        };
        board.apply(number, Event::All(many(0)));
        board.apply(number, Event::Upsert(many(MAX_TASKS / 2)));
        assert_eq!(shown(&board, "eds:a").len(), MAX_TASKS);
    }

    #[test]
    fn the_soonest_due_of_a_huge_list_show_and_the_rest_as_those_are_done() {
        let mut board = Board::default();
        let number = board.follow(&ids(&["eds:a"]))[0].number;
        let mut all: Vec<_> = (0..MAX_TASKS)
            .map(|n| task(&n.to_string(), "2027-01-30"))
            .collect();
        // Sent last, as EDS sends them in no order.
        all.push(task("today", "2026-12-24"));
        board.apply(number, Event::All(all));
        let before = shown(&board, "eds:a");
        assert_eq!((before.len(), before[0].as_str()), (MAX_TASKS, "today"));
        board.apply(number, Event::Remove(vec!["today".into()]));
        assert_eq!(shown(&board, "eds:a").len(), MAX_TASKS);
    }

    #[test]
    fn a_full_list_keeps_the_soonest_due() {
        let mut board = Board::default();
        let number = board.follow(&ids(&["eds:a"]))[0].number;
        let all = (0..MAX_HELD).map(|n| task(&n.to_string(), "2027-01-30"));
        board.apply(number, Event::All(all.collect()));
        board.apply(number, Event::Upsert(vec![task("today", "2026-12-24")]));
        assert_eq!(shown(&board, "eds:a")[0], "today");
        assert_eq!(board.entries[0].tasks.len(), MAX_HELD);
    }

    #[test]
    fn a_task_due_at_a_moment_moves_with_the_computers_zone() {
        let mut board = Board::default();
        let number = board.follow(&ids(&["eds:a"]))[0].number;
        let mut late = task("a", "2026-12-24");
        // Two in the morning of the 25th, in UTC.
        late.at = Some(1_798_164_000);
        board.apply(number, Event::All(vec![late]));
        let due = |zone: &str| {
            let zone = TimeZone::get(zone).unwrap();
            let due = board.lists(&HashMap::new(), &zone)[0].tasks[0].due.clone();
            due.map(|due| (due.day, due.time.unwrap())).unwrap()
        };
        assert_eq!(
            due("America/Guayaquil"),
            ("2026-12-24".into(), "21:00".into())
        );
        assert_eq!(due("Europe/Madrid"), ("2026-12-25".into(), "03:00".into()));
    }

    #[test]
    fn an_unchanged_state_is_no_news() {
        let mut board = Board::default();
        let number = board.follow(&ids(&["eds:a"]))[0].number;
        assert!(board.apply(number, Event::State(State::Ready)));
        assert!(!board.apply(number, Event::State(State::Ready)));
        assert!(!board.apply(number, Event::Remove(vec!["none".into()])));
    }

    #[test]
    fn a_list_shows_its_name_and_account() {
        let mut board = Board::default();
        board.follow(&ids(&["eds:a", "eds:gone"]));
        let about = About {
            name: "Work".into(),
            account: "me@example.org".into(),
            color: "#123456".into(),
        };
        let lists = board.lists(
            &HashMap::from([("eds:a".to_owned(), about)]),
            &TimeZone::UTC,
        );
        assert_eq!(
            (
                lists[0].name.as_str(),
                lists[0].account.as_str(),
                lists[0].color.as_str()
            ),
            ("Work", "me@example.org", "#123456")
        );
        // Its account was removed: there without a name until Settings lets it go.
        assert_eq!(lists[1].name, "");
    }

    #[tokio::test]
    async fn a_list_that_fails_is_asked_again_at_once_the_others_only_in_turn() {
        let mut board = Board::default();
        let started = board.follow(&ids(&["eds:a", "eds:b"]));
        for (start, state) in started.iter().zip([State::Ready, State::SignedOut]) {
            board.apply(start.number, Event::State(state));
        }
        let asked = async |at: usize| {
            let look = started[at].look.notified();
            tokio::time::timeout(std::time::Duration::from_millis(20), look)
                .await
                .is_ok()
        };
        board.look_again(false);
        assert_eq!((asked(0).await, asked(1).await), (false, true));
        board.look_again(true);
        assert_eq!((asked(0).await, asked(1).await), (true, true));
    }
}
