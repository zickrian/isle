// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The accounts Claude Code is signed in to on this computer: the usual one, and one for each other folder it was
//! run with (`CLAUDE_CONFIG_DIR=~/.claude-work claude`).

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use isle_core::agents::account;
use serde_json::Value;

/// More folders than this are not looked at.
const MAX: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// "" for the usual one.
    pub name: String,
    /// Its settings and sign-in.
    pub dir: PathBuf,
    /// Who is signed in, and its plan (`.claude.json`).
    pub state: PathBuf,
}

impl Account {
    /// The one Claude Code uses when told nothing else, which the assistant uses too.
    pub fn usual() -> Self {
        Self {
            name: String::new(),
            dir: crate::assistant::claude_config_dir(),
            state: crate::assistant::claude_state_file(),
        }
    }

    /// Its plan's id on the Usage page: "claude", or "claude:work".
    pub fn id(&self) -> String {
        match self.name.as_str() {
            "" => "claude".to_owned(),
            name => format!("claude:{name}"),
        }
    }

    pub fn sign_in(&self) -> PathBuf {
        self.dir.join(".credentials.json")
    }

    pub fn settings(&self) -> PathBuf {
        self.dir.join("settings.json")
    }

    /// Whose it is, to tell one account in two folders; `None` when it does not say.
    fn owner(&self) -> Option<(String, String)> {
        let state: Value = serde_json::from_slice(&fs::read(&self.state).ok()?).ok()?;
        let id = |key: &str| {
            state["oauthAccount"][key]
                .as_str()
                .filter(|id| !id.is_empty())
        };
        Some((
            id("accountUuid")?.to_owned(),
            id("organizationUuid")?.to_owned(),
        ))
    }
}

/// The usual account's folder and the others', signed in or not.
pub fn folders() -> Vec<Account> {
    let usual = Account::usual();
    let others = others_in(&dirs::home_dir().unwrap_or_default(), &usual.dir);
    std::iter::once(usual).chain(others).collect()
}

/// Those signed in but `hidden` (by their plans' ids), each once: two folders of one account share its limits.
pub fn signed_in(hidden: &[String]) -> Vec<Account> {
    let found = folders()
        .into_iter()
        .filter(|account| !hidden.contains(&account.id()) && account.sign_in().exists());
    once(found.collect())
}

fn once(accounts: Vec<Account>) -> Vec<Account> {
    if accounts.len() < 2 {
        return accounts;
    }
    let mut owners = Vec::new();
    accounts
        .into_iter()
        .filter(|account| {
            let owner = account.owner();
            let again = owner.is_some() && owners.contains(&owner);
            owners.push(owner);
            !again
        })
        .collect()
}

/// The user's own folders in `home` that are named as an account's, and that name. Links and other users' folders are
/// left alone.
fn named_in(home: &Path) -> Vec<(String, PathBuf)> {
    let Ok(owner) = fs::metadata(home).map(|home| home.uid()) else {
        return Vec::new();
    };
    fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = account::named(name.to_str()?)?.to_owned();
            // Of the entry itself: a link is none.
            let own = entry
                .metadata()
                .is_ok_and(|dir| dir.is_dir() && dir.uid() == owner);
            own.then(|| (name, entry.path()))
        })
        .collect()
}

/// All of them, signed out or left behind too.
pub fn any_folders() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    named_in(&home).into_iter().map(|(_, dir)| dir).collect()
}

/// The folders in `home` that Claude Code itself was run with, other than `usual`: its state is in them, which a copy
/// of `~/.claude` does not have.
fn others_in(home: &Path, usual: &Path) -> Vec<Account> {
    let usual = fs::canonicalize(usual).unwrap_or_else(|_| usual.to_owned());
    let mut found: Vec<Account> = named_in(home)
        .into_iter()
        .filter_map(|(name, dir)| {
            let state = dir.join(".claude.json");
            (state.is_file() && fs::canonicalize(&dir).is_ok_and(|dir| dir != usual))
                .then_some(Account { name, dir, state })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.truncate(MAX);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> PathBuf {
        let home =
            std::env::temp_dir().join(format!("isle-accounts-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join(".claude")).unwrap();
        home
    }

    fn put(home: &Path, folder: &str, state: &str) {
        fs::create_dir_all(home.join(folder)).unwrap();
        fs::write(home.join(folder).join(".claude.json"), state).unwrap();
    }

    #[test]
    fn finds_the_folders_claude_code_was_run_with() {
        let home = home("find");
        put(&home, ".claude-work", "{}");
        put(&home, ".claude-pro", "{}");
        // A copy of the usual folder, a link, a file, another program's.
        fs::create_dir_all(home.join(".claude-backup")).unwrap();
        fs::write(home.join(".claude-backup/.credentials.json"), "{}").unwrap();
        std::os::unix::fs::symlink(home.join(".claude-pro"), home.join(".claude-link")).unwrap();
        fs::write(home.join(".claude-file"), "").unwrap();
        put(&home, ".codex-pro", "{}");
        let names = |usual: &str| {
            let found = others_in(&home, &home.join(usual));
            found
                .into_iter()
                .map(|account| account.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(".claude"), ["pro", "work"]);
        // Isle itself run with one of them: that is the usual one.
        assert_eq!(names(".claude-pro"), ["work"]);
        assert_eq!(others_in(&home.join("none"), &home), []);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn one_account_in_two_folders_is_one() {
        let home = home("once");
        let who = |a: &str, o: &str| {
            format!(r#"{{"oauthAccount": {{"accountUuid": "{a}", "organizationUuid": "{o}"}}}}"#)
        };
        put(&home, ".claude-a", &who("1", "x"));
        put(&home, ".claude-b", &who("1", "x"));
        // The same person in another organization has other limits; one that does not say stays.
        put(&home, ".claude-c", &who("1", "y"));
        put(&home, ".claude-d", "{}");
        put(&home, ".claude-e", "not json");
        let names: Vec<String> = once(others_in(&home, &home.join(".claude")))
            .into_iter()
            .map(|account| account.name)
            .collect();
        assert_eq!(names, ["a", "c", "d", "e"]);
        fs::remove_dir_all(home).unwrap();
    }
}
