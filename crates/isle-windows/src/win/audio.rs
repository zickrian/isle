// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Music page's "Volume and output" (media.js's audio mode, GNOME's mixer): the default output's volume and mute,
//! and the outputs to choose from, read from Windows' own audio endpoints (IMMDeviceEnumerator) as the page shows
//! them. The volume and mute are set on the default output (IAudioEndpointVolume). An output is made the default as
//! Windows' own Sound settings and the volume mixers people install do it (the policy configuration Windows' sound
//! control panel uses, IPolicyConfig: undocumented but unchanged since Windows 7, used by EarTrumpet from Microsoft's
//! Store); where Windows declines, its Sound settings open instead. Nothing here needs an administrator, hooks
//! anything or reaches another process.

// IPolicyConfig's methods keep Windows' names.
#![allow(non_snake_case)]

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, ERole, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, interface};

/// An output, as the page lists it: its id (Windows' endpoint id), its name and what it is on ("Speakers",
/// "Realtek(R) Audio"), whether it is the default, and whether it is worn (headphones or a headset: their icon).
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub active: bool,
    pub worn: bool,
}

/// The default output's volume (0 to 1) and whether it is muted; none without an output.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Volume {
    pub level: f64,
    pub muted: bool,
}

/// PKEY_Device_DeviceDesc ("Speakers"), PKEY_DeviceInterface_FriendlyName ("Realtek(R) Audio"),
/// PKEY_AudioEndpoint_FormFactor (Headphones 3, Headset 5).
const DEVICE_DESCRIPTION: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 2,
};
const INTERFACE_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822),
    pid: 2,
};
const FORM_FACTOR: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e),
    pid: 0,
};

/// Windows' policy configuration client (CPolicyConfigClient), and the one call of it Isle makes.
const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

// Its methods in Windows' order (the table of them must match), named as Windows names them; only
// SetDefaultEndpoint is called.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn GetMixFormat(&self, device: PCWSTR, format: *mut *mut core::ffi::c_void) -> HRESULT;
    fn GetDeviceFormat(
        &self,
        device: PCWSTR,
        default: i32,
        format: *mut *mut core::ffi::c_void,
    ) -> HRESULT;
    fn ResetDeviceFormat(&self, device: PCWSTR) -> HRESULT;
    fn SetDeviceFormat(
        &self,
        device: PCWSTR,
        endpoint: *mut core::ffi::c_void,
        mix: *mut core::ffi::c_void,
    ) -> HRESULT;
    fn GetProcessingPeriod(
        &self,
        device: PCWSTR,
        default: i32,
        period: *mut i64,
        minimum: *mut i64,
    ) -> HRESULT;
    fn SetProcessingPeriod(&self, device: PCWSTR, period: *mut i64) -> HRESULT;
    fn GetShareMode(&self, device: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
    fn SetShareMode(&self, device: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
    fn GetPropertyValue(
        &self,
        device: PCWSTR,
        store: i32,
        key: *const PROPERTYKEY,
        value: *mut core::ffi::c_void,
    ) -> HRESULT;
    fn SetPropertyValue(
        &self,
        device: PCWSTR,
        store: i32,
        key: *const PROPERTYKEY,
        value: *mut core::ffi::c_void,
    ) -> HRESULT;
    fn SetDefaultEndpoint(&self, device: PCWSTR, role: ERole) -> HRESULT;
    fn SetEndpointVisibility(&self, device: PCWSTR, visible: i32) -> HRESULT;
}

fn enumerator() -> Option<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()
}

fn id_of(device: &IMMDevice) -> Option<String> {
    unsafe {
        let id = device.GetId().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0.cast()));
        text
    }
}

fn text_of(device: &IMMDevice, key: &PROPERTYKEY) -> String {
    unsafe {
        device
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(key))
    }
    .map(|value| value.to_string())
    .unwrap_or_default()
}

/// The outputs Windows has on now, the default first marked; none where it can't say.
pub fn outputs() -> Vec<Output> {
    let Some(enumerator) = enumerator() else {
        return Vec::new();
    };
    let default = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .ok()
        .and_then(|device| id_of(&device));
    let Ok(list) = (unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }) else {
        return Vec::new();
    };
    let count = unsafe { list.GetCount() }.unwrap_or(0);
    (0..count)
        .filter_map(|index| {
            let device = unsafe { list.Item(index) }.ok()?;
            let id = id_of(&device)?;
            let name = text_of(&device, &DEVICE_DESCRIPTION);
            let detail = text_of(&device, &INTERFACE_NAME);
            let form = unsafe {
                device
                    .OpenPropertyStore(STGM_READ)
                    .and_then(|store| store.GetValue(&FORM_FACTOR))
            }
            .ok()
            .and_then(|value| u32::try_from(&value).ok());
            Some(Output {
                active: default.as_deref() == Some(id.as_str()),
                worn: matches!(form, Some(3 | 5)),
                name: if name.is_empty() {
                    detail.clone()
                } else {
                    name
                },
                detail,
                id,
            })
        })
        .collect()
}

fn default_volume() -> Option<IAudioEndpointVolume> {
    let device = unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eConsole) }.ok()?;
    unsafe { device.Activate(CLSCTX_ALL, None) }.ok()
}

/// The default output's volume and mute now.
pub fn volume() -> Option<Volume> {
    let volume = default_volume()?;
    unsafe {
        Some(Volume {
            level: f64::from(volume.GetMasterVolumeLevelScalar().ok()?),
            muted: volume.GetMute().ok()?.as_bool(),
        })
    }
}

/// The default output's volume set (0 to 1); a muted one is heard again, as a slider moved on GNOME's does.
pub fn set_level(level: f64) {
    if let Some(volume) = default_volume() {
        unsafe {
            let _ =
                volume.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0) as f32, std::ptr::null());
            if level > 0.0 {
                let _ = volume.SetMute(false, std::ptr::null());
            }
        }
    }
}

/// The default output muted, or heard again.
pub fn set_muted(muted: bool) {
    if let Some(volume) = default_volume() {
        unsafe {
            let _ = volume.SetMute(muted, std::ptr::null());
        }
    }
}

/// `id` made the default output, for everything (music, the system's sounds, calls), as Windows' Sound settings make
/// it; whether Windows did.
pub fn activate(id: &str) -> bool {
    let Ok(policy) =
        (unsafe { CoCreateInstance::<_, IUnknown>(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL) })
    else {
        return false;
    };
    let Ok(policy) = policy.cast::<IPolicyConfig>() else {
        return false;
    };
    let id = windows::core::HSTRING::from(id);
    [eConsole, eMultimedia, eCommunications]
        .into_iter()
        .all(|role| unsafe { policy.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role) }.is_ok())
}
