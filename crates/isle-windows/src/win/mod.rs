// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

pub mod agents;
mod alert;
mod apps;
mod assistant;
mod audio;
mod aura;
mod bar;
mod bar_menu;
mod battery;
mod behaviour;
mod bot;
mod calendar;
mod call;
mod capslock;
mod chimes;
mod connectivity;
mod copies;
mod decision;
mod desk;
mod devices;
mod field;
mod focus;
mod fullscreen;
mod glass;
mod graphics;
mod http;
mod icons;
mod identity;
mod island;
mod lyrics;
mod media;
mod menu;
mod notifications;
mod osd;
mod pages;
mod paint;
mod paths;
mod privacy;
mod quick;
mod reminders;
mod report;
mod selection;
mod settings_asks;
mod settings_window;
mod shelf;
mod shortcuts;
mod space;
mod system_monitor;
mod text;
mod theme;
mod toasts;
mod tray;
mod updates;
mod usage;
mod voice;
mod wallpaper;
mod wallpaper_gallery;
pub mod wave;

use std::cell::RefCell;
use std::path::PathBuf;

use windows::System::DispatcherQueueController;
use windows::UI::Composition::Compositor;
use windows::Win32::Foundation::RECT;
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SSHORTTIME};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::{GetLocalTime, OSVERSIONINFOW};
use windows::Win32::System::Threading::{CreateMutexW, INFINITE};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
    RO_INIT_SINGLETHREADED, RoInitialize,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::HRAWINPUT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, UnregisterHotKey, VK_SHIFT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW,
    DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetSystemMetrics,
    GetWindowThreadProcessId, HICON, IDC_ARROW, IMAGE_ICON, KillTimer, LR_DEFAULTCOLOR, LR_SHARED,
    LoadCursorW, LoadIconW, LoadImageW, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MINMAXINFO, MSG,
    MWMO_INPUTAVAILABLE, MessageBoxW, MsgWaitForMultipleObjectsEx, PBT_APMRESUMEAUTOMATIC,
    PBT_APMRESUMESUSPEND, PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage, QS_ALLINPUT,
    RegisterClassExW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SW_HIDE, SW_SHOWNOACTIVATE,
    SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetTimer, SetWindowPos,
    ShowWindow, TranslateMessage, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_DWMCOLORIZATIONCOLORCHANGED, WM_ENDSESSION,
    WM_GETMINMAXINFO, WM_HOTKEY, WM_INPUT, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_POWERBROADCAST, WM_QUIT, WM_RBUTTONUP, WM_SETTINGCHANGE,
    WM_SIZE, WM_SYSCHAR, WM_SYSKEYDOWN, WM_THEMECHANGED, WM_TIMECHANGE, WM_TIMER,
    WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, w};

use self::alert::{Alert, Lead, SongArt};
use self::graphics::Graphics;
use self::island::{Island, now_ms};
use self::pages::Action;
use self::pages::timer::Ask;
use self::settings_window::{Asked, SettingsWindow};
use self::tray::{Choice, TRAY_MESSAGE, Tray};
use crate::clock::{Hours, Moment};
use crate::layout::State;
use crate::settings::{ClockFormat, Settings};
use crate::timer::Timer;

/// The next minute's tick, and the wait after the pointer leaves before the island closes (COLLAPSE_DELAY_MS).
const CLOCK_TIMER: usize = 1;
const LEAVE_TIMER: usize = 2;
/// How long after the island opened under a pointer on a sign a click still counts as the sign's.
const SIGN_CLICK: std::time::Duration = std::time::Duration::from_millis(700);
const LEAVE_MS: u32 = 300;
/// What counts the seconds while it shows: a song's times (every quarter second, PROGRESS_REFRESH_MS in media.js)
/// and the timer's time (just after each second).
const TICK_TIMER: usize = 3;
/// Whether a day has gone since the last look for a new version: asked every hour (the first a minute after start).
const UPDATE_TIMER: usize = 4;
const UPDATE_FIRST_MS: u32 = 60_000;
const UPDATE_EVERY_MS: u32 = 3_600_000;
/// The running timer's phase ends; the alert on show is done.
const PHASE_TIMER: usize = 5;
const ALERT_TIMER: usize = 6;
/// Full screen looked at again a moment after Windows said it changed: its word can come before the window has its
/// new size (an app leaving full screen, a browser's F11).
const FULLSCREEN_TIMER: usize = 9;
const FULLSCREEN_AGAIN_MS: u32 = 400;
/// A new song's alert shows this long (STATUS_DURATION); the timer's, REMINDER_DURATION.
const SONG_ALERT_MS: u32 = 2600;
/// A new song's alert waiting for its cover (`media::COVER_WAIT`).
const SONG_TIMER: usize = 96;
const TIMER_ALERT_MS: u32 = 8000;
/// The pointer rested, and the pointer left (asked for with TrackMouseEvent; winuser.h's values).
const WM_MOUSELEAVE: u32 = 0x02A3;
/// The graphics device made anew again in a moment (it could not be just now); the island's frames while a menu, a
/// question or a drag runs its own loop of messages; the settings saved a moment after the last change.
const GRAPHICS_TIMER: usize = 90;
const GRAPHICS_RETRY_MS: u32 = 1000;
const FRAME_TIMER: usize = 91;
const FRAME_MS: u32 = 15;
const SAVE_TIMER: usize = 92;
const SAVE_MS: u32 = 400;
/// A write Windows refused is tried again this often.
const SAVE_RETRY_MS: u32 = 2000;
/// The island at rest this long: what drawing keeps for itself given back (`Graphics::trim`).
const TRIM_TIMER: usize = 93;
const TRIM_MS: u32 = 10_000;
/// The pointer on the closed island this long opens it (Settings' hover delay), wherever on it the pointer moves
/// meanwhile, as GNOME's does (controller.js's hover wait).
const OPEN_TIMER: usize = 94;
const CAPTURE_TIMER: usize = 95;
/// The pointer on the small tab this long opens the island (GNOME's TAB_REST_MS): one only passing by goes on.
const TAB_TIMER: usize = 97;
const TAB_REST_MS: u32 = 100;
/// Isle started again while it runs (the Start menu, a shortcut): the one running opens Settings.
const AGAIN_MESSAGE: u32 = WM_APP + 70;
/// Windows' energy saver turned on or off (its blur behind glass goes with it).
const EFFECTS_MESSAGE: u32 = WM_APP + 71;
/// The compositor's rendering device was replaced: everything drawn again.
const REDRAW_MESSAGE: u32 = WM_APP + 72;

/// The slider held and dragged: the song's place, or the volume.
#[derive(Clone, Copy)]
enum Slide {
    Seek,
    Level,
}

/// A press that may turn into a drag aside: a card of the Notifications page (its id, its width in pixels), or
/// the alert on show.
#[derive(Clone, Copy, PartialEq)]
enum Aside {
    Card(u32, f64),
    Alert,
}

/// What is dragged aside: pressed at `from`, not followed yet; then `held`, following the pointer from `from.0`.
#[derive(Clone, Copy)]
struct Drag {
    what: Aside,
    from: (i32, i32),
    held: bool,
}

struct App {
    /// The players' icons as found (by app id), and the apps asked about (`player_logos`).
    logos_found: std::sync::Arc<
        std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<Vec<u8>>>>,
    >,
    logos_asked: Vec<String>,
    /// What a press on the island began on: its release acts only on the same target.
    pressed: Option<(pages::Rect, pages::Action)>,
    /// The closed island's sign the pointer was on as resting there opened it, and when: a click meant for the
    /// sign lands just after, and still opens its page.
    sign_pointed: Option<(pages::Kind, std::time::Instant)>,
    /// A slider held and dragged (the song's place, the volume): it follows the pointer until let go.
    slide: Option<Slide>,
    /// A card or the alert pressed, and dragged aside to put it away.
    drag: Option<Drag>,
    /// A copy of the island on each other display (Settings → Display → All displays), and whether the island was
    /// brought to a copy's display (it goes back once used).
    copies: Vec<copies::Copy>,
    pointed: bool,
    /// The island opened from the keyboard (a page's shortcut) holds the keys: Esc closes it (`island_key`).
    keys_open: bool,
    /// Where the pointer was (on the screen) as a tab was clicked: the island narrowing away from it does not close
    /// it until the pointer moves.
    still_at: Option<(i32, i32)>,
    /// Esc is Isle's hot key while the island is open (`follow_escape`).
    escape_held: bool,
    /// The session locked (the lock screen up): what only the user at the desktop would see waits.
    session_locked: bool,
    /// The top of the island's display kept for it (Settings' "Its own space").
    space: space::Space,
    /// What shows in it beside the island (Settings' "Show top bar").
    bar: bar::Bar,
    /// Isle's own shortcuts let go while Settings records a new one (so pressing one of them reaches it).
    shortcuts_paused: bool,
    settings: Settings,
    settings_path: PathBuf,
    /// Whether the settings may be saved: not over a file there that couldn't be read (`Settings::load`).
    settings_writable: bool,
    graphics: Graphics,
    island: Island,
    tray: Tray,
    fullscreen: fullscreen::Fullscreen,
    media: media::Media,
    timer: Timer,
    timer_path: PathBuf,
    notifications: notifications::Service,
    reminders: reminders::Service,
    shelf: shelf::Service,
    calendar: calendar::Service,
    apps: apps::Service,
    devices: devices::Service,
    usage: usage::Service,
    system: system_monitor::Monitor,
    lyrics: lyrics::Service,
    /// The volume and brightness, the network, and Caps Lock as they change.
    osd: osd::Service,
    online: connectivity::Service,
    caps_lock: capslock::CapsLock,
    wallpaper: wallpaper::Service,
    wallpaper_gallery: Option<wallpaper_gallery::WallpaperGallery>,
    /// The music heard for the seekbar's wave.
    wave: wave::Wave,
    call: call::Service,
    agents: agents::Agents,
    assistant: assistant::Service,
    /// The first half of a character typed in two (outside Unicode's first plane).
    high_surrogate: Option<u16>,
    /// The song last told of (its title and artist), so a new one is alerted once.
    told_song: Option<(String, String)>,
    /// Since when the new song's alert has waited for its cover (`media::song_lead`).
    song_waiting: Option<std::time::Instant>,
    /// The tab the pointer rests on (`hover-tabs`), and when the island last opened.
    hover_tab: Option<pages::Kind>,
    opened_at: Option<std::time::Instant>,
    /// Out over a full-screen app for its alerts (`alerts-over-fullscreen`): it hides again once they are done.
    surfaced: bool,
    /// Hidden by a full-screen app but waiting for a push up against the top of the screen (`reveal-in-fullscreen`,
    /// `push`): its window hidden, up in the edge (`Island::edge`); and brought out by the push, over the app.
    lurking: bool,
    revealed: bool,
    push: crate::push::Push,
    updates: updates::Updates,
    /// The version the tray last told of, so it says so once.
    told_update: Option<String>,
    /// Settings' window, while it is open.
    settings_window: Option<SettingsWindow>,
    /// Sent to every window when Explorer starts again, its taskbar new and empty.
    taskbar_created: u32,
    /// Whether the pointer is being watched for leaving (it must be asked for again each time it comes back).
    tracking: bool,
    /// The pointer is on the island's own shape (hover opens it as it comes onto that).
    over: bool,
    /// The pointer is on the small tab, waiting out TAB_REST_MS before it opens the island.
    tab_waiting: bool,
    /// Which field on the island has the keyboard, while one has.
    typing: field::Typing,
    /// Settings changed and not yet written (`SAVE_TIMER`).
    unsaved: bool,
    /// Auto-hide's wait under way (`TUCK_TIMER`).
    tuck_waiting: bool,
    /// Listening to Windows' energy saver (its token, to stop).
    saver: Option<i64>,
    _queue: DispatcherQueueController,
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(token) = self.saver.take() {
            let _ = windows::System::Power::PowerManager::RemoveEnergySaverStatusChanged(token);
        }
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// Isle's own posted messages that came while the app was busy (a call like ShellExecuteW runs a loop of
    /// messages inside a handler): posted again once it is free, not lost to the default handling. A window coming
    /// to the front was lost so as Settings opened from the top bar's cards, and the bar kept the app before.
    static BUSY_POSTED: RefCell<Vec<(HWND, u32, WPARAM, LPARAM)>> = const { RefCell::new(Vec::new()) };
}

/// Whether `message` is one of Isle's own posted ones (`WM_APP` and on), which a busy app keeps for later.
fn kept_for_later(message: u32) -> bool {
    (WM_APP..0xC000).contains(&message)
}

/// Keeps `message` for later when the app is busy with another; true if kept.
fn keep_if_busy(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    if !kept_for_later(message) || !APP.with(|app| app.try_borrow().is_err()) {
        return false;
    }
    BUSY_POSTED.with(|kept| kept.borrow_mut().push((hwnd, message, wparam, lparam)));
    true
}

/// The messages kept while the app was busy, posted again in their order.
fn post_kept() {
    let kept = BUSY_POSTED.with(|kept| std::mem::take(&mut *kept.borrow_mut()));
    for (hwnd, message, wparam, lparam) in kept {
        unsafe {
            let _ = PostMessageW(Some(hwnd), message, wparam, lparam);
        }
    }
}

/// `f` with the app, unless there is none yet (still being made) or it is busy (a message sent to the window while
/// it handles another: Windows asks those of the default handling, which is right for every one Isle gets so).
fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| {
        app.try_borrow_mut()
            .ok()
            .and_then(|mut app| app.as_mut().map(f))
    })
}

