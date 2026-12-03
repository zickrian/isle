// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The AI plans' usage on Windows: read as isled reads it (`crate::usage`), on a thread of its own so the island
//! never waits on a server, and handed to the island with a message when it changed. Claude Code's and Codex's
//! sign-ins are read where they keep them in the user's folder, never renewed (that is each app's own to do) and
//! never sent anywhere but their own server; agy is run hidden, only as the page opens. Nothing is read while
//! Settings → AI Usage is off, or while the screen is locked.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;
use windows::Web::Http::HttpClient;
use windows::Win32::Foundation::{
    CloseHandle, FILETIME, HANDLE, HWND, LPARAM, SYSTEMTIME, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory,
    WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, WaitForSingleObject};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{PCWSTR, PWSTR};

use super::alert::{Alert, Lead};
use super::island::now_ms;
use super::pages::Kind;
use super::pages::usage::Ask;
use super::{App, http};
use crate::ai;
use crate::layout::State;
use crate::usage::{
    self, AgyError, Alerted, Config, Failure, Homes, Io, Mark, Provider, Reader, TIMEOUT,
    USER_AGENT, Usage,
};

/// What its work off the island's thread sends the island's window.
pub const MESSAGE: u32 = WM_APP + 12;
/// Its timers' ids on the island's window: 22 and 23.
#[allow(dead_code)]
pub const TIMERS: [usize; 2] = [22, 23];
/// While the screen is locked, it looks whether it still is this often (Windows tells only windows that ask, and
/// this thread has none): unlocked, what came due meanwhile is read.
const LOCK_LOOK: Duration = Duration::from_secs(60);
/// `agy --print /usage` takes at most this long, `agy --version` this (agy.rs's USAGE_TIMEOUT, VERSION_TIMEOUT).
const AGY_TIMEOUT: Duration = Duration::from_secs(30);
const AGY_VERSION_TIMEOUT: Duration = Duration::from_secs(10);
/// A usage alert shows this long (REMINDER_DURATION in alerts.js).
const ALERT_MS: u32 = 8000;
/// Within this long, a reset is said by its time alone (alerts.js's `usage`: later today or tomorrow morning).
const SOON_MS: i64 = 20 * 3600 * 1000;
/// GLib's `%a`, as GNOME writes a day before a time.
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

enum Work {
    /// Settings changed (or Isle started): the plans to read and the marks to warn at.
    Settings(Config),
    /// The page opened: fresh numbers, Antigravity's too.
    Refresh,
    /// The island opened with no plan to show yet: who is signed in is looked at again now, not at the next
    /// half hour (nothing more is asked than at any timed look).
    Look,
}

/// What the thread hands the island: new numbers, and the marks newly passed.
#[derive(Default)]
struct Shared {
    usage: Option<Usage>,
    marks: Vec<Mark>,
}

pub struct Service {
    work: Sender<Work>,
    shared: Arc<Mutex<Shared>>,
    /// What Settings said last: told again only when it changes, as GNOME sends isled its config (`_syncUsage`).
    config: Option<Config>,
}

/// The island's window, as a number the thread can carry.
#[derive(Clone, Copy)]
struct Window(usize);

impl Window {
    fn tell(self) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as *mut _)), MESSAGE, WPARAM(0), LPARAM(0));
        }
    }
}

impl Service {
    /// Starts it for the island's window `hwnd`, its files in `dir` (beside Settings): the marks warned about, and
    /// Antigravity's last numbers.
    pub fn start(hwnd: HWND, dir: &Path) -> Self {
        let (work, inbox) = channel();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let window = Window(hwnd.0 as usize);
        let (to, dir) = (shared.clone(), dir.to_path_buf());
        let _ = std::thread::Builder::new()
            .name("isle-usage".into())
            .spawn(move || run(window, inbox, to, dir));
        Self {
            work,
            shared,
            config: None,
        }
    }

    pub fn configure(&mut self, config: Config) {
        if self.config.as_ref() == Some(&config) {
            return;
        }
        self.config = Some(config.clone());
        let _ = self.work.send(Work::Settings(config));
    }

    pub fn refresh(&self) {
        let _ = self.work.send(Work::Refresh);
    }

    pub fn look(&self) {
        let _ = self.work.send(Work::Look);
    }

    /// The new numbers (if any) and the marks newly passed, since last asked.
    fn take(&self) -> (Option<Usage>, Vec<Mark>) {
        match self.shared.lock() {
            Ok(mut shared) => (shared.usage.take(), std::mem::take(&mut shared.marks)),
            Err(_) => (None, Vec::new()),
        }
    }
}

