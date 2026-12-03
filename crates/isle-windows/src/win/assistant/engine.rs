// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What every AI Isle asks on Windows has in common: it is a program of the user's own, started hidden in a job that
//! ends everything it started, giving way to what the user does; it is asked one request at a time and says what it
//! does and writes as it goes. Each AI's own way of being driven is a module beside this one (`claude.rs`,
//! `codex.rs`, `agy.rs`).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};

use isle_assistant::answer::Answer;
use isle_assistant::provider::Provider;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::Threading::TerminateProcess;

use super::{Request, Shared};
use crate::ai::Launch;

/// Its stderr's last lines, kept to explain a failure.
const STDERR_LINES: usize = 20;
/// Started hidden, giving way to what the user does (as isled's nice 10).
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

/// One AI, running, for the conversation it was started for.
pub trait Engine {
    /// One answer to `prompt`; `out` hears its steps, its words as it writes them and its conversation's id.
    fn ask(&mut self, prompt: &str, out: &Out) -> Result<Answer, String>;
    /// Who it is and the model it was started with: another of either starts anew.
    fn provider(&self) -> Provider;
    fn model(&self) -> &str;
}

/// Starts the AI `request` is for.
pub fn start(
    request: &Request,
    child: &Arc<Mutex<Option<Child>>>,
) -> Result<Box<dyn Engine>, String> {
    match request.provider {
        Provider::Claude => Ok(Box::new(super::claude::Claude::start(request, child)?)),
        Provider::Codex => Ok(Box::new(super::codex::Codex::start(request, child)?)),
        Provider::Agy => Ok(Box::new(super::agy::Agy::start(request, child)?)),
        // Never picked (`ai::pick`).
        other => Err(format!("{} cannot answer on Windows", other.name())),
    }
}

/// Where an answer goes as it comes: the report the island shows, for the request still current.
pub struct Out<'a> {
    pub shared: &'a Arc<Mutex<Shared>>,
    /// Whether the request is still the one asked (not stopped, nor followed by another).
    pub current: &'a dyn Fn() -> bool,
    /// Tells the island the report changed.
    pub tell: &'a dyn Fn(),
}

impl Out<'_> {
    /// What the AI is doing now ("Searching the web for …"); empty for thinking.
    pub fn activity(&self, step: impl Into<String>) {
        if (self.current)() {
            if let Ok(mut shared) = self.shared.lock() {
                shared.report.activity = step.into();
            }
            (self.tell)();
        }
    }

    /// The answer's words so far.
    pub fn draft(&self, say: &str) {
        if (self.current)() {
            if let Ok(mut shared) = self.shared.lock() {
                say.clone_into(&mut shared.report.draft);
            }
            (self.tell)();
        }
    }

    /// The conversation's id at the AI, to resume it later.
    pub fn conversation(&self, id: &str) {
        if let Ok(mut shared) = self.shared.lock()
            && shared.conversation.as_deref() != Some(id)
        {
            shared.conversation = Some(id.to_owned());
        }
    }
}

impl crate::ai::events::Hears for Out<'_> {
    fn activity(&self, step: String) {
        Out::activity(self, step);
    }

    fn draft(&self, say: &str) {
        Out::draft(self, say);
    }

    fn conversation(&self, id: &str) {
        Out::conversation(self, id);
    }
}

