// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the top bar's menus (`bar_menu.rs`) read and do away from the island's thread: the network, the networks
//! nearby and Wi-Fi's radio, the battery's report, the apps using the microphone with their names and icons; and
//! Wi-Fi switched or a network joined. Each answer is told at the island's window.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Devices::Power::Battery;
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use super::connectivity::Network;
use super::desk::switches;
use crate::quick::{self, BatteryState, Consenting, NetworkState};

/// An answer is waiting: told at the island's window.
pub const MESSAGE: u32 = WM_APP + 0x62;
/// A scan for networks nearby is answered in about this long: read again then.
const SCANNED: Duration = Duration::from_millis(3500);
/// After Wi-Fi switched or a network joined, Windows takes this long to say so.
const SETTLED: Duration = Duration::from_millis(2500);

/// What its thread is asked.
pub enum Work {
    /// The network, its radio and the networks nearby; `scan` asks Wi-Fi to look again first.
    Network {
        scan: bool,
    },
    Battery,
    /// The apps using the microphone (each by its key, and whether a program's), and whether it is muted.
    Microphone(Vec<(String, bool)>),
    WiFi(bool),
    /// Joins a network nearby: by what Windows knows of it (`known`), or as an open one.
    Join(String, bool),
}

/// What it found.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    Network(NetworkState),
    Battery(BatteryState),
    /// The apps using the microphone, each with its name and the key of its icon, and whether it is muted.
    Microphone(Vec<(String, String)>, Option<bool>),
}

#[derive(Default)]
pub struct Quick {
    asks: Option<Sender<Work>>,
    found: Arc<Mutex<Vec<Found>>>,
    /// The apps' icons (PNG), by key.
    logos: Arc<Mutex<HashMap<String, Arc<Vec<u8>>>>>,
}

impl Quick {
    /// Asks its thread for `work`, started on first use; the answer told at `notify`.
    pub fn ask(&mut self, notify: HWND, work: Work) {
        let asks = self.asks.get_or_insert_with(|| {
            let (asks, inbox) = channel::<Work>();
            let (found, logos, notify) =
                (self.found.clone(), self.logos.clone(), notify.0 as isize);
            let _ = std::thread::Builder::new()
                .name("isle-quick".into())
                .spawn(move || run(notify, inbox, &found, &logos));
            asks
        });
        let _ = asks.send(work);
    }

    /// What it found since last asked, oldest first.
    pub fn take(&self) -> Vec<Found> {
        self.found
            .lock()
            .map(|mut found| std::mem::take(&mut *found))
            .unwrap_or_default()
    }

    /// The icon kept under `key`.
    pub fn logo(&self, key: &str) -> Option<Arc<Vec<u8>>> {
        self.logos.lock().ok()?.get(key).cloned()
    }
}

fn run(
    notify: isize,
    inbox: Receiver<Work>,
    found: &Mutex<Vec<Found>>,
    logos: &Mutex<HashMap<String, Arc<Vec<u8>>>>,
) {
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_err() {
            return;
        }
    }
    let tell = |what: Found| {
        if let Ok(mut found) = found.lock() {
            found.push(what);
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(notify as *mut _)), MESSAGE, WPARAM(0), LPARAM(0));
        }
    };
    // Whether Windows lets Isle switch radios: asked once, as Windows remembers the answer.
    let mut allowed: Option<bool> = None;
    let mut names: HashMap<String, String> = HashMap::new();
    while let Ok(work) = inbox.recv() {
        match work {
            Work::Network { scan } => {
                if scan {
                    switches::scan();
                }
                tell(Found::Network(network(&mut allowed)));
                if scan {
                    std::thread::sleep(SCANNED);
                    tell(Found::Network(network(&mut allowed)));
                }
            }
            Work::Battery => {
                if let Some(state) = battery() {
                    tell(Found::Battery(state));
                }
            }
            Work::Microphone(apps) => {
                let apps = apps
                    .into_iter()
                    .map(|(key, program)| app(&key, program, &mut names, logos))
                    .collect();
                tell(Found::Microphone(apps, super::audio::microphone_muted()));
            }
            Work::WiFi(on) => {
                let _ = switches::radio(switches::Radio::WiFi, on);
                tell(Found::Network(network(&mut allowed)));
                std::thread::sleep(SETTLED);
                tell(Found::Network(network(&mut allowed)));
            }
            Work::Join(name, known) => {
                if known {
                    let _ = switches::join(&name);
                } else {
                    let _ = switches::join_open(&name);
                }
                std::thread::sleep(SETTLED);
                tell(Found::Network(network(&mut allowed)));
            }
        }
    }
}

