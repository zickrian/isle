// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
use windows::Win32::UI::Controls::LoadIconWithScaleDown;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, HICON, HMENU, LoadIconW,
    MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, PostMessageW, SetForegroundWindow,
    TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_APP,
    WM_NULL,
};
use windows::core::{PCWSTR, w};

use crate::settings::{Look, Settings, Shape};

/// What the icon sends the island's window: a click, a right-click.
pub const TRAY_MESSAGE: u32 = WM_APP + 2;
const ICON_ID: u32 = 1;

/// The menu's choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Open,
    Settings,
    /// Update to the newer version found.
    Update,
    Look(Look),
    Shape(Shape),
    HideInFullscreen,
    OpenOnHover,
    StartWithWindows,
    Quit,
}

const CHOICES: &[(u32, Choice)] = &[
    (1, Choice::Open),
    (2, Choice::Settings),
    (3, Choice::Update),
    (10, Choice::Look(Look::Black)),
    (11, Choice::Look(Look::Glass)),
    (20, Choice::Shape(Shape::Notch)),
    (21, Choice::Shape(Shape::Pill)),
    (40, Choice::OpenOnHover),
    (41, Choice::HideInFullscreen),
    (42, Choice::StartWithWindows),
    (99, Choice::Quit),
];

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
    /// The main display's scale (as a DPI) the icon was made for.
    made_for: u32,
}

impl Tray {
    pub fn new(hwnd: HWND) -> Self {
        let made_for = (taskbar_scale() * 96.0) as u32;
        let icon = logo_icon(f64::from(made_for) / 96.0);
        let tray = Self {
            hwnd,
            icon,
            made_for,
        };
        tray.add();
        tray
    }

    /// Shows the icon (again, after Explorer restarted: its taskbar is new and empty).
    pub fn add(&self) {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &data);
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }

    /// The main display's scale changed: the icon at its new size.
    pub fn refresh(&mut self) {
        let now = (taskbar_scale() * 96.0) as u32;
        if now == self.made_for {
            return;
        }
        self.made_for = now;
        let old = self.icon;
        self.icon = logo_icon(f64::from(now) / 96.0);
        let mut data = self.data();
        data.uFlags = NIF_ICON;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
            let _ = DestroyIcon(old);
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ICON_ID,
            uCallbackMessage: TRAY_MESSAGE,
            hIcon: self.icon,
            ..Default::default()
        };
        let tip: Vec<u16> = "Isle".encode_utf16().collect();
        data.szTip[..tip.len()].copy_from_slice(&tip);
        data
    }

    /// The window the menu belongs to.
    pub fn menu_owner(&self) -> HWND {
        self.hwnd
    }
}

/// The menu at `at` (the screen's point Windows gave, for the keyboard's Shift+F10 too) or else at the pointer, for
/// `owner`'s icon; what was picked, if anything.
pub fn menu(
    owner: HWND,
    settings: &Settings,
    starts_with_windows: bool,
    update: Option<&str>,
    at: Option<POINT>,
) -> Option<Choice> {
    {
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            // The submenus are the menu's once appended, and destroyed with it.
            let submenu = || {
                CreatePopupMenu().inspect_err(|_| {
                    let _ = DestroyMenu(menu);
                })
            };
            let item = |menu: HMENU, id: u32, text: &str, checked: bool| {
                let _ = AppendMenuW(
                    menu,
                    MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED },
                    id as usize,
                    &windows::core::HSTRING::from(crate::i18n::t(text)),
                );
            };
            item(menu, 1, "Open Isle", false);
            item(menu, 2, "Settings\u{2026}", false);
            if let Some(version) = update {
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    3,
                    &windows::core::HSTRING::from(format!("Update to Isle {version}")),
                );
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let look = submenu().ok()?;
            item(look, 10, "Black", settings.look == Look::Black);
            item(look, 11, "Glass", settings.look == Look::Glass);
            let _ = AppendMenuW(
                menu,
                MF_POPUP,
                look.0 as usize,
                &windows::core::HSTRING::from(crate::i18n::t("Island")),
            );
            let shape = submenu().ok()?;
            item(shape, 20, "Notch", settings.shape == Shape::Notch);
            item(shape, 21, "Pill", settings.shape == Shape::Pill);
            let _ = AppendMenuW(
                menu,
                MF_POPUP,
                shape.0 as usize,
                &windows::core::HSTRING::from(crate::i18n::t("Shape")),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            item(menu, 40, "Open on hover", settings.open_on_hover);
            item(
                menu,
                41,
                "Hide in full screen",
                settings.hide_in_fullscreen,
            );
            item(menu, 42, "Start with Windows", starts_with_windows);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            item(menu, 99, "Quit Isle", false);
            let at = at.unwrap_or_else(|| {
                let mut at = POINT::default();
                let _ = GetCursorPos(&mut at);
                at
            });
            // In front, so the menu closes when clicked away from (Windows' own rule for tray menus).
            let _ = SetForegroundWindow(owner);
            let picked = TrackPopupMenuEx(
                menu,
                (TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN).0,
                at.x,
                at.y,
                owner,
                None,
            );
            // So the next menu opens at once and closes as it should (Windows' rule for a menu shown this way).
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            CHOICES
                .iter()
                .find(|(id, _)| *id as i32 == picked.0)
                .map(|&(_, choice)| choice)
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let data = self.data();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            let _ = DestroyIcon(self.icon);
        }
    }
}

