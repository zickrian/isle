// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use isle_core::app_usage::AppUsage;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, FILETIME, HWND, LPARAM, PROPERTYKEY, SIZE, SYSTEMTIME, WPARAM,
};
use windows::Win32::Graphics::Gdi::{DeleteObject, HPALETTE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut, WICBitmapUsePremultipliedAlpha,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToString};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::Power::{
    CallNtPowerInformation, ES_DISPLAY_REQUIRED, SystemExecutionState,
};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOEXW,
    WTSQuerySessionInformationW, WTSRegisterSessionNotification, WTSSessionInfoEx,
    WTSUnRegisterSessionNotification,
};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTimeEx,
    TzSpecificLocalTimeToSystemTimeEx,
};
use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY,
    SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, KillTimer,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, PostMessageW, SetTimer, WM_APP,
    WM_ENDSESSION, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WTS_CONSOLE_CONNECT,
    WTS_CONSOLE_DISCONNECT, WTS_REMOTE_CONNECT, WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK,
    WTS_SESSION_UNLOCK,
};
use windows::core::{BOOL, HSTRING, PWSTR, w};

use super::App;
use super::island::now_ms;
use super::pages::Kind;
use super::pages::apps::{Ask, Pixels};
use crate::apps::{
    self, App as Timed, IDLE_MS, MIN_STRETCH_MS, REPORT_MS, Session, Stats, Stretch,
};

/// What its work off the island's thread sends the island's window: which app is in front (its wParam FRONT),
/// or apps' icons (ICONS).
pub const MESSAGE: u32 = WM_APP + 10;
const FRONT: usize = 0;
const ICONS: usize = 1;
/// Its timers' ids on the island's window: the minute's keeping (REPORT_MS), and the look at the input.
pub const TIMERS: [usize; 2] = [18, 19];
const KEEP_TIMER: usize = TIMERS[0];
const IDLE_TIMER: usize = TIMERS[1];
/// Windows says nothing as input comes back, nor as a video stops holding the display: looked at this often while
/// the user is away, and while only a video keeps the time going.
const AWAY_LOOK_MS: u32 = 5_000;
const HELD_LOOK_MS: u32 = 30_000;
/// The icon on a row (`.isle-apps-row`'s icon_size).
const ICON: f64 = 18.0;
/// PKEY_AppUserModel_ID: the id a window says it belongs to (the taskbar groups by it).
const APP_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};

/// Whether the user is here: input in the last five minutes; or away but something holds the display awake (the
/// time goes on); or away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Here {
    Yes,
    Held,
    Away,
}

/// When something happened: the clock that stands still while the computer sleeps, and the wall clock (ms).
#[derive(Debug, Clone, Copy)]
struct Stamp {
    mono: i64,
    wall: i64,
}

impl Stamp {
    fn now() -> Self {
        Self {
            mono: mono_ms(),
            wall: now_ms(),
        }
    }
}

/// What the thread is asked.
enum Work {
    /// Which app `window` (the one in front at `at`) is.
    Front { window: isize, at: Stamp },
    /// These apps' icons, `size` pixels square.
    Icons { ids: Vec<String>, size: u32 },
}

/// What the thread has found, for the island's thread to take.
#[derive(Default)]
struct Found {
    fronts: Vec<(Option<Timed>, Stamp)>,
    icons: Vec<(String, Option<Pixels>)>,
}

pub struct Service {
    hwnd: HWND,
    path: PathBuf,
    work: Option<Sender<Work>>,
    found: Arc<Mutex<Found>>,
    /// While timing: the days kept (none in memory while off), whether they may be saved over, and whether
    /// something new waits to be saved.
    usage: Option<AppUsage>,
    writable: bool,
    unsaved: bool,
    session: Session,
    /// The earliest a stretch may start: when timing last stopped, so a late answer never counts time away.
    mark: i64,
    here: Here,
    locked: bool,
    disconnected: bool,
    asleep: bool,
    /// The day the days were last summed for: past midnight, the oldest goes.
    today: (i32, u32, u32),
    /// Icons asked for and not yet come.
    asked: HashSet<String>,
    session_notices: bool,
}

