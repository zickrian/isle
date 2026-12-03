// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What Windows says of how things look now, for the island to follow as Windows' own surfaces do: the user's
//! accent colour, a contrast theme's colours, the text size, and dark menus. Read as Isle starts and again each time
//! Windows tells its windows that a setting changed (WM_SETTINGCHANGE, WM_THEMECHANGED,
//! WM_DWMCOLORIZATIONCOLORCHANGED, and the text size's own event); never polled.

use std::sync::atomic::{AtomicU64, Ordering};

use windows::Foundation::TypedEventHandler;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
    SYS_COLOR_INDEX,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_SETTINGCHANGE};
use windows::core::{PCSTR, w};

use super::settings_window::high_contrast;
use crate::look;

/// One of Windows' own colours (a contrast theme's, while one is on), as the island's colours are written.
pub fn system(index: SYS_COLOR_INDEX) -> [f64; 3] {
    let bgr = unsafe { GetSysColor(index) };
    [bgr & 0xff, bgr >> 8 & 0xff, bgr >> 16 & 0xff].map(|c| f64::from(c) / 255.0)
}

/// Takes Windows' looks as they are now for the island's (`look::accent`, `look::contrast`): the accent in the shade
/// its dark surfaces show (their buttons, sliders and switches: "light 2" of the user's colour), written on in
/// black; under a contrast theme that theme's highlight and its text, and its window's colours for the island.
/// Whether anything changed.
pub fn follow_looks() -> bool {
    if high_contrast() {
        let accent = look::set_accent(system(COLOR_HIGHLIGHT), Some(system(COLOR_HIGHLIGHTTEXT)));
        let contrast = look::set_contrast(Some((system(COLOR_WINDOW), system(COLOR_WINDOWTEXT))));
        return accent | contrast;
    }
    let contrast = look::set_contrast(None);
    let Ok(shade) = UISettings::new().and_then(|ui| ui.GetColorValue(UIColorType::AccentLight2))
    else {
        return contrast;
    };
    let accent = look::set_accent(
        [shade.R, shade.G, shade.B].map(|c| f64::from(c) / 255.0),
        None,
    );
    accent | contrast
}

/// The text size last read (`text_scale`), as its bits.
static TEXT_SCALE: AtomicU64 = AtomicU64::new(0x3ff0_0000_0000_0000);

/// Windows' Text size (Settings → Accessibility → Text size): 1 to 2.25, 1 where Windows doesn't say.
pub fn text_scale() -> f64 {
    let text = UISettings::new()
        .and_then(|ui| ui.TextScaleFactor())
        .unwrap_or(1.0);
    TEXT_SCALE.store(text.to_bits(), Ordering::Relaxed);
    text
}

/// Whether Windows' Text size is another than when last read.
pub fn text_size_changed() -> bool {
    let text = UISettings::new()
        .and_then(|ui| ui.TextScaleFactor())
        .unwrap_or(1.0);
    text.to_bits() != TEXT_SCALE.load(Ordering::Relaxed)
}

thread_local! {
    /// Kept for as long as Isle runs: while it lives, Windows tells of the text size changing.
    static WATCHED: std::cell::RefCell<Option<UISettings>> = const { std::cell::RefCell::new(None) };
}

/// Has Windows tell `hwnd` of a new text size, with the message it sends of its other settings
/// (WM_SETTINGCHANGE): the text size is told to WinRT's listeners alone, on a thread of Windows'.
pub fn watch_text_size(hwnd: HWND) {
    let Ok(ui) = UISettings::new() else {
        return;
    };
    let window = hwnd.0 as isize;
    let told = ui.TextScaleFactorChanged(&TypedEventHandler::new(move |_, _| {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(window as *mut _)),
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        Ok(())
    }));
    if told.is_ok() {
        WATCHED.with(|watched| *watched.borrow_mut() = Some(ui));
    }
}

/// uxtheme's calls a Win32 program makes for menus that follow Windows' dark mode (Notepad++, foobar2000,
/// AutoHotkey among many; Wine answers them for the programs that make them): they have no names, only these numbers,
/// unchanged from Windows 10 1903 to Windows 11 25H2. The first says which of light and dark this program's menus may be, and is made
/// before the first window; the others have uxtheme read the mode again and menus already made take it up. Where one
/// is missing, it is not called: the menu stays light, as it was, or keeps the mode it had; so outside `VOUCHED`.
const SET_PREFERRED_APP_MODE: usize = 135;
const FLUSH_MENU_THEMES: usize = 136;
/// Reads Windows' light or dark mode for apps afresh: uxtheme keeps it from when it was first asked.
const REFRESH_IMMERSIVE_COLOR_POLICY_STATE: usize = 104;
/// "Follow Windows' mode for apps": dark menus while that is dark, light while light.
const ALLOW_DARK: i32 = 1;

/// The builds of Windows these numbers are known to be those calls on: Windows 11's first (22000) to 26H2 (26300,
/// where the menu was seen dark, light and following a change). On a later build a number may name something else,
/// so none is called there and the menu stays light until this range is checked again.
const VOUCHED: std::ops::RangeInclusive<u32> = 22000..=26300;

/// One of uxtheme's numbered calls, from the copy in Windows' own folder (loaded once, and kept: every themed
/// program has it); `None` where it has none, or on a build outside `VOUCHED`.
fn uxtheme(ordinal: usize) -> Option<unsafe extern "system" fn() -> isize> {
    static LIBRARY: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let library = *LIBRARY.get_or_init(|| unsafe {
        let build = super::windows_build();
        let vouched = VOUCHED.contains(&build);
        super::island::frames::event(&format!(
            "Windows build {build}: menus follow its dark mode {vouched}"
        ));
        if !vouched {
            return 0;
        }
        LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
            .map_or(0, |library| library.0 as usize)
    });
    if library == 0 {
        return None;
    }
    unsafe { GetProcAddress(HMODULE(library as *mut _), PCSTR(ordinal as *const u8)) }
}

/// Has Isle's menu (the tray icon's) follow Windows' light or dark mode for apps, as Windows 11's own menus do:
/// asked once as Isle starts. Where uxtheme has no such call the menu stays light, as it was.
pub fn menus_follow_windows() {
    if let Some(set) = uxtheme(SET_PREFERRED_APP_MODE) {
        // Takes the mode and gives the one before.
        let set = unsafe {
            std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(i32) -> i32,
            >(set)
        };
        unsafe {
            set(ALLOW_DARK);
        }
    }
    menus_again();
}

/// Windows turned light or dark: the next menu is drawn as it is now.
pub fn menus_again() {
    if let Some(refresh) = uxtheme(REFRESH_IMMERSIVE_COLOR_POLICY_STATE) {
        unsafe {
            refresh();
        }
    }
    if let Some(flush) = uxtheme(FLUSH_MENU_THEMES) {
        unsafe {
            flush();
        }
    }
}
