// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Shortcuts to the island's pages (GNOME's `shortcut-music` and the others): from anywhere, a page's shortcut
//! opens the island on it; pressed again, it closes. None at first. Windows' own hot keys, so no key is ever read
//! that isn't one of them; one another app holds already simply isn't there.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE,
};

use super::App;
use super::pages::Kind;
use crate::layout::State;

/// The hot keys' ids on the island's window, one a page in `PAGES`' order.
pub const HOTKEY_BASE: usize = 0x1600;

/// Esc's hot key on the island's window, held only while the island is open (`follow_escape`).
pub const ESCAPE_HOTKEY: usize = 0x1620;

/// Each page that can have one, by its name in Settings, and its letter.
pub const PAGES: [(&str, Kind); 9] = [
    ("music", Kind::Music),
    ("notifications", Kind::Notifications),
    ("focus", Kind::Timer),
    ("reminders", Kind::Reminders),
    ("shelf", Kind::Shelf),
    ("calendar", Kind::Calendar),
    ("apps", Kind::Apps),
    ("devices", Kind::Devices),
    ("usage", Kind::Usage),
];

impl App {
    /// The pages' shortcuts as Settings has them, registered anew.
    pub(super) fn page_shortcuts(&mut self) {
        for (index, (name, _)) in PAGES.iter().enumerate() {
            let id = (HOTKEY_BASE + index) as i32;
            unsafe {
                let _ = UnregisterHotKey(Some(self.island.hwnd), id);
            }
            let Some((modifiers, key)) = self
                .settings
                .shortcuts
                .get(*name)
                .and_then(|text| crate::voice::shortcut(text))
            else {
                continue;
            };
            unsafe {
                let _ = RegisterHotKey(
                    Some(self.island.hwnd),
                    id,
                    HOT_KEY_MODIFIERS(modifiers) | MOD_NOREPEAT,
                    key,
                );
            }
        }
    }

    /// A page's shortcut: the island opens on it, or closes if it shows it already.
    pub(super) fn page_shortcut(&mut self, id: usize) {
        let Some(&(_, kind)) = PAGES.get(id.wrapping_sub(HOTKEY_BASE)) else {
            return;
        };
        if self.island.hidden || !self.island.available().contains(&kind) {
            return;
        }
        if self.island.state == State::Open && self.island.page() == kind {
            self.island
                .go(&self.graphics, State::Closed, &self.settings);
            self.follow_ticks();
        } else {
            self.open_on(kind);
            // Opened without the pointer, it takes the keyboard (controller.js's `_holdOpen`): Esc or a click
            // elsewhere closes it, Ctrl+Tab turns its tabs.
            if self.island.state == State::Open && self.front() {
                self.keys_open = true;
            }
        }
    }

    /// A key while the island, opened from the keyboard, has it: Esc closes it; Ctrl+Tab (Shift back) or
    /// Ctrl+PageDown/Up turns the tabs, Ctrl+1…9 picks one (controller.js's `_pageKey`). Whether it was one.
    pub(super) fn island_key(&mut self, key: u16) -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetKeyState, VK_CONTROL, VK_MENU, VK_NEXT, VK_PRIOR, VK_SHIFT, VK_TAB,
        };
        if !self.keys_open || self.island.state != State::Open {
            return false;
        }
        if key == VK_ESCAPE.0 {
            self.close_from_keys();
            return true;
        }
        let held = |k: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| unsafe {
            GetKeyState(i32::from(k.0)) < 0
        };
        if !held(VK_CONTROL) || held(VK_MENU) {
            return false;
        }
        let pages = self.island.available();
        let at = pages
            .iter()
            .position(|&page| page == self.island.page())
            .unwrap_or(0);
        let next = match key {
            k if k == VK_TAB.0 && held(VK_SHIFT) => (at + pages.len() - 1) % pages.len(),
            k if k == VK_TAB.0 => (at + 1) % pages.len(),
            k if k == VK_NEXT.0 => (at + 1).min(pages.len() - 1),
            k if k == VK_PRIOR.0 => at.saturating_sub(1),
            // Ctrl+1 to Ctrl+9: that tab, if there is one.
            k @ 0x31..=0x39 => match pages.get(usize::from(k - 0x31)) {
                Some(_) => usize::from(k - 0x31),
                None => return true,
            },
            _ => return false,
        };
        if pages[next] != self.island.page() {
            self.island.show_page(pages[next]);
            // Wider or narrower for the page now on (the lyrics, Home), as a tab's click does.
            self.island
                .go(&self.graphics, self.island.state, &self.settings);
            self.follow_ticks();
            let _ = self.island.draw(&self.graphics);
        }
        true
    }

    /// The island opened from the keyboard closes, the keys going back to the window that had them.
    fn close_from_keys(&mut self) {
        self.island
            .go(&self.graphics, State::Closed, &self.settings);
        self.follow_ticks();
    }

    /// Another window took the keys (a click elsewhere): the island opened from the keyboard closes, unless the
    /// pointer is on it.
    pub(super) fn keys_inactive(&mut self) {
        if !self.keys_open {
            return;
        }
        self.keys_open = false;
        self.give_keys(false);
        if self.island.state == State::Open && !self.pointer_on_island() {
            self.island
                .go(&self.graphics, State::Closed, &self.settings);
            self.follow_ticks();
        }
    }

    /// Esc closes the open island however it was opened. Its window takes no keys for a hover or a click
    /// (WS_EX_NOACTIVATE), so Esc is a hot key held only while it is open: no other key is taken from the app in
    /// front, and none at all while it is closed. Let go while the island has the keys itself (opened from the
    /// keyboard, a field typed in) or Settings records a shortcut: Esc keeps its meaning there.
    pub(super) fn follow_escape(&mut self) {
        let wanted = crate::layout::escape_closes(
            self.island.state,
            self.island.hidden,
            self.keys_open || self.typing.held() || self.shortcuts_paused,
        );
        if wanted == self.escape_held {
            return;
        }
        self.escape_held = wanted;
        unsafe {
            if wanted {
                // Another app holding Esc as its own hot key keeps it.
                let _ = RegisterHotKey(
                    Some(self.island.hwnd),
                    ESCAPE_HOTKEY as i32,
                    MOD_NOREPEAT,
                    u32::from(VK_ESCAPE.0),
                );
            } else {
                let _ = UnregisterHotKey(Some(self.island.hwnd), ESCAPE_HOTKEY as i32);
            }
        }
    }

    /// Esc pressed while the island is open (`follow_escape`).
    pub(super) fn escape_pressed(&mut self) {
        if self.island.state == State::Open {
            self.close_from_keys();
        }
    }

    /// Closed (or an alert) since it was opened from the keyboard: the keys go back.
    pub(super) fn follow_keys(&mut self) {
        if self.keys_open && matches!(self.island.state, State::Closed | State::Alert) {
            self.keys_open = false;
            self.give_keys(true);
        }
    }
}
