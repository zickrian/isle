// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::HashSet;
use std::ops::{Deref, DerefMut};
use std::os::unix::process::CommandExt as _;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio::process::{Child, Command};

/// How much they give way to the desktop (see nice(1)).
const NICENESS: libc::c_int = 10;
/// A line of an AI CLI's output longer than this (a whole file it read, say) is skipped, never kept.
const MAX_LINE: usize = 8 * 1024 * 1024;

/// The process groups of the helpers running now, for `kill_all` as isled exits without dropping them.
static GROUPS: Mutex<Option<HashSet<libc::pid_t>>> = Mutex::new(None);

/// A started helper and its process group; dropped, the whole group is killed.
pub struct Group(Child, Option<libc::pid_t>);

/// Starts `command` in a process group of its own, at a lower priority. Its own folder leads its PATH, so
/// a CLI that starts with `#!/usr/bin/env node` finds the Node installed beside it (nvm, volta…).
pub fn spawn(command: &mut Command) -> std::io::Result<Group> {
    let program = std::path::PathBuf::from(command.as_std().get_program());
    let path = path_for(&program);
    // It never gains privileges (no setuid sudo or pkexec), unless it runs from a snap, whose launcher
    // needs them.
    if !from_snap(&program, path.as_deref()) {
        // SAFETY: prctl is async-signal-safe and only reads its integer arguments.
        unsafe {
            command.pre_exec(|| {
                if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            });
        }
    }
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let child = command.process_group(0).kill_on_drop(true).spawn()?;
    if let Some(pid) = child.id() {
        // SAFETY: setpriority only reads its plain integer arguments.
        unsafe { libc::setpriority(libc::PRIO_PGRP, pid, NICENESS) };
    }
    let group = child.id().and_then(|pid| libc::pid_t::try_from(pid).ok());
    if let Some(group) = group {
        groups().get_or_insert_default().insert(group);
    }
    Ok(Group(child, group))
}

fn groups() -> std::sync::MutexGuard<'static, Option<HashSet<libc::pid_t>>> {
    GROUPS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Kills every helper's group still running: isled is exiting (SIGTERM) without running their drops.
pub fn kill_all() {
    for group in groups().take().unwrap_or_default() {
        // SAFETY: killpg only reads its plain integer arguments.
        unsafe { libc::killpg(group, libc::SIGKILL) };
    }
}

/// Runs `command` (in a group of its own, as `spawn`) to its end and returns its output, or `None` when it did
/// not end within `limit`: then its whole group is killed.
pub async fn output(
    command: &mut Command,
    limit: Duration,
) -> std::io::Result<Option<std::process::Output>> {
    command.stdout(std::process::Stdio::piped());
    let mut group = spawn(command)?;
    let Some(mut stdout) = group.stdout.take() else {
        return Ok(None);
    };
    let run = async {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).await.ok()?;
        let status = group.wait().await.ok()?;
        Some(std::process::Output {
            status,
            stdout: bytes,
            stderr: Vec::new(),
        })
    };
    Ok(tokio::time::timeout(limit, run).await.ok().flatten())
}

/// For a blocking `std` command: puts it in a process group of its own, so `wait_or_kill` can end what it starts.
pub fn own_group(command: &mut std::process::Command) -> &mut std::process::Command {
    command.process_group(0)
}

/// Waits for `child` (started with `own_group`) up to `limit`; past it, kills its whole group and returns `None`.
/// Blocking.
pub fn wait_or_kill(
    child: &mut std::process::Child,
    limit: Duration,
) -> std::io::Result<Option<std::process::ExitStatus>> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if start.elapsed() >= limit {
            if let Ok(group) = libc::pid_t::try_from(child.id()) {
                // SAFETY: killpg only reads its plain integer arguments.
                unsafe { libc::killpg(group, libc::SIGKILL) };
            }
            child.wait()?;
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whether `program`, or the Node it would run on, is a snap's.
fn from_snap(program: &std::path::Path, path: Option<&std::ffi::OsStr>) -> bool {
    let snap = |path: &std::path::Path| {
        std::fs::canonicalize(path)
            .is_ok_and(|real| real.starts_with("/snap") || real.ends_with("usr/bin/snap"))
    };
    let path = path.map_or_else(
        || std::env::var_os("PATH").unwrap_or_default(),
        std::ffi::OsStr::to_os_string,
    );
    let node = std::env::split_paths(&path)
        .map(|dir| dir.join("node"))
        .find(|node| node.is_file());
    snap(program)
        || program.starts_with("/snap")
        || node.is_some_and(|node| node.starts_with("/snap") || snap(&node))
}

/// The PATH for `program`: its own folder first, then isled's.
pub fn path_for(program: &std::path::Path) -> Option<std::ffi::OsString> {
    let dir = program.parent().filter(|dir| !dir.as_os_str().is_empty())?;
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs = std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&path));
    std::env::join_paths(dirs).ok()
}

