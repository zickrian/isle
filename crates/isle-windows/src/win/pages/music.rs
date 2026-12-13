// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Music page (gnome-extension/src/pages/media.js): the cover; beside it the title and artist with the lyrics'
//! toggle, the seekbar with its times, and previous, play or pause, next. With nothing playing, "Nothing playing"
//! and a hint. With the lyrics on, the island widens: the player in a column at the left, the synced lines at the
//! right (pages/lyrics.js), the sung one bright and large, the rest dimmer, gliding up as the song goes; the cover's
//! colour washes the island behind them. Their pin keeps the island open on them with the pointer away.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use isle_core::lrc::LyricLine;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext5,
    ID2D1Geometry, ID2D1RenderTarget,
};
use windows::core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use super::{Action, Cx, Rect};
use crate::cava::{self, LEVELS, WAVE_ENDS, WAVELENGTH};
use crate::lyrics::{self, Lyrics, Status};
use crate::media::{self, Playing};
use crate::win::audio::{Output, Volume};
use crate::win::media::Command;
use crate::win::paint;
use crate::win::paint::Text;
use crate::win::text::Style;

/// The cover (104 px), its corners, the gap to the column, the times' least
/// width and their gap to the seekbar, the seekbar's line and its row, and the transport's buttons (an icon and
/// 6 px round it) and their gaps (media.js and the stylesheet).
const COVER: f64 = 104.0;
const COVER_RADIUS: f64 = 16.0;
const PLAYER_SPACING: f64 = 20.0;
const TIME_WIDTH: f64 = 34.0;
const PROGRESS_SPACING: f64 = 10.0;
const TRACK: f64 = 4.0;
const SLIDER: f64 = 16.0;
const PLAY_ICON: f64 = 22.0;
const SKIP_ICON: f64 = 18.0;
const BUTTON_PADDING: f64 = 6.0;
const TRANSPORT_SPACING: f64 = 20.0;
/// The lyrics' toggle by the title: an 18 px icon, 5 px round it, 8 from the title (`.isle-player-modes
/// .isle-button`, `.isle-player-head`), its padding hanging 6 px past the page's edge under the header's gear
/// (media.js's `modes.translation_x`).
const MODE_ICON: f64 = 18.0;
const MODE_PADDING: f64 = 5.0;
const HEAD_SPACING: f64 = 8.0;
const MODES_PAST: f64 = 6.0;
/// The lyrics' layout: the player's column 248 wide, 26 from the lines (`.isle-lyrics-side`,
/// `.isle-lyrics-layout`), its parts 8 apart; at its top a 64 px cover (12 round) 12 from the title, the artist 1
/// below, the bars 11 tall 5 below that (`.isle-lyrics-side .isle-player-top`, `.isle-player-texts`,
/// `.isle-side-bars`); the pin 13 px with 2 round it, 4 from the title (`.isle-lyrics-pin`,
/// `.isle-lyrics-title-line`); the seekbar 2 below (`.isle-lyrics-side .isle-player-progress`); the buttons 4 apart,
/// the transport's 14 (`.isle-lyrics-controls`), the toggle 6 round its icon (`.isle-button`).
const SIDE_WIDTH: f64 = 248.0;
const LAYOUT_SPACING: f64 = 26.0;
const SIDE_SPACING: f64 = 8.0;
const SIDE_ART: f64 = 64.0;
const SIDE_ART_RADIUS: f64 = 12.0;
const TOP_SPACING: f64 = 12.0;
const TEXTS_SPACING: f64 = 1.0;
const BARS_HEIGHT: f64 = 11.0;
const BARS_TOP: f64 = 5.0;
const PIN_ICON: f64 = 13.0;
const PIN_PADDING: f64 = 2.0;
const TITLE_SPACING: f64 = 4.0;
const SIDE_PROGRESS_TOP: f64 = 2.0;
const SIDE_TRANSPORT_SPACING: f64 = 14.0;
/// A bar 3 wide, 2 apart, round (`.isle-bar`, `.isle-bars`), each at its rest ("|ılı", widgets.js's Bars); a paused
/// song's at 110 of 255 (PAUSED_BARS_OPACITY).
const BAR_WIDTH: f64 = 3.0;
const BAR_SPACING: f64 = 2.0;
const BAR_REST: [f64; 4] = [0.45, 1.0, 0.7, 0.35];
const PAUSED_BARS: f64 = 110.0 / 255.0;
/// The lines come in over the last 24 px the island widens to them (UNCOVER_FADE), its page 20 px in from its
/// sides (`.isle-page`).
const UNCOVER_FADE: f64 = 24.0;
const PAGE_INSET: f64 = 20.0;
/// The sung line sits this far down the view (ANCHOR); scrolled by hand, the lines hold still this long
/// (MANUAL_SCROLL_HOLD_MS). The others rest this much smaller (RESTING_SCALE), and ease to their brightness and
/// size, and the view to its line, over these (LINE_EASE_MS, SCROLL_EASE_MS); new lyrics fade in over LYRICS_IN_MS.
const ANCHOR: f64 = 0.36;
const MANUAL_HOLD: Duration = Duration::from_millis(4000);
const RESTING_SCALE: f64 = 0.93;
const LINE_EASE: Duration = Duration::from_millis(380);
const SCROLL_EASE: Duration = Duration::from_millis(520);
const LYRICS_IN: Duration = Duration::from_millis(320);
/// A line's 3 px above and below, 2 between lines, 72 of room after the last so it too reaches the reading line,
/// and the view's edges faded over 26 (`.isle-lyric-line`, `.isle-lyrics-column`, `.isle-lyrics-end`,
/// `.isle-lyrics-scroll`).
const LINE_PADDING: f64 = 3.0;
const LINES_SPACING: f64 = 2.0;
const LINES_END: f64 = 72.0;
const FADE: f64 = 26.0;
/// A pause: three dots of 7 px, 6 apart, 9 above and below, 2 at the sides (`.isle-lyric-dots`, `.isle-lyric-dot`);
/// breathing, each grows to 1.35 and from 110 of 255 to whole over 600 ms and back, one after another 180 ms apart.
const DOT: f64 = 7.0;
const DOT_SPACING: f64 = 6.0;
const DOTS_PADDING: (f64, f64) = (9.0, 2.0);
const BREATH: f64 = 0.6;
const BREATH_DELAY: f64 = 0.18;
const BREATH_SCALE: f64 = 1.35;
const BREATH_REST: f64 = 110.0 / 255.0;
/// With no lines: a 22 px icon 5 above the title (or the dots, 4 above and 8 below), the hint 3 below it
/// (`.isle-lyrics-state-icon`, `.isle-lyrics-state-dots`, `.isle-lyrics-state`).
const STATE_ICON: f64 = 22.0;
const STATE_ICON_BELOW: f64 = 5.0;
const STATE_DOTS: (f64, f64) = (4.0, 8.0);
const STATE_SPACING: f64 = 3.0;
/// The wheel scrolls the lines this much a notch: as GTK and St do, the view's height to the two-thirds.
const NOTCH: f64 = 120.0;

/// The seekbar's knob, shown while the wave moves: it ends there (`.isle-slider-knob`, 12 px in widgets.js).
const KNOB: f64 = 12.0;
/// The grey behind a song with no cover (`.isle-art`, #2c2c2e).
const ART_FILL: [f64; 3] = [
    0x2c as f64 / 255.0,
    0x2c as f64 / 255.0,
    0x2e as f64 / 255.0,
];
/// A cover is kept no larger than this (pixels a side): the largest drawn is 104 px, 312 at 300%. A
/// player may hand over a poster of several megapixels, tens of megabytes decoded whole (GNOME's `smallCover`).
const COVER_MOST: u32 = 512;

/// What a click on the page asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// The lyrics' toggle: the lyrics, or back to the player.
    Lyrics,
    /// The lyrics' pin.
    Pin,
    /// A synced line: the song plays from there (ms).
    Line(i64),
    /// The cover: its player to the front (media.js's `Raise`).
    Raise,
    /// The switch: this player (its app id) shown instead (media.js's `Choose`).
    Switch(String),
    /// The paused player's ×: put away until it plays again (`Dismiss`).
    Dismiss,
    /// "Volume and output" in the player's place, or back.
    Audio,
    /// The speaker: muted, or heard again.
    Mute,
    /// The volume slider, at this share of the way (worked out from where it was clicked, as the seekbar's).
    Level(f64),
    /// An output (its endpoint id) made the default.
    Output(String),
}

/// The player's head's buttons: 8 px apart (`.isle-player-modes`), the ×'s icon 14 px (its `size`), the switch's
/// app icon 16 (`icon_size`); the app's badge on the cover: its icon at most 22 px, 30% of the cover, in a 2 px black
/// ring, over the corner by 5 px (`.isle-app-badge`, `_art`).
const MODES_SPACING: f64 = 8.0;
const DISMISS_ICON: f64 = 14.0;
const SWITCH_ICON: f64 = 16.0;
const BADGE_MOST: f64 = 22.0;
const BADGE_SHARE: f64 = 0.3;
const BADGE_RING: f64 = 2.0;
const BADGE_OVER: f64 = 5.0;
const BADGE_RING_GLASS: [f64; 3] = [
    0x16 as f64 / 255.0,
    0x17 as f64 / 255.0,
    0x1c as f64 / 255.0,
];