/// Whether this session's screen is locked now (`system::session_locked`): Windows tells of a lock only as it
/// comes, so a start behind the lock screen (Isle started at sign-in, or by an update) asks.
pub fn session_locked() -> bool {
    let mut buffer = windows::core::PWSTR::null();
    let mut size = 0u32;
    let flags = unsafe {
        WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut size,
        )
    }
    .ok()
    .filter(|_| !buffer.is_null() && size as usize >= size_of::<WTSINFOEXW>())
    .and_then(|_| {
        let info = unsafe { std::ptr::read_unaligned(buffer.0.cast::<WTSINFOEXW>()) };
        (info.Level == 1).then_some(unsafe { info.Data.WTSInfoExLevel1.SessionFlags })
    });
    if !buffer.is_null() {
        unsafe { WTSFreeMemory(buffer.0.cast()) };
    }
    crate::system::session_locked(flags)
}

impl Service {
    /// Starts it for the island's window `hwnd`, its files in `dir` (beside Settings).
    pub fn start(hwnd: HWND, dir: &Path) -> Self {
        let found = Arc::new(Mutex::new(Found::default()));
        let (work, inbox) = channel();
        let shared = found.clone();
        let window = hwnd.0 as isize;
        let work = std::thread::Builder::new()
            .name("isle-apps".into())
            .spawn(move || run(window, inbox, shared))
            .ok()
            .map(|_| work);
        // Told when the screen locks and unlocks, and when the session is switched away from.
        let session_notices =
            unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) }.is_ok();
        Self {
            hwnd,
            path: dir.join("app-usage.json"),
            work,
            found,
            usage: None,
            writable: false,
            unsaved: false,
            session: Session::default(),
            mark: 0,
            here: Here::Yes,
            // Read after asking to be told of changes, so none falls between the two.
            locked: session_locked(),
            disconnected: false,
            asleep: false,
            today: (0, 0, 0),
            asked: HashSet::new(),
            session_notices,
        }
    }

    fn on(&self) -> bool {
        self.usage.is_some()
    }

    /// Whether the island's window is told of the screen locking and the session switched (phone sharing ends on
    /// them too).
    pub(in crate::win) fn told_of_sessions(&self) -> bool {
        self.session_notices
    }

    /// Whether the app in front is timed now.
    fn can_time(&self) -> bool {
        self.on() && !self.locked && !self.disconnected && !self.asleep && self.here != Here::Away
    }

    /// Asks which app is in front now.
    fn look(&self) {
        if let Some(work) = &self.work {
            let window = unsafe { GetForegroundWindow() };
            let _ = work.send(Work::Front {
                window: window.0 as isize,
                at: Stamp::now(),
            });
        }
    }

    /// Adds `stretch` to the days (a passing one, under a second, is no row).
    fn keep(&mut self, stretch: Option<Stretch>) {
        let (Some(stretch), Some(usage)) = (stretch, &mut self.usage) else {
            return;
        };
        if stretch.ms < MIN_STRETCH_MS {
            return;
        }
        if apps::record_span(usage, &stretch, local_day) {
            self.unsaved = true;
        }
    }

    /// Stops timing (the stretch so far kept).
    fn pause(&mut self) {
        let now = Stamp::now();
        let stretch = self.session.end(now.mono, now.wall);
        self.keep(stretch);
        self.mark = now.mono;
    }

    /// Saved, if anything new waits.
    fn save(&mut self) {
        if let (true, true, Some(usage)) = (self.unsaved, self.writable, &self.usage)
            && apps::save(&self.path, usage).is_ok()
        {
            self.unsaved = false;
        }
    }

    /// Each period's apps, from the days kept; past midnight the oldest day goes first.
    fn stats(&mut self) -> Stats {
        let today = local_today();
        let days = apps::kept_days(today);
        let Some(usage) = &mut self.usage else {
            return Stats::default();
        };
        if today != self.today {
            self.today = today;
            if days.first().is_some_and(|oldest| usage.prune(oldest)) {
                self.unsaved = true;
            }
        }
        Stats::of(usage, &days)
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.pause();
        self.save();
        if self.session_notices {
            unsafe {
                let _ = WTSUnRegisterSessionNotification(self.hwnd);
            }
        }
    }
}

