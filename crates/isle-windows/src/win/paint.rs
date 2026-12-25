// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL,
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, D2D1_COMBINE_MODE_UNION,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, ID2D1DeviceContext5, ID2D1Geometry,
    ID2D1LinearGradientBrush, ID2D1PathGeometry, ID2D1RenderTarget, ID2D1SvgDocument,
    ID2D1SvgGlyphStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, IDWriteTextFormat3, IDWriteTextLayout1,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Interface, Result};
use windows_numerics::{Matrix3x2, Vector2};

use super::graphics::Graphics;
use crate::shape::{Outline, Step};
use crate::{look, rim};

thread_local! {
    /// Whether what is drawn now is the island's (`as_island`).
    static ISLAND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While held, what is drawn is the island's: its colours as a contrast theme shows them (`look::themed`), while
/// one is on. Only the island's: Settings has the theme's colours of its own.
pub struct Island(bool);

impl Island {
    pub fn begin() -> Self {
        Self(ISLAND.replace(true))
    }
}

impl Drop for Island {
    fn drop(&mut self) {
        ISLAND.set(self.0);
    }
}

/// Draws with `draw` in its colours as they are, on the island too: what must stay as it is (a code to scan).
pub fn as_is<R>(draw: impl FnOnce() -> R) -> R {
    let was = ISLAND.replace(false);
    let drawn = draw();
    ISLAND.set(was);
    drawn
}

/// `color` as it is drawn now: on the island under a contrast theme, the theme's (`look::themed`).
pub fn shown(color: D2D1_COLOR_F) -> D2D1_COLOR_F {
    if !ISLAND.get() {
        return color;
    }
    let [r, g, b] = crate::look::themed([color.r, color.g, color.b].map(f64::from));
    D2D1_COLOR_F {
        r: r as f32,
        g: g as f32,
        b: b as f32,
        a: color.a,
    }
}

/// A brush of `color` as it is drawn now (`shown`).
pub fn solid(
    context: &ID2D1DeviceContext5,
    color: D2D1_COLOR_F,
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush> {
    unsafe { context.CreateSolidColorBrush(&shown(color), None) }
}

pub fn color(r: f64, g: f64, b: f64, a: f64) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32,
        g: g as f32,
        b: b as f32,
        a: a as f32,
    }
}

pub const WHITE: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

/// The outline as a Direct2D geometry.
pub fn geometry(context: &ID2D1DeviceContext5, outline: &Outline) -> Result<ID2D1PathGeometry> {
    let point = |x: f64, y: f64| Vector2 {
        x: x as f32,
        y: y as f32,
    };
    unsafe {
        let factory = context.GetFactory()?;
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        let mut open = false;
        for step in outline.steps() {
            match step {
                Step::Move(x, y) => {
                    sink.BeginFigure(point(x, y), D2D1_FIGURE_BEGIN_FILLED);
                    open = true;
                }
                Step::Line(x, y) => sink.AddLine(point(x, y)),
                Step::Arc {
                    to,
                    radius,
                    clockwise,
                } => {
                    if radius > 0.01 {
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: point(to.0, to.1),
                            size: D2D_SIZE_F {
                                width: radius as f32,
                                height: radius as f32,
                            },
                            rotationAngle: 0.0,
                            sweepDirection: if clockwise {
                                D2D1_SWEEP_DIRECTION_CLOCKWISE
                            } else {
                                D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                            },
                            arcSize: D2D1_ARC_SIZE_SMALL,
                        });
                    } else {
                        sink.AddLine(point(to.0, to.1));
                    }
                }
                Step::Close => {
                    if open {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        open = false;
                    }
                }
            }
        }
        sink.Close()?;
        // A split pill's capsules still joined as they part: what joins them united with them, one outline (its
        // rim drawn round the whole, never across a join). Only over the parting's 320 ms.
        let necks = outline.fitted().necks(NECK_POINTS);
        if necks.is_empty() {
            return Ok(path);
        }
        let joins = factory.CreatePathGeometry()?;
        let sink = joins.Open()?;
        for neck in &necks {
            let mut points = neck.iter().map(|&(x, y)| point(x, y));
            if let Some(first) = points.next() {
                sink.BeginFigure(first, D2D1_FIGURE_BEGIN_FILLED);
                for p in points {
                    sink.AddLine(p);
                }
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
        }
        sink.Close()?;
        let united = factory.CreatePathGeometry()?;
        let sink = united.Open()?;
        path.CombineWithGeometry(&joins, D2D1_COMBINE_MODE_UNION, None, 0.25, &sink)?;
        sink.Close()?;
        Ok(united)
    }
}

