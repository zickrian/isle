// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The volume and the brightness in the island (`replace-osd`, GNOME's `osd` alert in alerts.js and its level in
//! peek.js), as the user changes them.
//!
//! The volume is the default output's (Windows' "Speakers" or "Headphones"), heard from Windows as it changes
//! (IAudioEndpointVolume's change notifications, which come only for the output's own volume and mute, never an
//! app's own volume in the mixer), on whichever output is the default, followed as that changes. Isle never sets
//! the volume itself, so every change heard is someone else's: the keys, Windows' slider, an app. The brightness is
//! the built-in display's, heard from WMI (`WmiMonitorBrightnessEvent`, root\wmi) where Windows sets the display's
//! brightness itself (a laptop's own screen; a desktop's monitor has none there, and nothing is watched).
//!
//! Windows shows its own volume and brightness flyout too, and has no way for an app to hide it: the island shows
//! its own alongside (Settings' row says so). Each is watched on a thread of its own, idle until Windows calls; the
//! island is sent a message, at most one at a time, and reads the latest when it comes.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    ERROR_SUCCESS, HLOCAL, HWND, LPARAM, LocalFree, PROPERTYKEY, WPARAM,
};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoSetProxyBlanket, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, STGM_READ,
};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, PowerGetActiveScheme, PowerReadACValueIndex, PowerReadDCValueIndex,
    SYSTEM_POWER_STATUS,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
    WBEM_INFINITE, WBEM_S_TIMEDOUT, WbemLocator,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{BSTR, GUID, IUnknown, PCWSTR, Param, Result, implement, w};

use super::App;
use super::alert::{Alert, Lead};
use super::pages::Cx;
use super::text::Style;
use crate::layout::State;
use crate::osd::{Fill, Glyph, LEVEL_WIDTH, MOVES_FOR, OSD_MS, Reading};

/// What the watchers send the island's window when the volume or the brightness changed.
pub const MESSAGE: u32 = WM_APP + 36;
/// The key of a level's alert (`osd`), and those that pass by themselves and never come back after another
/// showed over them (`transient`: the level, Caps Lock's `keyboard`).
pub const KEY: &str = "osd";
const PASSING: [&str; 2] = [KEY, "keyboard"];
/// A level's room beside its figure, and the figure's least width (`.isle-peek-level-box`, `.isle-peek-level-text`);
/// the bar's height and corners (`.isle-level`).
const LEVEL_SPACING: f64 = 8.0;
const LEVEL_TEXT: f64 = 30.0;
const LEVEL_HEIGHT: f64 = 5.0;
const LEVEL_RADIUS: f64 = 3.0;
/// The level's track: on black, and lighter on glass (`.isle-level`, `#isleIsland.isle-translucent .isle-level`).
const TRACK: [f64; 2] = [0.18, 0.22];
/// A state's pill: 3 px above and below its word, 10 at its sides, its colour's 14% behind (`.isle-peek-status`).
const STATUS_PADDING: (f64, f64) = (3.0, 10.0);
const STATUS_FILL: f64 = 0.14;
/// The speaker and its waves (isle-speaker-*), each grown about this point of its square (`set_pivot_point`).
const SPEAKER: &str = "isle-speaker-0-symbolic";
const SPEAKER_OFF: &str = "isle-speaker-off-symbolic";
const WAVES: [&str; 3] = [
    "isle-speaker-wave-1-symbolic",
    "isle-speaker-wave-2-symbolic",
    "isle-speaker-wave-3-symbolic",
];
const WAVE_PIVOT: (f64, f64) = (0.45, 0.5);
/// The name of an output as Windows' Sound settings show it ("Speakers"): PKEY_Device_DeviceDesc.
const DEVICE_DESCRIPTION: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 2,
};
/// Windows' "Change brightness automatically when lighting changes" (GUID_VIDEO_ADAPTIVE_DISPLAY_BRIGHTNESS, in
/// GUID_VIDEO_SUBGROUP), and how recent the keyboard or the pointer must be for a change to be the user's then.
const VIDEO: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const ADAPTIVE_BRIGHTNESS: GUID = GUID::from_u128(0xfbd9aa66_9553_4097_ba44_ed6e9d65eab8);
const USER_RECENT: Duration = Duration::from_secs(3);
/// After WMI went away (restarted with Windows' updates), how long before it is asked again, and how often.
const WMI_AGAIN: Duration = Duration::from_secs(60);
const WMI_TRIES: u32 = 5;
/// How long the display's first answer is waited for.
const WMI_FIRST_MS: i32 = 10_000;
/// A watch that ran this long before WMI went away was working: its tries start again.
const WMI_STEADY: Duration = Duration::from_secs(10 * 60);

