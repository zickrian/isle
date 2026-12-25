// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::sync::Arc;
use std::time::Duration;

use log::warn;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use zbus::object_server::InterfaceRef;
use zbus::{fdo, interface};

use isle_core::release::{self, Platform, Release, is_newer};

use crate::clock::{now_ms, wait_until};
use crate::store::Store;

/// The newest releases, newest first: enough to find the newest for Linux past any for another system.
const RELEASES: &str = "https://api.github.com/repos/zickrian/isle/releases?per_page=30";
const EVERY_MS: i64 = 24 * 3600 * 1000;
/// After a failed look (offline), the next is this much sooner.
const RETRY_MS: i64 = 3600 * 1000;
const TIMEOUT: Duration = Duration::from_secs(15);

/// When it last looked, kept across restarts so a login is no reason to ask again; and which isled looked (an
/// answer an older Isle found, by its own rules, is looked for again).
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Checked {
    at_ms: i64,
    latest: String,
    by: String,
}

impl Checked {
    /// Whether the last look still counts: this Isle's, and not from a clock that was ahead then (none would be
    /// due until that time came).
    fn stands(&self, now: i64) -> bool {
        self.by == env!("CARGO_PKG_VERSION") && self.at_ms <= now
    }
}

/// The Updates1 D-Bus object: the switch from Settings and the newer version found.
pub struct UpdatesService {
    enabled: bool,
    latest: String,
    wake: Arc<Notify>,
}

impl UpdatesService {
    /// Starts off; the returned `Notify` wakes `run` when Settings change.
    pub fn new() -> (Self, Arc<Notify>) {
        let wake = Arc::new(Notify::new());
        let service = Self {
            enabled: false,
            latest: String::new(),
            wake: wake.clone(),
        };
        (service, wake)
    }
}

#[interface(name = "io.github.zickrian.isle.Updates1")]
impl UpdatesService {
    /// Whether to look (Settings); off until the extension says so.
    fn set_enabled(&mut self, enabled: bool) -> fdo::Result<()> {
        self.enabled = enabled;
        self.wake.notify_one();
        Ok(())
    }

    /// The newest release's version ("0.8.0") when it is newer than this isled; empty otherwise.
    #[zbus(property)]
    fn latest(&self) -> String {
        self.latest.clone()
    }
}

/// Looks now and then while enabled; sleeps otherwise.
pub async fn run(iface: InterfaceRef<UpdatesService>, wake: Arc<Notify>) {
    let mut store: Store<Checked> = Store::new("updates");
    let mut checked = store.load();
    if !checked.stands(now_ms()) {
        checked.at_ms = 0;
    }
    loop {
        let enabled = iface.get().await.enabled;
        if !enabled {
            publish(&iface, String::new()).await;
            wake.notified().await;
            continue;
        }
        if now_ms() - checked.at_ms >= EVERY_MS {
            let looked = tokio::task::spawn_blocking(latest_release)
                .await
                .ok()
                .flatten();
            checked.at_ms = match looked {
                Some(version) => {
                    checked.latest = version;
                    checked.by = env!("CARGO_PKG_VERSION").to_owned();
                    now_ms()
                }
                None => now_ms() - EVERY_MS + RETRY_MS,
            };
            store.save(&checked);
        }
        let newer = is_newer(&checked.latest, env!("CARGO_PKG_VERSION"));
        publish(
            &iface,
            if newer {
                checked.latest.clone()
            } else {
                String::new()
            },
        )
        .await;
        // Until the next look is due, or Settings change.
        while !wait_until(Some(checked.at_ms + EVERY_MS), &wake).await {
            if !iface.get().await.enabled {
                break;
            }
        }
    }
}

/// Sets the `Latest` property, signalling only when it changed.
async fn publish(iface: &InterfaceRef<UpdatesService>, latest: String) {
    let mut service = iface.get_mut().await;
    if service.latest == latest {
        return;
    }
    service.latest = latest;
    if let Err(err) = service.latest_changed(iface.signal_emitter()).await {
        warn!("could not publish the latest version: {err}");
    }
}

/// The latest release's version, without the "v"; `None` if GitHub could not say.
fn latest_release() -> Option<String> {
    let releases: Vec<Release> = crate::http::get(RELEASES, TIMEOUT)
        .header("User-Agent", concat!("Isle/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut reply| reply.body_mut().read_json())
        .map_err(|err| warn!("could not look for a newer Isle: {err}"))
        .ok()?;
    release::newest(&releases, THIS_SYSTEM)
}

/// The package this computer's updates come as (the one get.sh installs).
const THIS_SYSTEM: Platform = Platform::Linux {
    arch: std::env::consts::ARCH,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computer_takes_the_linux_package() {
        assert_eq!(
            THIS_SYSTEM.package("1.8.0"),
            format!("isle-1.8.0-{}-linux.tar.gz", std::env::consts::ARCH)
        );
    }

    #[test]
    fn a_look_from_the_future_or_an_older_isle_is_done_again() {
        let looked = |by: &str, at_ms| Checked {
            at_ms,
            latest: String::new(),
            by: by.into(),
        };
        let this = env!("CARGO_PKG_VERSION");
        assert!(looked(this, 10).stands(10));
        assert!(!looked(this, 11).stands(10));
        assert!(!looked("0.1.0", 10).stands(10));
    }

    /// One real HTTPS request through isled's own agent (its TLS too):
    /// `cargo test -p isle-daemon a_release_is_found_online -- --ignored`.
    #[test]
    #[ignore = "asks GitHub"]
    fn a_release_is_found_online() {
        let latest = latest_release().expect("GitHub named no release");
        assert!(
            latest.split('.').all(|part| part.parse::<u32>().is_ok()),
            "{latest}"
        );
    }
}
