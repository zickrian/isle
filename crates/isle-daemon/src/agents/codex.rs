// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use toml_edit::{Array, DocumentMut, Item, value};

use super::file;
use super::json_hooks::{self, Spec};
use super::version::{self, Version};
use crate::assistant::Provider;

/// The hook events Isle listens to (isle-core's, the same on Windows); an approval waits for the user's answer
/// up to ten minutes.
pub const SPEC: Spec = isle_core::agents::hooks::CODEX;
/// The first Codex with hooks.
const HOOKS_SINCE: Version = (0, 124, 0);
/// The first Codex that knows every step of a session Isle listens to.
const LIVE_SINCE: Version = (0, 177, 0);

/// `$CODEX_HOME/hooks.json`, else `~/.codex/hooks.json`.
pub fn hooks_path() -> PathBuf {
    config_path().with_file_name("hooks.json")
}

const LIVE: Spec = isle_core::agents::hooks::CODEX_LIVE;

/// Whether the installed Codex has hooks; unknown counts as yes (a current one).
fn has_hooks() -> bool {
    version::of(Provider::Codex).is_none_or(|found| found >= HOOKS_SINCE)
}

/// The hooks to put in: with each step of the sessions if `live`, in a Codex known to have them all.
fn spec(live: bool) -> &'static Spec {
    let found = || version::of(Provider::Codex);
    if live && json_hooks::knows(found(), LIVE_SINCE, &hooks_path(), &LIVE) {
        &LIVE
    } else {
        &SPEC
    }
}

/// Whether Codex runs Isle's hooks (or, an older one, notifies Isle). An older `notify` left after Codex
/// gained hooks counts as not hooked, so the hooks go in at the next sync.
pub fn hooked(path: &Path) -> bool {
    json_hooks::hooked(&hooks_path(), &SPEC) || (notifies(path) && !has_hooks())
}

/// Isle's hooks in hooks.json, and an older `notify` of Isle's taken out; an old Codex gets `notify`.
/// Whether its hooks changed, which Codex then has the user look over.
pub fn install(path: &Path, isled: &str, command: &str, live: bool) -> anyhow::Result<bool> {
    if !has_hooks() {
        return install_notify(path, isled).map(|()| false);
    }
    let changed = json_hooks::install(&hooks_path(), command, spec(live))?;
    remove_notify(path)?;
    Ok(changed)
}

/// Takes Isle's hooks and `notify` out; whether there were any.
pub fn remove(path: &Path) -> anyhow::Result<bool> {
    let hooks = json_hooks::remove(&hooks_path(), &SPEC)?;
    let notify = remove_notify(path)?;
    Ok(hooks || notify)
}

/// `$CODEX_HOME/config.toml`, else `~/.codex/config.toml`.
pub fn config_path() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .filter(|dir| !dir.is_empty())
        .map_or_else(
            || dirs::home_dir().unwrap_or_default().join(".codex"),
            PathBuf::from,
        )
        .join("config.toml")
}

/// The strings of a TOML array, such as `notify`'s command line.
fn words(item: &Item) -> Vec<&str> {
    let array = item.as_array().into_iter().flatten();
    array.filter_map(|word| word.as_str()).collect()
}

/// Whether a `notify` runs some isled, this one or another install's.
fn is_ours(item: &Item) -> bool {
    words(item)
        .windows(2)
        .any(|pair| pair == ["--agent-hook", "codex"])
}

/// Isle's `notify` command line.
fn notify(isled: &str) -> Array {
    Array::from_iter([isled, "--agent-hook", "codex"])
}

/// Whether Codex notifies Isle.
fn notifies(path: &Path) -> bool {
    file::read(path)
        .ok()
        .flatten()
        .and_then(|text| text.parse::<DocumentMut>().ok())
        .is_some_and(|config| config.get("notify").is_some_and(is_ours))
}

/// Points `notify` at isled; never over another program's.
fn install_notify(path: &Path, isled: &str) -> anyhow::Result<()> {
    let text = file::read(path).with_context(|| format!("could not read {}", path.display()))?;
    let mut config = parse(path, text.as_deref())?;
    match config.get("notify") {
        // Isle's, but maybe another isled's: pointed at this one.
        Some(item) if is_ours(item) => {
            if words(item) == [isled, "--agent-hook", "codex"] {
                return Ok(());
            }
        }
        Some(_) => bail!("Codex already sends its notifications to another program"),
        None => {}
    }
    config["notify"] = value(notify(isled));
    save(path, &config)
}

/// Takes Isle's `notify` out; whether it was there.
fn remove_notify(path: &Path) -> anyhow::Result<bool> {
    let text = file::read(path).with_context(|| format!("could not read {}", path.display()))?;
    let Some(text) = text else {
        return Ok(false);
    };
    let mut config = parse(path, Some(&text))?;
    if !config.get("notify").is_some_and(is_ours) {
        return Ok(false);
    }
    config.remove("notify");
    save(path, &config)?;
    Ok(true)
}

/// A missing config reads as empty; a broken one is left for the user to fix.
fn parse(path: &Path, text: Option<&str>) -> anyhow::Result<DocumentMut> {
    text.unwrap_or_default()
        .parse()
        .with_context(|| format!("{} is not valid TOML; fix it first", path.display()))
}

/// Writes the config whole, keeping the user's original as a backup the first time.
fn save(path: &Path, config: &DocumentMut) -> anyhow::Result<()> {
    file::backup_once(path).with_context(|| format!("could not back up {}", path.display()))?;
    file::write_atomic(path, &config.to_string())
        .with_context(|| format!("could not write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::agents::file::tests::scratch;

    const ISLED: &str = "/usr/bin/isled";

    #[test]
    fn notify_goes_in_above_the_tables_and_comes_out_again() {
        let dir = scratch("codex-install");
        let path = dir.join("config.toml");
        let before = "# My Codex\nmodel = \"gpt-5\"  # the best\n\n[projects.\"/home/a\"]\ntrust_level = \"trusted\"\n";
        fs::write(&path, before).unwrap();
        assert!(!notifies(&path));
        install_notify(&path, ISLED).unwrap();
        assert!(notifies(&path));
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(
            text,
            "# My Codex\nmodel = \"gpt-5\"  # the best\nnotify = [\"/usr/bin/isled\", \"--agent-hook\", \"codex\"]\n\n[projects.\"/home/a\"]\ntrust_level = \"trusted\"\n"
        );
        assert_eq!(
            fs::read_to_string(file::sibling(&path, ".isle-backup")).unwrap(),
            before
        );
        install_notify(&path, ISLED).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert!(remove_notify(&path).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        assert!(!remove_notify(&path).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn another_programs_notify_is_left_alone() {
        let dir = scratch("codex-other");
        let path = dir.join("config.toml");
        let before = "notify = [\"notify-send\", \"Codex\"]\n";
        fs::write(&path, before).unwrap();
        let err = install_notify(&path, ISLED).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Codex already sends its notifications to another program"
        );
        assert!(!remove_notify(&path).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        fs::write(&path, "notify = [").unwrap();
        assert!(install_notify(&path, ISLED).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "notify = [");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_config_is_made_with_one_line() {
        let dir = scratch("codex-new");
        let path = dir.join("codex/config.toml");
        install_notify(&path, "/home/a b/.local/bin/isled").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "notify = [\"/home/a b/.local/bin/isled\", \"--agent-hook\", \"codex\"]\n"
        );
        // Another isled's entry is Isle's too: pointed at this one.
        install_notify(&path, ISLED).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "notify = [\"/usr/bin/isled\", \"--agent-hook\", \"codex\"]\n"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
