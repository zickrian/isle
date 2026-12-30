// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Native Direct2D + Mica Wallpaper Gallery window.
//!
//! Layout follows the visual specification (sidebar, hero preview, drag-and-drop import zone,
//! responsive virtualized grid/list, bottom fit/display/apply bar) while strictly reusing Isle's
//! original `settings_window::palette()`, Windows 11 Mica backdrop, dark/light/high-contrast themes,
//! `Graphics::system_text()`, `paint`, and `Icons`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1,
    D2D1_DASH_STYLE_DASH, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    ID2D1Bitmap1, ID2D1DeviceContext5, ID2D1RenderTarget,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetSystemMetrics, HICON, IDC_ARROW, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED, LoadCursorW,
    LoadIconW, LoadImageW, MINMAXINFO, RegisterClassExW, SM_CXSMICON, SM_CYSMICON, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow, WM_CHAR, WM_CLOSE,
    WM_DESTROY, WM_DPICHANGED, WM_DROPFILES, WM_DWMCOLORIZATIONCOLORCHANGED, WM_ERASEBKGND,
    WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_SETTINGCHANGE, WM_SIZE, WM_THEMECHANGED, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP,
    WS_OVERLAPPEDWINDOW,
};
use windows::core::{Interface, PCWSTR, Result, w};
use windows_numerics::Vector2;

use super::graphics::Graphics;
use super::icons::Icons;
use super::menu::{MenuEntry, PopupMenu};
use super::pages::Rect;
use super::paint::{self, Text, color};
use super::settings_window::{self, Palette};
use super::wallpaper::{DisplayTarget, ThumbPixels};
use crate::wallpaper::{
    self, LibraryFilter, ViewMode, WallpaperFit, WallpaperItem, WallpaperLibrary,
};

const SIDEBAR_W: f64 = 208.0;
const NAV_H: f64 = 34.0;
const NAV_GAP: f64 = 2.0;
const PAD: f64 = 20.0;
const CARD_R: f64 = 6.0;
const THUMB_R: f64 = 8.0;
const HERO_H: f64 = 166.0;
const FOOT_H: f64 = 52.0;
const GRID_GAP: f64 = 10.0;
const LIST_ROW_H: f64 = 56.0;
pub const DEFAULT_W: f64 = 980.0;
pub const DEFAULT_H: f64 = 660.0;
const MIN_W: i32 = 760;
const MIN_H: i32 = 520;
const BAR_W: f64 = 3.0;
const BAR_EDGE: f64 = 5.0;

#[derive(Debug, Clone, PartialEq)]
enum Hit {
    NavAll,
    NavFavs,
    NavRecent,
    NavFolder(String),
    RemoveFolder(String),
    AddFolder,
    OpenSettings,
    Import,
    Search,
    DisplayDropdown,
    ViewGrid,
    ViewList,
    HeroFav,
    DownloadCloud(String),
    Dropzone,
    Item(String),
    ItemFav(String),
    FitDropdown,
    SmoothToggle,
    Apply,
}

#[derive(Debug, Clone)]
pub enum GalleryAsk {
    None,
    AddFolder,
    RemoveFolder(String),
    Import,
    DownloadCloud(WallpaperItem),
    ToggleFav(PathBuf),
    Apply {
        path: PathBuf,
        monitor_id: Option<String>,
        fit: WallpaperFit,
    },
    SetFit(WallpaperFit),
    SetViewMode(ViewMode),
    ToggleSmooth(bool),
    OpenSettings,
}

pub struct WallpaperGallery {
    pub hwnd: HWND,
    _target: DesktopWindowTarget,
    visual: SpriteVisual,
    surface: CompositionDrawingSurface,
    size: (u32, u32),
    mica: bool,
    icons: Icons,
    filter: LibraryFilter,
    query: String,
    search_focused: bool,
    selected_key: Option<String>,
    selected_display: usize,
    scroll: f64,
    max_scroll: f64,
    sidebar_scroll: f64,
    sidebar_max_scroll: f64,
    last_cols: usize,
    last_cell_step: f64,
    last_view_h: f64,
    hover: Option<Hit>,
    hits: RefCell<Vec<(Rect, Hit)>>,
    bitmaps: RefCell<HashMap<String, ID2D1Bitmap1>>,
    menu: Option<(GalleryMenuKind, PopupMenu)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GalleryMenuKind {
    Display,
    Fit,
}

impl WallpaperGallery {
    pub fn open(graphics: &Graphics, owner: Option<HWND>) -> Result<Self> {
        let instance = unsafe { GetModuleHandleW(None)? };
        let class = w!("IsleWallpaperGallery");
        let icon_name = PCWSTR(std::ptr::without_provenance(1));
        let small = unsafe {
            LoadImageW(
                Some(instance.into()),
                icon_name,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_DEFAULTCOLOR | LR_SHARED,
            )
            .map(|h| HICON(h.0))
            .unwrap_or_default()
        };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(gallery_proc),
            hInstance: instance.into(),
            hIcon: unsafe { LoadIconW(Some(instance.into()), icon_name).unwrap_or_default() },
            hIconSm: small,
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
            lpszClassName: class,
            ..Default::default()
        };
        unsafe { RegisterClassExW(&wc) };

