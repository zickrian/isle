// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The island's window at the top of the display: a borderless window always on top that never takes the keyboard
//! (typing in a game or a document is never cut short), takes the pointer only within its shape (the rest of its
//! box lets clicks through to what is below), and is drawn by Windows' compositor: what the island looks like is
//! one surface, drawn again only while it moves or when what it shows changes. The music bars beside a closed
//! island are the compositor's own, so they dance without Isle drawing a frame.
//!
//! Closed it shows the clock, and beside it what is going on (a song, the timer); for a moment it grows into an
//! alert; open, a header of tabs over one of its pages (`pages`).

use std::cell::RefCell;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use isle_core::pomodoro::Phase;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionDrawingSurface, CompositionStretch, ContainerVisual,
    SpriteVisual,
};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, ID2D1Bitmap1, ID2D1DeviceContext5,
};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    CreatePolygonRgn, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, MonitorFromRect, PtInRegion, SetWindowRgn, WINDING,
};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, SET_WINDOW_POS_FLAGS, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    SWP_NOZORDER, SetWindowPos,
};
use windows::core::{HSTRING, Interface, Result};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

use super::alert::{self, Alert, Alerts};
use super::decision;
use super::graphics::Graphics;
use super::icons::Icons;
use super::pages::apps::AppsPage;
use super::pages::calendar::CalendarPage;
use super::pages::call::{self, CallPage};
use super::pages::devices::DevicesPage;
use super::pages::music::{self, Music};
use super::pages::notifications::NotificationsPage;
use super::pages::reminders::RemindersPage;
use super::pages::shelf::ShelfPage;
use super::pages::timer::{self, TimerPage};
use super::pages::usage::UsagePage;
use super::pages::{Action, Cx, HOVER, HOVER_TAB, Kind, Rect};
use super::paint::{self, WHITE, color};
use super::text::{Style, Texts};
use super::voice::{Ask as VoiceAsk, VoiceView};
use crate::clock::{self, Hours, Moment};
use crate::header;
use crate::layout::{self, HEADER, PAGE_INSET, PILL_GAP, PILL_HEADER_TOP, State, Target};
use crate::look::{self, PILL_EDGE, Paint};
use crate::motion::{Curve, Ease, Lift, Views};
use crate::privacy::{self, Dots};
use crate::settings::{Look, Settings, Shape};
use crate::spring::{GENTLE, ISLAND, Spring};

/// The gear's icon (GEAR_ICON in widgets.js) and the tab's (expanded.js); how wide each of the header's parts is
/// is `crate::header`'s, which fits them.
const GEAR_ICON: f64 = header::GEAR_ICON;
const TAB_ICON: f64 = header::TAB_ICON;
/// An even 26 px for every tab (`.isle-tab-box` and its label's line), 10 px in from its ends, its name 6 px from
/// its icon, the tabs 2 px apart (`.isle-tab`, `.isle-tab-label`, `.isle-tabs`).
const TAB_HEIGHT: f64 = 26.0;
const TAB_PADDING: f64 = header::TAB_PADDING;
const TAB_LABEL_GAP: f64 = header::TAB_LABEL_GAP;
const TAB_SPACING: f64 = header::TAB_SPACING;
/// A tab's icon: open, under the pointer, otherwise (TAB_OPACITY); its news dot (`.isle-tab-badge`).
const TAB_OPACITY: [f64; 3] = [1.0, 200.0 / 255.0, 140.0 / 255.0];
const TAB_BADGE: f64 = 6.0;
/// Between the header's clock and the gear, and between the day and the time (`.isle-header-clock`).
const HEADER_SPACING: f64 = header::SPACING;
/// The header's status items (the privacy dots, the music's bars, the ✦) stand this far apart
/// (`.isle-header-status`), the timer's ring this far before the date (`.isle-header-clock`); the ring is 15 px round
/// a 2.5 px line and the bars 14 px tall, as GNOME's header has them (expanded.js's `_headerRing`, `_headerBars`).
const STATUS_SPACING: f64 = header::STATUS_SPACING;
const HEADER_RING: f64 = header::RING;
const HEADER_RING_LINE: f64 = 2.5;
const HEADER_BARS: f64 = 14.0;
/// The closed island's parts, as in the top bar (compact.js's SIZES.inBar and pillInBar): the cover's
/// side and corner, the bars' height, the timer's ring and a glyph, each side's gap to the clock
/// (`.isle-compact-in-bar .isle-compact-start`'s padding), and the room each side of a clock alone
/// (CLOCK_SIDE.inBar). A sign is 3 px clear of the island above and below.
struct Signs {
    art: f64,
    art_radius: f64,
    bars: f64,
    ring: f64,
    /// The assistant's body in its square, while it works with the island closed (SIZES' `bot`).
    bot: f64,
    glyph: f64,
    gap: f64,
    clock_side: f64,
}

/// A notch's, then a pill's.
const SIGNS: [Signs; 2] = [
    Signs {
        art: 24.0,
        art_radius: 6.0,
        bars: 15.0,
        ring: 19.0,
        bot: 19.0,
        glyph: 15.0,
        gap: 28.0,
        clock_side: 24.0,
    },
    Signs {
        art: 22.0,
        art_radius: 6.0,
        bars: 14.0,
        ring: 17.0,
        bot: 17.5,
        glyph: 15.0,
        gap: 28.0,
        clock_side: 24.0,
    },
];
/// The timer's ring on the closed island: its line, and how faint its track is (widgets.js's Ring).
const CLOSED_RING_LINE: f64 = 3.0;
const RING_TRACK: f64 = 0.18;
/// Between the time and its AM or PM (`.isle-compact-in-bar .isle-compact-clock-row`), and between the day and the
/// time (`.isle-compact-clock-box`).
const CLOCK_ROW_SPACING: f64 = 3.0;
const CLOCK_BOX_SPACING: f64 = 6.0;
/// The song's title in the clock's place is cut short past this (SONG_MAX).
const SONG_MAX: f64 = 200.0;
/// What rests (a paused song's bars, a paused timer) is this bright (PAUSED_OPACITY).
const PAUSED: f64 = 110.0 / 255.0;
/// A bar: 3 px wide, 2 px apart, round at its ends (`.isle-bar`, `.isle-bars`); four of them, and each one's height
/// at rest, as a share of the tallest (widgets.js's "|ılı").
const BAR_WIDTH: f64 = 3.0;
const BAR_SPACING: f64 = 2.0;
const BAR_REST: [f32; 4] = [0.45, 1.0, 0.7, 0.35];
/// How many bounces a bar's dance runs before it loops (about ten seconds of them).
const BOUNCES: usize = 36;
/// Pages slide this far as the tabs switch, for this long (SLIDE_DISTANCE, SLIDE_DURATION).
const SLIDE_DISTANCE: f64 = 48.0;
const SLIDE: Duration = Duration::from_millis(260);
/// Turning pages with the wheel over the header: one page a notch, at most one in this long (WHEEL_REPEAT_MS).
const WHEEL_REPEAT: Duration = Duration::from_millis(200);
/// The timer's ring on the closed island moves on every five seconds (RING_REFRESH_S).
const RING_REFRESH: Duration = Duration::from_secs(5);
/// Sideways speed (CSS px/s) a nudge gives: a ~15 px stretch that springs back, as at a volume limit (NUDGE_VELOCITY).
const NUDGE_VELOCITY: f64 = 220.0;
/// The open page's wash in its cover's colour comes and goes over this long (TINT_FADE's wash, ease-out-quad).
const WASH_FADE: Duration = Duration::from_millis(450);
/// What eases is drawn on for this long past its end, so a frame lands where it goes.
const LAST_FRAME: Duration = Duration::from_millis(40);

/// What the closed island shows beside its clock: at the left and at the right.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lead {
    Nothing,
    Cover,
    /// The timer: its ring (compact.js's Ring), with no time counting down beside the clock.
    Ring,
    /// Notifications nobody has seen, when nothing else is on the left (compact.js's `isle-unseen-dot`).
    Dot,
    /// A call's green phone.
    Call,
}

impl Lead {
    /// The day may show before the time: nothing at the left, or the unseen dot alone (compact.js's `_fit`).
    fn leaves_date(self) -> bool {
        matches!(self, Lead::Nothing | Lead::Dot)
    }
}

/// The unseen dot: 6 px, white (`.isle-unseen-dot`), in the left sign's square.
const UNSEEN_DOT: f64 = 6.0;
/// Do Not Disturb's moon before the closed island's time (compact.js's `_moon`, `.isle-dnd-moon`): 14 px at 0.85
/// white, as much room after the time as before it, so the time stays in the middle.
const MOON: f64 = 14.0;
const MOON_OPACITY: f64 = 0.85;

#[derive(Debug, Clone, Copy, PartialEq)]
enum End {
    Nothing,
    Bars,
    /// The timer's ring, a song or a call leading.
    Ring,
    /// The assistant, at work on a request with the island closed: before any other sign there.
    Bot,
    /// The song's cover, a call leading.
    Cover,
    /// A call's muted microphone, red.
    MicOff,
    /// Sharing the Shelf with a phone: its dot alone in the end's square (compact.js, `.isle-privacy-dot.phone`).
    PhoneDot,
}

/// An alert's light: its alert's key and id, its colours, whether it waits for an answer, since when it shows,
/// and where its buttons let it through.
type Lit = (
    &'static str,
    String,
    [[f64; 3]; 3],
    bool,
    Option<Instant>,
    decision::Holes,
);

/// Each view's place among the sizes kept.
fn slot(view: State) -> usize {
    match view {
        State::Closed => 0,
        State::Alert => 1,
        State::Open => 2,
        State::Voice => 3,
    }
}

/// A new sign on the closed island fades in over SIGN_IN (`_swap`); the clock and the song's title take each
/// other's place, the one coming in over CROSS_IN as the other goes over CROSS_OUT (`_crossfade`); another song's
/// cover and title wait for the last one's to fade out over SONG_OUT, then fade in SONG_IN_DELAY later over SONG_IN;
/// what rests while paused dims over DIM (compact.js, all eased out quadratically).
const SIGN_IN: Duration = Duration::from_millis(200);
const CROSS_IN: Duration = Duration::from_millis(200);
const CROSS_OUT: Duration = Duration::from_millis(150);
/// The closed island's clock fading away or back as Settings turns it off or on (compact.js's `clockAway`).
const CLOCK_AWAY: Duration = Duration::from_millis(200);
/// A privacy dot pops in (PrivacyDots: 250 ms, ease-out-back, from 40% of its size).
const DOT_POP: Duration = Duration::from_millis(250);
const DOT_POP_FROM: f64 = 0.4;
const SONG_OUT: Duration = Duration::from_millis(160);
const SONG_IN_DELAY: Duration = Duration::from_millis(200);
const SONG_IN: Duration = Duration::from_millis(320);
const DIM: Duration = Duration::from_millis(200);

/// The closed island's own fades as what it shows changes (compact.js), only while it is on screen: else what
/// changed is just there when it shows.
struct ClosedFx {
    /// Each end's sign, and how far it has come in.
    lead: Lead,
    lead_in: Ease,
    end: End,
    end_in: Ease,
    /// Whether the song's title is in the clock's place; how much each shows; the title last shown (to fade it
    /// out).
    song: bool,
    song_alpha: Ease,
    clock_alpha: Ease,
    /// Settings' Clock in the island: off, the time and the day fade away and their room stays empty
    /// (compact.js's `clockAway`, 200 ms).
    clock_shown: Ease,
    words: Option<(String, String)>,
    /// The song shown (its title and artist), another taking its place, and how much the cover and title show.
    track: Option<(String, String)>,
    change: Option<SongChange>,
    art: Ease,
    /// The bars while a song plays, and the timer's signs while it runs: full, else dimmed.
    playing: bool,
    bars_dim: Ease,
    running: bool,
    timer_dim: Ease,
    /// The cover last drawn: the song before's, as the next comes in.
    cover: RefCell<Option<ID2D1Bitmap1>>,
}

impl ClosedFx {
    fn new(now: Instant) -> Self {
        Self {
            lead: Lead::Nothing,
            lead_in: Ease::at_rest(1.0, now),
            end: End::Nothing,
            end_in: Ease::at_rest(1.0, now),
            song: false,
            song_alpha: Ease::at_rest(0.0, now),
            clock_alpha: Ease::at_rest(1.0, now),
            clock_shown: Ease::at_rest(1.0, now),
            words: None,
            track: None,
            change: None,
            art: Ease::at_rest(1.0, now),
            playing: false,
            bars_dim: Ease::at_rest(PAUSED, now),
            running: false,
            timer_dim: Ease::at_rest(PAUSED, now),
            cover: RefCell::new(None),
        }
    }

    /// The song before, while it fades out (the next one waiting).
    fn going(&self) -> Option<&SongChange> {
        self.change.as_ref().filter(|change| !change.switched)
    }
}

/// Another song taking the place of the one on the closed island: since when, what the one before showed (its
/// title in the clock's place, its cover), and whether it is out yet (the next one in its place).
struct SongChange {
    since: Instant,
    words: Option<(String, String)>,
    cover: Option<ID2D1Bitmap1>,
    switched: bool,
}

/// What a copy of the island shows that its own pages don't know (`Island::follow`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Echo {
    news: bool,
    sharing: bool,
    quiet: bool,
}

/// Tabs switching: the page left, which way, since when.
struct Switch {
    from: Kind,
    forward: bool,
    started: Instant,
}