/// isled's loop (usage.rs's `run`): asleep until something is due, woken by Settings and by the page opening.
fn run(window: Window, inbox: Receiver<Work>, shared: Arc<Mutex<Shared>>, dir: PathBuf) {
    unsafe {
        if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
            return;
        }
    }
    let homes = usage::homes_here();
    let alerted: Alerted = read_cache(&dir.join("usage-alerts.json"))
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    let mut reader = Reader::new(alerted, vec![homes.codex.join("sessions")]);
    let agy_refused = read_cache(&dir.join("usage-agy-signed-out.json")).and_then(|v| v.as_i64());
    let mut io = WinIo {
        homes,
        client: http::client_staying(),
        dir,
        window,
        shared,
        published: Usage::default(),
        version: None,
        agy_refused,
    };
    let mut config: Option<Config> = None;
    let mut opened = false;
    // Until Settings say, and while usage is off, no timer at all.
    let mut next: Option<Duration> = None;
    loop {
        let woken = match next {
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(wait) => inbox.recv_timeout(wait),
        };
        let forced = match woken {
            Ok(work) => {
                for work in std::iter::once(work).chain(inbox.try_iter()) {
                    match work {
                        Work::Settings(new) => config = Some(new),
                        Work::Refresh => opened = true,
                        Work::Look => {}
                    }
                }
                true
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let Some(config) = &config else {
            next = None;
            continue;
        };
        let paused = locked();
        let step = reader.step(&mut io, config, forced, std::mem::take(&mut opened), paused);
        next = step
            .next
            .map(|wait| if paused { wait.min(LOCK_LOOK) } else { wait });
        io.publish(&step.usage);
        if !step.marks.is_empty() {
            if let Ok(mut shared) = io.shared.lock() {
                shared.marks.extend(step.marks);
            }
            io.window.tell();
        }
    }
}

/// Reading on Windows: the files in the user's folder, the servers with WinRT's HttpClient, agy run hidden.
struct WinIo {
    homes: Homes,
    client: Option<HttpClient>,
    /// %APPDATA%\Isle: the marks warned about, Antigravity's last numbers.
    dir: PathBuf,
    window: Window,
    shared: Arc<Mutex<Shared>>,
    /// What the island was given last: the same again sends nothing.
    published: Usage,
    /// The agy last asked its version, its modification time, and whether it reads `/usage` (asked again only when
    /// it changes: updated, or another one).
    version: Option<(PathBuf, Option<SystemTime>, bool)>,
    /// When the user's own agy had last run as agy said it is signed out (`usage::agy_may_ask`), kept on disk.
    agy_refused: Option<i64>,
}

impl WinIo {
    /// GETs `url` with Isle's User-Agent and `headers`; a refusal or an answer not understood says why.
    fn ask(&self, url: &str, headers: &[(&str, &str)]) -> Result<Value, Failure> {
        let client = self.client.as_ref().ok_or(Failure::Offline)?;
        let mut all = headers.to_vec();
        all.push(("User-Agent", USER_AGENT));
        let reply = http::get(client, url, &all, TIMEOUT).map_err(|()| Failure::Offline)?;
        if !reply.ok() {
            return Err(Failure::of_status(Some(reply.status)));
        }
        serde_json::from_str(&reply.body).map_err(|_| Failure::Busy)
    }

    /// Whether this agy reads `/usage` instead of starting a turn, from `agy --version` once per installed agy.
    fn agy_version_ok(&mut self, launch: &ai::Launch) -> Result<(), AgyError> {
        // The script for one Node runs, else the program.
        let program = launch.before.first().unwrap_or(&launch.program);
        let modified = std::fs::metadata(program)
            .and_then(|meta| meta.modified())
            .ok();
        if let Some((path, when, ok)) = &self.version
            && path == program
            && *when == modified
        {
            return if *ok {
                Ok(())
            } else {
                Err(AgyError::NeedsUpdate)
            };
        }
        // A version that could not be read says nothing: it is asked again next time.
        let said = hidden(
            launch,
            &["--version"],
            &agy_folder(),
            AGY_VERSION_TIMEOUT,
            usage::agy_signing_in,
        )
        .filter(|out| out.success)
        .ok_or(AgyError::Busy)?;
        let ok = usage::agy_supports_usage(&said.stdout);
        self.version = Some((program.to_path_buf(), modified, ok));
        if ok {
            Ok(())
        } else {
            Err(AgyError::NeedsUpdate)
        }
    }
}

impl Io for WinIo {
    fn now_ms(&self) -> i64 {
        now_ms()
    }

    fn claude_signed_in(&self) -> bool {
        self.homes.claude_sign_in().exists()
    }

    fn claude_plan(&self) -> String {
        usage::claude_plan(
            &read_json(&self.homes.claude_sign_in()).unwrap_or_default(),
            &read_json(&self.homes.claude_state).unwrap_or_default(),
        )
    }

    fn grok_plan(&self) -> String {
        read_json(&self.homes.grok.join("settings_cache.json"))
            .map(|settings| usage::grok_plan(&settings))
            .unwrap_or_default()
    }

    /// Claude's limits now, with Claude Code's sign-in (read, never renewed: that is Claude Code's to do).
    fn read_claude(&mut self) -> Result<Provider, Failure> {
        let text =
            std::fs::read_to_string(self.homes.claude_sign_in()).map_err(|_| Failure::SignIn)?;
        let now = now_ms();
        let token = usage::claude_token(&text, now)?;
        let response = self.ask(
            usage::CLAUDE_USAGE,
            &[
                ("Authorization", &format!("Bearer {token}")),
                ("anthropic-beta", "oauth-2025-04-20"),
            ],
        )?;
        Ok(Provider {
            windows: usage::claude_windows(&response),
            updated_ms: now,
            ..usage::shell("claude", "Claude", self.claude_plan())
        })
    }

    fn grok_signed_in(&self) -> bool {
        self.homes.grok_auth().exists()
    }

    /// Grok's allowance now, as its CLI's /usage asks, with Grok's sign-in (read, never renewed).
    fn read_grok(&mut self) -> Result<Provider, Failure> {
        let auth = read_json(&self.homes.grok_auth()).ok_or(Failure::SignIn)?;
        let sign_in = usage::grok_sign_in(&auth).ok_or(Failure::SignIn)?;
        let now = now_ms();
        if sign_in.expires_ms > 0 && sign_in.expires_ms <= now {
            return Err(Failure::NeedsRefresh);
        }
        let proxy = std::env::var("GROK_CLI_CHAT_PROXY_BASE_URL").ok();
        let config = std::fs::read_to_string(self.homes.grok.join("config.toml")).ok();
        let url = usage::grok_billing_url(proxy.as_deref(), config.as_deref());
        let version = read_json(&self.homes.grok.join("version.json"))
            .and_then(|version| usage::grok_client_version(&version));
        let bearer = format!("Bearer {}", sign_in.token);
        let mut headers = vec![
            ("Authorization", bearer.as_str()),
            ("X-XAI-Token-Auth", "xai-grok-cli"),
            ("x-userid", sign_in.user_id.as_str()),
        ];
        if let Some(version) = &version {
            headers.push(("x-grok-client-version", version));
        }
        let response = self.ask(&url, &headers)?;
        Ok(usage::grok_live(&response, now, self.grok_plan()))
    }

    fn codex_signed_in(&self) -> bool {
        self.homes.codex_auth().exists()
    }

    /// ChatGPT's plan and limits now, with Codex's sign-in (read, never renewed); `None` when signed out, offline
    /// or refused.
    fn read_codex_live(&mut self) -> Option<Provider> {
        let auth = read_json(&self.homes.codex_auth())?;
        let (token, account) = usage::codex_token(&auth)?;
        let bearer = format!("Bearer {token}");
        let mut headers = vec![("Authorization", bearer.as_str())];
        if let Some(account) = &account {
            headers.push(("ChatGPT-Account-Id", account));
        }
        let response = self.ask(usage::CODEX_USAGE, &headers).ok()?;
        Some(usage::codex_live(&response, now_ms()))
    }

    /// Whether agy can be asked: installed. Whether it is signed in no file tells (Windows' Credential Manager keeps
    /// its sign-in): `agy_usage` finds out without letting it open a sign-in.
    fn agy_ready(&self) -> bool {
        agy_program().is_some()
    }

    /// What `agy --print /usage` says (agy 1.1.11 and newer answer from the quota, starting no model turn and
    /// spending none of it): run hidden in Isle's home for agy, at most 30 seconds, then it and all it started are
    /// ended. Signed out, agy would open a Google sign-in in the browser: it is not run where it cannot be signed
    /// in, nor again after saying so until the user's own agy ran (`usage::agy_may_ask`), and it is ended as soon as
    /// it starts one.
    fn agy_usage(&mut self) -> Result<Value, AgyError> {
        let program = agy_program().ok_or(AgyError::Busy)?;
        let ran = usage::agy_last_ran(&self.homes.user);
        if !usage::agy_may_ask(ran, self.agy_refused) {
            return Err(AgyError::SignIn);
        }
        // Its home first: agy is started in it, its version too (a first start found it missing, and failed).
        let folder = agy_folder();
        std::fs::create_dir_all(&folder).map_err(|_| AgyError::Busy)?;
        self.agy_version_ok(&program)?;
        usage::share_agy_sign_in(&self.homes.user, &folder);
        let out = hidden(
            &program,
            &[
                "--print",
                "/usage",
                "--output-format",
                "json",
                "--log-file",
                "NUL",
            ],
            &folder,
            AGY_TIMEOUT,
            usage::agy_signing_in,
        )
        .ok_or(AgyError::Busy)?;
        let answer = usage::agy_answer(&out.stdout, &out.stderr, out.success);
        let refused = matches!(answer, Err(AgyError::SignIn))
            .then_some(ran)
            .flatten();
        if refused != self.agy_refused {
            self.agy_refused = refused;
            save_json(&self.dir.join("usage-agy-signed-out.json"), &refused);
        }
        answer
    }

    fn publish(&mut self, usage: &Usage) {
        if *usage == self.published {
            return;
        }
        self.published = usage.clone();
        if let Ok(mut shared) = self.shared.lock() {
            shared.usage = Some(usage.clone());
        }
        self.window.tell();
    }

    fn save_alerted(&mut self, alerted: &Alerted) {
        save_json(&self.dir.join("usage-alerts.json"), alerted);
    }

    fn save_agy(&mut self, cards: &[Provider]) {
        save_json(&self.dir.join("usage-agy.json"), &cards);
    }

    fn load_agy(&mut self) -> Vec<Provider> {
        read_cache(&self.dir.join("usage-agy.json"))
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default()
    }
}

/// The file at `path` as JSON, if it is there and is JSON.
fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// One of the Usage page's own files at `path`, all of them what was last heard (no one's choice): one that isn't
/// JSON is taken away, to be made anew.
fn read_cache(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    let value = serde_json::from_slice(&bytes).ok();
    if value.is_none() {
        let _ = std::fs::remove_file(path);
    }
    value
}

/// `value` to `path`, whole or not at all: written beside it, then moved over it.
fn save_json(path: &Path, value: &impl serde::Serialize) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Ok(text) = serde_json::to_string(value) else {
        return;
    };
    let temporary = path.with_extension("json.new");
    if std::fs::write(&temporary, text).is_ok() {
        let _ = std::fs::rename(&temporary, path);
    }
}

