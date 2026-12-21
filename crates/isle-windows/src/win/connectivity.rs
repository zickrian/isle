// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use windows::Networking::Connectivity::{
    NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler,
};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, PowerRegisterSuspendResumeNotification,
};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;
use windows::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
    PostMessageW, WM_APP,
};

use super::App;
use super::alert::{Alert, Lead};
use super::osd::Trail;
use crate::osd::STATUS_MS;

/// What the watcher sends the island's window when the network dropped.
pub const MESSAGE: u32 = WM_APP + 37;
/// Changes come several at a time; one look once they have stopped this long (SETTLE in isled's system watch).
const SETTLE: Duration = Duration::from_millis(800);
/// Wi-Fi's signal moves with no change Windows tells of: looked at this often while on Wi-Fi.
const SIGNAL_EVERY: Duration = Duration::from_secs(20);
/// Asleep longer than this between two looks (the time Windows counts with and without sleep drifting apart):
/// it slept.
const SLEPT_MS: u64 = 2000;

/// Sleeps and wakes counted, from Windows' power notification.
static SLEEPS: AtomicU32 = AtomicU32::new(0);

pub struct Service {
    window: usize,
    offline: std::sync::Arc<AtomicBool>,
    /// The network as it is now, as its thread last saw it (a `Network`).
    network: std::sync::Arc<AtomicU8>,
    started: bool,
}

/// The network Windows is on: none, a wireless one with the arcs its signal lights (`bar::wifi_arcs`), or another
/// (a cable).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Network {
    None,
    Wireless(u8),
    Wired,
}

impl Network {
    /// As one number, for the thread to share: none 0, a cable 1, Wi-Fi 2 and up by its arcs.
    fn code(self) -> u8 {
        match self {
            Network::None => 0,
            Network::Wired => 1,
            Network::Wireless(arcs) => 2 + arcs.min(3),
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            0 => Network::None,
            1 => Network::Wired,
            code => Network::Wireless(code - 2),
        }
    }
}

impl Service {
    pub fn start(hwnd: HWND) -> Self {
        Self {
            window: hwnd.0 as usize,
            offline: Default::default(),
            network: std::sync::Arc::new(AtomicU8::new(Network::Wired.code())),
            started: false,
        }
    }

    /// Starts listening to the network, once.
    pub fn watch(&mut self) {
        if std::mem::replace(&mut self.started, true) {
            return;
        }
        let (window, offline, network) = (self.window, self.offline.clone(), self.network.clone());
        let _ = std::thread::Builder::new()
            .name("isle-network".into())
            .stack_size(256 * 1024)
            .spawn(move || run(window, &offline, &network));
    }

    /// The network now (the top bar's sign); a cable's until the first look.
    pub fn network(&self) -> Network {
        Network::from_code(self.network.load(Ordering::Relaxed))
    }

    /// Whether it dropped since the last look.
    fn take(&self) -> bool {
        self.offline.swap(false, Ordering::Relaxed)
    }
}