/// #1c1c1e behind the current output or under the pointer (`.isle-output-active`, `.isle-output:hover`).
const OUTPUT_FILL: [f64; 3] = [
    0x1c as f64 / 255.0,
    0x1c as f64 / 255.0,
    0x1e as f64 / 255.0,
];
/// "Volume and output" (`.isle-audio-layout` and its parts): 2 px from the top, 8 between the volume and the outputs;
/// the volume's row 6 px in, its parts 8 apart, its words 12 px at least 46 wide; the outputs 4 apart, each a 12 px
/// rounded row 6 px in and 12 across, its icon 18, its parts 12 apart, the check 14; #1c1c1e behind the current one and
/// one under the pointer (on glass, white at 8%, 10% and 12% for both).
const AUDIO_TOP: f64 = 2.0;
const AUDIO_SPACING: f64 = 8.0;
const VOLUME_INSET: f64 = 6.0;
const VOLUME_SPACING: f64 = 8.0;
const VOLUME_TEXT: f64 = 46.0;
const OUTPUTS_SPACING: f64 = 4.0;
const OUTPUT_RADIUS: f64 = 12.0;
const OUTPUT_PAD_Y: f64 = 6.0;
const OUTPUT_PAD_X: f64 = 12.0;
const OUTPUT_ICON: f64 = 18.0;
const OUTPUT_SPACING: f64 = 12.0;
const OUTPUT_CHECK: f64 = 14.0;

/// A cover's bytes as the player handed them, to know them again without keeping them: a dropped song's address
/// can't be taken by the next while this is held, so another song's cover is never mistaken for it.
type CoverOf = Weak<Vec<u8>>;

#[derive(Default)]
pub struct Music {
    pub playing: Option<Playing>,
    /// The cover decoded, which bytes it is, and the drawing device it is on (a new one, after the graphics card
    /// was reset, can't draw the old one's).
    cover: RefCell<Option<(CoverOf, ID2D1Device, ID2D1Bitmap1)>>,
    /// The players' names, for a song with neither artist nor album (media.js's `identity`): each app's id, and the
    /// name the Start menu lists it by (win/lyrics.rs reads them off the island's thread).
    pub players: Vec<(String, String)>,
    /// The lyrics shown instead of the player (media.js's 'lyrics' mode), and their pin (#62).
    lyrics_mode: bool,
    pub pinned: bool,
    lyrics: Option<Arc<Lyrics>>,
    view: RefCell<View>,
    /// The cover's colour, by its bytes: the island is washed in it behind the lyrics.
    tint: RefCell<Option<(CoverOf, Option<[f64; 3]>)>>,
    /// The seekbar's ends as last drawn, for a click along it; and the strip its times, line and knob were drawn in
    /// on the player, all of the page that a tick changes (`progress_strip`).
    track_ends: Cell<Option<(f64, f64)>>,
    strip: Cell<Option<Rect>>,
    /// The music's levels for the seekbar's wave, while it is heard (win/wave.rs), and the wave as last drawn.
    pub feed: Option<crate::win::wave::Feed>,
    /// Settings' `seekbar-wave`: the seekbar white throughout, as the wave is, also while it is the plain line.
    pub wave_on: bool,
    swell: RefCell<Swell>,
    /// Every player with a song (their app ids, in Windows' order): the switch goes to the one after the one shown.
    /// Each one's icon as the Start menu shows it (PNG), decoded on the island's device as it is drawn.
    pub running: Vec<String>,
    pub logos: HashMap<String, Arc<Vec<u8>>>,
    decoded_logos: RefCell<HashMap<String, DecodedLogo>>,
    /// "Volume and output" in the player's place (media.js's 'audio' mode): the default output's volume, the
    /// outputs, where the slider's ends were drawn, and how far the outputs are scrolled (and their height and room).
    audio_mode: bool,
    pub volume: Option<Volume>,
    pub outputs: Vec<Output>,
    volume_ends: Cell<Option<(f64, f64, Rect)>>,
    /// Where the bars beside the lyrics go (their left, their middle and their height, window px), while the page
    /// is settled on screen: the island's own bars dance there, as in the header (`place_bars`).
    pub side_bars_at: Cell<Option<(f64, f64, f64)>>,
    outputs_scroll: Cell<f64>,
    outputs_extent: Cell<(f64, f64)>,
}

/// An app's icon: its bytes, the drawing device it was decoded on, and the bitmap (none where it won't decode).
type DecodedLogo = (Arc<Vec<u8>>, usize, Option<ID2D1Bitmap1>);

/// The wave as drawn: its levels eased towards the newest, when, and how far its swells have drifted.
#[derive(Default)]
struct Swell {
    levels: Option<[f64; LEVELS]>,
    at: Option<Instant>,
    phase: f64,
}

impl Music {
    /// The song's cover on `context`'s device, decoded once per song (and per device).
    pub fn cover(&self, context: &ID2D1DeviceContext5) -> Option<ID2D1Bitmap1> {
        let mut kept = self.cover.borrow_mut();
        let Some(bytes) = self.playing.as_ref().and_then(|p| p.song.cover.as_ref()) else {
            // No cover now: the last one's pixels are let go.
            *kept = None;
            return None;
        };
        let device = unsafe { context.GetDevice() }.ok()?;
        if let Some((_, _, bitmap)) = kept
            .as_ref()
            .filter(|(of, on, _)| of.as_ptr() == Arc::as_ptr(bytes) && *on == device)
        {
            return Some(bitmap.clone());
        }
        *kept = None;
        let bitmap = small_cover(context, bytes).ok()?;
        *kept = Some((Arc::downgrade(bytes), device, bitmap.clone()));
        Some(bitmap)
    }

    /// The name of the app playing `playing`, once it is known.
    fn player_name(&self, playing: &Playing) -> Option<String> {
        self.players
            .iter()
            .find(|(app, _)| *app == playing.song.app)
            .map(|(_, name)| name.clone())
    }

    /// The drawing device was made anew (the graphics card reset or replaced): the cover decoded on the old one is
    /// let go of, and decoded again on the new one as it is next drawn. (Its colour, and the lyrics' wash and fades,
    /// made on each frame, are no device's.)
    pub fn forget_device(&self) {
        self.cover.replace(None);
    }

    /// Its times move while a song plays.
    pub fn ticks(&self) -> bool {
        self.playing.as_ref().is_some_and(|p| p.playing)
    }

    /// Whether the seekbar waves now: levels are coming and the song plays.
    pub fn waving(&self) -> bool {
        self.ticks() && self.newest().is_some()
    }

    fn newest(&self) -> Option<[f64; LEVELS]> {
        self.feed.as_ref()?.lock().ok().and_then(|levels| *levels)
    }

    /// The wave's levels and drift at `now`, eased on from the last frame drawn; none for the plain line.
    fn swell(&self, now: Instant) -> Option<([f64; LEVELS], f64)> {
        let mut swell = self.swell.borrow_mut();
        let Some(target) = self.newest().filter(|_| self.ticks()) else {
            swell.levels = None;
            swell.at = None;
            return None;
        };
        let dt = swell
            .at
            .map(|at| now.saturating_duration_since(at).as_secs_f64().min(0.1))
            .unwrap_or(0.0);
        swell.at = Some(now);
        match &mut swell.levels {
            Some(levels) => cava::ease_levels(levels, &target, dt),
            None => swell.levels = Some(target),
        }
        swell.phase = cava::drift(swell.phase, dt);
        swell.levels.map(|levels| (levels, swell.phase))
    }

    /// Until its times move (each quarter second, PROGRESS_REFRESH_MS), or the next synced line is sung (30 ms after
    /// it starts, as `follow` waits), whichever comes first; none while the song is held at its end.
    pub fn next_tick(&self, now: Instant) -> Option<Duration> {
        // Drawn again only as what shows changes: a time turning over a second, the seekbar a pixel longer (about
        // once a second, GNOME's slider's rule), or the next lyric line.
        let track = self.track_ends.get().map(|(x0, x1)| x1 - x0);
        let playing = self.playing.as_ref()?;
        let shown =
            Duration::from_millis(media::next_change_ms(playing, now, track)?.ceil() as u64 + 15);
        if !self.wide() {
            return Some(shown);
        }
        let view = self.view.borrow();
        if !view.synced {
            return Some(shown);
        }
        let position = playing.position_at(now);
        let index = lyrics::line_index_at(&view.lines, position);
        Some(
            lyrics::ms_until_line(&view.lines, index, position, playing.rate)
                .map_or(shown, |ms| Duration::from_millis(ms as u64 + 30).min(shown)),
        )
    }

    /// Whether the lyrics show (and the island is the wider for them): turned on, with a song.
    pub fn wide(&self) -> bool {
        self.lyrics_mode && self.playing.is_some()
    }

    /// Whether the island stays open with the pointer away: the lyrics pinned, and showing (`holdsOpen`).
    pub fn holds_open(&self) -> bool {
        self.pinned && self.wide()
    }

    /// Pinned on the lyrics with no song just now (one ended, the next not yet told): the island waits for one
    /// (`waitsForSong`).
    pub fn waits_for_song(&self) -> bool {
        self.pinned && self.lyrics_mode && self.playing.is_none()
    }

    /// The lyrics, or back to the player; leaving them lets go of their pin (`_toggleMode`).
    pub fn toggle_lyrics(&mut self) {
        self.lyrics_mode = !self.lyrics_mode;
        self.audio_mode = false;
        if !self.lyrics_mode {
            self.pinned = false;
        }
    }

    /// "Volume and output", or back to the player (one mode at a time: the lyrics and their pin go).
    pub fn toggle_audio(&mut self) {
        self.audio_mode = !self.audio_mode;
        self.lyrics_mode = false;
        self.pinned = false;
        self.outputs_scroll.set(0.0);
    }

    /// Whether "Volume and output" shows: the island reads the volume and the outputs meanwhile.
    pub fn audio_mode(&self) -> bool {
        self.audio_mode
    }

    /// Back on the player, as the island opens again (`onDeactivate`: reopening starts on the player).
    pub fn leave_audio(&mut self) {
        self.audio_mode = false;
    }

