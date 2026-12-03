// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the island is drawn with: one Direct3D device (the graphics card, or Windows' software one without it),
//! Direct2D on it, DirectWrite with Windows' own type (Segoe UI Variable, so the island reads as part of Windows),
//! and Windows' compositor, which puts the drawings on screen and moves them.
//!
//! The device can be lost: a driver updated or reset (TDR), the card removed, some laptops waking from sleep. Then
//! drawing fails, or Direct3D signals `removed`; `recover` makes the devices anew and hands them to the
//! compositor's graphics device (`SetRenderingDevice`), whose surfaces stay and are drawn again by their owners,
//! after each drops what it kept on the old device (icons, covers, pictures). Text and shapes' outlines belong to
//! no device and are kept.

use std::cell::Cell;

use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Composition::{CompositionDrawingSurface, CompositionGraphicsDevice, Compositor};
use windows::Win32::Foundation::{
    CloseHandle, D2DERR_RECREATE_TARGET, HANDLE, HMODULE, POINT, RECT,
};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_FACTORY_OPTIONS, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1DeviceContext5, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
    ID3D11Device4,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_AUTOMATIC_FONT_AXES_OPTICAL_SIZE, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_AXIS_TAG_WEIGHT, DWRITE_FONT_AXIS_VALUE, DWriteCreateFactory, IDWriteFactory6,
    IDWriteTextFormat3,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
    DXGI_ERROR_DRIVER_INTERNAL_ERROR, IDXGIDevice, IDXGIDevice3,
};
use windows::Win32::System::Threading::CreateEventW;
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositionGraphicsDeviceInterop, ICompositorInterop,
};
use windows::core::{Interface, Result, w};

pub struct Graphics {
    pub compositor: Compositor,
    pub device: CompositionGraphicsDevice,
    /// Direct2D's factory, kept to make the devices anew once they are lost.
    factory: ID2D1Factory1,
    /// The Direct3D device, and the drawing device on it the compositor's graphics device draws with.
    d3d: ID3D11Device,
    d2d: ID2D1Device,
    /// A context on it that draws nothing: for laying out (an alert's width) between frames.
    measuring: ID2D1DeviceContext5,
    pub write: IDWriteFactory6,
    /// Drawing found the device gone: it is made anew once the message on hand is done (`recover`).
    lost: Cell<bool>,
    /// Signalled by Direct3D as its device goes (where Windows can say so), so a resting island is drawn again
    /// too; and its registration with the device.
    removed: HANDLE,
    cookie: Option<u32>,
    /// The user's language, as Windows names it, ending in a nil (`locale`).
    locale: Vec<u16>,
}

impl Graphics {
    pub fn new(compositor: Compositor) -> Result<Self> {
        let factory: ID2D1Factory1 = unsafe {
            D2D1CreateFactory(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                Some(&D2D1_FACTORY_OPTIONS::default()),
            )?
        };
        let (d3d, d2d, measuring) = devices(&factory)?;
        let interop: ICompositorInterop = compositor.cast()?;
        let device = unsafe { interop.CreateGraphicsDevice(&d2d)? };
        let write: IDWriteFactory6 = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        // Auto-reset: each removal wakes the loop once.
        let removed = unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default();
        let mut graphics = Self {
            compositor,
            device,
            factory,
            d3d,
            d2d,
            measuring,
            write,
            lost: Cell::new(false),
            removed,
            cookie: None,
            locale: user_locale(),
        };
        graphics.watch();
        Ok(graphics)
    }

    /// Asks Direct3D to signal `removed` as this device goes (without it, a failed draw says so).
    fn watch(&mut self) {
        if self.removed.is_invalid() {
            return;
        }
        self.cookie = self
            .d3d
            .cast::<ID3D11Device4>()
            .ok()
            .and_then(|device| unsafe { device.RegisterDeviceRemovedEvent(self.removed) }.ok());
    }

    /// Whether it draws with Microsoft's software renderer: no graphics card (a virtual machine, a remote session
    /// without one), where Windows' compositor blurs nothing behind a window either.
    pub fn software(&self) -> bool {
        // Microsoft's vendor id: its Basic Render Driver and WARP.
        const MICROSOFT: u32 = 0x1414;
        let desc = self
            .d3d
            .cast::<IDXGIDevice>()
            .and_then(|device| unsafe { device.GetAdapter()?.GetDesc() });
        desc.is_ok_and(|desc| desc.VendorId == MICROSOFT)
    }