pub struct Island {
    pub hwnd: HWND,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    body: SpriteVisual,
    surface: CompositionDrawingSurface,
    glass: SpriteVisual,
    mask: CompositionDrawingSurface,
    /// The look and tint Settings has; `look` and `paint` are what is drawn (`settle_look`).
    wanted: (Look, u8),
    /// The light along an alert's edges (an agent's ask), over the shape: its own surface, room-sized only while
    /// it shows, so a breath is the compositor's alone; and which alert it is lit for, and whether it breathes.
    aura: SpriteVisual,
    aura_surface: CompositionDrawingSurface,
    aura_for: Option<(&'static str, String, bool)>,
    bars: Vec<SpriteVisual>,
    bar_surface: CompositionDrawingSurface,
    bars_dancing: bool,
    /// When the bars last stopped dancing: easing back to rest until 200 ms after (left to the compositor).
    bars_stopped: Option<Instant>,
    width: Spring,
    height: Spring,
    radius: Spring,
    shoulder: Spring,
    /// A pill's room above it: 3 px closed, 8 open (island.js's `_gap`, without overshoot).
    gap: Spring,
    pub state: State,
    /// What shows, a view a state (the closed island's, the open one's, an alert's, the assistant's), fading and
    /// sliding in as it takes over from the one before (island.js's `_showView`); and each view's size as last laid
    /// out, as a view is drawn at its own size, still on screen as the shape springs round it (`_placeView`).
    views: Views<State>,
    sizes: [Option<Target>; 4],
    /// The alert last drawn and its light: what the alert's view shows as it fades out, the alert gone; since when
    /// it went (its light fades over the aura's FADE_OUT).
    alert_kept: Option<Alert>,
    lit_kept: Option<Lit>,
    alert_left: Option<Instant>,
    /// Open and on its way to another width (a wider page, the lyrics): what it shows rides its edges there
    /// (expanded.js's `syncRoom`), until the springs rest.
    riding: bool,
    /// While `riding`, whether the page keeps to the island's left edge: the music page gaining or losing its
    /// lyrics, the player staying where it is. Another page stays in the middle, where it will be.
    riding_left: bool,
    /// Whether the lyrics showed when the island was last sent somewhere.
    lyrics_shown: bool,
    /// The open page's wash: its strength, eased, and its colour.
    wash: Ease,
    wash_rgb: Option<[f64; 3]>,
    /// Auto-hide drawing the closed island up into the screen's edge, and back down (island.js's `setAutoHidden`).
    lift: Lift,
    closed_fx: ClosedFx,
    /// Windows' animation effects (Settings → Accessibility → Visual effects): off, the island moves at once
    /// (GNOME's `enable-animations`).
    pub animations: bool,
    /// The display's scale (its DPI over 96), and the window's size, in pixels.
    scale: f64,
    room: (i32, i32),
    paint: Paint,
    look: Look,
    shape: Shape,
    hours: Hours,
    show_date: bool,
    now: Moment,
    texts: Texts,
    icons: Icons,
    pub music: Music,
    pub timer: TimerPage,
    pub notifications: NotificationsPage,
    pub reminders: RemindersPage,
    pub shelf: ShelfPage,
    pub calendar: CalendarPage,
    pub apps: AppsPage,
    pub devices: DevicesPage,
    pub usage: UsagePage,
    pub call: CallPage,
    /// The pages Settings leaves out (their names in `hidden-pages`).
    left_out: Vec<String>,
    /// The assistant's view, and whether the assistant is on (its ✦ in the header).
    pub voice: VoiceView,
    voice_on: bool,
    assistant_busy: bool,
    /// The page on show (or last shown) and the switch to it under way.
    page: Kind,
    switch: Option<Switch>,
    wheel_at: Option<Instant>,
    pub alerts: Alerts,
    /// The privacy dots at the closed island's right end, as Settings shows them.
    pub dots: Dots,
    /// The pointer on the island, in the window's pixels.
    pointer: Option<(f64, f64)>,
    /// What can be clicked, as last drawn; and the pointer's light on it.
    targets: RefCell<Vec<(Rect, Action)>>,
    hovers: RefCell<crate::motion::Hovers>,
    /// Where the open header's music bars go, as last drawn (their left and middle, in pixels): the closed
    /// island's own bars move there, the two never shown at once.
    header_bars_at: std::cell::Cell<Option<(f64, f64)>>,
    /// The window's shape as last given to Windows (the pointer's part of it).
    region: Vec<POINT>,
    last_frame: Option<Instant>,
    /// Something drawn moves by itself until then (an alert's level growing, the speaker's waves).
    until: Option<Instant>,
    /// Hidden while something is full screen.
    pub hidden: bool,
    /// Whether the compositor can blur what is behind the glass at all, and whether Windows does now
    /// (`backdrop_on`).
    blurs: bool,
    /// Drawn with Microsoft's software renderer (no graphics card), and, there, whether transparency is on: the
    /// glass then shows what is behind it unblurred, smoked.
    software: bool,
    see_through: bool,
    backdrop: bool,
    /// Tucked away by auto-hide (`auto-hide`): drawn as nothing, a strip along the screen's top edge left to bring
    /// it back.
    pub tucked: bool,
    /// Up in the screen's edge the same way, but waiting there over a full-screen app for the pointer
    /// (`reveal-in-fullscreen`): the island's own, never a copy's (its display may have no such app).
    pub edge: bool,
    /// The display it is on, when it follows the window in use (`island-monitor`); none: the main one.
    pub monitor: Option<windows::Win32::Graphics::Gdi::HMONITOR>,
    /// The display it is on, as last placed (the strip kept for it is at its top).
    pub display: RECT,
    /// How far below the display's top it hangs, in pixels: under what other apps keep there (`hang`).
    below: i32,
    /// When it was last drawn, for the frame log.
    last_drawn: Option<Instant>,
    /// The box the pointer is given while the shape springs (`clip`), while one is set.
    region_box: Option<(i32, i32, i32, i32)>,
    /// The island's shape as the pointer meets it (in the window's pixels), also while the window takes a box.
    shape_points: Vec<POINT>,
    /// The box the last frame drew on the island's surface and on the glass's mask (`part`); none while the whole
    /// of either is to be drawn (new, resized, on a new device).
    drawn: Option<RECT>,
    masked: Option<RECT>,
    /// The next drawing's part when only a tick's change is to be drawn (`tick`).
    tick_only: Option<RECT>,
    /// When each privacy dot came on, popping in.
    dots_since: [Option<Instant>; 2],
    /// A copy of the island on another display (All displays): what the island's pages say that the closed island
    /// shows (a notification unseen, a phone sharing), as the island has it; none for the island itself.
    echo: Option<Echo>,
    /// The song's title in the clock's place (`compact-song-title`).
    song_title: bool,
    /// The settings last moved by, and the assistant's height then (it refits as what it shows changes).
    last_settings: Settings,
    height_wanted: f64,
    views_scratch: Vec<(State, f64, f64, bool)>,
}

impl Island {
    pub fn new(
        hwnd: HWND,
        graphics: &Graphics,
        settings: &Settings,
        now: Moment,
        hours: Hours,
    ) -> Result<Self> {
        unsafe {
            // Glass shows the desktop behind the island, blurred by Windows (Windows 11's host backdrop).
            let on: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_HOSTBACKDROPBRUSH,
                (&raw const on).cast(),
                size_of::<i32>() as u32,
            );
        }
        let compositor = &graphics.compositor;
        let interop: ICompositorDesktopInterop = compositor.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, true)? };
        let root: ContainerVisual = compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        target.SetRoot(&root)?;
        let sprite = |surface: &CompositionDrawingSurface| -> Result<SpriteVisual> {
            let visual = compositor.CreateSpriteVisual()?;
            let brush = compositor.CreateSurfaceBrushWithSurface(surface)?;
            brush.SetStretch(CompositionStretch::None)?;
            visual.SetBrush(&brush)?;
            Ok(visual)
        };
        let surface = graphics.surface(1, 1)?;
        let body = sprite(&surface)?;
        let mask = graphics.surface(1, 1)?;
        let glass = compositor.CreateSpriteVisual()?;
        let mask_brush = compositor.CreateSurfaceBrushWithSurface(&mask)?;
        mask_brush.SetStretch(CompositionStretch::None)?;
        // Without Windows' blur to give (no graphics card: a virtual machine, a remote session), the glass is its
        // tinted solid.
        let software = graphics.software();
        let blurs = !software
            && match super::glass::brush(compositor, &mask_brush) {
                Ok(brush) => glass.SetBrush(&brush).is_ok(),
                Err(_) => false,
            };
        root.Children()?.InsertAtBottom(&glass)?;
        root.Children()?.InsertAtTop(&body)?;
        let aura_surface = graphics.surface(1, 1)?;
        let aura = sprite(&aura_surface)?;
        aura.SetIsVisible(false)?;
        root.Children()?.InsertAtTop(&aura)?;
        let bar_surface = graphics.surface(1, 1)?;
        let mut bars = Vec::new();
        // The closed island's (or the header's), then those beside the lyrics.
        for _ in 0..2 * BAR_REST.len() {
            let bar = compositor.CreateSpriteVisual()?;
            let brush = compositor.CreateSurfaceBrushWithSurface(&bar_surface)?;
            brush.SetStretch(CompositionStretch::Fill)?;
            bar.SetBrush(&brush)?;
            bar.SetIsVisible(false)?;
            root.Children()?.InsertAtTop(&bar)?;
            bars.push(bar);
        }
        let mut island = Self {
            hwnd,
            _target: target,
            root,
            body,
            surface,
            glass,
            mask,
            wanted: (settings.look, settings.glass_tint),
            aura,
            aura_surface,
            aura_for: None,
            bars,
            bar_surface,
            bars_dancing: false,
            bars_stopped: None,
            width: Spring::new(0.0, ISLAND),
            height: Spring::new(0.0, ISLAND),
            radius: Spring::new(0.0, GENTLE),
            shoulder: Spring::new(0.0, GENTLE),
            gap: Spring::new(0.0, GENTLE),
            state: State::Closed,
            scale: 0.0,
            room: (1, 1),
            // Settled with the first `place`.
            paint: look::paint(settings.look, settings.glass_tint),
            look: settings.look,
            shape: settings.shape,
            hours,
            show_date: settings.show_date,
            now,
            texts: Texts::new(1.0),
            icons: Icons::default(),
            music: Music::default(),
            timer: TimerPage::default(),
            notifications: NotificationsPage::default(),
            reminders: RemindersPage::default(),
            shelf: ShelfPage::default(),
            calendar: CalendarPage::default(),
            apps: AppsPage::default(),
            devices: DevicesPage::default(),
            usage: UsagePage::default(),
            call: CallPage::new(hwnd, settings.call_preview),
            left_out: settings.hidden_pages.clone(),
            voice: VoiceView::new(settings),
            voice_on: assistant_shown(settings),
            assistant_busy: false,
            page: Kind::Music,
            switch: None,
            views: Views::new(State::Closed, Instant::now()),
            sizes: [None; 4],
            alert_kept: None,
            lit_kept: None,
            alert_left: None,
            riding: false,
            riding_left: false,
            lyrics_shown: false,
            wash: Ease::at_rest(0.0, Instant::now()),
            wash_rgb: None,
            lift: Lift::down(Instant::now()),
            closed_fx: ClosedFx::new(Instant::now()),
            animations: animations_on(),
            wheel_at: None,
            alerts: Alerts::default(),
            dots: Dots::default(),
            pointer: None,
            targets: RefCell::default(),
            hovers: RefCell::default(),
            header_bars_at: std::cell::Cell::new(None),
            region: Vec::new(),
            last_frame: None,
            until: None,
            hidden: false,
            blurs,
            backdrop: blurs && backdrop_on(),
            software,
            see_through: software && backdrop_on(),
            tucked: false,
            edge: false,
            monitor: None,
            display: RECT::default(),
            below: 0,
            last_drawn: None,
            region_box: None,
            shape_points: Vec::new(),
            drawn: None,
            masked: None,
            tick_only: None,
            dots_since: [None; 2],
            echo: None,
            song_title: settings.song_title,
            last_settings: settings.clone(),
            height_wanted: 0.0,
            views_scratch: Vec::with_capacity(4),
        };
        island.place(graphics, settings)?;
        let target = island.target_for(graphics, island.state, settings);
        island.sizes[slot(island.state)] = Some(target);
        island.jump(target);
        island.draw(graphics)?;
        Ok(island)
    }

    /// The closed island's parts at this shape and size.
    fn signs(&self) -> &'static Signs {
        &SIGNS[usize::from(self.shape == Shape::Pill)]
    }

    /// On the main display's top edge, centred, at its scale; the window as big as the island ever gets.
    pub fn place(&mut self, graphics: &Graphics, settings: &Settings) -> Result<()> {
        let primary = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // The display in use, while it is still there; else the main one.
        let monitor = match self.monitor {
            Some(monitor) if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() => monitor,
            _ => {
                let _ = unsafe { GetMonitorInfoW(primary, &mut info) };
                primary
            }
        };
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
        let dpi = f64::from(dpi_x) / 96.0;
        let rect: RECT = info.rcMonitor;
        // Windows' scale for the display, and the island fitted to the display's size (`layout::fit`).
        let (width, height) = (
            f64::from(rect.right - rect.left),
            f64::from(rect.bottom - rect.top),
        );
        let scale = dpi * layout::fit(width / dpi, height / dpi);
        // Larger with Windows' Text size, as far as the display holds it (`layout::zoom`).
        let (w, h) = layout::room(settings);
        let text = super::theme::text_scale();
        let scale = scale * layout::zoom(text, width / scale, height / scale, (w, h));
        self.display = rect;
        // An even width: the island's middle on a whole pixel, and the window centred on the display exactly.
        let room = (
            2 * (w * scale / 2.0).ceil() as i32,
            (h * scale).ceil() as i32,
        );
        let x = rect.left + ((rect.right - rect.left) - room.0) / 2;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                rect.top + self.below,
                room.0,
                room.1,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
        let retype = scale != self.scale;
        // A new size of window: an alert's light is laid on afresh.
        self.aura_for = None;
        self.scale = scale;
        self.room = room;
        self.wanted = (settings.look, settings.glass_tint);
        self.settle_look();
        self.shape = settings.shape;
        self.show_date = settings.show_date;
        let clock_to = if settings.island_clock { 1.0 } else { 0.0 };
        if self.closed_fx.clock_shown.to != clock_to {
            let now = Instant::now();
            self.closed_fx.clock_shown = if self.animations {
                self.closed_fx.clock_shown.towards(
                    clock_to,
                    now,
                    Duration::ZERO,
                    CLOCK_AWAY,
                    Curve::OutQuad,
                )
            } else {
                Ease::at_rest(clock_to, now)
            };
            self.animate_until(self.closed_fx.clock_shown.end());
        }
        self.song_title = settings.song_title;
        self.left_out = settings.hidden_pages.clone();
        self.voice_on = assistant_shown(settings);
        if retype {
            self.texts = Texts::new(scale);
            self.paint_bars(graphics)?;
        }
        graphics.resize(&self.surface, room.0 as u32, room.1 as u32)?;
        self.drawn = None;
        self.size_mask(graphics)?;
        let size = Vector2 {
            x: room.0 as f32,
            y: room.1 as f32,
        };
        self.body.SetSize(size)?;
        self.glass.SetSize(size)?;
        self.glass
            .SetIsVisible(self.look.translucent() && self.backdrop)?;
        Ok(())
    }

    /// Hung under the toolbars other apps keep at the top of its display, a closed pill in their middle where it
    /// fits (`layout::below_bars`); at the top itself while something is `full` screen there, which they go under.
    /// `own`: where Isle's own strip begins there.
    pub fn hang(&mut self, full: bool, own: Option<i32>) {
        let display = self.display;
        let (below, on_bar) = if full {
            (0, false)
        } else {
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let monitor = unsafe { MonitorFromRect(&display, MONITOR_DEFAULTTONEAREST) };
            if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool()
                || info.rcMonitor != display
            {
                return;
            }
            let pill = (self.shape == Shape::Pill).then_some(self.scale);
            let below = layout::below_bars(display.top, info.rcWork.top, own, pill);
            let bar_bottom = own.unwrap_or(info.rcWork.top).min(info.rcWork.top);
            (below, display.top + below < bar_bottom)
        };
        // On another app's toolbar, itself kept on top of everything (its window raised each time another comes to
        // the front, the toolbar clicked among them): put before it again, or it would hide the pill.
        if below == self.below && !on_bar {
            return;
        }
        self.below = below;
        let x = display.left + ((display.right - display.left) - self.room.0) / 2;
        let order = if on_bar {
            SET_WINDOW_POS_FLAGS(0)
        } else {
            SWP_NOZORDER
        };
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                display.top + below,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | order,
            );
        }
    }

    /// The look that is drawn: the one Settings has, at its tint; under a contrast theme, the theme's colours.
    fn settle_look(&mut self) {
        let (wanted, tint) = self.wanted;
        // Under a contrast theme no glass: the theme's own colours (`look::contrast_paint`).
        if look::contrast().is_some() {
            self.look = Look::Black;
            self.paint = look::contrast_paint();
            return;
        }
        self.look = wanted;
        self.paint = look::paint(wanted, tint);
    }

    /// Windows' blur behind the glass came or went (transparency effects, energy saver): without it the glass is
    /// its tinted solid.
    pub fn set_backdrop(&mut self, graphics: &Graphics, on: bool) {
        let see_through = self.software && on;
        let on = on && self.blurs;
        if on == self.backdrop && see_through == self.see_through {
            return;
        }
        self.backdrop = on;
        self.see_through = see_through;
        self.restyle(graphics);
    }

    /// Drawn anew as Windows' looks now are (`look::accent`, a contrast theme on or off) and its blur.
    pub fn restyle(&mut self, graphics: &Graphics) {
        self.settle_look();
        // The music's bars are a picture of their own, drawn once: in the colours as they now are.
        let _ = self.paint_bars(graphics);
        let _ = self.size_mask(graphics);
        let _ = self
            .glass
            .SetIsVisible(self.look.translucent() && self.backdrop);
        let _ = self.draw(graphics);
    }

    /// The glass's mask as big as the window while Windows blurs behind the glass; else a pixel (it is never
    /// drawn then), so its memory isn't held for nothing.
    fn size_mask(&mut self, graphics: &Graphics) -> Result<()> {
        let (w, h) = if self.look.translucent() && self.backdrop {
            (self.room.0 as u32, self.room.1 as u32)
        } else {
            (1, 1)
        };
        self.masked = None;
        graphics.resize(&self.mask, w, h)
    }

    /// The box round the island now, in the window's whole pixels: a little wider, for its soft edge and what pops
    /// past it.
    fn around(&self, outline: &crate::shape::Outline) -> RECT {
        let margin = 8.0 * self.scale + 2.0;
        let (l, t, r, b) = outline.bounds();
        RECT {
            left: ((l - margin).floor() as i32).max(0),
            top: ((t - margin).floor() as i32).max(0),
            right: ((r + margin).ceil() as i32).min(self.room.0),
            bottom: ((b + margin).ceil() as i32).min(self.room.1),
        }
    }

    /// What a frame draws of a surface as big as the window: the box round the island now with the box the frame
    /// before drew (`before`), so what that left is cleared; all of it while `before` is forgotten.
    fn part(&self, now: RECT, before: Option<RECT>) -> RECT {
        match before {
            Some(before) => RECT {
                left: now.left.min(before.left),
                top: now.top.min(before.top),
                right: now.right.max(before.right),
                bottom: now.bottom.max(before.bottom),
            },
            None => RECT {
                left: 0,
                top: 0,
                right: self.room.0,
                bottom: self.room.1,
            },
        }
    }

    /// A bar as tall as the tallest, drawn once at this scale; the compositor scales it.
    fn paint_bars(&self, graphics: &Graphics) -> Result<()> {
        let (w, h) = (
            (BAR_WIDTH * self.scale).round().max(1.0),
            (self.signs().bars * self.scale).round().max(1.0),
        );
        graphics.resize(&self.bar_surface, w as u32, h as u32)?;
        graphics.draw(&self.bar_surface, |context| {
            let _island = paint::Island::begin();
            let _ = paint::pill(context, 0.0, 0.0, w, h, w / 2.0, WHITE);
        })?;
        for bar in &self.bars {
            bar.SetSize(Vector2 {
                x: w as f32,
                y: h as f32,
            })?;
            bar.SetCenterPoint(Vector3 {
                x: (w / 2.0) as f32,
                y: (h / 2.0) as f32,
                z: 0.0,
            })?;
        }
        Ok(())
    }

    /// Releases cached DirectWrite layouts, per-page GPU bitmaps, and unused buffers while closed and idle.
    pub fn trim_idle(&mut self) {
        self.texts.trim();
        self.shelf.trim_idle();
        self.apps.forget_device();
        self.notifications.forget_device();
        self.call.forget_device();
        self.targets.borrow_mut().shrink_to_fit();
    }

    /// The graphics device was made anew (graphics.rs's `recover`): what was kept on the old one dropped, and every
    /// surface drawn again (the compositor keeps them, emptied).
    pub fn forget_device(&mut self, graphics: &Graphics) {
        self.icons.forget();
        self.aura_for = None;
        // The pages' pictures made on the old device: made again from what they were made of.
        self.music.forget_device();
        self.notifications.forget_device();
        self.call.forget_device();
        self.apps.forget_device();
        self.shelf.forget_device();
        super::bot::forget_device();
        let _ = self.paint_bars(graphics);
        (self.drawn, self.masked) = (None, None);
        let _ = self.draw(graphics);
    }

    /// The size `state` takes, its width fitted to what it shows.
    fn target_for(&self, graphics: &Graphics, state: State, settings: &Settings) -> Target {
        let closed = self.closed_width(graphics).unwrap_or(0.0) / self.scale;
        // An alert's size, measured only for one.
        let size = (state == State::Alert)
            .then(|| {
                self.alerts
                    .shown
                    .as_ref()
                    .map(|a| self.alert_size(graphics, a))
            })
            .flatten();
        let content = match state {
            State::Closed => closed,
            State::Alert => size.map(|(w, _)| w.max(closed)).unwrap_or(closed),
            // Wider on the lyrics, and as wide as its header needs (expanded.js's `preferredWidth`).
            State::Open => self.header_fit(graphics).width,
            State::Voice => {
                let height = self
                    .voice
                    .height(graphics, self.scale, self.look.translucent());
                return layout::voice(settings, self.voice.width(), height);
            }
        };
        let mut target = layout::target(state, settings, content);
        if let (State::Alert, Some((_, height))) = (state, size) {
            // As tall as it asks (one that asks, a title on two lines), within the window, springs and all.
            let room = layout::room(settings).1 / 1.06 - 2.0;
            target.height = (target.gap.unwrap_or(0.0) + height).min(room);
        }
        target
    }

    fn jump(&mut self, target: Target) {
        self.width.reset(target.width);
        self.height.reset(target.height);
        self.radius.reset(target.radius);
        self.shoulder.reset(target.shoulder);
        self.gap.reset(target.gap.unwrap_or(0.0));
    }

    /// Moves to `state` (or to its new size, the settings or what it shows having changed), on the springs.
    pub fn go(&mut self, graphics: &Graphics, state: State, settings: &Settings) {
        if self.left_out != settings.hidden_pages {
            self.left_out = settings.hidden_pages.clone();
            // The page on show left out: the first still there.
            if !self.available().contains(&self.page) {
                self.page = self.available()[0];
                self.switch = None;
            }
        }
        self.state = state;
        self.last_settings = settings.clone();
        // Opened again, the Music page starts on its player, not "Volume and output" (`onDeactivate`).
        if state != State::Open {
            self.music.leave_audio();
        }
        if state == State::Voice {
            self.height_wanted = self
                .voice
                .height(graphics, self.scale, self.look.translucent());
        }
        if state == State::Closed {
            // Closed, the lyrics' pin is let go: it holds them open only until then (controller.js's `collapse`).
            self.music.pinned = false;
        }
        let target = self.target_for(graphics, state, settings);
        let now = Instant::now();
        // What it shows travels with the shape: out with it as it grows, in from it as it shrinks (island.js's
        // `morph`).
        let growing = target.height + target.width > self.height.target + self.width.target;
        self.sizes[slot(state)] = Some(target);
        let was_open = self.views.shown == State::Open;
        if state == State::Alert {
            self.alert_left = None;
        } else if self.views.shown == State::Alert {
            self.alert_left = Some(now);
            self.animate_until(now + crate::aura::FADE_OUT);
        }
        // Auto-hide, or waiting over a full-screen app: up into the screen's edge while closed, else down.
        let up = (self.tucked || self.edge) && state == State::Closed;
        if !self.animations {
            self.views.put(state, now);
            self.lift = Lift::put(up, now);
            self.alert_left = None;
            self.jump(target);
        } else {
            self.views.show(state, growing, now);
            if up != self.lift.up {
                self.lift = self.lift.towards(up, now);
            }
            self.animate_until(self.views.end().max(self.lift.end()));
        }
        self.riding = self.animations
            && state == State::Open
            && was_open
            && (self.riding || (target.width - self.width.target).abs() >= 0.5);
        let lyrics = state == State::Open && self.page == Kind::Music && self.music.wide();
        self.riding_left = self.page == Kind::Music && (lyrics || self.lyrics_shown);
        self.lyrics_shown = lyrics;
        self.width.set_target(target.width);
        self.height.set_target(target.height);
        self.radius.set_target(target.radius);
        self.shoulder.set_target(target.shoulder);
        self.gap.set_target(target.gap.unwrap_or(0.0));
        // Open, the bars dance in the header; closed, beside the clock.
        self.dance();
        // Without Windows' animation effects it is there at once: nothing moves to draw it, so it is drawn now (else
        // the screen kept the island as it was until something else drew it).
        if !self.animations {
            let _ = self.draw(graphics);
        }
    }

    /// Whether the open page has something moving of its own (a reminder ticked, opening or folding away): drawn
    /// each frame meanwhile, as while the island moves, its parts still there to be clicked.
    pub fn animating(&self) -> bool {
        !self.hidden
            && self.state == State::Open
            && self.switch.is_none()
            && match self.page {
                Kind::Reminders => self.reminders.animating(Instant::now()),
                _ => false,
            }
    }

    /// Whether it is still moving (its shape, its pages sliding, what the open page shows: the lyrics gliding, the
    /// Usage page's bars filling; or the Shelf's light and tiles).
    pub fn moving(&self) -> bool {
        !self.hidden
            && (self.switch.is_some()
                || self.until.is_some_and(|until| Instant::now() < until)
                || (self.shows(Kind::Music) && self.music.waving())
                || self.alert_moving()
                || self.state == State::Voice
                || ![
                    &self.width,
                    &self.height,
                    &self.radius,
                    &self.shoulder,
                    &self.gap,
                ]
                .iter()
                .all(|s| s.settled())
                || (self.state == State::Open
                    && match self.page {
                        Kind::Music => self.music.moving(Instant::now()),
                        Kind::Usage => self.usage.moving(Instant::now()),
                        Kind::Calendar => self.calendar.moving(Instant::now()),
                        _ => false,
                    })
                || self.shelf.animating())
    }

    /// The display's scale (its DPI over 96).
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The page on show (or last shown).
    /// Whether Windows gave the island its blur for Glass, and whether it blurs behind the island now (not with
    /// transparency effects off, energy saver on, or over Remote Desktop).
    pub fn blur(&self) -> (bool, bool) {
        (self.blurs, self.backdrop)
    }

    /// Whether the assistant works on a request while the island is closed: its sign at the closed island's right,
    /// and a press or a rest of the pointer there opens it, not the pages.
    pub fn assistant_busy(&self) -> bool {
        self.assistant_busy
    }

    pub fn set_assistant_busy(
        &mut self,
        graphics: &Graphics,
        busy: bool,
        settings: &Settings,
    ) -> Result<()> {
        if busy == self.assistant_busy {
            return Ok(());
        }
        let before = self.closed_shows();
        self.assistant_busy = busy;
        // Its sign beside the clock, or none: another width.
        if self.state == State::Closed && before != self.closed_shows() {
            self.go(graphics, self.state, settings);
        }
        self.draw(graphics)
    }

    /// The assistant's ✦ shown or not (see `App::assistant_usable`); whether that changed.
    pub fn set_voice_on(&mut self, on: bool) -> bool {
        let changed = self.voice_on != on;
        self.voice_on = on;
        changed
    }

    pub fn page(&self) -> Kind {
        self.page
    }

    /// Whether the open island stays open with the pointer away: on the pinned lyrics (controller.js's
    /// `_lyricsHeld`).
    pub fn held(&self) -> bool {
        self.state == State::Open
            && !self.hidden
            && self.page == Kind::Music
            && self.music.holds_open()
    }

    /// Whether the open island shows `kind`'s page, on screen.
    pub fn shows(&self, kind: Kind) -> bool {
        !self.hidden && self.state == State::Open && self.page == kind
    }

    /// Drawn each frame for `length` from now: what shows moves by itself meanwhile.
    pub fn animate_for(&mut self, length: Duration) {
        let until = Instant::now() + length;
        self.until = Some(self.until.map_or(until, |at| at.max(until)));
    }

    /// Drawn each frame until `at`, and a frame past it: what eases there ends where it goes.
    fn animate_until(&mut self, at: Instant) {
        if at <= Instant::now() {
            return;
        }
        let until = at + LAST_FRAME;
        self.until = Some(self.until.map_or(until, |was| was.max(until)));
    }

    /// Stretches sideways and springs back (`nudge` in island.js): pressed on at a limit.
    pub fn nudge(&mut self) {
        if !self.animations {
            return;
        }
        self.width.velocity += NUDGE_VELOCITY;
    }

    /// Whether what shows counts the seconds (a song's times, the timer's time): drawn again each second, or
    /// every quarter second for a song's seekbar.
    pub fn ticking(&self) -> Option<Duration> {
        // Hidden, or tucked away out of sight: nothing ticks unseen.
        if self.hidden || (self.state == State::Closed && self.lift.away(Instant::now())) {
            return None;
        }
        match self.state {
            State::Open => match self.page {
                Kind::Music if self.music.ticks() => self.music.next_tick(Instant::now()),
                Kind::Timer if self.timer.ticks() => Some(self.next_second()),
                // "resets in 12m": a minute at a time.
                Kind::Usage if self.usage.ticks() => Some(Duration::from_secs(60)),
                Kind::Call => self.call.next_tick(),
                Kind::Music | Kind::Timer => None,
                kind => self.page_ticks(kind).then_some(Duration::from_secs(1)),
            },
            State::Closed
                if (self.closed_shows().0 == Lead::Ring || self.closed_shows().1 == End::Ring)
                    && self.timer.ticks() =>
            {
                Some(RING_REFRESH)
            }
            _ => None,
        }
    }

    /// Until just after the timer's shown second changes.
    fn next_second(&self) -> Duration {
        let Some(view) = &self.timer.view else {
            return Duration::from_secs(1);
        };
        let left = crate::timer::remaining(view, now_ms());
        // Its time is rounded to the nearest second: it changes on the half second.
        let to = (left - 500).rem_euclid(1000);
        Duration::from_millis((to + 15) as u64)
    }

    /// One frame: the springs on by the time since the last, then drawn.
    pub fn frame(&mut self, graphics: &Graphics) -> Result<()> {
        let now = Instant::now();
        let dt = crate::spring::frame_step(
            self.last_frame
                .map(|last| now.duration_since(last).as_secs_f64()),
        );
        self.last_frame = Some(now);
        for spring in [
            &mut self.width,
            &mut self.height,
            &mut self.radius,
            &mut self.shoulder,
            &mut self.gap,
        ] {
            spring.step(dt);
        }
        if self
            .switch
            .as_ref()
            .is_some_and(|s| now.duration_since(s.started) >= SLIDE)
        {
            self.switch = None;
        }
        if self.state == State::Voice {
            // Its face looks at the pointer, from where the face is on the screen.
            let mut at = POINT::default();
            let pointer = unsafe {
                windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut at)
                    .ok()
                    .map(|()| {
                        let _ = windows::Win32::Graphics::Gdi::ScreenToClient(self.hwnd, &mut at);
                        (at.x, at.y)
                    })
            };
            let outline = self.view_outline(State::Voice);
            let face = (
                outline.left
                    + (crate::voice::ROW_SIDE + crate::voice::FACE_SIZE / 2.0) * self.scale,
                outline.bottom
                    - (crate::voice::ROW_BOTTOM + crate::voice::FACE_SIZE / 2.0) * self.scale,
            );
            self.voice.tick(pointer, face, self.scale);
            if !self.animations {
                self.voice.still();
            }
            self.voice.pointer_on = self.pointer.is_some();
            if self
                .voice
                .height(graphics, self.scale, self.look.translucent())
                != self.height_wanted
            {
                // What it shows grew or shrank (a new line, the field): the shape follows.
                self.height_wanted =
                    self.voice
                        .height(graphics, self.scale, self.look.translucent());
                let target = self.target_for(graphics, State::Voice, &self.last_settings);
                self.sizes[slot(State::Voice)] = Some(target);
                self.width.set_target(target.width);
                self.height.set_target(target.height);
            }
        }
        // The springs' clock runs only while they move (spring.js's SpringDriver): other motion keeps frames coming
        // after they rest, and the next spring must start from a frame's length, not from the last of those.
        let resting = [
            &self.width,
            &self.height,
            &self.radius,
            &self.shoulder,
            &self.gap,
        ]
        .iter()
        .all(|s| s.settled());
        if resting || !self.moving() {
            self.last_frame = None;
        }
        if resting {
            self.riding = false;
        }
        self.draw(graphics)
    }

    /// What keeps the frames coming, for the frame log (`ISLE_FRAMES`): the first of `moving`'s reasons, or
    /// `animating`'s.
    fn why_moving(&self) -> &'static str {
        let now = Instant::now();
        if self.hidden {
            "hidden"
        } else if self.switch.is_some() {
            "switch"
        } else if self.until.is_some_and(|until| now < until) {
            "until"
        } else if self.shows(Kind::Music) && self.music.waving() {
            "wave"
        } else if self.alert_moving() {
            "alert"
        } else if self.state == State::Voice {
            "voice"
        } else if !self.width.settled() {
            "width"
        } else if !self.height.settled() {
            "height"
        } else if !self.radius.settled() {
            "radius"
        } else if !self.shoulder.settled() {
            "shoulder"
        } else if !self.gap.settled() {
            "gap"
        } else if self.state == State::Open && self.page == Kind::Music && self.music.moving(now) {
            "music"
        } else if self.state == State::Open && self.page == Kind::Usage && self.usage.moving(now) {
            "usage"
        } else if self.state == State::Open
            && self.page == Kind::Calendar
            && self.calendar.moving(now)
        {
            "calendar"
        } else if self.shelf.animating() {
            "shelf"
        } else if self.animating() {
            "page"
        } else {
            "rest"
        }
    }

    /// The time changed (a new minute), or how it is written.
    pub fn set_time(
        &mut self,
        graphics: &Graphics,
        now: Moment,
        hours: Hours,
        settings: &Settings,
    ) -> Result<()> {
        if now == self.now && hours == self.hours {
            return Ok(());
        }
        self.now = now;
        self.hours = hours;
        // "9:59" to "10:00" widens the closed island.
        self.go(graphics, self.state, settings);
        self.draw(graphics)
    }

    /// What plays changed: a song, none, playing or paused, its place.
    pub fn set_playing(
        &mut self,
        graphics: &Graphics,
        playing: Option<crate::media::Playing>,
        settings: &Settings,
    ) -> Result<()> {
        if playing == self.music.playing {
            return Ok(());
        }
        let before = self.closed_shows();
        self.music.playing = playing;
        if before != self.closed_shows() || self.state == State::Open {
            // The cover and the bars beside the clock, or none: another width; open, the header's bars.
            self.go(graphics, self.state, settings);
        }
        self.dance();
        self.draw(graphics)
    }

    /// A copy of the island on another display (Settings → Display → All displays, mirror.js) made to show what
    /// `island` shows closed, or its alert (a copy never opens: pointing at it brings the island there). At its
    /// own display's scale; drawn again only when something it shows changed.
    pub fn follow(&mut self, graphics: &Graphics, island: &Island, settings: &Settings) {
        let mut changed = false;
        let echo = Echo {
            news: island.notifications.news(),
            sharing: island.shelf.sharing(),
            quiet: island.quiet(),
        };
        if self.echo != Some(echo) {
            self.echo = Some(echo);
            changed = true;
        }
        if (self.now, self.hours) != (island.now, island.hours) {
            (self.now, self.hours) = (island.now, island.hours);
            changed = true;
        }
        if self.music.playing != island.music.playing {
            let _ = self.set_playing(graphics, island.music.playing.clone(), settings);
        }
        if (&self.timer.view, &self.timer.config) != (&island.timer.view, &island.timer.config) {
            self.timer.view = island.timer.view.clone();
            self.timer.config = island.timer.config.clone();
            changed = true;
        }
        if self.call.view != island.call.view {
            self.call.view = island.call.view.clone();
            changed = true;
        }
        if self.dots != island.dots {
            self.dots = island.dots;
            changed = true;
        }
        if self.left_out != island.left_out {
            self.left_out = island.left_out.clone();
            changed = true;
        }
        if self.tucked != island.tucked {
            self.tucked = island.tucked;
            changed = true;
        }
        // Closed, but for an alert as the island shows one.
        let wanted = if island.state == State::Alert {
            State::Alert
        } else {
            State::Closed
        };
        if wanted == State::Alert && self.alerts.shown != island.alerts.shown {
            self.alerts.shown = island.alerts.shown.clone();
            changed = true;
        }
        if changed || wanted != self.state {
            self.go(graphics, wanted, settings);
            let _ = self.draw(graphics);
        }
    }

    /// The timer changed: started, paused, reset, a phase over, a length set.
    pub fn set_timer(
        &mut self,
        graphics: &Graphics,
        view: isle_core::pomodoro::PomodoroView,
        config: isle_core::pomodoro::PomodoroConfig,
        settings: &Settings,
    ) -> Result<()> {
        let before = self.closed_shows();
        let ring = self.header_ring();
        self.timer.set(view, config);
        if before != self.closed_shows()
            || (self.state == State::Open && ring != self.header_ring())
        {
            // Open, the header's ring comes or goes: another width.
            self.go(graphics, self.state, settings);
        }
        self.dance();
        self.draw(graphics)
    }

    /// The privacy dots changed, or Settings turned them on or off: the closed island fits them.
    pub fn set_dots(&mut self, graphics: &Graphics, dots: Dots, settings: &Settings) -> Result<()> {
        if dots == self.dots {
            return Ok(());
        }
        // A dot coming on pops in (widgets.js's PrivacyDots: from 40%, 250 ms, ease-out-back).
        let now = Instant::now();
        for ((on, was), since) in dots
            .each()
            .into_iter()
            .zip(self.dots.each())
            .zip(self.dots_since.iter_mut())
        {
            if on && !was && self.animations {
                *since = Some(now);
            } else if !on {
                *since = None;
            }
        }
        self.animate_until(now + DOT_POP);
        self.dots = dots;
        self.go(graphics, self.state, settings);
        self.draw(graphics)
    }

    /// The page on show, while the island is open.
    pub fn showing(&self) -> Option<Kind> {
        (self.state == State::Open && !self.hidden).then_some(self.page)
    }

    /// The call changed: begun, ended, muted, its name or window. Its tab comes or goes (a page left without one slides
    /// to the music's), and the closed island takes its signs.
    pub fn set_call(
        &mut self,
        graphics: &Graphics,
        call: Option<super::call::Now>,
        settings: &Settings,
    ) {
        if call == self.call.view {
            return;
        }
        let before = self.closed_shows();
        self.call.view = call;
        if !self.available().contains(&self.page) {
            // The Music page's, or the first still there when it is left out.
            let pages = self.available();
            let next = if pages.contains(&Kind::Music) {
                Kind::Music
            } else {
                pages[0]
            };
            self.show_page(next);
        }
        if before != self.closed_shows() {
            self.go(graphics, self.state, settings);
        }
        self.dance();
        let _ = self.draw(graphics);
    }

    /// Shows `alert` (or keeps it waiting its turn); whether it shows now.
    pub fn alert(&mut self, graphics: &Graphics, alert: Alert, settings: &Settings) -> bool {
        // Open, the assistant open, or hidden: it waits until the island closes or comes back (a passing one, the
        // volume say, is stale by then and goes), as controller.js's `_post` queues it.
        if self.state == State::Open || self.state == State::Voice || self.hidden {
            if !alert.passing() {
                self.alerts.wait(alert);
            }
            return false;
        }
        let now = self.alerts.post(alert);
        if now {
            self.go(graphics, State::Alert, settings);
        }
        now
    }

    /// The alert on show is done: the next, or closed.
    pub fn alert_done(&mut self, graphics: &Graphics, settings: &Settings) -> Option<u32> {
        if self.state != State::Alert {
            self.alerts.clear();
            return None;
        }
        match self.alerts.next().map(|a| a.millis) {
            Some(millis) => {
                self.go(graphics, State::Alert, settings);
                Some(millis)
            }
            None => {
                self.go(graphics, State::Closed, settings);
                None
            }
        }
    }

    /// Opens on `kind`'s page; sliding to it if the island is open already.
    pub fn show_page(&mut self, kind: Kind) {
        if kind != Kind::Music {
            self.music.leave_audio();
        }
        if kind == self.page {
            return;
        }
        // Which way it slides: by where the tabs are, in the order Settings gives them.
        let tabs = self.available();
        let order = |k: Kind| tabs.iter().position(|&p| p == k).unwrap_or(0);
        if self.state == State::Open && !self.hidden && self.animations {
            self.switch = Some(Switch {
                from: self.page,
                forward: order(kind) > order(self.page),
                started: Instant::now(),
            });
        }
        self.page = kind;
    }

    /// The wheel over the open island's header turns the pages, one a notch; over the page, the page's own (the
    /// lyrics scroll, the Usage page moves between plans).
    pub fn wheel(&mut self, delta: i32, x: i32, y: i32) -> bool {
        if self.state == State::Voice {
            // Up brings the conversation, down over the row puts it away; open, it scrolls.
            let outline = self.outline();
            let row = f64::from(y) > outline.bottom - crate::voice::MIN_HEIGHT * self.scale;
            let _ = x;
            return self.voice.wheel(delta, row, self.scale);
        }
        if self.state != State::Open {
            return false;
        }
        if !self.over_header(f64::from(x), f64::from(y)) {
            return self.page_wheel(delta, f64::from(x), f64::from(y));
        }
        let now = Instant::now();
        if self
            .wheel_at
            .is_some_and(|at| now.duration_since(at) < WHEEL_REPEAT)
        {
            return true;
        }
        let pages = self.available();
        let at = pages.iter().position(|&p| p == self.page).unwrap_or(0) as i32;
        let next = (at + if delta < 0 { 1 } else { -1 }).clamp(0, pages.len() as i32 - 1) as usize;
        if pages[next] != self.page {
            self.wheel_at = Some(now);
            self.show_page(pages[next]);
        }
        true
    }

    /// The wheel over the page settled on screen: whether a list on it scrolled (drawn again by the caller).
    fn page_wheel(&mut self, delta: i32, x: f64, y: f64) -> bool {
        match self.page {
            Kind::Calendar if self.switch.is_none() => self.calendar.wheel(delta, x, y),
            Kind::Reminders if self.switch.is_none() => self.reminders.wheel(delta, x, y),
            Kind::Apps if self.switch.is_none() => self.apps.scroll(delta),
            Kind::Devices if self.switch.is_none() => self.devices.scroll(delta),
            Kind::Music | Kind::Usage if self.switch.is_none() => {
                let now = Instant::now();
                // What they move glides there on the frame loop.
                if self.page == Kind::Music {
                    self.music.wheel(delta, now)
                } else {
                    self.usage.wheel(delta, now)
                }
            }
            Kind::Notifications if self.switch.is_none() => {
                self.notifications.wheel(delta, self.scale)
            }
            _ => false,
        }
    }

    fn over_header(&self, x: f64, y: f64) -> bool {
        let outline = self.outline();
        let top = self.header_top();
        x >= outline.left && x <= outline.right && y >= top && y <= top + HEADER * self.scale
    }

    /// The tab under the window's point (`x`, `y`), as last drawn.
    pub fn tab_under(&self, x: i32, y: i32) -> Option<Kind> {
        let (x, y) = (f64::from(x), f64::from(y));
        self.targets
            .borrow()
            .iter()
            .find_map(|(rect, action)| match action {
                Action::Tab(kind) if rect.contains(x, y) => Some(*kind),
                _ => None,
            })
    }

    /// The island's span across the screen, in screen pixels (for what reaches the top over it).
    pub fn span(&self) -> (i32, i32) {
        let mut rect = RECT::default();
        let _ =
            unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(self.hwnd, &mut rect) };
        let outline = self.outline();
        (
            rect.left + outline.left.round() as i32,
            rect.left + outline.right.round() as i32,
        )
    }

    /// The pointer moved on the island (or left it): what it lights may change. Whether to draw again.
    pub fn point(&mut self, at: Option<(i32, i32)>) -> bool {
        let at = at.map(|(x, y)| (f64::from(x), f64::from(y)));
        let lit = |pointer: Option<(f64, f64)>| {
            pointer.and_then(|(x, y)| {
                self.targets
                    .borrow()
                    .iter()
                    .position(|(rect, _)| rect.contains(x, y))
            })
        };
        let changed = lit(self.pointer) != lit(at);
        self.pointer = at;
        // A page whose rows show more under the pointer (a reminder's ×).
        let row = self.state == State::Open
            && self.page == Kind::Reminders
            && self.reminders.hover_moved(at);
        (changed || row) && self.state != State::Closed
    }

    /// What a click at the window's point (`x`, `y`, pixels) lands on.
    /// The target under (`x`, `y`): where it is and what it does (a press notes it; its release must be on it).
    pub fn target_at(&self, x: i32, y: i32) -> Option<(Rect, Action)> {
        let (fx, fy) = (f64::from(x), f64::from(y));
        let rect = self
            .targets
            .borrow()
            .iter()
            .rev()
            .find(|(rect, _)| rect.contains(fx, fy))
            .map(|(rect, _)| *rect)?;
        Some((rect, self.hit(x, y)?))
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Action> {
        let (x, y) = (f64::from(x), f64::from(y));
        let targets = self.targets.borrow();
        // The last drawn is on top (a button over its row).
        let (_, action) = targets.iter().rev().find(|(rect, _)| rect.contains(x, y))?;
        Some(match action {
            Action::Seek(_) => Action::Seek(self.music.seek_at(x)),
            Action::Music(music::Ask::Level(_)) => {
                Action::Music(music::Ask::Level(self.music.level_at(x)))
            }
            other => other.clone(),
        })
    }

    /// The bars dance while a song plays, by the compositor's own animation; at rest in their "|ılı" otherwise.
    fn dance(&mut self) {
        let dancing = self.music.playing.as_ref().is_some_and(|p| p.playing)
            && (self.closed_shows().1 == End::Bars
                || (self.state == State::Open && self.header_music()))
            && !self.hidden;
        if dancing == self.bars_dancing {
            return;
        }
        self.bars_dancing = dancing;
        self.bars_stopped = (!dancing).then(Instant::now);
        let scale = HSTRING::from("Scale");
        for (at, bar) in self.bars.iter().enumerate() {
            let index = at % BAR_REST.len();
            let _ = bar.StopAnimation(&scale);
            let animation = if dancing {
                self.bar_animation(index)
            } else {
                // Back to rest, eased over 200 ms (as `playing = false` eases them).
                self.bar_rest(index)
            };
            match animation {
                Ok(animation) if self.animations => {
                    let _ = bar.StartAnimation(&scale, &animation);
                }
                _ => {
                    let _ = bar.SetScale(Vector3 {
                        x: 1.0,
                        y: BAR_REST[index],
                        z: 1.0,
                    });
                }
            }
        }
    }

    /// A bar's dance, as the GNOME bars bounce (widgets.js's `_bounce`): to a height between a quarter of the
    /// tallest and all of it, over 180 to 400 ms, eased in and out (sine), then to another, and so on. The
    /// compositor plays it, a long uneven run of bounces looping, so Isle draws nothing for it.
    fn bar_animation(
        &self,
        index: usize,
    ) -> Result<windows::UI::Composition::Vector3KeyFrameAnimation> {
        let compositor = self.root.Compositor()?;
        let animation = compositor.CreateVector3KeyFrameAnimation()?;
        let sine = compositor.CreateCubicBezierEasingFunction(
            Vector2 { x: 0.37, y: 0.0 },
            Vector2 { x: 0.63, y: 1.0 },
        )?;
        // Each bar its own bounces, the same each time Isle starts (a small generator, seeded by the bar).
        let mut seed = 0x9e37_79b9_u32.wrapping_mul(index as u32 + 1);
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f64::from(seed) / f64::from(u32::MAX)
        };
        let bounces: Vec<(f32, f64)> = (0..BOUNCES)
            .map(|_| ((0.25 + random() * 0.75) as f32, 180.0 + random() * 220.0))
            .collect();
        let total: f64 = bounces.iter().map(|(_, ms)| ms).sum();
        let rest = BAR_REST[index];
        let frame = |y: f32| Vector3 { x: 1.0, y, z: 1.0 };
        animation.InsertKeyFrame(0.0, frame(rest))?;
        let mut at = 0.0;
        for (i, (height, ms)) in bounces.iter().enumerate() {
            at += ms;
            // The last comes back to where the first started, so the run loops without a jump.
            let height = if i + 1 == bounces.len() {
                rest
            } else {
                *height
            };
            animation.InsertKeyFrameWithEasingFunction(
                (at / total) as f32,
                frame(height),
                &sine,
            )?;
        }
        animation.SetDuration(windows::Foundation::TimeSpan {
            duration: (total * 10_000.0) as i64,
        })?;
        animation.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        Ok(animation)
    }

    /// A bar back to its rest from wherever it is, over 200 ms (eased out).
    fn bar_rest(&self, index: usize) -> Result<windows::UI::Composition::Vector3KeyFrameAnimation> {
        let compositor = self.root.Compositor()?;
        let animation = compositor.CreateVector3KeyFrameAnimation()?;
        let out = compositor.CreateCubicBezierEasingFunction(
            Vector2 { x: 0.5, y: 1.0 },
            Vector2 { x: 0.89, y: 1.0 },
        )?;
        animation.InsertExpressionKeyFrame(0.0, &HSTRING::from("this.StartingValue"))?;
        animation.InsertKeyFrameWithEasingFunction(
            1.0,
            Vector3 {
                x: 1.0,
                y: BAR_REST[index],
                z: 1.0,
            },
            &out,
        )?;
        animation.SetDuration(windows::Foundation::TimeSpan {
            duration: 200 * 10_000,
        })?;
        Ok(animation)
    }

    /// The outline as it is now, in window pixels.
    /// Whether a point in the window's pixels is on the island's shape as drawn now (not the box the window may take
    /// while it springs).
    pub fn contains(&self, x: i32, y: i32) -> bool {
        if self.shape_points.len() < 3 {
            return false;
        }
        unsafe {
            let region = CreatePolygonRgn(&self.shape_points, WINDING);
            let inside = PtInRegion(region, x, y).as_bool();
            let _ = windows::Win32::Graphics::Gdi::DeleteObject(region.into());
            inside
        }
    }

    /// The box round the island's shape as drawn now (left, top, right, bottom), in the window's pixels.
    pub fn shape_box(&self) -> Option<RECT> {
        let first = self.shape_points.first()?;
        Some(self.shape_points.iter().fold(
            RECT {
                left: first.x,
                top: first.y,
                right: first.x,
                bottom: first.y,
            },
            |r, p| RECT {
                left: r.left.min(p.x),
                top: r.top.min(p.y),
                right: r.right.max(p.x),
                bottom: r.bottom.max(p.y),
            },
        ))
    }

    /// Where the shape is going: its outline at its springs' targets.
    fn target_outline(&self) -> crate::shape::Outline {
        let gap = (self.shape == Shape::Pill).then_some(self.gap.target.max(0.0));
        layout::outline(
            self.width.target.max(0.0),
            self.height.target.max(0.0),
            self.radius.target.max(0.0),
            if gap.is_some() {
                0.0
            } else {
                self.shoulder.target.max(0.0)
            },
            gap,
            f64::from(self.room.0),
            self.scale,
        )
    }

    fn outline(&self) -> crate::shape::Outline {
        let gap = (self.shape == Shape::Pill).then_some(self.gap.value.max(0.0));
        layout::outline(
            self.width.value.max(0.0),
            self.height.value.max(0.0),
            self.radius.value.max(0.0),
            if gap.is_some() {
                0.0
            } else {
                self.shoulder.value.max(0.0)
            },
            gap,
            f64::from(self.room.0),
            self.scale,
        )
    }

    /// The open page's area: under the header, 20 px in from the sides and the bottom.
    fn page_area(&self, outline: &crate::shape::Outline) -> Rect {
        let top = self.header_top() + HEADER * self.scale;
        let inset = PAGE_INSET * self.scale;
        Rect::new(
            outline.left + inset,
            top,
            (outline.right - outline.left - 2.0 * inset).max(0.0),
            (outline.bottom - inset - top).max(0.0),
        )
    }

    /// Draws the island as it is now, and gives the pointer only its shape; each drawing told to the frame log
    /// (`ISLE_FRAMES`) with the time since the one before and why ("rest": once, for a change or a tick).
    pub fn draw(&mut self, graphics: &Graphics) -> Result<()> {
        let start = Instant::now();
        let since = self
            .last_drawn
            .replace(start)
            .map_or(0.0, |last| start.duration_since(last).as_secs_f64());
        let drawn = self.draw_now(graphics);
        frames::note(since, start.elapsed(), || {
            format!(
                "{} {:?} {:.0}x{:.0}",
                self.why_moving(),
                self.state,
                self.width.value * self.scale,
                self.height.value * self.scale
            )
        });
        drawn
    }

    /// A tick of what counts the seconds (TICK_TIMER), at rest: on the Music page's player only the seekbar and its
    /// times change, so only their strip is drawn again, the rest of the island left as the last drawing made it
    /// (four drawings a second of the whole open island cost the graphics card, or the processor without one, far
    /// more than the strip); anything else is drawn whole.
    pub fn tick(&mut self, graphics: &Graphics) -> Result<()> {
        let player = !self.hidden
            && self.state == State::Open
            && self.page == Kind::Music
            && self.switch.is_none()
            && !self.music.wide()
            && crate::header::tick_draws_strip_only(self.header_ring() && self.timer.ticks());
        self.tick_only = player
            .then(|| self.music.progress_strip())
            .flatten()
            .map(|strip| RECT {
                left: (strip.x.floor() as i32).max(0),
                top: (strip.y.floor() as i32).max(0),
                right: (strip.right().ceil() as i32).min(self.room.0),
                bottom: (strip.bottom().ceil() as i32).min(self.room.1),
            })
            .filter(|strip| strip.right > strip.left && strip.bottom > strip.top);
        self.draw(graphics)
    }

    fn draw_now(&mut self, graphics: &Graphics) -> Result<()> {
        let now = Instant::now();
        self.views.prune(now);
        self.sync_closed(graphics, now);
        let outline = self.outline();
        let paint = self.paint;
        let glass = self.look.translucent();
        let backdrop = self.backdrop;
        let see_through = self.see_through;
        let pill_on_black = !glass && self.shape == Shape::Pill;
        let scale = self.scale;
        let (_, _, _, bottom) = outline.bounds();
        let closed_height = self.closed_height();
        let mut views = std::mem::take(&mut self.views_scratch);
        self.views.each_into(now, &mut views);
        views.retain(|&(_, alpha, _, current)| current || alpha > 0.0);
        for (_, _, y, _) in &mut views {
            *y = (*y * scale).round();
        }
        let open_shown = self.views.alpha_of(State::Open, now);
        // The alert on show, kept: its view still shows it fading out once it is gone.
        if self.views.shown == State::Alert
            && let Some(shown) = &self.alerts.shown
            && self.alert_kept.as_ref() != Some(shown)
        {
            self.alert_kept = Some(shown.clone());
        }
        let wash = self.sync_wash(now);
        // What is on show can be clicked as soon as it shows (what is clicked is where it was drawn this frame),
        // but not while pages slide.
        let settled = self.switch.is_none();
        let now_ms = now_ms();
        let (lead, end) = self.closed_shows();
        self.targets.borrow_mut().clear();
        self.hovers.borrow_mut().begin(now);
        self.header_bars_at.set(None);
        self.music.side_bars_at.set(None);
        let mut holes = None;
        let mut closed_at = None;
        let around = self.around(&outline);
        let strip = self.tick_only.take().filter(|_| self.drawn == Some(around));
        let part = strip.unwrap_or_else(|| self.part(around, self.drawn));
        let island = paint::Island::begin();
        let result = graphics.draw_part(&self.surface, Some(part), |context| {
            let Some(shape) = paint::geometry(context, &outline)
                .ok()
                .and_then(|g| g.cast().ok())
            else {
                return;
            };
            match paint.glass {
                Some(tone) if backdrop => {
                    // What shows through, toned down as GNOME's glass tones it: its light to lo + span of what it
                    // was.
                    let _ = paint::fill(context, &shape, color(0.0, 0.0, 0.0, 1.0 - tone.span));
                    let _ = paint::fill(context, &shape, color(1.0, 1.0, 1.0, tone.lo));
                    let [r, g, b, a] = paint.fill;
                    let _ = paint::fill(context, &shape, color(r, g, b, a));
                }
                Some(_) if see_through => {
                    // No graphics card, so no blur, but transparency on: smoked glass, what is behind it showing
                    // through dimmed.
                    let [r, g, b] = paint.solid;
                    let _ = paint::fill(context, &shape, color(r, g, b, paint.haze));
                }
                Some(_) => {
                    // Transparency effects off, or energy saver: the glass as its tinted solid, as dark as it
                    // looks, as Windows' own glass goes solid then.
                    let [r, g, b] = paint.solid;
                    let _ = paint::fill(context, &shape, color(r, g, b, 1.0));
                }
                None => {
                    let [r, g, b, a] = paint.fill;
                    let _ = paint::fill(context, &shape, color(r, g, b, a));
                }
            }
            // Behind the lyrics, washed in the cover's colour.
            if let Some((tint, strength)) = wash {
                let top = outline.pill.map(|(gap, _)| gap).unwrap_or(0.0);
                let _ = music::wash(context, &shape, tint, (top, bottom), strength);
            }
            if let Some(edge) = paint.edge.or(pill_on_black.then_some(PILL_EDGE)) {
                let top = outline.pill.map(|(gap, _)| gap).unwrap_or(0.0);
                let skip = if outline.pill.is_some() { 0.0 } else { scale };
                let rim = paint::Rim {
                    rgb: edge.color,
                    top: edge.top,
                    bottom: edge.bottom,
                    from: top,
                    to: bottom,
                    skip,
                };
                let _ = paint::rim(context, &shape, &rim, scale);
            }
            let cx = |alpha: f64, live: bool, shift: f64| Cx {
                context,
                graphics,
                icons: &self.icons,
                texts: &self.texts,
                scale,
                glass,
                alpha,
                pointer: self.pointer,
                now,
                targets: &self.targets,
                live,
                shift,
                hovers: &self.hovers,
            };
            paint::within(context, &shape, 1.0, || {
                // The Shelf's light while a file comes in: over the shape, under the page (island.js's `_glow`).
                if open_shown > 0.0 {
                    let top = outline.pill.map(|(gap, _)| gap).unwrap_or(0.0);
                    self.shelf.draw_light(
                        context,
                        (
                            outline.left,
                            outline.right,
                            top,
                            outline.radius,
                            outline.bottom,
                        ),
                        scale,
                        glass,
                        open_shown,
                    );
                }
                for &(view, alpha, shift, current) in &views {
                    let at = self.view_outline(view);
                    let live = current && settled;
                    if view == State::Voice {
                        self.voice.draw_light(&cx(alpha, live, 0.0), &outline);
                    }
                    translated(context, 0.0, shift, || match view {
                        State::Closed => {
                            self.draw_closed(
                                &cx(alpha, false, shift),
                                &at,
                                closed_height * scale,
                                (lead, end),
                                now_ms,
                            );
                            closed_at = Some((at, alpha, shift));
                        }
                        State::Voice => {
                            let inset = at.pill.map_or(layout::VOICE_TOP * scale, |(gap, _)| gap);
                            self.voice.draw(&cx(alpha, live, shift), &at, inset);
                        }
                        State::Alert => {
                            let alert = if current {
                                self.alerts.shown.as_ref()
                            } else {
                                self.alert_kept.as_ref()
                            };
                            if let Some(shown) = alert {
                                let top = at.pill.map(|(gap, _)| gap).unwrap_or(0.0);
                                let body = Rect::new(
                                    at.left,
                                    top,
                                    at.right - at.left,
                                    (at.bottom - top).max(0.0),
                                );
                                let cover = match &shown.lead {
                                    alert::Lead::App(app) => self.notifications.logo(context, app),
                                    _ => self.music.cover(context),
                                };
                                let drawn = alert::draw(
                                    &cx(alpha, live, shift),
                                    shown,
                                    body,
                                    cover.as_ref(),
                                );
                                if current {
                                    holes = Some(drawn);
                                }
                            }
                        }
                        State::Open => {
                            // On its way to another width the header's sides stay at the island's, so what is in
                            // it moves as the edges do. The music page with its lyrics coming or going keeps its
                            // left side at the island's, as wide as it will be; another stays where it will be.
                            let (header, area) = if self.riding {
                                let header = crate::shape::Outline {
                                    left: outline.left,
                                    right: outline.right,
                                    ..at
                                };
                                let page = if self.riding_left {
                                    crate::shape::Outline {
                                        left: outline.left,
                                        right: outline.left + (at.right - at.left),
                                        ..at
                                    }
                                } else {
                                    at
                                };
                                (header, self.page_area(&page))
                            } else {
                                (at, self.page_area(&at))
                            };
                            self.draw_header(&cx(alpha, live, shift), &header);
                            match &self.switch {
                                Some(switch) => {
                                    let t = ease_out(
                                        now.duration_since(switch.started).as_secs_f64()
                                            / SLIDE.as_secs_f64(),
                                    );
                                    let way = if switch.forward { 1.0 } else { -1.0 };
                                    let distance = SLIDE_DISTANCE * scale;
                                    translated(context, -way * distance * t, 0.0, || {
                                        self.draw_page(
                                            &cx(alpha * (1.0 - t), false, shift),
                                            switch.from,
                                            area,
                                            now_ms,
                                        );
                                    });
                                    translated(context, way * distance * (1.0 - t), 0.0, || {
                                        self.draw_page(
                                            &cx(alpha * t, false, shift),
                                            self.page,
                                            area,
                                            now_ms,
                                        );
                                    });
                                }
                                None => {
                                    self.draw_page(&cx(alpha, live, shift), self.page, area, now_ms)
                                }
                            }
                        }
                    });
                }
            });
        });
        drop(island);
        self.views_scratch = views;
        // The call's live window only while its page was drawn settled, this frame.
        self.call.settle();
        result?;
        self.drawn = Some(around);
        // The pointer's light still easing on something: drawn on until it settles.
        let lights = self.hovers.borrow().end(now);
        if let Some(end) = lights {
            self.animate_until(end);
        }
        // The shape as it was: the glass's mask too (a tick's strip changes nothing of it).
        if glass && backdrop && !(strip.is_some() && self.masked == Some(around)) {
            let part = self.part(around, self.masked);
            graphics.draw_part(&self.mask, Some(part), |context| {
                if let Some(shape) = paint::geometry(context, &outline)
                    .ok()
                    .and_then(|g| g.cast().ok())
                {
                    let _ = paint::fill(context, &shape, WHITE);
                }
            })?;
            self.masked = Some(around);
        }
        let away = self.state == State::Closed && self.lift.away(now);
        self.place_bars(closed_at, closed_height * scale, open_shown, away)?;
        let lit = self.lit(holes, now);
        self.light(graphics, &outline, lit);
        self.clip(&outline);
        // Auto-hide: drawn up into the screen's edge by as much of its height (whole pixels), faded.
        let (lift, opacity) = self.lift.at(now);
        let _ = self.root.SetOffset(Vector3 {
            x: 0.0,
            y: -(lift * bottom.ceil()).round() as f32,
            z: 0.0,
        });
        let _ = self.root.SetOpacity(opacity as f32);
        Ok(())
    }

    /// Where `view` is laid out: at its own size, centred, as last sized (island.js's `_placeView`); the shape's
    /// own if it never was.
    fn view_outline(&self, view: State) -> crate::shape::Outline {
        let Some(target) = self.sizes[slot(view)] else {
            return self.outline();
        };
        let gap = (self.shape == Shape::Pill).then(|| target.gap.unwrap_or(PILL_GAP));
        layout::outline(
            target.width,
            target.height,
            target.radius,
            if gap.is_some() { 0.0 } else { target.shoulder },
            gap,
            f64::from(self.room.0),
            self.scale,
        )
    }

    /// The open music page's wash in its cover's colour (the lyrics shown), eased in and out as it comes and goes
    /// (island.js's `setTint`): its colour and strength now, if any.
    fn sync_wash(&mut self, now: Instant) -> Option<([f64; 3], f64)> {
        let tint = (self.views.shown == State::Open && self.page == Kind::Music)
            .then(|| self.music.tint())
            .flatten();
        if tint.is_some() {
            self.wash_rgb = tint;
        }
        let to = if tint.is_some() { 1.0 } else { 0.0 };
        if self.wash.to != to {
            self.wash = Ease {
                from: self.wash.value(now),
                to,
                since: now,
                delay: Duration::ZERO,
                length: WASH_FADE,
                curve: Curve::OutQuad,
            };
            self.animate_until(self.wash.end());
        }
        let strength = self.wash.value(now);
        self.wash_rgb
            .filter(|_| strength > 0.0)
            .map(|rgb| (rgb, strength))
    }

    /// The alert's light as it shows now and how strong: the alert on show's, at full (it comes in by itself);
    /// once it is gone, the one it had, fading out (TINT_FADE's 'aura').
    fn lit(&mut self, holes: Option<decision::Holes>, now: Instant) -> Option<(Lit, f64)> {
        if self.views.shown == State::Alert {
            let glass = self.look.translucent();
            let lit = holes.and_then(|holes| {
                let alert = self.alerts.shown.as_ref()?;
                let (colors, waits, since) = decision::light(alert, glass)?;
                Some((alert.key, alert.id.clone(), colors, waits, since, holes))
            });
            self.lit_kept = lit.clone();
            return lit.map(|lit| (lit, 1.0));
        }
        let gone = now.saturating_duration_since(self.alert_left?);
        let out = crate::aura::FADE_OUT;
        if gone >= out {
            self.lit_kept = None;
            return None;
        }
        let shown = 1.0 - Curve::OutQuad.at(gone.as_secs_f64() / out.as_secs_f64());
        self.lit_kept.clone().map(|lit| (lit, shown))
    }

    /// The light along the alert's edges, when it has one (an agent's ask, or done): drawn over the shape, round
    /// its buttons; one waiting on an answer breathes a few times, by the compositor alone (island.js's
    /// `breathing`); else none, and its surface back to a pixel.
    fn light(
        &mut self,
        graphics: &Graphics,
        outline: &crate::shape::Outline,
        lit: Option<(Lit, f64)>,
    ) {
        let glass = self.look.translucent();
        let Some(((key, id, colors, waits, since, holes), shown)) =
            lit.filter(|(_, shown)| *shown > 0.0)
        else {
            if self.aura_for.take().is_some() {
                let _ = self.aura.StopAnimation(&HSTRING::from("Opacity"));
                let _ = self.aura.SetIsVisible(false);
                let _ = graphics.resize(&self.aura_surface, 1, 1);
            }
            return;
        };
        let since = since.map(|at| at.elapsed()).unwrap_or_default();
        let new = self
            .aura_for
            .as_ref()
            .is_none_or(|(k, i, _)| (*k, i) != (key, &id));
        if new {
            let _ = graphics.resize(&self.aura_surface, self.room.0 as u32, self.room.1 as u32);
            let _ = self.aura.SetSize(Vector2 {
                x: self.room.0 as f32,
                y: self.room.1 as f32,
            });
            let _ = self.aura.SetIsVisible(true);
            let _ = self.aura.StopAnimation(&HSTRING::from("Opacity"));
            let _ = self.aura.SetOpacity(1.0);
            if waits {
                let _ = self.breathe();
            }
            self.aura_for = Some((key, id, waits));
        }
        let body = super::aura::Body {
            left: outline.left,
            right: outline.right,
            top: outline.pill.map(|(gap, _)| gap).unwrap_or(0.0),
            bottom: outline.bottom,
            radius: outline.radius,
        };
        let motion = crate::aura::Motion {
            time: crate::aura::ALERT_TIME,
            level: crate::aura::level(since, !waits),
            work: 0.0,
            bloom: 0.0,
        };
        let scale = self.scale;
        let _ = graphics.draw(&self.aura_surface, |context| {
            if let Some(shape) = paint::geometry(context, outline)
                .ok()
                .and_then(|g| g.cast().ok())
            {
                let _ = super::aura::draw(
                    context,
                    &shape,
                    body,
                    &colors,
                    motion,
                    crate::aura::strength(since),
                    glass,
                    scale,
                    &holes,
                    shown,
                );
            }
        });
    }

    /// A few slow breaths of the light, down and back, then still and bright (BREATH_OPACITY, BREATH_MS,
    /// BREATHS, ease-in-out-sine).
    fn breathe(&self) -> Result<()> {
        use crate::aura::{BREATH, BREATH_OPACITY, BREATHS};
        let compositor = self.root.Compositor()?;
        let animation = compositor.CreateScalarKeyFrameAnimation()?;
        let sine = compositor.CreateCubicBezierEasingFunction(
            Vector2 { x: 0.37, y: 0.0 },
            Vector2 { x: 0.63, y: 1.0 },
        )?;
        animation.InsertKeyFrame(0.0, 1.0)?;
        animation.InsertKeyFrameWithEasingFunction(1.0, BREATH_OPACITY as f32, &sine)?;
        animation.SetDuration(windows::Foundation::TimeSpan {
            duration: BREATH.as_millis() as i64 * 10_000,
        })?;
        animation.SetIterationBehavior(AnimationIterationBehavior::Count)?;
        animation.SetIterationCount(2 * BREATHS as i32)?;
        animation.SetDirection(windows::UI::Composition::AnimationDirection::Alternate)?;
        self.aura
            .StartAnimation(&HSTRING::from("Opacity"), &animation)
    }

    /// Whether the alert on show moves on its own: its light coming in or pulsing, its words shaking.
    fn alert_moving(&self) -> bool {
        if self.state != State::Alert {
            return false;
        }
        let Some(alert) = &self.alerts.shown else {
            return false;
        };
        let glass = self.look.translucent();
        let light = decision::light(alert, glass).is_some_and(|(_, waits, since)| {
            since.is_some_and(|at| crate::aura::moving(at.elapsed(), !waits))
        });
        light || decision::moving(alert) || alert.moving()
    }

    fn draw_page(&self, cx: &Cx, kind: Kind, area: Rect, now_ms: i64) {
        match kind {
            Kind::Music => self.music.draw(cx, area),
            Kind::Timer => self.timer.draw(cx, area, now_ms),
            Kind::Notifications => self.notifications.draw(cx, area),
            Kind::Reminders => self.reminders.draw(cx, area),
            Kind::Shelf => self.shelf.draw(cx, area),
            Kind::Calendar => self.calendar.draw(cx, area, self.hours.twelve),
            Kind::Apps => self.apps.draw(cx, area),
            Kind::Devices => self.devices.draw(cx, area),
            Kind::Usage => self.usage.draw(cx, area),
            Kind::Call => self.call.draw(cx, area),
        }
    }

    /// The pages whose tabs show, in order.
    pub fn available(&self) -> Vec<Kind> {
        let pages: Vec<Kind> = Kind::ALL
            .into_iter()
            // Left out in Settings (`hidden-pages`): no tab.
            .filter(|kind| {
                !kind
                    .setting()
                    .is_some_and(|name| self.left_out.iter().any(|out| out == name))
            })
            .filter(|&kind| match kind {
                Kind::Music | Kind::Timer => true,
                Kind::Notifications => self.notifications.available(),
                Kind::Reminders => self.reminders.available(),
                Kind::Shelf => self.shelf.available(),
                Kind::Calendar => self.calendar.available(),
                Kind::Apps => self.apps.available(),
                Kind::Devices => self.devices.available(),
                Kind::Usage => self.usage.available(),
                Kind::Call => self.call.available(),
            })
            .collect();
        // In the order Settings gives them (`page-order`), the Call's first.
        let order = crate::settings::page_order(&self.last_settings.page_order);
        let mut pages = pages;
        pages.sort_by_key(|kind| {
            kind.order_name()
                .and_then(|name| order.iter().position(|n| *n == name))
                .map_or(0, |at| at + 1)
        });
        // Every page left out: the Music page still, so the open island is never empty.
        if pages.is_empty() {
            vec![Kind::Music]
        } else {
            pages
        }
    }

    /// Whether `kind`'s page counts the seconds while open.
    fn page_ticks(&self, kind: Kind) -> bool {
        match kind {
            Kind::Music => self.music.ticks(),
            Kind::Timer => self.timer.ticks(),
            Kind::Notifications => self.notifications.ticks(),
            Kind::Reminders => self.reminders.ticks(),
            Kind::Shelf => self.shelf.ticks(),
            Kind::Calendar => self.calendar.ticks(),
            Kind::Apps => self.apps.ticks(),
            Kind::Devices => self.devices.ticks(),
            Kind::Usage => self.usage.ticks(),
            Kind::Call => self.call.ticks(),
        }
    }

    /// What a page shows changed: the island fits it (a closed island may widen) and draws it.
    pub fn changed(&mut self, graphics: &Graphics, settings: &Settings) {
        if !self.available().contains(&self.page) {
            // The first page still there (the Music page may be left out too).
            self.page = self.available()[0];
            self.switch = None;
        }
        self.go(graphics, self.state, settings);
        let _ = self.draw(graphics);
    }

    /// The bars at the closed island's right end, faded with the clock, while a song is on and nothing else takes
    /// that end.
    /// The music's bars: beside the closed island's clock, or in the open header (`header_bars_at`); the same four,
    /// as the two never show at once (the closed signs are gone before the open island's come in).
    fn place_bars(
        &self,
        closed: Option<(crate::shape::Outline, f64, f64)>,
        closed_bottom: f64,
        open_shown: f64,
        away: bool,
    ) -> Result<()> {
        let scale = self.scale;
        // The closed island's, while its view shows; else the header's, while the open view does.
        let closed =
            closed.filter(|&(_, alpha, _)| alpha > 0.0 && self.closed_shows().1 == End::Bars);
        let header = self
            .header_bars_at
            .get()
            .filter(|_| closed.is_none() && open_shown > 0.0);
        let (start, middle, height, opacity) = if let Some((outline, alpha, shift)) = &closed {
            let top = outline.pill.map(|(gap, _)| gap).unwrap_or(0.0);
            let inset = self.closed_inset() * scale;
            let row = BAR_REST.len() as f64 * BAR_WIDTH * scale
                + (BAR_REST.len() - 1) as f64 * BAR_SPACING * scale;
            (
                outline.right - inset - self.dots_room() - row,
                (top + closed_bottom.min(outline.bottom)) / 2.0 + shift,
                (self.signs().bars * scale).round().max(1.0),
                // Come in as a sign does.
                *alpha * self.closed_fx.end_in.value(Instant::now()),
            )
        } else if let Some((left, middle)) = header {
            (
                left,
                middle,
                (HEADER_BARS * scale).round().max(1.0),
                open_shown,
            )
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };
        // Tucked away out of sight, they rest unseen.
        let visible = !away && (closed.is_some() || header.is_some());
        // Dimmed while paused, eased.
        let resting = self.closed_fx.bars_dim.value(Instant::now());
        let width = (BAR_WIDTH * scale).round().max(1.0);
        // Those beside the lyrics, while the Music page is settled on them in the open island.
        let side = self
            .music
            .side_bars_at
            .get()
            .filter(|_| open_shown > 0.0 && !away);
        let sets = [
            (visible, start, middle, height, opacity),
            match side {
                Some((left, middle, height)) => {
                    (true, left, middle, height.round().max(1.0), open_shown)
                }
                None => (false, 0.0, 0.0, 0.0, 0.0),
            },
        ];
        let rest_easing = self
            .bars_stopped
            .is_some_and(|at| at.elapsed() < Duration::from_millis(200));
        for (at, bar) in self.bars.iter().enumerate() {
            let index = at % BAR_REST.len();
            let (visible, start, middle, height, opacity) = sets[at / BAR_REST.len()];
            bar.SetIsVisible(visible)?;
            if visible {
                let x = start + index as f64 * (BAR_WIDTH + BAR_SPACING) * scale;
                bar.SetSize(Vector2 {
                    x: width as f32,
                    y: height as f32,
                })?;
                bar.SetCenterPoint(Vector3 {
                    x: (width / 2.0) as f32,
                    y: (height / 2.0) as f32,
                    z: 0.0,
                })?;
                bar.SetOffset(Vector3 {
                    x: x.round() as f32,
                    y: (middle - height / 2.0).round() as f32,
                    z: 0.0,
                })?;
                bar.SetOpacity((opacity * resting) as f32)?;
                if !self.bars_dancing && !rest_easing {
                    bar.SetScale(Vector3 {
                        x: 1.0,
                        y: BAR_REST[index],
                        z: 1.0,
                    })?;
                }
            }
        }
        Ok(())
    }

    /// A privacy dot's size (a share of its own) and opacity at `now`, popping in after it came on.
    fn dot_pop(&self, index: usize, now: Instant) -> (f64, f64) {
        match self.dots_since[index] {
            Some(since) if now.saturating_duration_since(since) < DOT_POP => {
                let t = now.saturating_duration_since(since).as_secs_f64() / DOT_POP.as_secs_f64();
                let eased = Curve::OutBack.at(t);
                (
                    DOT_POP_FROM + (1.0 - DOT_POP_FROM) * eased,
                    eased.clamp(0.0, 1.0),
                )
            }
            _ => (1.0, 1.0),
        }
    }

    /// Whether the open header shows the music's bars: while there is a song, as the closed island shows it
    /// (expanded.js's `_updateHeader`).
    fn header_music(&self) -> bool {
        self.music.playing.is_some() && !self.left_out.iter().any(|page| page == "music")
    }

    /// The pointer goes to the island only within its shape (a pixel wider, for its soft edge).
    fn clip(&mut self, outline: &crate::shape::Outline) {
        let tucked = self.state == State::Closed && self.lift.away(Instant::now());
        // While the shape springs (opening, closing, growing for an alert): a box round where it is and where it
        // goes, set once and kept while the shape stays inside it, rather than the shape anew each frame (each
        // region set makes Windows' compositor take the window anew, which costs a frame on some graphics cards).
        // At rest, the shape itself again.
        let springing = ![
            &self.width,
            &self.height,
            &self.radius,
            &self.shoulder,
            &self.gap,
        ]
        .iter()
        .all(|s| s.settled());
        let points: Vec<POINT> = if tucked {
            // Tucked away, the pointer reaching the screen's top edge above it brings it back: a strip there is
            // all the window takes, 2 px tall, as wide as the island was.
            let strip = (2.0 * self.scale).round().max(1.0) as i32;
            let (left, right) = (outline.left.round() as i32, outline.right.round() as i32);
            [(left, 0), (right, 0), (right, strip), (left, strip)]
                .into_iter()
                .map(|(x, y)| POINT { x, y })
                .collect()
        } else {
            let grown = crate::shape::Outline {
                left: outline.left - 1.0,
                right: outline.right + 1.0,
                bottom: outline.bottom + 1.0,
                radius: outline.radius + 1.0,
                ..*outline
            };
            grown
                .points(6)
                .into_iter()
                .map(|(x, y)| POINT {
                    x: x.round() as i32,
                    y: y.round() as i32,
                })
                .collect()
        };
        self.shape_points = points;
        if springing && !tucked {
            let margin = 16.0 * self.scale;
            let bounds = |o: &crate::shape::Outline| {
                o.points(6).into_iter().fold(
                    (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
                    |(l, t, r, b), (x, y)| (l.min(x), t.min(y), r.max(x), b.max(y)),
                )
            };
            let (a, z) = (bounds(outline), bounds(&self.target_outline()));
            let wanted = (
                (a.0.min(z.0) - margin).floor() as i32,
                a.1.min(z.1).max(0.0).floor() as i32,
                (a.2.max(z.2) + margin).ceil() as i32,
                (a.3.max(z.3) + margin).ceil() as i32,
            );
            if let Some(kept) = self.region_box
                && kept.0 <= wanted.0
                && kept.1 <= wanted.1
                && kept.2 >= wanted.2
                && kept.3 >= wanted.3
            {
                return;
            }
            let (l, t, r, b) = wanted;
            let points: Vec<POINT> = [(l, t), (r, t), (r, b), (l, b)]
                .into_iter()
                .map(|(x, y)| POINT { x, y })
                .collect();
            unsafe {
                let region = CreatePolygonRgn(&points, WINDING);
                if SetWindowRgn(self.hwnd, Some(region), false) == 0 {
                    let _ = windows::Win32::Graphics::Gdi::DeleteObject(region.into());
                    return;
                }
            }
            self.region = points;
            self.region_box = Some(wanted);
            return;
        }
        self.region_box = None;
        let points = self.shape_points.clone();
        // The same shape as last time (a redraw at rest, a frame that moved less than a pixel): nothing to do.
        if points == self.region {
            return;
        }
        unsafe {
            let region = CreatePolygonRgn(&points, WINDING);
            // The window owns the region from here on; one it refused is Isle's to delete.
            if SetWindowRgn(self.hwnd, Some(region), false) == 0 {
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(region.into());
                return;
            }
        }
        self.region = points;
    }

    fn closed_height(&self) -> f64 {
        if self.shape == Shape::Pill {
            layout::PILL_CLOSED_GAP + layout::PILL_HEIGHT
        } else {
            layout::CLOSED_HEIGHT
        }
    }

    /// How far in from its end each closed sign sits: as far as from the top and bottom, and no nearer the corner
    /// than its radius less the cover's (compact.js's `_fit`).
    fn closed_inset(&self) -> f64 {
        let body = self.closed_height()
            - if self.shape == Shape::Pill {
                layout::PILL_CLOSED_GAP
            } else {
                0.0
            };
        let corner = if self.shape == Shape::Pill {
            body / 2.0
        } else {
            layout::CLOSED_RADIUS
        };
        let signs = self.signs();
        ((body - signs.art) / 2.0)
            .round()
            .max((corner - signs.art_radius).round())
            .max(0.0)
    }

    /// What the closed island shows beside its clock (compact.js's `_refresh`): the first of the music and the
    /// timer leads at the left; at the right, the next one's sign, else what goes with the first (the song's
    /// bars). The timer is its ring wherever it shows: no time counting down beside the clock.
    fn closed_shows(&self) -> (Lead, End) {
        let (lead, end) = self.closed_activity();
        // The assistant at work takes the right end before any activity's sign (compact.js's `_refresh`).
        if self.assistant_busy {
            (lead, End::Bot)
        } else {
            (lead, end)
        }
    }

    /// What is going on, as the closed island shows it at its two ends.
    fn closed_activity(&self) -> (Lead, End) {
        // None with the Music page left out (compact.js's `hasTrack`).
        let music =
            self.music.playing.is_some() && !self.left_out.iter().any(|page| page == "music");
        let timer = self
            .timer
            .view
            .as_ref()
            .is_some_and(|v| v.phase != Phase::Idle);
        // A call leads (the recording's place, which Windows' island has no part for); at the right its muted
        // microphone, else the next activity's sign.
        if let Some(call) = &self.call.view {
            let end = if call.muted {
                End::MicOff
            } else if music {
                End::Cover
            } else if timer {
                End::Ring
            } else {
                End::Nothing
            };
            return (Lead::Call, end);
        }
        match (music, timer) {
            (true, true) => (Lead::Cover, End::Ring),
            (true, false) => (Lead::Cover, End::Bars),
            (false, true) => (Lead::Ring, End::Nothing),
            (false, false) => (
                if self
                    .echo
                    .map_or_else(|| self.notifications.news(), |echo| echo.news)
                {
                    Lead::Dot
                } else {
                    Lead::Nothing
                },
                if self
                    .echo
                    .map_or_else(|| self.shelf.sharing(), |echo| echo.sharing)
                {
                    End::PhoneDot
                } else {
                    End::Nothing
                },
            ),
        }
    }

    /// Whether Do Not Disturb is on, Windows' own or Isle's (the page's bell): the closed island's moon.
    fn quiet(&self) -> bool {
        self.echo.map_or_else(
            || self.notifications.dnd || self.notifications.muted,
            |echo| echo.quiet,
        )
    }

    /// How far in the right end's sign moves for the privacy dots after it (their width and the 6 px before them,
    /// `.isle-compact-trail`), in pixels.
    fn dots_room(&self) -> f64 {
        if self.dots.any() {
            (self.dots.width() + privacy::TRAIL_SPACING) * self.scale
        } else {
            0.0
        }
    }

    /// The closed island's words: the time, its AM or PM, and the day before it when nothing else shows.
    fn clock_width(&self, graphics: &Graphics) -> Result<f64> {
        if let Some((title, artist)) = self.song_words() {
            return Ok(self.song_width(graphics, &title, &artist));
        }
        let (time, meridiem) = self.hours.time(self.now);
        let gap = CLOCK_ROW_SPACING * self.scale;
        let mut width = self.texts.line(graphics, &time, Style::Clock)?.width;
        if !meridiem.is_empty() {
            width += gap
                + self
                    .texts
                    .line(graphics, meridiem, Style::ClockSmall)?
                    .width;
        }
        if self.show_date && self.closed_shows().0.leaves_date() {
            width += CLOCK_BOX_SPACING * self.scale
                + self
                    .texts
                    .line(graphics, &clock::short_day(self.now), Style::Date)?
                    .width;
        }
        if self.quiet() {
            width += 2.0 * (MOON + CLOCK_BOX_SPACING) * self.scale;
        }
        Ok(width)
    }

    /// The width of each closed side (the wider of the two: both sides are as wide), in pixels: its sign, and at
    /// the right the privacy dots after it, the dots alone as wide as a sign at least (compact.js's `_fit`); 0
    /// with nothing beside the clock.
    fn closed_side(&self) -> f64 {
        let art = self.signs().art * self.scale;
        let (lead, end) = self.closed_shows();
        let right = match end {
            End::Nothing => 0.0,
            _ => art,
        };
        let dots = self.dots.width() * self.scale;
        let trail = if right > 0.0 {
            right + self.dots_room()
        } else {
            dots
        };
        let lead = if lead == Lead::Nothing { 0.0 } else { art };
        let least = if dots > 0.0 { art } else { 0.0 };
        lead.max(trail).max(least)
    }

    /// The closed island's width for what it shows, in pixels.
    fn closed_width(&self, graphics: &Graphics) -> Result<f64> {
        let time = self.clock_width(graphics)?;
        let side = self.closed_side();
        let width = if side > 0.0 {
            // Both sides as wide: each sign and its gap to the clock, each end inset.
            2.0 * self.closed_inset() * self.scale
                + 2.0 * (side + self.signs().gap * self.scale)
                + time
        } else {
            time + 2.0 * self.signs().clock_side * self.scale
        };
        // Even, so the clock's middle sits on a whole pixel (compact.js's `_fit`).
        Ok(2.0 * (width / 2.0).ceil())
    }

    /// The closed island: the clock centred in its body, steady as it grows; the music's cover or the timer's
    /// glyph at the left, the timer's ring or time at the right (the bars are the compositor's).
    fn draw_closed(
        &self,
        cx: &Cx,
        outline: &crate::shape::Outline,
        closed_bottom: f64,
        (lead, end): (Lead, End),
        now_ms: i64,
    ) {
        let top = outline.pill.map(|(gap, _)| gap).unwrap_or(0.0);
        let middle_y = (top + closed_bottom.min(outline.bottom)) / 2.0;
        let fx = &self.closed_fx;
        let faded = |alpha: f64| Cx {
            alpha: cx.alpha * alpha,
            ..*cx
        };
        // The song's title in the clock's place, fading in and out as the two take each other's place, and as
        // another song's takes over.
        let song_alpha = fx.song_alpha.value(cx.now) * fx.art.value(cx.now);
        let words = self.song_words().or_else(|| fx.words.clone());
        if song_alpha > 0.0
            && let Some((title, artist)) = words
        {
            self.draw_song(&faded(song_alpha), outline, middle_y, &title, &artist);
        }
        self.draw_clock(
            &faded(fx.clock_alpha.value(cx.now) * fx.clock_shown.value(cx.now)),
            outline,
            middle_y,
            lead,
        );
        self.draw_signs(cx, outline, closed_bottom, (lead, end), now_ms, middle_y);
    }

    /// The closed island's clock, centred: the day (when there is room), the time and its AM or PM, on one
    /// baseline (nothing, where its words cannot be laid out).
    fn draw_clock(
        &self,
        cx: &Cx,
        outline: &crate::shape::Outline,
        middle_y: f64,
        lead: Lead,
    ) -> Option<()> {
        let scale = self.scale;
        let (time, meridiem) = self.hours.time(self.now);
        let gap = CLOCK_ROW_SPACING * scale;
        let spacing = CLOCK_BOX_SPACING * scale;
        let time = cx.line(&time, Style::Clock)?;
        let meridiem = (!meridiem.is_empty())
            .then(|| cx.line(meridiem, Style::ClockSmall))
            .flatten();
        let date = (self.show_date && lead.leaves_date())
            .then(|| cx.line(&clock::short_day(self.now), Style::Date))
            .flatten();
        let width = time.width
            + meridiem.as_ref().map(|m| gap + m.width).unwrap_or(0.0)
            + date.as_ref().map(|d| d.width + spacing).unwrap_or(0.0);
        let mut x = (outline.left + outline.right) / 2.0 - width / 2.0;
        // Every part on the time's baseline.
        let baseline = middle_y - time.height / 2.0 + time.baseline;
        if cx.alpha <= 0.0 {
            return Some(());
        }
        if self.quiet() {
            let moon = MOON * scale;
            cx.icon(
                "isle-moon",
                x - spacing - moon,
                middle_y - moon / 2.0,
                moon,
                MOON_OPACITY,
            );
        }
        if let Some(date) = &date {
            let _ = date.draw(cx.context, x, baseline - date.baseline, cx.white(0.7));
            x += date.width + spacing;
        }
        let _ = time.draw(cx.context, x, baseline - time.baseline, cx.white(1.0));
        x += time.width + gap;
        if let Some(meridiem) = &meridiem {
            let _ = meridiem.draw(cx.context, x, baseline - meridiem.baseline, cx.white(0.72));
        }
        Some(())
    }

    /// The closed island's signs beside its clock (or the song's title): the lead at the left, what ends it at the
    /// right, and the privacy dots.
    fn draw_signs(
        &self,
        cx: &Cx,
        outline: &crate::shape::Outline,
        _closed_bottom: f64,
        (lead, end): (Lead, End),
        now_ms: i64,
        middle_y: f64,
    ) {
        let signs = self.signs();
        let scale = self.scale;
        let side = signs.art * scale;
        let inset = self.closed_inset() * scale;
        let view = self.timer.view.as_ref();
        let rgb = timer::color(view.map(|v| v.phase).unwrap_or(Phase::Idle));
        let fx = &self.closed_fx;
        // A paused timer's signs dimmed, eased (`_refresh`).
        let resting = fx.timer_dim.value(cx.now);
        let glyph = signs.glyph * scale;
        // A glyph in its color, centred in the sign's square from `x`.
        let sign = |cx: &Cx, name: &'static str, x: f64, rgb: [f64; 3], opacity: f64| {
            cx.icons.draw_colored(
                cx.context,
                name,
                x + (side - glyph) / 2.0,
                middle_y - glyph / 2.0,
                glyph,
                cx.alpha * opacity,
                rgb,
            );
        };
        // The cover, the song before's while it fades out (its pixels kept), faded as another comes in.
        let cover = |cx: &Cx, x: f64| {
            let cx = &Cx {
                alpha: cx.alpha * fx.art.value(cx.now),
                ..*cx
            };
            let y = middle_y - side / 2.0;
            let bitmap = match fx.going() {
                Some(going) => going.cover.clone(),
                None => {
                    let bitmap = self.music.cover(cx.context);
                    fx.cover.replace(bitmap.clone());
                    bitmap
                }
            };
            match bitmap {
                Some(cover) => {
                    let _ = paint::draw_cover(
                        cx.context,
                        &cover,
                        x,
                        y,
                        side,
                        signs.art_radius * scale,
                        cx.alpha,
                    );
                }
                None => cx.pill(
                    Rect::new(x, y, side, side),
                    signs.art_radius * scale,
                    cx.rgba([0.17, 0.17, 0.18], 1.0),
                ),
            }
        };
        // A sign just come in fades in (`_swap`).
        let lead_cx = &Cx {
            alpha: cx.alpha * fx.lead_in.value(cx.now),
            ..*cx
        };
        let end_cx = &Cx {
            alpha: cx.alpha * fx.end_in.value(cx.now),
            ..*cx
        };
        match lead {
            Lead::Call => sign(
                lead_cx,
                "isle-phone-symbolic",
                outline.left + inset,
                call::green(cx.glass),
                1.0,
            ),
            Lead::Cover => cover(lead_cx, outline.left + inset),
            Lead::Ring => {
                let line = CLOSED_RING_LINE * scale;
                let _ = paint::ring(
                    lead_cx.context,
                    outline.left + inset + side / 2.0,
                    middle_y,
                    signs.ring * scale / 2.0 - line / 2.0,
                    line,
                    ring_progress(view, now_ms),
                    lead_cx.rgba(rgb, resting),
                    lead_cx.rgba(rgb, RING_TRACK * resting),
                );
            }
            Lead::Dot => {
                let _ = paint::circle(
                    lead_cx.context,
                    outline.left + inset + side / 2.0,
                    middle_y,
                    UNSEEN_DOT / 2.0 * scale,
                    lead_cx.white(1.0),
                );
            }
            Lead::Nothing => {}
        }
        match end {
            End::Ring => {
                let line = CLOSED_RING_LINE * scale;
                let _ = paint::ring(
                    end_cx.context,
                    outline.right - inset - self.dots_room() - side / 2.0,
                    middle_y,
                    signs.ring * scale / 2.0 - line / 2.0,
                    line,
                    ring_progress(view, now_ms),
                    end_cx.rgba(rgb, resting),
                    end_cx.rgba(rgb, RING_TRACK * resting),
                );
            }
            End::Cover => cover(end_cx, outline.right - inset - self.dots_room() - side),
            End::MicOff => sign(
                end_cx,
                "isle-mic-off-symbolic",
                outline.right - inset - self.dots_room() - side,
                call::red(cx.glass),
                1.0,
            ),
            End::Bot => super::decision::still_bot(
                end_cx,
                Rect::new(
                    outline.right - inset - self.dots_room() - side,
                    middle_y - side / 2.0,
                    side,
                    side,
                ),
                signs.bot * scale,
            ),
            End::PhoneDot => {
                // Violet, 7 px (`.isle-privacy-dot.phone`).
                let _ = paint::circle(
                    end_cx.context,
                    outline.right - inset - side / 2.0,
                    middle_y,
                    3.5 * scale,
                    end_cx.rgba(
                        [
                            0xbf as f64 / 255.0,
                            0x5a as f64 / 255.0,
                            0xf2 as f64 / 255.0,
                        ],
                        1.0,
                    ),
                );
            }
            End::Bars | End::Nothing => {}
        }
        // The privacy dots at the right end: after its sign, or alone in the middle of the end's square (or of
        // their own width, past it).
        if self.dots.any() {
            let width = self.dots.width() * scale;
            let edge = outline.right - inset;
            let mut x = if end == End::Nothing {
                edge - (side.max(width) + width) / 2.0
            } else {
                edge - width
            };
            let radius = privacy::DOT / 2.0 * scale;
            for (index, (on, [black, glass])) in self
                .dots
                .each()
                .into_iter()
                .zip(privacy::COLORS)
                .enumerate()
            {
                if on {
                    let rgb = privacy::rgb(if cx.glass { glass } else { black });
                    let (size, opacity) = self.dot_pop(index, cx.now);
                    let _ = paint::circle(
                        cx.context,
                        x + radius,
                        middle_y,
                        radius * size,
                        cx.rgba(rgb, opacity),
                    );
                    x += (privacy::DOT + privacy::DOT_SPACING) * scale;
                }
            }
        }
    }

    /// The song's title and artist when they take the clock's place (`compact-song-title`): while a song plays
    /// and leads the closed island (compact.js's `_showsSong`).
    fn song_words(&self) -> Option<(String, String)> {
        // The song before, while it fades out: its width too, until the next takes its place.
        if let Some(going) = self.closed_fx.going() {
            return going.words.clone();
        }
        self.live_song_words()
    }

    /// The song's title and artist in the clock's place, as the song is now.
    fn live_song_words(&self) -> Option<(String, String)> {
        let playing = self.music.playing.as_ref()?;
        (self.song_title && playing.playing && self.closed_shows().0 == Lead::Cover)
            .then(|| (playing.song.title.clone(), playing.song.artist.clone()))
    }

    /// The song the closed island shows (none with the Music page left out, compact.js's `hasTrack`).
    fn track(&self) -> Option<(String, String)> {
        let playing = self.music.playing.as_ref()?;
        (!self.left_out.iter().any(|page| page == "music"))
            .then(|| (playing.song.title.clone(), playing.song.artist.clone()))
    }

    /// The closed island's fades as what it shows changes (`ClosedFx`); refitted to another song once the one
    /// before is out.
    fn sync_closed(&mut self, graphics: &Graphics, now: Instant) {
        let on_screen = self.animations
            && self.views.shown == State::Closed
            && !self.hidden
            && !self.lift.away(now);
        let (lead, end) = self.closed_shows();
        let words = self.live_song_words();
        let track = self.track();
        let playing = self.music.playing.as_ref().is_some_and(|p| p.playing);
        let running = self.timer.view.as_ref().is_some_and(|v| v.running);
        let fx = &mut self.closed_fx;
        let ease = |from: f64, to: f64, delay: Duration, length: Duration| Ease {
            from,
            to,
            since: now,
            delay,
            length,
            curve: Curve::OutQuad,
        };
        let mut until = now;
        let mut refit = false;
        // Another song while one shows: the one before fades out, and the next waits for that.
        match &mut fx.change {
            Some(change) if !change.switched && !on_screen => {
                // Off screen meanwhile: the next is just there.
                fx.change = None;
                fx.art = Ease::at_rest(1.0, now);
                fx.track = track.clone();
                refit = true;
            }
            Some(change) if !change.switched && track == fx.track => {
                // The song it made way for is gone again: back as it was.
                fx.change = None;
                fx.art = fx
                    .art
                    .towards(1.0, now, Duration::ZERO, SONG_OUT, Curve::OutQuad);
                until = until.max(fx.art.end());
            }
            Some(change) if !change.switched && now >= change.since + SONG_OUT => {
                change.switched = true;
                change.cover = None;
                fx.track = track.clone();
                fx.art = ease(0.0, 1.0, SONG_IN_DELAY, SONG_IN);
                until = until.max(fx.art.end());
                refit = true;
            }
            Some(change) if change.switched && fx.art.done(now) => fx.change = None,
            Some(_) => {}
            None if on_screen && track.is_some() && fx.track.is_some() && track != fx.track => {
                fx.change = Some(SongChange {
                    since: now,
                    words: fx.words.clone().filter(|_| fx.song),
                    cover: fx.cover.borrow().clone(),
                    switched: false,
                });
                fx.art = fx
                    .art
                    .towards(0.0, now, Duration::ZERO, SONG_OUT, Curve::OutQuad);
                until = until.max(now + SONG_OUT);
            }
            None => fx.track = track.clone(),
        }
        // The song's title and the clock take each other's place.
        let song = words.is_some();
        if fx.change.is_none() || words.is_none() {
            if let Some(words) = words {
                fx.words = Some(words);
            }
            if song != fx.song {
                fx.song = song;
                let (song_to, clock_to) = if song { (1.0, 0.0) } else { (0.0, 1.0) };
                if on_screen {
                    let (song_length, clock_length) = if song {
                        (CROSS_IN, CROSS_OUT)
                    } else {
                        (CROSS_OUT, CROSS_IN)
                    };
                    fx.song_alpha = ease(
                        fx.song_alpha.value(now),
                        song_to,
                        Duration::ZERO,
                        song_length,
                    );
                    fx.clock_alpha = ease(
                        fx.clock_alpha.value(now),
                        clock_to,
                        Duration::ZERO,
                        clock_length,
                    );
                    until = until.max(fx.song_alpha.end()).max(fx.clock_alpha.end());
                } else {
                    fx.song_alpha = Ease::at_rest(song_to, now);
                    fx.clock_alpha = Ease::at_rest(clock_to, now);
                }
            }
        }
        // A new sign at either end fades in.
        if lead != fx.lead {
            fx.lead = lead;
            fx.lead_in = if on_screen && lead != Lead::Nothing {
                ease(0.0, 1.0, Duration::ZERO, SIGN_IN)
            } else {
                Ease::at_rest(1.0, now)
            };
            until = until.max(fx.lead_in.end());
        }
        if end != fx.end {
            fx.end = end;
            fx.end_in = if on_screen && end != End::Nothing {
                ease(0.0, 1.0, Duration::ZERO, SIGN_IN)
            } else {
                Ease::at_rest(1.0, now)
            };
            until = until.max(fx.end_in.end());
        }
        // What rests dims, and brightens as it goes on.
        for (on, was, dim) in [
            (playing, &mut fx.playing, &mut fx.bars_dim),
            (running, &mut fx.running, &mut fx.timer_dim),
        ] {
            if on != *was {
                *was = on;
                let to = if on { 1.0 } else { PAUSED };
                *dim = if on_screen {
                    ease(dim.value(now), to, Duration::ZERO, DIM)
                } else {
                    Ease::at_rest(to, now)
                };
                until = until.max(dim.end());
            }
        }
        self.animate_until(until);
        if refit {
            let settings = self.last_settings.clone();
            self.go(graphics, self.state, &settings);
        }
    }

    /// The title and, two spaces after it, the artist, as wide as they are up to SONG_MAX (cut short past it), in
    /// pixels.
    fn song_width(&self, graphics: &Graphics, title: &str, artist: &str) -> f64 {
        let words = |text: &str, style| {
            self.texts
                .line(graphics, text, style)
                .map(|t| t.width)
                .unwrap_or(0.0)
        };
        let mut width = words(title, Style::Song);
        if !artist.is_empty() {
            width += words(&format!("  {artist}"), Style::SongArtist);
        }
        width.min(SONG_MAX * self.scale).ceil()
    }

    /// The song in the clock's place, centred: the title, then the artist quieter (70%), cut short together.
    fn draw_song(
        &self,
        cx: &Cx,
        outline: &crate::shape::Outline,
        middle_y: f64,
        title: &str,
        artist: &str,
    ) {
        let width = self.song_width(cx.graphics, title, artist);
        let x = (outline.left + outline.right) / 2.0 - width / 2.0;
        let Some(head) = cx.fitted(title, Style::Song, width) else {
            return;
        };
        let _ = head.draw(cx.context, x, middle_y - head.height / 2.0, cx.white(1.0));
        let room = width - head.width;
        if !artist.is_empty()
            && room > cx.px(8.0)
            && let Some(tail) = cx.fitted(&format!("  {artist}"), Style::SongArtist, room)
        {
            let baseline = middle_y - head.height / 2.0 + head.baseline;
            let _ = tail.draw(
                cx.context,
                x + head.width,
                baseline - tail.baseline,
                cx.white(0.7),
            );
        }
    }

    /// Whether the open header shows the timer's ring: while a session is on.
    fn header_ring(&self) -> bool {
        self.timer
            .view
            .as_ref()
            .is_some_and(|v| v.phase != Phase::Idle)
    }

    /// The open island's width and what its header shows, fitted (`header::fit`): at least the page's own width
    /// (wider on the lyrics), at most the widest the island's window lets it be.
    fn header_fit(&self, graphics: &Graphics) -> header::Fit {
        let wide = |words: &str, style: Style| {
            self.texts
                .line(graphics, words, style)
                .map_or(0.0, |text| text.width / self.scale)
        };
        let tabs = self.available();
        let (time, meridiem) = self.hours.time(self.now);
        let meridiem = if meridiem.is_empty() {
            0.0
        } else {
            wide(meridiem, Style::HeaderMeridiem) + 3.0
        };
        let parts = header::Parts {
            tabs: tabs.len(),
            longest_name: tabs
                .iter()
                .map(|kind| wide(kind.label(), Style::Tab))
                .fold(0.0, f64::max),
            time: wide(&time, Style::HeaderTime) + meridiem,
            day_long: wide(&clock::long_day(self.now), Style::HeaderDate),
            day_short: wide(&clock::short_day(self.now), Style::HeaderDate),
            ring: self.header_ring(),
            assistant: self.voice_on,
            bars: self.header_music(),
            dots: self.dots.width(),
        };
        let least = if self.page == Kind::Music && self.music.wide() {
            layout::LYRICS_WIDTH
        } else {
            layout::OPEN_WIDTH
        };
        header::fit(&parts, least, layout::LYRICS_WIDTH)
    }

    fn header_top(&self) -> f64 {
        if self.shape == Shape::Pill {
            (PILL_GAP + PILL_HEADER_TOP) * self.scale
        } else {
            0.0
        }
    }

    /// The open island's header: a tab per page at the left, the open one lit with its name; the day, the time
    /// and the gear at the right.
    fn draw_header(&self, cx: &Cx, outline: &crate::shape::Outline) {
        let scale = self.scale;
        let middle = self.header_top() + HEADER * scale / 2.0;
        let left = outline.left + PAGE_INSET * scale;
        let right = outline.right - PAGE_INSET * scale;
        let tab_height = TAB_HEIGHT * scale;
        // What there is room for: the island is as wide as all of it needs, where its window lets it be.
        let fit = self.header_fit(cx.graphics);
        // How far the open name has opened: the page left closes its name as the new one opens its own, its room
        // eased out cubically and its words quadratically (expanded.js's `_syncTabs`).
        let t = self.switch.as_ref().map(|s| {
            (
                s.from,
                (s.started.elapsed().as_secs_f64() / SLIDE.as_secs_f64()).clamp(0.0, 1.0),
            )
        });
        let mut x = left;
        for kind in self.available() {
            let open = kind == self.page;
            let (opened, named) = match t {
                Some((_, t)) if open => (ease_out(t), Curve::OutQuad.at(t)),
                Some((from, t)) if from == kind => (1.0 - ease_out(t), 1.0 - Curve::OutQuad.at(t)),
                _ if open => (1.0, 1.0),
                _ => (0.0, 0.0),
            };
            let name = fit
                .name
                .then(|| cx.line(kind.label(), Style::Tab))
                .flatten();
            let name_width = name
                .as_ref()
                .map(|n| n.width + TAB_LABEL_GAP * scale)
                .unwrap_or(0.0)
                * opened;
            let width = (2.0 * TAB_PADDING + TAB_ICON) * scale + name_width;
            let tab = Rect::new(x, middle - tab_height / 2.0, width, tab_height);
            // Its background, the open one's or under the pointer, and its icon's brightness ease in and out
            // over 150 ms (`.isle-tab`, `_syncTabIcon`), kept by the tab rather than where it is (it widens).
            let hover = !open && cx.hovered(tab);
            let spot = |what: i64| {
                (
                    -1,
                    what,
                    Kind::ALL.iter().position(|&k| k == kind).unwrap_or(0) as i64,
                    0,
                )
            };
            let checked = cx.light(spot(0), open, HOVER_TAB, Curve::InOutQuad);
            let under = cx.light(spot(1), hover, HOVER_TAB, Curve::InOutQuad);
            let lit = if cx.glass { 0.16 } else { 0.09 };
            let soft = if cx.glass { 0.08 } else { 0.05 };
            let fill = (lit * checked).max(soft * under);
            if fill > 0.0 {
                cx.pill(tab, tab_height / 2.0, cx.white(fill));
            }
            let icon_open = cx.light(spot(2), open, HOVER_TAB, Curve::OutQuad);
            let icon_hover = cx.light(spot(3), hover, HOVER_TAB, Curve::OutQuad);
            let resting = TAB_OPACITY[2] + (TAB_OPACITY[1] - TAB_OPACITY[2]) * icon_hover;
            let opacity = resting + (TAB_OPACITY[0] - resting) * icon_open;
            let icon_x = x + TAB_PADDING * scale;
            let icon_y = middle - TAB_ICON * scale / 2.0;
            if kind == Kind::Call {
                // The Call tab's phone is green, like the call itself (`.isle-tab-call StIcon`).
                cx.icons.draw_colored(
                    cx.context,
                    kind.icon(open),
                    icon_x,
                    icon_y,
                    TAB_ICON * scale,
                    cx.alpha * opacity,
                    call::green(cx.glass),
                );
            } else {
                cx.icon(kind.icon(open), icon_x, icon_y, TAB_ICON * scale, opacity);
            }
            if !open && self.has_news(kind) {
                let _ = paint::circle(
                    cx.context,
                    icon_x + (TAB_ICON - TAB_BADGE / 2.0) * scale,
                    icon_y + TAB_BADGE / 2.0 * scale,
                    TAB_BADGE / 2.0 * scale,
                    cx.rgba(look::RED, 1.0),
                );
            }
            if let (Some(name), true) = (name, opened > 0.0) {
                let label_x = icon_x + (TAB_ICON + TAB_LABEL_GAP) * scale;
                clipped(
                    cx.context,
                    Rect::new(label_x, tab.y, name_width - TAB_LABEL_GAP * scale, tab.h),
                    || {
                        let _ = name.draw(
                            cx.context,
                            label_x,
                            middle - name.height / 2.0,
                            cx.white(named),
                        );
                    },
                );
            }
            cx.target(tab, Action::Tab(kind));
            x += width + TAB_SPACING * scale;
        }
        // The gear's icon ends on the page's edge; its button is 4 px round it.
        let gear_x = right - GEAR_ICON * scale;
        let gear = Rect::new(
            gear_x - 4.0 * scale,
            middle - (GEAR_ICON / 2.0 + 4.0) * scale,
            (GEAR_ICON + 8.0) * scale,
            (GEAR_ICON + 8.0) * scale,
        );
        // Its background (`.isle-button`) and its icon (expanded.js, 120 ms each) light under the pointer.
        let lit = cx.hover(gear, HOVER);
        if lit > 0.0 {
            cx.pill(
                gear,
                gear.h / 2.0,
                cx.white(if cx.glass { 0.16 } else { 0.1 } * lit),
            );
        }
        let bright = cx.light((-2, 0, 0, 0), cx.hovered(gear), HOVER, Curve::OutQuad);
        cx.icon(
            "isle-settings",
            gear_x,
            middle - GEAR_ICON * scale / 2.0,
            GEAR_ICON * scale,
            0.6 + 0.4 * bright,
        );
        cx.target(gear, Action::Settings);
        let mut x = gear_x - (HEADER_SPACING + 4.0) * scale;
        let (time_text, meridiem_text) = self.hours.time(self.now);
        let time = cx.line(&time_text, Style::HeaderTime);
        let time_y = time.as_ref().map(|t| middle - t.height / 2.0);
        if let Some(meridiem) = (!meridiem_text.is_empty())
            .then(|| cx.line(meridiem_text, Style::HeaderMeridiem))
            .flatten()
        {
            let y = match (&time, time_y) {
                (Some(t), Some(ty)) => ty + t.baseline - meridiem.baseline,
                _ => middle - meridiem.height / 2.0,
            };
            x -= meridiem.width;
            let _ = meridiem.draw(cx.context, x, y, cx.white(0.72));
            x -= 3.0 * scale;
        }
        if let (Some(time), Some(ty)) = (time, time_y) {
            x -= time.width;
            let _ = time.draw(cx.context, x, ty, cx.white(1.0));
        }
        let day = match fit.day {
            header::Day::Long => Some(clock::long_day(self.now)),
            header::Day::Short => Some(clock::short_day(self.now)),
            header::Day::Gone => None,
        };
        if let Some(date) = day.and_then(|day| cx.line(&day, Style::HeaderDate)) {
            x -= HEADER_SPACING * scale + date.width;
            let _ = date.draw(cx.context, x, middle - date.height / 2.0, cx.white(0.9));
        }
        // The timer's ring before the date while a session is on, in its phase's colour.
        if let Some(view) = self
            .timer
            .view
            .as_ref()
            .filter(|v| fit.ring && v.phase != Phase::Idle)
        {
            let size = HEADER_RING * scale;
            let line = HEADER_RING_LINE * scale;
            x -= HEADER_SPACING * scale + size;
            let rgb = timer::color(view.phase);
            let _ = paint::ring(
                cx.context,
                x + size / 2.0,
                middle,
                size / 2.0 - line / 2.0,
                line,
                ring_progress(Some(view), now_ms()),
                cx.rgba(rgb, 1.0),
                cx.rgba(rgb, 0.18),
            );
        }
        // Then the status items, right to left: the ✦, the music's bars, the privacy dots.
        let mut gap = HEADER_SPACING;
        // The assistant, as AI rather than a microphone: its ✦ before the clock, 4 px round a 15 px icon.
        if self.voice_on {
            let size = (GEAR_ICON + 8.0) * scale;
            let button = Rect::new(
                x - HEADER_SPACING * scale - size,
                middle - size / 2.0,
                size,
                size,
            );
            x = button.x;
            gap = STATUS_SPACING;
            let hover = cx.hovered(button);
            // Its background eases in and out (`.isle-button`); its icon's colour is the stylesheet's, at once.
            let lit = cx.hover(button, HOVER);
            if lit > 0.0 {
                cx.pill(
                    button,
                    size / 2.0,
                    cx.white(if cx.glass { 0.16 } else { 0.1 } * lit),
                );
            }
            let rest = if cx.glass { 0.73 } else { 0.6 };
            let icon = GEAR_ICON * scale;
            cx.icon(
                "isle-sparkle-symbolic",
                button.x + 4.0 * scale,
                middle - icon / 2.0,
                icon,
                if hover { 1.0 } else { rest },
            );
            cx.target(button, Action::Assistant(VoiceAsk::Open));
        }
        // The music's bars: the closed island's, moved here (`place_bars`), dimmed while paused.
        if fit.bars && self.header_music() {
            let row = BAR_REST.len() as f64 * BAR_WIDTH * scale
                + (BAR_REST.len() - 1) as f64 * BAR_SPACING * scale;
            x -= gap * scale + row;
            self.header_bars_at.set(Some((x, middle + cx.shift)));
            gap = STATUS_SPACING;
        }
        if self.dots.any() {
            let width = self.dots.width() * scale;
            x -= gap * scale + width;
            let radius = privacy::DOT / 2.0 * scale;
            let mut at = x;
            for (index, (on, [black, glass])) in self
                .dots
                .each()
                .into_iter()
                .zip(privacy::COLORS)
                .enumerate()
            {
                if on {
                    let rgb = privacy::rgb(if cx.glass { glass } else { black });
                    let (size, opacity) = self.dot_pop(index, cx.now);
                    let _ = paint::circle(
                        cx.context,
                        at + radius,
                        middle,
                        radius * size,
                        cx.rgba(rgb, opacity),
                    );
                    at += (privacy::DOT + privacy::DOT_SPACING) * scale;
                }
            }
        }
    }

    /// Whether `kind`'s page has something new (its tab's dot).
    fn has_news(&self, kind: Kind) -> bool {
        match kind {
            Kind::Music | Kind::Timer | Kind::Call => false,
            Kind::Notifications => self.notifications.news(),
            Kind::Reminders => self.reminders.news(),
            Kind::Shelf => self.shelf.news(),
            Kind::Calendar => self.calendar.news(),
            Kind::Apps => self.apps.news(),
            Kind::Devices => self.devices.news(),
            Kind::Usage => self.usage.news(),
        }
    }

    /// An alert's width and height below the top in CSS pixels, measured in the island's type.
    fn alert_size(&self, graphics: &Graphics, shown: &Alert) -> (f64, f64) {
        // Measuring needs a device context only for drawing; widths come from the type alone.
        let mut size = (0.0, layout::ALERT_HEIGHT);
        let _ = graphics.measure(|context| {
            let cx = Cx {
                context,
                graphics,
                icons: &self.icons,
                texts: &self.texts,
                scale: self.scale,
                glass: self.look.translucent(),
                alpha: 1.0,
                pointer: None,
                now: Instant::now(),
                targets: &self.targets,
                live: false,
                shift: 0.0,
                hovers: &self.hovers,
            };
            size = alert::size(&cx, shown);
        });
        size
    }
}