    /// The volume slider's share of the way at the window's `x`, as last drawn.
    pub fn level_at(&self, x: f64) -> f64 {
        self.volume_ends.get().map_or(0.0, |(x0, x1, _)| {
            ((x - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0)
        })
    }

    /// Whether (`x`, `y`) is on the volume slider (the wheel there moves it).
    pub fn over_volume(&self, x: f64, y: f64) -> bool {
        self.audio_mode
            && self
                .volume_ends
                .get()
                .is_some_and(|(_, _, rect)| rect.contains(x, y))
    }

    /// The player after the one shown, with more than one (the switch's).
    fn next_player(&self) -> Option<&str> {
        if self.running.len() < 2 {
            return None;
        }
        let shown = self.playing.as_ref().map(|p| p.song.app.as_str());
        let at = self
            .running
            .iter()
            .position(|app| Some(app.as_str()) == shown);
        let next = at.map_or(0, |at| (at + 1) % self.running.len());
        self.running.get(next).map(String::as_str)
    }

    /// `app`'s icon decoded on this device, once per icon.
    pub(crate) fn logo(&self, context: &ID2D1DeviceContext5, app: &str) -> Option<ID2D1Bitmap1> {
        let bytes = self.logos.get(app)?;
        let device = unsafe { context.GetDevice() }.ok()?.as_raw() as usize;
        let mut decoded = self.decoded_logos.borrow_mut();
        if let Some((kept, on, bitmap)) = decoded.get(app)
            && Arc::ptr_eq(kept, bytes)
            && *on == device
        {
            return bitmap.clone();
        }
        let bitmap = paint::cover(context, bytes).ok();
        decoded.insert(app.to_owned(), (bytes.clone(), device, bitmap.clone()));
        bitmap
    }

    /// A line clicked: the view follows the song again at once.
    pub fn follow_again(&self) {
        self.view.borrow_mut().manual_until = None;
    }

    pub fn set_lyrics(&mut self, lyrics: Option<Arc<Lyrics>>) {
        self.lyrics = lyrics;
    }

    /// Whether the lines move, or the pause's dots breathe, on screen: the island draws a frame each time the screen
    /// is composed meanwhile, and none once they rest.
    pub fn moving(&self, now: Instant) -> bool {
        self.wide()
            && self
                .view
                .borrow()
                .moving(now, self.playing.as_ref().is_some_and(|p| p.playing))
    }

    /// The wheel over the page: the lyrics scroll by hand, and hold still a while (`scroll-event`). Whether it was
    /// theirs.
    pub fn wheel(&self, delta: i32, now: Instant) -> bool {
        if !self.wide() {
            return false;
        }
        let mut view = self.view.borrow_mut();
        if view.lines.is_empty() || view.page <= 0.0 {
            return false;
        }
        let scale = view.laid.1.max(1.0);
        let step = (view.page / scale).powf(2.0 / 3.0) * scale * f64::from(delta) / NOTCH;
        let most = view.most();
        let value = (view.scroll.value(now) - step).clamp(0.0, most);
        view.scroll.jump(value);
        view.manual_until = Some(now + MANUAL_HOLD);
        true
    }

    /// Where along the seekbar (a share of the way) the window's `x` is, as last drawn.
    pub fn seek_at(&self, x: f64) -> f64 {
        self.track_ends.get().map_or(0.0, |(x0, x1)| {
            ((x - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0)
        })
    }

    /// The cover's colour, behind the lyrics only (`tint`): read once per cover, from a small copy of it.
    pub fn tint(&self) -> Option<[f64; 3]> {
        if !self.wide() {
            return None;
        }
        let bytes = self.playing.as_ref()?.song.cover.as_ref()?;
        let mut kept = self.tint.borrow_mut();
        if let Some((_, tint)) = kept
            .as_ref()
            .filter(|(of, _)| of.as_ptr() == Arc::as_ptr(bytes))
        {
            return *tint;
        }
        let tint = cover_color(bytes);
        *kept = Some((Arc::downgrade(bytes), tint));
        tint
    }

    pub fn draw(&self, cx: &Cx, area: Rect) {
        self.track_ends.set(None);
        self.strip.set(None);
        self.volume_ends.set(None);
        match &self.playing {
            _ if self.audio_mode => self.draw_audio(cx, area),
            Some(playing) if self.lyrics_mode => self.draw_lyrics(cx, area, playing),
            Some(playing) => self.draw_player(cx, area, playing),
            None => draw_empty(cx, area),
        }
    }

    fn draw_player(&self, cx: &Cx, area: Rect, playing: &Playing) {
        let at = layout(area, cx.scale);
        let (x, y, side) = at.cover;
        self.draw_cover(cx, x, y, side, cx.px(COVER_RADIUS));
        // The head's buttons at its right, the last under the header's gear (`.isle-player-modes`): the switch to the
        // next player (with more than one), the lyrics, "Volume and output", and while paused the ×. The title and
        // artist up to them.
        let toggle = cx.px(MODE_ICON + 2.0 * MODE_PADDING);
        let ink = if cx.glass { 0.83 } else { 0.75 };
        let middle = at.texts + toggle / 2.0;
        let mut right = area.right() + cx.px(MODES_PAST);
        let mut place = |side: f64| {
            let rect = Rect::new(right - side, middle - side / 2.0, side, side);
            right = rect.x - cx.px(MODES_SPACING);
            rect
        };
        if !playing.playing {
            let side = cx.px(DISMISS_ICON + 2.0 * MODE_PADDING);
            mode_toggle(
                cx,
                place(side),
                ("isle-close-symbolic", MODE_PADDING),
                false,
                ink,
                Action::Music(Ask::Dismiss),
            );
        }
        mode_toggle(
            cx,
            place(toggle),
            ("isle-output", MODE_PADDING),
            false,
            ink,
            Action::Music(Ask::Audio),
        );
        mode_toggle(
            cx,
            place(toggle),
            ("isle-lyrics", MODE_PADDING),
            false,
            ink,
            Action::Music(Ask::Lyrics),
        );
        if let Some(next) = self.next_player() {
            let rect = place(cx.px(SWITCH_ICON + 2.0 * MODE_PADDING));
            let logo = self.logo(cx.context, next);
            switch_button(
                cx,
                rect,
                logo.as_ref(),
                ink,
                Action::Music(Ask::Switch(next.to_owned())),
            );
        }
        let texts_width = (right + cx.px(MODES_SPACING) - at.column - cx.px(HEAD_SPACING)).max(1.0);
        let mut y = at.texts;
        if let Some(title) = cx.fitted(&playing.song.title, Style::TrackTitle, texts_width) {
            let _ = title.draw(cx.context, at.column, y, cx.white(1.0));
            y += title.height + cx.scale;
        }
        let subtitle = Some(playing.subtitle())
            .filter(|words| !words.is_empty())
            .or_else(|| self.player_name(playing));
        if let Some(subtitle) = subtitle
            .as_deref()
            .and_then(|words| cx.fitted(words, Style::TrackSubtitle, texts_width))
        {
            let _ = subtitle.draw(
                cx.context,
                at.column,
                y,
                cx.white(if cx.glass { 0.7 } else { 0.55 }),
            );
        }
        let (x0, x1, row) = at.track;
        let strip = self.draw_progress(cx, playing, (at.column, x0, x1, row));
        self.strip.set(Some(strip));
        let play = if playing.playing {
            "isle-pause-symbolic"
        } else {
            "isle-play-symbolic"
        };
        for ((x, y, size), icon, command) in [
            (at.previous, "isle-backward-symbolic", Command::Previous),
            (at.play, play, Command::PlayPause),
            (at.next, "isle-forward-symbolic", Command::Next),
        ] {
            transport_button(cx, Rect::around(x, y, size, size), icon, command);
        }
    }

    /// The cover, or the grey square with a music note, as GNOME's placeholder.
    fn draw_cover(&self, cx: &Cx, x: f64, y: f64, side: f64, radius: f64) {
        // A click brings its player to the front.
        cx.target(Rect::new(x, y, side, side), Action::Music(Ask::Raise));
        match self.cover(cx.context) {
            Some(cover) => {
                let _ = paint::draw_cover(cx.context, &cover, x, y, side, radius, cx.alpha);
            }
            None => {
                let square = Rect::new(x, y, side, side);
                cx.pill(square, radius, cx.rgba(ART_FILL, 1.0));
                let note = side * 0.34;
                cx.icon(
                    "isle-music",
                    x + (side - note) / 2.0,
                    y + (side - note) / 2.0,
                    note,
                    if cx.glass { 0.6 } else { 0.4 },
                );
            }
        }
        // Which app plays it, on the cover's corner in a ring, half over it (`_syncBadges`).
        let logo = self
            .playing
            .as_ref()
            .and_then(|playing| self.logo(cx.context, &playing.song.app));
        if let Some(logo) = logo {
            let icon = cx.px(BADGE_MOST.min((side / cx.scale * BADGE_SHARE).round()));
            let ring = icon + 2.0 * cx.px(BADGE_RING);
            let badge = Rect::new(
                x + side - ring + cx.px(BADGE_OVER),
                y + side - ring + cx.px(BADGE_OVER),
                ring,
                ring,
            );
            let fill = if cx.glass {
                cx.rgba(BADGE_RING_GLASS, 1.0)
            } else {
                cx.rgba([0.0; 3], 1.0)
            };
            cx.pill(badge, ring / 2.0, fill);
            super::notifications::draw_logo(
                cx.context,
                &logo,
                badge.x + cx.px(BADGE_RING),
                badge.y + cx.px(BADGE_RING),
                icon,
                cx.alpha,
            );
        }
    }

    /// "Volume and output" (media.js's `_buildAudioLayout`): the speaker (muting), the slider and the volume in
    /// words, the way back under the gear; then the outputs, the current one checked, a click making one the default.
    fn draw_audio(&self, cx: &Cx, area: Rect) {
        let toggle = cx.px(MODE_ICON + 2.0 * MODE_PADDING);
        let ink = if cx.glass { 0.83 } else { 0.75 };
        let top = area.y + cx.px(AUDIO_TOP);
        let middle = top + toggle / 2.0;
        let volume = self.volume.unwrap_or_default();
        // The way back, lit, under the gear.
        let back = Rect::new(
            area.right() + cx.px(MODES_PAST) - toggle,
            top,
            toggle,
            toggle,
        );
        mode_toggle(
            cx,
            back,
            ("isle-output-fill", MODE_PADDING),
            true,
            ink,
            Action::Music(Ask::Audio),
        );
        // The speaker, its waves as loud as it is (`audio.iconName`).
        let speaker = Rect::new(area.x + cx.px(VOLUME_INSET), top, toggle, toggle);
        mode_toggle(
            cx,
            speaker,
            (speaker_icon(volume), MODE_PADDING),
            false,
            1.0,
            Action::Music(Ask::Mute),
        );
        // Its level in words, right-aligned in at least 46 px before the way back.
        let words = if volume.muted {
            "Muted".to_owned()
        } else {
            format!("{}%", (volume.level * 100.0).round())
        };
        let text = cx.line(&words, Style::Small);
        let text_w = text
            .as_ref()
            .map_or(0.0, |t| t.width)
            .max(cx.px(VOLUME_TEXT));
        let text_right = back.x - cx.px(VOLUME_SPACING);
        if let Some(text) = &text {
            let _ = text.draw(
                cx.context,
                text_right - text.width,
                middle - text.height / 2.0,
                cx.white(0.85),
            );
        }
        // The slider between them: its line, the part heard, the knob under the pointer.
        let x0 = speaker.right() + cx.px(VOLUME_SPACING) + cx.px(KNOB) / 2.0;
        let x1 = text_right - text_w - cx.px(VOLUME_SPACING) - cx.px(KNOB) / 2.0;
        self.draw_volume_slider(cx, x0, x1, middle, volume);
        // The outputs, under the volume, scrolled by the wheel where they don't fit.
        let list = Rect::new(
            area.x,
            top + toggle + cx.px(AUDIO_SPACING),
            area.w,
            (area.bottom() - (top + toggle + cx.px(AUDIO_SPACING))).max(0.0),
        );
        let rows: Vec<(&Output, Option<Text>, Option<Text>, f64)> = self
            .outputs
            .iter()
            .map(|output| {
                let room = list.w
                    - 2.0 * cx.px(OUTPUT_PAD_X)
                    - cx.px(OUTPUT_ICON + OUTPUT_CHECK + 2.0 * OUTPUT_SPACING);
                let name = cx.fitted(&output.name, Style::RowTitle, room);
                let detail = (!output.detail.is_empty() && output.detail != output.name)
                    .then(|| cx.fitted(&output.detail, Style::SmallQuiet, room))
                    .flatten();
                let words = name.as_ref().map_or(0.0, |t| t.height)
                    + detail.as_ref().map_or(0.0, |t| t.height);
                let height = words.max(cx.px(OUTPUT_ICON)) + 2.0 * cx.px(OUTPUT_PAD_Y);
                (output, name, detail, height)
            })
            .collect();
        let content = rows.iter().map(|(.., h)| h).sum::<f64>()
            + cx.px(OUTPUTS_SPACING) * rows.len().saturating_sub(1) as f64;
        let most = (content - list.h).max(0.0);
        let scroll = self.outputs_scroll.get().clamp(0.0, most);
        self.outputs_scroll.set(scroll);
        self.outputs_extent.set((content, list.h));
        if rows.is_empty() {
            if let Some(none) = cx.line("No outputs", Style::SmallQuiet) {
                let _ = none.draw(
                    cx.context,
                    list.x + (list.w - none.width) / 2.0,
                    list.y + (list.h - none.height) / 2.0,
                    cx.white(0.5),
                );
            }
            return;
        }
        unsafe {
            cx.context.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: list.x as f32,
                    top: list.y as f32,
                    right: list.right() as f32,
                    bottom: list.bottom() as f32,
                },
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
        }
        let mut y = list.y - scroll;
        for (output, name, detail, height) in &rows {
            let row = Rect::new(list.x, y, list.w, *height);
            y += height + cx.px(OUTPUTS_SPACING);
            if row.bottom() < list.y || row.y > list.bottom() {
                continue;
            }
            if cx.glass {
                let fill = cx.hover_fill(row, |hover| match (output.active, hover) {
                    (true, true) => cx.white(0.12),
                    (true, false) => cx.white(0.08),
                    (false, true) => cx.white(0.1),
                    (false, false) => cx.white(0.0),
                });
                if fill.a > 0.0 {
                    cx.pill(row, cx.px(OUTPUT_RADIUS), fill);
                }
            } else {
                // The pointer's fill fades in on one not in use.
                let lit = cx.hover(row, super::HOVER);
                if output.active || lit > 0.0 {
                    let flat = cx.rgba(OUTPUT_FILL, 1.0);
                    let flat = if output.active {
                        flat
                    } else {
                        super::mix(cx.white(0.0), flat, lit)
                    };
                    cx.pill(row, cx.px(OUTPUT_RADIUS), flat);
                }
            }
            let icon = cx.px(OUTPUT_ICON);
            let mid = row.y + row.h / 2.0;
            cx.icon(
                if output.worn {
                    "isle-headphones-symbolic"
                } else {
                    "isle-speaker-device-symbolic"
                },
                row.x + cx.px(OUTPUT_PAD_X),
                mid - icon / 2.0,
                icon,
                1.0,
            );
            let words_x = row.x + cx.px(OUTPUT_PAD_X) + icon + cx.px(OUTPUT_SPACING);
            let words_h =
                name.as_ref().map_or(0.0, |t| t.height) + detail.as_ref().map_or(0.0, |t| t.height);
            let mut ty = mid - words_h / 2.0;
            if let Some(name) = name {
                let _ = name.draw(cx.context, words_x, ty, cx.white(1.0));
                ty += name.height;
            }
            if let Some(detail) = detail {
                let _ = detail.draw(
                    cx.context,
                    words_x,
                    ty,
                    cx.white(if cx.glass { 0.67 } else { 0.5 }),
                );
            }
            if output.active {
                let check = cx.px(OUTPUT_CHECK);
                cx.icon(
                    "isle-check-symbolic",
                    row.right() - cx.px(OUTPUT_PAD_X) - check,
                    mid - check / 2.0,
                    check,
                    1.0,
                );
            }
            // A click on a row that shows (not on its part scrolled out of the list).
            let shown_top = row.y.max(list.y);
            let shown = Rect::new(
                row.x,
                shown_top,
                row.w,
                row.bottom().min(list.bottom()) - shown_top,
            );
            cx.target(shown, Action::Music(Ask::Output(output.id.clone())));
        }
        unsafe {
            cx.context.PopAxisAlignedClip();
        }
    }

    /// The volume slider from `x0` to `x1` round `middle`: its line, the part heard, the knob under the pointer;
    /// a click or a drag anywhere along it sets the level (`level_at` reads the ends kept here).
    fn draw_volume_slider(&self, cx: &Cx, x0: f64, x1: f64, middle: f64, volume: Volume) {
        if x1 <= x0 {
            return;
        }
        let reach = Rect::new(
            x0 - cx.px(KNOB) / 2.0,
            middle - cx.px(SLIDER) / 2.0,
            x1 - x0 + cx.px(KNOB),
            cx.px(SLIDER),
        );
        let line_y = middle - cx.px(TRACK) / 2.0;
        cx.pill(
            Rect::new(x0, line_y, x1 - x0, cx.px(TRACK)),
            cx.px(2.0),
            cx.white(if cx.glass { 0.24 } else { 0.2 }),
        );
        let share = if volume.muted {
            0.0
        } else {
            volume.level.clamp(0.0, 1.0)
        };
        let fill = if cx.glass {
            cx.rgba(crate::look::accent(), 1.0)
        } else {
            cx.white(1.0)
        };
        if share > 0.0 {
            cx.pill(
                Rect::new(x0, line_y, (x1 - x0) * share, cx.px(TRACK)),
                cx.px(2.0),
                fill,
            );
        }
        let lit = cx.hover(reach, super::HOVER);
        if lit > 0.0 {
            let knob = cx.px(KNOB);
            cx.pill(
                Rect::around(x0 + (x1 - x0) * share, middle, knob, knob),
                knob / 2.0,
                cx.white(lit),
            );
        }
        cx.target(reach, Action::Music(Ask::Level(f64::NAN)));
        self.volume_ends.set(Some((x0, x1, reach)));
    }

    /// The seekbar: the line, the played part, the times either side (`_progress`); `left` where the elapsed time
    /// starts, the line from `x0` to `x1` on `row`.
    /// Returns the strip it drew in.
    fn draw_progress(
        &self,
        cx: &Cx,
        playing: &Playing,
        (left, x0, x1, row): (f64, f64, f64, f64),
    ) -> Rect {
        let fraction = playing.fraction_at(cx.now);
        let track_y = row - cx.px(TRACK) / 2.0;
        cx.pill(
            Rect::new(x0, track_y, x1 - x0, cx.px(TRACK)),
            cx.px(2.0),
            cx.white(if cx.glass { 0.24 } else { 0.2 }),
        );
        match self.swell(cx.now) {
            // The played part waving with the music, ending at the knob.
            Some((levels, phase)) => {
                let played = ((x1 - x0) * fraction).round();
                if played > 0.0 {
                    draw_wave(cx, x0, row, played, &levels, phase);
                }
                let knob = cx.px(KNOB);
                cx.pill(
                    Rect::around(x0 + (x1 - x0) * fraction, row, knob, knob),
                    knob / 2.0,
                    cx.white(1.0),
                );
            }
            // White, or on glass Windows' accent (where GNOME has its own blue) unless the wave is on
            // (`.isle-slider-fill`, `.isle-slider-white`).
            None if fraction > 0.0 => cx.pill(
                Rect::new(x0, track_y, (x1 - x0) * fraction, cx.px(TRACK)),
                cx.px(2.0),
                if cx.glass && !self.wave_on {
                    cx.rgba(crate::look::accent(), 1.0)
                } else {
                    cx.white(1.0)
                },
            ),
            None => {}
        }
        if playing.length_ms > 0.0 {
            // A seek anywhere along it, a little past its ends and as tall as its slider.
            let reach = cx.px(4.0);
            let bar = Rect::new(
                x0 - reach,
                row - cx.px(SLIDER),
                x1 - x0 + 2.0 * reach,
                2.0 * cx.px(SLIDER),
            );
            cx.target(bar, Action::Seek(f64::NAN));
            self.track_ends.set(Some((x0, x1)));
        }
        let ink = cx.white(if cx.glass { 0.73 } else { 0.6 });
        let position = playing.position_at(cx.now);
        let mut half = cx.px(SLIDER) / 2.0;
        if let Some(elapsed) = cx.line(&media::duration(position), Style::Time) {
            let _ = elapsed.draw(cx.context, left, row - elapsed.height / 2.0, ink);
            half = half.max(elapsed.height / 2.0);
        }
        // What is left, with a minus sign; nothing for a stream with no length (`_tickProgress`).
        let left_ms = format!("\u{2212}{}", media::duration(playing.length_ms - position));
        if let Some(remaining) = (playing.length_ms > 0.0)
            .then(|| cx.line(&left_ms, Style::Time))
            .flatten()
        {
            let right = x1 + cx.px(PROGRESS_SPACING + TIME_WIDTH);
            let _ = remaining.draw(
                cx.context,
                right - remaining.width,
                row - remaining.height / 2.0,
                ink,
            );
        }
        let (margin, right) = (cx.px(2.0), x1 + cx.px(PROGRESS_SPACING + TIME_WIDTH));
        Rect::new(
            left - margin,
            row - half - margin,
            right - left + 2.0 * margin,
            2.0 * (half + margin),
        )
    }

    /// Where the player's seekbar and times were last drawn (window pixels): what a tick of the song's time
    /// changes there and nowhere else; none on the lyrics, on "Volume and output" or with nothing playing.
    pub fn progress_strip(&self) -> Option<Rect> {
        self.strip.get()
    }

    /// The lyrics' layout: the player in a column at the left, the lines beside it (`_buildLyricsLayout`), laid out
    /// as wide as the island grows to; the lines come in as the island makes room for them (`uncover`).
    fn draw_lyrics(&self, cx: &Cx, area: Rect, playing: &Playing) {
        let full = Rect::new(
            area.x,
            area.y,
            cx.px(crate::layout::LYRICS_WIDTH - 2.0 * PAGE_INSET),
            area.h,
        );
        let side = Rect::new(full.x, full.y, cx.px(SIDE_WIDTH), full.h);
        self.draw_side(cx, side, playing);
        let pane = Rect::new(
            side.right() + cx.px(LAYOUT_SPACING),
            full.y,
            full.right() - side.right() - cx.px(LAYOUT_SPACING),
            full.h,
        );
        // How much of the view is still past the island's edge, less the page's own room at its right.
        let past = full.w - area.w;
        let covered = past - cx.px(PAGE_INSET);
        let uncovered = (1.0 - covered / cx.px(UNCOVER_FADE)).clamp(0.0, 1.0);
        if uncovered > 0.0 {
            let shown = Cx {
                alpha: cx.alpha * uncovered,
                ..*cx
            };
            self.draw_pane(&shown, pane, playing);
        }
    }

    /// The column beside the lyrics: the cover with the title (and the pin), artist and bars; the seekbar; the
    /// lyrics' toggle (on) and the transport.
    fn draw_side(&self, cx: &Cx, side: Rect, playing: &Playing) {
        let title = cx.line(&playing.song.title, Style::SideTitle);
        let artist_words = Some(playing.song.artist.clone())
            .filter(|words| !words.is_empty())
            .or_else(|| self.player_name(playing))
            .unwrap_or_default();
        let artist = cx.line(&artist_words, Style::SideArtist);
        let pin = cx.px(PIN_ICON + 2.0 * PIN_PADDING);
        let title_h = title.as_ref().map_or(0.0, |t| t.height).max(pin);
        let artist_h = artist.as_ref().map_or(0.0, |t| t.height);
        let texts_h = title_h
            + cx.px(TEXTS_SPACING)
            + artist_h
            + cx.px(TEXTS_SPACING + BARS_TOP + BARS_HEIGHT);
        let art = cx.px(SIDE_ART);
        let top_h = art.max(texts_h);
        let time_h = cx.line("0:00", Style::Time).map_or(0.0, |t| t.height);
        let progress_h = cx.px(SIDE_PROGRESS_TOP) + time_h.max(cx.px(SLIDER));
        let controls_h = cx.px(PLAY_ICON + 2.0 * BUTTON_PADDING);
        let total = top_h + progress_h + controls_h + 2.0 * cx.px(SIDE_SPACING);
        let mut y = (side.y + (side.h - total) / 2.0).round();
        // The top: the cover, and beside it the title with the pin, the artist, the bars.
        self.draw_cover(
            cx,
            side.x,
            y + (top_h - art) / 2.0,
            art,
            cx.px(SIDE_ART_RADIUS),
        );
        let texts_x = side.x + art + cx.px(TOP_SPACING);
        let texts_w = side.right() - texts_x;
        let mut ty = y + (top_h - texts_h) / 2.0;
        let pin_rect = Rect::new(side.right() - pin, ty + (title_h - pin) / 2.0, pin, pin);
        if let Some(title) = cx.fitted(
            &playing.song.title,
            Style::SideTitle,
            (texts_w - pin - cx.px(TITLE_SPACING)).max(1.0),
        ) {
            let _ = title.draw(
                cx.context,
                texts_x,
                ty + (title_h - title.height) / 2.0,
                cx.white(1.0),
            );
        }
        let hover = cx.hovered(pin_rect);
        mode_toggle(
            cx,
            pin_rect,
            (
                if self.pinned {
                    "isle-pin-fill"
                } else {
                    "isle-pin"
                },
                PIN_PADDING,
            ),
            self.pinned,
            if self.pinned || hover { 1.0 } else { 0.55 },
            Action::Music(Ask::Pin),
        );
        ty += title_h + cx.px(TEXTS_SPACING);
        if let Some(artist) = cx.fitted(&artist_words, Style::SideArtist, texts_w.max(1.0)) {
            let _ = artist.draw(
                cx.context,
                texts_x,
                ty,
                cx.white(if cx.glass { 0.73 } else { 0.6 }),
            );
        }
        ty += artist_h + cx.px(TEXTS_SPACING + BARS_TOP);
        // The bars: settled on screen, the island's own dance there (as the header's, `.isle-side-bars`); sliding in
        // or out, drawn at their rest, dimmed while the song is paused.
        let bar_h = cx.px(BARS_HEIGHT);
        if cx.live {
            self.side_bars_at
                .set(Some((texts_x, ty + bar_h / 2.0 + cx.shift, bar_h)));
        }
        let ink = cx.white(if playing.playing { 1.0 } else { PAUSED_BARS });
        for (i, rest) in BAR_REST.iter().enumerate().filter(|_| !cx.live) {
            let h = (bar_h * rest).max(cx.px(BAR_WIDTH));
            let x = texts_x + i as f64 * cx.px(BAR_WIDTH + BAR_SPACING);
            cx.pill(
                Rect::new(x, ty + (bar_h - h) / 2.0, cx.px(BAR_WIDTH), h),
                cx.px(BAR_WIDTH / 2.0),
                ink,
            );
        }
        y += top_h + cx.px(SIDE_SPACING);
        // The seekbar, its times as wide as the player's.
        let row = y + cx.px(SIDE_PROGRESS_TOP) + time_h.max(cx.px(SLIDER)) / 2.0;
        let x0 = side.x + cx.px(TIME_WIDTH + PROGRESS_SPACING);
        let x1 = side.right() - cx.px(TIME_WIDTH + PROGRESS_SPACING);
        self.draw_progress(cx, playing, (side.x, x0, x1, row));
        y += progress_h + cx.px(SIDE_SPACING);
        // The lyrics' toggle (on), and the transport in the middle of the column.
        let middle = y + controls_h / 2.0;
        let toggle = cx.px(MODE_ICON + 2.0 * BUTTON_PADDING);
        mode_toggle(
            cx,
            Rect::new(side.x, middle - toggle / 2.0, toggle, toggle),
            ("isle-lyrics-fill", BUTTON_PADDING),
            true,
            if cx.glass { 1.0 } else { 0.75 },
            Action::Music(Ask::Lyrics),
        );
        let skip = cx.px(SKIP_ICON + 2.0 * BUTTON_PADDING);
        let gap = cx.px(SIDE_TRANSPORT_SPACING);
        let centre = side.x + side.w / 2.0;
        let play = if playing.playing {
            "isle-pause-symbolic"
        } else {
            "isle-play-symbolic"
        };
        for (x, size, icon, command) in [
            (
                centre - controls_h / 2.0 - gap - skip / 2.0,
                skip,
                "isle-backward-symbolic",
                Command::Previous,
            ),
            (centre, controls_h, play, Command::PlayPause),
            (
                centre + controls_h / 2.0 + gap + skip / 2.0,
                skip,
                "isle-forward-symbolic",
                Command::Next,
            ),
        ] {
            transport_button(cx, Rect::around(x, middle, size, size), icon, command);
        }
    }

    /// The lines, or what is said with none (`LyricsPane`).
    fn draw_pane(&self, cx: &Cx, pane: Rect, playing: &Playing) {
        // Only this song's: another's (the lookup for this one not yet begun) shows as looking.
        let track = lyrics::TrackQuery {
            title: playing.song.title.clone(),
            artist: playing.song.artist.clone(),
            album: playing.song.album.clone(),
            length_s: playing.length_ms / 1000.0,
        }
        .key();
        let lyrics = self.lyrics.as_deref().filter(|l| l.track == track);
        let status = lyrics.map_or(Status::Loading, |l| l.status);
        let mut view = self.view.borrow_mut();
        view.update(cx, lyrics, status, pane);
        if !matches!(status, Status::Synced | Status::Plain) {
            if let Some(said) = lyrics::said(status) {
                draw_said(cx, pane, &said, view.started);
            }
            return;
        }
        let playing_now = playing.playing;
        if view.synced {
            view.follow(cx, playing.position_at(cx.now));
        }
        let fade_in = view.shown_at.map_or(1.0, |at| {
            ease_quad(cx.now.duration_since(at).as_secs_f64() / LYRICS_IN.as_secs_f64())
        });
        let scroll = view.scroll.value(cx.now);
        let most = view.most();
        let top_fade = scroll.min(cx.px(FADE)).max(0.0);
        let bottom_fade = (most - scroll).min(cx.px(FADE)).max(0.0);
        faded(cx.context, pane, top_fade, bottom_fade, fade_in, || {
            let mut top = pane.y - scroll;
            for (i, h) in view.heights.iter().copied().enumerate() {
                let row = Rect::new(pane.x, top, pane.w, h);
                top += h + cx.px(LINES_SPACING);
                if row.bottom() < pane.y || row.y > pane.bottom() {
                    continue;
                }
                let (opacity, scale) = view.look(i, cx.now);
                let line = &view.lines[i];
                let words = line.text.trim();
                let breathing = view
                    .breath
                    .filter(|(row, _)| *row == i as isize && playing_now)
                    .map(|(_, since)| since);
                scaled(cx.context, row.x, row.y + row.h / 2.0, scale, || {
                    if view.synced && words.is_empty() {
                        draw_dots(
                            cx,
                            row.x + cx.px(DOTS_PADDING.1),
                            row.y + cx.px(DOTS_PADDING.0),
                            1.0,
                            opacity,
                            breathing,
                        );
                    } else {
                        let style = if view.synced {
                            Style::Lyric
                        } else {
                            Style::LyricPlain
                        };
                        let shown = if words.is_empty() { "\u{266a}" } else { words };
                        if let Ok(text) = cx.texts.wrapped(cx.graphics, shown, style, pane.w) {
                            let ink = if view.synced { opacity } else { 0.85 };
                            let _ = text.draw(
                                cx.context,
                                row.x,
                                row.y + cx.px(LINE_PADDING),
                                cx.white(ink),
                            );
                        }
                    }
                });
                // A synced line plays the song from there.
                if view.synced {
                    let top = row.y.max(pane.y);
                    let bottom = row.bottom().min(pane.bottom());
                    cx.target(
                        Rect::new(row.x, top, row.w, (bottom - top).max(0.0)),
                        Action::Music(Ask::Line(line.time_ms.max(0))),
                    );
                }
            }
        });
    }
}

/// The lyrics view between frames (`LyricsPane`'s state): which lines, how they look and where the view is, each
/// eased to where it goes.
#[derive(Default)]
struct View {
    /// The track and its status the rows are of (`_key`), and the width, scale and size they are laid out at.
    key: String,
    status: Status,
    laid: (f64, f64),
    lines: Vec<LyricLine>,
    synced: bool,
    /// Each row's height at rest, in pixels.
    heights: Vec<f64>,
    /// The view's height last drawn.
    page: f64,
    /// The line sung, -1 before the first, -2 before any was looked for.
    current: isize,
    /// Each row's brightness and size.
    looks: Vec<(Eased, Eased)>,
    scroll: Eased,
    /// Scrolled by hand: the lines hold still until then.
    manual_until: Option<Instant>,
    /// New lyrics fade in from then; with none, what is said instead came then (its dots breathe from then).
    shown_at: Option<Instant>,
    started: Option<Instant>,
    /// The pause being sung, and since when its dots breathe.
    breath: Option<(isize, Instant)>,
}

impl View {
    /// Catches up with the lyrics: rebuilt only for another track or status, laid out again for another width
    /// (`update`, `_rebuild`).
    fn update(&mut self, cx: &Cx, lyrics: Option<&Lyrics>, status: Status, pane: Rect) {
        self.page = pane.h;
        // The same track goes from looking to synced, so both matter.
        let key = format!(
            "{}\u{1f}{status:?}",
            lyrics.map_or("", |l| l.track.as_str())
        );
        if key != self.key {
            self.key = key;
            self.status = status;
            let shows = matches!(status, Status::Synced | Status::Plain);
            self.synced = status == Status::Synced;
            self.lines = match lyrics {
                Some(lyrics) if shows => lyrics::shown_lines(lyrics),
                _ => Vec::new(),
            };
            self.current = -2;
            self.scroll = Eased::at(0.0, SCROLL_EASE);
            // All resting, as dim as the farthest to come, until `follow` picks the sung one.
            let rest = (
                Eased::at(90.0 / 255.0, LINE_EASE),
                Eased::at(RESTING_SCALE, LINE_EASE),
            );
            self.looks = if self.synced {
                vec![rest; self.lines.len()]
            } else {
                vec![(Eased::at(1.0, LINE_EASE), Eased::at(1.0, LINE_EASE)); self.lines.len()]
            };
            self.heights.clear();
            self.breath = None;
            // On show, new lyrics come in softly rather than at once.
            self.shown_at = (cx.live && !self.lines.is_empty()).then_some(cx.now);
            self.started = Some(cx.now);
        }
        let laid = (pane.w.round(), cx.scale);
        if self.heights.len() != self.lines.len() || laid != self.laid {
            self.laid = laid;
            self.heights = self
                .lines
                .iter()
                .map(|line| {
                    let words = line.text.trim();
                    if self.synced && words.is_empty() {
                        return cx.px(DOT + 2.0 * DOTS_PADDING.0);
                    }
                    let style = if self.synced {
                        Style::Lyric
                    } else {
                        Style::LyricPlain
                    };
                    let shown = if words.is_empty() { "\u{266a}" } else { words };
                    cx.texts
                        .wrapped(cx.graphics, shown, style, pane.w)
                        .map_or(0.0, |t| t.height)
                        + cx.px(2.0 * LINE_PADDING)
                })
                .collect();
            // Laid out anew: back to the one sung.
            if self.current >= -1 && self.manual_until.is_none_or(|until| cx.now > until) {
                let to = self.target(self.current, cx);
                self.scroll.jump(to);
            }
        }
    }

