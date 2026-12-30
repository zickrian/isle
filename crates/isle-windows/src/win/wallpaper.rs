// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{ERROR_CANCELLED, GENERIC_READ, HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeHighQualityCubic,
    WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Storage::FileSystem::{GetFileAttributesW, INVALID_FILE_ATTRIBUTES};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW,
    RegQueryValueExW,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    DWPOS_CENTER, DWPOS_FILL, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE, DesktopWallpaper,
    FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR,
    FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IDesktopWallpaper, IFileOpenDialog,
    IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
    SIIGBF_THUMBNAILONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    PostMessageW, SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW,
    WM_APP,
};
use windows::core::{HSTRING, Interface, PCWSTR, w};

use crate::report::OnPanic;
use crate::wallpaper::{self, Outcome, WallpaperFit, WallpaperItem, WallpaperLibrary};

/// Posted to the island's window when a background wallpaper task finishes.
pub const MESSAGE: u32 = WM_APP + 0x70;
/// Posted to open the Wallpaper Gallery window outside `with_app`.
pub const GALLERY_MESSAGE: u32 = WM_APP + 0x73;

const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
const CACHE_MAGIC: &[u8; 4] = b"ISLT";
const MAX_STAGED_FILES: usize = 16;

/// A real wallpaper application target reported by `IDesktopWallpaper`.
///
/// Windows provides no documented per-virtual-desktop wallpaper API, so targets are "All displays"
/// and individual connected monitors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayTarget {
    pub id: Option<String>,
    pub label: String,
}

/// Premultiplied BGRA thumbnail pixels decoded off the UI thread.
#[derive(Clone)]
pub struct ThumbPixels {
    pub width: u32,
    pub height: u32,
    pub orig_width: u32,
    pub orig_height: u32,
    pub data: Vec<u8>,
}

/// Results pushed from short-lived background workers to the UI thread.
pub enum Event {
    Applied {
        outcome: Outcome,
        staged: Option<PathBuf>,
    },
    Scanned {
        items: Vec<WallpaperItem>,
        current_path: Option<PathBuf>,
        displays: Vec<DisplayTarget>,
    },
    ThumbLoaded {
        key: String,
        thumb: Option<ThumbPixels>,
    },
    DimensionsLoaded {
        key: String,
        width: u32,
        height: u32,
    },
    Hydrated {
        key: String,
        cloud_only: bool,
        width: Option<u32>,
        height: Option<u32>,
        error: Option<String>,
    },
}

/// Coordinates non-blocking wallpaper discovery, thumbnail caching, and applying with zero idle
/// threads or background polling.
pub struct Service {
    hwnd: HWND,
    lib_path: PathBuf,
    cache_dir: PathBuf,
    stage_dir: PathBuf,
    pub library: WallpaperLibrary,
    /// Maps staged local path keys back to original user paths (for OneDrive/reparse-point files).
    staged_origins: HashMap<String, PathBuf>,
    pub items: Vec<WallpaperItem>,
    pub current_path: Option<PathBuf>,
    pub displays: Vec<DisplayTarget>,
    pub scanning: bool,
    pub thumbs: HashMap<String, Option<ThumbPixels>>,
    pending_thumbs: HashSet<String>,
    pub hydrating: HashSet<String>,
    pub hydrate_error: Option<(String, String)>,
    busy_apply: Arc<AtomicBool>,
    busy_scan: Arc<AtomicBool>,
    active_thumb_workers: Arc<std::sync::atomic::AtomicUsize>,
    events: Arc<Mutex<Vec<Event>>>,
}