/// Whether the header has the assistant's ✦: Settings has the assistant on and an AI it can ask was found here.
fn assistant_shown(settings: &Settings) -> bool {
    settings.voice_assistant && !crate::ai::installed_here().is_empty()
}

/// How far the timer's phase has gone, for its ring on the closed island.
fn ring_progress(view: Option<&isle_core::pomodoro::PomodoroView>, now_ms: i64) -> f64 {
    view.filter(|v| v.duration_ms > 0)
        .map(|v| 1.0 - crate::timer::remaining(v, now_ms) as f64 / v.duration_ms as f64)
        .unwrap_or(0.0)
}

/// Eased out, as Clutter's ease-out-cubic: quick, then settling.
fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Whether Windows draws the blur behind glass: transparency effects on (Settings → Personalisation → Colours),
/// energy saver off, and the desktop not seen over Remote Desktop (which sends no blur); else its host backdrop is a
/// flat colour, and the island draws its own.
pub fn backdrop_on() -> bool {
    use windows::System::Power::{EnergySaverStatus, PowerManager};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
    let effects = windows::UI::ViewManagement::UISettings::new()
        .and_then(|ui| ui.AdvancedEffectsEnabled())
        .unwrap_or(true);
    let saving = PowerManager::EnergySaverStatus().is_ok_and(|s| s == EnergySaverStatus::On);
    let remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;
    effects && !saving && !remote
}

