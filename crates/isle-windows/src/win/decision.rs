// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! An alert that asks (gnome-extension/src/peek.js, `setAlert` with `actions` or `code`): it reads from the left like
//! a dialog, the assistant (or the alert's badge) level with its title; under the words, the command asked about
//! and its buttons, whole, going on to a line below where they don't fit. Buttons that answer take no press for a
//! moment after they show (ARMED_AFTER_MS); answered, the words "Allowed" or "Denied" show a moment in green or red
//! before the alert goes (ANSWERED_MS). One about an agent glows along its edges (`.isle-peek-row-glow`); the
//! island draws that light under it (win/aura.rs). A plain alert whose one button would cut its words short puts
//! it under them this way too (peek.js's `_fit`).

use std::time::{Duration, Instant};

use super::alert::{Alert, MAX_WIDTH};
use super::pages::{Action, Cx, Rect};
use super::paint::Text;
use super::text::Style;
use super::{ALERT_TIMER, App};
use crate::layout::State;
use crate::look::{GREEN, RED};

/// The widest an alert that asks gets (fitting what it says), and as wide as its buttons on one line need, up to
/// ACTIONS_WIDTH (DECISION_WIDTH, ACTIONS_WIDTH). Between its buttons and their lines (ACTIONS_SPACING); the
/// assistant beside it (BOT_SIZE), or the alert's badge (`.isle-peek-icon`).
const DECISION_WIDTH: f64 = 440.0;
const ACTIONS_WIDTH: f64 = crate::layout::ASKING_MAX_WIDTH;
const ACTIONS_SPACING: f64 = 8.0;
const BOT_SIZE: f64 = 46.0;
const BADGE: f64 = 32.0;
/// Room round its row, and between the lead and its words (`.isle-peek-row-asks`); more round one lit along its
/// edges, its buttons clear of the light (`.isle-peek-row-glow`, GLOW_PADDING). Below it, the room is in its
/// height: twice the padding of a plain alert (PADDING), or of a lit one.
const ROW_PADDING: f64 = 12.0;
const GLOW_PADDING: f64 = 16.0;
const ROW_SPACING: f64 = 12.0;
const PADDING: f64 = 9.0;
/// The command asked about: above it, round its words, its corners (`.isle-peek-code`).
const CODE_MARGIN: f64 = 6.0;
const CODE_PADDING: (f64, f64) = (5.0, 9.0);
const CODE_RADIUS: f64 = 8.0;
/// Above the buttons (`.isle-peek-actions`), and above the answer said (`.isle-peek-answered`) with its icon
/// beside it.
const ACTIONS_TOP: f64 = 10.0;
const ANSWERED_TOP: f64 = 9.0;
const ANSWERED_SPACING: f64 = 6.0;
const ANSWERED_ICON: f64 = 12.0;
/// A button (`.isle-pill-small`): 5 px above and below its word, 14 at its sides.
const BUTTON_PADDING: (f64, f64) = (5.0, 14.0);
/// Buttons that answer take no press this soon after they show, and the answer shows this long (ARMED_AFTER_MS,
/// ANSWERED_MS).
pub const ARMED_AFTER: Duration = Duration::from_millis(500);
pub const ANSWERED_MS: u32 = 850;
/// A two-line title's width in a plain alert: the widest less its padding, badge and spacing (TITLE_WRAP_WIDTH).
pub const TITLE_WRAP_WIDTH: f64 = MAX_WIDTH - PADDING - 14.0 - 42.0;
/// Its timer on the island's window: the answer shown, the alert goes.
pub const ANSWERED_TIMER: usize = 50;
/// Denied, the words shake as a wrong password does (MOTIONS.shake in widgets.js): where, and for how long.
const SHAKE: [(f64, u64, crate::motion::Curve); 4] = [
    (-3.0, 60, crate::motion::Curve::OutSine),
    (3.0, 80, crate::motion::Curve::InOutSine),
    (-2.0, 70, crate::motion::Curve::InOutSine),
    (0.0, 60, crate::motion::Curve::OutSine),
];

