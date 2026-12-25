// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use crate::assistant::{Installed, Provider};

pub type Version = (u32, u32, u32);

/// An AI slower than this to say its version is left without an answer.
const TIMEOUT: Duration = Duration::from_secs(5);

/// A program asked: where it is, when it last changed, and what it said.
type Asked = (PathBuf, Option<SystemTime>, Version);

static ASKED: Mutex<Vec<Asked>> = Mutex::new(Vec::new());

/// The version of `ai` installed; `None` when it does not say. Asked once, and again after an update.
pub fn of(ai: Provider) -> Option<Version> {
    // The file itself, past any link: an update may leave the link's own date as it was.
    let program = std::fs::canonicalize(ai.program()?).ok()?;
    let changed = std::fs::metadata(&program)
        .and_then(|meta| meta.modified())
        .ok();
    let asked = || {
        ASKED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    if let Some((.., version)) = asked()
        .iter()
        .find(|(path, at, _)| *path == program && *at == changed)
    {
        return Some(*version);
    }
    let version = ask(&program, TIMEOUT);
    // One that did not answer is asked again next time: it may only have been slow.
    if let Some(version) = version {
        let mut asked = asked();
        asked.retain(|(path, ..)| *path != program);
        asked.push((program, changed, version));
    }
    version
}

/// Runs `program --version`, and ends it after `timeout`.
fn ask(program: &Path, timeout: Duration) -> Option<Version> {
    let mut child = Command::new(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + timeout;
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() >= deadline {
            child.kill().ok();
            child.wait().ok();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output().ok()?;
    read(&String::from_utf8_lossy(&output.stdout))
}

/// "codex-cli 0.163.0" and "2.1.335 (Claude Code)": the first number with dots in it.
fn read(text: &str) -> Option<Version> {
    let numbers = text
        .split_whitespace()
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))?;
    let mut parts = numbers.split(['.', '-', '+']).map(str::parse::<u32>);
    let mut next = || parts.next()?.ok();
    Some((next()?, next()?, next().unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_each_ai_says() {
        assert_eq!(read("codex-cli 0.163.0"), Some((0, 163, 0)));
        assert_eq!(read("2.1.335 (Claude Code)\n"), Some((2, 1, 335)));
        assert_eq!(read("codex-cli 0.177.0-alpha.2"), Some((0, 177, 0)));
        assert_eq!(read("0.99"), Some((0, 99, 0)));
        assert_eq!(read("codex"), None);
        assert_eq!(read(""), None);
    }

    #[test]
    fn one_that_never_answers_is_left() {
        let started = Instant::now();
        assert_eq!(ask(Path::new("/nowhere/claude"), TIMEOUT), None);
        let dir = crate::agents::file::tests::scratch("version");
        let slow = dir.join("slow");
        std::fs::write(
            &slow,
            "#!/bin/sh
exec sleep 30
",
        )
        .unwrap();
        std::fs::set_permissions(&slow, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        assert_eq!(ask(&slow, Duration::from_millis(100)), None);
        assert!(started.elapsed() < Duration::from_secs(2));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