/// Whether the screen is locked (this session's state, as Windows keeps it).
fn locked() -> bool {
    unsafe {
        let mut buffer = PWSTR::null();
        let mut bytes = 0u32;
        if WTSQuerySessionInformationW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        )
        .is_err()
            || buffer.is_null()
        {
            return false;
        }
        let locked = bytes as usize >= size_of::<WTSINFOEXW>() && {
            let info = &*(buffer.0 as *const WTSINFOEXW);
            info.Level == 1
                && info.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32
        };
        WTSFreeMemory(buffer.0.cast());
        locked
    }
}

/// Where agy runs: a folder of Isle's own (%LOCALAPPDATA%\Isle\agy), as isled runs it in its own home for agy.
fn agy_folder() -> PathBuf {
    super::paths::local().join("agy")
}

/// `agy`, on the PATH or where its installers put it (npm's, Bun's, Volta's, ~/.local/bin: Isle starts from the
/// Run list or Explorer, whose PATH may lack what a terminal's adds), and how it is started: an npm or Bun shim as
/// the script it names, run by Node, never through cmd.exe (`ai::launch_of`).
fn agy_program() -> Option<ai::Launch> {
    let mut places = ai::places_here();
    // Volta's own folder, wherever it was put.
    if let Some(volta) = std::env::var_os("VOLTA_HOME") {
        places.path.push(PathBuf::from(volta).join("bin"));
    }
    ai::launch_of("agy", &places)
}

