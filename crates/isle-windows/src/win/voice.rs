// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The assistant's view on the island (gnome-extension/src/voice.js, chat.js and their stylesheet rules): the face at
//! the left, what was heard above the answer, the field a request is typed in, the round button at the row's end
//! (type instead, or stop), and the conversation that opens above; the island's edge lit by the bot's glow as it
//! listens, thinks and answers (glow.js's `paintRim`). Its numbers are voice.js's and the `.isle-voice-*`,
//! `.isle-chat-*` rules', with their `.isle-translucent` (glass) overrides.
//!
//! What it shows is laid out once per change (its texts measured with DirectWrite) and kept: a frame while it moves
//! only draws.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use crate::motion::Curve;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS1_NONE,
    D2D1_LAYER_PARAMETERS1, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_PRIMITIVE_BLEND_ADD,
    D2D1_PRIMITIVE_BLEND_SOURCE_OVER, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, ID2D1Brush,
    ID2D1DeviceContext5, ID2D1RenderTarget, ID2D1SvgGlyphStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_HIT_TEST_METRICS, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, IDWriteFontCollection,
    IDWriteTextLayout1,
};
use windows::core::{Interface, w};
use windows_numerics::{Matrix3x2, Vector2};

use super::graphics::Graphics;
use super::pages::{Action, Cx, Rect};
use super::paint::{self, Format};
use crate::bot::{self, Bot, Form, Gesture, Icon};
use crate::settings::Settings;
use crate::shape::Outline;
use crate::spring::Surge;
use crate::text_glow::Reveal;
use crate::voice::{
    ACTION_SIZE, ANSWER_WIDTH, BUBBLE_MAX, CHAT_FACE, CHAT_MAX_HEIGHT, CHAT_MIN_HEIGHT, Entry,
    FACE_SIZE, IDEAS, Item, KEY_LEVEL, LEVEL_RATE, LISTENING_WIDTH, MAX_DONE_STEPS, MAX_HEIGHT,
    MIC_ATTACK, MIC_FADE, MIC_RELEASE, MIN_HEIGHT, Phase, REPLY_BOOST, ROW_BOTTOM, ROW_SIDE,
    ROW_SPACING, ROW_TOP, Report, Role, Run, STILL_WORKING_S, TEXT_INSET, TIME_GAP_MS,
};

/// What a click on the assistant asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// The ✦ in the open island's header: the assistant, ready to type to.
    Open,
    /// The face: the keys come to the field.
    Face,
    /// The keys come to the field (the shortcut, with the assistant open).
    Type,
    Stop,
    Send,
    /// An idea under the empty field, by its place.
    Idea(usize),
    SignIn,
    OpenChat,
    CloseChat,
    NewChat,
    Undo,
    /// The × on the face over an answer: put it away.
    Close,
    /// A click in the field: the keys come to it.
    Field,
    /// A command on offer (its alert's buttons): run it, or not.
    Run,
    Deny,
}

/// Without the pointer moving for this long (s), the eyes wander on their own (POINTER_REST_S).
const POINTER_REST_S: f64 = 2.5;
/// The `.isle-pill-small` buttons (Sign in): 12 px, 5 px above and below, 14 at the sides; Undo's 3 and 10.
const PILL_PADDING: (f64, f64) = (5.0, 14.0);
const UNDO_PADDING: (f64, f64) = (3.0, 10.0);
/// The field (`.isle-voice-entry`): 14 px, 500; padded 4 round and 16 at its left; its send inside, a 14 px icon
/// with 7 round it.
const ENTRY_PADDING: (f64, f64) = (4.0, 16.0);
const SEND_ICON: f64 = 14.0;
const SEND_PADDING: f64 = 7.0;
/// The chat's header buttons (`.isle-chat-new`: 5 px round a 13 px icon) and the corner × (an 8 px icon, 10 out).
const CHAT_BUTTON: f64 = 13.0 + 2.0 * 5.0;
const CLOSE_ICON: f64 = 8.0;
const CLOSE_OUT: f64 = 10.0;

/// A run of text laid out (wrapped to a width, or cut short on one line).
#[derive(Clone)]
struct Para {
    layout: IDWriteTextLayout1,
    w: f64,
    h: f64,
    /// Where `code` runs lie (UTF-16 start and length), for their shading.
    code: Vec<(u32, u32)>,
}

/// One of the view's text styles: size (CSS px), weight, letter-spacing.
type Spec = (f64, f32, f64);
const HEARD: Spec = (12.0, 400.0, 0.0);
const TEXT: Spec = (15.0, 500.0, -0.1);
const TEXT_LONG: Spec = (14.0, 400.0, 0.0);
const SMALL: Spec = (12.0, 400.0, 0.0);
const SMALL_BOLD: Spec = (12.0, 600.0, 0.0);
const ENTRY: Spec = (14.0, 500.0, 0.0);
const CHAT_TIME: Spec = (11.0, 600.0, 0.0);
const CHAT_TEXT: Spec = (13.0, 400.0, 0.0);

/// The view laid out, in pixels from the view's top left (the island's left, below its top inset).
#[derive(Default, Clone)]
struct Laid {
    key: Option<(u64, u64, u64)>,
    /// The row's top (below the conversation) and height; the conversation's height.
    row_top: f64,
    row: f64,
    chat: f64,
    /// The texts' column: each part's top, in order, and the column's height.
    parts: Vec<(Part, f64)>,
    natural: f64,
    paras: Vec<Para>,
    /// The conversation's rows: what each is, its top within the list, and the list's whole height.
    chat_rows: Vec<(ChatRow, f64)>,
    chat_list: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Undo,
    Heard(usize),
    Entry,
    Ideas,
    Text(usize),
    Steps(usize),
    Still(usize),
    Hint(usize),
    SignIn,
}

#[derive(Clone, Copy, PartialEq)]
enum ChatRow {
    Time(usize),
    /// Its words, and which message it is.
    User(usize, usize),
    /// Its words, whether its face shows, and which message it is.
    Reply(usize, bool, usize),
    /// A command that ran and how it went, and which message it is.
    Command(usize, usize),
}

/// New messages rise RISE px into place as they fade in over RISE_LENGTH, eased out cubically, each RISE_STAGGER
/// after the one before (chat.js's `_sync`); the conversation fades in CHAT_FADE_DELAY after it opens, over
/// CHAT_FADE (voice.js's `openChat`); the answer and its steps fade in TEXT_FADE_DELAY after they change, over
/// TEXT_FADE (voice.js's `fadeIn`); send pops from SEND_FROM of its size over SEND_POP as it lights for the first
/// word and dims with the last (ease-out-back).
const RISE: f64 = 10.0;
const RISE_LENGTH: Duration = Duration::from_millis(260);
const RISE_STAGGER: Duration = Duration::from_millis(60);
const CHAT_FADE_DELAY: Duration = Duration::from_millis(80);
const CHAT_FADE: Duration = Duration::from_millis(260);
const TEXT_FADE_DELAY: Duration = Duration::from_millis(40);
const TEXT_FADE: Duration = Duration::from_millis(220);
const SEND_FROM: f64 = 0.6;
const SEND_POP: Duration = Duration::from_millis(200);

/// How far along `length` it is, `delay` after `since`, 0 to 1.
fn along(since: Instant, delay: Duration, length: Duration) -> f64 {
    (since.elapsed().saturating_sub(delay).as_secs_f64() / length.as_secs_f64()).min(1.0)
}

pub struct VoiceView {
    pub bot: Bot,
    /// The little faces beside its answers in the conversation.
    face: Icon,
    pub report: Report,
    phase: Phase,
    pub entry: Entry,
    pub history: Vec<Item>,
    pub chat_open: bool,
    /// The shortcut as set, for hints that name it (`withShortcut`).
    pub shortcut: String,
    pub undo: bool,
    steps: Vec<String>,
    last_phase: Phase,
    /// This turn's answer streams (`voice::streams`): set as a long answer from its first character to its end.
    streamed: bool,
    last_step: String,
    working_at: f64,
    step_at: f64,
    /// The keys come to the field (the island's window is in front).
    pub focused: bool,
    /// Scrolled up from the conversation's end, in pixels.
    scroll: f64,
    /// Changes since the last layout.
    version: u64,
    laid: RefCell<Laid>,
    /// The animation: its start, the last tick, the mic and its target, the edge's level, its boost, its flow and
    /// how much it works (voice.js's `_tick`).
    start: Option<Instant>,
    last_tick: f64,
    mic: f64,
    mic_target: f64,
    pub level: f64,
    boost: f64,
    pub flow: f64,
    pub work: f64,
    /// The light's burst as the view opens (`setActive`).
    bloom: Surge,
    /// How much of the answer in the row still glows (text_glow.rs), and the answer it is of: its turn and words.
    reveal: Reveal,
    answer: Option<(u64, String)>,
    pointer: Option<(i32, i32)>,
    pointer_at: f64,
    /// The pointer is on the island (an answer then shows its ×).
    pub pointer_on: bool,
    /// A 12-hour clock, for the conversation's times.
    pub twelve: bool,
    fonts: RefCell<Vec<((u64, u32), Format)>>,
    /// The first message new since the conversation was last shown, and since when they rise in; when the
    /// conversation opened; when the answer last changed (its words fade in); and whether send is lit, and since when.
    rise: Option<(usize, Instant)>,
    chat_at: Option<Instant>,
    text_at: Option<Instant>,
    send: Cell<Option<(bool, Option<Instant>)>>,
}