pub fn run() {
    let dir = settings_path()
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    // A test build's: one of the assistant's desktop actions done, and nothing else.
    #[cfg(feature = "probe")]
    if desk::probe::asked() {
        return;
    }
    // The uninstaller's: Isle's identity package taken away before its folder goes.
    if std::env::args()
        .skip(1)
        .any(|arg| arg == "--forget-identity")
    {
        identity::forget(&dir);
        return;
    }
    // Windows 10 (2004) and 11: on an older Windows, said once, plainly, and nothing started.
    let build = windows_build();
    if build != 0 && build < crate::system::WINDOWS_10 {
        unsafe {
            MessageBoxW(
                None,
                w!(
                    "Isle needs Windows 10 or 11.\n\nIsle runs on Windows 11, and on Windows 10 from version 2004. On this computer, Windows is older."
                ),
                w!("Isle"),
                MB_OK | MB_ICONINFORMATION,
            );
        }
        return;
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // One Isle at a time: a second start asks the first to open Settings (as an app in the notification area does
        // when started again), and goes.
        let guard = CreateMutexW(None, true, w!("Local\\Isle.zickrian"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(first) = FindWindowW(w!("IsleIsland"), PCWSTR::null()) {
                let mut process = 0u32;
                GetWindowThreadProcessId(first, Some(&raw mut process));
                // This start was the user's: the first may come to the front.
                let _ = AllowSetForegroundWindow(process);
                let _ = PostMessageW(Some(first), AGAIN_MESSAGE, WPARAM(0), LPARAM(0));
            }
            return;
        }
        if let Err(error) = RoInitialize(RO_INIT_SINGLETHREADED) {
            cannot_start(&error);
            return;
        }
        // Its identity just registered: Isle starts again to have it, letting go of its place first.
        if identity::settle(&dir) == identity::Start::Again {
            if let Ok(guard) = guard {
                let _ = windows::Win32::Foundation::CloseHandle(guard);
            }
            if identity::start_again() {
                return;
            }
            // It didn't start: this one goes on, holding its place again.
            let _ = CreateMutexW(None, true, w!("Local\\Isle.zickrian"));
        }
        report::keep_last_error();
        // OLE on this same single-threaded apartment (it joins the one just made): the island's window takes
        // files dropped on it, and the clipboard and drags out use it. Without it Isle runs on, without drops.
        let _ = windows::Win32::System::Ole::OleInitialize(None);
        let app = match start() {
            Ok(app) => app,
            Err(error) => {
                cannot_start(&error);
                return;
            }
        };
        APP.with(|slot| *slot.borrow_mut() = Some(app));
        with_app(|app| app.tick_clock());
        run_loop();
        // Quit (the tray's Quit, or the window gone): what is unsaved written, then all let go (the icon, the hot
        // keys, the hooks, the app bar: each by its own Drop).
        with_app(App::finish);
        APP.with(|slot| slot.borrow_mut().take());
    }
}

/// Isle couldn't make its island (Windows' compositor, the graphics device or the window refused): said plainly,
/// with Windows' own words, rather than gone without a trace.
fn cannot_start(error: &windows::core::Error) {
    let words = format!(
        "Isle couldn\u{2019}t start.\n\nWindows said: {} (0x{:08X})\n\nRestarting the computer, or updating its graphics driver, usually helps.",
        error.message().trim(),
        error.code().0 as u32,
    );
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(words),
            w!("Isle"),
            MB_OK | MB_ICONWARNING,
        );
    }
}

/// The build of Windows running, as Windows itself says (RtlGetVersion: GetVersionEx answers only what the
/// program's manifest names), read once; 0 if unknown. The oldest Isle runs on is `system::WINDOWS_10`, 2004, the
/// first to give a program an identity package.
fn windows_build() -> u32 {
    static BUILD: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *BUILD.get_or_init(|| {
        windows_core::link!("ntdll.dll" "system" fn RtlGetVersion(info: *mut OSVERSIONINFOW) -> i32);
        let mut info = OSVERSIONINFOW {
            dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
            ..Default::default()
        };
        if unsafe { RtlGetVersion(&mut info) } == 0 {
            info.dwBuildNumber
        } else {
            0
        }
    })
}

/// Whether this is Windows 11 (`system::is_eleven`): asked here by every part that differs between 10 and 11.
fn is_eleven() -> bool {
    crate::system::is_eleven(windows_build())
}

/// Makes everything: the compositor on this thread, the window, the island, the tray icon.
unsafe fn start() -> windows::core::Result<App> {
    let queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let graphics = Graphics::new(Compositor::new()?)?;
    // The AIs are looked for on the PATH as Windows has it now, not only as it was when Isle started.
    crate::ai::path_also_from(paths::path_now);
    // Windows' own looks, the island's from its first frame: the user's accent, and menus dark with Windows.
    theme::follow_looks();
    theme::menus_follow_windows();
    let settings_path = settings_path();
    let (settings, settings_writable) = Settings::load(&settings_path);
    if !settings_writable {
        crate::report::trouble(
            "The settings couldn\u{2019}t be read; they are not saved until Isle starts again",
        );
    }
    let hwnd = unsafe { window()? };
    theme::watch_text_size(hwnd);
    let hours = hours(&settings);
    let mut island = Island::new(hwnd, &graphics, &settings, now(hours), hours)?;
    let timer_path = settings_path.with_file_name("timer.json");
    let (timer, whole) = Timer::load(&timer_path);
    if !whole {
        crate::report::trouble(
            "The timer couldn\u{2019}t be read; it starts from its first lengths",
        );
    }
    let _ = island.set_timer(
        &graphics,
        timer.view(now_ms()),
        timer.config().clone(),
        &settings,
    );
    let tray = Tray::new(hwnd);
    // Energy saver takes Windows' blur behind glass away (and gives it back): told on any thread, answered on
    // this one.
    let window = hwnd.0 as isize;
    let saver = windows::System::Power::PowerManager::EnergySaverStatusChanged(
        &windows::Foundation::EventHandler::new(move |_, _| {
            let hwnd = HWND(window as *mut _);
            unsafe {
                let _ = PostMessageW(Some(hwnd), EFFECTS_MESSAGE, WPARAM(0), LPARAM(0));
            }
            Ok(())
        }),
    )
    .ok();
    // The compositor's own device replaced (its process restarted, or Isle's device made anew): what it shows
    // is empty until drawn again.
    let _ = graphics
        .device
        .RenderingDeviceReplaced(&windows::Foundation::TypedEventHandler::new(move |_, _| {
            let hwnd = HWND(window as *mut _);
            unsafe {
                let _ = PostMessageW(Some(hwnd), REDRAW_MESSAGE, WPARAM(0), LPARAM(0));
            }
            Ok(())
        }));
    let fullscreen = fullscreen::Fullscreen::new(hwnd);
    let media = media::Media::start(hwnd);
    let updates = updates::Updates::start(hwnd, settings_path.with_file_name("updates-looked"));
    let dir = settings_path
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default();
    let notifications = notifications::Service::start(hwnd, &dir, settings.notifications_direct);
    let reminders = reminders::Service::start(hwnd, &dir);
    let shelf = shelf::Service::start(hwnd, &dir);
    let calendar = calendar::Service::start(hwnd, &dir);
    let apps = apps::Service::start(hwnd, &dir);
    let devices = devices::Service::start(hwnd, &dir);
    let usage = usage::Service::start(hwnd, &dir);
    let lyrics = lyrics::Service::start(hwnd);
    let osd = osd::Service::start(hwnd);
    let online = connectivity::Service::start(hwnd);
    let call = call::Service::start(hwnd, settings.call_activity);
    let agents = agents::Agents::start(hwnd);
    let assistant = assistant::Service::start(hwnd, &dir);
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let mut app = App {
        settings,
        settings_path,
        settings_writable,
        graphics,
        island,
        tray,
        fullscreen,
        media,
        timer,
        timer_path,
        notifications,
        reminders,
        shelf,
        calendar,
        apps,
        devices,
        usage,
        system: system_monitor::Monitor::new(hwnd),
        lyrics,
        osd,
        online,
        caps_lock: capslock::CapsLock::default(),
        wallpaper: wallpaper::Service::new(hwnd, &dir),
        wallpaper_gallery: None,
        wave: wave::Wave::new(hwnd),
        call,
        agents,
        assistant,
        high_surrogate: None,
        told_song: None,
        song_waiting: None,
        hover_tab: None,
        opened_at: None,
        surfaced: false,
        lurking: false,
        revealed: false,
        push: crate::push::Push::default(),
        updates,
        told_update: None,
        settings_window: None,
        shortcuts_paused: false,
        session_locked: apps::session_locked(),
        keys_open: false,
        still_at: None,
        escape_held: false,
        copies: Vec::new(),
        pointed: false,
        pressed: None,
        sign_pointed: None,
        slide: None,
        drag: None,
        logos_found: std::sync::Arc::default(),
        logos_asked: Vec::new(),
        space: space::Space::new(),
        bar: bar::Bar::default(),
        taskbar_created,
        tracking: false,
        over: false,
        tab_waiting: false,
        typing: field::Typing::default(),
        unsaved: false,
        tuck_waiting: false,
        saver,
        _queue: queue,
    };
    app.follow_fullscreen();
    app.follow_monitor();
    app.follow_top();
    app.follow_space();
    space::restore_taskbar();
    app.follow_copies();
    app.hang();
    app.capture_settings();
    app.page_shortcuts();
    app.apps_settings();
    app.devices_settings();
    app.usage_settings();
    app.system_settings();
    app.lyrics_settings();
    app.assistant_shortcut();
    // The assistant as it looks in Settings, beside an alert that asks too.
    decision::set_bot_look(&app.settings);
    // A phase that ran out while Isle was off ends now; one still running ends on time.
    app.tick_timer();
    unsafe {
        SetTimer(Some(hwnd), UPDATE_TIMER, UPDATE_FIRST_MS, None);
        // What starting up drew with is given back too, as after any motion: before, it was kept until the island
        // first moved.
        SetTimer(Some(hwnd), TRIM_TIMER, TRIM_MS, None);
    }
    if !app.island.hidden {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
    Ok(app)
}

/// The island's window: no frame, on top, never taking the keyboard, out of the taskbar and Alt+Tab, drawn only by
/// the compositor.
unsafe fn window() -> windows::core::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("IsleIsland");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class,
            w!("Isle"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}

/// Settings' window: an ordinary one, with Windows' title bar and Mica, Isle's icon, in the taskbar and Alt+Tab while
/// open; made hidden, in the middle of the display the pointer is on.
unsafe fn settings_window_handle() -> windows::core::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("IsleSettings");
        // isle.exe's own icon (resource 1, build.rs): big for Alt+Tab and the taskbar, small for the title bar.
        // MAKEINTRESOURCE(1): a number where a name goes, never read as a pointer.
        let icon_name = PCWSTR(std::ptr::without_provenance(1));
        let small = LoadImageW(
            Some(instance.into()),
            icon_name,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR | LR_SHARED,
        )
        .map(|handle| HICON(handle.0))
        .unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(settings_proc),
            hInstance: instance.into(),
            hIcon: LoadIconW(Some(instance.into()), icon_name).unwrap_or_default(),
            hIconSm: small,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        };
        // Registered once; again it says it is, which is fine.
        RegisterClassExW(&wc);
        let (x, y, width, height) = settings_window::first_place();
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            class,
            w!("Isle Settings"),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
}

