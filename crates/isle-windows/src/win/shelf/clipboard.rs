// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The clipboard, for its history: each copy read on a thread of its own as Windows says the clipboard changed
//! (gnome-extension/src/clipboard.js reads GNOME's), pictures kept as isled keeps them (crates/isle-daemon/src/
//! clipboard.rs: `<hash>.png` and its card's `<hash>.card.png`), and an item put back.
//!
//! A copy a password manager marks as private is never kept: Windows' own marks (the formats its clipboard history
//! honours, `ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory` set to 0) and the older
//! `Clipboard Viewer Ignore`, as GNOME honours `x-kde-passwordManagerHint`.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use isle_core::clipboard::{MAX_TEXT_BYTES, content_hash};
use windows::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    GetDIBits, GetObjectW, HBITMAP, HGDIOBJ,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICBitmapSource, IWICImagingFactory, WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize, IStream, STREAM_SEEK_END, STREAM_SEEK_SET,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, CountClipboardFormats, EmptyClipboard, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{CF_BITMAP, CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, PostMessageW,
};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

use crate::clips::{PRIVATE_FORMATS, ThumbPlan, has_text, ignored, only_address};
use crate::report::OnPanic;
use crate::shelf::uri_from_path;

/// The largest picture kept, as PNG bytes (MAX_IMAGE_BYTES), and the most pixels one may have to be read at all.
const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_PIXELS: u64 = 64 * 1024 * 1024;

/// One copy, as read.
pub enum Read {
    /// Text, and the program it came from (the one in front, its file's path).
    Text {
        text: String,
        app: String,
    },
    Files {
        uris: Vec<String>,
        app: String,
    },
    /// A picture, stored by its content's hash, its PNG and card thumbnail written.
    Image {
        hash: String,
        width: u32,
        height: u32,
        app: String,
    },
    /// A private copy: a password manager's. Its text's salted hash, if it could be read.
    Secret(Option<u64>),
    /// The clipboard was emptied (a password manager clearing what it copied).
    Cleared,
    /// Nothing to keep.
    Nothing,
}

#[derive(Default)]
struct State {
    reads: Vec<Read>,
    running: bool,
    again: bool,
}

/// Reads copies on a thread that lives while there are copies to read; tells the island's window with `message`
/// (`kind` as its wParam).
pub struct Reader {
    window: usize,
    message: u32,
    kind: usize,
    state: Arc<Mutex<State>>,
    /// Salted afresh each time Isle starts: a secret can be recognised, never looked up.
    salt: RandomState,
}

/// What a read needs to know: where pictures go, and which programs' copies are left out.
#[derive(Clone)]
pub struct Rules {
    pub dir: PathBuf,
    pub ignored: Vec<String>,
}

impl Reader {
    pub fn new(hwnd: HWND, message: u32, kind: usize) -> Self {
        Self {
            window: hwnd.0 as usize,
            message,
            kind,
            state: Arc::default(),
            salt: RandomState::new(),
        }
    }

    /// The salted hash of `text`, as a secret's is kept.
    pub fn hash(&self, text: &str) -> u64 {
        self.salt.hash_one(text)
    }

    /// Reads the clipboard as it is now; a copy made while one is read is read once that one is done.
    pub fn read(&self, rules: Rules) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state.running {
            state.again = true;
            return;
        }
        let (shared, window, message, kind, salt) = (
            self.state.clone(),
            self.window,
            self.message,
            self.kind,
            self.salt.clone(),
        );
        state.running = std::thread::Builder::new()
            .name("isle-clipboard".into())
            .spawn(move || run(&shared, window, message, kind, &rules, &salt))
            .is_ok();
    }

    /// The copies read since last asked.
    pub fn take(&self) -> Vec<Read> {
        self.state
            .lock()
            .map(|mut state| std::mem::take(&mut state.reads))
            .unwrap_or_default()
    }
}

fn run(
    state: &Mutex<State>,
    window: usize,
    message: u32,
    kind: usize,
    rules: &Rules,
    salt: &RandomState,
) {
    // Stopped on an error, the next copy starts a reader again.
    let _gone = OnPanic(|| {
        state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .running = false;
    });
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    loop {
        let read = read_once(rules, salt);
        let again = match state.lock() {
            Ok(mut state) => {
                state.reads.push(read);
                let again = std::mem::take(&mut state.again);
                state.running = again;
                again
            }
            Err(_) => false,
        };
        unsafe {
            let _ = PostMessageW(
                Some(HWND(window as *mut _)),
                message,
                WPARAM(kind),
                LPARAM(0),
            );
        }
        if !again {
            break;
        }
    }
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
}

