// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::UI::Controls::Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, MF_GRAYED, MF_SEPARATOR, MF_STRING, SW_SHOWNORMAL,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_TOPALIGN, TrackPopupMenuEx,
};
use windows::core::{HSTRING, PCWSTR, w};

use super::{App, nested, with_app};
use crate::panel::{self, Key};
use crate::updating::Updating;

/// A row's button was pressed.
pub(super) fn press(key: Key) {
    let owner = with_app(|app| app.settings_window.as_ref().map(|w| w.hwnd)).flatten();
    match key {
        // Asked in their rows first (settings_window.rs): pressed here, they were answered.
        Key::ClearClipboard => {
            with_app(App::clips_clear);
        }
        Key::ClearChat => {
            with_app(|app| {
                app.assistant_clear();
                app.draw_settings();
            });
        }
        Key::AddIgnoredApp => add_ignored(owner),
        Key::WallpaperPickDir => pick_wallpaper_dir(owner),
        Key::WallpaperOpenGallery => {
            with_app(App::open_wallpaper_gallery);
        }
        Key::WallpaperClearDir => {
            with_app(|app| {
                let mut next = app.settings.clone();
                next.wallpaper_dir.clear();
                app.adopt(next);
            });
        }
        Key::BotColor | Key::BotGlow => own_colour(owner, key),
        Key::Update => {
            with_app(App::settings_update);
        }
        Key::BugReport => {
            // Copied already: the button leads to where it is pasted.
            if panel::notes().report_copied {
                unsafe {
                    let _ = ShellExecuteW(
                        None,
                        w!("open"),
                        &HSTRING::from(crate::report::ISSUES),
                        None,
                        None,
                        SW_SHOWNORMAL,
                    );
                }
            } else {
                with_app(App::copy_report);
            }
        }
        _ => {}
    }
}

thread_local! {
    /// The colour dialog's sixteen colours of one's own, kept for as long as Isle runs.
    static CUSTOM: std::cell::Cell<[COLORREF; 16]> = const { std::cell::Cell::new([COLORREF(0xff_ff_ff); 16]) };
}

/// Lets the user choose the default wallpaper folder using Windows' native folder picker.
fn pick_wallpaper_dir(owner: Option<HWND>) {
    let current = with_app(|app| app.settings.wallpaper_dir.clone()).unwrap_or_default();
    let picked = nested(|| super::wallpaper::pick_folder(owner, &current));
    if let Some(dir) = picked {
        with_app(|app| {
            let mut next = app.settings.clone();
            next.wallpaper_dir = dir.to_string_lossy().into_owned();
            app.adopt(next);
        });
    }
}