/// What ends an alert at the right when it has no button (peek.js's accessory).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Trail {
    #[default]
    None,
    /// A level bar and its figure ("42%").
    Level(Fill, String),
    /// A short state, as Caps Lock's "On".
    Status(&'static str),
}

/// What changed since the island last looked.
#[derive(Default)]
struct Told {
    /// The volume (0 to 1), whether it is muted, and the output's name.
    volume: Option<(f32, bool, String)>,
    /// The brightness, 0 to 100.
    brightness: Option<u8>,
    /// An output came, went or became the default one: a list of them on show is read again.
    outputs: bool,
    /// A message is on its way: what changes meanwhile goes with it.
    posted: bool,
}

/// The island's window, as a number the threads can carry.
#[derive(Clone, Copy)]
struct Window(usize);

pub struct Service {
    window: Window,
    told: Arc<Mutex<Told>>,
    /// The watchers started (once Settings first wants them; they stay, and are only not listened to after).
    started: bool,
}

impl Service {
    pub fn start(hwnd: HWND) -> Self {
        Self {
            window: Window(hwnd.0 as usize),
            told: Arc::default(),
            started: false,
        }
    }

    /// Starts listening to the volume and the brightness, once.
    pub fn watch(&mut self) {
        if std::mem::replace(&mut self.started, true) {
            return;
        }
        for (name, run) in [
            ("isle-volume", run_volume as fn(Window, Arc<Mutex<Told>>)),
            ("isle-brightness", run_brightness),
        ] {
            let (window, told) = (self.window, self.told.clone());
            let _ = std::thread::Builder::new()
                .name(name.into())
                .stack_size(256 * 1024)
                .spawn(move || run(window, told));
        }
    }

    /// The volume and the brightness, if they changed since the last look, and whether the outputs did.
    fn take(&self) -> (Option<(f32, bool, String)>, Option<u8>, bool) {
        match self.told.lock() {
            Ok(mut told) => {
                told.posted = false;
                (
                    told.volume.take(),
                    told.brightness.take(),
                    std::mem::take(&mut told.outputs),
                )
            }
            Err(_) => (None, None, false),
        }
    }
}

/// Notes a change and tells the island, unless a message is already on its way.
fn tell(told: &Mutex<Told>, window: Window, change: impl FnOnce(&mut Told)) {
    let Ok(mut told) = told.lock() else { return };
    change(&mut told);
    if !std::mem::replace(&mut told.posted, true) {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(window.0 as *mut _)),
                MESSAGE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

/// The default output's volume: heard on it, and on the next one whenever Windows' default output changes.
fn run_volume(window: Window, told: Arc<Mutex<Told>>) {
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
    }
    let Ok(enumerator) = (unsafe {
        CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
    }) else {
        return;
    };
    let (again, outputs) = channel();
    let follower: IMMNotificationClient = Follower {
        again,
        window,
        told: told.clone(),
    }
    .into();
    unsafe {
        let _ = enumerator.RegisterEndpointNotificationCallback(&follower);
    }
    loop {
        let bound = bind(&enumerator, window, &told);
        // Until the default output changes (several changes at once, a headset plugged in, are one).
        if outputs.recv().is_err() {
            return;
        }
        while outputs.try_recv().is_ok() {}
        if let Some((volume, watcher)) = bound {
            unsafe {
                let _ = volume.UnregisterControlChangeNotify(&watcher);
            }
        }
    }
}

/// Listens to the default output's volume, if there is one.
fn bind(
    enumerator: &IMMDeviceEnumerator,
    window: Window,
    told: &Arc<Mutex<Told>>,
) -> Option<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)> {
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.ok()?;
    let volume: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None) }.ok()?;
    let watcher: IAudioEndpointVolumeCallback = Watcher {
        window,
        told: told.clone(),
        name: device_name(&device),
    }
    .into();
    unsafe { volume.RegisterControlChangeNotify(&watcher) }.ok()?;
    Some((volume, watcher))
}

/// An output's name, as Windows' Sound settings show it.
fn device_name(device: &IMMDevice) -> String {
    unsafe {
        device
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&DEVICE_DESCRIPTION))
    }
    .map(|value| value.to_string())
    .unwrap_or_default()
}

/// Told by Windows as an output's volume or mute changes.
#[implement(IAudioEndpointVolumeCallback)]
struct Watcher {
    window: Window,
    told: Arc<Mutex<Told>>,
    name: String,
}

