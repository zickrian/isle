// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

/// Supported wallpaper image file extensions (lowercase, without leading dot).
pub const SUPPORTED_EXTENSIONS: [&str; 10] = [
    "png", "jpg", "jpeg", "bmp", "dib", "gif", "tif", "tiff", "webp", "avif",
];

/// Display filter pattern for Windows' native file open dialog.
pub const FILTER_PATTERN: &str = "*.png;*.jpg;*.jpeg;*.bmp;*.dib;*.gif;*.tif;*.tiff;*.webp;*.avif";

/// Maximum number of recently used wallpapers kept in `wallpapers.json`.
pub const MAX_RECENT: usize = 24;
/// Maximum number of wallpaper images scanned per pass to keep memory bounded.
pub const MAX_LIBRARY_ITEMS: usize = 2000;
/// Current schema version for `wallpapers.json`.
pub const LIBRARY_VERSION: u32 = 1;

/// Windows desktop wallpaper fit position (`IDesktopWallpaper::SetPosition`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallpaperFit {
    #[default]
    Fill,
    Fit,
    Stretch,
    Tile,
    Center,
    Span,
}

impl WallpaperFit {
    pub const ALL: [WallpaperFit; 6] = [
        Self::Fill,
        Self::Fit,
        Self::Stretch,
        Self::Tile,
        Self::Center,
        Self::Span,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fill => "Fill",
            Self::Fit => "Fit",
            Self::Stretch => "Stretch",
            Self::Tile => "Tile",
            Self::Center => "Center",
            Self::Span => "Span",
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn parse_lossy(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "fit" => Self::Fit,
            "stretch" => Self::Stretch,
            "tile" => Self::Tile,
            "center" | "centre" => Self::Center,
            "span" => Self::Span,
            _ => Self::Fill,
        }
    }

    #[allow(dead_code)]
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&f| f == self).unwrap_or(0)
    }
}

/// Active view mode inside the Wallpaper Gallery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewMode {
    #[default]
    Grid,
    List,
}

/// Active sidebar filter inside the Wallpaper Gallery.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LibraryFilter {
    #[default]
    All,
    Favourites,
    Recent,
    Folder(String),
}

/// Metadata for a single discovered or imported wallpaper image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallpaperItem {
    pub path: PathBuf,
    pub key: String,
    pub name: String,
    pub folder: String,
    pub file_size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub modified_secs: u64,
    pub cloud_only: bool,
    pub missing: bool,
}

impl WallpaperItem {
    pub fn from_path(path: PathBuf, cloud_only: bool) -> Self {
        let key = normalize_key(&path);
        let name = display_name(&path);
        let folder = path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (file_size, modified_secs, missing) = match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => {
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                (meta.len(), modified, false)
            }
            _ => (0, 0, true),
        };
        Self {
            path,
            key,
            name,
            folder,
            file_size,
            width: None,
            height: None,
            modified_secs,
            cloud_only,
            missing,
        }
    }

    pub fn resolution_text(&self) -> Option<String> {
        match (self.width, self.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => Some(format!("{w} \u{00d7} {h}")),
            _ => None,
        }
    }

    pub fn detail_line(&self) -> String {
        if self.missing {
            return "File not found".into();
        }
        if self.cloud_only {
            return format!("Cloud-only \u{00b7} {}", format_file_size(self.file_size));
        }
        match self.resolution_text() {
            Some(res) if self.file_size > 0 => {
                format!("{res} \u{00b7} {}", format_file_size(self.file_size))
            }
            Some(res) => res,
            None if self.file_size > 0 => format_file_size(self.file_size),
            None => "Image".into(),
        }
    }

    pub fn cache_key(&self) -> String {
        cache_key(&self.key, self.file_size, self.modified_secs)
    }
}

