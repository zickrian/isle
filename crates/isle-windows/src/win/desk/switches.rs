// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use windows::Devices::Radios::{Radio as WindowsRadio, RadioAccessStatus, RadioKind, RadioState};
use windows::Win32::Devices::Display::{
    SDC_APPLY, SDC_TOPOLOGY_CLONE, SDC_TOPOLOGY_EXTEND, SDC_TOPOLOGY_EXTERNAL,
    SDC_TOPOLOGY_INTERNAL, SetDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_SUCCESS, FreeLibrary, HANDLE, HMODULE, LPARAM, WPARAM};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole};
use windows::Win32::NetworkManagement::WiFi::{
    DOT11_SSID, WLAN_AVAILABLE_NETWORK_CONNECTED, WLAN_AVAILABLE_NETWORK_HAS_PROFILE,
    WLAN_AVAILABLE_NETWORK_LIST, WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST,
    WLAN_PROFILE_INFO_LIST, dot11_BSS_type_any, dot11_BSS_type_infrastructure,
    wlan_connection_mode_discovery_unsecure, wlan_connection_mode_profile,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Power::{ACCESS_SCHEME, PowerEnumerate, PowerSetActiveScheme};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows::core::{GUID, s, w};

use super::wmi::{self, Wmi};
use super::{pcwstr, reg, wide};
use crate::desk::{self, Outcome, PowerMode, Projection};

/// Where the user's light or dark mode is kept.
const PERSONALIZE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
/// A window that does not answer the word of a changed setting is waited for this long.
const TOLD_MS: u32 = 150;
/// One press of brightness up or down.
const BRIGHTNESS_STEP: i64 = 10;

/// Windows' dark mode on or off, for apps and for the taskbar and Start, told to every window as Windows tells it.
pub fn dark_mode(on: bool) -> Outcome {
    let light = u32::from(!on);
    let said = if on {
        "Dark mode is on."
    } else {
        "Light mode is on."
    };
    let now = ["AppsUseLightTheme", "SystemUsesLightTheme"]
        .map(|name| reg::number(reg::USER, PERSONALIZE, name));
    if now == [Some(light); 2] {
        return Outcome::done(format!("{said} It already was."));
    }
    let set = ["AppsUseLightTheme", "SystemUsesLightTheme"]
        .iter()
        .all(|name| reg::set_number(HKEY_CURRENT_USER, PERSONALIZE, name, light));
    if !set {
        return Outcome::failed("Windows would not take the setting.");
    }
    unsafe {
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            TOLD_MS,
            None,
        );
    }
    Outcome::done(said)
}

/// A radio the assistant switches.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Radio {
    WiFi,
    Bluetooth,
}

impl Radio {
    fn name(self) -> &'static str {
        match self {
            Radio::WiFi => "Wi-Fi",
            Radio::Bluetooth => "Bluetooth",
        }
    }

    fn kind(self) -> RadioKind {
        match self {
            Radio::WiFi => RadioKind::WiFi,
            Radio::Bluetooth => RadioKind::Bluetooth,
        }
    }

    fn page(self) -> &'static str {
        match self {
            Radio::WiFi => "ms-settings:network-wifi",
            Radio::Bluetooth => "ms-settings:bluetooth",
        }
    }
}

/// Every radio Windows has, as (kind, name, on).
pub fn radios() -> Vec<(RadioKind, String, bool)> {
    let Ok(found) = WindowsRadio::GetRadiosAsync().and_then(|radios| radios.join()) else {
        return Vec::new();
    };
    found
        .into_iter()
        .filter_map(|radio| {
            Some((
                radio.Kind().ok()?,
                radio.Name().ok()?.to_string_lossy(),
                radio.State().ok()? == RadioState::On,
            ))
        })
        .collect()
}

/// Turns `which` on or off; where Windows refuses an app that, its Settings page is opened and that is said.
pub fn radio(which: Radio, on: bool) -> Outcome {
    let name = which.name();
    let state = if on { "on" } else { "off" };
    let found = WindowsRadio::GetRadiosAsync()
        .and_then(|radios| radios.join())
        .ok()
        .and_then(|radios| {
            radios
                .into_iter()
                .find(|radio| radio.Kind().ok() == Some(which.kind()))
        });
    let Some(found) = found else {
        return Outcome::failed(format!("This PC has no {name} to switch."));
    };
    let wanted = if on { RadioState::On } else { RadioState::Off };
    if found.State().ok() == Some(wanted) {
        return Outcome::done(format!("{name} is already {state}."));
    }
    let allowed = WindowsRadio::RequestAccessAsync()
        .and_then(|access| access.join())
        .is_ok_and(|access| access == RadioAccessStatus::Allowed);
    let switched = allowed
        && found
            .SetStateAsync(wanted)
            .and_then(|set| set.join())
            .is_ok_and(|access| access == RadioAccessStatus::Allowed);
    if switched {
        return Outcome::done(format!("{name} is {state}."));
    }
    let opened = super::open(which.page());
    Outcome::failed(format!(
        "Windows did not let Isle switch {name} (Settings > Privacy & security > Radios decides which apps may).{}",
        if opened {
            format!(" Opened Settings at {name} for the user to switch it.")
        } else {
            String::new()
        }
    ))
}