/// How many points along each of a split pill's joins as they part (`Outline::necks`).
const NECK_POINTS: usize = 24;

/// Everything `draw` draws, kept within `mask` and at `opacity`.
pub fn within(
    context: &ID2D1DeviceContext5,
    mask: &ID2D1Geometry,
    opacity: f64,
    draw: impl FnOnce(),
) {
    // The layer only as big as the mask (Direct2D's layer is the size of its bounds: the whole surface, else).
    let bounds = unsafe { mask.GetBounds(None) }.unwrap_or(D2D_RECT_F {
        left: -1e6,
        top: -1e6,
        right: 1e6,
        bottom: 1e6,
    });
    // The parameters hold a reference to the mask that nothing else releases: it is let go once the layer is
    // popped, or every frame would keep one more geometry alive.
    let parameters = D2D1_LAYER_PARAMETERS1 {
        contentBounds: bounds,
        geometricMask: std::mem::ManuallyDrop::new(Some(mask.clone())),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: opacity.clamp(0.0, 1.0) as f32,
        opacityBrush: std::mem::ManuallyDrop::new(None),
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
    };
    unsafe { context.PushLayer(&parameters, None) };
    draw();
    unsafe { context.PopLayer() };
    drop(std::mem::ManuallyDrop::into_inner(parameters.geometricMask));
}

/// Fills `shape` with `fill`.
pub fn fill(
    context: &ID2D1DeviceContext5,
    shape: &ID2D1Geometry,
    fill: D2D1_COLOR_F,
) -> Result<()> {
    unsafe {
        let brush = solid(context, fill)?;
        context.FillGeometry(shape, &brush, None);
    }
    Ok(())
}

/// `rgb` from alpha `alphas.0` at y `from` to `alphas.1` at y `to` (pixels), each kept past its end.
fn fade(
    context: &ID2D1DeviceContext5,
    rgb: [f64; 3],
    alphas: (f64, f64),
    (from, to): (f64, f64),
) -> Result<ID2D1LinearGradientBrush> {
    let stop = |position: f32, alpha: f64| D2D1_GRADIENT_STOP {
        position,
        color: shown(color(rgb[0], rgb[1], rgb[2], alpha)),
    };
    let stops = [stop(0.0, alphas.0), stop(1.0, alphas.1)];
    unsafe {
        let target: ID2D1RenderTarget = context.cast()?;
        let collection =
            target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        context.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    x: 0.0,
                    y: from as f32,
                },
                endPoint: Vector2 {
                    x: 0.0,
                    y: to as f32,
                },
            },
            None,
            &collection,
        )
    }
}

/// Glass's light falling in over `shape`: white, `alpha` at y `from`, gone by `to` (pixels).
pub fn sheen(
    context: &ID2D1DeviceContext5,
    shape: &ID2D1Geometry,
    alpha: f64,
    from: f64,
    to: f64,
) -> Result<()> {
    if alpha <= 0.0 || to <= from {
        return Ok(());
    }
    unsafe {
        let brush = fade(context, [1.0; 3], (alpha, 0.0), (from, to))?;
        context.FillGeometry(shape, &brush, None);
    }
    Ok(())
}

/// A rim of light: its colour, its alpha at the `top` and the `bottom` of the gradient running from `from` to `to`
/// (y, pixels), and no rim above `skip` (the screen's top edge, which a notch runs along).
pub struct Rim {
    pub rgb: [f64; 3],
    pub top: f64,
    pub bottom: f64,
    pub from: f64,
    pub to: f64,
    pub skip: f64,
}

