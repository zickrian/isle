// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use windows::Devices::Bluetooth::{BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::{
    DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher,
    DeviceWatcherStatus,
};
use windows::Foundation::{IPropertyValue, PropertyType, TypedEventHandler};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, HPOWERNOTIFY, RegisterPowerSettingNotification, SYSTEM_POWER_STATUS,
    UnregisterPowerSettingNotification,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_WINDOW_HANDLE, KillTimer, PBT_APMPOWERSTATUSCHANGE, PBT_APMRESUMEAUTOMATIC,
    PBT_POWERSETTINGCHANGE, PostMessageW, SetTimer, WM_APP, WM_POWERBROADCAST,
};
use windows::core::{GUID, HSTRING, IInspectable, Interface};

use super::App;
use super::alert::{Alert, Lead};
use super::island::now_ms;
use super::pages::Kind;
use super::pages::devices::Ask;
use super::privacy::Privacy;
use crate::devices::{
    Battery, Bluetooth, Device, Event, Power, Told, Tone, appearance_icon, class_icon, device_icon,
    device_told, power_told,
};
use crate::look;

/// What its work off the island's thread sends the island's window: the Bluetooth devices changed (its wParam
/// BLUETOOTH), or what the privacy dots show (PRIVACY).
pub const MESSAGE: u32 = WM_APP + 11;
const BLUETOOTH: usize = 0;
const PRIVACY: usize = 1;
/// Its timers' ids on the island's window: a connected device's wait to be told of, and a list Windows stopped
/// being looked at again.
pub const TIMERS: [usize; 2] = [20, 21];
const RESTART_MS: u32 = 60_000;

/// GUID_ACDC_POWER_SOURCE and GUID_BATTERY_PERCENTAGE_REMAINING (winnt.h): the charger and the level, each told
/// to the island's window as it changes.
const POWER_SOURCE: GUID = GUID::from_u128(0x5d3e9a59_e9d5_4b00_a6bd_ff34ff516548);
const PERCENTAGE: GUID = GUID::from_u128(0xa7ad8041_b45a_4cae_87a3_eecbb468a9e1);

/// The device property a Bluetooth device's battery is kept in (DEVPKEY_Bluetooth_Battery), and the properties
/// asked of each paired device: whether it is connected, its container, and its kind.
const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const CONTAINER: &str = "System.Devices.Aep.ContainerId";
const MAJOR: &str = "System.Devices.Aep.Bluetooth.Cod.Major";
const MINOR: &str = "System.Devices.Aep.Bluetooth.Cod.Minor";
const APPEARANCE: &str = "System.Devices.Aep.Bluetooth.Le.Appearance";

pub struct Service {
    hwnd: HWND,
    /// What Windows' lists have said, shared with the threads it calls on.
    seen: Arc<Mutex<Seen>>,
    /// The lists of paired devices (classic, Bluetooth LE), while they are watched.
    watchers: Vec<DeviceWatcher>,
    bluetooth: Bluetooth,
    power: Power,
    notices: Vec<HPOWERNOTIFY>,
    /// The camera's and the microphone's record, watched while the privacy dots are on.
    privacy: Option<Privacy>,
}

/// A paired device as Windows lists it.
struct Endpoint {
    info: DeviceInformation,
    /// Its container's id ("{…}"): its other parts', its battery's.
    container: Option<String>,
    connected: bool,
    name: String,
    icon: &'static str,
}

#[derive(Default)]
struct Seen {
    endpoints: HashMap<String, Endpoint>,
    /// Each connected device's battery, by container.
    batteries: HashMap<String, u8>,
    /// A list of each connected device's parts, reading its battery, by container.
    parts: HashMap<String, DeviceWatcher>,
    /// Each list of paired devices has given what it knew at the start (or could not be made).
    complete: [bool; 2],
    /// A list Windows stopped by itself (its Bluetooth service restarted, say).
    stopped: bool,
}