impl Service {
    pub fn new(hwnd: HWND, dir: &Path) -> Self {
        let lib_path = dir.join("wallpapers.json");
        let cache_dir = dir.join("wallpaper-cache");
        let stage_dir = dir.join("wallpaper-applied");
        let library = WallpaperLibrary::load(&lib_path);
        let displays = vec![DisplayTarget {
            id: None,
            label: "All displays".into(),
        }];
        Self {
            hwnd,
            lib_path,
            cache_dir,
            stage_dir,
            library,
            staged_origins: HashMap::new(),
            items: Vec::new(),
            current_path: None,
            displays,
            scanning: false,
            thumbs: HashMap::new(),
            pending_thumbs: HashSet::new(),
            hydrating: HashSet::new(),
            hydrate_error: None,
            busy_apply: Arc::new(AtomicBool::new(false)),
            busy_scan: Arc::new(AtomicBool::new(false)),
            active_thumb_workers: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn save_library(&self) {
        let _ = self.library.save(&self.lib_path);
    }

    /// Drains all completed background events. Returns `(outcomes, library_changed, thumbs_changed)`.
    pub fn drain(&mut self) -> (Vec<Outcome>, bool, bool) {
        let batch: Vec<Event> = self
            .events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain(..)
            .collect();
        let mut outcomes = Vec::new();
        let mut lib_changed = false;
        let mut thumbs_changed = false;
        for event in batch {
            match event {
                Event::Applied { outcome, staged } => {
                    if let Outcome::Applied(ref path) = outcome {
                        if let Some(ref st) = staged {
                            self.remember_staged(path, st);
                        }
                        self.current_path = Some(path.clone());
                        self.library.record_recent(path);
                        self.save_library();
                        let key = wallpaper::normalize_key(path);
                        if !self.items.iter().any(|i| i.key == key) {
                            let mut item =
                                WallpaperItem::from_path(path.clone(), is_cloud_only(path));
                            if let Some((w, h)) = probe_dimensions(path) {
                                item.width = Some(w);
                                item.height = Some(h);
                            }
                            self.items.insert(0, item);
                        }
                        lib_changed = true;
                    }
                    outcomes.push(outcome);
                }
                Event::Scanned {
                    items,
                    current_path,
                    displays,
                } => {
                    self.scanning = false;
                    self.items = items;
                    if current_path.is_some() {
                        self.current_path = current_path;
                    }
                    if !displays.is_empty() {
                        self.displays = displays;
                    }
                    lib_changed = true;
                }
                Event::ThumbLoaded { key, thumb } => {
                    self.pending_thumbs.remove(&key);
                    if let Some(ref t) = thumb
                        && let Some(item) = self.items.iter_mut().find(|i| i.key == key)
                        && t.orig_width > 0
                        && t.orig_height > 0
                    {
                        item.width = Some(t.orig_width);
                        item.height = Some(t.orig_height);
                    }
                    self.thumbs.insert(key, thumb);
                    thumbs_changed = true;
                }
                Event::DimensionsLoaded { key, width, height } => {
                    if let Some(item) = self.items.iter_mut().find(|i| i.key == key) {
                        item.width = Some(width);
                        item.height = Some(height);
                        lib_changed = true;
                    }
                }
                Event::Hydrated {
                    key,
                    cloud_only,
                    width,
                    height,
                    error,
                } => {
                    self.hydrating.remove(&key);
                    if let Some(err) = error {
                        self.hydrate_error = Some((key.clone(), err));
                    } else {
                        if let Some((ref ek, _)) = self.hydrate_error
                            && ek == &key
                        {
                            self.hydrate_error = None;
                        }
                        if let Some(item) = self.items.iter_mut().find(|i| i.key == key) {
                            item.cloud_only = cloud_only;
                            if let Some(w) = width {
                                item.width = Some(w);
                            }
                            if let Some(h) = height {
                                item.height = Some(h);
                            }
                            // Remove any stale None entry so thumbnail decode retries now.
                            if !cloud_only {
                                self.thumbs.remove(&key);
                            }
                        }
                    }
                    lib_changed = true;
                }
            }
        }
        (outcomes, lib_changed, thumbs_changed)
    }

    /// Starts an asynchronous scan of configured folders, imported images, favourites, recents,
    /// current desktop wallpaper, and real connected displays.
    pub fn refresh(&mut self, default_dir: &str) {
        self.library.ensure_default_folder(default_dir);
        if self.busy_scan.swap(true, Ordering::AcqRel) {
            return;
        }
        self.scanning = true;
        let folders = self.library.folders.clone();
        let mut extra = Vec::new();
        extra.extend(self.library.imported.iter().cloned());
        extra.extend(self.library.favourites.iter().cloned());
        extra.extend(self.library.recent.iter().cloned());
        let busy = Arc::clone(&self.busy_scan);
        let events = Arc::clone(&self.events);
        let window = self.hwnd.0 as isize;
        let started = std::thread::Builder::new()
            .name("isle-wallpaper-scan".into())
            .spawn(move || {
                let _reset = OnPanic(|| busy.store(false, Ordering::Release));
                let current_path = current();
                if let Some(ref p) = current_path {
                    extra.insert(0, p.to_string_lossy().into_owned());
                }
                let displays = list_displays();
                let mut items = wallpaper::scan_library(&folders, &extra, is_cloud_only);
                // Probe dimensions for the first batch quickly so metadata shows without blocking.
                for item in items.iter_mut().take(32) {
                    if !item.missing
                        && !item.cloud_only
                        && let Some((w, h)) = probe_dimensions(&item.path)
                    {
                        item.width = Some(w);
                        item.height = Some(h);
                    }
                }
                if let Ok(mut q) = events.lock() {
                    q.push(Event::Scanned {
                        items,
                        current_path,
                        displays,
                    });
                }
                busy.store(false, Ordering::Release);
                post_message(window);
            });
        if started.is_err() {
            self.scanning = false;
            self.busy_scan.store(false, Ordering::Release);
        }
    }

    /// Requests asynchronous thumbnail decoding (with disk cache) for any visible items not yet
    /// loaded. Runs at most 2 concurrent worker threads and spawns nothing when already cached.
    pub fn request_thumbs(&mut self, paths: Vec<WallpaperItem>, max_w: u32, max_h: u32) {
        let mut batch = Vec::new();
        for item in paths {
            if item.missing || item.cloud_only {
                continue;
            }
            if self.thumbs.contains_key(&item.key) || self.pending_thumbs.contains(&item.key) {
                continue;
            }
            self.pending_thumbs.insert(item.key.clone());
            batch.push(item);
            if batch.len() >= 16 {
                break;
            }
        }
        if batch.is_empty() {
            return;
        }
        if self.active_thumb_workers.load(Ordering::Acquire) >= 2 {
            for item in batch {
                self.pending_thumbs.remove(&item.key);
            }
            return;
        }
        self.active_thumb_workers.fetch_add(1, Ordering::AcqRel);
        let workers = Arc::clone(&self.active_thumb_workers);
        let events = Arc::clone(&self.events);
        let cache_dir = self.cache_dir.clone();
        let window = self.hwnd.0 as isize;
        let started = std::thread::Builder::new()
            .name("isle-wallpaper-thumbs".into())
            .spawn(move || {
                let _reset = OnPanic(|| {
                    workers.fetch_sub(1, Ordering::Release);
                });
                let _ = std::fs::create_dir_all(&cache_dir);
                with_sta(|| {
                    let factory: Option<IWICImagingFactory> = unsafe {
                        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()
                    };
                    for item in batch {
                        let thumb = decode_or_load_cached(
                            factory.as_ref(),
                            &item,
                            max_w,
                            max_h,
                            &cache_dir,
                        );
                        if let Ok(mut q) = events.lock() {
                            q.push(Event::ThumbLoaded {
                                key: item.key,
                                thumb,
                            });
                        }
                    }
                });
                workers.fetch_sub(1, Ordering::Release);
                post_message(window);
            });
        if started.is_err() {
            self.active_thumb_workers.fetch_sub(1, Ordering::Release);
        }
    }

    /// Explicitly downloads (hydrates) a single user-selected cloud-only wallpaper file.
    /// Never silently hydrates collections.
    pub fn download_single(&mut self, item: WallpaperItem) {
        if !item.cloud_only || item.missing {
            return;
        }
        let key_for_fail = item.key.clone();
        if !self.hydrating.insert(key_for_fail.clone()) {
            return;
        }
        self.hydrate_error = None;
        let events = Arc::clone(&self.events);
        let window = self.hwnd.0 as isize;
        let started = std::thread::Builder::new()
            .name("isle-wallpaper-download".into())
            .spawn(move || {
                let result = (|| -> Result<(bool, Option<u32>, Option<u32>), String> {
                    use std::io::Read;
                    let mut file = std::fs::File::open(&item.path)
                        .map_err(|e| format!("Could not download file: {e}"))?;
                    let mut buf = [0u8; 64 * 1024];
                    loop {
                        match file.read(&mut buf) {
                            Ok(0) => break,
                            Ok(_) => {}
                            Err(e) => return Err(format!("Download interrupted: {e}")),
                        }
                    }
                    drop(file);
                    let still_cloud = is_cloud_only(&item.path);
                    let dims = if still_cloud {
                        None
                    } else {
                        probe_dimensions(&item.path)
                    };
                    Ok((still_cloud, dims.map(|d| d.0), dims.map(|d| d.1)))
                })();
                let event = match result {
                    Ok((cloud_only, width, height)) => Event::Hydrated {
                        key: item.key,
                        cloud_only,
                        width,
                        height,
                        error: None,
                    },
                    Err(err) => Event::Hydrated {
                        key: item.key,
                        cloud_only: true,
                        width: None,
                        height: None,
                        error: Some(err),
                    },
                };
                if let Ok(mut q) = events.lock() {
                    q.push(event);
                }
                post_message(window);
            });
        if started.is_err() {
            self.hydrating.remove(&key_for_fail);
        }
    }

    /// Requests fast WIC header dimension probing for the given item if unknown.
    #[allow(dead_code)]
    pub fn probe_item_dimensions(&self, item: WallpaperItem) {
        if item.width.is_some() || item.missing || item.cloud_only {
            return;
        }
        let events = Arc::clone(&self.events);
        let window = self.hwnd.0 as isize;
        let _ = std::thread::Builder::new()
            .name("isle-wallpaper-dim".into())
            .spawn(move || {
                if let Some((width, height)) = probe_dimensions(&item.path) {
                    if let Ok(mut q) = events.lock() {
                        q.push(Event::DimensionsLoaded {
                            key: item.key,
                            width,
                            height,
                        });
                    }
                    post_message(window);
                }
            });
    }

    /// Applies `path` asynchronously to `monitor_id` (`None` = all displays) with `fit`.
    pub fn apply_async(&self, path: PathBuf, monitor_id: Option<String>, fit: WallpaperFit) {
        if self.busy_apply.swap(true, Ordering::AcqRel) {
            return;
        }
        let busy = Arc::clone(&self.busy_apply);
        let events = Arc::clone(&self.events);
        let stage_dir = self.stage_dir.clone();
        let window = self.hwnd.0 as isize;
        let started = std::thread::Builder::new()
            .name("isle-wallpaper-apply".into())
            .spawn(move || {
                let _reset = OnPanic(|| busy.store(false, Ordering::Release));
                let (outcome, staged) = match apply_with_stage_pair(
                    &path,
                    monitor_id.as_deref(),
                    fit,
                    Some(&stage_dir),
                ) {
                    Ok((origin, st)) => (Outcome::Applied(origin), Some(st)),
                    Err(err) => (Outcome::Failed(err), None),
                };
                if let Ok(mut q) = events.lock() {
                    q.push(Event::Applied { outcome, staged });
                }
                busy.store(false, Ordering::Release);
                post_message(window);
            });
        if started.is_err() {
            self.busy_apply.store(false, Ordering::Release);
        }
    }

    /// Legacy one-shot picker retained for direct CLI/action compatibility.
    #[allow(dead_code)]
    pub fn pick_and_apply(&self, configured_dir: String) {
        if self.busy_apply.swap(true, Ordering::AcqRel) {
            return;
        }
        let busy = Arc::clone(&self.busy_apply);
        let events = Arc::clone(&self.events);
        let fit = self.library.fit;
        let window = self.hwnd.0 as isize;
        let started = std::thread::Builder::new()
            .name("isle-wallpaper".into())
            .spawn(move || {
                let _reset = OnPanic(|| busy.store(false, Ordering::Release));
                let outcome = match pick_image(&configured_dir) {
                    Ok(Some(path)) => match apply_with_options(&path, None, fit) {
                        Ok(applied) => Outcome::Applied(applied),
                        Err(err) => Outcome::Failed(err),
                    },
                    Ok(None) => Outcome::Cancelled,
                    Err(err) => Outcome::Failed(err),
                };
                if let Ok(mut q) = events.lock() {
                    q.push(Event::Applied {
                        outcome,
                        staged: None,
                    });
                }
                busy.store(false, Ordering::Release);
                post_message(window);
            });
        if started.is_err() {
            self.busy_apply.store(false, Ordering::Release);
        }
    }

    pub fn add_imported(&mut self, paths: &[PathBuf]) -> bool {
        let added = self.library.add_imported(paths);
        if added > 0 {
            self.save_library();
            for path in paths {
                if !wallpaper::is_supported_image(path) {
                    continue;
                }
                let key = wallpaper::normalize_key(path);
                if !self.items.iter().any(|i| i.key == key) {
                    self.items.insert(
                        0,
                        WallpaperItem::from_path(path.clone(), is_cloud_only(path)),
                    );
                }
            }
            true
        } else {
            false
        }
    }

    pub fn toggle_favourite(&mut self, path: &Path) -> bool {
        let now_fav = self.library.toggle_favourite(path);
        self.save_library();
        now_fav
    }

    pub fn add_folder(&mut self, folder: &Path) -> bool {
        let added = self.library.add_folder(folder);
        if added {
            self.save_library();
        }
        added
    }

    pub fn remove_folder(&mut self, folder: &str) -> bool {
        let removed = self.library.remove_folder(folder);
        if removed {
            self.save_library();
        }
        removed
    }

    pub fn set_fit(&mut self, fit: WallpaperFit) {
        if self.library.fit != fit {
            self.library.fit = fit;
            self.save_library();
        }
    }

    pub fn set_view_mode(&mut self, mode: wallpaper::ViewMode) {
        if self.library.view_mode != mode {
            self.library.view_mode = mode;
            self.save_library();
        }
    }

    /// Returns items for the expanded notch quick switcher (`recent` or `favourites`).
    pub fn quick_items(&self, show_favourites: bool, favourites_tab: bool) -> Vec<WallpaperItem> {
        let filter = if show_favourites && favourites_tab {
            wallpaper::LibraryFilter::Favourites
        } else {
            wallpaper::LibraryFilter::Recent
        };
        let mut out: Vec<WallpaperItem> =
            wallpaper::filter_items(&self.items, &self.library, &filter, "")
                .into_iter()
                .filter_map(|idx| self.items.get(idx).cloned())
                .collect();
        // If recents are empty, surface all discovered wallpapers so scrolling reveals the full collection.
        if out.is_empty() && !favourites_tab {
            out = self.items.clone();
        }
        out
    }

    pub fn current_item(&self) -> Option<WallpaperItem> {
        let raw_path = self.current_path.as_ref()?;
        let path = self.resolve_origin(raw_path);
        let key = wallpaper::normalize_key(&path);
        self.items
            .iter()
            .find(|i| i.key == key)
            .cloned()
            .or_else(|| Some(WallpaperItem::from_path(path, is_cloud_only(raw_path))))
    }

    fn resolve_origin(&self, path: &Path) -> PathBuf {
        let key = wallpaper::normalize_key(path);
        if let Some(orig) = self.staged_origins.get(&key) {
            return orig.clone();
        }
        // If `path` is one of our staged files from a previous session, match it via `cache_key`.
        if path.parent() == Some(self.stage_dir.as_path())
            && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            && let Some(found) = self.items.iter().find(|item| item.cache_key() == stem)
        {
            return found.path.clone();
        }
        path.to_path_buf()
    }

    pub fn remember_staged(&mut self, source: &Path, staged: &Path) {
        if source != staged {
            self.staged_origins
                .insert(wallpaper::normalize_key(staged), source.to_path_buf());
        }
    }
}

fn post_message(window: isize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(window as *mut _)), MESSAGE, WPARAM(0), LPARAM(0));
    }
}

