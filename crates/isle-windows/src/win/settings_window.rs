// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, SpriteVisual};
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext5;
use windows::Win32::Graphics::Dwm::{
    DWMSBT_MAINWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
    ClientToScreen, GetMonitorInfoW, GetSysColor, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, MonitorFromRect, SYS_COLOR_INDEX,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE,
    VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetClientRect, GetCursorPos, GetWindowPlacement,
    MF_CHECKED, MF_STRING, MF_UNCHECKED, SPI_GETHIGHCONTRAST, SW_SHOWMAXIMIZED, SW_SHOWNORMAL,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowPlacement, SystemParametersInfoW, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_TOPALIGN, TrackPopupMenuEx, WINDOWPLACEMENT,
};
use windows::core::{HSTRING, Interface, Result, w};
use windows_numerics::Vector2;

use super::graphics::Graphics;
use super::icons::Icons;
use super::pages::{Action, Cx, HOVER, Rect, mix};
use super::paint::{self, Text, color};
use super::text::Texts;
use crate::motion::{Curve, Touches, press_dim};
use crate::panel::{self, Control, Key, SECTIONS, Section, Tiles, Value};
use crate::settings::{Look, Settings, Shape};

/// Its measures, in pixels at 96 DPI, compact as GNOME's preferences are: the list of sections, its items and the gap
/// between them; the page's room (from the list, its right, its top, and its widest); a group's rows in one card.
const NAV_WIDTH: f64 = 208.0;
const NAV_ITEM: f64 = 34.0;
const NAV_GAP: f64 = 2.0;
const PAGE_LEFT: f64 = 20.0;
const PAGE_RIGHT: f64 = 24.0;
const PAGE_TOP: f64 = 16.0;
/// The scroll bar: how wide at rest and under the pointer, how far from the window's edge, how near the edge the
/// pointer takes it, and how much of the page stays in view when a click beside the thumb turns a page.
const BAR_THIN: f64 = 2.0;
const BAR_WIDE: f64 = 6.0;
const BAR_EDGE: f64 = 4.0;
const BAR_REACH: f64 = 14.0;
const PAGE_KEPT: f64 = 48.0;

/// The scroll bar's thumb, in pixels: where its track starts, its length, its top now, and how far it travels.
struct Bar {
    track: f64,
    thumb: f64,
    top: f64,
    travel: f64,
}
const MOST_PAGE: f64 = 760.0;
const ROW: f64 = 54.0;
const ROW_PADDING: f64 = 14.0;
const CARD_RADIUS: f64 = 6.0;
/// Below the page's title, the first group's heading; a heading to its card; and the room after a card.
const TITLE_ROOM: f64 = 44.0;
const HEADING_ROOM: f64 = 30.0;
const GROUP_GAP: f64 = 18.0;
/// A picker's row: its words over its tiles (PICKER_HEAD), and room under them.
const PICKER_HEAD: f64 = 52.0;
const PICKER_FOOT: f64 = 14.0;
const ISLAND_TILE: (f64, f64) = (132.0, 86.0);
const ISLAND_GAP: f64 = 8.0;
const BOT_TILE: f64 = 50.0;
const BOT_GAP: f64 = 4.0;
const SWITCH: (f64, f64) = (40.0, 20.0);
const CHOICE: (f64, f64) = (150.0, 30.0);
/// A choice whose words are long ("Automatic (Claude Code)", a model's own name) is as wide as they need, to this.
const CHOICE_MOST: f64 = 236.0;

/// How wide the box of a choice showing `name` is: `CHOICE`'s width, more for long words (their length taken from
/// their letters, so the box, the room it leaves the row's words and where its menu opens agree without measuring).
fn choice_width(name: &str) -> f64 {
    (name.chars().count() as f64 * 7.0 + 48.0).clamp(CHOICE.0, CHOICE_MOST)
}
/// A button: 110 wide at least, 30 tall.
const BUTTON: (f64, f64) = (110.0, 30.0);
/// A question's two buttons (`draw_answers`): each at least this wide, this far apart, and the room they take.
const ANSWER_WIDTH: f64 = 80.0;
const ANSWER_GAP: f64 = 8.0;
const ANSWERS_ROOM: f64 = 240.0;
const SLIDER_WIDTH: f64 = 180.0;
/// The glass slider moves this much a key press.
const SLIDER_STEP: u8 = 5;
/// The window as it first opens, and no smaller (pixels at 96 DPI).
pub const SIZE: (f64, f64) = (860.0, 620.0);
pub const LEAST: (f64, f64) = (600.0, 440.0);
/// The About page's lines, each this tall.
const ABOUT_LINE: f64 = 32.0;

/// The colours of Windows 11's Settings in its dark or light mode, or high contrast's.
#[derive(Clone, Copy)]
pub(super) struct Palette {
    /// The window's own colour, where Mica can't be behind it (high contrast, Windows before 11 22H2).
    pub background: D2D1_COLOR_F,
    pub text: D2D1_COLOR_F,
    pub secondary: D2D1_COLOR_F,
    pub card: D2D1_COLOR_F,
    /// A row under the pointer, lit inside its card; the hairline between a card's rows.
    pub card_hover: D2D1_COLOR_F,
    pub separator: D2D1_COLOR_F,
    pub stroke: D2D1_COLOR_F,
    pub nav_on: D2D1_COLOR_F,
    pub nav_hover: D2D1_COLOR_F,
    pub control: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    pub on_accent: D2D1_COLOR_F,
    /// The focus ring's outer and inner lines (Windows 11's: the text's colour, then the window's).
    pub focus: D2D1_COLOR_F,
    pub focus_inner: D2D1_COLOR_F,
}

impl Palette {
    /// A greyed row's (one that can't be changed now, as GTK's insensitive rows): its words and its control faded.
    fn greyed(self) -> Palette {
        let faded = |c: D2D1_COLOR_F| D2D1_COLOR_F { a: c.a * 0.4, ..c };
        Palette {
            text: faded(self.text),
            secondary: faded(self.secondary),
            accent: faded(self.accent),
            on_accent: faded(self.on_accent),
            ..self
        }
    }
}

pub(super) fn palette(dark: bool, accent: D2D1_COLOR_F) -> Palette {
    if high_contrast() {
        // The user's high-contrast colours, as every window takes them.
        let system = |index: SYS_COLOR_INDEX| {
            let c = unsafe { GetSysColor(index) };
            color(
                f64::from(c & 0xFF) / 255.0,
                f64::from((c >> 8) & 0xFF) / 255.0,
                f64::from((c >> 16) & 0xFF) / 255.0,
                1.0,
            )
        };
        let (window, text) = (system(COLOR_WINDOW), system(COLOR_WINDOWTEXT));
        return Palette {
            background: window,
            text,
            secondary: system(COLOR_GRAYTEXT),
            card: window,
            card_hover: window,
            separator: text,
            stroke: text,
            nav_on: system(COLOR_HIGHLIGHT),
            nav_hover: window,
            control: window,
            accent: system(COLOR_HIGHLIGHT),
            on_accent: system(COLOR_HIGHLIGHTTEXT),
            focus: text,
            focus_inner: window,
        };
    }
    if dark {
        Palette {
            background: color(0.125, 0.125, 0.125, 1.0),
            text: color(1.0, 1.0, 1.0, 1.0),
            secondary: color(1.0, 1.0, 1.0, 0.786),
            card: color(1.0, 1.0, 1.0, 0.051),
            card_hover: color(1.0, 1.0, 1.0, 0.04),
            separator: color(1.0, 1.0, 1.0, 0.07),
            stroke: color(0.0, 0.0, 0.0, 0.1),
            nav_on: color(1.0, 1.0, 1.0, 0.061),
            nav_hover: color(1.0, 1.0, 1.0, 0.041),
            control: color(1.0, 1.0, 1.0, 0.061),
            accent,
            on_accent: color(0.0, 0.0, 0.0, 1.0),
            focus: color(1.0, 1.0, 1.0, 1.0),
            focus_inner: color(0.0, 0.0, 0.0, 0.7),
        }
    } else {
        Palette {
            background: color(0.953, 0.953, 0.953, 1.0),
            text: color(0.0, 0.0, 0.0, 0.896),
            secondary: color(0.0, 0.0, 0.0, 0.606),
            card: color(1.0, 1.0, 1.0, 0.7),
            card_hover: color(0.0, 0.0, 0.0, 0.03),
            separator: color(0.0, 0.0, 0.0, 0.07),
            stroke: color(0.0, 0.0, 0.0, 0.058),
            nav_on: color(0.0, 0.0, 0.0, 0.037),
            nav_hover: color(0.0, 0.0, 0.0, 0.024),
            control: color(1.0, 1.0, 1.0, 0.7),
            accent,
            on_accent: color(1.0, 1.0, 1.0, 1.0),
            focus: color(0.0, 0.0, 0.0, 0.896),
            focus_inner: color(1.0, 1.0, 1.0, 1.0),
        }
    }
}

/// What the pointer or the keyboard is on.
#[derive(Debug, Clone, Copy, PartialEq, Hash)]
enum Spot {
    Section(usize),
    Row(Key),
    /// A picker's tile: its row, and which choice it is.
    Tile(Key, usize),
    /// A tab's arrow: its row, and whether it moves the tab left (up the list) rather than right.
    Arrow(Key, bool),
    /// One of the About page's links, by its place among them.
    Link(usize),
    /// A question's buttons in its row (`asking`): the one that does it (true), or Cancel.
    Answer(Key, bool),
}

/// What the motions of `spot` are known by, wherever the page's scroll has it: its press and the pointer's light on it
/// (`part` 0), and whether it is turned on or chosen (1).
fn known(spot: Spot, part: i64) -> crate::motion::Spot {
    let mut hasher = DefaultHasher::new();
    spot.hash(&mut hasher);
    (-1, part, hasher.finish() as i64, 0)
}

/// `color`, as much of it as `strength`.
fn faint(color: D2D1_COLOR_F, strength: f64) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        a: color.a * strength as f32,
        ..color
    }
}

/// What a click or a key on Settings asks of Isle.
// Settings is the large one, and only ever one at a time.
#[allow(clippy::large_enum_variant)]
pub enum Asked {
    Nothing,
    /// The settings as they are to be (saved and shown at once).
    Settings(Settings),
    StartWithWindows(bool),
    /// A link, opened in the browser.
    Open(&'static str),
    /// A row's button: what it does, once Isle is free (it may ask first).
    Press(Key),
    /// A choice's menu, shown once Isle is free (a menu runs its own loop of messages): its names, the one chosen
    /// now, and where on the screen it opens.
    Choose {
        key: Key,
        names: &'static [&'static str],
        now: usize,
        at: (i32, i32),
    },
}

pub struct SettingsWindow {
    pub hwnd: HWND,
    _target: DesktopWindowTarget,
    visual: SpriteVisual,
    surface: CompositionDrawingSurface,
    section: usize,
    hover: Option<Spot>,
    /// What a press began on: a click is what it is let go on, if the same.
    pressed: Option<Spot>,
    /// What has the keyboard's focus, and whether its ring shows (a key was used since the last click).
    focus: Option<Spot>,
    ringed: bool,
    /// The slider being dragged (the glass's, the top bar's).
    dragging: Option<Key>,
    /// The scroll bar: under the pointer (it shows wider, as Windows 11's does), and while its thumb is dragged, how
    /// far down the thumb it was taken.
    bar_hot: bool,
    bar_held: Option<f64>,
    /// The shortcut being set (a recorder clicked): the next keys pressed are it; what was wrong with the last keys
    /// pressed, shown in its row meanwhile.
    pub recording: Option<Key>,
    /// Each About link's words' width as last drawn: a click counts on the words alone.
    link_widths: RefCell<Vec<f64>>,
    /// The row whose button asks first (`questions.rs`), asking now in its place; its two buttons as last drawn
    /// (the one that does it, then Cancel).
    asking: Option<Key>,
    answers: RefCell<[[f64; 4]; 2]>,
    record_hint: Option<&'static str>,
    scroll: f64,
    size: (u32, u32),
    /// Mica behind it (Windows 11 22H2 on, without high contrast); else the window's own colour.
    mica: bool,
    /// What the assistant's tiles are drawn with, as the island draws it.
    icons: Icons,
    texts: Texts,
    targets: RefCell<Vec<(Rect, Action)>>,
    touches: RefCell<Touches>,
    /// Whether Isle starts with Windows, as last drawn.
    starts: bool,
}