impl VoiceView {
    pub fn new(settings: &Settings) -> Self {
        let palette =
            bot::palette_for(&settings.bot_color, &settings.bot_glow, &settings.bot_shape);
        Self {
            bot: Bot::new(&settings.bot_shape, palette.clone()),
            face: Icon::new(&settings.bot_shape, palette),
            report: Report::default(),
            phase: Phase::Listening,
            entry: Entry::default(),
            history: Vec::new(),
            chat_open: false,
            shortcut: settings.voice_shortcut.clone(),
            undo: false,
            steps: Vec::new(),
            last_phase: Phase::Listening,
            streamed: false,
            last_step: String::new(),
            working_at: 0.0,
            step_at: 0.0,
            focused: false,
            scroll: 0.0,
            version: 0,
            laid: RefCell::default(),
            start: None,
            last_tick: 0.0,
            mic: 0.0,
            mic_target: 0.0,
            level: 0.0,
            boost: 0.0,
            flow: 0.0,
            work: 0.0,
            bloom: Surge::default(),
            reveal: Reveal::default(),
            answer: None,
            pointer: None,
            pointer_at: -POINTER_REST_S,
            pointer_on: false,
            twelve: false,
            fonts: RefCell::default(),
            rise: None,
            chat_at: None,
            text_at: None,
            send: Cell::new(None),
        }
    }

