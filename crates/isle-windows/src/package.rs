// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Isle's package identity on Windows, and the rules for registering it. Windows lets only an app with a package
//! identity read other apps' notifications (and the calendars); Isle is not a Store app, so its setup puts a small
//! identity package beside isle.exe (`Isle-identity.msix`: a manifest and nothing else) and Isle registers it with
//! its own folder as the package's place on disk.
//!
//! Windows 11 registers such a package only signed: an unsigned package may not start a program ("an unsigned
//! package cannot include Executable activations", 0x80073D2B), and isle.exe's manifest can't name an unsigned
//! package's publisher either (Windows won't start a program whose `<msix>` publisher holds the unsigned packages'
//! OID). So the package's publisher is the subject of the certificate Isle's releases are signed with, which the
//! release workflow gives the build as `ISLE_PUBLISHER`, and only a signed release's setup brings the package. A
//! build without it (unsigned) runs without the identity, and says so where it matters; Developer Mode can still
//! register the package's manifest by hand, to try it out (docs/platforms.md).
//!
//! The names here are the ones in the identity package's manifest (packaging/windows/identity/AppxManifest.xml)
//! and in the `<msix>` element of isle.exe's own manifest (build.rs reads this file for it): Windows gives
//! isle.exe the identity only when the three agree.
//!
//! Also the rules for Isle's updates on Windows (win/updates.rs does the work): when to look again, what is kept
//! between looks, and a setup's published checksum. Here, without Windows, so they are tested on Linux too.

/// The identity package's name (the manifest's `Identity Name`).
pub const NAME: &str = "zickrian.Isle";
/// Its publisher: the subject of the certificate a release is signed with (`ISLE_PUBLISHER`, as the build sees it),
/// written as the certificate has it. A build without one has the manifest's own, which only Developer Mode registers.
pub const PUBLISHER: &str = match option_env!("ISLE_PUBLISHER") {
    Some(publisher) if !publisher.is_empty() => publisher,
    _ => "CN=zickrian",
};
/// Whether this build is a signed release's, whose setup brings the identity package.
pub const SIGNED: bool = match option_env!("ISLE_PUBLISHER") {
    Some(publisher) => !publisher.is_empty(),
    None => false,
};
/// The app in it (the manifest's `Application Id`), which is isle.exe: build.rs writes it into isle.exe's manifest.
#[allow(dead_code)]
pub const APP_ID: &str = "Isle";
/// The package's file, beside isle.exe.
pub const FILE: &str = "Isle-identity.msix";

/// A version as a package has it, four numbers: "1.8.0" is "1.8.0.0", a test version "1.9.0-beta.1" is "1.9.0.0".
pub fn version(cargo: &str) -> String {
    let release = cargo.split(['-', '+']).next().unwrap_or_default();
    let mut parts: Vec<u16> = release
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .take(4)
        .collect();
    parts.resize(4, 0);
    parts
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

/// The version in a package's full name ("zickrian.Isle_1.8.0.0_neutral__8wekyb3d8bbwe" is "1.8.0.0"): names
/// never hold an underscore, so it is the second part.
pub fn version_of(full_name: &str) -> Option<&str> {
    full_name.split('_').nth(1).filter(|v| !v.is_empty())
}

/// A file's path as the `file:` link Windows' package manager takes: "C:\Users\A B\Isle" is
/// "file:///C:/Users/A%20B/Isle". A space, `#` and `%` are written as their codes (a `#` would end the path).
pub fn file_uri(path: &str) -> String {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    let escaped = path
        .replace('%', "%25")
        .replace(' ', "%20")
        .replace('#', "%23")
        .replace('\\', "/");
    match escaped.strip_prefix("//") {
        // A share: file://server/share/...
        Some(share) => format!("file://{share}"),
        None => format!("file:///{escaped}"),
    }
}

/// Where Isle stands with its identity this run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Isle runs as its package's app: notifications and calendars can be asked for.
    Present,
    /// Not installed by its setup (no identity package beside it): a copy run from elsewhere.
    NotInstalled,
    /// A build that isn't signed: Windows registers no identity package for it.
    Unsigned,
    /// Windows turned the registration down (a policy, an older Windows), or registered it and still gave Isle no
    /// identity.
    Refused,
}