/// Persisted user wallpaper library state (`%APPDATA%\Isle\wallpapers.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperLibrary {
    pub version: u32,
    pub folders: Vec<String>,
    pub favourites: Vec<String>,
    pub recent: Vec<String>,
    pub imported: Vec<String>,
    pub fit: WallpaperFit,
    pub view_mode: ViewMode,
}

impl Default for WallpaperLibrary {
    fn default() -> Self {
        Self {
            version: LIBRARY_VERSION,
            folders: Vec::new(),
            favourites: Vec::new(),
            recent: Vec::new(),
            imported: Vec::new(),
            fit: WallpaperFit::Fill,
            view_mode: ViewMode::Grid,
        }
    }
}

impl WallpaperLibrary {
    /// Loads `wallpapers.json`, falling back safely to defaults on missing/corrupt files.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str::<Self>(&text)
            .map(|mut lib| {
                lib.dedupe();
                lib
            })
            .unwrap_or_default()
    }

    /// Saves atomically via a temporary sibling file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    pub fn dedupe(&mut self) {
        self.folders = dedupe_paths(&self.folders);
        self.favourites = dedupe_paths(&self.favourites);
        self.recent = dedupe_paths(&self.recent);
        self.recent.truncate(MAX_RECENT);
        self.imported = dedupe_paths(&self.imported);
        self.version = LIBRARY_VERSION;
    }

    pub fn is_favourite(&self, path: &Path) -> bool {
        let key = normalize_key(path);
        self.favourites.iter().any(|p| normalize_str_key(p) == key)
    }

    pub fn toggle_favourite(&mut self, path: &Path) -> bool {
        let key = normalize_key(path);
        if let Some(pos) = self
            .favourites
            .iter()
            .position(|p| normalize_str_key(p) == key)
        {
            self.favourites.remove(pos);
            false
        } else {
            self.favourites
                .insert(0, path.to_string_lossy().into_owned());
            true
        }
    }

    pub fn record_recent(&mut self, path: &Path) {
        let key = normalize_key(path);
        self.recent.retain(|p| normalize_str_key(p) != key);
        self.recent.insert(0, path.to_string_lossy().into_owned());
        self.recent.truncate(MAX_RECENT);
    }

    pub fn add_folder(&mut self, folder: &Path) -> bool {
        let key = normalize_key(folder);
        if self.folders.iter().any(|f| normalize_str_key(f) == key) {
            return false;
        }
        self.folders.push(folder.to_string_lossy().into_owned());
        true
    }

    pub fn remove_folder(&mut self, folder: &str) -> bool {
        let key = normalize_str_key(folder);
        let before = self.folders.len();
        self.folders.retain(|f| normalize_str_key(f) != key);
        self.folders.len() != before
    }

    pub fn add_imported(&mut self, paths: &[PathBuf]) -> usize {
        let mut added = 0;
        for path in paths {
            if !is_supported_image(path) {
                continue;
            }
            let key = normalize_key(path);
            if !self.imported.iter().any(|p| normalize_str_key(p) == key) {
                self.imported.insert(0, path.to_string_lossy().into_owned());
                added += 1;
            }
        }
        added
    }

    /// Ensures the configured default directory from `settings.json` is reflected in `folders`.
    pub fn ensure_default_folder(&mut self, configured_dir: &str) {
        let trimmed = configured_dir.trim();
        if !trimmed.is_empty() {
            let path = Path::new(trimmed);
            if path.is_dir() {
                self.add_folder(path);
            }
        }
    }
}

/// What a wallpaper picker or apply operation finished with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The selected image was applied as the desktop wallpaper.
    Applied(PathBuf),
    /// The user cancelled the file dialog; nothing changed.
    Cancelled,
    /// Something failed before or during setting the wallpaper.
    Failed(String),
}

/// Normalizes a filesystem path into a case-insensitive deduplication key on Windows.
pub fn normalize_key(path: &Path) -> String {
    normalize_str_key(&path.to_string_lossy())
}

