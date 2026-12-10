// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The assistant's file tools (isled's `assistant/files.rs`, for a Windows user's folders): search by name, a
//! folder's contents, the files opened lately and the start of a small text file. Bounded in time, depth and size,
//! so none loads the computer for long; kept to the user's own folders and other drives, and never where keys,
//! passwords, sign-ins or apps' own data are. Where the folders are (Windows may have moved Documents, Desktop or
//! Pictures into OneDrive) is `Places`, filled by `win/assistant`.

use std::collections::VecDeque;
use std::fs;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use isle_assistant::request::soften;

/// A search stops after this long, this many entries or this depth, whichever comes first.
const SEARCH_TIME: Duration = Duration::from_millis(2500);
const MAX_SCANNED: usize = 150_000;
const MAX_DEPTH: usize = 8;
/// At most this many matches are kept, and the newest of them reported.
const MAX_MATCHES: usize = 200;
const MAX_REPORTED: usize = 15;
/// A folder or the recent files list this many; a text file is read up to this size, this much of it.
const MAX_LISTED: usize = 20;
const MAX_TEXT_FILE: u64 = 256 * 1024;
const MAX_TEXT_CHARS: usize = 4000;
/// Folders with many files and nothing the user looks for.
const SKIPPED: &[&str] = &[
    "node_modules",
    "target",
    "__pycache__",
    "venv",
    "site-packages",
    "$recycle.bin",
    "system volume information",
];
/// Never searched, listed, read or opened, even when asked: keys, passwords and sign-ins (the AIs' own too), and
/// AppData, where browsers keep their profiles and Windows its credentials.
const SECRET: &[&str] = &[
    "appdata",
    ".ssh",
    ".gnupg",
    ".password-store",
    ".pki",
    ".aws",
    ".azure",
    ".kube",
    ".docker",
    ".claude",
    ".codex",
    ".gemini",
    ".grok",
];
/// What Windows runs rather than opens: never opened for the AI (an app is opened by its name instead).
const PROGRAMS: &[&str] = &[
    "exe",
    "com",
    "scr",
    "pif",
    "bat",
    "cmd",
    "msi",
    "msix",
    "appx",
    "ps1",
    "psm1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "hta",
    "reg",
    "lnk",
    "url",
    "cpl",
    "jar",
    "msc",
    "dll",
    "sys",
    "inf",
    "scf",
    "application",
    "gadget",
    "ws",
    "wsc",
    "sct",
    "shb",
    "shs",
    "chm",
    "hlp",
    "appref-ms",
    "settingcontent-ms",
    "library-ms",
    "search-ms",
    "searchconnector-ms",
    "website",
    "xll",
    "msp",
    "mst",
    "appinstaller",
    "msixbundle",
    "appxbundle",
    "diagcab",
    "xbap",
    // Disk images: opening one mounts it as a drive, with whatever autoruns on it.
    "iso",
    "img",
    "vhd",
    "vhdx",
];
/// Windows' file attributes Isle goes by: hidden and Windows' own (never searched, listed or read), and a file or
/// folder OneDrive keeps only in the cloud (never read or searched into: that would download it).
const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const OFFLINE: u32 = 0x1000;
const RECALL_ON_OPEN: u32 = 0x4_0000;
const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;

/// Windows' attributes of a file or folder (none elsewhere: the tests' Linux).
#[cfg(windows)]
fn attributes(meta: &fs::Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes()
}

#[cfg(not(windows))]
fn attributes(_meta: &fs::Metadata) -> u32 {
    0
}

/// Hidden, or Windows' own (desktop.ini, NTUSER.DAT).
fn hidden(meta: &fs::Metadata) -> bool {
    hidden_by(attributes(meta))
}

fn hidden_by(attributes: u32) -> bool {
    attributes & (HIDDEN | SYSTEM) != 0
}

/// Kept only in OneDrive's cloud: reading it, or what is in it, downloads it.
fn in_cloud(meta: &fs::Metadata) -> bool {
    in_cloud_by(attributes(meta))
}