/// Each section's icon in the list, in colour (Windows 11's Settings has one of its own for each); in high contrast,
/// its line icon in the text's colour.
fn section_icon(section: Section) -> (&'static str, &'static str) {
    match section {
        Section::Island => ("isle-nav-island", "isle-display-symbolic"),
        Section::Bar => ("isle-nav-bar", "isle-display-symbolic"),
        Section::Pages => ("isle-nav-pages", "isle-apps"),
        Section::Calendar => ("isle-nav-calendar", "isle-calendar"),
        Section::Alerts => ("isle-nav-alerts", "isle-bell"),
        Section::Usage => ("isle-nav-usage", "isle-gauge"),
        Section::Assistant => ("isle-nav-assistant", "isle-sparkle-symbolic"),
        Section::About => ("isle-nav-about", "isle-info-symbolic"),
    }
}

/// A row's icon before its words, as Windows 11's Settings cards have them; an AI's own logo in its colours (the
/// second: drawn as it is rather than in the text's colour).
fn row_icon(key: Key) -> (&'static str, bool) {
    use crate::panel::Plan;
    let plan = |plan: Plan| match plan {
        Plan::Claude => "isle-claude",
        Plan::Codex => "isle-openai",
        Plan::Agy => "isle-agy",
    };
    let symbolic = |name| (name, false);
    match key {
        Key::UsagePlan(p) | Key::UsageOrder(p) => (plan(p), true),
        Key::AgentClaude => ("isle-claude", true),
        Key::AgentCodex | Key::AgentAsksCodex => ("isle-openai", true),
        Key::Look => symbolic("isle-image"),
        Key::TopBar => symbolic("isle-sun-symbolic"),
        Key::Shape | Key::IslandMonitor | Key::ReserveTop | Key::SplitPills | Key::BarShow => {
            symbolic("isle-display-symbolic")
        }
        Key::BarApp => symbolic("isle-apps"),
        Key::Glass => symbolic("isle-sun-symbolic"),
        Key::BarMicrophone => symbolic("isle-mic-symbolic"),
        Key::BarVolume => symbolic("isle-speaker-3-symbolic"),
        Key::BarNetwork => symbolic("isle-wifi-symbolic"),
        Key::BarBattery => symbolic("isle-laptop-symbolic"),
        Key::BarClock => symbolic("isle-calendar"),
        Key::UseSelection => symbolic("isle-text"),
        Key::ClockFormat
        | Key::ClockSeconds
        | Key::ShowAmPm
        | Key::IslandClock
        | Key::HoverDelay
        | Key::MotionTime
        | Key::AutoHideDelay
        | Key::EventAlertMinutes => symbolic("isle-timer-symbolic"),
        Key::KeepChat => symbolic("isle-timer-symbolic"),
        Key::ShowDate | Key::EventAlerts => symbolic("isle-calendar"),
        Key::OpenOnHover | Key::HoverTabs => symbolic("isle-mouse-symbolic"),
        Key::HideInFullscreen => symbolic("isle-gamepad-symbolic"),
        Key::StartWithWindows => symbolic("isle-laptop-symbolic"),
        Key::SongTitle | Key::TrackPeek | Key::AlbumCovers | Key::SeekbarWave => {
            symbolic("isle-music")
        }
        Key::AutoHide | Key::SmallTab | Key::RevealInFullscreen => {
            symbolic("isle-chevron-up-symbolic")
        }
        Key::AlertsOverFullscreen | Key::CallPreview | Key::HideFromCapture => {
            symbolic("isle-video-symbolic")
        }
        Key::PageShortcut(_) | Key::VoiceShortcut => symbolic("isle-keyboard-symbolic"),
        Key::CheckUpdates => symbolic("isle-globe"),
        Key::WorldClocks => symbolic("isle-globe"),
        Key::PrivacyIndicators => symbolic("isle-mic-symbolic"),
        Key::AppUsage | Key::UsageLayout => symbolic("isle-apps"),
        Key::DevicesPage | Key::AlertBluetooth => symbolic("isle-bluetooth-symbolic"),
        Key::ClearAppUsage => symbolic("isle-trash"),
        Key::ResetPageOrder | Key::ResetSettings => symbolic("isle-reset"),
        Key::AlertPower => symbolic("isle-battery-symbolic"),
        Key::AlertBluetoothBattery => symbolic("isle-battery-low-symbolic"),
        Key::Lyrics | Key::LyricsNetease => symbolic("isle-lyrics"),
        Key::UsageEnabled => symbolic("isle-gauge"),
        Key::SystemPage | Key::SystemCardLook => symbolic("isle-laptop-symbolic"),
        Key::UsageWarn | Key::UsageCritical => symbolic("isle-warning-symbolic"),
        Key::ReplaceOsd => symbolic("isle-speaker-2-symbolic"),
        Key::AlertNetwork => symbolic("isle-wifi-symbolic"),
        Key::AlertCapsLock => symbolic("isle-capslock-symbolic"),
        Key::Chimes | Key::WindowsBanners | Key::NotificationsDirect | Key::ReadNotifications => {
            symbolic("isle-bell")
        }
        Key::FocusDnd => symbolic("isle-moon"),
        Key::CallActivity => symbolic("isle-phone-symbolic"),
        Key::ClipboardHistory | Key::IgnoredApp(_) => symbolic("isle-clipboard"),
        Key::ClearClipboard | Key::ClearChat => symbolic("isle-trash"),
        Key::AddIgnoredApp => symbolic("isle-plus-symbolic"),
        Key::AboutAi(_) => symbolic("isle-info-symbolic"),
        Key::Update => symbolic("isle-update-symbolic"),
        Key::BugReport => symbolic("isle-text"),
        Key::VoiceAssistant | Key::VoiceProvider | Key::VoiceModel => {
            symbolic("isle-sparkle-symbolic")
        }
        Key::BotShape => symbolic("isle-image"),
        Key::BotColor | Key::BotGlow => symbolic("isle-sun-symbolic"),
        Key::TallNotifications | Key::TallNotificationsFit => symbolic("isle-bell"),
        Key::CaptureButton => symbolic("isle-capture"),
        Key::WallpaperSwitcher
        | Key::WallpaperPickDir
        | Key::WallpaperClearDir
        | Key::WallpaperShowFavourites
        | Key::WallpaperSmoothTransition
        | Key::WallpaperOpenGallery => symbolic("isle-image"),
        Key::IconOnlyTabs => symbolic("isle-apps"),
        Key::HomeCardsNote => symbolic("isle-home"),
        Key::HomeCard(name) => row_icon(panel::tab_key(name)),
        Key::PageTab(name) => symbolic(match name {
            "apps" => "isle-apps",
            "devices" => "isle-headphones",
            "usage" => "isle-gauge",
            "system" => "isle-laptop-symbolic",
            "home" => "isle-home",
            "music" => "isle-music",
            "notifications" => "isle-bell",
            "focus" => "isle-timer",
            "reminders" => "isle-tasks",
            "shelf" => "isle-shelf",
            _ => "isle-calendar",
        }),
    }
}

/// The hot key id Settings tries a recorded shortcut with (on its own window, let go at once).
const RECORD_TRY: i32 = 0x1700;
/// A shortcut's keys as Windows 11 shows them: each in its own cap.
const KEYCAP_HEIGHT: f64 = 26.0;
const KEYCAP_PADDING: f64 = 9.0;
const KEYCAP_GAP: f64 = 4.0;

/// A row's icon's size, and the room from it to the row's words.
const ROW_ICON: f64 = 18.0;
const ROW_ICON_GAP: f64 = 14.0;

/// How tall `row` is in a page `width` pixels wide at scale `s`: a picker's as tall as its tiles need.
fn row_height(row: &panel::Row, width: f64, s: f64) -> f64 {
    match row.control {
        Control::Picker(names, tiles) => {
            let (tile, gap) = tile_size(tiles);
            let room = width - (2.0 * ROW_PADDING + ROW_ICON + ROW_ICON_GAP) * s;
            let per_line = (((room + gap.0 * s) / ((tile.0 + gap.0) * s)).floor() as usize).max(1);
            let lines = names.len().div_ceil(per_line);
            (PICKER_HEAD + lines as f64 * tile.1 + (lines - 1) as f64 * gap.1 + PICKER_FOOT) * s
        }
        _ => ROW * s,
    }
}

/// A tab row's arrows (up, then down), each a small round button before its switch, the row at `y`.
fn arrow_rects(right: f64, y: f64, s: f64) -> [[f64; 4]; 2] {
    let size = 28.0 * s;
    let middle = y + ROW * s / 2.0;
    let down = right - (ROW_PADDING + 100.0 + 8.0) * s - size;
    let up = down - 4.0 * s - size;
    [
        [up, middle - size / 2.0, size, size],
        [down, middle - size / 2.0, size, size],
    ]
}

/// A tile's size and the gaps between tiles (across, down) for `tiles`.
fn tile_size(tiles: Tiles) -> ((f64, f64), (f64, f64)) {
    match tiles {
        Tiles::Look | Tiles::Shape | Tiles::Display | Tiles::AutoHide | Tiles::Space => {
            (ISLAND_TILE, (ISLAND_GAP, ISLAND_GAP))
        }
        Tiles::BotShape | Tiles::BotColor => ((BOT_TILE, BOT_TILE), (BOT_GAP, BOT_GAP)),
    }
}

/// Where each of a picker row's `count` tiles goes, its row at `y` in a page from `left` to `right`.
fn tile_rects(tiles: Tiles, count: usize, left: f64, right: f64, y: f64, s: f64) -> Vec<[f64; 4]> {
    let (tile, gap) = tile_size(tiles);
    let room = right - left - (2.0 * ROW_PADDING + ROW_ICON + ROW_ICON_GAP) * s;
    let per_line = (((room + gap.0 * s) / ((tile.0 + gap.0) * s)).floor() as usize).max(1);
    (0..count)
        .map(|i| {
            let (line, at) = (i / per_line, i % per_line);
            [
                left + (ROW_PADDING + ROW_ICON + ROW_ICON_GAP) * s
                    + at as f64 * (tile.0 + gap.0) * s,
                y + PICKER_HEAD * s + line as f64 * (tile.1 + gap.1) * s,
                tile.0 * s,
                tile.1 * s,
            ]
        })
        .collect()
}

