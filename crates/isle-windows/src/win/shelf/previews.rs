// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The shelf's previews and colours (gnome-extension/src/thumbnails.js), made on a thread of their own that lives
//! while there is work: a picture decoded small by Windows' imaging, cut to its middle square; a document's page or
//! a video's frame from Windows' own thumbnails (as GNOME asks the desktop's thumbnailers), a page kept whole on a
//! clear square; and with neither, the file's own icon from Windows, as Files shows it. Each is made once, at the
//! size the tile shows it, and only its pixels come back.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW, HBITMAP, HGDIOBJ,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA,
    IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_ICONONLY,
    SIIGBF_THUMBNAILONLY,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, Interface};

use crate::report::OnPanic;
use crate::shelf::{Kind, SAMPLE, file_name, vivid_color};

/// Pixels as Direct2D takes them: blue, green, red and alpha, alpha multiplied in, rows from the top.
#[derive(Default)]
pub struct Pixels {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// What a tile shows of a file.
pub enum Look {
    /// A picture, video frame or page: filling the square, or (`whole`) a page kept whole on a clear square.
    Picture { pixels: Pixels, whole: bool },
    /// The file's own icon, from Windows.
    Icon(Pixels),
    /// Nothing to show: the plain file sign stays.
    Nothing,
}

pub struct Made {
    pub uri: String,
    pub look: Look,
    /// Its colour for the drop light: a picture's or a video's main colour, else its kind's.
    pub color: [f64; 3],
}

/// What to make of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// A shelf tile's look: its picture, `picture` pixels square, else its icon `icon` pixels.
    Preview { picture: u32, icon: u32 },
    /// Its icon alone, this many pixels: a program's, or a file type's on a clipboard card.
    Icon(u32),
    /// A PNG decoded as it is: a clipboard card's thumbnail.
    Png,
}

struct Job {
    /// What the made thing is known by (a file's address, or a card's key).
    uri: String,
    path: String,
    what: What,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    made: Vec<Made>,
    running: bool,
}

/// The previews asked for and made; `message` (with `kind` as its wParam) tells the island's window of each.
pub struct Previews {
    window: usize,
    message: u32,
    kind: usize,
    queue: Arc<Mutex<Queue>>,
}

impl Previews {
    pub fn new(hwnd: HWND, message: u32, kind: usize) -> Self {
        Self {
            window: hwnd.0 as usize,
            message,
            kind,
            queue: Arc::default(),
        }
    }

    /// Makes `what` of the file at `path`, known by `uri`, unless it is on its way already.
    pub fn ask(&self, uri: &str, path: &str, what: What) {
        let Ok(mut queue) = self.queue.lock() else {
            return;
        };
        if queue.jobs.iter().any(|job| job.uri == uri) {
            return;
        }
        queue.jobs.push_back(Job {
            uri: uri.to_owned(),
            path: path.to_owned(),
            what,
        });
        if queue.running {
            return;
        }
        let (shared, window, message, kind) =
            (self.queue.clone(), self.window, self.message, self.kind);
        let started = std::thread::Builder::new()
            .name("isle-shelf-previews".into())
            .spawn(move || run(&shared, window, message, kind))
            .is_ok();
        queue.running = started;
    }

    /// What was made since last asked.
    pub fn take(&self) -> Vec<Made> {
        self.queue
            .lock()
            .map(|mut queue| std::mem::take(&mut queue.made))
            .unwrap_or_default()
    }

    /// Forgets jobs for files no longer wanted.
    pub fn keep_only(&self, wanted: impl Fn(&str) -> bool) {
        if let Ok(mut queue) = self.queue.lock() {
            queue.jobs.retain(|job| wanted(&job.uri));
            queue.made.retain(|made| wanted(&made.uri));
        }
    }
}