/// The last registration Isle tried, kept beside Settings so it is tried once per version and never twice in a row
/// (Isle starts itself again after registering; were the identity still missing then, it would loop).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tried {
    /// The package version it registered (four numbers).
    pub version: String,
    pub registered: bool,
}

impl Tried {
    /// As kept: the version on the first line, "registered" or "failed" on the second.
    pub fn text(&self) -> String {
        format!(
            "{}\n{}\n",
            self.version,
            if self.registered {
                "registered"
            } else {
                "failed"
            }
        )
    }

    /// From its file's text; anything else is no record.
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines().map(str::trim);
        let version = lines.next().filter(|v| !v.is_empty())?.to_owned();
        let registered = match lines.next()? {
            "registered" => true,
            "failed" => false,
            _ => return None,
        };
        Some(Self {
            version,
            registered,
        })
    }
}

/// What to do about the identity as Isle starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// Nothing: Isle has its identity at its own version, or there is nothing to register, or it was tried.
    Nothing,
    /// Register the package beside isle.exe. With no identity yet, then start again (a process gets its identity as
    /// it starts); with an older version's, the new one waits for this Isle to close (it is that package's app).
    Register { start_again: bool },
}

/// The plan, from the version of the identity Isle runs with (`running`, if any), its own (`ours`, four numbers),
/// whether the package is beside isle.exe, and the last try.
pub fn plan(running: Option<&str>, ours: &str, beside: bool, tried: Option<&Tried>) -> Plan {
    if running == Some(ours) || !beside || tried.is_some_and(|t| t.version == ours) {
        return Plan::Nothing;
    }
    Plan::Register {
        start_again: running.is_none(),
    }
}

/// Where Isle stands, once the plan is done (or there was none): from its identity now, whether the package is
/// beside it, and whether this build is signed. With the package there and still no identity, Windows refused it:
/// the plan registers a package it finds, so it was tried, and failed or was not given.
pub fn status(running: Option<&str>, beside: bool, signed: bool) -> Status {
    match (running, beside) {
        (Some(_), _) => Status::Present,
        (None, _) if !signed => Status::Unsigned,
        (None, false) => Status::NotInstalled,
        (None, true) => Status::Refused,
    }
}

/// Seconds in an hour and in a day: Isle looks for a new version once a day, and an hour after a look that failed
/// (offline, GitHub busy) or found a release still being uploaded.
pub const HOUR: u64 = 3600;
pub const DAY: u64 = 24 * HOUR;

/// Whether `version` is a release's, three numbers ("1.9.0"): the only kind Isle offers, and safe in a file's name
/// and a link.
pub fn numbered(version: &str) -> bool {
    version.split('.').count() == 3
        && version.split('.').all(|part| {
            !part.is_empty() && part.len() <= 9 && part.bytes().all(|b| b.is_ascii_digit())
        })
}

/// What Isle keeps between its looks for a new version (beside Settings, so a restart is no reason to ask GitHub
/// again): when to look next (seconds since 1970), the newest version found, the newest it has told you of (as
/// GNOME's `update-shown`: said once per version), and when GitHub last answered (Settings says it; 0 for never).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Looked {
    pub next: u64,
    pub latest: String,
    pub told: String,
    pub at: u64,
}

impl Looked {
    /// As kept: one `name value` a line.
    pub fn text(&self) -> String {
        format!(
            "next {}\nlatest {}\ntold {}\nat {}\n",
            self.next, self.latest, self.told, self.at
        )
    }

    /// From its file's text; what can't be read is left out (an empty or older file: look now).
    pub fn parse(text: &str) -> Self {
        let mut looked = Self::default();
        for line in text.lines() {
            let Some((name, value)) = line.trim().split_once(' ') else {
                continue;
            };
            let value = value.trim();
            match name {
                "next" => looked.next = value.parse().unwrap_or(0),
                "latest" if numbered(value) => looked.latest = value.to_owned(),
                "told" if numbered(value) => looked.told = value.to_owned(),
                "at" => looked.at = value.parse().unwrap_or(0),
                _ => {}
            }
        }
        looked
    }
}

