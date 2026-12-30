// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_ACCESSDENIED, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW,
    MonitorFromWindow,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
    FileOpenDialog, IFileOpenDialog, IShellItem, SIGDN_FILESYSPATH, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetWindow, GetWindowLongPtrW,
    GetWindowPlacement, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    IsZoomed, PostMessageW, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL,
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
    SetWindowPos, ShowWindowAsync, WINDOWPLACEMENT, WM_APP, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_THICKFRAME,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use super::virtual_desktop::{self, DesktopOutcome, DesktopSnapshot};
use super::{apps as identity, desk};
use crate::report::OnPanic;
use crate::workspace::{
    self, CaptureCandidate, DesktopGroup, DesktopMode, DesktopShortcut, Entry, EntryKind,
    FinalDesktop, LaunchGuard, LaunchProgress, LaunchSummary, LayoutPreset, MonitorRect,
    MonitorRef, NormalizedRect, Profile, TransitionOutcome, WindowLayout, WindowPolicy,
    WindowState, WorkspaceConfig,
};

/// Premultiplied BGRA application icon pixels extracted via `IShellItemImageFactory` + WIC.
#[derive(Clone)]
pub struct AppIconPixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Extracts a real app icon for `entry` via Windows' Shell/WIC (safe to call on a worker thread).
pub fn extract_entry_icon(entry: &Entry, size: u32) -> Option<AppIconPixels> {
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut, WICBitmapUseAlpha,
    };
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
    };
    use windows::core::Interface;

    let parse_path = match entry.kind {
        EntryKind::App => format!("shell:AppsFolder\\{}", entry.target),
        EntryKind::Executable | EntryKind::File | EntryKind::Folder => entry.target.clone(),
        EntryKind::Url => return None,
    };
    with_sta(|| unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(parse_path), None).ok()?;
        let hbmp = factory
            .GetImage(
                SIZE {
                    cx: size as i32,
                    cy: size as i32,
                },
                SIIGBF_ICONONLY,
            )
            .ok()?;
        let result = (|| -> Option<AppIconPixels> {
            let imaging: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let bitmap = imaging
                .CreateBitmapFromHBITMAP(
                    hbmp,
                    windows::Win32::Graphics::Gdi::HPALETTE::default(),
                    WICBitmapUseAlpha,
                )
                .ok()?;
            let converter = imaging.CreateFormatConverter().ok()?;
            let source: windows::Win32::Graphics::Imaging::IWICBitmapSource = bitmap.cast().ok()?;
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
            let mut w = 0u32;
            let mut h = 0u32;
            converter.GetSize(&mut w, &mut h).ok()?;
            if w == 0 || h == 0 {
                return None;
            }
            let stride = w * 4;
            let mut data = vec![0u8; (stride * h) as usize];
            converter
                .CopyPixels(std::ptr::null(), stride, &mut data)
                .ok()?;
            Some(AppIconPixels {
                width: w,
                height: h,
                data,
            })
        })();
        let _ = DeleteObject(hbmp.into());
        result
    })
}

/// Posted to the island's window whenever a workspace launch progresses or finishes.
pub const MESSAGE: u32 = WM_APP + 0x71;
/// Posted to open the Workspace Manager modal dialog outside `with_app`.
pub const DIALOG_MESSAGE: u32 = WM_APP + 0x72;
/// Maximum wait per desktop group for newly spawned windows before proceeding.
const WINDOW_WAIT_TIMEOUT: Duration = Duration::from_secs(8);
const WINDOW_POLL_INTERVAL: Duration = Duration::from_millis(250);
const LAYOUT_TOLERANCE_PX: i32 = 24;
const MONITORINFOF_PRIMARY: u32 = 1;

/// Events delivered from the launch worker thread to the island UI thread.
#[derive(Debug, Clone)]
pub enum Event {
    Progress(LaunchProgress),
    Finished(LaunchSummary),
}

/// Manages saved workspaces, duplicate-launch prevention, and async multi-desktop orchestration.
pub struct Service {
    hwnd: HWND,
    path: PathBuf,
    writable: bool,
    pub config: WorkspaceConfig,
    guard: LaunchGuard,
    cancel: Arc<AtomicBool>,
    events: Arc<Mutex<Vec<Event>>>,
    pub progress: Option<LaunchProgress>,
    pub last_summary: Option<LaunchSummary>,
}