/// Ensures COM is initialized in STA mode for the duration of `work` and always released cleanly.
fn with_sta<T>(work: impl FnOnce() -> T) -> T {
    let initialized =
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok() };
    let out = work();
    if initialized {
        unsafe { CoUninitialize() };
    }
    out
}

/// Queries raw Win32 file attributes without opening the file or following reparse points.
///
/// Rust's `std::fs::metadata` and `std::fs::symlink_metadata` both mask off
/// `FILE_ATTRIBUTE_REPARSE_POINT` on OneDrive Files On-Demand placeholders and hydrated cloud
/// files; `GetFileAttributesW` preserves the exact attributes without triggering hydration.
fn file_attributes(path: &Path) -> Option<u32> {
    let attrs = unsafe { GetFileAttributesW(&HSTRING::from(path.as_os_str())) };
    (attrs != INVALID_FILE_ATTRIBUTES).then_some(attrs)
}

/// Returns `true` for OneDrive/cloud placeholder files that should not be eagerly downloaded.
pub fn is_cloud_only(path: &Path) -> bool {
    file_attributes(path).is_some_and(|attrs| {
        attrs
            & (FILE_ATTRIBUTE_OFFLINE
                | FILE_ATTRIBUTE_RECALL_ON_OPEN
                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
            != 0
    })
}

/// Enumerates real display targets via `IDesktopWallpaper`.
pub fn list_displays() -> Vec<DisplayTarget> {
    let mut targets = vec![DisplayTarget {
        id: None,
        label: "All displays".into(),
    }];
    let found: Vec<DisplayTarget> = with_sta(|| unsafe {
        let Ok(desktop) =
            CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_INPROC_SERVER)
        else {
            return Vec::new();
        };
        let Ok(count) = desktop.GetMonitorDevicePathCount() else {
            return Vec::new();
        };
        let mut list = Vec::new();
        for idx in 0..count {
            let Ok(ptr) = desktop.GetMonitorDevicePathAt(idx) else {
                continue;
            };
            let id = ptr.to_string().ok();
            CoTaskMemFree(Some(ptr.0.cast()));
            let Some(id) = id.filter(|s| !s.is_empty()) else {
                continue;
            };
            let rect_text = desktop
                .GetMonitorRECT(&HSTRING::from(&id))
                .ok()
                .map(|r| format!(" ({}\u{00d7}{})", r.right - r.left, r.bottom - r.top))
                .unwrap_or_default();
            list.push(DisplayTarget {
                id: Some(id),
                label: format!("Display {}{rect_text}", idx + 1),
            });
        }
        list
    });
    targets.extend(found);
    targets
}

