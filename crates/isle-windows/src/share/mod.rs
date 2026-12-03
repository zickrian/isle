// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Sharing the Shelf with a phone: a QR code on the island opens a page in the phone's browser that lists the
//! shelf's files and sends files to it. A small web server runs only while sharing, on the local network alone,
//! behind a secret token and an Allow on the island (SECURITY.md).
//!
//! The same server as isled's on Linux (crates/isle-daemon/src/share/), its page, rules and protocol copied as they
//! are: `session.rs` (tokens, phones and their asking codes, limits), `files.rs`, `http.rs`, `page.html`; only its
//! waiting is plain threads on blocking sockets rather than tokio's tasks (`server.rs`), which Isle on Windows does
//! without. What it needs of Windows (the network it is on, its trust) is in win/shelf/phone.rs.

pub mod files;
pub mod http;
pub mod server;
pub mod session;

use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use qrcode::{Color, EcLevel, QrCode};

/// The ports sharing listens on, one at random: a single firewall rule lets them all in (isled's PORTS).
pub const PORTS: (u16, u16) = (47830, 47839);

/// One IPv4 network the computer is on (isled's net.rs `Lan`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lan {
    pub ip: Ipv4Addr,
    pub prefix: u8,
    pub interface: String,
}

impl Lan {
    /// Whether `peer` is on this network (a phone on the same Wi-Fi), or is this computer.
    pub fn contains(&self, peer: IpAddr) -> bool {
        let IpAddr::V4(peer) = peer.to_canonical() else {
            return false;
        };
        let mask = u32::MAX
            .checked_shl(32 - u32::from(self.prefix))
            .unwrap_or(0);
        u32::from(peer) & mask == u32::from(self.ip) & mask
    }
}

/// An address only a local network uses (RFC 1918, shared or link-local), as isled's `is_private`.
pub fn is_private(ip: Ipv4Addr) -> bool {
    let shared = ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]);
    ip.is_private() || ip.is_link_local() || shared
}

/// How far the network looks to be trusted, as the island says it (isled's `Trust`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// A private address on a protected Wi-Fi or a cable.
    Home,
    /// Wi-Fi without a password: others nearby can listen in.
    Open,
    /// A public address: a phone would reach it from anywhere.
    Public,
    /// Windows could not say.
    Unknown,
}

/// A count of changes that threads wait on: what tokio's `watch` and `Notify` were to isled.
#[derive(Default)]
pub struct Signal {
    count: Mutex<u64>,
    changed: Condvar,
}

impl Signal {
    /// One more change; everyone waiting wakes.
    pub fn bump(&self) {
        *self.count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.changed.notify_all();
    }

    /// The count now.
    pub fn get(&self) -> u64 {
        *self.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until the count is past `seen` or `limit` has passed; the count then.
    pub fn wait(&self, seen: u64, limit: Duration) -> u64 {
        let count = self.count.lock().unwrap_or_else(PoisonError::into_inner);
        let (count, _) = self
            .changed
            .wait_timeout_while(count, limit, |count| *count == seen)
            .unwrap_or_else(PoisonError::into_inner);
        *count
    }
}

/// Fills `bytes` from the system's random source; false if it gave none.
#[cfg(windows)]
pub fn fill_random(bytes: &mut [u8]) -> bool {
    use windows::Win32::Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
    };
    unsafe { BCryptGenRandom(None, bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG).is_ok() }
}

/// Fills `bytes` from the system's random source; false if it gave none (Linux, for the tests).
#[cfg(not(windows))]
pub fn fill_random(bytes: &mut [u8]) -> bool {
    use std::io::Read;
    std::fs::File::open("/dev/urandom").is_ok_and(|mut file| file.read_exact(bytes).is_ok())
}

/// Bytes free for the user on the disk holding `dir`.
#[cfg(windows)]
pub fn free_space(dir: &Path) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut free = 0u64;
    let path = windows::core::HSTRING::from(dir.as_os_str());
    unsafe { GetDiskFreeSpaceExW(&path, Some(&mut free), None, None) }
        .ok()
        .map(|()| free)
}

#[cfg(not(windows))]
pub fn free_space(_dir: &Path) -> Option<u64> {
    None
}

/// The QR code of `url`, a row of 0s and 1s (1 dark) per line, without its quiet zone; level L, as isled's
/// `qr_rows`: drawn on a screen nothing smudges it, and every address fits version 3.
pub fn qr_rows(url: &str) -> Vec<String> {
    let Ok(code) = QrCode::with_error_correction_level(url.as_bytes(), EcLevel::L) else {
        return Vec::new();
    };
    code.to_colors()
        .chunks(code.width())
        .map(|row| {
            row.iter()
                .map(|color| if *color == Color::Dark { '1' } else { '0' })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_is_square_and_small() {
        // The longest address there is: version 3, 29 modules a side.
        let rows = qr_rows("http://255.255.255.255:47839/AAAAAAAAAAAAAAAAAAAAAA");
        assert_eq!(rows.len(), 29);
        assert!(rows.iter().all(|row| row.len() == 29));
        assert!(rows[0].starts_with("1111111"));
    }

    #[test]
    fn a_wait_ends_on_a_change_or_in_time() {
        let signal = std::sync::Arc::new(Signal::default());
        let seen = signal.get();
        assert_eq!(signal.wait(seen, Duration::from_millis(10)), seen);
        let other = signal.clone();
        let bumper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            other.bump();
        });
        assert_eq!(signal.wait(seen, Duration::from_secs(5)), seen + 1);
        bumper.join().unwrap();
    }

    #[test]
    fn networks_and_their_trust() {
        let lan = Lan {
            ip: Ipv4Addr::new(192, 168, 1, 20),
            prefix: 24,
            interface: "Wi-Fi".into(),
        };
        assert!(lan.contains("192.168.1.9".parse().unwrap()));
        assert!(!lan.contains("192.168.2.9".parse().unwrap()));
        assert!(!lan.contains("::1".parse().unwrap()));
        assert!(is_private(Ipv4Addr::new(10, 1, 2, 3)));
        assert!(is_private(Ipv4Addr::new(100, 64, 0, 1)));
        assert!(!is_private(Ipv4Addr::new(8, 8, 8, 8)));
    }
}
