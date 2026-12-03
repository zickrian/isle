// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What Settings asks before a button that cannot be undone does its work (clearing a history, resetting every
//! setting). Windows 11's own Settings asks such things in place, under the button, with the action named on its
//! button and Cancel beside it; Isle's Settings turns the row itself into the question (`win/settings_window.rs`
//! draws it). Here are only the words, platform-free.

use crate::panel::Key;

/// A question in a row: its words in place of the row's own, and the word on the button that does it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Question {
    pub title: &'static str,
    pub subtitle: &'static str,
    pub action: &'static str,
}

/// What `key`'s button asks before it does its work; nothing for a button that does what it says at once (or can
/// be undone, as moving a tab).
pub fn question(key: Key) -> Option<Question> {
    let (title, subtitle, action) = match key {
        Key::ClearClipboard => (
            "Clear clipboard history?",
            "Everything you copied goes; pinned items stay",
            "Clear history",
        ),
        Key::ClearAppUsage => (
            "Clear app usage?",
            "Every app\u{2019}s time recorded so far goes; this can\u{2019}t be undone",
            "Clear",
        ),
        Key::ClearChat => (
            "Clear the conversation?",
            "Deleted here and from the AI\u{2019}s own history on this computer",
            "Clear",
        ),
        Key::ResetSettings => (
            "Reset every setting?",
            "Back to how Isle came, the Timer\u{2019}s lengths too; your data stays",
            "Reset",
        ),
        _ => return None,
    };
    Some(Question {
        title,
        subtitle,
        action,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_cannot_be_undone_is_asked_and_its_button_names_it() {
        for key in [
            Key::ClearClipboard,
            Key::ClearAppUsage,
            Key::ClearChat,
            Key::ResetSettings,
        ] {
            let asked = question(key).unwrap();
            assert!(asked.title.ends_with('?'));
            assert!(!asked.action.is_empty() && asked.action != "OK");
        }
        assert_eq!(question(Key::ResetPageOrder), None);
        assert_eq!(question(Key::BugReport), None);
        assert_eq!(question(Key::IgnoredApp(0)), None);
    }
}
