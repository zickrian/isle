// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the assistant may look at on this computer (`check`, `top_processes`): facts Isle reads itself from Windows
//! (the system, disks, power, what starts with Windows, what is installed, sound, the network, hardware with a
//! problem), and a few of Windows' own programs that only look, each in exactly the shapes `desk::check` allows.
//! Nothing here changes anything, and every answer is bounded in time and length.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, FILETIME, HLOCAL, LocalFree};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::Win32::System::Power::{
    EFFECTIVE_POWER_MODE, GetSystemPowerStatus, PowerGetActiveScheme, PowerReadFriendlyName,
    PowerRegisterForEffectivePowerModeNotifications,
    PowerUnregisterFromEffectivePowerModeNotifications, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::ProcessStatus::{
    K32EnumProcesses, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::SystemInformation::{
    GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup};
use windows::core::{GUID, HSTRING, PWSTR};

use super::reg::{self, Held};
use super::wmi::{self, Wmi};
use super::{capture, program, switches};
use crate::desk::{self, Check, Fact};

/// How long CPU use is measured over.
const SAMPLE: Duration = Duration::from_millis(500);
/// The most of a look that goes back to the AI.
const MOST_TEXT: usize = 6000;
/// The most lines of a list (startup entries, installed programs).
const MOST_LINES: usize = 60;

/// One process as it is measured: its program, its CPU time so far (100 ns units) and its memory in use (bytes).
struct Measured {
    path: String,
    cpu: u64,
    memory: u64,
}

/// Every process Windows lets Isle read, and how many it does not.
fn processes() -> (HashMap<u32, Measured>, usize) {
    let mut pids = vec![0u32; 4096];
    let mut used = 0u32;
    let listed = unsafe { K32EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut used) };
    let mut all = HashMap::new();
    let mut unread = 0;
    if !listed.as_bool() {
        return (all, unread);
    }
    for &pid in &pids[..(used as usize / 4).min(pids.len())] {
        // The idle process and the kernel's.
        if pid == 0 || pid == 4 {
            continue;
        }
        let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            unread += 1;
            continue;
        };
        unsafe {
            let mut buffer = [0u16; 1024];
            let mut length = buffer.len() as u32;
            let path = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut length,
            )
            .ok()
            .map(|()| String::from_utf16_lossy(&buffer[..(length as usize).min(buffer.len())]));
            let (mut created, mut exited, mut kernel, mut user) = (
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
            );
            let timed =
                GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user).is_ok();
            let mut counters = PROCESS_MEMORY_COUNTERS::default();
            let weighed = K32GetProcessMemoryInfo(
                handle,
                &mut counters,
                size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            )
            .as_bool();
            let _ = CloseHandle(handle);
            let ticks = |time: FILETIME| {
                u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
            };
            match path {
                Some(path) if timed => {
                    all.insert(
                        pid,
                        Measured {
                            path,
                            cpu: ticks(kernel) + ticks(user),
                            memory: if weighed {
                                counters.WorkingSetSize as u64
                            } else {
                                0
                            },
                        },
                    );
                }
                _ => unread += 1,
            }
        }
    }
    (all, unread)
}