/// The status glyph on the assistant's corner: it asks, it is done, or it was told no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Ask,
    Check,
    Cross,
}

impl Glyph {
    fn icon(self) -> &'static str {
        match self {
            Glyph::Ask => "isle-warning-symbolic",
            Glyph::Check => "isle-check-symbolic",
            Glyph::Cross => "isle-close-symbolic",
        }
    }
}

/// The light along its edges: an agent asking (amber), an agent done (green), or colours of its own (the
/// assistant's, as it asks to run something).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Glow {
    Asking,
    Done,
    Colors([[f64; 3]; 3]),
}

impl Glow {
    /// Its colours on the island's look now (alerts.js reads them as it draws).
    pub fn colors(self, glass: bool) -> [[f64; 3]; 3] {
        use crate::agents::{ASKING_GLOW, DONE_GLOW, GLASS_ASKING_GLOW, GLASS_DONE_GLOW};
        match (self, glass) {
            (Glow::Asking, false) => ASKING_GLOW,
            (Glow::Asking, true) => GLASS_ASKING_GLOW,
            (Glow::Done, false) => DONE_GLOW,
            (Glow::Done, true) => GLASS_DONE_GLOW,
            (Glow::Colors(colors), _) => colors,
        }
    }
}

/// A button: its word; `primary` the one to press (white, or the accent when it answers on glass); `accent` the
/// one thing to do now (Join); `answer` whether pressing it allows (true) or denies (false), shown a moment after,
/// in `done`'s words if it has its own ("Always allowed here", "Running").
#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    pub label: String,
    pub primary: bool,
    pub accent: bool,
    pub answer: Option<bool>,
    pub done: Option<&'static str>,
    pub action: Action,
}

impl Button {
    pub fn new(label: &str, action: Action) -> Self {
        Self {
            label: label.to_owned(),
            primary: false,
            accent: false,
            answer: None,
            done: None,
            action,
        }
    }
}

/// The answer given, and when.
#[derive(Debug, Clone, PartialEq)]
pub struct Answered {
    pub allowed: bool,
    pub word: String,
    pub at: Instant,
}

/// What an alert that asks has beyond a plain one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Decision {
    /// The assistant beside the words, with its glyph (else the alert's own badge leads).
    pub bot: Option<Glyph>,
    /// The command asked about, whole, over as many lines as it takes.
    pub code: Option<String>,
    pub buttons: Vec<Button>,
    pub glow: Option<Glow>,
    /// It waits on the user (`sticky`): opening the island keeps it for later, and its light breathes.
    pub waits: bool,
    /// When it last came on screen (its buttons are armed a moment after).
    pub shown_at: Option<Instant>,
    pub answered: Option<Answered>,
}

/// Whether `alert` is laid out as one that asks.
pub fn decides(cx: &Cx, alert: &Alert) -> bool {
    alert.decision.is_some() || under(cx, alert)
}

/// A plain alert whose one button, beside its words, would make it wider than MAX_WIDTH: the button goes under.
fn under(cx: &Cx, alert: &Alert) -> bool {
    let Some((word, _)) = &alert.action else {
        return false;
    };
    let button = cx
        .line(word, Style::PeekButton)
        .map(|w| w.width + cx.px(2.0 * BUTTON_PADDING.1))
        .unwrap_or(0.0);
    let words = [
        cx.line(&alert.title, Style::PeekTitle),
        cx.line(&alert.subtitle, Style::PeekSubtitle),
    ]
    .into_iter()
    .flatten()
    .map(|t| t.width)
    .fold(0.0, f64::max);
    let row = cx.px(PADDING + BADGE + 10.0 + 10.0 + 14.0) + words + button;
    row > cx.px(MAX_WIDTH) + 0.5
}

