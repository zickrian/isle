// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Isle's two folders, found one way everywhere (Windows' known folders, which follow a folder the user or their
//! organisation moved, where the environment's variables may not): %APPDATA%\Isle for what is the user's (its
//! settings, reminders, events, the clipboard's history), roaming with them; %LOCALAPPDATA%\Isle for what this
//! computer can fetch or make again (lyrics, speech models, downloaded updates, the assistant's workspace). Without
//! either, the temporary folder, so Isle still runs.

use std::path::PathBuf;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
};
use windows::core::{GUID, PCWSTR, w};

/// %APPDATA%\Isle: the user's own, with them on every computer they sign in to.
pub fn roaming() -> PathBuf {
    known(&FOLDERID_RoamingAppData).join("Isle")
}

/// %LOCALAPPDATA%\Isle: this computer's, all of it fetched or made again if it goes.
pub fn local() -> PathBuf {
    known(&FOLDERID_LocalAppData).join("Isle")
}

fn known(folder: &GUID) -> PathBuf {
    unsafe { SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None) }
        .ok()
        .and_then(|path| {
            let text = unsafe { path.to_string() }.ok();
            unsafe { CoTaskMemFree(Some(path.0.cast())) };
            text
        })
        .filter(|text| !text.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

/// Whether `dir` is on a drive mapped to another computer's share (Windows says DRIVE_REMOTE): asked of the drive's
/// letter only, which Windows answers from its own table without reaching that computer.
pub fn network(dir: &std::path::Path) -> bool {
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    /// GetDriveTypeW's DRIVE_REMOTE.
    const DRIVE_REMOTE: u32 = 4;
    let text = dir.to_string_lossy();
    let bytes = text.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return false;
    }
    let root: Vec<u16> = format!("{}:\\\0", char::from(bytes[0]))
        .encode_utf16()
        .collect();
    unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == DRIVE_REMOTE }
}

/// The PATH as Windows has it now: the computer's, then the user's, each from the registry, where an installer
/// writes it (their `%NAMES%` filled in). Isle's own environment holds the PATH from when it started, so a program
/// installed since (an AI's command line) is found only here.
pub fn path_now() -> Vec<PathBuf> {
    let machine = w!(r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment");
    [
        (HKEY_LOCAL_MACHINE, machine),
        (HKEY_CURRENT_USER, w!("Environment")),
    ]
    .into_iter()
    .filter_map(|(root, key)| registry_text(root, key, w!("Path")))
    .flat_map(|path| {
        path.split(';')
            .map(str::trim)
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .collect::<Vec<_>>()
    })
    .collect()
}

/// A text value in the registry, a REG_EXPAND_SZ's variables filled in (RegGetValueW does that itself).
pub(super) fn registry_text(root: HKEY, key: PCWSTR, name: PCWSTR) -> Option<String> {
    let kinds = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
    let mut size = 0u32;
    unsafe { RegGetValueW(root, key, name, kinds, None, None, Some(&mut size)) }
        .ok()
        .ok()?;
    let mut text = vec![0u16; (size as usize).div_ceil(2) + 1];
    let mut size = (text.len() * 2) as u32;
    unsafe {
        RegGetValueW(
            root,
            key,
            name,
            kinds,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    let end = text
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..end]))
}
