// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The island on every display (Settings → Island → Display → All displays, GNOME's mirror.js): each display has a
//! copy of the island, its closed island and its alerts as the island shows them; the copy on the island's own
//! display stays hidden. Only the island itself opens: pointing at a copy brings the island there, in the copy's
//! place, and once it closes it goes back to the display in use. A copy hides under a full-screen app on its own
//! display, as the island does on its.
//!
//! Each copy is an island of its own (`Island`, never opened) in a window of its own class (so the setup and a
//! second start, which look for the island's window by its class, never find a copy), kept in step with the
//! island after each message (`Island::follow`).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromWindow, ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, IDC_ARROW, LoadCursorW,
    PostMessageW, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, w};

use super::island::Island;
use super::{App, now, twelve_hour, with_app};
use crate::layout::State;
use crate::settings::Monitor;

/// A copy of the island on one display: its window's island, and whether a full-screen app covers that display.
pub struct Copy {
    pub monitor: HMONITOR,
    pub island: Island,
    covered: bool,
}

impl Drop for Copy {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.island.hwnd);
        }
    }
}

impl App {
    /// A copy on each display while Settings asks for every display and there is more than one; none otherwise.
    /// Each placed afresh (a display's place or scale changed, the look or shape): called with `replace`.
    pub(super) fn follow_copies(&mut self) {
        let wanted = if self.settings.island_monitor == Monitor::All {
            monitors()
        } else {
            Vec::new()
        };
        let wanted = if wanted.len() > 1 { wanted } else { Vec::new() };
        self.copies.retain(|copy| wanted.contains(&copy.monitor));
        for monitor in wanted {
            if self.copies.iter().any(|copy| copy.monitor == monitor) {
                continue;
            }
            let Some(hwnd) = (unsafe { window() }) else {
                continue;
            };
            let twelve = twelve_hour(&self.settings);
            match Island::new(hwnd, &self.graphics, &self.settings, now(), twelve) {
                Ok(mut island) => {
                    island.monitor = Some(monitor);
                    // Hidden until it is known to show (`sync_copies`).
                    island.hidden = true;
                    self.copies.push(Copy {
                        monitor,
                        island,
                        covered: false,
                    });
                }
                Err(_) => unsafe {
                    let _ = DestroyWindow(hwnd);
                },
            }
        }
        for copy in &mut self.copies {
            super::privacy::hide_from_capture(copy.island.hwnd, self.settings.hide_from_capture);
            let _ = copy.island.place(&self.graphics, &self.settings);
            copy.island
                .go(&self.graphics, copy.island.state, &self.settings);
        }
        self.copies_fullscreen();
        self.sync_copies();
    }

    /// Whether a full-screen app covers each copy's display (asked as the island asks for its own).
    pub(super) fn copies_fullscreen(&mut self) {
        for copy in &mut self.copies {
            copy.covered =
                self.settings.hide_in_fullscreen && self.fullscreen.over(copy.island.hwnd);
        }
    }

    /// Each copy shown where the island isn't (and no full-screen app is), showing what the island shows closed.
    pub(super) fn sync_copies(&mut self) {
        if self.copies.is_empty() {
            return;
        }
        // Brought to a copy's display and closed again with the pointer away: back to the display in use.
        if self.pointed && self.island.state == State::Closed && !self.pointer_on_island() {
            self.follow_monitor();
        }
        // The island's own display (its copy stays hidden there, also while a full-screen app hides the island: the
        // others still show).
        let here = unsafe { MonitorFromWindow(self.island.hwnd, MONITOR_DEFAULTTONEAREST) };
        for copy in &mut self.copies {
            let hide = copy.monitor == here || copy.covered;
            if hide != copy.island.hidden {
                copy.island.hidden = hide;
                unsafe {
                    let _ = ShowWindow(
                        copy.island.hwnd,
                        if hide { SW_HIDE } else { SW_SHOWNOACTIVATE },
                    );
                }
            }
            if !hide {
                copy.island.animations = self.island.animations;
                copy.island
                    .follow(&self.graphics, &self.island, &self.settings);
            }
        }
    }

    /// Whether a shown copy still moves (an alert coming or going, a sign fading in): drawn each frame meanwhile.
    pub(super) fn copies_moving(&self) -> bool {
        self.copies
            .iter()
            .any(|copy| !copy.island.hidden && copy.island.moving())
    }

    /// A frame for each shown copy that moves.
    pub(super) fn frame_copies(&mut self) {
        for copy in &mut self.copies {
            if !copy.island.hidden && copy.island.moving() {
                let _ = copy.island.frame(&self.graphics);
            }
        }
    }

    /// The island's seconds ticked (the timer's time, a song's): shown copies drawn again too.
    pub(super) fn tick_copies(&mut self) {
        for copy in &mut self.copies {
            if !copy.island.hidden && !copy.island.moving() {
                let _ = copy.island.draw(&self.graphics);
            }
        }
    }

    /// A message to a copy's window: the pointer on it, or a press, brings the island there (`_useMirror`).
    fn copy_message(&mut self, hwnd: HWND, message: u32) -> Option<LRESULT> {
        if message != WM_MOUSEMOVE && message != WM_LBUTTONDOWN {
            return None;
        }
        let monitor = self
            .copies
            .iter()
            .find(|copy| copy.island.hwnd == hwnd && !copy.island.hidden)?
            .monitor;
        // Open (or the assistant) on another display: it comes once closed.
        if matches!(self.island.state, State::Open | State::Voice) {
            return Some(LRESULT(0));
        }
        self.island.monitor = Some(monitor);
        // There until it has been used and closed again (`follow_monitor`).
        self.pointed = true;
        self.replace();
        if message == WM_LBUTTONDOWN {
            self.open();
        } else {
            // Under the pointer now, where the copy was: the island hears it there, as a pointer come onto it.
            let mut at = POINT::default();
            unsafe {
                if GetCursorPos(&mut at).is_ok() {
                    let _ = ScreenToClient(self.island.hwnd, &mut at);
                    let packed = ((at.y as u32 & 0xFFFF) << 16) | (at.x as u32 & 0xFFFF);
                    let _ = PostMessageW(
                        Some(self.island.hwnd),
                        WM_MOUSEMOVE,
                        WPARAM(0),
                        LPARAM(packed as isize),
                    );
                }
            }
        }
        Some(LRESULT(0))
    }
}

/// The displays, as Windows lists them.
fn monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<HMONITOR>) };
        list.push(monitor);
        BOOL(1)
    }
    let mut list: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut list as isize));
    }
    list
}

/// A copy's window: as the island's (no frame, on top, never taking the keyboard, out of the taskbar and Alt+Tab,
/// drawn only by the compositor), of a class of its own.
unsafe fn window() -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = w!("IsleIslandCopy");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(copy_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class,
            w!("Isle"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()
    }
}

unsafe extern "system" fn copy_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = with_app(|app| {
        let handled = app.copy_message(hwnd, message);
        app.sync_copies();
        handled
    })
    .flatten();
    match handled {
        Some(result) => result,
        None => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}
