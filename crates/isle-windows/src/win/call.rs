// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Calls on Windows (gnome-extension/src/call.js): an app holding a microphone for a call, the window it is in, and
//! the microphone's mute.
//!
//! Windows lists, for each microphone, the apps recording from it (its audio sessions, active while they record),
//! and says when one comes (IAudioSessionNotification), when one starts or stops (each session's
//! IAudioSessionEvents), when a microphone comes or goes (IMMNotificationClient) and when one is muted
//! (IAudioEndpointVolumeCallback): nothing is polled. Which recording is a call's is GNOME's rule (`crate::call`): a
//! call app's, or a browser's while one of its windows shows a call's page. The call's window is followed as GNOME
//! follows it, from title changes and closings in its own process only, asked of Windows while a call is on; the
//! camera in use makes it a video call (Windows' record of the apps using the camera, read again only as it changes).
//!
//! All of that runs on a thread of its own, in COM's multithreaded apartment (where Windows sends these
//! notifications), which tells the island's window when the call changed. The island's thread only draws, asks the
//! thread to mute, and brings the call's window to the front.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, HANDLE, HWND, LPARAM, PROPERTYKEY,
    WAIT_FAILED, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWM_CLOAKED_APP, DWM_CLOAKED_INHERITED, DWMWA_CLOAKED, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut,
};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, AudioSessionDisconnectReason, AudioSessionState,
    AudioSessionStateActive, DEVICE_STATE, DEVICE_STATE_ACTIVE, EDataFlow, ERole,
    IAudioSessionControl, IAudioSessionControl2, IAudioSessionEvents, IAudioSessionEvents_Impl,
    IAudioSessionManager2, IAudioSessionNotification, IAudioSessionNotification_Impl,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
    eCapture,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME,
    RegCloseKey, RegEnumKeyExW, RegNotifyChangeKeyValue, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcessId, INFINITE, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, SetEvent,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Shell::SHDefExtractIconW;
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DestroyIcon, DispatchMessageW, EVENT_OBJECT_DESTROY, EVENT_OBJECT_NAMECHANGE,
    EnumWindows, FindWindowExW, GA_ROOT, GW_OWNER, GWL_EXSTYLE, GetAncestor, GetForegroundWindow,
    GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    HICON, IsIconic, IsWindow, IsWindowVisible, MSG, MWMO_INPUTAVAILABLE,
    MsgWaitForMultipleObjectsEx, OBJID_WINDOW, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT,
    SW_RESTORE, SetForegroundWindow, ShowWindow, TranslateMessage, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_APP, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, GUID, HSTRING, Interface, PCWSTR, PWSTR, Ref, Result, implement, w};

use super::App;
use super::pages::Kind;
use super::pages::call::Ask;
use crate::call::{
    AppKind, Follow, RECHECK_MS, Step, Tracker, Verdict, Window, app_of_program, browser_family,
    is_browser, is_call_app, is_engine_name, is_recorder, web_call_shown,
};
use crate::layout::State;

/// What the call's thread sends the island's window: the call changed.
pub const MESSAGE: u32 = WM_APP + 42;
const CHANGED: usize = 0;

/// An app's icon is drawn at most 40 px (the preview's, pages/call.js): read this big, for a display at 300%.
const ICON_SIZE: u32 = 128;
/// Windows' record of the apps using the camera: each app's LastUsedTimeStop is 0 while it does.
const CAMERA_KEY: PCWSTR = w!(
    "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\webcam"
);

/// An app's icon: its pixels, premultiplied BGRA, top row first.
#[derive(Debug, PartialEq, Eq)]
pub struct Icon {
    /// Each icon read has its own, so a page knows its own copy of it.
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The call, as the island shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Now {
    /// When its microphone was first held: its length counts from here.
    pub since: Instant,
    /// Its service ("Google Meet") once its window named one, else its app's name (call.js's `name`).
    pub name: String,
    /// Its window (0: none known).
    pub window: isize,
    /// The camera on too: a video call.
    pub video: bool,
    /// Its microphone muted (for every app, as GNOME mutes the microphone).
    pub muted: bool,
    pub icon: Option<Arc<Icon>>,
}

/// What the island's thread and the call's share: the call as known, and what the island asks.
#[derive(Default)]
struct Shared {
    now: Option<Now>,
    others_recording: bool,
    enabled: bool,
    mute: bool,
    quit: bool,
}

fn lock(shared: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Service {
    shared: Arc<Mutex<Shared>>,
    /// Wakes the call's thread (an event, kept as a number: it crosses threads).
    wake: Option<isize>,
}

impl Service {
    /// Starts following calls for the island's window `hwnd`, while `enabled` (Settings → Calls in the island).
    pub fn start(hwnd: HWND, enabled: bool) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            enabled,
            ..Shared::default()
        }));
        let wake = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }
            .ok()
            .map(|event| event.0 as isize);
        let started = wake.is_some_and(|wake| {
            let island = hwnd.0 as isize;
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("isle-calls".into())
                .spawn(move || run(island, shared, wake))
                .is_ok()
        });
        Self {
            shared,
            wake: wake.filter(|_| started),
        }
    }

    /// The call, while one is on.
    pub fn now(&self) -> Option<Now> {
        lock(&self.shared).now.clone()
    }

    /// Whether an app besides the call's records too (call.js's `othersRecording`): the microphone's privacy dot
    /// still shows then, though the green phone says the microphone is on.
    #[allow(dead_code)]
    pub fn others_recording(&self) -> bool {
        lock(&self.shared).others_recording
    }

    fn ask(&self, change: impl FnOnce(&mut Shared)) {
        change(&mut lock(&self.shared));
        if let Some(wake) = self.wake {
            unsafe {
                let _ = SetEvent(HANDLE(wake as *mut _));
            }
        }
    }

    /// Mutes or unmutes the call's microphone.
    pub fn mute(&self) {
        self.ask(|shared| shared.mute = true);
    }

    /// Settings turned calls on or off: off, a call ends at once and Windows is no longer asked about microphones.
    pub fn set_enabled(&self, enabled: bool) {
        if lock(&self.shared).enabled != enabled {
            self.ask(|shared| shared.enabled = enabled);
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.ask(|shared| shared.quit = true);
    }
}