impl Service {
    /// Starts it for the island's window `hwnd`, its files in `dir` (beside Settings).
    pub fn start(hwnd: HWND, dir: &Path) -> Self {
        let _ = dir;
        let notices = [POWER_SOURCE, PERCENTAGE]
            .iter()
            .filter_map(|guid| unsafe {
                RegisterPowerSettingNotification(HANDLE(hwnd.0), guid, DEVICE_NOTIFY_WINDOW_HANDLE)
                    .ok()
            })
            .collect();
        let mut power = Power::default();
        power.reading(now_ms(), read_battery());
        Self {
            hwnd,
            seen: Arc::default(),
            watchers: Vec::new(),
            bluetooth: Bluetooth::default(),
            power,
            notices,
            privacy: None,
        }
    }

    /// Whether an app uses the microphone now, as far as it is watched (the top bar's sign).
    pub fn microphone(&self) -> bool {
        self.privacy
            .as_ref()
            .is_some_and(|privacy| privacy.now().microphone)
    }

    /// The apps using the microphone now, by their key in Windows' record (`Privacy::microphone_apps`).
    pub fn microphone_apps(&self) -> Vec<(String, bool)> {
        self.privacy
            .as_ref()
            .map(Privacy::microphone_apps)
            .unwrap_or_default()
    }

    /// Watches what uses the camera and the microphone while `on` (the privacy dots or the top bar's microphone
    /// shown), and nothing otherwise.
    fn watch_privacy(&mut self, on: bool) {
        if on != self.privacy.is_some() {
            self.privacy = on.then(|| Privacy::start(self.hwnd, MESSAGE, PRIVACY));
        }
    }

    /// Watches the paired devices (or stops): only while the page or a Bluetooth alert wants them.
    fn watch(&mut self, on: bool) {
        if on == !self.watchers.is_empty() {
            return;
        }
        if !on {
            for watcher in self.watchers.drain(..) {
                let _ = watcher.Stop();
            }
            let parts: Vec<_> = self
                .seen
                .lock()
                .map(|mut seen| seen.parts.drain().map(|(_, w)| w).collect())
                .unwrap_or_default();
            for watcher in parts {
                let _ = watcher.Stop();
            }
            // News still on its way from the lists stopped goes to what they shared, no longer read.
            self.seen = Arc::default();
            self.bluetooth = Bluetooth::default();
            return;
        }
        let window = self.hwnd.0 as isize;
        let lists = [
            (
                BluetoothDevice::GetDeviceSelectorFromPairingState(true),
                [CONNECTED, CONTAINER, MAJOR, MINOR].as_slice(),
            ),
            (
                BluetoothLEDevice::GetDeviceSelectorFromPairingState(true),
                [CONNECTED, CONTAINER, APPEARANCE].as_slice(),
            ),
        ];
        for (list, (selector, properties)) in lists.into_iter().enumerate() {
            let start = |selector: &HSTRING, properties: &[&str]| {
                let watcher = endpoint_watcher(selector, properties)?;
                follow_endpoints(&watcher, list, window, self.seen.clone()).ok()?;
                watcher.Start().ok()?;
                Some(watcher)
            };
            // A Windows without one of the kind's properties: asked again for what every one has.
            let started = selector.ok().and_then(|selector| {
                start(&selector, properties).or_else(|| start(&selector, &[CONNECTED, CONTAINER]))
            });
            match started {
                Some(watcher) => self.watchers.push(watcher),
                // No Bluetooth here (or no list to be had): nothing waits on it.
                None => {
                    if let Ok(mut seen) = self.seen.lock() {
                        seen.complete[list] = true;
                    }
                }
            }
        }
        // Neither list could be made: watched as far as it can be.
        if self.watchers.is_empty()
            && let Ok(mut seen) = self.seen.lock()
        {
            seen.complete = [true, true];
        }
    }