/// For a tester measuring how smoothly the island moves: with `ISLE_FRAMES` set to a file's path, each frame's
/// time since the last and how long drawing it took (ms), why it was drawn, the island's state and size (px) are
/// added to that file, a line each; and what the pointer did, on lines starting `#`. Nothing otherwise.
pub mod frames {
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    static LOG: OnceLock<Option<Mutex<std::fs::File>>> = OnceLock::new();
    static START: OnceLock<std::time::Instant> = OnceLock::new();

    /// What happened (the pointer came, the island was asked to open), with the time (ms since the log began).
    pub fn event(what: &str) {
        if let Some(file) = log()
            && let Ok(mut file) = file.lock()
        {
            let at = START.get_or_init(std::time::Instant::now).elapsed();
            let _ = writeln!(file, "# {:.1} {what}", at.as_secs_f64() * 1000.0);
        }
    }

    fn log() -> Option<&'static Mutex<std::fs::File>> {
        START.get_or_init(std::time::Instant::now);
        LOG.get_or_init(|| {
            let path = std::env::var_os("ISLE_FRAMES")?;
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()
                .map(Mutex::new)
        })
        .as_ref()
    }

    pub fn note(since_last: f64, drawing: Duration, why: impl FnOnce() -> String) {
        if let Some(file) = log()
            && let Ok(mut file) = file.lock()
        {
            let _ = writeln!(
                file,
                "{:.2} {:.2} {}",
                since_last * 1000.0,
                drawing.as_secs_f64() * 1000.0,
                why()
            );
        }
    }
}