type WlanOpenFn =
    unsafe extern "system" fn(u32, *const std::ffi::c_void, *mut u32, *mut HANDLE) -> u32;
type WlanCloseFn = unsafe extern "system" fn(HANDLE, *const std::ffi::c_void) -> u32;
type WlanEnumFn = unsafe extern "system" fn(
    HANDLE,
    *const std::ffi::c_void,
    *mut *mut WLAN_INTERFACE_INFO_LIST,
) -> u32;
type WlanProfilesFn = unsafe extern "system" fn(
    HANDLE,
    *const GUID,
    *const std::ffi::c_void,
    *mut *mut WLAN_PROFILE_INFO_LIST,
) -> u32;
type WlanConnectFn = unsafe extern "system" fn(
    HANDLE,
    *const GUID,
    *const WLAN_CONNECTION_PARAMETERS,
    *const std::ffi::c_void,
) -> u32;
type WlanFreeFn = unsafe extern "system" fn(*mut std::ffi::c_void);
type WlanAvailableFn = unsafe extern "system" fn(
    HANDLE,
    *const GUID,
    u32,
    *const std::ffi::c_void,
    *mut *mut WLAN_AVAILABLE_NETWORK_LIST,
) -> u32;
type WlanScanFn = unsafe extern "system" fn(
    HANDLE,
    *const GUID,
    *const DOT11_SSID,
    *const std::ffi::c_void,
    *const std::ffi::c_void,
) -> u32;

struct WlanApi {
    module: HMODULE,
    open: WlanOpenFn,
    close: WlanCloseFn,
    enum_ifaces: WlanEnumFn,
    get_profiles: WlanProfilesFn,
    connect: WlanConnectFn,
    free: WlanFreeFn,
    available: WlanAvailableFn,
    scan: WlanScanFn,
}