impl IAudioEndpointVolumeCallback_Impl for Watcher_Impl {
    fn OnNotify(&self, notify: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // Read here and nothing more: Windows waits for this to return.
        let Some(data) = (unsafe { notify.as_ref() }) else {
            return Ok(());
        };
        let (level, muted) = (data.fMasterVolume, data.bMuted.as_bool());
        tell(&self.told, self.window, |told| {
            told.volume = Some((level, muted, self.name.clone()));
        });
        Ok(())
    }
}

/// Told by Windows as the default output changes, and as outputs come and go (a headset plugged in, a speaker
/// switched off).
#[implement(IMMNotificationClient)]
struct Follower {
    again: Sender<()>,
    window: Window,
    told: Arc<Mutex<Told>>,
}

impl Follower {
    fn outputs_changed(&self) {
        tell(&self.told, self.window, |told| told.outputs = true);
    }
}

impl IMMNotificationClient_Impl for Follower_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.outputs_changed();
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.outputs_changed();
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.outputs_changed();
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            let _ = self.again.send(());
            self.outputs_changed();
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Why watching the brightness stopped.
enum Stopped {
    /// This display's brightness isn't Windows' to set: nothing to watch.
    Unsupported,
    /// WMI went away: asked again later.
    Lost,
}

/// The built-in display's brightness, from WMI, for as long as Isle runs.
fn run_brightness(window: Window, told: Arc<Mutex<Told>>) {
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
    }
    let mut tries = 0;
    while tries < WMI_TRIES {
        let started = Instant::now();
        match watch_brightness(window, &told) {
            Ok(()) | Err(Stopped::Unsupported) => return,
            Err(Stopped::Lost) => {
                // Lost after a good while (an update restarting WMI, weeks apart), not at once: tried afresh.
                tries = if started.elapsed() >= WMI_STEADY {
                    1
                } else {
                    tries + 1
                };
                std::thread::sleep(WMI_AGAIN);
            }
        }
    }
}

fn watch_brightness(window: Window, told: &Mutex<Told>) -> std::result::Result<(), Stopped> {
    let lost = |_| Stopped::Lost;
    let services = unsafe {
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).map_err(lost)?;
        locator
            .ConnectServer(
                &BSTR::from("ROOT\\WMI"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
            .map_err(lost)?
    };
    blanket(&services);
    let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
    let wql = BSTR::from("WQL");
    // Its level now; none, and Windows doesn't set this display's brightness (a desktop's monitor). No answer in
    // time is not that: WMI is still starting as Windows signs in, and is asked again.
    let now = unsafe {
        services.ExecQuery(
            &wql,
            &BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness"),
            flags,
            None,
        )
    }
    .map_err(lost)?;
    blanket(&now);
    let mut found = [None];
    let mut returned = 0u32;
    let answered = unsafe { now.Next(WMI_FIRST_MS, &mut found, &mut returned) };
    let display = match found[0]
        .take()
        .filter(|_| answered.is_ok() && returned == 1)
    {
        Some(display) => display,
        None if answered.0 == WBEM_S_TIMEDOUT.0 => return Err(Stopped::Lost),
        None => return Err(Stopped::Unsupported),
    };
    let mut last = level(&display, w!("CurrentBrightness"));
    let events = unsafe {
        services.ExecNotificationQuery(
            &wql,
            &BSTR::from("SELECT * FROM WmiMonitorBrightnessEvent"),
            flags,
            None,
        )
    }
    .map_err(lost)?;
    blanket(&events);
    loop {
        let mut objects = [None];
        let mut returned = 0u32;
        // Waits here, idle, until Windows says the brightness was set.
        let result = unsafe { events.Next(WBEM_INFINITE, &mut objects, &mut returned) };
        if result.is_err() {
            return Err(Stopped::Lost);
        }
        let Some(event) = objects[0].take().filter(|_| returned == 1) else {
            continue;
        };
        let now = level(&event, w!("Brightness"));
        // The same again (a display waking) is no change.
        if now.is_none() || now == last {
            continue;
        }
        let before = std::mem::replace(&mut last, now);
        if let Some(percent) = now.filter(|&now| {
            crate::osd::brightness_is_users(adaptive_brightness(), recent_input(), before, now)
        }) {
            tell(told, window, |told| told.brightness = Some(percent));
        }
    }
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

/// A brightness (0 to 100) read from `object`'s property `name`.
fn level(object: &IWbemClassObject, name: PCWSTR) -> Option<u8> {
    let mut value = VARIANT::default();
    unsafe { object.Get(name, 0, &mut value, None, None) }.ok()?;
    u32::try_from(&value).ok().map(|v| v.min(100) as u8)
}

/// Whether Windows changes the brightness by itself with the light around (Settings → Display → "Change brightness
/// automatically when lighting changes").
fn adaptive_brightness() -> bool {
    unsafe {
        let mut scheme: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut scheme) != ERROR_SUCCESS || scheme.is_null() {
            return false;
        }
        let mut status = SYSTEM_POWER_STATUS::default();
        // On battery only when Windows says so (0); a desktop's "unknown" is mains.
        let battery = GetSystemPowerStatus(&mut status).is_ok() && status.ACLineStatus == 0;
        let mut value = 0u32;
        let read = if battery {
            PowerReadDCValueIndex(
                None,
                Some(scheme),
                Some(&VIDEO),
                Some(&ADAPTIVE_BRIGHTNESS),
                &mut value,
            ) == ERROR_SUCCESS.0
        } else {
            PowerReadACValueIndex(
                None,
                Some(scheme),
                Some(&VIDEO),
                Some(&ADAPTIVE_BRIGHTNESS),
                &mut value,
            ) == ERROR_SUCCESS
        };
        let _ = LocalFree(Some(HLOCAL(scheme.cast())));
        read && value != 0
    }
}

/// Whether the keyboard or the pointer was used within USER_RECENT (Windows' idle time; no keys are read).
fn recent_input() -> bool {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        GetLastInputInfo(&mut info).as_bool()
            && GetTickCount().wrapping_sub(info.dwTime) <= USER_RECENT.as_millis() as u32
    }
}

