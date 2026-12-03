// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What Isle knows, gathered from Windows as a request is sent (`crate::ai::context` has the words): the system and
//! the machine from the registry, the battery, the disk and memory as Windows counts them, the windows open, what
//! the island's own pages hold (the music, the timer, the lists), and where the user's folders are. Each is one
//! quick call; nothing is kept or watched between requests.

use std::path::PathBuf;
use std::time::SystemTime;

use windows::Win32::Foundation::{HWND, LPARAM, MAX_PATH};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, WIN32_FIND_DATAW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::{
    ComputerNameDnsHostname, GetComputerNameExW, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Profile, FOLDERID_Recent, FOLDERID_Videos, IShellLinkW, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, GetWindowTextW,
    IsWindowVisible, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, GUID, HSTRING, Interface, PCWSTR, PWSTR, w};

use super::super::App;
use super::super::island::now_ms;
use crate::ai::context::{self, Battery, Facts, Playing};
use crate::ai::files::Places;

/// The drive kinds files are kept on: removable (a stick) and fixed (a disk).
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
/// At most this many folders of the user's own are told, and this many of Windows' Recent shortcuts read.
const MAX_FOLDERS: usize = 40;
const MAX_RECENT: usize = 60;
/// At most this many windows are looked at for the request.
const MAX_WINDOWS: usize = 20;

/// A known folder's place now.
fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        text.filter(|t| !t.is_empty()).map(PathBuf::from)
    }
}

/// What the wall clock here is ahead of UTC, in milliseconds.
fn utc_offset_ms() -> i64 {
    super::super::calendar::now_wall() - now_ms()
}

/// Where this user's files are: their own folder, Windows' folders for their files wherever it keeps them now, and
/// the other drives.
pub fn places() -> Places {
    let home = known(&FOLDERID_Profile).unwrap_or_default();
    let known: Vec<(&'static str, PathBuf)> = [
        ("Desktop", &FOLDERID_Desktop),
        ("Documents", &FOLDERID_Documents),
        ("Downloads", &FOLDERID_Downloads),
        ("Pictures", &FOLDERID_Pictures),
        ("Music", &FOLDERID_Music),
        ("Videos", &FOLDERID_Videos),
    ]
    .into_iter()
    .filter_map(|(name, id)| Some((name, known(id)?)))
    .collect();
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let mask = unsafe { GetLogicalDrives() };
    let drives = (0..26u8)
        .filter(|letter| mask & (1 << letter) != 0)
        .map(|letter| format!("{}:", char::from(b'A' + letter)))
        .filter(|drive| !drive.eq_ignore_ascii_case(&system))
        .filter(|drive| {
            let kind = unsafe { GetDriveTypeW(&HSTRING::from(format!("{drive}\\"))) };
            kind == DRIVE_FIXED || kind == DRIVE_REMOVABLE
        })
        .map(|drive| PathBuf::from(format!("{drive}\\")))
        .collect();
    Places {
        home,
        known,
        drives,
        utc_offset: utc_offset_ms() / 1000,
    }
}

/// The files Windows' Recent folder has shortcuts to, each with when it was opened (the shortcut's own time): the
/// newest `MAX_RECENT`. The shortcuts are read on a thread of the shell's own kind (`on_shell_thread`).
pub fn recent() -> Vec<(PathBuf, SystemTime)> {
    on_shell_thread(recent_here)
}

/// `work` on a short thread of the kind the shell's objects want (single-threaded COM, without OLE 1), whatever
/// the caller's is; what it gives back, or nothing if the thread could not start.
fn on_shell_thread<T: Send + Default>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("isle-assistant-shell".into())
            .spawn_scoped(scope, || {
                let com = unsafe {
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
                }
                .is_ok();
                let done = work();
                if com {
                    unsafe { CoUninitialize() };
                }
                done
            })
            .ok()
            .and_then(|thread| thread.join().ok())
            .unwrap_or_default()
    })
}