pub fn normalize_str_key(raw: &str) -> String {
    raw.trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

fn dedupe_paths(input: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(input.len());
    for item in input {
        let key = normalize_str_key(item);
        if !key.is_empty() && seen.insert(key) {
            out.push(item.trim().to_owned());
        }
    }
    out
}

/// Computes a deterministic hex key for thumbnail disk caching.
pub fn cache_key(normalized_path: &str, file_size: u64, modified_secs: u64) -> String {
    let mut hasher = DefaultHasher::new();
    normalized_path.hash(&mut hasher);
    file_size.hash(&mut hasher);
    modified_secs.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Formats bytes into a human-readable size string (e.g., `10.4 MB`).
pub fn format_file_size(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".into();
    }
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Short leaf name of a folder path for the gallery sidebar.
pub fn folder_label(folder: &str) -> String {
    let p = Path::new(folder);
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| folder.to_owned())
}

/// Discovers supported wallpaper images across `folders` plus `extra` explicit paths (current
/// wallpaper, imported items, favourites, recents), deduplicated case-insensitively.
pub fn scan_library(
    folders: &[String],
    extra: &[String],
    is_cloud: impl Fn(&Path) -> bool,
) -> Vec<WallpaperItem> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();

    let mut push_path = |path: PathBuf| {
        if items.len() >= MAX_LIBRARY_ITEMS || !is_supported_image(&path) {
            return;
        }
        let key = normalize_key(&path);
        if seen.insert(key) {
            let cloud = is_cloud(&path);
            items.push(WallpaperItem::from_path(path, cloud));
        }
    };

    for raw in extra {
        if !raw.trim().is_empty() {
            push_path(PathBuf::from(raw.trim()));
        }
    }

    for folder in folders {
        let dir = Path::new(folder.trim());
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut children: Vec<PathBuf> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                (p.is_file() && is_supported_image(&p)).then_some(p)
            })
            .collect();
        children.sort_by(|a, b| {
            a.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase()
                .cmp(
                    &b.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_ascii_lowercase(),
                )
        });
        for child in children {
            push_path(child);
        }
    }
    items
}

/// Returns indices of `items` matching `filter` and case-insensitive substring `query`.
pub fn filter_items(
    items: &[WallpaperItem],
    library: &WallpaperLibrary,
    filter: &LibraryFilter,
    query: &str,
) -> Vec<usize> {
    let q = query.trim().to_ascii_lowercase();
    let matches_query = |item: &WallpaperItem| {
        q.is_empty()
            || item.name.to_ascii_lowercase().contains(&q)
            || item.folder.to_ascii_lowercase().contains(&q)
    };
    match filter {
        LibraryFilter::All => items
            .iter()
            .enumerate()
            .filter(|(_, item)| matches_query(item))
            .map(|(i, _)| i)
            .collect(),
        LibraryFilter::Favourites => {
            let favs: HashSet<String> = library
                .favourites
                .iter()
                .map(|p| normalize_str_key(p))
                .collect();
            items
                .iter()
                .enumerate()
                .filter(|(_, item)| favs.contains(&item.key) && matches_query(item))
                .map(|(i, _)| i)
                .collect()
        }
        LibraryFilter::Recent => {
            let mut out = Vec::new();
            for rec in &library.recent {
                let key = normalize_str_key(rec);
                if let Some(idx) = items.iter().position(|item| item.key == key)
                    && matches_query(&items[idx])
                {
                    out.push(idx);
                }
            }
            out
        }
        LibraryFilter::Folder(folder) => {
            let fkey = normalize_str_key(folder);
            items
                .iter()
                .enumerate()
                .filter(|(_, item)| normalize_str_key(&item.folder) == fkey && matches_query(item))
                .map(|(i, _)| i)
                .collect()
        }
    }
}

/// Counts how many scanned items reside directly inside `folder`.
pub fn folder_count(items: &[WallpaperItem], folder: &str) -> usize {
    let fkey = normalize_str_key(folder);
    items
        .iter()
        .filter(|item| normalize_str_key(&item.folder) == fkey)
        .count()
}