impl SettingsWindow {
    pub fn new(hwnd: HWND, graphics: &Graphics) -> Result<Self> {
        unsafe {
            // The page drawn over the whole window, Windows' backdrop behind it.
            let _ = DwmExtendFrameIntoClientArea(
                hwnd,
                &MARGINS {
                    cxLeftWidth: -1,
                    cxRightWidth: -1,
                    cyTopHeight: -1,
                    cyBottomHeight: -1,
                },
            );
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
        let mut window = Self {
            hwnd,
            _target: target,
            visual,
            surface,
            section: 0,
            hover: None,
            pressed: None,
            focus: Some(Spot::Section(0)),
            ringed: false,
            dragging: None,
            bar_hot: false,
            bar_held: None,
            recording: None,
            link_widths: RefCell::default(),
            asking: None,
            answers: RefCell::default(),
            record_hint: None,
            scroll: 0.0,
            size: (1, 1),
            icons: Icons::default(),
            texts: Texts::new(1.0),
            targets: RefCell::default(),
            touches: RefCell::default(),
            starts: false,
            mica: false,
        };
        window.theme();
        window.resize(graphics)?;
        Ok(window)
    }

    fn scale(&self) -> f64 {
        f64::from(unsafe { GetDpiForWindow(self.hwnd) }.max(96)) / 96.0
    }

    /// The section on show.
    pub fn section(&self) -> Section {
        SECTIONS[self.section.min(SECTIONS.len() - 1)]
    }

    /// Its title bar and backdrop as Windows has them now: dark or light, Mica or (high contrast, or a Windows
    /// without Mica for apps) its own colour.
    pub fn theme(&mut self) {
        let contrast = high_contrast();
        let dark = i32::from(dark_mode() && !contrast);
        unsafe {
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                4,
            );
            let mica = DWMSBT_MAINWINDOW;
            self.mica = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&raw const mica).cast(),
                4,
            )
            .is_ok()
                && !contrast;
        }
    }

    /// Its surface as big as its window's inside.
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

    /// Where each part is, in the window's pixels, for drawing, clicks and keys alike.
    fn layout(&self, settings: &Settings) -> Layout {
        let s = self.scale();
        let width = f64::from(self.size.0);
        let left = (NAV_WIDTH + PAGE_LEFT) * s;
        let right = (width - PAGE_RIGHT * s)
            .min(left + MOST_PAGE * s)
            .max(left + 200.0 * s);
        let sections: Vec<(f64, f64)> = SECTIONS
            .iter()
            .enumerate()
            .map(|(i, _)| {
                (
                    8.0 * s,
                    (PAGE_TOP + TITLE_ROOM + i as f64 * (NAV_ITEM + NAV_GAP)) * s,
                )
            })
            .collect();
        let section = SECTIONS[self.section.min(SECTIONS.len() - 1)];
        let mut y = (PAGE_TOP + TITLE_ROOM) * s - self.scroll;
        let mut groups = Vec::new();
        for group in panel::groups(section, settings) {
            let heading = y;
            y += HEADING_ROOM * s;
            let mut rows = Vec::new();
            for mut row in group.rows {
                // The row asking its question has its words, and its two buttons for its own.
                if self.asking == Some(row.key)
                    && let Some(asked) = crate::questions::question(row.key)
                {
                    row.title = asked.title;
                    row.subtitle = asked.subtitle;
                    row.control = Control::Asking(asked.action);
                }
                let height = row_height(&row, right - left, s);
                rows.push((row, y));
                y += height;
            }
            groups.push((group.title, heading, rows));
            y += GROUP_GAP * s;
        }
        // The About page's lines after its groups, never over them.
        let mut about = Vec::new();
        if section == Section::About {
            y += 8.0 * s;
            for (words, link) in ABOUT {
                about.push((y, words, link));
                y += ABOUT_LINE * s;
            }
        }
        Layout {
            left,
            right,
            sections,
            groups,
            about,
            bottom: y + self.scroll,
        }
    }

    /// Where a menu for `key`'s row opens, on the screen: under its button's left end (as a choice's does).
    pub fn menu_place(&self, key: Key, settings: &Settings) -> Option<(i32, i32)> {
        let layout = self.layout(settings);
        let (_, row_y) = layout
            .groups
            .iter()
            .flat_map(|(_, _, rows)| rows)
            .find(|(row, _)| row.key == key)?;
        let s = self.scale();
        let mut at = POINT {
            x: (layout.right - (ROW_PADDING + BUTTON.0) * s) as i32,
            y: (row_y + (ROW * s + BUTTON.1 * s) / 2.0) as i32,
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut at);
        }
        Some((at.x, at.y))
    }

    /// How far the page can scroll.
    fn most_scroll(&self, layout: &Layout) -> f64 {
        (layout.bottom - f64::from(self.size.1) + 24.0 * self.scale()).max(0.0)
    }

    /// The scroll bar when the page is longer than the window: its thumb's top and length along its track, and
    /// how far the thumb travels for the whole of the page (`most`).
    fn bar(&self, most: f64) -> Option<Bar> {
        if most <= 0.0 {
            return None;
        }
        let s = self.scale();
        let height = f64::from(self.size.1);
        let track = (PAGE_TOP * s, height - 8.0 * s);
        let length = track.1 - track.0;
        let thumb = (length * height / (height + most)).max(24.0 * s);
        let travel = (length - thumb).max(1.0);
        Some(Bar {
            track: track.0,
            thumb,
            top: track.0 + travel * self.scroll / most,
            travel,
        })
    }

    /// Whether (`x`, any height) is on the scroll bar: the window's last pixels, wider than the bar is drawn so it
    /// is easy to take.
    fn on_bar(&self, x: f64) -> bool {
        x >= f64::from(self.size.0) - BAR_REACH * self.scale()
    }

    /// Whether something on it is still on its way: another frame is to follow (`frame`).
    pub fn moving(&self) -> bool {
        self.touches.borrow().moving()
    }

    /// The next frame of what moves on it.
    pub fn frame(&mut self, graphics: &Graphics, settings: &Settings) -> Result<()> {
        let still = self.touches.borrow().still();
        self.draw(graphics, settings, self.starts, still)
    }

    /// Draws it all as it is now; `still`, with Windows' animation effects off.
    pub fn draw(
        &mut self,
        graphics: &Graphics,
        settings: &Settings,
        starts_with_windows: bool,
        still: bool,
    ) -> Result<()> {
        self.starts = starts_with_windows;
        let now = std::time::Instant::now();
        {
            let held = self.pressed.map(|spot| known(spot, 0));
            let mut touches = self.touches.borrow_mut();
            touches.begin(now, still);
            touches.hold(held, self.hover == self.pressed, now);
        }
        let s = self.scale();
        // Rows come and go, and the window changes size: the page never scrolled past its end.
        let most = self.most_scroll(&self.layout(settings));
        self.scroll = self.scroll.clamp(0.0, most);
        let dark = dark_mode();
        let ui = palette(dark, accent());
        let layout = self.layout(settings);
        let section = SECTIONS[self.section.min(SECTIONS.len() - 1)];
        let text = |size: f64, weight: f32| graphics.system_text((size * s) as f32, weight);
        let (nav_font, title_font, heading_font, row_font, sub_font) = (
            text(14.0, 400.0)?,
            text(22.0, 600.0)?,
            text(13.0, 600.0)?,
            text(14.0, 400.0)?,
            text(12.0, 400.0)?,
        );
        let (tile_font, tile_clock) = (text(12.0, 400.0)?, text(9.5, 600.0)?);
        let (icons, texts, targets, touches) =
            (&self.icons, &self.texts, &self.targets, &self.touches);
        let hover = self.hover;
        let selected = self.section;
        let focus = self.focus.filter(|_| self.ringed);
        let (mica, size, scroll) = (self.mica, self.size, self.scroll);
        let bar = self.bar(most);
        let bar_wide = self.bar_hot || self.bar_held.is_some();
        graphics.draw(&self.surface, |context| {
            let cx = &Cx {
                context,
                graphics,
                icons,
                texts,
                scale: s,
                glass: false,
                alpha: 1.0,
                pointer: None,
                now,
                targets,
                live: false,
                shift: 0.0,
                touches,
            };
            // How lit `spot` is by the pointer.
            let lit = |spot: Spot, on: bool| {
                cx.light(
                    known(spot, 0),
                    on && hover == Some(spot),
                    HOVER,
                    Curve::InOutQuad,
                )
            };
            if !mica {
                let _ = paint::pill(
                    context,
                    0.0,
                    0.0,
                    f64::from(size.0),
                    f64::from(size.1),
                    0.0,
                    ui.background,
                );
            }
            // Above the list, Isle and its version, as Windows' Settings has the account there.
            if let Ok(name) = Text::new(graphics, "Isle", &heading_font, 0.0) {
                let _ = name.draw(context, 22.0 * s, PAGE_TOP * s, ui.text);
                if let Ok(version) = Text::new(
                    graphics,
                    concat!("Version ", env!("CARGO_PKG_VERSION")),
                    &sub_font,
                    0.0,
                ) {
                    let _ =
                        version.draw(context, 22.0 * s, PAGE_TOP * s + name.height, ui.secondary);
                }
            }
            // The sections, the chosen one lit with the accent's mark beside it.
            // They slide from the one chosen before.
            let (w, h) = ((NAV_WIDTH - 16.0) * s, NAV_ITEM * s);
            for (i, &(x, y)) in layout.sections.iter().enumerate() {
                let fill = faint(ui.nav_hover, lit(Spot::Section(i), i != selected));
                if fill.a > 0.0 {
                    let _ = paint::pill(context, x, y, w, h, 4.0 * s, fill);
                }
            }
            let chosen = layout
                .sections
                .get(selected)
                .map(|&(x, y)| (selected, Rect::new(x, y, w, h)));
            if let Some((_, at)) = cx.ground((-2, 0, 0, 0), chosen) {
                let _ = paint::pill(context, at.x, at.y, w, h, 4.0 * s, ui.nav_on);
                let _ = paint::pill(
                    context,
                    at.x,
                    at.y + h / 2.0 - 8.0 * s,
                    3.0 * s,
                    16.0 * s,
                    1.5 * s,
                    ui.accent,
                );
            }
            for (i, (&(x, y), section)) in layout.sections.iter().zip(SECTIONS).enumerate() {
                // Its icon in its own colour, then its name (Windows 11's Settings list).
                let (colour, line) = section_icon(section);
                let glyph = 20.0 * s;
                let (gx, gy) = (x + 12.0 * s, y + (h - glyph) / 2.0);
                let label = Text::new(graphics, section.name(), &nav_font, 0.0).ok();
                let content = 32.0 * s + label.as_ref().map_or(0.0, |label| label.width);
                let middle = (gx + content / 2.0, y + h / 2.0);
                cx.pressed_by(known(Spot::Section(i), 0), middle, content, || {
                    if high_contrast() {
                        icons.draw_colored(
                            context,
                            line,
                            gx,
                            gy,
                            glyph,
                            1.0,
                            [
                                f64::from(ui.text.r),
                                f64::from(ui.text.g),
                                f64::from(ui.text.b),
                            ],
                        );
                    } else {
                        icons.draw(context, colour, gx, gy, glyph, 1.0);
                    }
                    if let Some(label) = &label {
                        let ink = if high_contrast() && i == selected {
                            ui.on_accent
                        } else {
                            ui.text
                        };
                        let _ =
                            label.draw(context, x + 44.0 * s, y + (h - label.height) / 2.0, ink);
                    }
                });
                if focus == Some(Spot::Section(i)) {
                    ring(context, [x, y, w, h], 4.0 * s, &ui, s);
                }
            }
            // The page: its title, then its groups of rows.
            if let Ok(title) = Text::new(graphics, section.name(), &title_font, 0.0) {
                let _ = title.draw(context, layout.left, PAGE_TOP * s - scroll, ui.text);
            }
            for (heading, y, rows) in &layout.groups {
                if let Ok(heading) = Text::new(graphics, heading, &heading_font, 0.0) {
                    let _ = heading.draw(context, layout.left, *y, ui.text);
                }
                // The group's rows in one card, a hairline between each.
                if let (Some((_, top)), Some((last_row, last))) = (rows.first(), rows.last()) {
                    let card = [
                        layout.left,
                        *top,
                        layout.right - layout.left,
                        last + row_height(last_row, layout.right - layout.left, s) - top,
                    ];
                    let _ = paint::pill(
                        context,
                        card[0],
                        card[1],
                        card[2],
                        card[3],
                        CARD_RADIUS * s,
                        ui.card,
                    );
                    let _ = paint::outline_pill(context, card, CARD_RADIUS * s, ui.stroke, s);
                    for (_, y) in rows.iter().skip(1) {
                        let _ = paint::pill(
                            context,
                            layout.left,
                            y - s / 2.0,
                            layout.right - layout.left,
                            s,
                            0.0,
                            ui.separator,
                        );
                    }
                }
                for (row, y) in rows {
                    let enabled = panel::enabled(row.key, settings);
                    draw_row(
                        cx,
                        row,
                        *y,
                        &layout,
                        &if enabled { ui } else { ui.greyed() },
                        lit(Spot::Row(row.key), enabled),
                        panel::value(row.key, settings, starts_with_windows),
                        &row_font,
                        &sub_font,
                        (self.recording == Some(row.key)).then(|| {
                            self.record_hint.unwrap_or(
                                "Press the new keys \u{2022} Esc cancels \u{2022} Backspace clears",
                            )
                        }),
                    );
                    if let Control::Asking(action) = row.control {
                        let rects =
                            draw_answers(cx, (row.key, action), &layout, *y, &ui, &row_font);
                        for (rect, does) in rects.iter().zip([true, false]) {
                            if focus == Some(Spot::Answer(row.key, does)) {
                                ring(context, *rect, 4.0 * s, &ui, s);
                            }
                        }
                        *self.answers.borrow_mut() = rects;
                    }
                    if row.control == Control::Ordered {
                        // Up the list moves the tab left, down moves it right; neither past an end.
                        let [up, down] = arrow_rects(layout.right, *y, s);
                        for (rect, is_up) in [(up, true), (down, false)] {
                            let step = if is_up { -1 } else { 1 };
                            let can = panel::tab_can_move(settings, row.key, step);
                            let spot = Spot::Arrow(row.key, is_up);
                            let lit = lit(spot, can);
                            if lit > 0.0 {
                                let _ = paint::pill(
                                    context,
                                    rect[0],
                                    rect[1],
                                    rect[2],
                                    rect[3],
                                    rect[3] / 2.0,
                                    faint(ui.nav_hover, lit),
                                );
                            }
                            let ink = if can {
                                ui.text
                            } else {
                                D2D1_COLOR_F {
                                    a: 0.3,
                                    ..ui.secondary
                                }
                            };
                            let (mx, my) = (rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0);
                            cx.pressed_by(known(spot, 0), (mx, my), 10.0 * s, || unsafe {
                                use windows_numerics::Matrix3x2;
                                let mut before = Matrix3x2::default();
                                context.GetTransform(&mut before);
                                if is_up {
                                    // The chevron turned over: pointing up.
                                    context.SetTransform(
                                        &(Matrix3x2::scale_around(
                                            1.0,
                                            -1.0,
                                            Vector2 {
                                                x: mx as f32,
                                                y: my as f32,
                                            },
                                        ) * before),
                                    );
                                }
                                let _ = paint::chevron(context, mx, my, 5.0 * s, ink, 1.5 * s);
                                context.SetTransform(&before);
                            });
                        }
                    }
                    if let Control::Picker(names, tiles) = row.control {
                        let value = panel::value(row.key, settings, starts_with_windows);
                        let chosen = match value {
                            Value::Chosen(i) => i,
                            _ => usize::MAX,
                        };
                        let rects =
                            tile_rects(tiles, names.len(), layout.left, layout.right, *y, s);
                        for (i, rect) in rects.iter().enumerate() {
                            let spot = Spot::Tile(row.key, i);
                            let turned = known(spot, 1);
                            draw_tile(
                                cx,
                                (tiles, i, names[i]),
                                *rect,
                                settings,
                                &ui,
                                (
                                    cx.light(turned, i == chosen, HOVER, Curve::InOutQuad),
                                    lit(spot, true),
                                ),
                                &tile_font,
                                &tile_clock,
                            );
                            // Pressed, its picture dims into the page.
                            let down = touches.borrow_mut().pressed(known(spot, 0), now);
                            if down > 0.0 {
                                let veil = faint(ui.background, 1.0 - press_dim(down));
                                let [x, y, w, h] = *rect;
                                let _ = paint::pill(context, x, y, w, h, 6.0 * s, veil);
                            }
                            if focus == Some(Spot::Row(row.key)) && i == chosen {
                                ring(context, *rect, 6.0 * s, &ui, s);
                            }
                        }
                    } else if focus == Some(Spot::Row(row.key)) {
                        ring(
                            context,
                            [
                                layout.left + 2.0 * s,
                                y + 2.0 * s,
                                layout.right - layout.left - 4.0 * s,
                                ROW * s - 4.0 * s,
                            ],
                            4.0 * s,
                            &ui,
                            s,
                        );
                    }
                }
            }
            let mut link = 0;
            for &(y, words, target) in &layout.about {
                let font = if target.is_some() {
                    &row_font
                } else {
                    &sub_font
                };
                if let Ok(text) = Text::new(graphics, words, font, 0.0) {
                    let lit = lit(Spot::Link(link), target.is_some());
                    let ink = if target.is_some() {
                        ui.accent
                    } else if words.starts_with("Isle") {
                        ui.text
                    } else {
                        ui.secondary
                    };
                    let _ = text.draw(context, layout.left, y, ink);
                    if target.is_some() {
                        // Its words' width, the only place a click on it counts.
                        let mut widths = self.link_widths.borrow_mut();
                        if widths.len() <= link {
                            widths.resize(link + 1, 0.0);
                        }
                        widths[link] = text.width;
                    }
                    if lit > 0.0 {
                        // A link's underline under the pointer, as Windows' hyperlinks have.
                        let _ = paint::pill(
                            context,
                            layout.left,
                            y + text.baseline + 2.0 * s,
                            text.width,
                            s,
                            0.0,
                            faint(ink, lit),
                        );
                    }
                    if target.is_some() && focus == Some(Spot::Link(link)) {
                        ring(
                            context,
                            [
                                layout.left - 4.0 * s,
                                y - 2.0 * s,
                                text.width + 8.0 * s,
                                text.height + 4.0 * s,
                            ],
                            4.0 * s,
                            &ui,
                            s,
                        );
                    }
                }
                if target.is_some() {
                    link += 1;
                }
            }
            // The page's place along it, when it is longer than the window: Windows 11's scroll bar, thin at rest
            // and wider under the pointer or while dragged.
            if let Some(bar) = &bar {
                let wide = cx.light((-3, 0, 0, 0), bar_wide, HOVER, Curve::InOutQuad);
                let width = (BAR_THIN + (BAR_WIDE - BAR_THIN) * wide) * s;
                let _ = paint::pill(
                    context,
                    f64::from(size.0) - BAR_EDGE * s - width,
                    bar.top,
                    width,
                    bar.thumb,
                    width / 2.0,
                    ui.secondary,
                );
            }
        })
    }

    /// The pointer moved to (`x`, `y`): what is under it lit; the slider follows it while held.
    pub fn pointer(&mut self, x: i32, y: i32, settings: &Settings) -> Option<Asked> {
        // The thumb held: the page follows the pointer, from where the thumb was taken.
        if let Some(held) = self.bar_held {
            let most = self.most_scroll(&self.layout(settings));
            if let Some(bar) = self.bar(most) {
                let along = (f64::from(y) - held - bar.track) / bar.travel;
                self.scroll = (along * most).clamp(0.0, most);
            }
            return Some(Asked::Nothing);
        }
        let hot = self.on_bar(f64::from(x)) && self.dragging.is_none();
        let lit = std::mem::replace(&mut self.bar_hot, hot) != hot;
        let spot = self.spot(f64::from(x), f64::from(y), settings);
        let mut asked = None;
        if let Some(key) = self.dragging {
            asked = self.slide(f64::from(x), key, settings).map(Asked::Settings);
        }
        if lit && spot == self.hover && asked.is_none() {
            return Some(Asked::Nothing);
        }
        if spot != self.hover || asked.is_some() {
            self.hover = spot;
            return Some(asked.unwrap_or(Asked::Nothing));
        }
        None
    }

    /// A press: what it is on is kept for the click; the slider starts following the pointer.
    pub fn press(&mut self, x: i32, y: i32, settings: &Settings) -> Option<Asked> {
        // On the scroll bar: its thumb is taken; beside the thumb, the page moves a window's height that way.
        let most = self.most_scroll(&self.layout(settings));
        if self.on_bar(f64::from(x))
            && let Some(bar) = self.bar(most)
        {
            let y = f64::from(y);
            self.pressed = None;
            if (bar.top..bar.top + bar.thumb).contains(&y) {
                self.bar_held = Some(y - bar.top);
            } else {
                let page = f64::from(self.size.1) - PAGE_KEPT * self.scale();
                let by = if y < bar.top { -page } else { page };
                self.scroll = (self.scroll + by).clamp(0.0, most);
            }
            return None;
        }
        let spot = self.spot(f64::from(x), f64::from(y), settings);
        self.pressed = spot;
        // A click puts the focus where it is, its ring hidden until a key is used (as Windows does).
        self.ringed = false;
        if spot.is_some() {
            self.focus = spot;
        }
        if let Some(Spot::Row(key)) = spot
            && self.is_slider(key, settings)
        {
            self.dragging = Some(key);
            return self.slide(f64::from(x), key, settings).map(Asked::Settings);
        }
        None
    }

    /// A click (a press let go) at (`x`, `y`), on what the press began on: a section opens; a switch turns; a
    /// choice offers its menu; a link opens.
    pub fn click(
        &mut self,
        x: i32,
        y: i32,
        settings: &Settings,
        starts_with_windows: bool,
    ) -> Asked {
        let pressed = self.pressed.take();
        if self.dragging.take().is_some() || self.bar_held.take().is_some() {
            return Asked::Nothing;
        }
        let spot = self.spot(f64::from(x), f64::from(y), settings);
        if spot.is_none() || spot != pressed {
            return Asked::Nothing;
        }
        match spot {
            Some(spot) => self.activate(spot, settings, starts_with_windows),
            None => {
                // Clicked away: the shortcut stays as it was.
                self.recording = None;
                Asked::Nothing
            }
        }
    }

    /// What using `spot` does (a click on it, or Space or Enter while it has the focus).
    fn activate(&mut self, spot: Spot, settings: &Settings, starts_with_windows: bool) -> Asked {
        // Anything else used, the shortcut being set stays as it was; its own row again stops it. A question asked
        // in a row goes too, unanswered (as a click away from Windows' own does), unless it is its own row.
        let recorded = self.recording.take();
        let asked = self.asking.take();
        match spot {
            Spot::Answer(key, does) => {
                self.focus = Some(Spot::Row(key));
                if does {
                    Asked::Press(key)
                } else {
                    Asked::Nothing
                }
            }
            Spot::Row(key) if asked == Some(key) => {
                self.asking = asked;
                Asked::Nothing
            }
            Spot::Section(i) => {
                if i != self.section {
                    self.section = i;
                    // The Assistant page shows the AIs as they are now (looked for off this thread).
                    if SECTIONS[i] == Section::Assistant {
                        crate::ai::lookup::stale();
                    }
                    self.scroll = 0.0;
                }
                self.focus = Some(Spot::Section(i));
                Asked::Nothing
            }
            Spot::Arrow(key, up) => {
                let step = if up { -1 } else { 1 };
                if panel::tab_can_move(settings, key, step) {
                    Asked::Settings(panel::move_tab(settings, key, step))
                } else {
                    Asked::Nothing
                }
            }
            Spot::Tile(key, i) => {
                self.focus = Some(Spot::Row(key));
                if panel::asks_colour(key, i) {
                    Asked::Press(key)
                } else if panel::value(key, settings, starts_with_windows) == Value::Chosen(i) {
                    Asked::Nothing
                } else {
                    Asked::Settings(panel::set(settings, key, Value::Chosen(i)))
                }
            }
            Spot::Link(i) => self
                .layout(settings)
                .about
                .iter()
                .filter_map(|(_, _, link)| *link)
                .nth(i)
                .map_or(Asked::Nothing, Asked::Open),
            // A greyed row (a Home card without its tab) takes no click and no key.
            Spot::Row(key) if !panel::enabled(key, settings) => Asked::Nothing,
            Spot::Row(key) => {
                let layout = self.layout(settings);
                let Some((row, row_y)) = layout
                    .groups
                    .iter()
                    .flat_map(|(_, _, rows)| rows)
                    .find(|(row, _)| row.key == key)
                else {
                    return Asked::Nothing;
                };
                match (
                    &row.control,
                    panel::value(key, settings, starts_with_windows),
                ) {
                    (Control::Switch | Control::Ordered, Value::On(on)) => {
                        if key == Key::StartWithWindows {
                            Asked::StartWithWindows(!on)
                        } else {
                            Asked::Settings(panel::set(settings, key, Value::On(!on)))
                        }
                    }
                    (Control::Choice(names), Value::Chosen(now)) => {
                        let s = self.scale();
                        let wide = choice_width(names.get(now).copied().unwrap_or(""));
                        let mut at = POINT {
                            x: (layout.right - (ROW_PADDING + wide) * s) as i32,
                            y: (row_y + (ROW * s - CHOICE.1 * s) / 2.0 + CHOICE.1 * s) as i32,
                        };
                        unsafe {
                            let _ = ClientToScreen(self.hwnd, &mut at);
                        }
                        Asked::Choose {
                            key,
                            names,
                            now,
                            at: (at.x, at.y),
                        }
                    }
                    // The arrows go from tile to tile; Space or Enter asks for a colour of one's own.
                    (Control::Picker(names, _), _) if panel::asks_colour(key, names.len() - 1) => {
                        Asked::Press(key)
                    }
                    (Control::Recorder, _) => {
                        if recorded != Some(key) {
                            self.recording = Some(key);
                            self.record_hint = None;
                        }
                        Asked::Nothing
                    }
                    // Buttons that only change a setting: done at once.
                    (Control::Button(_), _)
                        if matches!(key, Key::ResetPageOrder | Key::IgnoredApp(_)) =>
                    {
                        Asked::Settings(panel::set(settings, key, Value::On(true)))
                    }
                    // One that can't be undone: the row asks first, Cancel the button with the focus.
                    (Control::Button(_), _) if crate::questions::question(key).is_some() => {
                        self.asking = Some(key);
                        self.focus = Some(Spot::Answer(key, false));
                        Asked::Nothing
                    }
                    (Control::Button(_), _) => Asked::Press(key),
                    _ => Asked::Nothing,
                }
            }
        }
    }

    /// A key pressed (`virtual_key`, Shift held or not): the focus moves, the page scrolls, or what has the focus
    /// is used. `None` for a key Settings leaves to Windows.
    pub fn key(
        &mut self,
        virtual_key: u16,
        shift: bool,
        settings: &Settings,
        starts_with_windows: bool,
    ) -> Option<Asked> {
        if let Some(key) = self.recording {
            return Some(self.record(key, virtual_key, settings));
        }
        if let Some(key) = self.asking {
            return Some(self.answer_key(key, virtual_key, settings, starts_with_windows));
        }
        let layout = self.layout(settings);
        // The rows and links in order: what Tab and the arrows go through after the list of sections (not a row
        // that only says something: nothing there to press).
        let mut stops: Vec<Spot> = layout
            .groups
            .iter()
            .flat_map(|(_, _, rows)| rows.iter())
            .filter(|(row, _)| row.control != Control::Note)
            .map(|(row, _)| Spot::Row(row.key))
            .collect();
        let links = layout.about.iter().filter(|(_, _, link)| link.is_some());
        stops.extend((0..links.count()).map(Spot::Link));
        let at = self
            .focus
            .and_then(|focus| stops.iter().position(|&stop| stop == focus));
        let page = f64::from(self.size.1) - 80.0 * self.scale();
        let asked =
            match virtual_key {
                k if k == VK_TAB.0 => {
                    // The list of sections is one stop (its arrows move within it), as Windows' own.
                    let all: Vec<Spot> = std::iter::once(Spot::Section(self.section))
                        .chain(stops.iter().copied())
                        .collect();
                    let now = self
                        .focus
                        .and_then(|focus| all.iter().position(|&stop| stop == focus))
                        .unwrap_or(0);
                    let next = if shift {
                        (now + all.len() - 1) % all.len()
                    } else {
                        (now + 1) % all.len()
                    };
                    self.focus = Some(all[next]);
                    Asked::Nothing
                }
                k if k == VK_UP.0 || k == VK_DOWN.0 => {
                    let down = k == VK_DOWN.0;
                    match self.focus {
                        // In the list, the section turns as the focus moves (Windows' Settings does the same).
                        Some(Spot::Section(i)) => {
                            let next = if down {
                                (i + 1).min(SECTIONS.len() - 1)
                            } else {
                                i.saturating_sub(1)
                            };
                            if next != self.section {
                                self.section = next;
                                self.scroll = 0.0;
                                if SECTIONS[next] == Section::Assistant {
                                    crate::ai::lookup::stale();
                                }
                            }
                            self.focus = Some(Spot::Section(next));
                        }
                        _ => match at {
                            Some(at) => {
                                let next = if down {
                                    (at + 1).min(stops.len() - 1)
                                } else {
                                    at.saturating_sub(1)
                                };
                                self.focus = Some(stops[next]);
                            }
                            None => self.focus = stops.first().copied(),
                        },
                    }
                    Asked::Nothing
                }
                k if k == VK_LEFT.0 || k == VK_RIGHT.0 => match self.focus {
                    Some(Spot::Row(key)) if self.is_slider(key, settings) => {
                        self.step(key, k == VK_RIGHT.0, settings)
                    }
                    Some(Spot::Row(key)) => {
                        let picker = layout.groups.iter().flat_map(|(_, _, rows)| rows).find_map(
                            |(row, _)| match row.control {
                                Control::Picker(names, _) if row.key == key => Some(names.len()),
                                _ => None,
                            },
                        );
                        let (Some(count), Value::Chosen(now)) =
                            (picker, panel::value(key, settings, starts_with_windows))
                        else {
                            return None;
                        };
                        let next = if k == VK_RIGHT.0 {
                            (now + 1).min(count - 1)
                        } else {
                            now.saturating_sub(1)
                        };
                        if next == now {
                            Asked::Nothing
                        } else {
                            Asked::Settings(panel::set(settings, key, Value::Chosen(next)))
                        }
                    }
                    _ => return None,
                },
                k if k == VK_SPACE.0 || k == VK_RETURN.0 => {
                    self.activate(self.focus?, settings, starts_with_windows)
                }
                k if k == VK_PRIOR.0 || k == VK_NEXT.0 => {
                    let by = if k == VK_NEXT.0 { page } else { -page };
                    self.scroll = (self.scroll + by).clamp(0.0, self.most_scroll(&layout));
                    Asked::Nothing
                }
                k if k == VK_HOME.0 || k == VK_END.0 => {
                    if k == VK_HOME.0 {
                        self.scroll = 0.0;
                        self.focus = stops.first().copied().or(self.focus);
                    } else {
                        self.scroll = self.most_scroll(&layout);
                        self.focus = stops.last().copied().or(self.focus);
                    }
                    Asked::Nothing
                }
                _ => return None,
            };
        self.ringed = true;
        self.show_focus(settings);
        Some(asked)
    }

    /// The page scrolled so the row or link with the focus is in sight.
    fn show_focus(&mut self, settings: &Settings) {
        let s = self.scale();
        let layout = self.layout(settings);
        let place = match self.focus {
            Some(Spot::Row(key)) => layout
                .groups
                .iter()
                .flat_map(|(_, _, rows)| rows)
                .find(|(row, _)| row.key == key)
                .map(|(row, y)| (*y, row_height(row, layout.right - layout.left, s))),
            Some(Spot::Link(i)) => layout
                .about
                .iter()
                .filter(|(_, _, link)| link.is_some())
                .nth(i)
                .map(|&(y, _, _)| (y, ABOUT_LINE * s)),
            _ => None,
        };
        let Some((y, height)) = place else {
            return;
        };
        let (top, bottom) = (16.0 * s, f64::from(self.size.1) - 16.0 * s);
        let by = if y < top {
            y - top
        } else if y + height > bottom {
            (y + height - bottom).min(y - top)
        } else {
            0.0
        };
        self.scroll = (self.scroll + by).clamp(0.0, self.most_scroll(&layout));
    }

    /// The wheel turned: the page scrolls, never past its ends.
    pub fn wheel(&mut self, delta: i32, settings: &Settings) -> bool {
        let before = self.scroll;
        let most = self.most_scroll(&self.layout(settings));
        self.scroll =
            (self.scroll - f64::from(delta) / 120.0 * 48.0 * self.scale()).clamp(0.0, most);
        self.scroll != before
    }

    /// Whether the pointer is over a link (its cursor the hand, as Windows' links have).
    pub fn over_link(&self) -> bool {
        matches!(self.hover, Some(Spot::Link(_)))
    }

    /// The pointer left the window.
    pub fn leave(&mut self) -> bool {
        let lit = std::mem::take(&mut self.bar_hot) && self.bar_held.is_none();
        self.hover.take().is_some() || lit
    }

    /// The window lost the keyboard (another window in front): its ring goes, the focus stays where it was.
    pub fn blur(&mut self) -> bool {
        self.dragging = None;
        self.bar_held = None;
        let pressed = self.pressed.take().is_some();
        let recorded = self.recording.take().is_some();
        // A question goes unanswered once another window is used, as Windows' own flyouts close.
        let asked = self.asking.take().is_some();
        std::mem::take(&mut self.ringed) || pressed || recorded || asked
    }

    /// A key pressed while a row asks its question (`asking`): Tab and the arrows go between its two buttons, Space and
    /// Enter press the one with the focus (Cancel, until another is chosen), Esc cancels.
    fn answer_key(
        &mut self,
        key: Key,
        virtual_key: u16,
        settings: &Settings,
        starts_with_windows: bool,
    ) -> Asked {
        let on = match self.focus {
            Some(Spot::Answer(asked, does)) if asked == key => does,
            _ => false,
        };
        self.ringed = true;
        match virtual_key {
            k if k == VK_ESCAPE.0 => {
                self.asking = None;
                self.focus = Some(Spot::Row(key));
                Asked::Nothing
            }
            k if [VK_TAB.0, VK_LEFT.0, VK_RIGHT.0, VK_UP.0, VK_DOWN.0].contains(&k) => {
                self.focus = Some(Spot::Answer(key, !on));
                Asked::Nothing
            }
            k if k == VK_SPACE.0 || k == VK_RETURN.0 => {
                self.activate(Spot::Answer(key, on), settings, starts_with_windows)
            }
            _ => Asked::Nothing,
        }
    }

    /// A key pressed while a shortcut is being set (`recording`): with Ctrl, Alt or the Windows key it is the
    /// shortcut, unless Isle or another app has it already; Esc leaves it as it was, Backspace or Delete clears it.
    fn record(&mut self, key: Key, virtual_key: u16, settings: &Settings) -> Asked {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetKeyState, HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
            VK_BACK, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
        };
        let vk = u32::from(virtual_key);
        // Shift, Ctrl, Alt and the Windows keys, left, right or either: still waiting for the key itself.
        if matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5) {
            return Asked::Nothing;
        }
        if virtual_key == VK_ESCAPE.0 {
            self.recording = None;
            return Asked::Nothing;
        }
        if virtual_key == VK_BACK.0 || virtual_key == VK_DELETE.0 {
            self.recording = None;
            return Asked::Settings(panel::set(settings, key, Value::Shortcut(String::new())));
        }
        let held = |k: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| unsafe {
            GetKeyState(i32::from(k.0)) < 0
        };
        let modifiers = u32::from(held(VK_MENU))
            | u32::from(held(VK_CONTROL)) << 1
            | u32::from(held(VK_SHIFT)) << 2
            | u32::from(held(VK_LWIN) || held(VK_RWIN)) << 3;
        let Some(name) = crate::voice::shortcut_name(modifiers, vk) else {
            self.record_hint = Some(if modifiers & 0b1011 == 0 {
                "Hold Ctrl, Alt or the Windows key with it \u{2022} Esc cancels"
            } else {
                "Use a letter, a number, Space or F1 to F12 \u{2022} Esc cancels"
            });
            return Asked::Nothing;
        };
        // Another of Isle's own already.
        let mine = (key != Key::VoiceShortcut && settings.voice_shortcut == name)
            || settings.shortcuts.iter().any(|(page, text)| {
                *text == name && !matches!(key, Key::PageShortcut(p) if p == page)
            });
        if mine {
            self.record_hint =
                Some("Isle uses this one already \u{2022} press another, Esc cancels");
            return Asked::Nothing;
        }
        // Another app's: Windows gives a hot key to one app alone (Isle's own are let go while it records).
        let free = unsafe {
            let ok = RegisterHotKey(
                Some(self.hwnd),
                RECORD_TRY,
                HOT_KEY_MODIFIERS(modifiers) | MOD_NOREPEAT,
                vk,
            )
            .is_ok();
            if ok {
                let _ = UnregisterHotKey(Some(self.hwnd), RECORD_TRY);
            }
            ok
        };
        if !free {
            self.record_hint =
                Some("Another app uses this one \u{2022} press another, Esc cancels");
            return Asked::Nothing;
        }
        self.recording = None;
        Asked::Settings(panel::set(settings, key, Value::Shortcut(name)))
    }

    fn spot(&self, x: f64, y: f64, settings: &Settings) -> Option<Spot> {
        let s = self.scale();
        let layout = self.layout(settings);
        for (i, &(sx, sy)) in layout.sections.iter().enumerate() {
            if x >= sx && x <= sx + (NAV_WIDTH - 16.0) * s && y >= sy && y <= sy + NAV_ITEM * s {
                return Some(Spot::Section(i));
            }
        }
        for (_, _, rows) in &layout.groups {
            for (row, ry) in rows {
                let height = row_height(row, layout.right - layout.left, s);
                if !(x >= layout.left && x <= layout.right && y >= *ry && y <= ry + height) {
                    continue;
                }
                if let Control::Picker(names, tiles) = row.control {
                    let rects = tile_rects(tiles, names.len(), layout.left, layout.right, *ry, s);
                    return rects
                        .iter()
                        .position(|[tx, ty, tw, th]| {
                            x >= *tx && x <= tx + tw && y >= *ty && y <= ty + th
                        })
                        .map(|i| Spot::Tile(row.key, i));
                }
                if let Control::Asking(_) = row.control {
                    let answers = self.answers.borrow();
                    for (rect, does) in answers.iter().zip([true, false]) {
                        let [bx, by, bw, bh] = *rect;
                        if x >= bx && x <= bx + bw && y >= by && y <= by + bh {
                            return Some(Spot::Answer(row.key, does));
                        }
                    }
                }
                if row.control == Control::Ordered {
                    let [up, down] = arrow_rects(layout.right, *ry, s);
                    for (rect, is_up) in [(up, true), (down, false)] {
                        let [ax, ay, aw, ah] = rect;
                        if x >= ax && x <= ax + aw && y >= ay && y <= ay + ah {
                            return Some(Spot::Arrow(row.key, is_up));
                        }
                    }
                }
                return Some(Spot::Row(row.key));
            }
        }
        let links = layout.about.iter().filter(|(_, _, link)| link.is_some());
        let widths = self.link_widths.borrow();
        for (i, &(top, _, _)) in links.enumerate() {
            let width = widths.get(i).copied().unwrap_or(260.0 * s);
            if x >= layout.left && x <= layout.left + width && y >= top && y <= top + 24.0 * s {
                return Some(Spot::Link(i));
            }
        }
        None
    }

    /// `key`'s slider set where the pointer is along it.
    fn slide(&self, x: f64, key: Key, settings: &Settings) -> Option<Settings> {
        let s = self.scale();
        let layout = self.layout(settings);
        let x1 = layout.right - (ROW_PADDING + 40.0) * s;
        let x0 = x1 - SLIDER_WIDTH * s;
        let level = (((x - x0) / (x1 - x0)).clamp(0.0, 1.0) * 100.0).round() as u8;
        let next = panel::set(settings, key, Value::Level(level));
        (next != *settings).then_some(next)
    }

    /// `key`'s slider a step to the right or the left (the arrow keys).
    fn step(&self, key: Key, right: bool, settings: &Settings) -> Asked {
        let Value::Level(level) = panel::value(key, settings, false) else {
            return Asked::Nothing;
        };
        let level = if right {
            level.saturating_add(SLIDER_STEP).min(100)
        } else {
            level.saturating_sub(SLIDER_STEP)
        };
        let next = panel::set(settings, key, Value::Level(level));
        if next == *settings {
            Asked::Nothing
        } else {
            Asked::Settings(next)
        }
    }

    /// Whether `key`'s row is a slider.
    fn is_slider(&self, key: Key, settings: &Settings) -> bool {
        self.layout(settings)
            .groups
            .iter()
            .flat_map(|(_, _, rows)| rows)
            .any(|(row, _)| row.key == key && matches!(row.control, Control::Slider(..)))
    }

    /// Where it is and how big, kept at `path` for the next time it opens (as Windows keeps it: its size when not
    /// maximized, and whether it was).
    pub fn remember(&self, path: &Path) {
        let mut place = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(self.hwnd, &mut place) }.is_err() {
            return;
        }
        let r = place.rcNormalPosition;
        let maximized = place.showCmd == SW_SHOWMAXIMIZED.0 as u32;
        let text = format!(
            "{} {} {} {} {}\n",
            r.left,
            r.top,
            r.right,
            r.bottom,
            u8::from(maximized)
        );
        let temporary = path.with_extension("new");
        if std::fs::write(&temporary, text).is_ok() {
            let _ = std::fs::rename(&temporary, path);
        }
    }
}

