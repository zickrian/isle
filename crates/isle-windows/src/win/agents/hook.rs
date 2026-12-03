// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! `isle.exe --agent-hook claude|codex`: run by the AI, it tells the running Isle on the pipe and asks the island
//! about permissions, as isled's hook does on Linux (crates/isle-daemon/src/agents/hook.rs). It starts nothing of
//! the island (no window, no graphics): it reads, asks, answers and ends. With no answer (no Isle running, none
//! in time, answered in the terminal) it prints nothing, and the AI asks in its terminal.

use std::io::Write;
use std::time::Instant;

use isle_core::agents::payload::{
    self, ANSWER, ANSWERED_EVERY, TIMEOUT, Transcript, ai_of, decision,
};
use isle_core::agents::{MAX_PIDS, Request};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{FILE_TYPE_PIPE, GetFileType};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::GetCurrentProcessId;

use super::pipe::{self, Owned, Step};
use crate::agents::{Answer, Said, line};

/// `args` are what follows `--agent-hook`: the AI, then (Codex's old `notify`) its JSON as the last.
pub fn run(args: &[String]) {
    let parents = parents();
    let names: Vec<String> = parents.iter().map(|(_, name)| name.clone()).collect();
    let pids = || parents.iter().map(|&(pid, _)| pid).collect::<Vec<u32>>();
    // Grok runs Claude's hooks itself, so a claude hook whose parent is grok is Grok.
    let ai = ai_of(args.first().map(String::as_str), &names);
    let rest = args.get(1..).unwrap_or_default();
    let Some(payload) = payload::payload_of(ai, rest, || payload::read_payload(std::io::stdin()))
    else {
        return;
    };
    if payload::asks(&payload) {
        let Some(request) = payload::request(ai.unwrap_or_default(), &payload, pids) else {
            return;
        };
        let watched = payload::watches_transcript(ai).then(|| Transcript::new(&payload));
        if let Some(answer) = decide(request, watched)
            && let Some(output) = decision(ai.unwrap_or_default(), &answer, &payload)
        {
            let mut out = std::io::stdout();
            let _ = writeln!(out, "{output}");
            let _ = out.flush();
        }
        return;
    }
    if let Some(event) = payload::event_of(ai, &payload, pids)
        && let Some(mut pipe) = pipe::connect(TIMEOUT)
    {
        pipe.write(&line(&Said::Report(event)));
    }
}

/// Asks the island and waits for its answer: none when there is no Isle, none in time (ANSWER), or the AI took
/// its answer in the terminal (Claude Code's transcript has the call's result).
fn decide(request: Request, mut transcript: Option<Transcript>) -> Option<String> {
    let started = Instant::now();
    let mut pipe = pipe::connect(TIMEOUT)?;
    if !pipe.write(&line(&Said::Decide(request))) {
        return None;
    }
    loop {
        match pipe.line(ANSWERED_EVERY) {
            Step::Line(bytes) => {
                return serde_json::from_slice::<Answer>(&bytes)
                    .ok()
                    .map(|answer| answer.answer);
            }
            Step::Closed => return None,
            Step::Pending => {
                if started.elapsed() >= ANSWER
                    || transcript.as_mut().is_some_and(Transcript::answered)
                {
                    return None;
                }
            }
        }
    }
}

/// This hook's parent processes, nearest first, with their programs' names: the AI, its shell, and the
/// terminal or editor whose window it runs in.
fn parents() -> Vec<(u32, String)> {
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let snapshot = Owned(snapshot);
    let mut all = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    while more {
        let name = &entry.szExeFile;
        let length = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        all.push((
            entry.th32ProcessID,
            entry.th32ParentProcessID,
            String::from_utf16_lossy(&name[..length]),
        ));
        more = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    let mut chain: Vec<(u32, String)> = Vec::new();
    let mut pid = unsafe { GetCurrentProcessId() };
    while chain.len() < MAX_PIDS {
        let Some(&(_, parent, _)) = all.iter().find(|(each, _, _)| *each == pid) else {
            break;
        };
        // The System process (4) and the idle one (0) end it, as would a loop of reused numbers.
        if parent <= 4 || chain.iter().any(|(seen, _)| *seen == parent) {
            break;
        }
        let Some((_, _, name)) = all.iter().find(|(each, _, _)| *each == parent) else {
            break;
        };
        chain.push((parent, name.clone()));
        pid = parent;
    }
    chain
}

/// Whether Isle was started with nothing to do but its stdin a pipe: an AI that runs hooks through its shell and
/// knows no arguments (an old Claude Code) ran the program alone. It ends at once rather than start the island
/// inside a hook that would never end.
pub fn piped_in() -> bool {
    use std::os::windows::io::AsRawHandle;
    let handle = HANDLE(std::io::stdin().as_raw_handle());
    !handle.is_invalid() && unsafe { GetFileType(handle) } == FILE_TYPE_PIPE
}
