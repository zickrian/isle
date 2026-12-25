// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED;
use windows::Win32::Graphics::DirectWrite::DWRITE_HIT_TEST_METRICS;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, GCS_RESULTSTR,
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, ImmSetCandidateWindow,
    ImmSetCompositionWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetDoubleClickTime, GetKeyState, ReleaseCapture, SetCapture, SetFocus, VIRTUAL_KEY, VK_BACK,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_INSERT, VK_LEFT, VK_MENU,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GWL_EXSTYLE, GetCaretBlinkTime, GetCursorPos, GetForegroundWindow,
    GetMessageTime, GetShellWindow, GetSystemMetrics, GetWindowLongPtrW, HTCLIENT, IDC_IBEAM,
    IsWindow, IsWindowVisible, KillTimer, LoadCursorW, SC_CLOSE, SM_CXDOUBLECLK, SM_CYDOUBLECLK,
    SPI_GETCARETTIMEOUT, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCursor, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, SystemParametersInfoW, WA_INACTIVE, WM_ACTIVATE,
    WM_CAPTURECHANGED, WM_CHAR, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_SETCURSOR, WM_SYSCHAR,
    WM_SYSCOMMAND, WM_TIMER, WS_EX_NOACTIVATE,
};

use super::pages::{Action, Cx, Kind, Rect, reminders};
use super::paint::Text;
use super::text::Style;
use super::{App, LEAVE_MS, LEAVE_TIMER, point};
use crate::edit::{self, Edit};
use crate::layout::State;

/// The caret's blinking, a timer on the island's window.
pub const CARET_TIMER: usize = 40;
/// ClutterText's caret: 2 px wide (DEFAULT_CURSOR_SIZE), 2 px in from its line's top and bottom.
const CARET_WIDTH: f64 = 2.0;
const CARET_INSET: f64 = 2.0;
/// Windows' blink, and its caret timeout, when it doesn't say (its defaults).
const BLINK_MS: u32 = 530;
const CARET_TIMEOUT_MS: u32 = 5000;
/// Everything an input method's message says about its result (GCS_RESULTREADSTR, GCS_RESULTREADCLAUSE,
/// GCS_RESULTSTR, GCS_RESULTCLAUSE).
const RESULT_PARTS: u32 = 0x1E00;
/// The most of the clipboard read for a paste, in UTF-16 units: more than any field holds.
const PASTE_MAX: usize = 1 << 16;
/// The left button is held (MK_LBUTTON, in a mouse message's wParam).
pub(super) const LEFT_HELD: usize = 0x0001;

/// A field: the page it is on, and which of that page's fields.
pub type Place = (Kind, u8);

/// What a field tells its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// Enter: the page does what the field is for, and says whether typing goes on.
    Enter,
    /// Esc: the page lets go of it, and says whether typing goes on.
    Escape,
    /// The keyboard went elsewhere (a press elsewhere, another window, another field, the island closed).
    Left,
}

/// A press in a field, to count a double or a triple click.
#[derive(Debug, Clone, Copy)]
struct Press {
    at: u32,
    x: i32,
    y: i32,
    count: u32,
    place: Place,
}

/// Who has the keyboard on the island.
pub struct Typing {
    /// The field typed in, while the island has the keyboard.
    focus: Option<Place>,
    /// The window that had the keyboard before, given it back after.
    previous: Option<HWND>,
    /// A press in the field held: selecting as the pointer moves.
    dragging: bool,
    last_press: Option<Press>,
    /// Since when the caret has been still: after Windows' caret timeout it stops blinking.
    still_since: Instant,
    /// The first half of a character typed as two (an emoji from the emoji panel).
    high: Option<u16>,
    /// The page on screen, as last seen: a page that goes is told so.
    showing: Option<Kind>,
}

impl Default for Typing {
    fn default() -> Self {
        Self {
            focus: None,
            previous: None,
            dragging: false,
            last_press: None,
            still_since: Instant::now(),
            high: None,
            showing: None,
        }
    }
}

impl Typing {
    /// Whether a field has the keyboard (the island then stays open with the pointer away).
    pub fn held(&self) -> bool {
        self.focus.is_some()
    }
}

/// How a field looks: GNOME's entry styles on the island.
#[derive(Debug, Clone, Copy)]
pub struct FieldLook {
    pub style: Style,
    /// Its box's fill at rest, under the pointer and while typed in (none: no box), the box's corners, the room
    /// inside it at the left and the right, and the ring round it while typed in (CSS px).
    pub fill: [Option<([f64; 3], f64)>; 3],
    pub radius: f64,
    pub padding: (f64, f64),
    pub ring: Option<([f64; 3], f64)>,
    /// The placeholder's opacity, and how far in from the words' start it begins.
    pub placeholder: f64,
    pub indent: f64,
    pub caret: [f64; 3],
    pub selection: ([f64; 3], f64),
    /// Its words end at its right (a number), the caret's room kept after them, rather than start at its left.
    pub end: bool,
    /// Its words wrap by word onto at most this many lines (the field drawn as tall as they take), and what is typed
    /// must fit on them at this width (pixels); none: one line that scrolls.
    pub wrap: Option<(usize, f64)>,
    /// Wrapped words past their most lines scroll to keep the caret in view, rather than being refused.
    pub scrolls: bool,
}

const WHITE: [f64; 3] = [1.0, 1.0, 1.0];

impl FieldLook {
    /// `.isle-reminder-field`: no box, the words as the titles above; a white caret; a quiet white selection on black
    /// (0.28), Windows' accent at 0.6 on glass (GNOME's own blue there); the placeholder 0.45, 0.72 on glass.
    pub fn reminder(glass: bool, style: Style) -> Self {
        let accent = crate::look::accent();
        Self {
            style,
            fill: [None; 3],
            radius: 0.0,
            padding: (0.0, 0.0),
            ring: None,
            placeholder: if glass { 0.72 } else { 0.45 },
            indent: 0.0,
            caret: WHITE,
            selection: if glass { (accent, 0.6) } else { (WHITE, 0.28) },
            end: false,
            wrap: None,
            scrolls: false,
        }
    }

