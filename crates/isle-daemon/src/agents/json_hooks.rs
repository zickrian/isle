// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Isle's hooks in a JSON hooks file of the shape Claude Code's settings.json and Codex's hooks.json share,
//! read and written with care (`file`). What changes in the file is isle-core's (agents/hooks.rs), the same on
//! every system; everything else in it is left as it was, in its order.

use std::path::Path;

use anyhow::Context;
use isle_core::agents::hooks::{self, Hook};
use serde_json::Value;

use super::file;

pub use isle_core::agents::hooks::Spec;

/// Whether all of Isle's hooks of `spec` are in the file.
pub fn hooked(path: &Path, spec: &Spec) -> bool {
    hooks::hooked_in(file::read(path).ok().flatten().as_deref(), spec)
}

/// Adds Isle's hooks (or points them at `command`); a file that is not JSON is never written.
pub fn install(path: &Path, command: &str, spec: &Spec) -> anyhow::Result<()> {
    let text = file::read(path).with_context(|| format!("could not read {}", path.display()))?;
    let mut settings = parse(path, text.as_deref())?;
    if add_hooks(&mut settings, command, spec).with_context(|| format!("in {}", path.display()))? {
        save(path, &settings, text.as_deref())?;
    }
    Ok(())
}

/// Takes Isle's hooks out; whether there were any.
pub fn remove(path: &Path, spec: &Spec) -> anyhow::Result<bool> {
    let text = file::read(path).with_context(|| format!("could not read {}", path.display()))?;
    let Some(text) = text else {
        return Ok(false);
    };
    let mut settings = parse(path, Some(&text))?;
    let removed = remove_hooks(&mut settings, spec);
    if removed {
        save(path, &settings, Some(&text))?;
    }
    Ok(removed)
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