    /// The graphics card it draws with, as its driver names it (for a bug report).
    pub fn adapter_name(&self) -> String {
        self.d3d
            .cast::<IDXGIDevice>()
            .and_then(|device| unsafe { device.GetAdapter()?.GetDesc() })
            .map(|desc| {
                let end = desc
                    .Description
                    .iter()
                    .position(|&unit| unit == 0)
                    .unwrap_or(desc.Description.len());
                String::from_utf16_lossy(&desc.Description[..end])
                    .trim()
                    .to_owned()
            })
            .unwrap_or_default()
    }

    /// What the message loop waits on besides messages: the device's removal.
    pub fn removed(&self) -> Option<HANDLE> {
        (!self.removed.is_invalid()).then_some(self.removed)
    }

    /// Whether the device is lost: a draw failed for it, or Direct3D says it is gone.
    pub fn lost(&self) -> bool {
        self.lost.get() || unsafe { self.d3d.GetDeviceRemovedReason() }.is_err()
    }

    /// The devices made anew and given to the compositor, whose surfaces stay (their owners draw them again, after
    /// dropping what they kept on the old device).
    pub fn recover(&mut self) -> Result<()> {
        let (d3d, d2d, measuring) = devices(&self.factory)?;
        let interop: ICompositionGraphicsDeviceInterop = self.device.cast()?;
        unsafe { interop.SetRenderingDevice(&d2d)? };
        self.forget();
        self.d3d = d3d;
        self.d2d = d2d;
        self.measuring = measuring;
        self.lost.set(false);
        self.watch();
        Ok(())
    }

    /// The old device's removal no longer asked for.
    fn forget(&mut self) {
        if let Some(cookie) = self.cookie.take()
            && let Ok(device) = self.d3d.cast::<ID3D11Device4>()
        {
            unsafe { device.UnregisterDeviceRemoved(cookie) };
        }
    }

    /// A surface `width` × `height` pixels the compositor shows, drawn with `draw` now.
    pub fn surface(&self, width: u32, height: u32) -> Result<CompositionDrawingSurface> {
        self.device.CreateDrawingSurface(
            Size {
                Width: width.max(1) as f32,
                Height: height.max(1) as f32,
            },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )
    }

    /// Draws all of `surface` (cleared first) with `draw`, given a context whose origin is the surface's top left.
    pub fn draw(
        &self,
        surface: &CompositionDrawingSurface,
        draw: impl FnOnce(&ID2D1DeviceContext5),
    ) -> Result<()> {
        self.draw_part(surface, None, draw)
    }

    /// Draws `part` of `surface` (all of it without one), cleared first, with `draw`, given a context whose origin is
    /// still the surface's top left: what falls outside the part is left as it was. Only the part goes to the
    /// compositor, so a small change to a big surface costs it little.
    pub fn draw_part(
        &self,
        surface: &CompositionDrawingSurface,
        part: Option<RECT>,
        draw: impl FnOnce(&ID2D1DeviceContext5),
    ) -> Result<()> {
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut offset = POINT::default();
        let context: ID2D1DeviceContext = unsafe {
            interop.BeginDraw(part.as_ref().map(|part| part as *const RECT), &mut offset)
        }
        .map_err(|e| self.failed(e))?;
        // The context's origin is the part's top left (at `offset` in Windows' own surface): the surface's is
        // up and left of it by the part's.
        let (left, top) = part.map_or((0, 0), |part| (part.left, part.top));
        let context: ID2D1DeviceContext5 = match context.cast() {
            Ok(context) => context,
            Err(e) => {
                // Begun, so ended: the surface is never left mid-draw.
                let _ = unsafe { interop.EndDraw() };
                return Err(e);
            }
        };
        unsafe {
            context.SetTransform(&windows_numerics::Matrix3x2::translation(
                (offset.x - left) as f32,
                (offset.y - top) as f32,
            ));
            // Nothing drawn outside the part (cleared included: Windows' surface may share its texture).
            if let Some(part) = part {
                context.PushAxisAlignedClip(
                    &D2D_RECT_F {
                        left: part.left as f32,
                        top: part.top as f32,
                        right: part.right as f32,
                        bottom: part.bottom as f32,
                    },
                    D2D1_ANTIALIAS_MODE_ALIASED,
                );
            }
            context.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }
        draw(&context);
        if part.is_some() {
            unsafe { context.PopAxisAlignedClip() };
        }
        unsafe { interop.EndDraw() }.map_err(|e| self.failed(e))
    }

    /// A draw's failure: the device lost, if that is why (made anew once the message on hand is done).
    fn failed(&self, error: windows::core::Error) -> windows::core::Error {
        let gone = [
            DXGI_ERROR_DEVICE_REMOVED,
            DXGI_ERROR_DEVICE_RESET,
            DXGI_ERROR_DEVICE_HUNG,
            DXGI_ERROR_DRIVER_INTERNAL_ERROR,
            D2DERR_RECREATE_TARGET,
        ]
        .contains(&error.code());
        if gone || unsafe { self.d3d.GetDeviceRemovedReason() }.is_err() {
            if !self.lost.get() {
                crate::report::trouble(&format!(
                    "The graphics device was lost ({:#010x}); drawing started again",
                    error.code().0
                ));
            }
            self.lost.set(true);
        }
        error
    }