impl App {
    /// Its MESSAGE came: the call changed. A new call is what the island opens on next (call.js's `started`).
    pub(super) fn call_message(&mut self, _wparam: WPARAM, _lparam: LPARAM) {
        let now = self.call.now();
        if now.is_some() && self.island.call.view.is_none() && self.island.state != State::Open {
            self.island.show_page(Kind::Call);
        }
        self.island.set_call(&self.graphics, now, &self.settings);
        self.follow_ticks();
    }

    /// A click on the Call page.
    pub(super) fn call_ask(&mut self, ask: Ask) {
        match ask {
            Ask::Mute => self.call.mute(),
            Ask::Open => {
                // Back to the call, and the island closes (pages/call.js's `_open`).
                if let Some(call) = &self.island.call.view {
                    raise(call.window);
                }
                self.island
                    .go(&self.graphics, State::Closed, &self.settings);
                self.follow_ticks();
            }
        }
    }

    /// Settings changed: calls on or off, the preview allowed or not.
    pub(super) fn call_adopted(&mut self) {
        self.call.set_enabled(self.settings.call_activity);
        if self.island.call.preview != self.settings.call_preview {
            self.island.call.preview = self.settings.call_preview;
            let _ = self.island.draw(&self.graphics);
        }
    }
}

/// Brings `window` to the front (GNOME's `Main.activateWindow`), back from the taskbar if minimized. The island never
/// takes the keyboard, but the click on it was the last input, so Windows lets Isle hand the front to the call; where
/// it still won't, it lights the window's button on the taskbar instead. No input is shared with another app's thread
/// for it: one that hangs would hang the island too.
fn raise(window: isize) {
    let hwnd = HWND(window as *mut _);
    unsafe {
        if window == 0 || !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// What Windows calls as microphones and their recordings change: each only says what changed and wakes the call's
/// thread (it is called on Windows' own threads, and must not wait).
#[implement(
    IAudioSessionNotification,
    IAudioSessionEvents,
    IMMNotificationClient,
    IAudioEndpointVolumeCallback
)]
struct Waker {
    wake: isize,
    news: Arc<News>,
}

/// What Windows said changed since the call's thread last looked: a microphone came or went, a recording began or
/// ended, a microphone's volume or mute changed (often, while an app adjusts its level: only the mute is read again
/// then).
#[derive(Default)]
struct News {
    devices: AtomicBool,
    recordings: AtomicBool,
    volume: AtomicBool,
}

impl Waker {
    fn tell(&self, what: &AtomicBool) {
        what.store(true, Ordering::Relaxed);
        unsafe {
            let _ = SetEvent(HANDLE(self.wake as *mut _));
        }
    }

    fn recordings_changed(&self) {
        self.tell(&self.news.recordings);
    }

    fn devices_changed(&self) {
        self.tell(&self.news.devices);
    }
}

impl IAudioSessionNotification_Impl for Waker_Impl {
    fn OnSessionCreated(&self, _session: Ref<IAudioSessionControl>) -> Result<()> {
        self.recordings_changed();
        Ok(())
    }
}

impl IAudioSessionEvents_Impl for Waker_Impl {
    fn OnDisplayNameChanged(&self, _name: &PCWSTR, _context: *const GUID) -> Result<()> {
        Ok(())
    }

    fn OnIconPathChanged(&self, _path: &PCWSTR, _context: *const GUID) -> Result<()> {
        Ok(())
    }

    fn OnSimpleVolumeChanged(
        &self,
        _volume: f32,
        _mute: BOOL,
        _context: *const GUID,
    ) -> Result<()> {
        Ok(())
    }

    fn OnChannelVolumeChanged(
        &self,
        _count: u32,
        _volumes: *const f32,
        _changed: u32,
        _context: *const GUID,
    ) -> Result<()> {
        Ok(())
    }

    fn OnGroupingParamChanged(&self, _grouping: *const GUID, _context: *const GUID) -> Result<()> {
        Ok(())
    }

    fn OnStateChanged(&self, _state: AudioSessionState) -> Result<()> {
        self.recordings_changed();
        Ok(())
    }

    fn OnSessionDisconnected(&self, _reason: AudioSessionDisconnectReason) -> Result<()> {
        self.recordings_changed();
        Ok(())
    }
}