    /// Something it shows changed: laid out again before the next frame.
    pub fn changed(&mut self) {
        self.version += 1;
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn typing(&self) -> bool {
        self.phase == Phase::Typing
    }

    /// The bot's shape, colours and glow, from Settings: the face morphs to them.
    pub fn set_look(&mut self, settings: &Settings) {
        let palette =
            bot::palette_for(&settings.bot_color, &settings.bot_glow, &settings.bot_shape);
        self.bot.set_palette(palette.clone());
        self.bot.set_shape(&settings.bot_shape);
        self.face.set_look(&settings.bot_shape, palette);
        self.shortcut = settings.voice_shortcut.clone();
        self.changed();
    }

    /// The glow's three colours.
    pub fn glow(&self) -> [[f64; 3]; 3] {
        self.bot.palette().glow
    }

    /// Shows what the assistant reports (`setState`).
    pub fn set_report(&mut self, report: Report) {
        let now = epoch_s();
        if report.phase == Phase::Reply && self.phase.working() {
            self.boost = self.boost.max(REPLY_BOOST);
        }
        // Kept as it was said, but for one that reads oddly once over (DONE_AS).
        let step = if report.phase == Phase::Acting || report.phase.working() {
            report.activity.clone()
        } else {
            String::new()
        };
        if report.phase.working() {
            if !self.last_phase.working() {
                self.steps.clear();
                self.working_at = now;
            }
            let done = if step == "Asking to run it\u{2026}" {
                "Asked to run it".to_owned()
            } else {
                step.trim_end_matches('\u{2026}').to_owned()
            };
            if !done.is_empty() && self.steps.last() != Some(&done) {
                self.steps.push(done);
            }
        } else if report.phase == Phase::Listening {
            self.steps.clear();
        }
        if step != self.last_step {
            self.step_at = now;
        }
        // The answer takes the place of its steps, and each step of the last: the words fade in, not cut.
        let group = |phase: Phase| if phase.working() { None } else { Some(phase) };
        if group(report.phase) != group(self.last_phase)
            || (report.phase.working() && !step.is_empty() && step != self.last_step)
        {
            self.text_at = Some(Instant::now());
        }
        self.streamed = crate::voice::streams(self.streamed, &report, self.last_phase);
        self.last_step = step;
        self.last_phase = report.phase;
        self.phase = report.phase;
        let searching = (report.phase == Phase::Thinking && !report.activity.is_empty())
            || report.phase == Phase::Acting;
        let form = match report.phase {
            _ if searching => Form::Searching,
            Phase::Thinking => Form::Thinking,
            Phase::Listening => Form::Listening,
            Phase::Reply => Form::Reply,
            Phase::Error => Form::Error,
            Phase::Acting => Form::Searching,
            Phase::Typing => Form::Typing,
        };
        self.bot.set_form(form);
        self.report = report;
        self.note_answer();
        self.changed();
    }

    /// The answer in the row, as far as written (`_showAnswer`): what is new since it last showed comes in the
    /// glow's colours, which the white then follows. Another answer starts over; anything else is as written.
    fn note_answer(&mut self) {
        let (main, _, _, markdown) = self.main_line();
        if !markdown {
            self.answer = None;
            self.reveal.finish();
            return;
        }
        let shown: String = crate::voice::markup(&main)
            .iter()
            .map(|line| line.iter().map(|run| run.text.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join(
                "
",
            );
        let turn = self.report.turn;
        let fresh = self.answer.as_ref().is_none_or(|(before, words)| {
            *before != turn || !crate::text_glow::goes_on(words, &shown)
        });
        self.reveal.extend(shown.chars().count(), fresh);
        self.answer = Some((turn, shown));
    }

    /// The field, starting with `initial` (`startTyping`).
    pub fn start_typing(&mut self, initial: &str) {
        self.phase = Phase::Typing;
        self.last_phase = Phase::Typing;
        self.streamed = false;
        self.last_step.clear();
        self.steps.clear();
        self.entry = Entry::with(initial);
        self.bot.set_form(Form::Typing);
        self.changed();
    }

    /// A key typed: the edge lights a little, as a syllable does.
    pub fn typed(&mut self) {
        self.mic_target = KEY_LEVEL;
        self.changed();
    }

    /// The conversation so far.
    pub fn set_history(&mut self, items: Vec<Item>) {
        if items != self.history {
            // Those after the ones shown before are new: they rise into place.
            let known = if !self.history.is_empty()
                && items.len() >= self.history.len()
                && items.first() == self.history.first()
            {
                self.history.len()
            } else {
                items.len()
            };
            self.rise = (known < items.len()).then(|| (known, Instant::now()));
            self.history = items;
            if self.history.is_empty() {
                self.chat_open = false;
            }
            self.scroll = 0.0;
            self.changed();
        }
    }

    pub fn open_chat(&mut self) {
        if !self.chat_open && !self.history.is_empty() {
            self.chat_open = true;
            self.chat_at = Some(Instant::now());
            self.scroll = 0.0;
            self.changed();
        }
    }

    pub fn close_chat(&mut self) {
        if self.chat_open {
            self.chat_open = false;
            self.changed();
        }
    }

    /// A nod for Run, a shake for a no; a hop is the form's own.
    #[allow(dead_code)]
    pub fn gesture(&mut self, gesture: Gesture) {
        self.bot.gesture(gesture);
    }

    /// With animations off nothing bursts and an answer is white as it comes.
    pub fn still(&mut self) {
        self.bloom.reset();
        self.reveal.finish();
    }

    /// Starts its clock over, as the view does when it opens again (`setActive`).
    pub fn restart(&mut self) {
        self.start = Some(Instant::now());
        self.last_tick = 0.0;
        self.streamed = false;
        // Opening: the light bursts up from the bottom edge, then settles round it.
        self.bloom.reset();
        self.bloom.kick(1.0);
        self.bot.restart();
        self.pointer_at = -POINTER_REST_S;
        self.changed();
    }

    /// `text` naming the shortcut as set instead of GNOME's Super+I (`withShortcut`).
    pub fn with_shortcut(&self, text: &str) -> String {
        if !self.shortcut.is_empty() && self.shortcut != "None" {
            return text.replace("Super+I", &self.shortcut);
        }
        text.replace("press Super+I", "open the assistant")
            .replace("Press Super+I", "Open the assistant")
    }

    /// Each frame: eases the mic and the glow, moves the face (`_tick`). `pointer` is the pointer on the screen,
    /// `face` the face's middle on the screen and the display's scale.
    pub fn tick(&mut self, pointer: Option<(i32, i32)>, face: (f64, f64), scale: f64) {
        let start = *self.start.get_or_insert_with(Instant::now);
        let t = start.elapsed().as_secs_f64();
        let dt = (t - self.last_tick).clamp(0.0, 0.1);
        self.last_tick = t;
        self.mic_target *= (-dt * MIC_FADE).exp();
        let rate = if self.mic_target > self.mic {
            MIC_ATTACK
        } else {
            MIC_RELEASE
        };
        self.mic += (self.mic_target - self.mic) * (1.0 - (-dt * rate).exp());
        self.boost *= (-dt * 3.0).exp();
        let target =
            (crate::voice::level_for(self.phase, t, self.mic) + 0.55 * self.boost).max(0.0);
        self.level += (target - self.level) * (1.0 - (-dt * LEVEL_RATE).exp());
        let working = self.phase.working();
        self.flow += dt * if working { 1.6 } else { 1.0 };
        self.bloom.step(dt);
        self.reveal.step(dt);
        self.work += (f64::from(u8::from(working)) - self.work) * (1.0 - (-dt * 3.0).exp());
        if pointer != self.pointer {
            self.pointer = pointer;
            self.pointer_at = t;
        }
        // At the pointer while it moves, else about on its own; typing, along the field.
        let look = if self.bot.form() == Form::Typing {
            Some((0.2, 0.55))
        } else if let Some((x, y)) =
            pointer.filter(|_| !self.bot.looks_on_its_own() && t - self.pointer_at < POINTER_REST_S)
        {
            Some((
                ((f64::from(x) - face.0) / (260.0 * scale)).clamp(-1.0, 1.0),
                ((f64::from(y) - face.1) / (180.0 * scale)).clamp(-1.0, 1.0),
            ))
        } else {
            None
        };
        let level = self.level;
        self.bot.step(t, look, level);
        // "Still working · 0:12" comes and goes with the seconds.
        if working && epoch_s() - self.step_at > STILL_WORKING_S {
            self.changed();
        }
    }

    /// The width it wants, in CSS pixels: narrow while it only listens (`preferredWidth`).
    pub fn width(&self) -> f64 {
        let short = self.phase == Phase::Listening && !self.chat_open && !self.undo;
        if short { LISTENING_WIDTH } else { ANSWER_WIDTH }
    }

    /// The height it wants below the island's top inset, in CSS pixels (`fit`).
    pub fn height(&self, graphics: &Graphics, scale: f64, glass: bool) -> f64 {
        let laid = self.lay_out(graphics, scale, glass);
        (laid.row + laid.chat) / scale
    }

    fn format(&self, graphics: &Graphics, size: f64, weight: f32) -> Option<Format> {
        let key = (size.to_bits(), weight.to_bits());
        if let Some((_, f)) = self.fonts.borrow().iter().find(|(k, _)| *k == key) {
            return Some(f.clone());
        }
        let format = graphics.text(size as f32, weight).ok()?;
        self.fonts.borrow_mut().push((key, format.clone()));
        Some(format)
    }

    /// `words` in `spec` at `scale`: wrapped at `width` pixels, or cut short with "…" there with `one_line`; with
    /// `runs`, an answer's bold and code.
    #[allow(clippy::too_many_arguments)]
    fn para(
        &self,
        graphics: &Graphics,
        scale: f64,
        spec: Spec,
        words: &str,
        width: f64,
        one_line: bool,
        runs: Option<&[Vec<Run>]>,
    ) -> Option<Para> {
        let (size, weight, spacing) = spec;
        let format = self.format(graphics, size * scale, weight)?;
        let text: String = match runs {
            Some(lines) => lines
                .iter()
                .map(|l| l.iter().map(|r| r.text.as_str()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n"),
            None => words.to_owned(),
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        let width = width.max(1.0);
        let mut code = Vec::new();
        unsafe {
            let layout: IDWriteTextLayout1 = graphics
                .write
                .CreateTextLayout(&wide, &format, width as f32, 1e5)
                .ok()?
                .cast()
                .ok()?;
            let all = DWRITE_TEXT_RANGE {
                startPosition: 0,
                length: wide.len() as u32,
            };
            if spacing != 0.0 {
                let half = (spacing * scale / 2.0) as f32;
                let _ = layout.SetCharacterSpacing(half, half, 0.0, all);
            }
            if one_line {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                if let Ok(sign) = graphics.write.CreateEllipsisTrimmingSign(&layout) {
                    let _ = layout.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            ..Default::default()
                        },
                        &sign,
                    );
                }
            }
            if let Some(lines) = runs {
                let mono: Option<IDWriteFontCollection> = graphics
                    .write
                    .GetSystemFontCollection(false, DWRITE_FONT_FAMILY_MODEL_WEIGHT_STRETCH_STYLE)
                    .ok()
                    .and_then(|c| c.cast().ok());
                let mut at = 0u32;
                for (i, line) in lines.iter().enumerate() {
                    if i > 0 {
                        at += 1;
                    }
                    for run in line {
                        let length = run.text.encode_utf16().count() as u32;
                        let range = DWRITE_TEXT_RANGE {
                            startPosition: at,
                            length,
                        };
                        if run.bold {
                            let _ = layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range);
                        }
                        if run.code {
                            if let Some(mono) = &mono {
                                let _ = layout.SetFontCollection(mono, range);
                                let _ = layout.SetFontFamilyName(w!("Consolas"), range);
                            }
                            code.push((at, length));
                        }
                        at += length;
                    }
                }
            }
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics).ok()?;
            let w = if one_line {
                f64::from(metrics.widthIncludingTrailingWhitespace).min(width)
            } else {
                f64::from(metrics.width)
            };
            Some(Para {
                layout,
                w,
                h: f64::from(metrics.height),
                code,
            })
        }
    }

    /// The row's main line as the phase has it, its style, and whether it is Markdown.
    fn main_line(&self) -> (String, Spec, bool, bool) {
        let (_, main, dim, markdown) = crate::voice::lines(&self.report, None, "");
        let spec = if crate::voice::long_style(&self.report, &main, dim, self.streamed) {
            TEXT_LONG
        } else {
            TEXT
        };
        (main, spec, dim, markdown)
    }

    /// Lays the view out at `scale`, or gives the layout kept for what it shows now.
    fn lay_out(&self, graphics: &Graphics, scale: f64, glass: bool) -> std::cell::Ref<'_, Laid> {
        let still = (epoch_s() - self.step_at).floor() as u64;
        let key = Some((self.version, scale.to_bits(), still * 2 + u64::from(glass)));
        if self.laid.borrow().key == key {
            return self.laid.borrow();
        }
        let mut laid = Laid {
            key,
            ..Laid::default()
        };
        let px = |v: f64| v * scale;
        let typing = self.typing();
        let action = !typing;
        let width = px(self.width() - TEXT_INSET
            + if action {
                0.0
            } else {
                ACTION_SIZE + ROW_SPACING
            });
        let mut y = 0.0;
        let add = |laid: &mut Laid, part: Part, height: f64, y: &mut f64| {
            laid.parts.push((part, *y));
            *y += height;
        };
        if self.undo {
            add(
                &mut laid,
                Part::Undo,
                px(12.0 * 1.21 + 2.0 * UNDO_PADDING.0 + 6.0),
                &mut y,
            );
        }
        let (top, main, dim, markdown) = {
            let (main, spec, dim, markdown) = self.main_line();
            let heard = if self.report.heard.is_empty()
                || matches!(self.phase, Phase::Listening | Phase::Typing)
            {
                String::new()
            } else {
                format!("\u{201c}{}\u{201d}", self.report.heard)
            };
            ((heard, spec), main, dim, markdown)
        };
        let (heard, spec) = top;
        if !heard.is_empty()
            && !self.chat_open
            && !typing
            && let Some(p) = self.para(graphics, scale, HEARD, &heard, width - px(14.0), true, None)
        {
            let h = p.h + px(2.0);
            laid.paras.push(p);
            let at = laid.paras.len() - 1;
            add(&mut laid, Part::Heard(at), h, &mut y);
        }
        if typing {
            add(
                &mut laid,
                Part::Entry,
                px(SEND_ICON + 2.0 * SEND_PADDING + 2.0 * ENTRY_PADDING.0 + 2.0),
                &mut y,
            );
            if self.entry.text.is_empty() && self.history.is_empty() {
                add(
                    &mut laid,
                    Part::Ideas,
                    px(8.0 + 12.0 * 1.21 + 8.0 + 2.0),
                    &mut y,
                );
            }
        }
        // In the conversation the answer is already in the list: the row says only what it does now.
        let in_list = self.chat_open && self.phase == Phase::Reply;
        if !typing && !in_list {
            let runs = markdown.then(|| crate::voice::markup(&main));
            if let Some(p) = self.para(graphics, scale, spec, &main, width, false, runs.as_deref())
            {
                let h = p.h;
                laid.paras.push(p);
                let at = laid.paras.len() - 1;
                add(&mut laid, Part::Text(at), h, &mut y);
            }
        }
        let _ = dim;
        if self.phase.working() {
            let done: Vec<String> = self.steps[..self.steps.len().saturating_sub(1)]
                .iter()
                .rev()
                .take(MAX_DONE_STEPS)
                .rev()
                .map(|s| {
                    crate::voice::plain(s)
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect();
            if !done.is_empty() {
                let first = laid.paras.len();
                let mut h = px(5.0);
                for (i, step) in done.iter().enumerate() {
                    if let Some(p) =
                        self.para(graphics, scale, SMALL, step, width - px(17.0), true, None)
                    {
                        h += p.h + if i > 0 { px(3.0) } else { 0.0 };
                        laid.paras.push(p);
                    }
                }
                add(&mut laid, Part::Steps(first), h, &mut y);
            }
            let now = epoch_s();
            if now - self.step_at > STILL_WORKING_S {
                let text = format!(
                    "Still working \u{b7} {}",
                    crate::voice::elapsed(now - self.working_at)
                );
                if let Some(p) = self.para(graphics, scale, SMALL, &text, width, true, None) {
                    let h = p.h + px(4.0);
                    laid.paras.push(p);
                    let at = laid.paras.len() - 1;
                    add(&mut laid, Part::Still(at), h, &mut y);
                }
            }
        }
        if self.phase == Phase::Error && !self.report.hint.is_empty() {
            let hint = self.with_shortcut(&self.report.hint);
            if let Some(p) = self.para(graphics, scale, SMALL, &hint, width, false, None) {
                let h = p.h + px(4.0);
                laid.paras.push(p);
                let at = laid.paras.len() - 1;
                add(&mut laid, Part::Hint(at), h, &mut y);
            }
        }
        let pill = px(10.0 + 12.0 * 1.21 + 2.0 * PILL_PADDING.0);
        if self.phase == Phase::Error && self.report.sign_in {
            add(&mut laid, Part::SignIn, pill, &mut y);
        }
        laid.natural = y;
        laid.row = (y + px(ROW_TOP + ROW_BOTTOM))
            .max(px(MIN_HEIGHT))
            .min(px(MAX_HEIGHT))
            .round();
        if self.chat_open {
            self.lay_out_chat(graphics, scale, &mut laid);
            let room = px(CHAT_MIN_HEIGHT).max(px(CHAT_MAX_HEIGHT) - laid.row);
            let natural = px(10.0 + CHAT_BUTTON + 8.0) + laid.chat_list;
            laid.chat = natural.min(room).ceil();
        }
        laid.row_top = laid.chat;
        *self.laid.borrow_mut() = laid;
        self.laid.borrow()
    }

    /// The conversation's rows (`setItems`): the time over a gap, your bubbles, its answers with its face once per
    /// run.
    fn lay_out_chat(&self, graphics: &Graphics, scale: f64, laid: &mut Laid) {
        let px = |v: f64| v * scale;
        let width = px(self.width() - 2.0 * ROW_SIDE);
        let mut y = px(6.0);
        let mut last: Option<&Item> = None;
        for (index, item) in self.history.iter().enumerate() {
            if last.is_some() || index > 0 {
                y += px(10.0);
            }
            if item.at > 0 && last.is_none_or(|l| l.at <= 0 || item.at - l.at > TIME_GAP_MS) {
                let text = time_of_day(item.at, self.twelve);
                if let Some(p) = self.para(graphics, scale, CHAT_TIME, &text, width, true, None) {
                    let h = p.h;
                    laid.paras.push(p);
                    laid.chat_rows
                        .push((ChatRow::Time(laid.paras.len() - 1), y));
                    y += h + px(10.0);
                }
            }
            match item.role {
                Role::User => {
                    let max = px(BUBBLE_MAX).min(width) - px(24.0);
                    if let Some(p) =
                        self.para(graphics, scale, CHAT_TEXT, &item.text, max, false, None)
                    {
                        let h = p.h + px(12.0);
                        laid.paras.push(p);
                        laid.chat_rows
                            .push((ChatRow::User(laid.paras.len() - 1, index), y));
                        y += h;
                    }
                }
                // A command it ran: the command as code, then how it went, under where its words go.
                Role::Command => {
                    let command = format!("`{}`", item.command.replace('`', "'"));
                    let words = match item.status_words() {
                        "" => command,
                        status => format!("{command} \u{b7} {status}"),
                    };
                    let runs = crate::voice::markup(&words);
                    let max = width - px(CHAT_FACE + 8.0);
                    if let Some(p) =
                        self.para(graphics, scale, CHAT_TEXT, &words, max, false, Some(&runs))
                    {
                        let h = p.h;
                        laid.paras.push(p);
                        laid.chat_rows
                            .push((ChatRow::Command(laid.paras.len() - 1, index), y));
                        y += h;
                    }
                }
                Role::Assistant => {
                    let face = last.is_none_or(|l| l.role != Role::Assistant);
                    let runs = crate::voice::markup(&item.text);
                    let max = width - px(CHAT_FACE + 8.0);
                    if let Some(p) = self.para(
                        graphics,
                        scale,
                        CHAT_TEXT,
                        &item.text,
                        max,
                        false,
                        Some(&runs),
                    ) {
                        let h = p.h.max(px(CHAT_FACE));
                        laid.paras.push(p);
                        laid.chat_rows
                            .push((ChatRow::Reply(laid.paras.len() - 1, face, index), y));
                        y += h;
                    }
                }
            }
            last = Some(item);
        }
        laid.chat_list = y + px(4.0);
    }

    /// The wheel over it: up brings the conversation, down at its end puts it away; open, it scrolls.
    pub fn wheel(&mut self, delta: i32, over_row: bool, scale: f64) -> bool {
        if delta > 0 && !self.chat_open && !self.history.is_empty() {
            self.open_chat();
            return true;
        }
        if !self.chat_open {
            return false;
        }
        if delta < 0 && over_row {
            self.close_chat();
            return true;
        }
        let laid = self.laid.borrow();
        let viewport = laid.chat - scale * (10.0 + CHAT_BUTTON + 8.0);
        let most = (laid.chat_list - viewport).max(0.0);
        drop(laid);
        self.scroll = (self.scroll + f64::from(delta) / 120.0 * 48.0 * scale).clamp(0.0, most);
        true
    }

    /// Lights the island's edge along `shape`, its outline as it is now, so the light keeps to the edge while the
    /// island springs open. A burst shows at once, not faded in with the view.
    pub fn draw_light(&self, cx: &Cx, shape: &Outline) {
        let bloom = self.bloom.value;
        let strength = cx.alpha + (1.0 - cx.alpha) * bloom.min(1.0);
        draw_glow(
            cx,
            shape,
            strength,
            self.glow(),
            (self.flow, self.level, self.work, bloom),
        );
    }

    /// Draws the view in the island's `body` (its outline's box below its top inset).
    pub fn draw(&self, cx: &Cx, outline: &Outline, inset: f64) {
        let scale = cx.scale;
        let px = |v: f64| v * scale;
        let laid = self.lay_out(cx.graphics, scale, cx.glass);
        let left = outline.left;
        let right = outline.right;
        let top = inset;
        // The conversation, above.
        if self.chat_open && laid.chat > 0.0 {
            self.draw_chat(cx, &laid, Rect::new(left, top, right - left, laid.chat));
        }
        let row_y = top + laid.row_top;
        let inner = laid.row - px(ROW_TOP + ROW_BOTTOM);
        // Beside a line or two it sits in the middle; beside more, level with the first line.
        let centred = laid.natural <= px(FACE_SIZE + 8.0);
        let lead_y = if centred {
            row_y + px(ROW_TOP) + (inner - px(FACE_SIZE)) / 2.0
        } else {
            row_y + px(ROW_TOP)
        };
        let face = Rect::new(left + px(ROW_SIDE), lead_y, px(FACE_SIZE), px(FACE_SIZE));
        super::bot::draw(cx, face, &self.bot);
        cx.target(face, Action::Assistant(Ask::Face));
        // Over an answer, under the pointer, a × on the face's corner puts it away.
        if self.pointer_on && matches!(self.phase, Phase::Reply | Phase::Error) && !self.chat_open {
            let size = px(CLOSE_ICON + 2.0 * 5.0);
            let close = Rect::new(
                face.x - px(CLOSE_OUT) + px(4.0),
                face.y - px(CLOSE_OUT) + px(4.0),
                size,
                size,
            );
            let hover = cx.hovered(close);
            let fill = cx.hover_fill(close, |hover| match (cx.glass, hover) {
                (true, false) => cx.white(0.2),
                (true, true) => cx.white(0.28),
                (false, false) => cx.rgba([0.227, 0.227, 0.235], 1.0),
                (false, true) => cx.rgba([0.29, 0.29, 0.306], 1.0),
            });
            cx.pill(close, size / 2.0, fill);
            let icon = px(CLOSE_ICON);
            let (mx, my) = close.middle();
            cx.icon(
                "isle-close-symbolic",
                mx - icon / 2.0,
                my - icon / 2.0,
                icon,
                if hover { 1.0 } else { 0.8 },
            );
            cx.target(close, Action::Assistant(Ask::Close));
        }
        // The round button at the row's end: type instead, or stop.
        if !self.typing() {
            let size = px(ACTION_SIZE);
            let action_y = if centred {
                row_y + px(ROW_TOP) + (inner - size) / 2.0
            } else {
                row_y + px(ROW_TOP)
            };
            let button = Rect::new(right - px(ROW_SIDE) - size, action_y, size, size);
            let hover = cx.hovered(button);
            let working = self.phase.working();
            let fill = cx.hover_fill(button, |hover| match (working, cx.glass, hover) {
                (true, true, _) => cx.white(0.2),
                (true, false, _) => cx.white(0.14),
                (false, true, false) => cx.white(0.14),
                (false, true, true) => cx.white(0.2),
                (false, false, false) => cx.white(0.08),
                (false, false, true) => cx.white(0.15),
            });
            cx.pill(button, size / 2.0, fill);
            let (icon, icon_size, opacity, ask) = if working {
                ("isle-stop-symbolic", 12.0, 1.0, Ask::Stop)
            } else {
                let rest = if cx.glass { 0.8 } else { 0.7 };
                (
                    "isle-keyboard-symbolic",
                    16.0,
                    if hover { 1.0 } else { rest },
                    Ask::Type,
                )
            };
            let (mx, my) = button.middle();
            let s = px(icon_size);
            cx.icon(icon, mx - s / 2.0, my - s / 2.0, s, opacity);
            cx.target(button, Action::Assistant(ask));
        }
        let x = face.right() + px(ROW_SPACING);
        let column_top = row_y
            + px(ROW_TOP)
            + if centred {
                (inner - laid.natural).max(0.0) / 2.0
            } else {
                0.0
            };
        let width = px(self.width() - TEXT_INSET
            + if self.typing() {
                ACTION_SIZE + ROW_SPACING
            } else {
                0.0
            });
        let (_, _, dim, _) = self.main_line();
        // Cut to the row: a long answer reads on in the conversation.
        let clip = Rect::new(
            left,
            row_y,
            right - left,
            laid.row - px(ROW_BOTTOM) + px(4.0),
        );
        clipped(cx.context, clip, || {
            for &(part, at) in &laid.parts {
                let y = column_top + at;
                self.draw_part(cx, &laid, part, x, y, width, dim);
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_part(&self, cx: &Cx, laid: &Laid, part: Part, x: f64, y: f64, width: f64, dim: bool) {
        let px = |v: f64| v * cx.scale;
        let quiet = |black: f64, glass: f64| cx.white(if cx.glass { glass } else { black });
        match part {
            Part::Undo => {
                let Some(text) = self.para(
                    cx.graphics,
                    cx.scale,
                    SMALL,
                    "Started a new chat",
                    width,
                    true,
                    None,
                ) else {
                    return;
                };
                let h = text.h + px(2.0 * UNDO_PADDING.0);
                draw_para(
                    cx.context,
                    &text,
                    x,
                    y + (h - text.h) / 2.0,
                    quiet(0.6, 0.73),
                );
                if let Some(word) =
                    self.para(cx.graphics, cx.scale, SMALL_BOLD, "Undo", width, true, None)
                {
                    let button = Rect::new(
                        x + text.w + px(8.0),
                        y,
                        word.w + px(2.0 * UNDO_PADDING.1),
                        h,
                    );
                    self.pill_button(cx, button, &word, Ask::Undo);
                }
            }
            Part::Heard(i) => {
                let p = &laid.paras[i];
                let earlier = (self.history.len() > 2
                    || (self.phase == Phase::Reply
                        && crate::voice::clip(&self.report.reply) != self.report.reply.trim()
                        && !self.history.is_empty()))
                    && !self.chat_open;
                let mut tx = x;
                let row = Rect::new(x, y, p.w + px(14.0), p.h);
                let hover = earlier && cx.hovered(row);
                if earlier {
                    let s = px(10.0);
                    cx.icon(
                        "isle-chevron-up-symbolic",
                        x,
                        y + (p.h - s) / 2.0,
                        s,
                        if cx.glass { 0.67 } else { 0.5 },
                    );
                    tx += s + px(4.0);
                    cx.target(row, Action::Assistant(Ask::OpenChat));
                }
                let ink = if hover {
                    quiet(0.75, 0.83)
                } else {
                    quiet(0.5, 0.67)
                };
                draw_para(cx.context, p, tx, y, ink);
            }
            Part::Entry => self.draw_entry(
                cx,
                Rect::new(
                    x,
                    y,
                    width,
                    px(SEND_ICON + 2.0 * SEND_PADDING + 2.0 * ENTRY_PADDING.0 + 2.0),
                ),
            ),
            Part::Ideas => {
                let mut cx_x = x;
                for (index, (label, _, _)) in IDEAS.iter().enumerate() {
                    let Some(word) =
                        self.para(cx.graphics, cx.scale, SMALL_BOLD, label, width, true, None)
                    else {
                        continue;
                    };
                    let chip = Rect::new(
                        cx_x,
                        y + px(8.0),
                        word.w + px(22.0 + 2.0),
                        word.h + px(8.0 + 2.0),
                    );
                    let hover = cx.hovered(chip);
                    let fill = cx.hover_fill(chip, |hover| match (cx.glass, hover) {
                        (true, false) => cx.white(0.1),
                        (true, true) => cx.white(0.16),
                        (false, false) => cx.white(0.09),
                        (false, true) => cx.white(0.13),
                    });
                    cx.pill(chip, chip.h / 2.0, fill);
                    let ink = if hover {
                        cx.white(1.0)
                    } else {
                        quiet(0.8, 0.86)
                    };
                    draw_para(cx.context, &word, chip.x + px(12.0), chip.y + px(5.0), ink);
                    cx.target(chip, Action::Assistant(Ask::Idea(index)));
                    cx_x += chip.w + px(6.0);
                }
            }
            Part::Text(i) => {
                let cx = &Cx {
                    alpha: cx.alpha
                        * self.text_at.map_or(1.0, |at| {
                            Curve::OutQuad.at(along(at, TEXT_FADE_DELAY, TEXT_FADE))
                        }),
                    ..*cx
                };
                let quiet = |black: f64, glass: f64| cx.white(if cx.glass { glass } else { black });
                let p = &laid.paras[i];
                let long =
                    p.h > 0.0 && TEXT_LONG.0 > 0.0 && !dim && self.main_line().1 == TEXT_LONG;
                let ink = if dim {
                    quiet(0.6, 0.73)
                } else if long {
                    cx.white(0.92)
                } else {
                    cx.white(1.0)
                };
                draw_code_shading(cx, p, x, y);
                let glowing = self.answer.as_ref().filter(|_| self.reveal.lit());
                if let Some((_, words)) = glowing {
                    let spans = crate::text_glow::spans(words, self.reveal.head, &self.glow());
                    draw_para_glowing(cx.context, p, x, y, ink, &spans);
                } else {
                    draw_para(cx.context, p, x, y, ink);
                }
            }
            Part::Steps(first) => {
                let mut sy = y + px(5.0);
                let count = laid
                    .parts
                    .iter()
                    .filter(|(p, _)| matches!(p, Part::Steps(_)))
                    .count();
                let _ = count;
                let mut i = first;
                while let Some(p) = laid.paras.get(i) {
                    if laid.parts.iter().any(|&(part, _)| match part {
                        Part::Still(j) | Part::Hint(j) | Part::Text(j) | Part::Heard(j) => j == i,
                        _ => false,
                    }) {
                        break;
                    }
                    let tick = px(11.0);
                    cx.icon(
                        "isle-check-symbolic",
                        x,
                        sy + (p.h - tick) / 2.0,
                        tick,
                        if cx.glass { 0.63 } else { 0.45 },
                    );
                    draw_para(cx.context, p, x + tick + px(6.0), sy, quiet(0.5, 0.67));
                    sy += p.h + px(3.0);
                    i += 1;
                }
            }
            Part::Still(i) => draw_para(
                cx.context,
                &laid.paras[i],
                x,
                y + px(4.0),
                quiet(0.46, 0.64),
            ),
            Part::Hint(i) => {
                draw_para(cx.context, &laid.paras[i], x, y + px(4.0), quiet(0.5, 0.67))
            }
            Part::SignIn => {
                let (word, ask) = ("Sign in", Ask::SignIn);
                if let Some(p) =
                    self.para(cx.graphics, cx.scale, SMALL_BOLD, word, width, true, None)
                {
                    let button = Rect::new(
                        x,
                        y + px(10.0),
                        p.w + px(2.0 * PILL_PADDING.1),
                        p.h + px(2.0 * PILL_PADDING.0),
                    );
                    self.pill_button(cx, button, &p, ask);
                }
            }
        }
    }

    /// A `.isle-pill-small` button with `word` in it.
    fn pill_button(&self, cx: &Cx, button: Rect, word: &Para, ask: Ask) {
        let fill = cx.hover_fill(button, |hover| match (cx.glass, hover) {
            (true, false) => cx.white(0.14),
            (true, true) => cx.white(0.2),
            (false, false) => cx.rgba([0.173, 0.173, 0.18], 1.0),
            (false, true) => cx.rgba([0.227, 0.227, 0.235], 1.0),
        });
        cx.pill(button, button.h / 2.0, fill);
        draw_para(
            cx.context,
            word,
            button.x + (button.w - word.w) / 2.0,
            button.y + (button.h - word.h) / 2.0,
            cx.white(1.0),
        );
        cx.target(button, Action::Assistant(ask));
    }

    /// The field: a quiet pill, its words (or "Ask anything…"), the caret while the keys come to it, and inside at
    /// its end Send (an arrow up): quiet while it is empty, lit once there are words.
    fn draw_entry(&self, cx: &Cx, field: Rect) {
        let px = |v: f64| v * cx.scale;
        let fill = match (cx.glass, self.focused) {
            (true, false) => cx.white(0.1),
            (true, true) => cx.white(0.12),
            (false, _) => cx.white(0.09),
        };
        cx.pill(field, field.h / 2.0, fill);
        if self.focused {
            let _ = paint::outline_pill(
                cx.context,
                [field.x, field.y, field.w, field.h],
                field.h / 2.0,
                cx.white(if cx.glass { 0.22 } else { 0.16 }),
                cx.scale,
            );
        }
        cx.target(field, Action::Assistant(Ask::Field));
        let send = px(SEND_ICON + 2.0 * SEND_PADDING);
        let button = Rect::new(
            field.right() - px(ENTRY_PADDING.0) - px(1.0) - send,
            field.y + (field.h - send) / 2.0,
            send,
            send,
        );
        let words = !self.entry.text.trim().is_empty();
        // Send pops as it lights and as it dims (not as the field first shows).
        let popped = match self.send.get() {
            Some((was, at)) if was == words => at,
            Some(_) => Some(Instant::now()),
            None => None,
        };
        self.send.set(Some((words, popped)));
        let pop = popped.map_or(1.0, |at| {
            SEND_FROM + (1.0 - SEND_FROM) * Curve::OutBack.at(along(at, Duration::ZERO, SEND_POP))
        });
        let mut before = windows_numerics::Matrix3x2::default();
        if pop != 1.0 {
            let (mx, my) = button.middle();
            unsafe {
                cx.context.GetTransform(&mut before);
                cx.context.SetTransform(
                    &(windows_numerics::Matrix3x2::scale_around(
                        pop as f32,
                        pop as f32,
                        windows_numerics::Vector2 {
                            x: mx as f32,
                            y: my as f32,
                        },
                    ) * before),
                );
            }
        }
        if words {
            cx.pill(
                button,
                send / 2.0,
                crate::win::pages::mix(
                    cx.white(1.0),
                    cx.white(0.86),
                    cx.hover(button, std::time::Duration::from_millis(150)),
                ),
            );
            let s = px(SEND_ICON);
            let (mx, my) = button.middle();
            cx.icons.draw_colored(
                cx.context,
                "isle-send-symbolic",
                mx - s / 2.0,
                my - s / 2.0,
                s,
                cx.alpha,
                [0.0; 3],
            );
            cx.target(button, Action::Assistant(Ask::Send));
        } else {
            // Nothing to send yet: the same arrow, quiet.
            cx.pill(
                button,
                send / 2.0,
                cx.white(if cx.glass { 0.16 } else { 0.14 }),
            );
            let s = px(SEND_ICON);
            let (mx, my) = button.middle();
            cx.icon("isle-send-symbolic", mx - s / 2.0, my - s / 2.0, s, 0.55);
        }
        if pop != 1.0 {
            unsafe { cx.context.SetTransform(&before) };
        }
        let room = button.x - px(4.0) - (field.x + px(ENTRY_PADDING.1));
        let text_x = field.x + px(ENTRY_PADDING.1);
        let Some(text) = self.para(
            cx.graphics,
            cx.scale,
            ENTRY,
            if words || !self.entry.text.is_empty() {
                &self.entry.text
            } else {
                "Ask anything\u{2026}"
            },
            1e5,
            true,
            None,
        ) else {
            return;
        };
        let ty = field.y + (field.h - text.h) / 2.0;
        if self.entry.text.is_empty() {
            draw_para(
                cx.context,
                &text,
                text_x + px(6.0),
                ty,
                cx.white(if cx.glass { 0.72 } else { 0.45 }),
            );
        }
        // Where the caret is, and the words moved left so it stays in sight.
        let caret16 = self.entry.text[..self.entry.caret].encode_utf16().count() as u32;
        let mut caret_x = 0.0f32;
        let mut caret_y = 0.0f32;
        let mut metrics = DWRITE_HIT_TEST_METRICS::default();
        unsafe {
            let _ = text.layout.HitTestTextPosition(
                caret16,
                false,
                &mut caret_x,
                &mut caret_y,
                &mut metrics,
            );
        }
        let shift = (f64::from(caret_x) - room + px(2.0)).max(0.0);
        if !self.entry.text.is_empty() {
            clipped(
                cx.context,
                Rect::new(text_x, field.y, room, field.h),
                || {
                    draw_para(cx.context, &text, text_x - shift, ty, cx.white(1.0));
                },
            );
        }
        // The caret blinks as Windows' own do, while the keys come here.
        let blink = self
            .start
            .map(|s| s.elapsed().as_millis() / 530 % 2 == 0)
            .unwrap_or(true);
        if self.focused && blink {
            let x = text_x - shift + f64::from(caret_x);
            cx.pill(
                Rect::new(x, ty + px(1.0), cx.scale.max(1.0), text.h - px(2.0)),
                0.0,
                cx.white(1.0),
            );
        }
    }

    /// The conversation above the row: its header with New chat and Hide, then the messages, newest at the bottom.
    fn draw_chat(&self, cx: &Cx, laid: &Laid, area: Rect) {
        let opened = self.chat_at.map_or(1.0, |at| {
            Curve::OutQuad.at(along(at, CHAT_FADE_DELAY, CHAT_FADE))
        });
        let cx = &Cx {
            alpha: cx.alpha * opened,
            ..*cx
        };
        let px = |v: f64| v * cx.scale;
        let x = area.x + px(ROW_SIDE);
        let width = area.w - px(2.0 * ROW_SIDE);
        let header_y = area.y + px(10.0);
        if let Some(title) = self.para(
            cx.graphics,
            cx.scale,
            SMALL_BOLD,
            "Conversation",
            width,
            true,
            None,
        ) {
            draw_para(
                cx.context,
                &title,
                x,
                header_y + (px(CHAT_BUTTON) - title.h) / 2.0,
                cx.white(if cx.glass { 0.64 } else { 0.46 }),
            );
        }
        let button = px(CHAT_BUTTON);
        for (i, (icon, ask)) in [
            ("isle-chevron-down-symbolic", Ask::CloseChat),
            ("isle-plus-symbolic", Ask::NewChat),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::new(
                x + width - button * (i as f64 + 1.0) - px(6.0) * i as f64,
                header_y,
                button,
                button,
            );
            let hover = cx.hovered(rect);
            let fill = cx.hover_fill(rect, |hover| match (cx.glass, hover) {
                (true, false) => cx.white(0.14),
                (true, true) => cx.white(0.2),
                (false, false) => cx.white(0.08),
                (false, true) => cx.white(0.16),
            });
            cx.pill(rect, button / 2.0, fill);
            let s = px(13.0);
            let (mx, my) = rect.middle();
            let rest = if cx.glass { 0.83 } else { 0.75 };
            cx.icon(
                icon,
                mx - s / 2.0,
                my - s / 2.0,
                s,
                if hover { 1.0 } else { rest },
            );
            cx.target(rect, Action::Assistant(ask));
        }
        let list_top = header_y + button + px(8.0);
        let viewport = Rect::new(
            area.x,
            list_top,
            area.w,
            (area.bottom() - list_top).max(0.0),
        );
        let most = (laid.chat_list - viewport.h).max(0.0);
        let scroll = self.scroll.min(most);
        // At its end unless scrolled back.
        let origin = viewport.y - (most - scroll);
        // A new message's rise: how far in (its opacity) and how far still below (whole pixels).
        let risen = |item: usize| -> (f64, f64) {
            match self.rise {
                Some((known, since)) if item >= known => {
                    let delay = RISE_STAGGER * (item - known) as u32;
                    let t = Curve::OutCubic.at(along(since, delay, RISE_LENGTH));
                    (t, (px(RISE) * (1.0 - t)).round())
                }
                _ => (1.0, 0.0),
            }
        };
        clipped(cx.context, viewport, || {
            for &(row, at) in &laid.chat_rows {
                let (shown, below) = match row {
                    ChatRow::Time(_) => (1.0, 0.0),
                    ChatRow::User(_, item)
                    | ChatRow::Reply(_, _, item)
                    | ChatRow::Command(_, item) => risen(item),
                };
                if shown <= 0.0 {
                    continue;
                }
                let cx = &Cx {
                    alpha: cx.alpha * shown,
                    ..*cx
                };
                let y = origin + at + below;
                let i = match row {
                    ChatRow::Time(i)
                    | ChatRow::User(i, _)
                    | ChatRow::Reply(i, _, _)
                    | ChatRow::Command(i, _) => i,
                };
                // Scrolled out of sight: not drawn at all (the clip would hide it, after all the work).
                if y > viewport.bottom()
                    || y + laid.paras[i].h.max(px(CHAT_FACE)) + px(12.0) < viewport.y
                {
                    continue;
                }
                match row {
                    ChatRow::Time(i) => {
                        let p = &laid.paras[i];
                        draw_para(
                            cx.context,
                            p,
                            area.x + (area.w - p.w) / 2.0,
                            y,
                            cx.white(if cx.glass { 0.64 } else { 0.46 }),
                        );
                    }
                    ChatRow::User(i, _) => {
                        let p = &laid.paras[i];
                        let bubble = Rect::new(
                            x + width - p.w - px(24.0),
                            y,
                            p.w + px(24.0),
                            p.h + px(12.0),
                        );
                        cx.pill(
                            bubble,
                            px(15.0),
                            cx.white(if cx.glass { 0.15 } else { 0.12 }),
                        );
                        draw_para(
                            cx.context,
                            p,
                            bubble.x + px(12.0),
                            bubble.y + px(6.0),
                            cx.white(1.0),
                        );
                    }
                    ChatRow::Reply(i, face, _) => {
                        let p = &laid.paras[i];
                        if face {
                            super::bot::draw_icon(
                                cx,
                                Rect::new(x, y, px(CHAT_FACE), px(CHAT_FACE)),
                                &self.face,
                                None,
                                None,
                            );
                        }
                        let tx = x + px(CHAT_FACE + 8.0);
                        draw_code_shading(cx, p, tx, y);
                        draw_para(cx.context, p, tx, y, cx.white(0.9));
                    }
                    ChatRow::Command(i, _) => {
                        let p = &laid.paras[i];
                        let tx = x + px(CHAT_FACE + 8.0);
                        draw_code_shading(cx, p, tx, y);
                        draw_para(
                            cx.context,
                            p,
                            tx,
                            y,
                            cx.white(if cx.glass { 0.72 } else { 0.6 }),
                        );
                    }
                }
            }
        });
    }
}

/// Seconds since 1970, for "Still working".
fn epoch_s() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// A message's time of day, as the island writes times (`Format.timeOfDay`), in Windows' local time.
fn time_of_day(at: i64, twelve: bool) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = (at as u64).saturating_mul(10_000) + 116_444_736_000_000_000;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe {
        if FileTimeToSystemTime(&file, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
        {
            return String::new();
        }
    }
    let moment = crate::clock::Moment {
        hour: u32::from(local.wHour),
        minute: u32::from(local.wMinute),
        weekday: u32::from(local.wDayOfWeek),
        day: u32::from(local.wDay),
        month: u32::from(local.wMonth),
    };
    let (time, meridiem) = crate::clock::time(moment, twelve);
    if meridiem.is_empty() {
        time
    } else {
        format!("{time} {meridiem}")
    }
}

fn draw_para(context: &ID2D1DeviceContext5, p: &Para, x: f64, y: f64, ink: D2D1_COLOR_F) {
    unsafe {
        if let Ok(brush) = super::paint::solid(context, ink) {
            context.DrawTextLayout(
                Vector2 {
                    x: x as f32,
                    y: y as f32,
                },
                &p.layout,
                &brush,
                None::<&ID2D1SvgGlyphStyle>,
                0,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
    }
}

/// `p` with `spans` of it (UTF-16 start and length) each in its own colour, at `ink`'s opacity: an answer's newest
/// words in the glow's colours. The colours are taken off the layout again, which is kept for the next frame.
fn draw_para_glowing(
    context: &ID2D1DeviceContext5,
    p: &Para,
    x: f64,
    y: f64,
    ink: D2D1_COLOR_F,
    spans: &[(u32, u32, [f64; 3])],
) {
    unsafe {
        let mut lit = 0;
        for &(start, length, [r, g, b]) in spans {
            let colour = D2D1_COLOR_F {
                r: r as f32,
                g: g as f32,
                b: b as f32,
                a: ink.a,
            };
            let range = DWRITE_TEXT_RANGE {
                startPosition: start,
                length,
            };
            if let Ok(brush) = super::paint::solid(context, colour)
                && p.layout.SetDrawingEffect(&brush, range).is_ok()
            {
                lit = lit.max(start + length);
            }
        }
        draw_para(context, p, x, y, ink);
        let _ = p.layout.SetDrawingEffect(
            None::<&windows::core::IUnknown>,
            DWRITE_TEXT_RANGE {
                startPosition: 0,
                length: lit,
            },
        );
    }
}

/// `code` runs on a faint white, as GNOME's markup shades them (`bgalpha="12%"`).
fn draw_code_shading(cx: &Cx, p: &Para, x: f64, y: f64) {
    for &(start, length) in &p.code {
        let mut rects = [DWRITE_HIT_TEST_METRICS::default(); 4];
        let mut count = 0;
        unsafe {
            let _ =
                p.layout
                    .HitTestTextRange(start, length, 0.0, 0.0, Some(&mut rects), &mut count);
        }
        for r in rects.iter().take(count as usize) {
            cx.pill(
                Rect::new(
                    x + f64::from(r.left),
                    y + f64::from(r.top),
                    f64::from(r.width),
                    f64::from(r.height),
                ),
                cx.scale * 3.0,
                cx.white(0.12),
            );
        }
    }
}

/// Draws `draw` cut to `rect`.
fn clipped(context: &ID2D1DeviceContext5, rect: Rect, draw: impl FnOnce()) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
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
            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        );
        draw();
        context.PopAxisAlignedClip();
    }
}

/// How fast the colours flow round (widths per second), and the stops along it (glow.js's FLOW_SPEED, STOPS); where
/// the rising mask bends (RISE_KNEE).
const FLOW_SPEED: f64 = 0.12;
const STOPS: usize = 24;
const RISE_KNEE: f64 = 0.55;

/// Where the two streaks are at `time` (s), as fractions of the width: one going right, one left (`streakAt`).
fn streak_at(time: f64) -> (f64, f64) {
    (
        (time * 0.11).rem_euclid(1.0),
        1.0 - (time * 0.075 + 0.4).rem_euclid(1.0),
    )
}

/// A soft bump of brightness `width` wide centred on `at`, wrapping round (`bump`).
fn bump(x: f64, at: f64, width: f64) -> f64 {
    let d = ((x - at).rem_euclid(1.0) + 1.5).rem_euclid(1.0) - 0.5;
    (-(d * d) / (2.0 * width * width)).exp()
}

/// How strongly a colour lights: lighter ones (yellow, green) less (`weight`).
fn weight([r, g, b]: [f64; 3]) -> f64 {
    let linear = |c: f64| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lightness = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
    (0.56 / lightness.max(0.05)).min(1.0)
}

/// A left-to-right gradient of `colors` flowing with `time`; `streaks` sends two brighter streaks along it, brighter
/// with `work`; on glass each colour lit by its own lightness (`flow`).
#[allow(clippy::too_many_arguments)]
fn flow(
    context: &ID2D1DeviceContext5,
    colors: &[[f64; 3]; 3],
    left: f64,
    right: f64,
    time: f64,
    alpha: f64,
    streaks: Option<f64>,
    work: f64,
    balanced: bool,
) -> Option<ID2D1Brush> {
    let n = colors.len();
    let weights: Vec<f64> = colors
        .iter()
        .map(|&c| if balanced { weight(c) } else { 1.0 })
        .collect();
    let (a, b) = streaks.map_or((0.0, 0.0), streak_at);
    let stops: Vec<D2D1_GRADIENT_STOP> = (0..=STOPS)
        .map(|i| {
            let x = i as f64 / STOPS as f64;
            let at = (x + time * FLOW_SPEED) * n as f64;
            let index = at.floor();
            let m = at - index;
            let i0 = (index as i64).rem_euclid(n as i64) as usize;
            let i1 = (i0 + 1) % n;
            let (from, to) = (colors[i0], colors[i1]);
            let balance = weights[i0] + (weights[i1] - weights[i0]) * m;
            let swell = streaks.map_or(1.0, |_| {
                0.62 + (0.55 + 0.75 * work) * bump(x, a, 0.09)
                    + (0.4 + 0.55 * work) * bump(x, b, 0.13)
            });
            D2D1_GRADIENT_STOP {
                position: x as f32,
                color: D2D1_COLOR_F {
                    r: (from[0] + (to[0] - from[0]) * m) as f32,
                    g: (from[1] + (to[1] - from[1]) * m) as f32,
                    b: (from[2] + (to[2] - from[2]) * m) as f32,
                    a: (alpha * swell * balance).min(1.0) as f32,
                },
            }
        })
        .collect();
    unsafe {
        let target: ID2D1RenderTarget = context.cast().ok()?;
        let collection = target
            .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            .ok()?;
        context
            .CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        x: left as f32,
                        y: 0.0,
                    },
                    endPoint: Vector2 {
                        x: right as f32,
                        y: 0.0,
                    },
                },
                None,
                &collection,
            )
            .ok()?
            .cast()
            .ok()
    }
}

/// A vertical mask brush through `stops` (offset, alpha) from `top` to `bottom`.
fn vertical(
    context: &ID2D1DeviceContext5,
    top: f64,
    bottom: f64,
    stops: &[(f64, f64)],
) -> Option<ID2D1Brush> {
    let stops: Vec<D2D1_GRADIENT_STOP> = stops
        .iter()
        .map(|&(position, a)| D2D1_GRADIENT_STOP {
            position: position as f32,
            color: D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: a as f32,
            },
        })
        .collect();
    unsafe {
        let target: ID2D1RenderTarget = context.cast().ok()?;
        let collection = target
            .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            .ok()?;
        context
            .CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        x: 0.0,
                        y: top as f32,
                    },
                    endPoint: Vector2 {
                        x: 0.0,
                        y: bottom as f32,
                    },
                },
                None,
                &collection,
            )
            .ok()?
            .cast()
            .ok()
    }
}