fn run(window: usize, offline: &AtomicBool, network: &AtomicU8) {
    unsafe {
        if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
            return;
        }
    }
    let (changed, changes) = channel();
    let handler = NetworkStatusChangedEventHandler::new(move |_| {
        let _ = changed.send(());
        Ok(())
    });
    if NetworkInformation::NetworkStatusChanged(&handler).is_err() {
        return;
    }
    count_sleeps();
    let tell = || unsafe {
        let _ = PostMessageW(Some(HWND(window as *mut _)), MESSAGE, WPARAM(0), LPARAM(0));
    };
    network.store(look().code(), Ordering::Relaxed);
    tell();
    let mut before = Some(connected());
    let mut sleeps = (SLEEPS.load(Ordering::Relaxed), asleep_ms());
    loop {
        match changes.recv_timeout(SIGNAL_EVERY) {
            Ok(()) => {}
            Err(RecvTimeoutError::Timeout) => {
                if matches!(
                    Network::from_code(network.load(Ordering::Relaxed)),
                    Network::Wireless(_)
                ) {
                    let now = look().code();
                    if network.swap(now, Ordering::Relaxed) != now {
                        tell();
                    }
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
        while changes.recv_timeout(SETTLE).is_ok() {}
        let now = connected();
        let after = (SLEEPS.load(Ordering::Relaxed), asleep_ms());
        if after.0 != sleeps.0 || after.1.saturating_sub(sleeps.1) > SLEPT_MS {
            before = None;
        }
        sleeps = after;
        if crate::osd::went_offline(before, now) {
            offline.store(true, Ordering::Relaxed);
        }
        // Told of every change: the top bar's sign follows it, the alert only a drop (`take`).
        network.store(look().code(), Ordering::Relaxed);
        tell();
        before = Some(now);
    }
}

/// Whether Windows has a connection: to the internet, or at least the local network.
fn connected() -> bool {
    NetworkInformation::GetInternetConnectionProfile()
        .and_then(|profile| profile.GetNetworkConnectivityLevel())
        .is_ok_and(|level| level != NetworkConnectivityLevel::None)
}

/// The network Windows is on now.
pub(super) fn look() -> Network {
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else {
        return Network::None;
    };
    if !profile
        .GetNetworkConnectivityLevel()
        .is_ok_and(|level| level != NetworkConnectivityLevel::None)
    {
        Network::None
    } else if profile.IsWlanConnectionProfile().unwrap_or(false) {
        let bars = profile.GetSignalBars().and_then(|bars| bars.Value()).ok();
        Network::Wireless(crate::bar::wifi_arcs(bars))
    } else {
        Network::Wired
    }
}

/// How long the computer has slept since it started, in ms: the time counted with sleep less the time without.
fn asleep_ms() -> u64 {
    let mut awake = 0u64;
    unsafe {
        let _ = QueryUnbiasedInterruptTime(&mut awake);
        GetTickCount64().saturating_sub(awake / 10_000)
    }
}

/// Counts each sleep and wake in SLEEPS, from Windows' power notification (no window needed).
fn count_sleeps() {
    unsafe extern "system" fn told(
        _: *const core::ffi::c_void,
        kind: u32,
        _: *const core::ffi::c_void,
    ) -> u32 {
        if [PBT_APMSUSPEND, PBT_APMRESUMESUSPEND, PBT_APMRESUMEAUTOMATIC].contains(&kind) {
            SLEEPS.fetch_add(1, Ordering::Relaxed);
        }
        0
    }
    // Windows keeps the parameters for as long as Isle runs.
    let parameters = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(told),
        Context: std::ptr::null_mut(),
    }));
    let mut registration = std::ptr::null_mut();
    unsafe {
        let _ = PowerRegisterSuspendResumeNotification(
            DEVICE_NOTIFY_CALLBACK,
            HANDLE((parameters as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS).cast()),
            &mut registration,
        );
    }
}

impl App {
    /// The network dropped: "Offline", as GNOME says it, unless its alert is off or a focus session holds alerts
    /// back (GNOME's Do Not Disturb in `_postSystemAlert`).
    pub(super) fn online_message(&mut self) {
        self.bar_menu_refresh(false);
        self.bar_follow();
        if !self.online.take() || !self.settings.alert_network || self.quiet() {
            return;
        }
        self.post(Alert {
            key: "network",
            // GNOME's `network-wireless-offline` icon, in Isle's own style (OWN_ICONS in widgets.js).
            lead: Lead::Icon("isle-wifi-off-symbolic"),
            title: "Offline".to_owned(),
            subtitle: "The network connection was lost".to_owned(),
            tone: Some(crate::look::RED),
            action: None,
            millis: STATUS_MS,
            page: None,
            trail: Trail::None,
            ..Default::default()
        });
    }
}