/// A button as it is drawn: from the decision, or the plain alert's own moved under its words.
struct View<'a> {
    label: &'a str,
    primary: bool,
    accent: bool,
    answer: Option<bool>,
}

fn views(alert: &Alert) -> Vec<View<'_>> {
    match &alert.decision {
        Some(decision) => decision
            .buttons
            .iter()
            .map(|b| View {
                label: &b.label,
                primary: b.primary,
                accent: b.accent,
                answer: b.answer,
            })
            .collect(),
        None => alert
            .action
            .iter()
            .map(|(word, _)| View {
                label: word,
                primary: false,
                accent: false,
                answer: None,
            })
            .collect(),
    }
}

/// Where everything goes, in the window's pixels, from the alert's top left.
struct Layout {
    width: f64,
    height: f64,
    pad: f64,
    lead: f64,
    texts: f64,
    title: Option<Text>,
    subtitle: Option<Text>,
    code: Option<Text>,
    /// The buttons, line by line: each one's place in `views` and its size.
    lines: Vec<Vec<(usize, f64, f64)>>,
}

fn layout(cx: &Cx, alert: &Alert) -> Layout {
    let decision = alert.decision.as_deref();
    let lit = decision.is_some_and(|d| d.glow.is_some());
    let pad = cx.px(if lit { GLOW_PADDING } else { ROW_PADDING });
    let lead = cx.px(if decision.is_some_and(|d| d.bot.is_some()) {
        BOT_SIZE
    } else {
        BADGE
    });
    let spacing = cx.px(ROW_SPACING);
    let buttons: Vec<(f64, f64)> = views(alert)
        .iter()
        .map(|view| {
            cx.line(view.label, Style::PeekButton)
                .map(|w| {
                    (
                        w.width + cx.px(2.0 * BUTTON_PADDING.1),
                        w.height + cx.px(2.0 * BUTTON_PADDING.0),
                    )
                })
                .unwrap_or_default()
        })
        .collect();
    let gap = cx.px(ACTIONS_SPACING);
    let one_line =
        buttons.iter().map(|(w, _)| w).sum::<f64>() + gap * buttons.len().saturating_sub(1) as f64;
    let around = 2.0 * pad + lead + spacing;
    let widest = cx
        .px(DECISION_WIDTH)
        .max(cx.px(ACTIONS_WIDTH).min(one_line + around));
    // The title over its lines at the widest's room; the rest measured on one line for the natural width.
    let room = widest - around;
    let (title, title_lines) = title(cx, alert, room);
    let subtitle_line = cx.line(&alert.subtitle, Style::PeekSubtitle);
    let code_line = decision
        .and_then(|d| d.code.as_deref())
        .filter(|code| !code.is_empty())
        .and_then(|code| cx.line(code, Style::PeekCode));
    let natural = [
        title.as_ref().map(|t| t.width),
        subtitle_line.as_ref().map(|t| t.width),
        code_line
            .as_ref()
            .map(|t| t.width + cx.px(2.0 * CODE_PADDING.1)),
        Some(one_line),
    ]
    .into_iter()
    .flatten()
    .fold(0.0, f64::max)
        + around;
    let width = if title_lines > 1 {
        widest
    } else {
        widest.min(natural.ceil())
    };
    let texts = (width - around).max(1.0);
    let title = match title_lines {
        1 => cx.fitted(&alert.title, Style::PeekTitle, texts),
        _ => title,
    };
    let subtitle = (!alert.subtitle.is_empty())
        .then(|| cx.fitted(&alert.subtitle, Style::PeekSubtitle, texts))
        .flatten();
    let code = decision
        .and_then(|d| d.code.as_deref())
        .filter(|code| !code.is_empty())
        .and_then(|code| {
            cx.texts
                .wrapped_lines(
                    cx.graphics,
                    code,
                    Style::PeekCode,
                    texts - cx.px(2.0 * CODE_PADDING.1),
                )
                .ok()
        })
        .map(|(text, _)| text);
    // The buttons from where the words start, a line below where the next would not fit.
    let mut lines: Vec<Vec<(usize, f64, f64)>> = Vec::new();
    let mut used = 0.0;
    for (index, &(w, h)) in buttons.iter().enumerate() {
        match lines.last_mut() {
            Some(line) if used + gap + w <= texts + 0.5 => {
                line.push((index, w, h));
                used += gap + w;
            }
            _ => {
                lines.push(vec![(index, w, h)]);
                used = w;
            }
        }
    }
    let mut words = title.as_ref().map(|t| t.height).unwrap_or(0.0)
        + subtitle.as_ref().map(|t| t.height).unwrap_or(0.0);
    if let Some(code) = &code {
        words += cx.px(CODE_MARGIN + 2.0 * CODE_PADDING.0) + code.height;
    }
    if !lines.is_empty() {
        words += cx.px(ACTIONS_TOP)
            + lines
                .iter()
                .map(|line| line.iter().map(|&(_, _, h)| h).fold(0.0, f64::max))
                .sum::<f64>()
            + gap * (lines.len() - 1) as f64;
    }
    let height = words.max(lead) + cx.px(2.0 * if lit { GLOW_PADDING } else { PADDING });
    Layout {
        width,
        height: height.round(),
        pad,
        lead,
        texts,
        title,
        subtitle,
        code,
        lines,
    }
}