/// What a program said, and whether it ended well.
struct Output {
    stdout: String,
    stderr: String,
    success: bool,
}

/// A job that ends every process in it once closed: what a program started goes with it.
struct Job(HANDLE);

impl Job {
    fn new() -> Option<Self> {
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if set.is_err() {
                let _ = CloseHandle(job);
                return None;
            }
            Some(Self(job))
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Runs `program` with `args` in `home` (Isle's home for agy: its home and working folder, as agy.rs's `isolated`),
/// without a window, its updates off, its output read whole; `None` when it could not start or ran past `timeout`
/// (then it is ended, and all it started). It is ended early, with what it said, once its stderr so far meets
/// `stop` (agy starting a sign-in).
fn hidden(
    program: &ai::Launch,
    args: &[&str],
    home: &Path,
    timeout: Duration,
    stop: fn(&str) -> bool,
) -> Option<Output> {
    use std::io::Read;
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    let job = Job::new();
    let mut child = Command::new(&program.program)
        .args(&program.before)
        .args(args)
        .current_dir(home)
        .env("USERPROFILE", home)
        .env("HOME", home)
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .ok()?;
    let process = HANDLE(child.as_raw_handle());
    if let Some(job) = &job {
        unsafe {
            let _ = AssignProcessToJobObject(job.0, process);
        }
    }
    // Both pipes read at once: a program blocks on a full one otherwise. Stderr is looked at as it comes.
    let stopped = Arc::new(AtomicBool::new(false));
    let pipe = |stream: Option<Box<dyn Read + Send>>, watch: Option<Arc<AtomicBool>>| {
        std::thread::spawn(move || {
            let mut heard = usage::Heard::new(stop);
            let mut chunk = [0u8; 4096];
            if let Some(mut stream) = stream {
                while let Ok(read) = stream.read(&mut chunk) {
                    if read == 0 {
                        break;
                    }
                    if heard.hear(&chunk[..read])
                        && let Some(flag) = &watch
                    {
                        flag.store(true, Ordering::Relaxed);
                    }
                }
            }
            String::from_utf8_lossy(&heard.text).into_owned()
        })
    };
    let stdout = pipe(
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
        None,
    );
    let stderr = pipe(
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
        Some(stopped.clone()),
    );
    // Looked at every tenth of a second while it runs (only as the Usage page opens, for seconds).
    let until = Instant::now() + timeout;
    let ended = loop {
        if unsafe { WaitForSingleObject(process, 100) } == WAIT_OBJECT_0 {
            break true;
        }
        if stopped.load(Ordering::Relaxed) || Instant::now() >= until {
            break false;
        }
    };
    if !ended {
        let _ = child.kill();
    }
    let status = child.wait().ok();
    // Anything it left running goes with it.
    drop(job);
    let (stdout, stderr) = (stdout.join().ok()?, stderr.join().ok()?);
    let success = match status.filter(|_| ended) {
        Some(status) => status.success(),
        None if stopped.load(Ordering::Relaxed) => false,
        None => return None,
    };
    Some(Output {
        stdout,
        stderr,
        success,
    })
}

/// `ms` (Unix time) on this computer's clock: its hour and minute, its weekday (0 Sunday) and its date.
fn local(ms: i64) -> Option<(SYSTEMTIME, (u16, u16, u16))> {
    // In 100 ns since 1601.
    let ticks = ms
        .checked_mul(10_000)?
        .checked_add(116_444_736_000_000_000)?;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut here = SYSTEMTIME::default();
    unsafe {
        FileTimeToSystemTime(&file, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut here).ok()?;
    }
    Some((here, (here.wYear, here.wMonth, here.wDay)))
}

/// `ms` as GNOME's Format.timeOfDay writes it ("14:32", "2:32 PM"), with its day's name before it on another day
/// ("Mon 14:32"); a reset coming (`ahead`), by its time alone within the next 20 hours.
pub fn when(ms: i64, twelve: bool, now_ms: i64, ahead: bool) -> String {
    let Some((at, date)) = local(ms) else {
        return String::new();
    };
    let moment = crate::clock::Moment {
        hour: u32::from(at.wHour),
        minute: u32::from(at.wMinute),
        weekday: u32::from(at.wDayOfWeek),
        day: u32::from(at.wDay),
        month: u32::from(at.wMonth),
    };
    let (time, meridiem) = crate::clock::time(moment, twelve);
    let time = if meridiem.is_empty() {
        time
    } else {
        format!("{time} {meridiem}")
    };
    let alone = if ahead {
        ms - now_ms < SOON_MS
    } else {
        let today = unsafe { GetLocalTime() };
        date == (today.wYear, today.wMonth, today.wDay)
    };
    if alone {
        time
    } else {
        format!("{} {time}", DAYS[usize::from(at.wDayOfWeek) % 7])
    }
}

/// Each alert's key, kept for as long as Isle runs (an alert's key lasts as long; there are a few at most: one per
/// plan and limit).
fn key(provider: &str, window: &str) -> &'static str {
    static KEYS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let wanted = format!("usage:{provider}:{window}");
    let mut keys = KEYS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(key) = keys.iter().find(|key| **key == wanted) {
        return key;
    }
    let key: &'static str = Box::leak(wanted.into_boxed_str());
    keys.push(key);
    key
}

impl App {
    /// A click on its page.
    pub(super) fn usage_ask(&mut self, ask: Ask) {
        match ask {
            Ask::Show(index) => self.island.usage.show(index, Instant::now()),
        }
        if !self.island.moving() {
            let _ = self.island.draw(&self.graphics);
        }
    }