    /// The connected devices as Windows says now (one per container), and whether it has said all it knew.
    fn connected(&self) -> (Vec<Device>, bool) {
        let Ok(seen) = self.seen.lock() else {
            return (Vec::new(), false);
        };
        let mut devices: Vec<Device> = Vec::new();
        let mut ids: Vec<&String> = seen.endpoints.keys().collect();
        ids.sort();
        for id in ids {
            let endpoint = &seen.endpoints[id];
            if !endpoint.connected {
                continue;
            }
            let key = endpoint.container.clone().unwrap_or_else(|| id.clone());
            if devices.iter().any(|device| device.id == key) {
                continue;
            }
            devices.push(Device {
                battery: endpoint
                    .container
                    .as_ref()
                    .and_then(|container| seen.batteries.get(container).copied()),
                id: key,
                name: endpoint.name.clone(),
                icon: endpoint.icon,
            });
        }
        (devices, seen.complete.iter().all(|done| *done))
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.watch(false);
        for notice in self.notices.drain(..) {
            unsafe {
                let _ = UnregisterPowerSettingNotification(notice);
            }
        }
    }
}

/// A list of the devices `selector` names, with `properties` asked of each.
fn endpoint_watcher(selector: &HSTRING, properties: &[&str]) -> Option<DeviceWatcher> {
    let asked: Vec<HSTRING> = properties.iter().map(|p| HSTRING::from(*p)).collect();
    DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
        selector,
        &windows_collections::IIterable::<HSTRING>::from(asked),
        DeviceInformationKind::AssociationEndpoint,
    )
    .ok()
}

/// Keeps `seen` up to date with list `list`'s news, and tells the island's window.
fn follow_endpoints(
    watcher: &DeviceWatcher,
    list: usize,
    window: isize,
    seen: Arc<Mutex<Seen>>,
) -> windows::core::Result<()> {
    let added = seen.clone();
    watcher.Added(&TypedEventHandler::new(
        move |_, info: windows::core::Ref<DeviceInformation>| {
            if let Some(info) = info.as_ref()
                && let Ok(id) = info.Id()
            {
                let endpoint = endpoint(info.clone());
                changed(&added, window, |seen| {
                    seen.endpoints.insert(id.to_string_lossy(), endpoint);
                });
            }
            Ok(())
        },
    ))?;
    let updated = seen.clone();
    watcher.Updated(&TypedEventHandler::new(
        move |_, update: windows::core::Ref<DeviceInformationUpdate>| {
            if let Some(update) = update.as_ref()
                && let Ok(id) = update.Id()
            {
                changed(&updated, window, |seen| {
                    if let Some(known) = seen.endpoints.remove(&id.to_string_lossy()) {
                        let _ = known.info.Update(update);
                        seen.endpoints
                            .insert(id.to_string_lossy(), endpoint(known.info));
                    }
                });
            }
            Ok(())
        },
    ))?;
    let removed = seen.clone();
    watcher.Removed(&TypedEventHandler::new(
        move |_, update: windows::core::Ref<DeviceInformationUpdate>| {
            if let Some(update) = update.as_ref()
                && let Ok(id) = update.Id()
            {
                changed(&removed, window, |seen| {
                    seen.endpoints.remove(&id.to_string_lossy());
                });
            }
            Ok(())
        },
    ))?;
    let completed = seen.clone();
    watcher.EnumerationCompleted(&TypedEventHandler::new(move |_, _| {
        if let Ok(mut seen) = completed.lock() {
            seen.complete[list] = true;
        }
        tell(window);
        Ok(())
    }))?;
    watcher.Stopped(&TypedEventHandler::new(
        move |sender: windows::core::Ref<DeviceWatcher>, _| {
            // Stopped by Windows rather than by Isle: looked at again in a while.
            let aborted = sender
                .as_ref()
                .and_then(|watcher| watcher.Status().ok())
                .is_some_and(|status| status == DeviceWatcherStatus::Aborted);
            if aborted && let Ok(mut seen) = seen.lock() {
                seen.complete[list] = true;
                seen.stopped = true;
                tell(window);
            }
            Ok(())
        },
    ))?;
    Ok(())
}

