// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! OpenCode runs plugins, not hooks: Isle's is a file of its own, which tells `isled --agent-hook` what a hook would.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail, ensure};

use super::{file, version};
use crate::assistant::{Installed, Provider};

const PLUGIN: &str = include_str!("opencode.js");
/// Only a file with this is Isle's to replace or delete.
const MARK: &str = "// Written by Isle, which replaces or deletes this whole file";

fn folder() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("opencode")
}

pub fn plugin_path() -> PathBuf {
    folder().join("plugins/isle.js")
}

/// What OpenCode puts in its folder as it first starts. With a plugin there and no network, it would wait for it.
pub fn package_path() -> PathBuf {
    folder().join("node_modules/@opencode-ai/plugin/package.json")
}

/// Whether an OpenCode this plugin is written for is installed: 2 loads another kind.
pub fn found() -> bool {
    Provider::Opencode.program().is_some()
        && version::of(Provider::Opencode).is_some_and(|(major, ..)| major == 1)
}

fn plugin(isled: &str, live: bool) -> anyhow::Result<String> {
    // Inside single quotes in the plugin.
    ensure!(
        !isled.contains(['\'', '\\', '\n', '\r']),
        "isled's path {isled} can't go in a plugin"
    );
    let live = if live { "true" } else { "false" };
    Ok(PLUGIN.replace("@ISLED@", isled).replace("@LIVE@", live))
}

fn is_ours(text: &str) -> bool {
    text.contains(MARK)
}

/// Whether the plugin is there, and the isled it runs.
pub fn hooked(path: &Path) -> bool {
    let text = file::read(path).ok().flatten().unwrap_or_default();
    let isled = text
        .lines()
        .find_map(|line| line.strip_prefix("const ISLED = '")?.strip_suffix("';"));
    is_ours(&text) && isled.is_some_and(|isled| Path::new(isled).is_file())
}

/// Whether anything changed.
pub fn install(path: &Path, package: &Path, isled: &str, live: bool) -> anyhow::Result<bool> {
    let wanted = plugin(isled, live)?;
    let there = file::read(path).with_context(|| format!("could not read {}", path.display()))?;
    match there {
        Some(text) if text == wanted => return Ok(false),
        Some(text) if !is_ours(&text) => bail!("{} is not Isle's", path.display()),
        _ => {}
    }
    ensure!(package.is_file(), "OpenCode has not set itself up yet");
    file::write_atomic(path, &wanted)
        .with_context(|| format!("could not write {}", path.display()))?;
    Ok(true)
}

/// Whether there was one to take out.
pub fn remove(path: &Path) -> anyhow::Result<bool> {
    let text = file::read(path).with_context(|| format!("could not read {}", path.display()))?;
    if !text.is_some_and(|text| is_ours(&text)) {
        return Ok(false);
    }
    std::fs::remove_file(path).with_context(|| format!("could not remove {}", path.display()))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("isle-opencode-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("plugins")).unwrap();
        let (isled, package) = (dir.join("isled"), dir.join("package.json"));
        std::fs::write(&isled, "").unwrap();
        std::fs::write(&package, "{}").unwrap();
        (dir.join("plugins/isle.js"), package, isled)
    }

    #[test]
    fn the_plugin_goes_in_once_follows_isled_and_goes_whole() {
        let (path, package, isled) = place("once");
        let isled = isled.to_str().unwrap();
        assert!(!hooked(&path));
        assert!(install(&path, &package, isled, true).unwrap());
        assert!(hooked(&path));
        assert!(!install(&path, &package, isled, true).unwrap());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(&format!("const ISLED = '{isled}';")) && !text.contains("@LIVE@"));
        assert!(install(&path, &package, isled, false).unwrap());
        // The isled it runs is gone: to be put in again.
        std::fs::remove_file(isled).unwrap();
        assert!(!hooked(&path));
        assert!(remove(&path).unwrap());
        assert!(!path.exists() && !remove(&path).unwrap());
    }

    #[test]
    fn a_file_of_the_users_is_never_touched() {
        let (path, package, isled) = place("theirs");
        std::fs::write(&path, "export const Mine = 1;").unwrap();
        assert!(install(&path, &package, isled.to_str().unwrap(), true).is_err());
        assert!(!remove(&path).unwrap() && !hooked(&path));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "export const Mine = 1;"
        );
    }

    #[test]
    fn it_waits_for_opencode_to_set_itself_up() {
        let (path, package, isled) = place("first");
        std::fs::remove_file(&package).unwrap();
        assert!(install(&path, &package, isled.to_str().unwrap(), true).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn a_path_cannot_leave_its_quotes() {
        for path in ["/a'b/isled", "/a\\b/isled", "/a\nb/isled"] {
            assert!(plugin(path, true).is_err());
        }
        assert!(plugin("/a b/isled", true).is_ok());
    }
}
