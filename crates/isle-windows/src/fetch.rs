// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! How much of a server's answer Isle takes (win/http.rs, and the update's download in win/updates.rs): a body is
//! read a piece at a time, and dropped once it is larger than its use needs or than the server said it would be.

/// The most of a body read for the lyrics, the AI plans' usage and the update check: JSON, the largest GitHub's
/// list of 30 releases (533 KB on 2026-12-02).
pub const MOST_BODY: u64 = 8 << 20;

/// Whether a body is refused, `received` bytes of it come so far: more than `most`, or than the `stated` length
/// the server gave; told before the first piece (`received` 0), a stated length over `most` is refused at once.
pub fn refused(stated: Option<u64>, received: u64, most: u64) -> bool {
    received > most || stated.is_some_and(|stated| stated > most || received > stated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_larger_than_its_use_or_than_said_is_refused() {
        // Said too large, before a byte is read; said nothing, once more than the most came.
        assert!(refused(Some(MOST_BODY + 1), 0, MOST_BODY));
        assert!(!refused(None, MOST_BODY, MOST_BODY));
        assert!(refused(None, MOST_BODY + 1, MOST_BODY));
        // More than the server said is more than it sent on purpose.
        assert!(refused(Some(1000), 1001, MOST_BODY));
        assert!(!refused(Some(1000), 1000, MOST_BODY));
        assert!(!refused(Some(533_214), 0, MOST_BODY));
    }
}
