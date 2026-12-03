// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Windows' management instrumentation (WMI), as little of it as the desk needs: what a query finds, a value of
//! what it found, and one method called. It is how Windows tells of a laptop screen's brightness, a battery's wear,
//! a disk's health and hardware with a problem; each query here is one of Isle's own, never the AI's.

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE, WbemLocator,
};
use windows::core::{BSTR, HSTRING, IUnknown, PCWSTR, Param};

/// How long one answer of a query is waited for.
const WAIT_MS: i32 = 8000;

/// One of WMI's namespaces ("ROOT\\WMI", "ROOT\\CIMV2"), connected as the user.
pub struct Wmi {
    services: IWbemServices,
}

impl Wmi {
    pub fn connect(namespace: &str) -> Option<Self> {
        let services = unsafe {
            let locator: IWbemLocator =
                CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
            locator
                .ConnectServer(
                    &BSTR::from(namespace),
                    &BSTR::new(),
                    &BSTR::new(),
                    &BSTR::new(),
                    0,
                    &BSTR::new(),
                    None,
                )
                .ok()?
        };
        blanket(&services);
        Some(Self { services })
    }

    /// What `wql` finds, at most `most`; none where WMI has no such thing here (or says nothing in time).
    pub fn query(&self, wql: &str, most: usize) -> Vec<IWbemClassObject> {
        let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
        let Ok(found) = (unsafe {
            self.services
                .ExecQuery(&BSTR::from("WQL"), &BSTR::from(wql), flags, None)
        }) else {
            return Vec::new();
        };
        blanket(&found);
        let mut objects = Vec::new();
        while objects.len() < most {
            let mut next = [None];
            let mut returned = 0u32;
            let result = unsafe { found.Next(WAIT_MS, &mut next, &mut returned) };
            match next[0].take() {
                Some(object) if result.is_ok() && returned == 1 => objects.push(object),
                _ => break,
            }
        }
        objects
    }

    /// Calls `method` of `class` on `object` (one a query found), its arguments set by `fill`; whether WMI did it.
    pub fn call(
        &self,
        class: &str,
        object: &IWbemClassObject,
        method: &str,
        arguments: &[(&str, i32)],
    ) -> bool {
        let path = text(object, "__PATH");
        if path.is_empty() {
            return false;
        }
        unsafe {
            let mut definition = None;
            if self
                .services
                .GetObject(
                    &BSTR::from(class),
                    WBEM_GENERIC_FLAG_TYPE(0),
                    None,
                    Some(&mut definition),
                    None,
                )
                .is_err()
            {
                return false;
            }
            let Some(definition) = definition else {
                return false;
            };
            let mut signature = None;
            if definition
                .GetMethod(
                    &HSTRING::from(method),
                    0,
                    &mut signature,
                    std::ptr::null_mut(),
                )
                .is_err()
            {
                return false;
            }
            let Some(input) = signature.and_then(|signature| signature.SpawnInstance(0).ok())
            else {
                return false;
            };
            for (name, value) in arguments {
                if input
                    .Put(&HSTRING::from(*name), 0, &VARIANT::from(*value), 0)
                    .is_err()
                {
                    return false;
                }
            }
            self.services
                .ExecMethod(
                    &BSTR::from(path.as_str()),
                    &BSTR::from(method),
                    WBEM_GENERIC_FLAG_TYPE(0),
                    None,
                    &input,
                    None,
                    None,
                )
                .is_ok()
        }
    }
}

/// `object`'s property `name` as text; empty where it has none.
pub fn text(object: &IWbemClassObject, name: &str) -> String {
    value(object, name)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string())
        .unwrap_or_default()
}

/// `object`'s property `name` as a number.
pub fn number(object: &IWbemClassObject, name: &str) -> Option<i64> {
    let value = value(object, name)?;
    i64::try_from(&value)
        .ok()
        // WMI hands its 64-bit numbers over as text.
        .or_else(|| value.to_string().trim().parse().ok())
}

fn value(object: &IWbemClassObject, name: &str) -> Option<VARIANT> {
    let mut value = VARIANT::default();
    let name = HSTRING::from(name);
    unsafe { object.Get(PCWSTR(name.as_ptr()), 0, &mut value, None, None) }.ok()?;
    Some(value)
}

/// WMI's calls made as the user, as WMI asks.
fn blanket(proxy: impl Param<IUnknown>) {
    unsafe {
        let _ = CoSetProxyBlanket(
            proxy,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        );
    }
}
