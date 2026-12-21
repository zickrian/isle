// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME,
    RRF_RT_REG_QWORD, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegNotifyChangeKeyValue,
    RegOpenKeyExW,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::privacy::{Dots, in_use};

/// The consent store's records of the camera and the microphone (packaged apps by name, the others under
/// "NonPackaged" by their program's path).
const CAMERA: PCWSTR = w!(
    "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\webcam"
);
const MICROPHONE: PCWSTR = w!(
    "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone"
);
/// Windows writes a use's start and stop as several values in a row: read once they have settled.
const SETTLE_MS: u64 = 60;

/// The apps using the microphone, each by its key and whether a program's.
type Users = Arc<Mutex<Vec<(String, bool)>>>;

/// The watch, until Isle closes.
pub struct Privacy {
    /// What is in use, as last read.
    pub now: Arc<Mutex<Dots>>,
    /// The apps using the microphone, as last read: each by its key in Windows' record and whether that is a
    /// program's (under "NonPackaged").
    microphone: Users,
    /// Set to end the watch.
    stop: Option<isize>,
}

impl Privacy {
    /// Starts watching; each change that moves a dot posts `message` with `wparam` to the island's window.
    pub fn start(hwnd: HWND, message: u32, wparam: usize) -> Self {
        let now = Arc::new(Mutex::new(Dots::default()));
        let microphone = Arc::new(Mutex::new(Vec::new()));
        let stop = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
            .ok()
            .map(|event| event.0 as isize);
        if let Some(stop) = stop {
            let shared = (now.clone(), microphone.clone());
            let window = hwnd.0 as isize;
            let started = std::thread::Builder::new()
                .name("isle-privacy".into())
                .spawn(move || watch(window, message, wparam, stop, &shared));
            if started.is_err() {
                unsafe {
                    let _ = CloseHandle(HANDLE(stop as *mut _));
                }
                return Self {
                    now,
                    microphone,
                    stop: None,
                };
            }
        }
        Self {
            now,
            microphone,
            stop,
        }
    }

    /// What is in use now.
    pub fn now(&self) -> Dots {
        self.now.lock().map(|dots| *dots).unwrap_or_default()
    }

    /// The apps using the microphone now (`microphone`'s).
    pub fn microphone_apps(&self) -> Vec<(String, bool)> {
        self.microphone
            .lock()
            .map(|apps| apps.clone())
            .unwrap_or_default()
    }
}

impl Drop for Privacy {
    fn drop(&mut self) {
        if let Some(stop) = self.stop {
            unsafe {
                let _ = SetEvent(HANDLE(stop as *mut _));
            }
        }
    }
}

/// Reads the record, then waits for it to change, until `stop`. Without either key (an older Windows, or one
/// that never let an app at the camera or microphone) there is nothing to read: no dot.
fn watch(
    window: isize,
    message: u32,
    wparam: usize,
    stop: isize,
    (shared, microphone): &(Arc<Mutex<Dots>>, Users),
) {
    let keys = [CAMERA, MICROPHONE].map(|path| {
        let mut key = HKEY::default();
        let opened = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_READ, &mut key) };
        (opened == ERROR_SUCCESS).then_some(key)
    });
    let events = keys.map(|key| {
        key.and_then(|_| unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.ok())
    });
    let mut armed = [false; 2];
    let stop = HANDLE(stop as *mut _);
    loop {
        // Asked again before reading, so a change made while reading is never missed.
        for i in 0..2 {
            if let (Some(key), Some(event), false) = (keys[i], events[i], armed[i]) {
                armed[i] = unsafe {
                    RegNotifyChangeKeyValue(
                        key,
                        true,
                        REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                        Some(event),
                        true,
                    )
                } == ERROR_SUCCESS;
            }
        }
        let users = keys[1].map(users).unwrap_or_default();
        let read = Dots {
            camera: keys[0].is_some_and(|key| !users_of(key, true).is_empty()),
            microphone: !users.is_empty(),
        };
        let mut changed = match shared.lock() {
            Ok(mut now) if *now != read => {
                *now = read;
                true
            }
            _ => false,
        };
        if let Ok(mut apps) = microphone.lock()
            && *apps != users
        {
            *apps = users;
            changed = true;
        }
        if changed {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(window as *mut _)),
                    message,
                    WPARAM(wparam),
                    LPARAM(0),
                );
            }
        }
        let mut handles = vec![stop];
        let mut which = Vec::new();
        for (i, event) in events.iter().enumerate() {
            if let (Some(event), true) = (event, armed[i]) {
                handles.push(*event);
                which.push(i);
            }
        }
        // Nothing to wait for but the end.
        let woke = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        let index = woke.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if index == 0 || index >= handles.len() {
            break;
        }
        armed[which[index - 1]] = false;
        std::thread::sleep(std::time::Duration::from_millis(SETTLE_MS));
    }
    unsafe {
        for key in keys.into_iter().flatten() {
            let _ = RegCloseKey(key);
        }
        for event in events.into_iter().flatten() {
            let _ = CloseHandle(event);
        }
        let _ = CloseHandle(stop);
    }
}