impl Service {
    pub fn start(hwnd: HWND, dir: &Path) -> Self {
        let path = dir.join("workspaces.json");
        let (config, writable) = WorkspaceConfig::load(&path);
        Self {
            hwnd,
            path,
            writable,
            config,
            guard: LaunchGuard::default(),
            cancel: Arc::new(AtomicBool::new(false)),
            events: Arc::new(Mutex::new(Vec::new())),
            progress: None,
            last_summary: None,
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        if !self.writable {
            return Ok(());
        }
        self.config.save(&self.path)
    }

    pub fn cancel_launch(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    /// Begins launching `profile_id` asynchronously on a short-lived worker thread.
    #[allow(dead_code)]
    pub fn launch(&mut self, profile_id: &str) -> bool {
        self.launch_with_options(profile_id, true, true)
    }

    pub fn launch_with_options(
        &mut self,
        profile_id: &str,
        restore_positions: bool,
        virtual_desktops: bool,
    ) -> bool {
        let Some(mut profile) = self
            .config
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
        else {
            return false;
        };
        profile.normalize();
        if !self.guard.try_begin(&profile.id, Instant::now()) {
            return false;
        }
        self.cancel = Arc::new(AtomicBool::new(false));
        self.last_summary = None;
        let total_entries = profile.total_entries();
        let desktop_total = profile.desktops.len();
        self.progress = Some(LaunchProgress {
            profile_id: profile.id.clone(),
            profile_name: profile.name.clone(),
            desktop_index: 0,
            desktop_total,
            desktop_name: profile
                .desktops
                .first()
                .map(|g| g.name.clone())
                .unwrap_or_default(),
            done: 0,
            total: total_entries,
            current: "Starting\u{2026}".into(),
        });
        let cancel = Arc::clone(&self.cancel);
        let events = Arc::clone(&self.events);
        let window = self.hwnd.0 as isize;
        let started = std::thread::Builder::new()
            .name("isle-workspace-launch".into())
            .spawn(move || {
                let name = profile.name.clone();
                let events_panic = Arc::clone(&events);
                let _reset = OnPanic(move || {
                    if let Ok(mut q) = events_panic.lock() {
                        q.push(Event::Finished(LaunchSummary {
                            profile_name: name.clone(),
                            failed: vec!["Unexpected launcher error".into()],
                            ..Default::default()
                        }));
                    }
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(window as *mut _)),
                            MESSAGE,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                });
                let summary = run_launch(
                    &profile,
                    restore_positions,
                    virtual_desktops,
                    &cancel,
                    &|progress| {
                        if let Ok(mut q) = events.lock() {
                            q.push(Event::Progress(progress));
                        }
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(window as *mut _)),
                                MESSAGE,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    },
                );
                if let Ok(mut q) = events.lock() {
                    q.push(Event::Finished(summary));
                }
                unsafe {
                    let _ =
                        PostMessageW(Some(HWND(window as *mut _)), MESSAGE, WPARAM(0), LPARAM(0));
                }
            });
        if started.is_err() {
            self.guard.finish();
            self.progress = None;
            return false;
        }
        true
    }

    pub fn drain(&mut self) -> Option<LaunchSummary> {
        let batch: Vec<Event> = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain(..)
            .collect();
        let mut finished = None;
        for event in batch {
            match event {
                Event::Progress(p) => self.progress = Some(p),
                Event::Finished(s) => {
                    self.guard.finish();
                    self.progress = None;
                    self.last_summary = Some(s.clone());
                    finished = Some(s);
                }
            }
        }
        finished
    }
}

pub fn monitors() -> Vec<MonitorRect> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<MonitorRect>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast()) }.as_bool() {
            return BOOL(1);
        }
        let end = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let device = String::from_utf16_lossy(&info.szDevice[..end]);
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
        let m = info.monitorInfo.rcMonitor;
        let w = info.monitorInfo.rcWork;
        let index = list.len();
        list.push(MonitorRect {
            device,
            index,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            work_x: w.left,
            work_y: w.top,
            work_width: w.right - w.left,
            work_height: w.bottom - w.top,
            width: m.right - m.left,
            height: m.bottom - m.top,
            dpi: dpi_x.max(72),
        });
        BOOL(1)
    }
    let mut list = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM((&raw mut list) as isize));
    }
    list
}

pub struct PickerApp {
    pub name: String,
    pub target: String,
    pub search: String,
    pub kind: EntryKind,
}

pub fn picker_apps() -> Vec<PickerApp> {
    use desk::reg;
    const APP_PATHS: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths";
    const LIMIT: usize = 2048;
    let shell = desk::apps::installed();
    let mut seen: HashSet<String> = shell
        .iter()
        .filter(|app| !app.executable.is_empty())
        .map(|app| app.executable.to_lowercase())
        .collect();
    let mut apps: Vec<_> = shell
        .iter()
        .map(|app| PickerApp {
            name: app.name.clone(),
            target: app.id.clone(),
            search: app.search.clone(),
            kind: EntryKind::App,
        })
        .collect();
    for hive in [reg::USER, reg::MACHINE, reg::MACHINE32] {
        for filename in reg::subkeys(hive, APP_PATHS) {
            if apps.len() >= LIMIT {
                break;
            }
            if !filename.to_ascii_lowercase().ends_with(".exe") {
                continue;
            }
            let Some(target) = reg::text(hive, &format!(r"{APP_PATHS}\{filename}"), "") else {
                continue;
            };
            let target = target.trim_matches('"');
            if !(Path::new(target).is_absolute()
                && Path::new(target).is_file()
                && seen.insert(target.to_lowercase()))
            {
                continue;
            }
            let name = crate::apps::name_from_path(target);
            let search = format!("{}\n{}", name.to_lowercase(), filename.to_lowercase());
            apps.push(PickerApp {
                name,
                target: target.to_owned(),
                search,
                kind: EntryKind::Executable,
            });
        }
    }
    apps.sort_by_cached_key(|app| app.name.to_lowercase());
    apps
}

pub fn capture_current() -> (Vec<Entry>, Option<String>) {
    let (current, entries) = capture_entries(false).unwrap_or_default();
    (
        entries.into_iter().map(|(_, entry)| entry).collect(),
        current,
    )
}