/// A paired device as `info` describes it.
fn endpoint(info: DeviceInformation) -> Endpoint {
    let properties = info.Properties().ok();
    let value = |key: &str| -> Option<IPropertyValue> {
        let value: IInspectable = properties.as_ref()?.Lookup(&HSTRING::from(key)).ok()?;
        value.cast().ok()
    };
    let number = |key: &str| value(key).and_then(|v| number(&v));
    let kind = match (number(MAJOR), number(MINOR), number(APPEARANCE)) {
        (Some(major), Some(minor), _) => class_icon(major, minor),
        (_, _, Some(appearance)) => appearance_icon(appearance),
        _ => None,
    };
    let name = info
        .Name()
        .map(|name| name.to_string_lossy())
        .ok()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "Bluetooth device".into());
    Endpoint {
        connected: value(CONNECTED)
            .and_then(|v| v.GetBoolean().ok())
            .unwrap_or(false),
        container: value(CONTAINER)
            .and_then(|v| v.GetGuid().ok())
            .map(|guid| braced(&guid)),
        name,
        icon: device_icon(kind.unwrap_or("bluetooth")),
        info,
    }
}

/// A whole number from a property, whatever its width.
fn number(value: &IPropertyValue) -> Option<u32> {
    match value.Type().ok()? {
        PropertyType::UInt8 => value.GetUInt8().ok().map(u32::from),
        PropertyType::UInt16 => value.GetUInt16().ok().map(u32::from),
        PropertyType::UInt32 => value.GetUInt32().ok(),
        PropertyType::Int32 => value.GetInt32().ok().and_then(|v| u32::try_from(v).ok()),
        _ => None,
    }
}

/// "{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}", as a query names a container.
fn braced(guid: &GUID) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        guid.data1,
        guid.data2,
        guid.data3,
        guid.data4[0],
        guid.data4[1],
        guid.data4[2],
        guid.data4[3],
        guid.data4[4],
        guid.data4[5],
        guid.data4[6],
        guid.data4[7]
    )
}

/// `change` made to what is seen; then each connected device's battery read (a list of its present parts with the
/// battery property) and those no longer connected let go, those lists started and stopped once `seen` is free again.
fn changed(shared: &Arc<Mutex<Seen>>, window: isize, change: impl FnOnce(&mut Seen)) {
    let (start, stop) = {
        let Ok(mut seen) = shared.lock() else {
            return;
        };
        change(&mut seen);
        let wanted: Vec<String> = seen
            .endpoints
            .values()
            .filter(|endpoint| endpoint.connected)
            .filter_map(|endpoint| endpoint.container.clone())
            .collect();
        let gone: Vec<String> = seen
            .parts
            .keys()
            .filter(|container| !wanted.contains(container))
            .cloned()
            .collect();
        let mut stop = Vec::new();
        for container in gone {
            stop.extend(seen.parts.remove(&container));
            seen.batteries.remove(&container);
        }
        let mut start = Vec::new();
        for container in wanted {
            if seen.parts.contains_key(&container) {
                continue;
            }
            if let Some(watcher) = parts_watcher(&container, window, shared.clone()) {
                seen.parts.insert(container, watcher.clone());
                start.push(watcher);
            }
        }
        (start, stop)
    };
    for watcher in stop {
        let _ = watcher.Stop();
    }
    for watcher in start {
        let _ = watcher.Start();
    }
    tell(window);
}

/// A list of `container`'s present parts with their battery, following it as it changes (started by the caller).
fn parts_watcher(container: &str, window: isize, seen: Arc<Mutex<Seen>>) -> Option<DeviceWatcher> {
    let query = HSTRING::from(format!(
        "System.Devices.ContainerId:=\"{container}\" AND System.Devices.Present:=System.StructuredQueryType.Boolean#True"
    ));
    let asked = windows_collections::IIterable::<HSTRING>::from(vec![HSTRING::from(BATTERY)]);
    let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
        &query,
        &asked,
        DeviceInformationKind::Device,
    )
    .ok()?;
    let key = container.to_owned();
    let added = seen.clone();
    watcher
        .Added(&TypedEventHandler::new(
            move |_, info: windows::core::Ref<DeviceInformation>| {
                let level = info
                    .as_ref()
                    .and_then(|info| info.Properties().ok())
                    .and_then(|properties| battery(&properties));
                set_battery(&added, &key, level, window);
                Ok(())
            },
        ))
        .ok()?;
    let key = container.to_owned();
    watcher
        .Updated(&TypedEventHandler::new(
            move |_, update: windows::core::Ref<DeviceInformationUpdate>| {
                let level = update
                    .as_ref()
                    .and_then(|update| update.Properties().ok())
                    .and_then(|properties| battery(&properties));
                set_battery(&seen, &key, level, window);
                Ok(())
            },
        ))
        .ok()?;
    Some(watcher)
}