    /// `.isle-entry` (the Calendar's field, with its own padding: `.isle-cal-add`'s 0 12 0 11): a pill, #1c1c1e and
    /// #2c2c2e typed in; on glass white at 0.1 and 0.14 with a ring in the accent 2 px inside.
    pub fn entry(glass: bool, style: Style, padding: (f64, f64)) -> Self {
        let rest = if glass {
            (WHITE, 0.1)
        } else {
            ([0.11, 0.11, 0.118], 1.0)
        };
        let typed = if glass {
            (WHITE, 0.14)
        } else {
            ([0.173, 0.173, 0.18], 1.0)
        };
        let accent = crate::look::accent();
        Self {
            style,
            fill: [Some(rest), Some(rest), Some(typed)],
            radius: 999.0,
            padding,
            ring: glass.then_some((accent, 0.7)),
            placeholder: if glass { 0.72 } else { 0.45 },
            indent: 6.0,
            caret: accent,
            selection: (accent, 0.5),
            end: false,
            wrap: None,
            scrolls: false,
        }
    }

    /// `.isle-stepper-entry` (the Timer's lengths): no box until the pointer is on it (white at 0.08, 0.12 on glass) or
    /// it is typed in (0.16, 0.2), 6 px corners, its number 10 px in from both sides.
    pub fn stepper(glass: bool, style: Style) -> Self {
        let accent = crate::look::accent();
        Self {
            style,
            fill: [
                None,
                Some((WHITE, if glass { 0.12 } else { 0.08 })),
                Some((WHITE, if glass { 0.2 } else { 0.16 })),
            ],
            radius: 6.0,
            padding: (crate::calendar::FIELD_INSET, crate::calendar::FIELD_INSET),
            ring: None,
            placeholder: if glass { 0.72 } else { 0.45 },
            indent: 0.0,
            caret: if glass { accent } else { WHITE },
            selection: if glass { (accent, 0.5) } else { (WHITE, 0.28) },
            end: true,
            wrap: None,
            scrolls: false,
        }
    }
}

/// What a field last drew: where, its words as laid out and where they began (they scroll), its line's height.
struct Shown {
    x: f64,
    y: f64,
    line: f64,
    /// Its words wrap: on how many lines at most, at what width of words (pixels), in what style (`FieldLook::wrap`).
    wrap: Option<(usize, f64, Style)>,
    scale: f64,
    words: String,
    text: Option<Text>,
}

/// A one-line field on the island.
pub struct Field {
    pub edit: Edit,
    placeholder: Cell<&'static str>,
    focused: bool,
    caret_on: bool,
    /// An input method is composing in it (in its own window, at the caret): no placeholder meanwhile, as
    /// StEntry hides its hint while there is text being composed.
    composing: bool,
    /// How far its words are scrolled to keep the caret in view (pixels).
    scroll: Cell<f64>,
    /// The same down its lines, for wrapped words that scroll (`FieldLook::scrolls`).
    scroll_down: Cell<f64>,
    shown: RefCell<Option<Shown>>,
}

/// An empty field with no placeholder yet, taking a line's worth (a page's own sets its words).
impl Default for Field {
    fn default() -> Self {
        Self::new("", 1000)
    }
}

impl Field {
    /// An empty field showing `placeholder`, taking at most `max` characters.
    pub fn new(placeholder: &'static str, max: usize) -> Self {
        Self {
            edit: Edit::new(max),
            placeholder: Cell::new(placeholder),
            focused: false,
            caret_on: true,
            composing: false,
            scroll: Cell::new(0.0),
            scroll_down: Cell::new(0.0),
            shown: RefCell::default(),
        }
    }

    /// Another placeholder (the Calendar's add field and time row set theirs).
    pub fn set_placeholder(&self, placeholder: &'static str) {
        self.placeholder.set(placeholder);
    }

    /// Whether it is typed in.
    pub fn focused(&self) -> bool {
        self.focused
    }

    /// Where words `width` wide start in `rect` for a look whose words end at its right: the caret's room after
    /// them, so a number sits where it does typed in or not.
    pub fn end_x(cx: &Cx, rect: Rect, look: &FieldLook, width: f64) -> f64 {
        rect.right() - cx.px(look.padding.1) - cx.px(CARET_WIDTH) - width
    }

    /// How many lines its words take in a box `width` wide (pixels) with `look`: one unless they wrap, at most as
    /// many as the look allows.
    pub fn lines(&self, cx: &Cx, width: f64, look: &FieldLook) -> usize {
        let Some((most, _)) = look.wrap else {
            return 1;
        };
        let words = self.edit.text();
        if words.is_empty() {
            return 1;
        }
        let inner = width - cx.px(look.padding.0 + look.padding.1) - cx.px(CARET_WIDTH);
        cx.texts
            .unkept_wrapped(cx.graphics, words, look.style, inner)
            .map_or(1, |(_, lines)| lines.min(most))
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
        self.caret_on = true;
        self.composing = false;
    }