/// Whether to look now, at `now`, the next look being due at `next`. A next look further off than any wait Isle
/// sets means the clock was put back since: looked now, rather than not for days.
pub fn due(next: u64, now: u64) -> bool {
    now >= next || next > now.saturating_add(DAY + HOUR)
}

/// How long until the next look: a day after a look that found the newest release complete; an hour after one that
/// found a newer release still being uploaded, or failed (longer if GitHub asked for it, `retry_after` seconds,
/// though never past a day).
pub fn wait(found: bool, uploading: bool, retry_after: u64) -> u64 {
    match (found, uploading) {
        (true, false) => DAY,
        (true, true) => HOUR,
        (false, _) => retry_after.clamp(HOUR, DAY),
    }
}

/// The SHA-256 in a setup's published `.sha256` file (`<64 hex digits>  <file>`, as the release workflow and
/// `sha256sum` write it), lower case; `None` when it isn't one, or names another file.
pub fn checksum(text: &str, file: &str) -> Option<String> {
    let mut words = text.trim_start_matches('\u{feff}').split_whitespace();
    let hash = words.next()?.to_ascii_lowercase();
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match words.next() {
        None => Some(hash),
        Some(name) if name.trim_start_matches('*') == file => Some(hash),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_between_looks_reads_back() {
        let looked = Looked {
            next: 1_790_000_000,
            latest: "1.9.0".into(),
            told: "1.8.1".into(),
            at: 1_789_990_000,
        };
        // A file from before `at` was kept reads as never answered.
        assert_eq!(Looked::parse("next 5\nlatest 1.9.0\ntold 1.9.0\n").at, 0);
        assert_eq!(Looked::parse(&looked.text()), looked);
        // An older file, an empty one, or one with odd versions: nothing, so Isle looks now.
        assert_eq!(Looked::parse("1790000000 ok\n"), Looked::default());
        assert_eq!(Looked::parse(""), Looked::default());
        let odd = Looked::parse("next 5\nlatest ../../x\ntold 1.9\n");
        assert_eq!(
            (odd.next, odd.latest.as_str(), odd.told.as_str()),
            (5, "", "")
        );
        assert!(numbered("1.10.0"));
        assert!(!numbered("1.9.0-beta.1"));
        assert!(!numbered("v1.9.0"));
    }

    #[test]
    fn looks_once_a_day_and_soon_after_a_failure() {
        let now = 1_790_000_000;
        assert!(due(0, now));
        assert!(due(now, now));
        assert!(!due(now + DAY, now));
        // The clock put back by days: looked now.
        assert!(due(now + 3 * DAY, now));
        assert_eq!(wait(true, false, 0), DAY);
        assert_eq!(wait(true, true, 0), HOUR);
        assert_eq!(wait(false, false, 0), HOUR);
        assert_eq!(wait(false, false, 2 * HOUR), 2 * HOUR);
        assert_eq!(wait(false, false, 30 * DAY), DAY);
    }

    #[test]
    fn checksums_are_read_from_their_file() {
        let hash = "ab".repeat(32);
        let file = "isle-1.9.0-windows-x64-setup.exe";
        assert_eq!(
            checksum(&format!("{hash}  {file}"), file),
            Some(hash.clone())
        );
        assert_eq!(
            checksum(
                &format!("\u{feff}{}  *{file}\r\n", hash.to_uppercase()),
                file
            ),
            Some(hash.clone())
        );
        assert_eq!(checksum(&hash, file), Some(hash.clone()));
        assert_eq!(checksum(&format!("{hash}  other.exe"), file), None);
        assert_eq!(checksum("Not Found", file), None);
        assert_eq!(checksum(&hash[..63], file), None);
        assert_eq!(checksum("", file), None);
    }

    #[test]
    fn versions_have_four_numbers() {
        assert_eq!(version("1.8.0"), "1.8.0.0");
        assert_eq!(version("1.9.0-beta.1"), "1.9.0.0");
        assert_eq!(version("2.0"), "2.0.0.0");
        assert_eq!(version("1.2.3.4.5"), "1.2.3.4");
        assert_eq!(version("x"), "0.0.0.0");
        assert_eq!(
            version_of("zickrian.Isle_1.8.0.0_neutral__8wekyb3d8bbwe"),
            Some("1.8.0.0")
        );
        assert_eq!(version_of("zickrian.Isle"), None);
    }

    #[test]
    fn paths_become_file_links() {
        assert_eq!(
            file_uri(r"C:\Users\Ann Lee\AppData\Local\Programs\Isle\"),
            "file:///C:/Users/Ann%20Lee/AppData/Local/Programs/Isle/"
        );
        assert_eq!(
            file_uri(r"\\?\C:\Isle #2\100%\Isle-identity.msix"),
            "file:///C:/Isle%20%232/100%25/Isle-identity.msix"
        );
        assert_eq!(file_uri(r"\\server\share\Isle"), "file://server/share/Isle");
    }

    #[test]
    fn tried_reads_back() {
        let tried = Tried {
            version: "1.8.0.0".into(),
            registered: true,
        };
        assert_eq!(Tried::parse(&tried.text()), Some(tried));
        assert_eq!(Tried::parse("1.8.0.0\nmaybe\n"), None);
        assert_eq!(Tried::parse(""), None);
    }

    #[test]
    fn registers_once_per_version() {
        let ours = "1.9.0.0";
        // Already Isle's own version: nothing.
        assert_eq!(plan(Some(ours), ours, true, None), Plan::Nothing);
        // No package beside it (a build): nothing.
        assert_eq!(plan(None, ours, false, None), Plan::Nothing);
        // None yet: register, then start again.
        assert_eq!(
            plan(None, ours, true, None),
            Plan::Register { start_again: true }
        );
        // An older one: register the new one, which waits for this Isle to close.
        assert_eq!(
            plan(Some("1.8.0.0"), ours, true, None),
            Plan::Register { start_again: false }
        );
        // Tried at this version, however it went: never again (no loop).
        for registered in [true, false] {
            let tried = Tried {
                version: ours.into(),
                registered,
            };
            assert_eq!(plan(None, ours, true, Some(&tried)), Plan::Nothing);
        }
        // Tried at an older version: this one is tried.
        let older = Tried {
            version: "1.8.0.0".into(),
            registered: false,
        };
        assert_eq!(
            plan(None, ours, true, Some(&older)),
            Plan::Register { start_again: true }
        );
    }

    #[test]
    fn says_why_there_is_none() {
        assert_eq!(status(Some("1.8.0.0"), true, true), Status::Present);
        assert_eq!(status(Some("1.8.0.0"), false, true), Status::Present);
        assert_eq!(status(None, false, true), Status::NotInstalled);
        assert_eq!(status(None, true, true), Status::Refused);
        // Unsigned, the identity comes only from Developer Mode's registration.
        assert_eq!(status(Some("1.8.0.0"), false, false), Status::Present);
        assert_eq!(status(None, false, false), Status::Unsigned);
        assert_eq!(status(None, true, false), Status::Unsigned);
    }

    #[test]
    fn the_package_s_manifest_has_these_names() {
        let manifest = include_str!("../../../packaging/windows/identity/AppxManifest.xml");
        assert!(manifest.contains(&format!("Name=\"{NAME}\"")));
        // A signed release's is its certificate's, written in by the release workflow.
        if !SIGNED {
            assert!(manifest.contains(&format!("Publisher=\"{PUBLISHER}\"")));
        }
        assert!(manifest.contains(&format!(
            "<Application Id=\"{APP_ID}\" Executable=\"isle.exe\""
        )));
        for capability in ["runFullTrust", "userNotificationListener", "appointments"] {
            assert!(manifest.contains(&format!("Capability Name=\"{capability}\"")));
        }
    }

    #[test]
    fn the_publisher_is_one_windows_takes() {
        // A certificate's subject: Windows won't start isle.exe with the unsigned packages' OID in its manifest.
        assert!(PUBLISHER.starts_with("CN="));
        assert!(!PUBLISHER.contains("OID."));
        assert_eq!(
            SIGNED,
            option_env!("ISLE_PUBLISHER").is_some_and(|p| !p.is_empty())
        );
    }
}
