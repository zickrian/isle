// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Hybrid virtual desktop layer for Windows 10/11.
//!
//! Combines ONLY:
//! - Documented public `IVirtualDesktopManager` COM interface (`CLSID_VirtualDesktopManager`)
//! - Native Win32 `SendInput` using built-in Windows shortcuts (`Win+Ctrl+D`, `Win+Ctrl+Right`, `Win+Ctrl+Left`)
//! - Observable window cloaking/desktop-membership checks for transition verification
//!
//! Strictly avoids undocumented `IVirtualDesktopManagerInternal` COM interfaces, AutoHotkey,
//! PowerShell subprocesses, and permanent keyboard hooks. Never closes virtual desktops on failure.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_ACCESSDENIED, ERROR_SUCCESS, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LWIN, VK_MENU,
    VK_RCONTROL, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, IsWindowVisible};
use windows::core::{BOOL, GUID, HSTRING};

use crate::win::apps as identity;
use crate::workspace::{DesktopShortcut, TransitionOutcome, parse_guid_parts};

/// Maximum wait for the user to release held modifier keys before synthetic input.
const MODIFIER_WAIT: Duration = Duration::from_millis(800);
/// Maximum bounded wait for Windows to complete a desktop transition after a shortcut.
const TRANSITION_TIMEOUT: Duration = Duration::from_millis(1600);
const TRANSITION_POLL: Duration = Duration::from_millis(100);
/// Small settling gap between consecutive synthetic events in a shortcut chord.
const KEY_SETTLE: Duration = Duration::from_millis(20);