/// A hairline just inside `shape`'s edge, as `rim` says.
pub fn rim(
    context: &ID2D1DeviceContext5,
    shape: &ID2D1Geometry,
    rim: &Rim,
    scale: f64,
) -> Result<()> {
    let Rim {
        rgb,
        top,
        bottom,
        from,
        to,
        skip,
    } = *rim;
    unsafe {
        let brush = fade(context, rgb, (top, bottom), (from, to))?;
        // Twice as wide, kept within the shape: one pixel inside its edge, as GNOME's.
        context.PushAxisAlignedClip(
            &D2D_RECT_F {
                left: -1e6,
                top: skip as f32,
                right: 1e6,
                bottom: 1e6,
            },
            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
        within(context, shape, 1.0, || {
            context.DrawGeometry(shape, &brush, (2.0 * scale) as f32, None)
        });
        context.PopAxisAlignedClip();
    }
    Ok(())
}

/// `outline`'s edge as glass catches the light (`look::edge_light`), `strength` its alpha where it faces it.
pub fn glass_edge(
    context: &ID2D1DeviceContext5,
    outline: &Outline,
    strength: f64,
    scale: f64,
) -> Result<()> {
    let level = |depth, out| strength * look::edge_light(depth, out, scale);
    along(
        context,
        &rim::sprite(outline, look::EDGE_REACH * scale, level),
    )
}

/// The glass's mask (`glass::brush`): solid where the glass is, white as much as what is behind it gathers there.
pub fn glass_mask(context: &ID2D1DeviceContext5, outline: &Outline, scale: f64) -> Result<()> {
    let shape = geometry(context, outline)?.cast()?;
    fill(context, &shape, color(0.0, 0.0, 0.0, 1.0))?;
    let level = |depth, _| look::gathered(depth, scale);
    along(context, &rim::sprite(outline, look::BEZEL * scale, level))
}

/// Draws what runs along an edge, each pixel of `sprite` on its own (or all along a straight part).
fn along(context: &ID2D1DeviceContext5, sprite: &rim::Sprite) -> Result<()> {
    if sprite.pixels.is_empty() {
        return Ok(());
    }
    let rect = |x: &rim::Band, y: &rim::Band, placed: bool| {
        let run = |band: &rim::Band| match placed {
            true => (band.at as f32, (band.at + band.length) as f32),
            false => (band.cell as f32, (band.cell + band.cells) as f32),
        };
        let ((left, right), (top, bottom)) = (run(x), run(y));
        D2D_RECT_F {
            left,
            top,
            right,
            bottom,
        }
    };
    unsafe {
        let bitmap = context.CreateBitmap(
            D2D_SIZE_U {
                width: sprite.width,
                height: sprite.height,
            },
            Some(sprite.pixels.as_ptr().cast()),
            sprite.width * 4,
            &D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            },
        )?;
        for row in &sprite.rows {
            for column in &sprite.columns {
                context.DrawBitmap(
                    &bitmap,
                    Some(&rect(column, row, true)),
                    1.0,
                    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    Some(&rect(column, row, false)),
                    None,
                );
            }
        }
    }
    Ok(())
}

/// A line of text laid out in `format`, `spacing` pixels between letters (CSS letter-spacing).
#[derive(Clone)]
pub struct Text {
    pub layout: IDWriteTextLayout1,
    pub width: f64,
    pub height: f64,
    /// From the top of the line to its baseline.
    pub baseline: f64,
}

impl Text {
    /// The room its last letter leaves after its ink, in pixels (DirectWrite's overhang past the layout's box,
    /// which starts at the line's left and is as wide as its most).
    pub fn ink_after(&self) -> f64 {
        unsafe {
            let most = f64::from(self.layout.GetMaxWidth());
            self.layout.GetOverhangMetrics().map_or(0.0, |overhang| {
                self.width - (most + f64::from(overhang.right))
            })
        }
    }