    /// Its MESSAGE came: new numbers, a limit nearing its end.
    pub(super) fn usage_message(&mut self, wparam: WPARAM, lparam: LPARAM) {
        let _ = (wparam, lparam);
        let (usage, marks) = self.usage.take();
        if let Some(usage) = usage {
            self.island.usage.twelve = super::twelve_hour(&self.settings);
            if self.island.usage.set(usage) {
                // Its tab came or went.
                self.island.changed(&self.graphics, &self.settings);
            } else if !self.island.moving() {
                let _ = self.island.draw(&self.graphics);
            }
            self.follow_ticks();
        }
        for mark in marks {
            self.usage_alert(mark);
        }
    }

    /// One of its TIMERS fired.
    pub(super) fn usage_timer(&mut self, id: usize) {
        let _ = id;
    }

    /// Settings changed (or Isle started): what to read, and how the page shows it.
    pub(super) fn usage_settings(&mut self) {
        let s = &self.settings;
        self.usage.configure(Config {
            enabled: s.usage_enabled,
            claude: s.usage_claude,
            codex: s.usage_codex,
            grok: s.usage_grok && usage::offered("grok"),
            agy: s.usage_agy,
            warn: f64::from(s.usage_warn),
            critical: f64::from(s.usage_critical),
        });
        self.island.usage.set_look(
            &s.usage_order,
            s.usage_layout,
            s.usage_warn,
            s.usage_critical,
        );
        self.island.usage.twelve = super::twelve_hour(s);
        // Off, its tab goes at once.
        if !s.usage_enabled && self.island.usage.set(Usage::default()) {
            self.island.changed(&self.graphics, &self.settings);
        }
    }

