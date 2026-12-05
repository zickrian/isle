// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the Shelf's files ask of Windows. Files dropped on the island come by OLE drag and drop, the island's
//! window a drop target (GNOME has its GTK helper window, crates/isle-shelf, for this); a file dragged out goes as
//! Explorer's own data for it (its path as CF_HDROP and the shell's formats), so any app takes it as if from
//! Explorer, as a copy (the shelf never moves files: DROPEFFECT_COPY, as the helper's gdk::DragAction::COPY). A
//! file copied, opened, shown in its folder or saved into Downloads is done on a thread of its own: a slow disk or
//! a network share never holds the island up.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, POINTL, WPARAM};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize, DVASPECT_CONTENT, FORMATETC, IDataObject,
    TYMED_HGLOBAL, TYMED_ISTREAM,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropSource, IDropTarget,
    IDropTarget_Impl, OleFlushClipboard, OleInitialize, OleSetClipboard, OleUninitialize,
    ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{
    BHID_DataObject, CLSID_DragDropHelper, DragQueryFileW, FOLDERID_Downloads, HDROP,
    IDropTargetHelper, ILCreateFromPathW, ILFree, IShellItem, KF_FLAG_DEFAULT,
    SHCreateItemFromParsingName, SHDoDragDrop, SHGetKnownFolderPath, SHOpenFolderAndSelectItems,
    ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, Ref, Result, implement, w};

use crate::shelf::{file_name, numbered};
use crate::win::with_app;

/// What a drag carries, as the Shelf sees it.
#[derive(Debug, Clone, PartialEq)]
pub enum Carried {
    /// Nothing for the shelf: text, a picture from a page, a browser's tab. The island leaves it alone.
    Nothing,
    /// Files and folders on this computer (or a share it reaches), by path.
    Files(Vec<String>),
    /// A link, or files that aren't on this computer (a mail's attachment, a file online): turned away.
    Online,
}

/// What `data` carries: its files' paths (CF_HDROP, as Explorer and every app dragging files gives them), else
/// whether it offers a link or files from elsewhere (as dropLight's "only files on this computer").
pub fn carried(data: &IDataObject) -> Carried {
    if let Some(paths) = dropped_paths(data) {
        return Carried::Files(paths);
    }
    let elsewhere = [
        w!("UniformResourceLocatorW"),
        w!("UniformResourceLocator"),
        w!("FileGroupDescriptorW"),
        w!("FileGroupDescriptor"),
    ];
    if elsewhere.into_iter().any(|name| offers(data, name)) {
        Carried::Online
    } else {
        Carried::Nothing
    }
}

/// The FORMATETC asking for clipboard format `format` in memory.
fn wanted(format: u16, tymed: u32) -> FORMATETC {
    FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed,
    }
}

/// Whether `data` offers the registered format named `name`.
fn offers(data: &IDataObject, name: PCWSTR) -> bool {
    let format = unsafe { RegisterClipboardFormatW(name) } as u16;
    if format == 0 {
        return false;
    }
    let asked = wanted(format, (TYMED_HGLOBAL.0 | TYMED_ISTREAM.0) as u32);
    unsafe { data.QueryGetData(&asked) }.is_ok()
}

/// The paths of the files `data` carries, if it carries files.
fn dropped_paths(data: &IDataObject) -> Option<Vec<String>> {
    let asked = wanted(CF_HDROP.0, TYMED_HGLOBAL.0 as u32);
    unsafe {
        let mut medium = data.GetData(&asked).ok()?;
        let drop = HDROP(medium.u.hGlobal.0);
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
        ReleaseStgMedium(&mut medium);
        Some(paths)
    }
}

/// The island's window as a drop target: what comes and goes is the app's to answer (`App::shelf_drag_*`). Windows'
/// drag image helper is told of each step, so the picture of what is dragged (a file's icon, its name) stays under
/// the pointer over the island as it does over Explorer.
#[implement(IDropTarget)]
pub struct Target {
    hwnd: HWND,
    helper: Option<IDropTargetHelper>,
}

// OLE calls a drop target only on the thread that registered it (the island's), which made the helper too.
unsafe impl Send for Target {}
unsafe impl Sync for Target {}

impl Target {
    pub fn new(hwnd: HWND) -> Self {
        let helper =
            unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok();
        Self { hwnd, helper }
    }
}

fn point(at: &POINTL) -> POINT {
    POINT { x: at.x, y: at.y }
}