    pub fn new(
        graphics: &Graphics,
        words: &str,
        format: &IDWriteTextFormat3,
        spacing: f64,
    ) -> Result<Self> {
        let wide: Vec<u16> = words.encode_utf16().collect();
        unsafe {
            let layout: IDWriteTextLayout1 = graphics
                .write
                .CreateTextLayout(&wide, format, 1e5, 1e5)?
                .cast()?;
            if spacing != 0.0 {
                // Split between both sides of each letter, as the browser and St do.
                let half = (spacing / 2.0) as f32;
                layout.SetCharacterSpacing(
                    half,
                    half,
                    0.0,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: wide.len() as u32,
                    },
                )?;
            }
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let mut lines = [Default::default(); 1];
            let mut count = 0;
            let _ = layout.GetLineMetrics(Some(&mut lines), &mut count);
            Ok(Self {
                layout,
                width: f64::from(metrics.widthIncludingTrailingWhitespace),
                height: f64::from(metrics.height),
                baseline: f64::from(lines[0].baseline),
            })
        }
    }

    /// As `new`, cut short with "…" past `width` pixels, on one line.
    pub fn fitted(
        graphics: &Graphics,
        words: &str,
        format: &IDWriteTextFormat3,
        spacing: f64,
        width: f64,
    ) -> Result<Self> {
        use windows::Win32::Graphics::DirectWrite::{
            DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
        };
        let text = Self::new(graphics, words, format, spacing)?;
        if text.width <= width {
            return Ok(text);
        }
        unsafe {
            text.layout.SetMaxWidth(width as f32)?;
            text.layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let sign = graphics.write.CreateEllipsisTrimmingSign(&text.layout)?;
            text.layout.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                &sign,
            )?;
        }
        Ok(Self { width, ..text })
    }

    /// As `new`, wrapped by word at `width` pixels, breaking a word too long for a line (Pango's WORD_CHAR).
    pub fn wrapped(
        graphics: &Graphics,
        words: &str,
        format: &IDWriteTextFormat3,
        spacing: f64,
        width: f64,
    ) -> Result<Self> {
        use windows::Win32::Graphics::DirectWrite::DWRITE_WORD_WRAPPING_EMERGENCY_BREAK;
        let text = Self::new(graphics, words, format, spacing)?;
        unsafe {
            text.layout.SetMaxWidth(width as f32)?;
            text.layout
                .SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            text.layout.GetMetrics(&mut metrics)?;
            Ok(Self {
                width: f64::from(metrics.widthIncludingTrailingWhitespace),
                height: f64::from(metrics.height),
                ..text
            })
        }
    }

    /// Draws it with its top left at (`x`, `y`), in `ink`.
    pub fn draw(
        &self,
        context: &ID2D1DeviceContext5,
        x: f64,
        y: f64,
        ink: D2D1_COLOR_F,
    ) -> Result<()> {
        unsafe {
            let brush = solid(context, ink)?;
            context.DrawTextLayout(
                Vector2 {
                    x: x as f32,
                    y: y as f32,
                },
                &self.layout,
                &brush,
                None::<&ID2D1SvgGlyphStyle>,
                0,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        Ok(())
    }
}

/// One of Isle's icons (its SVG file, white), `size` pixels square.
pub fn icon(context: &ID2D1DeviceContext5, svg: &str, size: f64) -> Result<ID2D1SvgDocument> {
    unsafe {
        let stream = SHCreateMemStream(Some(svg.as_bytes()))
            .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_OUTOFMEMORY))?;
        let document = context.CreateSvgDocument(
            &stream,
            D2D_SIZE_F {
                width: 16.0,
                height: 16.0,
            },
        )?;
        let _ = size;
        Ok(document)
    }
}

