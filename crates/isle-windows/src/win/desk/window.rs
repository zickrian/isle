// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Other apps' windows, as the assistant moves them: which are open (the ones the taskbar shows, front to back, each
//! with its title and the names its app goes by), one brought to the front, closed, minimized, maximized or put on a
//! part of its screen, and several laid out side by side. Windows lets a program move another's windows, as its own
//! Snap and PowerToys do, but not those of a program run as administrator: that is said, never worked around.

use std::collections::HashMap;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, HWND_TOP,
    IsHungAppWindow, IsIconic, IsWindow, IsWindowVisible, IsZoomed, PostMessageW, SW_MAXIMIZE,
    SW_MINIMIZE, SW_RESTORE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindowAsync, WM_CLOSE, WS_EX_APPWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_THICKFRAME,
};
use windows::core::BOOL;

use super::super::apps as identity;
use crate::desk::{self, Outcome, Rect, WindowCommand};

/// The most open windows named back to the AI, each title cut to this many characters.
const MOST_NAMED: usize = 8;
const MOST_TITLE: usize = 60;

/// An open window: its title, and the names its app goes by (in the Start menu, as its program describes itself,
/// its program's file), the first the one to show.
pub struct Open {
    pub hwnd: HWND,
    pub title: String,
    pub names: Vec<String>,
}

impl Open {
    /// Its app's name.
    pub fn name(&self) -> &str {
        self.names.first().map_or("an app", String::as_str)
    }
}

/// The windows the taskbar shows, front to back; not Isle's own, nor Windows' own parts.
pub fn open_windows() -> Vec<Open> {
    unsafe extern "system" fn each(window: HWND, lparam: LPARAM) -> BOOL {
        let found = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        found.push(window);
        BOOL(1)
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM((&raw mut all) as isize));
    }
    let own = unsafe { GetCurrentProcessId() };
    let shown: Vec<(HWND, String, u32)> = all
        .into_iter()
        .filter_map(|hwnd| {
            let title = shown(hwnd)?;
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            (pid != 0 && pid != own).then_some((hwnd, title, pid))
        })
        .collect();
    // Each app's names once, from the shell (on its own apartment); a window passes as its number.
    let asked: Vec<(isize, u32)> = shown
        .iter()
        .map(|(hwnd, _, pid)| (hwnd.0 as isize, *pid))
        .collect();
    let names: HashMap<u32, Vec<String>> = super::shell(move || {
        let mut names = HashMap::new();
        for (hwnd, pid) in asked {
            names
                .entry(pid)
                .or_insert_with(|| names_of(HWND(hwnd as *mut _), pid));
        }
        names
    });
    shown
        .into_iter()
        .map(|(hwnd, title, pid)| Open {
            hwnd,
            title,
            names: names.get(&pid).cloned().unwrap_or_default(),
        })
        .collect()
}

/// `window`'s title, if it is one the taskbar shows: seen, titled, a window of its own (no tool window, none
/// another owns), not hidden by Windows (another desktop's, a Store app put to sleep).
fn shown(window: HWND) -> Option<String> {
    unsafe {
        if !IsWindowVisible(window).as_bool() || identity::is_shell_window(window) {
            return None;
        }
        let extended = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        let app_window = extended & WS_EX_APPWINDOW.0 != 0;
        let tool = extended & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0;
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        if (tool || owned) && !app_window {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return None;
        }
        let mut title = [0u16; 512];
        let length = GetWindowTextW(window, &mut title) as usize;
        let title = String::from_utf16_lossy(&title[..length.min(title.len())]);
        Some(title.trim().to_owned()).filter(|title| !title.is_empty())
    }
}

/// The names the app of `window` (its process `pid`) goes by.
fn names_of(window: HWND, pid: u32) -> Vec<String> {
    let Some((mut path, mut id)) = identity::process(pid) else {
        return Vec::new();
    };
    // A Store app's window is held by the frame host: the app is the window inside it.
    if crate::apps::is_frame_host(path.rsplit('\\').next().unwrap_or(&path))
        && let Some((inner_path, inner_id)) =
            identity::inner_process(window, pid).and_then(identity::process)
    {
        path = inner_path;
        id = inner_id;
    }
    let mut names = Vec::new();
    if let Some(name) = identity::window_app_id(window)
        .or(id)
        .and_then(|id| identity::start_name(&id))
    {
        names.push(name);
    }
    if let Some(described) = identity::description(&path) {
        names.push(described);
    }
    let file = path.rsplit('\\').next().unwrap_or(&path);
    let stem = file
        .strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"));
    names.push(stem.unwrap_or(file).to_owned());
    names.dedup();
    names
}

/// The open windows' titles, for an answer that found none: what is there to name instead.
fn listed(open: &[Open]) -> String {
    if open.is_empty() {
        return "No window is open.".into();
    }
    let titles: Vec<String> = open
        .iter()
        .take(MOST_NAMED)
        .map(|window| {
            format!(
                "\u{201c}{}\u{201d} ({})",
                desk::one_line(&window.title, MOST_TITLE),
                window.name()
            )
        })
        .collect();
    format!("Open now: {}.", titles.join(", "))
}