pub fn capture_all() -> Result<Vec<DesktopGroup>, String> {
    let mut order = virtual_desktop::desktop_order();
    let (current, entries) =
        capture_entries(true).ok_or("Windows did not provide a virtual desktop manager.")?;
    if order.is_empty() {
        order.extend(current);
    }
    for (id, _) in &entries {
        if let Some(id) = id
            && !order.contains(id)
        {
            order.push(id.clone());
        }
    }
    if order.is_empty() {
        return Err("Could not identify any Windows virtual desktops.".into());
    }
    if order.len() > workspace::MAX_DESKTOPS_PER_PROFILE
        || entries.len() > workspace::MAX_ENTRIES_PER_PROFILE
    {
        return Err(format!(
            "Isle can save up to {} desktops and {} windows per workspace.",
            workspace::MAX_DESKTOPS_PER_PROFILE,
            workspace::MAX_ENTRIES_PER_PROFILE
        ));
    }
    Ok(order
        .into_iter()
        .enumerate()
        .map(|(index, desktop)| DesktopGroup {
            id: format!("desk-{}", index + 1),
            name: virtual_desktop::desktop_name(&desktop)
                .unwrap_or_else(|| format!("Desktop {}", index + 1)),
            entries: entries
                .iter()
                .filter(|(id, _)| id.as_ref() == Some(&desktop))
                .map(|(_, entry)| entry.clone())
                .collect(),
            mode: DesktopMode::Existing(desktop),
            layout_preset: LayoutPreset::Custom,
        })
        .collect())
}

type CapturedEntries = (Option<String>, Vec<(Option<String>, Entry)>);

fn capture_entries(all: bool) -> Option<CapturedEntries> {
    let own_pid = unsafe { GetCurrentProcessId() };
    let live_monitors = monitors();
    let open = desk::window::workspace_windows(all);
    let memberships = virtual_desktop::with_manager(|manager| {
        Some(
            open.iter()
                .map(|window| {
                    let id = unsafe { manager.GetWindowDesktopId(window.hwnd).ok() }
                        .filter(|id| *id != windows::core::GUID::zeroed())
                        .map(|id| virtual_desktop::format_guid(&id));
                    let current =
                        unsafe { manager.IsWindowOnCurrentVirtualDesktop(window.hwnd).ok() }
                            .map(|value| value.as_bool());
                    (id, current)
                })
                .collect::<Vec<_>>(),
        )
    });
    if all && memberships.is_none() {
        return None;
    }
    let memberships = memberships.unwrap_or_default();
    let desktop_guid = virtual_desktop::current_id().or_else(|| {
        memberships
            .iter()
            .find_map(|(id, current)| (*current == Some(true)).then(|| id.clone()).flatten())
    });
    let mut entries = Vec::new();
    let mut seen = HashSet::new();

    for (idx, win) in open.into_iter().enumerate() {
        let hwnd = win.hwnd;
        if !seen.insert(hwnd.0 as isize) {
            continue;
        }
        let (id, current) = memberships.get(idx).cloned().unwrap_or_default();
        // Pinned windows may be visible on the active desktop despite belonging to a different
        // desktop. Record a real owning GUID only once, and omit windows with no usable GUID.
        if (all && id.is_none()) || (!all && current == Some(false)) {
            continue;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let class_name = window_class(hwnd);
        let extended = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
        let is_owned = unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid());
        let ok = workspace::should_capture_window(CaptureCandidate {
            pid,
            own_pid,
            visible,
            cloaked: false,
            is_shell: identity::is_shell_window(hwnd),
            is_tool: extended & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0,
            is_owned,
            is_app_window: extended & WS_EX_APPWINDOW.0 != 0,
            class_name: &class_name,
            title: &win.title,
        });
        if !ok {
            continue;
        }
        let Some((mut path, mut app_id)) = identity::process(pid) else {
            continue;
        };
        if crate::apps::is_frame_host(path.rsplit('\\').next().unwrap_or(&path))
            && let Some((inner_path, inner_id)) =
                identity::inner_process(hwnd, pid).and_then(identity::process)
        {
            path = inner_path;
            app_id = inner_id;
        }
        let app_id = identity::window_app_id(hwnd).or(app_id);
        let (kind, target) = if let Some(id) = app_id.filter(|id| id.contains('!')) {
            (EntryKind::App, id)
        } else if Path::new(&path).is_file() {
            (EntryKind::Executable, path.clone())
        } else {
            continue;
        };
        let label = win
            .names
            .first()
            .cloned()
            .unwrap_or_else(|| crate::apps::name_from_path(&path));
        let layout = capture_layout(hwnd, &live_monitors);
        let normalized = layout.as_ref().and_then(|l| {
            let mon = l
                .monitor
                .as_ref()
                .and_then(|mr| {
                    live_monitors
                        .iter()
                        .find(|m| !mr.device.is_empty() && m.device == mr.device)
                        .or_else(|| live_monitors.get(mr.index))
                })
                .or_else(|| live_monitors.iter().find(|m| m.primary))
                .or_else(|| live_monitors.first())?;
            Some(NormalizedRect::from_window_layout(l, mon))
        });
        entries.push((
            id,
            Entry {
                id: format!("cap-{}", idx + 1),
                label,
                kind,
                target,
                args: String::new(),
                reuse_window: true,
                policy: Some(WindowPolicy::ReuseAndMove),
                layout,
                normalized,
            },
        ));
        if (!all && entries.len() >= workspace::MAX_ENTRIES_PER_PROFILE)
            || entries.len() > workspace::MAX_ENTRIES_PER_PROFILE
        {
            break;
        }
    }
    Some((desktop_guid, entries))
}