/// The clipboard opened, and closed again when this goes.
struct Open;

impl Open {
    /// Opens it for `owner` (none to read); another program may hold it a moment, so it is tried again a few times.
    fn clipboard(owner: Option<HWND>) -> Option<Self> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Some(Self);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// The registered clipboard format named `name`.
fn format(name: PCWSTR) -> u32 {
    unsafe { RegisterClipboardFormatW(name) }
}

fn available(format: u32) -> bool {
    format != 0 && unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

/// The bytes of the open clipboard's `format`, if there are at most `max`.
fn bytes(format: u32, max: usize) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(format).ok()?;
        let memory = HGLOBAL(handle.0);
        let size = GlobalSize(memory);
        if size == 0 || size > max {
            return None;
        }
        let at = GlobalLock(memory);
        if at.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(at.cast::<u8>(), size).to_vec();
        let _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

/// The open clipboard's text, unless it is longer than the history keeps (each UTF-16 unit is a byte of UTF-8 at
/// least, so more units than that is too long already).
fn text() -> Option<String> {
    let units = bytes(u32::from(CF_UNICODETEXT.0), (MAX_TEXT_BYTES + 1) * 2)?;
    let wide: Vec<u16> = units
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    let text = String::from_utf16_lossy(&wide);
    (text.len() <= MAX_TEXT_BYTES).then_some(text)
}

/// Whether the copy on the clipboard is marked private.
fn private() -> bool {
    PRIVATE_FORMATS.iter().any(|name| {
        let name_wide = HSTRING::from(*name);
        let id = format(PCWSTR(name_wide.as_ptr()));
        if !available(id) {
            return false;
        }
        // Windows' history mark is a number: 0 keeps it out, anything else lets it in.
        if *name == "CanIncludeInClipboardHistory" {
            return bytes(id, 64)
                .and_then(|value| {
                    value
                        .get(..4)
                        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                })
                .is_some_and(|value| value == 0);
        }
        true
    })
}

/// The files on the clipboard, by path.
fn files() -> Option<Vec<String>> {
    if !available(u32::from(CF_HDROP.0)) {
        return None;
    }
    unsafe {
        let handle = GetClipboardData(u32::from(CF_HDROP.0)).ok()?;
        let drop = HDROP(handle.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let mut paths = Vec::with_capacity(count as usize);
        for index in 0..count {
            let length = DragQueryFileW(drop, index, None) as usize;
            let mut path = vec![0u16; length + 1];
            let read = DragQueryFileW(drop, index, Some(&mut path)) as usize;
            if read > 0 {
                paths.push(String::from_utf16_lossy(&path[..read.min(length)]));
            }
        }
        Some(paths)
    }
}

/// The program in front, which the copy came from (GNOME takes the focused app): its file's path.
fn app_in_front() -> String {
    unsafe {
        let window = GetForegroundWindow();
        if window.0.is_null() {
            return String::new();
        }
        let mut id = 0u32;
        GetWindowThreadProcessId(window, Some(&mut id));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else {
            return String::new();
        };
        let mut path = [0u16; 1024];
        let mut size = path.len() as u32;
        let named = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(process);
        if named {
            String::from_utf16_lossy(&path[..(size as usize).min(path.len())])
        } else {
            String::new()
        }
    }
}

/// Files first; then text (a spreadsheet's cells come with a picture of them too), unless it is only the address of
/// a picture copied with it; else a picture (clipboard.js's `_addCopy`).
fn read_once(rules: &Rules, salt: &RandomState) -> Read {
    let app = app_in_front();
    let picture = {
        let Some(_open) = Open::clipboard(None) else {
            return Read::Nothing;
        };
        if private() {
            return Read::Secret(text().map(|text| salt.hash_one(text.as_str())));
        }
        if unsafe { CountClipboardFormats() } == 0 {
            return Read::Cleared;
        }
        if ignored(&app, &rules.ignored) {
            return Read::Nothing;
        }
        if let Some(paths) = files().filter(|paths| !paths.is_empty()) {
            return Read::Files {
                uris: paths.iter().map(|path| uri_from_path(path)).collect(),
                app,
            };
        }
        let png = format(w!("PNG"));
        let image = available(png) || available(u32::from(CF_DIB.0));
        let text = text();
        if let Some(text) = text.as_ref().filter(|text| has_text(text))
            && !(image && only_address(text))
        {
            return Read::Text {
                text: text.clone(),
                app,
            };
        }
        if !image {
            // Emptied text: a password manager clearing what it copied.
            return if text.is_some() {
                Read::Cleared
            } else {
                Read::Nothing
            };
        }
        // Read now, the clipboard closed before anything slow is done with it.
        match bytes(png, MAX_IMAGE_BYTES) {
            Some(png) => Picture::Png(png),
            None => match bitmap() {
                Some(pixels) => Picture::Pixels(pixels),
                None => return Read::Nothing,
            },
        }
    };
    let factory: Option<IWICImagingFactory> =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() };
    let Some(factory) = factory else {
        return Read::Nothing;
    };
    let png = match picture {
        Picture::Png(png) => png,
        Picture::Pixels((data, width, height)) => match encode(&factory, &data, width, height) {
            Some(png) if png.len() <= MAX_IMAGE_BYTES => png,
            _ => return Read::Nothing,
        },
    };
    match store(&factory, &rules.dir, &png) {
        Some((hash, width, height)) => Read::Image {
            hash,
            width,
            height,
            app,
        },
        None => Read::Nothing,
    }
}

/// A picture as copied: its PNG, or its pixels (blue, green, red, alpha), width and height.
enum Picture {
    Png(Vec<u8>),
    Pixels((Vec<u8>, u32, u32)),
}

/// The open clipboard's bitmap, as pixels; a bitmap without any alpha is opaque.
fn bitmap() -> Option<(Vec<u8>, u32, u32)> {
    unsafe {
        let handle = GetClipboardData(u32::from(CF_BITMAP.0)).ok()?;
        let bitmap = HBITMAP(handle.0);
        let mut info = BITMAP::default();
        if GetObjectW(
            HGDIOBJ(bitmap.0),
            size_of::<BITMAP>() as i32,
            Some((&raw mut info).cast()),
        ) == 0
        {
            return None;
        }
        let (width, height) = (info.bmWidth.max(0) as u32, info.bmHeight.unsigned_abs());
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
            return None;
        }
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut data = vec![0u8; (width as usize) * (height as usize) * 4];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            height,
            Some(data.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
        if data.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel[3] = 255;
            }
        }
        Some((data, width, height))
    }
}