unsafe extern "system" fn settings_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = with_app(|app| {
        // While Settings' window is still being made, it isn't the app's yet.
        let answer = if app.settings_window.as_ref().is_some_and(|w| w.hwnd == hwnd) {
            app.settings_message(message, wparam, lparam)
        } else {
            (None, None)
        };
        app.sync_recording();
        app.sync_copies();
        app.recover_graphics();
        answer
    });
    match handled {
        Some((result, Some(later))) => {
            settings_later(later);
            result.unwrap_or(LRESULT(0))
        }
        Some((Some(result), None)) => result,
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

/// What Settings asked for that runs its own loop of messages (a menu) or leaves Isle (a link), with the app free.
fn settings_later(asked: Asked) {
    match asked {
        Asked::Choose {
            key,
            names,
            now,
            at,
        } => {
            let Some(owner) =
                with_app(|app| app.settings_window.as_ref().map(|w| w.hwnd)).flatten()
            else {
                return;
            };
            let chosen = nested(|| settings_window::choose(owner, names, now, at));
            if let Some(chosen) = chosen.filter(|&i| !crate::panel::asks_colour(key, i)) {
                with_app(|app| {
                    let next = crate::panel::choose(&app.settings, key, names, chosen);
                    app.adopt(next);
                });
            } else if chosen.is_some() {
                settings_asks::press(key);
            }
        }
        Asked::Open(link) => unsafe {
            let _ = ShellExecuteW(
                None,
                w!("open"),
                &windows::core::HSTRING::from(link),
                None,
                None,
                SW_SHOWNORMAL,
            );
        },
        // Asked in its row first (settings_window.rs): pressed here, it was answered.
        Asked::Press(crate::panel::Key::ResetSettings) => {
            with_app(|app| {
                // Every option back to its default; what Isle keeps for itself (which AIs it told are
                // connected) stays, as do the user's reminders, events, clipboard and files.
                let next = crate::settings::Settings {
                    agents_announced: app.settings.agents_announced.clone(),
                    ..crate::settings::Settings::default()
                };
                app.adopt(next);
                // The timer's lengths too, kept in its own file (as GNOME's reset asks isled for its
                // defaults); a session under way goes on.
                if app.timer.reset_lengths() {
                    app.timer_changed();
                }
            });
        }
        Asked::Press(crate::panel::Key::ClearAppUsage) => {
            with_app(|app| app.apps_clear());
        }
        Asked::Press(key) => settings_asks::press(key),
        _ => {}
    }
}

/// Messages as they come; while the island moves, a frame each time the screen is composed. At rest it sleeps until
/// a message comes, or the graphics device goes (then it is made anew and everything drawn again).
fn run_loop() {
    let mut msg = MSG::default();
    let mut was_moving = false;
    loop {
        let (moving, removed) =
            with_app(|app| (app.moving(), app.graphics.removed())).unwrap_or((false, None));
        // Come to rest: a while later, what drawing kept is given back.
        if was_moving && !moving {
            with_app(|app| unsafe {
                SetTimer(Some(app.island.hwnd), TRIM_TIMER, TRIM_MS, None);
            });
        }
        was_moving = moving;
        unsafe {
            if !moving {
                let mut buf = [HANDLE::default(); 1];
                let handles = match removed {
                    Some(h) => {
                        buf[0] = h;
                        &buf[..1]
                    }
                    None => &buf[..0],
                };
                let woke = MsgWaitForMultipleObjectsEx(
                    (!handles.is_empty()).then_some(handles),
                    INFINITE,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
                if !handles.is_empty() && woke == WAIT_OBJECT_0 {
                    with_app(App::recover_graphics);
                    continue;
                }
            }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if moving {
                with_app(|app| {
                    app.frame_all();
                    app.recover_graphics();
                });
                // Until the compositor's next frame: as smooth as the display, and no faster. With nothing composed
                // (the session locked, the display asleep) it can't wait: a frame's time instead, woken by messages.
                if DwmFlush().is_err() {
                    MsgWaitForMultipleObjectsEx(None, 16, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
            }
        }
    }
}

/// Runs `run`, which runs a loop of messages of its own (a menu, a question, a drag), with the app free: the frame
/// loop waits for it, so the island's frames come on a timer meanwhile.
fn nested<T>(run: impl FnOnce() -> T) -> T {
    let hwnd = with_app(|app| {
        if app.moving() {
            unsafe {
                SetTimer(Some(app.island.hwnd), FRAME_TIMER, FRAME_MS, None);
            }
        }
        app.island.hwnd
    });
    let result = run();
    if let Some(hwnd) = hwnd {
        unsafe {
            let _ = KillTimer(Some(hwnd), FRAME_TIMER);
        }
    }
    result
}

/// What a message leaves to do once the app is free again: a menu (at the screen's point the tray gave, if it gave
/// one), or a file dragged out of the Shelf (each runs its own loop of messages).
enum Then {
    Nothing,
    Menu(Option<POINT>),
    Drag,
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if keep_if_busy(hwnd, message, wparam, lparam) {
        return LRESULT(0);
    }
    let handled = with_app(|app| {
        let handled = app.handle(message, wparam, lparam);
        app.settle();
        app.island.hold(app.pressed.as_ref());
        app.follow_escape();
        app.system_follow();
        app.sync_copies();
        // The island closed, or came back from behind a full-screen app: the alerts that waited, in turn.
        app.agents_resume();
        app.recover_graphics();
        handled
    });
    post_kept();
    match handled {
        Some((Some(result), Then::Nothing)) => result,
        Some((result, Then::Menu(at))) => {
            nested(|| show_menu(at));
            result.unwrap_or(LRESULT(0))
        }
        Some((result, Then::Drag)) => {
            nested(shelf::drag_out);
            result.unwrap_or(LRESULT(0))
        }
        _ => {
            if message == WM_DESTROY {
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
    }
}

/// The tray's menu (at `at`, else at the pointer), with the app free meanwhile; then what was picked, done.
fn show_menu(at: Option<POINT>) {
    // The menu needs only these; the app stays free for the messages that come while it is open.
    let Some((owner, settings, starts, update)) = with_app(|app| {
        // Offered only while Settings looks for new versions: turned off, the offer goes with it.
        let update = match app.updates.status() {
            updates::Status::Out(version) | updates::Status::Failed(version)
                if app.settings.check_updates =>
            {
                Some(version)
            }
            _ => None,
        };
        (
            app.tray.menu_owner(),
            app.settings.clone(),
            tray::starts_with_windows(),
            update,
        )
    }) else {
        return;
    };
    // The menu needs the island's window in front (Windows' rule for these menus); the window that was in front
    // gets the keyboard back after, unless a choice brought another (Settings).
    let before = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    let choice = tray::menu(owner, &settings, starts, update.as_deref(), at);
    if let Some(choice) = choice {
        with_app(|app| app.choose(choice));
    }
    let typing = with_app(|app| app.typing.held()).unwrap_or(false);
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsWindow};
        if !typing
            && before != owner
            && !before.is_invalid()
            && IsWindow(Some(before)).as_bool()
            && GetForegroundWindow() == owner
        {
            let _ = SetForegroundWindow(before);
        }
    }
}

impl App {
    fn handle(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> (Option<LRESULT>, Then) {
        let done = (Some(LRESULT(0)), Then::Nothing);
        // Typing on the island (`field`): keys, presses in a field, the keyboard taken and given back.
        if let Some(result) = self.field_message(message, wparam, lparam) {
            return (Some(result), Then::Nothing);
        }
        match message {
            WM_MOUSEMOVE if self.slide.is_some() => {
                self.slide_to(point(lparam).0, false);
                done
            }
            WM_MOUSEMOVE if self.drag_follows(point(lparam)) => done,
            WM_LBUTTONUP if self.drag.is_some_and(|drag| drag.held) => {
                self.drag_let_go(point(lparam).0);
                done
            }
            WM_CAPTURECHANGED if self.drag.is_some_and(|drag| drag.held) => {
                // Taken away mid-drag (the screen locked): back in its place.
                self.drag = None;
                self.island.notifications.swipe_cancel();
                self.island.aside_reset();
                self.redraw();
                done
            }
            WM_CAPTURECHANGED if self.slide.is_some() => {
                // Taken away mid-drag (the screen locked): the song stays where it was.
                self.slide = None;
                self.island.music.scrub = None;
                self.redraw();
                done
            }
            WM_MOUSEMOVE => {
                let (x, y) = point(lparam);
                if self.island.wallpaper_panel.open
                    && self.island.wallpaper_panel.drag_move(f64::from(x))
                {
                    self.wallpaper_request_visible_thumbs();
                    let _ = self.island.draw(&self.graphics);
                    return done;
                }
                if self.shelf_drags(x, y) {
                    return (Some(LRESULT(0)), Then::Drag);
                }
                // Asked for on every move: a leave Windows dropped (the window hidden under the pointer) is asked for again.
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.island.hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut track);
                }
                if !self.tracking {
                    self.tracking = true;
                    island::frames::event("pointer came");
                }
                // Let go off the island, where no message comes from: nothing is held any more.
                if wparam.0 & field::LEFT_HELD == 0 {
                    self.pressed = None;
                }
                // Onto the island itself, not the wider window it moves in: a pointer that came in beside the
                // closing island and then reached it opens it too.
                let over = self.island.contains(x, y);
                if over != std::mem::replace(&mut self.over, over) {
                    unsafe {
                        if over && self.settings.open_on_hover && self.island.state == State::Closed
                        {
                            SetTimer(
                                Some(self.island.hwnd),
                                OPEN_TIMER,
                                self.settings.hover_delay_ms.max(1),
                                None,
                            );
                        } else if !over {
                            let _ = KillTimer(Some(self.island.hwnd), OPEN_TIMER);
                            let _ = KillTimer(Some(self.island.hwnd), TAB_TIMER);
                            self.tab_waiting = false;
                        }
                    }
                }
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), LEAVE_TIMER);
                }
                // Windows sends a move as the shape changes round a pointer at rest: only a real move counts.
                if self.still_at != Self::cursor() {
                    self.still_at = None;
                }
                if self.island.point(Some(point(lparam))) && !self.island.moving() {
                    let _ = self.island.draw(&self.graphics);
                }
                // Resting as the small tab, the pointer on it opens it in one move, never by way of the closed
                // island, once it stays TAB_REST_MS (GNOME's too): the tab stays a tab meanwhile.
                if self.on_tab(over) {
                    if !std::mem::replace(&mut self.tab_waiting, true) {
                        unsafe {
                            SetTimer(Some(self.island.hwnd), TAB_TIMER, TAB_REST_MS, None);
                        }
                    }
                } else {
                    self.pointer_came();
                }
                self.hover_tab(x, y);
                done
            }
            WM_TIMER if wparam.0 == TAB_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), TAB_TIMER);
                }
                self.tab_waiting = false;
                if self.on_tab(self.pointer_on_island()) {
                    self.island.from_tab = true;
                    unsafe {
                        let _ = KillTimer(Some(self.island.hwnd), OPEN_TIMER);
                    }
                    island::frames::event("opens from the tab");
                    self.pointer_came();
                    self.open_closed();
                    // Not opened (the assistant at work with no AI left to show it): the closed island draws its
                    // clock again.
                    if self.island.state == State::Closed {
                        self.island.from_tab = false;
                    }
                }
                done
            }
            WM_TIMER if wparam.0 == CAPTURE_TIMER => {
                // Not of an island still closing: Snipping Tool's picture would show it beside its place.
                if !self.island.near_rest()
                    && unsafe { SetTimer(Some(self.island.hwnd), CAPTURE_TIMER, FRAME_MS, None) }
                        != 0
                {
                    return done;
                }
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), CAPTURE_TIMER);
                }
                self.open_capture();
                done
            }
            WM_TIMER if wparam.0 == OPEN_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), OPEN_TIMER);
                }
                let on = self.pointer_on_island();
                // The closing island may have shrunk away from a still pointer: off it now, so the next move onto
                // it counts as arriving.
                self.over = on;
                island::frames::event(&format!("hover delay over, on the island {on}"));
                if self.settings.open_on_hover
                    && self.island.state == State::Closed
                    && on
                    && !self.lurking
                {
                    let mut at = POINT::default();
                    unsafe {
                        let _ = GetCursorPos(&mut at);
                        let _ = ScreenToClient(self.island.hwnd, &mut at);
                    }
                    self.sign_pointed = self
                        .island
                        .closed_page_at(&self.graphics, at.x)
                        .map(|page| (page, std::time::Instant::now()));
                    self.open_closed();
                }
                done
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.over = false;
                self.tab_waiting = false;
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), TAB_TIMER);
                }
                if self.slide.is_some() || self.drag.is_some_and(|drag| drag.held) {
                    return done;
                }
                island::frames::event("pointer left");
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), OPEN_TIMER);
                }
                if self.island.point(None) && !self.island.moving() {
                    let _ = self.island.draw(&self.graphics);
                }
                unsafe {
                    SetTimer(Some(self.island.hwnd), LEAVE_TIMER, LEAVE_MS, None);
                    let _ = KillTimer(Some(self.island.hwnd), behaviour::HOVER_TAB_TIMER);
                }
                self.hover_tab = None;
                self.pointer_gone();
                done
            }
            WM_LBUTTONDOWN => {
                let (x, y) = point(lparam);
                if self.island.wallpaper_panel.open {
                    self.island
                        .wallpaper_panel
                        .press(f64::from(x), f64::from(y));
                }
                self.shelf_press(x, y);
                // A click is a press and its release on the same target, as Windows' own buttons have it.
                self.pressed = self.island.target_at(x, y);
                self.island.hold(self.pressed.as_ref());
                // A card, or an alert that only passes, may be dragged aside from here.
                let what = match &self.pressed {
                    Some((rect, Action::Notifications(pages::notifications::Ask::Open(id))))
                        if self.island.state == State::Open =>
                    {
                        Some(Aside::Card(*id, rect.w))
                    }
                    Some((_, Action::OpenAlert)) if self.island.alert_drags() => Some(Aside::Alert),
                    _ => None,
                };
                self.drag = what.map(|what| Drag {
                    what,
                    from: (x, y),
                    held: false,
                });
                let held = match &self.pressed {
                    Some((_, Action::Seek(_))) => Some(Slide::Seek),
                    Some((_, Action::Music(pages::music::Ask::Level(_)))) => Some(Slide::Level),
                    _ => None,
                };
                if self.island.state == State::Open
                    && let Some(held) = held
                {
                    // Held: it follows the pointer from here, off the slider and off the island too.
                    self.slide = Some(held);
                    unsafe {
                        SetCapture(self.island.hwnd);
                    }
                    self.slide_to(x, false);
                }
                done
            }
            WM_LBUTTONUP if self.slide.is_some() => {
                self.slide_to(point(lparam).0, true);
                self.slide = None;
                self.pressed = None;
                unsafe {
                    let _ = ReleaseCapture();
                    // Let go off the island: it closes after the usual wait, unless the pointer comes back.
                    if !self.pointer_on_island() {
                        self.tracking = false;
                        self.over = false;
                        SetTimer(Some(self.island.hwnd), LEAVE_TIMER, LEAVE_MS, None);
                    }
                }
                done
            }
            WM_LBUTTONUP => {
                self.drag = None;
                self.shelf_release();
                let (x, y) = point(lparam);
                if self.island.wallpaper_panel.open && self.island.wallpaper_panel.release() {
                    self.pressed = None;
                    self.wallpaper_request_visible_thumbs();
                    let _ = self.island.draw(&self.graphics);
                    return done;
                }
                let pressed = self.pressed.take();
                if self.island.state == State::Closed {
                    // A click on a sign opens that sign's page; anywhere else, as it opens.
                    let page = self.island.closed_page_at(&self.graphics, x);
                    self.sign_pointed = None;
                    self.open_closed();
                    if let Some(page) = page.filter(|_| self.island.state == State::Open) {
                        self.act(Action::Tab(page));
                    }
                    return done;
                }
                // The island opened under a pointer resting on a sign, and the click for that sign came after.
                if let Some((page, at)) = self.sign_pointed.take()
                    && at.elapsed() < SIGN_CLICK
                    && self.island.state == State::Open
                {
                    self.act(Action::Tab(page));
                    return done;
                }
                if let (Some((rect, was)), Some((_, action))) =
                    (pressed, self.island.target_at(x, y))
                    && rect.contains(f64::from(x), f64::from(y))
                    && std::mem::discriminant(&was) == std::mem::discriminant(&action)
                    && (matches!(
                        action,
                        Action::Seek(_) | Action::Music(pages::music::Ask::Level(_))
                    ) || was == action)
                {
                    self.act(action);
                }
                done
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                // The wheel's point is on the screen.
                let mut at = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                unsafe {
                    let _ = ScreenToClient(self.island.hwnd, &mut at);
                }
                if self.alert_wheel(delta) {
                    return done;
                }
                let page = self.island.page();
                // On the volume slider ("Volume and output"): 5% a notch, as GNOME's slider's step.
                if !self.island.wallpaper_panel.open
                    && self.island.shows(pages::Kind::Music)
                    && self
                        .island
                        .music
                        .over_volume(f64::from(at.x), f64::from(at.y))
                {
                    let level = self.island.music.volume.map_or(0.0, |v| v.level);
                    audio::set_level(level + if delta > 0 { 0.05 } else { -0.05 });
                    self.audio_read();
                    let _ = self.island.draw(&self.graphics);
                    return done;
                }
                if self.island.wheel(delta, at.x, at.y) {
                    // The tabs turned (they move on their own), or a page's list scrolled.
                    if self.island.page() != page {
                        // Another page: wider or narrower (the lyrics), and the Usage page's numbers.
                        self.island
                            .go(&self.graphics, self.island.state, &self.settings);
                        self.usage_opened();
                    } else if self.island.wallpaper_panel.open {
                        self.wallpaper_request_visible_thumbs();
                        let _ = self.island.draw(&self.graphics);
                    } else if !self.island.moving() {
                        let _ = self.island.draw(&self.graphics);
                    }
                    self.follow_ticks();
                } else {
                    self.shelf_wheel(delta, at.x, at.y);
                }
                done
            }
            windows::Win32::UI::WindowsAndMessaging::WM_MOUSEHWHEEL => {
                // Tilted or swiped sideways: the Wallpaper carousel when open, else the Shelf's cards.
                let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                let mut at = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                unsafe {
                    let _ = ScreenToClient(self.island.hwnd, &mut at);
                }
                if self.island.hwheel(delta, at.x, at.y) {
                    self.wallpaper_request_visible_thumbs();
                    let _ = self.island.draw(&self.graphics);
                    self.follow_ticks();
                } else {
                    self.shelf_wheel(-delta, at.x, at.y);
                }
                done
            }
            windows::Win32::UI::WindowsAndMessaging::WM_CLIPBOARDUPDATE => {
                self.shelf_clipboard();
                done
            }
            media::MEDIA_MESSAGE => {
                // The players for the switch, and their icons (for the switch and the cover's badge).
                self.island.music.running = self.media.players();
                self.player_logos();
                let playing = self.media.now();
                let held = self.island.held();
                // The island has the new song (its cover) before its alert shows.
                let _ = self
                    .island
                    .set_playing(&self.graphics, playing.clone(), &self.settings);
                self.tell_song(playing.as_ref());
                self.lyrics_track(held);
                self.follow_ticks();
                done
            }
            lyrics::MESSAGE => {
                self.lyrics_message();
                done
            }
            notifications::MESSAGE => {
                self.notifications_message(wparam, lparam);
                done
            }
            reminders::MESSAGE => {
                self.reminders_message(wparam, lparam);
                done
            }
            shelf::MESSAGE => {
                self.shelf_message(wparam, lparam);
                done
            }
            calendar::MESSAGE => {
                self.calendar_message(wparam, lparam);
                done
            }
            apps::MESSAGE => {
                self.apps_message(wparam, lparam);
                done
            }
            devices::MESSAGE => {
                self.devices_message(wparam, lparam);
                done
            }
            call::MESSAGE => {
                self.call_message(wparam, lparam);
                done
            }
            usage::MESSAGE => {
                self.usage_message(wparam, lparam);
                done
            }
            system_monitor::MESSAGE => {
                self.system_message();
                done
            }
            agents::MESSAGE => {
                self.agents_message();
                done
            }
            osd::MESSAGE => {
                self.osd_message();
                done
            }
            bar::MESSAGE => {
                self.bar_message();
                done
            }
            connectivity::MESSAGE => {
                self.online_message();
                done
            }
            quick::MESSAGE => {
                self.bar_menu_found();
                done
            }
            wave::MESSAGE => {
                self.wave_message();
                done
            }
            wallpaper::MESSAGE => {
                self.wallpaper_message();
                done
            }
            wallpaper::GALLERY_MESSAGE => {
                self.open_wallpaper_gallery();
                done
            }
            WM_TIMER if wparam.0 == capslock::TIMER => {
                self.caps_lock_timer();
                done
            }
            assistant::MESSAGE => {
                self.assistant_message(wparam.0);
                done
            }
            assistant::models::MESSAGE => {
                self.models_message();
                done
            }
            WM_TIMER if assistant::TIMERS.contains(&wparam.0) => {
                self.assistant_timer(wparam.0);
                done
            }
            WM_HOTKEY
                if (shortcuts::HOTKEY_BASE..shortcuts::HOTKEY_BASE + shortcuts::PAGES.len())
                    .contains(&wparam.0) =>
            {
                self.page_shortcut(wparam.0);
                done
            }
            WM_HOTKEY if wparam.0 == shortcuts::ESCAPE_HOTKEY => {
                self.escape_pressed();
                done
            }
            WM_HOTKEY if wparam.0 == assistant::HOTKEY => {
                self.assistant_hotkey();
                done
            }
            WM_KEYDOWN | WM_CHAR => {
                if (message == WM_KEYDOWN && self.island_key(wparam.0 as u16))
                    || self.assistant_key(message, wparam)
                {
                    done
                } else {
                    (None, Then::Nothing)
                }
            }
            WM_ACTIVATE => {
                // WA_INACTIVE: another window took the keys.
                if wparam.0 & 0xFFFF == 0 {
                    self.assistant_inactive();
                    self.keys_inactive();
                }
                (None, Then::Nothing)
            }
            WM_TIMER if notifications::TIMERS.contains(&wparam.0) => {
                self.notifications_timer(wparam.0);
                done
            }
            WM_TIMER if reminders::TIMERS.contains(&wparam.0) => {
                self.reminders_timer(wparam.0);
                done
            }
            WM_TIMER if shelf::TIMERS.contains(&wparam.0) => {
                self.shelf_timer(wparam.0);
                done
            }
            WM_TIMER if calendar::TIMERS.contains(&wparam.0) => {
                self.calendar_timer(wparam.0);
                done
            }
            WM_TIMER if apps::TIMERS.contains(&wparam.0) => {
                self.apps_timer(wparam.0);
                done
            }
            WM_TIMER if devices::TIMERS.contains(&wparam.0) => {
                self.devices_timer(wparam.0);
                done
            }
            WM_TIMER if agents::TIMERS.contains(&wparam.0) => {
                self.agents_timer(wparam.0);
                done
            }
            WM_TIMER if wparam.0 == SONG_TIMER => {
                // Waited long enough: the song's cover if it came meanwhile, else its player's logo.
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), SONG_TIMER);
                }
                match self.media.now() {
                    Some(playing) => self.song_cover_came(&playing, true),
                    None => self.song_waiting = None,
                }
                done
            }
            WM_TIMER if wparam.0 == PHASE_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), PHASE_TIMER);
                }
                self.tick_timer();
                done
            }
            WM_TIMER if wparam.0 == ALERT_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), ALERT_TIMER);
                }
                // A reminder's waits while no one is there (`reminders`).
                if let Some(millis) = self.reminder_waits() {
                    unsafe {
                        SetTimer(Some(self.island.hwnd), ALERT_TIMER, millis, None);
                    }
                    return done;
                }
                // Not while the pointer rests on it, or holds it aside: it goes once the pointer leaves.
                if self.island.state == State::Alert
                    && (self.pointer_on_island() || self.drag.is_some_and(|drag| drag.held))
                {
                    unsafe {
                        SetTimer(Some(self.island.hwnd), ALERT_TIMER, LEAVE_MS * 3, None);
                    }
                    return done;
                }
                self.alert_done();
                done
            }
            WM_TIMER if wparam.0 == UPDATE_TIMER => {
                unsafe {
                    SetTimer(Some(self.island.hwnd), UPDATE_TIMER, UPDATE_EVERY_MS, None);
                }
                if self.settings.check_updates {
                    self.updates.look();
                }
                done
            }
            // Only what Settings says of it changed (a look began or ended): drawn there.
            updates::UPDATE_MESSAGE if wparam.0 == updates::NOTE => {
                self.draw_settings();
                done
            }
            updates::UPDATE_MESSAGE => {
                match self.updates.status() {
                    updates::Status::Out(version)
                        if self.told_update.as_ref() != Some(&version) =>
                    {
                        // On the island, as GNOME's (alerts.js's `update`); hidden behind a full-screen app, from
                        // the icon in the notification area instead.
                        if self.island.hidden && !self.settings.alerts_over_fullscreen {
                            tray::note(
                                self.tray.menu_owner(),
                                &format!("Isle {version} is out"),
                                "Update from Isle's icon in the notification area, or in Settings.",
                            );
                        } else {
                            self.post(Alert {
                                key: "update",
                                motion: Some(crate::motion::IconMotion::Bounce),
                                lead: Lead::Icon("isle-update-symbolic"),
                                title: format!("Isle {version} is out"),
                                subtitle: "Update in a click; your things stay".into(),
                                tone: Some(crate::look::GREEN),
                                action: Some(("Update", Action::Update)),
                                millis: 8000,
                                ..Default::default()
                            });
                        }
                        self.told_update = Some(version);
                    }
                    updates::Status::Failed(version) => {
                        // Why, as Settings says it; Update is offered again there and from the icon.
                        let why = match self.updates.note().updating {
                            crate::updating::Updating::Failed(_, why) => why.words(),
                            _ => "Try again from Isle\u{2019}s icon in a moment",
                        };
                        tray::note(
                            self.tray.menu_owner(),
                            &format!("Isle {version} didn\u{2019}t install"),
                            &format!("{why}."),
                        );
                    }
                    _ => {}
                }
                self.draw_settings();
                done
            }
            WM_TIMER if wparam.0 == TICK_TIMER => {
                if !self.island.moving() {
                    let _ = self.island.tick(&self.graphics);
                }
                self.tick_copies();
                self.follow_ticks();
                done
            }
            WM_RBUTTONUP => (Some(LRESULT(0)), Then::Menu(None)),
            WM_TIMER if wparam.0 == FRAME_TIMER => {
                // A menu, a question or a drag runs its own loop: the island's frames from here meanwhile.
                if self.moving() {
                    self.frame_all();
                } else {
                    unsafe {
                        let _ = KillTimer(Some(self.island.hwnd), FRAME_TIMER);
                    }
                }
                done
            }
            WM_TIMER if wparam.0 == GRAPHICS_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), GRAPHICS_TIMER);
                }
                self.recover_graphics();
                done
            }
            WM_TIMER if wparam.0 == SAVE_TIMER => {
                self.flush();
                done
            }
            WM_TIMER if wparam.0 == TRIM_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), TRIM_TIMER);
                }
                if !self.island.moving() && !self.island.animating() && !self.copies_moving() {
                    if self.island.state == State::Closed && self.settings_window.is_none() {
                        self.island.trim_idle();
                        for copy in &mut self.copies {
                            copy.island.trim_idle();
                        }
                    }
                    self.graphics.trim();
                    if self.island.state == State::Closed && self.settings_window.is_none() {
                        unsafe {
                            let _ = windows::Win32::System::Memory::SetProcessWorkingSetSizeEx(
                                windows::Win32::System::Threading::GetCurrentProcess(),
                                usize::MAX,
                                usize::MAX,
                                windows::Win32::System::Memory::SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
                            );
                        }
                    }
                }
                done
            }
            AGAIN_MESSAGE => {
                self.open_settings();
                done
            }
            REDRAW_MESSAGE => {
                self.island.forget_device(&self.graphics);
                self.replace();
                self.draw_settings();
                done
            }
            EFFECTS_MESSAGE => {
                self.island
                    .set_backdrop(&self.graphics, island::backdrop_on());
                done
            }
            WM_TIMECHANGE => {
                // The clock set, or the time zone changed: the time shown, the timer's end, the calendar's alerts and
                // what reminders are due, again.
                self.tick_clock();
                self.tick_timer();
                self.calendar_plan();
                self.reminders_tick();
                done
            }
            WM_TIMER if wparam.0 == CLOCK_TIMER => {
                self.tick_clock();
                done
            }
            WM_TIMER if wparam.0 == LEAVE_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), LEAVE_TIMER);
                }
                // Only the open island closes as the pointer leaves (an alert keeps its own time); not while a field
                // has the keyboard (typing goes on with the pointer away), nor while the lyrics are pinned.
                if !self.pointer_on_island()
                    && self.island.state == State::Open
                    && !self.typing.held()
                    && !self.island.held()
                    && !self.shelf_holds_open()
                {
                    // Left only as the island narrowed round a pointer at rest: looked at again until it moves.
                    if self.still_at.is_some() && self.still_at == Self::cursor() {
                        unsafe {
                            SetTimer(Some(self.island.hwnd), LEAVE_TIMER, LEAVE_MS, None);
                        }
                        return done;
                    }
                    self.still_at = None;
                    island::frames::event("closes");
                    self.island
                        .go(&self.graphics, State::Closed, &self.settings);
                    self.follow_ticks();
                    self.agents_resume();
                }
                done
            }
            TRAY_MESSAGE => {
                // Version 4: the event in the low word of lParam.
                let event = (lparam.0 & 0xFFFF) as u32;
                match event {
                    windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONUP => {
                        if self.island.state == State::Open {
                            self.island
                                .go(&self.graphics, State::Closed, &self.settings);
                            self.follow_ticks();
                            self.agents_resume();
                        } else {
                            self.open();
                        }
                        done
                    }
                    // Version 4: the menu's anchor (the pointer, or the icon for the keyboard's Shift+F10) in
                    // wParam, on the screen.
                    windows::Win32::UI::WindowsAndMessaging::WM_CONTEXTMENU => {
                        let at = POINT {
                            x: (wparam.0 & 0xFFFF) as i16 as i32,
                            y: ((wparam.0 >> 16) & 0xFFFF) as i16 as i32,
                        };
                        (Some(LRESULT(0)), Then::Menu(Some(at)))
                    }
                    _ => done,
                }
            }
            WM_TIMER if wparam.0 == behaviour::HOVER_TAB_TIMER => {
                self.hover_tab_timer();
                done
            }
            // Only while waiting over a full-screen app (`listen_for_push`); Windows' own handling follows.
            WM_INPUT => {
                self.raw_motion(HRAWINPUT(lparam.0 as *mut _));
                (None, Then::Nothing)
            }
            WM_TIMER if wparam.0 == behaviour::UNREVEAL_TIMER => {
                self.unreveal_timer();
                done
            }
            WM_TIMER if wparam.0 == behaviour::TUCK_TIMER => {
                self.tuck_timer();
                done
            }
            // The window in front moved or changed size: it may have left full screen (or gone into it) without
            // another coming to the front.
            fullscreen::MOVED_MESSAGE => {
                self.follow_fullscreen();
                self.follow_top();
                done
            }
            WM_TIMER if wparam.0 == FULLSCREEN_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), FULLSCREEN_TIMER);
                }
                self.follow_fullscreen();
                self.follow_top();
                // The shell may lay the desktop over the bar after it said so: looked at again.
                self.bar_over_desktop();
                done
            }
            fullscreen::APPBAR_MESSAGE | fullscreen::FOREGROUND_MESSAGE => {
                // To the display in use first, so whether something is full screen is asked of that display.
                self.follow_monitor();
                self.follow_fullscreen();
                self.follow_top();
                unsafe {
                    SetTimer(
                        Some(self.island.hwnd),
                        FULLSCREEN_TIMER,
                        FULLSCREEN_AGAIN_MS,
                        None,
                    );
                }
                if message == fullscreen::FOREGROUND_MESSAGE {
                    self.bar_front_is(HWND(wparam.0 as *mut _));
                    self.bar_over_desktop();
                    self.apps_foreground();
                }
                done
            }
            // Power (the charger, the battery, sleep), the screen locked, the session ending: Windows' own answer
            // given too.
            WM_POWERBROADCAST | WM_WTSSESSION_CHANGE | WM_ENDSESSION => {
                // The charger or the battery's level: the top bar's battery follows.
                if message == WM_POWERBROADCAST {
                    self.bar_follow();
                }
                // Unlocked: a reminder that came due meanwhile shows now (WTS_SESSION_UNLOCK).
                if message == WM_WTSSESSION_CHANGE && wparam.0 == 8 {
                    self.reminders_tick();
                }
                // Locked (WTS_SESSION_LOCK) or unlocked: Caps Lock looked at only at the desktop.
                if message == WM_WTSSESSION_CHANGE && (1..=4).contains(&wparam.0) {
                    let backdrop = island::backdrop_on();
                    let copies = self.copies.iter_mut().map(|copy| &mut copy.island);
                    for island in std::iter::once(&mut self.island).chain(copies) {
                        island.set_backdrop(&self.graphics, backdrop);
                    }
                }
                if message == WM_WTSSESSION_CHANGE && matches!(wparam.0, 7 | 8) {
                    self.session_locked = wparam.0 == 7;
                    self.follow_caps_lock();
                    if !self.session_locked {
                        self.notifications_unlocked();
                    }
                }
                self.devices_system(message, wparam, lparam);
                self.apps_system(message, wparam);
                // The screen locked, or sleep: phone sharing ends.
                if message != WM_ENDSESSION {
                    self.phone_power(message, wparam);
                }
                // Back from sleep: the minute's tick and the timer's end set again (the time moved on unseen), the
                // displays as they are now, and the graphics device if it went meanwhile.
                if message == WM_POWERBROADCAST
                    && (wparam.0 as u32 == PBT_APMRESUMEAUTOMATIC
                        || wparam.0 as u32 == PBT_APMRESUMESUSPEND)
                {
                    self.tick_clock();
                    self.tick_timer();
                    self.replace();
                }
                // Signing out or shutting down: Windows ends Isle once this returns, so what is unsaved is
                // written now.
                if message == WM_ENDSESSION && wparam.0 != 0 {
                    self.finish();
                    // Asked to close for an update or an uninstall (Restart Manager, ENDSESSION_CLOSEAPP): Isle
                    // ends itself, its icon and the rest let go.
                    if lparam.0 as u32 & 0x1 != 0 {
                        unsafe { PostQuitMessage(0) };
                    }
                }
                (None, Then::Nothing)
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                self.replace();
                self.tray.refresh();
                // A game changing the display's mode, or a display gone: full screen and the top asked again.
                self.follow_fullscreen();
                self.follow_top();
                done
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
                // An installer may have changed the PATH: the AIs are looked for again before they are next used.
                crate::ai::lookup::stale();
                // The taskbar turned light or dark, the main display's scale, the clock's format, transparency or
                // animation effects, the accent colour, a contrast theme, or the work area.
                self.tray.refresh();
                theme::menus_again();
                let restyle = theme::follow_looks();
                if theme::text_size_changed() {
                    self.replace();
                }
                self.tick_clock();
                // The island and its copies on other displays alike.
                let (backdrop, animations) = (island::backdrop_on(), island::animations_on());
                let copies = self.copies.iter_mut().map(|copy| &mut copy.island);
                for island in std::iter::once(&mut self.island).chain(copies) {
                    if restyle {
                        island.restyle(&self.graphics);
                    }
                    island.set_backdrop(&self.graphics, backdrop);
                    island.animations = animations;
                }
                // The work area: a toolbar at the top came, went or changed size.
                self.hang();
                self.follow_top();
                (None, Then::Nothing)
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                done
            }
            m if m == self.taskbar_created && m != 0 => {
                // Explorer started again: the icon back in its new taskbar (drawn for it), and the app bar
                // registered again.
                self.tray.refresh();
                self.tray.add();
                self.fullscreen.again();
                self.space.again();
                space::restore_taskbar();
                done
            }
            _ => (None, Then::Nothing),
        }
    }

    /// Opens the island on the page it lands on (`crate::home::landing`): a call's, the Notifications page with some
    /// unseen, else Home; with Home turned off, the page last shown.
    fn open(&mut self) {
        use crate::home::Landing;
        let pages = self.island.available();
        let unseen = self.island.notifications.list.borrow().unseen()
            && pages.contains(&pages::Kind::Notifications);
        let page = match crate::home::landing(
            pages.contains(&pages::Kind::Home),
            pages.contains(&pages::Kind::Call),
            unseen,
        ) {
            Landing::Call => Some(pages::Kind::Call),
            Landing::Notifications => Some(pages::Kind::Notifications),
            Landing::Home => Some(pages::Kind::Home),
            Landing::Kept => None,
        };
        if let Some(page) = page {
            self.island.show_page(page);
        }
        self.open_here();
    }

    /// Opens the island on the page it has, its times kept moving while they show.
    fn open_here(&mut self) {
        island::frames::event("opens");
        self.island.alerts.clear();
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), ALERT_TIMER);
        }
        self.island.go(&self.graphics, State::Open, &self.settings);
        self.opened();
        self.usage_opened();
        // The assistant on in Settings with no AI found: looked for again, so one installed since has its ✦ the
        // next time the island opens (`assistant_presence`).
        if self.settings.voice_assistant && !self.assistant_usable() {
            crate::ai::lookup::stale();
            let _ = crate::ai::found_here();
        }
        self.follow_ticks();
        self.notifications_opened();
    }

    /// Opens the island on `kind`'s page.
    fn open_on(&mut self, kind: pages::Kind) {
        self.island.show_page(kind);
        self.open_here();
    }

    /// What shows counts the seconds (a song's times, the timer's): drawn again when they change; else no timer.
    fn follow_ticks(&mut self) {
        self.follow_keys();
        self.follow_system();
        self.follow_wave();
        self.shelf_follow();
        unsafe {
            match self.island.ticking() {
                Some(next) => {
                    SetTimer(
                        Some(self.island.hwnd),
                        TICK_TIMER,
                        (next.as_millis() as u32).max(10),
                        None,
                    );
                }
                None => {
                    let _ = KillTimer(Some(self.island.hwnd), TICK_TIMER);
                }
            }
        }
    }

    /// What a click on the island asked for.
    fn act(&mut self, action: Action) {
        match action {
            Action::Tab(kind) => {
                self.island.show_page(kind);
                // Wider or narrower (the lyrics, Home), and the Usage page's numbers fresh.
                self.island
                    .go(&self.graphics, self.island.state, &self.settings);
                self.usage_opened();
                self.follow_ticks();
                // Narrower (from Home's wide row to a page), the island may leave the pointer outside it: it stays
                // open until the pointer moves.
                self.still_at = Self::cursor();
            }
            Action::Music(ask) => self.music_ask(ask),
            Action::Settings => self.open_settings(),
            Action::Capture => {
                self.escape_pressed();
                let wait = crate::motion::paced(crate::motion::CAPTURE_WAIT).as_millis() as u32;
                if unsafe { SetTimer(Some(self.island.hwnd), CAPTURE_TIMER, wait, None) } == 0 {
                    self.open_capture();
                }
            }
            Action::Wallpaper => {
                let open = !self.island.wallpaper_panel.open;
                self.island.wallpaper_panel.open = open;
                self.island.wallpaper_panel.status = None;
                if open {
                    self.wallpaper.refresh(&self.settings.wallpaper_dir);
                    self.wallpaper_sync_panel();
                }
                self.island
                    .go(&self.graphics, self.island.state, &self.settings);
                self.follow_ticks();
                self.redraw();
            }
            Action::WallpaperQuick(ask) => {
                self.wallpaper_quick_ask(ask);
            }
            Action::Update => {
                self.update();
                if self.island.state == State::Alert {
                    self.alert_done();
                }
            }
            Action::OpenAlert => {
                // A notification's opens its app, as GNOME's banner did.
                if self.notifications_alert_clicked() {
                    return;
                }
                // The assistant's answer, come while it was closed: the assistant, on its conversation.
                let assistant = self.island.alerts.shown.as_ref().map(|a| a.key)
                    == Some(assistant::ASSISTANT_ALERT);
                if assistant {
                    self.assistant_open();
                    return;
                }
                let page = self.island.alerts.shown.as_ref().and_then(|a| a.page);
                match page {
                    Some(kind) => self.open_on(kind),
                    None => self.open(),
                }
            }
            Action::Media(command) => self.media.ask(command),
            Action::Seek(fraction) => {
                if let Some(length) = self.media.now().map(|p| p.length_ms) {
                    self.media.ask(media::Command::Seek(fraction * length));
                }
            }
            Action::Notifications(ask) => self.notifications_ask(ask),
            Action::Reminders(ask) => self.reminders_ask(ask),
            Action::Shelf(ask) => self.shelf_ask(ask),
            Action::Calendar(ask) => self.calendar_ask(ask),
            Action::Apps(ask) => self.apps_ask(ask),
            Action::Devices(ask) => self.devices_ask(ask),
            Action::Usage(ask) => self.usage_ask(ask),
            Action::Call(ask) => self.call_ask(ask),
            Action::Decide(index) => self.decide(index),
            Action::Agents(ask) => self.agents_ask(ask),
            Action::Assistant(ask) => self.assistant_ask(ask),
            Action::Timer(ask) => {
                let now = now_ms();
                let changed = match ask {
                    Ask::Toggle => {
                        self.timer.toggle(now);
                        true
                    }
                    Ask::Begin => self.timer.begin(now),
                    Ask::Reset => {
                        self.timer.reset();
                        true
                    }
                    Ask::Step(length, by) => self.timer.step(length, by),
                    Ask::Auto(auto, on) => self.timer.set_auto(auto, on),
                    Ask::Preset(index) => crate::timer::PRESETS
                        .get(index)
                        .is_some_and(|&pair| self.timer.set_preset(pair)),
                    Ask::More(more) => {
                        self.island.timer.more = more;
                        // A row taller, or back.
                        self.island.changed(&self.graphics, &self.settings);
                        self.redraw();
                        false
                    }
                    // Typed in (field.rs), not clicked.
                    Ask::Field(_) => false,
                };
                if changed {
                    self.timer_changed();
                }
                // An alert's "Start break" or "Start focus" is done once pressed.
                if self.island.state == State::Alert {
                    self.alert_done();
                }
            }
        }
    }

    /// The alert on show is done: the next one, with its own time, or the island closes.
    fn alert_done(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), ALERT_TIMER);
        }
        if let Some(millis) = self.island.alert_done(&self.graphics, &self.settings) {
            unsafe {
                SetTimer(Some(self.island.hwnd), ALERT_TIMER, millis, None);
            }
        } else {
            // Done: back into hiding behind a full-screen app, and tucked away after a while off it.
            self.resurface();
            self.pointer_gone();
        }
    }

    /// The timer changed: saved, shown, and its phase's end awaited.
    fn timer_changed(&mut self) {
        if self.timer.save(&self.timer_path).is_err() {
            crate::report::trouble("The timer couldn\u{2019}t be saved");
        }
        let _ = self.island.set_timer(
            &self.graphics,
            self.timer.view(now_ms()),
            self.timer.config().clone(),
            &self.settings,
        );
        unsafe {
            match self.timer.deadline() {
                Some(deadline) => {
                    // Windows' timers wait at most about 24 days; a longer wait is awaited again then.
                    let wait = (deadline - now_ms()).clamp(10, 0x7FFF_FFFF) as u32;
                    SetTimer(Some(self.island.hwnd), PHASE_TIMER, wait, None);
                }
                None => {
                    let _ = KillTimer(Some(self.island.hwnd), PHASE_TIMER);
                }
            }
        }
        self.follow_ticks();
        self.focus_hint();
    }

    /// What one of the Timer page's fields said (a length's number, typed in): Enter and a press elsewhere keep what
    /// was typed, within the length's limits (as leaving an edit box does on Windows; nothing for a field left empty).
    pub(super) fn timer_field(&mut self, which: u8, said: field::Said) -> bool {
        let page = &self.island.timer;
        let kept = match said {
            field::Said::Escape => None,
            field::Said::Enter | field::Said::Left => page.length_of(which).and_then(|length| {
                Some((length, crate::timer::typed(page.typed(length), length)?))
            }),
        };
        if let Some((length, value)) = kept
            && self.timer.set(length, value)
        {
            self.timer_changed();
        }
        // Its number as the timer has it now (what was typed, within its limits; or as it was).
        self.island.timer.put_back(which);
        false
    }

    /// Ends the running phase if its time is up, and says so.
    fn tick_timer(&mut self) {
        let now = now_ms();
        let transition = self.timer.tick(now);
        self.timer_changed();
        let Some(transition) = transition else {
            return;
        };
        let view = self.timer.view(now);
        let (title, subtitle, button) = crate::timer::finished(transition, &view);
        let focus = transition.finished == isle_core::pomodoro::Phase::Focus;
        self.chime();
        self.post(Alert {
            key: "pomodoro",
            motion: Some(crate::motion::IconMotion::Bounce),
            lead: Lead::Icon("isle-timer-symbolic"),
            title,
            subtitle,
            // "good" after focus, "focus" (white) after a break (alerts.js).
            tone: Some(if focus {
                crate::look::GREEN
            } else {
                [1.0, 1.0, 1.0]
            }),
            action: button.map(|word| (word, Action::Timer(Ask::Begin))),
            millis: TIMER_ALERT_MS,
            page: Some(pages::Kind::Timer),
            ..Alert::default()
        });
    }

    /// A new song, when Settings asks for it: its cover, title and artist, for a moment (alerts.js's `track`).
    fn tell_song(&mut self, playing: Option<&crate::media::Playing>) {
        let Some(playing) = playing else {
            return;
        };
        let song = (playing.song.title.clone(), playing.song.artist.clone());
        if song.0.is_empty() || self.told_song.as_ref() == Some(&song) {
            // The same song, its cover perhaps in now: its alert if it waits for it, or faded in over the logo of
            // the one showing without it.
            self.song_cover_came(playing, false);
            self.song_cover_late(playing);
            return;
        }
        let first = self.told_song.is_none();
        self.told_song = Some(song);
        // Another song: what the one before waited for is over.
        self.song_waiting = None;
        // Not for the song already playing as Isle starts, nor one only paused, nor during a focus session; nor
        // over the lyrics pinned open: they show the new song already.
        if first
            || !playing.playing
            || !self.settings.new_song_alert
            || self.island.held()
            || self.quiet()
        {
            return;
        }
        self.song_waiting = Some(std::time::Instant::now());
        self.song_cover_came(playing, false);
    }

    /// The song's alert showing its player's logo for want of a cover: the cover, now in, fades in over it.
    fn song_cover_late(&mut self, playing: &crate::media::Playing) {
        if playing.song.cover.is_none() || !self.settings.album_covers {
            return;
        }
        let Some(shown) = self.island.alerts.shown.as_mut() else {
            return;
        };
        if let Lead::Song { art, .. } = &mut shown.lead
            && *art == SongArt::Logo
            && shown.title == playing.song.title
        {
            *art = SongArt::Coming(std::time::Instant::now());
            self.island.animate_for(alert::SONG_FADE);
            let _ = self.island.draw(&self.graphics);
        }
    }

    /// The new song's alert, once it has its own cover or has waited long enough for one (`timed_out`,
    /// `media::song_lead`); else it waits a moment more.
    fn song_cover_came(&mut self, playing: &crate::media::Playing, timed_out: bool) {
        let Some(since) = self.song_waiting else {
            return;
        };
        // Covers off: none to wait for.
        let waited = if timed_out || !self.settings.album_covers {
            crate::media::COVER_WAIT
        } else {
            since.elapsed()
        };
        let has_cover = playing.song.cover.is_some() && self.settings.album_covers;
        let lead = match crate::media::song_lead(has_cover, waited) {
            crate::media::SongLead::Wait => {
                unsafe {
                    SetTimer(
                        Some(self.island.hwnd),
                        SONG_TIMER,
                        crate::media::COVER_WAIT.as_millis() as u32,
                        None,
                    );
                }
                return;
            }
            crate::media::SongLead::Cover => Lead::Song {
                app: playing.song.app.clone(),
                art: SongArt::Cover,
            },
            crate::media::SongLead::Logo => Lead::Song {
                app: playing.song.app.clone(),
                art: SongArt::Logo,
            },
        };
        self.song_waiting = None;
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), SONG_TIMER);
        }
        self.post(Alert {
            key: "track",
            lead,
            title: playing.song.title.clone(),
            subtitle: playing.subtitle(),
            tone: None,
            action: None,
            millis: SONG_ALERT_MS,
            page: Some(pages::Kind::Music),
            ..Alert::default()
        });
    }

    /// Shows `alert` (or lets it wait its turn), and its time.
    fn post(&mut self, alert: Alert) {
        let millis = alert.millis;
        // Hidden by a full-screen app: out for it only if Settings asks (`alerts-over-fullscreen`); else it waits
        // until the app is gone, unless it only passes (controller.js's `_post`).
        if !self.surface() {
            if !alert.passing() {
                self.island.alerts.wait(alert);
            }
            return;
        }
        // The lyrics pinned open with no one at them: an alert must not wait behind them for as long as the pin may
        // last. They close (unpinned) and the alert shows (controller.js's `_post`).
        if self.island.held() && !self.pointer_on_island() && !alert.passing() {
            self.island
                .go(&self.graphics, State::Closed, &self.settings);
        }
        if self.island.alert(&self.graphics, alert, &self.settings) {
            unsafe {
                SetTimer(Some(self.island.hwnd), ALERT_TIMER, millis, None);
            }
        }
    }

    /// The island's scale: Windows' for its display, fitted to the display's size (`layout::fit`).
    fn scale(&self) -> f64 {
        self.island.scale()
    }

    /// The time now, and the tick for the next minute (the next second while the clock shows seconds: only then is
    /// the island drawn each second).
    fn tick_clock(&mut self) {
        let hours = hours(&self.settings);
        self.island.voice.twelve = hours.twelve;
        let _ = self
            .island
            .set_time(&self.graphics, now(hours), hours, &self.settings);
        let time = unsafe { GetLocalTime() };
        let left = crate::clock::next_tick_ms(
            hours.seconds,
            u32::from(time.wSecond),
            u32::from(time.wMilliseconds),
        );
        unsafe {
            SetTimer(Some(self.island.hwnd), CLOCK_TIMER, left, None);
        }
        self.bar_follow();
    }

    /// Hidden while an app or a game is full screen on the island's display (unless that is turned off).
    fn follow_fullscreen(&mut self) {
        // Each copy on its own display, as the island on its.
        self.copies_fullscreen();
        self.hang();
        let full = self.settings.hide_in_fullscreen && self.fullscreen.now();
        // Out for alerts over the app: it stays out until they are done (`resurface`).
        if full && self.surfaced {
            return;
        }
        // Brought out by a push (`raw_motion`): it stays until the pointer has left it (`unreveal_timer`).
        self.revealed &= full;
        let hide = full && !self.revealed;
        // Hidden, it waits for a push up against the top of the screen where Settings asks, unless the app has the
        // display to itself.
        let lurk = hide && self.settings.reveal_in_fullscreen && !self.fullscreen.exclusive();
        if (hide, lurk) != (self.island.hidden, self.lurking) {
            island::frames::event(&format!(
                "full screen: hidden {hide}, waiting at the edge {lurk}"
            ));
            let lurked = self.lurking;
            self.island.set_hidden(hide);
            self.lurking = lurk;
            self.island.edge = lurk;
            if lurk != lurked {
                self.listen_for_push(lurk);
            }
            // Caps Lock isn't looked at, nor the wave heard, while hidden.
            self.follow_ticks();
            // Back as it is now, not as it was last drawn.
            if !hide {
                let _ = self.island.draw(&self.graphics);
            }
            unsafe {
                let _ = ShowWindow(
                    self.island.hwnd,
                    if hide { SW_HIDE } else { SW_SHOWNOACTIVATE },
                );
            }
            if hide && self.island.state == State::Alert {
                // The alert on show waits to show again once the app is gone (unless it only passed).
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), ALERT_TIMER);
                }
                self.island.alerts.shelve_unless(alert::Alert::passing);
            }
            if lurk {
                // Closed and up into the screen's edge at once (hidden, nothing on it moves: frames don't run
                // unseen), so a push brings it down from there as auto-hide does.
                let animations = std::mem::replace(&mut self.island.animations, false);
                self.island
                    .go(&self.graphics, State::Closed, &self.settings);
                self.island.animations = animations;
                let _ = self.island.draw(&self.graphics);
            } else if hide && self.island.state != State::Closed {
                // Back closed, at once: it comes back as it rests.
                self.island
                    .go(&self.graphics, State::Closed, &self.settings);
            } else if lurked {
                // Back down from the edge, and left to auto-hide again.
                self.island
                    .go(&self.graphics, self.island.state, &self.settings);
            }
            if lurked && !hide {
                self.sync_tuck();
            }
        }
        // An agent's ask goes back to its terminal: the island hid, or the agent's own window came to the front.
        self.agents_follow();
    }

    /// Placed again: another display arrangement, scale, or size or shape.
    fn replace(&mut self) {
        let _ = self.island.place(&self.graphics, &self.settings);
        self.island
            .go(&self.graphics, self.island.state, &self.settings);
        let _ = self.island.draw(&self.graphics);
        self.follow_space();
        self.follow_copies();
        self.hang();
    }

    /// The island, and each copy, hung below the toolbars other apps keep at the top of its display (as a window
    /// maximised there starts below them), or a closed pill in their middle (`Island::hang`).
    fn hang(&mut self) {
        let own = self.space.top(self.island.display);
        self.island.hang(self.fullscreen.now(), own);
        for copy in &mut self.copies {
            copy.island
                .hang(self.fullscreen.over(copy.island.hwnd), None);
        }
    }

    /// A frame for the island while it moves, and for each copy that moves.
    fn frame_all(&mut self) {
        // An alert let go far enough aside has slid out: put away, the island back as it was (not opened by the
        // pointer it may now be under: that pointer did not come to it).
        if self.island.aside_arrived(std::time::Instant::now()) == Some(true) {
            self.alert_done();
            self.island.aside_reset();
            self.over = self.pointer_on_island();
        }
        if self.island.moving() || self.island.animating() {
            let _ = self.island.frame(&self.graphics);
        }
        self.frame_copies();
        if let Some(window) = self.settings_window.as_mut().filter(|w| w.moving()) {
            let _ = window.frame(&self.graphics, &self.settings);
        }
        self.bar.frame(&self.graphics);
    }

    /// Whether anything Isle shows moves by itself now: frames are drawn until it rests.
    fn moving(&self) -> bool {
        self.island.moving()
            || self.island.animating()
            || self.copies_moving()
            || self.settings_window.as_ref().is_some_and(|w| w.moving())
            || self.bar.moving()
    }

    /// The top of the island's display kept for it while Settings asks, as tall as the closed island at its scale;
    /// let go otherwise.
    fn follow_space(&mut self) {
        let display = self.island.display;
        let want = (self.settings.reserve_top && display.right > display.left).then(|| {
            let height = crate::layout::space_height(&self.settings) * self.island.scale();
            (display, height.round() as i32)
        });
        self.space.set(want);
        self.space.shade(self.settings.top_bar_opacity);
        self.bar_follow();
    }

    /// The pointer's place on the screen, if Windows says.
    fn cursor() -> Option<(i32, i32)> {
        let mut at = POINT::default();
        unsafe { GetCursorPos(&mut at) }.ok().map(|()| (at.x, at.y))
    }

    /// The held slider follows the pointer to `x` (the window's pixels): the volume changes as it goes, the song's
    /// place shows under the pointer and is asked for once, when let go (`released`), as GNOME's sliders do.
    fn slide_to(&mut self, x: i32, released: bool) {
        match self.slide {
            Some(Slide::Seek) => {
                let fraction = self.island.music.seek_at(f64::from(x));
                self.island.music.scrub = (!released).then_some(fraction);
                if released {
                    // Shown there at once, not back where it was until the player answers.
                    if let Some(playing) = self.island.music.playing.as_mut() {
                        playing.position_ms = fraction * playing.length_ms;
                        playing.at = std::time::Instant::now();
                    }
                    self.act(Action::Seek(fraction));
                }
            }
            Some(Slide::Level) => {
                let level = self.island.music.level_at(f64::from(x));
                audio::set_level(level);
                self.audio_read();
            }
            None => return,
        }
        if !self.island.moving() {
            let _ = self.island.draw(&self.graphics);
        }
    }

    /// The pointer at (`x`, `y`) with something pressed that may be dragged aside: whether it is (the move is the
    /// drag's, nothing else's). It takes hold after a little travel, mostly sideways; any other is not this drag.
    fn drag_follows(&mut self, (x, y): (i32, i32)) -> bool {
        let Some(mut drag) = self.drag else {
            return false;
        };
        if !drag.held {
            let (dx, dy) = (f64::from(x - drag.from.0), f64::from(y - drag.from.1));
            let both = drag.what == Aside::Alert;
            match crate::notifications::swipe_starts(dx, dy, self.island.scale(), both) {
                None => return false,
                Some(true) if drag.what != Aside::Alert || self.island.alert_drags() => {}
                Some(_) => {
                    // A card pulled any other way is no click on it either (GNOME's click gives up as the drag
                    // starts); an alert that cannot be dragged keeps its click.
                    if matches!(drag.what, Aside::Card(..)) {
                        self.pressed = None;
                    }
                    self.drag = None;
                    return false;
                }
            }
            // From where it is now: the pointer does not jump it there.
            drag.held = true;
            drag.from.0 = x;
            self.drag = Some(drag);
            // Not a click any more.
            self.pressed = None;
            unsafe {
                SetCapture(self.island.hwnd);
            }
        }
        let aside = f64::from(x - drag.from.0);
        match drag.what {
            Aside::Card(id, width) => {
                self.island.notifications.swipe_to(id, aside, width);
                if !self.island.moving() {
                    let _ = self.island.draw(&self.graphics);
                }
            }
            Aside::Alert => self.island.aside_to(aside),
        }
        true
    }

    /// What is dragged aside let go at `x`: far enough it goes, short of that it comes back.
    fn drag_let_go(&mut self, x: i32) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        self.pressed = None;
        unsafe {
            let _ = ReleaseCapture();
        }
        let now = std::time::Instant::now();
        let aside = f64::from(x - drag.from.0);
        match drag.what {
            Aside::Card(id, width) => {
                let page = &self.island.notifications;
                page.swipe_to(id, aside, width);
                match page.swipe_end(now, self.island.animations) {
                    Some(id) => self.notifications_remove(id),
                    None => self.redraw(),
                }
            }
            Aside::Alert => {
                self.island.aside_to(aside);
                self.island.aside_let_go(now);
                // Its frames tell when it has arrived (`frame_all`).
                self.redraw();
            }
        }
        unsafe {
            // Let go off the island: it closes after the usual wait, unless the pointer comes back.
            if !self.pointer_on_island() {
                self.tracking = false;
                self.over = false;
                SetTimer(Some(self.island.hwnd), LEAVE_TIMER, LEAVE_MS, None);
            }
        }
    }

    /// Whether the pointer (`over` the island's shape) is on the small tab that hover opens.
    fn on_tab(&self, over: bool) -> bool {
        over && self.island.tucked
            && self.settings.small_tab
            && self.settings.open_on_hover
            && self.island.state == State::Closed
            && !self.lurking
    }

    fn pointer_on_island(&self) -> bool {
        unsafe {
            let mut at = POINT::default();
            if GetCursorPos(&mut at).is_err() {
                return false;
            }
            let _ = ScreenToClient(self.island.hwnd, &mut at);
            self.island.contains(at.x, at.y)
        }
    }

    fn choose(&mut self, choice: Choice) {
        let before = self.settings.clone();
        match choice {
            Choice::Open => self.open(),
            Choice::Settings => self.open_settings(),
            Choice::Update => self.update(),
            Choice::Look(look) => self.settings.look = look,
            Choice::Shape(shape) => self.settings.shape = shape,
            Choice::OpenOnHover => self.settings.open_on_hover = !self.settings.open_on_hover,
            Choice::HideInFullscreen => {
                self.settings.hide_in_fullscreen = !self.settings.hide_in_fullscreen
            }
            Choice::StartWithWindows => tray::set_starts_with_windows(!tray::starts_with_windows()),
            Choice::Quit => {
                // Settings closed as itself (where it was kept), what is unsaved written; then the island's
                // window goes, and with it the loop (`run` lets the rest go).
                self.close_settings();
                self.flush();
                unsafe {
                    let _ = DestroyWindow(self.island.hwnd);
                }
                return;
            }
        }
        if self.settings != before {
            let next = std::mem::replace(&mut self.settings, before);
            self.adopt(next);
        }
    }

    /// New settings: saved, shown on the island at once, and in Settings if it is open.
    fn adopt(&mut self, next: Settings) {
        if next == self.settings {
            return;
        }
        // What the island takes when it is placed (`Island::place`): its look and shape, and what the closed island
        // shows (the day, the clock, the song's title), the notch's depth, and the top kept for it.
        let placed = |s: &Settings| {
            (
                (
                    (s.look, s.glass_light),
                    s.shape,
                    s.voice_assistant,
                    s.tall_notifications,
                    s.tall_notifications_fit,
                    s.split_pills,
                ),
                (s.show_date, s.island_clock, s.song_title),
                (s.reserve_top, s.island_monitor),
                // The pages and Home's cards: the window is as wide as Home can grow with them (`home::window`).
                (s.hidden_pages.clone(), s.home_cards.clone()),
            )
        };
        let reshaped = placed(&next) != placed(&self.settings);
        let bot = (
            &next.bot_shape,
            &next.bot_color,
            &next.bot_glow,
            &next.voice_shortcut,
        ) != (
            &self.settings.bot_shape,
            &self.settings.bot_color,
            &self.settings.bot_glow,
            &self.settings.voice_shortcut,
        );
        let shortcut = (&next.voice_shortcut, next.voice_assistant)
            != (&self.settings.voice_shortcut, self.settings.voice_assistant);
        let before = std::mem::replace(&mut self.settings, next);
        if bot {
            self.island.voice.set_look(&self.settings);
            decision::set_bot_look(&self.settings);
        }
        if shortcut {
            self.assistant_shortcut();
        }
        self.save_soon();
        self.shelf_settings();
        self.notifications_settings();
        if reshaped {
            self.replace();
        } else {
            self.tick_clock();
            self.island
                .go(&self.graphics, self.island.state, &self.settings);
            // The top bar's shade moves nothing: only its window's alpha changes.
            self.space.shade(self.settings.top_bar_opacity);
        }
        self.bar_follow();
        self.calendar_settings();
        self.page_shortcuts();
        self.follow_monitor();
        self.follow_top();
        self.follow_fullscreen();
        self.apps_settings();
        self.devices_settings();
        self.usage_settings();
        self.system_settings();
        self.lyrics_settings();
        self.call_adopted();
        self.follow_ticks();
        self.draw_settings();
        self.agents_adopted(&before);
    }

    /// Handles completion of background wallpaper scan/thumb/apply work and updates notch + gallery.
    fn wallpaper_message(&mut self) {
        let (outcomes, lib_changed, thumbs_changed) = self.wallpaper.drain();
        for outcome in outcomes {
            match outcome {
                crate::wallpaper::Outcome::Applied(path) => {
                    let (title, subtitle) = crate::wallpaper::applied_words(&path);
                    self.island.wallpaper_panel.status = Some(("Applied".into(), true));
                    self.post(Alert {
                        key: "wallpaper",
                        motion: Some(crate::motion::IconMotion::Bounce),
                        lead: Lead::Icon("isle-image"),
                        title,
                        subtitle,
                        tone: Some(crate::look::GREEN),
                        millis: 3200,
                        ..Default::default()
                    });
                }
                crate::wallpaper::Outcome::Cancelled => {}
                crate::wallpaper::Outcome::Failed(message) => {
                    self.island.wallpaper_panel.status = Some(("Failed".into(), false));
                    self.post(Alert {
                        key: "wallpaper",
                        lead: Lead::Icon("isle-warning-symbolic"),
                        title: "Couldn\u{2019}t change wallpaper".into(),
                        subtitle: message,
                        tone: Some(crate::look::RED),
                        millis: 4500,
                        ..Default::default()
                    });
                }
            }
        }
        if lib_changed || thumbs_changed {
            self.wallpaper_sync_panel();
            self.wallpaper_gallery_draw();
            self.redraw();
        }
    }

    fn wallpaper_sync_panel(&mut self) {
        let panel = &mut self.island.wallpaper_panel;
        panel.show_favourites = self.settings.wallpaper_show_favourites;
        if !panel.show_favourites {
            panel.favourites_tab = false;
        }
        let cur = self.wallpaper.current_item();
        panel.current_is_fav = cur
            .as_ref()
            .is_some_and(|i| self.wallpaper.library.is_favourite(&i.path));
        panel.current = cur.clone();
        panel.items = self
            .wallpaper
            .quick_items(panel.show_favourites, panel.favourites_tab);
        if panel.selected_key.is_none() {
            panel.selected_key = panel.items.first().map(|i| i.key.clone());
        }
        let mut req = Vec::new();
        if let Some(c) = cur {
            req.push(c);
        }
        req.extend(panel.items.iter().take(12).cloned());
        if !req.is_empty() {
            self.wallpaper.request_thumbs(req, 360, 220);
        }
        let thumbs = &self.wallpaper.thumbs;
        let _ = self.graphics.measure(|ctx| {
            self.island.wallpaper_panel.sync_thumbs(ctx, thumbs);
        });
    }

    fn wallpaper_request_visible_thumbs(&mut self) {
        let req = self.island.wallpaper_panel.visible_items();
        if !req.is_empty() {
            self.wallpaper.request_thumbs(req, 360, 220);
        }
    }

    fn wallpaper_quick_ask(&mut self, ask: pages::wallpaper::Ask) {
        use pages::wallpaper::Ask;
        match ask {
            Ask::Select(key) => {
                self.island
                    .wallpaper_panel
                    .ensure_visible(&key, std::time::Instant::now());
                self.island.wallpaper_panel.selected_key = Some(key);
                self.island.wallpaper_panel.status = None;
                self.wallpaper_request_visible_thumbs();
                self.redraw();
                self.follow_ticks();
            }
            Ask::ToggleFav(path) => {
                self.wallpaper.toggle_favourite(&path);
                self.wallpaper_sync_panel();
                self.wallpaper_gallery_draw();
                self.redraw();
            }
            Ask::FilterFavourites(favs) => {
                self.island.wallpaper_panel.favourites_tab = favs;
                self.island.wallpaper_panel.selected_key = None;
                self.island.wallpaper_panel.reset_scroll();
                self.wallpaper_sync_panel();
                self.redraw();
            }
            Ask::Prev => {
                self.island
                    .wallpaper_panel
                    .step(-1, std::time::Instant::now());
                self.wallpaper_request_visible_thumbs();
                self.redraw();
                self.follow_ticks();
            }
            Ask::Next => {
                self.island
                    .wallpaper_panel
                    .step(1, std::time::Instant::now());
                self.wallpaper_request_visible_thumbs();
                self.redraw();
                self.follow_ticks();
            }
            Ask::Apply => {
                if let Some(item) = self.island.wallpaper_panel.selected_item().cloned() {
                    self.wallpaper
                        .apply_async(item.path, None, self.wallpaper.library.fit);
                }
            }
            Ask::Browse => {
                self.island.wallpaper_panel.open = false;
                self.island
                    .go(&self.graphics, self.island.state, &self.settings);
                self.open_wallpaper_gallery();
                self.follow_ticks();
                self.redraw();
            }
        }
    }

    pub(super) fn open_wallpaper_gallery(&mut self) {
        if let Some(ref g) = self.wallpaper_gallery {
            g.focus_existing();
            return;
        }
        let owner = self.settings_window.as_ref().map(|w| w.hwnd);
        if let Ok(g) = wallpaper_gallery::WallpaperGallery::open(&self.graphics, owner) {
            self.wallpaper_gallery = Some(g);
            self.wallpaper.refresh(&self.settings.wallpaper_dir);
            self.wallpaper_gallery_draw();
        }
    }

    fn wallpaper_gallery_resize(&mut self) {
        if let Some(ref mut g) = self.wallpaper_gallery {
            let _ = g.resize(&self.graphics);
        }
        self.wallpaper_gallery_draw();
    }

    fn wallpaper_gallery_draw(&mut self) {
        let needed = {
            let Some(ref mut g) = self.wallpaper_gallery else {
                return;
            };
            g.draw(
                &self.graphics,
                &self.wallpaper.library,
                &self.wallpaper.items,
                &self.wallpaper.displays,
                &self.wallpaper.thumbs,
                &self.wallpaper.hydrating,
                self.wallpaper.hydrate_error.as_ref(),
                self.settings.wallpaper_smooth_transition,
                self.wallpaper.scanning,
            )
        };
        if !needed.is_empty() {
            self.wallpaper.request_thumbs(needed, 480, 300);
        }
    }

    fn wallpaper_gallery_move(&mut self, x: i32, y: i32) {
        let changed = self
            .wallpaper_gallery
            .as_mut()
            .is_some_and(|g| g.on_move(x, y));
        if changed {
            self.wallpaper_gallery_draw();
        }
    }

    fn wallpaper_gallery_wheel(&mut self, delta: i32, x: i32) {
        let changed = self
            .wallpaper_gallery
            .as_mut()
            .is_some_and(|g| g.on_wheel(delta, x));
        if changed {
            self.wallpaper_gallery_draw();
        }
    }

    fn wallpaper_gallery_click(&mut self, x: i32, y: i32) {
        let ask = {
            let Some(ref mut g) = self.wallpaper_gallery else {
                return;
            };
            g.on_click(
                x,
                y,
                &self.wallpaper.library,
                &self.wallpaper.items,
                &self.wallpaper.displays,
                self.settings.wallpaper_smooth_transition,
            )
        };
        self.handle_gallery_ask(ask);
    }

    fn wallpaper_gallery_key(&mut self, vk: u16) {
        let ask = {
            let Some(ref mut g) = self.wallpaper_gallery else {
                return;
            };
            g.on_key(
                vk,
                &self.wallpaper.library,
                &self.wallpaper.items,
                &self.wallpaper.displays,
            )
        };
        self.handle_gallery_ask(ask);
    }

    fn wallpaper_gallery_char(&mut self, ch: char) {
        let changed = self
            .wallpaper_gallery
            .as_mut()
            .is_some_and(|g| g.on_char(ch));
        if changed {
            self.wallpaper_gallery_draw();
        }
    }

    fn wallpaper_gallery_import_paths(&mut self, paths: Vec<std::path::PathBuf>) {
        if self.wallpaper.add_imported(&paths) {
            self.wallpaper.refresh(&self.settings.wallpaper_dir);
            self.wallpaper_sync_panel();
        }
        self.wallpaper_gallery_draw();
    }

    fn handle_gallery_ask(&mut self, ask: wallpaper_gallery::GalleryAsk) {
        use wallpaper_gallery::GalleryAsk;
        let owner = self.wallpaper_gallery.as_ref().map(|g| g.hwnd);
        match ask {
            GalleryAsk::None => {}
            GalleryAsk::AddFolder => {
                if let Some(dir) =
                    nested(|| wallpaper::pick_folder(owner, &self.settings.wallpaper_dir))
                {
                    self.wallpaper.add_folder(&dir);
                    self.wallpaper.refresh(&self.settings.wallpaper_dir);
                }
            }
            GalleryAsk::RemoveFolder(f) => {
                self.wallpaper.remove_folder(&f);
                self.wallpaper.refresh(&self.settings.wallpaper_dir);
            }
            GalleryAsk::Import => {
                let paths = nested(|| wallpaper::pick_images(owner, &self.settings.wallpaper_dir));
                if !paths.is_empty() {
                    self.wallpaper.add_imported(&paths);
                    self.wallpaper.refresh(&self.settings.wallpaper_dir);
                    self.wallpaper_sync_panel();
                }
            }
            GalleryAsk::DownloadCloud(item) => {
                self.wallpaper.download_single(item);
            }
            GalleryAsk::ToggleFav(path) => {
                self.wallpaper.toggle_favourite(&path);
                self.wallpaper_sync_panel();
            }
            GalleryAsk::Apply {
                path,
                monitor_id,
                fit,
            } => {
                self.wallpaper.apply_async(path, monitor_id, fit);
            }
            GalleryAsk::SetFit(fit) => {
                self.wallpaper.set_fit(fit);
            }
            GalleryAsk::SetViewMode(mode) => {
                self.wallpaper.set_view_mode(mode);
            }
            GalleryAsk::ToggleSmooth(on) => {
                let mut next = self.settings.clone();
                next.wallpaper_smooth_transition = on;
                self.adopt(next);
            }
            GalleryAsk::OpenSettings => {
                self.open_settings();
            }
        }
        self.wallpaper_gallery_draw();
    }

    /// Downloads, checks and runs the newer version's setup (it closes this Isle and starts the new one).
    fn update(&mut self) {
        if let updates::Status::Out(version) | updates::Status::Failed(version) =
            self.updates.status()
        {
            self.updates.install(version);
        }
    }

    /// Opens Settings (where it was last), or brings it to the front as it is (maximized stays so; minimized comes
    /// back).
    fn open_settings(&mut self) {
        unsafe {
            if let Some(window) = &self.settings_window {
                if windows::Win32::UI::WindowsAndMessaging::IsIconic(window.hwnd).as_bool() {
                    let _ = ShowWindow(
                        window.hwnd,
                        windows::Win32::UI::WindowsAndMessaging::SW_RESTORE,
                    );
                }
                let _ = SetForegroundWindow(window.hwnd);
                return;
            }
            let Ok(hwnd) = settings_window_handle() else {
                return;
            };
            // Its Assistant page shows the AIs as they are now.
            crate::ai::lookup::stale();
            match SettingsWindow::new(hwnd, &self.graphics) {
                Ok(window) => self.settings_window = Some(window),
                Err(_) => {
                    let _ = DestroyWindow(hwnd);
                    return;
                }
            }
            settings_window::show(hwnd, &self.settings_window_path());
            // Its size as shown (Windows' WM_SIZE came while Isle was busy making it).
            if let Some(window) = &mut self.settings_window {
                let _ = window.resize(&self.graphics);
            }
            self.draw_settings();
            let _ = SetForegroundWindow(hwnd);
        }
    }

    /// Where Settings' window is kept between openings.
    fn settings_window_path(&self) -> PathBuf {
        self.settings_path.with_file_name("settings-window")
    }

    /// Settings' window closed: where it was kept, then gone.
    fn close_settings(&mut self) {
        if let Some(window) = self.settings_window.take() {
            window.remember(&self.settings_window_path());
            unsafe {
                let _ = DestroyWindow(window.hwnd);
                // What its pages and pictures took is given back too, with the island at rest all along.
                SetTimer(Some(self.island.hwnd), TRIM_TIMER, TRIM_MS, None);
            }
        }
    }

    /// The settings written a moment from now: many changes close together (a slider dragged) write once.
    fn save_soon(&mut self) {
        self.unsaved = true;
        unsafe {
            SetTimer(Some(self.island.hwnd), SAVE_TIMER, SAVE_MS, None);
        }
    }

    /// The settings, if changed, written now (the moment come, or Isle ending).
    fn flush(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), SAVE_TIMER);
        }
        if std::mem::take(&mut self.unsaved)
            && self.settings_writable
            && self.settings.save(&self.settings_path).is_err()
        {
            // Not written (the file held a moment by a scan or a reader, say): tried again until it is.
            crate::report::trouble("The settings couldn\u{2019}t be saved; trying again");
            self.unsaved = true;
            unsafe {
                SetTimer(Some(self.island.hwnd), SAVE_TIMER, SAVE_RETRY_MS, None);
            }
        }
    }

    /// Isle ending (quit, signing out, its setup): the settings written, and where Settings' window is kept.
    fn finish(&mut self) {
        self.flush();
        if let Some(window) = &self.settings_window {
            window.remember(&self.settings_window_path());
        }
    }

    /// The graphics device lost (a driver updated or reset, the card gone, sleep): made anew, what was kept on the
    /// old one dropped, everything drawn again. If it can't be made yet, tried again in a moment.
    fn recover_graphics(&mut self) {
        if !self.graphics.lost() {
            return;
        }
        if self.graphics.recover().is_err() {
            unsafe {
                SetTimer(
                    Some(self.island.hwnd),
                    GRAPHICS_TIMER,
                    GRAPHICS_RETRY_MS,
                    None,
                );
            }
            return;
        }
        self.island.forget_device(&self.graphics);
        self.bar.forget();
        self.replace();
        self.draw_settings();
    }

    fn draw_settings(&mut self) {
        if self.settings_window.is_none() {
            return;
        }
        self.settings_notes();
        if let Some((hwnd, section)) = self.settings_window.as_ref().map(|w| (w.hwnd, w.section()))
        {
            self.models_shown(hwnd, section == crate::panel::Section::Assistant);
        }
        let starts = tray::starts_with_windows();
        if let Some(window) = &mut self.settings_window {
            let still = !self.island.animations;
            let _ = window.draw(&self.graphics, &self.settings, starts, still);
        }
    }

    /// A message to Settings' window; what is left to do once the app is free (a menu, a link).
    fn settings_message(
        &mut self,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> (Option<LRESULT>, Option<Asked>) {
        let Some(window) = &mut self.settings_window else {
            return (None, None);
        };
        let done = Some(LRESULT(0));
        match message {
            WM_SIZE => {
                let _ = window.resize(&self.graphics);
                self.draw_settings();
                (done, None)
            }
            WM_MOUSEMOVE => {
                let (x, y) = point(lparam);
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window.hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut track);
                }
                match window.pointer(x, y, &self.settings) {
                    Some(Asked::Settings(next)) => self.adopt(next),
                    Some(_) => self.draw_settings(),
                    None => {}
                }
                (done, None)
            }
            WM_MOUSELEAVE => {
                if window.leave() {
                    self.draw_settings();
                }
                (done, None)
            }
            WM_LBUTTONDOWN => {
                unsafe {
                    SetCapture(window.hwnd);
                }
                let (x, y) = point(lparam);
                let asked = window.press(x, y, &self.settings);
                if let Some(Asked::Settings(next)) = asked {
                    self.adopt(next);
                } else {
                    // The focus moved to what was pressed (its ring hidden): drawn so.
                    self.draw_settings();
                }
                (done, None)
            }
            WM_LBUTTONUP => {
                unsafe {
                    let _ = ReleaseCapture();
                }
                let (x, y) = point(lparam);
                let asked = window.click(x, y, &self.settings, tray::starts_with_windows());
                (done, self.settings_asked(asked))
            }
            // Alt held, a key comes as a system key: while a shortcut is set, it is one of its keys.
            WM_SYSKEYDOWN if window.recording.is_none() => (None, None),
            // Alt and a letter: no menu here to find it in (no beep).
            WM_SYSCHAR if wparam.0 != usize::from(b' ') => (done, None),
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                match window.key(
                    wparam.0 as u16,
                    shift,
                    &self.settings,
                    tray::starts_with_windows(),
                ) {
                    Some(asked) => (done, self.settings_asked(asked)),
                    None => (None, None),
                }
            }
            WM_KILLFOCUS => {
                if window.blur() {
                    self.draw_settings();
                }
                (None, None)
            }
            // Over a link inside the window (HTCLIENT): the hand, as Windows' links show.
            windows::Win32::UI::WindowsAndMessaging::WM_SETCURSOR
                if lparam.0 & 0xFFFF == 1 && window.over_link() =>
            {
                unsafe {
                    use windows::Win32::UI::WindowsAndMessaging::{IDC_HAND, SetCursor};
                    let _ = SetCursor(LoadCursorW(None, IDC_HAND).ok());
                }
                (Some(LRESULT(1)), None)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                if window.wheel(delta, &self.settings) {
                    // What is under the pointer now, lit.
                    let mut at = POINT::default();
                    unsafe {
                        let _ = GetCursorPos(&mut at);
                        let _ = ScreenToClient(window.hwnd, &mut at);
                    }
                    let _ = window.pointer(at.x, at.y, &self.settings);
                    self.draw_settings();
                }
                (done, None)
            }
            WM_DPICHANGED => {
                // Windows' suggested place and size at the new scale. Its WM_SIZE comes while Isle is busy here,
                // so the surface follows from here too.
                let suggested = unsafe { &*(lparam.0 as *const RECT) };
                unsafe {
                    let _ = SetWindowPos(
                        window.hwnd,
                        None,
                        suggested.left,
                        suggested.top,
                        suggested.right - suggested.left,
                        suggested.bottom - suggested.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                let _ = window.resize(&self.graphics);
                self.draw_settings();
                (done, None)
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
                // Light or dark mode, the accent, high contrast or transparency changed: the title bar and the
                // backdrop as they now are, and the page.
                window.theme();
                self.draw_settings();
                (None, None)
            }
            WM_GETMINMAXINFO => {
                let scale = f64::from(
                    unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(window.hwnd) }.max(96),
                ) / 96.0;
                let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
                info.ptMinTrackSize = POINT {
                    x: (settings_window::LEAST.0 * scale) as i32,
                    y: (settings_window::LEAST.1 * scale) as i32,
                };
                (done, None)
            }
            WM_CLOSE => {
                // Gone at once (its WM_DESTROY comes while Isle is busy here, so it isn't waited for).
                self.close_settings();
                (done, None)
            }
            WM_DESTROY => {
                self.settings_window = None;
                (done, None)
            }
            _ => (None, None),
        }
    }

    /// What a click or a key on Settings asked: done now, or (a menu, a link, a question) left to `settings_later`.
    /// Isle's own shortcuts let go while Settings records one, and registered again after.
    fn sync_recording(&mut self) {
        let recording = self
            .settings_window
            .as_ref()
            .is_some_and(|w| w.recording.is_some());
        if recording == self.shortcuts_paused {
            return;
        }
        self.shortcuts_paused = recording;
        if recording {
            for index in 0..shortcuts::PAGES.len() {
                unsafe {
                    let _ = UnregisterHotKey(
                        Some(self.island.hwnd),
                        (shortcuts::HOTKEY_BASE + index) as i32,
                    );
                }
            }
            self.assistant_shortcut_away();
        } else {
            self.page_shortcuts();
            self.assistant_shortcut();
        }
    }

    fn settings_asked(&mut self, asked: Asked) -> Option<Asked> {
        match asked {
            // Drawn even when nothing changed (the focus moved); `adopt` draws what did.
            Asked::Settings(next) if next == self.settings => self.draw_settings(),
            Asked::Settings(next) => self.adopt(next),
            Asked::StartWithWindows(on) => {
                tray::set_starts_with_windows(on);
                self.draw_settings();
            }
            Asked::Nothing => self.draw_settings(),
            later => return Some(later),
        }
        None
    }
}