impl App {
    /// A click on its page: another period.
    pub(super) fn apps_ask(&mut self, ask: Ask) {
        match ask {
            Ask::Period(period) => {
                self.island.apps.show(period);
                self.apps_icons();
                let _ = self.island.draw(&self.graphics);
            }
        }
    }

    /// Its MESSAGE came: which app is in front, or icons (all that has come is taken, whichever it says).
    pub(super) fn apps_message(&mut self, _wparam: WPARAM, _lparam: LPARAM) {
        let found = self
            .apps
            .found
            .lock()
            .map(|mut found| std::mem::take(&mut *found))
            .unwrap_or_default();
        if !found.icons.is_empty() {
            let mut came = false;
            for (id, pixels) in found.icons {
                self.apps.asked.remove(&id);
                if let Some(pixels) = pixels {
                    self.island.apps.pixels.borrow_mut().insert(id, pixels);
                    came = true;
                }
            }
            if came && self.island.shows_data(Kind::Apps) {
                let _ = self.island.draw(&self.graphics);
            }
        }
        if found.fronts.is_empty() || !self.apps.can_time() {
            return;
        }
        for (app, at) in found.fronts {
            // Never from before timing last stopped.
            let mono = at.mono.max(self.apps.mark);
            let wall = at.wall + (mono - at.mono);
            let stretch = self.apps.session.switch_to(app.as_ref(), mono, wall);
            self.apps.keep(stretch);
        }
        self.apps_shown(false);
    }

    /// One of its TIMERS fired: the minute's keeping, or a look at the input.
    pub(super) fn apps_timer(&mut self, id: usize) {
        if !self.apps.on() {
            unsafe {
                let _ = KillTimer(Some(self.island.hwnd), id);
            }
            return;
        }
        if id == KEEP_TIMER {
            // The stretch so far goes too, so each minute is kept whole.
            let now = Stamp::now();
            let stretch = self.apps.session.flush(now.mono, now.wall);
            self.apps.keep(stretch);
            self.apps_shown(false);
            self.apps.save();
        } else {
            self.apps_idle();
        }
    }

    /// A window came to the front: timed, if the user is here (input brings the time back, as GNOME's does).
    pub(super) fn apps_foreground(&mut self) {
        if !self.apps.on() {
            return;
        }
        if self.apps.here != Here::Yes && idle_ms() < IDLE_MS {
            self.apps.here = Here::Yes;
            self.apps_follow_idle();
        }
        if self.apps.can_time() {
            self.apps.look();
        }
    }

    /// Windows said the screen locked or unlocked, the session was switched away from or back to, the computer
    /// sleeps or woke, or the session ends.
    pub(super) fn apps_system(&mut self, message: u32, wparam: WPARAM) {
        if !self.apps.on() {
            return;
        }
        let before = self.apps.can_time();
        let event = wparam.0 as u32;
        match message {
            WM_WTSSESSION_CHANGE => match event {
                WTS_SESSION_LOCK => self.apps.locked = true,
                WTS_SESSION_UNLOCK => self.apps.locked = false,
                WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => self.apps.disconnected = true,
                WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => self.apps.disconnected = false,
                _ => return,
            },
            WM_POWERBROADCAST => match event {
                PBT_APMSUSPEND => self.apps.asleep = true,
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => self.apps.asleep = false,
                _ => return,
            },
            WM_ENDSESSION if wparam.0 != 0 => {
                self.apps.pause();
                self.apps.save();
                return;
            }
            _ => return,
        }
        let now = self.apps.can_time();
        if before && !now {
            self.apps.pause();
            self.apps.save();
            self.apps_shown(false);
        } else if !before && now {
            // Back: the five minutes count from here.
            self.apps.here = Here::Yes;
            self.apps.look();
        }
        self.apps_follow_idle();
    }

