// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! New versions on Windows: GitHub's newest releases looked at once a day (only while Settings allows it), the
//! newest with the Windows package taken by the same rule as every system's (`isle-core`'s `release`), and on
//! Update its setup downloaded and run quietly: it closes this Isle, puts the new version in place and starts it.
//! Nothing is sent but the requests themselves, to github.com over HTTPS. On a thread of its own: Isle never waits
//! on the network.
//!
//! The setup goes into %LOCALAPPDATA%\Isle\updates (never the temporary folder), streamed to disk a piece at a
//! time, and runs only once it checks out: its SHA-256 the one published beside it, and, when this Isle is signed,
//! signed by the same publisher (Windows' own Authenticode check). A build of your own, unsigned, has the checksum
//! alone. What was downloaded before is taken away at the next start. The rules (when to look, what is kept between
//! looks, the checksum's file) are in src/package.rs, tested on Linux.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use isle_core::release::{self, Asset, Platform, Release, is_newer};
use serde::Deserialize;
use windows::Foundation::Uri;
use windows::Security::Cryptography::Core::{HashAlgorithmNames, HashAlgorithmProvider};
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
use windows::Web::Http::{HttpClient, HttpCompletionOption, HttpMethod, HttpRequestMessage};
use windows::Win32::Foundation::{
    CERT_E_REVOCATION_FAILURE, CRYPT_E_NO_REVOCATION_CHECK, CRYPT_E_REVOCATION_OFFLINE,
    CloseHandle, E_FAIL, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, TRUST_E_NOSIGNATURE, WPARAM,
};
use windows::Win32::Security::Cryptography::{
    CERT_X500_NAME_STR, CertNameToStrW, X509_ASN_ENCODING,
};
use windows::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
    WTD_CHOICE_FILE, WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT, WTD_REVOCATION_CHECK_NONE,
    WTD_REVOKE_NONE, WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY,
    WTD_UI_NONE, WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain,
    WTHelperProvDataFromStateData, WinVerifyTrust,
};
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL, WM_APP};
use windows::core::{HRESULT, HSTRING, PCWSTR, RuntimeType, w};
use windows_future::IAsyncOperationWithProgress;

use super::http;
use crate::package::{self, Looked};
use crate::updating::{self, UpdateNote, Updating, Why};

/// What the island's window is sent: a newer Isle was found, or its setup is being downloaded (or failed); with
/// `NOTE` as its wparam, only what Settings says of it changed (a look began or ended).
pub const UPDATE_MESSAGE: u32 = WM_APP + 5;
pub const NOTE: usize = 1;
const RELEASES: &str = "https://api.github.com/repos/zickrian/isle/releases?per_page=30";
const DOWNLOAD: &str = "https://github.com/zickrian/isle/releases/download";
const AGENT: &str = concat!("Isle/", env!("CARGO_PKG_VERSION"));
const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// How long the list of releases and the checksum may take; how long the download may go without a byte (asleep,
/// the network gone) and in all.
const ASK: Duration = Duration::from_secs(20);
const STALL: Duration = Duration::from_secs(60);
const WHOLE: Duration = Duration::from_secs(30 * 60);
/// No setup is this big (it is tens of megabytes): past it, the download is dropped rather than fill the disk.
const LARGEST: u64 = 512 << 20;
/// Read and written a piece at a time: never the whole setup in memory.
const PIECE: u32 = 64 * 1024;
/// How long after Isle starts the setups of earlier runs are taken away.
const SETTLE: Duration = Duration::from_secs(60);
/// The setup's own log of its last run, kept beside the downloads (Inno Setup's /LOG).
const LOG: &str = "setup.log";
/// FILE_SHARE_READ: a setup being downloaded can be read, but neither written nor taken away by another Isle (in
/// another session of yours) meanwhile.
const SHARE_READ: u32 = 1;

/// Where updating stands, for the tray and Settings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Current,
    /// A newer version is out.
    Out(String),
    /// Its setup is being downloaded and checked, or runs.
    Downloading(String),
    /// It could not be downloaded, did not check out, or its setup failed: offered again.
    Failed(String),
}