/// The window's point a mouse message is at.
fn point(lparam: LPARAM) -> (i32, i32) {
    (
        (lparam.0 & 0xFFFF) as i16 as i32,
        ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
    )
}

/// The time now, as the clock with `hours` needs it: its seconds only where it shows them.
fn now(hours: Hours) -> Moment {
    let time = unsafe { GetLocalTime() };
    Moment {
        hour: u32::from(time.wHour),
        minute: u32::from(time.wMinute),
        second: if hours.seconds {
            u32::from(time.wSecond)
        } else {
            0
        },
        weekday: u32::from(time.wDayOfWeek),
        day: u32::from(time.wDay),
        month: u32::from(time.wMonth),
    }
}

/// The island's clock: as Isle's setting says, else as Windows' own short time (the taskbar's): 12-hour where it has
/// no "H", AM or PM where it has a "t".
fn hours(settings: &Settings) -> Hours {
    let mut hours = match settings.clock_format {
        ClockFormat::TwentyFour => Hours {
            twelve: false,
            meridiem: false,
            seconds: false,
        },
        ClockFormat::Twelve => Hours {
            twelve: true,
            meridiem: settings.show_am_pm,
            seconds: false,
        },
        ClockFormat::Windows => {
            let mut format = [0u16; 80];
            let length =
                unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SSHORTTIME, Some(&mut format)) };
            Hours::of_format(&String::from_utf16_lossy(
                &format[..(length.max(1) as usize - 1).min(format.len())],
            ))
        }
    };
    hours.seconds = settings.clock_seconds.shown(taskbar_seconds());
    hours
}