/// `command` done to the window titled `title`, else `app`'s, else the one in front.
pub fn command(command: &str, title: &str, app: &str) -> Outcome {
    let Some(what) = WindowCommand::parse(command) else {
        return Outcome::failed(format!("There is no window command {command}."));
    };
    let open = open_windows();
    let titles: Vec<&str> = open.iter().map(|window| window.title.as_str()).collect();
    let names: Vec<Vec<String>> = open.iter().map(|window| window.names.clone()).collect();
    // What the AI calls an app may be in a window's title instead ("Windows PowerShell" is Terminal's), and the
    // other way round.
    let index = if !title.is_empty() {
        desk::titled(title, &titles).or_else(|| desk::pick(title, &names))
    } else if !app.is_empty() {
        desk::pick(app, &names).or_else(|| desk::titled(app, &titles))
    } else {
        (!open.is_empty()).then_some(0)
    };
    let Some(window) = index.map(|index| &open[index]) else {
        return Outcome::failed(format!("No such window is open. {}", listed(&open)));
    };
    let named = desk::one_line(&window.title, MOST_TITLE);
    match apply(window.hwnd, what, None) {
        Ok(()) => Outcome::done(format!("{command}: {named}")),
        Err(why) => Outcome::failed(format!("{named}: {why}")),
    }
}

