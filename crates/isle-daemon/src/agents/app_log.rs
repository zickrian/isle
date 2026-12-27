// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Follows Claude Desktop's log for the permissions it asks by itself (see isle-core's `app_log`), each account's app
//! its own; only while one of its sessions is at work. Read from its end on, and nothing of it is kept.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use futures_util::StreamExt;
use inotify::{Inotify, WatchMask};
use isle_core::agents::app_log::{Word, read};
use log::debug;
use tokio::time::{Instant, sleep, sleep_until};

use super::live::Live;

const NAME: &str = "main.log";
/// One answered sooner than this is not told of: the user is there, answering.
const SETTLE: Duration = Duration::from_millis(1500);
/// What was asked this long before the log is followed still counts: the step that has it followed comes just before.
const JUST_NOW: Duration = Duration::from_secs(10);
/// How much of the log's end may hold that, and the longest line read.
const MAX_BACK: u64 = 64 * 1024;
/// Asks told of a little later, at most.
const MAX_DUE: usize = 32;
/// After the log could not be followed, before it is tried again.
const AGAIN: Duration = Duration::from_secs(60);

/// Follows the logs whenever a session's app may ask, for as long as isled runs.
pub async fn follow(live: Arc<Live>) {
    let mut wanted = live.app_may_ask();
    let config = dirs::config_dir().unwrap_or_default();
    loop {
        if wanted.wait_for(|on| *on).await.is_err() {
            return;
        }
        let failed = tokio::select! {
            result = follow_all(&live, &config) => result.err(),
            _ = wanted.wait_for(|on| !*on) => None,
        };
        if let Some(err) = failed {
            debug!("could not follow Claude Desktop's log: {err:#}");
            sleep(AGAIN).await;
        }
    }
}

/// The folders of logs of Claude Desktop in `config`: "Claude", and another account's ("Claude-work").
fn folders(config: &Path) -> Vec<PathBuf> {
    let its = |name: &str| name == "Claude" || name.starts_with("Claude-");
    std::fs::read_dir(config)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(its))
        .map(|entry| entry.path().join("logs"))
        .filter(|dir| dir.is_dir())
        .collect()
}

async fn follow_all(live: &Live, config: &Path) -> anyhow::Result<()> {
    let inotify = Inotify::init()?;
    let since = crate::clock::log_time(JUST_NOW);
    let mut logs = Vec::new();
    for dir in folders(config) {
        // Before it is read: nothing written in between is missed.
        inotify.watches().add(
            &dir,
            WatchMask::MODIFY | WatchMask::CREATE | WatchMask::MOVED_TO,
        )?;
        logs.push(Log::at_end(dir.join(NAME)));
    }
    anyhow::ensure!(!logs.is_empty(), "there is none");
    let mut events = inotify.into_event_stream([0u8; 4096])?;
    let mut due: Vec<(Instant, Word)> = Vec::new();
    loop {
        for log in &mut logs {
            log.new_lines(|line| match read(line) {
                Some((at, asked @ Word::Asked { .. })) if at >= since.as_str() => {
                    if due.len() < MAX_DUE {
                        due.push((Instant::now() + SETTLE, asked));
                    }
                }
                Some((_, Word::Over { id: over })) => {
                    due.retain(|(_, word)| !matches!(word, Word::Asked { id, .. } if *id == over));
                    live.app_answered(&over);
                }
                _ => {}
            });
        }
        // Until the log itself has more: the app writes others beside it.
        loop {
            let next = due.first().map(|(at, _)| *at);
            tokio::select! {
                event = events.next() => {
                    let event = event.context("inotify stopped")??;
                    if event.name.as_deref().is_none_or(|name| name == NAME) {
                        break;
                    }
                }
                () = sleep_until(next.unwrap_or_else(Instant::now)), if next.is_some() => {
                    if let (_, Word::Asked { id, host, wants }) = due.remove(0) {
                        live.app_asked(&host, &id, &wants);
                    }
                }
            }
        }
    }
}

struct Log {
    path: PathBuf,
    file: Option<File>,
    /// The start of a line whose end is not written yet.
    rest: Vec<u8>,
    /// Whether the line it is in is left out: too long, or its start was not read.
    skips: bool,
}

impl Log {
    fn at_end(path: PathBuf) -> Self {
        let mut file = File::open(&path).ok();
        let mut skips = false;
        if let Some(open) = &mut file {
            let size = open.metadata().map_or(0, |found| found.len());
            let back = size.saturating_sub(MAX_BACK);
            skips = back > 0 && open.seek(SeekFrom::Start(back)).is_ok();
        }
        Self {
            path,
            file,
            rest: Vec::new(),
            skips,
        }
    }

    /// Gives `take` each line written since; once the log is full the app starts another in its place.
    fn new_lines(&mut self, mut take: impl FnMut(&str)) {
        self.read_on(&mut take);
        let Ok(now) = std::fs::metadata(&self.path) else {
            return;
        };
        let same = self.file.as_mut().is_some_and(|file| {
            let cut = file.stream_position().is_ok_and(|at| at > now.len());
            let own = file.metadata().map(|own| (own.dev(), own.ino())).ok();
            own == Some((now.dev(), now.ino())) && !cut
        });
        if !same {
            self.file = File::open(&self.path).ok();
            self.rest.clear();
            self.skips = false;
            self.read_on(&mut take);
        }
    }