fn recent_here() -> Vec<(PathBuf, SystemTime)> {
    let Some(folder) = known(&FOLDERID_Recent) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut links: Vec<(PathBuf, SystemTime)> = entries
        .flatten()
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        })
        .filter_map(|entry| {
            let opened = entry.metadata().ok()?.modified().ok()?;
            Some((entry.path(), opened))
        })
        .collect();
    links.sort_by_key(|(_, opened)| std::cmp::Reverse(*opened));
    links.truncate(MAX_RECENT);
    links
        .into_iter()
        .filter_map(|(link, opened)| Some((target(&link)?, opened)))
        .collect()
}

/// The file a shortcut points to, as it says: never looked for, and nothing shown, if it is gone.
fn target(link: &std::path::Path) -> Option<PathBuf> {
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = shell.cast().ok()?;
        file.Load(&HSTRING::from(link.as_os_str()), STGM_READ)
            .ok()?;
        let mut path = [0u16; MAX_PATH as usize];
        let mut found = WIN32_FIND_DATAW::default();
        shell.GetPath(&mut path, &mut found, 0).ok()?;
        let end = path.iter().position(|c| *c == 0).unwrap_or(path.len());
        (end > 0).then(|| PathBuf::from(String::from_utf16_lossy(&path[..end])))
    }
}

/// A text value of the registry's machine side.
fn machine_text(key: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 256];
    let mut bytes = (buffer.len() * 2) as u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
    }
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]).trim().to_owned()).filter(|t| !t.is_empty())
}

/// Windows as it names itself: "Windows 11 Pro 25H2 (build 26200)". Its registry still says "Windows 10" in the
/// product's name, so the edition and the version are put together here.
fn system() -> String {
    let version = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let edition = machine_text(version, w!("EditionID"))
        .map(|edition| match edition.as_str() {
            "Core" => "Home".to_owned(),
            "CoreSingleLanguage" => "Home Single Language".to_owned(),
            "Professional" => "Pro".to_owned(),
            "ProfessionalEducation" => "Pro Education".to_owned(),
            "ProfessionalWorkstation" => "Pro for Workstations".to_owned(),
            "EnterpriseEval" => "Enterprise Evaluation".to_owned(),
            other => other.to_owned(),
        })
        .map(|edition| format!(" {edition}"))
        .unwrap_or_default();
    let release = machine_text(version, w!("DisplayVersion"))
        .map(|release| format!(" {release}"))
        .unwrap_or_default();
    let build = machine_text(version, w!("CurrentBuild"))
        .map(|build| format!(" (build {build})"))
        .unwrap_or_default();
    format!("Windows 11{edition}{release}{build}")
}

/// The computer's maker and model, as its firmware says; empty for the placeholders some makers leave.
fn machine() -> String {
    let bios = w!(r"HARDWARE\DESCRIPTION\System\BIOS");
    let real = |text: &String| {
        let lower = text.to_lowercase();
        ![
            "to be filled",
            "system manufacturer",
            "system product name",
            "default string",
            "o.e.m.",
        ]
        .iter()
        .any(|placeholder| lower.contains(placeholder))
    };
    [w!("SystemManufacturer"), w!("SystemProductName")]
        .into_iter()
        .filter_map(|name| machine_text(bios, name))
        .filter(real)
        .collect::<Vec<_>>()
        .join(" ")
}

/// This computer's name.
fn name() -> String {
    let mut buffer = [0u16; 256];
    let mut length = buffer.len() as u32;
    unsafe {
        if GetComputerNameExW(
            ComputerNameDnsHostname,
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut length,
        )
        .is_err()
        {
            return String::new();
        }
    }
    String::from_utf16_lossy(&buffer[..(length as usize).min(buffer.len())])
}

/// The battery, if there is one.
fn battery() -> Option<Battery> {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    // 128: no battery; 255: unknown.
    if status.BatteryFlag & 128 != 0 || status.BatteryFlag == 255 || status.BatteryLifePercent > 100
    {
        return None;
    }
    Some(Battery {
        percent: status.BatteryLifePercent,
        charging: status.BatteryFlag & 8 != 0,
        plugged: status.ACLineStatus == 1,
        saver: status.SystemStatusFlag == 1,
    })
}

