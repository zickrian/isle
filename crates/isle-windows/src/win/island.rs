// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::cell::RefCell;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use isle_core::pomodoro::Phase;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionDrawingSurface, CompositionStretch,
    CompositionSurfaceBrush, ContainerVisual, SpriteVisual,
};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, ID2D1Bitmap1, ID2D1DeviceContext5,
};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    CreatePolyPolygonRgn, CreatePolygonRgn, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromRect, PtInRegion,
    SetWindowRgn, WINDING,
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
use super::pages::home::{self, HomePage};
use super::pages::music::{self, Music};
use super::pages::notifications::{Ask, NotificationsPage, card_spot};
use super::pages::reminders::RemindersPage;
use super::pages::shelf::ShelfPage;
use super::pages::system::SystemPage;
use super::pages::timer::{self, TimerPage};
use super::pages::usage::UsagePage;
use super::pages::wallpaper::WallpaperPanel;
use super::pages::{Action, Cx, HOVER, HOVER_TAB, Kind, Rect};
use super::paint::{self, Text, WHITE, color};
use super::text::{Style, Texts};
use super::voice::VoiceView;
use crate::clock::{self, Hours, Moment};
use crate::header;
use crate::layout::{self, HEADER, PAGE_INSET, PILL_GAP, PILL_HEADER_TOP, State, Target};
use crate::look::{self, PILL_EDGE, Paint};
use crate::motion::{APPEAR, Curve, Ease, Lift, Spot, Touches, Views, paced};
use crate::privacy::{self, Dots};
use crate::settings::{Look, Settings, Shape};
use crate::spring::{GENTLE, Spring, gentle};

/// The gear's icon (GEAR_ICON in widgets.js) and the nav's (expanded.js); how wide each of the header's parts is
/// is `crate::header`'s, which fits them.
const GEAR_ICON: f64 = header::GEAR_ICON;
const TAB_ICON: f64 = header::TAB_ICON;
/// A tab is 26 px tall, its icon 10 px in, its name 6 px from the icon; the tabs 2 px apart (`.isle-tab`,
/// `.isle-tabs`).
const TAB_HEIGHT: f64 = header::TAB_HEIGHT;
const TAB_PADDING: f64 = header::TAB_PADDING;
const TAB_LABEL_GAP: f64 = header::TAB_LABEL_GAP;
const TAB_SPACING: f64 = header::TAB_SPACING;
/// A tab's icon: open, under the pointer, otherwise (TAB_OPACITY); its news dot (`.isle-tab-badge`).
const TAB_OPACITY: [f64; 3] = [1.0, 200.0 / 255.0, 140.0 / 255.0];
const TAB_BADGE: f64 = 6.0;
/// Between the header's clock and the gear, and between the day and the time (`.isle-header-clock`).
const HEADER_SPACING: f64 = header::SPACING;
/// The header's status items (the privacy dots, the music's bars, the ✦) stand this far apart (`.isle-header-status`),
/// the timer's ring this far before the date (`.isle-header-clock`).
const STATUS_SPACING: f64 = header::STATUS_SPACING;
const HEADER_RING: f64 = header::RING;
const HEADER_RING_LINE: f64 = 2.5;
const HEADER_BARS: f64 = 14.0;
/// The closed island's parts, as in the top bar (compact.js's SIZES.inBar and pillInBar): the cover's side and corner,
/// the bars' height, the timer's ring and a glyph, each side's gap to the clock.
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
        art: 18.0,
        art_radius: 5.0,
        bars: 14.0,
        ring: 18.0,
        bot: 15.5,
        glyph: 16.0,
        gap: 14.0,
        clock_side: 24.0,
    },
    Signs {
        art: 18.0,
        art_radius: 5.0,
        bars: 14.0,
        ring: 18.0,
        bot: 15.5,
        glyph: 16.0,
        gap: 14.0,
        clock_side: 24.0,
    },
];
/// The timer's ring on the closed island: its line, and how faint its track is (widgets.js's Ring).
const CLOSED_RING_LINE: f64 = 2.5;
const RING_TRACK: f64 = 0.18;
/// The room between the right end's two signs, when two activities share it; and between a call's glyph and its
/// length at the left.
const SIGN_GAP: f64 = 6.0;
const CALL_LENGTH_GAP: f64 = 2.0;

/// The hand in the closed island's ring: this much of the ring's width long, from its middle.
const RING_HAND: f64 = 0.24;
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
/// Pages slide this far as the tabs switch, for this long, `paced` (SLIDE_DISTANCE, SLIDE_DURATION).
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
    /// The timer: its ring (compact.js's Ring), a ring and never a pie.
    Ring,
    /// Notifications nobody has seen, when nothing else is on the left (compact.js's `isle-unseen-dot`).
    Dot,
    /// A call's green phone.
    Call,
}

/// How far round a closed island's sign a click still opens its page.
const SIGN_REACH: f64 = 5.0;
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
    /// The minutes left, in the timer's colour, beside its ring leading alone (compact.js's `_minutes`).
    Minutes,
    /// The assistant, at work on a request with the island closed: before any other sign there.
    Bot,
    /// The song's cover, a call leading.
    Cover,
    /// A call's muted microphone, red.
    MicOff,
    /// Sharing the Shelf with a phone: its dot alone in the end's square (compact.js, `.isle-privacy-dot.phone`).
    PhoneDot,
}

/// A split pill's capsules' signs, each with the middle of its circle.
type Capsules = [Option<(End, f64)>; 2];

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

/// A new sign on the closed island fades in over SIGN_IN (`_swap`); the clock and the song's title take each other's
/// place, the one coming in over CROSS_IN as the other goes over CROSS_OUT (`_crossfade`).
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
    /// How many letters the minutes left beside the ring had ("9m", "10m"): the island refits as they change.
    minutes: usize,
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
            minutes: 0,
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

/// Tabs switching: the page left, which way, since when and for how long.
struct Switch {
    from: Kind,
    forward: bool,
    started: Instant,
    length: Duration,
}

impl Switch {
    /// How far through it is at `now` (0 to 1).
    fn share(&self, now: Instant) -> f64 {
        (now.saturating_duration_since(self.started).as_secs_f64() / self.length.as_secs_f64())
            .min(1.0)
    }
}

pub struct Island {
    pub hwnd: HWND,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    body: SpriteVisual,
    surface: CompositionDrawingSurface,
    glass: SpriteVisual,
    mask: CompositionDrawingSurface,
    /// The look Settings has; `look` and `paint` are what is drawn (`settle_look`).
    wanted: Look,
    /// How light Settings has the glass (`glass_light`).
    light: u8,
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
    /// sliding in as it takes over from the one before (island.js's `_showView`).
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
    /// Where auto-hide last had the whole island: how far up (pixels, negative), and how faded.
    lifted: (f64, f64),
    /// The alert dragged aside to put it away, or gliding on out or back (alertSwipe.js).
    aside: Option<Aside>,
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
    pub(super) texts: Texts,
    icons: Icons,
    pub home: HomePage,
    pub music: Music,
    pub timer: TimerPage,
    pub notifications: NotificationsPage,
    pub reminders: RemindersPage,
    pub shelf: ShelfPage,
    pub calendar: CalendarPage,
    pub apps: AppsPage,
    pub devices: DevicesPage,
    pub usage: UsagePage,
    pub system: SystemPage,
    pub call: CallPage,
    pub wallpaper_panel: WallpaperPanel,
    /// The pages Settings leaves out (their names in `hidden-pages`).
    left_out: Vec<String>,
    /// The assistant's view, and whether the assistant is on (an AI to ask was found; its shortcut opens it).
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
    /// What can be clicked, as last drawn; how it answers the pointer; and how far down the view it is in was drawn
    /// (`Cx::shift`).
    targets: RefCell<Vec<(Rect, Action)>>,
    touches: RefCell<Touches>,
    shift: f64,
    /// What the pointer holds: where it was pressed, and what it is known by.
    holds: Option<(Rect, Spot)>,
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
    /// Without that blur (no graphics card, Windows 10), whether transparency is on: the glass then shows what is
    /// behind it unblurred, smoked.
    see_through: bool,
    /// The glass's outline as its brush reads it, whether that brush holds bright things down (`glass::brush`) and
    /// by what curve.
    mask_brush: CompositionSurfaceBrush,
    held: bool,
    curve: [f64; 3],
    backdrop: bool,
    /// Tucked away by auto-hide (`auto-hide`): drawn as nothing, a strip along the screen's top edge left to bring
    /// it back.
    pub tucked: bool,
    /// Opening straight from the small tab: the closed island's clock and icons are never drawn on the way.
    pub from_tab: bool,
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
    /// The minutes left beside a ring alone as last laid out (`countdown`): their words, the scale, the text and
    /// the room after its ink.
    countdown: RefCell<Option<(String, f64, Text, f64)>>,
    /// `shape_points`' figures: one for each of a split pill's capsules, one otherwise.
    shape_parts: Vec<i32>,
    /// Since when the closed island has rested split, its capsules parting from the first (island.js's
    /// `_partSplit`); none while it is one outline.
    split_since: Option<Instant>,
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
        // Without Windows' blur to give (no graphics card: a virtual machine, a remote session; Windows 10, whose
        // compositor gives a program's window none), the glass is its tinted solid.
        let software = graphics.software();
        let host = super::is_eleven();
        let curve = look::paint(settings.look).glass.map_or([1.0; 3], |tone| {
            [tone.curve, tone.top - tone.lo, tone.colour]
        });
        let held = (!software && host)
            .then(|| super::glass::brush(compositor, &mask_brush, curve.map(|c| c as f32)).ok())
            .flatten()
            .and_then(|(brush, held)| glass.SetBrush(&brush).ok().map(|()| held));
        let blurs = held.is_some();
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
            wanted: settings.look,
            light: settings.glass_light,
            aura,
            aura_surface,
            aura_for: None,
            bars,
            bar_surface,
            bars_dancing: false,
            bars_stopped: None,
            width: Spring::new(0.0, GENTLE),
            height: Spring::new(0.0, GENTLE),
            radius: Spring::new(0.0, GENTLE),
            shoulder: Spring::new(0.0, GENTLE),
            gap: Spring::new(0.0, GENTLE),
            state: State::Closed,
            scale: 0.0,
            room: (1, 1),
            // Settled with the first `place`.
            paint: look::paint_at(settings.look, settings.glass_light),
            look: settings.look,
            shape: settings.shape,
            hours,
            show_date: settings.show_date,
            now,
            texts: Texts::new(1.0),
            icons: Icons::default(),
            home: HomePage::default(),
            music: Music::default(),
            timer: TimerPage::default(),
            notifications: NotificationsPage::default(),
            reminders: RemindersPage::default(),
            shelf: ShelfPage::default(),
            calendar: CalendarPage::new(),
            apps: AppsPage::default(),
            devices: DevicesPage::default(),
            usage: UsagePage::default(),
            system: SystemPage::default(),
            call: CallPage::new(hwnd, settings.call_preview),
            wallpaper_panel: WallpaperPanel::default(),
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
            aside: None,
            lifted: (0.0, 1.0),
            closed_fx: ClosedFx::new(Instant::now()),
            animations: animations_on(),
            wheel_at: None,
            alerts: Alerts::default(),
            dots: Dots::default(),
            pointer: None,
            targets: RefCell::default(),
            touches: RefCell::default(),
            shift: 0.0,
            holds: None,
            header_bars_at: std::cell::Cell::new(None),
            region: Vec::new(),
            last_frame: None,
            until: None,
            hidden: false,
            blurs,
            backdrop: blurs && backdrop_on(),
            see_through: !blurs && backdrop_on(),
            mask_brush,
            held: held.unwrap_or(false),
            curve,
            tucked: false,
            from_tab: false,
            edge: false,
            monitor: None,
            display: RECT::default(),
            below: 0,
            last_drawn: None,
            region_box: None,
            shape_points: Vec::new(),
            shape_parts: Vec::new(),
            split_since: None,
            countdown: RefCell::new(None),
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
        let text = super::theme::text_scale();
        let scale = layout::scale(dpi, (width, height), text, layout::room(settings));
        self.display = rect;
        let home = (!settings.hidden_pages.iter().any(|page| page == "home"))
            .then(|| home_cards(settings));
        let (w, h) = layout::window(settings, (width / scale, height / scale), home.as_deref());
        let room = layout::pixels((w, h), scale, (width, height));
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
        self.wanted = settings.look;
        self.light = settings.glass_light;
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