fn run(queue: &Mutex<Queue>, window: usize, message: u32, kind: usize) {
    // Stopped on an error, the next picture asked for starts a maker again.
    let _gone = OnPanic(|| {
        queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .running = false;
    });
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let factory: Option<IWICImagingFactory> =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() };
    loop {
        let job = {
            let Ok(mut queue) = queue.lock() else {
                break;
            };
            match queue.jobs.pop_front() {
                Some(job) => job,
                None => {
                    queue.running = false;
                    break;
                }
            }
        };
        let made = make(factory.as_ref(), &job);
        if let Ok(mut queue) = queue.lock() {
            queue.made.push(made);
        }
        unsafe {
            let _ = PostMessageW(
                Some(HWND(window as *mut _)),
                message,
                WPARAM(kind),
                LPARAM(0),
            );
        }
    }
    drop(factory);
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
}

/// What `job` asks for.
fn make(factory: Option<&IWICImagingFactory>, job: &Job) -> Made {
    let kind = Kind::of(file_name(&job.path));
    let (picture, icon) = match job.what {
        What::Preview { picture, icon } => (picture.max(1), icon.max(1)),
        What::Icon(size) => {
            let look = match shell_image(&job.path, size.max(1), SIIGBF_ICONONLY) {
                Some(pixels) => Look::Icon(pixels),
                None => Look::Nothing,
            };
            return Made {
                uri: job.uri.clone(),
                look,
                color: kind.color(),
            };
        }
        What::Png => {
            let look = factory
                .and_then(|factory| {
                    let source = decoded(factory, &job.path)?;
                    let (mut width, mut height) = (0u32, 0u32);
                    unsafe { source.GetSize(&mut width, &mut height).ok()? };
                    let mut data = vec![0u8; (width as usize) * (height as usize) * 4];
                    unsafe {
                        source
                            .CopyPixels(std::ptr::null(), width * 4, &mut data)
                            .ok()?;
                    }
                    Some(Look::Picture {
                        pixels: Pixels {
                            data,
                            width,
                            height,
                        },
                        whole: false,
                    })
                })
                .unwrap_or(Look::Nothing);
            return Made {
                uri: job.uri.clone(),
                look,
                color: kind.color(),
            };
        }
    };
    let fallback = kind.color();
    if let Some(factory) = factory {
        let source = (kind == Kind::Image)
            .then(|| decoded(factory, &job.path))
            .flatten()
            .or_else(|| {
                shell_image(&job.path, picture, SIIGBF_THUMBNAILONLY)
                    .and_then(|pixels| source_of(factory, &pixels))
            });
        let whole = !kind.fills();
        if let Some(pixels) = source.and_then(|s| square(factory, &s, picture, whole)) {
            // A page is mostly white: a document lights in its kind's colour (a PDF red, a spreadsheet green).
            let color = (!whole)
                .then(|| sample(factory, &pixels).and_then(|sample| vivid_color(&sample)))
                .flatten()
                .unwrap_or(fallback);
            return Made {
                uri: job.uri.clone(),
                look: Look::Picture { pixels, whole },
                color,
            };
        }
    }
    let look = match shell_image(&job.path, icon, SIIGBF_ICONONLY) {
        Some(pixels) => Look::Icon(pixels),
        None => Look::Nothing,
    };
    Made {
        uri: job.uri.clone(),
        look,
        color: fallback,
    }
}