/// A colour of one's own for `key`'s row (the assistant's or its glow's), picked in Windows' own colour dialog,
/// which starts at the one set now; Cancel leaves it as it was.
fn own_colour(owner: Option<HWND>, key: Key) {
    let Some(owner) = owner else {
        return;
    };
    let Some([r, g, b]) = with_app(|app| panel::own_colour(&app.settings, key)) else {
        return;
    };
    let mut custom = CUSTOM.get();
    let mut choose = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        rgbResult: COLORREF(u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    let picked = nested(|| unsafe { ChooseColorW(&mut choose).as_bool() });
    CUSTOM.set(custom);
    if picked {
        let rgb = choose.rgbResult.0;
        let picked = [rgb as u8, (rgb >> 8) as u8, (rgb >> 16) as u8];
        with_app(|app| {
            let next = panel::with_own_colour(&app.settings, key, picked);
            app.adopt(next);
        });
    }
}

/// How many of the programs that copied lately the Add menu offers.
const RECENT: usize = 6;

/// "Add…": the programs that copied lately, then those with a window open now, as a menu under the button (each part
/// under its heading, as Windows' jump lists have them).
fn add_ignored(owner: Option<HWND>) {
    let Some(owner) = owner else {
        return;
    };
    let Some((at, ignored, copied)) = with_app(|app| {
        let window = app.settings_window.as_ref()?;
        let copied = app.clips_copied_from();
        Some((
            window.menu_place(Key::AddIgnoredApp, &app.settings)?,
            app.settings.clipboard_ignored_apps.clone(),
            copied,
        ))
    })
    .flatten() else {
        return;
    };
    // Isle's own copies (a bug report, a card copied again) are no app to leave out.
    let own = std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    let recent: Vec<(String, String)> =
        crate::clips::recent_programs(copied.iter().map(String::as_str), &ignored, &own, RECENT)
            .iter()
            .map(|path| super::apps::program(path))
            .collect();
    let open: Vec<(String, String)> = super::apps::open_programs()
        .into_iter()
        .filter(|(file, _)| {
            !ignored.iter().any(|other| other.eq_ignore_ascii_case(file))
                && !recent
                    .iter()
                    .any(|(have, _)| have.eq_ignore_ascii_case(file))
        })
        .collect();
    let picked = nested(|| menu(owner, at, &recent, &open));
    if let Some((file, _)) = picked.and_then(|place| recent.iter().chain(&open).nth(place)) {
        with_app(|app| {
            let mut next = app.settings.clone();
            next.clipboard_ignored_apps =
                crate::clips::ignore_too(&app.settings.clipboard_ignored_apps, file);
            app.adopt(next);
        });
    }
}

/// A program as the menu names it: its name, and its file where the name doesn't say it.
fn shown(file: &str, name: &str) -> String {
    if name.eq_ignore_ascii_case(file)
        || name.eq_ignore_ascii_case(&crate::apps::name_from_path(file))
    {
        file.to_owned()
    } else {
        format!("{name}  ({file})")
    }
}

/// The Add menu at `at` on the screen: "Copied from lately" and "Open now", each heading greyed with its programs
/// under it; the place of the one picked among `recent` then `open`.
fn menu(
    owner: HWND,
    at: (i32, i32),
    recent: &[(String, String)],
    open: &[(String, String)],
) -> Option<usize> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let mut place = 0usize;
        for (heading, programs) in [("Copied from lately", recent), ("Open now", open)] {
            if programs.is_empty() {
                continue;
            }
            if place > 0 {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            }
            let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &HSTRING::from(heading));
            for (file, name) in programs {
                place += 1;
                let _ = AppendMenuW(menu, MF_STRING, place, &HSTRING::from(shown(file, name)));
            }
        }
        if place == 0 {
            let _ = AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                0,
                w!("Open the app first, then add it here"),
            );
        }
        let picked = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_NONOTIFY | TPM_TOPALIGN).0,
            at.0,
            at.1,
            owner,
            None,
        );
        let _ = DestroyMenu(menu);
        (picked.0 > 0).then(|| picked.0 as usize - 1)
    }
}

impl App {
    /// What Settings says that is no setting, as it is now; whether it changed.
    pub(super) fn settings_notes(&mut self) -> bool {
        let update = self.updates.note();
        let chat = !self.assistant.chat.items.is_empty();
        let now = (super::island::now_ms() / 1000).max(0) as u64;
        let offset = super::shelf::history::clock_offset() / 1000;
        let (agents_found, agents_refused) = self.agents.noted();
        panel::note(|notes| {
            notes.update = update;
            notes.chat = chat;
            notes.now = now;
            notes.offset = offset;
            notes.agents_found = agents_found;
            notes.agents_refused = agents_refused;
        })
    }

    /// The About page's update button: Update or Try again for a version found, Check now otherwise.
    fn settings_update(&mut self) {
        match self.updates.note().updating {
            Updating::Out(version) | Updating::Failed(version, _) => self.updates.install(version),
            Updating::Current => self.updates.look_now(),
            Updating::Downloading(_) => {}
        }
        self.draw_settings();
    }

    /// The bug report on the clipboard, and Settings saying so.
    fn copy_report(&mut self) {
        let Some(owner) = self.settings_window.as_ref().map(|w| w.hwnd) else {
            return;
        };
        let notes = panel::notes();
        let (title, why, _) = crate::updating::update_row(
            &notes.update,
            self.settings.check_updates,
            notes.now,
            notes.offset,
        );
        let facts = super::report::facts(
            (self.graphics.adapter_name(), self.graphics.software()),
            self.island.blur(),
            format!("{title}. {why}"),
        );
        super::field::set_clipboard(owner, &crate::report::text(&facts, &self.settings));
        panel::note(|notes| notes.report_copied = true);
        self.draw_settings();
    }
}