/// The apps using the most CPU (measured over half a second) and memory right now, each by its program's name.
pub fn top_processes() -> String {
    let (before, _) = processes();
    let started = Instant::now();
    std::thread::sleep(SAMPLE);
    let (after, unread) = processes();
    let elapsed = started.elapsed().as_secs_f64() * 1e7;
    let mut cpu: HashMap<String, f64> = HashMap::new();
    let mut memory: HashMap<String, u64> = HashMap::new();
    let mut paths: HashMap<String, String> = HashMap::new();
    for (pid, now) in &after {
        let file = now.path.rsplit('\\').next().unwrap_or(&now.path);
        let name = file
            .strip_suffix(".exe")
            .or_else(|| file.strip_suffix(".EXE"))
            .unwrap_or(file)
            .to_owned();
        let used = before
            .get(pid)
            .filter(|then| then.path == now.path)
            .map_or(0, |then| now.cpu.saturating_sub(then.cpu));
        *cpu.entry(name.clone()).or_default() += used as f64 / elapsed * 100.0;
        *memory.entry(name.clone()).or_default() += now.memory;
        paths.entry(name).or_insert_with(|| now.path.clone());
    }
    // A program by what it calls itself, where it says ("Code" is Visual Studio Code).
    let shown = |name: &str| match paths
        .get(name)
        .and_then(|path| super::super::apps::description(path))
    {
        Some(described) if !described.eq_ignore_ascii_case(name) => format!("{described} ({name})"),
        _ => name.to_owned(),
    };
    let mut by_cpu: Vec<(String, f64)> = cpu.into_iter().collect();
    by_cpu.sort_by(|a, b| b.1.total_cmp(&a.1));
    let total: f64 = by_cpu.iter().map(|(_, used)| used).sum();
    let mut listed: Vec<(String, f64)> = by_cpu
        .iter()
        .take(desk::MOST_LISTED)
        .map(|(name, used)| (shown(name), *used))
        .collect();
    // The rest in one line of the sum, so the total is everything's.
    let rest = total - listed.iter().map(|(_, used)| used).sum::<f64>();
    if rest >= 1.0 {
        listed.push(("everything else".into(), rest));
    } else if let Some(first) = listed.first_mut() {
        first.1 += rest.max(0.0);
    }
    let mut by_memory: Vec<(String, u64)> = memory.into_iter().collect();
    by_memory.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    by_memory.truncate(desk::MOST_LISTED);
    let by_memory = by_memory
        .into_iter()
        .map(|(name, bytes)| (shown(&name), bytes))
        .collect();
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    desk::top(cores, listed, by_memory, unread)
}

/// The look `command` asks for, as text for the AI; a refusal says what does work.
pub fn check(command: &str) -> String {
    let text = match desk::check(command) {
        Err(refused) => return refused,
        Ok(Check::Fact(fact, rest)) => match fact {
            Fact::System => system(),
            Fact::Disk => disk(),
            Fact::Power => power(),
            Fact::Startup => startup(),
            Fact::Installed => installed(&rest),
            Fact::Sound => sound(),
            Fact::Network => network(),
            Fact::Errors => errors(desk::squash(&rest).starts_with("app")),
            Fact::Devices => devices(),
        },
        Ok(Check::Program(asked)) => {
            let line = format!("{} {}", asked.program, asked.arguments.join(" "));
            let Some(path) = program(asked.program) else {
                return format!(
                    "check {}: {} is not on this PC.",
                    line.trim(),
                    asked.program
                );
            };
            ran(line.trim(), &path, &asked.arguments, asked.seconds)
        }
    };
    desk::tail(&text, MOST_TEXT)
}

/// `path` run with `arguments` for at most `seconds`, as `check` hands it back: what it printed and how it ended.
fn ran(line: &str, path: &Path, arguments: &[String], seconds: u64) -> String {
    match capture(path, arguments, seconds, None) {
        Err(why) => format!("check {line}: {why}"),
        Ok(ran) => {
            let ended = match ran.code {
                _ if ran.stopped => format!("\n(stopped after {seconds} s)"),
                Some(0) | None => String::new(),
                // winget's codes are Windows' error numbers, read in hex.
                Some(code) if code < 0 => format!("\n(exit code {:#x})", code as u32),
                Some(code) => format!("\n(exit code {code})"),
            };
            let output = if ran.output.is_empty() {
                "(it printed nothing)"
            } else {
                &ran.output
            };
            format!(
                "check {line}:\n{}{ended}",
                desk::tail(output, MOST_TEXT - 200)
            )
        }
    }
}

/// A size in bytes as people read it.
fn size(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let gb = bytes as f64 / GB;
    if gb >= 10.0 {
        format!("{gb:.0} GB")
    } else if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Windows' version, the PC, its processor, memory and how long it has been up.
fn system() -> String {
    const VERSION: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let machine = |key: &str, name: &str| reg::text(reg::MACHINE, key, name).unwrap_or_default();
    let build: u32 = machine(VERSION, "CurrentBuild").parse().unwrap_or(0);
    let mut product = machine(VERSION, "ProductName");
    // Windows 11 still calls itself Windows 10 there.
    if build >= 22000 {
        product = product.replace("Windows 10", "Windows 11");
    }
    let update = reg::number(reg::MACHINE, VERSION, "UBR").unwrap_or(0);
    let mut text = format!(
        "check system:\n- Windows: {product} {} (build {build}.{update})",
        machine(VERSION, "DisplayVersion")
    );
    const BIOS: &str = "HARDWARE\\DESCRIPTION\\System\\BIOS";
    let pc = [
        machine(BIOS, "SystemManufacturer"),
        machine(BIOS, "SystemProductName"),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" ");
    if !pc.is_empty() {
        text.push_str(&format!("\n- PC: {pc}"));
    }
    let processor = machine(
        "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0",
        "ProcessorNameString",
    );
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    text.push_str(&format!(
        "\n- Processor: {} ({threads} threads)",
        processor.trim()
    ));
    let mut memory = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut memory) }.is_ok() {
        text.push_str(&format!(
            "\n- Memory: {} of {} in use ({}%), {} free",
            size(memory.ullTotalPhys - memory.ullAvailPhys),
            size(memory.ullTotalPhys),
            memory.dwMemoryLoad,
            size(memory.ullAvailPhys)
        ));
    }
    let up = unsafe { GetTickCount64() } / 60_000;
    text.push_str(&format!(
        "\n- Up for: {} d {} h {} min (since it last started or restarted; with fast startup, a shut down \
         does not count)",
        up / 1440,
        up / 60 % 24,
        up % 60
    ));
    text
}