    /// The tallest the view scrolls: the lines and the room after them, less the view.
    fn most(&self) -> f64 {
        let n = self.heights.len() as f64;
        let content =
            self.heights.iter().sum::<f64>() + self.laid.1 * (LINES_SPACING * n + LINES_END);
        (content - self.page).max(0.0)
    }

    /// Where the view goes to put line `index` at the reading line (`_scrollTo`).
    fn target(&self, index: isize, cx: &Cx) -> f64 {
        let index = index.max(0) as usize;
        let Some(h) = self.heights.get(index) else {
            return 0.0;
        };
        let top: f64 = self.heights[..index]
            .iter()
            .map(|h| h + cx.px(LINES_SPACING))
            .sum();
        (top + h / 2.0 - self.page * ANCHOR).clamp(0.0, self.most())
    }

    /// Lights the line sung and glides it into place (`follow`): on screen settled, eased; while the page comes in
    /// (opening, or the tabs sliding), set there at once.
    fn follow(&mut self, cx: &Cx, position: f64) {
        if self.lines.is_empty() {
            return;
        }
        let shown = !cx.live;
        let index = lyrics::line_index_at(&self.lines, position);
        if index == self.current && !shown {
            return;
        }
        let changed = index != self.current;
        self.current = index;
        for (i, (opacity, scale)) in self.looks.iter_mut().enumerate() {
            let i = i as isize;
            let to = (
                lyrics::line_opacity(i, index),
                if i == index { 1.0 } else { RESTING_SCALE },
            );
            if shown {
                opacity.jump(to.0);
                scale.jump(to.1);
            } else {
                opacity.go(to.0, cx.now);
                scale.go(to.1, cx.now);
            }
        }
        // A pause sung breathes from when it came.
        let pause = usize::try_from(index)
            .ok()
            .and_then(|i| self.lines.get(i))
            .is_some_and(|line| line.text.trim().is_empty());
        if changed || self.breath.is_none() {
            self.breath = pause.then_some((index, cx.now));
        }
        if shown || self.manual_until.is_none_or(|until| cx.now > until) {
            let to = self.target(index, cx);
            if shown {
                self.scroll.jump(to);
            } else {
                self.scroll.go(to, cx.now);
            }
        }
    }