impl IMMNotificationClient_Impl for Waker_Impl {
    fn OnDeviceStateChanged(&self, _device: &PCWSTR, _state: DEVICE_STATE) -> Result<()> {
        self.devices_changed();
        Ok(())
    }

    fn OnDeviceAdded(&self, _device: &PCWSTR) -> Result<()> {
        self.devices_changed();
        Ok(())
    }

    fn OnDeviceRemoved(&self, _device: &PCWSTR) -> Result<()> {
        self.devices_changed();
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        _flow: EDataFlow,
        _role: ERole,
        _device: &PCWSTR,
    ) -> Result<()> {
        // Every microphone is followed, the default or not: nothing to do.
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _device: &PCWSTR, _key: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

impl IAudioEndpointVolumeCallback_Impl for Waker_Impl {
    fn OnNotify(&self, _data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.tell(&self.news.volume);
        Ok(())
    }
}

/// A microphone: its recordings and its volume (its mute).
struct Device {
    id: String,
    manager: IAudioSessionManager2,
    volume: Option<IAudioEndpointVolume>,
    sessions: Vec<Session>,
}

/// A recording Windows told of, as it was registered for its news.
struct Session {
    key: String,
    control: IAudioSessionControl2,
}

/// A recording under way.
struct Live {
    key: String,
    pid: u32,
    /// The name it gives itself (often none).
    name: String,
    device: String,
}

/// A process: its parent, and its program's file name without ".exe".
struct Process {
    parent: u32,
    stem: String,
}

/// A top-level window as a person sees it: its process (the app's own, for a Store app's frame) and its title.
struct Top {
    hwnd: isize,
    pid: u32,
    title: String,
}

/// The app a recording is: the process found for it, its program's name, and what it is to a call.
#[derive(Debug, Clone, PartialEq)]
struct Holder {
    pid: u32,
    stem: String,
    kind: AppKind,
}

/// The call's app and recording.
struct Call {
    key: String,
    device: String,
    app: Holder,
    /// Its app's name (its program's description, as the Start menu names it).
    name: String,
    icon: Option<Arc<Icon>>,
}

thread_local! {
    /// The call's window events (closed, retitled), as Windows gives them to the call's thread between waits.
    static SEEN: RefCell<Vec<(u32, isize)>> = const { RefCell::new(Vec::new()) };
}

/// The call's thread: Windows' audio objects belong to it.
fn run(island: isize, shared: Arc<Mutex<Shared>>, wake: isize) {
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        return;
    }
    if let Some(mut worker) = Worker::new(island, shared, wake) {
        worker.run();
        worker.stop();
    }
    unsafe { CoUninitialize() };
}

struct Worker {
    island: isize,
    shared: Arc<Mutex<Shared>>,
    wake: HANDLE,
    origin: Instant,
    enabled: bool,
    /// The one object Windows calls, as each of its interfaces, and what it was told.
    waker: IAudioSessionNotification,
    news: Arc<News>,
    enumerator: IMMDeviceEnumerator,
    devices: Vec<Device>,
    tracker: Tracker,
    call: Option<Call>,
    follow: Follow,
    recheck_at: Option<i64>,
    hooks: Vec<HWINEVENTHOOK>,
    hooked: u32,
    camera: Option<Camera>,
    video: bool,
    muted: bool,
    others: bool,
    icons: u64,
}

impl Worker {
    fn new(island: isize, shared: Arc<Mutex<Shared>>, wake: isize) -> Option<Self> {
        let news = Arc::new(News::default());
        news.devices.store(true, Ordering::Relaxed);
        let waker: IAudioSessionNotification = Waker {
            wake,
            news: news.clone(),
        }
        .into();
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()?;
        if let Ok(client) = waker.cast::<IMMNotificationClient>() {
            let _ = unsafe { enumerator.RegisterEndpointNotificationCallback(&client) };
        }
        let enabled = lock(&shared).enabled;
        Some(Self {
            island,
            shared,
            wake: HANDLE(wake as *mut _),
            origin: Instant::now(),
            enabled,
            waker,
            news,
            enumerator,
            devices: Vec::new(),
            tracker: Tracker::default(),
            call: None,
            follow: Follow::default(),
            recheck_at: None,
            hooks: Vec::new(),
            hooked: 0,
            camera: None,
            video: false,
            muted: false,
            others: false,
            icons: 0,
        })
    }

    /// Milliseconds on the thread's own clock.
    fn ms(&self) -> i64 {
        self.origin.elapsed().as_millis() as i64
    }

