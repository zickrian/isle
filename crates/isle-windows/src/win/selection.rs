// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What a request may carry beyond its words (voice.js's `voiceContext`): the text selected in the window in front
//! (Settings → Use selected text), read through UI Automation's text pattern of the focused element, never from a
//! terminal or a password manager; and the latest notifications (Settings → Read notifications), from Windows' own
//! list of them. Both are gathered off the island's thread as the assistant opens, before anything can move the
//! selection, and an app slow to answer is not waited for long. Also the clipboard's text, for pasting into the field.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};
use windows::Win32::Foundation::{CloseHandle, HGLOBAL, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::{Interface, PWSTR};

/// Selected text past this many characters is cut before it goes to the AI (MAX_SELECTION); at most this many
/// notifications, newest first, and this much of each body (MAX_NOTIFICATIONS, MAX_NOTIFICATION_BODY).
const MAX_SELECTION: usize = 4000;
const MAX_NOTIFICATIONS: usize = 10;
const MAX_NOTIFICATION_BODY: usize = 300;
/// How long the island waits for the selection to be read before it takes the keys, which moves the focus off it:
/// an app answers within a few milliseconds; one that doesn't by then is not waited for.
const SELECTION_WAIT: Duration = Duration::from_millis(300);
/// Programs whose selection never goes to the AI: terminals (tokens, commands) and password managers.
const KEPT_OUT: [&str; 16] = [
    "windowsterminal.exe",
    "wt.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "conhost.exe",
    "openconsole.exe",
    "mintty.exe",
    "alacritty.exe",
    "wezterm-gui.exe",
    "putty.exe",
    "1password.exe",
    "keepass.exe",
    "keepassxc.exe",
    "bitwarden.exe",
    "dashlane.exe",
];

/// A notification as the AI reads it: its local time ("HH:MM"), app, title and body.
pub type Note = (String, String, String, String);

/// What was gathered for the next request.
#[derive(Default, Clone)]
pub struct Gathered {
    pub selection: String,
    /// `None` when not allowed (by Settings, or by Windows).
    pub notifications: Option<Vec<Note>>,
}

/// Gathers what Settings allows, in a thread of its own; it lands in what this returns. The selection is read
/// before this returns (up to SELECTION_WAIT): UI Automation reads it from the element with the keyboard's focus,
/// which is the island's once it takes the keys, as it does right after.
pub fn gather(selection: bool, notifications: bool) -> Arc<Mutex<Gathered>> {
    let gathered = Arc::new(Mutex::new(Gathered::default()));
    // The window in front now, before the island takes the keys.
    let front = unsafe { GetForegroundWindow() };
    let front = front.0 as isize;
    let into = gathered.clone();
    let (read, wait) = std::sync::mpsc::sync_channel(1);
    let started = std::thread::Builder::new()
        .name("isle-context".into())
        .spawn(move || {
            let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let text = if selection {
                selected(HWND(front as *mut _)).unwrap_or_default()
            } else {
                String::new()
            };
            if let Ok(mut gathered) = into.lock() {
                gathered.selection = text;
            }
            let _ = read.send(());
            let notes = if notifications { recent() } else { None };
            if let Ok(mut gathered) = into.lock() {
                gathered.notifications = notes;
            }
            if initialized {
                unsafe { CoUninitialize() };
            }
        });
    if selection && started.is_ok() {
        let _ = wait.recv_timeout(SELECTION_WAIT);
    }
    gathered
}

/// The program `window` belongs to, its file's name in lower case.
fn program_of(window: HWND) -> String {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let got = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        if got.is_err() {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        path.rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .to_lowercase()
    }
}

/// The text selected in the focused element of the window `front`, trimmed and cut to MAX_SELECTION.
fn selected(front: HWND) -> Option<String> {
    if front.0.is_null() || KEPT_OUT.contains(&program_of(front).as_str()) {
        return None;
    }
    // Isle's own windows (Settings) have no text to select, and reading them would wait on the island's thread.
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(front, Some(&mut pid)) };
    if pid == unsafe { GetCurrentProcessId() } {
        return None;
    }
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let element = automation.GetFocusedElement().ok()?;
        let pattern: IUIAutomationTextPattern = element
            .GetCurrentPattern(UIA_TextPatternId)
            .ok()?
            .cast()
            .ok()?;
        let ranges = pattern.GetSelection().ok()?;
        let mut text = String::new();
        for i in 0..ranges.Length().ok()? {
            let range = ranges.GetElement(i).ok()?;
            text.push_str(
                &range
                    .GetText(MAX_SELECTION as i32 + 1)
                    .ok()?
                    .display()
                    .to_string(),
            );
        }
        let trimmed = text.trim();
        Some(if trimmed.chars().count() > MAX_SELECTION {
            let cut: String = trimmed.chars().take(MAX_SELECTION - 1).collect();
            format!("{cut}\u{2026}")
        } else {
            trimmed.to_owned()
        })
    }
}