impl WlanApi {
    unsafe fn load() -> Option<Self> {
        // Only Windows' own copy, never one beside isle.exe (as theme.rs and toasts.rs load theirs).
        let module =
            unsafe { LoadLibraryExW(w!("wlanapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
                .ok()?;
        let load = |name| unsafe { GetProcAddress(module, name) };
        let (
            Some(open),
            Some(close),
            Some(enum_ifaces),
            Some(get_profiles),
            Some(connect),
            Some(free),
            Some(available),
            Some(scan),
        ) = (
            load(s!("WlanOpenHandle")),
            load(s!("WlanCloseHandle")),
            load(s!("WlanEnumInterfaces")),
            load(s!("WlanGetProfileList")),
            load(s!("WlanConnect")),
            load(s!("WlanFreeMemory")),
            load(s!("WlanGetAvailableNetworkList")),
            load(s!("WlanScan")),
        )
        else {
            let _ = unsafe { FreeLibrary(module) };
            return None;
        };
        type RawProc = unsafe extern "system" fn() -> isize;
        Some(unsafe {
            Self {
                module,
                open: std::mem::transmute::<RawProc, WlanOpenFn>(open),
                close: std::mem::transmute::<RawProc, WlanCloseFn>(close),
                enum_ifaces: std::mem::transmute::<RawProc, WlanEnumFn>(enum_ifaces),
                get_profiles: std::mem::transmute::<RawProc, WlanProfilesFn>(get_profiles),
                connect: std::mem::transmute::<RawProc, WlanConnectFn>(connect),
                free: std::mem::transmute::<RawProc, WlanFreeFn>(free),
                available: std::mem::transmute::<RawProc, WlanAvailableFn>(available),
                scan: std::mem::transmute::<RawProc, WlanScanFn>(scan),
            }
        })
    }
}

impl Drop for WlanApi {
    fn drop(&mut self) {
        let _ = unsafe { FreeLibrary(self.module) };
    }
}

/// Windows' WLAN service opened, its Wi-Fi adapters handed to `with`, closed after.
fn with_wlan<T>(with: impl FnOnce(&WlanApi, HANDLE, &[GUID]) -> Option<T>) -> Option<T> {
    unsafe {
        let wlan = WlanApi::load()?;
        let mut version = 0u32;
        let mut handle = HANDLE::default();
        if (wlan.open)(2, std::ptr::null(), &mut version, &mut handle) != ERROR_SUCCESS.0 {
            return None;
        }
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        let interfaces: Vec<GUID> = if (wlan.enum_ifaces)(handle, std::ptr::null(), &mut list)
            == ERROR_SUCCESS.0
            && !list.is_null()
        {
            let count = (*list).dwNumberOfItems as usize;
            let found = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), count)
                .iter()
                .map(|interface| interface.InterfaceGuid)
                .collect();
            (wlan.free)(list.cast());
            found
        } else {
            Vec::new()
        };
        let result = with(&wlan, handle, &interfaces);
        let _ = (wlan.close)(handle, std::ptr::null());
        result
    }
}

/// Asks each Wi-Fi adapter to look for networks again (it answers in a few seconds; `nearby` reads what it has).
pub fn scan() {
    with_wlan(|wlan, handle, interfaces| {
        for interface in interfaces {
            unsafe {
                (wlan.scan)(
                    handle,
                    interface,
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                );
            }
        }
        Some(())
    });
}

/// The Wi-Fi networks nearby as Windows last saw them; none where there is no Wi-Fi, or Windows does not let Isle
/// see them (Windows 11 shows them only to apps it lets use the location).
pub fn nearby() -> Option<Vec<crate::quick::Nearby>> {
    with_wlan(|wlan, handle, interfaces| {
        let mut found = Vec::new();
        let mut any = false;
        for interface in interfaces {
            let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
            let read =
                unsafe { (wlan.available)(handle, interface, 0, std::ptr::null(), &mut list) };
            if read != ERROR_SUCCESS.0 || list.is_null() {
                continue;
            }
            any = true;
            unsafe {
                let count = (*list).dwNumberOfItems as usize;
                for network in std::slice::from_raw_parts((*list).Network.as_ptr(), count) {
                    let ssid = &network.dot11Ssid;
                    let length = (ssid.uSSIDLength as usize).min(ssid.ucSSID.len());
                    let name = String::from_utf8_lossy(&ssid.ucSSID[..length]).into_owned();
                    // A network that hides its name has none to show or join by.
                    if name.trim().is_empty() {
                        continue;
                    }
                    found.push(crate::quick::Nearby {
                        name,
                        quality: network.wlanSignalQuality.min(100) as u8,
                        secured: network.bSecurityEnabled.as_bool(),
                        known: network.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0,
                        connected: network.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                    });
                }
                (wlan.free)(list.cast());
            }
        }
        any.then_some(found)
    })
}

/// Joins the open network `name` nearby, Windows knowing nothing of it yet (it keeps it as known after).
pub fn join_open(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 32 {
        return false;
    }
    let mut ssid = DOT11_SSID {
        uSSIDLength: bytes.len() as u32,
        ..Default::default()
    };
    ssid.ucSSID[..bytes.len()].copy_from_slice(bytes);
    with_wlan(|wlan, handle, interfaces| {
        let parameters = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_discovery_unsecure,
            strProfile: windows::core::PCWSTR::null(),
            pDot11Ssid: &mut ssid,
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: dot11_BSS_type_infrastructure,
            dwFlags: 0,
        };
        interfaces
            .iter()
            .any(|interface| unsafe {
                (wlan.connect)(handle, interface, &parameters, std::ptr::null()) == ERROR_SUCCESS.0
            })
            .then_some(())
    })
    .is_some()
}

