// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_NODEFAULT, SND_SYSTEM};
use windows::core::w;

use super::App;

/// Plays the chime now, without waiting for it.
pub fn play() {
    let _ = std::thread::Builder::new()
        .name("isle-chime".into())
        .stack_size(64 * 1024)
        .spawn(|| unsafe {
            // To its end on this thread (SND_SYNC), which then ends.
            let _ = PlaySoundW(
                w!("Notification.Reminder"),
                None,
                SND_ALIAS | SND_NODEFAULT | SND_SYSTEM,
            );
        });
}

impl App {
    /// The chime, when Settings has chimes on: a timer's phase over, a reminder shown (the reminders' work calls
    /// this as each reminder's alert shows, as GNOME does in `onShown`).
    pub(super) fn chime(&self) {
        if self.settings.chimes {
            play();
        }
    }
}