/// Honest outcome of moving a window via `IVirtualDesktopManager`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopOutcome {
    Moved,
    AlreadyThere,
    Denied(&'static str),
    Unsupported(&'static str),
    InvalidId,
}

/// Observable anchor snapshot taken immediately before a desktop transition.
#[derive(Debug, Clone, Default)]
pub struct DesktopSnapshot {
    /// Visible, non-cloaked top-level window handles on the active desktop.
    pub anchors: Vec<isize>,
    /// Observed desktop GUID from any anchor window, if Windows reported one.
    pub desktop_guid: Option<String>,
}

/// RAII guard guaranteeing every pressed synthetic key is released in LIFO order.
struct ModifierGuard {
    held: Vec<u16>,
}

impl ModifierGuard {
    fn new() -> Self {
        Self { held: Vec::new() }
    }

    fn press(&mut self, vk: u16) -> Result<(), String> {
        send_single_key(vk, false)?;
        self.held.push(vk);
        Ok(())
    }

    fn release(&mut self, vk: u16) -> Result<(), String> {
        let res = send_single_key(vk, true);
        if let Some(pos) = self.held.iter().rposition(|&k| k == vk) {
            self.held.remove(pos);
        }
        res
    }
}

impl Drop for ModifierGuard {
    fn drop(&mut self) {
        while let Some(vk) = self.held.pop() {
            let _ = send_single_key(vk, true);
        }
    }
}

fn send_single_key(vk: u16, up: bool) -> Result<(), String> {
    let flags = if up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let sent = unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    if sent != 1 {
        return Err("Windows ignored synthetic keyboard input (SendInput)".into());
    }
    Ok(())
}

/// Checks whether the user is currently holding any modifier key.
fn any_modifier_held() -> bool {
    let keys = [
        VK_LWIN.0,
        VK_RWIN.0,
        VK_CONTROL.0,
        VK_LCONTROL.0,
        VK_RCONTROL.0,
        VK_SHIFT.0,
        VK_MENU.0,
    ];
    keys.iter()
        .any(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0)
}

/// Waits briefly for user-held modifiers to be released before injecting a desktop shortcut.
fn wait_modifiers_free(cancel: &AtomicBool) -> Result<(), String> {
    let deadline = Instant::now() + MODIFIER_WAIT;
    while any_modifier_held() {
        if cancel.load(Ordering::Acquire) {
            return Err("Cancelled while waiting for modifier keys".into());
        }
        if Instant::now() >= deadline {
            return Err("Skipped shortcut while modifier keys were held".into());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    Ok(())
}

/// Sends a Windows virtual desktop shortcut via native `SendInput` with guaranteed key-up release.
pub fn send_shortcut(shortcut: DesktopShortcut, cancel: &AtomicBool) -> Result<(), String> {
    wait_modifiers_free(cancel)?;
    let mut guard = ModifierGuard::new();
    for step in shortcut.key_sequence() {
        if step.up {
            guard.release(step.vk)?;
        } else {
            guard.press(step.vk)?;
            std::thread::sleep(KEY_SETTLE);
        }
    }
    Ok(())
}

pub(super) fn with_manager<T>(
    work: impl FnOnce(&IVirtualDesktopManager) -> Option<T>,
) -> Option<T> {
    let init =
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok() };
    let out = unsafe {
        CoCreateInstance::<_, IVirtualDesktopManager>(
            &VirtualDesktopManager,
            None,
            CLSCTX_INPROC_SERVER,
        )
        .ok()
        .and_then(|mgr| work(&mgr))
    };
    if init {
        unsafe { CoUninitialize() };
    }
    out
}

pub fn is_on_current(hwnd: HWND) -> Option<bool> {
    with_manager(|mgr| {
        unsafe { mgr.IsWindowOnCurrentVirtualDesktop(hwnd).ok() }.map(|b| b.as_bool())
    })
}

pub fn desktop_id(hwnd: HWND) -> Option<String> {
    with_manager(|mgr| {
        let guid = unsafe { mgr.GetWindowDesktopId(hwnd).ok()? };
        Some(format_guid(&guid))
    })
}

const DESKTOPS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";

/// Explorer's optional, read-only desktop metadata. The public COM API provides window membership,
/// but has no methods to enumerate empty desktops, read names or determine their sequence.
pub(super) fn desktop_order() -> Vec<String> {
    registry_ids("VirtualDesktopIDs")
}

pub(super) fn current_id() -> Option<String> {
    let mut ids = registry_ids("CurrentVirtualDesktop");
    (ids.len() == 1).then(|| ids.remove(0))
}

pub(super) fn desktop_name(id: &str) -> Option<String> {
    super::desk::reg::text(
        super::desk::reg::USER,
        &format!(r"{DESKTOPS}\Desktops\{id}"),
        "Name",
    )
    .filter(|name| !name.trim().is_empty())
}

fn registry_ids(name: &str) -> Vec<String> {
    let mut bytes = [0u8; 16 * 256];
    let mut size = bytes.len() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(DESKTOPS),
            &HSTRING::from(name),
            RRF_RT_REG_BINARY,
            None,
            Some(bytes.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result != ERROR_SUCCESS {
        return Vec::new();
    }
    decode_desktop_ids(&bytes[..size as usize])
}

fn decode_desktop_ids(bytes: &[u8]) -> Vec<String> {
    let (chunks, remainder) = bytes.as_chunks::<16>();
    if !remainder.is_empty() {
        return Vec::new();
    }
    let mut ids = Vec::new();
    for chunk in chunks {
        let guid = GUID::from_values(
            u32::from_le_bytes(chunk[..4].try_into().unwrap()),
            u16::from_le_bytes(chunk[4..6].try_into().unwrap()),
            u16::from_le_bytes(chunk[6..8].try_into().unwrap()),
            chunk[8..].try_into().unwrap(),
        );
        if guid == GUID::zeroed() {
            return Vec::new();
        }
        let id = format_guid(&guid);
        if ids.contains(&id) {
            return Vec::new();
        }
        ids.push(id);
    }
    ids
}

/// Select an existing desktop by stepping through Explorer's verified current order.
pub(super) fn select_desktop(id: &str, cancel: &AtomicBool) -> bool {
    let order = desktop_order();
    let Some(mut current) = current_id() else {
        return false;
    };
    let Some(from) = order.iter().position(|item| item == &current) else {
        return false;
    };
    let Some(to) = order.iter().position(|item| item.eq_ignore_ascii_case(id)) else {
        return false;
    };
    for (next, key) in if from < to {
        (from + 1..=to)
            .map(|i| (i, DesktopShortcut::SwitchRight))
            .collect::<Vec<_>>()
    } else {
        (to..from)
            .rev()
            .map(|i| (i, DesktopShortcut::SwitchLeft))
            .collect()
    } {
        if desktop_order() != order
            || current_id().as_ref() != Some(&current)
            || send_shortcut(key, cancel).is_err()
        {
            return false;
        }
        if !await_desktop(cancel, |active| active == order[next]) {
            return false;
        }
        current.clone_from(&order[next]);
    }
    current.eq_ignore_ascii_case(id)
}

pub(super) fn create_desktop(cancel: &AtomicBool) -> bool {
    let before = desktop_order();
    if before.is_empty() || send_shortcut(DesktopShortcut::CreateNew, cancel).is_err() {
        return false;
    }
    await_desktop(cancel, |active| !before.iter().any(|old| old == active))
}

fn await_desktop(cancel: &AtomicBool, wanted: impl Fn(&str) -> bool) -> bool {
    let deadline = Instant::now() + TRANSITION_TIMEOUT;
    while !cancel.load(Ordering::Acquire) && Instant::now() < deadline {
        if current_id().as_deref().is_some_and(&wanted) {
            return true;
        }
        std::thread::sleep(TRANSITION_POLL);
    }
    false
}

/// Captures visible, non-cloaked top-level anchor windows on the currently active virtual desktop.
pub fn capture_snapshot() -> DesktopSnapshot {
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let anchors = unsafe { &mut *(lparam.0 as *mut Vec<isize>) };
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() || identity::is_shell_window(hwnd) {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        let _ = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            )
        };
        if cloaked == 0 {
            anchors.push(hwnd.0 as isize);
        }
        BOOL(1)
    }
    let mut anchors = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM((&raw mut anchors) as isize));
    }
    let desktop_guid = anchors
        .iter()
        .take(8)
        .find_map(|&raw| desktop_id(HWND(raw as *mut _)));
    DesktopSnapshot {
        anchors,
        desktop_guid,
    }
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let _ = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    cloaked != 0
}