/// Joins a known Wi-Fi network by name.
pub fn join(wanted: &str) -> Outcome {
    let none = || Outcome::failed("This PC has no Wi-Fi to join a network with.");
    unsafe {
        let Some(wlan) = WlanApi::load() else {
            return none();
        };
        let mut version = 0u32;
        let mut handle = HANDLE::default();
        if (wlan.open)(2, std::ptr::null(), &mut version, &mut handle) != ERROR_SUCCESS.0 {
            return none();
        }
        let outcome = (|| {
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            if (wlan.enum_ifaces)(handle, std::ptr::null(), &mut list) != ERROR_SUCCESS.0
                || list.is_null()
            {
                return none();
            }
            let count = (*list).dwNumberOfItems as usize;
            let interfaces: Vec<GUID> =
                std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), count)
                    .iter()
                    .map(|interface| interface.InterfaceGuid)
                    .collect();
            (wlan.free)(list.cast());
            if interfaces.is_empty() {
                return none();
            }
            let mut known: Vec<String> = Vec::new();
            for interface in &interfaces {
                let mut profiles: *mut WLAN_PROFILE_INFO_LIST = std::ptr::null_mut();
                if (wlan.get_profiles)(handle, interface, std::ptr::null(), &mut profiles)
                    != ERROR_SUCCESS.0
                    || profiles.is_null()
                {
                    continue;
                }
                let count = (*profiles).dwNumberOfItems as usize;
                let names: Vec<String> =
                    std::slice::from_raw_parts((*profiles).ProfileInfo.as_ptr(), count)
                        .iter()
                        .map(|profile| {
                            let name = &profile.strProfileName;
                            let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
                            String::from_utf16_lossy(&name[..end])
                        })
                        .collect();
                (wlan.free)(profiles.cast());
                let things: Vec<Vec<&str>> = names.iter().map(|name| vec![name.as_str()]).collect();
                if let Some(index) = desk::pick(wanted, &things) {
                    let profile = wide(&names[index]);
                    let parameters = WLAN_CONNECTION_PARAMETERS {
                        wlanConnectionMode: wlan_connection_mode_profile,
                        strProfile: pcwstr(&profile),
                        pDot11Ssid: std::ptr::null_mut(),
                        pDesiredBssidList: std::ptr::null_mut(),
                        dot11BssType: dot11_BSS_type_any,
                        dwFlags: 0,
                    };
                    return if (wlan.connect)(handle, interface, &parameters, std::ptr::null())
                        == ERROR_SUCCESS.0
                    {
                        Outcome::done(format!("Asked Windows to join {}.", names[index]))
                    } else {
                        Outcome::failed(format!(
                            "Windows would not join {} (out of range, or Wi-Fi is off).",
                            names[index]
                        ))
                    };
                }
                known.extend(names);
            }
            known.sort();
            known.dedup();
            Outcome::failed(if known.is_empty() {
                "This PC knows no Wi-Fi network yet: the user joins one in Settings > Network first.".to_owned()
            } else {
                format!(
                    "This PC knows no network called \u{201c}{}\u{201d}. It knows: {}.",
                    desk::one_line(wanted, 40),
                    known
                        .iter()
                        .take(12)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
        })();
        let _ = (wlan.close)(handle, std::ptr::null());
        outcome
    }
}

/// The built-in screen's brightness set to `level` (0 to 100), or a step `command` (up, down) from where it is.
pub fn brightness(level: Option<f64>, command: &str) -> Outcome {
    let none = || {
        Outcome::failed(
            "Windows sets no brightness for this display (an external monitor or a desktop PC): its own buttons do.",
        )
    };
    let Some(wmi) = Wmi::connect("ROOT\\WMI") else {
        return none();
    };
    let Some(now) = wmi
        .query("SELECT CurrentBrightness FROM WmiMonitorBrightness", 1)
        .first()
        .and_then(|display| wmi::number(display, "CurrentBrightness"))
    else {
        return none();
    };
    let target = match (level, command) {
        (Some(level), _) => level.round() as i64,
        (None, "up") => now + BRIGHTNESS_STEP,
        (None, "down") => now - BRIGHTNESS_STEP,
        _ => {
            return Outcome::failed(
                "brightness needs a level (0 to 100) or the command up or down.",
            );
        }
    }
    .clamp(0, 100);
    let set = wmi
        .query("SELECT * FROM WmiMonitorBrightnessMethods", 1)
        .first()
        .is_some_and(|display| {
            wmi.call(
                "WmiMonitorBrightnessMethods",
                display,
                "WmiSetBrightness",
                &[("Timeout", 1), ("Brightness", target as i32)],
            )
        });
    if set {
        Outcome::done(format!("Brightness is {target}% (it was {now}%)."))
    } else {
        Outcome::failed("Windows would not set this display's brightness.")
    }
}

/// Windows' own power plans, by their ids.
const SAVER: GUID = GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);
const BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
const PERFORMANCE: GUID = GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);

/// The power plans this PC has.
fn plans() -> Vec<GUID> {
    let mut found = Vec::new();
    for index in 0..32 {
        let mut plan = GUID::zeroed();
        let mut size = size_of::<GUID>() as u32;
        let result = unsafe {
            PowerEnumerate(
                None,
                None,
                None,
                ACCESS_SCHEME,
                index,
                Some((&raw mut plan).cast()),
                &mut size,
            )
        };
        if result != ERROR_SUCCESS {
            break;
        }
        found.push(plan);
    }
    found
}

