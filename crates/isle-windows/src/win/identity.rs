// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Isle's package identity, as it starts (src/package.rs has why, and the rules). Without it, and with its identity
//! package beside isle.exe (the setup puts it there), Isle registers the package with its own folder as the
//! package's place on disk, then starts itself again: a process gets its identity as it starts. A newer Isle with
//! an older version's identity registers its own, which Windows puts in place once this Isle closes. Where Windows
//! turns it down, or the build isn't signed (Windows registers no unsigned package for it), Isle carries on without
//! it: what needs it (the Notifications page, Windows' calendars) says so.
//!
//! `isle.exe --forget-identity`, which the uninstaller runs, takes the package away again.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::channel;
use std::time::Duration;

use windows::Foundation::Uri;
use windows::Management::Deployment::{AddPackageOptions, PackageManager};
use windows::Win32::Foundation::{E_FAIL, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{HSTRING, PWSTR};

use crate::package::{self, Plan, Status, Tried};

/// Where Isle stands with its identity, settled once as it starts.
static STATUS: OnceLock<Status> = OnceLock::new();
/// How long Windows' package manager is waited for: it takes a second or two; past this Isle goes on without it.
const WAIT: Duration = Duration::from_secs(30);
/// The last registration tried, beside Settings.
const TRIED: &str = "identity";

/// What Isle does once its identity is settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Goes on.
    Go,
    /// Starts again (its identity was just registered) and leaves.
    Again,
}

/// Where Isle stands with its identity this run.
pub fn status() -> Status {
    STATUS.get().copied().unwrap_or(Status::NotInstalled)
}

/// Whether Isle runs with its identity: what needs it (reading notifications, the calendars) may be asked for.
#[allow(dead_code)]
pub fn present() -> bool {
    status() == Status::Present
}

/// Settles Isle's identity as it starts, `dir` being Isle's own folder in AppData (beside Settings).
pub fn settle(dir: &Path) -> Start {
    let running = running();
    let current = running.as_deref().and_then(package::version_of);
    let ours = package::version(env!("CARGO_PKG_VERSION"));
    let folder = program_folder();
    let file = folder.as_ref().map(|f| f.join(package::FILE));
    let beside = file.as_ref().is_some_and(|f| f.is_file());
    let marker = dir.join(TRIED);
    let tried = std::fs::read_to_string(&marker)
        .ok()
        .and_then(|text| Tried::parse(&text));
    let mut start = Start::Go;
    if let (Plan::Register { start_again }, Some(file), Some(folder)) = (
        package::plan(current, &ours, beside, tried.as_ref()),
        &file,
        &folder,
    ) {
        // Kept first: were registering to take Isle down, the next start would not try again.
        let mut record = Tried {
            version: ours.clone(),
            registered: false,
        };
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&marker, record.text());
        record.registered = register(file, folder).is_ok();
        let _ = std::fs::write(&marker, record.text());
        if record.registered && start_again {
            start = Start::Again;
        }
    }
    let _ = STATUS.set(package::status(current, beside, package::SIGNED));
    start
}

/// Starts Isle again, as a new process (which gets the identity just registered); whether it started.
pub fn start_again() -> bool {
    std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).spawn())
        .is_ok()
}

/// Takes Isle's identity package away (the uninstaller's `--forget-identity`), and the record of its last
/// registration with it, so a new setup registers it afresh.
pub fn forget(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(TRIED));
    let _ = wait(|| {
        let manager = PackageManager::new()?;
        // The empty user is the one running this.
        let packages = manager.FindPackagesByUserSecurityIdNamePublisher(
            &HSTRING::new(),
            &HSTRING::from(package::NAME),
            &HSTRING::from(package::PUBLISHER),
        )?;
        for found in packages {
            let name = found.Id()?.FullName()?;
            manager.RemovePackageAsync(&name)?.join()?;
        }
        Ok(())
    });
}

/// The full name of the package Isle runs as, if it has one.
fn running() -> Option<String> {
    let mut length = 0u32;
    // First its length (with its ending nought), then the name.
    if unsafe { GetCurrentPackageFullName(&mut length, None) } != ERROR_INSUFFICIENT_BUFFER {
        return None;
    }
    let mut name = vec![0u16; length.max(1) as usize];
    let done = unsafe { GetCurrentPackageFullName(&mut length, Some(PWSTR(name.as_mut_ptr()))) };
    if done != ERROR_SUCCESS {
        return None;
    }
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    Some(String::from_utf16_lossy(&name[..end]))
}

/// isle.exe's folder: the package's place on disk.
fn program_folder() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(Path::to_path_buf)
}

/// Registers the identity package `file` (signed with Isle's certificate), its place on disk `folder`: over any
/// version there, and while an older one is in use (this Isle runs as its app) put in place once it isn't.
fn register(file: &Path, folder: &Path) -> windows::core::Result<()> {
    let package = package::file_uri(&file.to_string_lossy());
    let mut place = folder.to_string_lossy().into_owned();
    if !place.ends_with('\\') {
        place.push('\\');
    }
    let place = package::file_uri(&place);
    wait(move || {
        let manager = PackageManager::new()?;
        let options = AddPackageOptions::new()?;
        options.SetExternalLocationUri(&Uri::CreateUri(&HSTRING::from(place))?)?;
        options.SetForceUpdateFromAnyVersion(true)?;
        options.SetDeferRegistrationWhenPackagesAreInUse(true)?;
        let result = manager
            .AddPackageByUriAsync(&Uri::CreateUri(&HSTRING::from(package))?, &options)?
            .join()?;
        result.ExtendedErrorCode()?.ok()
    })
}

/// `work` on a thread of its own, where Windows' package manager answers, waited for at most WAIT.
fn wait(
    work: impl FnOnce() -> windows::core::Result<()> + Send + 'static,
) -> windows::core::Result<()> {
    let (done, result) = channel();
    std::thread::Builder::new()
        .name("isle-identity".into())
        .spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            let _ = done.send(work());
        })
        .map_err(|_| windows::core::Error::from(E_FAIL))?;
    result
        .recv_timeout(WAIT)
        .unwrap_or_else(|_| Err(windows::core::Error::from(E_FAIL)))
}