    /// Draws it in `rect` (window pixels), its words centred down it.
    pub fn draw(&self, cx: &Cx, rect: Rect, look: &FieldLook) {
        let state = if self.focused {
            2
        } else if cx.hovered(rect) {
            1
        } else {
            0
        };
        if let Some((rgb, opacity)) = look.fill[state] {
            cx.pill(
                rect,
                cx.px(look.radius).min(rect.h / 2.0),
                cx.rgba(rgb, opacity),
            );
        }
        if let (true, Some((rgb, opacity))) = (self.focused, look.ring) {
            // Two pixels inside its edge (an inset box-shadow).
            let _ = super::paint::outline_pill(
                cx.context,
                [rect.x, rect.y, rect.w, rect.h],
                cx.px(look.radius).min(rect.h / 2.0),
                cx.rgba(rgb, opacity),
                cx.px(2.0),
            );
        }
        let inner = Rect::new(
            rect.x + cx.px(look.padding.0),
            rect.y,
            (rect.w - cx.px(look.padding.0 + look.padding.1)).max(0.0),
            rect.h,
        );
        let words = self.edit.text();
        let caret = cx.px(CARET_WIDTH);
        // Wrapped, the caret's room is kept at every line's end, as it is after one line's words.
        let wrap = look
            .wrap
            .map(|(most, _)| (most, (inner.w - caret).max(1.0)));
        let mut all = 1;
        let (text, lines) = match (words.is_empty(), wrap) {
            (true, _) => (None, 1),
            (false, Some((most, width))) => cx
                .texts
                .unkept_wrapped(cx.graphics, words, look.style, width)
                .map_or((None, 1), |(text, lines)| {
                    all = lines;
                    (Some(text), lines.min(most))
                }),
            (false, None) => (cx.texts.unkept(cx.graphics, words, look.style).ok(), 1),
        };
        let line = match &text {
            Some(text) if wrap.is_none() => text.height,
            _ => cx.line("", look.style).map(|t| t.height).unwrap_or(inner.h),
        };
        // Its lines centred down it: a box grown a line at a time keeps its first line where one line sits.
        let top = inner.y + (inner.h - lines as f64 * line) / 2.0;
        let (caret_x, caret_y) = text
            .as_ref()
            .map(|t| point_of(t, words, self.edit.caret()))
            .unwrap_or((0.0, 0.0));
        // More lines than it shows: typed in, the caret's line stays in view; at rest, they show from the first.
        let mut down = 0.0;
        if self.focused && look.scrolls && all > lines {
            let room = (lines - 1) as f64 * line;
            down = self.scroll_down.get().clamp(caret_y - room, caret_y);
            down = down.clamp(0.0, (all - lines) as f64 * line);
        }
        self.scroll_down.set(down);
        let y = top - down;
        // Typed in, the caret stays in view; at rest, the words show from their start. Wrapped, they never scroll.
        let mut scroll = 0.0;
        if self.focused && wrap.is_none() {
            let room = (inner.w - caret).max(0.0);
            let width = text.as_ref().map(|t| t.width).unwrap_or(0.0);
            scroll = self.scroll.get();
            if caret_x - scroll > room {
                scroll = caret_x - room;
            }
            if caret_x < scroll {
                scroll = caret_x;
            }
            scroll = scroll.min((width - room).max(0.0)).max(0.0);
        }
        let width = text.as_ref().map(|t| t.width).unwrap_or(0.0);
        // Words that end at the right and fit: there, unscrolled.
        if look.end && width + caret <= inner.w {
            scroll = width + caret - inner.w;
        }
        self.scroll.set(scroll.max(0.0));
        let x = inner.x - scroll;
        let view = if all > lines {
            Rect::new(inner.x, top, inner.w, lines as f64 * line)
        } else {
            inner
        };
        clipped(cx, view, || {
            if let (true, Some(text)) = (self.focused && self.edit.has_selection(), &text) {
                let (rgb, opacity) = look.selection;
                for part in parts(text, words, self.edit.selection()) {
                    cx.pill(
                        Rect::new(
                            x + f64::from(part.left),
                            y + f64::from(part.top),
                            f64::from(part.width),
                            f64::from(part.height),
                        ),
                        0.0,
                        cx.rgba(rgb, opacity),
                    );
                }
            }
            match &text {
                Some(text) => {
                    let _ = text.draw(cx.context, x, y, cx.white(1.0));
                }
                None if !self.placeholder.get().is_empty() && !self.composing => {
                    if let Some(hint) = cx.line(self.placeholder.get(), look.style) {
                        let _ = hint.draw(
                            cx.context,
                            inner.x + cx.px(look.indent),
                            y,
                            cx.white(look.placeholder),
                        );
                    }
                }
                None => {}
            }
            if self.focused && self.caret_on && !self.edit.has_selection() {
                cx.pill(
                    Rect::new(
                        (x + caret_x).round(),
                        y + caret_y + cx.px(CARET_INSET),
                        caret,
                        (line - cx.px(2.0 * CARET_INSET)).max(1.0),
                    ),
                    0.0,
                    cx.rgba(look.caret, 1.0),
                );
            }
        });
        *self.shown.borrow_mut() = Some(Shown {
            x,
            y,
            line,
            wrap: look.wrap.filter(|_| !look.scrolls).map(|(most, width)| {
                let words = width - cx.px(look.padding.0 + look.padding.1) - caret;
                (most, words.max(1.0), look.style)
            }),
            scale: cx.scale,
            words: words.to_owned(),
            text,
        });
    }

    /// Where a press at (`x`, `y`) puts the caret, and the character it is on (for a double click), by what is on
    /// screen.
    fn position_at(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let shown = self.shown.borrow();
        let shown = shown.as_ref()?;
        let Some(text) = &shown.text else {
            return Some((0, 0));
        };
        let mut trailing = windows::core::BOOL::default();
        let mut inside = windows::core::BOOL::default();
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        unsafe {
            text.layout
                .HitTestPoint(
                    (x - shown.x) as f32,
                    (y - shown.y) as f32,
                    &mut trailing,
                    &mut inside,
                    &mut hit,
                )
                .ok()?;
        }
        let unit = hit.textPosition + if trailing.as_bool() { hit.length } else { 0 };
        let words = self.edit.text();
        Some((
            edit::snap(words, edit::byte_at(&shown.words, unit)),
            edit::snap(words, edit::byte_at(&shown.words, hit.textPosition)),
        ))
    }

    /// How its words must fit, as last drawn: on how many lines at most, at what width, in what style.
    fn fit(&self) -> Option<(usize, f64, Style)> {
        self.shown.borrow().as_ref().and_then(|shown| shown.wrap)
    }