/// The newest notifications Windows keeps, if Isle may read them (`recentNotifications`); `None` without access.
fn recent() -> Option<Vec<Note>> {
    // Read where Windows keeps them, for an Isle its listener turns away (`toasts.rs`): the same ones the page
    // lists.
    if super::toasts::on() {
        let local = super::paths::local();
        let kept = super::paths::roaming().join(super::notifications::PUT_AWAY);
        return super::toasts::newest(local.parent()?, &kept, MAX_NOTIFICATIONS).map(|notes| {
            notes
                .into_iter()
                .map(|(when, app, title, body)| (local_time(when), app, title, shortened(&body)))
                .collect()
        });
    }
    let listener = UserNotificationListener::Current().ok()?;
    if listener.GetAccessStatus().ok()? != UserNotificationListenerAccessStatus::Allowed {
        return None;
    }
    let list = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .ok()?
        .join()
        .ok()?;
    let mut notes: Vec<(i64, Note)> = Vec::new();
    for item in list {
        let app = item
            .AppInfo()
            .and_then(|a| a.DisplayInfo())
            .and_then(|d| d.DisplayName())
            .map(|n| n.to_string_lossy())
            .unwrap_or_default();
        let texts: Vec<String> = item
            .Notification()
            .and_then(|n| n.Visual())
            .and_then(|v| v.GetBinding(&KnownNotificationBindings::ToastGeneric()?))
            .and_then(|b| b.GetTextElements())
            .map(|elements| {
                elements
                    .into_iter()
                    .filter_map(|t| t.Text().ok())
                    .map(|t| t.to_string_lossy())
                    .collect()
            })
            .unwrap_or_default();
        let when = item.CreationTime().map(|t| t.universal_time).unwrap_or(0);
        let title = texts.first().cloned().unwrap_or_default();
        let body: String = texts.iter().skip(1).cloned().collect::<Vec<_>>().join(" ");
        let body = shortened(&body.split_whitespace().collect::<Vec<_>>().join(" "));
        notes.push((when, (local_time(when), app, title, body)));
    }
    notes.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
    Some(
        notes
            .into_iter()
            .take(MAX_NOTIFICATIONS)
            .map(|(_, n)| n)
            .collect(),
    )
}

/// `body` cut to MAX_NOTIFICATION_BODY characters, with an ellipsis where it was longer.
fn shortened(body: &str) -> String {
    if body.chars().count() > MAX_NOTIFICATION_BODY {
        format!(
            "{}\u{2026}",
            body.chars()
                .take(MAX_NOTIFICATION_BODY - 1)
                .collect::<String>()
        )
    } else {
        body.to_owned()
    }
}

/// A Windows time (100 ns since 1601, UTC) as local "HH:MM".
fn local_time(ticks: i64) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&file, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
        {
            return String::new();
        }
    }
    format!("{:02}:{:02}", local.wHour, local.wMinute)
}

/// The clipboard's text (Ctrl+V in the field), or nothing.
pub fn clipboard_text() -> String {
    // CF_UNICODETEXT.
    const UNICODE_TEXT: u32 = 13;
    unsafe {
        if OpenClipboard(None).is_err() {
            return String::new();
        }
        let text = GetClipboardData(UNICODE_TEXT)
            .ok()
            .and_then(|handle| {
                let global = HGLOBAL(handle.0);
                let pointer = GlobalLock(global) as *const u16;
                if pointer.is_null() {
                    return None;
                }
                let mut length = 0;
                while *pointer.add(length) != 0 && length < 1_000_000 {
                    length += 1;
                }
                let text = String::from_utf16_lossy(std::slice::from_raw_parts(pointer, length));
                let _ = GlobalUnlock(global);
                Some(text)
            })
            .unwrap_or_default();
        let _ = CloseClipboard();
        text
    }
}
