// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Native Direct2D + Mica Workspace Manager window.
//!
//! Layout follows the visual specification (sidebar profiles, desktop tabs, interactive drag/resize
//! desktop preview, layout preset cards, right-side app list with real icons, collapsible advanced
//! settings, bottom action bar) while strictly reusing Isle's original `settings_window::palette()`,
//! Windows 11 Mica backdrop, dark/light/high-contrast themes, `Graphics::system_text()`, `paint`,
//! and `Icons`.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1,
    ID2D1Bitmap1, ID2D1DeviceContext5,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_RETURN,
    VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetSystemMetrics, HICON, IDC_ARROW, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED, LoadCursorW,
    LoadIconW, LoadImageW, MINMAXINFO, RegisterClassExW, SM_CXSMICON, SM_CYSMICON, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow, WM_CHAR, WM_CLOSE,
    WM_DESTROY, WM_DPICHANGED, WM_DWMCOLORIZATIONCOLORCHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_RBUTTONDOWN, WM_SETTINGCHANGE, WM_SIZE, WM_THEMECHANGED, WNDCLASSEXW,
    WS_EX_NOREDIRECTIONBITMAP, WS_OVERLAPPEDWINDOW,
};
use windows::core::{Interface, PCWSTR, Result, w};
use windows_numerics::Vector2;

use super::graphics::Graphics;
use super::icons::Icons;
use super::menu::{MenuEntry, PopupMenu};
use super::pages::Rect;
use super::paint::{self, Text, color};
use super::settings_window::{self, Palette};
use super::workspace::{self, AppIconPixels};
use crate::look;
use crate::workspace::{
    self as ws, DesktopMode, Entry, EntryKind, FinalDesktop, LayoutPreset, NormalizedRect,
    WindowPolicy, WorkspaceConfig, next_id, validate_url,
};

const SIDEBAR_W: f64 = 208.0;
const RIGHT_COL_W: f64 = 250.0;
const PAD: f64 = 18.0;
const CARD_R: f64 = 6.0;
const FOOT_H: f64 = 52.0;
pub const DEFAULT_W: f64 = 1040.0;
pub const DEFAULT_H: f64 = 680.0;
const MIN_W: i32 = 860;
const MIN_H: i32 = 580;
const BAR_W: f64 = 3.0;
const BAR_EDGE: f64 = 4.0;

#[derive(Debug, Clone, PartialEq)]
enum Hit {
    Profile(usize),
    ProfileMore(usize),
    NewProfile,
    CaptureDesktop,
    CaptureAll,
    EditName,
    LaunchWorkspace,
    ProfileMenu,
    DesktopTab(usize),
    AddDesktop,
    Preset(LayoutPreset),
    PreviewWin(usize),
    PreviewResize(usize),
    SearchApps,
    EntryRow(usize, usize),
    EntryDesktopBadge(usize, usize),
    EntryMenu(usize, usize),
    AddApp,
    PickerApp(usize),
    PickerBrowse,
    PickerClear,
    PickerClose,
    AddWebsite,
    ToggleAdvanced,
    DesktopModeMenu,
    FinalDesktopMenu,
    PolicyMenu,
    CaptureLayout,
    PreviewSummary,
    Cancel,
    Save,
    EditArgs,
    EditUrl,
    UrlConfirm,
}

#[derive(Debug, Clone)]
enum ManagerMenuKind {
    Profile(usize),
    HeaderProfile,
    DesktopMode,
    FinalDesktop(Vec<String>),
    Policy(usize, usize),
    MoveEntry(usize, usize),
    EntryActions(usize, usize),
}