    /// Row `i`'s brightness and size now.
    fn look(&self, i: usize, now: Instant) -> (f64, f64) {
        self.looks.get(i).map_or((1.0, 1.0), |(opacity, scale)| {
            (opacity.value(now), scale.value(now))
        })
    }

    /// Whether anything still moves: a line easing, the view gliding, new lyrics fading in, dots breathing.
    fn moving(&self, now: Instant, playing: bool) -> bool {
        self.scroll.moving(now)
            || self
                .looks
                .iter()
                .any(|(opacity, scale)| opacity.moving(now) || scale.moving(now))
            || self
                .shown_at
                .is_some_and(|at| now.duration_since(at) < LYRICS_IN)
            || (self.breath.is_some() && playing && !self.lines.is_empty())
            || self.status == Status::Loading
    }
}

/// A value easing (ease-out-cubic) from where it was to where it goes, over `length` from `at`.
#[derive(Clone, Copy, Default)]
struct Eased {
    from: f64,
    to: f64,
    at: Option<Instant>,
    length: Duration,
}

impl Eased {
    fn at(value: f64, length: Duration) -> Self {
        Self {
            from: value,
            to: value,
            at: None,
            length,
        }
    }

    fn value(&self, now: Instant) -> f64 {
        match self.at {
            Some(at) => {
                let t = now.duration_since(at).as_secs_f64() / self.length.as_secs_f64().max(1e-3);
                self.from + (self.to - self.from) * ease(t)
            }
            None => self.to,
        }
    }