/// Lays windows out in `layout`: those of `apps` in that order (one each, or every window of a single app), else the
/// ones in front; as many as the layout holds, on the screen of the first, which then comes to the front.
pub fn arrange(layout: &str, apps: &[String]) -> Outcome {
    let open = open_windows();
    let mut chosen: Vec<&Open> = Vec::new();
    if apps.is_empty() {
        // The ones in sight; a named app's minimized windows come back to be laid out.
        chosen.extend(
            open.iter()
                .filter(|window| !unsafe { IsIconic(window.hwnd) }.as_bool()),
        );
    } else {
        let each = if apps.len() > 1 { 1 } else { usize::MAX };
        for app in apps {
            let its = open
                .iter()
                .filter(|window| desk::pick(app, std::slice::from_ref(&window.names)).is_some())
                .filter(|window| !chosen.iter().any(|taken| taken.hwnd == window.hwnd))
                .take(each)
                .collect::<Vec<_>>();
            chosen.extend(its);
        }
    }
    let slots = desk::slots_for(layout, chosen.len());
    chosen.truncate(slots.len());
    let Some(first) = chosen.first() else {
        return Outcome::failed(format!("No matching windows are open. {}", listed(&open)));
    };
    let Some(area) = work_area(first.hwnd) else {
        return Outcome::failed("Windows would not say how large the screen is.");
    };
    let mut placed = Vec::new();
    let mut refused = Vec::new();
    for (window, slot) in chosen.iter().zip(slots) {
        match apply(window.hwnd, WindowCommand::Tile(slot), Some(area)) {
            Ok(()) => placed.push(window.hwnd),
            Err(_) => refused.push(window.name()),
        }
    }
    // All of them in front of what they would cover, as Snap's group comes up together; the first one active.
    for &window in placed.iter().rev() {
        unsafe {
            if !IsHungAppWindow(window).as_bool() {
                let _ = SetWindowPos(
                    window,
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
    let _ = focus(first.hwnd);
    let placed = placed.len();
    match (placed, refused.is_empty()) {
        (0, _) => Outcome::failed(format!(
            "Windows lets Isle not move {} (run as administrator).",
            refused.join(", ")
        )),
        (_, true) => Outcome::done(format!("{placed} windows arranged")),
        (_, false) => Outcome::failed(format!(
            "{placed} windows arranged; Windows lets Isle not move {} (run as administrator).",
            refused.join(", ")
        )),
    }
}

/// Does `what` to `window`; a tile goes on `area` (else its own screen's work area).
fn apply(window: HWND, what: WindowCommand, area: Option<Rect>) -> Result<(), String> {
    let denied =
        || "it runs as administrator, and Windows lets Isle not touch such a window".to_owned();
    // Windows refuses some of these without a word for such a window: asked first.
    if above_isle(window) {
        return Err(denied());
    }
    unsafe {
        match what {
            WindowCommand::Focus => {
                if focus(window) {
                    Ok(())
                } else {
                    Err("Windows kept another window in front; it flashes in the taskbar".into())
                }
            }
            WindowCommand::Close => {
                if !ask_to_close(window) {
                    return Err(denied());
                }
                if settled(window, what, 40) {
                    Ok(())
                } else {
                    Err("it is still open: it may be asking whether to save, or it refused".into())
                }
            }
            WindowCommand::Minimize | WindowCommand::Maximize | WindowCommand::Restore => {
                let show = match what {
                    WindowCommand::Minimize => SW_MINIMIZE,
                    WindowCommand::Maximize => SW_MAXIMIZE,
                    _ => SW_RESTORE,
                };
                if !IsWindow(Some(window)).as_bool() {
                    return Err("it closed meanwhile".into());
                }
                let _ = ShowWindowAsync(window, show);
                if settled(window, what, 12) {
                    Ok(())
                } else if !IsWindow(Some(window)).as_bool() {
                    Err("it closed meanwhile".into())
                } else {
                    Err("Windows asked it, but it stayed as it was".into())
                }
            }
            WindowCommand::Tile(slot) => {
                // A maximized or minimized window keeps its place: made an ordinary one first.
                if IsZoomed(window).as_bool() || IsIconic(window).as_bool() {
                    let _ = ShowWindowAsync(window, SW_RESTORE);
                    for _ in 0..12 {
                        std::thread::sleep(Duration::from_millis(50));
                        if !IsZoomed(window).as_bool() && !IsIconic(window).as_bool() {
                            break;
                        }
                    }
                }
                let area = area
                    .or_else(|| work_area(window))
                    .ok_or("Windows would not say how large the screen is")?;
                let to = desk::place(area, slot, frame(window));
                let sizes = GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
                let mut flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
                if !sizes {
                    flags |= SWP_NOSIZE;
                }
                match SetWindowPos(window, None, to.x, to.y, to.width, to.height, flags) {
                    Ok(()) => Ok(()),
                    Err(e) if e.code() == E_ACCESSDENIED => Err(denied()),
                    Err(e) => Err(e.message()),
                }
            }
        }
    }
}

/// Whether `window` shows `what` done within `checks` looks 50 ms apart (Windows carries these out in the window's
/// own time, and an app may refuse).
fn settled(window: HWND, what: WindowCommand, checks: u32) -> bool {
    for _ in 0..checks {
        std::thread::sleep(Duration::from_millis(50));
        let shows = unsafe {
            what.took_effect(
                IsIconic(window).as_bool(),
                IsZoomed(window).as_bool(),
                IsWindow(Some(window)).as_bool(),
            )
        };
        if shows {
            return true;
        }
    }
    false
}

/// Brings `window` to the front, an ordinary window again if it was minimized; whether it is in front now. Windows
/// lets a program do it while it is the one in use (the island, as the user talks to it); else Windows flashes the
/// window's taskbar button instead, as it does for any app.
fn focus(window: HWND) -> bool {
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
        GetForegroundWindow() == window
    }
}

/// Asks `window` to close, as its X does (it may ask to save); false where Windows lets Isle not ask (a program
/// run as administrator).
pub fn ask_to_close(window: HWND) -> bool {
    unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
}

/// Whether `window`'s program runs with more rights than Isle (as administrator, at a higher integrity level), which
/// Windows lets no ordinary program move, close or send words to; one it will not say of is taken as such.
pub fn above_isle(window: HWND) -> bool {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return true;
    };
    let theirs = integrity(process);
    unsafe {
        let _ = CloseHandle(process);
    }
    match (theirs, integrity(unsafe { GetCurrentProcess() })) {
        (Some(theirs), Some(ours)) => theirs > ours,
        (None, _) => true,
        (Some(_), None) => false,
    }
}

/// The integrity level of `process` (0x2000 an ordinary program's, 0x3000 one run as administrator).
fn integrity(process: HANDLE) -> Option<u32> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        // In u64s: the label's SID inside needs its alignment.
        let mut buffer = [0u64; 16];
        let mut size = 0u32;
        let read = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        read.ok()?;
        let sid = (*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let count = *GetSidSubAuthorityCount(sid);
        Some(*GetSidSubAuthority(sid, u32::from(count.checked_sub(1)?)))
    }
}

/// Whether `window` is still there and seen.
pub fn still_open(window: HWND) -> bool {
    unsafe { IsWindow(Some(window)).as_bool() && IsWindowVisible(window).as_bool() }
}

/// The work area (the screen without the taskbar) of the screen `window` is on.
fn work_area(window: HWND) -> Option<Rect> {
    unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info).as_bool().then(|| {
            let work = info.rcWork;
            Rect {
                x: work.left,
                y: work.top,
                width: work.right - work.left,
                height: work.bottom - work.top,
            }
        })
    }
}

/// How far `window`'s rectangle reaches beyond what shows of it on each side (left, top, right, bottom): the unseen
/// border Windows gives it to be resized by.
fn frame(window: HWND) -> [i32; 4] {
    unsafe {
        let mut whole = RECT::default();
        let mut seen = RECT::default();
        let read = GetWindowRect(window, &mut whole).is_ok()
            && DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut seen).cast(),
                size_of::<RECT>() as u32,
            )
            .is_ok();
        if !read {
            return [0; 4];
        }
        [
            seen.left - whole.left,
            seen.top - whole.top,
            whole.right - seen.right,
            whole.bottom - seen.bottom,
        ]
        .map(|side| side.clamp(0, 32))
    }
}