/// Where Settings first opens, before what was kept (`show`) puts it back: the middle of the display the pointer is
/// on, at that display's scale, within its work area. Screen pixels: left, top, width, height.
pub fn first_place() -> (i32, i32, i32, i32) {
    placed_window(SIZE)
}

/// Computes a DPI-scaled, work-area-clamped, centered rectangle for an app window of `logical` size (at 96 DPI).
pub(super) fn placed_window(logical: (f64, f64)) -> (i32, i32, i32, i32) {
    let mut at = POINT::default();
    let _ = unsafe { GetCursorPos(&mut at) };
    let monitor = unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
    let (mut dpi, mut unused) = (96u32, 96u32);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused) };
    let scale = f64::from(dpi.max(96)) / 96.0;
    let work = info.rcWork;
    let room = (work.right - work.left, work.bottom - work.top);
    let width = ((logical.0 * scale) as i32).min(room.0 - 32).max(1);
    let height = ((logical.1 * scale) as i32).min(room.1 - 32).max(1);
    (
        work.left + (room.0 - width) / 2,
        work.top + (room.1 - height) / 2,
        width,
        height,
    )
}

/// Configures title-bar theme and Windows 11 Mica backdrop exactly like Settings' window.
/// Returns `true` when Mica is active; otherwise the caller must fill an opaque `palette.background`.
pub(super) fn apply_mica_and_theme(hwnd: HWND) -> bool {
    let contrast = high_contrast();
    let dark = i32::from(dark_mode() && !contrast);
    unsafe {
        let _ = DwmExtendFrameIntoClientArea(
            hwnd,
            &MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            },
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            4,
        );
        let mica = DWMSBT_MAINWINDOW;
        DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, (&raw const mica).cast(), 4).is_ok()
            && !contrast
    }
}

