// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What Super Productivity's local API answers (as its 20.4 does), made into lists and the task being timed.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::tasks::{Can, Due, MAX_LISTS, MAX_TITLE, State, Task, TaskList, Tracked, clean, is_day};

/// Its lists' account, as they show it.
pub const NAME: &str = "Super Productivity";
/// The list of the tasks that are in no project. No project of theirs has an empty id.
pub const NO_PROJECT: &str = "none";
/// An id longer than this is no task's or project's.
const MAX_ID: usize = 200;
/// A project's or a device's name shows cut past this many characters.
const MAX_NAME: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    is_archived: bool,
    #[serde(default)]
    is_hidden_from_menu: bool,
    #[serde(default)]
    theme: Theme,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
struct Theme {
    primary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    is_done: bool,
    #[serde(default)]
    due_day: Option<String>,
    /// Milliseconds since the Unix epoch.
    #[serde(default)]
    due_with_time: Option<f64>,
    /// Both in milliseconds.
    #[serde(default)]
    time_spent: f64,
    #[serde(default)]
    time_estimate: f64,
    #[serde(default)]
    pub sub_task_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Status {
    current_task: Option<Item>,
    tracking_on_other_device: Option<OtherDevice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OtherDevice {
    #[serde(default)]
    task_id: Option<String>,
    #[serde(default)]
    device_label: Option<String>,
}

impl Item {
    /// The moment it is due, in milliseconds since the Unix epoch, for one due at a time.
    pub fn moment(&self) -> Option<i64> {
        self.due_with_time
            .filter(|at| at.is_finite() && *at > 0.0)
            .map(|at| at as i64)
    }
}

impl Status {
    /// The other device a task is being timed on, by its name.
    pub fn elsewhere(&self) -> Option<String> {
        let other = self.tracking_on_other_device.as_ref()?;
        other.task_id.as_ref()?;
        let name = clean(other.device_label.as_deref().unwrap_or(""), MAX_NAME);
        Some(if name.is_empty() {
            "another device".into()
        } else {
            name
        })
    }

    /// The task being timed here, as of `now` (milliseconds since the Unix epoch), and its list's own id.
    pub fn tracked(&self, now: u64) -> Option<(String, Tracked)> {
        let task = self.current_task.as_ref()?;
        if !is_id(&task.id) {
            return None;
        }
        let tracked = Tracked {
            task: task.id.clone(),
            title: shown(&task.title),
            color: String::new(),
            spent_ms: millis(task.time_spent),
            estimate_ms: millis(task.time_estimate),
            at_ms: now,
        };
        Some((list_of(task).to_owned(), tracked))
    }
}

/// What `text`, an answer's body, holds: its `data`, or its error's code.
pub fn answer<T: DeserializeOwned>(text: &str) -> Result<T, Option<String>> {
    #[derive(Deserialize)]
    struct Answer {
        #[serde(default)]
        ok: bool,
        #[serde(default)]
        data: Value,
        #[serde(default)]
        error: Option<Failure>,
    }
    #[derive(Deserialize)]
    struct Failure {
        code: String,
    }
    let answer: Answer = serde_json::from_str(text).map_err(|_| None)?;
    if !answer.ok {
        return Err(answer.error.map(|error| error.code));
    }
    serde_json::from_value(answer.data).map_err(|_| None)
}

/// Those of an answer's `items` that read as they should: one odd task takes none of the others with it.
pub fn readable<T: DeserializeOwned>(items: Vec<Value>) -> Vec<T> {
    items
        .into_iter()
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect()
}

/// Every project as a list, with its open tasks in no order, and one for the tasks in none. `id` makes a list's id for Isle of its
/// own.
pub fn lists(projects: &[Project], items: &[Item], id: impl Fn(&str) -> String) -> Vec<TaskList> {
    let open: Vec<&Item> = items
        .iter()
        .filter(|item| !item.is_done && is_id(&item.id))
        .collect();
    let kept: Vec<&Project> = projects
        .iter()
        .filter(|project| !project.is_archived && is_id(&project.id))
        .filter(|project| {
            !project.is_hidden_from_menu || open.iter().any(|item| list_of(item) == project.id)
        })
        .take(MAX_LISTS)
        .collect();
    let mut lists: Vec<TaskList> = kept
        .iter()
        .map(|project| {
            let name = clean(&project.title, MAX_NAME);
            list(
                id(&project.id),
                if name.is_empty() { "Untitled" } else { &name },
                project.theme.primary.as_deref().map_or(String::new(), hex),
                true,
                tasks(&open, |item| list_of(item) == project.id),
            )
        })
        .collect();
    let known = |item: &Item| kept.iter().any(|project| project.id == list_of(item));
    let loose = tasks(&open, |item| !known(item));
    if !loose.is_empty() {
        // A task made there would go to whichever project Super Productivity has open.
        lists.push(list(
            id(NO_PROJECT),
            "No project",
            String::new(),
            false,
            loose,
        ));
    }
    lists
}

fn list(id: String, name: &str, color: String, add: bool, tasks: Vec<Task>) -> TaskList {
    TaskList {
        id,
        name: name.into(),
        account: NAME.into(),
        color,
        can: Can {
            add,
            complete: true,
            rename: true,
            remove: true,
            due: true,
            track: true,
        },
        state: State::Ready,
        tasks,
        tracked: None,
    }
}

fn tasks(open: &[&Item], here: impl Fn(&Item) -> bool) -> Vec<Task> {
    open.iter()
        .filter(|item| here(item))
        .map(|item| {
            let moment = item.moment();
            Task {
                id: item.id.clone(),
                title: shown(&item.title),
                // A time there wins over a day.
                due: item
                    .due_day
                    .clone()
                    .filter(|day| moment.is_none() && is_day(day))
                    .map(|day| Due { day, time: None }),
                at: moment.map(|at| at / 1000),
                // Each time it repeats it is a task of its own there: any can be ticked off.
                recurring: false,
            }
        })
        .collect()
}

/// The own id of the list `item` is in.
fn list_of(item: &Item) -> &str {
    item.project_id
        .as_deref()
        .filter(|project| !project.is_empty())
        .unwrap_or(NO_PROJECT)
}

fn shown(title: &str) -> String {
    let title = clean(title, MAX_TITLE);
    if title.is_empty() {
        "Untitled".into()
    } else {
        title
    }
}

fn millis(ms: f64) -> u64 {
    // A float's cast stops at the ends, and takes what is no number as 0.
    ms as u64
}

/// Whether `id` can go in an address as it is: its ids are letters, figures, "_" and "-".
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

/// A CSS colour as "#rrggbb": theirs are that, or "rgb(144, 187, 165)". "" for any other.
fn hex(color: &str) -> String {
    let color = color.trim();
    if let Some(digits) = color.strip_prefix('#') {
        let whole = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        return if whole { color.into() } else { String::new() };
    }
    let inside = color
        .strip_prefix("rgb(")
        .and_then(|rest| rest.strip_suffix(')'));
    let parts: Option<Vec<u8>> = inside.and_then(|parts| {
        parts
            .split(',')
            .map(|part| part.trim().parse().ok())
            .collect()
    });
    match parts.as_deref() {
        Some([red, green, blue]) => format!("#{red:02x}{green:02x}{blue:02x}"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn read(projects: Value, items: Value) -> Vec<TaskList> {
        let array = |value: Value| value.as_array().unwrap().clone();
        lists(&readable(array(projects)), &readable(array(items)), |own| {
            format!("sp:{own}")
        })
    }

    #[test]
    fn projects_are_lists_with_their_open_tasks() {
        let lists = read(
            json!([
                {"id": "INBOX_PROJECT", "title": "Inbox", "theme": {"primary": "rgb(144, 187, 165)"}},
                {"id": "p1", "title": "Isle", "theme": {"primary": "#c618e1"}},
                {"id": "old", "title": "Old", "isArchived": true},
                {"id": "hidden", "title": "Hidden", "isHiddenFromMenu": true},
            ]),
            json!([
                {"id": "a", "title": "Later", "projectId": "p1", "dueDay": "2026-12-30"},
                {"id": "b", "title": "Now", "projectId": "p1", "dueWithTime": 1_798_164_000_000_u64, "dueDay": "2026-12-01"},
                {"id": "c", "title": "Done", "projectId": "p1", "isDone": true},
                {"id": "d", "title": "Loose", "projectId": null},
            ]),
        );
        let names: Vec<_> = lists.iter().map(|list| list.name.as_str()).collect();
        assert_eq!(names, ["Inbox", "Isle", "No project"]);
        assert_eq!(lists[0].color, "#90bba5");
        assert_eq!(
            (lists[1].id.as_str(), lists[1].color.as_str()),
            ("sp:p1", "#c618e1")
        );
        let timed = lists[1].tasks.iter().find(|task| task.id == "b").unwrap();
        assert_eq!((timed.at, &timed.due), (Some(1_798_164_000), &None));
        assert_eq!(lists[1].tasks.len(), 2);
        assert!(lists[1].can.add && !lists[2].can.add);
    }

    #[test]
    fn one_odd_task_takes_no_other_with_it() {
        let lists = read(
            json!([{"id": "p1", "title": "a\u{202e}b\nc"}, {"title": "no id"}, 7]),
            json!([
                {"id": "ok", "title": "", "projectId": "p1", "dueDay": "2026-02-31"},
                {"id": "../status", "title": "x", "projectId": "p1"},
                {"id": 4}, null,
            ]),
        );
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].name, "ab c");
        assert_eq!(lists[0].tasks.len(), 1);
        assert_eq!(
            (lists[0].tasks[0].title.as_str(), &lists[0].tasks[0].due),
            ("Untitled", &None)
        );
    }

    #[test]
    fn too_many_projects_are_cut() {
        let projects: Vec<_> = (0..MAX_LISTS + 5)
            .map(|n| json!({"id": format!("p{n}")}))
            .collect();
        let lists = read(json!(projects), json!([]));
        assert_eq!(lists.len(), MAX_LISTS);
    }

    #[test]
    fn the_task_being_timed_is_told_with_its_list() {
        let status: Status = serde_json::from_value(json!({
            "currentTask": {"id": "a", "title": "Write", "projectId": "p1", "timeSpent": 60000, "timeEstimate": 3.6e6},
            "currentTaskId": "a", "taskCount": 3, "todayStr": "2026-12-24", "trackingOnOtherDevice": null,
        }))
        .unwrap();
        let (list, tracked) = status.tracked(5).unwrap();
        assert_eq!(list, "p1");
        assert_eq!(
            (tracked.spent_ms, tracked.estimate_ms, tracked.at_ms),
            (60_000, 3_600_000, 5)
        );
        assert_eq!(status.elsewhere(), None);
    }

    #[test]
    fn a_task_timed_on_another_device_is_told_by_that_devices_name() {
        let on = |other: Value| -> Status {
            serde_json::from_value(json!({"currentTask": null, "trackingOnOtherDevice": other}))
                .unwrap()
        };
        let phone = on(
            json!({"taskId": "a", "deviceLabel": "Phone", "sinceTs": 1, "isPausedForIdle": false}),
        );
        assert_eq!(phone.elsewhere().as_deref(), Some("Phone"));
        assert_eq!(phone.tracked(0), None);
        assert_eq!(
            on(json!({"taskId": null, "deviceLabel": "Phone"})).elsewhere(),
            None
        );
        assert_eq!(
            on(json!({"taskId": "a"})).elsewhere().as_deref(),
            Some("another device")
        );
    }

    #[test]
    fn an_answer_is_its_data_or_its_errors_code() {
        assert_eq!(answer::<u8>(r#"{"ok":true,"data":3}"#), Ok(3));
        let refused = r#"{"ok":false,"error":{"code":"UNAUTHORIZED","message":"x"}}"#;
        assert_eq!(answer::<u8>(refused), Err(Some("UNAUTHORIZED".into())));
        for odd in [
            "",
            "<html>",
            "[]",
            r#"{"ok":true,"data":"x"}"#,
            r#"{"ok":false}"#,
        ] {
            assert_eq!(answer::<u8>(odd), Err(None), "{odd}");
        }
    }

    #[test]
    fn only_a_plain_id_goes_into_an_address() {
        assert!(is_id("V1StGXR8_Z5jdHi6B-myT") && is_id("INBOX_PROJECT"));
        for bad in ["", "a/b", "a?b", "a b", "..", "é", &"a".repeat(201)] {
            assert!(!is_id(bad), "{bad}");
        }
    }

    #[test]
    fn colours_that_are_none_are_left_out() {
        for bad in [
            "",
            "red",
            "#fff",
            "rgb(1,2)",
            "rgb(1,2,300)",
            "#12345g",
            "rgb(1,2,3);x",
        ] {
            assert_eq!(hex(bad), "", "{bad}");
        }
    }

    #[test]
    fn past_the_most_lists_tasks_are_loose_not_lost() {
        let projects: Vec<Project> = (0..MAX_LISTS + 2)
            .map(|n| serde_json::from_value(json!({"id": format!("p{n}"), "title": "P"})).unwrap())
            .collect();
        let last = json!({"id": "a", "title": "Far", "projectId": format!("p{}", MAX_LISTS + 1)});
        let made = lists(&projects, &readable(vec![last]), str::to_owned);
        let loose = made.last().unwrap();
        assert_eq!((loose.id.as_str(), loose.tasks.len()), (NO_PROJECT, 1));
        assert_eq!(made.len(), MAX_LISTS + 1);
    }
}