/// Everything `draw` draws, through `mask` (a brush's alpha).
fn masked(context: &ID2D1DeviceContext5, mask: &ID2D1Brush, draw: impl FnOnce()) {
    masked_in(
        context,
        mask,
        D2D_RECT_F {
            left: -1e6,
            top: -1e6,
            right: 1e6,
            bottom: 1e6,
        },
        draw,
    );
}

/// `masked`, its layer no larger than `bounds` (what is drawn outside them is not shown).
fn masked_in(
    context: &ID2D1DeviceContext5,
    mask: &ID2D1Brush,
    bounds: D2D_RECT_F,
    draw: impl FnOnce(),
) {
    unsafe {
        let mut parameters = D2D1_LAYER_PARAMETERS1 {
            contentBounds: bounds,
            geometricMask: std::mem::ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(Some(mask.clone())),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        context.PushLayer(&parameters, None);
        // Direct2D holds its own references while the layer is pushed: these are let go, or each frame would
        // keep one more alive.
        std::mem::ManuallyDrop::drop(&mut parameters.geometricMask);
        std::mem::ManuallyDrop::drop(&mut parameters.opacityBrush);
    }
    draw();
    unsafe { context.PopLayer() };
}

/// How bright the faint light is `d` in from the edge, `depth` its reach: GNOME's `1 - smoothstep(0, 1, d / depth)`.
fn fade(d: f64, depth: f64) -> f64 {
    let x = (d / depth.max(1e-6)).clamp(0.0, 1.0);
    1.0 - x * x * (3.0 - 2.0 * x)
}

thread_local! {
    /// The fall-off from an edge as pictures (from the left, from the right, from the bottom), made once per drawing
    /// device and stretched to the light's depth: its alpha is `fade` across them.
    static RAMPS: RefCell<Option<(usize, [windows::Win32::Graphics::Direct2D::ID2D1Bitmap1; 3])>> =
        const { RefCell::new(None) };
}

/// Fills the faint light's reach inside `body` (left, right, top, bottom) with `brush` faded by `fade` from the edge
/// `depth` inwards: the sides and the bottom through the fall-off's pictures, the rounded corners (radius `r`) by a
/// radial fade round each corner's middle.
fn fall_off(
    context: &ID2D1DeviceContext5,
    brush: &ID2D1Brush,
    (left, right, top, bottom): (f64, f64, f64, f64),
    r: f64,
    depth: f64,
) {
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
    };
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_ALIASED, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1,
        D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    const STEPS: usize = 64;
    let Some(device) = (unsafe { context.GetDevice() })
        .ok()
        .map(|device| device.as_raw() as usize)
    else {
        return;
    };
    let ramps = RAMPS.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.as_ref().is_none_or(|(on, _)| *on != device) {
            // White, premultiplied: each pixel's alpha the fall-off at its middle.
            let level = |i: usize| (fade(i as f64 + 0.5, STEPS as f64) * 255.0).round() as u8;
            let pixel = |a: u8| [a, a, a, a];
            let from_left: Vec<u8> = (0..STEPS).flat_map(|i| pixel(level(i))).collect();
            let from_right: Vec<u8> = (0..STEPS).rev().flat_map(|i| pixel(level(i))).collect();
            let from_bottom = from_right.clone();
            let make = |data: &[u8], width: u32, height: u32| unsafe {
                context.CreateBitmap(
                    D2D_SIZE_U { width, height },
                    Some(data.as_ptr().cast()),
                    width * 4,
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
                )
            };
            let n = STEPS as u32;
            *kept = match (
                make(&from_left, n, 1),
                make(&from_right, n, 1),
                make(&from_bottom, 1, n),
            ) {
                (Ok(a), Ok(b), Ok(c)) => Some((device, [a, b, c])),
                _ => None,
            };
        }
        kept.as_ref().map(|(_, ramps)| ramps.clone())
    });
    let Some([from_left, from_right, from_bottom]) = ramps else {
        return;
    };
    let rect = |l: f64, t: f64, r: f64, b: f64| D2D_RECT_F {
        left: l as f32,
        top: t as f32,
        right: r as f32,
        bottom: b as f32,
    };
    let side = bottom - r.max(depth);
    unsafe {
        // The mask is stretched, so drawn without antialiasing (Direct2D's rule for it); its edges are whole
        // rectangles inside the island's shape, which cuts them.
        context.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
        if side > top {
            context.FillOpacityMask(
                &from_left,
                brush,
                Some(&rect(left, top, left + depth, side)),
                None,
            );
            context.FillOpacityMask(
                &from_right,
                brush,
                Some(&rect(right - depth, top, right, side)),
                None,
            );
        }
        let (inner_left, inner_right) = (left + r.max(depth), right - r.max(depth));
        if inner_right > inner_left {
            context.FillOpacityMask(
                &from_bottom,
                brush,
                Some(&rect(inner_left, bottom - depth, inner_right, bottom)),
                None,
            );
        }
        context.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }
    // The corners: round each corner's middle, the fall-off from the arc inwards.
    let reach = r.max(depth);
    let stops: Vec<D2D1_GRADIENT_STOP> = (0..=16)
        .map(|i| {
            let d = depth * f64::from(16 - i) / 16.0;
            D2D1_GRADIENT_STOP {
                position: ((reach - d) / reach).clamp(0.0, 1.0) as f32,
                color: D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: fade(d, depth) as f32,
                },
            }
        })
        .collect();
    let Ok(collection) = (unsafe {
        context.cast::<ID2D1RenderTarget>().and_then(|target| {
            target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        })
    }) else {
        return;
    };
    for (cx_, x0) in [(left + reach, left), (right - reach, right - reach)] {
        let middle = Vector2 {
            x: cx_ as f32,
            y: (bottom - reach) as f32,
        };
        let Ok(mask) = (unsafe {
            context.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: middle,
                    gradientOriginOffset: Vector2 { x: 0.0, y: 0.0 },
                    radiusX: reach as f32,
                    radiusY: reach as f32,
                },
                None,
                &collection,
            )
        }) else {
            continue;
        };
        let Ok(mask) = mask.cast::<ID2D1Brush>() else {
            continue;
        };
        let corner = rect(x0, bottom - reach, x0 + reach, bottom);
        masked_in(context, &mask, corner, || unsafe {
            context.FillRectangle(&corner, brush);
        });
    }
}