/// The network as it is now.
fn network(allowed: &mut Option<bool>) -> NetworkState {
    let now = super::connectivity::look();
    let profile = NetworkInformation::GetInternetConnectionProfile().ok();
    // Wi-Fi's name as Windows has it connected; its profile's name (the same, nearly always) where it says none.
    let name = profile.as_ref().and_then(|profile| {
        profile
            .WlanConnectionProfileDetails()
            .and_then(|details| details.GetConnectedSsid())
            .or_else(|_| profile.ProfileName())
            .ok()
            .map(|name| name.to_string_lossy())
            .filter(|name| !name.trim().is_empty())
    });
    let radio = Radio::GetRadiosAsync()
        .and_then(|radios| radios.join())
        .ok()
        .and_then(|radios| {
            radios
                .into_iter()
                .find(|radio| radio.Kind().ok() == Some(RadioKind::WiFi))
        });
    let able = *allowed.get_or_insert_with(|| {
        Radio::RequestAccessAsync()
            .and_then(|access| access.join())
            .is_ok_and(|access| access == RadioAccessStatus::Allowed)
    });
    let radio = radio
        .filter(|_| able)
        .and_then(|radio| radio.State().ok())
        .map(|state| state == RadioState::On);
    NetworkState {
        wifi_arcs: match now {
            Network::Wireless(arcs) => Some(arcs),
            _ => None,
        },
        online: now != Network::None,
        name,
        radio,
        nearby: if radio == Some(false) {
            Some(Vec::new())
        } else {
            switches::nearby()
        },
    }
}

/// The battery as Windows says it; none without one.
fn battery() -> Option<BatteryState> {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    // 128: no battery; 255: unknown.
    if status.BatteryFlag & 128 != 0 || status.BatteryFlag == 255 || status.BatteryLifePercent > 100
    {
        return None;
    }
    let report = Battery::AggregateBattery()
        .and_then(|battery| battery.GetReport())
        .ok();
    let read = |value: windows::core::Result<windows::Foundation::IReference<i32>>| {
        value.and_then(|value| value.Value()).ok()
    };
    let to_full = report.and_then(|report| {
        quick::to_full(
            read(report.RemainingCapacityInMilliwattHours()),
            read(report.FullChargeCapacityInMilliwattHours()),
            read(report.ChargeRateInMilliwatts()),
        )
    });
    Some(BatteryState {
        percent: status.BatteryLifePercent,
        plugged: status.ACLineStatus == 1,
        // 8: charging.
        charging: status.BatteryFlag & 8 != 0,
        left: (status.BatteryLifeTime != u32::MAX).then_some(status.BatteryLifeTime),
        to_full,
        // Battery saver on (Windows 10 and 11).
        saver: status.SystemStatusFlag == 1,
    })
}

/// An app using the microphone: its name, and the key its icon is kept under (read once).
fn app(
    key: &str,
    program: bool,
    names: &mut HashMap<String, String>,
    logos: &Mutex<HashMap<String, Arc<Vec<u8>>>>,
) -> (String, String) {
    let (logo_key, name) = match quick::consenting(key, program) {
        Consenting::Program(path) => {
            let name = names
                .entry(path.clone())
                .or_insert_with(|| super::apps::program(&path).1)
                .clone();
            (path, name)
        }
        Consenting::Package(family) => {
            // An app's id is its family and its entry point, "App" for nearly every package.
            let id = format!("{family}!App");
            let name = names
                .entry(family.clone())
                .or_insert_with(|| {
                    super::apps::start_name(&id).unwrap_or_else(|| quick::package_words(&family))
                })
                .clone();
            (id, name)
        }
    };
    let known = logos
        .lock()
        .is_ok_and(|logos| logos.contains_key(&logo_key));
    if !known {
        let logo = if program {
            super::notifications::shell_logo(&logo_key)
        } else {
            super::notifications::start_menu_logo(&logo_key)
        };
        if let (Some(logo), Ok(mut logos)) = (logo, logos.lock()) {
            logos.insert(logo_key.clone(), logo);
        }
    }
    (name, logo_key)
}
