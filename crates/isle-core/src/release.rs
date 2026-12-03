// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Isle's releases on GitHub, for every system Isle runs on: what each release's package for a system is called,
//! and which release is the newest for this one. One release may carry the packages of several systems; a release
//! without this system's package (one for another system only), a draft or a pre-release is passed over, whatever
//! GitHub marks as latest. Linux's update check (isled), its installer (get.sh, the same rule in shell) and the site
//! follow it, and so does Isle for Windows.

use serde::Deserialize;

/// A system Isle runs on, as its packages are named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// Linux (GNOME today, KDE later: the same package), on `arch` ("x86_64", "aarch64").
    Linux { arch: &'static str },
    /// Windows 11 on x64.
    Windows,
}

impl Platform {
    /// The name of version `version`'s package for this system, as the release workflow names it.
    pub fn package(self, version: &str) -> String {
        match self {
            Self::Linux { arch } => format!("isle-{version}-{arch}-linux.tar.gz"),
            Self::Windows => format!("isle-{version}-windows-x64-setup.exe"),
        }
    }
}

/// A release, as GitHub's API lists it (only what is needed).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Release {
    pub tag_name: String,
    pub draft: bool,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Asset {
    pub name: String,
}

/// The version of the newest release in `releases` (GitHub's list, newest first) that is out (no draft, no
/// pre-release), tagged `v<major>.<minor>.<patch>`, and has `platform`'s package.
pub fn newest(releases: &[Release], platform: Platform) -> Option<String> {
    releases.iter().find_map(|release| {
        if release.draft || release.prerelease {
            return None;
        }
        let version = release.tag_name.strip_prefix('v')?;
        let numbered = version.split('.').count() == 3
            && version
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
        let package = platform.package(version);
        (numbered && release.assets.iter().any(|asset| asset.name == package))
            .then(|| version.to_owned())
    })
}

/// Whether version `a` ("1.10.0") is newer than `b` ("1.9.3"), as semantic versions order them: number by number,
/// and a test version below its own release ("1.9.0-beta.1" before "1.9.0"), so one running a test version is
/// offered the release it led to.
pub fn is_newer(a: &str, b: &str) -> bool {
    !a.is_empty() && order(a, b) == std::cmp::Ordering::Greater
}

/// `a` and `b` in semantic versions' order (a build's "+…" not counted).
fn order(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let split = |v: &str| -> (Vec<u64>, Option<String>) {
        let v = v.split('+').next().unwrap_or("");
        let (core, test) = match v.split_once('-') {
            Some((core, test)) => (core, Some(test.to_owned())),
            None => (v, None),
        };
        (
            core.split('.').map(|p| p.parse().unwrap_or(0)).collect(),
            test,
        )
    };
    let ((a_core, a_test), (b_core, b_test)) = (split(a), split(b));
    a_core.cmp(&b_core).then_with(|| match (a_test, b_test) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        // Part by part: numbers as numbers and below words; more parts after the same ones are later.
        (Some(a), Some(b)) => {
            let (a, b): (Vec<&str>, Vec<&str>) = (a.split('.').collect(), b.split('.').collect());
            for (x, y) in a.iter().zip(&b) {
                let by = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if by != Ordering::Equal {
                    return by;
                }
            }
            a.len().cmp(&b.len())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: Platform = Platform::Linux { arch: "x86_64" };

    fn release(tag: &str, assets: &[&str], prerelease: bool) -> Release {
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease,
            assets: assets
                .iter()
                .map(|name| Asset {
                    name: (*name).into(),
                })
                .collect(),
        }
    }

    #[test]
    fn each_system_takes_the_newest_release_with_its_own_package() {
        let releases = [
            release("v1.8.2", &["isle-1.8.2-windows-x64-setup.exe"], false),
            release(
                "v1.9.0",
                &[
                    "isle-1.9.0-x86_64-linux.tar.gz",
                    "isle-1.9.0-windows-x64-setup.exe",
                ],
                true,
            ),
            release("v1.8.1", &["isle-1.8.1-x86_64-linux.tar.gz"], false),
            release(
                "v1.8.0",
                &[
                    "isle-1.8.0-x86_64-linux.tar.gz",
                    "isle-1.8.0-windows-x64-setup.exe",
                ],
                false,
            ),
        ];
        assert_eq!(newest(&releases, LINUX).as_deref(), Some("1.8.1"));
        assert_eq!(
            newest(&releases, Platform::Windows).as_deref(),
            Some("1.8.2")
        );
        assert_eq!(newest(&releases, Platform::Linux { arch: "aarch64" }), None);
    }

    #[test]
    fn odd_tags_and_unfinished_releases_are_passed_over() {
        let releases = [
            release("v1.8.1", &[], false),
            release(
                "windows-v1.8.0",
                &["isle-1.8.0-windows-x64-setup.exe"],
                false,
            ),
            release("v1.8", &["isle-1.8-x86_64-linux.tar.gz"], false),
            release("v1.7.3", &["isle-1.7.3-x86_64-linux.tar.gz"], false),
        ];
        assert_eq!(newest(&releases, LINUX).as_deref(), Some("1.7.3"));
        assert_eq!(newest(&releases, Platform::Windows), None);
        assert_eq!(newest(&[], LINUX), None);
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("0.10.0", "0.9.3"));
        assert!(is_newer("1.0.0", "0.99.0"));
        assert!(!is_newer("0.7.0", "0.7.0"));
        assert!(!is_newer("0.6.9", "0.7.0"));
        assert!(!is_newer("", "0.7.0"));
        // A test version comes before its release, and after the one before.
        assert!(is_newer("1.9.0", "1.9.0-beta.1"));
        assert!(!is_newer("1.9.0-beta.1", "1.9.0"));
        assert!(is_newer("1.9.0-beta.1", "1.8.3"));
        assert!(is_newer("1.9.0-beta.2", "1.9.0-beta.1"));
        assert!(is_newer("1.9.0-beta.10", "1.9.0-beta.9"));
        assert!(is_newer("1.9.0-rc.1", "1.9.0-beta.3"));
        assert!(is_newer("1.9.0-beta.1.1", "1.9.0-beta.1"));
        assert!(!is_newer("1.9.0+build.5", "1.9.0"));
    }

    #[test]
    fn package_names_are_the_release_workflow_s() {
        assert_eq!(LINUX.package("1.8.0"), "isle-1.8.0-x86_64-linux.tar.gz");
        assert_eq!(
            Platform::Windows.package("1.8.0"),
            "isle-1.8.0-windows-x64-setup.exe"
        );
    }
}