/// The width of what ends an alert, in pixels, if anything does.
pub fn trail_width(cx: &Cx, trail: &Trail) -> Option<f64> {
    match trail {
        Trail::None => None,
        Trail::Level(_, text) => {
            let figure = cx.line(text, Style::PeekLevel).map(|t| t.width);
            Some(cx.px(LEVEL_WIDTH + LEVEL_SPACING) + figure.unwrap_or(0.0).max(cx.px(LEVEL_TEXT)))
        }
        Trail::Status(word) => cx
            .line(word, Style::PeekLevel)
            .map(|t| t.width + cx.px(2.0 * STATUS_PADDING.1)),
    }
}

/// Draws what ends an alert from `x`, about `middle`, in the alert's colour (`rgb`; white when `neutral`).
pub fn draw_trail(cx: &Cx, trail: &Trail, (rgb, neutral): ([f64; 3], bool), x: f64, middle: f64) {
    match trail {
        Trail::None => {}
        Trail::Level(fill, text) => {
            let width = cx.px(LEVEL_WIDTH);
            let height = cx.px(LEVEL_HEIGHT);
            let radius = cx.px(LEVEL_RADIUS).min(height / 2.0);
            let top = middle - height / 2.0;
            cx.pill(
                super::pages::Rect::new(x, top, width, height),
                radius,
                cx.white(TRACK[usize::from(cx.glass)]),
            );
            let filled = (width * fill.at(cx.now)).round();
            if filled > 0.0 {
                cx.pill(
                    super::pages::Rect::new(x, top, filled, height),
                    radius.min(filled / 2.0),
                    cx.rgba(rgb, 1.0),
                );
            }
            // Its figure at the right of its own room, which is never narrower than "100%".
            if let Some(figure) = cx.line(text, Style::PeekLevel) {
                let room = figure.width.max(cx.px(LEVEL_TEXT));
                let right = x + width + cx.px(LEVEL_SPACING) + room;
                let _ = figure.draw(
                    cx.context,
                    right - figure.width,
                    middle - figure.height / 2.0,
                    cx.white(1.0),
                );
            }
        }
        Trail::Status(word) => {
            let Some(word) = cx.line(word, Style::PeekLevel) else {
                return;
            };
            let w = word.width + cx.px(2.0 * STATUS_PADDING.1);
            let h = word.height + cx.px(2.0 * STATUS_PADDING.0);
            let behind = if neutral { [1.0, 1.0, 1.0] } else { rgb };
            cx.pill(
                super::pages::Rect::new(x, middle - h / 2.0, w, h),
                h / 2.0,
                cx.rgba(behind, STATUS_FILL),
            );
            let _ = word.draw(
                cx.context,
                x + cx.px(STATUS_PADDING.1),
                middle - word.height / 2.0,
                cx.rgba(rgb, 1.0),
            );
        }
    }
}