/// The drives, their free space, and each physical disk's health as Windows judges it.
fn disk() -> String {
    let mut text = String::from("check disk:");
    let drives = unsafe { GetLogicalDrives() };
    for letter in 0..26u8 {
        if drives & (1 << letter) == 0 {
            continue;
        }
        let root = format!("{}:\\", char::from(b'A' + letter));
        let wide = HSTRING::from(root.as_str());
        let kind = match unsafe { GetDriveTypeW(&wide) } {
            2 => "removable",
            3 => "fixed",
            4 => "network",
            5 => "disc",
            _ => continue,
        };
        let (mut free, mut total) = (0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(&wide, None, Some(&mut total), Some(&mut free)) }.is_err()
            || total == 0
        {
            continue;
        }
        let mut label = [0u16; 64];
        let mut system = [0u16; 32];
        let _ = unsafe {
            GetVolumeInformationW(&wide, Some(&mut label), None, None, None, Some(&mut system))
        };
        let read = |units: &[u16]| {
            let end = units.iter().position(|c| *c == 0).unwrap_or(units.len());
            String::from_utf16_lossy(&units[..end])
        };
        text.push_str(&format!(
            "\n- {root} {} ({kind}, {}): {} free of {} ({}% full)",
            read(&label),
            read(&system),
            size(free),
            size(total),
            (total - free) * 100 / total
        ));
    }
    if let Some(storage) = Wmi::connect("ROOT\\Microsoft\\Windows\\Storage") {
        for disk in storage.query(
            "SELECT FriendlyName, MediaType, HealthStatus, Size FROM MSFT_PhysicalDisk",
            8,
        ) {
            let kind = match wmi::number(&disk, "MediaType") {
                Some(3) => "hard disk",
                Some(4) => "SSD",
                _ => "disk",
            };
            let health = match wmi::number(&disk, "HealthStatus") {
                Some(0) => "healthy",
                Some(1) => "warning: it may fail, back up",
                Some(2) => "unhealthy: failing",
                _ => "health unknown",
            };
            let bytes = wmi::number(&disk, "Size").unwrap_or(0).max(0) as u64;
            text.push_str(&format!(
                "\n- {} ({kind}, {}): {health}",
                wmi::text(&disk, "FriendlyName").trim(),
                size(bytes)
            ));
        }
    }
    text
}

/// What Windows last said the power mode is (`EFFECTIVE_POWER_MODE`), -1 until it has.
static POWER_MODE: AtomicI32 = AtomicI32::new(-1);

/// The power mode in effect, as Windows tells an app that asks to hear of it.
pub(super) fn effective_power_mode() -> Option<&'static str> {
    unsafe extern "system" fn told(mode: EFFECTIVE_POWER_MODE, _context: *const core::ffi::c_void) {
        POWER_MODE.store(mode.0, Ordering::Relaxed);
    }
    POWER_MODE.store(-1, Ordering::Relaxed);
    let mut registration = std::ptr::null_mut();
    unsafe {
        PowerRegisterForEffectivePowerModeNotifications(2, Some(told), None, &mut registration)
            .ok()?;
        for _ in 0..20 {
            if POWER_MODE.load(Ordering::Relaxed) >= 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let _ = PowerUnregisterFromEffectivePowerModeNotifications(registration);
    }
    Some(match POWER_MODE.load(Ordering::Relaxed) {
        0 => "battery saver",
        1 => "best power efficiency",
        2 => "balanced",
        3 => "best performance",
        4 => "maximum performance",
        5 => "game mode",
        6 => "mixed reality",
        _ => return None,
    })
}

