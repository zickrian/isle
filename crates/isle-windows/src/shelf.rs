// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Shelf's rules on Windows that need no window: files kept by their `file://` address as isled keeps them
//! (isle-core's `Shelf`, saved beside Settings), what the Files tab says and when it turns files away
//! (gnome-extension/src/pages/shelf.js and files.js), a file's colour for the drop light (colors.js), and the names
//! a save into Downloads tries (downloads.js).

use std::path::Path;

use isle_core::shelf::{CAPACITY, Shelf};

/// Why the files on their way can't all land (shelf.js's `_refusal`): none is on this computer, or more than fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Local,
    Room,
}

/// Why files dragged in can't all land: `dragged` is every file the drag carries as a `file://` address (empty when
/// it carries none, as a link or a file online), or `None` before they are read; files already on the shelf only
/// move to the front.
pub fn refusal(shelf: &[String], dragged: Option<&[String]>) -> Option<Refusal> {
    let fresh = match dragged {
        Some([]) => return Some(Refusal::Local),
        Some(uris) => uris.iter().filter(|uri| !shelf.contains(uri)).count(),
        // Not read yet: as long as there is room for one.
        None => 1,
    };
    (fresh > 0 && shelf.len() + fresh > CAPACITY).then_some(Refusal::Room)
}

/// What the Files tab's hint knows (shelf.js's `_updateFilesHint`).
#[derive(Debug, Clone, Default)]
pub struct HintState<'a> {
    pub count: usize,
    /// Some of the files are the Shelf's own copies, which ↓ saves.
    pub saves: bool,
    pub dropping: bool,
    pub over: bool,
    pub refusal: Option<Refusal>,
    /// A file just landed.
    pub added: bool,
    /// Why sharing with a phone couldn't start, for a few seconds.
    pub share_error: Option<&'a str>,
}

/// The Files tab's hint, and whether it is lit (`.isle-shelf-hint.active`: white and bold while a file is on its
/// way in, or just landed).
pub fn files_hint(state: &HintState) -> (String, bool) {
    let HintState {
        count,
        saves,
        dropping,
        over,
        refusal,
        added,
        share_error,
    } = *state;
    let full = count >= CAPACITY;
    let refusal = if dropping { refusal } else { None };
    let text = if let (Some(error), false) = (share_error, dropping) {
        error.to_owned()
    } else if count == 0 && !added {
        // An empty shelf's drop zone says it all itself.
        String::new()
    } else if refusal == Some(Refusal::Local) {
        "Only files on this computer".into()
    } else if refusal.is_some() && full {
        "Full \u{b7} remove a file first".into()
    } else if refusal.is_some() {
        format!("Only {} more fit", CAPACITY.saturating_sub(count))
    } else if dropping {
        if over {
            "Release to add it".into()
        } else {
            "Drop to keep it on the shelf".into()
        }
    } else if added {
        "Added \u{b7} click to copy, or drag it into any app".into()
    } else if full {
        "Full \u{b7} remove a file to add another".into()
    } else if saves {
        format!("{count} of {CAPACITY} \u{b7} click to copy, \u{2193} to save, or drag out")
    } else {
        format!("{count} of {CAPACITY} \u{b7} click to copy, or drag into any app")
    };
    (text, dropping || added)
}

/// What the empty shelf says, title and hint (files.js's `_updateEmptyText`); dropping always works on Windows.
pub fn empty_words(
    dropping: bool,
    over: bool,
    refusal: Option<Refusal>,
) -> (&'static str, &'static str) {
    match (dropping, over, refusal) {
        (true, true, Some(Refusal::Local)) => (
            "Only files on this computer",
            "Links and files online can\u{2019}t be kept",
        ),
        (true, true, Some(Refusal::Room)) => ("Too many files", "The shelf holds six at a time"),
        (true, true, None) => (
            "Release to add it",
            "Then drag it into any app, or click to copy it",
        ),
        (true, false, _) => (
            "Drop to add it",
            "Then drag it into any app, or click to copy it",
        ),
        _ => (
            "No files on the shelf",
            "Drop files here, then drag them into any app",
        ),
    }
}