fn in_cloud_by(attributes: u32) -> bool {
    attributes & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

/// Where the user's files are.
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// %USERPROFILE%.
    pub home: PathBuf,
    /// Windows' own folders by the name the AI is told ("Documents"), wherever Windows keeps each now.
    pub known: Vec<(&'static str, PathBuf)>,
    /// The other drives (`D:\`), where files are kept too.
    pub drives: Vec<PathBuf>,
    /// Local time's distance from UTC, in seconds, for the dates.
    pub utc_offset: i64,
}

/// What sort of file a search asks for, judged by the extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Any,
    Folder,
    Image,
    Document,
    Video,
    Audio,
}

impl Kind {
    /// The AI's word for it, loosely; anything else means any file.
    pub fn parse(kind: &str) -> Self {
        match kind.to_lowercase().as_str() {
            "folder" | "directory" => Kind::Folder,
            "image" | "photo" | "picture" => Kind::Image,
            "document" | "pdf" | "doc" => Kind::Document,
            "video" => Kind::Video,
            "audio" | "music" => Kind::Audio,
            _ => Kind::Any,
        }
    }

    /// A path's kind, by its extension.
    fn of(path: &Path, is_dir: bool) -> Self {
        if is_dir {
            return Kind::Folder;
        }
        match extension(path).as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "heic" | "bmp" | "tif" | "tiff" => {
                Kind::Image
            }
            "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "xls" | "xlsx" | "ods"
            | "csv" | "ppt" | "pptx" | "odp" => Kind::Document,
            "mp4" | "mkv" | "webm" | "mov" | "avi" | "wmv" => Kind::Video,
            "mp3" | "flac" | "ogg" | "wav" | "m4a" | "opus" | "wma" => Kind::Audio,
            _ => Kind::Any,
        }
    }

    /// As written in the results.
    fn name(self) -> &'static str {
        match self {
            Kind::Any => "file",
            Kind::Folder => "folder",
            Kind::Image => "image",
            Kind::Document => "document",
            Kind::Video => "video",
            Kind::Audio => "audio",
        }
    }
}

/// One file or folder in a result list.
#[derive(Debug)]
struct Found {
    path: PathBuf,
    kind: Kind,
    size: u64,
    modified: SystemTime,
}