    /// Settings changed (or Isle started): timing on or off.
    pub(super) fn apps_settings(&mut self) {
        let on = self.settings.app_usage;
        if on == self.apps.on() {
            return;
        }
        let hwnd = self.island.hwnd;
        if on {
            let (usage, writable) = apps::load(&self.apps.path);
            self.apps.usage = Some(usage);
            self.apps.writable = writable;
            self.apps.unsaved = false;
            self.apps.today = (0, 0, 0);
            self.apps.here = Here::Yes;
            self.apps.mark = mono_ms();
            unsafe {
                SetTimer(Some(hwnd), KEEP_TIMER, REPORT_MS, None);
            }
            // Already away when turned on: paused from the start.
            self.apps_idle();
            if self.apps.can_time() {
                self.apps.look();
            }
        } else {
            self.apps.pause();
            self.apps.save();
            // Off: nothing timed, nothing kept in memory.
            self.apps.usage = None;
            self.apps.asked.clear();
            unsafe {
                let _ = KillTimer(Some(hwnd), KEEP_TIMER);
                let _ = KillTimer(Some(hwnd), IDLE_TIMER);
            }
        }
        self.island.apps.on = on;
        self.apps_shown(true);
    }

    /// Settings → Pages → Clear app usage, once asked: every day forgotten, then the app in front timed afresh.
    pub(super) fn apps_clear(&mut self) {
        self.apps.session = Session::default();
        self.apps.mark = mono_ms();
        match &mut self.apps.usage {
            Some(usage) => usage.clear(),
            // Off, the file alone holds the days: it is emptied.
            None => {
                let (_, writable) = apps::load(&self.apps.path);
                if writable {
                    let _ = apps::save(&self.apps.path, &AppUsage::default());
                }
                return;
            }
        }
        self.apps.unsaved = true;
        self.apps.save();
        if self.apps.can_time() {
            self.apps.look();
        }
        self.apps_shown(false);
    }

    /// How long without input, and whether something holds the display awake: the time paused or let go on,
    /// and the next look at it.
    fn apps_idle(&mut self) {
        let idle = idle_ms();
        let was = self.apps.here;
        self.apps.here = if idle < IDLE_MS {
            Here::Yes
        } else if held_awake() {
            Here::Held
        } else {
            Here::Away
        };
        if was != Here::Away && self.apps.here == Here::Away {
            self.apps.pause();
            self.apps.save();
            self.apps_shown(false);
        } else if was == Here::Away && self.apps.here != Here::Away && self.apps.can_time() {
            self.apps.look();
        }
        self.apps_follow_idle();
    }

    /// The next look at the input: when the five minutes would be up; while away or held, now and then.
    fn apps_follow_idle(&mut self) {
        let hwnd = self.island.hwnd;
        let blocked = self.apps.locked || self.apps.disconnected || self.apps.asleep;
        let wait = match self.apps.here {
            _ if !self.apps.on() || blocked => None,
            Here::Yes => Some(IDLE_MS.saturating_sub(idle_ms()).max(1_000)),
            Here::Held => Some(HELD_LOOK_MS),
            Here::Away => Some(AWAY_LOOK_MS),
        };
        unsafe {
            match wait {
                Some(wait) => {
                    SetTimer(Some(hwnd), IDLE_TIMER, wait, None);
                }
                None => {
                    let _ = KillTimer(Some(hwnd), IDLE_TIMER);
                }
            }
        }
    }