/// Reads an image's pixel dimensions via WIC header inspection without decoding full bitmaps.
pub fn probe_dimensions(path: &Path) -> Option<(u32, u32)> {
    with_sta(|| unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let decoder = factory
            .CreateDecoderFromFilename(
                &HSTRING::from(path.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).ok()?;
        (w > 0 && h > 0).then_some((w, h))
    })
}

fn decode_or_load_cached(
    factory: Option<&IWICImagingFactory>,
    item: &WallpaperItem,
    max_w: u32,
    max_h: u32,
    cache_dir: &Path,
) -> Option<ThumbPixels> {
    let cache_file = cache_dir.join(format!("{}.raw", item.cache_key()));
    if let Some(cached) = read_thumb_cache(&cache_file) {
        return Some(cached);
    }
    let factory = factory?;
    let thumb = decode_thumbnail(factory, &item.path, max_w, max_h)?;
    write_thumb_cache(&cache_file, &thumb);
    Some(thumb)
}

fn read_thumb_cache(path: &Path) -> Option<ThumbPixels> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 20 || &bytes[0..4] != CACHE_MAGIC {
        return None;
    }
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    let width = u32_at(4)?;
    let height = u32_at(8)?;
    let orig_width = u32_at(12)?;
    let orig_height = u32_at(16)?;
    let expected = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if bytes.len() != 20 + expected || width == 0 || height == 0 {
        return None;
    }
    Some(ThumbPixels {
        width,
        height,
        orig_width,
        orig_height,
        data: bytes[20..].to_vec(),
    })
}