/// The picture at `path`, decoded as it is read (Windows' imaging reads only as much as the scaler asks of it).
fn decoded(factory: &IWICImagingFactory, path: &str) -> Option<IWICBitmapSource> {
    unsafe {
        let decoder = factory
            .CreateDecoderFromFilename(
                &HSTRING::from(path),
                None,
                windows::Win32::Foundation::GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        premultiplied(factory, &frame.cast().ok()?)
    }
}

/// `source` in Direct2D's pixels.
fn premultiplied(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
) -> Option<IWICBitmapSource> {
    unsafe {
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                source,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
        converter.cast().ok()
    }
}

/// `pixels` as an imaging source, to scale.
fn source_of(factory: &IWICImagingFactory, pixels: &Pixels) -> Option<IWICBitmapSource> {
    unsafe {
        factory
            .CreateBitmapFromMemory(
                pixels.width,
                pixels.height,
                &GUID_WICPixelFormat32bppPBGRA,
                pixels.width * 4,
                &pixels.data,
            )
            .ok()?
            .cast()
            .ok()
    }
}

/// `source` `side` pixels square: its middle square, or (`whole`) all of it fitted on a clear square
/// (thumbnails.js's `_cut`).
fn square(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    side: u32,
    whole: bool,
) -> Option<Pixels> {
    let (mut width, mut height) = (0u32, 0u32);
    unsafe { source.GetSize(&mut width, &mut height).ok()? };
    if width == 0 || height == 0 {
        return None;
    }
    let shorter = if whole {
        width.max(height)
    } else {
        width.min(height)
    };
    let scale = f64::from(side) / f64::from(shorter);
    let least = if whole { 1 } else { side };
    let scaled = (
        ((f64::from(width) * scale).round() as u32).max(least),
        ((f64::from(height) * scale).round() as u32).max(least),
    );
    unsafe {
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(source, scaled.0, scaled.1, WICBitmapInterpolationModeFant)
            .ok()?;
        let mut data = vec![0u8; (side * side * 4) as usize];
        if whole {
            // The scaled picture in the middle of a clear square.
            let (w, h) = (scaled.0.min(side), scaled.1.min(side));
            let mut part = vec![0u8; (w * h * 4) as usize];
            scaler
                .CopyPixels(
                    &WICRect {
                        X: 0,
                        Y: 0,
                        Width: w as i32,
                        Height: h as i32,
                    },
                    w * 4,
                    &mut part,
                )
                .ok()?;
            let (x0, y0) = ((side - w) / 2, (side - h) / 2);
            for row in 0..h {
                let from = (row * w * 4) as usize;
                let to = (((y0 + row) * side + x0) * 4) as usize;
                data[to..to + (w * 4) as usize]
                    .copy_from_slice(&part[from..from + (w * 4) as usize]);
            }
        } else {
            scaler
                .CopyPixels(
                    &WICRect {
                        X: ((scaled.0 - side) / 2) as i32,
                        Y: ((scaled.1 - side) / 2) as i32,
                        Width: side as i32,
                        Height: side as i32,
                    },
                    side * 4,
                    &mut data,
                )
                .ok()?;
        }
        Some(Pixels {
            data,
            width: side,
            height: side,
        })
    }
}

/// `pixels` scaled to the colour sample's few pixels, as RGBA with alpha apart (colors.js samples at 12 × 12).
fn sample(factory: &IWICImagingFactory, pixels: &Pixels) -> Option<Vec<[u8; 4]>> {
    let source = source_of(factory, pixels)?;
    let side = SAMPLE as u32;
    unsafe {
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&source, side, side, WICBitmapInterpolationModeFant)
            .ok()?;
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
        let mut data = vec![0u8; (side * side * 4) as usize];
        converter
            .CopyPixels(std::ptr::null(), side * 4, &mut data)
            .ok()?;
        Some(
            data.as_chunks::<4>()
                .0
                .iter()
                .map(|bgra| [bgra[2], bgra[1], bgra[0], bgra[3]])
                .collect(),
        )
    }
}

/// Windows' own image of the file at `path`, `side` pixels at most: its thumbnail (`SIIGBF_THUMBNAILONLY`) or its
/// icon (`SIIGBF_ICONONLY`), as Explorer shows them.
fn shell_image(path: &str, side: u32, flags: SIIGBF) -> Option<Pixels> {
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let bitmap = factory
            .GetImage(
                SIZE {
                    cx: side as i32,
                    cy: side as i32,
                },
                flags,
            )
            .ok()?;
        let pixels = bitmap_pixels(bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        pixels
    }
}

/// A shell bitmap's pixels, from the top, alpha multiplied in. A thumbnail without any alpha (a photo's) is opaque.
fn bitmap_pixels(bitmap: HBITMAP) -> Option<Pixels> {
    unsafe {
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
        if width == 0 || height == 0 || width > 4096 || height > 4096 {
            return None;
        }
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                // Negative: rows from the top.
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut data = vec![0u8; (width * height * 4) as usize];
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
        } else {
            // Never a colour brighter than its alpha: Direct2D would add it, not blend it.
            for pixel in data.as_chunks_mut::<4>().0 {
                let alpha = pixel[3];
                for channel in &mut pixel[..3] {
                    *channel = (*channel).min(alpha);
                }
            }
        }
        Some(Pixels {
            data,
            width,
            height,
        })
    }
}