/// The disk Windows is on: its letter, and its free and whole size in bytes.
fn disk() -> Option<(String, u64, u64)> {
    let letter = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let (mut free, mut total) = (0u64, 0u64);
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(format!("{letter}\\")),
            Some(&mut free),
            Some(&mut total),
            None,
        )
    }
    .ok()?;
    (total > 0).then_some((letter, free, total))
}

/// Memory free and in all, in bytes.
fn memory() -> Option<(u64, u64)> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some((status.ullAvailPhys, status.ullTotalPhys))
}

/// The folders in the user's own folder, not hidden, sorted; at most `MAX_FOLDERS`.
fn folders(places: &Places) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(&places.home) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            // Windows' own hidden ones are links from older versions ("My Documents") and AppData.
            use std::os::windows::fs::MetadataExt;
            const HIDDEN: u32 = 0x2;
            !name.starts_with('.')
                && std::fs::symlink_metadata(places.home.join(name))
                    .is_ok_and(|meta| meta.file_attributes() & HIDDEN == 0)
        })
        .collect();
    names.sort();
    names.truncate(MAX_FOLDERS);
    names
}

/// Whether Windows' own installer of apps is here.
fn winget() -> bool {
    std::env::var_os("LOCALAPPDATA").is_some_and(|local| {
        PathBuf::from(local)
            .join("Microsoft")
            .join("WindowsApps")
            .join("winget.exe")
            .exists()
    })
}

/// The windows open now, top first: each its app's name and its title. Isle's own are left out, as are tool
/// windows, owned ones (dialogs) and those Windows keeps cloaked (on another desktop, a suspended app).
fn windows_open() -> Vec<(String, String)> {
    unsafe extern "system" fn each(window: HWND, lparam: LPARAM) -> BOOL {
        let found = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        found.push(window);
        BOOL(1)
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM((&raw mut all) as isize));
    }
    let own = std::process::id();
    let mut names = super::super::apps::Names::default();
    let mut open = Vec::new();
    for window in all {
        if open.len() >= MAX_WINDOWS {
            break;
        }
        let shown = unsafe {
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            );
            IsWindowVisible(window).as_bool()
                && cloaked == 0
                && GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
                && !GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid())
        };
        if !shown {
            continue;
        }
        let mut title = [0u16; 256];
        let length = unsafe { GetWindowTextW(window, &mut title) }.max(0) as usize;
        let title = String::from_utf16_lossy(&title[..length.min(title.len())]);
        if title.trim().is_empty() {
            continue;
        }
        let Some(app) = super::super::apps::identify(window, own, &mut names) else {
            continue;
        };
        open.push((app.name, title));
    }
    open
}

impl App {
    /// What Isle knows now, as the AI is told it: the computer, what goes on, and the user's day.
    pub(in super::super) fn assistant_data(&mut self) -> String {
        let places = places();
        let now = now_ms();
        let timer = self.timer.view(now);
        let playing = self.island.music.playing.as_ref().map(|playing| Playing {
            title: playing.song.title.clone(),
            artist: playing.song.artist.clone(),
            playing: playing.playing,
        });
        let volume = super::super::audio::volume()
            .map(|volume| ((volume.level * 100.0).round() as u8, volume.muted));
        let facts = Facts {
            system: system(),
            machine: machine(),
            name: name(),
            battery: battery(),
            disk: disk(),
            memory: memory(),
            home: places.home.display().to_string(),
            folders: folders(&places),
            installers: if winget() { vec!["winget"] } else { Vec::new() },
            playing: playing.filter(|playing| !playing.title.trim().is_empty()),
            timer: context::timer(timer.phase, timer.running, timer.remaining_ms),
            volume,
            do_not_disturb: super::super::notifications::do_not_disturb(),
        };
        let (todo, timed) = self.reminders.lists();
        let page = &self.island.calendar;
        let agenda = context::agenda(
            todo.items(),
            page.own.events(),
            &page.system,
            timed.items(),
            super::super::calendar::now_wall(),
            utc_offset_ms(),
        );
        format!("{}\n{agenda}", context::facts(&facts))
    }
}

/// The windows open now, as the request tells them. On the assistant's worker: naming each one's app may take a
/// moment, through the shell's objects (`on_shell_thread`).
pub fn windows_now() -> String {
    context::windows(&on_shell_thread(windows_open))
}