/// Whether Windows' animation effects are on (Settings → Accessibility → Visual effects).
pub fn animations_on() -> bool {
    windows::UI::ViewManagement::UISettings::new()
        .and_then(|ui| ui.AnimationsEnabled())
        .unwrap_or(true)
}

/// The time now in epoch milliseconds, as the timer counts it.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Draws `draw` moved `dx` pixels across.
fn translated(context: &ID2D1DeviceContext5, dx: f64, dy: f64, draw: impl FnOnce()) {
    if dx == 0.0 && dy == 0.0 {
        draw();
        return;
    }
    unsafe {
        let mut before = Matrix3x2::default();
        context.GetTransform(&mut before);
        context.SetTransform(&(Matrix3x2::translation(dx as f32, dy as f32) * before));
        draw();
        context.SetTransform(&before);
    }
}

/// Draws `draw` cut to `rect`.
fn clipped(context: &ID2D1DeviceContext5, rect: Rect, draw: impl FnOnce()) {
    if rect.w <= 0.0 {
        return;
    }
    unsafe {
        context.PushAxisAlignedClip(
            &D2D_RECT_F {
                left: rect.x as f32,
                top: rect.y as f32,
                right: rect.right() as f32,
                bottom: rect.bottom() as f32,
            },
            D2D1_ANTIALIAS_MODE_ALIASED,
        );
        draw();
        context.PopAxisAlignedClip();
    }
}