/// Writes `effect` where Windows asks for it.
fn answer(out: *mut DROPEFFECT, effect: DROPEFFECT) {
    if !out.is_null() {
        unsafe { *out = effect };
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let what = data.as_ref().map(carried).unwrap_or(Carried::Nothing);
        let (x, y) = (at.x, at.y);
        let effect_now =
            with_app(|app| app.shelf_drag_enter(what, (x, y))).unwrap_or(DROPEFFECT_NONE);
        answer(effect, effect_now);
        if let (Some(helper), Some(data)) = (&self.helper, data.as_ref()) {
            let _ = unsafe { helper.DragEnter(self.hwnd, data, &point(at), effect_now) };
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let (x, y) = (at.x, at.y);
        let effect_now = with_app(|app| app.shelf_drag_over((x, y))).unwrap_or(DROPEFFECT_NONE);
        answer(effect, effect_now);
        if let Some(helper) = &self.helper {
            let _ = unsafe { helper.DragOver(&point(at), effect_now) };
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if let Some(helper) = &self.helper {
            let _ = unsafe { helper.DragLeave() };
        }
        with_app(|app| app.shelf_drag_leave());
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let what = data.as_ref().map(carried).unwrap_or(Carried::Nothing);
        let effect_now = with_app(|app| app.shelf_drop(what)).unwrap_or(DROPEFFECT_NONE);
        answer(effect, effect_now);
        if let (Some(helper), Some(data)) = (&self.helper, data.as_ref()) {
            let _ = unsafe { helper.Drop(data, &point(at), effect_now) };
        }
        Ok(())
    }
}

/// Explorer's own data for the file at `path`: what any app takes a dragged or pasted file as.
fn shell_data(path: &str) -> Option<IDataObject> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        item.BindToHandler(None, &BHID_DataObject).ok()
    }
}

/// Drags the file at `path` out of the island, until it is dropped or the drag is given up (Windows runs the drag,
/// with its own picture of the file). Whether anything took it.
pub fn drag_out(hwnd: HWND, path: &str) -> bool {
    let Some(data) = shell_data(path) else {
        return false;
    };
    let effect = unsafe { SHDoDragDrop(Some(hwnd), &data, None::<&IDropSource>, DROPEFFECT_COPY) };
    effect.is_ok_and(|effect| effect != DROPEFFECT_NONE)
}

/// Runs `work` on a thread of its own with COM (Windows' shell asks for it).
fn on_thread(name: &str, work: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let com =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            work();
            if com.is_ok() {
                unsafe { CoUninitialize() };
            }
        });
}

/// Opens the file at `path` as a double click in Explorer does.
pub fn open(path: &str) {
    let path = path.to_owned();
    on_thread("isle-shelf-open", move || unsafe {
        let _ = ShellExecuteW(None, None, &HSTRING::from(path), None, None, SW_SHOWNORMAL);
    });
}

/// Shows the file at `path` selected in Explorer; else opens its folder (downloads.js's `showInFiles`).
pub fn show_in_folder(path: &str) {
    let path = path.to_owned();
    on_thread("isle-shelf-show", move || unsafe {
        let item = ILCreateFromPathW(&HSTRING::from(path.as_str()));
        let shown = !item.is_null() && SHOpenFolderAndSelectItems(item, None, 0).is_ok();
        if !item.is_null() {
            ILFree(Some(item));
        }
        if !shown && let Some(folder) = Path::new(&path).parent() {
            let _ = ShellExecuteW(
                None,
                None,
                &HSTRING::from(folder.as_os_str()),
                None,
                None,
                SW_SHOWNORMAL,
            );
        }
    });
}

/// A picture to put on the clipboard, made off the island's thread: its PNG and the same as a bitmap.
pub struct ClipboardImage {
    pub png: Vec<u8>,
    pub dib: Vec<u8>,
}

/// Copies the file at `path`: a PNG as the picture (chats paste it as one), anything else as the file, as Explorer
/// copies it (files.js's `_copy`). A picture is read on a thread and handed to the island's window (`message`,
/// `kind` as its wParam) to put on the clipboard, which wants a window; a file goes there from its own thread.
/// A picture read for the clipboard, and whether it is a history item put back (left out of the history then).
pub type Picture = Arc<Mutex<Option<(ClipboardImage, bool)>>>;

pub fn copy(hwnd: HWND, path: &str, message: u32, kind: usize, picture: Picture) {
    let path = path.to_owned();
    let window = hwnd.0 as usize;
    on_thread("isle-shelf-copy", move || {
        if file_name(&path).to_ascii_lowercase().ends_with(".png")
            && let Some(image) = read_png(&path)
        {
            if let Ok(mut slot) = picture.lock() {
                *slot = Some((image, false));
            }
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(window as *mut _)),
                    message,
                    WPARAM(kind),
                    LPARAM(0),
                );
            }
            return;
        }
        unsafe {
            if OleInitialize(None).is_err() {
                return;
            }
            if let Some(data) = shell_data(&path)
                && OleSetClipboard(&data).is_ok()
            {
                // Rendered now, so the copy outlives this thread.
                let _ = OleFlushClipboard();
            }
            OleUninitialize();
        }
    });
}