    /// Waits for Windows' news, the island's asks, a window's, or a time due; and does what each asks.
    fn run(&mut self) {
        let mut message = MSG::default();
        self.look();
        self.publish();
        loop {
            let mut handles = vec![self.wake];
            if let Some(camera) = &self.camera {
                handles.push(camera.event);
            }
            let waited = unsafe {
                MsgWaitForMultipleObjectsEx(
                    Some(&handles),
                    self.timeout(),
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                )
            };
            // The window events' callbacks run as the messages are taken.
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            if waited == WAIT_FAILED {
                std::thread::sleep(Duration::from_secs(1));
            }
            let index = waited.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            let due = self.tracker.deadline().is_some_and(|at| at <= self.ms());
            let (quit, enabled, mute) = {
                let mut shared = lock(&self.shared);
                (
                    shared.quit,
                    shared.enabled,
                    std::mem::take(&mut shared.mute),
                )
            };
            if quit {
                return;
            }
            if index == 1
                && let Some(camera) = &self.camera
            {
                // The camera's record changed: watched again, and read.
                camera.arm();
                self.video = camera.in_use();
            } else {
                let recordings = self.news.recordings.swap(false, Ordering::Relaxed);
                let volume = self.news.volume.swap(false, Ordering::Relaxed);
                if due
                    || recordings
                    || waited == WAIT_FAILED
                    || enabled != self.enabled
                    || self.news.devices.load(Ordering::Relaxed)
                {
                    // A recording or a microphone changed, Settings, or a time due: the recordings looked at again.
                    self.enabled = enabled;
                    self.look();
                } else if volume {
                    self.read_mute();
                }
            }
            if mute {
                self.toggle_mute();
            }
            self.windows_seen();
            if self.recheck_at.is_some_and(|at| at <= self.ms()) {
                self.recheck();
            }
            self.publish();
        }
    }

    /// Until the next time due (a call to begin or end, a window to look at again), else for ever.
    fn timeout(&self) -> u32 {
        let now = self.ms();
        [self.tracker.deadline(), self.recheck_at]
            .into_iter()
            .flatten()
            .min()
            .map(|at| (at - now).clamp(0, i64::from(INFINITE - 1)) as u32)
            .unwrap_or(INFINITE)
    }

    /// Lets go of everything Windows was asked for.
    fn stop(&mut self) {
        self.forget_devices();
        self.unhook();
        self.camera = None;
        if let Ok(client) = self.waker.cast::<IMMNotificationClient>() {
            let _ = unsafe {
                self.enumerator
                    .UnregisterEndpointNotificationCallback(&client)
            };
        }
    }