/// Whether `path` has a supported image file extension (case-insensitive).
pub fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            SUPPORTED_EXTENSIONS
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

/// Validates a configured default wallpaper directory.
///
/// Empty text means "no default directory" (returns `Ok(None)`). Non-empty text must refer to an
/// existing directory; otherwise returns a concise error message.
pub fn validate_dir(dir: &str) -> Result<Option<PathBuf>, String> {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(trimmed);
    if !path.exists() {
        return Err("The configured wallpaper folder no longer exists".into());
    }
    if !path.is_dir() {
        return Err("The configured wallpaper path is not a folder".into());
    }
    Ok(Some(path))
}

/// Returns the initial directory to open in the file picker: the configured folder if it still
/// exists as a directory, otherwise `None` so Windows falls back to its own last/default folder.
pub fn initial_dir(configured: &str) -> Option<PathBuf> {
    validate_dir(configured).ok().flatten()
}

/// Validates a selected wallpaper image before passing it to Windows APIs.
pub fn validate_image(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("No image file was selected".into());
    }
    if !is_supported_image(path) {
        return Err("Choose a supported image (PNG, JPG, BMP, GIF, TIFF, WebP or AVIF)".into());
    }
    let meta = std::fs::metadata(path).map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound => "That image file could not be found".to_owned(),
        std::io::ErrorKind::PermissionDenied => "Windows denied access to that image file".into(),
        _ => format!("Could not read that image file: {err}"),
    })?;
    if !meta.is_file() {
        return Err("The selected path is not a file".into());
    }
    if meta.len() == 0 {
        return Err("The selected image file is empty".into());
    }
    Ok(path.to_path_buf())
}

/// Short display name for a wallpaper file (its filename, falling back to its full path).
pub fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Alert title and subtitle shown on the island after applying a wallpaper.
pub fn applied_words(path: &Path) -> (String, String) {
    ("Wallpaper changed".into(), display_name(path))
}