/// Draws the volume's speaker `size` pixels square at (`x`, `y`): the speaker or the slashed one, and its waves.
pub fn draw_glyph(cx: &Cx, glyph: &Glyph, x: f64, y: f64, size: f64) {
    let (speaker, slashed) = glyph.bodies(cx.now);
    if speaker > 0.0 {
        cx.icon(SPEAKER, x, y, size, speaker);
    }
    for (index, name) in WAVES.into_iter().enumerate() {
        let (opacity, scale) = glyph.wave(index as u8, cx.now);
        if opacity <= 0.0 {
            continue;
        }
        let side = size * scale;
        cx.icon(
            name,
            x + (size - side) * WAVE_PIVOT.0,
            y + (size - side) * WAVE_PIVOT.1,
            side,
            opacity,
        );
    }
    if slashed > 0.0 {
        cx.icon(SPEAKER_OFF, x, y, size, slashed);
    }
}

impl App {
    /// Starts the system's watchers Settings wants, and follows Caps Lock while its alert is on.
    pub(super) fn follow_system(&mut self) {
        if self.settings.replace_osd {
            self.osd.watch();
        }
        if self.settings.alert_network {
            self.online.watch();
        }
        self.follow_caps_lock();
    }

    /// The volume or the brightness changed.
    pub(super) fn osd_message(&mut self) {
        let (volume, brightness, outputs) = self.osd.take();
        // "Volume and output" on screen: its slider, its words and its list of outputs follow (the keys, Windows'
        // own slider, an app, a headset plugged in).
        if (volume.is_some() || outputs)
            && self.island.shows(super::pages::Kind::Music)
            && self.island.music.audio_mode()
        {
            self.audio_read();
            if !self.island.moving() {
                let _ = self.island.draw(&self.graphics);
            }
        }
        if !self.settings.replace_osd {
            return;
        }
        if let Some((level, muted, device)) = volume {
            self.show_level(crate::osd::volume(level, muted, &device));
        }
        if let Some(percent) = brightness {
            self.show_level(crate::osd::brightness(percent));
        }
    }

    /// A level as the island's alert (`_postOsd` in controller.js): a new one grows in; one on show already
    /// changes in place; pressed on at 0% or 100%, the island stretches like a rubber band.
    fn show_level(&mut self, reading: Reading) {
        // Open, the page is in the way and Windows' own flyout says it; hidden in full screen, no one sees it.
        if self.island.hidden || self.island.state == State::Open {
            return;
        }
        let now = Instant::now();
        let before = self
            .island
            .alerts
            .shown
            .as_ref()
            .filter(|shown| shown.key == KEY && self.island.state == State::Alert);
        let level_before = before.and_then(|shown| match &shown.trail {
            Trail::Level(fill, _) => Some((fill.at(now), fill.to)),
            _ => None,
        });
        let speaker_before = before.and_then(|shown| match &shown.lead {
            Lead::Volume(glyph) => Some(glyph.now),
            _ => None,
        });
        let repeated = before.is_some_and(|shown| shown.title == reading.title)
            && level_before.is_some_and(|(_, to)| to == reading.level);
        let at_limit = reading.level >= 1.0 || reading.level <= 0.0;
        let lead = match reading.speaker {
            Some(speaker) => Lead::Volume(Glyph {
                now: speaker,
                was: speaker_before.unwrap_or_default(),
                since: now,
                fresh: speaker_before.is_none(),
            }),
            // GNOME's `display-brightness` icon, drawn in Isle's own style (OWN_ICONS in widgets.js).
            None => Lead::Icon("isle-sun-symbolic"),
        };
        let fill = Fill {
            to: reading.level,
            from: level_before.map(|(at, _)| at).unwrap_or(0.0),
            since: now,
            fresh: level_before.is_none(),
        };
        self.post_now(Alert {
            key: KEY,
            lead,
            title: reading.title.to_owned(),
            subtitle: reading.subtitle,
            tone: None,
            action: None,
            millis: OSD_MS,
            page: None,
            trail: Trail::Level(fill, reading.text),
            ..Default::default()
        });
        if at_limit && repeated {
            self.island.nudge();
        }
    }

    /// Shows `alert` at once (GNOME's 'instant' priority: the volume, Caps Lock): in front of the one on show,
    /// which comes back after it unless it was a passing one too.
    pub(super) fn post_now(&mut self, alert: Alert) {
        let other = self
            .island
            .alerts
            .shown
            .as_ref()
            .is_some_and(|shown| shown.key != alert.key);
        if self.island.state == State::Alert && other {
            self.island
                .alerts
                .shelve_unless(|shown| PASSING.contains(&shown.key));
        }
        self.post(alert);
        // Its level, its speaker, drawn as they move.
        self.island.animate_for(MOVES_FOR);
    }
}