/// Draws `draw` scaled by `scale` about (`x`, `y`).
pub fn scaled(context: &ID2D1DeviceContext5, x: f64, y: f64, scale: f64, draw: impl FnOnce()) {
    if (scale - 1.0).abs() < 1e-4 {
        draw();
        return;
    }
    unsafe {
        let mut before = Matrix3x2::default();
        context.GetTransform(&mut before);
        let (x, y, s) = (x as f32, y as f32, scale as f32);
        let about = Matrix3x2 {
            m11: s,
            m12: 0.0,
            m21: 0.0,
            m22: s,
            m31: x - s * x,
            m32: y - s * y,
        };
        context.SetTransform(&(about * before));
        draw();
        context.SetTransform(&before);
    }
}

/// Draws `icon` (16 units square) `size` pixels square with its top left at (`x`, `y`), at `opacity`.
pub fn draw_icon(
    context: &ID2D1DeviceContext5,
    icon: &ID2D1SvgDocument,
    x: f64,
    y: f64,
    size: f64,
    opacity: f64,
) {
    unsafe {
        let mut before = Matrix3x2::default();
        context.GetTransform(&mut before);
        let k = (size / 16.0) as f32;
        context.SetTransform(
            &(Matrix3x2 {
                m11: k,
                m12: 0.0,
                m21: 0.0,
                m22: k,
                m31: x as f32,
                m32: y as f32,
            } * before),
        );
        // Wholly opaque, no layer at all; else one only as big as the icon (its 16 units, and one round them).
        if opacity >= 0.999 {
            context.DrawSvgDocument(icon);
            context.SetTransform(&before);
            return;
        }
        let around = D2D_RECT_F {
            left: -1.0,
            top: -1.0,
            right: 17.0,
            bottom: 17.0,
        };
        context.PushLayer(
            &D2D1_LAYER_PARAMETERS1 {
                contentBounds: around,
                geometricMask: std::mem::ManuallyDrop::new(None),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: opacity.clamp(0.0, 1.0) as f32,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            },
            None,
        );
        context.DrawSvgDocument(icon);
        context.PopLayer();
        context.SetTransform(&before);
    }
}

/// A rounded rectangle filled with `fill`.
pub fn pill(
    context: &ID2D1DeviceContext5,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    radius: f64,
    fill: D2D1_COLOR_F,
) -> Result<()> {
    use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
    unsafe {
        let brush = solid(context, fill)?;
        context.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: left as f32,
                    top: top as f32,
                    right: (left + width) as f32,
                    bottom: (top + height) as f32,
                },
                radiusX: radius as f32,
                radiusY: radius as f32,
            },
            &brush,
        );
    }
    Ok(())
}

/// A cover (PNG or JPEG bytes) as a Direct2D bitmap on `context`'s device, decoded by Windows' imaging.
pub fn cover(
    context: &ID2D1DeviceContext5,
    bytes: &[u8],
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1Bitmap1> {
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
    };
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeMedianCut,
        )?;
        context.CreateBitmapFromWicBitmap(&converter, None)
    }
}

/// `bitmap` filling a rounded square `size` pixels at (`x`, `y`), cropped to its middle as a cover is.
pub fn draw_cover(
    context: &ID2D1DeviceContext5,
    bitmap: &windows::Win32::Graphics::Direct2D::ID2D1Bitmap1,
    x: f64,
    y: f64,
    size: f64,
    radius: f64,
    opacity: f64,
) -> Result<()> {
    draw_cover_in(context, bitmap, [x, y, size, size], radius, opacity)
}

