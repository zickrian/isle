// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Which of the user's accounts a folder of Claude Code's is: it keeps a sign-in per `CLAUDE_CONFIG_DIR`.

use std::path::{Component, Path};

/// Longer names are cut everywhere they show; one this long is no account's.
const MAX_NAME: usize = 24;

/// The account a folder in home is by its name: `.claude-work` is "work". `None` for any other folder.
pub fn named(folder: &str) -> Option<&str> {
    let name = folder.strip_prefix(".claude-")?;
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    (!name.is_empty() && name.len() <= MAX_NAME && name.chars().all(plain)).then_some(name)
}

/// The account of a session that runs with `folder` as its `CLAUDE_CONFIG_DIR` (`None`: not set), as `named` or by
/// the folder's own name; "" for the usual one, `usual`.
pub fn of(folder: Option<&Path>, usual: &Path) -> String {
    let same = |a: &Path, b: &Path| a.components().eq(b.components());
    let Some(folder) =
        folder.filter(|folder| !folder.as_os_str().is_empty() && !same(folder, usual))
    else {
        return String::new();
    };
    let name = match folder.components().next_back() {
        Some(Component::Normal(name)) => name.to_string_lossy(),
        _ => return String::new(),
    };
    let shown: String = named(&name).unwrap_or(name.trim_start_matches('.')).into();
    shown
        .chars()
        .filter(|&c| !super::hides(c))
        .take(MAX_NAME)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_is_named_by_its_folder() {
        assert_eq!(named(".claude-pro"), Some("pro"));
        assert_eq!(named(".claude-my.work_2"), Some("my.work_2"));
        for other in [
            ".claude",
            ".claude-",
            "claude-pro",
            ".claude-a b",
            ".claude-é",
            ".claude.json",
            ".codex-pro",
        ] {
            assert_eq!(named(other), None, "{other}");
        }
        assert_eq!(named(&format!(".claude-{}", "a".repeat(25))), None);
    }

    #[test]
    fn a_session_is_of_the_folder_it_runs_with() {
        let usual = Path::new("/home/a/.claude");
        let of = |folder: Option<&str>| of(folder.map(Path::new), usual);
        assert_eq!(of(None), "");
        assert_eq!(of(Some("")), "");
        assert_eq!(of(Some("/home/a/.claude/")), "");
        assert_eq!(of(Some("/home/a/.claude-pro")), "pro");
        assert_eq!(of(Some("/srv/claude-team/")), "claude-team");
        assert_eq!(of(Some("/srv/.ai")), "ai");
        assert_eq!(of(Some("/")), "");
        assert_eq!(of(Some("/srv/a\u{202e}b\n")), "ab");
        assert_eq!(
            of(Some(&format!("/srv/{}", "é".repeat(60))))
                .chars()
                .count(),
            MAX_NAME
        );
    }
}