/// Makes `mode` the power plan where this PC has Windows' plans to choose from.
pub fn power_mode(mode: &str) -> Outcome {
    let Some(mode) = PowerMode::parse(mode) else {
        return Outcome::failed("power_mode takes power-saver, balanced or performance.");
    };
    let plan = match mode {
        PowerMode::Saver => SAVER,
        PowerMode::Balanced => BALANCED,
        PowerMode::Performance => PERFORMANCE,
    };
    let plans = plans();
    // Only one plan: its power mode is what the user means, and that is Settings' alone.
    if plans.len() > 1
        && plans.contains(&plan)
        && unsafe { PowerSetActiveScheme(None, Some(&plan)) } == ERROR_SUCCESS
    {
        // Balanced keeps the power mode Settings set beside it: said, so nothing is claimed that is not so.
        return Outcome::done(if mode == PowerMode::Balanced {
            "The power plan is Balanced; its power mode (Settings > System > Power & battery) stays as the user \
             set it."
                .to_owned()
        } else {
            format!("The power plan is {}.", mode.name())
        });
    }
    let now = super::look::effective_power_mode()
        .map(|now| format!(" Its power mode is now {now}."))
        .unwrap_or_default();
    let opened = super::open("ms-settings:powersleep");
    Outcome::failed(format!(
        "This PC sets its power mode in Settings > System > Power & battery, which Windows gives apps no way to \
         switch.{now}{}",
        if opened {
            " Opened that page for the user to pick it."
        } else {
            ""
        }
    ))
}

/// Sound through the output called `title`, or the microphone muted or heard again.
pub fn sound(command: &str, title: &str) -> Outcome {
    match command {
        "output" => {
            let outputs = super::super::audio::outputs();
            if outputs.is_empty() {
                return Outcome::failed("Windows has no sound output on now.");
            }
            let names: Vec<Vec<&str>> = outputs
                .iter()
                .map(|output| vec![output.name.as_str(), output.detail.as_str()])
                .collect();
            let listed = || {
                outputs
                    .iter()
                    .map(|output| output.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let Some(index) = desk::pick(title, &names) else {
                return Outcome::failed(format!(
                    "No sound output is called \u{201c}{}\u{201d}. There are: {}.",
                    desk::one_line(title, 40),
                    listed()
                ));
            };
            let output = &outputs[index];
            if output.active {
                Outcome::done(format!("Sound already plays through {}.", output.name))
            } else if super::super::audio::activate(&output.id) {
                Outcome::done(format!("Sound now plays through {}.", output.name))
            } else {
                Outcome::failed(format!("Windows would not switch to {}.", output.name))
            }
        }
        "mic_mute" | "mic_unmute" => {
            let mute = command == "mic_mute";
            match microphone() {
                Some(volume) if unsafe { volume.SetMute(mute, std::ptr::null()) }.is_ok() => {
                    Outcome::done(if mute {
                        "The microphone is muted."
                    } else {
                        "The microphone is on."
                    })
                }
                Some(_) => Outcome::failed("Windows would not switch the microphone."),
                None => Outcome::failed("This PC has no microphone on now."),
            }
        }
        other => Outcome::failed(format!("There is no sound command {other}.")),
    }
}

/// The default microphone's volume, where there is a microphone.
pub fn microphone() -> Option<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .ok()?;
        device.Activate(CLSCTX_ALL, None).ok()
    }
}

/// How a second display is used, as Win+P's choices.
pub fn projection(mode: &str) -> Outcome {
    let Some(mode) = Projection::parse(mode) else {
        return Outcome::failed("arrange's mode is extend, duplicate, internal or external.");
    };
    let topology = match mode {
        Projection::Internal => SDC_TOPOLOGY_INTERNAL,
        Projection::Duplicate => SDC_TOPOLOGY_CLONE,
        Projection::Extend => SDC_TOPOLOGY_EXTEND,
        Projection::External => SDC_TOPOLOGY_EXTERNAL,
    };
    let result = unsafe { SetDisplayConfig(None, None, SDC_APPLY | topology) };
    if result == 0 {
        Outcome::done(format!("Displays: {}.", mode.name()))
    } else {
        Outcome::failed(format!(
            "Windows would not switch to {}: there may be no second display connected.",
            mode.name()
        ))
    }
}