/// The battery a part's properties hold, 0 to 100.
fn battery(properties: &windows_collections::IMapView<HSTRING, IInspectable>) -> Option<u8> {
    let value: IPropertyValue = properties
        .Lookup(&HSTRING::from(BATTERY))
        .ok()?
        .cast()
        .ok()?;
    number(&value).map(|level| level.min(100) as u8)
}

/// A part said its battery (a part without one says nothing): kept, and told if it changed.
fn set_battery(seen: &Mutex<Seen>, container: &str, level: Option<u8>, window: isize) {
    let Some(level) = level else {
        return;
    };
    let changed = seen.lock().is_ok_and(|mut seen| {
        // Only while the device is still connected (its list may still speak as it stops).
        seen.parts.contains_key(container)
            && seen.batteries.insert(container.to_owned(), level) != Some(level)
    });
    if changed {
        tell(window);
    }
}

/// Tells the island's window the devices changed.
fn tell(window: isize) {
    unsafe {
        let _ = PostMessageW(
            Some(HWND(window as *mut _)),
            MESSAGE,
            WPARAM(BLUETOOTH),
            LPARAM(0),
        );
    }
}

/// The computer's battery now; none without one (a desktop) or when Windows cannot say.
pub(super) fn read_battery() -> Option<Battery> {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    // 128: no battery; 255: unknown.
    if status.BatteryFlag & 128 != 0 || status.BatteryFlag == 255 || status.BatteryLifePercent > 100
    {
        return None;
    }
    let plugged = status.ACLineStatus == 1;
    let percent = f64::from(status.BatteryLifePercent);
    // On the charger, at 100 and no longer charging (8).
    let full = plugged && percent >= 100.0 && status.BatteryFlag & 8 == 0;
    Some(Battery {
        percent,
        plugged,
        full,
    })
}

/// A key for an alert, the same text always the same key (a device's alerts replace each other, two devices'
/// wait their turn). Kept for as long as Isle runs: one per device ever told of.
fn alert_key(text: String) -> &'static str {
    static KEYS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let Ok(mut keys) = KEYS.lock() else {
        return "bluetooth";
    };
    if let Some(key) = keys.iter().find(|key| **key == text) {
        return key;
    }
    let key: &'static str = Box::leak(text.into_boxed_str());
    keys.push(key);
    key
}

/// The alert for what `told` says.
fn alert(told: Told) -> Alert {
    let tone = match told.tone {
        Tone::Good => Some(look::GREEN),
        Tone::Bad => Some(look::RED),
        Tone::Neutral => None,
    };
    let lead = match told.ring {
        Some(_) => Lead::Level {
            icon: told.icon,
            value: told.value,
        },
        None => Lead::Icon(told.icon),
    };
    // The bolt, charging or charged, once bigger and back (alerts.js's `power`).
    let motion = (told.icon == "isle-bolt").then_some(crate::motion::IconMotion::Pulse);
    Alert {
        key: alert_key(told.key),
        lead,
        motion,
        title: told.title,
        subtitle: told.subtitle.into(),
        tone,
        action: None,
        millis: told.millis,
        page: None,
        trail: super::osd::Trail::None,
        ..Default::default()
    }
}

impl App {
    /// A click on its page: none (its cards are only to read).
    pub(super) fn devices_ask(&mut self, ask: Ask) {
        match ask {}
    }

    /// Its MESSAGE came: the devices or the privacy dots changed.
    pub(super) fn devices_message(&mut self, wparam: WPARAM, _lparam: LPARAM) {
        match wparam.0 {
            PRIVACY => self.devices_dots(),
            _ => self.devices_bluetooth(),
        }
    }