/// The title, over up to `alert.title_lines` lines `width` pixels wide, cut at a whole word with "…" past them
/// (peek.js's `_fitLines`); and how many lines it takes.
pub fn title(cx: &Cx, alert: &Alert, width: f64) -> (Option<Text>, usize) {
    if alert.title_lines <= 1 {
        return (cx.line(&alert.title, Style::PeekTitle), 1);
    }
    let fit = |words: &str| {
        cx.texts
            .wrapped_lines(cx.graphics, words, Style::PeekTitle, width)
            .ok()
    };
    let max = alert.title_lines;
    let Some((whole, lines)) = fit(&alert.title) else {
        return (None, 1);
    };
    if lines <= max {
        return (Some(whole), lines);
    }
    // Where the line after the last starts: up to there, then room for the "…".
    let mut metrics = vec![Default::default(); lines];
    let mut count = 0u32;
    let _ = unsafe { whole.layout.GetLineMetrics(Some(&mut metrics), &mut count) };
    let units: usize = metrics
        .iter()
        .take(max)
        .map(|m: &windows::Win32::Graphics::DirectWrite::DWRITE_LINE_METRICS| m.length as usize)
        .sum();
    let wide: Vec<u16> = alert.title.encode_utf16().take(units).collect();
    let kept = String::from_utf16_lossy(&wide);
    let mut words: Vec<String> = kept.trim_end().split(' ').map(str::to_owned).collect();
    loop {
        let candidate = format!(
            "{}…",
            words
                .join(" ")
                .trim_end_matches(|c: char| c.is_whitespace() || ",.;:".contains(c))
        );
        let Some((text, lines)) = fit(&candidate) else {
            return (None, 1);
        };
        if lines <= max || candidate.chars().count() <= 1 {
            return (Some(text), lines.min(max));
        }
        if words.len() > 1 {
            words.pop();
        } else if let Some(word) = words.first_mut() {
            word.pop();
        }
    }
}

/// Its size, in CSS pixels.
pub fn size(cx: &Cx, alert: &Alert) -> (f64, f64) {
    let at = layout(cx, alert);
    ((at.width / cx.scale).ceil(), (at.height / cx.scale).ceil())
}

/// Where a button's light shows through it, as much as it lets it (a solid one none): the island's light under
/// the alert is drawn round these.
pub type Holes = Vec<(Rect, f64)>;