/// `launch` as a command in `workspace`: its pipes Isle's, hidden, below normal priority, and its own folder first
/// on its PATH, so a CLI run by Node finds the Node beside it.
pub fn command(launch: &Launch, workspace: &Path) -> Command {
    let _ = std::fs::create_dir_all(workspace);
    let mut command = Command::new(&launch.program);
    command.args(&launch.before);
    if let Some(dir) = launch.program.parent() {
        let path = std::env::var_os("PATH").unwrap_or_default();
        if let Ok(joined) = std::env::join_paths(
            std::iter::once(dir.to_path_buf()).chain(std::env::split_paths(&path)),
        ) {
            command.env("PATH", joined);
        }
    }
    command
        .current_dir(workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    command
}

/// A running AI: its pipes, and what keeps it (`Kept`).
pub struct Process {
    pub stdin: ChildStdin,
    pub stdout: BufReader<ChildStdout>,
    pub kept: Kept,
}

/// What keeps a running AI: the job object that ends its whole tree with it, and what it last said on stderr.
pub struct Kept {
    stderr: Arc<Mutex<VecDeque<String>>>,
    job: HANDLE,
    /// The program's name, for its failures' words ("claude stopped").
    name: &'static str,
}

impl Drop for Kept {
    fn drop(&mut self) {
        // Closing the job ends the AI and everything it started.
        unsafe {
            let _ = CloseHandle(self.job);
        }
    }
}

impl Process {
    /// Starts `command` (see `command`) as `name`; `child` gets the process, so the island's thread can stop it.
    pub fn spawn(
        command: &mut Command,
        name: &'static str,
        child: &Arc<Mutex<Option<Child>>>,
    ) -> Result<Self, String> {
        Self::spawn_until(command, name, child, &[])
    }

    /// As `spawn`, and ended as soon as a line on its stderr holds one of `waits`: words that say it waits for what
    /// only the user can give it (a sign-in), which no answer will come without. What it said stays, to explain it.
    pub fn spawn_until(
        command: &mut Command,
        name: &'static str,
        child: &Arc<Mutex<Option<Child>>>,
        waits: &'static [&'static str],
    ) -> Result<Self, String> {
        let mut process = command
            .spawn()
            .map_err(|e| format!("could not start {name}: {e}"))?;
        let job = unsafe {
            let job = CreateJobObjectW(None, None).map_err(|e| e.to_string())?;
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let _ = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            let _ = AssignProcessToJobObject(job, HANDLE(process.as_raw_handle()));
            job
        };
        let (Some(stdin), Some(stdout), Some(stderr)) = (
            process.stdin.take(),
            process.stdout.take(),
            process.stderr.take(),
        ) else {
            let _ = process.kill();
            unsafe {
                let _ = CloseHandle(job);
            }
            return Err(format!("{name} stopped"));
        };
        let kept = Arc::new(Mutex::new(VecDeque::new()));
        let lines = kept.clone();
        // Its own handle to the process, so ending it never reaches another started since.
        let end = std::os::windows::io::AsHandle::as_handle(&process)
            .try_clone_to_owned()
            .ok()
            .filter(|_| !waits.is_empty());
        let _ = std::thread::Builder::new()
            .name("isle-assistant-stderr".into())
            .spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    let waiting = waits.iter().any(|words| line.contains(words));
                    if let Ok(mut kept) = lines.lock() {
                        if kept.len() == STDERR_LINES {
                            kept.pop_front();
                        }
                        kept.push_back(line);
                    }
                    if waiting && let Some(process) = &end {
                        unsafe {
                            let _ = TerminateProcess(HANDLE(process.as_raw_handle()), 1);
                        }
                    }
                }
            });
        if let Ok(mut slot) = child.lock() {
            *slot = Some(process);
        }
        Ok(Self {
            stdin,
            stdout: BufReader::new(stdout),
            kept: Kept {
                stderr: kept,
                job,
                name,
            },
        })
    }
}

impl Kept {
    /// Forgets what it said on stderr: only a turn's own lines explain that turn's failure.
    pub fn clear_stderr(&self) {
        if let Ok(mut kept) = self.stderr.lock() {
            kept.clear();
        }
    }

    /// Why it stopped, in the words `explain` reads: what it last said on stderr, then "<name> stopped".
    pub fn stopped(&self) -> String {
        self.explained(format!("{} stopped", self.name))
    }

    /// `why` (a failure it told of in its own protocol), with what it last said on stderr before it.
    pub fn explained(&self, why: String) -> String {
        let stderr = self
            .stderr
            .lock()
            .map(|k| Vec::from(k.clone()).join(" | "))
            .unwrap_or_default();
        if stderr.is_empty() || stderr.contains(&why) {
            why
        } else {
            format!("{stderr}: {why}")
        }
    }
}

/// Runs `run` with a slot for the process it starts, which is ended if `run` has not finished within `wait`: a read
/// from a pipe cannot be given up on, but ending its process ends the read. For a short-lived AI asked one thing.
pub fn ended_after<T>(
    wait: std::time::Duration,
    run: impl FnOnce(&Arc<Mutex<Option<Child>>>) -> T,
) -> T {
    let child: Arc<Mutex<Option<Child>>> = Arc::default();
    let (done, waited) = std::sync::mpsc::channel::<()>();
    let late = child.clone();
    let _ = std::thread::Builder::new()
        .name("isle-assistant-wait".into())
        .spawn(move || {
            if waited.recv_timeout(wait) == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                && let Ok(mut child) = late.lock()
                && let Some(child) = child.as_mut()
            {
                let _ = child.kill();
            }
        });
    let ran = run(&child);
    drop(done);
    ran
}

/// Isle's own folder for `request`'s files (%LOCALAPPDATA%\Isle): each AI's home of Isle's own is in it, beside the
/// workspace.
pub fn local(request: &Request) -> std::path::PathBuf {
    request
        .workspace
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// Before this, what is left in an AI's home of Isle's own is from a conversation long over: none outlives its day.
pub fn left_over() -> std::time::SystemTime {
    const TWO_DAYS: std::time::Duration = std::time::Duration::from_secs(2 * 86_400);
    std::time::SystemTime::now()
        .checked_sub(TWO_DAYS)
        .unwrap_or(std::time::UNIX_EPOCH)
}
