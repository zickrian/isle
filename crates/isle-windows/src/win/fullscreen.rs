// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Whether an app or a game is full screen on the island's display: then the island goes, so nothing of Isle is
//! ever over a game or a video. Asked of Windows itself, never by looking inside other programs: Isle registers as
//! an app bar only to hear Windows say "full screen" (it reserves no room), and hears which window comes to the
//! front from outside it (no hook in any other process, no DLL anywhere: nothing an anti-cheat minds).

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Shell::{
    ABM_NEW, ABM_REMOVE, APPBARDATA, QUERY_USER_NOTIFICATION_STATE, QUNS_BUSY,
    QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHAppBarMessage,
    SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_FOREGROUND, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, IsZoomed, PostMessageW, WINEVENT_OUTOFCONTEXT, WS_CAPTION, WS_THICKFRAME,
};

/// What Windows sends the island's window: app-bar news (full screen on or off) and a window come to the front.
pub const APPBAR_MESSAGE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;
pub const FOREGROUND_MESSAGE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 3;

/// A window in front moved or changed size (auto-hide's "windows": one may now reach the top of the screen).
pub const MOVED_MESSAGE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 14;

pub struct Fullscreen {
    hwnd: HWND,
    hook: HWINEVENTHOOK,
    /// Following the window in front as it moves, only while auto-hide asks for it.
    moves: Option<HWINEVENTHOOK>,
}

/// The island's window, for the foreground hook's callback (it is called on this thread, with no context).
static mut ISLAND: HWND = HWND(std::ptr::null_mut());

impl Fullscreen {
    pub fn new(hwnd: HWND) -> Self {
        register(hwnd);
        unsafe {
            ISLAND = hwnd;
        }
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(foreground_changed),
                0,
                0,
                // Isle's own windows too (Settings, the tray's menu): the Apps page stops timing while one is in
                // front, as it never times Isle itself.
                WINEVENT_OUTOFCONTEXT,
            )
        };
        Self {
            hwnd,
            hook,
            moves: None,
        }
    }

    /// Explorer started again: its app bars are new and empty, so Isle registers again to keep hearing it.
    pub fn again(&self) {
        unregister(self.hwnd);
        register(self.hwnd);
    }

    /// Follows the window in front as it moves or is maximized (`on`), or stops: Windows tells every window's
    /// moves, so only while auto-hide's "windows" needs them, or a full-screen app hides the island.
    pub fn follow_moves(&mut self, on: bool) {
        match (on, self.moves) {
            (true, None) => {
                let hook = unsafe {
                    SetWinEventHook(
                        windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_LOCATIONCHANGE,
                        windows::Win32::UI::WindowsAndMessaging::EVENT_OBJECT_LOCATIONCHANGE,
                        None,
                        Some(window_moved),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT
                            | windows::Win32::UI::WindowsAndMessaging::WINEVENT_SKIPOWNPROCESS,
                    )
                };
                if !hook.is_invalid() {
                    self.moves = Some(hook);
                }
            }
            (false, Some(hook)) => {
                unsafe {
                    let _ = UnhookWinEvent(hook);
                }
                self.moves = None;
            }
            _ => {}
        }
    }

    /// Whether the window in front reaches the top of the island's display under it (maximized, snapped, or moved
    /// up there), as GNOME's auto-hide "windows" asks; never a full-screen one (it hides the island anyway), the
    /// desktop, the taskbar, or Isle's own.
    pub fn reaches_top(&self, left: i32, right: i32) -> bool {
        let front = unsafe { GetForegroundWindow() };
        if front.0.is_null() || front == self.hwnd || is_desktop(front) || self.now() {
            return false;
        }
        let mut process = 0u32;
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                front,
                Some(&raw mut process),
            );
        }
        if process == std::process::id()
            || unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(front) }.as_bool()
        {
            return false;
        }
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(front, &mut rect) }.is_err() {
            return false;
        }
        let monitor = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
        let work = info.rcWork;
        // Its top within a few pixels of the work area's (a maximized window's frame overhangs it), across the
        // island's span.
        rect.top <= work.top + 8 && rect.left < right && rect.right > left && rect.bottom > work.top
    }

    /// Whether what is full screen has the display to itself (a game in exclusive full screen, a presentation):
    /// nothing of Isle's may then be on it at all, not even a strip waiting for the pointer, which Windows would
    /// have to draw over the game.
    pub fn exclusive(&self) -> bool {
        let state = unsafe { SHQueryUserNotificationState() };
        super::island::frames::event(&format!("Windows' notification state {state:?}"));
        state.is_ok_and(|s| matches!(s, QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE))
    }

    /// Whether something is full screen on the display of `window` (the island's) just now.
    pub fn now(&self) -> bool {
        self.over(self.hwnd)
    }

    /// Whether an app or a game is full screen on the display `window` is on (a copy of the island's, with the
    /// island on every display).
    pub fn over(&self, window: HWND) -> bool {
        // Windows' own word first: a presentation, for every display.
        let mut state = QUERY_USER_NOTIFICATION_STATE::default();
        let known = unsafe { SHQueryUserNotificationState() }
            .map(|s| state = s)
            .is_ok();
        if known && state == QUNS_PRESENTATION_MODE {
            return true;
        }
        let front = unsafe { GetForegroundWindow() };
        if front.0.is_null() || front == self.hwnd || front == window || is_desktop(front) {
            return false;
        }
        let display = display_rect(unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) });
        let on_display =
            display_rect(unsafe { MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST) }) == display;
        // A game in exclusive full screen, or Windows' "busy" (an app full screen): Windows says so for the whole
        // computer, so only when the window in front is on the island's display (a video full screen on another
        // display leaves the island where it is).
        if known && matches!(state, QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_BUSY) && on_display {
            return true;
        }
        // A maximised window with its frame covers the whole display too where the taskbar hides itself (its
        // unseen edges reach past it), and is no full screen: a borderless game or F11 has no frame to size by.
        let framed = unsafe {
            let style = GetWindowLongPtrW(front, GWL_STYLE) as u32;
            IsZoomed(front).as_bool() && style & (WS_CAPTION.0 | WS_THICKFRAME.0) != 0
        };
        if framed {
            return false;
        }
        // Then a window covering the island's whole display: a borderless game, a video in full screen, F11.
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(front, &mut rect) }.is_err() {
            return false;
        }
        on_display
            && rect.left <= display.left
            && rect.top <= display.top
            && rect.right >= display.right
            && rect.bottom >= display.bottom
    }
}