/// Whether a process with this id runs (or waits to be reaped), the user's or not.
fn exists(pid: libc::pid_t) -> bool {
    // SAFETY: kill only reads its plain integer arguments; signal 0 is only a check.
    let found = unsafe { libc::kill(pid, 0) } == 0;
    found || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

impl Drop for Group {
    /// Kills the helper and everything it started.
    fn drop(&mut self) {
        // Its group, led by it: the node workers or servers an AI CLI starts go with it, also those still there
        // once it ended itself. The system gives its number to no new process while any of them is left: one that
        // has it after the helper was waited for means the group is gone, and it is another's.
        if let Some(group) = self.1
            && (self.0.id().is_some() || !exists(group))
        {
            // SAFETY: killpg only reads its plain integer arguments.
            unsafe { libc::killpg(group, libc::SIGKILL) };
        }
        if let (Some(group), Some(groups)) = (self.1, groups().as_mut()) {
            groups.remove(&group);
        }
    }
}

impl Deref for Group {
    type Target = Child;

    /// The child process, for its pipes and exit status.
    fn deref(&self) -> &Child {
        &self.0
    }
}

impl DerefMut for Group {
    /// The child process, to take its pipes or wait on it.
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

/// An AI CLI's JSON events, a line at a time, skipping those that cannot matter unparsed.
pub struct Events<R> {
    reader: BufReader<R>,
    line: Vec<u8>,
    limit: usize,
}

impl<R: AsyncRead + Unpin> Events<R> {
    /// Reads events from a CLI's stdout, skipping lines over 8 MiB.
    pub fn new(output: R) -> Self {
        Self::with_limit(output, MAX_LINE)
    }

    /// As `new`, with a smaller line limit for tests.
    fn with_limit(output: R, limit: usize) -> Self {
        Self {
            reader: BufReader::new(output),
            line: Vec::new(),
            limit,
        }
    }

    /// The next event holding one of `words` (each with its quotes, e.g. `"result"`: a key or a
    /// value), parsed; `None` once the output ends.
    pub async fn next(&mut self, words: &[&str]) -> std::io::Result<Option<serde_json::Value>> {
        loop {
            let Some(line) = self.next_line().await? else {
                return Ok(None);
            };
            if !words.iter().any(|word| line.contains(word)) {
                continue;
            }
            if let Ok(event) = serde_json::from_str(line) {
                return Ok(Some(event));
            }
        }
    }

    /// The next line, empty when it was too long to keep; `None` at the end.
    async fn next_line(&mut self) -> std::io::Result<Option<&str>> {
        self.line.clear();
        let mut skipped = false;
        let mut read_any = false;
        loop {
            let buffer = self.reader.fill_buf().await?;
            if buffer.is_empty() {
                if !read_any {
                    return Ok(None);
                }
                break;
            }
            read_any = true;
            let (part, ends) = match buffer.iter().position(|&byte| byte == b'\n') {
                Some(at) => (&buffer[..at], true),
                None => (buffer, false),
            };
            if skipped || self.line.len() + part.len() > self.limit {
                skipped = true;
                self.line.clear();
            } else {
                self.line.extend_from_slice(part);
            }
            let used = part.len() + usize::from(ends);
            self.reader.consume(used);
            if ends {
                break;
            }
        }
        if self.line.last() == Some(&b'\r') {
            self.line.pop();
        }
        Ok(Some(std::str::from_utf8(&self.line).unwrap_or_default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn skips_lines_that_cannot_matter() {
        let output: &[u8] = b"{\"type\":\"user\",\"content\":\"x\"}\nnot json \"result\"\n\
            {\"type\":\"result\",\"n\":1}\r\n{\"type\":\"result\",\"n\":2}";
        let mut events = Events::new(output);
        let words = ["\"result\""];
        assert_eq!(events.next(&words).await.unwrap().unwrap()["n"], 1);
        // The last line may end without a newline.
        assert_eq!(events.next(&words).await.unwrap().unwrap()["n"], 2);
        assert!(events.next(&words).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn skips_lines_too_long_to_keep() {
        let long = format!("{{\"type\":\"result\",\"text\":\"{}\"}}\n", "x".repeat(100));
        let output = format!("{long}{{\"type\":\"result\",\"n\":3}}\n");
        let mut events = Events::with_limit(output.as_bytes(), 64);
        let event = events.next(&["\"result\""]).await.unwrap().unwrap();
        assert_eq!(event["n"], 3);
    }

    #[tokio::test]
    async fn takes_its_whole_group_along() {
        // A shell that leaves a grandchild running, as an AI CLI's node workers would.
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 30 & echo $!; wait"]);
        command.stdout(std::process::Stdio::piped());
        let mut group = spawn(&mut command).unwrap();
        let stdout = group.stdout.take().unwrap();
        let mut lines = tokio::io::AsyncBufReadExt::lines(tokio::io::BufReader::new(stdout));
        let grandchild: i32 = lines.next_line().await.unwrap().unwrap().parse().unwrap();
        drop(group);
        assert_gone(grandchild).await;
    }

    #[tokio::test]
    async fn takes_its_group_along_after_it_ended_itself() {
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 30 & echo $!"]);
        command.stdout(std::process::Stdio::piped());
        let mut group = spawn(&mut command).unwrap();
        let stdout = group.stdout.take().unwrap();
        let mut lines = tokio::io::AsyncBufReadExt::lines(tokio::io::BufReader::new(stdout));
        let grandchild: i32 = lines.next_line().await.unwrap().unwrap().parse().unwrap();
        assert!(group.wait().await.unwrap().success());
        assert!(exists(grandchild));
        drop(group);
        assert_gone(grandchild).await;
    }

    /// Fails if `grandchild` still runs a moment later.
    async fn assert_gone(grandchild: i32) {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        // Gone, or a zombie left for whoever adopted it to reap.
        let state = std::fs::read_to_string(format!("/proc/{grandchild}/stat")).unwrap_or_default();
        let alive = state
            .rsplit(')')
            .next()
            .is_some_and(|rest| !rest.trim_start().starts_with('Z') && !rest.is_empty());
        assert!(!alive, "the grandchild outlived its group");
    }
}