    fn moving(&self, now: Instant) -> bool {
        self.at
            .is_some_and(|at| now.duration_since(at) < self.length)
    }

    /// Eases to `to` from where it is now; nothing new when it goes there already.
    fn go(&mut self, to: f64, now: Instant) {
        if (to - self.to).abs() < 1e-6 {
            return;
        }
        self.from = self.value(now);
        self.to = to;
        self.at = Some(now);
    }

    fn jump(&mut self, to: f64) {
        self.from = to;
        self.to = to;
        self.at = None;
    }
}

/// Where the player's parts go, in window pixels: the cover's top left and side, the column's left edge and its
/// texts' top, the seekbar's ends and row, and each transport button's middle and size.
struct Layout {
    cover: (f64, f64, f64),
    column: f64,
    texts: f64,
    track: (f64, f64, f64),
    previous: (f64, f64, f64),
    play: (f64, f64, f64),
    next: (f64, f64, f64),
}

/// The column stacked from the page's middle with its lines' heights (Inter's line is 1.21 of its size), as
/// GNOME's column centres its rows.
fn layout(area: Rect, scale: f64) -> Layout {
    let side = COVER * scale;
    let middle = area.y + area.h / 2.0;
    let column = area.x + side + PLAYER_SPACING * scale;
    // Title and artist (1 px apart), the seekbar's row (6 px below them, 16 tall), the transport, 4 px between rows.
    let texts = (17.0 * 1.21 + 1.0 + 13.0 * 1.21) * scale;
    let transport_h = (PLAY_ICON + 2.0 * BUTTON_PADDING) * scale;
    let total = texts + (4.0 + 6.0 + SLIDER + 4.0) * scale + transport_h;
    let top = middle - total / 2.0;
    let row = top + texts + (4.0 + 6.0 + SLIDER / 2.0) * scale;
    let transport = row + (SLIDER / 2.0 + 4.0) * scale + transport_h / 2.0;
    let x0 = column + (TIME_WIDTH + PROGRESS_SPACING) * scale;
    let x1 = area.right() - (TIME_WIDTH + PROGRESS_SPACING) * scale;
    let centre = (column + area.right()) / 2.0;
    let skip = (SKIP_ICON + 2.0 * BUTTON_PADDING) * scale;
    let gap = TRANSPORT_SPACING * scale;
    Layout {
        cover: (area.x, middle - side / 2.0, side),
        column,
        texts: top,
        track: (x0, x1, row),
        previous: (
            centre - transport_h / 2.0 - gap - skip / 2.0,
            transport,
            skip,
        ),
        play: (centre, transport, transport_h),
        next: (
            centre + transport_h / 2.0 + gap + skip / 2.0,
            transport,
            skip,
        ),
    }
}

/// The speaker as loud as the output is (`audio.iconName`).
fn speaker_icon(volume: Volume) -> &'static str {
    match volume {
        Volume { muted: true, .. } => "isle-speaker-off-symbolic",
        Volume { level, .. } if level <= 0.0 => "isle-speaker-0-symbolic",
        Volume { level, .. } if level < 0.34 => "isle-speaker-1-symbolic",
        Volume { level, .. } if level < 0.67 => "isle-speaker-2-symbolic",
        _ => "isle-speaker-3-symbolic",
    }
}

