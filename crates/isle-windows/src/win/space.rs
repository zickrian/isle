// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH, InvalidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    ABE_TOP, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE,
    ABN_POSCHANGED, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, GWLP_USERDATA, GetWindowLongPtrW,
    GetWindowRect, HWND_TOP, LWA_ALPHA, MoveWindow, RegisterClassExW, SW_HIDE, SW_SHOWNA,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_APP, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

/// What Windows tells the strip's window when the toolbars along an edge change (another came or went).
const CALLBACK: u32 = WM_APP + 0x51;

/// The strip, while it is kept: its window (hidden, Windows' handle on it), the display's rectangle and its height
/// in pixels; and its shade, 0 (see-through) to 100 (black).
pub struct Space {
    hwnd: Option<HWND>,
    kept: Option<(RECT, i32)>,
    shade: u8,
    /// Whether what a run of Isle that was ended (not quit) left kept has been let go.
    swept: bool,
}

impl Space {
    pub fn new() -> Self {
        Self {
            hwnd: None,
            kept: None,
            shade: 0,
            swept: false,
        }
    }

    /// Shaded `shade` (0 see-through to 100 black), now if it is there, else as it is made.
    pub fn shade(&mut self, shade: u8) {
        if shade == self.shade {
            return;
        }
        self.shade = shade;
        if let Some(hwnd) = self.hwnd {
            set_alpha(hwnd, shade);
        }
    }

    /// Kept at the top of `display`, `height` pixels tall; or let go (`None`).
    pub fn set(&mut self, want: Option<(RECT, i32)>) {
        if want.is_none() && !self.swept {
            self.sweep();
        }
        self.swept = true;
        if want == self.kept {
            return;
        }
        match want {
            None => self.remove(),
            Some((display, height)) => {
                let Some(hwnd) = self.window() else {
                    return;
                };
                if self.kept.is_none() {
                    let mut data = data(hwnd);
                    data.uCallbackMessage = CALLBACK;
                    if unsafe { SHAppBarMessage(ABM_NEW, &mut data) } == 0 {
                        return;
                    }
                }
                self.kept = Some((display, height));
                place(hwnd, display, height);
                // Shown (Windows keeps no room for a hidden toolbar), and nothing of it seen or in the way.
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
            }
        }
    }

    /// Where the strip begins while it is kept at the top of `display`: below what other apps keep there.
    pub fn top(&self, display: RECT) -> Option<i32> {
        let (hwnd, (kept, _)) = (self.hwnd?, self.kept?);
        let mut rect = RECT::default();
        (kept == display && unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok()).then_some(rect.top)
    }

    /// The strip's window and where it is on the screen, while it is kept: what shows in it is laid over it.
    pub fn strip(&self) -> Option<(HWND, RECT)> {
        let hwnd = self.hwnd.filter(|_| self.kept.is_some())?;
        let mut rect = RECT::default();
        unsafe { GetWindowRect(hwnd, &mut rect) }
            .is_ok()
            .then_some((hwnd, rect))
    }

    /// Over the other windows that are not always on top (the desktop come over it), not taking the keyboard.
    pub fn raise(&self) {
        if let (Some(hwnd), Some(_)) = (self.hwnd, self.kept) {
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        }
    }

    /// Explorer started again (its toolbars forgotten): kept again where it was.
    pub fn again(&mut self) {
        let kept = self.kept.take();
        self.set(kept);
    }

    /// Lets go of the room a run of Isle that was ended (by Task Manager, a crash, an update) left kept: Windows
    /// keeps it for a window that is gone until a toolbar is next placed, so one is, with no height, and taken away.
    /// Asking for the strip does the same, so this is only for a start without it.
    fn sweep(&mut self) {
        let Some(hwnd) = self.window() else {
            return;
        };
        let mut data = data(hwnd);
        unsafe {
            if SHAppBarMessage(ABM_NEW, &mut data) != 0 {
                SHAppBarMessage(ABM_SETPOS, &mut data);
                SHAppBarMessage(ABM_REMOVE, &mut data);
            }
        }
    }

