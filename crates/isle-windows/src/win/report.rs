// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The facts of `crate::report` as Windows says them, gathered once when Settings' "Copy a bug report" is pressed:
//! nothing is kept, and nothing is read but what describes the computer.

use windows::Win32::Foundation::{FILETIME, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW,
    HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::core::{BOOL, PCWSTR, w};

use super::paths::registry_text;
use crate::report::{Display, Facts};

/// Where the error a run ended on is kept, for the next run's report: one line.
fn stopped_path() -> std::path::PathBuf {
    super::paths::local().join("last-error.txt")
}

/// The error the last run ended on, if it ended on one (taken as this run began).
static STOPPED: std::sync::OnceLock<String> = std::sync::OnceLock::new();

thread_local! {
    /// Whether this thread's error is kept already. One in the island's window procedure is followed by Rust's own
    /// ("panic in a function that cannot unwind", as it leaves for Windows), which would be kept over it.
    static KEPT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// As Isle starts (on the island's thread): the error the last run ended on taken for this run's report (and its file
/// away, so it is told of only after the run it ended); from now on an error that ends Isle is kept for the next:
/// what went wrong and where in Isle's code, nothing more. One on another thread ends only that thread, and Isle goes
/// on: it is noted among this run's troubles instead. Windows' own handling of it goes on as before.
pub fn keep_last_error() {
    let path = stopped_path();
    let last = std::fs::read_to_string(&path).unwrap_or_default();
    if !last.is_empty() {
        let _ = std::fs::remove_file(&path);
    }
    let _ = STOPPED.set(last.trim().to_owned());
    let island = std::thread::current().id();
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if KEPT.replace(true) {
            before(info);
            return;
        }
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|what| (*what).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "an error".to_owned());
        let place = info
            .location()
            .map(|at| format!(" at {}:{}", at.file(), at.line()))
            .unwrap_or_default();
        // One line, at most a few hundred characters: a message may be long.
        let line: String = format!("{what}{place}")
            .replace(['\r', '\n'], " ")
            .chars()
            .take(400)
            .collect();
        let thread = std::thread::current();
        if thread.id() == island {
            let _ = std::fs::write(stopped_path(), line);
        } else {
            crate::report::part_stopped(thread.name(), &line);
        }
        before(info);
    }));
}

/// MONITORINFOF_PRIMARY: the main display.
const PRIMARY: u32 = 1;
const VERSION_KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");

/// A number in the registry.
fn registry_number(root: HKEY, key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(
            root,
            key,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    Some(value)
}

/// The displays, as Windows lists them: each one's own pixels, its scale and how often it is drawn.
fn displays() -> Vec<Display> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<Display>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast()) }.as_bool() {
            return BOOL(1);
        }
        let area = info.monitorInfo.rcMonitor;
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let known = unsafe {
            EnumDisplaySettingsW(
                PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
        }
        .as_bool();
        let (mut dpi, mut unused) = (96u32, 96u32);
        let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused) };
        list.push(Display {
            width: if known {
                mode.dmPelsWidth
            } else {
                (area.right - area.left).max(0) as u32
            },
            height: if known {
                mode.dmPelsHeight
            } else {
                (area.bottom - area.top).max(0) as u32
            },
            scale: (dpi * 100 + 48) / 96,
            hz: if known { mode.dmDisplayFrequency } else { 0 },
            main: info.monitorInfo.dwFlags & PRIMARY != 0,
        });
        BOOL(1)
    }
    let mut list: Vec<Display> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut list as isize));
    }
    // The main one first.
    list.sort_by_key(|display| !display.main);
    list
}

/// Isle's own memory (private, megabytes) and how long it has run (seconds).
fn this_isle() -> (f64, u64) {
    let ticks =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    unsafe {
        let process = GetCurrentProcess();
        let mut counters = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let counted = GetProcessMemoryInfo(
            process,
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            counters.cb,
        )
        .is_ok();
        let megabytes = if counted {
            counters.PrivateUsage as f64 / (1024.0 * 1024.0)
        } else {
            0.0
        };
        let (mut started, mut ended, mut kernel, mut user) = Default::default();
        let timed =
            GetProcessTimes(process, &mut started, &mut ended, &mut kernel, &mut user).is_ok();
        let seconds = if timed {
            ticks(GetSystemTimeAsFileTime()).saturating_sub(ticks(started)) / 10_000_000
        } else {
            0
        };
        (megabytes, seconds)
    }
}

/// Everything the report says of this computer and this Isle; `graphics` is the card Isle draws with and whether
/// it is Windows' software renderer, `blur` whether Windows gave the island its blur and whether it blurs now,
/// `update` where updating stands in Settings' words.
pub fn facts(graphics: (String, bool), blur: (bool, bool), update: String) -> Facts {
    let build = registry_text(HKEY_LOCAL_MACHINE, VERSION_KEY, w!("CurrentBuild"));
    let revision = registry_number(HKEY_LOCAL_MACHINE, VERSION_KEY, w!("UBR"));
    let (memory_mb, running_s) = this_isle();
    Facts {
        version: env!("CARGO_PKG_VERSION"),
        identity: Some(super::identity::status()),
        release: registry_text(HKEY_LOCAL_MACHINE, VERSION_KEY, w!("DisplayVersion"))
            .map(|release| format!("11 {release}"))
            .unwrap_or_default(),
        build: match (build, revision) {
            (Some(build), Some(revision)) => format!("{build}.{revision}"),
            (Some(build), None) => build,
            _ => String::new(),
        },
        displays: displays(),
        graphics: graphics.0,
        software: graphics.1,
        blur: (!graphics.1).then_some(blur.0),
        blurring: blur.1,
        dark: super::settings_window::dark_mode(),
        animations: super::island::animations_on(),
        transparency: registry_number(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("EnableTransparency"),
        ) != Some(0),
        contrast: super::settings_window::high_contrast(),
        ais: crate::ai::installed_here()
            .into_iter()
            .map(|provider| provider.name())
            .collect(),
        memory_mb,
        running_s,
        update,
        troubles: crate::report::troubles(),
        stopped: STOPPED.get().cloned().unwrap_or_default(),
        profile: std::env::var("USERPROFILE").unwrap_or_default(),
        user: std::env::var("USERNAME").unwrap_or_default(),
    }
}