/// Draws `alert` in `body`, its badge drawn by `badge` when no assistant leads; the buttons' places for the light.
pub fn draw(cx: &Cx, alert: &Alert, body: Rect, badge: impl FnOnce(f64, f64)) -> Holes {
    let at = layout(cx, alert);
    let decision = alert.decision.as_deref();
    let mut holes = Holes::new();
    cx.target(body, Action::OpenAlert);
    let (x, y) = (body.x + at.pad, body.y + at.pad);
    let answered = decision.and_then(|d| d.answered.as_ref());
    let tone = semantic(cx, alert.tone.unwrap_or([1.0, 1.0, 1.0]));
    match decision.and_then(|d| d.bot) {
        Some(glyph) => {
            // Answered, its badge says how: green with a check, red with a cross.
            let (rgb, glyph) = match answered {
                Some(a) if a.allowed => (semantic(cx, GREEN), Glyph::Check),
                Some(_) => (semantic(cx, RED), Glyph::Cross),
                None => (tone, glyph),
            };
            bot(cx, Rect::new(x, y, at.lead, at.lead), rgb, glyph);
        }
        None => badge(x, y),
    }
    // Denied, the words shake.
    let shake = answered
        .filter(|a| !a.allowed)
        .map(|a| cx.px(shake_at(a.at.elapsed())))
        .unwrap_or(0.0);
    let left = x + at.lead + cx.px(ROW_SPACING) + shake;
    let mut ty = y;
    if let Some(title) = &at.title {
        let _ = title.draw(cx.context, left, ty, cx.white(1.0));
        ty += title.height;
    }
    if let Some(subtitle) = &at.subtitle {
        let quiet = if cx.glass { 0.67 } else { 0.5 };
        let _ = subtitle.draw(cx.context, left, ty, cx.white(quiet));
        ty += subtitle.height;
    }
    if let Some(code) = &at.code {
        ty += cx.px(CODE_MARGIN);
        let well = Rect::new(
            left,
            ty,
            (code.width + cx.px(2.0 * CODE_PADDING.1)).min(at.texts),
            code.height + cx.px(2.0 * CODE_PADDING.0),
        );
        // A well: lighter on black, sunk into the glass.
        let fill = if cx.glass {
            cx.rgba([0.0, 0.0, 0.0], 0.2)
        } else {
            cx.white(0.08)
        };
        cx.pill(well, cx.px(CODE_RADIUS), fill);
        let _ = code.draw(
            cx.context,
            left + cx.px(CODE_PADDING.1),
            ty + cx.px(CODE_PADDING.0),
            cx.white(0.9),
        );
        ty = well.bottom();
    }
    if let Some(answered) = answered {
        draw_answered(cx, answered, left, ty + cx.px(ANSWERED_TOP));
        return holes;
    }
    if at.lines.is_empty() {
        return holes;
    }
    let views = views(alert);
    ty += cx.px(ACTIONS_TOP);
    let gap = cx.px(ACTIONS_SPACING);
    for line in &at.lines {
        let mut bx = left;
        let tallest = line.iter().map(|&(_, _, h)| h).fold(0.0, f64::max);
        for &(index, w, h) in line {
            let rect = Rect::new(bx, ty + (tallest - h) / 2.0, w, h);
            if let Some(view) = views.get(index) {
                let through = button(cx, view, rect);
                holes.push((rect, through));
                cx.target(rect, Action::Decide(index));
            }
            bx += w + gap;
        }
        ty += tallest + gap;
    }
    holes
}