    /// Every microphone, each asked for news of its recordings and its mute.
    fn find_devices(&mut self) {
        let Ok(list) = (unsafe {
            self.enumerator
                .EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
        }) else {
            return;
        };
        let callback = self.waker.cast::<IAudioEndpointVolumeCallback>().ok();
        for index in 0..unsafe { list.GetCount() }.unwrap_or(0) {
            let Ok(device) = (unsafe { list.Item(index) }) else {
                continue;
            };
            let id = taken(unsafe { device.GetId() });
            let Ok(manager) =
                (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) })
            else {
                continue;
            };
            let _ = unsafe { manager.RegisterSessionNotification(&self.waker) };
            let volume = unsafe { device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }.ok();
            if let (Some(volume), Some(callback)) = (&volume, &callback) {
                let _ = unsafe { volume.RegisterControlChangeNotify(callback) };
            }
            self.devices.push(Device {
                id,
                manager,
                volume,
                sessions: Vec::new(),
            });
        }
    }

    fn forget_devices(&mut self) {
        let events = self.waker.cast::<IAudioSessionEvents>().ok();
        let callback = self.waker.cast::<IAudioEndpointVolumeCallback>().ok();
        for device in self.devices.drain(..) {
            if let Some(events) = &events {
                for session in &device.sessions {
                    let _ = unsafe { session.control.UnregisterAudioSessionNotification(events) };
                }
            }
            let _ = unsafe { device.manager.UnregisterSessionNotification(&self.waker) };
            if let (Some(volume), Some(callback)) = (&device.volume, &callback) {
                let _ = unsafe { volume.UnregisterControlChangeNotify(callback) };
            }
        }
    }

    /// The recordings under way on every microphone; each one new asked for its news (Windows only tells of new
    /// ones once they have been listed), each gone let go.
    fn sessions(&mut self) -> Vec<Live> {
        let events = self.waker.cast::<IAudioSessionEvents>().ok();
        let mut live = Vec::new();
        for device in &mut self.devices {
            let Ok(list) = (unsafe { device.manager.GetSessionEnumerator() }) else {
                continue;
            };
            let mut seen = Vec::new();
            for index in 0..unsafe { list.GetCount() }.unwrap_or(0) {
                let Some(control) = (unsafe { list.GetSession(index) })
                    .ok()
                    .and_then(|c| c.cast::<IAudioSessionControl2>().ok())
                else {
                    continue;
                };
                let key = format!(
                    "{}|{}",
                    device.id,
                    taken(unsafe { control.GetSessionInstanceIdentifier() })
                );
                if !device.sessions.iter().any(|s| s.key == key) {
                    if let Some(events) = &events {
                        let _ = unsafe { control.RegisterAudioSessionNotification(events) };
                    }
                    device.sessions.push(Session {
                        key: key.clone(),
                        control: control.clone(),
                    });
                }
                if unsafe { control.GetState() }.is_ok_and(|s| s == AudioSessionStateActive) {
                    live.push(Live {
                        key: key.clone(),
                        pid: unsafe { control.GetProcessId() }.unwrap_or(0),
                        name: taken(unsafe { control.GetDisplayName() }),
                        device: device.id.clone(),
                    });
                }
                seen.push(key);
            }
            device.sessions.retain(|session| {
                let keep = seen.contains(&session.key);
                if !keep && let Some(events) = &events {
                    let _ = unsafe { session.control.UnregisterAudioSessionNotification(events) };
                }
                keep
            });
        }
        live
    }

    /// The recordings looked at: a call begins, goes on or ends (call.js's `_sync` and `_begin`).
    fn look(&mut self) {
        let now = self.ms();
        if !self.enabled {
            if !self.devices.is_empty() {
                self.forget_devices();
            }
            if self.tracker.step(&[], now, false) == Step::Ended {
                self.ended();
            }
            self.others = false;
            return;
        }
        if self.devices.is_empty() || self.news.devices.swap(false, Ordering::Relaxed) {
            self.forget_devices();
            self.find_devices();
        }
        // Never Isle's own (the voice assistant listening).
        let own = unsafe { GetCurrentProcessId() };
        let live: Vec<Live> = self
            .sessions()
            .into_iter()
            .filter(|s| s.pid != 0 && s.pid != own)
            .collect();
        let (table, tops) = if live.is_empty() {
            (HashMap::new(), Vec::new())
        } else {
            let table = processes();
            let tops = top_windows(&table);
            (table, tops)
        };
        let owners: HashSet<u32> = tops.iter().map(|t| t.pid).collect();
        let mut apps = Vec::new();
        let mut candidates = Vec::new();
        for session in live {
            let app = holder(session.pid, &table, &owners);
            apps.push(app.stem.clone());
            // Recorders record rather than call.
            let program = table.get(&session.pid).map(|p| p.stem.as_str());
            if is_recorder(&app.stem) || program.is_some_and(is_recorder) {
                continue;
            }
            candidates.push((session, app));
        }
        let keys: Vec<String> = candidates.iter().map(|(s, _)| s.key.clone()).collect();
        let front = unsafe { GetForegroundWindow() }.0 as isize;
        self.tracker.hold(&keys, now, front);
        let verdicts: Vec<(String, Verdict)> = candidates
            .iter()
            .map(|(session, app)| {
                (
                    session.key.clone(),
                    self.verdict(session, app, &tops, &table),
                )
            })
            .collect();
        match self.tracker.step(&verdicts, now, true) {
            Step::Began => {
                self.follow = Follow::begin(self.tracker.since);
                self.camera = Camera::watch();
                self.video = self.camera.as_ref().is_some_and(Camera::in_use);
                self.identify(&candidates, &tops, &table, now);
            }
            Step::Kept => self.identify(&candidates, &tops, &table, now),
            Step::Ended => self.ended(),
            Step::Nothing => {}
        }
        self.others = self.call.as_ref().is_some_and(|call| {
            apps.iter()
                .any(|stem| !stem.eq_ignore_ascii_case(&call.app.stem))
        });
        self.read_mute();
    }

    /// Whether the call's microphone is muted now.
    fn read_mute(&mut self) {
        self.muted = self
            .call_volume()
            .is_some_and(|volume| unsafe { volume.GetMute() }.is_ok_and(|muted| muted.as_bool()));
    }

    /// Whether `session` is a call's (call.js's `_isCall`): a voice engine's, a call app's, or a browser's with one of
    /// its windows on a call's page (in front as the microphone opened, or showing a call under way).
    fn verdict(
        &self,
        session: &Live,
        app: &Holder,
        tops: &[Top],
        table: &HashMap<u32, Process>,
    ) -> Verdict {
        if is_engine_name(&session.name) {
            return Verdict::Call;
        }
        match app.kind {
            AppKind::Call => Verdict::Call,
            AppKind::Browser(_) => {
                let held_in = self
                    .tracker
                    .holder(&session.key)
                    .map(|h| h.held_in)
                    .unwrap_or(0);
                let windows: Vec<Window> = family(tops, table, app)
                    .map(|top| Window {
                        id: top.hwnd,
                        title: top.title.clone(),
                        focused: top.hwnd == held_in,
                    })
                    .collect();
                if web_call_shown(&windows) {
                    Verdict::Call
                } else {
                    Verdict::Maybe
                }
            }
            AppKind::Other => Verdict::No,
        }
    }

    /// The call's app and window (call.js's `_identify`): its app read once (its name and icon), its window chosen
    /// again (a known one is kept).
    fn identify(
        &mut self,
        candidates: &[(Live, Holder)],
        tops: &[Top],
        table: &HashMap<u32, Process>,
        now: i64,
    ) {
        let Some((session, app)) = candidates
            .iter()
            .find(|(s, _)| Some(&s.key) == self.tracker.stream.as_ref())
        else {
            return;
        };
        match &mut self.call {
            Some(call) if call.app.pid == app.pid => {
                call.key = session.key.clone();
                call.device = session.device.clone();
            }
            _ => {
                let path = path_of(app.pid);
                // Its program's description, else its file's name, else "Call" (call.js's `name`).
                let name = path
                    .as_deref()
                    .and_then(description)
                    .unwrap_or_else(|| app_of_program(&app.stem).to_owned());
                let name = if name.trim().is_empty() {
                    "Call".to_owned()
                } else {
                    name
                };
                self.icons += 1;
                let icon = path
                    .as_deref()
                    .and_then(|path| icon_of(path, self.icons))
                    .map(Arc::new);
                self.call = Some(Call {
                    key: session.key.clone(),
                    device: session.device.clone(),
                    app: app.clone(),
                    name,
                    icon,
                });
            }
        }
        let windows = self.windows(tops, table);
        let chosen = self.follow.choose(&windows, None, now);
        self.set_window(chosen, &windows);
    }

    /// The call's app's windows, most recently used first.
    fn windows(&self, tops: &[Top], table: &HashMap<u32, Process>) -> Vec<Window> {
        let Some(call) = &self.call else {
            return Vec::new();
        };
        let front = unsafe { GetForegroundWindow() }.0 as isize;
        family(tops, table, &call.app)
            .map(|top| Window {
                id: top.hwnd,
                title: top.title.clone(),
                focused: top.hwnd == front,
            })
            .collect()
    }

    fn set_window(&mut self, window: Option<isize>, windows: &[Window]) {
        let title = window
            .and_then(|id| windows.iter().find(|w| w.id == id))
            .map(|w| w.title.as_str())
            .unwrap_or_default();
        self.follow.set(window, title);
        self.rehook();
    }

    fn ended(&mut self) {
        self.call = None;
        self.follow = Follow::default();
        self.recheck_at = None;
        self.unhook();
        self.camera = None;
        self.video = false;
        self.muted = false;
    }

    /// The call's microphone's volume (its mute).
    fn call_volume(&self) -> Option<&IAudioEndpointVolume> {
        let call = self.call.as_ref()?;
        self.devices
            .iter()
            .find(|device| device.id == call.device)?
            .volume
            .as_ref()
    }

    /// Mutes or unmutes the call's microphone, for every app as GNOME mutes its microphone; Windows' news of it
    /// comes back, and the island shows it then.
    fn toggle_mute(&self) {
        if let Some(volume) = self.call_volume() {
            unsafe {
                let muted = volume.GetMute().is_ok_and(|m| m.as_bool());
                let _ = volume.SetMute(!muted, std::ptr::null());
            }
        }
    }

    /// Window events are asked of Windows for the process the call's window is in (its app's, while it has none):
    /// that window closing, and titles changing as its tabs move.
    fn rehook(&mut self) {
        let pid = match self.follow.window {
            Some(window) => {
                let mut pid = 0;
                unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut pid)) };
                pid
            }
            None => self.call.as_ref().map(|c| c.app.pid).unwrap_or(0),
        };
        if pid == self.hooked && !self.hooks.is_empty() {
            return;
        }
        self.unhook();
        if pid == 0 {
            return;
        }
        for event in [EVENT_OBJECT_DESTROY, EVENT_OBJECT_NAMECHANGE] {
            let hook = unsafe {
                SetWinEventHook(
                    event,
                    event,
                    None,
                    Some(window_event),
                    pid,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            if !hook.is_invalid() {
                self.hooks.push(hook);
            }
        }
        self.hooked = pid;
    }

    fn unhook(&mut self) {
        for hook in self.hooks.drain(..) {
            unsafe {
                let _ = UnhookWinEvent(hook);
            }
        }
        self.hooked = 0;
        SEEN.with(|seen| seen.borrow_mut().clear());
    }

    /// The window events that came: the call's window closed, a title changed.
    fn windows_seen(&mut self) {
        let seen = SEEN.with(|seen| std::mem::take(&mut *seen.borrow_mut()));
        if seen.is_empty() || self.call.is_none() {
            return;
        }
        let now = self.ms();
        for (event, id) in seen {
            if event == EVENT_OBJECT_DESTROY {
                if Some(id) == self.follow.window {
                    let table = processes();
                    let tops = top_windows(&table);
                    let windows: Vec<Window> = self
                        .windows(&tops, &table)
                        .into_iter()
                        .filter(|w| w.id != id)
                        .collect();
                    self.follow.closed(&windows, now);
                    self.rehook();
                } else {
                    self.follow.forget(id);
                }
                continue;
            }
            let hwnd = HWND(id as *mut _);
            if unsafe { GetAncestor(hwnd, GA_ROOT) } != hwnd {
                continue;
            }
            if self.follow.retitled(id, &title_of(hwnd), now) && self.recheck_at.is_none() {
                self.recheck_at = Some(now + RECHECK_MS);
            }
        }
    }

    /// Shortly after a title change, the window that shows the call, if another now (call.js's `_recheckWindow`).
    fn recheck(&mut self) {
        self.recheck_at = None;
        if self.call.is_none() {
            return;
        }
        let table = processes();
        let tops = top_windows(&table);
        let windows = self.windows(&tops, &table);
        let chosen = self.follow.choose(&windows, None, self.ms());
        if chosen.is_some() && chosen != self.follow.window {
            self.set_window(chosen, &windows);
        }
    }

    /// Tells the island's window when the call changed.
    fn publish(&mut self) {
        let now = self
            .call
            .as_ref()
            .filter(|_| self.tracker.active)
            .map(|call| Now {
                since: self.origin + Duration::from_millis(self.tracker.since.max(0) as u64),
                name: self
                    .follow
                    .service
                    .map(str::to_owned)
                    .unwrap_or_else(|| call.name.clone()),
                window: self.follow.window.unwrap_or(0),
                video: self.video,
                muted: self.muted,
                icon: call.icon.clone(),
            });
        let changed = {
            let mut shared = lock(&self.shared);
            let changed = shared.now != now || shared.others_recording != self.others;
            shared.now = now;
            shared.others_recording = self.others;
            changed
        };
        if changed {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(self.island as *mut _)),
                    MESSAGE,
                    WPARAM(CHANGED),
                    LPARAM(0),
                );
            }
        }
    }
}