fn capture_layout(hwnd: HWND, live_monitors: &[MonitorRect]) -> Option<WindowLayout> {
    let mut rect = RECT::default();
    let got_bounds = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .is_ok();
    if !got_bounds && unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return None;
    }
    let state = if unsafe { IsIconic(hwnd) }.as_bool() {
        WindowState::Minimized
    } else if unsafe { IsZoomed(hwnd) }.as_bool() {
        WindowState::Maximized
    } else {
        WindowState::Normal
    };
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut minfo = MONITORINFOEXW::default();
    minfo.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let monitor = if unsafe { GetMonitorInfoW(hmon, (&raw mut minfo).cast()) }.as_bool() {
        if state != WindowState::Normal {
            let mut placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            if unsafe { GetWindowPlacement(hwnd, &mut placement) }.is_ok() {
                rect = placement.rcNormalPosition;
                if unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TOOLWINDOW.0 == 0
                {
                    let dx = minfo.monitorInfo.rcWork.left - minfo.monitorInfo.rcMonitor.left;
                    let dy = minfo.monitorInfo.rcWork.top - minfo.monitorInfo.rcMonitor.top;
                    rect.left += dx;
                    rect.right += dx;
                    rect.top += dy;
                    rect.bottom += dy;
                }
            }
        }
        let end = minfo
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(minfo.szDevice.len());
        let dev = String::from_utf16_lossy(&minfo.szDevice[..end]);
        live_monitors.iter().find(|m| m.device == dev).map(|m| {
            (
                MonitorRef {
                    device: m.device.clone(),
                    index: m.index,
                    width: m.width,
                    height: m.height,
                },
                m.dpi,
            )
        })
    } else {
        None
    };
    let (monitor_ref, dpi) = match monitor {
        Some((m, d)) => (Some(m), d),
        None => (None, 96),
    };
    Some(WindowLayout {
        x: rect.left,
        y: rect.top,
        width: (rect.right - rect.left).max(200),
        height: (rect.bottom - rect.top).max(150),
        monitor: monitor_ref,
        state,
        dpi,
    })
}

fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len.min(buf.len())])
}