/// Puts the PNG at `path` back on the clipboard, a history item: read on a thread, handed to the island's window.
pub fn copy_picture(hwnd: HWND, path: &Path, message: u32, kind: usize, picture: Picture) {
    let path = path.to_string_lossy().into_owned();
    let window = hwnd.0 as usize;
    on_thread("isle-clipboard-copy", move || {
        let Some(image) = read_png(&path) else {
            return;
        };
        if let Ok(mut slot) = picture.lock() {
            *slot = Some((image, true));
        }
        unsafe {
            let _ = PostMessageW(
                Some(HWND(window as *mut _)),
                message,
                WPARAM(kind),
                LPARAM(0),
            );
        }
    });
}

/// The PNG at `path`, and a bitmap of it (CF_DIB: 32 bits a pixel, rows from the bottom).
fn read_png(path: &str) -> Option<ClipboardImage> {
    let png = std::fs::read(path).ok()?;
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let decoder = factory
            .CreateDecoderFromFilename(
                &HSTRING::from(path),
                None,
                windows::Win32::Foundation::GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
        let (mut width, mut height) = (0u32, 0u32);
        converter.GetSize(&mut width, &mut height).ok()?;
        let stride = width.checked_mul(4)?;
        let size = stride.checked_mul(height)? as usize;
        let mut pixels = vec![0u8; size];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut pixels)
            .ok()?;
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: height as i32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: size as u32,
            ..Default::default()
        };
        let mut dib = Vec::with_capacity(size_of::<BITMAPINFOHEADER>() + size);
        dib.extend_from_slice(std::slice::from_raw_parts(
            (&raw const header).cast::<u8>(),
            size_of::<BITMAPINFOHEADER>(),
        ));
        for row in pixels.chunks_exact(stride as usize).rev() {
            dib.extend_from_slice(row);
        }
        Some(ClipboardImage { png, dib })
    }
}

/// Why a save into Downloads failed (downloads.js's words), or where the file went.
pub type Saved = std::result::Result<PathBuf, String>;

/// Why a file that left the Shelf can't be saved (GONE).
const GONE: &str = "It is no longer on the Shelf";
/// Names tried before giving up: "Photo.jpg", "Photo (2).jpg"… (MAX_NAMES).
const MAX_NAMES: usize = 999;

/// The user's Downloads folder, wherever Windows keeps it.
fn downloads() -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text.map(PathBuf::from)
    }
}

/// Copies the file at `path` into Downloads under its own name, numbered rather than over a file, on a thread of
/// its own (a large video never holds the island up); `done` hears how it went.
pub fn save_to_downloads(path: &str, done: impl FnOnce(Saved) + Send + 'static) {
    let path = path.to_owned();
    on_thread("isle-shelf-save", move || done(save(Path::new(&path))));
}

fn save(source: &Path) -> Saved {
    let mut input = std::fs::File::open(source).map_err(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            GONE.to_owned()
        } else {
            "It can\u{2019}t be read".to_owned()
        }
    })?;
    let dir = downloads().ok_or_else(|| "Downloads can\u{2019}t be written to".to_owned())?;
    std::fs::create_dir_all(&dir).map_err(|err| write_reason(&err))?;
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "File".into());
    for n in 1..=MAX_NAMES {
        let target = dir.join(numbered(&name, n));
        // Made new, or not at all: a name in use is skipped, and only a file this save made is ever deleted.
        let mut output = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(output) => output,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(write_reason(&err)),
        };
        return match io::copy(&mut input, &mut output) {
            Ok(_) => {
                keep_zone(source, &target);
                Ok(target)
            }
            Err(err) => {
                drop(output);
                let _ = std::fs::remove_file(&target);
                Err(if err.kind() == io::ErrorKind::NotFound {
                    GONE.to_owned()
                } else {
                    write_reason(&err)
                })
            }
        };
    }
    Err("Too many files of that name in Downloads".into())
}

/// The mark of a file come from elsewhere (its `Zone.Identifier` stream, as a phone's files have), kept on its copy:
/// a plain copy of the bytes leaves it behind.
fn keep_zone(source: &Path, target: &Path) {
    let zone = |path: &Path| {
        let mut stream = path.as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        stream
    };
    if let Ok(mark) = std::fs::read(zone(source)) {
        let _ = std::fs::write(zone(target), mark);
    }
}

/// Why Downloads can't take the file.
fn write_reason(err: &io::Error) -> String {
    // ERROR_HANDLE_DISK_FULL, ERROR_DISK_FULL.
    if matches!(err.raw_os_error(), Some(39 | 112)) || err.kind() == io::ErrorKind::StorageFull {
        "Not enough space in Downloads".into()
    } else if err.kind() == io::ErrorKind::PermissionDenied
        || err.kind() == io::ErrorKind::ReadOnlyFilesystem
    {
        "Downloads can\u{2019}t be written to".into()
    } else {
        err.to_string()
    }
}
