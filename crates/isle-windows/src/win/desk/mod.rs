// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! `crate::desk` done on Windows. Every function here may be called from any thread (the assistant's worker): it
//! touches none of the island's state, and readies whatever of Windows it needs (COM, WinRT) itself. Nothing runs
//! through a shell: a program is started by its own path in Windows' folder with its arguments as they are, hidden,
//! for a bounded time, in a job that ends whatever it started only when it is stopped or takes too long. What touches
//! the shell (opening, the Start menu's list, apps' names) runs on a short single-threaded apartment of its own, as
//! Windows asks, whatever thread called.

mod apps;
mod command;
mod look;
#[cfg(feature = "probe")]
pub mod probe;
mod reg;
mod switches;
mod window;
mod wmi;

use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_Profile, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, HSTRING, PCWSTR, w};

use crate::desk::{self, Command, Outcome};

/// A program Isle starts shows no window of its own.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// The most of a program's output that is kept while it runs: its end.
const MOST_OUTPUT: usize = 256 * 1024;
/// How soon a Stop ends a program Isle runs.
const STOP_SEEN_MS: u32 = 200;
/// How long what a program printed is waited for once it ended: something it started may hold its output open.
const OUTPUT_WAIT: Duration = Duration::from_secs(3);

/// Runs `action`, one of `desk::ACTIONS` (or a `volume` that is the desk's: `desk::takes`).
pub fn act(action: &Value) -> Outcome {
    ready();
    let text = |key: &str| action[key].as_str().unwrap_or_default().trim();
    let on = action["on"].as_bool() != Some(false);
    match action["type"].as_str().unwrap_or_default() {
        "open_app" => apps::open(text("app")),
        "close_app" => apps::close(text("app")),
        "window" => window::command(text("command"), text("title"), text("app")),
        "arrange" if !text("mode").is_empty() => switches::projection(text("mode")),
        "arrange" => window::arrange(text("layout"), &desk::words(&action["apps"])),
        "play_music" => apps::music(text("query"), text("uri")),
        "chrome_profile" => apps::profile(text("profile"), text("app")),
        "dark_mode" => switches::dark_mode(on),
        "wifi" if !text("title").is_empty() && on => switches::join(text("title")),
        "wifi" => switches::radio(switches::Radio::WiFi, on),
        "bluetooth" => switches::radio(switches::Radio::Bluetooth, on),
        "brightness" => switches::brightness(action["level"].as_f64(), text("command")),
        "power_mode" => switches::power_mode(text("mode")),
        "night_light" => settings(
            "nightlight",
            "Opened Settings at Night light: Windows lets no app switch it, so the user flips it there.",
        ),
        "dnd" => settings(
            "notifications",
            "Opened Settings at Notifications, where Do not disturb is the first switch: Windows lets no app \
             switch it, so the user flips it there.",
        ),
        "terminal" => command::terminal(text("command")),
        "volume" => switches::sound(text("command"), text("title")),
        other => Outcome::failed(format!("Isle on Windows has no action {other}.")),
    }
}

/// Answers `call`, one of `desk::TOOLS`, with text for the AI.
pub fn tool(call: &Value) -> String {
    ready();
    match call["type"].as_str().unwrap_or_default() {
        "find_apps" => apps::find(&desk::words(&call["terms"])),
        "top_processes" => look::top_processes(),
        "chrome_profiles" => apps::profiles(),
        "check" => look::check(call["command"].as_str().unwrap_or_default()),
        _ => String::new(),
    }
}

/// Runs `command` (the user pressed Run) to its end, or until `stop` is set; `detail` is the end of what it printed.
pub fn run(command: &Command, stop: &AtomicBool) -> Outcome {
    ready();
    command::run(command, stop)
}

/// Every app the Start menu lists, by name: what the AI is told is installed. Kept between calls (read anew in the
/// background when the Start menu changed or ten minutes passed), so only the very first call reads it.
/// At most `apps::MOST_ALL` of them, as `find_apps` names: the AI's instructions go on a command line, which Windows
/// keeps under 32,767 characters.
pub fn app_names() -> Vec<String> {
    ready();
    apps::installed()
        .iter()
        .take(apps::MOST_ALL)
        .map(|app| app.name.clone())
        .collect()
}

/// Reads the Start menu's list of apps on a thread of its own, so `app_names` and the actions find it ready: for when
/// the assistant opens, before the AI is asked.
pub fn warm() {
    apps::warm();
}

/// COM and WinRT ready on this thread, as its calls here need; once is enough, again does no harm.
fn ready() {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
}

/// `work` done on a short thread of its own in a single-threaded apartment without OLE1's DDE, as Windows asks of the
/// shell's calls (ShellExecute, shell items, the Start menu's folder), whatever apartment the caller is in.
fn shell<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let ready = unsafe {
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok()
                };
                let done = work();
                if ready {
                    unsafe { CoUninitialize() };
                }
                done
            })
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// `target` (a link, a `ms-settings:` page, a file) opened as Windows opens it; whether Windows took it.
fn open(target: &str) -> bool {
    shell(|| {
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &HSTRING::from(target),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        result.0 as usize > 32
    })
}