    /// The caret as last drawn: a line's height, at its place.
    fn caret_rect(&self) -> Option<Rect> {
        let shown = self.shown.borrow();
        let shown = shown.as_ref()?;
        let caret = edit::snap(&shown.words, self.edit.caret());
        let (x, y) = shown
            .text
            .as_ref()
            .map(|t| point_of(t, &shown.words, caret))
            .unwrap_or((0.0, 0.0));
        Some(Rect::new(
            shown.x + x,
            shown.y + y,
            CARET_WIDTH * shown.scale,
            shown.line,
        ))
    }
}

/// Where in `text` (laid out from `words`) the caret at byte `at` is: how far across, and its line's top. Wrapped,
/// never past the line's width: a caret after whitespace hanging at a line's end shows at the end of that line.
fn point_of(text: &Text, words: &str, at: usize) -> (f64, f64) {
    let (x, y) = hanging_point_of(text, words, at);
    let most = f64::from(unsafe { text.layout.GetMaxWidth() });
    (x.min(most), y)
}

/// As `point_of`, past the line's width where its whitespace hangs.
fn hanging_point_of(text: &Text, words: &str, at: usize) -> (f64, f64) {
    let unit = edit::utf16_at(words, at);
    let total = words.encode_utf16().count() as u32;
    if unit == 0 || total == 0 {
        return (0.0, 0.0);
    }
    // At the end, the last character's far edge.
    let (position, trailing) = if unit >= total {
        (total - 1, true)
    } else {
        (unit, false)
    };
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let mut hit = DWRITE_HIT_TEST_METRICS::default();
    unsafe {
        text.layout
            .HitTestTextPosition(position, trailing, &mut x, &mut y, &mut hit)
    }
    .map(|()| (f64::from(x), f64::from(hit.top)))
    .unwrap_or((0.0, 0.0))
}

/// The boxes `range` of `words` takes in `text` (one, but for words running right to left among others).
fn parts(text: &Text, words: &str, range: std::ops::Range<usize>) -> Vec<DWRITE_HIT_TEST_METRICS> {
    let start = edit::utf16_at(words, range.start);
    let end = edit::utf16_at(words, range.end);
    if end <= start {
        return Vec::new();
    }
    let ask = |boxes: &mut [DWRITE_HIT_TEST_METRICS]| {
        let mut count = 0u32;
        let asked = unsafe {
            text.layout
                .HitTestTextRange(start, end - start, 0.0, 0.0, Some(boxes), &mut count)
        };
        (asked.is_ok(), count as usize)
    };
    let mut boxes = vec![DWRITE_HIT_TEST_METRICS::default(); 4];
    let (mut fits, mut count) = ask(&mut boxes);
    if !fits && count > boxes.len() {
        boxes.resize(count, DWRITE_HIT_TEST_METRICS::default());
        (fits, count) = ask(&mut boxes);
    }
    if !fits {
        return Vec::new();
    }
    boxes.truncate(count);
    boxes
}

/// Draws `draw` cut to `rect` across, and a pixel past it up and down (the caret's line).
fn clipped(cx: &Cx, rect: Rect, draw: impl FnOnce()) {
    if rect.w <= 0.0 {
        return;
    }
    unsafe {
        cx.context.PushAxisAlignedClip(
            &D2D_RECT_F {
                left: rect.x as f32,
                top: (rect.y - cx.scale) as f32,
                right: rect.right() as f32,
                bottom: (rect.bottom() + cx.scale) as f32,
            },
            D2D1_ANTIALIAS_MODE_ALIASED,
        );
        draw();
        cx.context.PopAxisAlignedClip();
    }
}

/// The field a click on `action` lands in, if it is one.
fn field_of(action: &Action) -> Option<Place> {
    match action {
        Action::Reminders(reminders::Ask::Field(which)) => Some((Kind::Reminders, *which)),
        Action::Calendar(super::pages::calendar::Ask::Add) => Some((Kind::Calendar, 0)),
        Action::Calendar(super::pages::calendar::Ask::TimeField(which)) => {
            Some((Kind::Calendar, which + 1))
        }
        Action::Calendar(super::pages::calendar::Ask::EditField(which)) => {
            Some((Kind::Calendar, which + 3))
        }
        Action::Timer(super::pages::timer::Ask::Field(length)) => {
            Some((Kind::Timer, length.index() as u8))
        }
        Action::Shelf(super::pages::shelf::Ask::Clip(super::pages::shelf::ClipAsk::Search)) => {
            Some((Kind::Shelf, 0))
        }
        _ => None,
    }
}

/// What of `typed` the field at `place` takes: a number's field (the Timer's lengths) only digits, typed, pasted
/// or composed.
fn taken(place: Place, typed: &str) -> std::borrow::Cow<'_, str> {
    if place.0 == Kind::Timer {
        typed.chars().filter(char::is_ascii_digit).collect()
    } else {
        typed.into()
    }
}

fn key_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

/// Windows' caret blink, none if it doesn't blink.
fn blink_ms() -> Option<u32> {
    match unsafe { GetCaretBlinkTime() } {
        u32::MAX => None,
        0 => Some(BLINK_MS),
        ms => Some(ms),
    }
}

/// How long the caret blinks once still (Settings → Accessibility → Text cursor).
fn caret_timeout() -> Duration {
    let mut ms = CARET_TIMEOUT_MS;
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCARETTIMEOUT,
            0,
            Some((&raw mut ms).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if read.is_err() {
        ms = CARET_TIMEOUT_MS;
    }
    Duration::from_millis(u64::from(ms))
}

/// The clipboard's text, if it has any.
fn clipboard(hwnd: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(hwnd)).ok()?;
        let words = GetClipboardData(u32::from(CF_UNICODETEXT.0))
            .ok()
            .and_then(|handle| {
                let memory = HGLOBAL(handle.0);
                let start = GlobalLock(memory) as *const u16;
                if start.is_null() {
                    return None;
                }
                let units = (GlobalSize(memory) / 2).min(PASTE_MAX);
                let all = std::slice::from_raw_parts(start, units);
                let end = all.iter().position(|&unit| unit == 0).unwrap_or(units);
                let words = String::from_utf16_lossy(&all[..end]);
                let _ = GlobalUnlock(memory);
                Some(words)
            });
        let _ = CloseClipboard();
        words
    }
}