fn write_thumb_cache(path: &Path, thumb: &ThumbPixels) {
    let mut buf = Vec::with_capacity(20 + thumb.data.len());
    buf.extend_from_slice(CACHE_MAGIC);
    buf.extend_from_slice(&thumb.width.to_le_bytes());
    buf.extend_from_slice(&thumb.height.to_le_bytes());
    buf.extend_from_slice(&thumb.orig_width.to_le_bytes());
    buf.extend_from_slice(&thumb.orig_height.to_le_bytes());
    buf.extend_from_slice(&thumb.data);
    let _ = std::fs::write(path, buf);
}

fn decode_thumbnail(
    factory: &IWICImagingFactory,
    path: &Path,
    max_w: u32,
    max_h: u32,
) -> Option<ThumbPixels> {
    unsafe {
        let decoder = factory
            .CreateDecoderFromFilename(
                &HSTRING::from(path.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut orig_w = 0u32;
        let mut orig_h = 0u32;
        frame.GetSize(&mut orig_w, &mut orig_h).ok()?;
        if orig_w == 0 || orig_h == 0 {
            return None;
        }
        let scale = (f64::from(max_w) / f64::from(orig_w))
            .min(f64::from(max_h) / f64::from(orig_h))
            .min(1.0);
        let tw = (f64::from(orig_w) * scale).round().max(1.0) as u32;
        let th = (f64::from(orig_h) * scale).round().max(1.0) as u32;

        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&frame, tw, th, WICBitmapInterpolationModeHighQualityCubic)
            .ok()?;
        let source: IWICBitmapSource = scaler.cast().ok()?;
        let converter = factory.CreateFormatConverter().ok()?;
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
        let stride = tw * 4;
        let mut data = vec![0u8; (stride * th) as usize];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut data)
            .ok()?;
        Some(ThumbPixels {
            width: tw,
            height: th,
            orig_width: orig_w,
            orig_height: orig_h,
            data,
        })
    }
}

/// Opens a native folder picker for adding wallpaper folders.
pub fn pick_folder(owner: Option<HWND>, configured_dir: &str) -> Option<PathBuf> {
    with_sta(|| unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR)
            .ok()?;
        let _ = dialog.SetTitle(w!("Choose wallpaper folder"));
        if let Some(dir) = wallpaper::initial_dir(configured_dir)
            && let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from(dir.as_os_str()),
                None,
            )
        {
            let _ = dialog.SetFolder(&folder);
        }
        match dialog.Show(owner) {
            Ok(()) => {
                let item = dialog.GetResult().ok()?;
                shell_item_path(&item)
            }
            Err(_) => None,
        }
    })
}