    /// `measure` with a context that draws nothing, for what lays out without drawing.
    pub fn measure(&self, measure: impl FnOnce(&ID2D1DeviceContext5)) -> Result<()> {
        measure(&self.measuring);
        Ok(())
    }

    /// The island at rest: what Direct2D and Direct3D keep for drawing (layers, gradients, scratch textures)
    /// given back; made again as the next frame needs it.
    pub fn trim(&self) {
        unsafe {
            self.d2d.ClearResources(0);
            if let Ok(dxgi) = self.d3d.cast::<IDXGIDevice3>() {
                dxgi.Trim();
            }
        }
    }

    /// Resizes `surface` to `width` × `height` pixels, keeping it.
    pub fn resize(
        &self,
        surface: &CompositionDrawingSurface,
        width: u32,
        height: u32,
    ) -> Result<()> {
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        unsafe {
            interop.Resize(windows::Win32::Foundation::SIZE {
                cx: width.max(1) as i32,
                cy: height.max(1) as i32,
            })
        }
    }

    /// Windows' own text (Segoe UI Variable, as Windows 11's Settings) at `size` pixels and `weight`.
    pub fn system_text(&self, size: f32, weight: f32) -> Result<IDWriteTextFormat3> {
        let axes = [DWRITE_FONT_AXIS_VALUE {
            axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
            value: weight,
        }];
        unsafe {
            self.write.CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                &axes,
                size,
                self.locale(),
            )
        }
    }

    /// The island's text at `size` pixels and `weight` (300 to 700; 600 is its semibold): Windows 11's own type,
    /// Segoe UI Variable, as the taskbar's clock and Settings are set, so the island reads as part of Windows. Its
    /// cut for the size (small, text or display) is the font's own to pick (its optical size).
    pub fn text(&self, size: f32, weight: f32) -> Result<IDWriteTextFormat3> {
        let axes = [DWRITE_FONT_AXIS_VALUE {
            axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
            value: weight,
        }];
        unsafe {
            let format = self.write.CreateTextFormat(
                w!("Segoe UI Variable"),
                None,
                &axes,
                size,
                self.locale(),
            )?;
            format.SetAutomaticFontAxes(DWRITE_AUTOMATIC_FONT_AXES_OPTICAL_SIZE)?;
            Ok(format)
        }
    }

    /// The user's language (Windows' own setting, "en-US" without one): what Windows takes the font for letters
    /// its own lacks (Chinese, Japanese, Korean, Arabic...) by, so each script looks as the user's Windows shows it.
    pub fn locale(&self) -> windows::core::PCWSTR {
        windows::core::PCWSTR(self.locale.as_ptr())
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        self.forget();
        if !self.removed.is_invalid() {
            let _ = unsafe { CloseHandle(self.removed) };
        }
    }
}

/// The user's language ("id-ID", "ja-JP"), ending in a nil; "en-US" where Windows has none to say.
fn user_locale() -> Vec<u16> {
    // LOCALE_NAME_MAX_LENGTH.
    let mut name = [0u16; 85];
    let length = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut name) };
    match usize::try_from(length) {
        Ok(length) if length > 1 => name[..length].to_vec(),
        _ => "en-US\0".encode_utf16().collect(),
    }
}

/// The Direct3D device, Direct2D's on it, and a context that only measures.
fn devices(factory: &ID2D1Factory1) -> Result<(ID3D11Device, ID2D1Device, ID2D1DeviceContext5)> {
    let d3d = d3d_device()?;
    let dxgi: IDXGIDevice = d3d.cast()?;
    let d2d = unsafe { factory.CreateDevice(&dxgi)? };
    let measuring: ID2D1DeviceContext5 = unsafe {
        d2d.CreateDeviceContext(
            windows::Win32::Graphics::Direct2D::D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
        )?
    }
    .cast()?;
    Ok((d3d, d2d, measuring))
}

/// The graphics card's Direct3D device, or Windows' own software one (WARP) where there is none or it fails.
fn d3d_device() -> Result<ID3D11Device> {
    let make = |kind: D3D_DRIVER_TYPE| -> Result<ID3D11Device> {
        let mut device = None;
        unsafe {
            D3D11CreateDevice(
                None,
                kind,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
        }
        device.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))
    };
    make(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| make(D3D_DRIVER_TYPE_WARP))
}