/// The main display's scale, where the notification area is (its icons are as big as that display's small icons).
fn taskbar_scale() -> f64 {
    let primary = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let (mut dpi, mut unused) = (96u32, 96u32);
    let _ = unsafe { GetDpiForMonitor(primary, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused) };
    f64::from(dpi.max(96)) / 96.0
}

/// Isle's logo (isle.exe's own icon, resource 1 of build.rs) as big as the notification area's icons at `scale`:
/// the picture made for that size, or the next larger one made smaller, never a small one stretched.
fn logo_icon(scale: f64) -> HICON {
    let side = (16.0 * scale).round().clamp(16.0, 64.0) as i32;
    // MAKEINTRESOURCE(1): a number where a name goes, never read as a pointer.
    let name = PCWSTR(std::ptr::without_provenance(1));
    unsafe {
        let instance = GetModuleHandleW(None).ok().map(Into::into);
        LoadIconWithScaleDown(instance, name, side, side)
            .or_else(|_| LoadIconW(instance, name))
            .unwrap_or_default()
    }
}

/// Whether Isle starts when you sign in to Windows: its entry in your own Run list, and not turned off in Windows'
/// Settings → Apps → Startup (or Task Manager's Startup apps), which keeps its own word beside the list.
pub fn starts_with_windows() -> bool {
    let mut size = 0u32;
    let listed = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            w!("Isle"),
            windows::Win32::System::Registry::RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
        .is_ok()
    };
    listed && !startup_off()
}

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where Windows notes the startup apps turned off: 12 bytes, the first odd for off.
const STARTUP_APPROVED: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

/// Whether Windows' Startup apps has Isle turned off.
fn startup_off() -> bool {
    let mut state = [0u8; 12];
    let mut size = state.len() as u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            STARTUP_APPROVED,
            w!("Isle"),
            RRF_RT_REG_BINARY,
            None,
            Some(state.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    found.is_ok() && size > 0 && state[0] & 1 == 1
}

/// Puts Isle in your Run list (this program, as it is installed) or takes it out; turned on, Windows' Startup apps'
/// "off" for it is cleared too, so it does start.
pub fn set_starts_with_windows(on: bool) {
    use windows::Win32::System::Registry::{
        HKEY, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
    };
    unsafe {
        if on {
            let mut approved = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                STARTUP_APPROVED,
                None,
                KEY_SET_VALUE,
                &mut approved,
            )
            .is_ok()
            {
                let _ = RegDeleteValueW(approved, w!("Isle"));
                let _ = RegCloseKey(approved);
            }
        }
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN, None, KEY_SET_VALUE, &mut key).is_err() {
            return;
        }
        if on {
            let path = std::env::current_exe()
                .map(|p| format!("\"{}\"", p.display()))
                .unwrap_or_default();
            let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let bytes = std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2);
            let _ = RegSetValueExW(key, w!("Isle"), None, REG_SZ, Some(bytes));
        } else {
            let _ = RegDeleteValueW(key, w!("Isle"));
        }
        let _ = RegCloseKey(key);
    }
}

/// A note from the tray icon (Windows shows it as a notification): `title` and `words`.
pub fn note(owner: HWND, title: &str, words: &str) {
    use windows::Win32::UI::Shell::{NIF_INFO, NIIF_INFO};
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: owner,
        uID: ICON_ID,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_INFO,
        ..Default::default()
    };
    let put = |into: &mut [u16], text: &str| {
        let wide: Vec<u16> = text.encode_utf16().take(into.len() - 1).collect();
        into[..wide.len()].copy_from_slice(&wide);
    };
    put(&mut data.szInfoTitle, title);
    put(&mut data.szInfo, words);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}