/// Puts `words` on the clipboard.
pub(super) fn set_clipboard(hwnd: HWND, words: &str) {
    let wide: Vec<u16> = words.encode_utf16().chain(Some(0)).collect();
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let start = GlobalLock(memory) as *mut u16;
            if start.is_null() {
                let _ = windows::Win32::Foundation::GlobalFree(Some(memory));
            } else {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), start, wide.len());
                let _ = GlobalUnlock(memory);
                // Taken, it is the clipboard's; not taken, still ours to free.
                if SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memory.0))).is_err() {
                    let _ = windows::Win32::Foundation::GlobalFree(Some(memory));
                }
            }
        }
        let _ = CloseClipboard();
    }
}

/// What an input method composed, once it is done.
fn composed(hwnd: HWND) -> Option<String> {
    unsafe {
        let context = ImmGetContext(hwnd);
        if context.is_invalid() {
            return None;
        }
        let bytes = ImmGetCompositionStringW(context, GCS_RESULTSTR, None, 0);
        let words = (bytes > 0)
            .then(|| {
                let mut units = vec![0u16; bytes as usize / 2];
                let got = ImmGetCompositionStringW(
                    context,
                    GCS_RESULTSTR,
                    Some(units.as_mut_ptr().cast()),
                    bytes as u32,
                );
                (got > 0).then(|| {
                    String::from_utf16_lossy(&units[..(got as usize / 2).min(units.len())])
                })
            })
            .flatten();
        let _ = ImmReleaseContext(hwnd, context);
        words
    }
}

impl App {
    /// The field at `place`, while its page has it.
    fn field_mut(&mut self, (page, which): Place) -> Option<&mut Field> {
        match page {
            Kind::Reminders => self.island.reminders.field_mut(which),
            Kind::Calendar => self.island.calendar.field_mut(which),
            Kind::Timer => self.island.timer.field_mut(which),
            Kind::Shelf if which == 0 && self.island.shelf.clips.searching => {
                Some(&mut self.island.shelf.clips.search)
            }
            _ => None,
        }
    }

    /// Tells `place`'s page what its field said; whether typing in it goes on.
    fn tell_field(&mut self, (page, which): Place, said: Said) -> bool {
        match page {
            Kind::Reminders => self.reminders_field(which, said),
            Kind::Calendar => self.calendar_field(which, said),
            Kind::Timer => self.timer_field(which, said),
            Kind::Shelf => self.clips_search_field(said),
            _ => false,
        }
    }

    /// Puts `typed` in the field at `place` (over what is selected). In a field that wraps onto a few lines, only as
    /// much of it as still fits on them: a character that would start a line past them is refused, a paste cut after
    /// its last whole word that fits; either leaves the field full (`Edit::fill`). Whether the field changed.
    fn field_insert(&mut self, place: Place, typed: &str) -> bool {
        let Some(field) = self.field_mut(place) else {
            return false;
        };
        let Some((most, width, style)) = field.fit() else {
            return field.edit.insert(typed);
        };
        let before = field.edit.clone();
        let with = |upto: usize| {
            let mut edit = before.clone();
            edit.insert(&typed[..upto]);
            edit
        };
        let fits = |edit: &Edit| {
            let words = edit.text();
            self.island
                .texts
                .unkept_wrapped(&self.graphics, words, style, width)
                .is_ok_and(|(text, lines)| {
                    edit::held(
                        lines,
                        most,
                        hanging_point_of(&text, words, words.len()).0,
                        width,
                    )
                })
        };
        let mut edit = with(typed.len());
        let cut = !fits(&edit);
        if cut {
            // The longest start of it that fits (none: refused), found by halving.
            let ends: Vec<usize> = typed.char_indices().map(|(at, _)| at).collect();
            let (mut fitting, mut over) = (0, ends.len());
            while over - fitting > 1 {
                let middle = (fitting + over) / 2;
                if fits(&with(ends[middle])) {
                    fitting = middle;
                } else {
                    over = middle;
                }
            }
            // Never half a character (an emoji and its skin tone).
            let fits = edit::snap(typed, ends.get(fitting).copied().unwrap_or(0));
            edit = with(edit::word_cut(typed, fits));
        }
        let changed = edit != before;
        if cut {
            edit.fill();
        }
        if let Some(field) = self.field_mut(place) {
            field.edit = edit;
        }
        changed
    }

    /// The island drawn again as it is, unless it is moving (then each frame draws it).
    pub(super) fn redraw(&mut self) {
        if !self.island.moving() {
            let _ = self.island.draw(&self.graphics);
        }
    }