thread_local! {
    /// The assistant as Settings makes it (its shape, colour and glow), still, as alerts show it (botIcon.js).
    static BOT: std::cell::RefCell<Option<crate::bot::Icon>> = const { std::cell::RefCell::new(None) };
    /// Since when its answer's gesture plays (a hop for a yes, a shake for a no), while it does.
    static PLAYING_SINCE: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// The answer as the assistant shows it (peek.js's `_answer`): a smile and a hop for a yes, its attentive face and a
/// shake for a no, played once (`play`, GESTURE_MS); no gesture with Windows' animations off.
fn answer_bot(allowed: bool, animations: bool) {
    use crate::bot::{Form, GESTURE_S, Gesture};
    BOT.with(|bot| {
        if let Some(icon) = bot.borrow_mut().as_mut() {
            icon.set_form(if allowed {
                Form::Success
            } else {
                Form::Attentive
            });
            if animations {
                icon.play(
                    Some(if allowed {
                        Gesture::Hop
                    } else {
                        Gesture::Shake
                    }),
                    GESTURE_S,
                );
                PLAYING_SINCE.with(|since| since.set(Some(Instant::now())));
            }
        }
    });
}

/// The assistant back to its attentive face for the next ask.
fn rest_bot() {
    PLAYING_SINCE.with(|since| since.set(None));
    BOT.with(|bot| {
        if let Some(icon) = bot.borrow_mut().as_mut() {
            icon.set_form(crate::bot::Form::Attentive);
        }
    });
}

/// Whether its gesture plays now.
fn bot_playing() -> bool {
    PLAYING_SINCE.with(|since| since.get().is_some())
}

/// The assistant as it looks in Settings, for the alerts that ask.
pub fn set_bot_look(settings: &crate::settings::Settings) {
    let palette =
        crate::bot::palette_for(&settings.bot_color, &settings.bot_glow, &settings.bot_shape);
    let icon = crate::bot::Icon::new(&settings.bot_shape, palette);
    BOT.with(|bot| *bot.borrow_mut() = Some(icon));
}

/// The assistant as it looks in Settings, still, its body `body` pixels in the square `rect`: the closed island's
/// sign that it works on a request (compact.js's `_assistant`). Nothing before Settings were read.
pub fn still_bot(cx: &Cx, rect: Rect, body: f64) {
    BOT.with(|bot| {
        if let Some(icon) = bot.borrow().as_ref() {
            super::bot::draw_icon(cx, rect, icon, Some(body), None);
        }
    });
}

/// The assistant beside the words (win/bot.rs), its badge on its corner in the alert's colour: what it asks, that it
/// is done, or that it was refused (botIcon.js's `_paintBadge`).
fn bot(cx: &Cx, rect: Rect, rgb: [f64; 3], glyph: Glyph) {
    let badge = crate::bot::Badge {
        color: rgb,
        glyph: match glyph {
            Glyph::Ask => crate::bot::Glyph::Bang,
            Glyph::Check => crate::bot::Glyph::Check,
            Glyph::Cross => crate::bot::Glyph::Cross,
        },
    };
    // Its gesture moved on to now; done, it holds still.
    if let Some(at) = PLAYING_SINCE.with(std::cell::Cell::get) {
        BOT.with(|bot| {
            if let Some(icon) = bot.borrow_mut().as_mut()
                && !icon.tick(at.elapsed().as_secs_f64())
            {
                PLAYING_SINCE.with(|since| since.set(None));
            }
        });
    }
    BOT.with(|bot| match bot.borrow().as_ref() {
        // Ringed in the island's own black, so the badge stands off the body.
        Some(icon) => super::bot::draw_icon(cx, rect, icon, None, Some((badge, [0.0, 0.0, 0.0]))),
        None => {
            let radius = rect.w / 2.0;
            let _ = super::paint::gradient_pill(
                cx.context,
                [rect.x, rect.y, rect.w, rect.h],
                radius,
                cx.rgba(rgb, 0.34),
                cx.rgba(rgb, 0.16),
            );
            let size = rect.w * 0.42;
            let (mx, my) = rect.middle();
            cx.icons.draw_colored(
                cx.context,
                glyph.icon(),
                mx - size / 2.0,
                my - size / 2.0,
                size,
                cx.alpha,
                rgb,
            );
        }
    });
}

/// A signal colour as the island shows it: on black as it is, lifted a quarter towards white on glass
/// (Theme.semantic).
fn semantic(cx: &Cx, rgb: [f64; 3]) -> [f64; 3] {
    if cx.glass {
        rgb.map(|c| c + (1.0 - c) * 0.25)
    } else {
        rgb
    }
}

/// Draws one button; how much of the light shows through it.
fn button(cx: &Cx, view: &View, rect: Rect) -> f64 {
    let rgb = |hex: u32| {
        [
            f64::from(hex >> 16) / 255.0,
            f64::from((hex >> 8) & 0xff) / 255.0,
            f64::from(hex & 0xff) / 255.0,
        ]
    };
    // GNOME's buttons (stylesheet.css): grey, frosted on glass; the one to press white, or on glass the accent when
    // it answers (`.isle-pill-decision`); the thing to do now in the accent (`.isle-pill-accent`). The accent is
    // Windows' own, the user's, written on as Windows writes on it; the others lighter under the pointer, eased
    // (`.isle-pill`'s 120 ms).
    let look = |hover: bool| {
        let accent = if hover {
            crate::look::accent_hover()
        } else {
            crate::look::accent()
        };
        if view.accent || (view.primary && view.answer.is_some() && cx.glass) {
            (accent, 1.0, crate::look::on_accent())
        } else if view.primary {
            ([1.0; 3], if hover { 0.86 } else { 1.0 }, [0.0; 3])
        } else if cx.glass {
            ([1.0; 3], if hover { 0.2 } else { 0.14 }, [1.0; 3])
        } else {
            (rgb(if hover { 0x3a3a3c } else { 0x2c2c2e }), 1.0, [1.0; 3])
        }
    };
    let (rest, under) = (look(false), look(true));
    let lit = cx.hover(rect, super::pages::HOVER);
    let fill: [f64; 3] = std::array::from_fn(|i| rest.0[i] + (under.0[i] - rest.0[i]) * lit);
    let alpha = rest.1 + (under.1 - rest.1) * lit;
    let ink = rest.2;
    cx.pill(rect, rect.h / 2.0, cx.rgba(fill, alpha));
    if let Some(word) = cx.line(view.label, Style::PeekButton) {
        let (mx, my) = rect.middle();
        let _ = word.draw(
            cx.context,
            mx - word.width / 2.0,
            my - word.height / 2.0,
            cx.rgba(ink, 1.0),
        );
    }
    1.0 - alpha
}

/// "Allowed" or "Denied" (or the button's own words), in green or red, with a check or a cross.
fn draw_answered(cx: &Cx, answered: &Answered, x: f64, y: f64) {
    let rgb = match (answered.allowed, cx.glass) {
        (true, false) => GREEN,
        (false, false) => RED,
        // Lifted for the lighter grey (#64dc82, #ff968d).
        (true, true) => [
            0x64 as f64 / 255.0,
            0xdc as f64 / 255.0,
            0x82 as f64 / 255.0,
        ],
        (false, true) => [1.0, 0x96 as f64 / 255.0, 0x8d as f64 / 255.0],
    };
    let Some(word) = cx.line(&answered.word, Style::PeekAnswered) else {
        return;
    };
    let icon = cx.px(ANSWERED_ICON);
    let middle = y + word.height / 2.0;
    cx.icons.draw_colored(
        cx.context,
        if answered.allowed {
            "isle-check-symbolic"
        } else {
            "isle-close-symbolic"
        },
        x,
        middle - icon / 2.0,
        icon,
        cx.alpha,
        rgb,
    );
    let _ = word.draw(
        cx.context,
        x + icon + cx.px(ANSWERED_SPACING),
        y,
        cx.rgba(rgb, 1.0),
    );
}

/// How far across the words are `since` a denial, in CSS pixels.
fn shake_at(since: Duration) -> f64 {
    let mut ms = since.as_millis() as u64;
    let mut from = 0.0;
    for (to, length, curve) in SHAKE {
        if ms < length {
            let t = ms as f64 / length as f64;
            return from + (to - from) * curve.at(t);
        }
        ms -= length;
        from = to;
    }
    0.0
}

/// Whether what it shows moves on its own just now (the words shaking).
pub fn moving(alert: &Alert) -> bool {
    let total: u64 = SHAKE.iter().map(|&(_, ms, _)| ms).sum();
    alert
        .decision
        .as_ref()
        .and_then(|d| d.answered.as_ref())
        .is_some_and(|a| !a.allowed && a.at.elapsed() < Duration::from_millis(total))
        || (alert.decision.is_some() && bot_playing())
}

impl App {
    /// Button `index` of the alert on show was pressed: too soon after it showed, nothing; one that answers says so
    /// a moment, then the alert goes; any other does its work and the alert goes at once.
    pub(super) fn decide(&mut self, index: usize) {
        let Some(shown) = self.island.alerts.shown.as_mut() else {
            return;
        };
        let (action, answer, done) = match shown.decision.as_deref_mut() {
            Some(decision) => {
                let fresh = decision
                    .shown_at
                    .is_some_and(|at| at.elapsed() < ARMED_AFTER);
                if decision.answered.is_some() || fresh {
                    return;
                }
                let Some(button) = decision.buttons.get(index) else {
                    return;
                };
                (button.action.clone(), button.answer, button.done)
            }
            None => match &shown.action {
                Some((_, action)) if index == 0 => (action.clone(), None, None),
                _ => return,
            },
        };
        if let (Some(allowed), Some(decision)) = (answer, shown.decision.as_deref_mut()) {
            answer_bot(allowed, self.island.animations);
            decision.answered = Some(Answered {
                allowed,
                word: done
                    .unwrap_or(if allowed { "Allowed" } else { "Denied" })
                    .to_owned(),
                at: Instant::now(),
            });
        }
        let key = (shown.key, shown.id.clone());
        self.act(action);
        // Its work may have put it away already (a page it opened).
        let still = self
            .island
            .alerts
            .shown
            .as_ref()
            .is_some_and(|a| (a.key, &a.id) == (key.0, &key.1));
        if !still {
            return;
        }
        if answer.is_some() {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(
                    Some(self.island.hwnd),
                    ALERT_TIMER,
                );
                windows::Win32::UI::WindowsAndMessaging::SetTimer(
                    Some(self.island.hwnd),
                    ANSWERED_TIMER,
                    ANSWERED_MS,
                    None,
                );
            }
            if !self.island.moving() {
                let _ = self.island.draw(&self.graphics);
            }
        } else if self.island.state == State::Alert {
            self.alert_done();
        }
    }

    /// An answer has shown long enough: its alert goes, the next comes.
    pub(super) fn answered_done(&mut self) {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(
                Some(self.island.hwnd),
                ANSWERED_TIMER,
            );
        }
        let answered = self
            .island
            .alerts
            .shown
            .as_ref()
            .and_then(|a| a.decision.as_ref())
            .is_some_and(|d| d.answered.is_some());
        if answered && self.island.state == State::Alert {
            self.alert_done();
        }
        rest_bot();
    }
}

/// The title of a plain alert that may take more lines (`titleLines`): fitted to TITLE_WRAP_WIDTH.
pub fn plain_title(cx: &Cx, alert: &Alert) -> (Option<Text>, usize) {
    title(cx, alert, cx.px(TITLE_WRAP_WIDTH))
}

/// Whether `alert`'s light breathes or pulses, and its colours: what the island draws under it.
pub fn light(alert: &Alert, glass: bool) -> Option<([[f64; 3]; 3], bool, Option<Instant>)> {
    let decision = alert.decision.as_deref()?;
    let glow = decision.glow?;
    Some((glow.colors(glass), decision.waits, decision.shown_at))
}