/// `data` (blue, green, red, alpha) as a PNG.
fn encode(factory: &IWICImagingFactory, data: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    unsafe {
        let bitmap = factory
            .CreateBitmapFromMemory(
                width,
                height,
                &GUID_WICPixelFormat32bppBGRA,
                width * 4,
                data,
            )
            .ok()?;
        let source: IWICBitmapSource = windows::core::Interface::cast(&bitmap).ok()?;
        png_of(factory, &source)
    }
}

/// `source` written as a PNG.
fn png_of(factory: &IWICImagingFactory, source: &IWICBitmapSource) -> Option<Vec<u8>> {
    unsafe {
        let stream: IStream = CreateStreamOnHGlobal(HGLOBAL::default(), true).ok()?;
        let encoder = factory
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .ok()?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache).ok()?;
        let mut frame = None;
        encoder
            .CreateNewFrame(&mut frame, std::ptr::null_mut())
            .ok()?;
        let frame = frame?;
        frame.Initialize(None).ok()?;
        frame.WriteSource(source, std::ptr::null()).ok()?;
        frame.Commit().ok()?;
        encoder.Commit().ok()?;
        let mut size = 0u64;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut size)).ok()?;
        stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
        let memory = GetHGlobalFromStream(&stream).ok()?;
        let at = GlobalLock(memory);
        if at.is_null() {
            return None;
        }
        let size = (size as usize).min(GlobalSize(memory));
        let bytes = std::slice::from_raw_parts(at.cast::<u8>(), size).to_vec();
        let _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

/// The picture's file and its card's thumbnail.
pub fn image_path(dir: &Path, hash: &str) -> PathBuf {
    dir.join(format!("{hash}.png"))
}

pub fn thumb_path(dir: &Path, hash: &str) -> PathBuf {
    dir.join(format!("{hash}.card.png"))
}

/// A PNG's width and height, from its header (the first chunk, IHDR, by the format's rule).
fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let header = png.get(..24)?;
    if header[..8] != *b"\x89PNG\r\n\x1a\n" || header[12..16] != *b"IHDR" {
        return None;
    }
    let number = |at: usize| {
        u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    Some((number(16), number(20)))
}