/// The shelf saved at `path` (none yet, an empty one), whether it may be saved there, and whether the Shelf's own
/// copies it doesn't list may be tidied away. One that isn't a shelf is moved aside to `shelf.json.corrupt` and the
/// shelf starts empty; while that is kept, nothing is tidied (the copies may be those it listed). One there but
/// unreadable (held by another program) is neither saved over nor tidied after.
pub fn load(path: &Path) -> (Shelf, bool, bool) {
    let aside = path.with_extension("json.corrupt");
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(shelf) => (shelf, true, !aside.exists()),
            Err(_) => {
                crate::report::trouble(UNREAD);
                (
                    Shelf::default(),
                    std::fs::rename(path, aside).is_ok(),
                    false,
                )
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            (Shelf::default(), true, !aside.exists())
        }
        Err(_) => {
            crate::report::trouble(UNREAD);
            (Shelf::default(), false, false)
        }
    }
}

/// The bug report's line for a start that could not read the list (not for later starts that read it, while one
/// set aside before is kept).
const UNREAD: &str =
    "The Shelf\u{2019}s list couldn\u{2019}t be read; its files are kept as they are";

/// Saves `shelf` at `path`, whole or not at all: written beside it, then moved over it.
pub fn save(shelf: &Shelf, path: &Path) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("json.new");
    std::fs::write(
        &temporary,
        serde_json::to_string(shelf).map_err(std::io::Error::other)?,
    )?;
    std::fs::rename(&temporary, path)
}

/// Characters a `file://` address keeps as they are in its path, as GLib's `g_filename_to_uri` does.
fn kept(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"-._~/:!$&'()*+,;=@".contains(&byte)
}