/// One of Windows' known folders, where Windows says it is (never an environment variable, which anything may set).
fn known(folder: &GUID) -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text.filter(|text| !text.is_empty()).map(PathBuf::from)
    }
}

/// Windows' Settings opened at `page`, saying `said`: for what Windows lets no app switch.
fn settings(page: &str, said: &str) -> Outcome {
    if open(&format!("ms-settings:{page}")) {
        Outcome::done(said)
    } else {
        Outcome::failed("Windows' Settings would not open.")
    }
}

/// Windows' own folder for its programs (System32).
fn system_dir() -> PathBuf {
    let mut buffer = [0u16; 260];
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    PathBuf::from(String::from_utf16_lossy(
        &buffer[..length.min(buffer.len())],
    ))
}

/// The user's local application data (`%LOCALAPPDATA%`), where browsers and winget keep theirs.
fn local_app_data() -> PathBuf {
    known(&FOLDERID_LocalAppData).unwrap_or_default()
}

/// The user's own folder, where a terminal Isle opens starts.
fn profile() -> PathBuf {
    known(&FOLDERID_Profile).unwrap_or_default()
}

/// Where the program `name` is: Windows' own by its name in Windows' folder; winget where Windows puts it for
/// each user. Never looked for on the PATH, where anything may lie.
fn program(name: &str) -> Option<PathBuf> {
    let path = match name {
        desk::WINGET => local_app_data()
            .join("Microsoft")
            .join("WindowsApps")
            .join("winget.exe"),
        name => system_dir().join(format!("{name}.exe")),
    };
    // winget's is a link Windows resolves as it starts: there, though not a file to read.
    std::fs::symlink_metadata(&path).is_ok().then_some(path)
}

/// How a program Isle ran ended.
struct Ran {
    /// What it printed (both of its streams), tidied.
    output: String,
    /// Its exit code; none when it was stopped or took too long.
    code: Option<i32>,
    stopped: bool,
}

/// Runs `path` with `arguments`, hidden, until it ends, `seconds` pass or `stop` is set (then it and all it
/// started are ended). What it started and left running when it ended by itself goes on: an installer may start the
/// app it installed.
fn capture(
    path: &Path,
    arguments: &[String],
    seconds: u64,
    stop: Option<&AtomicBool>,
) -> Result<Ran, String> {
    let mut child = std::process::Command::new(path)
        .args(arguments)
        .current_dir(system_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("it would not start: {e}"))?;
    let job = unsafe {
        let job = CreateJobObjectW(None, None).ok();
        if let Some(job) = job {
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let _ = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
        }
        job
    };
    let (sender, printed) = mpsc::channel::<(usize, Vec<u8>)>();
    let readers = [
        child
            .stdout
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .enumerate()
    .map(|(index, mut pipe)| {
        let sender = sender.clone();
        std::thread::spawn(move || {
            let mut kept: Vec<u8> = Vec::new();
            let mut chunk = [0u8; 8192];
            while let Ok(read @ 1..) = pipe.read(&mut chunk) {
                kept.extend_from_slice(&chunk[..read]);
                if kept.len() > 2 * MOST_OUTPUT {
                    kept.drain(..kept.len() - MOST_OUTPUT);
                }
            }
            let _ = sender.send((index, kept));
        })
    })
    .count();
    drop(sender);
    let until = Instant::now() + Duration::from_secs(seconds);
    let mut stopped = false;
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) => {}
            Err(_) => break None,
        }
        if stop.is_some_and(|stop| stop.load(Ordering::Relaxed)) || Instant::now() >= until {
            stopped = true;
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        // Its end, waited for; a Stop is seen within this.
        unsafe {
            let _ = WaitForSingleObject(HANDLE(child.as_raw_handle()), STOP_SEEN_MS);
        }
    };
    if let Some(job) = job {
        unsafe {
            // Ended by itself: what it started is let go before the job closes (else closing it ends them too).
            if !stopped {
                let free = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                let _ = SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    (&raw const free).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
            }
            let _ = CloseHandle(job);
        }
    }
    // Its output, as far as it came in a moment: a program it started may keep the pipe open, and is not waited for.
    let mut parts: Vec<(usize, Vec<u8>)> = Vec::new();
    let until = Instant::now() + OUTPUT_WAIT;
    while parts.len() < readers {
        let Ok(part) = printed.recv_timeout(until.saturating_duration_since(Instant::now())) else {
            break;
        };
        parts.push(part);
    }
    parts.sort_by_key(|(index, _)| *index);
    let bytes: Vec<u8> = parts.into_iter().flat_map(|(_, bytes)| bytes).collect();
    Ok(Ran {
        output: desk::printed(&decoded(&bytes)),
        code,
        stopped,
    })
}

/// A console program's output as text: UTF-8 where it is (winget), else the console's own code page, as Windows'
/// older programs write.
fn decoded(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    let mut wide = vec![0u16; bytes.len()];
    let length = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0),
            bytes,
            Some(&mut wide),
        )
    };
    String::from_utf16_lossy(&wide[..usize::try_from(length).unwrap_or(0).min(wide.len())])
}

/// `text` as Windows takes a string: UTF-16, ended with a zero.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A pointer to `wide`'s string.
fn pcwstr(wide: &[u16]) -> PCWSTR {
    PCWSTR(wide.as_ptr())
}