/// Opens a native multi-select image picker for importing wallpapers into the gallery.
pub fn pick_images(owner: Option<HWND>, configured_dir: &str) -> Vec<PathBuf> {
    with_sta(|| unsafe {
        let Ok(dialog) =
            CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
        else {
            return Vec::new();
        };
        let options = dialog.GetOptions().unwrap_or_default();
        let _ = dialog.SetOptions(
            options
                | FOS_FILEMUSTEXIST
                | FOS_PATHMUSTEXIST
                | FOS_FORCEFILESYSTEM
                | FOS_ALLOWMULTISELECT
                | FOS_NOCHANGEDIR,
        );
        let _ = dialog.SetTitle(w!("Import wallpapers"));
        let _ = dialog.SetOkButtonLabel(w!("Import"));
        let filter_name = HSTRING::from("Images");
        let filter_spec = HSTRING::from(wallpaper::FILTER_PATTERN);
        let filters = [COMDLG_FILTERSPEC {
            pszName: PCWSTR(filter_name.as_ptr()),
            pszSpec: PCWSTR(filter_spec.as_ptr()),
        }];
        let _ = dialog.SetFileTypes(&filters);
        let _ = dialog.SetFileTypeIndex(1);
        if let Some(dir) = wallpaper::initial_dir(configured_dir)
            && let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from(dir.as_os_str()),
                None,
            )
        {
            let _ = dialog.SetFolder(&folder);
        }
        if dialog.Show(owner).is_err() {
            return Vec::new();
        }
        let Ok(results) = dialog.GetResults() else {
            return Vec::new();
        };
        let count = results.GetCount().unwrap_or(0);
        let mut paths = Vec::new();
        for idx in 0..count {
            if let Ok(item) = results.GetItemAt(idx)
                && let Some(path) = shell_item_path(&item)
            {
                paths.push(path);
            }
        }
        paths
    })
}

/// Opens a native single-image file picker starting in `configured_dir` when it exists.
fn pick_image(configured_dir: &str) -> Result<Option<PathBuf>, String> {
    with_sta(|| unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("Could not open Windows file picker: {}", e.message().trim()))?;
        let options = dialog.GetOptions().unwrap_or_default();
        dialog
            .SetOptions(
                options
                    | FOS_FILEMUSTEXIST
                    | FOS_PATHMUSTEXIST
                    | FOS_FORCEFILESYSTEM
                    | FOS_NOCHANGEDIR,
            )
            .map_err(|e| format!("Could not configure file picker: {}", e.message().trim()))?;
        let _ = dialog.SetTitle(w!("Choose wallpaper"));
        let _ = dialog.SetOkButtonLabel(w!("Set wallpaper"));
        let filter_name = HSTRING::from("Images");
        let filter_spec = HSTRING::from(wallpaper::FILTER_PATTERN);
        let filters = [COMDLG_FILTERSPEC {
            pszName: PCWSTR(filter_name.as_ptr()),
            pszSpec: PCWSTR(filter_spec.as_ptr()),
        }];
        let _ = dialog.SetFileTypes(&filters);
        let _ = dialog.SetFileTypeIndex(1);
        if let Some(dir) = wallpaper::initial_dir(configured_dir)
            && let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from(dir.as_os_str()),
                None,
            )
        {
            let _ = dialog.SetFolder(&folder);
        }
        match dialog.Show(None) {
            Ok(()) => {
                let item = dialog
                    .GetResult()
                    .map_err(|e| format!("Could not read selected file: {}", e.message().trim()))?;
                Ok(shell_item_path(&item))
            }
            Err(err) if err.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
            Err(err) => Err(format!(
                "Could not show wallpaper picker: {}",
                err.message().trim()
            )),
        }
    })
}

/// Validates and applies `path` as the desktop wallpaper on `monitor_id` (`None` = all displays)
/// with the selected `WallpaperFit`, falling back to `SystemParametersInfoW` if COM fails.
pub fn apply_with_options(
    path: &Path,
    monitor_id: Option<&str>,
    fit: WallpaperFit,
) -> Result<PathBuf, String> {
    apply_with_stage_pair(path, monitor_id, fit, None).map(|(origin, _)| origin)
}

/// Applies `path`, returning `(origin_path, applied_path)`. Materializes a clean local copy in
/// `stage_dir` when `path` is a hydrated reparse point (such as a OneDrive-synced file).
///
/// Windows 11 Task View invokes `IShellItemImageFactory::GetImage(SIIGBF_THUMBNAILONLY)` on the
/// path stored in `VirtualDesktops\Desktops\{GUID}\Wallpaper`; OneDrive reparse-point files fail
/// with `WTS_E_FAILEDEXTRACTION` (`0x8004B200`) and fall back to the generic Microsoft Photos icon.
/// Passing a regular non-reparse local copy fixes Task View previews using only documented APIs.
pub fn apply_with_stage_pair(
    path: &Path,
    monitor_id: Option<&str>,
    fit: WallpaperFit,
    stage_dir: Option<&Path>,
) -> Result<(PathBuf, PathBuf), String> {
    let valid = wallpaper::validate_image(path)?;
    if is_cloud_only(&valid) {
        return Err("This wallpaper is cloud-only. Download it before applying.".into());
    }
    let apply_path = match stage_dir {
        Some(dir) if needs_local_stage(&valid) => stage_local_copy(&valid, dir)?,
        _ => valid.clone(),
    };
    let wide = HSTRING::from(apply_path.as_os_str());
    let monitor_wide = monitor_id.map(HSTRING::from);
    let pos = match fit {
        WallpaperFit::Fill => DWPOS_FILL,
        WallpaperFit::Fit => DWPOS_FIT,
        WallpaperFit::Stretch => DWPOS_STRETCH,
        WallpaperFit::Tile => DWPOS_TILE,
        WallpaperFit::Center => DWPOS_CENTER,
        WallpaperFit::Span => DWPOS_SPAN,
    };
    let com_result = with_sta(|| unsafe {
        let desktop: IDesktopWallpaper =
            CoCreateInstance(&DesktopWallpaper, None, CLSCTX_INPROC_SERVER)?;
        let _ = desktop.SetPosition(pos);
        let target = monitor_wide
            .as_ref()
            .map_or(PCWSTR::null(), |m| PCWSTR(m.as_ptr()));
        desktop.SetWallpaper(target, &wide)
    });
    if com_result.is_ok() {
        return Ok((valid, apply_path));
    }
    if monitor_id.is_some() {
        return Err("Windows could not set the wallpaper on that display".into());
    }
    let mut nul_terminated: Vec<u16> = apply_path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let spi = unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(nul_terminated.as_mut_ptr().cast()),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    match spi {
        Ok(()) => Ok((valid, apply_path)),
        Err(err) => Err(format!(
            "Windows could not set the wallpaper: {}",
            err.message().trim()
        )),
    }
}