/// A Windows path (`C:\Users\me\a b.txt`, or `\\server\share\x`) as a `file://` address
/// (`file:///C:/Users/me/a%20b.txt`, `file://server/share/x`), as the shelf keeps files.
pub fn uri_from_path(path: &str) -> String {
    let unc = path.strip_prefix(r"\\").or_else(|| path.strip_prefix("//"));
    let (lead, rest) = match unc {
        Some(rest) => ("file://", rest),
        None => ("file:///", path),
    };
    let mut uri = String::from(lead);
    for byte in rest.replace('\\', "/").bytes() {
        if kept(byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

/// The Windows path of a `file://` address, or `None` for any other address (or one that isn't text).
pub fn path_from_uri(uri: &str) -> Option<String> {
    let rest = uri
        .get(..7)
        .filter(|scheme| scheme.eq_ignore_ascii_case("file://"))
        .map(|_| &uri[7..])?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let decoded = decode(rest)?;
    let path = match decoded.strip_prefix('/') {
        // `file:///C:/x`: a drive.
        Some(local) if local.as_bytes().get(1) == Some(&b':') => local.to_owned(),
        // `file:///x` alone names no drive.
        Some(_) => return None,
        // `file://server/share/x`: a share on the network.
        None if !decoded.is_empty() => format!("//{decoded}"),
        None => return None,
    };
    Some(path.replace('/', "\\"))
}

/// `%XX` escapes decoded; `None` for a bad escape or bytes that aren't UTF-8.
fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The last part of a Windows path: its file's name.
pub fn file_name(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
}

/// Whether `path` is a file right in `dir` (the Shelf's own folder), as isled's `is_copy`: `dir\..\x` is not, as
/// anything may be dropped. Windows' names are the same in either case.
pub fn is_copy(path: &str, dir: &str) -> bool {
    let path = path.replace('/', "\\");
    let dir = dir.replace('/', "\\");
    let dir = dir.trim_end_matches('\\');
    let Some((parent, name)) = path.rsplit_once('\\') else {
        return false;
    };
    !name.is_empty() && name != "." && name != ".." && parent.eq_ignore_ascii_case(dir)
}

/// `name`, or "name (n).ext" for the `n`th try (downloads.js's `numbered`).
pub fn numbered(name: &str, n: usize) -> String {
    if n <= 1 {
        return name.to_owned();
    }
    match name.rfind('.') {
        Some(dot) if dot > 0 => format!("{} ({n}){}", &name[..dot], &name[dot..]),
        _ => format!("{name} ({n})"),
    }
}

/// `name` for a tile's two lines: one too long for a line whose part before the extension fits breaks after the
/// dot ("MuriSugi12." over "txt"), not inside the word (files.js's `splitAtExtension`); `fits` says whether a text
/// fits one line.
pub fn split_at_extension(name: &str, fits: impl Fn(&str) -> bool) -> String {
    let Some(dot) = name.rfind('.') else {
        return name.to_owned();
    };
    if dot == 0 || dot == name.len() - 1 || fits(name) || !fits(&name[..=dot]) {
        return name.to_owned();
    }
    format!("{}\n{}", &name[..=dot], &name[dot + 1..])
}

/// `name` with `cut` characters taken from its middle and "…" in their place (Pango's middle ellipsis).
pub fn middle_cut(name: &str, cut: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if cut == 0 || chars.len() < 2 {
        return name.to_owned();
    }
    let keep = chars.len().saturating_sub(cut);
    let head = keep.div_ceil(2);
    let tail = keep - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('\u{2026}');
    out.extend(&chars[chars.len() - tail..]);
    out
}

/// What kind of file a name is, by its extension: what colours it, and whether its preview fills the square (a
/// picture, a video) or shows whole (a document's page) as in Files (thumbnails.js).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pdf,
    Audio,
    Video,
    Image,
    Spreadsheet,
    Presentation,
    Archive,
    Document,
    Other,
}

impl Kind {
    pub fn of(name: &str) -> Self {
        let extension = name
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase())
            .unwrap_or_default();
        let is = |list: &[&str]| list.contains(&extension.as_str());
        if is(&["pdf"]) {
            Self::Pdf
        } else if is(&[
            "mp3", "m4a", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "aiff", "mid", "midi",
        ]) {
            Self::Audio
        } else if is(&[
            "mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "mpg", "mpeg", "3gp", "ogv", "ts",
        ]) {
            Self::Video
        } else if is(&[
            "png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "ico", "heic", "heif",
            "avif", "svg", "jxl", "dng", "raw", "cr2", "nef", "arw",
        ]) {
            Self::Image
        } else if is(&["xls", "xlsx", "xlsm", "ods", "csv", "tsv", "numbers"]) {
            Self::Spreadsheet
        } else if is(&["ppt", "pptx", "odp", "key"]) {
            Self::Presentation
        } else if is(&[
            "zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "zst", "cab", "iso",
        ]) {
            Self::Archive
        } else if is(&[
            "doc", "docx", "odt", "rtf", "txt", "md", "html", "htm", "xml", "json", "log", "ini",
            "csv", "tex", "epub",
        ]) {
            Self::Document
        } else {
            Self::Other
        }
    }

    /// A picture's or a video's preview fills the square; anything else's (a page) shows whole.
    pub fn fills(self) -> bool {
        matches!(self, Self::Image | Self::Video)
    }

    /// The colour of a file without a picture to take one from (colors.js's TYPE_COLORS, OTHER_COLOR).
    pub fn color(self) -> [f64; 3] {
        match self {
            Self::Pdf => [0.8, 0.22, 0.2],
            Self::Audio => [0.8, 0.22, 0.38],
            Self::Video => [0.55, 0.3, 0.8],
            Self::Image => [0.2, 0.55, 0.8],
            Self::Spreadsheet => [0.2, 0.62, 0.36],
            Self::Presentation => [0.8, 0.5, 0.15],
            Self::Archive => [0.62, 0.48, 0.3],
            Self::Document => [0.18, 0.45, 0.8],
            Self::Other => [0.4, 0.38, 0.8],
        }
    }
}

/// Pictures are sampled at this many pixels a side (colors.js's SAMPLE_SIZE).
pub const SAMPLE: usize = 12;
/// Hues grouped into this many slices; less colour than this much counts as grey (HUE_SLICES, MIN_COLOR_WEIGHT).
const HUE_SLICES: usize = 12;
const MIN_COLOR_WEIGHT: f64 = 1.5;

/// A picture's main colour (RGB 0..1) toned for a wash, from its pixels (RGBA, straight alpha): the heaviest hue
/// group, so a blue-and-orange sunset gives one of them, not grey (colors.js's `vividColor`).
pub fn vivid_color(pixels: &[[u8; 4]]) -> Option<[f64; 3]> {
    let mut groups = [[0.0f64; 4]; HUE_SLICES + 1];
    for &[r, g, b, a] in pixels {
        // See-through pixels say nothing about the colour.
        if a < 128 {
            continue;
        }
        let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
        let max = r.max(g).max(b);
        let chroma = max - r.min(g).min(b);
        let (group, weight) = if chroma > 24.0 && max > 40.0 {
            let slice = (hue(r, g, b, max, chroma) / 360.0 * HUE_SLICES as f64).floor() as usize
                % HUE_SLICES;
            (slice, (chroma / 255.0) * (0.4 + 0.6 * max / 255.0))
        } else {
            (HUE_SLICES, 0.05)
        };
        let sums = &mut groups[group];
        sums[0] += r * weight;
        sums[1] += g * weight;
        sums[2] += b * weight;
        sums[3] += weight;
    }
    // A slice and its neighbours together, so a hue split across two counts whole.
    let around = |index: usize| -> f64 {
        [HUE_SLICES - 1, 0, 1]
            .iter()
            .map(|step| groups[(index + step) % HUE_SLICES][3])
            .sum()
    };
    let mut best = HUE_SLICES;
    for (index, group) in groups.iter().enumerate().take(HUE_SLICES) {
        if group[3] > 0.0 && (best == HUE_SLICES || around(index) > around(best)) {
            best = index;
        }
    }
    // Mostly grey: a grey wash then, kept dark.
    if best != HUE_SLICES && groups[best][3] < MIN_COLOR_WEIGHT {
        best = HUE_SLICES;
    }
    let [r, g, b, total] = groups[best];
    if total <= 0.0 {
        return None;
    }
    let color = [r / total, g / total, b / total];
    let peak = color[0].max(color[1]).max(color[2]).max(1.0);
    let low = color[0].min(color[1]).min(color[2]);
    // Vivid pictures wash bright; grey ones stay dark, so white text reads.
    let saturation = (peak - low) / peak;
    let brightness = 0.35 + 0.45 * (saturation * 2.0).min(1.0);
    Some(color.map(|channel| channel / peak * brightness))
}

/// Hue in degrees of an RGB colour with the given max and chroma.
fn hue(r: f64, g: f64, b: f64, max: f64, chroma: f64) -> f64 {
    let h = if max == r {
        ((g - b) / chroma) % 6.0
    } else if max == g {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    (h * 60.0 + 360.0) % 360.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uris(names: &[&str]) -> Vec<String> {
        names
            .iter()
            .map(|name| format!("file:///C:/{name}"))
            .collect()
    }

    #[test]
    fn files_turned_away_as_the_helper_turns_them() {
        let shelf = uris(&["a", "b", "c", "d", "e"]);
        assert_eq!(refusal(&shelf, Some(&[])), Some(Refusal::Local));
        assert_eq!(refusal(&shelf, None), None);
        assert_eq!(refusal(&shelf, Some(&uris(&["f"]))), None);
        assert_eq!(
            refusal(&shelf, Some(&uris(&["f", "g"]))),
            Some(Refusal::Room)
        );
        // Already there: it only moves up.
        let full = uris(&["a", "b", "c", "d", "e", "f"]);
        assert_eq!(refusal(&full, Some(&uris(&["a"]))), None);
        assert_eq!(refusal(&full, None), Some(Refusal::Room));
    }

    #[test]
    fn the_hint_says_what_gnome_says() {
        let hint = |state: HintState| files_hint(&state).0;
        assert_eq!(hint(HintState::default()), "");
        assert_eq!(
            hint(HintState {
                count: 2,
                ..Default::default()
            }),
            "2 of 6 \u{b7} click to copy, or drag into any app"
        );
        assert_eq!(
            hint(HintState {
                count: 2,
                saves: true,
                ..Default::default()
            }),
            "2 of 6 \u{b7} click to copy, \u{2193} to save, or drag out"
        );
        assert_eq!(
            hint(HintState {
                count: 6,
                ..Default::default()
            }),
            "Full \u{b7} remove a file to add another"
        );
        let dropping = HintState {
            count: 4,
            dropping: true,
            ..Default::default()
        };
        assert_eq!(hint(dropping.clone()), "Drop to keep it on the shelf");
        assert_eq!(
            hint(HintState {
                over: true,
                ..dropping.clone()
            }),
            "Release to add it"
        );
        assert_eq!(
            hint(HintState {
                refusal: Some(Refusal::Room),
                ..dropping.clone()
            }),
            "Only 2 more fit"
        );
        assert_eq!(
            hint(HintState {
                refusal: Some(Refusal::Local),
                ..dropping.clone()
            }),
            "Only files on this computer"
        );
        // A refusal only counts while dropping; a sharing error only while not.
        let (text, lit) = files_hint(&HintState {
            count: 1,
            refusal: Some(Refusal::Room),
            share_error: Some("Not on a network"),
            ..Default::default()
        });
        assert_eq!((text.as_str(), lit), ("Not on a network", false));
        assert!(files_hint(&dropping).1);
    }

    #[test]
    fn windows_paths_and_addresses_go_both_ways() {
        for (path, uri) in [
            (r"C:\Users\me\a b.txt", "file:///C:/Users/me/a%20b.txt"),
            (
                "D:\\Fotos\\caf\u{e9} #1.jpg",
                "file:///D:/Fotos/caf%C3%A9%20%231.jpg",
            ),
            (r"\\server\share\x 1.pdf", "file://server/share/x%201.pdf"),
            (r"C:\100%.txt", "file:///C:/100%25.txt"),
        ] {
            assert_eq!(uri_from_path(path), uri);
            assert_eq!(path_from_uri(uri).as_deref(), Some(path));
        }
        assert_eq!(
            path_from_uri("FILE://localhost/C:/x").as_deref(),
            Some(r"C:\x")
        );
        assert_eq!(path_from_uri("https://example.org/x"), None);
        assert_eq!(path_from_uri("file:///home/x"), None);
        assert_eq!(path_from_uri("file:///C:/bad%zz"), None);
        assert_eq!(path_from_uri("file:///C:/%FF"), None);
    }

    #[test]
    fn only_files_right_in_the_shelf_folder_are_its_own() {
        let dir = r"C:\Users\me\AppData\Roaming\Isle\shelf";
        assert!(is_copy(&format!(r"{dir}\Clipboard image.png"), dir));
        assert!(is_copy(
            r"c:\users\ME\appdata\roaming\isle\SHELF\x.jpg",
            &format!(r"{dir}\")
        ));
        for path in [
            format!(r"{dir}\..\..\Documents\x"),
            format!(r"{dir}\.."),
            format!(r"{dir}\sub\x"),
            r"C:\Users\me\Documents\x".to_owned(),
            dir.to_owned(),
        ] {
            assert!(!is_copy(&path, dir), "{path}");
        }
        assert_eq!(file_name(r"C:\a\b c.txt"), "b c.txt");
        assert_eq!(file_name(r"C:\a\folder\"), "folder");
    }

    #[test]
    fn saves_never_take_a_name_in_use() {
        assert_eq!(numbered("Photo.jpg", 1), "Photo.jpg");
        assert_eq!(numbered("Photo.jpg", 2), "Photo (2).jpg");
        assert_eq!(numbered("archive.tar.gz", 3), "archive.tar (3).gz");
        assert_eq!(numbered(".env", 2), ".env (2)");
        assert_eq!(numbered("README", 2), "README (2)");
    }

    #[test]
    fn names_break_after_their_dot() {
        let fits = |text: &str| text.chars().count() <= 11;
        assert_eq!(
            split_at_extension("MuriSugi12.txt", fits),
            "MuriSugi12.\ntxt"
        );
        assert_eq!(split_at_extension("a.txt", fits), "a.txt");
        assert_eq!(
            split_at_extension("AVeryLongNameIndeed.txt", fits),
            "AVeryLongNameIndeed.txt"
        );
        assert_eq!(split_at_extension("noextension", fits), "noextension");
        assert_eq!(split_at_extension(".hidden", fits), ".hidden");
        assert_eq!(middle_cut("abcdefghij", 4), "abc\u{2026}hij");
        assert_eq!(middle_cut("abc", 0), "abc");
    }

    #[test]
    fn kinds_colour_as_gnome_does() {
        assert_eq!(Kind::of("Report.PDF"), Kind::Pdf);
        assert_eq!(Kind::of("song.flac").color(), [0.8, 0.22, 0.38]);
        assert!(Kind::of("clip.mp4").fills() && Kind::of("x.jpeg").fills());
        assert!(!Kind::of("notes.docx").fills());
        assert_eq!(Kind::of("Makefile"), Kind::Other);
        assert_eq!(Kind::of("data.csv"), Kind::Spreadsheet);
    }

    #[test]
    fn a_picture_gives_its_main_hue_and_grey_stays_dark() {
        let red = vec![[220, 30, 30, 255]; SAMPLE * SAMPLE];
        let [r, g, b] = vivid_color(&red).unwrap();
        assert!(r > 0.7 && g < 0.2 && b < 0.2, "{r} {g} {b}");
        let grey = vec![[128, 128, 128, 255]; SAMPLE * SAMPLE];
        let [r, g, b] = vivid_color(&grey).unwrap();
        assert!((r - g).abs() < 1e-9 && (g - b).abs() < 1e-9 && r <= 0.35 + 1e-9);
        // Clear pixels count for nothing.
        assert_eq!(vivid_color(&[[255, 0, 0, 0]; 4]), None);
        // Mostly blue with a little orange: blue.
        let mut sunset = vec![[20, 60, 230, 255]; 100];
        sunset.extend(vec![[250, 140, 20, 255]; 44]);
        let [r, _, b] = vivid_color(&sunset).unwrap();
        assert!(b > r);
    }

    #[test]
    fn the_shelf_is_kept_across_restarts() {
        let dir = std::env::temp_dir().join(format!("isle-windows-shelf-{}", std::process::id()));
        let path = dir.join("shelf.json");
        let mut shelf = Shelf::default();
        shelf.add(isle_core::shelf::ShelfItem {
            uri: "file:///C:/a.txt".into(),
            name: "a.txt".into(),
            added_at_ms: 5,
        });
        save(&shelf, &path).unwrap();
        assert_eq!(load(&path).0.items(), shelf.items());
        assert!(load(&path).1 && load(&path).2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_shelf_not_read_whole_is_kept_and_nothing_is_tidied() {
        let dir =
            std::env::temp_dir().join(format!("isle-windows-shelf-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shelf.json");
        let cut =
            r#"{"items":[{"uri":"file:///C:/Users/a/AppData/Roaming/Isle/shelf/photo.jpg","na"#;
        std::fs::write(&path, cut).unwrap();
        let (shelf, may_save, may_tidy) = load(&path);
        assert!(shelf.items().is_empty() && may_save && !may_tidy);
        assert_eq!(
            std::fs::read_to_string(path.with_extension("json.corrupt")).unwrap(),
            cut
        );
        let noted = || {
            crate::report::troubles()
                .iter()
                .filter(|line| line.contains(UNREAD))
                .count()
        };
        assert_eq!(noted(), 1);
        // A shelf saved since: still nothing tidied while the one set aside is kept, and the report does not say
        // again that it could not be read.
        save(&Shelf::default(), &path).unwrap();
        let before = crate::report::troubles();
        assert!(!load(&path).2);
        assert_eq!(crate::report::troubles(), before);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
            if std::fs::read(&path).is_err() {
                let (_, may_save, may_tidy) = load(&path);
                assert!(!may_save && !may_tidy);
            }
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