/// Multi-desktop workspace execution state machine.
fn run_launch(
    profile: &Profile,
    restore_positions: bool,
    virtual_desktops: bool,
    cancel: &AtomicBool,
    on_progress: &dyn Fn(LaunchProgress),
) -> LaunchSummary {
    let mut summary = LaunchSummary {
        profile_name: profile.name.clone(),
        ..Default::default()
    };
    let total_entries = profile.total_entries();
    let desktop_total = profile.desktops.len();
    if desktop_total == 0 {
        return summary;
    }

    let live_monitors = monitors();
    // 1. Record initial desktop context (observable anchors & GUID if available).
    let initial_snapshot = virtual_desktop::capture_snapshot();
    let initial_id = virtual_desktop::current_id();
    let mut claimed = HashSet::new();
    let mut desktop_cursor: isize = 0;
    let mut group_records: HashMap<String, (isize, DesktopSnapshot)> = HashMap::new();
    let mut halt_new_desktops = false;
    let mut global_done = 0usize;

    // 2. Execute each desktop group in configured order.
    for (gi, group) in profile.desktops.iter().enumerate() {
        if cancel.load(Ordering::Acquire) {
            summary.cancelled = true;
            return summary;
        }
        on_progress(LaunchProgress {
            profile_id: profile.id.clone(),
            profile_name: profile.name.clone(),
            desktop_index: gi + 1,
            desktop_total,
            desktop_name: group.name.clone(),
            done: global_done,
            total: total_entries,
            current: format!("Preparing \u{201c}{}\u{201d}\u{2026}", group.name),
        });

        let before = virtual_desktop::capture_snapshot();
        let transition = if !virtual_desktops {
            TransitionOutcome::Verified
        } else {
            match &group.mode {
                DesktopMode::Current => TransitionOutcome::Verified,
                DesktopMode::Existing(guid) => {
                    let order = virtual_desktop::desktop_order();
                    if virtual_desktop::select_desktop(guid, cancel)
                        || (!order.is_empty()
                            && !order.iter().any(|id| id.eq_ignore_ascii_case(guid))
                            && !halt_new_desktops
                            && virtual_desktop::create_desktop(cancel))
                    {
                        TransitionOutcome::Verified
                    } else {
                        halt_new_desktops = true;
                        summary.desktops_uncertain += 1;
                        summary.failed.push(format!(
                            "Desktop “{}”: could not verify destination",
                            group.name
                        ));
                        global_done += group.entries.len();
                        continue;
                    }
                }
                DesktopMode::New if halt_new_desktops => TransitionOutcome::Failed(
                    "Skipped creating additional desktop after an earlier unverified transition"
                        .into(),
                ),
                DesktopMode::New => {
                    let res = virtual_desktop::transition_and_verify(
                        DesktopShortcut::CreateNew,
                        &before,
                        None,
                        cancel,
                    );
                    if matches!(res, TransitionOutcome::Verified) {
                        desktop_cursor += 1;
                    }
                    res
                }
                DesktopMode::Next => {
                    let res = virtual_desktop::transition_and_verify(
                        DesktopShortcut::SwitchRight,
                        &before,
                        None,
                        cancel,
                    );
                    if matches!(res, TransitionOutcome::Verified) {
                        desktop_cursor += 1;
                    }
                    res
                }
                DesktopMode::Previous => {
                    let res = virtual_desktop::transition_and_verify(
                        DesktopShortcut::SwitchLeft,
                        &before,
                        None,
                        cancel,
                    );
                    if matches!(res, TransitionOutcome::Verified) {
                        desktop_cursor -= 1;
                    }
                    res
                }
            }
        };

        if transition.should_halt_new_desktops(&group.mode) {
            halt_new_desktops = true;
            summary.desktops_uncertain += 1;
            let msg = match &transition {
                TransitionOutcome::Failed(m) | TransitionOutcome::Uncertain(m) => m.clone(),
                _ => "Could not verify new desktop transition".into(),
            };
            push_once(&mut summary.notes, &msg);
            // Abort blindly creating more desktops (and avoid launching this group onto the wrong desktop).
            if matches!(group.mode, DesktopMode::New)
                && matches!(transition, TransitionOutcome::Failed(_))
            {
                summary
                    .failed
                    .push(format!("Desktop “{}”: {msg}", group.name));
                global_done += group.entries.len();
                continue;
            }
        } else if let TransitionOutcome::Uncertain(msg) | TransitionOutcome::Failed(msg) =
            &transition
        {
            summary.desktops_uncertain += 1;
            push_once(&mut summary.notes, msg);
        }

        summary.desktops_prepared += 1;
        let target_guid = if virtual_desktops && matches!(group.mode, DesktopMode::Existing(_)) {
            virtual_desktop::current_id()
        } else {
            None
        };
        let mut pending_windows: Vec<(Entry, Vec<isize>)> = Vec::new();
        let mut open_now = desk::window::open_windows();

        // 3. Launch or reuse each entry assigned to this desktop group.
        for entry in &group.entries {
            if cancel.load(Ordering::Acquire) {
                summary.cancelled = true;
                return summary;
            }
            on_progress(LaunchProgress {
                profile_id: profile.id.clone(),
                profile_name: profile.name.clone(),
                desktop_index: gi + 1,
                desktop_total,
                desktop_name: group.name.clone(),
                done: global_done,
                total: total_entries,
                current: entry.label.clone(),
            });
            global_done += 1;

            if let Err(reason) = workspace::validate_entry(entry) {
                summary.failed.push(reason);
                continue;
            }

            let policy = entry.window_policy();
            let existing = if policy == WindowPolicy::LaunchNew {
                None
            } else {
                open_now.iter().find(|w| {
                    !claimed.contains(&(w.hwnd.0 as isize))
                        && matches_entry(entry, w)
                        && target_guid.as_deref().is_none_or(|guid| {
                            virtual_desktop::desktop_id(w.hwnd).as_deref() == Some(guid)
                        })
                })
            };

            if let Some(found) = existing {
                let hwnd = found.hwnd;
                claimed.insert(hwnd.0 as isize);
                if restore_positions
                    && policy == WindowPolicy::SkipIfPositioned
                    && let Some(layout) = entry.effective_layout(&live_monitors)
                    && let Some(resolved) = workspace::resolve_layout(&layout, &live_monitors)
                    && let Some(rect) = current_window_rect(hwnd)
                    && workspace::is_close_to_layout(rect, resolved, LAYOUT_TOLERANCE_PX)
                {
                    summary.skipped += 1;
                    continue;
                }
                summary.reused += 1;
                if restore_positions
                    && let Some(layout) = entry.effective_layout(&live_monitors)
                    && apply_layout(hwnd, &layout, &live_monitors, &mut summary.notes)
                {
                    summary.placed += 1;
                }
                unsafe {
                    if !restore_positions
                        || entry
                            .layout
                            .as_ref()
                            .is_none_or(|l| l.state != WindowState::Minimized)
                    {
                        if IsIconic(hwnd).as_bool() {
                            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
                        }
                        let _ = SetForegroundWindow(hwnd);
                    }
                }
                continue;
            }

            let before_hwnds: Vec<isize> = if target_guid.is_some() {
                desk::window::workspace_windows(true)
                    .iter()
                    .map(|w| w.hwnd.0 as isize)
                    .collect()
            } else {
                open_now.iter().map(|w| w.hwnd.0 as isize).collect()
            };
            match launch_entry(entry) {
                Ok(()) => {
                    summary.launched += 1;
                    let needs_layout =
                        restore_positions && (entry.layout.is_some() || entry.normalized.is_some());
                    if needs_layout || target_guid.is_some() {
                        pending_windows.push((entry.clone(), before_hwnds));
                    }
                }
                Err(err) => {
                    summary.failed.push(format!("{}: {err}", entry.label));
                }
            }
            if matches!(entry.kind, EntryKind::App | EntryKind::Executable) {
                open_now = desk::window::open_windows();
            }
        }

        // 4. Wait boundedly for this group's windows before switching to the next desktop.
        if !pending_windows.is_empty() && !cancel.load(Ordering::Acquire) {
            let deadline = Instant::now() + WINDOW_WAIT_TIMEOUT;
            while !pending_windows.is_empty() && Instant::now() < deadline {
                if cancel.load(Ordering::Acquire) {
                    summary.cancelled = true;
                    return summary;
                }
                std::thread::sleep(WINDOW_POLL_INTERVAL);
                let snapshot = desk::window::workspace_windows(target_guid.is_some());
                let mut still_waiting = Vec::new();
                for (entry, before_hwnds) in pending_windows {
                    let found = snapshot.iter().find(|w| {
                        let raw = w.hwnd.0 as isize;
                        !before_hwnds.contains(&raw)
                            && !claimed.contains(&raw)
                            && matches_entry(&entry, w)
                    });
                    if let Some(win) = found {
                        claimed.insert(win.hwnd.0 as isize);
                        if let Some(guid) = target_guid.as_deref()
                            && virtual_desktop::desktop_id(win.hwnd).as_deref() != Some(guid)
                        {
                            apply_desktop(win.hwnd, guid, &mut summary.notes);
                        }
                        if restore_positions
                            && let Some(layout) = entry.effective_layout(&live_monitors)
                            && apply_layout(win.hwnd, &layout, &live_monitors, &mut summary.notes)
                        {
                            summary.placed += 1;
                        }
                    } else {
                        still_waiting.push((entry, before_hwnds));
                    }
                }
                pending_windows = still_waiting;
            }
            for (entry, _) in pending_windows {
                summary
                    .failed
                    .push(format!("{}: no separate window appeared", entry.label));
            }
        }

        let mut snapshot = virtual_desktop::capture_snapshot();
        snapshot.desktop_guid = virtual_desktop::current_id().or(snapshot.desktop_guid);
        group_records.insert(group.id.clone(), (desktop_cursor, snapshot));
    }

    // 5. Switch to the configured final desktop (best-effort, verified against recorded snapshot).
    if virtual_desktops && !cancel.load(Ordering::Acquire) {
        let target = match &profile.final_desktop {
            FinalDesktop::StayOnLast => None,
            FinalDesktop::ReturnToInitial => Some((0isize, &initial_snapshot)),
            FinalDesktop::Group(id) => group_records.get(id).map(|(off, snap)| (*off, snap)),
        };
        if let Some((target_offset, target_snap)) = target {
            let guid = if matches!(profile.final_desktop, FinalDesktop::ReturnToInitial) {
                initial_id.as_deref()
            } else {
                target_snap.desktop_guid.as_deref()
            };
            if let Some(guid) = guid
                && !virtual_desktop::desktop_order().is_empty()
            {
                if !virtual_desktop::select_desktop(guid, cancel) {
                    push_once(
                        &mut summary.notes,
                        "Could not return to the selected final desktop",
                    );
                }
                return summary;
            }
            let steps = workspace::relative_desktop_steps(desktop_cursor, target_offset);
            for (i, step) in steps.iter().enumerate() {
                if cancel.load(Ordering::Acquire) {
                    summary.cancelled = true;
                    return summary;
                }
                let before = virtual_desktop::capture_snapshot();
                let anchor = (i + 1 == steps.len()).then_some(target_snap);
                let res = virtual_desktop::transition_and_verify(*step, &before, anchor, cancel);
                if matches!(res, TransitionOutcome::Failed(_)) {
                    push_once(
                        &mut summary.notes,
                        "Could not return to the selected final desktop",
                    );
                    break;
                }
            }
        }
    }

    summary
}