/// Returns `true` when Windows Shell cannot extract a thumbnail directly from `path`
/// (`IShellItemImageFactory::GetImage(SIIGBF_THUMBNAILONLY)` fails — e.g. `WTS_E_FAILEDEXTRACTION`
/// on OneDrive Files On-Demand reparse-point files, even when hydrated locally).
///
/// Using the exact Shell thumbnail API avoids `ntdll` placeholder-compatibility overrides and
/// naturally skips staging for regular local files whose Task View previews already work.
fn needs_local_stage(path: &Path) -> bool {
    with_sta(|| unsafe {
        let Ok(factory) = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(
            &HSTRING::from(path.as_os_str()),
            None,
        ) else {
            return true;
        };
        match factory.GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_THUMBNAILONLY) {
            Ok(hbmp) => {
                let _ = DeleteObject(hbmp.into());
                false
            }
            Err(_) => true,
        }
    })
}

/// Copies a hydrated reparse-point image verbatim (preserving extension and original bytes) into
/// a regular non-reparse local file under `stage_dir`, atomically, with bounded retention.
fn stage_local_copy(source: &Path, stage_dir: &Path) -> Result<PathBuf, String> {
    let item = WallpaperItem::from_path(source.to_path_buf(), false);
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_else(|| "jpg".into());
    let dest = stage_dir.join(format!("{}.{ext}", item.cache_key()));
    if std::fs::metadata(&dest).is_ok_and(|m| m.is_file() && m.len() == item.file_size) {
        return Ok(dest);
    }
    std::fs::create_dir_all(stage_dir)
        .map_err(|e| format!("Could not prepare local wallpaper folder: {e}"))?;
    let tmp = stage_dir.join(format!("{}.{ext}.tmp", item.cache_key()));
    std::fs::copy(source, &tmp)
        .map_err(|e| format!("Could not prepare local wallpaper copy: {e}"))?;
    if let Err(err) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Could not save local wallpaper copy: {err}"));
    }
    prune_staged(stage_dir, &dest);
    Ok(dest)
}

fn prune_staged(stage_dir: &Path, keep: &Path) {
    let mut protected = active_staged_keys(stage_dir);
    protected.insert(wallpaper::normalize_key(keep));
    prune_staged_with_protected(stage_dir, &protected);
}

fn prune_staged_with_protected(stage_dir: &Path, protected_keys: &HashSet<String>) {
    let Ok(entries) = std::fs::read_dir(stage_dir) else {
        return;
    };
    let mut candidates: Vec<(PathBuf, std::time::SystemTime)> = Vec::new();
    let mut protected_count = 0usize;
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        if protected_keys.contains(&wallpaper::normalize_key(&p)) {
            protected_count += 1;
            continue;
        }
        if let Ok(modified) = entry.metadata().and_then(|m| m.modified()) {
            candidates.push((p, modified));
        }
    }
    let total = protected_count + candidates.len();
    if total <= MAX_STAGED_FILES {
        return;
    }
    candidates.sort_by_key(|(_, m)| *m);
    let remove_count = total.saturating_sub(MAX_STAGED_FILES).min(candidates.len());
    for (path, _) in candidates.into_iter().take(remove_count) {
        let _ = std::fs::remove_file(path);
    }
}