/// `bitmap` filling a rounded rectangle (left, top, width, height in pixels), cropped to its middle as a cover is.
pub fn draw_cover_in(
    context: &ID2D1DeviceContext5,
    bitmap: &windows::Win32::Graphics::Direct2D::ID2D1Bitmap1,
    [x, y, width, height]: [f64; 4],
    radius: f64,
    opacity: f64,
) -> Result<()> {
    use windows::Win32::Graphics::Direct2D::{
        D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BRUSH_PROPERTIES, D2D1_EXTEND_MODE_CLAMP as CLAMP,
        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_ROUNDED_RECT,
    };
    unsafe {
        let pixels = bitmap.GetPixelSize();
        let (w, h) = (
            f64::from(pixels.width.max(1)),
            f64::from(pixels.height.max(1)),
        );
        let k = (width / w).max(height / h);
        let (dx, dy) = (x - (w * k - width) / 2.0, y - (h * k - height) / 2.0);
        let brush = context.CreateBitmapBrush(
            bitmap,
            Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: CLAMP,
                extendModeY: CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
            }),
            Some(&D2D1_BRUSH_PROPERTIES {
                opacity: opacity as f32,
                transform: Matrix3x2 {
                    m11: k as f32,
                    m12: 0.0,
                    m21: 0.0,
                    m22: k as f32,
                    m31: dx as f32,
                    m32: dy as f32,
                },
            }),
        )?;
        context.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x as f32,
                    top: y as f32,
                    right: (x + width) as f32,
                    bottom: (y + height) as f32,
                },
                radiusX: radius as f32,
                radiusY: radius as f32,
            },
            &brush,
        );
    }
    Ok(())
}

/// An icon's SVG drawn white, whatever colour its file paints it (the symbolic ones are grey, for GTK to recolour).
pub fn white_svg(svg: &str) -> String {
    svg.replace("#2e3436", "#ffffff")
        .replace("#000000", "#ffffff")
}

/// A text format.
pub type Format = IDWriteTextFormat3;

/// A rounded rectangle's edge, a pixel wide, in `ink`.
pub fn outline_pill(
    context: &ID2D1DeviceContext5,
    [left, top, width, height]: [f64; 4],
    radius: f64,
    ink: D2D1_COLOR_F,
    scale: f64,
) -> Result<()> {
    use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
    let half = scale / 2.0;
    unsafe {
        let brush = solid(context, ink)?;
        context.DrawRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: (left + half) as f32,
                    top: (top + half) as f32,
                    right: (left + width - half) as f32,
                    bottom: (top + height - half) as f32,
                },
                radiusX: radius as f32,
                radiusY: radius as f32,
            },
            &brush,
            scale as f32,
            None,
        );
    }
    Ok(())
}

/// A small chevron pointing down, `size` its half-width, centred on (`x`, `y`): a choice's sign.
pub fn chevron(
    context: &ID2D1DeviceContext5,
    x: f64,
    y: f64,
    size: f64,
    ink: D2D1_COLOR_F,
    scale: f64,
) -> Result<()> {
    unsafe {
        let brush = solid(context, ink)?;
        let a = Vector2 {
            x: (x - size) as f32,
            y: (y - size / 2.0) as f32,
        };
        let b = Vector2 {
            x: x as f32,
            y: (y + size / 2.0) as f32,
        };
        let c = Vector2 {
            x: (x + size) as f32,
            y: (y - size / 2.0) as f32,
        };
        context.DrawLine(a, b, &brush, scale as f32, None);
        context.DrawLine(b, c, &brush, scale as f32, None);
    }
    Ok(())
}