/// Subtitle for the default wallpaper directory row in Settings.
pub fn dir_subtitle(configured: &str) -> String {
    let trimmed = configured.trim();
    if trimmed.is_empty() {
        return "Not set: opens Windows\u{2019} default folder".into();
    }
    match validate_dir(trimmed) {
        Ok(Some(_)) => trimmed.to_owned(),
        Ok(None) => "Not set: opens Windows\u{2019} default folder".into(),
        Err(_) => format!("{trimmed} (folder not found)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_supported_image_extensions_case_insensitively() {
        for ext in SUPPORTED_EXTENSIONS {
            let lower = format!("wall.{ext}");
            let upper = format!("WALL.{}", ext.to_ascii_uppercase());
            assert!(is_supported_image(Path::new(&lower)), "{lower}");
            assert!(is_supported_image(Path::new(&upper)), "{upper}");
        }
        for bad in ["notes.txt", "script.ps1", "archive.zip", "noext", ""] {
            assert!(!is_supported_image(Path::new(bad)), "{bad}");
        }
    }

    #[test]
    fn validates_default_directory_gracefully() {
        assert_eq!(validate_dir(""), Ok(None));
        assert_eq!(validate_dir("   "), Ok(None));
        let dir = std::env::temp_dir().join(format!("isle-wallpaper-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(validate_dir(&dir.to_string_lossy()).is_err());
        assert_eq!(initial_dir(&dir.to_string_lossy()), None);

        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(validate_dir(&dir.to_string_lossy()), Ok(Some(dir.clone())));
        assert_eq!(initial_dir(&dir.to_string_lossy()), Some(dir.clone()));

        let file = dir.join("not-a-dir.txt");
        std::fs::write(&file, b"hi").unwrap();
        assert!(validate_dir(&file.to_string_lossy()).is_err());
        assert_eq!(initial_dir(&file.to_string_lossy()), None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validates_images_and_rejects_missing_empty_or_wrong_type() {
        let dir = std::env::temp_dir().join(format!("isle-wallpaper-img-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let missing = dir.join("missing.png");
        assert!(validate_image(&missing).is_err());

        let empty = dir.join("empty.png");
        std::fs::write(&empty, b"").unwrap();
        assert!(validate_image(&empty).is_err());

        let text = dir.join("readme.txt");
        std::fs::write(&text, b"not an image").unwrap();
        assert!(validate_image(&text).is_err());

        let valid = dir.join("sunset.jpg");
        std::fs::write(&valid, b"\xff\xd8\xff\xe0").unwrap();
        assert_eq!(validate_image(&valid), Ok(valid.clone()));
        assert_eq!(display_name(&valid), "sunset.jpg");
        assert_eq!(
            applied_words(&valid),
            ("Wallpaper changed".to_owned(), "sunset.jpg".to_owned())
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dir_subtitle_reflects_empty_valid_and_missing_paths() {
        assert!(dir_subtitle("").contains("Not set"));
        let dir = std::env::temp_dir().join(format!("isle-wallpaper-sub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(dir_subtitle(&dir.to_string_lossy()).contains("not found"));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            dir_subtitle(&dir.to_string_lossy()),
            dir.to_string_lossy().as_ref()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn library_persists_favourites_recent_and_filters_accurately() {
        let dir = std::env::temp_dir().join(format!("isle-wallpaper-lib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sub = dir.join("Landscapes");
        std::fs::create_dir_all(&sub).unwrap();
        let a = sub.join("fuji_sunset.jpg");
        let b = sub.join("night_lake.png");
        std::fs::write(&a, b"aaaa").unwrap();
        std::fs::write(&b, b"bbbb").unwrap();

        let mut lib = WallpaperLibrary::default();
        assert!(lib.add_folder(&sub));
        assert!(!lib.add_folder(&sub));
        assert!(lib.toggle_favourite(&a));
        assert!(lib.is_favourite(&a));
        lib.record_recent(&b);
        lib.record_recent(&a);
        assert_eq!(lib.recent.len(), 2);
        lib.fit = WallpaperFit::Fit;

        let json_path = dir.join("wallpapers.json");
        lib.save(&json_path).unwrap();
        let mut loaded = WallpaperLibrary::load(&json_path);
        assert_eq!(loaded, lib);

        let items = scan_library(&loaded.folders, &[], |_| false);
        assert_eq!(items.len(), 2);
        assert_eq!(folder_count(&items, &sub.to_string_lossy()), 2);
        assert_eq!(
            filter_items(&items, &loaded, &LibraryFilter::Favourites, "").len(),
            1
        );
        assert_eq!(
            filter_items(&items, &loaded, &LibraryFilter::All, "fuji").len(),
            1
        );
        assert_eq!(
            filter_items(&items, &loaded, &LibraryFilter::Recent, "")[0],
            items
                .iter()
                .position(|i| i.name == "fuji_sunset.jpg")
                .unwrap()
        );
        assert!(loaded.remove_folder(&sub.to_string_lossy()));
        assert!(!loaded.toggle_favourite(&a));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn formats_sizes_and_fit_modes() {
        assert_eq!(format_file_size(0), "0 B");
        assert_eq!(format_file_size(1536), "2 KB");
        assert_eq!(format_file_size(10 * 1024 * 1024 + 409_600), "10.4 MB");
        assert_eq!(WallpaperFit::parse_lossy("stretch"), WallpaperFit::Stretch);
        assert_eq!(WallpaperFit::parse_lossy("centre"), WallpaperFit::Center);
        assert_eq!(WallpaperFit::parse_lossy("unknown"), WallpaperFit::Fill);
        assert_eq!(folder_label(r"D:\Wallpapers\Anime"), "Anime");
    }
}