    fn remove(&mut self) {
        if let (Some(hwnd), Some(_)) = (self.hwnd, self.kept.take()) {
            let mut data = data(hwnd);
            unsafe {
                SHAppBarMessage(ABM_REMOVE, &mut data);
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    /// Its window, made once: a tool window (out of the taskbar and Alt+Tab), black at its shade's alpha (none,
    /// wholly see-through, at first), clicks going through it whatever its shade, never taking the keyboard.
    fn window(&mut self) -> Option<HWND> {
        if self.hwnd.is_none() {
            unsafe {
                let instance = GetModuleHandleW(None).ok()?;
                let class = w!("IsleSpace");
                let wc = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(space_proc),
                    hInstance: instance.into(),
                    lpszClassName: class,
                    hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                    ..Default::default()
                };
                RegisterClassExW(&wc);
                self.hwnd = CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                    class,
                    w!("Isle"),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    Some(instance.into()),
                    None,
                )
                .ok();
                if let Some(hwnd) = self.hwnd {
                    set_alpha(hwnd, self.shade);
                }
            }
        }
        self.hwnd
    }
}

impl Drop for Space {
    fn drop(&mut self) {
        self.remove();
        if let Some(hwnd) = self.hwnd.take() {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

/// Puts the taskbar back as it was before a test build's dock (it came before 1.9.0 and went before its release),
/// if a run of one was ended while its dock was on: Windows keeps the taskbar hidden, and set to hide until pointed
/// at, after the app that asked is gone. That build wrote what the taskbar was in this note first; nothing to do
/// without it. Kept only for the computers that ran such a build, until no Isle older than 1.9.0 is about.
pub fn restore_taskbar() {
    let note = super::paths::local().join("taskbar-before-dock");
    let Ok(was) = std::fs::read_to_string(&note) else {
        return;
    };
    // Explorer not up yet (just after login): tried again when its taskbar comes.
    let Ok(tray) = (unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }) else {
        return;
    };
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: tray,
        ..Default::default()
    };
    unsafe {
        let _ = ShowWindow(tray, SW_SHOWNA);
        let state = SHAppBarMessage(ABM_GETSTATE, &mut data) as u32;
        let wanted = if was.trim() == "hidden" {
            state | ABS_AUTOHIDE
        } else {
            state & !ABS_AUTOHIDE
        };
        if wanted != state {
            data.lParam = LPARAM(wanted as isize);
            SHAppBarMessage(ABM_SETSTATE, &mut data);
        }
    }
    let _ = std::fs::remove_file(&note);
}

/// The strip's window `shade` (0 to 100) black, painted again at it.
fn set_alpha(hwnd: HWND, shade: u8) {
    let alpha = (u32::from(shade.min(100)) * 255 / 100) as u8;
    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uEdge: ABE_TOP,
        ..Default::default()
    }
}

/// Asks Windows for the strip at the top of `display` and takes what it gives (below a toolbar there already).
fn place(hwnd: HWND, display: RECT, height: i32) {
    let mut data = data(hwnd);
    data.rc = RECT {
        bottom: display.top + height,
        ..display
    };
    unsafe {
        SHAppBarMessage(ABM_QUERYPOS, &mut data);
        data.rc.bottom = data.rc.top + height;
        SHAppBarMessage(ABM_SETPOS, &mut data);
        let rc = data.rc;
        let _ = MoveWindow(
            hwnd,
            rc.left,
            rc.top,
            rc.right - rc.left,
            rc.bottom - rc.top,
            true,
        );
        // Where it is, for Windows asking again (its edge changed).
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, pack(display, height));
    }
}

/// The display's left and top and the strip's width and height, in one number (each fits 16 bits).
fn pack(display: RECT, height: i32) -> isize {
    let width = display.right - display.left;
    let parts = [display.left, display.top, width, height].map(|v| (v as i16 as u16) as u64);
    (parts[0] | parts[1] << 16 | parts[2] << 32 | parts[3] << 48) as isize
}

fn unpack(packed: isize) -> (RECT, i32) {
    let packed = packed as u64;
    let part = |i: u32| ((packed >> (16 * i)) & 0xFFFF) as u16 as i16 as i32;
    let (left, top, width, height) = (part(0), part(1), part(2), part(3));
    (
        RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        },
        height,
    )
}

unsafe extern "system" fn space_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Another toolbar along an edge came, went or moved: the strip asked for again.
    if message == CALLBACK && wparam.0 as u32 == ABN_POSCHANGED {
        let packed = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
        if packed != 0 {
            let (display, height) = unpack(packed);
            place(hwnd, display, height);
            // What shows in the strip moves with it.
            super::with_app(|app| app.bar_follow());
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_packs_and_unpacks() {
        for display in [
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            RECT {
                left: -2560,
                top: -300,
                right: 0,
                bottom: 1140,
            },
        ] {
            let (back, height) = unpack(pack(display, 34));
            assert_eq!(height, 34);
            assert_eq!(
                (back.left, back.top, back.right),
                (display.left, display.top, display.right)
            );
            assert_eq!(back.bottom, display.top + 34);
        }
    }
}