    /// The island opened, or turned its page: on the Usage page, fresh numbers, and its bars grow in. With no
    /// plan found yet there is no such page to open: then who is signed in is looked at again, so a plan signed
    /// in to since has its tab the next time, with nothing in Settings to switch off and on.
    pub(super) fn usage_opened(&mut self) {
        if self.island.state == State::Open && self.island.page() == Kind::Usage {
            self.usage.refresh();
            self.island.usage.activate(Instant::now());
        } else if self.settings.usage_enabled && !self.island.usage.available() {
            self.usage.look();
        }
    }

    /// A limit passed a mark: the plan's logo in a ring of its share, "86%" beside it, in its colour; red once
    /// nearly used up (alerts.js's `usage`).
    fn usage_alert(&mut self, mark: Mark) {
        let plan = usage::alert_plan(&mark.provider);
        let critical = mark.percent.round() >= f64::from(self.settings.usage_critical);
        let tone = if critical {
            Some(crate::look::RED)
        } else {
            plan.map(usage::accent)
        };
        let reset = (mark.resets_at_ms > 0).then(|| {
            when(
                mark.resets_at_ms,
                super::twelve_hour(&self.settings),
                now_ms(),
                true,
            )
        });
        self.post(Alert {
            key: key(&mark.provider, &mark.window),
            lead: Lead::Gauge {
                icon: plan.and_then(usage::logo).unwrap_or("isle-gauge"),
                share: (mark.percent / 100.0).clamp(0.0, 1.0),
                value: format!("{}%", mark.percent.round()),
            },
            subtitle: usage::alert_subtitle(&mark.window, reset.as_deref()),
            title: mark.provider,
            tone,
            action: None,
            millis: ALERT_MS,
            page: Some(Kind::Usage),
            trail: super::osd::Trail::None,
            ..Default::default()
        });
    }
}