/// The battery (its charge, what is left, its wear), mains or not, the power plan and the power mode.
fn power() -> String {
    let mut text = String::from("check power:");
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_ok() {
        let mains = match status.ACLineStatus {
            0 => "on battery",
            1 => "plugged in",
            _ => "power source unknown",
        };
        if status.BatteryFlag & 128 != 0 || status.BatteryFlag == 255 {
            text.push_str(&format!("\n- No battery: a desktop PC ({mains})."));
        } else {
            text.push_str(&format!(
                "\n- Battery: {}%, {mains}",
                status.BatteryLifePercent.min(100)
            ));
            if status.BatteryFlag & 8 != 0 {
                text.push_str(", charging");
            }
            if status.BatteryLifeTime != u32::MAX {
                text.push_str(&format!(
                    ", about {} h {} min left",
                    status.BatteryLifeTime / 3600,
                    status.BatteryLifeTime / 60 % 60
                ));
            }
            if status.SystemStatusFlag == 1 {
                text.push_str("; battery saver is on");
            }
        }
    }
    if let Some(batteries) = Wmi::connect("ROOT\\WMI") {
        let one = |class: &str, name: &str| {
            batteries
                .query(&format!("SELECT {name} FROM {class}"), 1)
                .first()
                .and_then(|battery| wmi::number(battery, name))
                .filter(|value| *value > 0)
        };
        if let (Some(full), Some(designed)) = (
            one("BatteryFullChargedCapacity", "FullChargedCapacity"),
            one("BatteryStaticData", "DesignedCapacity"),
        ) {
            text.push_str(&format!(
                "\n- Battery health: holds {} of the {} mWh it was made for ({}%)",
                full,
                designed,
                (full * 100 / designed).min(100)
            ));
            if let Some(cycles) = one("BatteryCycleCount", "CycleCount") {
                text.push_str(&format!(", {cycles} charge cycles"));
            }
        }
    }
    unsafe {
        let mut plan: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut plan) == ERROR_SUCCESS && !plan.is_null() {
            let mut name = [0u8; 512];
            let mut length = name.len() as u32;
            if PowerReadFriendlyName(
                None,
                Some(plan),
                None,
                None,
                Some(name.as_mut_ptr()),
                &mut length,
            ) == ERROR_SUCCESS
            {
                let units: Vec<u16> = name[..(length as usize).min(name.len())]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&pair| u16::from_le_bytes(pair))
                    .collect();
                text.push_str(&format!(
                    "\n- Power plan: {}",
                    String::from_utf16_lossy(&units).trim_end_matches('\0')
                ));
            }
            let _ = LocalFree(Some(HLOCAL(plan.cast())));
        }
    }
    if let Some(mode) = effective_power_mode() {
        text.push_str(&format!("\n- Power mode in effect: {mode}"));
    }
    text
}

/// What starts with Windows for this user: the Run keys and the Startup folders, each on or off as Settings >
/// Apps > Startup shows it.
fn startup() -> String {
    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const APPROVED: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved";
    // An entry switched off in Settings has an odd first byte there.
    let off = |hive: reg::Hive, list: &str, name: &str| {
        // What Settings switched is kept in Windows' own view for every entry.
        let hive = reg::Hive {
            wow32: false,
            ..hive
        };
        reg::values(hive, &format!("{APPROVED}\\{list}"))
            .into_iter()
            .any(|(entry, held)| {
                entry.eq_ignore_ascii_case(name)
                    && matches!(held, Held::First(byte) if byte % 2 == 1)
            })
    };
    let mut lines = Vec::new();
    for (hive, list, whose) in [
        (reg::USER, "Run", "this user"),
        (reg::MACHINE, "Run", "everyone"),
        (reg::MACHINE32, "Run32", "everyone"),
    ] {
        for (name, held) in reg::values(hive, RUN) {
            let Held::Text(line) = held else {
                continue;
            };
            let state = if off(hive, list, &name) { "off" } else { "on" };
            lines.push(format!(
                "- {name}: {state} ({whose}; {})",
                program_of(&line)
            ));
        }
    }
    let folders = [
        (&FOLDERID_Startup, reg::USER, "this user"),
        (&FOLDERID_CommonStartup, reg::MACHINE, "everyone"),
    ];
    for (folder, root, whose) in folders {
        let Some(folder) = super::known(folder) else {
            continue;
        };
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            if file.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let state = if off(root, "StartupFolder", &file) {
                "off"
            } else {
                "on"
            };
            lines.push(format!("- {file}: {state} ({whose}; the Startup folder)"));
        }
    }
    let mut text = format!("check startup: {} start with Windows.", lines.len());
    for line in lines.iter().take(MOST_LINES) {
        text.push('\n');
        text.push_str(line);
    }
    text.push_str("\nStore apps that start with Windows are only in Settings > Apps > Startup, where each is switched.");
    text
}