    /// The island's messages for typing, before anything else sees them: the result of those it took, none for
    /// the rest (and for these too, when nothing is typed).
    pub(super) fn field_message(
        &mut self,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let done = Some(LRESULT(0));
        match message {
            WM_LBUTTONDOWN => {
                self.field_press(point(lparam));
                None
            }
            WM_MOUSEMOVE if self.typing.dragging => {
                self.field_drag(point(lparam), wparam);
                done
            }
            WM_LBUTTONUP if self.typing.dragging => {
                // The end of a press in a field: not a click on what it was let go over.
                self.end_drag();
                done
            }
            WM_CAPTURECHANGED => {
                self.typing.dragging = false;
                None
            }
            WM_SETCURSOR => self.field_cursor(lparam),
            WM_TIMER if wparam.0 == CARET_TIMER => {
                self.blink();
                done
            }
            WM_SYSCOMMAND if (wparam.0 & 0xFFF0) as u32 == SC_CLOSE => {
                // Alt+F4 while the island has the keyboard: typing ends; the island stays (Isle quits from its
                // icon's menu).
                self.stop_typing(true);
                done
            }
            _ if self.typing.focus.is_none() => None,
            WM_ACTIVATE => {
                if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                    // Another window took the keyboard: typing ends there.
                    self.stop_typing(false);
                }
                None
            }
            WM_KEYDOWN => self.field_key(wparam.0 as u16),
            WM_CHAR => {
                self.field_char(wparam.0 as u16);
                done
            }
            // Alt and a letter: no menu to open, so not the beep Windows answers it with.
            WM_SYSCHAR => done,
            WM_IME_STARTCOMPOSITION | WM_IME_ENDCOMPOSITION => {
                let composing = message == WM_IME_STARTCOMPOSITION;
                if let Some(field) = self.typing.focus.and_then(|place| self.field_mut(place)) {
                    field.composing = composing;
                }
                self.redraw();
                self.place_ime();
                None
            }
            WM_IME_COMPOSITION if (lparam.0 as u32) & GCS_RESULTSTR.0 != 0 => {
                Some(self.ime_result(wparam, lparam))
            }
            WM_IME_COMPOSITION => {
                self.place_ime();
                None
            }
            _ => None,
        }
    }

    /// Gives the field at `place` the keyboard: the island's window takes it from the one that had it, or keeps
    /// it, from another field. False if Windows wouldn't give it (another window holds it), or there is no field.
    pub(super) fn focus_field(&mut self, place: Place) -> bool {
        if self.island.state != State::Open || self.island.hidden || self.field_mut(place).is_none()
        {
            return false;
        }
        match self.typing.focus {
            Some(focus) if focus == place => {}
            Some(focus) => {
                // From one field to another: the one left is done with; the keyboard stays.
                if let Some(field) = self.field_mut(focus) {
                    field.set_focused(false);
                }
                self.typing.focus = None;
                self.tell_field(focus, Said::Left);
                self.typing.focus = Some(place);
            }
            None => {
                if !self.take_keyboard() {
                    return false;
                }
                self.typing.focus = Some(place);
            }
        }
        match self.field_mut(place) {
            Some(field) => field.set_focused(true),
            // Gone as the last one finished (its page rebuilt): the keyboard goes back.
            None => {
                self.release(true);
                return false;
            }
        }
        self.field_moved();
        true
    }

    /// Ends typing: the page is told, the keyboard goes back (`back`: to the window that had it, when another
    /// isn't taking it already).
    pub(super) fn stop_typing(&mut self, back: bool) {
        let Some(place) = self.typing.focus else {
            return;
        };
        self.release(back);
        self.tell_field(place, Said::Left);
        self.redraw();
    }

    /// After every message: typing in a page no longer on screen (or a field gone) ends, and a page that went or
    /// came is told.
    pub(super) fn settle(&mut self) {
        let showing =
            (self.island.state == State::Open && !self.island.hidden).then(|| self.island.page());
        if let Some(place) = self.typing.focus
            && (showing != Some(place.0) || self.field_mut(place).is_none())
        {
            self.stop_typing(true);
        }
        if showing == self.typing.showing {
            return;
        }
        let before = std::mem::replace(&mut self.typing.showing, showing);
        // The Timer's other side is for one visit: it opens on its ring and Start again.
        if before == Some(Kind::Timer) {
            self.island.timer.more = false;
        }
        // Home's card ticks them too.
        if matches!(before, Some(Kind::Reminders | Kind::Home)) {
            self.reminders_left();
        }
        if showing == Some(Kind::Reminders) {
            self.reminders_shown();
        }
    }

    /// The island's window takes the keyboard, noting who had it.
    fn take_keyboard(&mut self) -> bool {
        let hwnd = self.island.hwnd;
        unsafe {
            let previous = GetForegroundWindow();
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !(WS_EX_NOACTIVATE.0 as isize));
            // Allowed: the press that asks for it was this window's.
            let _ = SetForegroundWindow(hwnd);
            if GetForegroundWindow() != hwnd {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
                return false;
            }
            let _ = SetFocus(Some(hwnd));
            self.typing.previous = (previous != hwnd && !previous.is_invalid()).then_some(previous);
        }
        // Opened from the keyboard, the island had the keys already: the field takes them over, and gives them to
        // the window that had them before the shortcut.
        if self.keys_open {
            self.keys_open = false;
            self.typing.previous = self
                .assistant
                .keys_from
                .take()
                .map(|window| HWND(window as *mut _));
        }
        true
    }

    /// The keyboard goes back (to the window that had it, with `back`), the island never taking it again until a field
    /// is pressed; the page is not told.
    fn release(&mut self, back: bool) {
        let Some(place) = self.typing.focus.take() else {
            return;
        };
        if let Some(field) = self.field_mut(place) {
            field.set_focused(false);
        }
        self.end_drag();
        self.typing.high = None;
        let hwnd = self.island.hwnd;
        unsafe {
            let _ = KillTimer(Some(hwnd), CARET_TIMER);
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
            let previous = self.typing.previous.take();
            if back && GetForegroundWindow() == hwnd {
                // The window that had it, if it is still there; else the desktop's.
                let to = previous
                    .filter(|&w| IsWindow(Some(w)).as_bool() && IsWindowVisible(w).as_bool())
                    .unwrap_or_else(|| GetShellWindow());
                if !to.is_invalid() {
                    let _ = SetForegroundWindow(to);
                }
            }
        }
        self.redraw();
        if self.island.state == State::Open && !self.pointer_on_island() {
            unsafe {
                SetTimer(Some(hwnd), LEAVE_TIMER, LEAVE_MS, None);
            }
        }
    }

    /// The caret moved or the words changed: shown at once, blinking afresh, the input method's window by it.
    fn field_moved(&mut self) {
        self.typing.still_since = Instant::now();
        let hwnd = self.island.hwnd;
        unsafe {
            match blink_ms() {
                Some(ms) if self.typing.focus.is_some() => {
                    SetTimer(Some(hwnd), CARET_TIMER, ms, None);
                }
                _ => {
                    let _ = KillTimer(Some(hwnd), CARET_TIMER);
                }
            }
        }
        if let Some(place) = self.typing.focus
            && let Some(field) = self.field_mut(place)
        {
            field.caret_on = true;
        }
        if matches!(self.typing.focus, Some((Kind::Calendar, 1 | 2)))
            && self.island.calendar.time_typed()
        {
            // The error's line goes from under the time row.
            self.calendar_changed();
        }
        self.redraw();
        self.place_ime();
    }

    /// The caret's blink; still, and drawn no more, once Windows' caret timeout has passed with nothing typed.
    fn blink(&mut self) {
        let hwnd = self.island.hwnd;
        let resting = self.typing.still_since.elapsed() >= caret_timeout();
        let field = self.typing.focus.and_then(|place| self.field_mut(place));
        match field {
            Some(field) if !resting => field.caret_on = !field.caret_on,
            Some(field) => {
                let was = field.caret_on;
                field.caret_on = true;
                unsafe {
                    let _ = KillTimer(Some(hwnd), CARET_TIMER);
                }
                if was {
                    return;
                }
            }
            None => {
                unsafe {
                    let _ = KillTimer(Some(hwnd), CARET_TIMER);
                }
                return;
            }
        }
        self.redraw();
    }

    /// A press on the island: in a field, it takes the keyboard and puts the caret there (a word for a double
    /// click, all of it for a triple, as ClutterText); elsewhere, typing ends.
    fn field_press(&mut self, (x, y): (i32, i32)) {
        if self.island.state != State::Open {
            return;
        }
        let Some(place) = self.island.hit(x, y).as_ref().and_then(field_of) else {
            self.stop_typing(true);
            return;
        };
        let count = self.press_count(x, y, place);
        let extend = key_down(VK_SHIFT) && self.typing.focus == Some(place);
        // A number is typed over: the press that starts typing in it selects it all (timer.js's
        // `key-focus-in`); the next ones place the caret as in any field.
        let over = place.0 == Kind::Timer && self.typing.focus != Some(place);
        // Where it landed in what was on screen, before the field shows typed in (its words may scroll then).
        let Some(field) = self.field_mut(place) else {
            return;
        };
        let Some((caret, character)) = field.position_at(f64::from(x), f64::from(y)) else {
            return;
        };
        match count {
            _ if over => field.edit.select_all(),
            1 => field.edit.place(caret, extend),
            2 => field.edit.select_word(character),
            _ => field.edit.select_all(),
        }
        if !self.focus_field(place) {
            return;
        }
        // Held, a single press selects as the pointer moves, even past the island.
        if count == 1 && !over {
            self.typing.dragging = true;
            unsafe {
                SetCapture(self.island.hwnd);
            }
        }
        self.field_moved();
    }

    /// The presses in a row on one field, by Windows' double-click time and distance: 1, 2, 3, then 1 again.
    fn press_count(&mut self, x: i32, y: i32, place: Place) -> u32 {
        let (at, near_x, near_y, within) = unsafe {
            (
                GetMessageTime() as u32,
                GetSystemMetrics(SM_CXDOUBLECLK) / 2,
                GetSystemMetrics(SM_CYDOUBLECLK) / 2,
                GetDoubleClickTime(),
            )
        };
        let count = match self.typing.last_press {
            Some(last)
                if last.place == place
                    && at.wrapping_sub(last.at) <= within
                    && (x - last.x).abs() <= near_x
                    && (y - last.y).abs() <= near_y =>
            {
                last.count % 3 + 1
            }
            _ => 1,
        };
        self.typing.last_press = Some(Press {
            at,
            x,
            y,
            count,
            place,
        });
        count
    }

    /// The pointer moved with the press held: what is selected follows it.
    fn field_drag(&mut self, (x, y): (i32, i32), wparam: WPARAM) {
        if wparam.0 & LEFT_HELD == 0 {
            self.end_drag();
            return;
        }
        let Some(place) = self.typing.focus else {
            self.end_drag();
            return;
        };
        let Some(field) = self.field_mut(place) else {
            return;
        };
        if let Some((caret, _)) = field.position_at(f64::from(x), f64::from(y))
            && caret != field.edit.caret()
        {
            field.edit.place(caret, true);
            self.field_moved();
        }
    }

    fn end_drag(&mut self) {
        if std::mem::take(&mut self.typing.dragging) {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }

    /// The text cursor over a field, as GNOME's entries show it.
    fn field_cursor(&self, lparam: LPARAM) -> Option<LRESULT> {
        if (lparam.0 & 0xFFFF) as u32 != HTCLIENT || self.island.state != State::Open {
            return None;
        }
        let mut at = POINT::default();
        unsafe {
            GetCursorPos(&mut at).ok()?;
            let _ = ScreenToClient(self.island.hwnd, &mut at);
        }
        let over = self.typing.dragging
            || self
                .island
                .hit(at.x, at.y)
                .as_ref()
                .and_then(field_of)
                .is_some();
        if !over {
            return None;
        }
        let cursor = unsafe { LoadCursorW(None, IDC_IBEAM) }.ok()?;
        unsafe {
            SetCursor(Some(cursor));
        }
        Some(LRESULT(1))
    }

    /// A key down while typing: moving, selecting, deleting, the clipboard, Enter and Esc. Characters come as
    /// WM_CHAR after it; keys this doesn't take go on to Windows.
    fn field_key(&mut self, key: u16) -> Option<LRESULT> {
        let place = self.typing.focus?;
        let hwnd = self.island.hwnd;
        let (ctrl, shift, alt) = (key_down(VK_CONTROL), key_down(VK_SHIFT), key_down(VK_MENU));
        // AltGr is Ctrl and Alt at once: what it types comes as characters, never as a shortcut.
        let command = ctrl && !alt;
        let key = VIRTUAL_KEY(key);
        match key {
            VK_RETURN => return Some(self.field_done(place, Said::Enter)),
            VK_ESCAPE => return Some(self.field_done(place, Said::Escape)),
            // One field at a time on a page: Tab goes nowhere.
            VK_TAB => return Some(LRESULT(0)),
            _ => {}
        }
        // In the clipboard's search the plain arrows choose a card, as they do in Windows' own clipboard and emoji
        // panels (shelf.js's `_onSearchKey`); with Shift or Ctrl they are the field's.
        if place == (Kind::Shelf, 0) && !ctrl && !shift {
            let step = match key {
                VK_LEFT | VK_UP => Some(-1),
                VK_RIGHT | VK_DOWN => Some(1),
                _ => None,
            };
            if let Some(step) = step {
                self.clips_choose(step);
                return Some(LRESULT(0));
            }
        }
        let field = self.field_mut(place)?;
        let edit = &mut field.edit;
        let mut copy = None;
        let mut paste = false;
        let letter = |c: u8| command && key.0 == u16::from(c);
        let moved = match key {
            VK_LEFT => {
                edit.left(ctrl, shift);
                true
            }
            VK_RIGHT => {
                edit.right(ctrl, shift);
                true
            }
            VK_HOME => {
                edit.home(shift);
                true
            }
            VK_END => {
                edit.end(shift);
                true
            }
            VK_BACK => edit.backspace(ctrl),
            // Shift+Delete cuts, Ctrl+Insert copies, Shift+Insert pastes: Windows' older keys for them.
            VK_DELETE if shift && !ctrl => {
                copy = edit.cut();
                copy.is_some()
            }
            VK_DELETE => edit.delete(ctrl),
            VK_INSERT if command => {
                copy = edit.has_selection().then(|| edit.selected().to_owned());
                false
            }
            VK_INSERT if shift => {
                paste = true;
                false
            }
            _ if letter(b'A') => {
                edit.select_all();
                true
            }
            _ if letter(b'C') => {
                copy = edit.has_selection().then(|| edit.selected().to_owned());
                false
            }
            _ if letter(b'X') => {
                copy = edit.cut();
                copy.is_some()
            }
            _ if letter(b'V') => {
                paste = true;
                false
            }
            _ => return None,
        };
        if let Some(words) = copy {
            set_clipboard(hwnd, &words);
        }
        let pasted = paste
            && clipboard(hwnd).is_some_and(|words| self.field_insert(place, &taken(place, &words)));
        if moved || pasted {
            self.field_moved();
        }
        Some(LRESULT(0))
    }

    /// Enter or Esc: the page does what it does; done with the field, the keyboard goes back.
    fn field_done(&mut self, place: Place, said: Said) -> LRESULT {
        if self.tell_field(place, said) && self.field_mut(place).is_some() {
            self.field_moved();
        } else {
            self.release(true);
        }
        LRESULT(0)
    }

    /// A character typed (half of one beyond the first 65 536, waiting for its other half).
    fn field_char(&mut self, unit: u16) {
        let Some(place) = self.typing.focus else {
            return;
        };
        let typed = match unit {
            0xD800..=0xDBFF => {
                self.typing.high = Some(unit);
                return;
            }
            0xDC00..=0xDFFF => self
                .typing
                .high
                .take()
                .and_then(|high| String::from_utf16(&[high, unit]).ok()),
            _ => {
                self.typing.high = None;
                char::from_u32(u32::from(unit)).map(String::from)
            }
        };
        // The keys' own characters (Backspace, Enter, Esc, Ctrl and a letter) are the keys' work, done already.
        let Some(typed) = typed.filter(|t| !t.chars().any(char::is_control)) else {
            return;
        };
        let typed = taken(place, &typed);
        // Nothing of it for this field: not a letter in a number, nor the number gone for it.
        if typed.is_empty() {
            return;
        }
        if self.field_insert(place, &typed) {
            self.field_moved();
        }
    }

    /// An input method is done composing: its words go in. What it still composes is its own window's to show,
    /// passed on without the result (which would come again as characters).
    fn ime_result(&mut self, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let hwnd = self.island.hwnd;
        if let (Some(words), Some(place)) = (composed(hwnd), self.typing.focus)
            && self.field_insert(place, &taken(place, &words))
        {
            self.field_moved();
        }
        let rest = (lparam.0 as u32) & !RESULT_PARTS;
        if rest == 0 {
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, WM_IME_COMPOSITION, wparam, LPARAM(rest as isize)) }
    }

    /// The input method's window at the caret, and its choices just below the caret's line.
    fn place_ime(&mut self) {
        let Some(place) = self.typing.focus else {
            return;
        };
        let Some(caret) = self.field_mut(place).and_then(|field| field.caret_rect()) else {
            return;
        };
        let hwnd = self.island.hwnd;
        let at = POINT {
            x: caret.x.round() as i32,
            y: caret.y.round() as i32,
        };
        let area = RECT {
            left: at.x,
            top: at.y,
            right: caret.right().round() as i32,
            bottom: caret.bottom().round() as i32,
        };
        unsafe {
            let context = ImmGetContext(hwnd);
            if context.is_invalid() {
                return;
            }
            let _ = ImmSetCompositionWindow(
                context,
                &COMPOSITIONFORM {
                    dwStyle: CFS_POINT,
                    ptCurrentPos: at,
                    rcArea: area,
                },
            );
            let _ = ImmSetCandidateWindow(
                context,
                &CANDIDATEFORM {
                    dwIndex: 0,
                    dwStyle: CFS_EXCLUDE,
                    ptCurrentPos: POINT {
                        x: at.x,
                        y: area.bottom,
                    },
                    rcArea: area,
                },
            );
            let _ = ImmReleaseContext(hwnd, context);
        }
    }
}