/// The apps under `key` (and under its "NonPackaged") using it now, each with whether it is a program's.
fn users(key: HKEY) -> Vec<(String, bool)> {
    users_of(key, false)
}

/// Those apps; only whether there is one when `any` (the rest not read).
fn users_of(key: HKEY, any: bool) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    for name in subkeys(key) {
        if name.eq_ignore_ascii_case("NonPackaged") {
            let mut desktop = HKEY::default();
            let path = HSTRING::from(name.as_str());
            if unsafe { RegOpenKeyExW(key, &path, None, KEY_READ, &mut desktop) } == ERROR_SUCCESS {
                for app in subkeys(desktop) {
                    if app_in_use(desktop, &app) {
                        found.push((app, true));
                        if any {
                            break;
                        }
                    }
                }
                unsafe {
                    let _ = RegCloseKey(desktop);
                }
            }
        } else if app_in_use(key, &name) {
            found.push((name, false));
        }
        if any && !found.is_empty() {
            break;
        }
    }
    found
}

/// The names of `key`'s subkeys.
fn subkeys(key: HKEY) -> Vec<String> {
    let mut names = Vec::new();
    let mut buffer = [0u16; 512];
    for index in 0.. {
        let mut length = buffer.len() as u32;
        let result = unsafe {
            RegEnumKeyExW(
                key,
                index,
                Some(PWSTR(buffer.as_mut_ptr())),
                &mut length,
                None,
                None,
                None,
                None,
            )
        };
        if result != ERROR_SUCCESS {
            break;
        }
        names.push(String::from_utf16_lossy(
            &buffer[..(length as usize).min(buffer.len())],
        ));
    }
    names
}

/// Whether the app recorded as `name` under `key` is using it now.
fn app_in_use(key: HKEY, name: &str) -> bool {
    let path = HSTRING::from(name);
    let read = |value: PCWSTR| {
        let mut data = 0u64;
        let mut size = size_of::<u64>() as u32;
        let result = unsafe {
            RegGetValueW(
                key,
                &path,
                value,
                RRF_RT_REG_QWORD,
                None,
                Some((&raw mut data).cast()),
                Some(&mut size),
            )
        };
        (result == ERROR_SUCCESS).then_some(data)
    };
    in_use(read(w!("LastUsedTimeStart")), read(w!("LastUsedTimeStop")))
}

/// Leaves `window` out of screenshots, recordings and shared screens (`hide`), or lets it show in them again: Windows'
/// own display affinity, which the compositor honours for every way of capturing the screen.
pub fn hide_from_capture(window: HWND, hide: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };
    unsafe {
        let _ = SetWindowDisplayAffinity(
            window,
            if hide {
                WDA_EXCLUDEFROMCAPTURE
            } else {
                WDA_NONE
            },
        );
    }
}

impl super::App {
    /// Settings' "Hide Isle from screen captures", on the island and its copies on other displays.
    pub(super) fn capture_settings(&mut self) {
        let hide = self.settings.hide_from_capture;
        hide_from_capture(self.island.hwnd, hide);
        for copy in &self.copies {
            hide_from_capture(copy.island.hwnd, hide);
        }
    }
}