    /// The page as the days kept and the app timed now say: its tab came or went (`tab`), or its rows changed.
    fn apps_shown(&mut self, tab: bool) {
        let stats = self.apps.stats();
        let now = mono_ms();
        let live = self
            .apps
            .session
            .current(now)
            .map(|(app, ms)| (app.clone(), ms));
        let page = &mut self.island.apps;
        let live = live.and_then(|(app, ms)| {
            Some((
                app,
                Instant::now().checked_sub(Duration::from_millis(ms as u64))?,
            ))
        });
        // Another app in front shows at once; the same one's time moves on its own as the page is drawn.
        let id = |live: &Option<(Timed, Instant)>| live.as_ref().map(|(app, _)| app.id.clone());
        let changed = page.stats != stats || id(&page.live) != id(&live);
        page.live = live;
        page.stats = stats;
        self.apps_icons();
        if tab {
            self.island.changed(&self.graphics, &self.settings);
        } else if changed && self.island.shows_data(Kind::Apps) {
            let _ = self.island.draw(&self.graphics);
        }
    }

    /// Icons for the apps the page lists now, asked for those not here yet; the others' let go.
    fn apps_icons(&mut self) {
        if !self.island.apps.on {
            self.island.apps.keep_icons(&[]);
            return;
        }
        let ids: Vec<String> = self
            .island
            .apps
            .shown(Instant::now())
            .into_iter()
            .map(|app| app.id)
            .collect();
        self.island.apps.keep_icons(&ids);
        let wanted: Vec<String> = ids
            .into_iter()
            .filter(|id| !self.island.apps.has_icon(id) && !self.apps.asked.contains(id))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let size = (ICON * self.scale()).round().max(16.0) as u32;
        if let Some(work) = &self.apps.work {
            self.apps.asked.extend(wanted.iter().cloned());
            let _ = work.send(Work::Icons { ids: wanted, size });
        }
    }
}

/// The thread's work: which app a window is, and apps' icons. Shell objects want a thread of their own kind
/// (single-threaded, for COM), which this one is.
fn run(window: isize, inbox: Receiver<Work>, found: Arc<Mutex<Found>>) {
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_err() {
            return;
        }
    }
    let imaging: Option<IWICImagingFactory> =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }.ok();
    let mut names = Names::default();
    let own = unsafe { GetCurrentProcessId() };
    for work in inbox {
        let kind = match work {
            Work::Front { window: front, at } => {
                let app = identify(HWND(front as *mut _), own, &mut names);
                if let Ok(mut found) = found.lock() {
                    found.fronts.push((app, at));
                }
                FRONT
            }
            Work::Icons { ids, size } => {
                for id in ids {
                    let pixels = imaging
                        .as_ref()
                        .and_then(|imaging| icon(imaging, &id, size));
                    if let Ok(mut found) = found.lock() {
                        found.icons.push((id, pixels));
                    }
                }
                ICONS
            }
        };
        unsafe {
            let _ = PostMessageW(
                Some(HWND(window as *mut _)),
                MESSAGE,
                WPARAM(kind),
                LPARAM(0),
            );
        }
    }
}

/// The apps already named, by their id from Windows (a Store or Start menu id) or their program's path: each named
/// once (the file and the Start menu are read once).
#[derive(Default)]
pub(super) struct Names {
    by_id: HashMap<String, Option<Timed>>,
    by_path: HashMap<String, Timed>,
}

