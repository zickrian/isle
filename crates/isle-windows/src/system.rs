// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Which Windows Isle runs on, as far as what it shows and opens differs between 10 and 11.

/// The first builds of Windows 10 Isle runs on (2004), and of Windows 11.
pub const WINDOWS_10: u32 = 19041;
pub const WINDOWS_11: u32 = 22000;

/// Whether `build` is Windows 11. A build Windows would not tell (0, never seen on a working Windows) counts as 11,
/// the one Isle is made for first: one judgement for all, so no part of Isle takes the same computer for 10 and
/// another for 11.
pub fn is_eleven(build: u32) -> bool {
    build == 0 || build >= WINDOWS_11
}

/// Windows' own quiet for notifications, as that Windows names it, and its page in Settings: Do not disturb on 11,
/// Focus assist on 10.
pub fn quiet(eleven: bool) -> (&'static str, &'static str) {
    if eleven {
        ("Do not disturb", "ms-settings:notifications")
    } else {
        ("Focus assist", "ms-settings:quiethours")
    }
}

/// Whether the session is locked, from its flags as Windows 10 and 11 give them (`WTSINFOEX_LEVEL1_W`'s
/// SessionFlags: WTS_SESSIONSTATE_LOCK 0, _UNLOCK 1, _UNKNOWN -1). Anything but a plain "locked", or flags not read,
/// is unlocked, as Isle took every start to be before it asked.
pub fn session_locked(flags: Option<i32>) -> bool {
    flags == Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_only_when_windows_says_so() {
        assert!(session_locked(Some(0)));
        assert!(!session_locked(Some(1)));
        assert!(!session_locked(Some(-1)));
        assert!(!session_locked(None));
    }

    #[test]
    fn eleven_from_its_first_build_and_an_unknown_build_is_eleven() {
        assert!(!is_eleven(WINDOWS_10));
        assert!(!is_eleven(19045));
        assert!(!is_eleven(WINDOWS_11 - 1));
        assert!(is_eleven(WINDOWS_11));
        assert!(is_eleven(26100));
        assert!(is_eleven(0));
    }

    #[test]
    fn quiet_is_named_and_opened_as_each_windows_has_it() {
        assert_eq!(quiet(true), ("Do not disturb", "ms-settings:notifications"));
        assert_eq!(quiet(false), ("Focus assist", "ms-settings:quiethours"));
    }
}