/// A ring `radius` pixels round its line's middle at (`cx`, `cy`), `line` wide: its track all round in `track`,
/// and `fraction` of it from the top, clockwise, in `ink`, its ends round (widgets.js's Ring).
#[allow(clippy::too_many_arguments)]
pub fn ring(
    context: &ID2D1DeviceContext5,
    cx: f64,
    cy: f64,
    radius: f64,
    line: f64,
    fraction: f64,
    ink: D2D1_COLOR_F,
    track: D2D1_COLOR_F,
) -> Result<()> {
    use windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_END_OPEN;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ARC_SIZE_LARGE, D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE, D2D1_STROKE_STYLE_PROPERTIES1,
    };
    unsafe {
        if track.a > 0.0 {
            let brush = solid(context, track)?;
            context.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 {
                        x: cx as f32,
                        y: cy as f32,
                    },
                    radiusX: radius as f32,
                    radiusY: radius as f32,
                },
                &brush,
                line as f32,
                None,
            );
        }
        let fraction = fraction.clamp(0.0, 1.0);
        if fraction <= 0.0005 {
            return Ok(());
        }
        let brush = solid(context, ink)?;
        let factory = context.GetFactory()?;
        let factory1: windows::Win32::Graphics::Direct2D::ID2D1Factory1 = factory.cast()?;
        let style = factory1.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                ..Default::default()
            },
            None,
        )?;
        if fraction >= 0.9995 {
            context.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 {
                        x: cx as f32,
                        y: cy as f32,
                    },
                    radiusX: radius as f32,
                    radiusY: radius as f32,
                },
                &brush,
                line as f32,
                &style,
            );
            return Ok(());
        }
        let angle = fraction * std::f64::consts::TAU;
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        sink.BeginFigure(
            Vector2 {
                x: cx as f32,
                y: (cy - radius) as f32,
            },
            D2D1_FIGURE_BEGIN_FILLED,
        );
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: Vector2 {
                x: (cx + radius * angle.sin()) as f32,
                y: (cy - radius * angle.cos()) as f32,
            },
            size: D2D_SIZE_F {
                width: radius as f32,
                height: radius as f32,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: if fraction > 0.5 {
                D2D1_ARC_SIZE_LARGE
            } else {
                D2D1_ARC_SIZE_SMALL
            },
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;
        context.DrawGeometry(&path, &brush, line as f32, &style);
    }
    Ok(())
}

/// A clock's hand `length` pixels from (`cx`, `cy`) towards where `fraction` of the way round from the top is,
/// `line` thick with round ends.
pub fn hand(
    context: &ID2D1DeviceContext5,
    cx: f64,
    cy: f64,
    length: f64,
    line: f64,
    fraction: f64,
    ink: D2D1_COLOR_F,
) -> Result<()> {
    use windows::Win32::Graphics::Direct2D::{
        D2D1_CAP_STYLE_ROUND, D2D1_STROKE_STYLE_PROPERTIES1, ID2D1Factory1,
    };
    let angle = fraction.clamp(0.0, 1.0) * std::f64::consts::TAU;
    unsafe {
        let brush = solid(context, ink)?;
        let factory: ID2D1Factory1 = context.GetFactory()?.cast()?;
        let style = factory.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                ..Default::default()
            },
            None,
        )?;
        context.DrawLine(
            Vector2 {
                x: cx as f32,
                y: cy as f32,
            },
            Vector2 {
                x: (cx + length * angle.sin()) as f32,
                y: (cy - length * angle.cos()) as f32,
            },
            &brush,
            line as f32,
            &style,
        );
    }
    Ok(())
}

/// A filled circle `radius` pixels round (`cx`, `cy`).
pub fn circle(
    context: &ID2D1DeviceContext5,
    cx: f64,
    cy: f64,
    radius: f64,
    fill: D2D1_COLOR_F,
) -> Result<()> {
    use windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE;
    unsafe {
        let brush = solid(context, fill)?;
        context.FillEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 {
                    x: cx as f32,
                    y: cy as f32,
                },
                radiusX: radius as f32,
                radiusY: radius as f32,
            },
            &brush,
        );
    }
    Ok(())
}

/// The gradients' brushes made so far, on the Direct2D device they were made on: one for each pair of colours (at full
/// strength, rounded to 8 bits), each moved and faded to where it is used.
struct Gradients {
    device: usize,
    brushes: HashMap<[u8; 8], ID2D1LinearGradientBrush>,
}

thread_local! {
    static GRADIENTS: RefCell<Gradients> = RefCell::new(Gradients {
        device: 0,
        brushes: HashMap::new(),
    });
}

/// More pairs than any frame draws: past it (eases that ran through many), they are made anew as needed.
const GRADIENTS_KEPT: usize = 256;