/// Shows Settings' window where it was last (Windows moves it onto a display if that one is gone), maximized if it
/// was; else where it was made.
pub fn show(hwnd: HWND, path: &Path) {
    let kept = std::fs::read_to_string(path).ok().and_then(|text| {
        let numbers: Vec<i32> = text
            .split_whitespace()
            .map(|n| n.parse().ok())
            .collect::<Option<_>>()?;
        <[i32; 5]>::try_from(numbers).ok()
    });
    if let Some([left, top, right, bottom, maximized]) = kept
        && right > left
        && bottom > top
    {
        // Within the work area of the display it was on (in its own workspace coordinates, as kept).
        let monitor = unsafe {
            MonitorFromRect(
                &RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                MONITOR_DEFAULTTONEAREST,
            )
        };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let [left, top, right, bottom] = if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool()
        {
            let (work, screen) = (info.rcWork, info.rcMonitor);
            let (dx, dy) = (work.left - screen.left, work.top - screen.top);
            crate::layout::inside(
                [left, top, right, bottom],
                [
                    work.left - dx,
                    work.top - dy,
                    work.right - dx,
                    work.bottom - dy,
                ],
            )
        } else {
            [left, top, right, bottom]
        };
        let place = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            showCmd: if maximized == 1 {
                SW_SHOWMAXIMIZED.0 as u32
            } else {
                SW_SHOWNORMAL.0 as u32
            },
            rcNormalPosition: RECT {
                left,
                top,
                right,
                bottom,
            },
            ..Default::default()
        };
        if unsafe { SetWindowPlacement(hwnd, &place) }.is_ok() {
            return;
        }
    }
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, SW_SHOWNORMAL);
    }
}