/// Stores `png` by its content's hash with its thumbnail, unless both are there; its hash and size. A picture of
/// more than MAX_PIXELS (a small file can say it is huge) is not kept: its card would be cut from it all.
fn store(factory: &IWICImagingFactory, dir: &Path, png: &[u8]) -> Option<(String, u32, u32)> {
    let (width, height) = png_size(png)?;
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return None;
    }
    let hash = content_hash(png);
    let (image, thumb) = (image_path(dir, &hash), thumb_path(dir, &hash));
    std::fs::create_dir_all(dir).ok()?;
    if !image.is_file() {
        write_replacing(&image, png)?;
    }
    unsafe {
        let decoder = factory
            .CreateDecoderFromFilename(
                &HSTRING::from(image.as_os_str()),
                None,
                windows::Win32::Foundation::GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut width, mut height) = (0u32, 0u32);
        frame.GetSize(&mut width, &mut height).ok()?;
        if width == 0 || height == 0 {
            return None;
        }
        if !thumb.is_file() {
            let plan = ThumbPlan::new(width, height);
            if plan.size() == (width, height) {
                // The whole picture as it is: scaling it up would only blur it.
                write_replacing(&thumb, png)?;
            } else {
                let clipper = factory.CreateBitmapClipper().ok()?;
                clipper
                    .Initialize(
                        &frame,
                        &WICRect {
                            X: plan.x as i32,
                            Y: plan.y as i32,
                            Width: plan.width as i32,
                            Height: plan.height as i32,
                        },
                    )
                    .ok()?;
                let (w, h) = plan.size();
                let scaler = factory.CreateBitmapScaler().ok()?;
                scaler
                    .Initialize(&clipper, w, h, WICBitmapInterpolationModeFant)
                    .ok()?;
                let source: IWICBitmapSource = windows::core::Interface::cast(&scaler).ok()?;
                let bytes = png_of(factory, &source)?;
                write_replacing(&thumb, &bytes)?;
            }
        }
        Some((hash, width, height))
    }
}

/// Writes through a temporary file moved into place, so an interrupted write never leaves half a picture.
fn write_replacing(path: &Path, bytes: &[u8]) -> Option<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    std::fs::write(&temporary, bytes).ok()?;
    std::fs::rename(&temporary, path).ok()
}

/// Puts formats on the clipboard as its owner `hwnd`; the clipboard's number after, by which Isle knows its own copy.
fn put(hwnd: HWND, formats: &[(u32, Vec<u8>)]) -> Option<u32> {
    let open = Open::clipboard(Some(hwnd))?;
    unsafe {
        EmptyClipboard().ok()?;
        for (format, bytes) in formats {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).ok()?;
            let at = GlobalLock(memory);
            if at.is_null() {
                let _ = GlobalFree(Some(memory));
                return None;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(memory);
            if SetClipboardData(*format, Some(HANDLE(memory.0))).is_err() {
                let _ = GlobalFree(Some(memory));
            }
        }
    }
    drop(open);
    Some(unsafe { GetClipboardSequenceNumber() })
}

/// Puts `text` back on the clipboard.
pub fn put_text(hwnd: HWND, text: &str) -> Option<u32> {
    let mut bytes: Vec<u8> = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    bytes.shrink_to_fit();
    put(hwnd, &[(u32::from(CF_UNICODETEXT.0), bytes)])
}

/// Puts files back on the clipboard, by path, as Explorer copies them (CF_HDROP and its "Preferred DropEffect").
pub fn put_files(hwnd: HWND, paths: &[String]) -> Option<u32> {
    let header = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        fWide: BOOL(1),
        ..Default::default()
    };
    let mut bytes = unsafe {
        std::slice::from_raw_parts((&raw const header).cast::<u8>(), size_of::<DROPFILES>())
            .to_vec()
    };
    for path in paths {
        bytes.extend(
            path.encode_utf16()
                .chain(std::iter::once(0))
                .flat_map(u16::to_le_bytes),
        );
    }
    bytes.extend([0, 0]);
    let effect = format(w!("Preferred DropEffect"));
    let mut formats = vec![(u32::from(CF_HDROP.0), bytes)];
    if effect != 0 {
        // DROPEFFECT_COPY: pasted as a copy.
        formats.push((effect, 1u32.to_le_bytes().to_vec()));
    }
    put(hwnd, &formats)
}

/// Puts a picture back: its PNG, and the same as a bitmap.
pub fn put_image(hwnd: HWND, png: Vec<u8>, dib: Vec<u8>) -> Option<u32> {
    let id = format(w!("PNG"));
    let mut formats = vec![(u32::from(CF_DIB.0), dib)];
    if id != 0 {
        formats.insert(0, (id, png));
    }
    put(hwnd, &formats)
}