/// Previous, play or pause, or next: a flat button, lit under the pointer.
pub(super) fn transport_button(cx: &Cx, rect: Rect, icon: &'static str, command: Command) {
    let glyph = rect.w - 2.0 * cx.px(BUTTON_PADDING);
    let lit = cx.hover(rect, super::HOVER);
    if lit > 0.0 {
        cx.pill(
            rect,
            rect.h / 2.0,
            cx.white(if cx.glass { 0.16 } else { 0.12 } * lit),
        );
    }
    let (x, y) = rect.middle();
    cx.icon(icon, x - glyph / 2.0, y - glyph / 2.0, glyph, 1.0);
    cx.target(rect, Action::Media(command));
}

/// One of Music's toggles (the lyrics', the pin): a flat round button, its icon at `ink`; lit while `on`
/// (`.isle-mode-toggle.on`: 0.16, on glass 0.22 under the pointer and a hairline of light along its top), else only
/// under the pointer (`.isle-button:hover`: 0.12, 0.16 on glass).
/// The switch to the next player: its app's icon (or a note where it has none), lit under the pointer as the other
/// head buttons are (`.isle-player-switch`).
fn switch_button(cx: &Cx, rect: Rect, logo: Option<&ID2D1Bitmap1>, ink: f64, action: Action) {
    let lit = cx.hover(rect, super::HOVER);
    let fill = if cx.glass { 0.16 } else { 0.12 } * lit;
    if fill > 0.0 {
        cx.pill(rect, rect.h / 2.0, cx.white(fill));
    }
    let size = cx.px(SWITCH_ICON);
    let (x, y) = rect.middle();
    match logo {
        Some(logo) => super::notifications::draw_logo(
            cx.context,
            logo,
            x - size / 2.0,
            y - size / 2.0,
            size,
            cx.alpha,
        ),
        None => cx.icon("isle-music", x - size / 2.0, y - size / 2.0, size, ink),
    }
    cx.target(rect, action);
}

fn mode_toggle(
    cx: &Cx,
    rect: Rect,
    (icon, padding): (&'static str, f64),
    on: bool,
    ink: f64,
    action: Action,
) {
    // Lit under the pointer, eased (`.isle-button`).
    let shade = |hover: bool| match (on, hover, cx.glass) {
        (true, true, true) => 0.22,
        (true, _, _) => 0.16,
        (false, true, true) => 0.16,
        (false, true, false) => 0.12,
        (false, false, _) => 0.0,
    };
    let lit = cx.hover(rect, super::HOVER);
    let fill = Some(shade(false) + (shade(true) - shade(false)) * lit).filter(|&fill| fill > 0.0);
    if on && !cx.glass {
        cx.pill(rect, rect.h / 2.0, cx.white(0.16));
    } else if let Some(fill) = fill {
        cx.pill(rect, rect.h / 2.0, cx.white(fill));
        if on && cx.glass {
            // The inset light along its top.
            let _ = paint::outline_pill(
                cx.context,
                [rect.x, rect.y, rect.w, rect.h],
                rect.h / 2.0,
                cx.white(0.04),
                cx.scale,
            );
        }
    }
    let size = rect.w - 2.0 * cx.px(padding);
    let (x, y) = rect.middle();
    cx.icon(icon, x - size / 2.0, y - size / 2.0, size, ink);
    cx.target(rect, action);
}

/// What the view says with no lines: its icon (or the dots, breathing while it looks), title and hint, in its
/// middle (`_showState`).
fn draw_said(cx: &Cx, pane: Rect, said: &lyrics::Said, since: Option<Instant>) {
    let title = cx.line(said.title, Style::LyricsTitle);
    let hint = said.hint.and_then(|hint| cx.line(hint, Style::LyricsHint));
    let lead = if said.dots {
        cx.px(STATE_DOTS.0 + DOT + STATE_DOTS.1)
    } else {
        cx.px(STATE_ICON + STATE_ICON_BELOW)
    };
    let mut height = lead + cx.px(STATE_SPACING) + title.as_ref().map_or(0.0, |t| t.height);
    if let Some(hint) = &hint {
        height += cx.px(STATE_SPACING) + hint.height;
    }
    let (middle_x, middle_y) = pane.middle();
    let mut y = middle_y - height / 2.0;
    if said.dots {
        let width = cx.px(3.0 * DOT + 2.0 * DOT_SPACING);
        draw_dots(
            cx,
            middle_x - width / 2.0,
            y + cx.px(STATE_DOTS.0),
            0.6,
            1.0,
            since,
        );
    } else if let Some(icon) = said.icon {
        let size = cx.px(STATE_ICON);
        cx.icon(
            icon,
            middle_x - size / 2.0,
            y,
            size,
            if cx.glass { 0.6 } else { 0.4 },
        );
    }
    y += lead + cx.px(STATE_SPACING);
    if let Some(title) = title {
        let _ = title.draw(cx.context, middle_x - title.width / 2.0, y, cx.white(0.85));
        y += title.height + cx.px(STATE_SPACING);
    }
    if let Some(hint) = hint {
        let _ = hint.draw(
            cx.context,
            middle_x - hint.width / 2.0,
            y,
            cx.white(if cx.glass { 0.7 } else { 0.55 }),
        );
    }
}

/// Three dots (a pause, or looking) with their top left at (`x`, `y`), white at `ink` and the row's `opacity`;
/// breathing from `since` (`PauseDots`): each in turn grows and brightens and back, for as long as it lasts.
fn draw_dots(cx: &Cx, x: f64, y: f64, ink: f64, opacity: f64, since: Option<Instant>) {
    let dot = cx.px(DOT);
    for i in 0..3 {
        let (grow, light) = match since {
            Some(since) => {
                let t = cx.now.duration_since(since).as_secs_f64() - i as f64 * BREATH_DELAY;
                if t < 0.0 {
                    (1.0, BREATH_REST)
                } else {
                    // There and back, eased in and out (EASE_IN_OUT_SINE, autoReverse).
                    let phase = (t / BREATH) % 2.0;
                    let v = if phase <= 1.0 { phase } else { 2.0 - phase };
                    let v = 0.5 - (v * std::f64::consts::PI).cos() / 2.0;
                    (
                        1.0 + (BREATH_SCALE - 1.0) * v,
                        BREATH_REST + (1.0 - BREATH_REST) * v,
                    )
                }
            }
            None => (1.0, 1.0),
        };
        let cx_ = x + i as f64 * cx.px(DOT + DOT_SPACING) + dot / 2.0;
        let cy = y + dot / 2.0;
        let r = dot / 2.0 * grow;
        let _ = paint::circle(cx.context, cx_, cy, r, cx.white(ink * light * opacity));
    }
}

/// Draws `draw` with the lines' edges faded over `top` and `bottom` pixels (St's vfade, only where there are more
/// lines that way), within `pane` and at `alpha`.
fn faded(
    context: &ID2D1DeviceContext5,
    pane: Rect,
    top: f64,
    bottom: f64,
    alpha: f64,
    draw: impl FnOnce(),
) {
    let bounds = D2D_RECT_F {
        left: pane.x as f32,
        top: pane.y as f32,
        right: pane.right() as f32,
        bottom: pane.bottom() as f32,
    };
    let brush = (top > 0.0 || bottom > 0.0)
        .then(|| fade_brush(context, pane, top, bottom).ok())
        .flatten();
    unsafe {
        let mut layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: bounds,
            geometricMask: std::mem::ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: alpha.clamp(0.0, 1.0) as f32,
            opacityBrush: std::mem::ManuallyDrop::new(brush),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        context.PushLayer(&layer, None);
        // Direct2D holds the brush while the layer lasts.
        std::mem::ManuallyDrop::drop(&mut layer.opacityBrush);
    }
    draw();
    unsafe { context.PopLayer() };
}

/// A brush clear at the view's edges and whole between them, for its fade.
fn fade_brush(
    context: &ID2D1DeviceContext5,
    pane: Rect,
    top: f64,
    bottom: f64,
) -> windows::core::Result<windows::Win32::Graphics::Direct2D::ID2D1Brush> {
    let h = pane.h.max(1.0);
    let clear = paint::color(1.0, 1.0, 1.0, 0.0);
    let whole = paint::color(1.0, 1.0, 1.0, 1.0);
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: if top > 0.0 { clear } else { whole },
        },
        D2D1_GRADIENT_STOP {
            position: (top / h).clamp(0.0, 0.5) as f32,
            color: whole,
        },
        D2D1_GRADIENT_STOP {
            position: (1.0 - bottom / h).clamp(0.5, 1.0) as f32,
            color: whole,
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: if bottom > 0.0 { clear } else { whole },
        },
    ];
    unsafe {
        let target: ID2D1RenderTarget = context.cast()?;
        let collection =
            target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let brush = context.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    x: pane.x as f32,
                    y: pane.y as f32,
                },
                endPoint: Vector2 {
                    x: pane.x as f32,
                    y: pane.bottom() as f32,
                },
            },
            None,
            &collection,
        )?;
        brush.cast()
    }
}