fn matches_entry(entry: &Entry, window: &desk::window::Open) -> bool {
    let hwnd = window.hwnd;
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    match entry.kind {
        EntryKind::App if entry.target.contains('!') => {
            let equal = |id: String| id.eq_ignore_ascii_case(&entry.target);
            identity::window_app_id(hwnd).is_some_and(equal)
                || identity::process(pid)
                    .and_then(|(_, id)| id)
                    .is_some_and(equal)
                || identity::inner_process(hwnd, pid)
                    .and_then(identity::process)
                    .and_then(|(_, id)| id)
                    .is_some_and(equal)
        }
        EntryKind::Executable => {
            identity::process(pid).is_some_and(|(exe, _)| exe.eq_ignore_ascii_case(&entry.target))
        }
        _ => workspace::matches_window(entry, &window.names, &window.title),
    }
}

#[cfg(test)]
#[test]
#[ignore = "launches Spotify on a Windows machine that has it installed"]
fn workspace_machine_spotify_discovery_and_activation() {
    let apps = picker_apps();
    let spotify = apps
        .iter()
        .find(|app| app.name == "Spotify")
        .expect("Spotify in workspace picker");
    assert_eq!(spotify.kind, EntryKind::App);
    assert!(spotify.target.contains('!'));
    assert!(apps.iter().any(|app| app.search.contains("chrome.exe")));
    assert!(
        apps.iter()
            .any(|app| app.name == "Calculator" && app.target.contains('!'))
    );
    let entry = Entry {
        id: "spotify".into(),
        label: spotify.name.clone(),
        kind: spotify.kind,
        target: spotify.target.clone(),
        args: String::new(),
        reuse_window: true,
        policy: None,
        layout: None,
        normalized: None,
    };
    launch_entry(&entry).expect("Shell activates Spotify by AUMID");
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if desk::window::workspace_windows(true)
            .iter()
            .any(|window| matches_entry(&entry, window))
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    panic!("Spotify activation returned success, but no matching window was found");
}