/// Windows told of a window event in the call's process: noted for the thread to take between waits.
unsafe extern "system" fn window_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 {
        return;
    }
    SEEN.with(|seen| {
        if let Ok(mut seen) = seen.try_borrow_mut()
            && seen.len() < 512
        {
            seen.push((event, window.0 as isize));
        }
    });
}

/// A string Windows made for Isle, read and given back.
fn taken(text: Result<PWSTR>) -> String {
    match text {
        Ok(text) if !text.is_null() => {
            let read = unsafe { text.to_string() }.unwrap_or_default();
            unsafe { CoTaskMemFree(Some(text.0 as *const _)) };
            read
        }
        _ => String::new(),
    }
}

/// A program's file name without ".exe".
fn stem(file: &str) -> String {
    let cut = file.len().saturating_sub(4);
    match file.get(cut..) {
        Some(end) if end.eq_ignore_ascii_case(".exe") => file[..cut].to_owned(),
        _ => file.to_owned(),
    }
}

/// Every process, by its id: its parent and its program.
fn processes() -> HashMap<u32, Process> {
    let mut table = HashMap::new();
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return table;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        let length = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        table.insert(
            entry.th32ProcessID,
            Process {
                parent: entry.th32ParentProcessID,
                stem: stem(&String::from_utf16_lossy(&entry.szExeFile[..length])),
            },
        );
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    unsafe {
        let _ = CloseHandle(snapshot);
    }
    table
}