/// The app `window` belongs to, or none: none in front, Isle itself, or Windows' own parts.
pub(super) fn identify(window: HWND, own: u32, names: &mut Names) -> Option<Timed> {
    if window.0.is_null() || is_shell_window(window) {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    if pid == 0 || pid == own {
        return None;
    }
    let (path, mut id) = process(pid)?;
    let file = path.rsplit('\\').next().unwrap_or(&path).to_owned();
    if apps::is_shell(&file) {
        return None;
    }
    // A Store app's window is held by the frame host: the app is the window inside it.
    let mut path = path;
    if apps::is_frame_host(&file) {
        let inner = inner_process(window, pid).and_then(process);
        if let Some((inner_path, inner_id)) = inner {
            path = inner_path;
            id = inner_id;
        }
    }
    // The id the window says it belongs to first (the taskbar's), else its package's.
    let id = window_app_id(window).or(id);
    if let Some(id) = id {
        let named = names
            .by_id
            .entry(id.clone())
            .or_insert_with(|| start_name(&id).map(|name| Timed { id, name }));
        if let Some(app) = named {
            return Some(app.clone());
        }
    }
    // A program: its path names it, its description (else its file's name) shows.
    if apps::is_frame_host(path.rsplit('\\').next().unwrap_or(&path)) {
        return None;
    }
    let key = path.to_lowercase();
    let app = names.by_path.entry(key.clone()).or_insert_with(|| Timed {
        name: description(&path).unwrap_or_else(|| apps::name_from_path(&path)),
        id: key,
    });
    Some(app.clone())
}

/// The programs with a window of their own open now (what Task Manager lists as apps), each once: its file's name
/// and its name as shown, by that name. For Settings' list of programs whose copies are never kept.
pub(super) fn open_programs() -> Vec<(String, String)> {
    let windows = open_windows();
    let own = unsafe { GetCurrentProcessId() };
    let mut programs: Vec<(String, String)> = Vec::new();
    for window in windows {
        if is_shell_window(window) {
            continue;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        if pid == 0 || pid == own {
            continue;
        }
        let Some((mut path, _)) = process(pid) else {
            continue;
        };
        let file_of = |path: &str| path.rsplit('\\').next().unwrap_or(path).to_owned();
        // A Store app's window is held by the frame host: the app is the window inside it.
        if apps::is_frame_host(&file_of(&path)) {
            match inner_process(window, pid).and_then(process) {
                Some((inner, _)) => path = inner,
                None => continue,
            }
        }
        let file = file_of(&path);
        if apps::is_shell(&file)
            || programs
                .iter()
                .any(|(have, _)| have.eq_ignore_ascii_case(&file))
        {
            continue;
        }
        programs.push(program(&path));
    }
    programs.sort_by_key(|(_, name)| name.to_lowercase());
    programs
}

/// The windows of their own open now (what the taskbar shows a button for), the one in front first.
pub(super) fn open_windows() -> Vec<HWND> {
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, GetWindowTextLengthW,
        IsWindowVisible, WS_EX_TOOLWINDOW,
    };
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
        // A window of its own, with a title, in sight: not a tool's, not one another window owns, nor one of a
        // Store app kept hidden (cloaked).
        let shown = unsafe {
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            );
            IsWindowVisible(window).as_bool()
                && cloaked == 0
                && GetWindowTextLengthW(window) > 0
                && GetWindowLongPtrW(window, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize == 0
                && GetWindow(window, GW_OWNER).is_err()
        };
        if shown {
            list.push(window);
        }
        BOOL(1)
    }
    let mut windows: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut windows as isize));
    }
    windows
}

/// The program whose file is at `path`: its file's name, and its name as shown.
pub(super) fn program(path: &str) -> (String, String) {
    let file = path.rsplit('\\').next().unwrap_or(path).to_owned();
    let name = description(path).unwrap_or_else(|| apps::name_from_path(path));
    (file, name)
}

/// The desktop and the taskbar (Explorer's, which is also File Explorer's program).
pub(super) fn is_shell_window(window: HWND) -> bool {
    apps::shell_part(&class_name(window)).is_some()
}

/// A window's class's name ("" where it can't be read).
pub(super) fn class_name(window: HWND) -> String {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    String::from_utf16_lossy(&name[..length.min(name.len())])
}

/// A process's program (its full path) and, for a Store app, its app's id.
pub(super) fn process(pid: u32) -> Option<(String, Option<String>)> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buffer = vec![0u16; 1024];
    let mut length = buffer.len() as u32;
    let path = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()
    .map(|_| String::from_utf16_lossy(&buffer[..(length as usize).min(buffer.len())]));
    let mut length = buffer.len() as u32;
    let id = (unsafe {
        GetApplicationUserModelId(handle, &mut length, Some(PWSTR(buffer.as_mut_ptr())))
    } == ERROR_SUCCESS)
        .then(|| {
            let end = (length as usize).saturating_sub(1).min(buffer.len());
            String::from_utf16_lossy(&buffer[..end])
        })
        .filter(|id| !id.is_empty());
    unsafe {
        let _ = CloseHandle(handle);
    }
    Some((path?, id))
}