/// A choice's menu, Windows' own, at the screen's point `at` for `owner`; the one picked, if another.
pub fn choose(owner: HWND, names: &[&str], now: usize, at: (i32, i32)) -> Option<usize> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (i, name) in names.iter().enumerate() {
            let _ = AppendMenuW(
                menu,
                MF_STRING | if i == now { MF_CHECKED } else { MF_UNCHECKED },
                i + 1,
                &HSTRING::from(*name),
            );
        }
        let picked = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_NONOTIFY | TPM_TOPALIGN).0,
            at.0,
            at.1,
            owner,
            None,
        );
        let _ = DestroyMenu(menu);
        (picked.0 > 0 && picked.0 as usize - 1 != now).then(|| picked.0 as usize - 1)
    }
}

/// A group placed: its heading, where the heading goes, and its rows with where each goes.
type GroupAt = (&'static str, f64, Vec<(panel::Row, f64)>);

struct Layout {
    left: f64,
    right: f64,
    sections: Vec<(f64, f64)>,
    groups: Vec<GroupAt>,
    /// The About page's lines: where each goes, its words, and its link.
    about: Vec<(f64, &'static str, Option<&'static str>)>,
    bottom: f64,
}

/// A question's buttons at the right of its row at `y` (Windows 11's own order: the one that does it, filled in
/// the accent, then Cancel at the end); where each is, that one first.
fn draw_answers(
    cx: &Cx,
    (key, action): (Key, &str),
    layout: &Layout,
    y: f64,
    ui: &Palette,
    font: &super::paint::Format,
) -> [[f64; 4]; 2] {
    let (context, graphics, s) = (cx.context, cx.graphics, cx.scale);
    let (h, middle) = (BUTTON.1 * s, y + ROW * s / 2.0);
    let mut edge = layout.right - ROW_PADDING * s;
    let mut rects = [[0.0; 4]; 2];
    for (place, word) in [(1, "Cancel"), (0, action)] {
        let label = Text::new(graphics, word, font, 0.0).ok();
        let w = label.as_ref().map_or(ANSWER_WIDTH * s, |l| {
            (l.width + 24.0 * s).max(ANSWER_WIDTH * s)
        });
        let rect = [edge - w, middle - h / 2.0, w, h];
        let does = place == 0;
        let _ = paint::pill(
            context,
            rect[0],
            rect[1],
            w,
            h,
            4.0 * s,
            if does { ui.accent } else { ui.control },
        );
        if !does {
            let _ = paint::outline_pill(context, rect, 4.0 * s, ui.stroke, s);
        }
        if let Some(label) = label {
            let ink = if does { ui.on_accent } else { ui.text };
            let spot = known(Spot::Answer(key, does), 0);
            press_word(cx, spot, &label, (rect[0] + w / 2.0, middle), ink);
        }
        rects[place] = rect;
        edge -= w + ANSWER_GAP * s;
    }
    rects
}

/// `label` about its middle (`x`, `y`), drawn in while `spot` is pressed.
fn press_word(
    cx: &Cx,
    spot: crate::motion::Spot,
    label: &Text,
    (x, y): (f64, f64),
    ink: D2D1_COLOR_F,
) {
    cx.pressed_by(spot, (x, y), label.width, || {
        let (left, top) = (x - label.width / 2.0, y - label.height / 2.0);
        let _ = label.draw(cx.context, left, top, ink);
    });
}

/// Windows 11's focus ring round `rect`: its outer line in the text's colour, its inner in the window's.
fn ring(context: &ID2D1DeviceContext5, rect: [f64; 4], radius: f64, ui: &Palette, s: f64) {
    let [x, y, w, h] = rect;
    let _ = paint::outline_pill(
        context,
        [x - 3.0 * s, y - 3.0 * s, w + 6.0 * s, h + 6.0 * s],
        radius + 3.0 * s,
        ui.focus,
        2.0 * s,
    );
    let _ = paint::outline_pill(
        context,
        [x - s, y - s, w + 2.0 * s, h + 2.0 * s],
        radius + s,
        ui.focus_inner,
        s,
    );
}

/// One of a picker's tiles (`tiles`, the `index`th, called `name`) in `rect`: a picture of the island at the top of a
/// screen in that look, shape or size (the others as Settings has them), with its name.
#[allow(clippy::too_many_arguments)]
fn draw_tile(
    cx: &Cx,
    (tiles, index, name): (Tiles, usize, &str),
    rect: [f64; 4],
    settings: &Settings,
    ui: &Palette,
    (chosen, lit): (f64, f64),
    label_font: &super::paint::Format,
    clock_font: &super::paint::Format,
) {
    let (context, s) = (cx.context, cx.scale);
    let [x, y, w, h] = rect;
    let fill = mix(ui.control, ui.card_hover, lit);
    let _ = paint::pill(context, x, y, w, h, 6.0 * s, fill);
    if chosen < 1.0 {
        let _ = paint::outline_pill(context, rect, 6.0 * s, faint(ui.stroke, 1.0 - chosen), s);
    }
    if chosen > 0.0 {
        let tint = D2D1_COLOR_F {
            a: 0.12 * chosen as f32,
            ..ui.accent
        };
        let _ = paint::pill(context, x, y, w, h, 6.0 * s, tint);
        let ink = faint(ui.accent, chosen);
        let _ = paint::outline_pill(context, rect, 6.0 * s, ink, 2.0 * s);
    }
    match tiles {
        Tiles::Look | Tiles::Shape => {
            let look = match (tiles, index) {
                (Tiles::Look, 0) => Look::Black,
                (Tiles::Look, _) => Look::Glass,
                _ => settings.look,
            };
            let pill = match tiles {
                Tiles::Shape => index == 1,
                _ => settings.shape == Shape::Pill,
            };
            // The top of a screen (a clear blue sky), the island on it.
            let screen = [x + 6.0 * s, y + 6.0 * s, w - 12.0 * s, 56.0 * s];
            draw_wallpaper(context, screen, 4.0 * s);
            draw_island(cx, screen, (look, pill), clock_font);
            if let Ok(label) = Text::new(cx.graphics, name, label_font, 0.0) {
                let _ = label.draw(
                    context,
                    x + (w - label.width) / 2.0,
                    y + h - 6.0 * s - label.height,
                    ui.text,
                );
            }
        }
        Tiles::Display => {
            draw_displays(
                cx,
                [x + 6.0 * s, y + 6.0 * s, w - 12.0 * s, 56.0 * s],
                index,
            );
            if let Ok(label) = Text::new(cx.graphics, name, label_font, 0.0) {
                let _ = label.draw(
                    context,
                    x + (w - label.width) / 2.0,
                    y + h - 6.0 * s - label.height,
                    ui.text,
                );
            }
        }
        Tiles::AutoHide => {
            let screen = [x + 6.0 * s, y + 6.0 * s, w - 12.0 * s, 56.0 * s];
            draw_wallpaper(context, screen, 4.0 * s);
            if index == 2 {
                // A window reaching the top, the island out of its way.
                let _ = paint::pill(
                    context,
                    screen[0] + 10.0 * s,
                    screen[1],
                    screen[2] - 20.0 * s,
                    screen[3] - 8.0 * s,
                    3.0 * s,
                    color(0.93, 0.95, 0.97, 1.0),
                );
                let _ = paint::pill(
                    context,
                    screen[0] + 10.0 * s,
                    screen[1],
                    screen[2] - 20.0 * s,
                    7.0 * s,
                    3.0 * s,
                    color(0.8, 0.84, 0.88, 1.0),
                );
            }
            if index == 0 {
                draw_island(
                    cx,
                    screen,
                    (settings.look, settings.shape == Shape::Pill),
                    clock_font,
                );
            } else {
                // Tucked away: only a hairline at the top where pointing brings it back.
                let _ = paint::pill(
                    context,
                    screen[0] + screen[2] / 2.0 - 18.0 * s,
                    screen[1],
                    36.0 * s,
                    2.0 * s,
                    1.0 * s,
                    color(0.0, 0.0, 0.0, 0.85),
                );
            }
            if let Ok(label) = Text::new(cx.graphics, name, label_font, 0.0) {
                let _ = label.draw(
                    context,
                    x + (w - label.width) / 2.0,
                    y + h - 6.0 * s - label.height,
                    ui.text,
                );
            }
        }
        Tiles::Space => {
            let screen = [x + 6.0 * s, y + 6.0 * s, w - 12.0 * s, 56.0 * s];
            draw_wallpaper(context, screen, 4.0 * s);
            // A maximised window: from the very top, under the island; or from below the island's strip.
            let band = if index == 1 { 9.0 * s } else { 0.0 };
            let window = [screen[0], screen[1] + band, screen[2], screen[3] - band];
            let _ = paint::pill(
                context,
                window[0],
                window[1],
                window[2],
                window[3],
                if index == 1 { 0.0 } else { 4.0 * s },
                color(0.93, 0.95, 0.97, 1.0),
            );
            // Its title bar, and its buttons at the right.
            let _ = paint::pill(
                context,
                window[0],
                window[1],
                window[2],
                6.0 * s,
                0.0,
                color(0.8, 0.84, 0.88, 1.0),
            );
            for i in 0..3 {
                let _ = paint::pill(
                    context,
                    window[0] + window[2] - (5.0 + 5.0 * f64::from(i)) * s,
                    window[1] + 2.0 * s,
                    2.5 * s,
                    2.0 * s,
                    0.0,
                    color(0.45, 0.5, 0.56, 1.0),
                );
            }
            draw_island(
                cx,
                screen,
                (settings.look, settings.shape == Shape::Pill),
                clock_font,
            );
            if let Ok(label) = Text::new(cx.graphics, name, label_font, 0.0) {
                let _ = label.draw(
                    context,
                    x + (w - label.width) / 2.0,
                    y + h - 6.0 * s - label.height,
                    ui.text,
                );
            }
        }
        // A colour of one's own not yet picked: the sign that one can be (prefs.js's `customIcon`).
        Tiles::BotColor
            if panel::asks_colour(Key::BotColor, index)
                && crate::bot::hex(&settings.bot_color).is_none() =>
        {
            let size = ROW_ICON * s;
            cx.icons.draw_colored(
                context,
                "isle-plus-symbolic",
                x + (w - size) / 2.0,
                y + (h - size) / 2.0,
                size,
                f64::from(ui.text.a),
                [
                    f64::from(ui.text.r),
                    f64::from(ui.text.g),
                    f64::from(ui.text.b),
                ],
            );
        }
        Tiles::BotShape | Tiles::BotColor => {
            let shapes = crate::bot::shapes();
            let (shape, color_id): (&str, String) = match tiles {
                Tiles::BotShape => (
                    shapes
                        .get(index)
                        .map_or("circle", |shape| shape.id.as_str()),
                    settings.bot_color.clone(),
                ),
                _ => (
                    settings.bot_shape.as_str(),
                    std::iter::once(crate::bot::NATURAL)
                        .chain(crate::bot::COLORS.iter().map(|c| c.id))
                        .nth(index)
                        .map_or_else(|| settings.bot_color.clone(), str::to_owned),
                ),
            };
            let palette = crate::bot::palette_for(&color_id, &settings.bot_glow, shape);
            let icon = crate::bot::Icon::new(shape, palette);
            let size = 34.0 * s;
            super::bot::draw_icon(
                cx,
                Rect::new(x + (w - size) / 2.0, y + (h - size) / 2.0, size, size),
                &icon,
                None,
                None,
            );
        }
    }
}

/// Two displays side by side in `area`, the main one (with the taskbar) on the left and a window in use on the
/// right, and the island where `choice` puts it: on the main display, on the one with the window in use, or on both.
fn draw_displays(cx: &Cx, area: [f64; 4], choice: usize) {
    let (context, s) = (cx.context, cx.scale);
    let [ax, ay, aw, ah] = area;
    let (w, h) = (50.0 * s, 32.0 * s);
    let gap = 8.0 * s;
    let left = ax + (aw - 2.0 * w - gap) / 2.0;
    let top = ay + (ah - h - 8.0 * s) / 2.0;
    for (i, mx) in [left, left + w + gap].into_iter().enumerate() {
        // The bezel, the screen, the stand.
        let _ = paint::pill(context, mx, top, w, h, 3.0 * s, color(0.55, 0.6, 0.66, 1.0));
        let _ = paint::gradient_pill(
            context,
            [mx + 2.0 * s, top + 2.0 * s, w - 4.0 * s, h - 4.0 * s],
            2.0 * s,
            color(0.16, 0.33, 0.62, 1.0),
            color(0.36, 0.58, 0.86, 1.0),
        );
        let _ = paint::pill(
            context,
            mx + w / 2.0 - 3.0 * s,
            top + h,
            6.0 * s,
            4.0 * s,
            0.0,
            color(0.55, 0.6, 0.66, 1.0),
        );
        let _ = paint::pill(
            context,
            mx + w / 2.0 - 9.0 * s,
            top + h + 4.0 * s,
            18.0 * s,
            2.5 * s,
            1.25 * s,
            color(0.55, 0.6, 0.66, 1.0),
        );
        if i == 0 {
            // The main display's taskbar.
            let _ = paint::pill(
                context,
                mx + 2.0 * s,
                top + h - 6.0 * s,
                w - 4.0 * s,
                4.0 * s,
                0.0,
                color(0.1, 0.12, 0.16, 0.85),
            );
        } else {
            // The window in use.
            let _ = paint::pill(
                context,
                mx + 9.0 * s,
                top + 9.0 * s,
                w - 18.0 * s,
                h - 15.0 * s,
                2.0 * s,
                color(0.95, 0.96, 0.98, 1.0),
            );
        }
        // The island at its top: the main display's, the one in use's, or both.
        if choice == 2 || (i == 1) == (choice == 1) {
            let _ = paint::pill(
                context,
                mx + w / 2.0 - 7.0 * s,
                top + 2.0 * s,
                14.0 * s,
                4.0 * s,
                2.0 * s,
                color(0.0, 0.0, 0.0, 1.0),
            );
        }
    }
}

/// The desktop a tile shows the island over: teal at the left, through a dark middle, to rust at the right, so a
/// glass island and a black one tell apart on it.
fn draw_wallpaper(context: &ID2D1DeviceContext5, screen: [f64; 4], radius: f64) {
    let dark = color(0.2, 0.21, 0.16, 1.0);
    let _ = paint::sideways_pill(
        context,
        screen,
        radius,
        (0.3, 0.72),
        (color(0.31, 0.62, 0.58, 1.0), dark),
    );
    let _ = paint::sideways_pill(
        context,
        screen,
        radius,
        (0.72, 1.0),
        (D2D1_COLOR_F { a: 0.0, ..dark }, color(0.5, 0.24, 0.1, 1.0)),
    );
}

/// A small picture of the island closed at the top of `screen`: black or glass, a notch or a pill, a song's cover, the time
/// and a timer's ring in it.
fn draw_island(
    cx: &Cx,
    screen: [f64; 4],
    (look, pill): (Look, bool),
    clock_font: &super::paint::Format,
) {
    use windows_numerics::Matrix3x2;
    let (context, s) = (cx.context, cx.scale);
    let [sx, sy, sw, _] = screen;
    // As the closed island is with a song and a timer: the cover, the time, the ring, each sign the height of the
    // time's digits and as far from it either side.
    let body = if pill { 13.0 * s } else { 14.0 * s };
    let (sign, beside, inset) = (7.0 * s, 5.0 * s, 4.5 * s);
    let time = Text::new(cx.graphics, "9:41", clock_font, 0.0).ok();
    let words = time.as_ref().map_or(18.0 * s, |time| time.width);
    let width = words + 2.0 * (beside + sign + inset) + if pill { 0.0 } else { 4.0 * s };
    let gap = if pill { 4.0 * s } else { 0.0 };
    let middle = (sw / 2.0).round();
    let outline = crate::shape::Outline {
        left: middle - (width / 2.0).round(),
        right: middle + (width / 2.0).round(),
        bottom: gap + body,
        radius: if pill { body / 2.0 } else { 5.0 * s },
        shoulder: if pill { 0.0 } else { 3.5 * s },
        pill: pill.then_some((gap, body / 2.0)),
        split: None,
    };
    unsafe {
        let mut before = Matrix3x2::default();
        context.GetTransform(&mut before);
        context.SetTransform(&(Matrix3x2::translation(sx as f32, sy as f32) * before));
        if let Some(shape) = paint::geometry(context, &outline).ok().and_then(|g| {
            g.cast::<windows::Win32::Graphics::Direct2D::ID2D1Geometry>()
                .ok()
        }) {
            // Glass: the screen showing through its smoke, a light along its edge.
            let smoke = match look {
                Look::Black => 1.0,
                Look::Glass => 0.5,
            };
            if look.translucent() {
                let _ = paint::fill(context, &shape, color(0.06, 0.07, 0.1, smoke));
                let _ = paint::fill(context, &shape, color(1.0, 1.0, 1.0, 0.06));
            } else {
                let _ = paint::fill(context, &shape, color(0.0, 0.0, 0.0, smoke));
            }
        }
        let centre = gap + body / 2.0;
        if let Some(time) = &time {
            let _ = time.draw(
                context,
                middle - time.width / 2.0,
                gap + (body - time.height) / 2.0,
                color(1.0, 1.0, 1.0, 1.0),
            );
        }
        // The song's cover before the time.
        let cover = middle - words / 2.0 - beside - sign;
        let _ = paint::gradient_pill(
            context,
            [cover, centre - sign / 2.0, sign, sign],
            2.0 * s,
            color(0.3, 0.85, 0.45, 1.0),
            color(0.1, 0.6, 0.3, 1.0),
        );
        let _ = paint::circle(
            context,
            cover + sign / 2.0,
            centre,
            1.4 * s,
            color(1.0, 1.0, 1.0, 0.85),
        );
        // The timer's ring after it: amber on Black, white on Glass.
        let ink = match look {
            Look::Black => color(1.0, 0.62, 0.04, 1.0),
            Look::Glass => color(1.0, 1.0, 1.0, 1.0),
        };
        let _ = paint::ring(
            context,
            middle + words / 2.0 + beside + sign / 2.0,
            centre,
            sign / 2.0 - 0.6 * s,
            1.2 * s,
            0.7,
            ink,
            D2D1_COLOR_F { a: 0.3, ..ink },
        );
        context.SetTransform(&before);
    }
}

/// One row: a card with its name and what it does on the left, its control on the right.
#[allow(clippy::too_many_arguments)]
fn draw_row(
    cx: &Cx,
    row: &panel::Row,
    y: f64,
    layout: &Layout,
    ui: &Palette,
    lit: f64,
    value: Value,
    row_font: &super::paint::Format,
    sub_font: &super::paint::Format,
    recording: Option<&str>,
) {
    let (context, graphics, icons, s) = (cx.context, cx.graphics, cx.icons, cx.scale);
    let press = known(Spot::Row(row.key), 0);
    let (left, right) = (layout.left, layout.right);
    let height = ROW * s;
    let picker = matches!(row.control, Control::Picker(..));
    // Under the pointer, the row lit inside its card (a picker's tiles light themselves; a row that only says
    // something has nothing to press).
    if lit > 0.0 && !picker && !matches!(row.control, Control::Note | Control::Asking(_)) {
        let _ = paint::pill(
            context,
            left + 3.0 * s,
            y + 3.0 * s,
            right - left - 6.0 * s,
            height - 6.0 * s,
            4.0 * s,
            faint(ui.card_hover, lit),
        );
    }
    let text_left = left + (ROW_PADDING + ROW_ICON + ROW_ICON_GAP) * s;
    let control_room = match row.control {
        Control::Switch => 100.0,
        Control::Ordered => 172.0,
        Control::Choice(names) => {
            let shown = match value {
                Value::Chosen(i) => names.get(i).copied().unwrap_or(""),
                _ => "",
            };
            choice_width(shown) + 24.0
        }
        Control::Slider(..) => SLIDER_WIDTH + 100.0,
        Control::Button(_) => BUTTON.0 + 24.0,
        Control::Recorder => 190.0,
        Control::Picker(..) | Control::Note => 0.0,
        Control::Asking(_) => ANSWERS_ROOM,
    } * s;
    let text_width = (right - text_left - ROW_PADDING * s - control_room).max(80.0 * s);
    if let (Ok(title), Ok(sub)) = (
        Text::fitted(graphics, row.title, row_font, 0.0, text_width),
        Text::fitted(
            graphics,
            recording.unwrap_or(row.subtitle),
            sub_font,
            0.0,
            text_width,
        ),
    ) {
        // A row with a title alone (a Home card's) has it in the row's middle.
        let sub_height = if sub.width > 0.0 { sub.height } else { 0.0 };
        let block = title.height + sub_height;
        // A picker's words over its tiles; else in the row's middle.
        let top = if picker {
            y + 12.0 * s
        } else {
            y + (height - block) / 2.0
        };
        let _ = title.draw(context, text_left, top, ui.text);
        let _ = sub.draw(context, text_left, top + title.height, ui.secondary);
        // Its icon before its words: in the middle of the row, or of a picker's title.
        let (icon, own) = row_icon(row.key);
        let glyph = ROW_ICON * s;
        let icon_y = if picker {
            top + (title.height - glyph) / 2.0
        } else {
            y + (height - glyph) / 2.0
        };
        let icon_x = left + ROW_PADDING * s;
        if own {
            icons.draw(context, icon, icon_x, icon_y, glyph, 1.0);
        } else {
            icons.draw_colored(
                context,
                icon,
                icon_x,
                icon_y,
                glyph,
                f64::from(ui.text.a),
                [
                    f64::from(ui.text.r),
                    f64::from(ui.text.g),
                    f64::from(ui.text.b),
                ],
            );
        }
        // A picker's choice named at the right of its title (its tiles are pictures).
        if let (Control::Picker(names, _), Value::Chosen(i)) = (&row.control, &value)
            && let Some(name) = names.get(*i)
            && let Ok(name) = Text::new(graphics, name, sub_font, 0.0)
        {
            let _ = name.draw(
                context,
                right - ROW_PADDING * s - name.width,
                top + (title.height - name.height) / 2.0,
                ui.secondary,
            );
        }
    }
    let middle = y + height / 2.0;
    let edge = right - ROW_PADDING * s;
    match (&row.control, value) {
        (Control::Switch | Control::Ordered, Value::On(on)) => {
            let (w, h) = (SWITCH.0 * s, SWITCH.1 * s);
            let (x, top) = (edge - w, middle - h / 2.0);
            if let Ok(label) = Text::new(graphics, if on { "On" } else { "Off" }, row_font, 0.0) {
                let _ = label.draw(
                    context,
                    x - 12.0 * s - label.width,
                    middle - label.height / 2.0,
                    ui.text,
                );
            }
            // The knob slides across as the track fills with the accent.
            let turned = known(Spot::Row(row.key), 1);
            let slid = cx.light(turned, on, HOVER, Curve::InOutQuad);
            if slid < 1.0 {
                let line = faint(ui.secondary, 1.0 - slid);
                let _ = paint::outline_pill(context, [x, top, w, h], h / 2.0, line, s);
            }
            if slid > 0.0 {
                let _ = paint::pill(context, x, top, w, h, h / 2.0, faint(ui.accent, slid));
            }
            let knob = 12.0 * s;
            let _ = paint::pill(
                context,
                x + 4.0 * s + (w - 8.0 * s - knob) * slid,
                middle - knob / 2.0,
                knob,
                knob,
                knob / 2.0,
                mix(ui.secondary, ui.on_accent, slid),
            );
        }
        (Control::Choice(names), Value::Chosen(i)) => {
            let name = names.get(i).copied().unwrap_or("");
            let (w, h) = (choice_width(name) * s, CHOICE.1 * s);
            let (x, top) = (edge - w, middle - h / 2.0);
            let _ = paint::pill(context, x, top, w, h, 4.0 * s, ui.control);
            let _ = paint::outline_pill(context, [x, top, w, h], 4.0 * s, ui.stroke, s);
            let label = Text::fitted(graphics, name, row_font, 0.0, w - 44.0 * s);
            cx.pressed_by(press, (x + w / 2.0, middle), w - 28.0 * s, || {
                if let Ok(label) = &label {
                    let _ = label.draw(context, x + 12.0 * s, middle - label.height / 2.0, ui.text);
                }
                let _ = paint::chevron(context, x + w - 20.0 * s, middle, 4.0 * s, ui.secondary, s);
            });
        }
        (Control::Button(word), _) => {
            let label = Text::new(graphics, word, row_font, 0.0).ok();
            let w = label
                .as_ref()
                .map_or(BUTTON.0 * s, |l| (l.width + 24.0 * s).max(BUTTON.0 * s));
            let (h, x) = (BUTTON.1 * s, edge - w);
            let top = middle - h / 2.0;
            let _ = paint::pill(context, x, top, w, h, 4.0 * s, ui.control);
            let _ = paint::outline_pill(context, [x, top, w, h], 4.0 * s, ui.stroke, s);
            if let Some(label) = label {
                press_word(cx, press, &label, (x + w / 2.0, middle), ui.text);
            }
        }
        (Control::Recorder, Value::Shortcut(text)) => {
            let h = KEYCAP_HEIGHT * s;
            let top = middle - h / 2.0;
            if recording.is_some() {
                // Waiting for the keys: one field, outlined in the accent colour.
                if let Ok(label) = Text::new(graphics, "Press keys\u{2026}", row_font, 0.0) {
                    let w = label.width + 2.0 * KEYCAP_PADDING * s;
                    let x = edge - w;
                    let _ = paint::pill(context, x, top, w, h, 4.0 * s, ui.control);
                    let _ =
                        paint::outline_pill(context, [x, top, w, h], 4.0 * s, ui.accent, 2.0 * s);
                    let _ = label.draw(
                        context,
                        x + KEYCAP_PADDING * s,
                        middle - label.height / 2.0,
                        ui.secondary,
                    );
                }
            } else if text.is_empty() {
                // None yet: a button to set one.
                if let Ok(label) = Text::new(graphics, "Set shortcut", row_font, 0.0) {
                    let w = (label.width + 24.0 * s).max(BUTTON.0 * s);
                    let (bh, x) = (BUTTON.1 * s, edge - w);
                    let btop = middle - bh / 2.0;
                    let _ = paint::pill(context, x, btop, w, bh, 4.0 * s, ui.control);
                    let _ = paint::outline_pill(context, [x, btop, w, bh], 4.0 * s, ui.stroke, s);
                    press_word(cx, press, &label, (x + w / 2.0, middle), ui.text);
                }
            } else {
                // Each key in its cap, right to left from the edge.
                let caps: Vec<Text> = text
                    .split('+')
                    .filter_map(|part| Text::new(graphics, part, sub_font, 0.0).ok())
                    .collect();
                let mut x = edge;
                for cap in caps.iter().rev() {
                    let w = (cap.width + 2.0 * KEYCAP_PADDING * s).max(h);
                    x -= w;
                    let _ = paint::pill(context, x, top, w, h, 4.0 * s, ui.control);
                    let _ = paint::outline_pill(context, [x, top, w, h], 4.0 * s, ui.stroke, s);
                    let _ = cap.draw(
                        context,
                        x + (w - cap.width) / 2.0,
                        middle - cap.height / 2.0,
                        ui.text,
                    );
                    x -= KEYCAP_GAP * s;
                }
            }
        }
        (Control::Slider(low, high), Value::Level(level)) => {
            let x1 = edge - 40.0 * s;
            let x0 = x1 - SLIDER_WIDTH * s;
            let to = (x1 - x0) * f64::from(level) / 100.0;
            let at = x0 + cx.touches.borrow_mut().glide(press, to, s, cx.now);
            let _ = paint::pill(
                context,
                x0,
                middle - 2.0 * s,
                x1 - x0,
                4.0 * s,
                2.0 * s,
                ui.secondary,
            );
            let _ = paint::pill(
                context,
                x0,
                middle - 2.0 * s,
                at - x0,
                4.0 * s,
                2.0 * s,
                ui.accent,
            );
            let thumb = 20.0 * s;
            let _ = paint::pill(
                context,
                at - thumb / 2.0,
                middle - thumb / 2.0,
                thumb,
                thumb,
                thumb / 2.0,
                ui.control,
            );
            let _ = paint::outline_pill(
                context,
                [at - thumb / 2.0, middle - thumb / 2.0, thumb, thumb],
                thumb / 2.0,
                ui.stroke,
                s,
            );
            let inner = 12.0 * s;
            let _ = paint::pill(
                context,
                at - inner / 2.0,
                middle - inner / 2.0,
                inner,
                inner,
                inner / 2.0,
                ui.accent,
            );
            if let (Ok(low), Ok(high)) = (
                Text::new(graphics, low, sub_font, 0.0),
                Text::new(graphics, high, sub_font, 0.0),
            ) {
                let _ = low.draw(
                    context,
                    x0 - 10.0 * s - low.width,
                    middle - low.height / 2.0,
                    ui.secondary,
                );
                let _ = high.draw(
                    context,
                    x1 + 10.0 * s,
                    middle - high.height / 2.0,
                    ui.secondary,
                );
            }
        }
        _ => {}
    }
}

/// The About page's lines and links: (words, link), after its Updates group.
const ABOUT: [(&str, Option<&str>); 4] = [
    (
        concat!("Isle ", env!("CARGO_PKG_VERSION"), " for Windows"),
        None,
    ),
    (
        "Free and open source, under the GNU General Public License",
        None,
    ),
    (
        "Source code on GitHub",
        Some("https://github.com/zickrian/isle"),
    ),
    (
        "Report a problem",
        Some("https://github.com/zickrian/isle/issues"),
    ),
];

/// Whether apps are in dark mode (Settings → Personalisation → Colours).
pub fn dark_mode() -> bool {
    let mut value = 1u32;
    let mut size = 4u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    !(found.is_ok() && value == 1)
}

/// Whether a high-contrast theme is on (Settings → Accessibility → Contrast themes).
pub fn high_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&raw mut contrast).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok()
        && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Windows' accent colour, lighter in dark mode as Windows' own controls take it.
pub(super) fn accent() -> D2D1_COLOR_F {
    let pick = if dark_mode() {
        UIColorType::AccentLight2
    } else {
        UIColorType::AccentDark1
    };
    UISettings::new()
        .and_then(|ui| ui.GetColorValue(pick))
        .map(|c| {
            color(
                f64::from(c.R) / 255.0,
                f64::from(c.G) / 255.0,
                f64::from(c.B) / 255.0,
                1.0,
            )
        })
        .unwrap_or(color(0.298, 0.761, 1.0, 1.0))
}