/// The program a startup line runs, by its file's name: never its arguments, which may hold what is no one's to read.
fn program_of(line: &str) -> String {
    let line = line.trim();
    let path = match line.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(rest),
        None => {
            let lower = line.to_lowercase();
            match lower.find(".exe") {
                Some(end) => &line[..end + 4],
                None => line.split(' ').next().unwrap_or(line),
            }
        }
    };
    desk::one_line(path.rsplit('\\').next().unwrap_or(path), 60)
}

/// The desktop programs installed (as Settings > Apps lists them) whose names contain `wanted`; all counted, and
/// some named, without it.
fn installed(wanted: &str) -> String {
    const UNINSTALL: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    let wanted = desk::squash(wanted);
    let mut found: Vec<(String, String)> = Vec::new();
    for hive in [reg::MACHINE, reg::MACHINE32, reg::USER] {
        for entry in reg::subkeys(hive, UNINSTALL) {
            let entry = format!("{UNINSTALL}\\{entry}");
            let Some(name) =
                reg::text(hive, &entry, "DisplayName").filter(|name| !name.trim().is_empty())
            else {
                continue;
            };
            // Parts of Windows and of other programs, which Settings does not list either.
            if reg::number(hive, &entry, "SystemComponent") == Some(1) {
                continue;
            }
            if !wanted.is_empty() && !desk::squash(&name).contains(&wanted) {
                continue;
            }
            let version = reg::text(hive, &entry, "DisplayVersion").unwrap_or_default();
            found.push((desk::one_line(&name, 80), desk::one_line(&version, 30)));
        }
    }
    found.sort_by_key(|(name, _)| name.to_lowercase());
    found.dedup();
    let mut text = if wanted.is_empty() {
        format!(
            "check installed: {} desktop programs are installed.",
            found.len()
        )
    } else {
        format!("check installed {wanted}: {} found.", found.len())
    };
    for (name, version) in found.iter().take(MOST_LINES) {
        text.push_str(&format!(
            "\n- {name}{}",
            if version.is_empty() {
                String::new()
            } else {
                format!(" {version}")
            }
        ));
    }
    if found.len() > MOST_LINES {
        text.push_str(&format!(
            "\n(and {} more: name one to look for it)",
            found.len() - MOST_LINES
        ));
    }
    text.push_str("\nStore apps are not in this list: find_apps names every app, and winget list x looks for one.");
    text
}

/// The sound outputs (the one in use marked), the volume, and the microphone.
fn sound() -> String {
    let mut text = String::from("check sound:");
    let outputs = super::super::audio::outputs();
    if outputs.is_empty() {
        text.push_str("\n- No sound output is on.");
    }
    for output in &outputs {
        text.push_str(&format!(
            "\n- Output: {}{}",
            output.name,
            if output.active { " (in use)" } else { "" }
        ));
    }
    if let Some(volume) = super::super::audio::volume() {
        text.push_str(&format!(
            "\n- Volume: {:.0}%{}",
            volume.level * 100.0,
            if volume.muted { ", muted" } else { "" }
        ));
    }
    match switches::microphone() {
        Some(microphone) => {
            let muted = unsafe { microphone.GetMute() }.is_ok_and(|muted| muted.as_bool());
            let level = unsafe { microphone.GetMasterVolumeLevelScalar() }.unwrap_or(0.0);
            text.push_str(&format!(
                "\n- Microphone: {:.0}%{}",
                level * 100.0,
                if muted { ", muted" } else { "" }
            ));
        }
        None => text.push_str("\n- No microphone is on."),
    }
    text
}