/// Sends `shortcut` and verifies whether the active virtual desktop visibly changed.
///
/// - When `target_anchor` is supplied, success is verified when that anchor becomes active.
/// - Otherwise success is verified when previously visible anchor windows leave the active desktop
///   (become cloaked or report `IsWindowOnCurrentVirtualDesktop == false`).
pub fn transition_and_verify(
    shortcut: DesktopShortcut,
    before: &DesktopSnapshot,
    target_anchor: Option<&DesktopSnapshot>,
    cancel: &AtomicBool,
) -> TransitionOutcome {
    if let Err(err) = send_shortcut(shortcut, cancel) {
        return TransitionOutcome::Failed(err);
    }
    let has_prev_anchors = !before.anchors.is_empty();
    let has_target_anchors = target_anchor.is_some_and(|t| !t.anchors.is_empty());
    if !has_prev_anchors && !has_target_anchors {
        // Empty starting desktop: give Windows a brief settle window, then report uncertainty honestly.
        std::thread::sleep(Duration::from_millis(350));
        return TransitionOutcome::Uncertain(
            "No anchor windows available to verify desktop transition".into(),
        );
    }
    let deadline = Instant::now() + TRANSITION_TIMEOUT;
    while Instant::now() < deadline {
        if cancel.load(Ordering::Acquire) {
            return TransitionOutcome::Failed("Cancelled during desktop transition".into());
        }
        std::thread::sleep(TRANSITION_POLL);
        if let Some(target) = target_anchor
            && !target.anchors.is_empty()
        {
            let back = target.anchors.iter().take(6).any(|&raw| {
                let hwnd = HWND(raw as *mut _);
                !is_cloaked(hwnd) || is_on_current(hwnd) == Some(true)
            });
            let guid_matched = target
                .desktop_guid
                .as_deref()
                .is_some_and(|want| capture_snapshot().desktop_guid.as_deref() == Some(want));
            if back || guid_matched {
                return TransitionOutcome::Verified;
            }
        } else if has_prev_anchors {
            let left_prev = before.anchors.iter().take(8).any(|&raw| {
                let hwnd = HWND(raw as *mut _);
                is_cloaked(hwnd) || is_on_current(hwnd) == Some(false)
            });
            let guid_changed = before.desktop_guid.as_deref().is_some_and(|old| {
                capture_snapshot()
                    .desktop_guid
                    .as_deref()
                    .is_some_and(|now| now != old)
            });
            if left_prev || guid_changed {
                return TransitionOutcome::Verified;
            }
        }
    }
    TransitionOutcome::Uncertain(
        "Desktop shortcut was sent, but transition could not be verified".into(),
    )
}

/// Attempts to move `hwnd` to the existing virtual desktop identified by `guid_text`.
pub fn move_to_desktop(hwnd: HWND, guid_text: &str) -> DesktopOutcome {
    let Some(guid) = parse_guid(guid_text) else {
        return DesktopOutcome::InvalidId;
    };
    let Some(result) = with_manager(|mgr| {
        if let Ok(current) = unsafe { mgr.GetWindowDesktopId(hwnd) }
            && current == guid
        {
            return Some(DesktopOutcome::AlreadyThere);
        }
        match unsafe { mgr.MoveWindowToDesktop(hwnd, &guid) } {
            Ok(()) => Some(DesktopOutcome::Moved),
            Err(err) if err.code() == E_ACCESSDENIED => Some(DesktopOutcome::Denied(
                "Windows only allows moving owned windows across virtual desktops",
            )),
            Err(_) => Some(DesktopOutcome::Unsupported(
                "Saved virtual desktop is unavailable or Windows declined the move",
            )),
        }
    }) else {
        return DesktopOutcome::Unsupported(
            "Virtual desktop manager is unavailable on this Windows session",
        );
    };
    result
}

fn parse_guid(text: &str) -> Option<GUID> {
    let b = parse_guid_parts(text)?;
    let data1 = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    let data2 = u16::from_be_bytes([b[4], b[5]]);
    let data3 = u16::from_be_bytes([b[6], b[7]]);
    let data4 = [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]];
    Some(GUID::from_values(data1, data2, data3, data4))
}

pub(super) fn format_guid(g: &GUID) -> String {
    format!(
        "{{{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}}}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7],
    )
}

#[cfg(test)]
mod tests {
    use super::decode_desktop_ids;

    #[test]
    fn desktop_metadata_keeps_shell_order_and_windows_guid_byte_order() {
        let a = [
            0x78, 0x56, 0x34, 0x12, 0xbc, 0x9a, 0xf0, 0xde, 1, 2, 3, 4, 5, 6, 7, 8,
        ];
        let b = [8; 16];
        assert_eq!(
            decode_desktop_ids(&[a, b].concat()),
            [
                "{12345678-9abc-def0-0102-030405060708}",
                "{08080808-0808-0808-0808-080808080808}",
            ]
        );
        assert!(decode_desktop_ids(&[a, a].concat()).is_empty());
        assert!(decode_desktop_ids(&a[..15]).is_empty());
    }
}