#[cfg(test)]
#[test]
#[ignore = "requires three Windows virtual desktops and a disposable GUI fixture executable"]
fn workspace_machine_capture_and_restore() {
    let executable = std::env::var("ISLE_WORKSPACE_TEST_EXE").expect("fixture executable path");
    let ids = virtual_desktop::desktop_order();
    assert!(ids.len() >= 3);
    let initial = virtual_desktop::current_id().expect("initial active desktop");
    struct Fixture {
        initial: String,
        children: Vec<std::process::Child>,
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            for child in &mut self.children {
                let _ = child.kill();
                let _ = child.wait();
            }
            virtual_desktop::select_desktop(&self.initial, &AtomicBool::new(false));
        }
    }
    let cancel = AtomicBool::new(false);
    let mut fixture = Fixture {
        initial: initial.clone(),
        children: Vec::new(),
    };
    for (desktop, id) in ids.iter().take(3).enumerate() {
        assert!(
            virtual_desktop::select_desktop(id, &cancel),
            "select desktop {}",
            desktop + 1
        );
        std::thread::sleep(Duration::from_millis(450));
        for number in 0..if desktop == 0 { 2 } else { 1 } {
            let child = std::process::Command::new(&executable)
                .args([
                    format!("{desktop}-{number}"),
                    (100 + 400 * number).to_string(),
                ])
                .spawn()
                .unwrap();
            fixture.children.push(child);
        }
        std::thread::sleep(Duration::from_millis(900));
        let (entries, active) = capture_current();
        assert_eq!(active.as_ref(), Some(id));
        let count = entries
            .iter()
            .filter(|entry| entry.target.eq_ignore_ascii_case(&executable))
            .count();
        let group_counts: Vec<_> = capture_all()
            .unwrap()
            .iter()
            .map(|g| {
                g.entries
                    .iter()
                    .filter(|entry| entry.target.eq_ignore_ascii_case(&executable))
                    .count()
            })
            .collect();
        assert_eq!(
            count,
            if desktop == 0 { 2 } else { 1 },
            "desktop {} fixture assignments {group_counts:?}",
            desktop + 1
        );
    }
    let active = virtual_desktop::current_id();
    let mut groups = capture_all().unwrap();
    assert_eq!(
        active,
        virtual_desktop::current_id(),
        "capture must not switch desktops"
    );
    for (index, group) in groups.iter_mut().enumerate() {
        assert_eq!(group.mode, DesktopMode::Existing(ids[index].clone()));
        group
            .entries
            .retain(|entry| entry.target.eq_ignore_ascii_case(&executable));
        assert_eq!(
            group.entries.len(),
            match index {
                0 => 2,
                1 | 2 => 1,
                _ => 0,
            }
        );
        for entry in &group.entries {
            let layout = entry.layout.as_ref().expect("fixture layout");
            assert!(layout.monitor.is_some());
            assert!(layout.width > 200 && layout.height > 150);
        }
    }
    groups.truncate(3);
    let profile = Profile {
        id: "runtime-test".into(),
        name: "Runtime test".into(),
        description: String::new(),
        icon: String::new(),
        desktops: groups,
        final_desktop: FinalDesktop::ReturnToInitial,
        entries: Vec::new(),
        virtual_desktop: workspace::VirtualDesktopPref::Current,
    };
    let handles = desk::window::workspace_windows(true);
    for window in handles
        .iter()
        .filter(|window| matches_entry(&profile.desktops[0].entries[0], window))
    {
        if !unsafe { IsIconic(window.hwnd).as_bool() || IsZoomed(window.hwnd).as_bool() } {
            unsafe {
                let _ = SetWindowPos(
                    window.hwnd,
                    None,
                    300,
                    300,
                    360,
                    240,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            }
        }
    }
    std::thread::sleep(Duration::from_millis(250));
    let summary = run_launch(&profile, true, true, &cancel, &|_| {});
    assert_eq!(summary.desktops_prepared, 3, "{summary:?}");
    assert_eq!(summary.reused, 4, "{summary:?}");
    assert_eq!(summary.placed, 4, "{summary:?}");
    assert!(summary.failed.is_empty(), "{summary:?}");
    std::thread::sleep(Duration::from_millis(500));
    let restored = capture_all().unwrap();
    for (before, after) in profile.desktops.iter().zip(restored) {
        let mut expected: Vec<_> = before
            .entries
            .iter()
            .map(|entry| entry.layout.as_ref().unwrap())
            .collect();
        let mut actual: Vec<_> = after
            .entries
            .iter()
            .filter(|entry| entry.target.eq_ignore_ascii_case(&executable))
            .filter_map(|entry| entry.layout.as_ref())
            .collect();
        expected.sort_by_key(|layout| (layout.x, layout.y));
        actual.sort_by_key(|layout| (layout.x, layout.y));
        assert_eq!(expected.len(), actual.len());
        for (a, b) in expected.into_iter().zip(actual) {
            assert_eq!(a.monitor, b.monitor);
            assert_eq!(a.state, b.state);
            assert!(
                (a.x - b.x).abs() <= 8 && (a.y - b.y).abs() <= 8,
                "{a:?} vs {b:?}"
            );
            assert!(
                (a.width - b.width).abs() <= 8 && (a.height - b.height).abs() <= 8,
                "{a:?} vs {b:?}"
            );
        }
    }
}

fn current_window_rect(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    let mut rect = RECT::default();
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .is_ok();
    if !ok && unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return None;
    }
    Some((
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    ))
}

