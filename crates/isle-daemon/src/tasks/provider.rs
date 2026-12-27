// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use isle_core::tasks::{Can, State, Task};
use isle_core::vtodo::VtodoError;
use zbus::fdo;

use crate::eds::UNSURE;

/// Where a list comes from. A new one is a variant here and a module beside `eds`; the compiler then names each
/// place that has to know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    /// The desktop's accounts (Google, Nextcloud, Microsoft...) and its own lists, through Evolution Data Server.
    Eds,
    /// Super Productivity, on this computer, through its local API: a project is a list.
    SuperProductivity,
}

impl Provider {
    fn prefix(self) -> &'static str {
        match self {
            Self::Eds => "eds",
            Self::SuperProductivity => "sp",
        }
    }

    /// A list's id for Isle, from the one its provider gives it.
    pub fn list_id(self, own: &str) -> String {
        format!("{}:{own}", self.prefix())
    }

    /// Whose list `id` is, and that provider's own id for it.
    pub fn of(id: &str) -> Option<(Self, &str)> {
        let (prefix, own) = id.split_once(':')?;
        let provider = [Self::Eds, Self::SuperProductivity]
            .into_iter()
            .find(|p| p.prefix() == prefix)?;
        (!own.is_empty()).then_some((provider, own))
    }
}

/// What a provider says of a list it follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    State(State),
    Can(Can),
    /// Every open task, in place of those before.
    All(Vec<Task>),
    /// New ones, and those that changed.
    Upsert(Vec<Task>),
    /// Gone or done, by id.
    Remove(Vec<String>),
}

/// Why a list was not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskError {
    Offline,
    SignedOut,
    ReadOnly,
    Repeats,
    Gone,
    /// It was changed elsewhere since Isle read it.
    Conflict,
    /// No answer to a change in time: it may be made yet, so it is not sent again.
    Unsure,
    TimedOut,
    /// Super Productivity isn't running, or its local API is off.
    NotOpen,
    /// Super Productivity's access token is missing, or another by now.
    Token,
    /// The keyring that holds that token is locked, or isn't there.
    Locked,
    /// Another device is timing a task.
    Elsewhere,
    /// It has subtasks, which would be deleted with it.
    Parent,
    Failed,
}

impl TaskError {
    /// As the island says it.
    fn words(self) -> &'static str {
        match self {
            Self::Offline => "you're offline · try again once connected",
            Self::SignedOut => "sign in again in Online Accounts",
            Self::ReadOnly => "this list is read only",
            Self::Repeats => "it repeats · change it in its own app",
            Self::Gone => "it's no longer in the list",
            Self::Conflict => "it changed elsewhere · try again",
            Self::Unsure => UNSURE,
            Self::TimedOut => "the list didn't answer · check Online Accounts",
            Self::NotOpen => "open Super Productivity, with its local REST API on",
            Self::Token => "paste Super Productivity's access token in Isle's Settings",
            Self::Locked => "unlock your keyring, which holds Super Productivity's access token",
            Self::Elsewhere => "another device is timing a task · stop it there first",
            Self::Parent => "it has subtasks · delete it in Super Productivity",
            Self::Failed => "couldn't save · check the list's access",
        }
    }
}

impl From<TaskError> for fdo::Error {
    fn from(error: TaskError) -> Self {
        let words = error.words().into();
        match error {
            // Told apart by its name: what was typed is not to be sent again.
            TaskError::Unsure => Self::Timeout(words),
            _ => Self::Failed(words),
        }
    }
}

impl From<VtodoError> for TaskError {
    fn from(error: VtodoError) -> Self {
        match error {
            VtodoError::Repeats => Self::Repeats,
            VtodoError::TooBig | VtodoError::NotOne => Self::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lists_id_says_whose_it_is() {
        let id = Provider::Eds.list_id("abc:1");
        assert_eq!(Provider::of(&id), Some((Provider::Eds, "abc:1")));
        let project = Provider::SuperProductivity.list_id("INBOX_PROJECT");
        assert_eq!(
            Provider::of(&project),
            Some((Provider::SuperProductivity, "INBOX_PROJECT"))
        );
        for bad in ["", "eds", "eds:", "other:abc", ":abc"] {
            assert_eq!(Provider::of(bad), None, "{bad}");
        }
    }
}