    /// Hung under the toolbars other apps keep at the top of its display, a closed pill in their middle where it fits
    /// (`layout::below_bars`); at the top itself while something is `full` screen there, which they go under.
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

    /// The look that is drawn: the one Settings has; under a contrast theme, the theme's colours.
    fn settle_look(&mut self) {
        let wanted = self.wanted;
        // Under a contrast theme no glass: the theme's own colours (`look::contrast_paint`).
        if look::contrast().is_some() {
            self.look = Look::Black;
            self.paint = look::contrast_paint();
            return;
        }
        self.look = wanted;
        self.paint = look::paint_at(wanted, self.light);
        // The brush holds the curve of the look it was made for: Settings may have changed it.
        self.hold_glass();
    }

    /// Windows' blur behind the glass came or went (transparency effects, energy saver): without it the glass is
    /// its tinted solid.
    pub fn set_backdrop(&mut self, graphics: &Graphics, on: bool) {
        let see_through = !self.blurs && on;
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

    /// The glass's brush anew where the look asks another curve of it.
    fn hold_glass(&mut self) {
        let Some(curve) = self
            .paint
            .glass
            .map(|tone| [tone.curve, tone.top - tone.lo, tone.colour])
            .filter(|curve| self.held && *curve != self.curve)
        else {
            return;
        };
        if let Ok(compositor) = self.glass.Compositor()
            && let Ok((brush, true)) =
                super::glass::brush(&compositor, &self.mask_brush, curve.map(|c| c as f32))
            && self.glass.SetBrush(&brush).is_ok()
        {
            self.curve = curve;
        }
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
        self.music.trim_idle();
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
        if state == State::Closed && self.tucked && !self.edge && settings.small_tab {
            return layout::small_tab(settings.shape);
        }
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
        // Expanded Wallpaper Switcher grows smoothly while staying within the display's top area.
        if state == State::Open && self.wallpaper_panel.open {
            let height = self.display.bottom - self.display.top - 2 * self.below;
            let room = (f64::from(height) / self.scale - target.height).max(0.0);
            target.height += layout::WALLPAPER_GROWTH.min(room);
        } else if state == State::Open && self.page == Kind::Home {
            // Home a row of cards taller for each row past the first (`crate::home::rows`).
            target.height +=
                crate::home::rows_height(self.home_layout().2.len(), layout::PAGE_HEIGHT);
        }
        // The Timer's "More" a row taller.
        if state == State::Open && self.page == Kind::Timer {
            target.height += self.timer.growth();
        }
        // The Calendar page as tall as its time row or edit form needs, within the display's top half.
        if state == State::Open && self.page == Kind::Calendar {
            let page = &self.calendar;
            let small = if page.growth_reads_small() {
                self.texts
                    .line(
                        graphics,
                        "Date",
                        Style::Calendar(super::pages::calendar::Type::Small),
                    )
                    .map_or(14.0, |text| (text.height / self.scale).ceil())
            } else {
                0.0
            };
            let height = self.display.bottom - self.display.top - 2 * self.below;
            let room = f64::from(height) / self.scale / 2.0 - target.height;
            let grown = page.growth(small, room);
            page.grown.set(grown);
            target.height += grown;
        }
        if state == State::Open && self.page == Kind::Notifications && settings.tall_notifications {
            let height = self.display.bottom - self.display.top - 2 * self.below;
            let available = f64::from(height) / self.scale;
            let growth = layout::notification_growth(target.height, available);
            target.height += if settings.tall_notifications_fit {
                // As its cards need at the island's width, ending on the last whole one when they run on.
                let page = self.notifications.fitted_height(
                    graphics,
                    &self.texts,
                    self.scale,
                    target.width - 2.0 * PAGE_INSET,
                    (layout::PAGE_HEIGHT, layout::PAGE_HEIGHT + growth),
                );
                page - layout::PAGE_HEIGHT
            } else {
                growth
            };
        }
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
        // Whatever was dragged aside is back in its place in what shows next.
        self.aside = None;
        self.notifications.swipe_cancel();
        if self.left_out != settings.hidden_pages {
            self.left_out = settings.hidden_pages.clone();
            // The page on show left out: the first still there.
            if !self.available().contains(&self.page) {
                self.page = self.available()[0];
                self.switch = None;
            }
        }
        if state == State::Closed && self.state != State::Closed {
            self.from_tab = false;
        }
        self.state = state;
        self.last_settings = settings.clone();
        // At Settings' speed, what moves now too.
        crate::motion::set_motion_time(settings.motion_ms);
        for spring in [
            &mut self.width,
            &mut self.height,
            &mut self.radius,
            &mut self.shoulder,
            &mut self.gap,
        ] {
            spring.set_pace(gentle(crate::motion::pace()));
        }
        self.music.no_covers = !settings.album_covers;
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
        let up = ((self.tucked && !settings.small_tab) || self.edge) && state == State::Closed;
        // Hidden, there at once too: nothing moves unseen.
        let moves = self.animations && !self.hidden;
        if !moves {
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
        self.riding = moves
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
                Kind::Reminders | Kind::Home => self.reminders.animating(Instant::now()),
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
                || (self.wallpaper_panel.open && self.wallpaper_panel.moving(Instant::now()))
                || self.alert_moving()
                || self.aside.is_some_and(|aside| aside.glide.is_some())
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
                        Kind::System | Kind::Home => self.system.moving(Instant::now()),
                        Kind::Calendar => self.calendar.moving(Instant::now()),
                        Kind::Notifications => self.notifications.moving(Instant::now()),
                        _ => false,
                    })
                || self.shelf.animating())
    }

    /// The display's scale (its DPI over 96).
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The page on show (or last shown). Whether Windows gave the island its blur for Glass, and whether it blurs
    /// behind the island now (not with transparency effects off, energy saver on, or over Remote Desktop).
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
        let before = self.closed_state();
        self.assistant_busy = busy;
        // Its sign beside the clock, or none: another width.
        if self.state == State::Closed && before != self.closed_state() {
            self.go(graphics, self.state, settings);
        }
        self.draw(graphics)
    }

    /// The assistant usable or not (see `App::assistant_usable`); whether that changed.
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
        // As far at any speed: a faster spring pulls it back sooner.
        self.width.velocity += NUDGE_VELOCITY * crate::motion::pace();
    }

    /// Whether what shows counts the seconds (a song's times, the timer's time): drawn again each second, or
    /// every quarter second for a song's seekbar.
    pub fn ticking(&self) -> Option<Duration> {
        // Hidden, or tucked away out of sight: nothing ticks unseen.
        if self.hidden
            || (self.state == State::Closed && (self.tucked || self.lift.away(Instant::now())))
        {
            return None;
        }
        match self.state {
            State::Open => match self.page {
                Kind::Music if self.music.ticks() => self.music.next_tick(Instant::now()),
                // The Music card's seekbar and the Timer card's ring, whichever comes first.
                Kind::Home => [
                    self.music
                        .ticks()
                        .then(|| self.music.next_tick(Instant::now()))
                        .flatten(),
                    self.timer.ticks().then(|| self.next_second()),
                ]
                .into_iter()
                .flatten()
                .min(),
                Kind::Timer if self.timer.ticks() => Some(self.next_second()),
                // "resets in 12m": a minute at a time.
                Kind::Usage if self.usage.ticks() => Some(Duration::from_secs(60)),
                Kind::Call => self.call.next_tick(),
                Kind::Music | Kind::Timer => None,
                kind => self.page_ticks(kind).then_some(Duration::from_secs(1)),
            },
            State::Closed
                if (self.closed_state().0 == Lead::Ring
                    || self.closed_state().1 == End::Ring
                    || self.closed_state().2.is_some_and(|(second, third)| {
                        second == End::Ring || third == Some(End::Ring)
                    }))
                    && self.timer.ticks() =>
            {
                // The time left beside it changes on the second, which comes first.
                let minutes = self
                    .timer
                    .view
                    .as_ref()
                    .filter(|_| self.closed_state().1 == End::Minutes)
                    .and_then(|view| crate::timer::time_left(view, now_ms()).1)
                    .map(|ms| Duration::from_millis(ms as u64));
                let ring = minutes.map_or(RING_REFRESH, |at| at.min(RING_REFRESH));
                Some(self.call_tick().map_or(ring, |call| call.min(ring)))
            }
            State::Closed => self.call_tick(),
            _ => None,
        }
    }

    /// Until a leading call's length on the closed island turns its next second.
    fn call_tick(&self) -> Option<Duration> {
        (self.closed_state().0 == Lead::Call)
            .then(|| self.call.next_tick())
            .flatten()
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
        if self.switch.as_ref().is_some_and(|s| s.share(now) >= 1.0) {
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
            && matches!(self.page, Kind::System | Kind::Home)
            && self.system.moving(now)
        {
            "system"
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

    /// Whether what is left of its motion can't be told from rest: a pixel or so (island.js's `nearRest`).
    pub fn near_rest(&self) -> bool {
        [
            &self.width,
            &self.height,
            &self.radius,
            &self.shoulder,
            &self.gap,
        ]
        .iter()
        .all(|spring| (spring.value - spring.target).abs() <= 1.5)
    }

    /// Hidden while something is full screen, or shown again. Hidden, no frame is drawn: what still moves is put where
    /// it goes, or it would stop half-way and show so when the island is back (closing as a screenshot's own full
    /// screen comes over it). The bars stop dancing unseen; shown again they dance
    /// if a song plays, as they would have had nothing hidden them (a song that started or changed while hidden
    /// left them at rest, flat, for as long as it played).
    pub fn set_hidden(&mut self, hidden: bool) {
        if hidden && !self.hidden {
            let now = Instant::now();
            for spring in [
                &mut self.width,
                &mut self.height,
                &mut self.radius,
                &mut self.shoulder,
                &mut self.gap,
            ] {
                spring.reset(spring.target);
            }
            self.views.put(self.views.shown, now);
            self.lift = Lift::put(self.lift.up, now);
            self.alert_left = None;
        }
        self.hidden = hidden;
        self.dance();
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
        let before = self.closed_state();
        self.music.playing = playing;
        if before != self.closed_state() || self.state == State::Open {
            // The cover and the bars beside the clock, or none: another width; open, the header's bars.
            self.go(graphics, self.state, settings);
        }
        self.dance();
        self.draw(graphics)
    }

    /// A copy of the island on another display (Settings → Display → All displays, mirror.js) made to show what
    /// `island` shows closed, or its alert (a copy never opens: pointing at it brings the island there).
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
        if self.music.no_covers != island.music.no_covers {
            self.music.no_covers = island.music.no_covers;
            changed = true;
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
        let before = self.closed_state();
        let ring = self.header_ring();
        self.timer.set(view, config);
        if before != self.closed_state()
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

    /// Whether what `kind`'s page holds is on screen: its page, or its card on Home.
    pub fn shows_data(&self, kind: Kind) -> bool {
        match self.showing() {
            Some(page) if page == kind => true,
            Some(Kind::Home) => self.home_cards().contains(&kind),
            _ => false,
        }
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
        let before = self.closed_state();
        let page_was = self.page;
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
        if before != self.closed_state() || self.page != page_was {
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
            self.alert_seen();
            self.go(graphics, State::Alert, settings);
        }
        now
    }

    /// A notification's alert came on show: seen, its dot out. Not before: one that waited and was dropped (the
    /// island opened, or a summary took its place) is still unread on the page.
    fn alert_seen(&self) {
        let shown = self.alerts.shown.as_ref();
        if let Some(id) = shown
            .filter(|alert| alert.key == super::notifications::KEY)
            .and_then(|alert| alert.id.parse().ok())
        {
            self.notifications.list.borrow_mut().see(id);
        }
    }

    /// The alert on show is done: the next, or closed.
    pub fn alert_done(&mut self, graphics: &Graphics, settings: &Settings) -> Option<u32> {
        if self.state != State::Alert {
            self.alerts.clear();
            return None;
        }
        match self.alerts.next().map(|a| a.millis) {
            Some(millis) => {
                self.alert_seen();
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
        self.wallpaper_panel.open = false;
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
                length: paced(SLIDE),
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

    /// Horizontal wheel or touchpad gesture (`WM_MOUSEHWHEEL`): routed to the open Wallpaper quick
    /// switcher carousel before falling through to Shelf.
    pub fn hwheel(&mut self, delta: i32, x: i32, y: i32) -> bool {
        if self.state == State::Open && self.wallpaper_panel.open {
            return self.wallpaper_panel.wheel(
                delta,
                true,
                f64::from(x),
                f64::from(y),
                Instant::now(),
            );
        }
        false
    }

    /// The wheel over the page settled on screen: whether a list on it scrolled (drawn again by the caller).
    fn page_wheel(&mut self, delta: i32, x: f64, y: f64) -> bool {
        if self.wallpaper_panel.open {
            return self
                .wallpaper_panel
                .wheel(delta, false, x, y, Instant::now());
        }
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

    /// The pointer holds `pressed`, or nothing now: that goes down, and comes back once let go or the pointer is off
    /// it. Told after every message, it draws only when that changed.
    pub fn hold(&mut self, pressed: Option<&(Rect, Action)>) {
        let holds = pressed.map(|(rect, action)| match self.holds {
            Some((held, spot)) if held == *rect => (held, spot),
            _ => {
                let header = self.header_top() + HEADER * self.scale;
                let spot = match action {
                    // It widens as it opens (Home's cards, below it, open their pages too).
                    Action::Tab(kind) if rect.y - self.shift < header => tab_spot(*kind, 0),
                    Action::Notifications(Ask::Open(id)) => card_spot(*id),
                    _ => Rect::new(rect.x, rect.y - self.shift, rect.w, rect.h).spot(),
                };
                (*rect, spot)
            }
        });
        self.holds = holds;
        let over =
            holds.is_some_and(|(rect, _)| self.pointer.is_some_and(|(x, y)| rect.contains(x, y)));
        let spot = holds.map(|(_, spot)| spot);
        let changed = self.touches.borrow_mut().hold(spot, over, Instant::now());
        if changed {
            self.animate_for(LAST_FRAME);
        }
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
            && (self.closed_bars() || (self.state == State::Open && self.header_music()))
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

    /// A bar's dance, as the GNOME bars bounce (widgets.js's `_bounce`): to a height between a quarter of the tallest
    /// and all of it, over 180 to 400 ms, eased in and out (sine), then to another, and so on.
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

    /// The outline as it is now, in window pixels. Whether a point in the window's pixels is on the island's shape as
    /// drawn now (not the box the window may take while it springs).
    pub fn contains(&self, x: i32, y: i32) -> bool {
        if self.shape_points.len() < 3 {
            return false;
        }
        unsafe {
            let region = if self.shape_parts.len() > 1 {
                CreatePolyPolygonRgn(self.shape_points.as_ptr(), &self.shape_parts, WINDING)
            } else {
                CreatePolygonRgn(&self.shape_points, WINDING)
            };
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
        // Home near the display's width: the springs' overshoot is held at the window's edges.
        let most =
            f64::from(self.room.0) / self.scale.max(0.1) - 2.0 * self.shoulder.value.max(0.0);
        let mut outline = layout::outline(
            self.width.value.max(0.0).min(most),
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
        );
        // A split pill's capsules only at rest (island.js's `_splitEnd` waits for every spring), parting from the
        // first since (`_partSplit`): the island morphs, opens and alerts as one outline.
        if let Some(since) = self.split_since {
            // A circle: as wide as the pill's body is tall.
            let diameter = outline
                .pill
                .map(|(top, _)| (outline.bottom - top).round())
                .unwrap_or(0.0);
            let next = self
                .closed_split()
                .map_or(0, |(_, third)| 1 + usize::from(third.is_some()));
            let parted = if self.animations {
                layout::split_parted(Instant::now().saturating_duration_since(since))
            } else {
                1.0
            };
            outline.split = layout::split(
                self.shape,
                self.last_settings.split_pills,
                next,
                diameter,
                self.scale,
                parted,
            )
            .filter(|split| outline.right - outline.left > split.width() + diameter);
        }
        outline
    }

    /// Whether the closed island rests split: since when, its capsules then parting over SPLIT_PART (drawn each
    /// frame meanwhile); none as soon as anything moves.
    fn sync_split(&mut self, now: Instant) {
        let rested = self.state == State::Closed
            && self.closed_split().is_some()
            && [
                &self.width,
                &self.height,
                &self.radius,
                &self.shoulder,
                &self.gap,
            ]
            .iter()
            .all(|spring| spring.settled());
        match (rested, self.split_since) {
            (false, _) => self.split_since = None,
            (true, None) => {
                self.split_since = Some(now);
                if self.animations {
                    self.animate_until(now + layout::SPLIT_PART);
                }
            }
            (true, Some(_)) => {}
        }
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
        // The Calendar's title took or gave back a line as it was drawn: the island grows or shrinks for it.
        if self.state == State::Open && self.page == Kind::Calendar && self.calendar.refit() {
            let settings = self.last_settings.clone();
            self.go(graphics, self.state, &settings);
        }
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
    /// times change, so only their strip is drawn again, the rest of the island left as the last drawing made it.
    pub fn tick(&mut self, graphics: &Graphics) -> Result<()> {
        let settled = !self.hidden
            && self.state == State::Open
            && self.switch.is_none()
            && crate::header::tick_draws_strip_only(self.header_ring() && self.timer.ticks());
        let strip = match self.page {
            Kind::Music if settled && !self.music.wide() => self.music.progress_strip(),
            // Home with the timer running draws whole: its card's ring counts too.
            Kind::Home if settled && !self.timer.ticks() => self.home.progress_strip(),
            _ => None,
        };
        self.tick_only = strip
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
        self.sync_split(now);
        let outline = self.outline();
        let paint = self.paint;
        let glass = self.look.translucent();
        let backdrop = self.backdrop;
        let see_through = self.see_through;
        let held = self.held;
        let pill_on_black = !glass && self.shape == Shape::Pill;
        let scale = self.scale;
        let (.., bottom) = outline.bounds();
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
        let (lead, end, second) = self.closed_state();
        self.targets.borrow_mut().clear();
        self.touches.borrow_mut().begin(now, !self.animations);
        self.shift = views
            .iter()
            .find(|&&(.., current)| current)
            .map_or(0.0, |&(_, _, shift, _)| shift);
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
                    // was; held down by the brush already where it holds bright things down.
                    let span = if held { 1.0 } else { tone.span };
                    let _ = paint::fill(context, &shape, color(0.0, 0.0, 0.0, 1.0 - span));
                    let _ = paint::fill(context, &shape, color(1.0, 1.0, 1.0, tone.lo));
                    let [r, g, b, a] = paint.fill;
                    let _ = paint::fill(context, &shape, color(r, g, b, a));
                    // Light falling in from the top, gone by the middle of the island.
                    let top = outline.pill.map(|(gap, _)| gap).unwrap_or(0.0);
                    let _ = paint::sheen(context, &shape, paint.sheen, top, (top + bottom) / 2.0);
                }
                Some(_) if see_through => {
                    // No graphics card, so no blur, but transparency on: smoked glass, what is behind it showing
                    // through dimmed.
                    let [r, g, b] = paint.solid;
                    let _ = paint::fill(context, &shape, color(r, g, b, paint.haze));
                    let top = outline.pill.map(|(gap, _)| gap).unwrap_or(0.0);
                    let _ = paint::sheen(context, &shape, paint.sheen, top, (top + bottom) / 2.0);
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
            if paint.light > 0.0 {
                let _ = paint::glass_edge(context, &outline, paint.light, scale);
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
                touches: &self.touches,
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
                        State::Closed
                            if self.from_tab || (self.tucked && self.last_settings.small_tab) => {}
                        State::Closed => {
                            // The split only once the island rests as its capsule pair (`_splitEnd`); the
                            // closed view's outline then parts as the frame's does.
                            let mut at = at;
                            at.split = outline.split;
                            self.draw_closed(
                                &cx(alpha, false, shift),
                                &at,
                                closed_height * scale,
                                (lead, end, second),
                                now_ms,
                            );
                            // Its signs and bars are in the first capsule: the second one is not part of `at`.
                            if let Some(split) = at.split.take() {
                                at.right -= split.width();
                            }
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
                                let (cover, logo) = match &shown.lead {
                                    alert::Lead::App(app) => {
                                        (self.notifications.logo(context, app), None)
                                    }
                                    // Only the song the alert is about: never the one before's, or the next's.
                                    alert::Lead::Song { app, .. } => (
                                        self.music
                                            .playing
                                            .as_ref()
                                            .filter(|p| p.song.title == shown.title)
                                            .and_then(|_| self.music.cover(context)),
                                        // Covers off: the plain music sign, not the player's logo as a cover.
                                        self.music
                                            .logo(context, app)
                                            .filter(|_| !self.music.no_covers),
                                    ),
                                    _ => (self.music.cover(context), None),
                                };
                                let drawn = alert::draw(
                                    &cx(alpha, live, shift),
                                    shown,
                                    body,
                                    cover.as_ref(),
                                    logo.as_ref(),
                                );
                                if current {
                                    holes = Some(drawn);
                                }
                            }
                        }
                        State::Open => {
                            // On its way to another width the header's sides stay at the island's, so what is in it
                            // moves as the edges do.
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
                            if self.wallpaper_panel.open {
                                self.wallpaper_panel.draw(&cx(alpha, live, shift), area);
                            } else {
                                match &self.switch {
                                    Some(switch) => {
                                        let t = ease_out(switch.share(now));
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
                                        translated(
                                            context,
                                            way * distance * (1.0 - t),
                                            0.0,
                                            || {
                                                self.draw_page(
                                                    &cx(alpha * t, false, shift),
                                                    self.page,
                                                    area,
                                                    now_ms,
                                                );
                                            },
                                        );
                                    }
                                    None => self.draw_page(
                                        &cx(alpha, live, shift),
                                        self.page,
                                        area,
                                        now_ms,
                                    ),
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
        // What answers a touch is still on its way: drawn on until it settles.
        let settles = self.touches.borrow().end(now);
        if let Some(end) = settles {
            self.animate_until(end);
        }
        // The shape as it was: the glass's mask too (a tick's strip changes nothing of it).
        if glass && backdrop && !(strip.is_some() && self.masked == Some(around)) {
            let part = self.part(around, self.masked);
            graphics.draw_part(&self.mask, Some(part), |context| {
                let _ = paint::glass_mask(context, &outline, scale);
            })?;
            self.masked = Some(around);
        }
        let away = self.state == State::Closed && (self.tucked || self.lift.away(now));
        self.place_bars(graphics, closed_at, closed_height * scale, open_shown, away)?;
        let lit = self.lit(holes, now);
        self.light(graphics, &outline, lit);
        self.clip(&outline);
        // Auto-hide: drawn up into the screen's edge by as much of its height (whole pixels), faded.
        let (lift, opacity) = self.lift.at(now);
        self.lifted = (-(lift * bottom.ceil()).round(), opacity);
        self.place_root(now);
        Ok(())
    }

    /// The whole island where auto-hide has it, and as far aside, faded, as its alert is dragged: only its place
    /// and opacity, nothing drawn again.
    fn place_root(&self, now: Instant) {
        let (x, width) = self
            .aside
            .map(|aside| (aside.at(now), aside.width))
            .unwrap_or((0.0, 1.0));
        let _ = self.root.SetOffset(Vector3 {
            x: x.round() as f32,
            y: self.lifted.0 as f32,
            z: 0.0,
        });
        let faded = crate::notifications::swipe_opacity(x, width);
        // Gone out: faded the rest of the way.
        let out = self
            .aside
            .and_then(|aside| aside.glide)
            .filter(|glide| glide.out)
            .map(|glide| 1.0 - glide.share(now))
            .unwrap_or(1.0);
        let _ = self.root.SetOpacity((self.lifted.1 * faded * out) as f32);
    }

    /// Whether the alert on show may be dragged aside: one that passes, not one that asks for an answer.
    pub fn alert_drags(&self) -> bool {
        self.state == State::Alert
            && !self.hidden
            && self.aside.is_none_or(|aside| aside.glide.is_none())
            && self
                .alerts
                .shown
                .as_ref()
                .is_some_and(|alert| alert.decision.is_none())
    }

    /// The alert follows the pointer `x` pixels aside (either way).
    pub fn aside_to(&mut self, x: f64) {
        let width = (self.width.value * self.scale).max(1.0);
        self.aside = Some(Aside {
            x,
            width,
            glide: None,
        });
        self.place_root(Instant::now());
    }

    /// Let go at `now`: far enough it slides on out (true), short of that it comes back, a little past its place.
    pub fn aside_let_go(&mut self, now: Instant) -> bool {
        let Some(aside) = self.aside.as_mut().filter(|aside| aside.glide.is_none()) else {
            return false;
        };
        let out = crate::notifications::swiped_out(
            aside.x,
            aside.width,
            crate::notifications::ALERT_SHARE,
        );
        aside.glide = Some(Glide {
            from: aside.x,
            since: now,
            out,
            moves: self.animations,
        });
        out
    }

    /// Whether the alert let go has arrived at `now`: out (true) or back in its place (false). Back, it is in its
    /// place for good; out, it stays away until `aside_reset` (its alert is put away first).
    pub fn aside_arrived(&mut self, now: Instant) -> Option<bool> {
        let glide = self.aside?.glide.filter(|glide| glide.share(now) >= 1.0)?;
        if !glide.out {
            self.aside_reset();
        }
        Some(glide.out)
    }

    /// The island back in its place at once: the alert went by itself, the drag was broken off.
    pub fn aside_reset(&mut self) {
        if self.aside.take().is_some() {
            self.place_root(Instant::now());
        }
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

    /// The light along the alert's edges, when it has one (an agent's ask, or done): drawn over the shape, round its
    /// buttons; one waiting on an answer breathes a few times, by the compositor alone (island.js's `breathing`).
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
            Kind::Home => self.home.draw(
                cx,
                area,
                &self.home_layout(),
                &home::Sources {
                    music: &self.music,
                    timer: &self.timer,
                    notifications: &self.notifications,
                    reminders: &self.reminders,
                    calendar: &self.calendar,
                    apps: &self.apps,
                    devices: &self.devices,
                    usage: &self.usage,
                    system: &self.system,
                    now_ms,
                },
            ),
            Kind::Music => self.music.draw(cx, area),
            Kind::Timer => {
                // To the second, whatever the clock shows: when a phase ends is rounded from it.
                let time = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
                let at = Moment {
                    hour: u32::from(time.wHour),
                    minute: u32::from(time.wMinute),
                    second: u32::from(time.wSecond),
                    ..self.now
                };
                self.timer.draw(cx, area, now_ms, at, self.hours.twelve)
            }
            Kind::Notifications => self.notifications.draw(cx, area),
            Kind::Reminders => self.reminders.draw(cx, area),
            Kind::Shelf => self.shelf.draw(cx, area),
            Kind::Calendar => self.calendar.draw(cx, area, self.hours.twelve),
            Kind::Apps => self.apps.draw(cx, area),
            Kind::Devices => self.devices.draw(cx, area),
            Kind::Usage => self.usage.draw(cx, area),
            Kind::System => self.system.draw(cx, area),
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
                Kind::Home | Kind::Music | Kind::Timer => true,
                Kind::Notifications => self.notifications.available(),
                Kind::Reminders => self.reminders.available(),
                Kind::Shelf => self.shelf.available(),
                Kind::Calendar => self.calendar.available(),
                Kind::Apps => self.apps.available(),
                Kind::Devices => self.devices.available(),
                Kind::Usage => self.usage.available(),
                Kind::System => self.system.available(),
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

    /// The pages Home has a card for: those picked in Settings → Pages → Home whose tab is on (Music's with a track),
    /// in the tabs' order; all of them, in as few rows as fit, unless the display's height runs out first.
    pub fn home_cards(&self) -> Vec<Kind> {
        self.home_layout().0
    }

    /// Home's cards, the island's width for them, and how many go in each row (`crate::home::rows`).
    fn home_layout(&self) -> (Vec<Kind>, f64, Vec<usize>) {
        let mut cards: Vec<Kind> = self
            .available()
            .into_iter()
            .filter(|kind| !matches!(kind, Kind::Home | Kind::Call | Kind::Shelf))
            .filter(|kind| *kind != Kind::Music || self.music.playing.is_some())
            .filter(|kind| {
                kind.order_name().is_some_and(|name| {
                    self.last_settings
                        .home_cards
                        .iter()
                        .any(|picked| picked == name)
                })
            })
            .collect();
        let widths: Vec<[f64; 2]> = cards.iter().map(|&kind| home::widths(kind)).collect();
        let (width, counts) =
            crate::home::rows(&widths, 0.0, self.home_widest(), self.home_most_rows());
        cards.truncate(counts.iter().sum());
        (cards, width, counts)
    }

    /// How many rows of Home's cards the display's height allows (`home::room`).
    fn home_most_rows(&self) -> usize {
        let height = f64::from(self.display.bottom - self.display.top - 2 * self.below)
            / self.scale.max(0.1);
        let open = layout::target(State::Open, &self.last_settings, 0.0).height;
        crate::home::most_rows(crate::home::room(height, open), layout::PAGE_HEIGHT)
    }

    /// The widest Home may make the island on its display, open, in CSS pixels: within the display, and within
    /// its window (`place`).
    fn home_widest(&self) -> f64 {
        let scale = self.scale.max(0.1);
        let display = f64::from(self.display.right - self.display.left) / scale;
        let shoulder = if self.shape == Shape::Pill {
            0.0
        } else {
            layout::OPEN_SHOULDER
        };
        let window = f64::from(self.room.0) / scale - 2.0 * shoulder;
        crate::home::widest(display, shoulder).min(2.0 * (window / 2.0).floor())
    }

    /// Whether `kind`'s page counts the seconds while open.
    fn page_ticks(&self, kind: Kind) -> bool {
        match kind {
            Kind::Home => self.music.ticks() || self.timer.ticks(),
            Kind::Music => self.music.ticks(),
            Kind::Timer => self.timer.ticks(),
            Kind::Notifications => self.notifications.ticks(),
            Kind::Reminders => self.reminders.ticks(),
            Kind::Shelf => self.shelf.ticks(),
            Kind::Calendar => self.calendar.ticks(),
            Kind::Apps => self.apps.ticks(),
            Kind::Devices => self.devices.ticks(),
            Kind::Usage => self.usage.ticks(),
            Kind::System => self.system.ticks(),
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

    /// The bars at the closed island's right end, faded with the clock, while a song is on and nothing else takes that
    /// end.
    fn place_bars(
        &self,
        graphics: &Graphics,
        closed: Option<(crate::shape::Outline, f64, f64)>,
        closed_bottom: f64,
        open_shown: f64,
        away: bool,
    ) -> Result<()> {
        let scale = self.scale;
        // The closed island's, while its view shows; else the header's, while the open view does.
        let closed = closed.filter(|&(_, alpha, _)| alpha > 0.0 && self.closed_bars());
        let header = self
            .header_bars_at
            .get()
            .filter(|_| closed.is_none() && open_shown > 0.0);
        let (start, middle, height, opacity) = if let Some((outline, alpha, shift)) = &closed {
            let top = outline.pill.map(|(gap, _)| gap).unwrap_or(0.0);
            let row = self.bars_row();
            let right = self.closed_ends(graphics)[1].0;
            // Before the ring and the room between them, when the two share the end.
            let after = if self.closed_before() == Some(End::Bars) {
                (self.signs().art + SIGN_GAP) * scale
            } else {
                0.0
            };
            (
                outline.right - right - self.dots_room() - after - row,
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
        // While the shape springs (opening, closing, growing for an alert): a box round where it is and where it goes,
        // set once and kept while the shape stays inside it, rather than the shape anew each frame.
        let springing = ![
            &self.width,
            &self.height,
            &self.radius,
            &self.shoulder,
            &self.gap,
        ]
        .iter()
        .all(|s| s.settled());
        let polys: Vec<Vec<POINT>> = if tucked {
            // Tucked away, the pointer reaching the screen's top edge above it brings it back: a strip there is
            // all the window takes, 2 px tall, as wide as the island was.
            let strip = (2.0 * self.scale).round().max(1.0) as i32;
            let (left, right) = (outline.left.round() as i32, outline.right.round() as i32);
            vec![
                [(left, 0), (right, 0), (right, strip), (left, strip)]
                    .into_iter()
                    .map(|(x, y)| POINT { x, y })
                    .collect(),
            ]
        } else {
            let grown = |o: &crate::shape::Outline| crate::shape::Outline {
                left: o.left - 1.0,
                right: o.right + 1.0,
                bottom: o.bottom + 1.0,
                radius: o.radius + 1.0,
                // A pill's gap above it is its own too, up to the screen's edge: a pointer slammed to the top
                // over it opens it, and resting there keeps it open.
                pill: None,
                shoulder: if o.pill.is_some() { 0.0 } else { o.shoulder },
                split: None,
            };
            match outline.split {
                // The capsules, each grown a pixel: the gaps between them are not the island's (the pointer's
                // click in one goes through), hovering any is hovering the island.
                Some(_) => outline
                    .pieces()
                    .map(|(l, r)| {
                        crate::shape::Outline {
                            left: l - 1.0,
                            right: r + 1.0,
                            bottom: outline.bottom + 1.0,
                            radius: f64::MAX,
                            pill: Some((-1.0, f64::MAX)),
                            shoulder: 0.0,
                            split: None,
                        }
                        .points(6)
                    })
                    .collect::<Vec<_>>(),
                None => vec![grown(outline).points(6)],
            }
            .into_iter()
            .map(|poly| {
                poly.into_iter()
                    .map(|(x, y)| POINT {
                        x: x.round() as i32,
                        y: y.round() as i32,
                    })
                    .collect()
            })
            .collect()
        };
        self.shape_parts = polys.iter().map(|poly| poly.len() as i32).collect();
        self.shape_points = polys.into_iter().flatten().collect();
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
                // From the screen's edge for a pill too (its gap above is its own).
                if outline.pill.is_some() {
                    0
                } else {
                    a.1.min(z.1).max(0.0).floor() as i32
                },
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
            // A split pill's capsules, the gaps between them not the island's; else the one polygon.
            let region = if self.shape_parts.len() > 1 {
                CreatePolyPolygonRgn(points.as_ptr(), &self.shape_parts, WINDING)
            } else {
                CreatePolygonRgn(&points, WINDING)
            };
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

    /// How far in from its end each closed sign sits, in pixels (`layout::closed_inset`).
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
        let px = |v: f64| v * self.scale;
        layout::closed_inset(
            px(body),
            px(corner),
            px(signs.art).round(),
            px(signs.art_radius),
        )
    }

    /// What the closed island shows beside its clock (compact.js's `_refresh`): the first of the music and the timer
    /// leads at the left; at the right, the next one's sign, else what goes with the first.
    fn closed_shows(&self) -> (Lead, End) {
        let (lead, end) = self.closed_activity();
        // The assistant at work takes the right end before any activity's sign (compact.js's `_refresh`).
        if self.assistant_busy {
            (lead, End::Bot)
        } else {
            (lead, end)
        }
    }

    /// The second and third activities' signs for capsules of their own, with Split pills on the pill shape
    /// (compact.js's `_secondary` and `_tertiary`): the activities after the leading one, in order — a call's.
    fn closed_split(&self) -> Option<(End, Option<End>)> {
        if self.shape != Shape::Pill || !self.last_settings.split_pills || self.tucked {
            return None;
        }
        let music =
            self.music.playing.is_some() && !self.left_out.iter().any(|page| page == "music");
        let timer = self
            .timer
            .view
            .as_ref()
            .is_some_and(|v| v.phase != Phase::Idle);
        match (self.call.view.is_some(), music, timer) {
            (true, true, true) => Some((End::Cover, Some(End::Ring))),
            (true, true, false) => Some((End::Cover, None)),
            (true, false, true) | (false, true, true) => Some((End::Ring, None)),
            _ => None,
        }
    }

    /// The closed island's ends, and the next activities' capsule signs if they split off: the right end then
    /// keeps the first activity's companion (compact.js's `right` falls back to bars or the muted microphone).
    fn closed_state(&self) -> (Lead, End, Option<(End, Option<End>)>) {
        let (lead, end) = self.closed_shows();
        let Some(split) = self.closed_split() else {
            return (lead, end, None);
        };
        if self.assistant_busy {
            return (lead, end, Some(split));
        }
        let right = match lead {
            Lead::Cover => End::Bars,
            Lead::Call if self.call.view.as_ref().is_some_and(|c| c.muted) => End::MicOff,
            _ => End::Nothing,
        };
        (lead, right, Some(split))
    }

    /// The sign before the right end's, when two activities share that end in one island: the song's bars before
    /// the timer's ring; a call leading, its muted microphone or the song's cover before the ring, the cover before
    /// the muted microphone.
    fn closed_before(&self) -> Option<End> {
        let (lead, end, split) = self.closed_state();
        if split.is_some() {
            return None;
        }
        let music =
            self.music.playing.is_some() && !self.left_out.iter().any(|page| page == "music");
        let muted = self.call.view.as_ref().is_some_and(|c| c.muted);
        match (lead, end) {
            (Lead::Cover, End::Ring) => Some(End::Bars),
            (Lead::Call, End::Ring) if muted => Some(End::MicOff),
            (Lead::Call, End::Ring | End::MicOff) if music => Some(End::Cover),
            _ => None,
        }
    }

    /// Whether the song's bars show on the closed island: at its right end, or before the ring there.
    fn closed_bars(&self) -> bool {
        self.closed_state().1 == End::Bars || self.closed_before() == Some(End::Bars)
    }

    /// The bars' row on the closed island, in pixels.
    fn bars_row(&self) -> f64 {
        BAR_REST.len() as f64 * BAR_WIDTH * self.scale
            + (BAR_REST.len() - 1) as f64 * BAR_SPACING * self.scale
    }

    /// A call's length beside its glyph while it leads the closed island.
    fn call_length(&self, now: Instant) -> Option<String> {
        let call = self.call.view.as_ref()?;
        (self.closed_state().0 == Lead::Call).then(|| {
            crate::timer::clock(now.saturating_duration_since(call.since).as_millis() as i64)
        })
    }

    /// The room the call's length takes after its glyph, as wide as its widest digits (and the gap before it).
    fn call_length_room(&self, graphics: &Graphics) -> f64 {
        self.call_length(Instant::now())
            .and_then(|words| {
                self.texts
                    .line(graphics, &clock::steady(&words), Style::Countdown)
                    .ok()
            })
            .map_or(0.0, |text| CALL_LENGTH_GAP * self.scale + text.width)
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
        // A call leads (the recording's place, which Windows' island has no part for); at the right the timer's ring,
        // else its muted microphone, else the song's cover (`closed_before` has the one before it).
        if let Some(call) = &self.call.view {
            let end = if timer {
                End::Ring
            } else if call.muted {
                End::MicOff
            } else if music {
                End::Cover
            } else {
                End::Nothing
            };
            return (Lead::Call, end);
        }
        match (music, timer) {
            (true, true) => (Lead::Cover, End::Ring),
            (true, false) => (Lead::Cover, End::Bars),
            (false, true) => (Lead::Ring, End::Minutes),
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

    /// Whether Windows' Do Not Disturb is on: the closed island's moon.
    fn quiet(&self) -> bool {
        self.echo.map_or(self.notifications.dnd, |echo| echo.quiet)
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
        // Turned off in Settings: it takes no room, the island is as small as what is left.
        if self.closed_fx.clock_shown.to == 0.0 {
            return Ok(0.0);
        }
        let (time, meridiem) = self.hours.time(self.now);
        let gap = CLOCK_ROW_SPACING * self.scale;
        // As wide as its widest digits: the island holds its width as the seconds (or minutes) change.
        let mut width = self
            .texts
            .line(graphics, &clock::steady(&time), Style::Clock)?
            .width;
        if !meridiem.is_empty() {
            width += gap
                + self
                    .texts
                    .line(graphics, meridiem, Style::ClockSmall)?
                    .width;
        }
        // The day before the time beside an activity too (compact.js's `_fit`): the island widens for it.
        if self.show_date {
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

    /// The closed island's two ends as (inset, content width) in pixels (`layout::closed_width`): at the left the
    /// lead's square; at the right the end's sign (the minutes' slot, the bars' row) and the privacy dots after it.
    fn closed_ends(&self, graphics: &Graphics) -> [(f64, f64); 2] {
        let scale = self.scale;
        let signs = self.signs();
        let art = signs.art * scale;
        let inset = self.closed_inset();
        let in_square = |ink: f64| Some(((art - ink) / 2.0).max(0.0));
        let (lead, end, _) = self.closed_state();
        let left = match lead {
            Lead::Nothing => (inset, 0.0),
            Lead::Cover => (inset, art),
            Lead::Ring => (layout::end_inset(inset, Some(0.0), scale), art),
            Lead::Call => (
                layout::end_inset(inset, in_square(signs.glyph * scale), scale),
                art + self.call_length_room(graphics),
            ),
            Lead::Dot => (
                layout::end_inset(inset, in_square(UNSEEN_DOT * scale), scale),
                art,
            ),
        };
        let bars = self.bars_row();
        let (sign, ink) = match end {
            End::Nothing => (0.0, Some(0.0)),
            End::Minutes => (self.minutes_slot(self.countdown_width(graphics)), Some(0.0)),
            End::Bars => (art.max(bars), Some(0.0)),
            End::Ring => (art, Some(0.0)),
            End::Cover => (art, None),
            End::MicOff => (art, in_square(signs.glyph * scale)),
            End::Bot => (art, in_square(signs.bot * scale)),
            End::PhoneDot => (art, in_square(7.0 * scale)),
        };
        let sign = sign
            + match self.closed_before() {
                Some(End::Bars) => bars + SIGN_GAP * scale,
                Some(_) => art + SIGN_GAP * scale,
                None => 0.0,
            };
        let dots = self.dots.width() * scale;
        let right = if dots > 0.0 && sign > 0.0 {
            // The dots last, at the end.
            (
                layout::end_inset(inset, Some(0.0), scale),
                sign + self.dots_room(),
            )
        } else if dots > 0.0 {
            // Alone, in the middle of a sign's square (or of their own width, past it).
            let square = art.max(dots);
            (
                layout::end_inset(inset, Some((square - dots) / 2.0), scale),
                square,
            )
        } else if sign > 0.0 {
            (layout::end_inset(inset, ink, scale), sign)
        } else {
            (inset, 0.0)
        };
        [left, right]
    }

    /// The page of the closed island's sign at `x` (the window's pixels), the sign and SIGN_REACH round it: the
    /// ring or the time left the Timer, the cover or the bars the Music, a call's signs the Call, the unseen dot
    /// the Notifications (compact.js). None anywhere else, and while the pill is split.
    pub fn closed_page_at(&self, graphics: &Graphics, x: i32) -> Option<Kind> {
        // Only a page Settings still shows.
        self.closed_sign_at(graphics, x)
            .filter(|page| self.available().contains(page))
    }

    fn closed_sign_at(&self, graphics: &Graphics, x: i32) -> Option<Kind> {
        let (lead, end, split) = self.closed_state();
        if self.state != State::Closed || split.is_some() {
            return None;
        }
        let shape = self.shape_box()?;
        let (x, reach) = (f64::from(x), SIGN_REACH * self.scale);
        let [(left_inset, left_wide), (right_inset, right_wide)] = self.closed_ends(graphics);
        let from = f64::from(shape.left) + left_inset;
        if left_wide > 0.0 && x >= from - reach && x <= from + left_wide + reach {
            return match lead {
                Lead::Cover => Some(Kind::Music),
                Lead::Ring => Some(Kind::Timer),
                Lead::Dot => Some(Kind::Notifications),
                Lead::Call => Some(Kind::Call),
                Lead::Nothing => None,
            };
        }
        let to = f64::from(shape.right) - right_inset;
        if right_wide <= 0.0 || x < to - right_wide - reach || x > to + reach {
            return None;
        }
        let page = |sign: End| match sign {
            End::Bars | End::Cover => Some(Kind::Music),
            End::Ring | End::Minutes => Some(Kind::Timer),
            End::MicOff => Some(Kind::Call),
            End::Nothing | End::Bot | End::PhoneDot => None,
        };
        // Two signs sharing the end: the one before takes the half nearer the clock.
        match self.closed_before() {
            Some(before) if x < to - right_wide / 2.0 => page(before),
            _ => page(end),
        }
    }

    /// The minutes left beside the closed island's ring, while it leads alone.
    fn closed_minutes(&self) -> Option<String> {
        let view = self.timer.view.as_ref()?;
        Some(crate::timer::time_left(view, now_ms()).0)
    }

    /// The time left as wide as its widest digits: the island holds its width as the seconds change.
    fn countdown_width(&self, graphics: &Graphics) -> f64 {
        self.closed_minutes()
            .and_then(|words| {
                self.texts
                    .line(graphics, &crate::clock::steady(&words), Style::Countdown)
                    .ok()
            })
            .map_or(0.0, |text| text.width)
    }

    /// The square of a closed sign widened for the minutes left, `words` wide: by as much each side, an even
    /// number of pixels, so what is centred in it stays on whole pixels (compact.js's `_fit`).
    fn minutes_slot(&self, words: f64) -> f64 {
        layout::minutes_slot((self.signs().art * self.scale).round(), words)
    }

    /// The minutes left beside a ring alone, laid out, and the room after their ink: made again only when they
    /// change (or the scale does).
    fn countdown(&self, graphics: &Graphics) -> Option<(Text, f64)> {
        let words = self.closed_minutes()?;
        let mut kept = self.countdown.borrow_mut();
        if let Some((was, scale, text, after)) = kept.as_ref()
            && *was == words
            && *scale == self.scale
        {
            return Some((text.clone(), *after));
        }
        let text = self.texts.line(graphics, &words, Style::Countdown).ok()?;
        let after = text.ink_after();
        *kept = Some((words, self.scale, text.clone(), after));
        Some((text, after))
    }

    /// The closed island's width for what it shows, in pixels.
    fn closed_width(&self, graphics: &Graphics) -> Result<f64> {
        let time = self.clock_width(graphics)?;
        let ends = self.closed_ends(graphics);
        let width = if time == 0.0 {
            // No clock to keep in the middle: the two ends side by side, as near as they are to a clock.
            let gap = if ends.iter().all(|&(_, width)| width > 0.0) {
                self.signs().gap * self.scale
            } else {
                0.0
            };
            ends.iter().map(|(inset, width)| inset + width).sum::<f64>() + gap
        } else if ends.iter().any(|&(_, width)| width > 0.0) {
            // Both sides as wide: each end's content and its gap to the clock, each end inset.
            layout::closed_width(time, self.signs().gap * self.scale, ends)
        } else {
            time + 2.0 * self.signs().clock_side * self.scale
        };
        // The next activities' capsules, if they split off: each a circle the pill's height across, and the gap
        // before it (compact.js's `_fit` adds `splitWidth` and 4 px).
        let width = width
            + self.closed_split().map_or(0.0, |(_, third)| {
                (1.0 + f64::from(u8::from(third.is_some())))
                    * ((layout::PILL_HEIGHT * self.scale).round()
                        + (layout::SPLIT_GAP * self.scale).round().max(1.0))
            });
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
        (lead, end, split): (Lead, End, Option<(End, Option<End>)>),
        now_ms: i64,
    ) {
        // The first capsule alone takes the clock and the ends' signs when others split off at the right.
        let main = crate::shape::Outline {
            right: outline.right - outline.split.map_or(0.0, |split| split.width()),
            split: None,
            ..*outline
        };
        // Each split capsule's sign at its circle's middle, while the outline is split.
        let mut capsules = outline.pieces().skip(1).map(|(l, r)| (l + r) / 2.0);
        let capsules = split
            .filter(|_| outline.split.is_some())
            .map(|(second, third)| {
                [
                    capsules.next().map(|x| (second, x)),
                    third.zip(capsules.next()),
                ]
            });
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
            self.draw_song(&faded(song_alpha), &main, middle_y, &title, &artist);
        }
        self.draw_clock(
            &faded(fx.clock_alpha.value(cx.now) * fx.clock_shown.value(cx.now)),
            &main,
            middle_y,
        );
        self.draw_signs(
            cx,
            &main,
            closed_bottom,
            (lead, end, capsules),
            now_ms,
            middle_y,
        );
    }

    /// The closed island's clock, centred: the day (Show the date), the time and its AM or PM, on one
    /// baseline (nothing, where its words cannot be laid out).
    fn draw_clock(&self, cx: &Cx, outline: &crate::shape::Outline, middle_y: f64) -> Option<()> {
        let scale = self.scale;
        let (time, meridiem) = self.hours.time(self.now);
        let gap = CLOCK_ROW_SPACING * scale;
        let spacing = CLOCK_BOX_SPACING * scale;
        // The time in the room its widest digits take (`clock_width`), so nothing beside it moves each second.
        let slot = cx
            .line(&clock::steady(&time), Style::Clock)
            .map(|t| t.width);
        let time = cx.line(&time, Style::Clock)?;
        let slot = slot.unwrap_or(time.width).max(time.width);
        let meridiem = (!meridiem.is_empty())
            .then(|| cx.line(meridiem, Style::ClockSmall))
            .flatten();
        let date = self
            .show_date
            .then(|| cx.line(&clock::short_day(self.now), Style::Date))
            .flatten();
        let width = slot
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
            // Do Not Disturb: a crossed-out bell before the time (`moon`, as it was one).
            cx.icon(
                "isle-bell-off",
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
        let _ = time.draw(
            cx.context,
            x + (slot - time.width) / 2.0,
            baseline - time.baseline,
            cx.white(1.0),
        );
        x += slot + gap;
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
        (lead, end, capsules): (Lead, End, Option<Capsules>),
        now_ms: i64,
        middle_y: f64,
    ) {
        let signs = self.signs();
        let scale = self.scale;
        let side = signs.art * scale;
        // Each end's content from its edge (`closed_ends`).
        let [(left, _), (right, _)] = self.closed_ends(cx.graphics);
        let view = self.timer.view.as_ref();
        let rgb = timer::color(view.map(|v| v.phase).unwrap_or(Phase::Idle), cx.glass);
        let fx = &self.closed_fx;
        // A paused timer's signs dimmed, eased (`_refresh`).
        let resting = fx.timer_dim.value(cx.now);
        // The minutes left beside a ring alone, and the ends' squares widened for them (compact.js's `_minutes`).
        let minutes = (end == End::Minutes)
            .then(|| self.countdown(cx.graphics))
            .flatten();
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
        // The cover, `size` across from `x` with corners of `radius`, the song before's while it fades out (its
        // pixels kept), faded as another comes in.
        let cover = |cx: &Cx, x: f64, size: f64, radius: f64| {
            let cx = &Cx {
                alpha: cx.alpha * fx.art.value(cx.now),
                ..*cx
            };
            let y = middle_y - size / 2.0;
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
                    let _ = paint::draw_cover(cx.context, &cover, x, y, size, radius, cx.alpha);
                }
                None => {
                    let square = Rect::new(x, y, size, size);
                    cx.pill(square, radius, cx.rgba([0.17, 0.17, 0.18], 1.0));
                    // Covers off: the music note in its place, as on the Music page.
                    if self.music.no_covers {
                        let note = (size * 0.6).round();
                        cx.icon(
                            "isle-music",
                            x + (size - note) / 2.0,
                            y + (size - note) / 2.0,
                            note,
                            0.6,
                        );
                    }
                }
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
            Lead::Call => {
                sign(
                    lead_cx,
                    "isle-phone-symbolic",
                    outline.left + left,
                    call::green(cx.glass),
                    1.0,
                );
                // Its length after it, in the room its widest digits take.
                if let Some(words) = self
                    .call_length(cx.now)
                    .and_then(|words| cx.line(&words, Style::Countdown))
                {
                    let _ = words.draw(
                        lead_cx.context,
                        (outline.left + left + side + CALL_LENGTH_GAP * scale).round(),
                        middle_y - words.height / 2.0,
                        lead_cx.rgba(call::green(cx.glass), 1.0),
                    );
                }
            }
            Lead::Cover => cover(lead_cx, outline.left + left, side, signs.art_radius * scale),
            Lead::Ring => {
                let line = CLOSED_RING_LINE * scale;
                let _ = paint::ring(
                    lead_cx.context,
                    outline.left + left + side / 2.0,
                    middle_y,
                    signs.ring * scale / 2.0 - line / 2.0,
                    line,
                    ring_progress(view, now_ms),
                    lead_cx.rgba(rgb, resting),
                    lead_cx.rgba(rgb, RING_TRACK * resting),
                );
                let _ = paint::hand(
                    lead_cx.context,
                    outline.left + left + side / 2.0,
                    middle_y,
                    signs.ring * scale * RING_HAND,
                    line,
                    ring_progress(view, now_ms),
                    lead_cx.rgba(rgb, resting),
                );
            }
            Lead::Dot => {
                let _ = paint::circle(
                    lead_cx.context,
                    outline.left + left + side / 2.0,
                    middle_y,
                    UNSEEN_DOT / 2.0 * scale,
                    lead_cx.white(1.0),
                );
            }
            Lead::Nothing => {}
        }
        // An end's sign in its square from `x` (the right end's, and the second capsule's own).
        let end_sign = |cx: &Cx, end: End, x: f64| match end {
            End::Ring => {
                let line = CLOSED_RING_LINE * scale;
                let _ = paint::ring(
                    cx.context,
                    x + side / 2.0,
                    middle_y,
                    signs.ring * scale / 2.0 - line / 2.0,
                    line,
                    ring_progress(view, now_ms),
                    cx.rgba(rgb, resting),
                    cx.rgba(rgb, RING_TRACK * resting),
                );
                let _ = paint::hand(
                    cx.context,
                    x + side / 2.0,
                    middle_y,
                    signs.ring * scale * RING_HAND,
                    line,
                    ring_progress(view, now_ms),
                    cx.rgba(rgb, resting),
                );
            }
            End::Cover => cover(cx, x, side, signs.art_radius * scale),
            End::MicOff => sign(cx, "isle-mic-off-symbolic", x, call::red(cx.glass), 1.0),
            End::Bot => super::decision::still_bot(
                cx,
                Rect::new(x, middle_y - side / 2.0, side, side),
                signs.bot * scale,
            ),
            End::PhoneDot => {
                // Violet, 7 px (`.isle-privacy-dot.phone`).
                let _ = paint::circle(
                    cx.context,
                    x + side / 2.0,
                    middle_y,
                    3.5 * scale,
                    cx.rgba(
                        [
                            0xbf as f64 / 255.0,
                            0x5a as f64 / 255.0,
                            0xf2 as f64 / 255.0,
                        ],
                        1.0,
                    ),
                );
            }
            End::Bars | End::Nothing | End::Minutes => {}
        };
        let end_x = outline.right - right - self.dots_room() - side;
        end_sign(end_cx, end, end_x);
        // The sign before it, two activities sharing the end (the bars there are the compositor's).
        if let Some(before) = self.closed_before() {
            end_sign(end_cx, before, end_x - SIGN_GAP * scale - side);
        }
        // The minutes left, in the ring's colour, their ink ending as far in as the ring's begins opposite.
        if let Some((words, after)) = &minutes {
            let end = outline.right - right - self.dots_room();
            let _ = words.draw(
                end_cx.context,
                layout::minutes_x(end, words.width, *after),
                middle_y - words.height / 2.0,
                end_cx.rgba(rgb, resting),
            );
        }
        // The next activities' signs centred in their round capsules; a cover there round too, the ring's size
        // (compact.js's `_fit`).
        for (sign, middle) in capsules.into_iter().flatten().flatten() {
            if sign == End::Cover {
                let size = signs.ring * scale;
                cover(end_cx, middle - size / 2.0, size, size / 2.0);
            } else {
                end_sign(end_cx, sign, middle - side / 2.0);
            }
        }
        // The privacy dots at the right end: after its sign, or alone in the middle of the end's square (or of
        // their own width, past it).
        if self.dots.any() {
            let width = self.dots.width() * scale;
            let edge = outline.right - right;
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
            && !self.tucked
            && !self.lift.away(now);
        let (lead, end, _) = self.closed_state();
        let words = self.live_song_words();
        let track = self.track();
        let playing = self.music.playing.as_ref().is_some_and(|p| p.playing);
        let running = self.timer.view.as_ref().is_some_and(|v| v.running);
        let minutes = (end == End::Minutes)
            .then(|| self.closed_minutes())
            .flatten()
            .map_or(0, |words| words.len());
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
        let mut refit = minutes != fx.minutes;
        fx.minutes = minutes;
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
            time: wide(&clock::steady(&time), Style::HeaderTime) + meridiem,
            day_long: wide(&clock::long_day(self.now), Style::HeaderDate),
            day_short: wide(&clock::short_day(self.now), Style::HeaderDate),
            ring: self.header_ring(),
            // No ✦ in the header here: the assistant opens by its shortcut.
            assistant: false,
            capture: self.last_settings.capture_button,
            wallpaper: self.last_settings.wallpaper_switcher,
            icon_only: self.last_settings.icon_only_tabs,
            bars: self.header_music(),
            dots: self.dots.width(),
        };
        // Home: as wide as its cards, up to the widest its display allows (`crate::home`).
        if self.page == Kind::Home {
            let widest = self.home_widest();
            let (_, cards, _) = self.home_layout();
            return header::fit(&parts, cards, widest.max(layout::OPEN_WIDTH));
        }
        let least = if self.wallpaper_panel.open {
            layout::WALLPAPER_WIDTH
        } else if self.page == Kind::Music && self.music.wide() {
            layout::LYRICS_WIDTH
        } else if self.page == Kind::Calendar {
            // Wide enough for its add row whole (and its time row while a time is set), up to the lyrics' width.
            let measure = |words: &str, kind| {
                self.texts
                    .line(graphics, words, Style::Calendar(kind))
                    .map_or(0.0, |text| text.width / self.scale)
            };
            self.calendar
                .wanted_width(measure, self.hours.twelve)
                .ceil()
                .clamp(layout::OPEN_WIDTH, layout::LYRICS_WIDTH)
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

    /// The open island's header: a tab per page at the left, the open one lit with its name (or its icon alone,
    /// Settings → Icon-only tabs); the day, the time and the gear at the right.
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
        let t = self
            .switch
            .as_ref()
            .map(|s| (s.from, s.share(Instant::now())));
        let mut x = left;
        let mut tabs = Vec::with_capacity(Kind::ALL.len());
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
            x += width + TAB_SPACING * scale;
            // Its light under the pointer, and its icon's brightness, ease in and out over 150 ms (`.isle-tab`,
            // `_syncTabIcon`), kept by the tab rather than where it is (it widens).
            let hover = !open && cx.hovered(tab);
            let under = cx.light(tab_spot(kind, 1), hover, HOVER_TAB, Curve::InOutQuad);
            if under > 0.0 {
                let soft = if cx.glass { 0.08 } else { 0.05 };
                cx.pill(tab, tab_height / 2.0, cx.white(soft * under));
            }
            cx.target(tab, Action::Tab(kind));
            tabs.push((kind, tab, name, named, hover));
        }
        // The open one's ground slides from tab to tab, under their icons.
        let opened = tabs
            .iter()
            .position(|&(kind, ..)| kind == self.page)
            .map(|at| (at, tabs[at].1));
        if let Some((cx, ground)) = cx.ground((-1, -1, 0, 0), opened) {
            let lit = if cx.glass { 0.16 } else { 0.09 };
            cx.pill(ground, tab_height / 2.0, cx.white(lit));
        }
        for (kind, tab, name, named, hover) in tabs {
            let open = kind == self.page;
            let icon_open = cx.light(tab_spot(kind, 2), open, HOVER_TAB, Curve::OutQuad);
            let icon_hover = cx.light(tab_spot(kind, 3), hover, HOVER_TAB, Curve::OutQuad);
            let resting = TAB_OPACITY[2] + (TAB_OPACITY[1] - TAB_OPACITY[2]) * icon_hover;
            let opacity = resting + (TAB_OPACITY[0] - resting) * icon_open;
            let news = cx.light(
                tab_spot(kind, 4),
                !open && self.has_news(kind),
                APPEAR.length,
                APPEAR.curve,
            );
            let icon_x = tab.x + TAB_PADDING * scale;
            let icon_y = middle - TAB_ICON * scale / 2.0;
            let content = tab.w - 2.0 * TAB_PADDING * scale;
            cx.pressed_by(tab_spot(kind, 0), tab.middle(), content, || {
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
                    // Do Not Disturb, seen from every page: the Notifications tab's bell crossed out.
                    let icon = match (kind == Kind::Notifications && self.notifications.dnd, open) {
                        (true, false) => "isle-bell-off",
                        (true, true) => "isle-bell-off-fill",
                        (false, open) => kind.icon(open),
                    };
                    cx.icon(icon, icon_x, icon_y, TAB_ICON * scale, opacity);
                }
                if news > 0.0 {
                    let _ = paint::circle(
                        cx.context,
                        icon_x + (TAB_ICON - TAB_BADGE / 2.0) * scale,
                        icon_y + TAB_BADGE / 2.0 * scale,
                        TAB_BADGE / 2.0 * scale,
                        cx.rgba(look::RED, news),
                    );
                }
                if let Some(name) = name.filter(|_| named > 0.0) {
                    let label_x = icon_x + (TAB_ICON + TAB_LABEL_GAP) * scale;
                    let room = tab.right() - TAB_PADDING * scale - label_x;
                    clipped(cx.context, Rect::new(label_x, tab.y, room, tab.h), || {
                        let _ = name.draw(
                            cx.context,
                            label_x,
                            middle - name.height / 2.0,
                            cx.white(named),
                        );
                    });
                }
            });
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
        cx.button_icon(gear, "isle-settings", GEAR_ICON * scale, 0.6 + 0.4 * bright);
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
            let _ = time.draw(cx.context, x - time.width, ty, cx.white(1.0));
            // What is before it keeps its place as the digits change: the room of its widest (`header_fit`).
            x -= cx
                .line(&clock::steady(&time_text), Style::HeaderTime)
                .map_or(time.width, |slot| slot.width.max(time.width));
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
            let rgb = timer::color(view.phase, cx.glass);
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
        // Then the status items, right to left: the capture button, the music's bars, the privacy dots.
        let mut gap = HEADER_SPACING;
        // The same for Snipping Tool's capture, while Settings shows it.
        if self.last_settings.capture_button {
            let size = (GEAR_ICON + 8.0) * scale;
            x -= gap * scale + size;
            let capture = Rect::new(x, middle - size / 2.0, size, size);
            let lit = cx.hover(capture, HOVER);
            if lit > 0.0 {
                cx.pill(
                    capture,
                    size / 2.0,
                    cx.white(if cx.glass { 0.16 } else { 0.1 } * lit),
                );
            }
            let ink = if cx.hovered(capture) {
                1.0
            } else if cx.glass {
                0.73
            } else {
                0.6
            };
            cx.button_icon(capture, "isle-capture", GEAR_ICON * scale, ink);
            cx.target(capture, Action::Capture);
            gap = STATUS_SPACING;
        }
        // Optional wallpaper switcher button, while Settings shows it and the header has room.
        if fit.wallpaper && self.last_settings.wallpaper_switcher {
            let size = (GEAR_ICON + 8.0) * scale;
            x -= gap * scale + size;
            let wall = Rect::new(x, middle - size / 2.0, size, size);
            let lit = cx.hover(wall, HOVER);
            if self.wallpaper_panel.open {
                cx.pill(wall, size / 2.0, cx.rgba(look::accent(), 0.22));
            } else if lit > 0.0 {
                cx.pill(
                    wall,
                    size / 2.0,
                    cx.white(if cx.glass { 0.16 } else { 0.1 } * lit),
                );
            }
            if self.wallpaper_panel.open {
                let s = GEAR_ICON * scale;
                cx.icons.draw_colored(
                    cx.context,
                    "isle-image",
                    wall.x + (wall.w - s) / 2.0,
                    wall.y + (wall.h - s) / 2.0,
                    s,
                    1.0,
                    look::accent(),
                );
            } else {
                let ink = if cx.hovered(wall) {
                    1.0
                } else if cx.glass {
                    0.73
                } else {
                    0.6
                };
                cx.button_icon(wall, "isle-image", GEAR_ICON * scale, ink);
            }
            cx.target(wall, Action::Wallpaper);
            gap = STATUS_SPACING;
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
            Kind::Home | Kind::Music | Kind::Timer | Kind::Call => false,
            Kind::Notifications => self.notifications.news(),
            Kind::Reminders => self.reminders.news(),
            Kind::Shelf => self.shelf.news(),
            Kind::Calendar => self.calendar.news(),
            Kind::Apps => self.apps.news(),
            Kind::Devices => self.devices.news(),
            Kind::Usage => self.usage.news(),
            Kind::System => self.system.news(),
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
                touches: &self.touches,
            };
            size = alert::size(&cx, shown);
        });
        size
    }
}

/// What `kind`'s tab is known by, which widens as it opens: its press (0) and its lights (`draw_header`).
fn tab_spot(kind: Kind, what: i64) -> Spot {
    let at = Kind::ALL.iter().position(|&k| k == kind).unwrap_or(0);
    (-1, what, at as i64, 0)
}

/// The alert aside: `x` pixels from its place (either way), itself `width` wide; let go, gliding from there.
#[derive(Clone, Copy)]
struct Aside {
    x: f64,
    width: f64,
    glide: Option<Glide>,
}

/// An alert let go `from` aside at `since`: on `out` by its own width, or back.
#[derive(Clone, Copy)]
struct Glide {
    from: f64,
    since: Instant,
    out: bool,
    /// Not with Windows' animations off: there at once.
    moves: bool,
}

/// Out over 180 ms (ease-out quad); back over 220 ms, a little past its place and back (ease-out back): OUT_MS and
/// BACK_MS in alertSwipe.js.
const ASIDE_OUT: Duration = Duration::from_millis(180);
const ASIDE_BACK: Duration = Duration::from_millis(220);

impl Glide {
    /// How far through it is at `now` (0 to 1).
    fn share(&self, now: Instant) -> f64 {
        if !self.moves {
            return 1.0;
        }
        let length = if self.out { ASIDE_OUT } else { ASIDE_BACK };
        (now.saturating_duration_since(self.since).as_secs_f64() / length.as_secs_f64()).min(1.0)
    }
}

impl Aside {
    /// Where it is at `now` (pixels from its place).
    fn at(&self, now: Instant) -> f64 {
        match self.glide {
            None => self.x,
            Some(glide) if glide.out => {
                let to = self.width.copysign(glide.from);
                glide.from + (to - glide.from) * Curve::OutQuad.at(glide.share(now))
            }
            Some(glide) => glide.from * (1.0 - Curve::OutBack.at(glide.share(now))),
        }
    }
}

/// Every card Home may show with `settings` (the pages turned on, the cards picked), at their least and preferred
/// widths, whether their pages can show now or not.
fn home_cards(settings: &Settings) -> Vec<[f64; 2]> {
    Kind::ALL
        .into_iter()
        .filter(|kind| !matches!(kind, Kind::Home | Kind::Call | Kind::Shelf))
        .filter(|kind| {
            !kind
                .setting()
                .is_some_and(|name| settings.hidden_pages.iter().any(|out| out == name))
        })
        .filter(|kind| {
            kind.order_name()
                .is_some_and(|name| settings.home_cards.iter().any(|picked| picked == name))
        })
        .map(home::widths)
        .collect()
}

/// Whether the assistant is on: Settings has it on and an AI it can ask was found here.
fn assistant_shown(settings: &Settings) -> bool {
    settings.voice_assistant && !crate::ai::installed_here().is_empty()
}

/// How much of the timer's phase is left, for its ring on the closed island: it drains as the time runs out.
fn ring_progress(view: Option<&isle_core::pomodoro::PomodoroView>, now_ms: i64) -> f64 {
    view.filter(|v| v.duration_ms > 0)
        .map(|v| crate::timer::remaining(v, now_ms) as f64 / v.duration_ms as f64)
        .unwrap_or(1.0)
}

/// Eased out, as Clutter's ease-out-cubic: quick, then settling.
fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Whether Windows draws the blur behind glass: transparency effects on (Settings → Personalisation → Colours), energy
/// saver off, and the desktop not seen over Remote Desktop (which sends no blur).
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

/// For a tester measuring how smoothly the island moves: with `ISLE_FRAMES` set to a file's path, each frame's time
/// since the last and how long drawing it took (ms), why it was drawn, the island's state and size.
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