    /// One of its TIMERS fired: a device's wait is over, or a stopped list is looked at again.
    pub(super) fn devices_timer(&mut self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), id);
        }
        if id == TIMERS[1] {
            self.devices.watch(false);
            self.devices.watch(self.devices_wanted());
        }
        self.devices_bluetooth();
    }

    /// Settings changed (or Isle started): the page on or off, the dots, and whether Bluetooth is
    /// watched at all.
    pub(super) fn devices_settings(&mut self) {
        let was = self.island.devices.available();
        self.island.devices.on = self.settings.devices_page;
        let wanted = self.devices_wanted();
        self.devices.watch(wanted);
        self.devices.watch_privacy(
            self.settings.privacy_indicators || crate::bar::parts(&self.settings).microphone,
        );
        if !wanted {
            self.island.devices.devices.clear();
        }
        if was != self.island.devices.available() {
            self.island.changed(&self.graphics, &self.settings);
        }
        self.devices_dots();
    }

    /// Whether Bluetooth is watched: for the page, or for an alert about a device.
    fn devices_wanted(&self) -> bool {
        self.settings.devices_page
            || self.settings.alert_bluetooth
            || self.settings.alert_bluetooth_battery
    }

    /// Windows said something about power (the charger, the level, waking up): the battery read again, and told
    /// of as GNOME does.
    pub(super) fn devices_system(&mut self, message: u32, wparam: WPARAM, _lparam: LPARAM) {
        if message != WM_POWERBROADCAST
            || !matches!(
                wparam.0 as u32,
                PBT_APMPOWERSTATUSCHANGE | PBT_POWERSETTINGCHANGE | PBT_APMRESUMEAUTOMATIC
            )
        {
            return;
        }
        self.bar_menu_refresh(false);
        let event = self.devices.power.reading(now_ms(), read_battery());
        if let Some(event) = event
            && self.settings.alert_power
        {
            self.post(alert(power_told(event)));
        }
    }

    /// The privacy dots as Windows' record says and Settings shows them.
    fn devices_dots(&mut self) {
        let dots = self
            .devices
            .privacy
            .as_ref()
            .map(Privacy::now)
            .unwrap_or_default()
            .shown(self.settings.privacy_indicators);
        let _ = self.island.set_dots(&self.graphics, dots, &self.settings);
        self.follow_ticks();
        // The bar's microphone shows whether it is muted while in use; its card lists who uses it.
        self.bar.microphone_muted = self
            .devices
            .microphone()
            .then(super::audio::microphone_muted)
            .flatten();
        self.bar_menu_refresh(false);
        self.bar_follow();
    }

    /// The Bluetooth devices changed: the page, the alerts, and the next device's wait.
    fn devices_bluetooth(&mut self) {
        let restart = self
            .devices
            .seen
            .lock()
            .map(|mut seen| std::mem::take(&mut seen.stopped))
            .unwrap_or(false);
        if restart {
            unsafe {
                SetTimer(Some(self.island.hwnd), TIMERS[1], RESTART_MS, None);
            }
        }
        if self.devices.watchers.is_empty() {
            return;
        }
        let now = now_ms();
        let (connected, complete) = self.devices.connected();
        let events = self.devices.bluetooth.update(now, &connected, complete);
        for event in &events {
            let wanted = match event {
                Event::Connected(_) | Event::Disconnected(_) => self.settings.alert_bluetooth,
                Event::Low(_) => self.settings.alert_bluetooth_battery,
            };
            if wanted {
                self.post(alert(device_told(event)));
            }
        }
        match self.devices.bluetooth.next_due() {
            Some(due) => unsafe {
                SetTimer(
                    Some(self.island.hwnd),
                    TIMERS[0],
                    (due - now).clamp(10, 60_000) as u32,
                    None,
                );
            },
            None => unsafe {
                let _ = KillTimer(Some(self.island.hwnd), TIMERS[0]);
            },
        }
        let devices = self.devices.bluetooth.devices().to_vec();
        if devices == self.island.devices.devices {
            return;
        }
        let was = self.island.devices.available();
        self.island.devices.devices = devices;
        // Redrawn only where it shows: its tab came or went, or its page is open.
        if was != self.island.devices.available() || self.island.shows_data(Kind::Devices) {
            self.island.changed(&self.graphics, &self.settings);
        }
    }
}
