// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::path::Path;

use anyhow::Context;
use isle_core::agents::hooks::{self, Hook};
use serde_json::Value;

use super::file;
use super::version::Version;

pub use isle_core::agents::hooks::Spec;

/// In every hook of Isle's, whichever its AI and however it is written.
const MARK: &str = "--agent-hook";

/// Whether all of Isle's hooks of `spec` are in the file.
pub fn hooked(path: &Path, spec: &Spec) -> bool {
    hooks::hooked_in(file::read(path).ok().flatten().as_deref(), spec)
}

/// Whether an AI of version `found` knows every hook of `spec`, as those from `since` on do. One that did not say its
/// version (a slow start) keeps those already in the file at `path`, an older Isle's too.
pub fn knows(found: Option<Version>, since: Version, path: &Path, spec: &Spec) -> bool {
    let there = || hooks::follows_in(file::read(path).ok().flatten().as_deref(), spec);
    found.map_or_else(there, |found| found >= since)
}

/// Adds Isle's hooks (or points them at `command`); whether that changed the file. One that is not JSON is
/// never written.
pub fn install(path: &Path, command: &str, spec: &Spec) -> anyhow::Result<bool> {
    let text = file::read(path).with_context(|| format!("could not read {}", path.display()))?;
    let mut settings = parse(path, text.as_deref())?;
    let changed = add_hooks(&mut settings, command, spec)
        .with_context(|| format!("in {}", path.display()))?;
    if changed {
        save(path, &settings, text.as_deref())?;
    }
    Ok(changed)
}

/// Takes Isle's hooks out; whether there were any.
pub fn remove(path: &Path, spec: &Spec) -> anyhow::Result<bool> {
    let text = file::read(path).with_context(|| format!("could not read {}", path.display()))?;
    let Some(text) = text else {
        return Ok(false);
    };
    // Nothing of Isle's in it: none of its business, whatever it holds.
    if !text.contains(MARK) {
        return Ok(false);
    }
    let mut settings = parse(path, Some(&text))?;
    if !remove_hooks(&mut settings, spec) {
        return Ok(false);
    }
    // As the user had written it, if nothing else changed since: their spaces and long numbers too.
    match file::backup(path).filter(|had| hooks::parse(Some(had)).is_ok_and(|had| had == settings))
    {
        Some(had) => file::write_atomic(path, &had)
            .with_context(|| format!("could not write {}", path.display()))?,
        None => save(path, &settings, Some(&text))?,
    }
    Ok(true)
}

/// The file's JSON; a missing or empty file is an empty object.
fn parse(path: &Path, text: Option<&str>) -> anyhow::Result<Value> {
    hooks::parse(text)
        .with_context(|| format!("{} is not valid JSON; fix it first", path.display()))
}

/// Written as the AIs write it: two spaces, and the old file's final newline.
fn save(path: &Path, settings: &Value, old: Option<&str>) -> anyhow::Result<()> {
    let text = hooks::render(settings, old)?;
    file::backup_once(path).with_context(|| format!("could not back up {}", path.display()))?;
    file::write_atomic(path, &text).with_context(|| format!("could not write {}", path.display()))
}

/// Whether anything changed.
pub(super) fn add_hooks(settings: &mut Value, command: &str, spec: &Spec) -> anyhow::Result<bool> {
    Ok(hooks::add_hooks(settings, &Hook::shell(command), spec)?)
}

/// Whether anything changed. Only lists Isle emptied go, with `hooks` if that empties it.
pub(super) fn remove_hooks(settings: &mut Value, spec: &Spec) -> bool {
    hooks::remove_hooks(settings, spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use isle_core::agents::hooks::{CLAUDE, CLAUDE_LIVE};

    #[test]
    fn a_version_not_said_changes_no_hooks() {
        let dir = file::tests::scratch("knows");
        let path = dir.join("settings.json");
        let isled = dir.join("isled");
        std::fs::write(&isled, "").unwrap();
        let command = format!("{} --agent-hook claude", isled.display());
        let knows = |found| knows(found, (2, 1, 335), &path, &CLAUDE_LIVE);
        install(&path, &command, &CLAUDE).unwrap();
        assert!(!knows(None) && !knows(Some((2, 1, 334))) && knows(Some((2, 1, 335))));
        install(&path, &command, &CLAUDE_LIVE).unwrap();
        assert!(knows(None) && !knows(Some((2, 1, 334))));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_with_nothing_of_isles_is_let_be() {
        let dir = file::tests::scratch("not-ours");
        let path = dir.join("settings.json");
        std::fs::write(&path, "{ // mine\n}").unwrap();
        assert!(!remove(&path, &CLAUDE).unwrap());
        // With a hook of Isle's in it, it has to be read.
        std::fs::write(&path, "{ // isled --agent-hook claude\n}").unwrap();
        assert!(remove(&path, &CLAUDE).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn taken_out_the_file_is_as_the_user_wrote_it() {
        let dir = file::tests::scratch("as-written");
        let path = dir.join("settings.json");
        let theirs = "{\r\n\t\"model\": \"opus\", \"n\": 12345678901234567890123\r\n}";
        std::fs::write(&path, theirs).unwrap();
        assert!(install(&path, "isled --agent-hook claude", &CLAUDE_LIVE).unwrap());
        assert!(remove(&path, &CLAUDE).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
        // Changed by the user meanwhile: what they have now stays, not what they had.
        assert!(install(&path, "isled --agent-hook claude", &CLAUDE).unwrap());
        let now = std::fs::read_to_string(&path)
            .unwrap()
            .replace("opus", "sonnet");
        std::fs::write(&path, now).unwrap();
        assert!(remove(&path, &CLAUDE).unwrap());
        assert!(std::fs::read_to_string(&path).unwrap().contains("sonnet"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