fn launch_entry(entry: &Entry) -> Result<(), String> {
    match entry.kind {
        EntryKind::App => {
            let target = format!("shell:AppsFolder\\{}", entry.target.trim());
            shell_open(&target, None)
        }
        EntryKind::Executable => {
            let mut cmd = std::process::Command::new(entry.target.trim());
            if !entry.args.trim().is_empty() {
                cmd.args(split_args(&entry.args));
            }
            cmd.spawn()
                .map(|_| ())
                .map_err(|e| format!("could not start: {e}"))
        }
        EntryKind::Url => {
            let url = workspace::validate_url(&entry.target)?;
            shell_open(&url, None)
        }
        EntryKind::File | EntryKind::Folder => shell_open(entry.target.trim(), None),
    }
}

fn split_args(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn shell_open(target: &str, params: Option<&str>) -> Result<(), String> {
    let target = target.to_owned();
    let params = params.map(str::to_owned);
    let ok = with_sta(|| unsafe {
        let p = params.as_deref().map(HSTRING::from);
        let res = ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            p.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr())),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        res.0 as usize > 32
    });
    if ok {
        Ok(())
    } else {
        Err("Windows refused to open it".into())
    }
}

fn apply_layout(
    hwnd: HWND,
    saved: &WindowLayout,
    live_monitors: &[MonitorRect],
    notes: &mut Vec<String>,
) -> bool {
    if desk::window::above_isle(hwnd) {
        push_once(notes, "Elevated window left where it is");
        return false;
    }
    let Some(resolved) = workspace::resolve_layout(saved, live_monitors) else {
        return false;
    };
    if resolved.fell_back {
        push_once(notes, "Adjusted layout for current displays");
    }
    unsafe {
        if IsZoomed(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            std::thread::sleep(Duration::from_millis(80));
        }
        let resizable = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
        let mut flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        if !resizable {
            flags |= SWP_NOSIZE;
        }
        // Normal captures use DWM's visible frame. GetWindowPlacement supplies the full normal
        // frame for minimized/maximized windows, so applying padding again would grow it.
        let pad = if resolved.state == WindowState::Normal {
            frame_margins(hwnd)
        } else {
            [0; 4]
        };
        match SetWindowPos(
            hwnd,
            None,
            resolved.x - pad[0],
            resolved.y - pad[1],
            resolved.width + pad[0] + pad[2],
            resolved.height + pad[1] + pad[3],
            flags,
        ) {
            Ok(()) => {
                match resolved.state {
                    WindowState::Maximized => {
                        let _ = ShowWindowAsync(hwnd, SW_MAXIMIZE);
                    }
                    WindowState::Minimized => {
                        let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
                    }
                    WindowState::Normal => {}
                }
                true
            }
            Err(e) if e.code() == E_ACCESSDENIED => {
                push_once(notes, "Windows denied moving an elevated window");
                false
            }
            Err(_) => false,
        }
    }
}

fn frame_margins(hwnd: HWND) -> [i32; 4] {
    unsafe {
        let mut whole = RECT::default();
        let mut seen = RECT::default();
        let ok = GetWindowRect(hwnd, &mut whole).is_ok()
            && DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut seen).cast(),
                size_of::<RECT>() as u32,
            )
            .is_ok();
        if !ok {
            return [0; 4];
        }
        [
            seen.left - whole.left,
            seen.top - whole.top,
            whole.right - seen.right,
            whole.bottom - seen.bottom,
        ]
        .map(|s| s.clamp(0, 32))
    }
}

fn apply_desktop(hwnd: HWND, guid: &str, notes: &mut Vec<String>) {
    match virtual_desktop::move_to_desktop(hwnd, guid) {
        DesktopOutcome::Moved | DesktopOutcome::AlreadyThere => {}
        DesktopOutcome::Denied(msg) | DesktopOutcome::Unsupported(msg) => {
            push_once(notes, msg);
        }
        DesktopOutcome::InvalidId => {
            push_once(notes, "Saved virtual desktop is no longer valid");
        }
    }
}

fn push_once(notes: &mut Vec<String>, msg: &str) {
    if !notes.iter().any(|existing| existing == msg) {
        notes.push(msg.to_owned());
    }
}

fn with_sta<T>(work: impl FnOnce() -> T) -> T {
    let init =
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok() };
    let out = work();
    if init {
        unsafe { CoUninitialize() };
    }
    out
}

pub fn pick_path(owner: Option<HWND>, folder: bool, exe_only: bool) -> Option<PathBuf> {
    with_sta(|| unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let mut opts =
            dialog.GetOptions().ok()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_PATHMUSTEXIST;
        if folder {
            opts |= FOS_PICKFOLDERS;
            let _ = dialog.SetTitle(w!("Choose workspace folder"));
        } else {
            opts |= FOS_FILEMUSTEXIST;
            let _ = dialog.SetTitle(if exe_only {
                w!("Choose executable")
            } else {
                w!("Choose file")
            });
        }
        dialog.SetOptions(opts).ok()?;
        if exe_only {
            let name = HSTRING::from("Applications");
            let spec = HSTRING::from("*.exe;*.bat;*.cmd;*.lnk");
            let filters = [COMDLG_FILTERSPEC {
                pszName: PCWSTR(name.as_ptr()),
                pszSpec: PCWSTR(spec.as_ptr()),
            }];
            let _ = dialog.SetFileTypes(&filters);
        }
        dialog.Show(owner).ok()?;
        let item: IShellItem = dialog.GetResult().ok()?;
        let ptr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = ptr.to_string().ok();
        CoTaskMemFree(Some(ptr.0.cast()));
        text.filter(|t| !t.is_empty()).map(PathBuf::from)
    })
}