enum Work {
    Look,
    /// Settings' "Check now": looked at now, whenever the last look was (but a minute ago).
    LookNow,
    Install(String),
}

/// What Settings says of updating beyond its status: whether GitHub is being asked now, when it last answered,
/// whether the last look reached it, and why the last update did not go in.
#[derive(Debug, Clone, Copy, Default)]
struct Told {
    looking: bool,
    at: u64,
    unreached: bool,
    limited: Option<u64>,
    why: Option<Why>,
}

pub struct Updates {
    work: Sender<Work>,
    status: Arc<Mutex<Status>>,
    told: Arc<Mutex<Told>>,
}

#[derive(Clone, Copy)]
struct Window(usize);

impl Updates {
    /// Starts the thread; `state` is the file kept between looks (beside Settings).
    pub fn start(hwnd: HWND, state: PathBuf) -> Self {
        let (work, inbox) = channel::<Work>();
        let status = Arc::new(Mutex::new(Status::Current));
        // When GitHub last answered, as kept from the last run: Settings says it before the first look.
        let told = Arc::new(Mutex::new(Told {
            at: Looked::parse(&fs::read_to_string(&state).unwrap_or_default()).at,
            ..Told::default()
        }));
        let mut worker = Worker {
            window: Window(hwnd.0 as usize),
            state,
            folder: super::paths::local().join("updates"),
            status: status.clone(),
            told: told.clone(),
            asked: None,
            cleaned: false,
        };
        let stopped = told.clone();
        let _ = std::thread::Builder::new()
            .name("isle-updates".into())
            .spawn(move || {
                // Stopped on an error, Settings never says it is still looking.
                let _gone = crate::report::OnPanic(|| {
                    stopped
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .looking = false;
                });
                if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                    return;
                }
                loop {
                    // The setups of earlier runs taken away a minute in (by then the one that started this Isle
                    // has ended), whether or not Isle looks for new versions.
                    let work = if worker.cleaned {
                        inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
                    } else {
                        inbox.recv_timeout(SETTLE)
                    };
                    match work {
                        Ok(Work::Look) => worker.look(false),
                        Ok(Work::LookNow) => worker.look(true),
                        Ok(Work::Install(version)) => worker.install(version),
                        Err(RecvTimeoutError::Timeout) => {
                            worker.cleaned = true;
                            worker.clean(None);
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            });
        Self { work, status, told }
    }

    /// Looks for a newer version, unless it looked within the day (then says what it found then).
    pub fn look(&self) {
        let _ = self.work.send(Work::Look);
    }

    /// Looks now (Settings' "Check now").
    pub fn look_now(&self) {
        let _ = self.work.send(Work::LookNow);
    }

    /// Where updating stands, as Settings' About page says it.
    pub fn note(&self) -> UpdateNote {
        let told = self.told.lock().map(|t| *t).unwrap_or_default();
        UpdateNote {
            updating: match self.status() {
                Status::Current => Updating::Current,
                Status::Out(version) => Updating::Out(version),
                Status::Downloading(version) => Updating::Downloading(version),
                Status::Failed(version) => {
                    Updating::Failed(version, told.why.unwrap_or(Why::Setup))
                }
            },
            looking: told.looking,
            at: told.at,
            unreached: told.unreached,
            limited: told.limited,
        }
    }

    /// Downloads, checks and runs `version`'s setup; once only, however often asked while it does.
    pub fn install(&self, version: String) {
        if !matches!(self.status(), Status::Downloading(_)) {
            let _ = self.work.send(Work::Install(version));
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

/// The updates thread's own.
struct Worker {
    window: Window,
    state: PathBuf,
    /// %LOCALAPPDATA%\Isle\updates: the setups downloaded.
    folder: PathBuf,
    status: Arc<Mutex<Status>>,
    told: Arc<Mutex<Told>>,
    /// When "Check now" last asked GitHub.
    asked: Option<Instant>,
    /// Whether the setups of earlier runs were taken away this run.
    cleaned: bool,
}

impl Worker {
    fn tell(&self) {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.window.0 as *mut _)),
                UPDATE_MESSAGE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }

    fn set(&self, status: Status) {
        if let Ok(mut now) = self.status.lock() {
            *now = status;
        }
    }

    /// What Settings says changed: told to it alone.
    fn note(&self, change: impl FnOnce(&mut Told)) {
        if let Ok(mut told) = self.told.lock() {
            change(&mut told);
        }
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.window.0 as *mut _)),
                UPDATE_MESSAGE,
                WPARAM(NOTE),
                LPARAM(0),
            );
        }
    }

    fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Looks at GitHub if a look is due (or `asked` for now, and not within the last minute), then offers what was
    /// found: told once per version, as GNOME's.
    fn look(&mut self, asked: bool) {
        let mut looked = Looked::parse(&fs::read_to_string(&self.state).unwrap_or_default());
        let now = now_secs();
        let again = asked
            && self
                .asked
                .is_none_or(|at| at.elapsed().as_secs() >= updating::LOOK_NOW_EVERY);
        if package::due(looked.next, now) || again {
            if asked {
                self.asked = Some(Instant::now());
            }
            self.note(|told| told.looking = true);
            let answered = newest();
            let wait = match &answered {
                Ok((found, uploading)) => {
                    // None: no release for Windows yet.
                    looked.latest = found.clone().unwrap_or_default();
                    looked.at = now;
                    package::wait(true, *uploading, 0)
                }
                Err((retry_after, limited)) => package::wait(
                    false,
                    false,
                    // GitHub's limit is reset at the time it said: looked again then (at least an hour, at most a
                    // day, as `wait` clamps it).
                    limited.map_or(*retry_after, |until| until.saturating_sub(now)),
                ),
            };
            looked.next = now.saturating_add(wait);
            self.keep(&looked);
            let limited = answered.as_ref().err().and_then(|(_, limited)| *limited);
            if limited.is_some() {
                crate::report::trouble(
                    "GitHub turned away Isle\u{2019}s look for a new version (its hourly limit)",
                );
            } else if answered.is_err() {
                crate::report::trouble(
                    "Isle couldn\u{2019}t reach GitHub to look for a new version",
                );
            }
            self.note(|told| {
                told.looking = false;
                told.at = looked.at;
                told.unreached = answered.is_err();
                told.limited = limited;
            });
        }
        if matches!(self.status(), Status::Downloading(_)) {
            return;
        }
        if !is_newer(&looked.latest, CURRENT) {
            self.set(Status::Current);
            return;
        }
        if !matches!(self.status(), Status::Failed(ref v) if *v == looked.latest) {
            self.set(Status::Out(looked.latest.clone()));
        }
        if looked.told != looked.latest {
            looked.told = looked.latest.clone();
            self.keep(&looked);
            self.tell();
        }
    }

    /// What was looked, kept whole (written beside, then put in place).
    fn keep(&self, looked: &Looked) {
        if let Some(dir) = self.state.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let next = self.state.with_extension("new");
        if fs::write(&next, looked.text()).is_ok() && fs::rename(&next, &self.state).is_err() {
            let _ = fs::remove_file(&next);
        }
    }

    /// Downloads, checks and runs `version`'s setup, then waits for it: it closes this Isle once it starts putting
    /// the new one in place, so this Isle hears back only if the setup ended without doing it.
    fn install(&mut self, version: String) {
        // An offer from before Isle was updated another way.
        if !package::numbered(&version) || !is_newer(&version, CURRENT) {
            self.set(Status::Current);
            self.tell();
            return;
        }
        self.set(Status::Downloading(version.clone()));
        self.tell();
        let ran = self
            .fetch(&version)
            .and_then(|setup| self.run(&setup).ok_or(Why::Setup));
        let ended = ran.and_then(|process| unsafe {
            let _ = WaitForSingleObject(process, INFINITE);
            let mut code = 1u32;
            let _ = GetExitCodeProcess(process, &mut code);
            let _ = CloseHandle(process);
            if code == 0 { Ok(()) } else { Err(Why::Setup) }
        });
        if let Err(why) = ended {
            crate::report::trouble(&format!(
                "Isle {version} didn\u{2019}t install: {}",
                why.words()
            ));
        }
        if let Ok(mut told) = self.told.lock() {
            told.why = ended.err();
        }
        // Done well with this Isle still here: the new one is in place for the next start.
        self.set(if ended.is_ok() {
            Status::Current
        } else {
            Status::Failed(version)
        });
        self.tell();
    }

    /// `version`'s setup in the updates folder, checked: its published SHA-256 first (a release still being
    /// uploaded has none yet, and nothing is downloaded), then the setup, unless the one there already checks out.
    /// Else why not, for Settings to say.
    fn fetch(&mut self, version: &str) -> Result<PathBuf, Why> {
        let name = Platform::Windows.package(version);
        fs::create_dir_all(&self.folder).map_err(|_| Why::Disk)?;
        self.cleaned = true;
        self.clean(Some(&name));
        let client = http::client().ok_or(Why::Network)?;
        let url = format!("{DOWNLOAD}/v{version}/{name}");
        let sums = http::get(
            &client,
            &format!("{url}.sha256"),
            &[("User-Agent", AGENT)],
            ASK,
        )
        .map_err(|()| Why::Network)?;
        if !sums.ok() {
            return Err(Why::NotUploaded);
        }
        let wanted = package::checksum(&sums.body, &name).ok_or(Why::Damaged)?;
        let setup = self.folder.join(&name);
        if sha256(&setup).as_ref() != Some(&wanted) {
            let part = self
                .folder
                .join(format!("{name}.{}.part", std::process::id()));
            // Tried twice: a download cut off (asleep, the network changed) starts again once by itself.
            let mut why = Why::Network;
            let fetched = (0..2).any(|_| {
                if File::create(&part).is_err() {
                    why = Why::Disk;
                    return false;
                }
                if download(&client, &url, &part).is_none() {
                    why = Why::Network;
                    return false;
                }
                why = Why::Damaged;
                sha256(&part).as_ref() == Some(&wanted)
            });
            let placed = fetched && fs::rename(&part, &setup).is_ok();
            let _ = fs::remove_file(&part);
            // Another Isle of yours may have put the same setup there meanwhile.
            if !placed && sha256(&setup).as_ref() != Some(&wanted) {
                return Err(if fetched { Why::Disk } else { why });
            }
        }
        if !signed_alike(&setup) {
            let _ = fs::remove_file(&setup);
            return Err(Why::Unsigned);
        }
        Ok(setup)
    }

    /// Runs the setup quietly, its log beside it; its process, to wait for.
    fn run(&self, setup: &Path) -> Option<HANDLE> {
        let file = HSTRING::from(setup.as_os_str());
        let arguments = HSTRING::from(format!(
            "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /LOG=\"{}\"",
            self.folder.join(LOG).display()
        ));
        let folder = HSTRING::from(self.folder.as_os_str());
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
            lpVerb: w!("open"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(arguments.as_ptr()),
            lpDirectory: PCWSTR(folder.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        unsafe { ShellExecuteExW(&mut info) }.ok()?;
        (!info.hProcess.is_invalid()).then_some(info.hProcess)
    }

    /// Takes away what was downloaded before, but `keep` and the setup's last log. A setup another Isle of yours is
    /// downloading, or one running, can't be taken away, and stays.
    fn clean(&self, keep: Option<&str>) {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name != LOG && keep != Some(&*name) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// A release as GitHub lists it, with each file's state: a file still being uploaded is listed already.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Listed {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<ListedFile>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ListedFile {
    name: String,
    state: String,
}

/// The newest version with the Windows package, its setup and checksum both uploaded, and whether a newer release
/// lists its setup still being uploaded (then looked at again within the hour); `Err` with how long GitHub asked to
/// wait (0 when it didn't say) when it didn't answer, or answered with an error (offline), and until when its
/// limit holds if that was why (`rate_limited`).
fn newest() -> Result<(Option<String>, bool), (u64, Option<u64>)> {
    let client = http::client().ok_or((0, None))?;
    let reply = http::get(
        &client,
        RELEASES,
        &[
            ("Accept", "application/vnd.github+json"),
            ("User-Agent", AGENT),
        ],
        ASK,
    )
    .map_err(|()| (0, None))?;
    if !reply.ok() {
        return Err((reply.retry_after.unwrap_or(0), reply.limited));
    }
    let listed: Vec<Listed> = serde_json::from_str(&reply.body).map_err(|_| (0, None))?;
    let releases = |complete: bool| -> Vec<Release> {
        listed
            .iter()
            .map(|listed| {
                let done = |name: &str| {
                    listed.assets.iter().any(|file| {
                        file.name == name && (file.state.is_empty() || file.state == "uploaded")
                    })
                };
                let setup = listed
                    .tag_name
                    .strip_prefix('v')
                    .map(|version| Platform::Windows.package(version));
                let assets = if complete {
                    setup
                        .filter(|setup| done(setup) && done(&format!("{setup}.sha256")))
                        .map(|name| vec![Asset { name }])
                        .unwrap_or_default()
                } else {
                    listed
                        .assets
                        .iter()
                        .map(|file| Asset {
                            name: file.name.clone(),
                        })
                        .collect()
                };
                Release {
                    tag_name: listed.tag_name.clone(),
                    draft: listed.draft,
                    prerelease: listed.prerelease,
                    assets,
                }
            })
            .collect()
    };
    let ready = release::newest(&releases(true), Platform::Windows);
    let listed_newest = release::newest(&releases(false), Platform::Windows);
    let uploading = listed_newest != ready;
    Ok((ready, uploading))
}

/// Downloads `url` into `to`, a piece at a time; `None` when it failed (the network gone, nothing for a minute,
/// the disk full, too big).
fn download(client: &HttpClient, url: &str, to: &Path) -> Option<()> {
    let started = Instant::now();
    let uri = Uri::CreateUri(&HSTRING::from(url)).ok()?;
    let request = HttpRequestMessage::Create(&HttpMethod::Get().ok()?, &uri).ok()?;
    let _ = request
        .Headers()
        .ok()?
        .TryAppendWithoutValidation(&HSTRING::from("User-Agent"), &HSTRING::from(AGENT));
    let response = wait(
        &client
            .SendRequestWithOptionAsync(&request, HttpCompletionOption::ResponseHeadersRead)
            .ok()?,
        Instant::now() + ASK,
    )?;
    if !response.IsSuccessStatusCode().ok()? {
        return None;
    }
    let content = response.Content().ok()?;
    let length = content
        .Headers()
        .and_then(|headers| headers.ContentLength())
        .and_then(|length| length.Value())
        .unwrap_or(0);
    let stated = (length > 0).then_some(length);
    if crate::fetch::refused(stated, 0, LARGEST) {
        return None;
    }
    let stream = wait(
        &content.ReadAsInputStreamAsync().ok()?,
        Instant::now() + ASK,
    )?;
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .share_mode(SHARE_READ)
        .open(to)
        .ok()?;
    let buffer = Buffer::Create(PIECE).ok()?;
    let mut bytes = vec![0u8; PIECE as usize];
    let mut total = 0u64;
    loop {
        let deadline = (Instant::now() + STALL).min(started + WHOLE);
        let read = wait(
            &stream
                .ReadAsync(&buffer, PIECE, InputStreamOptions::Partial)
                .ok()?,
            deadline,
        )?;
        let count = read.Length().ok()? as usize;
        if count == 0 {
            break;
        }
        total += count as u64;
        if crate::fetch::refused(stated, total, LARGEST) || count > bytes.len() {
            return None;
        }
        DataReader::FromBuffer(&read)
            .ok()?
            .ReadBytes(&mut bytes[..count])
            .ok()?;
        file.write_all(&bytes[..count]).ok()?;
    }
    // A download cut short ends as one with fewer bytes: its checksum tells.
    (length == 0 || total == length).then_some(())?;
    file.sync_all().ok()
}

/// `operation`'s result, or `None` (and it cancelled) at `deadline` (as win/http.rs waits).
fn wait<T: RuntimeType + 'static, P: RuntimeType + 'static>(
    operation: &IAsyncOperationWithProgress<T, P>,
    deadline: Instant,
) -> Option<T> {
    let (done, finished) = channel();
    operation
        .when(move |_| {
            let _ = done.send(());
        })
        .ok()?;
    if finished
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .is_err()
    {
        let _ = operation.Cancel();
        return None;
    }
    operation.GetResults().ok()
}

/// A file's SHA-256 as hex digits, read from disk a piece at a time (Windows' own hashing).
fn sha256(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let provider =
        HashAlgorithmProvider::OpenAlgorithm(&HashAlgorithmNames::Sha256().ok()?).ok()?;
    let hash = provider.CreateHash().ok()?;
    let mut bytes = vec![0u8; PIECE as usize];
    loop {
        let count = file.read(&mut bytes).ok()?;
        if count == 0 {
            break;
        }
        hash.Append(&CryptographicBuffer::CreateFromByteArray(&bytes[..count]).ok()?)
            .ok()?;
    }
    let value = hash.GetValueAndReset().ok()?;
    Some(
        CryptographicBuffer::EncodeToHexString(&value)
            .ok()?
            .to_string_lossy()
            .to_ascii_lowercase(),
    )
}

/// Whether the setup may run as far as its signature goes. This Isle signed: only a setup Windows trusts, signed by
/// the same publisher. This Isle unsigned (a build of your own, or a release before Isle was signed): its checksum
/// is all there is to go by. Signed but not trusted here (a root taken away): nothing runs.
fn signed_alike(setup: &Path) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let ours = match signer(&exe, false) {
        Ok(ours) => ours,
        Err(code) if code == TRUST_E_NOSIGNATURE => return true,
        Err(_) => return false,
    };
    // Whether a certificate was revoked is asked online; a revocation server that doesn't answer is no refusal (as
    // Windows itself takes it), a revoked certificate is.
    let theirs = match signer(setup, true) {
        Err(code)
            if code == CRYPT_E_REVOCATION_OFFLINE
                || code == CERT_E_REVOCATION_FAILURE
                || code == CRYPT_E_NO_REVOCATION_CHECK =>
        {
            signer(setup, false)
        }
        theirs => theirs,
    };
    theirs.is_ok_and(|theirs| theirs == ours)
}

/// Who signed `file`, when Windows trusts its signature (WinVerifyTrust, as Explorer checks it): its signer's
/// certificate's subject ("CN=..., O=..., C=..."). `revocation`: whether each certificate is asked about online.
fn signer(file: &Path, revocation: bool) -> Result<String, HRESULT> {
    let path = HSTRING::from(file.as_os_str());
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(path.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: if revocation {
            WTD_REVOKE_WHOLECHAIN
        } else {
            WTD_REVOKE_NONE
        },
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: if revocation {
            WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT
        } else {
            WTD_REVOCATION_CHECK_NONE
        },
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // No window: nothing is ever asked of you.
    let nobody = HWND(INVALID_HANDLE_VALUE.0);
    let status = unsafe { WinVerifyTrust(nobody, &mut action, (&raw mut data).cast()) };
    let subject = if status == 0 {
        unsafe { subject(data.hWVTStateData) }
    } else {
        None
    };
    // Its state let go, whatever the answer.
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    unsafe {
        let _ = WinVerifyTrust(nobody, &mut action, (&raw mut data).cast());
    }
    if status != 0 {
        return Err(HRESULT(status));
    }
    subject.ok_or(E_FAIL)
}

/// The subject of the first signer's certificate in WinVerifyTrust's `state`.
unsafe fn subject(state: HANDLE) -> Option<String> {
    unsafe {
        let provider = WTHelperProvDataFromStateData(state);
        if provider.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(provider, 0, false, 0);
        if signer.is_null() {
            return None;
        }
        let certificate = WTHelperGetProvCertFromChain(signer, 0);
        if certificate.is_null() || (*certificate).pCert.is_null() {
            return None;
        }
        let info = (*(*certificate).pCert).pCertInfo;
        if info.is_null() {
            return None;
        }
        let name = &(*info).Subject;
        let length = CertNameToStrW(X509_ASN_ENCODING, name, CERT_X500_NAME_STR, None) as usize;
        if length <= 1 {
            return None;
        }
        let mut text = vec![0u16; length];
        let written =
            CertNameToStrW(X509_ASN_ENCODING, name, CERT_X500_NAME_STR, Some(&mut text)) as usize;
        let end = written.saturating_sub(1).min(text.len());
        Some(String::from_utf16_lossy(&text[..end]))
    }
}