        let (x, y, width, height) = settings_window::placed_window((DEFAULT_W, DEFAULT_H));
        // WS_EX_NOREDIRECTIONBITMAP matches IsleSettings: prevents the opaque white GDI redirection
        // bitmap from obscuring Windows 11 Mica and hiding dark-mode white text/surfaces.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                class,
                w!("Isle \u{2014} Wallpapers"),
                WS_OVERLAPPEDWINDOW,
                x,
                y,
                width,
                height,
                owner,
                None,
                Some(instance.into()),
                None,
            )?
        };
        unsafe {
            DragAcceptFiles(hwnd, true);
        }
        let interop: ICompositorDesktopInterop = graphics.compositor.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let surface = graphics.surface(1, 1)?;
        let visual = graphics.compositor.CreateSpriteVisual()?;
        let brush = graphics
            .compositor
            .CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        visual.SetBrush(&brush)?;
        target.SetRoot(&visual)?;

        let mut win = Self {
            hwnd,
            _target: target,
            visual,
            surface,
            size: (1, 1),
            mica: false,
            icons: Icons::default(),
            filter: LibraryFilter::All,
            query: String::new(),
            search_focused: false,
            selected_key: None,
            selected_display: 0,
            scroll: 0.0,
            max_scroll: 0.0,
            sidebar_scroll: 0.0,
            sidebar_max_scroll: 0.0,
            last_cols: 4,
            last_cell_step: 100.0,
            last_view_h: 240.0,
            hover: None,
            hits: RefCell::default(),
            bitmaps: RefCell::default(),
            menu: None,
        };
        win.theme();
        win.resize(graphics)?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
        Ok(win)
    }

    pub fn close(&self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    pub fn focus_existing(&self) {
        unsafe {
            if windows::Win32::UI::WindowsAndMessaging::IsIconic(self.hwnd).as_bool() {
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                    self.hwnd,
                    windows::Win32::UI::WindowsAndMessaging::SW_RESTORE,
                );
            }
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub fn theme(&mut self) {
        self.mica = settings_window::apply_mica_and_theme(self.hwnd);
    }

    fn scale(&self) -> f64 {
        f64::from(unsafe { GetDpiForWindow(self.hwnd) }.max(96)) / 96.0
    }

    pub fn resize(&mut self, graphics: &Graphics) -> Result<()> {
        let mut rect = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut rect)? };
        let size = (
            (rect.right - rect.left).max(1) as u32,
            (rect.bottom - rect.top).max(1) as u32,
        );
        if size != self.size {
            self.size = size;
            graphics.resize(&self.surface, size.0, size.1)?;
            self.visual.SetSize(Vector2 {
                x: size.0 as f32,
                y: size.1 as f32,
            })?;
        }
        Ok(())
    }

    pub fn sync_thumbs(
        &self,
        context: &ID2D1DeviceContext5,
        thumbs: &HashMap<String, Option<ThumbPixels>>,
    ) {
        let mut map = self.bitmaps.borrow_mut();
        for (key, maybe) in thumbs {
            if let Some(px) = maybe
                && !map.contains_key(key)
            {
                let props = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                    ..Default::default()
                };
                if let Ok(bmp) = unsafe {
                    context.CreateBitmap(
                        D2D_SIZE_U {
                            width: px.width,
                            height: px.height,
                        },
                        Some(px.data.as_ptr().cast()),
                        px.width * 4,
                        &props,
                    )
                } {
                    map.insert(key.clone(), bmp);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        graphics: &Graphics,
        library: &WallpaperLibrary,
        items: &[WallpaperItem],
        displays: &[DisplayTarget],
        thumbs: &HashMap<String, Option<ThumbPixels>>,
        hydrating: &std::collections::HashSet<String>,
        hydrate_error: Option<&(String, String)>,
        smooth_transition: bool,
        scanning: bool,
    ) -> Vec<WallpaperItem> {
        let s = self.scale();
        let w = f64::from(self.size.0);
        let h = f64::from(self.size.1);
        let dark = settings_window::dark_mode();
        let pal = settings_window::palette(dark, settings_window::accent());
        let indices = wallpaper::filter_items(items, library, &self.filter, &self.query);

        if self.selected_key.is_none()
            && let Some(&first) = indices.first()
        {
            self.selected_key = Some(items[first].key.clone());
        }
        let selected_item = self
            .selected_key
            .as_deref()
            .and_then(|k| items.iter().find(|i| i.key == k))
            .or_else(|| indices.first().map(|&idx| &items[idx]));

        let mut needed = Vec::new();
        if let Some(sel) = selected_item
            && !thumbs.contains_key(&sel.key)
            && !sel.missing
            && !sel.cloud_only
        {
            needed.push(sel.clone());
        }

        let mica = self.mica;
        let surface = self.surface.clone();
        let _ = graphics.draw(&surface, |ctx| {
            self.sync_thumbs(ctx, thumbs);
            self.hits.borrow_mut().clear();

            if !mica {
                fill_rect(ctx, [0.0, 0.0, w, h], 0.0, pal.background);
            }

            // Left sidebar matching Isle Settings' navigation column.
            let sb_w = SIDEBAR_W * s;
            self.draw_sidebar(ctx, graphics, pal, s, sb_w, h, library, items);

            // Hairline divider separating sidebar and main canvas.
            fill_rect(ctx, [sb_w, 0.0, 1.0, h], 0.0, pal.separator);

            // Main content area.
            let main_x = sb_w + PAD * s;
            let main_w = (w - main_x - PAD * s).max(240.0);
            let mut y = 18.0 * s;

            // Header: title + subtitle left, primary accent "Import Wallpaper" button right.
            let import_w = 152.0 * s;
            let import_h = 32.0 * s;
            let import_rect =
                Rect::new(main_x + main_w - import_w, y + 4.0 * s, import_w, import_h);
            self.draw_accent_button(
                ctx,
                graphics,
                pal,
                s,
                import_rect,
                "Import Wallpaper",
                Some("isle-upload"),
                Hit::Import,
            );
            draw_text(
                ctx,
                graphics,
                "Wallpapers",
                24.0 * s,
                600.0,
                main_x,
                y,
                main_w - import_w - 12.0 * s,
                pal.text,
            );
            draw_text(
                ctx,
                graphics,
                "Manage and apply wallpapers for your displays.",
                12.5 * s,
                400.0,
                main_x,
                y + 30.0 * s,
                main_w - import_w - 12.0 * s,
                pal.secondary,
            );
            y += 58.0 * s;

            // Toolbar: Search input | Display selector dropdown | Grid / List segmented toggle.
            let bar_h = 32.0 * s;
            let toggle_w = 68.0 * s;
            let disp_w = (166.0 * s).min(main_w * 0.34);
            let toggle_rect = Rect::new(main_x + main_w - toggle_w, y, toggle_w, bar_h);
            let disp_rect = Rect::new(toggle_rect.x - 8.0 * s - disp_w, y, disp_w, bar_h);
            let search_rect = Rect::new(
                main_x,
                y,
                (disp_rect.x - main_x - 8.0 * s).max(120.0),
                bar_h,
            );

            self.draw_search_box(ctx, graphics, pal, s, search_rect);
            let disp_label = displays
                .get(self.selected_display)
                .or_else(|| displays.first())
                .map(|d| d.label.as_str())
                .unwrap_or("All displays");
            self.draw_dropdown(
                ctx,
                graphics,
                pal,
                s,
                disp_rect,
                disp_label,
                Hit::DisplayDropdown,
            );
            self.draw_view_toggle(ctx, pal, s, toggle_rect, library.view_mode);
            y += bar_h + 14.0 * s;

            // Hero row: selected preview (~65%) + dashed dropzone (~35%).
            let hero_h = HERO_H * s;
            let drop_w = (main_w * 0.34).clamp(170.0 * s, 260.0 * s);
            let preview_rect = Rect::new(main_x, y, main_w - drop_w - 12.0 * s, hero_h);
            let drop_rect = Rect::new(preview_rect.right() + 12.0 * s, y, drop_w, hero_h);
            self.draw_hero_preview(
                ctx,
                graphics,
                pal,
                s,
                preview_rect,
                selected_item,
                library,
                hydrating,
                hydrate_error,
            );
            self.draw_dropzone(ctx, graphics, pal, s, drop_rect);
            y += hero_h + 14.0 * s;

            // Bottom action bar reserved area.
            let foot_h = FOOT_H * s;
            let foot_y = h - foot_h;
            fill_rect(ctx, [sb_w, foot_y, w - sb_w, 1.0], 0.0, pal.separator);

            // Virtualized Gallery Grid or List.
            let view_rect = Rect::new(main_x, y, main_w, (foot_y - y - 10.0 * s).max(60.0));
            self.last_view_h = view_rect.h;
            if indices.is_empty() {
                self.max_scroll = 0.0;
                self.scroll = 0.0;
                let (title, sub) = if scanning {
                    (
                        "Scanning folders\u{2026}",
                        "Discovering supported image files",
                    )
                } else if !self.query.trim().is_empty() {
                    ("No matches", "Try a different search term")
                } else if matches!(self.filter, LibraryFilter::Favourites) {
                    (
                        "No favourites yet",
                        "Click the heart icon on any wallpaper to save it here",
                    )
                } else {
                    (
                        "No wallpapers yet",
                        "Add a folder from the sidebar or import images above",
                    )
                };
                let (mx, my) = view_rect.middle();
                self.draw_sym_icon(
                    ctx,
                    "isle-image",
                    mx - 14.0 * s,
                    my - 30.0 * s,
                    28.0 * s,
                    pal.secondary,
                    0.6,
                );
                draw_text_centered(
                    ctx,
                    graphics,
                    title,
                    14.0 * s,
                    600.0,
                    mx,
                    my + 4.0 * s,
                    view_rect.w - 32.0 * s,
                    pal.text,
                );
                draw_text_centered(
                    ctx,
                    graphics,
                    sub,
                    12.0 * s,
                    400.0,
                    mx,
                    my + 24.0 * s,
                    view_rect.w - 32.0 * s,
                    pal.secondary,
                );
            } else {
                match library.view_mode {
                    ViewMode::Grid => {
                        self.draw_grid(
                            ctx,
                            graphics,
                            pal,
                            s,
                            view_rect,
                            items,
                            &indices,
                            library,
                            thumbs,
                            hydrating,
                            &mut needed,
                        );
                    }
                    ViewMode::List => {
                        self.draw_list(
                            ctx,
                            graphics,
                            pal,
                            s,
                            view_rect,
                            items,
                            &indices,
                            library,
                            thumbs,
                            hydrating,
                            &mut needed,
                        );
                    }
                }
                if self.max_scroll > 0.5 {
                    draw_scrollbar(
                        ctx,
                        pal,
                        s,
                        view_rect.right() + 6.0 * s,
                        view_rect.y,
                        view_rect.h,
                        self.scroll,
                        self.max_scroll,
                    );
                }
            }

            // Bottom bar: Wallpaper fit | Apply to | Smooth transition | Apply wallpaper.
            let by = foot_y + (foot_h - 32.0 * s) / 2.0;
            let apply_w = 142.0 * s;
            let apply_rect = Rect::new(main_x + main_w - apply_w, by, apply_w, 32.0 * s);
            let left_limit = apply_rect.x - 10.0 * s;

            let mut bx = main_x;
            if main_w >= 640.0 * s {
                draw_text(
                    ctx,
                    graphics,
                    "Wallpaper fit",
                    12.0 * s,
                    400.0,
                    bx,
                    by + 7.0 * s,
                    84.0 * s,
                    pal.secondary,
                );
                bx += 80.0 * s;
            }
            let fit_rect = Rect::new(bx, by + 1.0 * s, 94.0 * s, 30.0 * s);
            self.draw_dropdown(
                ctx,
                graphics,
                pal,
                s,
                fit_rect,
                library.fit.label(),
                Hit::FitDropdown,
            );
            bx = fit_rect.right() + 12.0 * s;

            if bx + 180.0 * s < left_limit {
                if main_w >= 640.0 * s {
                    draw_text(
                        ctx,
                        graphics,
                        "Apply to",
                        12.0 * s,
                        400.0,
                        bx,
                        by + 7.0 * s,
                        56.0 * s,
                        pal.secondary,
                    );
                    bx += 52.0 * s;
                }
                let disp_rect2 = Rect::new(
                    bx,
                    by + 1.0 * s,
                    (140.0 * s).min(left_limit - bx - 4.0 * s),
                    30.0 * s,
                );
                self.draw_dropdown(
                    ctx,
                    graphics,
                    pal,
                    s,
                    disp_rect2,
                    disp_label,
                    Hit::DisplayDropdown,
                );
                bx = disp_rect2.right() + 12.0 * s;
            }

            if bx + 48.0 * s < left_limit {
                let sw_rect = Rect::new(bx, by + 6.0 * s, 40.0 * s, 20.0 * s);
                self.draw_switch(ctx, pal, s, sw_rect, smooth_transition, Hit::SmoothToggle);
                let label_w = left_limit - sw_rect.right() - 10.0 * s;
                if label_w > 60.0 * s {
                    draw_text(
                        ctx,
                        graphics,
                        "Smooth transition",
                        12.0 * s,
                        400.0,
                        sw_rect.right() + 8.0 * s,
                        by + 7.0 * s,
                        label_w,
                        pal.secondary,
                    );
                }
            }

            self.draw_accent_button(
                ctx,
                graphics,
                pal,
                s,
                apply_rect,
                "Apply wallpaper",
                Some("isle-check-symbolic"),
                Hit::Apply,
            );

            // Isle-native themed dropdown menu overlay (drawn last on top of everything).
            if let Some((_, ref mut popup)) = self.menu {
                popup.draw(ctx, graphics, &self.icons, pal, w, h, s);
            }
        });
        needed
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sidebar(
        &mut self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        sb_w: f64,
        h: f64,
        library: &WallpaperLibrary,
        items: &[WallpaperItem],
    ) {
        let x = 10.0 * s;
        let iw = sb_w - 20.0 * s;
        let mut y = 16.0 * s;

        draw_text(
            ctx,
            graphics,
            "Wallpapers",
            12.0 * s,
            600.0,
            x + 8.0 * s,
            y,
            iw,
            pal.secondary,
        );
        y += 24.0 * s;

        let nav_items = [
            (
                "All Wallpapers",
                "isle-image",
                LibraryFilter::All,
                items.len(),
                Hit::NavAll,
            ),
            (
                "Favourites",
                "isle-heart",
                LibraryFilter::Favourites,
                library.favourites.len(),
                Hit::NavFavs,
            ),
            (
                "Recently used",
                "isle-clock-symbolic",
                LibraryFilter::Recent,
                library.recent.len(),
                Hit::NavRecent,
            ),
        ];
        for (label, icon, filt, count, hit) in nav_items {
            let r = Rect::new(x, y, iw, NAV_H * s);
            let active = self.filter == filt;
            self.draw_nav_row(
                ctx,
                graphics,
                pal,
                s,
                r,
                label,
                icon,
                Some(count),
                active,
                hit,
            );
            y += (NAV_H + NAV_GAP) * s;
        }

        y += 14.0 * s;
        draw_text(
            ctx,
            graphics,
            "Wallpaper Folders",
            11.5 * s,
            600.0,
            x + 8.0 * s,
            y,
            iw,
            pal.secondary,
        );
        y += 22.0 * s;

        // Scrollable folders region above the bottom Settings button.
        let list_bottom = h - 54.0 * s;
        let list_h = (list_bottom - y).max(40.0 * s);
        let row_step = (NAV_H + NAV_GAP) * s;
        let total_h = library.folders.len() as f64 * row_step + 38.0 * s;
        self.sidebar_max_scroll = (total_h - list_h).max(0.0);
        self.sidebar_scroll = self.sidebar_scroll.clamp(0.0, self.sidebar_max_scroll);

        unsafe {
            ctx.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: 0.0,
                    top: y as f32,
                    right: sb_w as f32,
                    bottom: list_bottom as f32,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
        let mut fy = y - self.sidebar_scroll;
        for folder in &library.folders {
            let r = Rect::new(x, fy, iw, NAV_H * s);
            if r.bottom() >= y && r.y <= list_bottom {
                let active = self.filter == LibraryFilter::Folder(folder.clone());
                let count = wallpaper::folder_count(items, folder);
                let label = wallpaper::folder_label(folder);
                self.draw_nav_row(
                    ctx,
                    graphics,
                    pal,
                    s,
                    r,
                    &label,
                    "isle-folder",
                    Some(count),
                    active,
                    Hit::NavFolder(folder.clone()),
                );
                let hovered = self.hover.as_ref().is_some_and(|hv| {
                    hv == &Hit::NavFolder(folder.clone())
                        || hv == &Hit::RemoveFolder(folder.clone())
                });
                if hovered {
                    let xr = Rect::new(r.right() - 24.0 * s, r.y + 7.0 * s, 20.0 * s, 20.0 * s);
                    fill_rect(ctx, [xr.x, xr.y, xr.w, xr.h], 4.0 * s, pal.nav_hover);
                    self.draw_sym_icon(
                        ctx,
                        "isle-close-symbolic",
                        xr.x + 5.0 * s,
                        xr.y + 5.0 * s,
                        10.0 * s,
                        pal.text,
                        0.72,
                    );
                    self.hits
                        .borrow_mut()
                        .push((xr, Hit::RemoveFolder(folder.clone())));
                }
            }
            fy += row_step;
        }
        let add_r = Rect::new(x, fy + 6.0 * s, iw, 32.0 * s);
        if add_r.bottom() >= y && add_r.y <= list_bottom {
            self.draw_secondary_button(
                ctx,
                graphics,
                pal,
                s,
                add_r,
                "Add folder",
                Some("isle-plus-symbolic"),
                Hit::AddFolder,
            );
        }
        unsafe { ctx.PopAxisAlignedClip() };
        if self.sidebar_max_scroll > 0.5 {
            draw_scrollbar(
                ctx,
                pal,
                s,
                sb_w - BAR_EDGE * s,
                y,
                list_h,
                self.sidebar_scroll,
                self.sidebar_max_scroll,
            );
        }

        // Bottom Settings button.
        let set_r = Rect::new(x, h - 46.0 * s, iw, 32.0 * s);
        self.draw_nav_row(
            ctx,
            graphics,
            pal,
            s,
            set_r,
            "Settings",
            "isle-settings",
            None,
            false,
            Hit::OpenSettings,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_nav_row(
        &self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        rect: Rect,
        label: &str,
        icon: &'static str,
        count: Option<usize>,
        active: bool,
        hit: Hit,
    ) {
        let hovered = self.hover.as_ref() == Some(&hit);
        if active {
            fill_rect(
                ctx,
                [rect.x, rect.y, rect.w, rect.h],
                CARD_R * s,
                pal.nav_on,
            );
            // Windows 11 Settings style vertical accent indicator bar.
            let bar_h = 16.0 * s;
            fill_rect(
                ctx,
                [
                    rect.x + 2.0 * s,
                    rect.y + (rect.h - bar_h) / 2.0,
                    3.0 * s,
                    bar_h,
                ],
                1.5 * s,
                pal.accent,
            );
        } else if hovered {
            fill_rect(
                ctx,
                [rect.x, rect.y, rect.w, rect.h],
                CARD_R * s,
                pal.nav_hover,
            );
        }
        let icon_s = 15.0 * s;
        if active {
            self.draw_sym_icon(
                ctx,
                icon,
                rect.x + 12.0 * s,
                rect.y + (rect.h - icon_s) / 2.0,
                icon_s,
                pal.accent,
                1.0,
            );
        } else {
            self.draw_sym_icon(
                ctx,
                icon,
                rect.x + 12.0 * s,
                rect.y + (rect.h - icon_s) / 2.0,
                icon_s,
                pal.secondary,
                0.92,
            );
        }
        let count_room = if count.is_some() { 34.0 * s } else { 8.0 * s };
        draw_text(
            ctx,
            graphics,
            label,
            12.5 * s,
            if active { 600.0 } else { 400.0 },
            rect.x + 34.0 * s,
            rect.y + 8.0 * s,
            rect.w - 34.0 * s - count_room,
            if active { pal.text } else { pal.secondary },
        );
        if let Some(n) = count {
            draw_text_right(
                ctx,
                graphics,
                &n.to_string(),
                11.5 * s,
                400.0,
                rect.right() - 10.0 * s,
                rect.y + 9.0 * s,
                pal.secondary,
            );
        }
        self.hits.borrow_mut().push((rect, hit));
    }

    fn draw_search_box(
        &self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        rect: Rect,
    ) {
        fill_rect(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            CARD_R * s,
            pal.control,
        );
        let border = if self.search_focused {
            pal.accent
        } else {
            pal.separator
        };
        let _ = paint::outline_pill(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            CARD_R * s,
            border,
            if self.search_focused { 1.5 } else { 1.0 },
        );
        self.draw_sym_icon(
            ctx,
            "isle-search",
            rect.x + 10.0 * s,
            rect.y + (rect.h - 14.0 * s) / 2.0,
            14.0 * s,
            pal.secondary,
            0.85,
        );
        let (text, col) = if self.query.is_empty() {
            ("Search wallpapers\u{2026}", pal.secondary)
        } else {
            (self.query.as_str(), pal.text)
        };
        draw_text(
            ctx,
            graphics,
            text,
            12.5 * s,
            400.0,
            rect.x + 30.0 * s,
            rect.y + 7.0 * s,
            rect.w - 38.0 * s,
            col,
        );
        self.hits.borrow_mut().push((rect, Hit::Search));
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_dropdown(
        &self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        rect: Rect,
        label: &str,
        hit: Hit,
    ) {
        let hovered = self.hover.as_ref() == Some(&hit);
        fill_rect(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            CARD_R * s,
            if hovered { pal.nav_on } else { pal.control },
        );
        let _ = paint::outline_pill(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            CARD_R * s,
            pal.separator,
            1.0,
        );
        draw_text(
            ctx,
            graphics,
            label,
            12.0 * s,
            400.0,
            rect.x + 10.0 * s,
            rect.y + 7.0 * s,
            rect.w - 28.0 * s,
            pal.text,
        );
        self.draw_sym_icon(
            ctx,
            "isle-chevron-down-symbolic",
            rect.right() - 18.0 * s,
            rect.y + (rect.h - 12.0 * s) / 2.0,
            12.0 * s,
            pal.secondary,
            0.9,
        );
        self.hits.borrow_mut().push((rect, hit));
    }

    fn draw_view_toggle(
        &self,
        ctx: &ID2D1DeviceContext5,
        pal: Palette,
        s: f64,
        rect: Rect,
        mode: ViewMode,
    ) {
        fill_rect(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            CARD_R * s,
            pal.control,
        );
        let _ = paint::outline_pill(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            CARD_R * s,
            pal.separator,
            1.0,
        );
        let half = (rect.w - 6.0 * s) / 2.0;
        let g_rect = Rect::new(rect.x + 2.0 * s, rect.y + 2.0 * s, half, rect.h - 4.0 * s);
        let l_rect = Rect::new(
            g_rect.right() + 2.0 * s,
            rect.y + 2.0 * s,
            half,
            rect.h - 4.0 * s,
        );
        if mode == ViewMode::Grid {
            fill_rect(
                ctx,
                [g_rect.x, g_rect.y, g_rect.w, g_rect.h],
                4.0 * s,
                pal.accent,
            );
        } else {
            fill_rect(
                ctx,
                [l_rect.x, l_rect.y, l_rect.w, l_rect.h],
                4.0 * s,
                pal.accent,
            );
        }
        let icon_s = 14.0 * s;
        let g_rgb = if mode == ViewMode::Grid {
            pal.on_accent
        } else {
            pal.secondary
        };
        let l_rgb = if mode == ViewMode::List {
            pal.on_accent
        } else {
            pal.secondary
        };
        self.icons.draw_colored(
            ctx,
            "isle-grid",
            g_rect.x + (g_rect.w - icon_s) / 2.0,
            g_rect.y + (g_rect.h - icon_s) / 2.0,
            icon_s,
            1.0,
            [g_rgb.r as f64, g_rgb.g as f64, g_rgb.b as f64],
        );
        self.icons.draw_colored(
            ctx,
            "isle-list",
            l_rect.x + (l_rect.w - icon_s) / 2.0,
            l_rect.y + (l_rect.h - icon_s) / 2.0,
            icon_s,
            1.0,
            [l_rgb.r as f64, l_rgb.g as f64, l_rgb.b as f64],
        );
        let mut h = self.hits.borrow_mut();
        h.push((g_rect, Hit::ViewGrid));
        h.push((l_rect, Hit::ViewList));
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_hero_preview(
        &self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        rect: Rect,
        item: Option<&WallpaperItem>,
        library: &WallpaperLibrary,
        hydrating: &std::collections::HashSet<String>,
        hydrate_error: Option<&(String, String)>,
    ) {
        let radius = THUMB_R * s;
        fill_rect(ctx, [rect.x, rect.y, rect.w, rect.h], radius, pal.card);
        let _ = paint::outline_pill(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            radius,
            pal.separator,
            1.0,
        );
        let Some(item) = item else {
            let (mx, my) = rect.middle();
            self.draw_sym_icon(
                ctx,
                "isle-image",
                mx - 14.0 * s,
                my - 14.0 * s,
                28.0 * s,
                pal.secondary,
                0.55,
            );
            return;
        };
        let is_downloading = hydrating.contains(&item.key);
        let err_msg = hydrate_error
            .filter(|(k, _)| k == &item.key)
            .map(|(_, e)| e.as_str());
        let has_bmp = self.bitmaps.borrow().get(&item.key).cloned();
        if let Some(bmp) = has_bmp {
            let _ = paint::draw_cover_in(ctx, &bmp, [rect.x, rect.y, rect.w, rect.h], radius, 1.0);
            // Bottom scrim clipped cleanly inside hero rounded rect (no rounded top corners).
            let scrim_h = 56.0 * s;
            let scrim_y = rect.bottom() - scrim_h;
            if let Ok(target) = ctx.cast::<ID2D1RenderTarget>() {
                let stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: color(0.0, 0.0, 0.0, 0.0),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: color(0.0, 0.0, 0.0, 0.78),
                    },
                ];
                if let Ok(coll) = unsafe {
                    target.CreateGradientStopCollection(
                        &stops,
                        D2D1_GAMMA_2_2,
                        D2D1_EXTEND_MODE_CLAMP,
                    )
                } && let Ok(brush) = unsafe {
                    ctx.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                            startPoint: Vector2 {
                                x: 0.0,
                                y: scrim_y as f32,
                            },
                            endPoint: Vector2 {
                                x: 0.0,
                                y: rect.bottom() as f32,
                            },
                        },
                        None,
                        &coll,
                    )
                } && let Ok(factory) = unsafe { ctx.GetFactory() }
                    && let Ok(mask) = unsafe {
                        factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: rect.x as f32,
                                top: rect.y as f32,
                                right: rect.right() as f32,
                                bottom: rect.bottom() as f32,
                            },
                            radiusX: radius as f32,
                            radiusY: radius as f32,
                        })
                    }
                {
                    let mask_geo: windows::Win32::Graphics::Direct2D::ID2D1Geometry =
                        mask.cast().unwrap();
                    paint::within(ctx, &mask_geo, 1.0, || unsafe {
                        ctx.FillRectangle(
                            &D2D_RECT_F {
                                left: rect.x as f32,
                                top: scrim_y as f32,
                                right: rect.right() as f32,
                                bottom: rect.bottom() as f32,
                            },
                            &brush,
                        );
                    });
                }
            }
            let white = color(1.0, 1.0, 1.0, 0.96);
            let white_dim = color(1.0, 1.0, 1.0, 0.8);
            draw_text(
                ctx,
                graphics,
                &item.name,
                13.0 * s,
                600.0,
                rect.x + 12.0 * s,
                rect.bottom() - 40.0 * s,
                rect.w - 64.0 * s,
                white,
            );
            draw_text(
                ctx,
                graphics,
                &item.detail_line(),
                11.5 * s,
                400.0,
                rect.x + 12.0 * s,
                rect.bottom() - 21.0 * s,
                rect.w - 64.0 * s,
                white_dim,
            );
        } else {
            let (mx, my) = (rect.x + rect.w / 2.0, rect.y + (rect.h - 46.0 * s) / 2.0);
            if item.cloud_only {
                self.draw_sym_icon(
                    ctx,
                    "isle-cloud",
                    mx - 18.0 * s,
                    my - 28.0 * s,
                    36.0 * s,
                    pal.accent,
                    0.9,
                );
                let status = if is_downloading {
                    "Downloading from cloud\u{2026}"
                } else {
                    err_msg.unwrap_or("Cloud-only \u{00b7} Available online")
                };
                draw_text_centered(
                    ctx,
                    graphics,
                    status,
                    12.0 * s,
                    500.0,
                    mx,
                    my + 12.0 * s,
                    rect.w - 32.0 * s,
                    pal.secondary,
                );
                let btn_w = 138.0 * s;
                let btn_h = 28.0 * s;
                let dl_rect = Rect::new(mx - btn_w / 2.0, my + 32.0 * s, btn_w, btn_h);
                if is_downloading {
                    fill_rect(
                        ctx,
                        [dl_rect.x, dl_rect.y, dl_rect.w, dl_rect.h],
                        CARD_R * s,
                        pal.control,
                    );
                    let _ = paint::outline_pill(
                        ctx,
                        [dl_rect.x, dl_rect.y, dl_rect.w, dl_rect.h],
                        CARD_R * s,
                        pal.separator,
                        1.0,
                    );
                    draw_text_centered(
                        ctx,
                        graphics,
                        "Downloading\u{2026}",
                        11.5 * s,
                        500.0,
                        mx,
                        dl_rect.y + 6.5 * s,
                        dl_rect.w - 12.0 * s,
                        pal.secondary,
                    );
                } else {
                    self.draw_secondary_button(
                        ctx,
                        graphics,
                        pal,
                        s,
                        dl_rect,
                        "Download",
                        Some("isle-download-symbolic"),
                        Hit::DownloadCloud(item.key.clone()),
                    );
                }
            } else if item.missing {
                self.draw_sym_icon(
                    ctx,
                    "isle-warning-symbolic",
                    mx - 16.0 * s,
                    my - 20.0 * s,
                    32.0 * s,
                    pal.secondary,
                    0.65,
                );
                draw_text_centered(
                    ctx,
                    graphics,
                    "File not found on disk",
                    12.0 * s,
                    500.0,
                    mx,
                    my + 18.0 * s,
                    rect.w - 28.0 * s,
                    pal.secondary,
                );
            } else {
                self.draw_sym_icon(
                    ctx,
                    "isle-image",
                    mx - 15.0 * s,
                    my - 15.0 * s,
                    30.0 * s,
                    pal.secondary,
                    0.45,
                );
                draw_text_centered(
                    ctx,
                    graphics,
                    "Loading preview\u{2026}",
                    11.5 * s,
                    400.0,
                    mx,
                    my + 18.0 * s,
                    rect.w - 24.0 * s,
                    pal.secondary,
                );
            }
            draw_text(
                ctx,
                graphics,
                &item.name,
                13.0 * s,
                600.0,
                rect.x + 12.0 * s,
                rect.bottom() - 40.0 * s,
                rect.w - 64.0 * s,
                pal.text,
            );
            draw_text(
                ctx,
                graphics,
                &item.detail_line(),
                11.5 * s,
                400.0,
                rect.x + 12.0 * s,
                rect.bottom() - 21.0 * s,
                rect.w - 64.0 * s,
                pal.secondary,
            );
        }
        let is_fav = library.is_favourite(&item.path);
        let fav_r = Rect::new(
            rect.right() - 40.0 * s,
            rect.bottom() - 40.0 * s,
            28.0 * s,
            28.0 * s,
        );
        let on_img = self.bitmaps.borrow().contains_key(&item.key);
        fill_rect(
            ctx,
            [fav_r.x, fav_r.y, fav_r.w, fav_r.h],
            fav_r.h / 2.0,
            if on_img {
                color(0.0, 0.0, 0.0, 0.45)
            } else {
                pal.control
            },
        );
        if is_fav {
            self.draw_sym_icon(
                ctx,
                "isle-heart-fill",
                fav_r.x + 7.0 * s,
                fav_r.y + 7.0 * s,
                14.0 * s,
                pal.accent,
                1.0,
            );
        } else {
            self.draw_sym_icon(
                ctx,
                "isle-heart",
                fav_r.x + 7.0 * s,
                fav_r.y + 7.0 * s,
                14.0 * s,
                if on_img {
                    color(1.0, 1.0, 1.0, 0.94)
                } else {
                    pal.text
                },
                0.9,
            );
        }
        self.hits.borrow_mut().push((fav_r, Hit::HeroFav));
    }

    fn draw_dropzone(
        &self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        rect: Rect,
    ) {
        let hovered = self.hover.as_ref() == Some(&Hit::Dropzone);
        fill_rect(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            THUMB_R * s,
            if hovered { pal.nav_on } else { pal.card },
        );
        // Dashed border matching reference dropzone.
        if let Ok(factory) = unsafe { ctx.GetFactory() }
            && let Ok(style) = unsafe {
                factory.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        dashStyle: D2D1_DASH_STYLE_DASH,
                        ..Default::default()
                    },
                    None,
                )
            }
            && let Ok(brush) = paint::solid(ctx, if hovered { pal.accent } else { pal.separator })
        {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: (rect.x + 1.0) as f32,
                    top: (rect.y + 1.0) as f32,
                    right: (rect.right() - 1.0) as f32,
                    bottom: (rect.bottom() - 1.0) as f32,
                },
                radiusX: (THUMB_R * s) as f32,
                radiusY: (THUMB_R * s) as f32,
            };
            unsafe { ctx.DrawRoundedRectangle(&rr, &brush, 1.5, Some(&style)) };
        }
        let (mx, my) = rect.middle();
        self.draw_sym_icon(
            ctx,
            "isle-image",
            mx - 14.0 * s,
            my - 30.0 * s,
            28.0 * s,
            if hovered { pal.accent } else { pal.secondary },
            if hovered { 0.95 } else { 0.7 },
        );
        draw_text_centered(
            ctx,
            graphics,
            "Drag & drop wallpapers here",
            12.5 * s,
            600.0,
            mx,
            my + 6.0 * s,
            rect.w - 20.0 * s,
            pal.text,
        );
        draw_text_centered(
            ctx,
            graphics,
            "or click to import",
            11.5 * s,
            400.0,
            mx,
            my + 24.0 * s,
            rect.w - 20.0 * s,
            pal.secondary,
        );
        self.hits.borrow_mut().push((rect, Hit::Dropzone));
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_grid(
        &mut self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        view: Rect,
        items: &[WallpaperItem],
        indices: &[usize],
        library: &WallpaperLibrary,
        thumbs: &HashMap<String, Option<ThumbPixels>>,
        hydrating: &std::collections::HashSet<String>,
        needed: &mut Vec<WallpaperItem>,
    ) {
        let gap = GRID_GAP * s;
        let cols = ((view.w + gap) / (170.0 * s)).floor().clamp(3.0, 6.0) as usize;
        let cell_w = (view.w - gap * (cols - 1) as f64) / cols as f64;
        let cell_h = (cell_w * 0.58).round();
        let rows = indices.len().div_ceil(cols);
        let content_h = rows as f64 * cell_h + rows.saturating_sub(1) as f64 * gap;
        self.last_cols = cols;
        self.last_cell_step = cell_h + gap;
        self.max_scroll = (content_h - view.h).max(0.0);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);

        unsafe {
            ctx.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: view.x as f32,
                    top: view.y as f32,
                    right: view.right() as f32,
                    bottom: view.bottom() as f32,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }

        let bmps = self.bitmaps.borrow();
        let first_row = (self.scroll / (cell_h + gap)).floor() as usize;
        let last_row = ((self.scroll + view.h) / (cell_h + gap)).ceil() as usize;
        for row in first_row..=last_row.min(rows.saturating_sub(1)) {
            for col in 0..cols {
                let pos = row * cols + col;
                let Some(&idx) = indices.get(pos) else {
                    break;
                };
                let item = &items[idx];
                let rx = view.x + col as f64 * (cell_w + gap);
                let ry = view.y + row as f64 * (cell_h + gap) - self.scroll;
                let r = Rect::new(rx, ry, cell_w, cell_h);

                if !thumbs.contains_key(&item.key)
                    && !item.missing
                    && !item.cloud_only
                    && needed.len() < 16
                {
                    needed.push(item.clone());
                }

                fill_rect(ctx, [r.x, r.y, r.w, r.h], THUMB_R * s, pal.card);
                let has_bmp = bmps.get(&item.key);
                if let Some(bmp) = has_bmp {
                    let _ = paint::draw_cover_in(ctx, bmp, [r.x, r.y, r.w, r.h], THUMB_R * s, 1.0);
                } else {
                    let _ = paint::outline_pill(
                        ctx,
                        [r.x, r.y, r.w, r.h],
                        THUMB_R * s,
                        pal.separator,
                        1.0,
                    );
                    let (mx, my) = r.middle();
                    if item.cloud_only {
                        let is_dl = hydrating.contains(&item.key);
                        self.draw_sym_icon(
                            ctx,
                            "isle-cloud",
                            mx - 12.0 * s,
                            my - 20.0 * s,
                            24.0 * s,
                            pal.accent,
                            0.88,
                        );
                        draw_text_centered(
                            ctx,
                            graphics,
                            if is_dl {
                                "Downloading\u{2026}"
                            } else {
                                "Cloud-only"
                            },
                            10.5 * s,
                            600.0,
                            mx,
                            my + 6.0 * s,
                            r.w - 14.0 * s,
                            pal.text,
                        );
                        if item.file_size > 0 {
                            draw_text_centered(
                                ctx,
                                graphics,
                                &wallpaper::format_file_size(item.file_size),
                                9.5 * s,
                                400.0,
                                mx,
                                my + 20.0 * s,
                                r.w - 14.0 * s,
                                pal.secondary,
                            );
                        }
                    } else if item.missing {
                        self.draw_sym_icon(
                            ctx,
                            "isle-warning-symbolic",
                            mx - 10.0 * s,
                            my - 15.0 * s,
                            20.0 * s,
                            pal.secondary,
                            0.65,
                        );
                        draw_text_centered(
                            ctx,
                            graphics,
                            "Missing",
                            10.5 * s,
                            500.0,
                            mx,
                            my + 8.0 * s,
                            r.w - 10.0 * s,
                            pal.secondary,
                        );
                    } else {
                        self.draw_sym_icon(
                            ctx,
                            "isle-image",
                            mx - 10.0 * s,
                            my - 10.0 * s,
                            20.0 * s,
                            pal.secondary,
                            0.45,
                        );
                    }
                }

                let selected = self.selected_key.as_deref() == Some(item.key.as_str());
                let hovered = self.hover.as_ref() == Some(&Hit::Item(item.key.clone()));
                if selected {
                    let _ = paint::outline_pill(
                        ctx,
                        [r.x, r.y, r.w, r.h],
                        THUMB_R * s,
                        pal.accent,
                        2.0 * s,
                    );
                    // Top-right selection checkmark badge.
                    let badge = 20.0 * s;
                    let bx = r.right() - badge - 6.0 * s;
                    let by = r.y + 6.0 * s;
                    fill_rect(ctx, [bx, by, badge, badge], badge / 2.0, pal.accent);
                    self.draw_sym_icon(
                        ctx,
                        "isle-check-symbolic",
                        bx + 4.0 * s,
                        by + 4.0 * s,
                        12.0 * s,
                        pal.on_accent,
                        1.0,
                    );
                } else if hovered {
                    let _ =
                        paint::outline_pill(ctx, [r.x, r.y, r.w, r.h], THUMB_R * s, pal.text, 1.0);
                }

                // Bottom-right favourite toggle.
                let is_fav = library.is_favourite(&item.path);
                let fr = Rect::new(
                    r.right() - 28.0 * s,
                    r.bottom() - 28.0 * s,
                    22.0 * s,
                    22.0 * s,
                );
                let on_img = has_bmp.is_some();
                fill_rect(
                    ctx,
                    [fr.x, fr.y, fr.w, fr.h],
                    fr.h / 2.0,
                    if on_img {
                        color(0.0, 0.0, 0.0, 0.48)
                    } else {
                        pal.control
                    },
                );
                if is_fav {
                    self.draw_sym_icon(
                        ctx,
                        "isle-heart-fill",
                        fr.x + 5.0 * s,
                        fr.y + 5.0 * s,
                        12.0 * s,
                        pal.accent,
                        1.0,
                    );
                } else {
                    self.draw_sym_icon(
                        ctx,
                        "isle-heart",
                        fr.x + 5.0 * s,
                        fr.y + 5.0 * s,
                        12.0 * s,
                        if on_img {
                            color(1.0, 1.0, 1.0, 0.92)
                        } else {
                            pal.secondary
                        },
                        0.92,
                    );
                }
                let mut h = self.hits.borrow_mut();
                h.push((r, Hit::Item(item.key.clone())));
                h.push((fr, Hit::ItemFav(item.key.clone())));
            }
        }
        unsafe { ctx.PopAxisAlignedClip() };
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_list(
        &mut self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        view: Rect,
        items: &[WallpaperItem],
        indices: &[usize],
        library: &WallpaperLibrary,
        thumbs: &HashMap<String, Option<ThumbPixels>>,
        hydrating: &std::collections::HashSet<String>,
        needed: &mut Vec<WallpaperItem>,
    ) {
        let row_h = LIST_ROW_H * s;
        let gap = 6.0 * s;
        let content_h = indices.len() as f64 * (row_h + gap);
        self.last_cols = 1;
        self.last_cell_step = row_h + gap;
        self.max_scroll = (content_h - view.h).max(0.0);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);

        unsafe {
            ctx.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: view.x as f32,
                    top: view.y as f32,
                    right: view.right() as f32,
                    bottom: view.bottom() as f32,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
        let bmps = self.bitmaps.borrow();
        let mut y = view.y - self.scroll;
        for &idx in indices {
            if y + row_h < view.y {
                y += row_h + gap;
                continue;
            }
            if y > view.bottom() {
                break;
            }
            let item = &items[idx];
            if !thumbs.contains_key(&item.key)
                && !item.missing
                && !item.cloud_only
                && needed.len() < 16
            {
                needed.push(item.clone());
            }
            let r = Rect::new(view.x, y, view.w, row_h);
            let selected = self.selected_key.as_deref() == Some(item.key.as_str());
            let hovered = self.hover.as_ref() == Some(&Hit::Item(item.key.clone()));
            fill_rect(
                ctx,
                [r.x, r.y, r.w, r.h],
                CARD_R * s,
                if selected {
                    pal.nav_on
                } else if hovered {
                    pal.card_hover
                } else {
                    pal.card
                },
            );
            if selected {
                let _ = paint::outline_pill(ctx, [r.x, r.y, r.w, r.h], CARD_R * s, pal.accent, 1.5);
            } else {
                let _ =
                    paint::outline_pill(ctx, [r.x, r.y, r.w, r.h], CARD_R * s, pal.separator, 1.0);
            }
            let tr = Rect::new(r.x + 8.0 * s, r.y + 6.0 * s, 72.0 * s, r.h - 12.0 * s);
            fill_rect(ctx, [tr.x, tr.y, tr.w, tr.h], 5.0 * s, pal.control);
            if let Some(bmp) = bmps.get(&item.key) {
                let _ = paint::draw_cover_in(ctx, bmp, [tr.x, tr.y, tr.w, tr.h], 5.0 * s, 1.0);
            } else {
                let (mx, my) = tr.middle();
                if item.cloud_only {
                    self.draw_sym_icon(
                        ctx,
                        "isle-cloud",
                        mx - 10.0 * s,
                        my - 10.0 * s,
                        20.0 * s,
                        pal.accent,
                        0.88,
                    );
                } else if item.missing {
                    self.draw_sym_icon(
                        ctx,
                        "isle-warning-symbolic",
                        mx - 9.0 * s,
                        my - 9.0 * s,
                        18.0 * s,
                        pal.secondary,
                        0.7,
                    );
                } else {
                    self.draw_sym_icon(
                        ctx,
                        "isle-image",
                        mx - 9.0 * s,
                        my - 9.0 * s,
                        18.0 * s,
                        pal.secondary,
                        0.5,
                    );
                }
            }
            let is_dl = hydrating.contains(&item.key);
            let sub_line = if is_dl {
                "Downloading from cloud\u{2026}".into()
            } else {
                item.detail_line()
            };
            let right_reserve = if item.cloud_only && !is_dl {
                142.0 * s
            } else {
                48.0 * s
            };
            draw_text(
                ctx,
                graphics,
                &item.name,
                13.0 * s,
                600.0,
                tr.right() + 12.0 * s,
                r.y + 10.0 * s,
                r.w - 92.0 * s - right_reserve,
                pal.text,
            );
            draw_text(
                ctx,
                graphics,
                &sub_line,
                11.5 * s,
                400.0,
                tr.right() + 12.0 * s,
                r.y + 30.0 * s,
                r.w - 92.0 * s - right_reserve,
                pal.secondary,
            );
            if item.cloud_only && !is_dl {
                let dl_r = Rect::new(
                    r.right() - 134.0 * s,
                    r.y + (r.h - 26.0 * s) / 2.0,
                    90.0 * s,
                    26.0 * s,
                );
                self.draw_secondary_button(
                    ctx,
                    graphics,
                    pal,
                    s,
                    dl_r,
                    "Download",
                    Some("isle-download-symbolic"),
                    Hit::DownloadCloud(item.key.clone()),
                );
            }
            let fr = Rect::new(
                r.right() - 36.0 * s,
                r.y + (r.h - 26.0 * s) / 2.0,
                26.0 * s,
                26.0 * s,
            );
            fill_rect(ctx, [fr.x, fr.y, fr.w, fr.h], fr.h / 2.0, pal.control);
            if library.is_favourite(&item.path) {
                self.draw_sym_icon(
                    ctx,
                    "isle-heart-fill",
                    fr.x + 6.0 * s,
                    fr.y + 6.0 * s,
                    14.0 * s,
                    pal.accent,
                    1.0,
                );
            } else {
                self.draw_sym_icon(
                    ctx,
                    "isle-heart",
                    fr.x + 6.0 * s,
                    fr.y + 6.0 * s,
                    14.0 * s,
                    pal.secondary,
                    0.9,
                );
            }
            let mut h = self.hits.borrow_mut();
            h.push((r, Hit::Item(item.key.clone())));
            h.push((fr, Hit::ItemFav(item.key.clone())));
            y += row_h + gap;
        }
        unsafe { ctx.PopAxisAlignedClip() };
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sym_icon(
        &self,
        ctx: &ID2D1DeviceContext5,
        name: &'static str,
        x: f64,
        y: f64,
        size: f64,
        col: D2D1_COLOR_F,
        alpha_mul: f64,
    ) {
        self.icons.draw_colored(
            ctx,
            name,
            x,
            y,
            size,
            f64::from(col.a) * alpha_mul,
            [f64::from(col.r), f64::from(col.g), f64::from(col.b)],
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_accent_button(
        &self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        rect: Rect,
        label: &str,
        icon: Option<&'static str>,
        hit: Hit,
    ) {
        let hovered = self.hover.as_ref() == Some(&hit);
        let bg = if hovered {
            D2D1_COLOR_F {
                r: pal.accent.r * 0.9,
                g: pal.accent.g * 0.9,
                b: pal.accent.b * 0.9,
                a: pal.accent.a,
            }
        } else {
            pal.accent
        };
        fill_rect(ctx, [rect.x, rect.y, rect.w, rect.h], CARD_R * s, bg);
        if let Some(name) = icon {
            let icon_s = 14.0 * s;
            let gap = 6.0 * s;
            if let Ok(fmt) = graphics.system_text((12.5 * s) as f32, 600.0)
                && let Ok(line) = Text::fitted(
                    graphics,
                    label,
                    &fmt,
                    0.0,
                    (rect.w - icon_s - gap - 14.0 * s).max(12.0),
                )
            {
                let total = icon_s + gap + line.width;
                let sx = rect.x + (rect.w - total) / 2.0;
                self.draw_sym_icon(
                    ctx,
                    name,
                    sx,
                    rect.y + (rect.h - icon_s) / 2.0,
                    icon_s,
                    pal.on_accent,
                    1.0,
                );
                let _ = line.draw(
                    ctx,
                    sx + icon_s + gap,
                    rect.y + (rect.h - line.height) / 2.0,
                    pal.on_accent,
                );
            }
        } else {
            draw_text_centered(
                ctx,
                graphics,
                label,
                12.5 * s,
                600.0,
                rect.x + rect.w / 2.0,
                rect.y + 7.5 * s,
                rect.w - 16.0 * s,
                pal.on_accent,
            );
        }
        self.hits.borrow_mut().push((rect, hit));
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_secondary_button(
        &self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        rect: Rect,
        label: &str,
        icon: Option<&'static str>,
        hit: Hit,
    ) {
        let hovered = self.hover.as_ref() == Some(&hit);
        fill_rect(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            CARD_R * s,
            if hovered { pal.nav_on } else { pal.control },
        );
        let _ = paint::outline_pill(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            CARD_R * s,
            pal.separator,
            1.0,
        );
        if let Some(name) = icon {
            let icon_s = 13.0 * s;
            let gap = 6.0 * s;
            if let Ok(fmt) = graphics.system_text((12.0 * s) as f32, 400.0)
                && let Ok(line) = Text::fitted(
                    graphics,
                    label,
                    &fmt,
                    0.0,
                    (rect.w - icon_s - gap - 14.0 * s).max(12.0),
                )
            {
                let total = icon_s + gap + line.width;
                let sx = rect.x + (rect.w - total) / 2.0;
                self.draw_sym_icon(
                    ctx,
                    name,
                    sx,
                    rect.y + (rect.h - icon_s) / 2.0,
                    icon_s,
                    pal.text,
                    0.9,
                );
                let _ = line.draw(
                    ctx,
                    sx + icon_s + gap,
                    rect.y + (rect.h - line.height) / 2.0,
                    pal.text,
                );
            }
        } else {
            draw_text_centered(
                ctx,
                graphics,
                label,
                12.0 * s,
                400.0,
                rect.x + rect.w / 2.0,
                rect.y + 7.5 * s,
                rect.w - 16.0 * s,
                pal.text,
            );
        }
        self.hits.borrow_mut().push((rect, hit));
    }

    fn draw_switch(
        &self,
        ctx: &ID2D1DeviceContext5,
        pal: Palette,
        s: f64,
        rect: Rect,
        on: bool,
        hit: Hit,
    ) {
        let r = rect.h / 2.0;
        fill_rect(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            r,
            if on { pal.accent } else { pal.control },
        );
        if !on {
            let _ =
                paint::outline_pill(ctx, [rect.x, rect.y, rect.w, rect.h], r, pal.secondary, 1.0);
        }
        let knob = 12.0 * s;
        let kx = if on {
            rect.right() - knob - 4.0 * s
        } else {
            rect.x + 4.0 * s
        };
        let ky = rect.y + (rect.h - knob) / 2.0;
        fill_rect(
            ctx,
            [kx, ky, knob, knob],
            knob / 2.0,
            if on { pal.on_accent } else { pal.secondary },
        );
        self.hits.borrow_mut().push((rect, hit));
    }

    fn hit_at(&self, x: f64, y: f64) -> Option<Hit> {
        self.hits
            .borrow()
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, h)| h.clone())
    }

    pub fn on_move(&mut self, x: i32, y: i32) -> bool {
        if let Some((_, ref mut popup)) = self.menu {
            return popup.on_move(f64::from(x), f64::from(y));
        }
        let next = self.hit_at(f64::from(x), f64::from(y));
        let changed = next != self.hover;
        self.hover = next;
        changed
    }

    pub fn on_wheel(&mut self, delta: i32, x: i32) -> bool {
        let s = self.scale();
        if let Some((_, ref mut popup)) = self.menu {
            return popup.on_wheel(delta, s);
        }
        let step = f64::from(delta) / 120.0 * 48.0 * s;
        if f64::from(x) < SIDEBAR_W * self.scale() {
            let prev = self.sidebar_scroll;
            self.sidebar_scroll = (self.sidebar_scroll - step).clamp(0.0, self.sidebar_max_scroll);
            return (self.sidebar_scroll - prev).abs() > 0.1;
        }
        let prev = self.scroll;
        self.scroll = (self.scroll - step).clamp(0.0, self.max_scroll);
        (self.scroll - prev).abs() > 0.1
    }

    pub fn on_click(
        &mut self,
        x: i32,
        y: i32,
        library: &WallpaperLibrary,
        items: &[WallpaperItem],
        displays: &[DisplayTarget],
        smooth: bool,
    ) -> GalleryAsk {
        let (fx, fy) = (f64::from(x), f64::from(y));
        if let Some((kind, popup)) = self.menu.take() {
            if let Some(pick) = popup.click(fx, fy) {
                return match kind {
                    GalleryMenuKind::Display => {
                        self.selected_display = pick;
                        GalleryAsk::None
                    }
                    GalleryMenuKind::Fit => GalleryAsk::SetFit(WallpaperFit::ALL[pick]),
                };
            }
            return GalleryAsk::None;
        }
        let anchor_rect = self
            .hits
            .borrow()
            .iter()
            .rev()
            .find(|(r, _)| r.contains(fx, fy))
            .map(|(r, h)| (*r, h.clone()));
        let Some((hit_rect, hit)) = anchor_rect else {
            self.search_focused = false;
            return GalleryAsk::None;
        };
        self.search_focused = matches!(hit, Hit::Search);
        match hit {
            Hit::NavAll => {
                self.filter = LibraryFilter::All;
                self.scroll = 0.0;
                GalleryAsk::None
            }
            Hit::NavFavs => {
                self.filter = LibraryFilter::Favourites;
                self.scroll = 0.0;
                GalleryAsk::None
            }
            Hit::NavRecent => {
                self.filter = LibraryFilter::Recent;
                self.scroll = 0.0;
                GalleryAsk::None
            }
            Hit::NavFolder(f) => {
                self.filter = LibraryFilter::Folder(f);
                self.scroll = 0.0;
                GalleryAsk::None
            }
            Hit::RemoveFolder(f) => {
                if self.filter == LibraryFilter::Folder(f.clone()) {
                    self.filter = LibraryFilter::All;
                }
                GalleryAsk::RemoveFolder(f)
            }
            Hit::AddFolder => GalleryAsk::AddFolder,
            Hit::OpenSettings => GalleryAsk::OpenSettings,
            Hit::Import | Hit::Dropzone => GalleryAsk::Import,
            Hit::Search => GalleryAsk::None,
            Hit::ViewGrid => GalleryAsk::SetViewMode(ViewMode::Grid),
            Hit::ViewList => GalleryAsk::SetViewMode(ViewMode::List),
            Hit::Item(key) => {
                self.selected_key = Some(key);
                GalleryAsk::None
            }
            Hit::ItemFav(key) => items
                .iter()
                .find(|i| i.key == key)
                .map(|i| GalleryAsk::ToggleFav(i.path.clone()))
                .unwrap_or(GalleryAsk::None),
            Hit::HeroFav => self
                .selected_key
                .as_deref()
                .and_then(|k| items.iter().find(|i| i.key == k))
                .map(|i| GalleryAsk::ToggleFav(i.path.clone()))
                .unwrap_or(GalleryAsk::None),
            Hit::DownloadCloud(key) => items
                .iter()
                .find(|i| i.key == key)
                .cloned()
                .map(GalleryAsk::DownloadCloud)
                .unwrap_or(GalleryAsk::None),
            Hit::DisplayDropdown => {
                let s = self.scale();
                let entries: Vec<MenuEntry> = displays
                    .iter()
                    .enumerate()
                    .map(|(idx, d)| MenuEntry::Item {
                        id: idx,
                        label: d.label.clone(),
                        icon: None,
                        checked: idx == self.selected_display,
                        destructive: false,
                    })
                    .collect();
                self.menu = Some((
                    GalleryMenuKind::Display,
                    PopupMenu::new(
                        hit_rect.x,
                        hit_rect.bottom() + 4.0 * s,
                        hit_rect.w / s,
                        entries,
                    ),
                ));
                GalleryAsk::None
            }
            Hit::FitDropdown => {
                let s = self.scale();
                let entries: Vec<MenuEntry> = WallpaperFit::ALL
                    .iter()
                    .enumerate()
                    .map(|(idx, f)| MenuEntry::Item {
                        id: idx,
                        label: f.label().to_owned(),
                        icon: None,
                        checked: *f == library.fit,
                        destructive: false,
                    })
                    .collect();
                self.menu = Some((
                    GalleryMenuKind::Fit,
                    PopupMenu::new(
                        hit_rect.x,
                        hit_rect.bottom() + 4.0 * s,
                        hit_rect.w.max(120.0 * s) / s,
                        entries,
                    ),
                ));
                GalleryAsk::None
            }
            Hit::SmoothToggle => GalleryAsk::ToggleSmooth(!smooth),
            Hit::Apply => {
                let Some(item) = self
                    .selected_key
                    .as_deref()
                    .and_then(|k| items.iter().find(|i| i.key == k))
                    .or_else(|| items.first())
                else {
                    return GalleryAsk::None;
                };
                let monitor_id = displays
                    .get(self.selected_display)
                    .and_then(|d| d.id.clone());
                GalleryAsk::Apply {
                    path: item.path.clone(),
                    monitor_id,
                    fit: library.fit,
                }
            }
        }
    }

    pub fn on_key(
        &mut self,
        vk: u16,
        library: &WallpaperLibrary,
        items: &[WallpaperItem],
        displays: &[DisplayTarget],
    ) -> GalleryAsk {
        if let Some((kind, ref mut popup)) = self.menu {
            let (handled, picked, close) = popup.on_key(vk);
            if close {
                self.menu = None;
            }
            if let Some(pick) = picked {
                return match kind {
                    GalleryMenuKind::Display => {
                        self.selected_display = pick;
                        GalleryAsk::None
                    }
                    GalleryMenuKind::Fit => GalleryAsk::SetFit(WallpaperFit::ALL[pick]),
                };
            }
            if handled {
                return GalleryAsk::None;
            }
        }
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        if ctrl && vk == b'F' as u16 {
            self.search_focused = true;
            return GalleryAsk::None;
        }
        if vk == VK_ESCAPE.0 {
            if !self.query.is_empty() {
                self.query.clear();
                self.search_focused = false;
            } else {
                self.close();
            }
            return GalleryAsk::None;
        }
        if self.search_focused {
            if vk == VK_BACK.0 {
                self.query.pop();
            }
            return GalleryAsk::None;
        }
        let indices = wallpaper::filter_items(items, library, &self.filter, &self.query);
        if indices.is_empty() {
            return GalleryAsk::None;
        }
        let cur_pos = self
            .selected_key
            .as_deref()
            .and_then(|k| indices.iter().position(|&idx| items[idx].key == k))
            .unwrap_or(0);
        let cols = self.last_cols.max(1);
        let next_pos = match vk {
            v if v == VK_LEFT.0 => Some(cur_pos.saturating_sub(1)),
            v if v == VK_RIGHT.0 => Some((cur_pos + 1).min(indices.len() - 1)),
            v if v == VK_UP.0 => Some(cur_pos.saturating_sub(cols)),
            v if v == VK_DOWN.0 => Some((cur_pos + cols).min(indices.len() - 1)),
            v if v == VK_RETURN.0 => {
                let item = &items[indices[cur_pos]];
                return GalleryAsk::Apply {
                    path: item.path.clone(),
                    monitor_id: displays
                        .get(self.selected_display)
                        .and_then(|d| d.id.clone()),
                    fit: library.fit,
                };
            }
            v if v == b'F' as u16 => {
                let item = &items[indices[cur_pos]];
                return GalleryAsk::ToggleFav(item.path.clone());
            }
            _ => None,
        };
        if let Some(next) = next_pos {
            self.selected_key = Some(items[indices[next]].key.clone());
            let row = next / cols;
            let row_top = row as f64 * self.last_cell_step;
            let row_bottom = row_top + self.last_cell_step;
            if row_top < self.scroll {
                self.scroll = row_top.clamp(0.0, self.max_scroll);
            } else if row_bottom > self.scroll + self.last_view_h {
                self.scroll = (row_bottom - self.last_view_h).clamp(0.0, self.max_scroll);
            }
        }
        GalleryAsk::None
    }

    pub fn on_char(&mut self, ch: char) -> bool {
        if !self.search_focused || ch.is_control() {
            return false;
        }
        self.query.push(ch);
        self.scroll = 0.0;
        true
    }
}

fn fill_rect(ctx: &ID2D1DeviceContext5, [x, y, w, h]: [f64; 4], radius: f64, col: D2D1_COLOR_F) {
    let _ = paint::pill(ctx, x, y, w, h, radius, col);
}

#[allow(clippy::too_many_arguments)]
fn draw_scrollbar(
    ctx: &ID2D1DeviceContext5,
    pal: Palette,
    s: f64,
    x: f64,
    y: f64,
    view_h: f64,
    scroll: f64,
    max_scroll: f64,
) {
    if max_scroll <= 0.0 || view_h <= 12.0 {
        return;
    }
    let thumb_h = (view_h * view_h / (view_h + max_scroll)).max(24.0 * s);
    let travel = (view_h - thumb_h).max(1.0);
    let top = y + travel * (scroll / max_scroll).clamp(0.0, 1.0);
    let w = BAR_W * s;
    fill_rect(ctx, [x, top, w, thumb_h], w / 2.0, pal.secondary);
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    ctx: &ID2D1DeviceContext5,
    graphics: &Graphics,
    text: &str,
    size: f64,
    weight: f32,
    x: f64,
    y: f64,
    max_w: f64,
    col: D2D1_COLOR_F,
) {
    if max_w <= 4.0 || text.is_empty() {
        return;
    }
    if let Ok(fmt) = graphics.system_text(size as f32, weight)
        && let Ok(line) = Text::fitted(graphics, text, &fmt, 0.0, max_w)
    {
        let _ = line.draw(ctx, x, y, col);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_right(
    ctx: &ID2D1DeviceContext5,
    graphics: &Graphics,
    text: &str,
    size: f64,
    weight: f32,
    right_x: f64,
    y: f64,
    col: D2D1_COLOR_F,
) {
    if let Ok(fmt) = graphics.system_text(size as f32, weight)
        && let Ok(line) = Text::new(graphics, text, &fmt, 0.0)
    {
        let _ = line.draw(ctx, right_x - line.width, y, col);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_centered(
    ctx: &ID2D1DeviceContext5,
    graphics: &Graphics,
    text: &str,
    size: f64,
    weight: f32,
    center_x: f64,
    y: f64,
    max_w: f64,
    col: D2D1_COLOR_F,
) {
    if let Ok(fmt) = graphics.system_text(size as f32, weight)
        && let Ok(line) = Text::fitted(graphics, text, &fmt, 0.0, max_w)
    {
        let _ = line.draw(ctx, center_x - line.width / 2.0, y, col);
    }
}

unsafe extern "system" fn gallery_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_GETMINMAXINFO => {
            let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            let scale = f64::from(unsafe { GetDpiForWindow(hwnd) }.max(96)) / 96.0;
            info.ptMinTrackSize.x = (f64::from(MIN_W) * scale).round() as i32;
            info.ptMinTrackSize.y = (f64::from(MIN_H) * scale).round() as i32;
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            super::with_app(|app| app.wallpaper_gallery_resize());
            LRESULT(0)
        }
        WM_PAINT => {
            let _ = unsafe { windows::Win32::Graphics::Gdi::ValidateRect(Some(hwnd), None) };
            super::with_app(|app| app.wallpaper_gallery_draw());
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let suggested = unsafe { &*(lparam.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            super::with_app(|app| app.wallpaper_gallery_resize());
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
            super::with_app(|app| {
                if let Some(ref mut g) = app.wallpaper_gallery {
                    g.theme();
                }
                app.wallpaper_gallery_draw();
            });
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            super::with_app(|app| app.wallpaper_gallery_move(x, y));
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = (wparam.0 >> 16) as i16 as i32;
            let mut pt = POINT {
                x: (lparam.0 & 0xffff) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xffff) as i16 as i32,
            };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            super::with_app(|app| app.wallpaper_gallery_wheel(delta, pt.x));
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            super::with_app(|app| app.wallpaper_gallery_click(x, y));
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            super::with_app(|app| app.wallpaper_gallery_key(vk));
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                super::with_app(|app| app.wallpaper_gallery_char(ch));
            }
            LRESULT(0)
        }
        WM_DROPFILES => {
            let drop = HDROP(wparam.0 as *mut _);
            let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
            let mut paths = Vec::new();
            for i in 0..count {
                let len = unsafe { DragQueryFileW(drop, i, None) };
                if len == 0 {
                    continue;
                }
                let mut buf = vec![0u16; (len + 1) as usize];
                unsafe { DragQueryFileW(drop, i, Some(&mut buf)) };
                if let Some(nul) = buf.iter().position(|&c| c == 0) {
                    paths.push(PathBuf::from(String::from_utf16_lossy(&buf[..nul])));
                }
            }
            unsafe { DragFinish(drop) };
            if !paths.is_empty() {
                super::with_app(|app| app.wallpaper_gallery_import_paths(paths));
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            super::with_app(|app| app.wallpaper_gallery = None);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