/// The process of the window inside a frame host's (the Store app it shows).
pub(super) fn inner_process(window: HWND, host: u32) -> Option<u32> {
    struct Search {
        host: u32,
        found: u32,
    }
    unsafe extern "system" fn child(window: HWND, lparam: LPARAM) -> BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        if pid != 0 && pid != search.host {
            search.found = pid;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search { host, found: 0 };
    unsafe {
        let _ = EnumChildWindows(
            Some(window),
            Some(child),
            LPARAM((&raw mut search) as isize),
        );
    }
    (search.found != 0).then_some(search.found)
}

/// The id `window` says it belongs to (PKEY_AppUserModel_ID), if it says one.
pub(super) fn window_app_id(window: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window).ok()?;
        store_app_id(&store)
    }
}

/// The app id `store` (a window's, a shortcut's) holds, if it holds one.
pub(super) fn store_app_id(store: &IPropertyStore) -> Option<String> {
    unsafe {
        let mut value = store.GetValue(&APP_ID).ok()?;
        let mut text = [0u16; 260];
        let read = PropVariantToString(&value, &mut text).is_ok();
        let _ = PropVariantClear(&mut value);
        let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        Some(String::from_utf16_lossy(&text[..end])).filter(|id| read && !id.trim().is_empty())
    }
}

/// The app `id` names in the Start menu (Windows' list of apps), if it is there: its name as listed.
pub(super) fn start_name(id: &str) -> Option<String> {
    unsafe {
        let item: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{id}")), None)
                .ok()?;
        let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        text.filter(|name| !name.trim().is_empty())
    }
}

/// A program's description (its version resource's FileDescription, as Task Manager shows it).
pub(super) fn description(path: &str) -> Option<String> {
    unsafe {
        let file = HSTRING::from(path);
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).ok()?;
        let mut pointer = std::ptr::null_mut();
        let mut length = 0u32;
        // Its first language, then US English (Unicode), as most programs write it.
        let mut languages = vec![(0x0409u16, 0x04b0u16)];
        if VerQueryValueW(
            data.as_ptr().cast(),
            w!("\\VarFileInfo\\Translation"),
            &mut pointer,
            &mut length,
        )
        .as_bool()
            && length >= 4
            && !pointer.is_null()
        {
            let pair = std::slice::from_raw_parts(pointer as *const u16, 2);
            languages.insert(0, (pair[0], pair[1]));
        }
        for (language, page) in languages {
            let key = HSTRING::from(format!(
                "\\StringFileInfo\\{language:04x}{page:04x}\\FileDescription"
            ));
            let mut pointer = std::ptr::null_mut();
            let mut length = 0u32;
            if VerQueryValueW(data.as_ptr().cast(), &key, &mut pointer, &mut length).as_bool()
                && length > 0
                && !pointer.is_null()
            {
                let text = std::slice::from_raw_parts(pointer as *const u16, length as usize);
                let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
                let text = String::from_utf16_lossy(&text[..end]);
                if !text.trim().is_empty() {
                    return Some(text.trim().to_owned());
                }
            }
        }
        None
    }
}