#[derive(Debug, Clone)]
enum ManagerModal {
    ConfirmDelete { profile_idx: usize, name: String },
    Preview { title: String, body: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextField {
    ProfileName,
    SearchApps,
    Args,
    UrlInput,
}

#[derive(Clone, Copy)]
struct DragState {
    entry_idx: usize,
    resize: bool,
    start_x: f64,
    start_y: f64,
    orig: NormalizedRect,
    canvas: Rect,
}

struct AppPicker {
    apps: std::sync::Arc<Vec<workspace::PickerApp>>,
    query: String,
    matches: Vec<usize>,
    first: usize,
    selected: usize,
}

impl AppPicker {
    fn filter(&mut self) {
        let query = self.query.trim().to_lowercase();
        self.matches.clear();
        self.matches.extend(
            self.apps
                .iter()
                .enumerate()
                .filter(|(_, app)| app.search.contains(&query))
                .map(|(index, _)| index),
        );
        self.first = 0;
        self.selected = 0;
    }

    fn entry(&self, index: usize) -> Option<Entry> {
        let app = self.apps.get(index)?;
        Some(new_entry(app.kind, app.name.clone(), app.target.clone()))
    }
}

fn new_entry(kind: EntryKind, label: String, target: String) -> Entry {
    Entry {
        id: String::new(),
        label,
        kind,
        target,
        args: String::new(),
        reuse_window: true,
        policy: Some(WindowPolicy::ReuseAndMove),
        layout: None,
        normalized: None,
    }
}

pub enum ManagerAsk {
    None,
    Save(WorkspaceConfig),
    Persist(WorkspaceConfig),
    Launch(String, WorkspaceConfig),
    Cancel,
}

pub struct WorkspaceManager {
    pub hwnd: HWND,
    _target: DesktopWindowTarget,
    visual: SpriteVisual,
    surface: CompositionDrawingSurface,
    size: (u32, u32),
    mica: bool,
    icons: Icons,
    pub config: WorkspaceConfig,
    selected_profile: usize,
    selected_group: usize,
    selected_entry: Option<(usize, usize)>,
    search_apps: String,
    adding_url: bool,
    url_draft: String,
    advanced_open: bool,
    focused_field: Option<TextField>,
    drag: Option<DragState>,
    hover: Option<Hit>,
    hits: RefCell<Vec<(Rect, Hit)>>,
    picker: Option<AppPicker>,
    picker_index: Option<std::sync::Arc<Vec<workspace::PickerApp>>>,
    app_bitmaps: RefCell<HashMap<String, ID2D1Bitmap1>>,
    app_scroll: f64,
    app_max_scroll: f64,
    sidebar_scroll: f64,
    sidebar_max_scroll: f64,
    rename_draft: String,
    rename_error: Option<String>,
    menu: Option<(ManagerMenuKind, PopupMenu)>,
    modal: Option<ManagerModal>,
    modal_btns: RefCell<[Rect; 2]>,
}

impl WorkspaceManager {
    pub fn open(
        graphics: &Graphics,
        owner: Option<HWND>,
        mut initial: WorkspaceConfig,
        capture_now: bool,
    ) -> Result<Self> {
        let instance = unsafe { GetModuleHandleW(None)? };
        let class = w!("IsleWorkspaceManagerD2D");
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
            lpfnWndProc: Some(manager_proc),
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
                w!("Isle \u{2014} Workspaces"),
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

        for p in &mut initial.profiles {
            p.normalize();
        }
        let mut mgr = Self {
            hwnd,
            _target: target,
            visual,
            surface,
            size: (1, 1),
            mica: false,
            icons: Icons::default(),
            config: initial,
            selected_profile: 0,
            selected_group: 0,
            selected_entry: None,
            search_apps: String::new(),
            adding_url: false,
            url_draft: String::new(),
            advanced_open: false,
            focused_field: None,
            drag: None,
            hover: None,
            hits: RefCell::default(),
            picker: None,
            picker_index: None,
            app_bitmaps: RefCell::default(),
            app_scroll: 0.0,
            app_max_scroll: 0.0,
            sidebar_scroll: 0.0,
            sidebar_max_scroll: 0.0,
            rename_draft: String::new(),
            rename_error: None,
            menu: None,
            modal: None,
            modal_btns: RefCell::new([Rect::default(), Rect::default()]),
        };
        if capture_now {
            mgr.capture_into_new_profile(false);
        }
        mgr.theme();
        mgr.resize(graphics)?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
        Ok(mgr)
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

    pub fn close(&self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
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

    pub fn sync_icons(
        &self,
        ctx: &ID2D1DeviceContext5,
        icons: &HashMap<String, Option<AppIconPixels>>,
    ) {
        let mut map = self.app_bitmaps.borrow_mut();
        map.retain(|key, _| icons.contains_key(key));
        for (key, maybe) in icons {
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
                    ctx.CreateBitmap(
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

    fn capture_into_new_profile(&mut self, all: bool) {
        let desktops = if all {
            match workspace::capture_all() {
                Ok(desktops) => desktops,
                Err(body) => {
                    self.modal = Some(ManagerModal::Preview {
                        title: "Capture all desktops".into(),
                        body,
                    });
                    return;
                }
            }
        } else {
            let (entries, _) = workspace::capture_current();
            vec![ws::DesktopGroup {
                id: "desk-1".into(),
                name: "Desktop 1".into(),
                mode: DesktopMode::Current,
                layout_preset: if entries.is_empty() {
                    LayoutPreset::Split
                } else {
                    LayoutPreset::Custom
                },
                entries,
            }]
        };
        let existing: Vec<&str> = self.config.profiles.iter().map(|p| p.id.as_str()).collect();
        let id = next_id("ws", &existing);
        let n = self.config.profiles.len() + 1;
        self.config.profiles.push(ws::Profile {
            id,
            name: format!("Captured {n}"),
            description: String::new(),
            icon: "isle-workspaces".into(),
            desktops,
            final_desktop: if all {
                FinalDesktop::ReturnToInitial
            } else {
                FinalDesktop::StayOnLast
            },
            entries: Vec::new(),
            virtual_desktop: ws::VirtualDesktopPref::Current,
        });
        self.selected_profile = self.config.profiles.len() - 1;
        self.selected_group = 0;
        self.selected_entry = None;
    }

    fn capture_into_current_group(&mut self) {
        let (captured, _guid) = workspace::capture_current();
        if let Some(profile) = self.config.profiles.get_mut(self.selected_profile)
            && let Some(group) = profile.desktops.get_mut(self.selected_group)
        {
            group.entries = captured;
            group.layout_preset = LayoutPreset::Custom;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        graphics: &Graphics,
        app_icons: &HashMap<String, Option<AppIconPixels>>,
    ) {
        let s = self.scale();
        let w = f64::from(self.size.0);
        let h = f64::from(self.size.1);
        let pal = settings_window::palette(settings_window::dark_mode(), settings_window::accent());
        let mica = self.mica;
        let surface = self.surface.clone();

        let _ = graphics.draw(&surface, |ctx| {
            self.sync_icons(ctx, app_icons);
            self.hits.borrow_mut().clear();

            if !mica {
                fill_rect(ctx, [0.0, 0.0, w, h], 0.0, pal.background);
            }

            // Left sidebar (208px matching Isle Settings).
            let sb_w = SIDEBAR_W * s;
            self.draw_sidebar(ctx, graphics, pal, s, sb_w, h);
            fill_rect(ctx, [sb_w, 0.0, 1.0, h], 0.0, pal.separator);

            // Bottom action bar.
            let foot_h = FOOT_H * s;
            let foot_y = h - foot_h;
            fill_rect(ctx, [sb_w, foot_y, w - sb_w, 1.0], 0.0, pal.separator);

            let main_x = sb_w + PAD * s;
            let main_w = (w - main_x - PAD * s).max(400.0);

            if self.config.profiles.is_empty() {
                let (mx, my) = (main_x + main_w / 2.0, foot_y / 2.0);
                self.draw_sym_icon(
                    ctx,
                    "isle-workspaces",
                    mx - 16.0 * s,
                    my - 36.0 * s,
                    32.0 * s,
                    pal.secondary,
                    0.65,
                );
                draw_text_centered(
                    ctx,
                    graphics,
                    "No workspaces yet",
                    16.0 * s,
                    600.0,
                    mx,
                    my + 2.0 * s,
                    300.0 * s,
                    pal.text,
                );
                draw_text_centered(
                    ctx,
                    graphics,
                    "Click New workspace or Capture current desktop on the left.",
                    12.5 * s,
                    400.0,
                    mx,
                    my + 26.0 * s,
                    420.0 * s,
                    pal.secondary,
                );
            } else {
                let p_idx = self.selected_profile.min(self.config.profiles.len() - 1);
                self.selected_profile = p_idx;
                let profile = self.config.profiles[p_idx].clone();
                let g_idx = self
                    .selected_group
                    .min(profile.desktops.len().saturating_sub(1));
                self.selected_group = g_idx;

                let mut y = 16.0 * s;
                // Header: icon tile + editable name + Launch workspace + menu.
                let tile_s = 40.0 * s;
                fill_rect(ctx, [main_x, y, tile_s, tile_s], 8.0 * s, pal.card);
                let _ = paint::outline_pill(
                    ctx,
                    [main_x, y, tile_s, tile_s],
                    8.0 * s,
                    pal.separator,
                    1.0,
                );
                self.draw_sym_icon(
                    ctx,
                    "isle-code",
                    main_x + 11.0 * s,
                    y + 11.0 * s,
                    18.0 * s,
                    pal.text,
                    0.9,
                );

                let more_s = 32.0 * s;
                let more_r = Rect::new(main_x + main_w - more_s, y + 4.0 * s, more_s, more_s);
                let launch_w = 148.0 * s;
                let launch_r = Rect::new(
                    more_r.x - 8.0 * s - launch_w,
                    y + 4.0 * s,
                    launch_w,
                    32.0 * s,
                );
                self.draw_accent_button(
                    ctx,
                    graphics,
                    pal,
                    s,
                    launch_r,
                    "Launch workspace",
                    Some("isle-play-symbolic"),
                    Hit::LaunchWorkspace,
                );
                self.draw_icon_button(ctx, pal, s, more_r, "isle-more", Hit::ProfileMenu);

                let name_x = main_x + tile_s + 12.0 * s;
                let name_w = (launch_r.x - name_x - 16.0 * s).max(120.0);
                let editing_name = self.focused_field == Some(TextField::ProfileName);
                if editing_name {
                    let box_r = Rect::new(name_x - 4.0 * s, y - 2.0 * s, name_w, 30.0 * s);
                    fill_rect(
                        ctx,
                        [box_r.x, box_r.y, box_r.w, box_r.h],
                        5.0 * s,
                        pal.control,
                    );
                    let border = if self.rename_error.is_some() {
                        color(look::RED[0], look::RED[1], look::RED[2], 1.0)
                    } else {
                        pal.accent
                    };
                    let _ = paint::outline_pill(
                        ctx,
                        [box_r.x, box_r.y, box_r.w, box_r.h],
                        5.0 * s,
                        border,
                        1.5,
                    );
                    let shown = format!("{}|", self.rename_draft);
                    draw_text(
                        ctx,
                        graphics,
                        &shown,
                        18.0 * s,
                        600.0,
                        name_x + 4.0 * s,
                        y + 1.0 * s,
                        name_w - 16.0 * s,
                        pal.text,
                    );
                    self.hits.borrow_mut().push((box_r, Hit::EditName));
                    let hint = self
                        .rename_error
                        .as_deref()
                        .unwrap_or("Enter to save \u{00b7} Esc to cancel");
                    let hint_col = if self.rename_error.is_some() {
                        color(look::RED[0], look::RED[1], look::RED[2], 1.0)
                    } else {
                        pal.secondary
                    };
                    draw_text(
                        ctx,
                        graphics,
                        hint,
                        11.0 * s,
                        400.0,
                        name_x,
                        y + 29.0 * s,
                        name_w,
                        hint_col,
                    );
                } else {
                    let title_fmt = graphics.system_text((20.0 * s) as f32, 600.0).ok();
                    let pencil_s = 24.0 * s;
                    let text_max = (name_w - pencil_s - 10.0 * s).max(60.0);
                    let title_w = title_fmt
                        .as_ref()
                        .and_then(|f| Text::fitted(graphics, &profile.name, f, 0.0, text_max).ok())
                        .map_or(text_max, |t| t.width);
                    let name_rect = Rect::new(
                        name_x,
                        y - 2.0 * s,
                        (title_w + 8.0 * s).min(text_max),
                        28.0 * s,
                    );
                    draw_text(
                        ctx,
                        graphics,
                        &profile.name,
                        20.0 * s,
                        600.0,
                        name_x,
                        y,
                        text_max,
                        pal.text,
                    );
                    let pencil_r =
                        Rect::new(name_x + title_w + 8.0 * s, y + 1.0 * s, pencil_s, pencil_s);
                    let p_hot = self.hover.as_ref() == Some(&Hit::EditName);
                    if p_hot {
                        fill_rect(
                            ctx,
                            [pencil_r.x, pencil_r.y, pencil_r.w, pencil_r.h],
                            5.0 * s,
                            pal.nav_hover,
                        );
                    }
                    self.draw_sym_icon(
                        ctx,
                        "isle-edit-symbolic",
                        pencil_r.x + 5.0 * s,
                        pencil_r.y + 5.0 * s,
                        14.0 * s,
                        if p_hot { pal.accent } else { pal.secondary },
                        if p_hot { 1.0 } else { 0.8 },
                    );
                    let mut h = self.hits.borrow_mut();
                    h.push((name_rect, Hit::EditName));
                    h.push((pencil_r, Hit::EditName));
                    drop(h);
                    let sub = if profile.description.is_empty() {
                        format!(
                            "{} \u{00b7} {} desktop{}",
                            profile.summary_meta(),
                            profile.desktops.len(),
                            if profile.desktops.len() == 1 { "" } else { "s" }
                        )
                    } else {
                        profile.description.clone()
                    };
                    draw_text(
                        ctx,
                        graphics,
                        &sub,
                        12.0 * s,
                        400.0,
                        name_x,
                        y + 25.0 * s,
                        name_w,
                        pal.secondary,
                    );
                }
                y += 52.0 * s;

                // Two-column main workspace area: Center (tabs + preview + presets) | Right (Apps + Advanced).
                let right_w = RIGHT_COL_W * s;
                let center_w = (main_w - right_w - 16.0 * s).max(280.0);
                let right_x = main_x + center_w + 16.0 * s;

                // Desktop tabs row.
                let mut tx = main_x;
                let tab_h = 28.0 * s;
                for (i, group) in profile.desktops.iter().enumerate() {
                    let tw = (group.name.chars().count() as f64 * 7.2 * s + 26.0 * s)
                        .clamp(76.0 * s, 148.0 * s);
                    if tx + tw > main_x + center_w - 104.0 * s {
                        break;
                    }
                    let tr = Rect::new(tx, y, tw, tab_h);
                    let active = i == g_idx;
                    if active {
                        fill_rect(ctx, [tr.x, tr.y, tr.w, tr.h], CARD_R * s, pal.nav_on);
                        fill_rect(
                            ctx,
                            [
                                tr.x + 10.0 * s,
                                tr.bottom() - 2.5 * s,
                                tr.w - 20.0 * s,
                                2.5 * s,
                            ],
                            1.2 * s,
                            pal.accent,
                        );
                    } else if self.hover.as_ref() == Some(&Hit::DesktopTab(i)) {
                        fill_rect(ctx, [tr.x, tr.y, tr.w, tr.h], CARD_R * s, pal.nav_hover);
                    }
                    draw_text_centered(
                        ctx,
                        graphics,
                        &group.name,
                        12.0 * s,
                        if active { 600.0 } else { 400.0 },
                        tr.x + tr.w / 2.0,
                        tr.y + 6.0 * s,
                        tr.w - 12.0 * s,
                        if active { pal.text } else { pal.secondary },
                    );
                    self.hits.borrow_mut().push((tr, Hit::DesktopTab(i)));
                    tx = tr.right() + 6.0 * s;
                }
                let add_d_r = Rect::new(tx, y, 102.0 * s, tab_h);
                self.draw_secondary_button(
                    ctx,
                    graphics,
                    pal,
                    s,
                    add_d_r,
                    "Add desktop",
                    Some("isle-plus-symbolic"),
                    Hit::AddDesktop,
                );

                // Interactive Visual Desktop Preview Canvas.
                let group = &profile.desktops[g_idx];
                let presets_h = 88.0 * s;
                let preview_y = y + tab_h + 12.0 * s;
                let preview_h = (foot_y - preview_y - presets_h - 24.0 * s).max(160.0 * s);
                let preview_rect = Rect::new(main_x, preview_y, center_w, preview_h);
                self.draw_desktop_preview(ctx, graphics, pal, s, preview_rect, &profile, g_idx);

                // Layout & arrangement presets row.
                let ly = preview_rect.bottom() + 14.0 * s;
                draw_text(
                    ctx,
                    graphics,
                    "Layout & arrangement",
                    12.5 * s,
                    600.0,
                    main_x,
                    ly,
                    center_w,
                    pal.text,
                );
                let py = ly + 22.0 * s;
                let p_gap = 8.0 * s;
                let pw = (center_w - p_gap * 3.0) / 4.0;
                let ph = 56.0 * s;
                for (i, &preset) in LayoutPreset::ALL.iter().enumerate() {
                    let pr = Rect::new(main_x + i as f64 * (pw + p_gap), py, pw, ph);
                    let active = group.layout_preset == preset;
                    fill_rect(
                        ctx,
                        [pr.x, pr.y, pr.w, pr.h],
                        CARD_R * s,
                        if active { pal.nav_on } else { pal.card },
                    );
                    let _ = paint::outline_pill(
                        ctx,
                        [pr.x, pr.y, pr.w, pr.h],
                        CARD_R * s,
                        if active { pal.accent } else { pal.separator },
                        if active { 1.5 } else { 1.0 },
                    );
                    let is = 16.0 * s;
                    if active {
                        self.draw_sym_icon(
                            ctx,
                            preset.icon(),
                            pr.x + (pr.w - is) / 2.0,
                            pr.y + 10.0 * s,
                            is,
                            pal.accent,
                            1.0,
                        );
                    } else {
                        self.draw_sym_icon(
                            ctx,
                            preset.icon(),
                            pr.x + (pr.w - is) / 2.0,
                            pr.y + 10.0 * s,
                            is,
                            pal.secondary,
                            0.9,
                        );
                    }
                    draw_text_centered(
                        ctx,
                        graphics,
                        preset.label(),
                        11.0 * s,
                        if active { 600.0 } else { 400.0 },
                        pr.x + pr.w / 2.0,
                        pr.y + 32.0 * s,
                        pr.w - 6.0 * s,
                        if active { pal.text } else { pal.secondary },
                    );
                    self.hits.borrow_mut().push((pr, Hit::Preset(preset)));
                }

                // Right column: Applications list across the profile + Add App/Website + Advanced settings.
                self.draw_right_column(
                    ctx,
                    graphics,
                    pal,
                    s,
                    Rect::new(right_x, y, right_w, foot_y - y - 10.0 * s),
                    &profile,
                );
            }

            // Bottom action bar controls.
            let by = foot_y + (foot_h - 32.0 * s) / 2.0;
            self.draw_secondary_button(
                ctx,
                graphics,
                pal,
                s,
                Rect::new(main_x, by, 152.0 * s, 32.0 * s),
                "Capture current layout",
                Some("isle-capture"),
                Hit::CaptureLayout,
            );
            self.draw_secondary_button(
                ctx,
                graphics,
                pal,
                s,
                Rect::new(main_x + 160.0 * s, by, 144.0 * s, 32.0 * s),
                "Preview workspace",
                Some("isle-play-symbolic"),
                Hit::PreviewSummary,
            );

            let save_w = 132.0 * s;
            let cancel_w = 88.0 * s;
            let save_r = Rect::new(w - PAD * s - save_w, by, save_w, 32.0 * s);
            let cancel_r = Rect::new(save_r.x - 8.0 * s - cancel_w, by, cancel_w, 32.0 * s);
            self.draw_secondary_button(
                ctx,
                graphics,
                pal,
                s,
                cancel_r,
                "Cancel",
                None,
                Hit::Cancel,
            );
            self.draw_accent_button(
                ctx,
                graphics,
                pal,
                s,
                save_r,
                "Save workspace",
                None,
                Hit::Save,
            );

            // In-window themed modal overlay (Delete confirmation / Preview workspace).
            if let Some(ref modal) = self.modal {
                self.draw_modal(ctx, graphics, pal, s, w, h, modal);
            }
            // Isle-native themed dropdown / context menu overlay.
            if let Some((_, ref mut popup)) = self.menu {
                popup.draw(ctx, graphics, &self.icons, pal, w, h, s);
            }
        });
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
    ) {
        let x = 10.0 * s;
        let iw = sb_w - 20.0 * s;
        let mut y = 16.0 * s;
        draw_text(
            ctx,
            graphics,
            "Workspaces",
            16.0 * s,
            600.0,
            x + 6.0 * s,
            y,
            iw,
            pal.text,
        );
        draw_text(
            ctx,
            graphics,
            "Your saved desktop environments.",
            11.0 * s,
            400.0,
            x + 6.0 * s,
            y + 22.0 * s,
            iw,
            pal.secondary,
        );
        y += 48.0 * s;

        let foot_y = h - 126.0 * s;
        let list_h = (foot_y - y - 10.0 * s).max(40.0 * s);
        let row_h = 48.0 * s;
        let row_step = row_h + 4.0 * s;
        let total_h = self.config.profiles.len() as f64 * row_step;
        self.sidebar_max_scroll = (total_h - list_h).max(0.0);
        self.sidebar_scroll = self.sidebar_scroll.clamp(0.0, self.sidebar_max_scroll);

        unsafe {
            ctx.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: 0.0,
                    top: y as f32,
                    right: sb_w as f32,
                    bottom: (y + list_h) as f32,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
        let mut py = y - self.sidebar_scroll;
        for (i, p) in self.config.profiles.iter().enumerate() {
            let r = Rect::new(x, py, iw, row_h);
            if r.bottom() >= y && r.y <= y + list_h {
                let active = i == self.selected_profile;
                let hovered = self
                    .hover
                    .as_ref()
                    .is_some_and(|hv| hv == &Hit::Profile(i) || hv == &Hit::ProfileMore(i));
                if active {
                    fill_rect(ctx, [r.x, r.y, r.w, r.h], CARD_R * s, pal.nav_on);
                    fill_rect(
                        ctx,
                        [r.x + 2.0 * s, r.y + 11.0 * s, 3.0 * s, row_h - 22.0 * s],
                        1.5 * s,
                        pal.accent,
                    );
                } else if hovered {
                    fill_rect(ctx, [r.x, r.y, r.w, r.h], CARD_R * s, pal.nav_hover);
                }
                let icon_s = 16.0 * s;
                if active {
                    self.draw_sym_icon(
                        ctx,
                        "isle-code",
                        r.x + 13.0 * s,
                        r.y + (row_h - icon_s) / 2.0,
                        icon_s,
                        pal.accent,
                        1.0,
                    );
                } else {
                    self.draw_sym_icon(
                        ctx,
                        "isle-workspaces",
                        r.x + 13.0 * s,
                        r.y + (row_h - icon_s) / 2.0,
                        icon_s,
                        pal.secondary,
                        0.9,
                    );
                }
                // Always-discoverable three-dot context menu button on every sidebar workspace row.
                let more_s = 22.0 * s;
                let more_r = Rect::new(
                    r.right() - more_s - 5.0 * s,
                    r.y + (row_h - more_s) / 2.0,
                    more_s,
                    more_s,
                );
                let more_hot = self.hover.as_ref() == Some(&Hit::ProfileMore(i));
                if more_hot {
                    fill_rect(
                        ctx,
                        [more_r.x, more_r.y, more_r.w, more_r.h],
                        5.0 * s,
                        pal.control,
                    );
                }
                self.draw_sym_icon(
                    ctx,
                    "isle-more",
                    more_r.x + 4.0 * s,
                    more_r.y + 4.0 * s,
                    14.0 * s,
                    if more_hot { pal.text } else { pal.secondary },
                    if active || hovered || more_hot {
                        0.95
                    } else {
                        0.55
                    },
                );
                let label_w = (more_r.x - (r.x + 36.0 * s) - 4.0 * s).max(24.0);
                draw_text(
                    ctx,
                    graphics,
                    &p.name,
                    12.5 * s,
                    if active { 600.0 } else { 400.0 },
                    r.x + 36.0 * s,
                    r.y + 8.0 * s,
                    label_w,
                    if active { pal.text } else { pal.secondary },
                );
                draw_text(
                    ctx,
                    graphics,
                    &p.summary_meta(),
                    10.5 * s,
                    400.0,
                    r.x + 36.0 * s,
                    r.y + 26.0 * s,
                    label_w,
                    pal.secondary,
                );
                let mut hits = self.hits.borrow_mut();
                hits.push((r, Hit::Profile(i)));
                hits.push((more_r, Hit::ProfileMore(i)));
            }
            py += row_step;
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

        self.draw_secondary_button(
            ctx,
            graphics,
            pal,
            s,
            Rect::new(x, foot_y, iw, 32.0 * s),
            "New workspace",
            Some("isle-plus-symbolic"),
            Hit::NewProfile,
        );
        self.draw_secondary_button(
            ctx,
            graphics,
            pal,
            s,
            Rect::new(x, foot_y + 38.0 * s, iw, 32.0 * s),
            "Capture current desktop",
            Some("isle-capture"),
            Hit::CaptureDesktop,
        );
        self.draw_secondary_button(
            ctx,
            graphics,
            pal,
            s,
            Rect::new(x, foot_y + 76.0 * s, iw, 32.0 * s),
            "Capture all desktops",
            Some("isle-capture"),
            Hit::CaptureAll,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_desktop_preview(
        &self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        rect: Rect,
        profile: &ws::Profile,
        g_idx: usize,
    ) {
        fill_rect(ctx, [rect.x, rect.y, rect.w, rect.h], 8.0 * s, pal.card);
        let _ = paint::outline_pill(
            ctx,
            [rect.x, rect.y, rect.w, rect.h],
            8.0 * s,
            pal.separator,
            1.0,
        );

        let inner_pad = 12.0 * s;
        let canvas = Rect::new(
            rect.x + inner_pad,
            rect.y + inner_pad,
            (rect.w - 2.0 * inner_pad).max(60.0),
            (rect.h - 2.0 * inner_pad - 24.0 * s).max(60.0),
        );
        let group = &profile.desktops[g_idx];
        let defaults = ws::apply_preset(group.layout_preset, group.entries.len());
        let bmps = self.app_bitmaps.borrow();

        for (ei, entry) in group.entries.iter().enumerate() {
            let norm = entry.normalized.unwrap_or_else(|| defaults[ei]);
            let wx = canvas.x + norm.fx() * canvas.w;
            let wy = canvas.y + norm.fy() * canvas.h;
            let ww = (norm.fw() * canvas.w).max(52.0 * s);
            let wh = (norm.fh() * canvas.h).max(40.0 * s);
            let wr = Rect::new(wx, wy, ww, wh);
            let selected = self.selected_entry == Some((g_idx, ei));

            fill_rect(ctx, [wr.x, wr.y, wr.w, wr.h], 6.0 * s, pal.background);
            let _ = paint::outline_pill(
                ctx,
                [wr.x, wr.y, wr.w, wr.h],
                6.0 * s,
                if selected { pal.accent } else { pal.separator },
                if selected { 2.0 } else { 1.0 },
            );
            // Minimal title bar strip.
            let title_h = 18.0 * s;
            fill_rect(
                ctx,
                [wr.x + 1.0, wr.y + 1.0, (wr.w - 2.0).max(1.0), title_h],
                5.0 * s,
                pal.control,
            );
            draw_text(
                ctx,
                graphics,
                &entry.label,
                10.0 * s,
                500.0,
                wr.x + 8.0 * s,
                wr.y + 3.0 * s,
                (wr.w - 18.0 * s).max(8.0),
                pal.secondary,
            );

            // Real app icon + centered label clipped cleanly inside the preview window body (no overlap on tiny windows).
            let body_h = (wr.h - title_h).max(1.0);
            let (mx, my) = (wr.x + wr.w / 2.0, wr.y + title_h + body_h / 2.0);
            let show_body_label = wr.h >= 72.0 * s && wr.w >= 76.0 * s;
            let icon_s = if show_body_label {
                (body_h * 0.28).clamp(18.0 * s, 32.0 * s)
            } else {
                (body_h * 0.65).clamp(12.0 * s, 22.0 * s)
            };
            unsafe {
                ctx.PushAxisAlignedClip(
                    &D2D_RECT_F {
                        left: (wr.x + 2.0) as f32,
                        top: (wr.y + title_h) as f32,
                        right: (wr.right() - 2.0) as f32,
                        bottom: (wr.bottom() - 2.0) as f32,
                    },
                    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                );
            }
            let icon_y = if show_body_label {
                my - icon_s / 2.0 - 8.0 * s
            } else {
                my - icon_s / 2.0
            };
            if let Some(bmp) = bmps.get(&entry.target) {
                let _ = paint::draw_cover_in(
                    ctx,
                    bmp,
                    [mx - icon_s / 2.0, icon_y, icon_s, icon_s],
                    4.0 * s,
                    1.0,
                );
            } else {
                let fb = match entry.kind {
                    EntryKind::Url => "isle-globe",
                    EntryKind::Folder => "isle-folder",
                    EntryKind::File => "isle-file",
                    _ => "isle-apps",
                };
                self.draw_sym_icon(ctx, fb, mx - icon_s / 2.0, icon_y, icon_s, pal.text, 0.85);
            }
            if show_body_label {
                draw_text_centered(
                    ctx,
                    graphics,
                    &entry.label,
                    11.5 * s,
                    600.0,
                    mx,
                    my + icon_s / 2.0 - 2.0 * s,
                    wr.w - 14.0 * s,
                    pal.text,
                );
            }
            unsafe { ctx.PopAxisAlignedClip() };

            // Bottom-right resize handle.
            let handle_s = 12.0 * s;
            let hr = Rect::new(
                wr.right() - handle_s,
                wr.bottom() - handle_s,
                handle_s,
                handle_s,
            );
            fill_rect(
                ctx,
                [hr.x + 3.0 * s, hr.y + 3.0 * s, 6.0 * s, 6.0 * s],
                2.0 * s,
                if selected { pal.accent } else { pal.secondary },
            );

            let mut hits = self.hits.borrow_mut();
            hits.push((wr, Hit::PreviewWin(ei)));
            hits.push((hr, Hit::PreviewResize(ei)));
        }

        if group.entries.is_empty() {
            let (mx, my) = canvas.middle();
            draw_text_centered(
                ctx,
                graphics,
                "No apps assigned to this desktop yet",
                12.5 * s,
                500.0,
                mx,
                my - 8.0 * s,
                canvas.w - 30.0 * s,
                pal.secondary,
            );
            draw_text_centered(
                ctx,
                graphics,
                "Add an app or website on the right, then drag to arrange.",
                11.0 * s,
                400.0,
                mx,
                my + 12.0 * s,
                canvas.w - 30.0 * s,
                pal.secondary,
            );
        }

        // Bottom overlay metadata badge.
        let badge_text = format!(
            "{} \u{00b7} {} application{}",
            group.name,
            group.entries.len(),
            if group.entries.len() == 1 { "" } else { "s" }
        );
        let br = Rect::new(
            rect.x + 12.0 * s,
            rect.bottom() - 28.0 * s,
            190.0 * s,
            20.0 * s,
        );
        fill_rect(ctx, [br.x, br.y, br.w, br.h], 10.0 * s, pal.control);
        draw_text(
            ctx,
            graphics,
            &badge_text,
            10.5 * s,
            500.0,
            br.x + 10.0 * s,
            br.y + 3.0 * s,
            br.w - 16.0 * s,
            pal.secondary,
        );
    }

    fn picker_rows(&self) -> usize {
        ((f64::from(self.size.1) / self.scale() - 255.0) / 34.0)
            .floor()
            .max(1.0) as usize
    }

    pub fn picker_icons(&self) -> impl Iterator<Item = Entry> + '_ {
        self.picker.iter().flat_map(|picker| {
            picker
                .matches
                .iter()
                .skip(picker.first)
                .take(self.picker_rows())
                .filter_map(|&index| picker.entry(index))
        })
    }

    fn select_picker_app(&mut self, index: usize) {
        if let Some(entry) = self.picker.take().and_then(|picker| picker.entry(index)) {
            self.add_app_entry(entry);
        }
    }

    fn browse_app(&mut self) {
        if let Some(path) = workspace::pick_path(Some(self.hwnd), false, true) {
            let target = path.to_string_lossy().into_owned();
            let label = crate::apps::name_from_path(&target);
            self.picker = None;
            self.add_app_entry(new_entry(EntryKind::Executable, label, target));
        }
    }

    fn add_app_entry(&mut self, mut entry: Entry) {
        if let Some(p) = self.config.profiles.get_mut(self.selected_profile)
            && p.total_entries() < ws::MAX_ENTRIES_PER_PROFILE
            && let Some(g) = p.desktops.get_mut(self.selected_group)
        {
            let existing: Vec<&str> = g.entries.iter().map(|e| e.id.as_str()).collect();
            entry.id = next_id("ent", &existing);
            g.entries.push(entry);
            let rects = ws::apply_preset(g.layout_preset, g.entries.len());
            for (e, rect) in g.entries.iter_mut().zip(rects) {
                if e.normalized.is_none() || g.layout_preset != LayoutPreset::Custom {
                    e.normalized = Some(rect);
                }
            }
        }
    }

    fn draw_picker(
        &self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        area: Rect,
    ) {
        let Some(picker) = &self.picker else { return };
        draw_text(
            ctx,
            graphics,
            "Add application",
            13.0 * s,
            600.0,
            area.x,
            area.y,
            area.w,
            pal.text,
        );
        let search = Rect::new(area.x, area.y + 22.0 * s, area.w, 32.0 * s);
        fill_rect(
            ctx,
            [search.x, search.y, search.w, search.h],
            CARD_R * s,
            pal.control,
        );
        let _ = paint::outline_pill(
            ctx,
            [search.x, search.y, search.w, search.h],
            CARD_R * s,
            pal.accent,
            1.0,
        );
        self.draw_sym_icon(
            ctx,
            "isle-search",
            search.x + 9.0 * s,
            search.y + 9.0 * s,
            14.0 * s,
            pal.secondary,
            1.0,
        );
        let (query, ink) = if picker.query.is_empty() {
            ("Search installed apps…", pal.secondary)
        } else {
            (picker.query.as_str(), pal.text)
        };
        draw_text(
            ctx,
            graphics,
            query,
            12.0 * s,
            400.0,
            search.x + 29.0 * s,
            search.y + 8.0 * s,
            search.w - 87.0 * s,
            ink,
        );
        if !picker.query.is_empty() {
            self.draw_secondary_button(
                ctx,
                graphics,
                pal,
                s,
                Rect::new(
                    search.right() - 52.0 * s,
                    search.y + 2.0 * s,
                    50.0 * s,
                    28.0 * s,
                ),
                "Clear",
                None,
                Hit::PickerClear,
            );
        }
        let top = search.bottom() + 8.0 * s;
        if picker.matches.is_empty() {
            draw_text(
                ctx,
                graphics,
                "No matching apps",
                12.0 * s,
                400.0,
                area.x + 8.0 * s,
                top + 6.0 * s,
                area.w,
                pal.secondary,
            );
        }
        let rows = self.picker_rows();
        let bitmaps = self.app_bitmaps.borrow();
        for (row, &index) in picker
            .matches
            .iter()
            .skip(picker.first)
            .take(rows)
            .enumerate()
        {
            let app = &picker.apps[index];
            let r = Rect::new(
                area.x,
                top + row as f64 * 34.0 * s,
                area.w - 5.0 * s,
                32.0 * s,
            );
            let hit = Hit::PickerApp(index);
            let hot = self.hover.as_ref() == Some(&hit) || picker.selected == picker.first + row;
            if hot {
                fill_rect(ctx, [r.x, r.y, r.w, r.h], CARD_R * s, pal.nav_on);
            }
            if let Some(icon) = bitmaps.get(&app.target) {
                let _ = paint::draw_cover_in(
                    ctx,
                    icon,
                    [r.x + 8.0 * s, r.y + 7.0 * s, 18.0 * s, 18.0 * s],
                    3.0 * s,
                    1.0,
                );
            } else {
                self.draw_sym_icon(
                    ctx,
                    "isle-apps",
                    r.x + 9.0 * s,
                    r.y + 8.0 * s,
                    16.0 * s,
                    pal.secondary,
                    1.0,
                );
            }
            draw_text(
                ctx,
                graphics,
                &app.name,
                12.0 * s,
                400.0,
                r.x + 34.0 * s,
                r.y + 7.0 * s,
                r.w - 42.0 * s,
                pal.text,
            );
            self.hits.borrow_mut().push((r, hit));
        }
        if picker.matches.len() > rows {
            draw_scrollbar(
                ctx,
                pal,
                s,
                area.right() - 3.0 * s,
                top,
                rows as f64 * 34.0 * s,
                picker.first as f64,
                (picker.matches.len() - rows) as f64,
            );
        }
        let browse_y = area.bottom() - 34.0 * s;
        self.draw_secondary_button(
            ctx,
            graphics,
            pal,
            s,
            Rect::new(area.x, browse_y, area.w - 65.0 * s, 32.0 * s),
            "Browse executable…",
            Some("isle-folder"),
            Hit::PickerBrowse,
        );
        self.draw_secondary_button(
            ctx,
            graphics,
            pal,
            s,
            Rect::new(area.right() - 60.0 * s, browse_y, 60.0 * s, 32.0 * s),
            "Cancel",
            None,
            Hit::PickerClose,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_right_column(
        &mut self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        area: Rect,
        profile: &ws::Profile,
    ) {
        if self.picker.is_some() {
            self.draw_picker(ctx, graphics, pal, s, area);
            return;
        }
        let mut y = area.y;
        let total = profile.total_entries();
        draw_text(
            ctx,
            graphics,
            &format!("Applications ({total})"),
            13.0 * s,
            600.0,
            area.x,
            y,
            area.w,
            pal.text,
        );
        y += 22.0 * s;

        // Search input.
        let search_r = Rect::new(area.x, y, area.w, 30.0 * s);
        fill_rect(
            ctx,
            [search_r.x, search_r.y, search_r.w, search_r.h],
            CARD_R * s,
            pal.control,
        );
        let s_focused = self.focused_field == Some(TextField::SearchApps);
        let _ = paint::outline_pill(
            ctx,
            [search_r.x, search_r.y, search_r.w, search_r.h],
            CARD_R * s,
            if s_focused { pal.accent } else { pal.separator },
            if s_focused { 1.5 } else { 1.0 },
        );
        self.draw_sym_icon(
            ctx,
            "isle-search",
            search_r.x + 9.0 * s,
            search_r.y + 8.0 * s,
            13.0 * s,
            pal.secondary,
            0.85,
        );
        let (st, sc) = if self.search_apps.is_empty() {
            ("Search applications\u{2026}", pal.secondary)
        } else {
            (self.search_apps.as_str(), pal.text)
        };
        draw_text(
            ctx,
            graphics,
            st,
            12.0 * s,
            400.0,
            search_r.x + 28.0 * s,
            search_r.y + 7.0 * s,
            search_r.w - 36.0 * s,
            sc,
        );
        self.hits.borrow_mut().push((search_r, Hit::SearchApps));
        y += 38.0 * s;

        // Reserve bottom space for Add buttons + Advanced drawer.
        let adv_h = if self.advanced_open {
            162.0 * s
        } else {
            32.0 * s
        };
        let url_h = if self.adding_url { 34.0 * s } else { 0.0 };
        let bottom_reserve = 74.0 * s + url_h + adv_h + 10.0 * s;
        let list_h = (area.bottom() - y - bottom_reserve).max(70.0 * s);
        let list_r = Rect::new(area.x, y, area.w, list_h);

        let q = self.search_apps.trim().to_ascii_lowercase();
        let flat: Vec<(usize, usize, &str, &Entry)> = profile
            .desktops
            .iter()
            .enumerate()
            .flat_map(|(gi, g)| {
                g.entries
                    .iter()
                    .enumerate()
                    .map(move |(ei, e)| (gi, ei, g.name.as_str(), e))
            })
            .filter(|(_, _, _, e)| q.is_empty() || e.label.to_ascii_lowercase().contains(&q))
            .collect();

        let row_h = 36.0 * s;
        let gap = 4.0 * s;
        let content_h = flat.len() as f64 * (row_h + gap);
        self.app_max_scroll = (content_h - list_r.h).max(0.0);
        self.app_scroll = self.app_scroll.clamp(0.0, self.app_max_scroll);

        unsafe {
            ctx.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: list_r.x as f32,
                    top: list_r.y as f32,
                    right: list_r.right() as f32,
                    bottom: list_r.bottom() as f32,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
        let bmps = self.app_bitmaps.borrow();
        let mut ry = list_r.y - self.app_scroll;
        for (gi, ei, gname, entry) in flat {
            if ry + row_h < list_r.y {
                ry += row_h + gap;
                continue;
            }
            if ry > list_r.bottom() {
                break;
            }
            let r = Rect::new(list_r.x, ry, list_r.w, row_h);
            let sel = self.selected_entry == Some((gi, ei));
            fill_rect(
                ctx,
                [r.x, r.y, r.w, r.h],
                CARD_R * s,
                if sel { pal.nav_on } else { pal.card },
            );
            if sel {
                let _ = paint::outline_pill(ctx, [r.x, r.y, r.w, r.h], CARD_R * s, pal.accent, 1.0);
            }
            let is = 16.0 * s;
            if let Some(bmp) = bmps.get(&entry.target) {
                let _ = paint::draw_cover_in(
                    ctx,
                    bmp,
                    [r.x + 8.0 * s, r.y + (row_h - is) / 2.0, is, is],
                    3.0 * s,
                    1.0,
                );
            } else {
                let fb = match entry.kind {
                    EntryKind::Url => "isle-globe",
                    EntryKind::Folder => "isle-folder",
                    EntryKind::File => "isle-file",
                    _ => "isle-apps",
                };
                self.draw_sym_icon(
                    ctx,
                    fb,
                    r.x + 8.0 * s,
                    r.y + (row_h - is) / 2.0,
                    is,
                    pal.text,
                    0.82,
                );
            }

            let menu_r = Rect::new(r.right() - 24.0 * s, r.y + 6.0 * s, 20.0 * s, 24.0 * s);
            let badge_w = 60.0 * s;
            let badge_r = Rect::new(
                menu_r.x - 4.0 * s - badge_w,
                r.y + 8.0 * s,
                badge_w,
                20.0 * s,
            );
            fill_rect(
                ctx,
                [badge_r.x, badge_r.y, badge_r.w, badge_r.h],
                10.0 * s,
                pal.control,
            );
            draw_text_centered(
                ctx,
                graphics,
                gname,
                9.5 * s,
                500.0,
                badge_r.x + badge_r.w / 2.0,
                badge_r.y + 3.5 * s,
                badge_r.w - 8.0 * s,
                pal.secondary,
            );
            self.draw_sym_icon(
                ctx,
                "isle-more",
                menu_r.x + 2.0 * s,
                menu_r.y + 5.0 * s,
                14.0 * s,
                pal.secondary,
                0.85,
            );

            draw_text(
                ctx,
                graphics,
                &entry.label,
                12.0 * s,
                500.0,
                r.x + 30.0 * s,
                r.y + 9.0 * s,
                badge_r.x - (r.x + 34.0 * s),
                pal.text,
            );

            let mut hits = self.hits.borrow_mut();
            hits.push((r, Hit::EntryRow(gi, ei)));
            hits.push((badge_r, Hit::EntryDesktopBadge(gi, ei)));
            hits.push((menu_r, Hit::EntryMenu(gi, ei)));
            ry += row_h + gap;
        }
        unsafe { ctx.PopAxisAlignedClip() };
        if self.app_max_scroll > 0.5 {
            draw_scrollbar(
                ctx,
                pal,
                s,
                list_r.right() + 4.0 * s,
                list_r.y,
                list_r.h,
                self.app_scroll,
                self.app_max_scroll,
            );
        }

        y = list_r.bottom() + 8.0 * s;
        self.draw_secondary_button(
            ctx,
            graphics,
            pal,
            s,
            Rect::new(area.x, y, area.w, 30.0 * s),
            "Add application",
            Some("isle-plus-symbolic"),
            Hit::AddApp,
        );
        y += 36.0 * s;
        self.draw_secondary_button(
            ctx,
            graphics,
            pal,
            s,
            Rect::new(area.x, y, area.w, 30.0 * s),
            "Add website",
            Some("isle-link"),
            Hit::AddWebsite,
        );
        y += 36.0 * s;

        if self.adding_url {
            let ur = Rect::new(area.x, y, area.w - 54.0 * s, 28.0 * s);
            let ok_r = Rect::new(ur.right() + 4.0 * s, y, 50.0 * s, 28.0 * s);
            fill_rect(ctx, [ur.x, ur.y, ur.w, ur.h], CARD_R * s, pal.control);
            let _ = paint::outline_pill(ctx, [ur.x, ur.y, ur.w, ur.h], CARD_R * s, pal.accent, 1.2);
            let (ut, uc) = if self.url_draft.is_empty() {
                ("https://\u{2026}", pal.secondary)
            } else {
                (self.url_draft.as_str(), pal.text)
            };
            draw_text(
                ctx,
                graphics,
                ut,
                11.5 * s,
                400.0,
                ur.x + 8.0 * s,
                ur.y + 6.0 * s,
                ur.w - 14.0 * s,
                uc,
            );
            self.draw_accent_button(ctx, graphics, pal, s, ok_r, "Add", None, Hit::UrlConfirm);
            self.hits.borrow_mut().push((ur, Hit::EditUrl));
        }

        // Collapsible Advanced settings drawer.
        let adv_r = Rect::new(area.x, area.bottom() - adv_h, area.w, adv_h);
        fill_rect(
            ctx,
            [adv_r.x, adv_r.y, adv_r.w, adv_r.h],
            CARD_R * s,
            pal.card,
        );
        let _ = paint::outline_pill(
            ctx,
            [adv_r.x, adv_r.y, adv_r.w, adv_r.h],
            CARD_R * s,
            pal.separator,
            1.0,
        );
        let head_r = Rect::new(adv_r.x, adv_r.y, adv_r.w, 32.0 * s);
        self.draw_sym_icon(
            ctx,
            "isle-settings",
            head_r.x + 10.0 * s,
            head_r.y + 9.0 * s,
            14.0 * s,
            pal.secondary,
            0.9,
        );
        draw_text(
            ctx,
            graphics,
            "Advanced settings",
            12.0 * s,
            600.0,
            head_r.x + 30.0 * s,
            head_r.y + 8.0 * s,
            head_r.w - 58.0 * s,
            pal.text,
        );
        self.draw_sym_icon(
            ctx,
            if self.advanced_open {
                "isle-chevron-up-symbolic"
            } else {
                "isle-chevron-down-symbolic"
            },
            head_r.right() - 22.0 * s,
            head_r.y + 10.0 * s,
            12.0 * s,
            pal.secondary,
            0.9,
        );
        self.hits.borrow_mut().push((head_r, Hit::ToggleAdvanced));

        if self.advanced_open {
            let mut ay = head_r.bottom() + 4.0 * s;
            let group = &profile.desktops[self.selected_group];
            self.draw_secondary_button(
                ctx,
                graphics,
                pal,
                s,
                Rect::new(adv_r.x + 8.0 * s, ay, adv_r.w - 16.0 * s, 26.0 * s),
                &format!("Desktop: {}", group.mode.label()),
                None,
                Hit::DesktopModeMenu,
            );
            ay += 30.0 * s;
            let final_label = match &profile.final_desktop {
                FinalDesktop::StayOnLast => "Final: Stay on last",
                FinalDesktop::ReturnToInitial => "Final: Return to initial",
                FinalDesktop::Group(_) => "Final: Selected group",
            };
            self.draw_secondary_button(
                ctx,
                graphics,
                pal,
                s,
                Rect::new(adv_r.x + 8.0 * s, ay, adv_r.w - 16.0 * s, 26.0 * s),
                final_label,
                None,
                Hit::FinalDesktopMenu,
            );
            ay += 30.0 * s;
            let policy_label = self
                .selected_entry
                .and_then(|(gi, ei)| profile.desktops.get(gi)?.entries.get(ei))
                .map(|e| format!("Window: {}", e.window_policy().short_label()))
                .unwrap_or_else(|| "Window: Select an app".into());
            self.draw_secondary_button(
                ctx,
                graphics,
                pal,
                s,
                Rect::new(adv_r.x + 8.0 * s, ay, adv_r.w - 16.0 * s, 26.0 * s),
                &policy_label,
                None,
                Hit::PolicyMenu,
            );
            ay += 30.0 * s;
            let args_r = Rect::new(adv_r.x + 8.0 * s, ay, adv_r.w - 16.0 * s, 26.0 * s);
            fill_rect(
                ctx,
                [args_r.x, args_r.y, args_r.w, args_r.h],
                4.0 * s,
                pal.control,
            );
            let args_focused = self.focused_field == Some(TextField::Args);
            let _ = paint::outline_pill(
                ctx,
                [args_r.x, args_r.y, args_r.w, args_r.h],
                4.0 * s,
                if args_focused {
                    pal.accent
                } else {
                    pal.separator
                },
                if args_focused { 1.5 } else { 1.0 },
            );
            let args_text = self
                .selected_entry
                .and_then(|(gi, ei)| profile.desktops.get(gi)?.entries.get(ei))
                .map(|e| {
                    if e.args.is_empty() {
                        "Arguments (optional)"
                    } else {
                        e.args.as_str()
                    }
                })
                .unwrap_or("Arguments (select an app)");
            draw_text(
                ctx,
                graphics,
                args_text,
                11.0 * s,
                400.0,
                args_r.x + 8.0 * s,
                args_r.y + 5.5 * s,
                args_r.w - 14.0 * s,
                pal.secondary,
            );
            self.hits.borrow_mut().push((args_r, Hit::EditArgs));
        }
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
            let icon_s = 13.0 * s;
            let gap = 6.0 * s;
            if let Ok(fmt) = graphics.system_text((12.0 * s) as f32, 600.0)
                && let Ok(line) = Text::fitted(
                    graphics,
                    label,
                    &fmt,
                    0.0,
                    (rect.w - icon_s - gap - 12.0 * s).max(12.0),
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
                12.0 * s,
                600.0,
                rect.x + rect.w / 2.0,
                rect.y + 7.5 * s,
                rect.w - 14.0 * s,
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
            let icon_s = 12.0 * s;
            let gap = 5.0 * s;
            if let Ok(fmt) = graphics.system_text((11.5 * s) as f32, 400.0)
                && let Ok(line) = Text::fitted(
                    graphics,
                    label,
                    &fmt,
                    0.0,
                    (rect.w - icon_s - gap - 12.0 * s).max(12.0),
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
                11.5 * s,
                400.0,
                rect.x + rect.w / 2.0,
                rect.y + 7.0 * s,
                rect.w - 12.0 * s,
                pal.text,
            );
        }
        self.hits.borrow_mut().push((rect, hit));
    }

    fn draw_icon_button(
        &self,
        ctx: &ID2D1DeviceContext5,
        pal: Palette,
        s: f64,
        rect: Rect,
        icon: &'static str,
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
        self.draw_sym_icon(
            ctx,
            icon,
            rect.x + (rect.w - 16.0 * s) / 2.0,
            rect.y + (rect.h - 16.0 * s) / 2.0,
            16.0 * s,
            pal.text,
            0.9,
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

    fn preview_canvas_rect(&self) -> Rect {
        let s = self.scale();
        let w = f64::from(self.size.0);
        let h = f64::from(self.size.1);
        let main_x = SIDEBAR_W * s + PAD * s;
        let main_w = (w - main_x - PAD * s).max(400.0);
        let center_w = (main_w - RIGHT_COL_W * s - 16.0 * s).max(280.0);
        let foot_y = h - FOOT_H * s;
        let preview_y = 16.0 * s + 52.0 * s + 28.0 * s + 12.0 * s;
        let preview_h = (foot_y - preview_y - 88.0 * s - 24.0 * s).max(160.0 * s);
        let inner_pad = 12.0 * s;
        Rect::new(
            main_x + inner_pad,
            preview_y + inner_pad,
            (center_w - 2.0 * inner_pad).max(60.0),
            (preview_h - 2.0 * inner_pad - 24.0 * s).max(60.0),
        )
    }

    pub fn on_down(&mut self, x: i32, y: i32) -> ManagerAsk {
        let (fx, fy) = (f64::from(x), f64::from(y));
        if let Some((kind, popup)) = self.menu.take() {
            if let Some(pick) = popup.click(fx, fy) {
                return self.apply_menu_pick(kind, pick);
            }
            return ManagerAsk::None;
        }
        if let Some(modal) = self.modal.clone() {
            let [cancel_r, confirm_r] = *self.modal_btns.borrow();
            match modal {
                ManagerModal::ConfirmDelete { profile_idx, .. } => {
                    if confirm_r.contains(fx, fy) {
                        self.modal = None;
                        if profile_idx < self.config.profiles.len() {
                            self.config.profiles.remove(profile_idx);
                            self.selected_profile = self
                                .selected_profile
                                .min(self.config.profiles.len().saturating_sub(1));
                            self.selected_group = 0;
                            self.selected_entry = None;
                            self.focused_field = None;
                            self.rename_error = None;
                            return ManagerAsk::Persist(self.config.clone());
                        }
                    } else if cancel_r.contains(fx, fy) || !confirm_r.contains(fx, fy) {
                        self.modal = None;
                    }
                }
                ManagerModal::Preview { .. } => {
                    self.modal = None;
                }
            }
            return ManagerAsk::None;
        }
        if self.picker.is_some() {
            match self.hit_at(fx, fy) {
                Some(Hit::PickerApp(index)) => self.select_picker_app(index),
                Some(Hit::PickerBrowse) => self.browse_app(),
                Some(Hit::PickerClear) => {
                    if let Some(picker) = &mut self.picker {
                        picker.query.clear();
                        picker.filter();
                    }
                }
                Some(Hit::PickerClose) => self.picker = None,
                _ => {}
            }
            return ManagerAsk::None;
        }
        let anchor_hit = self
            .hits
            .borrow()
            .iter()
            .rev()
            .find(|(r, _)| r.contains(fx, fy))
            .map(|(r, h)| (*r, h.clone()));
        let Some((hit_rect, hit)) = anchor_hit else {
            if self.focused_field == Some(TextField::ProfileName) {
                return self.commit_rename();
            }
            self.focused_field = None;
            return ManagerAsk::None;
        };
        match hit {
            Hit::PreviewWin(ei) | Hit::PreviewResize(ei) => {
                let resize = matches!(hit, Hit::PreviewResize(_));
                self.selected_entry = Some((self.selected_group, ei));
                if let Some(p) = self.config.profiles.get(self.selected_profile)
                    && let Some(g) = p.desktops.get(self.selected_group)
                    && let Some(e) = g.entries.get(ei)
                {
                    let defaults = ws::apply_preset(g.layout_preset, g.entries.len());
                    let orig = e.normalized.unwrap_or(defaults[ei]);
                    self.drag = Some(DragState {
                        entry_idx: ei,
                        resize,
                        start_x: fx,
                        start_y: fy,
                        orig,
                        canvas: self.preview_canvas_rect(),
                    });
                    unsafe { SetCapture(self.hwnd) };
                }
                ManagerAsk::None
            }
            Hit::Profile(i) => {
                self.selected_profile = i;
                self.selected_group = 0;
                self.selected_entry = None;
                self.focused_field = None;
                self.rename_error = None;
                ManagerAsk::None
            }
            Hit::ProfileMore(i) => {
                let s = self.scale();
                self.open_profile_menu(i, hit_rect.x, hit_rect.bottom() + 4.0 * s);
                ManagerAsk::None
            }
            Hit::NewProfile => {
                let existing: Vec<&str> =
                    self.config.profiles.iter().map(|p| p.id.as_str()).collect();
                let id = next_id("ws", &existing);
                let n = self.config.profiles.len() + 1;
                self.config.profiles.push(ws::Profile {
                    id,
                    name: format!("Workspace {n}"),
                    description: String::new(),
                    icon: "isle-workspaces".into(),
                    desktops: vec![ws::DesktopGroup {
                        id: "desk-1".into(),
                        name: "Desktop 1".into(),
                        mode: DesktopMode::Current,
                        layout_preset: LayoutPreset::Split,
                        entries: Vec::new(),
                    }],
                    final_desktop: FinalDesktop::StayOnLast,
                    entries: Vec::new(),
                    virtual_desktop: ws::VirtualDesktopPref::Current,
                });
                self.selected_profile = self.config.profiles.len() - 1;
                self.selected_group = 0;
                self.selected_entry = None;
                ManagerAsk::None
            }
            Hit::CaptureDesktop => {
                self.capture_into_new_profile(false);
                ManagerAsk::None
            }
            Hit::CaptureAll => {
                self.capture_into_new_profile(true);
                ManagerAsk::None
            }
            Hit::CaptureLayout => {
                self.capture_into_current_group();
                ManagerAsk::None
            }
            Hit::EditName => {
                if self.focused_field != Some(TextField::ProfileName) {
                    self.begin_rename(self.selected_profile);
                }
                ManagerAsk::None
            }
            Hit::SearchApps => {
                self.focused_field = Some(TextField::SearchApps);
                ManagerAsk::None
            }
            Hit::EditArgs => {
                self.focused_field = Some(TextField::Args);
                ManagerAsk::None
            }
            Hit::EditUrl => {
                self.focused_field = Some(TextField::UrlInput);
                ManagerAsk::None
            }
            Hit::DesktopTab(i) => {
                self.selected_group = i;
                self.selected_entry = None;
                ManagerAsk::None
            }
            Hit::AddDesktop => {
                if let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                    && p.desktops.len() < ws::MAX_DESKTOPS_PER_PROFILE
                {
                    let existing: Vec<&str> = p.desktops.iter().map(|g| g.id.as_str()).collect();
                    let id = next_id("desk", &existing);
                    let n = p.desktops.len() + 1;
                    p.desktops.push(ws::DesktopGroup {
                        id,
                        name: format!("Desktop {n}"),
                        mode: DesktopMode::New,
                        layout_preset: LayoutPreset::Split,
                        entries: Vec::new(),
                    });
                    self.selected_group = p.desktops.len() - 1;
                }
                ManagerAsk::None
            }
            Hit::Preset(preset) => {
                if let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                    && let Some(g) = p.desktops.get_mut(self.selected_group)
                {
                    g.layout_preset = preset;
                    let rects = ws::apply_preset(preset, g.entries.len());
                    for (entry, norm) in g.entries.iter_mut().zip(rects) {
                        entry.normalized = Some(norm);
                    }
                }
                ManagerAsk::None
            }
            Hit::EntryRow(gi, ei) => {
                self.selected_group = gi;
                self.selected_entry = Some((gi, ei));
                ManagerAsk::None
            }
            Hit::EntryDesktopBadge(gi, ei) => {
                let s = self.scale();
                self.open_move_entry_menu(gi, ei, hit_rect.x, hit_rect.bottom() + 4.0 * s);
                ManagerAsk::None
            }
            Hit::EntryMenu(gi, ei) => {
                let s = self.scale();
                self.open_entry_action_menu(gi, ei, hit_rect.x, hit_rect.bottom() + 4.0 * s);
                ManagerAsk::None
            }
            Hit::AddApp => {
                let apps = self
                    .picker_index
                    .get_or_insert_with(|| std::sync::Arc::new(workspace::picker_apps()));
                let mut picker = AppPicker {
                    apps: std::sync::Arc::clone(apps),
                    query: String::new(),
                    matches: Vec::new(),
                    first: 0,
                    selected: 0,
                };
                picker.filter();
                self.picker = Some(picker);
                ManagerAsk::None
            }
            Hit::PickerApp(_) | Hit::PickerBrowse | Hit::PickerClear | Hit::PickerClose => {
                ManagerAsk::None
            }
            Hit::AddWebsite => {
                self.adding_url = !self.adding_url;
                if self.adding_url {
                    self.focused_field = Some(TextField::UrlInput);
                    self.url_draft = "https://".into();
                }
                ManagerAsk::None
            }
            Hit::UrlConfirm => {
                self.commit_url();
                ManagerAsk::None
            }
            Hit::ToggleAdvanced => {
                self.advanced_open = !self.advanced_open;
                ManagerAsk::None
            }
            Hit::DesktopModeMenu => {
                let s = self.scale();
                let cur = self
                    .config
                    .profiles
                    .get(self.selected_profile)
                    .and_then(|p| p.desktops.get(self.selected_group))
                    .map(|g| g.mode.clone())
                    .unwrap_or(DesktopMode::Current);
                let entries = [
                    (0, "Current desktop", cur == DesktopMode::Current),
                    (1, "New desktop (Win+Ctrl+D)", cur == DesktopMode::New),
                    (2, "Next desktop (Win+Ctrl+Right)", cur == DesktopMode::Next),
                    (
                        3,
                        "Previous desktop (Win+Ctrl+Left)",
                        cur == DesktopMode::Previous,
                    ),
                ]
                .into_iter()
                .map(|(id, label, checked)| MenuEntry::Item {
                    id,
                    label: label.into(),
                    icon: None,
                    checked,
                    destructive: false,
                })
                .collect();
                self.menu = Some((
                    ManagerMenuKind::DesktopMode,
                    PopupMenu::new(hit_rect.x, hit_rect.y, hit_rect.w / s, entries),
                ));
                ManagerAsk::None
            }
            Hit::FinalDesktopMenu => {
                let s = self.scale();
                let mut entries = Vec::new();
                let mut group_ids = Vec::new();
                if let Some(p) = self.config.profiles.get(self.selected_profile) {
                    entries.push(MenuEntry::Item {
                        id: 0,
                        label: "Stay on last desktop".into(),
                        icon: None,
                        checked: matches!(p.final_desktop, FinalDesktop::StayOnLast),
                        destructive: false,
                    });
                    entries.push(MenuEntry::Item {
                        id: 1,
                        label: "Return to initial desktop".into(),
                        icon: None,
                        checked: matches!(p.final_desktop, FinalDesktop::ReturnToInitial),
                        destructive: false,
                    });
                    for (idx, g) in p.desktops.iter().enumerate() {
                        entries.push(MenuEntry::Item {
                            id: idx + 2,
                            label: format!("Switch to {}", g.name),
                            icon: None,
                            checked: matches!(&p.final_desktop, FinalDesktop::Group(id) if id == &g.id),
                            destructive: false,
                        });
                        group_ids.push(g.id.clone());
                    }
                }
                self.menu = Some((
                    ManagerMenuKind::FinalDesktop(group_ids),
                    PopupMenu::new(hit_rect.x, hit_rect.y, hit_rect.w / s, entries),
                ));
                ManagerAsk::None
            }
            Hit::PolicyMenu => {
                let Some((gi, ei)) = self.selected_entry else {
                    return ManagerAsk::None;
                };
                let s = self.scale();
                let cur = self
                    .config
                    .profiles
                    .get(self.selected_profile)
                    .and_then(|p| p.desktops.get(gi))
                    .and_then(|g| g.entries.get(ei))
                    .map(|e| e.window_policy())
                    .unwrap_or(WindowPolicy::ReuseAndMove);
                let entries = WindowPolicy::ALL
                    .iter()
                    .enumerate()
                    .map(|(id, p)| MenuEntry::Item {
                        id,
                        label: p.label().into(),
                        icon: None,
                        checked: *p == cur,
                        destructive: false,
                    })
                    .collect();
                self.menu = Some((
                    ManagerMenuKind::Policy(gi, ei),
                    PopupMenu::new(hit_rect.x, hit_rect.y, hit_rect.w / s, entries),
                ));
                ManagerAsk::None
            }
            Hit::ProfileMenu => {
                let s = self.scale();
                let entries = vec![
                    MenuEntry::Item {
                        id: 0,
                        label: "Rename workspace".into(),
                        icon: Some("isle-edit-symbolic"),
                        checked: false,
                        destructive: false,
                    },
                    MenuEntry::Item {
                        id: 1,
                        label: "Duplicate workspace".into(),
                        icon: Some("isle-workspaces"),
                        checked: false,
                        destructive: false,
                    },
                    MenuEntry::Item {
                        id: 2,
                        label: "Remove active desktop".into(),
                        icon: Some("isle-minus-symbolic"),
                        checked: false,
                        destructive: false,
                    },
                    MenuEntry::Separator,
                    MenuEntry::Item {
                        id: 3,
                        label: "Delete workspace".into(),
                        icon: Some("isle-trash"),
                        checked: false,
                        destructive: true,
                    },
                ];
                self.menu = Some((
                    ManagerMenuKind::HeaderProfile,
                    PopupMenu::new(hit_rect.x, hit_rect.bottom() + 4.0 * s, 188.0, entries),
                ));
                ManagerAsk::None
            }
            Hit::PreviewSummary => {
                if let Some(p) = self.config.profiles.get(self.selected_profile) {
                    self.modal = Some(ManagerModal::Preview {
                        title: format!("Preview \u{2014} {}", p.name),
                        body: p.preview_text(),
                    });
                }
                ManagerAsk::None
            }
            Hit::LaunchWorkspace => {
                if let Some(p) = self.config.profiles.get(self.selected_profile) {
                    return ManagerAsk::Launch(p.id.clone(), self.config.clone());
                }
                ManagerAsk::None
            }
            Hit::Save => ManagerAsk::Save(self.config.clone()),
            Hit::Cancel => ManagerAsk::Cancel,
        }
    }

    pub fn on_rdown(&mut self, x: i32, y: i32) -> bool {
        if self.modal.is_some() || self.picker.is_some() {
            return false;
        }
        let (fx, fy) = (f64::from(x), f64::from(y));
        if let Some(Hit::Profile(i)) | Some(Hit::ProfileMore(i)) = self.hit_at(fx, fy) {
            self.open_profile_menu(i, fx, fy);
            return true;
        }
        self.menu.take().is_some()
    }

    pub fn on_move(&mut self, x: i32, y: i32) -> bool {
        if let Some((_, ref mut popup)) = self.menu {
            return popup.on_move(f64::from(x), f64::from(y));
        }
        if self.modal.is_some() {
            return false;
        }
        let (fx, fy) = (f64::from(x), f64::from(y));
        if let Some(d) = self.drag {
            let dx = (fx - d.start_x) / d.canvas.w.max(1.0);
            let dy = (fy - d.start_y) / d.canvas.h.max(1.0);
            let next = if d.resize {
                NormalizedRect::new(d.orig.fx(), d.orig.fy(), d.orig.fw() + dx, d.orig.fh() + dy)
            } else {
                NormalizedRect::new(d.orig.fx() + dx, d.orig.fy() + dy, d.orig.fw(), d.orig.fh())
            };
            if let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                && let Some(g) = p.desktops.get_mut(self.selected_group)
                && let Some(e) = g.entries.get_mut(d.entry_idx)
            {
                e.normalized = Some(next);
                g.layout_preset = LayoutPreset::Custom;
            }
            return true;
        }
        let next = self.hit_at(fx, fy);
        let changed = next != self.hover;
        self.hover = next;
        changed
    }

    pub fn on_up(&mut self) {
        if self.drag.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }

    pub fn on_wheel(&mut self, delta: i32, x: i32) -> bool {
        let rows = self.picker_rows();
        if let Some(picker) = &mut self.picker {
            let previous = picker.first;
            picker.first = picker
                .first
                .saturating_add_signed(-(delta / 120) as isize * 3)
                .min(picker.matches.len().saturating_sub(rows));
            return picker.first != previous;
        }
        let s = self.scale();
        if let Some((_, ref mut popup)) = self.menu {
            return popup.on_wheel(delta, s);
        }
        let step = f64::from(delta) / 120.0 * 36.0 * s;
        if f64::from(x) < SIDEBAR_W * self.scale() {
            let prev = self.sidebar_scroll;
            self.sidebar_scroll = (self.sidebar_scroll - step).clamp(0.0, self.sidebar_max_scroll);
            return (self.sidebar_scroll - prev).abs() > 0.1;
        }
        let prev = self.app_scroll;
        self.app_scroll = (self.app_scroll - step).clamp(0.0, self.app_max_scroll);
        (self.app_scroll - prev).abs() > 0.1
    }

    pub fn on_key(&mut self, vk: u16) -> Option<ManagerAsk> {
        let rows = self.picker_rows();
        if let Some(picker) = &mut self.picker {
            match vk {
                k if k == VK_ESCAPE.0 => self.picker = None,
                k if k == VK_BACK.0 => {
                    if unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0 {
                        picker.query.clear();
                    } else {
                        picker.query.pop();
                    }
                    picker.filter();
                }
                k if k == VK_RETURN.0 => {
                    if let Some(&index) = picker.matches.get(picker.selected) {
                        self.select_picker_app(index);
                    }
                }
                k if k == VK_UP.0 || k == VK_DOWN.0 => {
                    picker.selected = picker
                        .selected
                        .saturating_add_signed(if k == VK_UP.0 { -1 } else { 1 })
                        .min(picker.matches.len().saturating_sub(1));
                    picker.first = picker
                        .first
                        .min(picker.selected)
                        .max((picker.selected + 1).saturating_sub(rows));
                }
                _ => {}
            }
            return Some(ManagerAsk::None);
        }
        if let Some((kind, mut popup)) = self.menu.take() {
            let (handled, picked, close) = popup.on_key(vk);
            if !close {
                self.menu = Some((kind, popup));
                if handled {
                    return Some(ManagerAsk::None);
                }
            } else {
                if let Some(pick) = picked {
                    return Some(self.apply_menu_pick(kind, pick));
                }
                if handled {
                    return Some(ManagerAsk::None);
                }
            }
        }
        if let Some(modal) = self.modal.clone() {
            if vk == VK_ESCAPE.0 {
                self.modal = None;
                return Some(ManagerAsk::None);
            }
            if vk == VK_RETURN.0 {
                self.modal = None;
                if let ManagerModal::ConfirmDelete { profile_idx, .. } = modal
                    && profile_idx < self.config.profiles.len()
                {
                    self.config.profiles.remove(profile_idx);
                    self.selected_profile = self
                        .selected_profile
                        .min(self.config.profiles.len().saturating_sub(1));
                    self.selected_group = 0;
                    self.selected_entry = None;
                    return Some(ManagerAsk::Persist(self.config.clone()));
                }
                return Some(ManagerAsk::None);
            }
            return Some(ManagerAsk::None);
        }
        if vk == VK_ESCAPE.0 {
            if self.focused_field == Some(TextField::ProfileName) {
                self.focused_field = None;
                self.rename_error = None;
                return Some(ManagerAsk::None);
            }
            self.focused_field = None;
            self.adding_url = false;
            return Some(ManagerAsk::None);
        }
        if vk == VK_RETURN.0 && self.focused_field == Some(TextField::ProfileName) {
            return Some(self.commit_rename());
        }
        if vk == VK_RETURN.0 && self.focused_field == Some(TextField::UrlInput) {
            self.commit_url();
            return Some(ManagerAsk::None);
        }
        if vk == VK_BACK.0 {
            match self.focused_field {
                Some(TextField::ProfileName) => {
                    self.rename_draft.pop();
                    self.rename_error = None;
                    return Some(ManagerAsk::None);
                }
                Some(TextField::SearchApps) => {
                    self.search_apps.pop();
                    return Some(ManagerAsk::None);
                }
                Some(TextField::UrlInput) => {
                    self.url_draft.pop();
                    return Some(ManagerAsk::None);
                }
                Some(TextField::Args) => {
                    if let Some((gi, ei)) = self.selected_entry
                        && let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                        && let Some(g) = p.desktops.get_mut(gi)
                        && let Some(e) = g.entries.get_mut(ei)
                    {
                        e.args.pop();
                        return Some(ManagerAsk::None);
                    }
                }
                None => {}
            }
        }
        None
    }

    pub fn on_char(&mut self, ch: char) -> bool {
        if ch.is_control() || self.modal.is_some() || self.menu.is_some() {
            return false;
        }
        if let Some(picker) = &mut self.picker {
            if picker.query.len() < 256 {
                picker.query.push(ch);
                picker.filter();
                return true;
            }
            return false;
        }
        match self.focused_field {
            Some(TextField::ProfileName) => {
                if self.rename_draft.chars().count() < 64 {
                    self.rename_draft.push(ch);
                    self.rename_error = None;
                }
                return true;
            }
            Some(TextField::SearchApps) => {
                self.search_apps.push(ch);
                return true;
            }
            Some(TextField::UrlInput) => {
                self.url_draft.push(ch);
                return true;
            }
            Some(TextField::Args) => {
                if let Some((gi, ei)) = self.selected_entry
                    && let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                    && let Some(g) = p.desktops.get_mut(gi)
                    && let Some(e) = g.entries.get_mut(ei)
                {
                    e.args.push(ch);
                    return true;
                }
            }
            None => {}
        }
        false
    }

    fn begin_rename(&mut self, idx: usize) {
        if let Some(p) = self.config.profiles.get(idx) {
            self.selected_profile = idx;
            self.rename_draft = p.name.clone();
            self.rename_error = None;
            self.focused_field = Some(TextField::ProfileName);
        }
    }

    fn commit_rename(&mut self) -> ManagerAsk {
        let trimmed = self.rename_draft.trim().to_owned();
        if trimmed.is_empty() {
            self.rename_error = Some("Workspace name cannot be empty.".into());
            return ManagerAsk::None;
        }
        let lower = trimmed.to_ascii_lowercase();
        let dup = self.config.profiles.iter().enumerate().any(|(i, p)| {
            i != self.selected_profile && p.name.trim().to_ascii_lowercase() == lower
        });
        if dup {
            self.rename_error = Some("A workspace with this name already exists.".into());
            return ManagerAsk::None;
        }
        self.rename_error = None;
        self.focused_field = None;
        if let Some(p) = self.config.profiles.get_mut(self.selected_profile)
            && p.name != trimmed
        {
            p.name = trimmed;
            return ManagerAsk::Persist(self.config.clone());
        }
        ManagerAsk::None
    }

    fn open_profile_menu(&mut self, idx: usize, x: f64, y: f64) {
        let entries = vec![
            MenuEntry::Item {
                id: 0,
                label: "Rename".into(),
                icon: Some("isle-edit-symbolic"),
                checked: false,
                destructive: false,
            },
            MenuEntry::Item {
                id: 1,
                label: "Duplicate".into(),
                icon: Some("isle-workspaces"),
                checked: false,
                destructive: false,
            },
            MenuEntry::Separator,
            MenuEntry::Item {
                id: 2,
                label: "Delete".into(),
                icon: Some("isle-trash"),
                checked: false,
                destructive: true,
            },
        ];
        self.menu = Some((
            ManagerMenuKind::Profile(idx),
            PopupMenu::new(x, y, 160.0, entries),
        ));
    }

    fn duplicate_profile(&mut self, idx: usize) {
        if let Some(mut copy) = self.config.profiles.get(idx).cloned() {
            let existing: Vec<&str> = self.config.profiles.iter().map(|p| p.id.as_str()).collect();
            copy.id = next_id("ws", &existing);
            copy.name = format!("{} (copy)", copy.name);
            self.config.profiles.push(copy);
            self.selected_profile = self.config.profiles.len() - 1;
            self.selected_group = 0;
            self.selected_entry = None;
        }
    }

    fn ask_delete_profile(&mut self, idx: usize) {
        if let Some(p) = self.config.profiles.get(idx) {
            self.modal = Some(ManagerModal::ConfirmDelete {
                profile_idx: idx,
                name: p.name.clone(),
            });
        }
    }

    fn apply_menu_pick(&mut self, kind: ManagerMenuKind, pick: usize) -> ManagerAsk {
        match kind {
            ManagerMenuKind::Profile(idx) => {
                match pick {
                    0 => self.begin_rename(idx),
                    1 => self.duplicate_profile(idx),
                    _ => self.ask_delete_profile(idx),
                }
                ManagerAsk::None
            }
            ManagerMenuKind::HeaderProfile => {
                match pick {
                    0 => self.begin_rename(self.selected_profile),
                    1 => self.duplicate_profile(self.selected_profile),
                    2 => {
                        if let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                            && p.desktops.len() > 1
                        {
                            p.desktops.remove(self.selected_group);
                            self.selected_group = self.selected_group.min(p.desktops.len() - 1);
                            self.selected_entry = None;
                        }
                    }
                    _ => self.ask_delete_profile(self.selected_profile),
                }
                ManagerAsk::None
            }
            ManagerMenuKind::DesktopMode => {
                if let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                    && let Some(g) = p.desktops.get_mut(self.selected_group)
                {
                    g.mode = match pick {
                        0 => DesktopMode::Current,
                        1 => DesktopMode::New,
                        2 => DesktopMode::Next,
                        _ => DesktopMode::Previous,
                    };
                }
                ManagerAsk::None
            }
            ManagerMenuKind::FinalDesktop(group_ids) => {
                if let Some(p) = self.config.profiles.get_mut(self.selected_profile) {
                    p.final_desktop = match pick {
                        0 => FinalDesktop::StayOnLast,
                        1 => FinalDesktop::ReturnToInitial,
                        i => group_ids
                            .get(i - 2)
                            .cloned()
                            .map_or(FinalDesktop::StayOnLast, FinalDesktop::Group),
                    };
                }
                ManagerAsk::None
            }
            ManagerMenuKind::Policy(gi, ei) => {
                if let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                    && let Some(g) = p.desktops.get_mut(gi)
                    && let Some(e) = g.entries.get_mut(ei)
                {
                    e.policy = Some(WindowPolicy::from_index(pick));
                }
                ManagerAsk::None
            }
            ManagerMenuKind::MoveEntry(from_g, ei) => {
                if pick != from_g
                    && let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                    && ei < p.desktops[from_g].entries.len()
                    && pick < p.desktops.len()
                {
                    let item = p.desktops[from_g].entries.remove(ei);
                    p.desktops[pick].entries.push(item);
                    self.selected_group = pick;
                    self.selected_entry = Some((pick, p.desktops[pick].entries.len() - 1));
                }
                ManagerAsk::None
            }
            ManagerMenuKind::EntryActions(gi, ei) => {
                match pick {
                    0 => {
                        let s = self.scale();
                        let ax = f64::from(self.size.0) - RIGHT_COL_W * s;
                        self.open_move_entry_menu(gi, ei, ax, 200.0 * s);
                    }
                    1 => {
                        if ei > 0
                            && let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                        {
                            p.desktops[gi].entries.swap(ei, ei - 1);
                        }
                    }
                    2 => {
                        if let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                            && ei + 1 < p.desktops[gi].entries.len()
                        {
                            p.desktops[gi].entries.swap(ei, ei + 1);
                        }
                    }
                    _ => {
                        if let Some(p) = self.config.profiles.get_mut(self.selected_profile)
                            && ei < p.desktops[gi].entries.len()
                        {
                            p.desktops[gi].entries.remove(ei);
                            self.selected_entry = None;
                        }
                    }
                }
                ManagerAsk::None
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_modal(
        &self,
        ctx: &ID2D1DeviceContext5,
        graphics: &Graphics,
        pal: Palette,
        s: f64,
        w: f64,
        h: f64,
        modal: &ManagerModal,
    ) {
        let dark = settings_window::dark_mode();
        let contrast = settings_window::high_contrast();
        fill_rect(
            ctx,
            [0.0, 0.0, w, h],
            0.0,
            color(0.0, 0.0, 0.0, if dark { 0.55 } else { 0.28 }),
        );
        let (card_w, card_h) = match modal {
            ManagerModal::ConfirmDelete { .. } => (420.0 * s, 174.0 * s),
            ManagerModal::Preview { .. } => (480.0 * s, 320.0 * s),
        };
        let cx = (w - card_w) / 2.0;
        let cy = (h - card_h) / 2.0;
        let bg = if contrast {
            pal.background
        } else if dark {
            color(0.155, 0.155, 0.155, 0.99)
        } else {
            color(0.985, 0.985, 0.985, 0.99)
        };
        fill_rect(ctx, [cx, cy, card_w, card_h], 10.0 * s, bg);
        let _ = paint::outline_pill(ctx, [cx, cy, card_w, card_h], 10.0 * s, pal.separator, 1.0);

        match modal {
            ManagerModal::ConfirmDelete { name, .. } => {
                draw_text(
                    ctx,
                    graphics,
                    &format!("Delete \u{201c}{name}\u{201d}?"),
                    17.0 * s,
                    600.0,
                    cx + 22.0 * s,
                    cy + 20.0 * s,
                    card_w - 44.0 * s,
                    pal.text,
                );
                draw_text(
                    ctx,
                    graphics,
                    "This removes the saved workspace from Isle only.",
                    12.5 * s,
                    400.0,
                    cx + 22.0 * s,
                    cy + 54.0 * s,
                    card_w - 44.0 * s,
                    pal.secondary,
                );
                draw_text(
                    ctx,
                    graphics,
                    "Running apps and Windows virtual desktops will not be affected.",
                    12.0 * s,
                    400.0,
                    cx + 22.0 * s,
                    cy + 74.0 * s,
                    card_w - 44.0 * s,
                    pal.secondary,
                );

                let btn_h = 32.0 * s;
                let by = cy + card_h - btn_h - 18.0 * s;
                let del_w = 136.0 * s;
                let can_w = 92.0 * s;
                let del_r = Rect::new(cx + card_w - 22.0 * s - del_w, by, del_w, btn_h);
                let can_r = Rect::new(del_r.x - 10.0 * s - can_w, by, can_w, btn_h);

                fill_rect(
                    ctx,
                    [can_r.x, can_r.y, can_r.w, can_r.h],
                    CARD_R * s,
                    pal.control,
                );
                let _ = paint::outline_pill(
                    ctx,
                    [can_r.x, can_r.y, can_r.w, can_r.h],
                    CARD_R * s,
                    pal.separator,
                    1.0,
                );
                draw_text_centered(
                    ctx,
                    graphics,
                    "Cancel",
                    12.0 * s,
                    500.0,
                    can_r.x + can_r.w / 2.0,
                    can_r.y + 7.5 * s,
                    can_r.w - 12.0 * s,
                    pal.text,
                );

                let danger = color(look::RED[0], look::RED[1], look::RED[2], 1.0);
                fill_rect(
                    ctx,
                    [del_r.x, del_r.y, del_r.w, del_r.h],
                    CARD_R * s,
                    danger,
                );
                draw_text_centered(
                    ctx,
                    graphics,
                    "Delete workspace",
                    12.0 * s,
                    600.0,
                    del_r.x + del_r.w / 2.0,
                    del_r.y + 7.5 * s,
                    del_r.w - 12.0 * s,
                    color(1.0, 1.0, 1.0, 1.0),
                );
                *self.modal_btns.borrow_mut() = [can_r, del_r];
            }
            ManagerModal::Preview { title, body } => {
                draw_text(
                    ctx,
                    graphics,
                    title,
                    16.0 * s,
                    600.0,
                    cx + 22.0 * s,
                    cy + 18.0 * s,
                    card_w - 44.0 * s,
                    pal.text,
                );
                let mut ly = cy + 52.0 * s;
                for line in body.lines().take(12) {
                    draw_text(
                        ctx,
                        graphics,
                        line,
                        12.0 * s,
                        400.0,
                        cx + 22.0 * s,
                        ly,
                        card_w - 44.0 * s,
                        pal.secondary,
                    );
                    ly += 18.0 * s;
                }
                let btn_h = 32.0 * s;
                let close_w = 96.0 * s;
                let close_r = Rect::new(
                    cx + card_w - 22.0 * s - close_w,
                    cy + card_h - btn_h - 18.0 * s,
                    close_w,
                    btn_h,
                );
                fill_rect(
                    ctx,
                    [close_r.x, close_r.y, close_r.w, close_r.h],
                    CARD_R * s,
                    pal.accent,
                );
                draw_text_centered(
                    ctx,
                    graphics,
                    "Close",
                    12.0 * s,
                    600.0,
                    close_r.x + close_r.w / 2.0,
                    close_r.y + 7.5 * s,
                    close_r.w - 12.0 * s,
                    pal.on_accent,
                );
                *self.modal_btns.borrow_mut() = [close_r, close_r];
            }
        }
    }

    fn commit_url(&mut self) {
        if let Ok(url) = validate_url(&self.url_draft)
            && let Some(p) = self.config.profiles.get_mut(self.selected_profile)
            && let Some(g) = p.desktops.get_mut(self.selected_group)
        {
            let label = url
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .split('/')
                .next()
                .unwrap_or("Website")
                .to_owned();
            let existing: Vec<&str> = g.entries.iter().map(|e| e.id.as_str()).collect();
            g.entries.push(Entry {
                id: next_id("ent", &existing),
                label,
                kind: EntryKind::Url,
                target: url,
                args: String::new(),
                reuse_window: true,
                policy: Some(WindowPolicy::ReuseAndMove),
                layout: None,
                normalized: None,
            });
            let rects = ws::apply_preset(g.layout_preset, g.entries.len());
            for (e, n) in g.entries.iter_mut().zip(rects) {
                if e.normalized.is_none() || g.layout_preset != LayoutPreset::Custom {
                    e.normalized = Some(n);
                }
            }
            self.adding_url = false;
            self.focused_field = None;
        }
    }

    fn open_move_entry_menu(&mut self, from_g: usize, ei: usize, x: f64, y: f64) {
        let Some(p) = self.config.profiles.get(self.selected_profile) else {
            return;
        };
        let entries = p
            .desktops
            .iter()
            .enumerate()
            .map(|(idx, g)| MenuEntry::Item {
                id: idx,
                label: format!("Move to {}", g.name),
                icon: None,
                checked: idx == from_g,
                destructive: false,
            })
            .collect();
        self.menu = Some((
            ManagerMenuKind::MoveEntry(from_g, ei),
            PopupMenu::new(x, y, 168.0, entries),
        ));
    }

    fn open_entry_action_menu(&mut self, gi: usize, ei: usize, x: f64, y: f64) {
        let entries = vec![
            MenuEntry::Item {
                id: 0,
                label: "Move to desktop\u{2026}".into(),
                icon: Some("isle-workspaces"),
                checked: false,
                destructive: false,
            },
            MenuEntry::Item {
                id: 1,
                label: "Move up".into(),
                icon: Some("isle-chevron-up-symbolic"),
                checked: false,
                destructive: false,
            },
            MenuEntry::Item {
                id: 2,
                label: "Move down".into(),
                icon: Some("isle-chevron-down-symbolic"),
                checked: false,
                destructive: false,
            },
            MenuEntry::Separator,
            MenuEntry::Item {
                id: 3,
                label: "Remove".into(),
                icon: Some("isle-trash"),
                checked: false,
                destructive: true,
            },
        ];
        self.menu = Some((
            ManagerMenuKind::EntryActions(gi, ei),
            PopupMenu::new(x, y, 176.0, entries),
        ));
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
fn draw_text_centered(
    ctx: &ID2D1DeviceContext5,
    graphics: &Graphics,
    text: &str,
    size: f64,
    weight: f32,
    cx: f64,
    y: f64,
    max_w: f64,
    col: D2D1_COLOR_F,
) {
    if let Ok(fmt) = graphics.system_text(size as f32, weight)
        && let Ok(line) = Text::fitted(graphics, text, &fmt, 0.0, max_w)
    {
        let _ = line.draw(ctx, cx - line.width / 2.0, y, col);
    }
}

unsafe extern "system" fn manager_proc(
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
            super::with_app(|app| app.workspace_manager_resize());
            LRESULT(0)
        }
        WM_PAINT => {
            let _ = unsafe { windows::Win32::Graphics::Gdi::ValidateRect(Some(hwnd), None) };
            super::with_app(|app| app.workspace_manager_draw());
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
            super::with_app(|app| app.workspace_manager_resize());
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
            super::with_app(|app| {
                if let Some(ref mut m) = app.workspace_manager {
                    m.theme();
                }
                app.workspace_manager_draw();
            });
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            super::with_app(|app| app.workspace_manager_down(x, y));
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            super::with_app(|app| app.workspace_manager_rdown(x, y));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            super::with_app(|app| app.workspace_manager_move(x, y));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            super::with_app(|app| app.workspace_manager_up());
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
            super::with_app(|app| app.workspace_manager_wheel(delta, pt.x));
            LRESULT(0)
        }
        WM_KEYDOWN => {
            super::with_app(|app| app.workspace_manager_key(wparam.0 as u16));
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                super::with_app(|app| app.workspace_manager_char(ch));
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
            super::with_app(|app| app.workspace_manager = None);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod picker_tests {
    use super::*;

    #[test]
    fn installed_apps_match_partial_display_names_and_executables_without_a_menu_cap() {
        let mut apps = (0..55)
            .map(|i| workspace::PickerApp {
                name: format!("App {i}"),
                target: format!("app{i}"),
                search: format!("app {i}"),
                kind: EntryKind::App,
            })
            .collect::<Vec<_>>();
        apps.push(workspace::PickerApp {
            name: "Spotify".into(),
            target: "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".into(),
            search: "spotify\nspotify.exe".into(),
            kind: EntryKind::App,
        });
        let mut picker = AppPicker {
            apps: std::sync::Arc::new(apps),
            query: " SPOT ".into(),
            matches: Vec::new(),
            first: 20,
            selected: 22,
        };
        picker.filter();
        assert_eq!(picker.matches, [55]);
        assert_eq!((picker.first, picker.selected), (0, 0));
        assert_eq!(picker.entry(55).unwrap().kind, EntryKind::App);
        picker.query = "ify.EXE".into();
        picker.filter();
        assert_eq!(picker.matches, [55]);
        picker.query.clear();
        picker.filter();
        assert_eq!(picker.matches.len(), 56);
    }
}