/// A path's extension, lowercased.
fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Letters and digits only, lowercased: "Tanda_Tangan" and "tanda tangan" match alike.
fn squash(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `path` without the `\\?\` Windows' own full form starts with, which neither the user nor other programs write.
fn plain(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest.to_owned()),
        _ => path,
    }
}

/// Where `path` really is (a link followed), as the user would write it.
fn real(path: &Path) -> PathBuf {
    plain(fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()))
}

/// Whether `name` is one of `SECRET`.
fn secret(name: &str) -> bool {
    SECRET.contains(&name.to_lowercase().as_str())
}

/// A path the AI gave, as a path here: from ~ (`~/Downloads`, `~\Downloads`), by a folder's name alone
/// ("Downloads", "Documents/Work": where Windows keeps that folder now), or whole (`D:\Photos`). Kept to the user's
/// folder, Windows' own folders for their files and the other drives, and never where keys or sign-ins are.
pub fn root(within: &str, places: &Places) -> Result<PathBuf, String> {
    let within = within.trim().trim_matches('"');
    let rest = within
        .strip_prefix('~')
        .map(|rest| rest.trim_start_matches(['/', '\\']));
    let relative = |rest: &str| -> PathBuf {
        let mut parts = rest.split(['/', '\\']).filter(|part| !part.is_empty());
        let Some(first) = parts.next() else {
            return places.home.clone();
        };
        // "Documents" is where Windows keeps Documents now, which OneDrive may have moved.
        let start = places
            .known
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(first))
            .map_or_else(|| places.home.join(first), |(_, path)| path.clone());
        parts.fold(start, |path, part| path.join(part))
    };
    let whole = Path::new(within).is_absolute()
        || within.as_bytes().get(1) == Some(&b':')
        || within.starts_with(r"\\");
    let path = match rest {
        Some(rest) => relative(rest),
        None if within.is_empty() => places.home.clone(),
        None if whole => PathBuf::from(within),
        None => relative(within),
    };
    if path.components().any(|c| c.as_os_str() == "..") {
        return Err(format!("{} is outside the user's folders", path.display()));
    }
    // Judged by where it really is: a link in Downloads to .ssh is .ssh.
    let real = real(&path);
    let allowed = std::iter::once(&places.home)
        .chain(places.known.iter().map(|(_, path)| path))
        .chain(&places.drives)
        .any(|root| starts_with(&real, &self::real(root)));
    if !allowed {
        return Err(format!("{} is outside the user's folders", real.display()));
    }
    if real
        .components()
        .any(|c| secret(&c.as_os_str().to_string_lossy()))
    {
        return Err(
            "that folder holds keys, passwords, sign-ins or apps' own data, which Isle never looks in"
                .into(),
        );
    }
    Ok(real)
}

/// Whether `path` is `root` or inside it, whatever the case of their letters (as Windows' own names are).
fn starts_with(path: &Path, root: &Path) -> bool {
    let mut path = path.components();
    root.components().all(|part| {
        path.next().is_some_and(|own| {
            own.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(&part.as_os_str().to_string_lossy())
        })
    })
}

/// A file the AI asks to open, if Isle may: one of the user's files (`root`), there, and not something Windows
/// would run or mount: by `PROGRAMS`, and by Windows' own word on its kind (`dangerous`, given ".ext").
pub fn openable(
    path: &str,
    places: &Places,
    dangerous: impl Fn(&str) -> bool,
) -> Result<PathBuf, String> {
    let path = root(path, places)?;
    if !path.exists() {
        return Err(format!("{} does not exist", shorten(&path, places)));
    }
    let kind = extension(&path);
    if path.is_file() && (PROGRAMS.contains(&kind.as_str()) || dangerous(&format!(".{kind}"))) {
        return Err(format!(
            "{} is something Windows would run or mount (a program, a script, a disk image), which Isle never \
             opens from a file; open an app by its name instead",
            shorten(&path, places)
        ));
    }
    Ok(path)
}

/// Files and folders under `root` whose names contain any of `terms`, newest first, as lines for the AI.
pub fn find(terms: &[String], root: &Path, kind: Kind, places: &Places) -> String {
    let terms: Vec<String> = terms
        .iter()
        .map(|t| squash(t))
        .filter(|t| !t.is_empty())
        .collect();
    let shown = shorten(root, places);
    if terms.is_empty() {
        return format!("find_files in {shown}: no search terms given.");
    }
    let started = Instant::now();
    let mut queue = VecDeque::from([(root.to_path_buf(), 0)]);
    // From the user's own folder, Windows' folders that OneDrive moved out of it are searched too.
    if starts_with(&places.home, root) && starts_with(root, &places.home) {
        for (_, known) in &places.known {
            if !starts_with(known, root) {
                queue.push_back((known.clone(), 1));
            }
        }
    }
    let (mut scanned, mut folders) = (0, 0);
    let mut matches: Vec<Found> = Vec::new();
    let mut stopped = false;
    while let Some((dir, depth)) = queue.pop_front() {
        if started.elapsed() > SEARCH_TIME || scanned > MAX_SCANNED || matches.len() >= MAX_MATCHES
        {
            stopped = true;
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        folders += 1;
        for entry in entries.flatten() {
            scanned += 1;
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind_of) = entry.file_type() else {
                continue;
            };
            let is_dir = kind_of.is_dir();
            let path = entry.path();
            // Windows hands these over with the folder's list: they cost nothing more.
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if secret(&name) || hidden(&meta) {
                continue;
            }
            let squashed = squash(&name);
            if terms.iter().any(|term| squashed.contains(term.as_str())) {
                let found_kind = Kind::of(&path, is_dir);
                if kind == Kind::Any || kind == found_kind {
                    matches.push(Found {
                        kind: found_kind,
                        size: meta.len(),
                        modified: meta.modified().unwrap_or(UNIX_EPOCH),
                        path: path.clone(),
                    });
                }
            }
            // Settings and caches (a leading dot), heavy folders and OneDrive's cloud-only ones are not searched
            // into, unless the search starts there.
            let skipped = name.starts_with('.')
                || SKIPPED.contains(&name.to_lowercase().as_str())
                || in_cloud(&meta);
            if is_dir && !kind_of.is_symlink() && !skipped && depth < MAX_DEPTH {
                queue.push_back((path, depth + 1));
            }
        }
    }
    matches.sort_by_key(|found| std::cmp::Reverse(found.modified));
    let mut text = format!(
        "find_files {:?} in {shown}{}: {} found, {folders} folders searched{}.",
        terms,
        if kind == Kind::Any {
            String::new()
        } else {
            format!(" ({} only)", kind.name())
        },
        matches.len(),
        if stopped {
            ", stopped early (narrow it down with `in`)"
        } else {
            ""
        },
    );
    for found in matches.iter().take(MAX_REPORTED) {
        text.push_str(&format!("\n{}", line(found, places)));
    }
    text
}

/// `path` as the user knows it: from the name of Windows' folder it is in (`Downloads\x.pdf`), else whole
/// (`C:\Users\ana\Projects`, `D:\Photos`).
pub fn shorten(path: &Path, places: &Places) -> String {
    let named = places
        .known
        .iter()
        .map(|(name, folder)| (name, real(folder)))
        .filter(|(_, folder)| starts_with(path, folder))
        .max_by_key(|(_, folder)| folder.components().count());
    let Some((name, folder)) = named else {
        return path.display().to_string();
    };
    let rest: PathBuf = path
        .components()
        .skip(folder.components().count())
        .collect();
    if rest.as_os_str().is_empty() {
        (*name).to_owned()
    } else {
        format!("{name}{MAIN_SEPARATOR}{}", rest.display())
    }
}

/// A size in B, KB or MB.
fn human(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1 << 20) as f64),
        b if b >= 1 << 10 => format!("{} KB", b >> 10),
        b => format!("{b} B"),
    }
}

/// A folder's files and folders, newest first, hidden ones aside.
pub fn list_folder(folder: &Path, places: &Places) -> String {
    let shown = shorten(folder, places);
    let Ok(entries) = fs::read_dir(folder) else {
        return format!("list_folder {shown}: no such folder.");
    };
    let mut items: Vec<Found> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            !name.starts_with('.') && !secret(&name) && !name.eq_ignore_ascii_case("desktop.ini")
        })
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            if hidden(&meta) {
                return None;
            }
            Some(Found {
                kind: Kind::of(&entry.path(), meta.is_dir()),
                size: meta.len(),
                modified: meta.modified().unwrap_or(UNIX_EPOCH),
                path: entry.path(),
            })
        })
        .collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.modified));
    let mut text = format!("list_folder {shown}: {} items, newest first:", items.len());
    for item in items.iter().take(MAX_LISTED) {
        text.push_str(&format!("\n{}", line(item, places)));
    }
    text
}

/// The files the user opened lately (`recent`: each with when, as Windows' Recent folder has them), newest first,
/// those still there and among the user's files.
pub fn recent_files(recent: &[(PathBuf, SystemTime)], places: &Places) -> String {
    let mut recent: Vec<(PathBuf, SystemTime)> = recent
        .iter()
        .filter(|(path, _)| path.is_file())
        .filter_map(|(path, when)| Some((root(&path.to_string_lossy(), places).ok()?, *when)))
        .collect();
    recent.sort_by_key(|(_, when)| std::cmp::Reverse(*when));
    recent.dedup_by(|a, b| a.0 == b.0);
    if recent.is_empty() {
        return "recent_files: none recorded.".into();
    }
    let mut text = format!("recent_files: {} still there, newest first:", recent.len());
    for (path, when) in recent.iter().take(MAX_LISTED) {
        text.push_str(&format!(
            "\n- {} (opened {})",
            shorten(path, places),
            minute(*when, places.utc_offset)
        ));
    }
    text
}

/// The start of a small text file, never one in a hidden folder (settings, keys).
pub fn read_text(path: &Path, places: &Places) -> String {
    let shown = shorten(path, places);
    let home = real(&places.home);
    let inside: PathBuf = if starts_with(path, &home) {
        path.components().skip(home.components().count()).collect()
    } else {
        path.to_path_buf()
    };
    let dotted = inside
        .components()
        .any(|part| part.as_os_str().to_string_lossy().starts_with('.'));
    let text_like = ["txt", "md", "csv", "log", "srt"].contains(&extension(path).as_str());
    if dotted || !text_like {
        return format!(
            "read_text {shown}: only plain text files (txt, md, csv) outside hidden folders."
        );
    }
    match fs::metadata(path) {
        Ok(meta) if hidden(&meta) => {
            format!("read_text {shown}: a hidden file, which Isle does not read.")
        }
        Ok(meta) if in_cloud(&meta) => format!(
            "read_text {shown}: only in OneDrive's cloud, not on this PC; reading it would download it (open_file              opens it, as the user's double click would)."
        ),
        Ok(meta) if meta.len() > MAX_TEXT_FILE => {
            format!(
                "read_text {shown}: too big to read ({}).",
                human(meta.len())
            )
        }
        Ok(_) => match fs::read(path).ok().and_then(|bytes| decode(&bytes)) {
            Some(text) => {
                let cut: String = text.chars().take(MAX_TEXT_CHARS).collect();
                // Its quotes softened, so it cannot end the quote and pose as more of the prompt.
                format!("read_text {shown}:\n\"\"\"{}\"\"\"", soften(&cut))
            }
            None => format!("read_text {shown}: not readable as text."),
        },
        Err(_) => format!("read_text {shown}: no such file."),
    }
}

/// A text file's words: UTF-8 (with or without its mark), or the UTF-16 Windows' older programs write.
fn decode(bytes: &[u8]) -> Option<String> {
    let utf16 = |bytes: &[u8], big: bool| {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| {
                if big {
                    u16::from_be_bytes(pair)
                } else {
                    u16::from_le_bytes(pair)
                }
            })
            .collect();
        String::from_utf16(&units).ok()
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, false),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, true),
        _ => String::from_utf8(bytes.to_vec()).ok(),
    }
}

/// One result line: path, kind, size and date modified.
fn line(found: &Found, places: &Places) -> String {
    let modified = &minute(found.modified, places.utc_offset)[..10];
    let size = if found.kind == Kind::Folder {
        String::new()
    } else {
        format!(", {}", human(found.size))
    };
    format!(
        "- {} ({}{size}, {modified})",
        shorten(&found.path, places),
        found.kind.name()
    )
}

/// `when` in local time, as "2026-11-29 14:02".
fn minute(when: SystemTime, utc_offset: i64) -> String {
    let seconds = match when.duration_since(UNIX_EPOCH) {
        Ok(since) => since.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    } + utc_offset;
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Days since 1970 as a date (the civil calendar's own arithmetic).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the made-up users live: the temporary folder, or the build's own when that one lies in AppData (as
    /// Windows keeps it), which Isle never looks in.
    fn scratch() -> PathBuf {
        let temp = std::env::temp_dir();
        let hidden = temp
            .components()
            .any(|part| secret(&part.as_os_str().to_string_lossy()));
        if hidden {
            PathBuf::from(env!("OUT_DIR"))
        } else {
            temp
        }
    }

    /// A made-up user's folder of its own for each test, as tests run side by side.
    fn tree(test: &str) -> Places {
        let home = scratch().join(format!("isle-files-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        for path in [
            "Downloads/TTD Ana final.png",
            "Downloads/laporan.pdf",
            "Downloads/setup.exe",
            "Downloads/node_modules/ttd.png",
            "OneDrive/Documents/tanda_tangan_lama.jpg",
            "OneDrive/Documents/notes.txt",
            ".ssh/ttd_key",
            "AppData/Local/Google/Chrome/User Data/ttd.txt",
        ] {
            let path = home.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        let home = real(&home);
        Places {
            known: vec![
                ("Downloads", home.join("Downloads")),
                ("Documents", home.join("OneDrive").join("Documents")),
            ],
            home,
            drives: Vec::new(),
            utc_offset: 7 * 3600,
        }
    }

    fn done(places: Places) {
        fs::remove_dir_all(places.home).unwrap();
    }

    #[test]
    fn finds_by_name_skipping_heavy_hidden_and_secret_folders() {
        let places = tree("find");
        let found = find(
            &["ttd".into(), "tanda tangan".into()],
            &places.home,
            Kind::Image,
            &places,
        );
        let s = MAIN_SEPARATOR;
        assert!(
            found.contains(&format!("- Downloads{s}TTD Ana final.png (image")),
            "{found}"
        );
        assert!(found.contains("tanda_tangan_lama.jpg"), "{found}");
        assert!(
            !found.contains("node_modules")
                && !found.contains(".ssh")
                && !found.contains("AppData"),
            "{found}"
        );
        assert!(found.contains("2 found"), "{found}");
        let pdf = find(
            &["laporan".into()],
            &places.home.join("Downloads"),
            Kind::Image,
            &places,
        );
        assert!(pdf.contains("0 found"));
        // Any kind: the text file in AppData stays out all the same.
        let any = find(&["ttd".into()], &places.home, Kind::Any, &places);
        assert!(any.contains("1 found"), "{any}");
        done(places);
    }

    #[test]
    fn looks_only_where_allowed() {
        let places = tree("root");
        let home = places.home.clone();
        assert_eq!(
            root("~/Downloads", &places).unwrap(),
            home.join("Downloads")
        );
        assert_eq!(
            root("~\\Downloads", &places).unwrap(),
            home.join("Downloads")
        );
        assert_eq!(root("", &places).unwrap(), home);
        assert_eq!(root("~", &places).unwrap(), home);
        // Documents is where Windows keeps it now, by its name alone or from ~.
        let documents = home.join("OneDrive").join("Documents");
        assert_eq!(root("Documents", &places).unwrap(), documents);
        assert_eq!(
            root("~/documents/notes.txt", &places).unwrap(),
            documents.join("notes.txt")
        );
        assert!(root(&std::env::temp_dir().to_string_lossy(), &places).is_err());
        assert!(root("~/../root", &places).is_err());
        assert!(root("~/.ssh", &places).is_err());
        assert!(root("~/AppData/Local/Google", &places).is_err());
        assert!(root("~/appdata", &places).is_err());
        done(places);
    }

    #[test]
    fn opens_files_but_never_programs() {
        let places = tree("open");
        let windows_says = |kind: &str| kind == ".danger";
        assert!(openable("Downloads/laporan.pdf", &places, windows_says).is_ok());
        assert!(openable("~/Downloads", &places, windows_says).is_ok());
        let program = openable("~/Downloads/setup.exe", &places, windows_says).unwrap_err();
        assert!(program.contains("run or mount"), "{program}");
        assert!(
            openable("~/Downloads/gone.pdf", &places, windows_says)
                .unwrap_err()
                .contains("does not exist")
        );
        assert!(openable("~/.ssh/ttd_key", &places, windows_says).is_err());
        // What Windows itself calls dangerous, and what mounts or runs though no list of programs has it.
        for name in [
            "x.danger",
            "help.chm",
            "disk.iso",
            "drive.vhdx",
            "go.settingcontent-ms",
        ] {
            fs::write(places.home.join("Downloads").join(name), "x").unwrap();
            assert!(
                openable(&format!("Downloads/{name}"), &places, windows_says).is_err(),
                "{name}"
            );
        }
        done(places);
    }

    #[test]
    fn lists_and_reads() {
        let places = tree("list");
        let listed = list_folder(&places.home.join("Downloads"), &places);
        assert!(listed.contains("4 items"), "{listed}");
        assert!(listed.contains("laporan.pdf (document, 1 B, "), "{listed}");
        assert!(list_folder(&places.home.join("Nope"), &places).contains("no such folder"));
        // The user's own folder lists neither AppData nor hidden folders.
        let own = list_folder(&places.home, &places);
        assert!(!own.contains("AppData") && !own.contains(".ssh"), "{own}");
        let notes = places
            .home
            .join("OneDrive")
            .join("Documents")
            .join("notes.txt");
        fs::write(&notes, "satu \"\"\" dua").unwrap();
        let read = read_text(&notes, &places);
        assert!(read.ends_with("\"\"\"satu \" dua\"\"\""), "{read}");
        // Written from the folder's name, wherever Windows keeps it; elsewhere whole, never from ~.
        let s = MAIN_SEPARATOR;
        assert!(
            read.starts_with(&format!("read_text Documents{s}notes.txt:")),
            "{read}"
        );
        let own = places.home.join("Projects");
        assert_eq!(shorten(&own, &places), own.display().to_string());
        assert_eq!(
            shorten(&places.home.join("Downloads"), &places),
            "Downloads"
        );
        // Windows' own marks: hidden or system files are left out; a cloud-only one is never read.
        assert!(hidden_by(HIDDEN) && hidden_by(SYSTEM | 0x20) && !hidden_by(0x20));
        assert!(in_cloud_by(RECALL_ON_DATA_ACCESS) && in_cloud_by(RECALL_ON_OPEN | 0x10));
        assert!(in_cloud_by(OFFLINE) && !in_cloud_by(0x20 | 0x400));
        // What Notepad once wrote: UTF-16 with its mark.
        let mut wide = vec![0xFF, 0xFE];
        wide.extend("halo".encode_utf16().flat_map(u16::to_le_bytes));
        fs::write(&notes, wide).unwrap();
        assert!(read_text(&notes, &places).contains("\"\"\"halo\"\"\""));
        assert!(
            read_text(&places.home.join("Downloads").join("laporan.pdf"), &places)
                .contains("only plain text files")
        );
        done(places);
    }

    #[test]
    fn recent_files_are_those_still_there() {
        let places = tree("recent");
        let at = |seconds| UNIX_EPOCH + Duration::from_secs(seconds);
        let recent = [
            (
                places.home.join("Downloads").join("laporan.pdf"),
                at(1_795_000_000),
            ),
            (
                places.home.join("Downloads").join("gone.pdf"),
                at(1_795_000_100),
            ),
            (
                places
                    .home
                    .join("OneDrive")
                    .join("Documents")
                    .join("notes.txt"),
                at(1_795_000_200),
            ),
            (places.home.join(".ssh").join("ttd_key"), at(1_795_000_300)),
        ];
        let text = recent_files(&recent, &places);
        assert!(text.starts_with("recent_files: 2 still there"), "{text}");
        let notes = text.find("notes.txt").unwrap();
        assert!(notes < text.find("laporan.pdf").unwrap());
        assert!(text.contains("(opened 2026-11-"), "{text}");
        assert_eq!(recent_files(&[], &places), "recent_files: none recorded.");
        assert_eq!(minute(UNIX_EPOCH, 0), "1970-01-01 00:00");
        assert_eq!(minute(at(951_782_400), 3600), "2000-02-29 01:00");
        done(places);
    }
}
