// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The registry as the desk reads it: a value's text or number, a key's values and the keys under it, in Windows' own
//! view or in the one 32-bit programs see (through Windows' flag for it, never the `WOW6432Node` path); and the one
//! number it writes (the user's own light or dark mode).

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WOW64_32KEY,
    REG_DWORD, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_REG_DWORD,
    RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY, RegCloseKey, RegEnumKeyExW,
    RegEnumValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::core::{HSTRING, PWSTR};

/// The most keys or values read from one key.
const MOST: u32 = 2000;

/// A hive as it is read: Windows' own view of it, or the one 32-bit programs see.
#[derive(Clone, Copy)]
pub struct Hive {
    pub root: HKEY,
    pub wow32: bool,
}

/// The user's own settings.
pub const USER: Hive = Hive {
    root: HKEY_CURRENT_USER,
    wow32: false,
};
/// The PC's, for everyone.
pub const MACHINE: Hive = Hive {
    root: HKEY_LOCAL_MACHINE,
    wow32: false,
};
/// The PC's as 32-bit programs see them (where they register themselves).
pub const MACHINE32: Hive = Hive {
    root: HKEY_LOCAL_MACHINE,
    wow32: true,
};

impl Hive {
    fn get_flags(self) -> windows::Win32::System::Registry::REG_ROUTINE_FLAGS {
        if self.wow32 {
            RRF_SUBKEY_WOW6432KEY
        } else {
            Default::default()
        }
    }

    fn read_access(self) -> windows::Win32::System::Registry::REG_SAM_FLAGS {
        if self.wow32 {
            KEY_READ | KEY_WOW64_32KEY
        } else {
            KEY_READ
        }
    }
}

/// The text of `name` in `key` under `root` (its default value for an empty name).
pub fn text(hive: Hive, key: &str, name: &str) -> Option<String> {
    let mut buffer = vec![0u16; 2048];
    let mut size = (buffer.len() * 2) as u32;
    let result = unsafe {
        RegGetValueW(
            hive.root,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND | hive.get_flags(),
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let length = (size as usize / 2).min(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..length]);
    Some(text.trim_end_matches('\0').to_owned())
}

/// The number of `name` in `key` under `root`.
pub fn number(hive: Hive, key: &str, name: &str) -> Option<u32> {
    let mut value = 0u32;
    let mut size = 4u32;
    let result = unsafe {
        RegGetValueW(
            hive.root,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_DWORD | hive.get_flags(),
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    (result == ERROR_SUCCESS).then_some(value)
}

/// Sets the number `name` in `key` under `root`; whether Windows took it.
pub fn set_number(root: HKEY, key: &str, name: &str, value: u32) -> bool {
    let mut opened = HKEY::default();
    unsafe {
        if RegOpenKeyExW(root, &HSTRING::from(key), None, KEY_SET_VALUE, &mut opened)
            != ERROR_SUCCESS
        {
            return false;
        }
        let set = RegSetValueExW(
            opened,
            &HSTRING::from(name),
            None,
            REG_DWORD,
            Some(&value.to_le_bytes()),
        );
        let _ = RegCloseKey(opened);
        set == ERROR_SUCCESS
    }
}

/// The names of the keys under `key`.
pub fn subkeys(hive: Hive, key: &str) -> Vec<String> {
    let mut opened = HKEY::default();
    let mut names = Vec::new();
    unsafe {
        if RegOpenKeyExW(
            hive.root,
            &HSTRING::from(key),
            None,
            hive.read_access(),
            &mut opened,
        ) != ERROR_SUCCESS
        {
            return names;
        }
        for index in 0..MOST {
            let mut buffer = [0u16; 256];
            let mut length = buffer.len() as u32;
            let result = RegEnumKeyExW(
                opened,
                index,
                Some(PWSTR(buffer.as_mut_ptr())),
                &mut length,
                None,
                None,
                None,
                None,
            );
            if result != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(
                &buffer[..(length as usize).min(buffer.len())],
            ));
        }
        let _ = RegCloseKey(opened);
    }
    names
}

/// What `key` holds: each value's name with its text (a number or bytes as their first byte, which is all the
/// desk asks of those: a startup entry's "on" or "off").
pub fn values(hive: Hive, key: &str) -> Vec<(String, Held)> {
    let mut opened = HKEY::default();
    let mut found = Vec::new();
    unsafe {
        if RegOpenKeyExW(
            hive.root,
            &HSTRING::from(key),
            None,
            hive.read_access(),
            &mut opened,
        ) != ERROR_SUCCESS
        {
            return found;
        }
        for index in 0..MOST {
            let mut name = [0u16; 512];
            let mut name_length = name.len() as u32;
            let mut data = vec![0u8; 4096];
            let mut size = data.len() as u32;
            let mut kind = 0u32;
            let result = RegEnumValueW(
                opened,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_length,
                None,
                Some(&mut kind),
                Some(data.as_mut_ptr()),
                Some(&mut size),
            );
            if result != ERROR_SUCCESS {
                // One too long to read is passed by; the end of the list ends it.
                if size as usize > data.len() {
                    continue;
                }
                break;
            }
            let name = String::from_utf16_lossy(&name[..(name_length as usize).min(name.len())]);
            let data = &data[..(size as usize).min(data.len())];
            let kind = REG_VALUE_TYPE(kind);
            let held = if kind == REG_SZ || kind == REG_EXPAND_SZ {
                let units: Vec<u16> = data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&pair| u16::from_le_bytes(pair))
                    .collect();
                Held::Text(
                    String::from_utf16_lossy(&units)
                        .trim_end_matches('\0')
                        .to_owned(),
                )
            } else {
                Held::First(data.first().copied().unwrap_or(0))
            };
            found.push((name, held));
        }
        let _ = RegCloseKey(opened);
    }
    found
}

/// What a value holds, as far as the desk reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    Text(String),
    /// The first byte of a number or of bytes.
    First(u8),
}
