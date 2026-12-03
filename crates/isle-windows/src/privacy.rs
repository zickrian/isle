// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The privacy dots, apart from Windows: what is in use (privacy.js), when Windows' record of an app's use of the
//! camera or the microphone says it is in use now, and how wide the dots are on the closed island (compact.js's
//! PrivacyDots, `.isle-privacy-dot`).

/// A dot, 7 px round, 4 px apart (`.isle-privacy-dot`, `.isle-privacy-dots`); 6 px after the right end's sign
/// (`.isle-compact-trail`).
pub const DOT: f64 = 7.0;
pub const DOT_SPACING: f64 = 4.0;
pub const TRAIL_SPACING: f64 = 6.0;

/// The dots' colours, in their order (camera, microphone), on black and on glass (`.isle-privacy-dot.camera`,
/// `.microphone`, and their `#isleIsland.isle-translucent` overrides).
pub const COLORS: [[u32; 2]; 2] = [[0x34c759, 0x67d582], [0xff9f0a, 0xffb748]];

/// What is in use: the camera and the microphone. (Screen sharing has no record on Windows to read.)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Dots {
    pub camera: bool,
    pub microphone: bool,
}

impl Dots {
    /// Each dot on, in order.
    pub fn each(self) -> [bool; 2] {
        [self.camera, self.microphone]
    }

    pub fn any(self) -> bool {
        self.camera || self.microphone
    }

    /// As Settings shows them: none with Privacy indicators off.
    pub fn shown(self, setting: bool) -> Self {
        if setting { self } else { Self::default() }
    }

    /// Their width in CSS pixels: 0 with none.
    pub fn width(self) -> f64 {
        let count = self.each().iter().filter(|on| **on).count() as f64;
        if count == 0.0 {
            0.0
        } else {
            count * DOT + (count - 1.0) * DOT_SPACING
        }
    }
}

/// Whether an app's record (its last use's start and stop, as Windows keeps them for each app that asked for the
/// camera or microphone) says it is using it now: started, and not stopped since (its stop is 0 until it stops).
pub fn in_use(start: Option<u64>, stop: Option<u64>) -> bool {
    start.is_some_and(|start| start > 0) && stop.unwrap_or(0) == 0
}

/// An `rrggbb` colour as RGB, 0 to 1.
pub fn rgb(hex: u32) -> [f64; 3] {
    [16, 8, 0].map(|shift| f64::from((hex >> shift) & 0xff) / 255.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_use_while_started_and_not_stopped() {
        assert!(in_use(Some(133_000_000_000), Some(0)));
        assert!(!in_use(Some(133_000_000_000), Some(133_000_000_100)));
        assert!(!in_use(None, Some(0)));
        assert!(!in_use(Some(0), Some(0)));
    }

    #[test]
    fn dots_are_as_wide_as_they_are_many() {
        assert_eq!(Dots::default().width(), 0.0);
        let one = Dots {
            camera: true,
            microphone: false,
        };
        assert_eq!(one.width(), 7.0);
        let both = Dots {
            camera: true,
            microphone: true,
        };
        assert_eq!(both.width(), 18.0);
        assert_eq!(both.shown(false), Dots::default());
        assert!(both.shown(true).any());
    }

    #[test]
    fn colours_read_as_css() {
        assert_eq!(rgb(0xff0000), [1.0, 0.0, 0.0]);
        assert_eq!(rgb(COLORS[0][0])[1], f64::from(0xc7) / 255.0);
    }
}