/// The app of process `pid` (call.js's `_appOfProcess`): it, or the process that started it (at most four hops), the
/// first that is a call app, a browser, or has a window of its own. A helper with none (a browser's sound process,
/// the web view an app draws its pages in) is its app's.
fn holder(pid: u32, table: &HashMap<u32, Process>, owners: &HashSet<u32>) -> Holder {
    let mut at = pid;
    let mut first = None;
    for _ in 0..5 {
        let Some(process) = table.get(&at) else {
            break;
        };
        let stem = process.stem.clone();
        first.get_or_insert_with(|| (at, stem.clone()));
        if is_call_app(app_of_program(&stem)) {
            return Holder {
                pid: at,
                stem,
                kind: AppKind::Call,
            };
        }
        if let Some(family) = browser_family(&stem) {
            return Holder {
                pid: at,
                stem,
                kind: AppKind::Browser(family),
            };
        }
        if owners.contains(&at) {
            return Holder {
                pid: at,
                stem,
                kind: AppKind::Other,
            };
        }
        if process.parent == 0 || process.parent == at {
            break;
        }
        at = process.parent;
    }
    let (pid, stem) = first.unwrap_or((pid, String::new()));
    Holder {
        pid,
        stem,
        kind: AppKind::Other,
    }
}

/// The windows of `app`'s kind: a browser's family (a Meet tab in one browser is no call in another), else its
/// program's.
fn family<'a>(
    tops: &'a [Top],
    table: &'a HashMap<u32, Process>,
    app: &'a Holder,
) -> impl Iterator<Item = &'a Top> + 'a {
    tops.iter().filter(move |top| {
        let Some(process) = table.get(&top.pid) else {
            return false;
        };
        match app.kind {
            AppKind::Browser(family) => {
                is_browser(&process.stem) && browser_family(&process.stem) == Some(family)
            }
            _ => process.stem.eq_ignore_ascii_case(&app.stem),
        }
    })
}

/// The top-level windows a person sees, front to back; a Store app's frame counted as the app's own window.
fn top_windows(table: &HashMap<u32, Process>) -> Vec<Top> {
    let mut found: Vec<Top> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&raw mut found as isize));
    }
    for top in &mut found {
        if table
            .get(&top.pid)
            .is_some_and(|p| p.stem.eq_ignore_ascii_case("ApplicationFrameHost"))
            && let Ok(inner) = unsafe {
                FindWindowExW(
                    Some(HWND(top.hwnd as *mut _)),
                    None,
                    w!("Windows.UI.Core.CoreWindow"),
                    PCWSTR::null(),
                )
            }
        {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(inner, Some(&mut pid)) };
            if pid != 0 {
                top.pid = pid;
            }
        }
    }
    found
}

unsafe extern "system" fn collect(hwnd: HWND, found: LPARAM) -> BOOL {
    let found = unsafe { &mut *(found.0 as *mut Vec<Top>) };
    if usable(hwnd) {
        let title = title_of(hwnd);
        if !title.is_empty() {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            found.push(Top {
                hwnd: hwnd.0 as isize,
                pid,
                title,
            });
        }
    }
    true.into()
}

/// A window of its own on the desktop (call.js's NORMAL, not skipping the taskbar): shown, not owned by another,
/// not a tool window, not hidden by its app (one on another desktop counts).
fn usable(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool()
            || GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid())
            || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
        {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        cloaked & (DWM_CLOAKED_APP | DWM_CLOAKED_INHERITED) == 0
    }
}

/// A window's title (read without asking its app, which never hangs on an app that doesn't answer).
fn title_of(hwnd: HWND) -> String {
    let length = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize;
    if length == 0 {
        return String::new();
    }
    let mut text = vec![0u16; length + 1];
    let read = unsafe { GetWindowTextW(hwnd, &mut text) }.max(0) as usize;
    String::from_utf16_lossy(&text[..read.min(length)])
}