/// The assistant's light (glow.js's `paintRim`): rising from the island's edge, brightest along the bottom and gone
/// by the top of the sides, its colours flowing round; `time` moves it, `level` swells it, `work` brightens its
/// streaks, `bloom` sends it up through the island. Faded with the view.
fn draw_glow(
    cx: &Cx,
    outline: &Outline,
    strength: f64,
    colors: [[f64; 3]; 3],
    (time, level, work, bloom): (f64, f64, f64, f64),
) {
    let context = cx.context;
    let scale = cx.scale;
    if strength <= 0.001 {
        return;
    }
    let (left, right) = (outline.left, outline.right);
    let top = outline.pill.map_or(0.0, |(gap, _)| gap);
    let height = outline.bottom;
    let r = outline
        .radius
        .max(0.0)
        .min((right - left) / 2.0)
        .min((height - top).max(0.0));
    // On glass the light keeps to the edge: a fuller haze, a brighter rim, finer steps inwards (`rim`).
    let glass = cx.glass;
    let (mist, bright) = if glass { (1.05, 1.3) } else { (1.0, 1.0) };
    let steps = if glass { 6 } else { 3 };
    let reach = (height - top).max(0.0);
    let rest = (52.0 * scale).min(reach * 0.5) * (0.75 + 0.5 * level);
    let (wider, rise, fuller, brighter) = crate::aura::bloomed(bloom, reach, rest);
    let stroke = (22.0 + 16.0 * level) * scale * wider;
    let line = 2.5 * scale;
    let faint = (
        time,
        (0.1 + 0.08 * level) * strength * 3.0 / f64::from(steps),
    );
    let haze = (
        time * 0.8 + 2.0,
        ((0.32 + 0.24 * level) * fuller * strength * mist).min(1.0),
        time,
    );
    let crisp = (
        time * 1.4,
        ((0.46 + 0.3 * level + 0.14 * work + brighter) * strength * bright).min(1.0),
        time + 3.0,
    );
    // Up both sides and along the bottom, round its corners (`traceSides`).
    let sides = unsafe {
        let Ok(factory) = context.GetFactory() else {
            return;
        };
        let Ok(path) = factory.CreatePathGeometry() else {
            return;
        };
        let Ok(sink) = path.Open() else { return };
        let p = |x: f64, y: f64| Vector2 {
            x: x as f32,
            y: y as f32,
        };
        let arc = |to: Vector2| D2D1_ARC_SEGMENT {
            point: to,
            size: D2D_SIZE_F {
                width: r as f32,
                height: r as f32,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        sink.BeginFigure(p(left, top), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddLine(p(left, height - r));
        sink.AddArc(&arc(p(left + r, height)));
        sink.AddLine(p(right - r, height));
        sink.AddArc(&arc(p(right, height - r)));
        sink.AddLine(p(right, top));
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        if sink.Close().is_err() {
            return;
        }
        path
    };
    let Some(rising) = vertical(
        context,
        top,
        height,
        &[
            (0.0, 0.0),
            (RISE_KNEE, crate::aura::knee(bloom)),
            (1.0, 1.0),
        ],
    ) else {
        return;
    };
    masked(context, &rising, || unsafe {
        context.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
        // The faint light falling off smoothly inwards from the edge, half a stroke deep, as the GNOME island's
        // shader has it (`rimFade`: as bright as all its strokes at the edge, then a smoothstep to nothing).
        if let Some(brush) = flow(
            context,
            &colors,
            left,
            right,
            faint.0,
            faint.1 * f64::from(steps),
            None,
            work,
            glass,
        ) {
            fall_off(context, &brush, (left, right, top, height), r, stroke / 2.0);
        }
        // A haze along the bottom, deeper as it swells, with two brighter streaks passing each other.
        if let (Some(brush), Some(mask)) = (
            flow(
                context,
                &colors,
                left,
                right,
                haze.0,
                haze.1,
                Some(haze.2),
                work,
                glass,
            ),
            vertical(context, height - rise, height, &[(0.0, 0.0), (1.0, 1.0)]),
        ) {
            masked(context, &mask, || {
                context.FillRectangle(
                    &D2D_RECT_F {
                        left: left as f32,
                        top: (height - rise) as f32,
                        right: right as f32,
                        bottom: height as f32,
                    },
                    &brush,
                );
            });
        }
        // A crisp line of light at the very edge.
        if let Some(brush) = flow(
            context,
            &colors,
            left,
            right,
            crisp.0,
            crisp.1,
            Some(crisp.2),
            work,
            glass,
        ) {
            context.DrawGeometry(&sides, &brush, line as f32, None);
        }
        context.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
    });
}