    fn read_on(&mut self, take: &mut impl FnMut(&str)) {
        let Some(file) = &mut self.file else { return };
        let mut part = [0u8; 16 * 1024];
        loop {
            let read = match file.read(&mut part) {
                Ok(0) => return,
                Ok(read) => read,
                Err(err) => {
                    debug!("could not read Claude Desktop's log: {err}");
                    return;
                }
            };
            for piece in part[..read].split_inclusive(|&byte| byte == b'\n') {
                if !self.skips {
                    self.rest.extend_from_slice(piece);
                }
                if piece.ends_with(b"\n") {
                    if !self.skips {
                        take(&String::from_utf8_lossy(&self.rest));
                    }
                    self.skips = false;
                    self.rest.clear();
                } else if self.rest.len() as u64 > MAX_BACK {
                    self.skips = true;
                    self.rest.clear();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::Write;

    use isle_core::agents::session::Origin;
    use isle_core::agents::signal::Signal;

    use super::super::live::{Sent, now};

    const HOST: &str = "local_97f26afe-1d1f-413b-ba8f-17f17e40e829";

    /// A folder of a test's own, which goes with it.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("isle-app-log-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn id(n: u8) -> String {
        format!("bf321820-06bf-496c-abe4-58ec940d2d{n:02}")
    }

    fn asked(n: u8, back: u64) -> String {
        let at = crate::clock::log_time(Duration::from_secs(back));
        let id = id(n);
        format!(
            "{at} [info] Emitted tool permission request {id} for browser:left_click in session {HOST}\n"
        )
    }

    fn answered(n: u8) -> String {
        let at = crate::clock::log_time(Duration::ZERO);
        let id = id(n);
        format!(
            "{at} [info] Received permission response for {id}: once (tool: browser:left_click)\n"
        )
    }

    fn append(path: &Path, text: &str) {
        let mut file = File::options()
            .append(true)
            .create(true)
            .open(path)
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    #[test]
    fn lines_are_read_whole_and_once() {
        let dir = Scratch::new("lines");
        let path = dir.path().join(NAME);
        let mut log = Log::at_end(path.clone());
        let mut new = || {
            let mut lines = Vec::new();
            log.new_lines(|line| lines.push(line.trim_end().to_owned()));
            lines
        };
        assert!(new().is_empty());
        append(&path, "one\ntw");
        assert_eq!(new(), ["one"]);
        append(&path, "o\n");
        assert_eq!(new(), ["two"]);
        append(&path, &"x".repeat(3 * MAX_BACK as usize));
        append(&path, "\nthree\n");
        assert_eq!(new(), ["three"]);
        // Full: put aside, with its last line, and another started.
        append(&path, "four\n");
        std::fs::rename(&path, dir.path().join("main1.log")).unwrap();
        append(&path, "five\n");
        assert_eq!(new(), ["four", "five"]);
        std::fs::write(&path, "6\n").unwrap();
        assert_eq!(new(), ["6"]);
    }

    #[test]
    fn a_long_log_is_read_from_near_its_end() {
        let dir = Scratch::new("long");
        let path = dir.path().join(NAME);
        append(&path, &"old line\n".repeat(20_000));
        append(&path, "last\n");
        let mut lines = Vec::new();
        Log::at_end(path).new_lines(|line| lines.push(line.to_owned()));
        assert!(lines.len() < 8000 && lines.last().is_some_and(|line| line == "last\n"));
        assert!(
            lines[..lines.len() - 1]
                .iter()
                .all(|line| line == "old line\n")
        );
    }

    #[test]
    fn each_accounts_app_has_its_own() {
        let dir = Scratch::new("accounts");
        for name in [
            "Claude/logs",
            "Claude-pro/logs",
            "Claude-new",
            "Claudette/logs",
        ] {
            std::fs::create_dir_all(dir.path().join(name)).unwrap();
        }
        let mut found = folders(dir.path());
        found.sort();
        let its = |name: &str| dir.path().join(name);
        assert_eq!(found, [its("Claude/logs"), its("Claude-pro/logs")]);
        assert!(folders(&its("none")).is_empty());
    }

    #[tokio::test]
    async fn a_session_waits_while_its_app_asks() {
        let dir = Scratch::new("asks");
        let logs = dir.path().join("Claude-pro/logs");
        std::fs::create_dir_all(&logs).unwrap();
        let path = logs.join(NAME);
        // One from long ago whose answer never came, and one asked just now.
        append(&path, &(asked(1, 3600) + &asked(2, 1)));
        let live = Arc::new(Live::default());
        live.set(true);
        let from = Origin {
            provider: "claude".into(),
            session: "a".into(),
            in_app: true,
            host: HOST.into(),
            pids: vec![7],
            at: now(),
            ..Origin::default()
        };
        live.take(
            Sent {
                from,
                signal: Signal::Prompted,
                agent: None,
                space: None,
                woken: false,
            },
            &[],
        );
        let waits = || live.json().contains(r#""waiting":true"#);
        let steps = async {
            sleep(SETTLE / 2).await;
            assert!(!waits());
            sleep(SETTLE).await;
            assert!(waits() && live.json().contains(r#""wants":"click in the browser""#));
            append(&path, &answered(2));
            sleep(Duration::from_millis(200)).await;
            assert!(!waits());
            // Answered at once: never told.
            append(&path, &asked(3, 0));
            sleep(SETTLE / 2).await;
            append(&path, &answered(3));
            sleep(SETTLE).await;
            assert!(!waits());
        };
        tokio::select! {
            result = follow_all(&live, dir.path()) => panic!("stopped: {result:?}"),
            () = steps => {}
        }
    }
}