/// The full path of process `pid`'s program.
fn path_of(pid: u32) -> Option<String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    let read = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    };
    unsafe {
        let _ = CloseHandle(process);
    }
    read.ok()?;
    Some(String::from_utf16_lossy(
        &buffer[..(length as usize).min(buffer.len())],
    ))
}

/// A program's description ("Microsoft Teams"), as the Start menu and the Task Manager name it.
fn description(path: &str) -> Option<String> {
    let file = HSTRING::from(path);
    let size = unsafe { GetFileVersionInfoSizeW(&file, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()) }.ok()?;
    let query = |what: &HSTRING| -> Option<(*const u8, u32)> {
        let mut value = std::ptr::null_mut();
        let mut length = 0u32;
        unsafe { VerQueryValueW(data.as_ptr().cast(), what, &mut value, &mut length) }
            .as_bool()
            .then_some((value as *const u8, length))
            .filter(|(value, length)| !value.is_null() && *length > 0)
    };
    // Its first language, else US English in Unicode.
    let (language, page) = query(&HSTRING::from("\\VarFileInfo\\Translation"))
        .filter(|(_, length)| *length >= 4)
        .map(|(value, _)| unsafe {
            let pair = value as *const u16;
            (pair.read_unaligned(), pair.add(1).read_unaligned())
        })
        .unwrap_or((0x0409, 0x04b0));
    let (value, length) = query(&HSTRING::from(format!(
        "\\StringFileInfo\\{language:04x}{page:04x}\\FileDescription"
    )))?;
    let text = unsafe { std::slice::from_raw_parts(value as *const u16, length as usize) };
    let text = String::from_utf16_lossy(text);
    let text = text.trim_end_matches('\0').trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// A program's icon, read from its file by Windows' own shell and turned into pixels by Windows' imaging.
fn icon_of(path: &str, id: u64) -> Option<Icon> {
    let mut large = HICON::default();
    unsafe {
        SHDefExtractIconW(
            &HSTRING::from(path),
            0,
            0,
            Some(&mut large),
            None,
            ICON_SIZE,
        )
    }
    .ok()
    .ok()?;
    if large.is_invalid() {
        return None;
    }
    let read = (|| -> Result<(u32, u32, Vec<u8>)> {
        unsafe {
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let bitmap = factory.CreateBitmapFromHICON(large)?;
            let converter = factory.CreateFormatConverter()?;
            converter.Initialize(
                &bitmap,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )?;
            let (mut width, mut height) = (0, 0);
            converter.GetSize(&mut width, &mut height)?;
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            converter.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
            Ok((width, height, pixels))
        }
    })();
    unsafe {
        let _ = DestroyIcon(large);
    }
    let (width, height, pixels) = read.ok()?;
    (width > 0 && height > 0).then_some(Icon {
        id,
        width,
        height,
        pixels,
    })
}

/// Windows' record of the apps using the camera, watched while a call is on.
struct Camera {
    key: HKEY,
    event: HANDLE,
}

impl Camera {
    fn watch() -> Option<Self> {
        let mut key = HKEY::default();
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, CAMERA_KEY, None, KEY_READ, &mut key) }
            != ERROR_SUCCESS
        {
            return None;
        }
        let Ok(event) = (unsafe { CreateEventW(None, false, false, PCWSTR::null()) }) else {
            unsafe {
                let _ = RegCloseKey(key);
            }
            return None;
        };
        let camera = Self { key, event };
        camera.arm();
        Some(camera)
    }

    /// Asks Windows to signal the event at the record's next change (once; asked again each time).
    fn arm(&self) {
        unsafe {
            let _ = RegNotifyChangeKeyValue(
                self.key,
                true,
                REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME,
                Some(self.event),
                true,
            );
        }
    }

    /// Whether any app uses the camera now: a Store app's own entry, or a program's under "NonPackaged".
    fn in_use(&self) -> bool {
        any_using(self.key, true)
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.key);
            let _ = CloseHandle(self.event);
        }
    }
}

fn any_using(key: HKEY, top: bool) -> bool {
    let mut index = 0;
    while index < 4096 {
        let mut name = [0u16; 512];
        let mut length = name.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut length,
                None,
                None,
                None,
                None,
            )
        };
        index += 1;
        if status == ERROR_NO_MORE_ITEMS {
            break;
        }
        if status != ERROR_SUCCESS {
            continue;
        }
        let name = &name[..(length as usize).min(name.len())];
        let mut sub = HKEY::default();
        let mut wide = name.to_vec();
        wide.push(0);
        if unsafe { RegOpenKeyExW(key, PCWSTR(wide.as_ptr()), None, KEY_READ, &mut sub) }
            != ERROR_SUCCESS
        {
            continue;
        }
        let using = if top && String::from_utf16_lossy(name) == "NonPackaged" {
            any_using(sub, false)
        } else {
            qword(sub, w!("LastUsedTimeStart")).is_some_and(|start| start > 0)
                && qword(sub, w!("LastUsedTimeStop")) == Some(0)
        };
        unsafe {
            let _ = RegCloseKey(sub);
        }
        if using {
            return true;
        }
    }
    false
}

fn qword(key: HKEY, name: PCWSTR) -> Option<u64> {
    let mut value = 0u64;
    let mut size = size_of::<u64>() as u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            name,
            None,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS && size == 8).then_some(value)
}