/// A brush fading from `top` at `from` to `bottom` at `to`; None where both are clear.
fn linear(
    context: &ID2D1DeviceContext5,
    from: (f64, f64),
    to: (f64, f64),
    top: D2D1_COLOR_F,
    bottom: D2D1_COLOR_F,
) -> Result<Option<ID2D1LinearGradientBrush>> {
    let (top, bottom) = (shown(top), shown(bottom));
    // Their common strength as the brush's opacity, so a fade keeps the same brush.
    let opacity = top.a.max(bottom.a);
    if opacity <= 0.0 {
        return Ok(None);
    }
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let full = |c: D2D1_COLOR_F| [byte(c.r), byte(c.g), byte(c.b), byte(c.a / opacity)];
    let (top, bottom) = (full(top), full(bottom));
    let key = [
        top[0], top[1], top[2], top[3], bottom[0], bottom[1], bottom[2], bottom[3],
    ];
    unsafe {
        let device = context.GetDevice()?.as_raw() as usize;
        let brush = GRADIENTS.with_borrow_mut(|cache| -> Result<ID2D1LinearGradientBrush> {
            // Another device (the last one lost): its brushes can't draw on this one.
            if cache.device != device || cache.brushes.len() >= GRADIENTS_KEPT {
                cache.brushes.clear();
                cache.device = device;
            }
            if let Some(brush) = cache.brushes.get(&key) {
                return Ok(brush.clone());
            }
            let rgba = |[r, g, b, a]: [u8; 4]| {
                color(
                    f64::from(r) / 255.0,
                    f64::from(g) / 255.0,
                    f64::from(b) / 255.0,
                    f64::from(a) / 255.0,
                )
            };
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: rgba(top),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: rgba(bottom),
                },
            ];
            let target: ID2D1RenderTarget = context.cast()?;
            let collection = target.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let brush = context.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default(),
                None,
                &collection,
            )?;
            cache.brushes.insert(key, brush.clone());
            Ok(brush)
        })?;
        brush.SetStartPoint(Vector2 {
            x: from.0 as f32,
            y: from.1 as f32,
        });
        brush.SetEndPoint(Vector2 {
            x: to.0 as f32,
            y: to.1 as f32,
        });
        brush.SetOpacity(opacity);
        Ok(Some(brush))
    }
}

/// A rounded rectangle filled top to bottom from `top` to `bottom` (an alert's badge, lit from the top).
pub fn gradient_pill(
    context: &ID2D1DeviceContext5,
    bounds: [f64; 4],
    radius: f64,
    top: D2D1_COLOR_F,
    bottom: D2D1_COLOR_F,
) -> Result<()> {
    let [left, y, _, height] = bounds;
    fill_fading(
        context,
        bounds,
        radius,
        ((left, y), (left, y + height)),
        (top, bottom),
    )
}

/// A rounded rectangle going from `from` to `to` across the part of its width between `span.0` and `span.1`
/// (each 0 at its left, 1 at its right), `from` before it and `to` after.
pub fn sideways_pill(
    context: &ID2D1DeviceContext5,
    bounds: [f64; 4],
    radius: f64,
    span: (f64, f64),
    (from, to): (D2D1_COLOR_F, D2D1_COLOR_F),
) -> Result<()> {
    let [left, y, width, _] = bounds;
    fill_fading(
        context,
        bounds,
        radius,
        ((left + width * span.0, y), (left + width * span.1, y)),
        (from, to),
    )
}

/// A rounded rectangle filled from `colors.0` at `ends.0` to `colors.1` at `ends.1`.
fn fill_fading(
    context: &ID2D1DeviceContext5,
    [left, y, width, height]: [f64; 4],
    radius: f64,
    (from, to): ((f64, f64), (f64, f64)),
    (top, bottom): (D2D1_COLOR_F, D2D1_COLOR_F),
) -> Result<()> {
    use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
    let Some(brush) = linear(context, from, to, top, bottom)? else {
        return Ok(());
    };
    unsafe {
        context.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: left as f32,
                    top: y as f32,
                    right: (left + width) as f32,
                    bottom: (y + height) as f32,
                },
                radiusX: radius as f32,
                radiusY: radius as f32,
            },
            &brush,
        );
    }
    Ok(())
}