impl Drop for Fullscreen {
    fn drop(&mut self) {
        unregister(self.hwnd);
        unsafe {
            let _ = UnhookWinEvent(self.hook);
            if let Some(moves) = self.moves {
                let _ = UnhookWinEvent(moves);
            }
        }
    }
}

/// The island as an app bar (it reserves no room), only to hear Windows say "full screen".
fn register(hwnd: HWND) {
    let mut bar = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: APPBAR_MESSAGE,
        ..Default::default()
    };
    unsafe {
        SHAppBarMessage(ABM_NEW, &mut bar);
    }
}

fn unregister(hwnd: HWND) {
    let mut bar = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        ..Default::default()
    };
    unsafe {
        SHAppBarMessage(ABM_REMOVE, &mut bar);
    }
}

/// A display's whole area.
fn display_rect(monitor: HMONITOR) -> RECT {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
    info.rcMonitor
}

/// The desktop and the taskbar cover the display too, but are not full screen.
fn is_desktop(window: HWND) -> bool {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    let name = String::from_utf16_lossy(&name[..length.min(name.len())]);
    matches!(
        name.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

/// A window came to the front: the island looks again, on its own thread's turn.
unsafe extern "system" fn foreground_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    unsafe {
        let _ = PostMessageW(
            Some(ISLAND),
            FOREGROUND_MESSAGE,
            Default::default(),
            LPARAM(0),
        );
    }
}

/// A window moved: told only of the one in front itself (not its parts, nor the pointer, which Windows also tells).
unsafe extern "system" fn window_moved(
    _hook: HWINEVENTHOOK,
    _event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    // OBJID_WINDOW and CHILDID_SELF: the window itself.
    if object != 0 || child != 0 {
        return;
    }
    unsafe {
        if window != GetForegroundWindow() {
            return;
        }
        let _ = PostMessageW(Some(ISLAND), MOVED_MESSAGE, Default::default(), LPARAM(0));
    }
}