/// Collects normalized path keys of staged wallpapers currently assigned to any connected monitor
/// (via `IDesktopWallpaper`) or any Windows virtual desktop (read-only registry inspection) so
/// bounded cache pruning never removes an active or inactive desktop's wallpaper.
fn active_staged_keys(stage_dir: &Path) -> HashSet<String> {
    let mut keys = HashSet::new();
    let stage_key = wallpaper::normalize_key(stage_dir);
    let mut record = |raw: PathBuf| {
        if raw
            .parent()
            .is_some_and(|p| wallpaper::normalize_key(p) == stage_key)
        {
            keys.insert(wallpaper::normalize_key(&raw));
        }
    };
    // 1. All connected monitors (and default wallpaper) via documented IDesktopWallpaper COM API.
    with_sta(|| unsafe {
        let Ok(desktop) =
            CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_INPROC_SERVER)
        else {
            return;
        };
        if let Ok(ptr) = desktop.GetWallpaper(PCWSTR::null()) {
            if let Ok(text) = ptr.to_string()
                && !text.is_empty()
            {
                record(PathBuf::from(text));
            }
            CoTaskMemFree(Some(ptr.0.cast()));
        }
        let count = desktop.GetMonitorDevicePathCount().unwrap_or(0);
        for idx in 0..count {
            let Ok(mptr) = desktop.GetMonitorDevicePathAt(idx) else {
                continue;
            };
            let monitor = mptr.to_string().ok();
            CoTaskMemFree(Some(mptr.0.cast()));
            if let Some(m) = monitor.filter(|s| !s.is_empty())
                && let Ok(wptr) = desktop.GetWallpaper(&HSTRING::from(m))
            {
                if let Ok(text) = wptr.to_string()
                    && !text.is_empty()
                {
                    record(PathBuf::from(text));
                }
                CoTaskMemFree(Some(wptr.0.cast()));
            }
        }
    });
    // 2. Read-only check of Windows virtual desktop wallpaper assignments so inactive desktops
    //    keep their staged files even after 16+ wallpaper changes.
    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops\Desktops"),
            None,
            KEY_READ,
            &mut root,
        )
        .is_ok()
        {
            let mut idx = 0u32;
            loop {
                let mut name = [0u16; 128];
                let mut name_len = name.len() as u32;
                let res = RegEnumKeyExW(
                    root,
                    idx,
                    Some(windows::core::PWSTR(name.as_mut_ptr())),
                    &mut name_len,
                    None,
                    None,
                    None,
                    None,
                );
                if res.is_err() {
                    break;
                }
                idx += 1;
                let sub_name = String::from_utf16_lossy(&name[..name_len as usize]);
                let mut sub = HKEY::default();
                if RegOpenKeyExW(root, &HSTRING::from(sub_name), None, KEY_READ, &mut sub).is_ok() {
                    let mut ty = windows::Win32::System::Registry::REG_VALUE_TYPE::default();
                    let mut bytes = 0u32;
                    if RegQueryValueExW(
                        sub,
                        w!("Wallpaper"),
                        None,
                        Some(&mut ty),
                        None,
                        Some(&mut bytes),
                    )
                    .is_ok()
                        && ty == REG_SZ
                        && bytes >= 2
                    {
                        let mut buf = vec![0u16; (bytes as usize / 2) + 1];
                        let mut actual = (buf.len() * 2) as u32;
                        if RegQueryValueExW(
                            sub,
                            w!("Wallpaper"),
                            None,
                            Some(&mut ty),
                            Some(buf.as_mut_ptr().cast()),
                            Some(&mut actual),
                        )
                        .is_ok()
                        {
                            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                            let text = String::from_utf16_lossy(&buf[..len]);
                            if !text.is_empty() {
                                record(PathBuf::from(text));
                            }
                        }
                    }
                    let _ = RegCloseKey(sub);
                }
            }
            let _ = RegCloseKey(root);
        }
    }
    keys
}

/// Validates and applies `path` as the desktop wallpaper on all monitors.
#[allow(dead_code)]
pub fn apply(path: &Path) -> Result<PathBuf, String> {
    apply_with_options(path, None, WallpaperFit::Fill)
}

/// Reads the current desktop wallpaper path via `IDesktopWallpaper`.
pub fn current() -> Option<PathBuf> {
    with_sta(|| unsafe {
        let desktop: IDesktopWallpaper =
            CoCreateInstance(&DesktopWallpaper, None, CLSCTX_INPROC_SERVER).ok()?;
        let path = desktop.GetWallpaper(PCWSTR::null()).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text.filter(|text| !text.is_empty()).map(PathBuf::from)
    })
}

/// Extracts a filesystem path from a Shell item, releasing its COM string buffer.
unsafe fn shell_item_path(item: &IShellItem) -> Option<PathBuf> {
    let ptr = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH).ok()? };
    let text = unsafe { ptr.to_string().ok() };
    unsafe { CoTaskMemFree(Some(ptr.0.cast())) };
    text.filter(|s| !s.is_empty()).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_local_copy_preserves_bytes_extension_and_reuses_cached_copy() {
        let base = std::env::temp_dir().join(format!("isle-wall-stage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let src = base.join("sample.png");
        let payload = b"\x89PNG\r\n\x1a\nfake-image-payload-bytes";
        std::fs::write(&src, payload).unwrap();
        let stage_dir = base.join("staged");

        let first = stage_local_copy(&src, &stage_dir).unwrap();
        assert_eq!(first.extension().and_then(|e| e.to_str()), Some("png"));
        assert_eq!(std::fs::read(&first).unwrap(), payload);

        let second = stage_local_copy(&src, &stage_dir).unwrap();
        assert_eq!(first, second);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn prune_staged_never_evicts_protected_active_wallpapers() {
        let base = std::env::temp_dir().join(format!("isle-wall-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let protected_file = base.join("00_assigned_to_desktop2.png");
        std::fs::write(&protected_file, b"old-but-active").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));

        let mut extra = Vec::new();
        for i in 1..=(MAX_STAGED_FILES + 3) {
            let p = base.join(format!("{i:02}_temp.png"));
            std::fs::write(&p, b"temp").unwrap();
            extra.push(p);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        let mut protected = HashSet::new();
        protected.insert(wallpaper::normalize_key(&protected_file));
        prune_staged_with_protected(&base, &protected);

        assert!(
            protected_file.exists(),
            "protected desktop wallpaper must never be pruned"
        );
        let remaining = std::fs::read_dir(&base).unwrap().count();
        assert_eq!(remaining, MAX_STAGED_FILES);

        let _ = std::fs::remove_dir_all(&base);
    }
}