/// The island washed in `rgb` behind the lyrics: clear at its top, deepening to three quarters of the colour at
/// its bottom, at `strength` (island.js's 'wash' style), over its `shape` from `top` to `bottom`.
pub fn wash(
    context: &ID2D1DeviceContext5,
    shape: &ID2D1Geometry,
    rgb: [f64; 3],
    (top, bottom): (f64, f64),
    strength: f64,
) -> windows::core::Result<()> {
    let [r, g, b] = rgb;
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: paint::color(r, g, b, 0.0),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: paint::color(r, g, b, 0.75 * strength.clamp(0.0, 1.0)),
        },
    ];
    unsafe {
        let target: ID2D1RenderTarget = context.cast()?;
        let collection =
            target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let brush = context.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    x: 0.0,
                    y: top as f32,
                },
                endPoint: Vector2 {
                    x: 0.0,
                    y: bottom.max(top + 1.0) as f32,
                },
            },
            None,
            &collection,
        )?;
        context.FillGeometry(shape, &brush, None);
    }
    Ok(())
}

/// The cover's main colour, from a 12 px copy of it (colors.js's `vividColorOfFile`), decoded by Windows' imaging.
fn cover_color(bytes: &[u8]) -> Option<[f64; 3]> {
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
        WICDecodeMetadataCacheOnDemand,
    };
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    let size = lyrics::SAMPLE_SIZE;
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&frame, size, size, WICBitmapInterpolationModeFant)
            .ok()?;
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        let mut pixels = vec![0u8; (size * size * 4) as usize];
        converter
            .CopyPixels(std::ptr::null(), size * 4, &mut pixels)
            .ok()?;
        lyrics::vivid_color(pixels.as_chunks::<4>().0)
    }
}

/// The cover in `bytes` on `context`'s device, made no larger than COVER_MOST a side (Windows' decoder reads a
/// large JPEG at the smaller size straight away).
fn small_cover(context: &ID2D1DeviceContext5, bytes: &[u8]) -> windows::core::Result<ID2D1Bitmap1> {
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource,
        IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
        WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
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
        let (mut width, mut height) = (0u32, 0u32);
        frame.GetSize(&mut width, &mut height)?;
        let longest = width.max(height).max(1);
        let source: IWICBitmapSource = if longest > COVER_MOST {
            let k = f64::from(COVER_MOST) / f64::from(longest);
            let scaler = factory.CreateBitmapScaler()?;
            scaler.Initialize(
                &frame,
                ((f64::from(width) * k).round() as u32).max(1),
                ((f64::from(height) * k).round() as u32).max(1),
                WICBitmapInterpolationModeFant,
            )?;
            scaler.cast()?
        } else {
            frame.cast()?
        };
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &source,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeMedianCut,
        )?;
        context.CreateBitmapFromWicBitmap(&converter, None)
    }
}

/// Draws `draw` scaled by `scale` about (`x`, `y`) (a line's left middle, its pivot in lyrics.js).
fn scaled(context: &ID2D1DeviceContext5, x: f64, y: f64, scale: f64, draw: impl FnOnce()) {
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

/// Eased out, as Clutter's ease-out-cubic.
fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Eased out, as Clutter's ease-out-quad.
fn ease_quad(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

/// Nothing playing: its icon, "Nothing playing" and a hint, centred in the page.
fn draw_empty(cx: &Cx, area: Rect) {
    let (Some(title), Some(hint)) = (
        cx.line("Nothing playing", Style::Title),
        cx.line("Play something in Spotify or on YouTube", Style::Hint),
    ) else {
        return;
    };
    let icon_size = cx.px(28.0);
    let spacing = cx.px(4.0);
    let height = icon_size + cx.px(4.0) + spacing + title.height + spacing + hint.height;
    let (middle_x, middle_y) = area.middle();
    let mut y = middle_y - height / 2.0;
    cx.icon(
        "isle-music",
        middle_x - icon_size / 2.0,
        y,
        icon_size,
        if cx.glass { 0.56 } else { 0.35 },
    );
    y += icon_size + cx.px(4.0) + spacing;
    let _ = title.draw(cx.context, middle_x - title.width / 2.0, y, cx.white(1.0));
    y += title.height + spacing;
    let _ = hint.draw(
        cx.context,
        middle_x - hint.width / 2.0,
        y,
        cx.white(if cx.glass { 0.67 } else { 0.5 }),
    );
}

/// The played part, `played` pixels from `x0` along the seekbar's `row` (`_drawWave` in widgets.js): the plain line,
/// its lower edge still, its upper edge rising in soft swells as loud as the music is, which drift along and sink to
/// nothing at both ends, up to the slider's own top less a pixel.
fn draw_wave(cx: &Cx, x0: f64, row: f64, played: f64, levels: &[f64; LEVELS], phase: f64) {
    let line = cx.px(TRACK);
    cx.pill(
        Rect::new(x0, row - line / 2.0, played, line),
        (line / 2.0).min(played / 2.0),
        cx.white(1.0),
    );
    let top = row - line / 2.0;
    let most = (cx.px(SLIDER) / 2.0 - line / 2.0 - cx.px(1.0)).max(0.0);
    // Between the line's round ends, which stay as they are; a point a pixel.
    let (from, span) = (x0 + line / 2.0, (played - line).max(0.0));
    let (ends, wavelength) = (cx.px(WAVE_ENDS), cx.px(WAVELENGTH));
    let step = cx.px(1.0).max(1.0);
    let point = |x: f64, y: f64| Vector2 {
        x: x as f32,
        y: y as f32,
    };
    let filled = unsafe {
        (|| -> windows::core::Result<()> {
            let path = cx.context.GetFactory()?.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(point(from, top + 1.0), D2D1_FIGURE_BEGIN_FILLED);
            let mut x = 0.0f64;
            loop {
                let height = cava::wave_height(levels, x, span, ends, wavelength, phase);
                sink.AddLine(point(from + x, top - most * height));
                if x >= span {
                    break;
                }
                x = (x + step).min(span);
            }
            sink.AddLine(point(from + span, top + 1.0));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            let brush = paint::solid(cx.context, cx.white(1.0))?;
            cx.context
                .FillGeometry(&path.cast::<ID2D1Geometry>()?, &brush, None);
            Ok(())
        })()
    };
    let _ = filled;
}