/// `id`'s icon, `size` pixels square, as Windows draws it: from the Start menu for an app listed there, else
/// from its program's file.
fn icon(imaging: &IWICImagingFactory, id: &str, size: u32) -> Option<Pixels> {
    let path = if id.contains(":\\") || id.starts_with("\\\\") {
        id.to_owned()
    } else {
        format!("shell:AppsFolder\\{id}")
    };
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let side = size as i32;
        let bitmap = factory
            .GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY)
            .ok()?;
        let pixels = (|| {
            let source = imaging
                .CreateBitmapFromHBITMAP(
                    bitmap,
                    HPALETTE::default(),
                    WICBitmapUsePremultipliedAlpha,
                )
                .ok()?;
            let converter = imaging.CreateFormatConverter().ok()?;
            converter
                .Initialize(
                    &source,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )
                .ok()?;
            let (mut width, mut height) = (0u32, 0u32);
            converter.GetSize(&mut width, &mut height).ok()?;
            if width == 0 || height == 0 || width > 256 || height > 256 {
                return None;
            }
            let mut data = vec![0u8; (width * height * 4) as usize];
            converter
                .CopyPixels(std::ptr::null(), width * 4, &mut data)
                .ok()?;
            Some(Pixels {
                width,
                height,
                data,
            })
        })();
        let _ = DeleteObject(bitmap.into());
        pixels
    }
}

/// How long since the last input (keyboard, pointer, touch), in ms.
pub(super) fn idle_ms() -> u32 {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return 0;
    }
    unsafe { GetTickCount() }.wrapping_sub(info.dwTime)
}

/// Whether something holds the display awake, as a video player does while it plays (any program's request, as
/// Windows sums them: unelevated programs may ask).
fn held_awake() -> bool {
    let mut state = 0u32;
    let status = unsafe {
        CallNtPowerInformation(
            SystemExecutionState,
            None,
            0,
            Some((&raw mut state).cast()),
            size_of::<u32>() as u32,
        )
    };
    status.is_ok() && state & ES_DISPLAY_REQUIRED.0 != 0
}

/// A clock in milliseconds that never jumps and stands still while the computer sleeps.
fn mono_ms() -> i64 {
    let mut time = 0u64;
    unsafe {
        let _ = QueryUnbiasedInterruptTime(&mut time);
    }
    (time / 10_000) as i64
}

/// Today here, as year, month and day.
fn local_today() -> (i32, u32, u32) {
    let time = unsafe { GetLocalTime() };
    (
        i32::from(time.wYear),
        u32::from(time.wMonth),
        u32::from(time.wDay),
    )
}

/// Milliseconds between 1601 (Windows' times) and 1970 (the epoch).
const EPOCH_FROM_1601_MS: i64 = 11_644_473_600_000;

fn to_system_time(ms: i64) -> Option<SYSTEMTIME> {
    let ticks = u64::try_from(ms.checked_add(EPOCH_FROM_1601_MS)?).ok()? * 10_000;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut time = SYSTEMTIME::default();
    unsafe { FileTimeToSystemTime(&file, &mut time) }.ok()?;
    Some(time)
}

fn to_ms(time: &SYSTEMTIME) -> Option<i64> {
    let mut file = FILETIME::default();
    unsafe { SystemTimeToFileTime(time, &mut file) }.ok()?;
    let ticks = (u64::from(file.dwHighDateTime) << 32) | u64::from(file.dwLowDateTime);
    Some((ticks / 10_000) as i64 - EPOCH_FROM_1601_MS)
}

/// The local day of epoch `ms` ("YYYY-MM-DD") and the next local midnight (epoch ms), with this computer's time
/// zone and its summer time.
fn local_day(ms: i64) -> Option<(String, i64)> {
    let utc = to_system_time(ms)?;
    let mut local = SYSTEMTIME::default();
    unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut local) }.ok()?;
    let day = format!("{:04}-{:02}-{:02}", local.wYear, local.wMonth, local.wDay);
    // The next date, by the calendar alone, at 00:00 there.
    let start = SYSTEMTIME {
        wYear: local.wYear,
        wMonth: local.wMonth,
        wDay: local.wDay,
        ..Default::default()
    };
    let mut next = to_system_time(to_ms(&start)? + 86_400_000)?;
    next.wHour = 0;
    next.wMinute = 0;
    next.wSecond = 0;
    next.wMilliseconds = 0;
    let mut midnight = SYSTEMTIME::default();
    unsafe { TzSpecificLocalTimeToSystemTimeEx(None, &next, &mut midnight) }.ok()?;
    Some((day, to_ms(&midnight)?))
}