/// Whether the taskbar's clock shows seconds (Windows' Settings → Personalization → Taskbar → "Show seconds in
/// system tray clock"): read with each tick of the clock, so a change shows by the next minute at the latest.
fn taskbar_seconds() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let mut on = 0u32;
    let mut size = size_of::<u32>() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"),
            w!("ShowSecondsInSystemClock"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut on).cast()),
            Some(&mut size),
        )
    };
    read == windows::Win32::Foundation::ERROR_SUCCESS && on == 1
}

/// A 12-hour clock, for times in lists (they keep their AM or PM).
fn twelve_hour(settings: &Settings) -> bool {
    hours(settings).twelve
}

/// %APPDATA%\Isle\settings.json.
fn settings_path() -> PathBuf {
    paths::roaming().join("settings.json")
}

#[cfg(test)]
mod busy_tests {
    use super::*;

    #[test]
    fn only_isles_own_posted_messages_wait_for_a_busy_app() {
        assert!(kept_for_later(WM_APP));
        assert!(kept_for_later(fullscreen::FOREGROUND_MESSAGE));
        assert!(kept_for_later(bar::MESSAGE));
        assert!(!kept_for_later(WM_TIMER));
        assert!(!kept_for_later(WM_ACTIVATE));
        // Registered messages (the taskbar's own) are Windows' to answer.
        assert!(!kept_for_later(0xC000));
    }
}