/// What connects this PC now, its addresses, and its radios.
fn network() -> String {
    let mut text = String::from("check network:");
    let level = |profile: &windows::Networking::Connectivity::ConnectionProfile| match profile
        .GetNetworkConnectivityLevel()
    {
        Ok(NetworkConnectivityLevel::InternetAccess) => "internet",
        Ok(NetworkConnectivityLevel::ConstrainedInternetAccess) => {
            "limited internet (a sign-in page?)"
        }
        Ok(NetworkConnectivityLevel::LocalAccess) => "local network only, no internet",
        _ => "not connected",
    };
    match NetworkInformation::GetInternetConnectionProfile() {
        Ok(profile) => {
            let name = profile
                .ProfileName()
                .map(|name| name.to_string_lossy())
                .unwrap_or_default();
            let wifi = profile.IsWlanConnectionProfile().unwrap_or(false);
            text.push_str(&format!(
                "\n- Connected through {}: {} ({})",
                if wifi {
                    "Wi-Fi"
                } else {
                    "a cable or another adapter"
                },
                desk::one_line(&name, 60),
                level(&profile)
            ));
            if wifi && let Ok(bars) = profile.GetSignalBars().and_then(|bars| bars.Value()) {
                text.push_str(&format!(", signal {bars} of 5 bars"));
            }
        }
        Err(_) => text.push_str("\n- Not connected to the internet."),
    }
    if let Ok(hosts) = NetworkInformation::GetHostNames() {
        let addresses: Vec<String> = hosts
            .into_iter()
            .filter(|host| host.IPInformation().is_ok())
            .filter_map(|host| host.DisplayName().ok().map(|name| name.to_string_lossy()))
            .filter(|address| address.contains('.') && !address.contains(':'))
            .collect();
        if !addresses.is_empty() {
            text.push_str(&format!("\n- Addresses: {}", addresses.join(", ")));
        }
    }
    let radios = switches::radios();
    if radios.is_empty() {
        text.push_str("\n- Radios: this PC has no Wi-Fi or Bluetooth.");
    }
    for (_, name, on) in radios {
        text.push_str(&format!("\n- {name}: {}", if on { "on" } else { "off" }));
    }
    text.push_str("\nFor more: ipconfig /all, netsh wlan show interfaces, ping x.");
    text
}

/// The latest errors in Windows' own log (`apps`: in the applications' log, where a crash is written).
fn errors(apps: bool) -> String {
    let log = if apps { "Application" } else { "System" };
    let Some(path) = program("wevtutil") else {
        return "check errors: Windows' event tool is missing.".into();
    };
    let arguments = [
        "qe",
        log,
        "/q:*[System[(Level=1 or Level=2)]]",
        "/c:10",
        "/rd:true",
        "/f:RenderedXml",
    ]
    .map(str::to_owned);
    let line = if apps { "errors app" } else { "errors" };
    match capture(&path, &arguments, 25, None) {
        Err(why) => format!("check {line}: {why}"),
        Ok(ran) => format!(
            "check {line}: the {} log's latest errors, newest first:\n{}",
            if apps { "applications" } else { "system" },
            desk::events(&ran.output)
        ),
    }
}

/// The hardware Windows says has a problem.
fn devices() -> String {
    let Some(devices) = Wmi::connect("ROOT\\CIMV2") else {
        return "check devices: Windows would not say.".into();
    };
    let broken = devices.query(
        "SELECT Name, Description, DeviceID, ConfigManagerErrorCode FROM Win32_PnPEntity WHERE \
         ConfigManagerErrorCode <> 0",
        30,
    );
    if broken.is_empty() {
        return "check devices: no device reports a problem (Device Manager shows none with a warning).".into();
    }
    let mut text = format!(
        "check devices: {} report a problem (Device Manager's own codes):",
        broken.len()
    );
    for device in &broken {
        let code = wmi::number(device, "ConfigManagerErrorCode").unwrap_or(0);
        let means = match code {
            1 | 3 | 10 | 18 | 28 | 31 | 39 | 43 => " (its driver is missing or failed)",
            22 => " (it is disabled)",
            45 => " (it is not connected now)",
            _ => "",
        };
        // A device without a driver may have no name yet: then what it says it is, or its id.
        let name = ["Name", "Description", "DeviceID"]
            .into_iter()
            .map(|field| wmi::text(device, field))
            .find(|name| !name.trim().is_empty())
            .unwrap_or_default();
        text.push_str(&format!(
            "\n- {}: code {code}{means}",
            desk::one_line(&name, 80)
        ));
    }
    text
}
