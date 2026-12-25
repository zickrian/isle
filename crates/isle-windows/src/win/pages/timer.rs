// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::time::Duration;

use isle_core::pomodoro::{Phase, PomodoroConfig, PomodoroView};

use super::{Action, Cx, HOVER, Rect, mix};
use crate::timer::{self, Auto, Length};
use crate::win::field::{Field, FieldLook};
use crate::win::paint;
use crate::win::text::Style;

/// The ring (RING_SIZE), its line and its track.
const RING: f64 = 104.0;
const RING_LINE: f64 = 5.0;
const RING_TRACK: f64 = 0.14;
/// Beside the ring, 22 px from it (`.isle-timer-front`): the round and its dots, a line on it, then Reset, Start and
/// More; 4 px between them, 12 more under the line (`.isle-timer-note`).
const FRONT_INSET: f64 = 22.0;
const FRONT_SPACING: f64 = 4.0;
const NOTE_BELOW: f64 = 12.0;
/// The round's dots (`.isle-timer-dot`): 7 px, 5 apart, 10 after the round's words; the one under way a ring 2 px
/// wide.
const DOT: f64 = 7.0;
const DOTS_SPACING: f64 = 5.0;
const ROUND_SPACING: f64 = 10.0;
const DOT_LINE: f64 = 2.0;
const DOT_TO_COME: f64 = 0.24;
/// Reset, Start and More, each as wide, 8 px apart (`.isle-timer-controls`).
const CONTROLS_SPACING: f64 = 8.0;
/// One of them (`.isle-start-pill`): 8 px above and below; its 13 px icon 7 px from its word.
const START_PADDING: f64 = 8.0;
const START_ICON: f64 = 13.0;
const START_SPACING: f64 = 7.0;
/// Start under the pointer: on black #ffb340 (#5ddc7c on a break); on glass #e6e6e6 (#84e59c).
const GO_HOVER: [[f64; 3]; 4] = [
    [1.0, 0xb3 as f64 / 255.0, 0x40 as f64 / 255.0],
    [
        0x5d as f64 / 255.0,
        0xdc as f64 / 255.0,
        0x7c as f64 / 255.0,
    ],
    [0.902, 0.902, 0.902],
    [
        0x84 as f64 / 255.0,
        0xe5 as f64 / 255.0,
        0x9c as f64 / 255.0,
    ],
];
/// A control that can't act is this faint, on black and on glass (DISABLED_OPACITY in widgets.js).
const DISABLED: [f64; 2] = [90.0 / 255.0, 105.0 / 255.0];
/// "More" has a row more than the page's height holds: the page is this much taller while it is open (MORE_EXTRA).
pub const MORE_EXTRA: f64 = 16.0;
/// "More" (`.isle-timer-more-side`): 6 px between its bar, its presets and its rows; a small pill (Back, Done, a
/// preset) 4 px above and below its words and 14 at their sides (`.isle-timer-small`); its two columns 8 px apart.
const MORE_SPACING: f64 = 6.0;
const SMALL_PADDING: (f64, f64) = (4.0, 14.0);
const COLUMNS_SPACING: f64 = 8.0;
/// The presets, and Custom after them.
const PILLS: usize = timer::PRESETS.len() + 1;
/// The front turning into "More" and back.
const TURN: Duration = Duration::from_millis(180);
const TURN_SPOT: crate::motion::Spot = (-104, -104, 0, 0);
/// A stepper (`.isle-stepper`): 3 px above and below, 12 at its left, 4 at its right, 8 between its parts; its
/// value three digits wide and 10 px in at both sides (FIELD_INSET).
const STEPPER_PADDING: (f64, f64, f64) = (3.0, 12.0, 4.0);
const STEPPER_SPACING: f64 = 8.0;
const STEPPER_BUTTON_ICON: f64 = 12.0;
const STEPPER_BUTTON_PADDING: f64 = 6.0;
/// A length's value: three digits of its 15 px (2.4 em) and its insets, whole.
const STEPPER_VALUE: f64 = 2.4 * 15.0 + 2.0 * crate::calendar::FIELD_INSET;
/// A switch (what starts on its own): 30 by 18 with a 14 px knob, 8 px from the row's end.
const SWITCH: (f64, f64) = (30.0, 18.0);
const SWITCH_KNOB: f64 = 14.0;
const SWITCH_END: f64 = 8.0;
/// What a click on the page asks of the timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Start, Pause or Resume.
    Toggle,
    /// Start, only if it isn't running (an alert's button).
    Begin,
    Reset,
    /// One shorter (-1) or longer (+1).
    Step(Length, i32),
    /// A length's number: a field, typed in once pressed (see field.rs).
    Field(Length),
    /// The presets, every length and what starts on its own over the whole page, or back to the ring.
    More(bool),
    /// A preset's work and break, by its place in `timer::PRESETS`.
    Preset(usize),
    /// Whether breaks, or focus sessions, start on their own.
    Auto(Auto, bool),
}

/// The ring's colour: amber while focusing (or before) on black and white on glass, where what is behind has
/// colours of its own; green on a break, lighter on glass.
pub fn color(phase: Phase, glass: bool) -> [f64; 3] {
    match (phase, glass) {
        (Phase::Idle | Phase::Focus, false) => crate::look::ORANGE,
        (Phase::Idle | Phase::Focus, true) => [1.0, 1.0, 1.0],
        (Phase::ShortBreak | Phase::LongBreak, glass) => super::call::green(glass),
    }
}

pub struct TimerPage {
    pub view: Option<PomodoroView>,
    pub config: PomodoroConfig,
    /// The presets, every length and the switches on show (after "More") over the whole page.
    pub more: bool,
    /// The lengths' numbers, by `Length::index`.
    fields: [Field; 4],
}

impl Default for TimerPage {
    fn default() -> Self {
        Self {
            view: None,
            config: PomodoroConfig::default(),
            more: false,
            // Three digits, as the longest length has.
            fields: std::array::from_fn(|_| Field::new("", 3)),
        }
    }
}

impl TimerPage {
    /// Its time moves while the timer runs.
    pub fn ticks(&self) -> bool {
        self.view.as_ref().is_some_and(|v| v.running)
    }

    /// The timer as it is now; the fields show its lengths, but one being typed in.
    pub fn set(&mut self, view: PomodoroView, config: PomodoroConfig) {
        self.view = Some(view);
        self.config = config;
        self.show_lengths();
    }

    /// Every field not typed in shows its length as the timer has it.
    pub fn show_lengths(&mut self) {
        for length in Length::ALL {
            let field = &mut self.fields[length.index()];
            if !field.focused() {
                field.edit.set_text(&length.of(&self.config).to_string());
            }
        }
    }

    /// The field `which` shows its length as the timer has it, typed in or not (typing in it is over).
    pub fn put_back(&mut self, which: u8) {
        if let Some(length) = Length::ALL.get(usize::from(which)) {
            self.fields[length.index()]
                .edit
                .set_text(&length.of(&self.config).to_string());
        }
    }

    /// Whether a session holds `length` still (from Start until Reset).
    fn locked(&self, length: Length) -> bool {
        length.held_in_session() && self.view.as_ref().is_some_and(|v| v.phase != Phase::Idle)
    }

    /// The length the field `which` sets, while that field is on the page and can be typed in.
    pub fn length_of(&self, which: u8) -> Option<Length> {
        let length = *Length::ALL.get(usize::from(which))?;
        (self.more && !self.locked(length)).then_some(length)
    }

    /// The field `which`, while it can be typed in.
    pub fn field_mut(&mut self, which: u8) -> Option<&mut Field> {
        let length = self.length_of(which)?;
        Some(&mut self.fields[length.index()])
    }

    /// What is typed in `length`'s field.
    pub fn typed(&self, length: Length) -> &str {
        self.fields[length.index()].edit.text()
    }

    /// How much taller the open island is for the page (CSS px): "More" is a row taller.
    pub fn growth(&self) -> f64 {
        if self.more { MORE_EXTRA } else { 0.0 }
    }

    pub fn draw(&self, cx: &Cx, area: Rect, now_ms: i64, at: crate::clock::Moment, twelve: bool) {
        // One side fades into the other; only the one turned to can be pressed.
        let turned = cx.light(TURN_SPOT, self.more, TURN, crate::motion::Curve::InOutQuad);
        if turned < 1.0 {
            let front = Cx {
                alpha: cx.alpha * (1.0 - turned),
                live: cx.live && !self.more,
                ..*cx
            };
            self.draw_front(&front, area, now_ms, at, twelve);
        }
        if turned > 0.0 {
            let more = Cx {
                alpha: cx.alpha * turned,
                live: cx.live && self.more,
                ..*cx
            };
            self.draw_more(&more, area);
        }
    }

    /// The ring with the time and the phase; beside it the round, a line on it, and Reset, Start and More.
    fn draw_front(&self, cx: &Cx, area: Rect, now_ms: i64, at: crate::clock::Moment, twelve: bool) {
        let view = self
            .view
            .clone()
            .unwrap_or_else(|| timer::idle_view(&self.config));
        let idle = view.phase == Phase::Idle;
        let remaining = timer::remaining(&view, now_ms);
        let (_, middle) = area.middle();
        // The ring, a plain arc (the hand is the closed island's), its time and phase inside.
        let side = cx.px(RING);
        let line = cx.px(RING_LINE);
        let rgb = color(view.phase, cx.glass);
        let progress = if idle || view.duration_ms <= 0 {
            1.0
        } else {
            remaining as f64 / view.duration_ms as f64
        };
        let (rx, ry) = (area.x + side / 2.0, middle);
        let _ = paint::ring(
            cx.context,
            rx,
            ry,
            side / 2.0 - line / 2.0,
            line,
            progress,
            cx.rgba(rgb, 1.0),
            cx.rgba(rgb, RING_TRACK),
        );
        let time = cx.line(&timer::clock(remaining), Style::TimerTime);
        let phase = cx.line(timer::phase_name(view.phase), Style::TimerPhase);
        if let (Some(time), Some(phase)) = (time, phase) {
            let top = ry - (time.height + phase.height) / 2.0;
            let _ = time.draw(cx.context, rx - time.width / 2.0, top, cx.white(1.0));
            let _ = phase.draw(
                cx.context,
                rx - phase.width / 2.0,
                top + time.height,
                cx.white(if cx.glass { 0.7 } else { 0.55 }),
            );
        }

        let left = area.x + side + cx.px(FRONT_INSET);
        let width = area.right() - left;
        let round = timer::round_of(&view);
        let ends = view.running.then(|| timer::ends_at(at, remaining, twelve));
        let note = timer::round_note(&view, &self.config, ends.as_deref());
        let word = if view.running {
            "Pause"
        } else if idle {
            "Start"
        } else {
            "Resume"
        };
        let (Some(title), Some(note), Some(label)) = (
            cx.line(
                &format!("Round {} of {}", round.now, round.total),
                Style::TrackTitle,
            ),
            cx.fitted(&note, Style::Hint, width),
            cx.line(word, Style::StartLabel),
        ) else {
            return;
        };
        let pill_height = cx.px(2.0 * START_PADDING) + label.height.max(cx.px(START_ICON));
        let spacing = cx.px(FRONT_SPACING);
        let total =
            title.height + spacing + note.height + cx.px(NOTE_BELOW) + spacing + pill_height;
        let mut y = (middle - total / 2.0).round();
        let _ = title.draw(cx.context, left, y, cx.white(1.0));
        // A dot a session: lit for one finished, a ring for the one under way, grey for those to come.
        let dot = cx.px(DOT);
        let mut x = left + title.width + cx.px(ROUND_SPACING);
        let cy = y + title.height / 2.0;
        for index in 0..round.total {
            if x + dot > area.right() {
                break;
            }
            let at = Rect::new(x, cy - dot / 2.0, dot, dot);
            if index < round.done {
                cx.pill(at, dot / 2.0, cx.rgba(rgb, 1.0));
            } else if round.working && index == round.done {
                let line = cx.px(DOT_LINE);
                let _ = paint::ring(
                    cx.context,
                    x + dot / 2.0,
                    cy,
                    (dot - line) / 2.0,
                    line,
                    1.0,
                    cx.rgba(rgb, 1.0),
                    cx.rgba(rgb, 0.0),
                );
            } else {
                cx.pill(at, dot / 2.0, cx.white(DOT_TO_COME));
            }
            x += dot + cx.px(DOTS_SPACING);
        }
        y += title.height + spacing;
        let _ = note.draw(
            cx.context,
            left,
            y,
            cx.white(if cx.glass { 0.7 } else { 0.55 }),
        );
        y += note.height + cx.px(NOTE_BELOW) + spacing;

        // Reset (dimmed before a session, so nothing moves as one starts), Start in the ring's colour, More.
        let gap = cx.px(CONTROLS_SPACING);
        let each = ((width - 2.0 * gap) / 3.0).floor();
        let pill = |index: f64| Rect::new(left + index * (each + gap), y, each, pill_height);
        let reset = pill(0.0);
        self.draw_grey(cx, reset, !idle);
        if let Some(word) = cx.line("Reset", Style::StartLabel) {
            let opacity = if idle {
                DISABLED[usize::from(cx.glass)]
            } else {
                1.0
            };
            control(cx, reset, Some("isle-reset"), &word, [1.0; 3], opacity);
        }
        if !idle {
            cx.target(reset, Action::Timer(Ask::Reset));
        }
        let go = pill(1.0);
        let on_break = matches!(view.phase, Phase::ShortBreak | Phase::LongBreak);
        let lit = GO_HOVER[2 * usize::from(cx.glass) + usize::from(on_break)];
        let fill = cx.hover_fill(go, |hover| cx.rgba(if hover { lit } else { rgb }, 1.0));
        cx.pill(go, go.h / 2.0, fill);
        let sign = if view.running {
            "isle-pause-symbolic"
        } else {
            "isle-play-symbolic"
        };
        control(cx, go, Some(sign), &label, [0.0; 3], 1.0);
        cx.target(go, Action::Timer(Ask::Toggle));
        let more = pill(2.0);
        self.draw_grey(cx, more, true);
        if let Some(word) = cx.line("More", Style::StartLabel) {
            control(cx, more, None, &word, [1.0; 3], 1.0);
        }
        cx.target(more, Action::Timer(Ask::More(true)));
    }

    /// A grey pill's fill (`.isle-start-pill`, `.isle-pill-small`), lighter under the pointer while `lit`.
    fn draw_grey(&self, cx: &Cx, pill: Rect, lit: bool) {
        let fill = cx.hover_fill(pill, |hover| match (cx.glass, hover && lit) {
            (true, false) => cx.white(0.14),
            (true, true) => cx.white(0.2),
            (false, false) => cx.rgba([0.173, 0.173, 0.18], 1.0),
            (false, true) => cx.rgba([0.227, 0.227, 0.235], 1.0),
        });
        cx.pill(pill, pill.h / 2.0, fill);
    }

    /// A stepper's or a switch's height.
    fn row_height(&self, cx: &Cx) -> f64 {
        cx.px(STEPPER_BUTTON_ICON + 2.0 * STEPPER_BUTTON_PADDING) + 2.0 * cx.px(STEPPER_PADDING.0)
    }

    /// The word of a small pill (`.isle-timer-small`): Back, Done, a preset; black as far as the white ground of the
    /// pair picked is under it (`lit` 0 to 1; as readable while not `enabled`: the pair a running session holds),
    /// else faint and still while not `enabled`.
    fn draw_small(&self, cx: &Cx, rect: Rect, word: &str, lit: f64, enabled: bool, ask: Ask) {
        let Some(word) = cx.line(word, Style::PillSmall) else {
            return;
        };
        let rest = if enabled {
            1.0
        } else {
            DISABLED[usize::from(cx.glass)]
        };
        let ink = mix(cx.white(rest), cx.rgba([0.0; 3], 1.0), lit);
        cx.button_word(rect, &word, ink);
        if enabled {
            cx.target(rect, Action::Timer(ask));
        }
    }

    /// A row's pill (`.isle-stepper`).
    fn draw_row(&self, cx: &Cx, row: Rect, lit: f64) {
        let fill = if cx.glass {
            cx.white(0.08 + 0.05 * lit)
        } else {
            let grey = 0.11 + (0.173 - 0.11) * lit;
            cx.rgba([grey, grey, grey + 0.008], 1.0)
        };
        cx.pill(row, row.h / 2.0, fill);
    }

    /// A row's name at its left.
    fn draw_name(&self, cx: &Cx, row: Rect, name: &str) {
        if let Some(name) = cx.line(name, Style::StepperName) {
            let _ = name.draw(
                cx.context,
                row.x + cx.px(STEPPER_PADDING.1),
                row.y + (row.h - name.height) / 2.0,
                cx.white(if cx.glass { 0.7 } else { 0.55 }),
            );
        }
    }

    /// "Work  25  −  +": a length to type, and buttons one down or up, at the row's end (`_buildStepper`); grey
    /// and still while a session holds it.
    fn draw_stepper(&self, cx: &Cx, row: Rect, length: Length) {
        self.draw_row(cx, row, 0.0);
        self.draw_name(cx, row, length.name());
        let locked = self.locked(length);
        let button = cx.px(STEPPER_BUTTON_ICON + 2.0 * STEPPER_BUTTON_PADDING);
        let gap = cx.px(STEPPER_SPACING);
        let mut at = row.right()
            - cx.px(STEPPER_PADDING.2)
            - 2.0 * button
            - 2.0 * gap
            - cx.px(STEPPER_VALUE);
        let value = Rect::new(
            at,
            row.y + cx.px(STEPPER_PADDING.0),
            cx.px(STEPPER_VALUE),
            button,
        );
        let look = FieldLook::stepper(cx.glass, Style::StepperValue);
        let field = &self.fields[length.index()];
        if locked {
            // As the field puts it, in grey: nothing to press.
            if let Some(words) = cx.line(field.edit.text(), Style::StepperValue) {
                let _ = words.draw(
                    cx.context,
                    Field::end_x(cx, value, &look, words.width),
                    value.y + (value.h - words.height) / 2.0,
                    cx.white(if cx.glass { 0.72 } else { 0.6 }),
                );
            }
        } else {
            field.draw(cx, value, &look);
            cx.target(value, Action::Timer(Ask::Field(length)));
        }
        at += value.w + gap;
        let (least, most) = length.limits();
        let now = length.of(&self.config);
        for (icon, by, room) in [
            ("isle-minus-symbolic", -1, now > least),
            ("isle-plus-symbolic", 1, now < most),
        ] {
            let rect = Rect::new(at, row.y + cx.px(STEPPER_PADDING.0), button, button);
            cx.flat_button(
                rect,
                icon,
                STEPPER_BUTTON_ICON,
                0.8,
                !locked && room,
                Action::Timer(Ask::Step(length, by)),
            );
            at += button + gap;
        }
    }

    /// "Auto-start breaks  ⬤": a switch, its whole row pressed to flip it.
    fn draw_switch(&self, cx: &Cx, row: Rect, auto: Auto) {
        let on = auto.of(&self.config);
        self.draw_row(cx, row, cx.hover(row, HOVER));
        self.draw_name(cx, row, auto.name());
        let (width, height) = (cx.px(SWITCH.0), cx.px(SWITCH.1));
        let track = Rect::new(
            row.right() - cx.px(SWITCH_END) - width,
            row.y + (row.h - height) / 2.0,
            width,
            height,
        );
        // Its knob slides as its track turns green.
        let slid = cx.turned(track, on);
        let off = cx.white(if cx.glass { 0.22 } else { 0.16 });
        cx.pill(
            track,
            track.h / 2.0,
            mix(off, cx.rgba(crate::look::GREEN, 1.0), slid),
        );
        let knob = cx.px(SWITCH_KNOB);
        let inset = (track.h - knob) / 2.0;
        let travel = track.w - knob - 2.0 * inset;
        cx.pill(
            Rect::new(track.x + inset + travel * slid, track.y + inset, knob, knob),
            knob / 2.0,
            cx.white(0.55 + 0.45 * slid),
        );
        cx.target(row, Action::Timer(Ask::Auto(auto, !on)));
    }

    /// Back, "More" and Done; the presets, one tap each; then every length and what starts on its own, in two
    /// columns. Over the whole page: the ring is put away meanwhile.
    fn draw_more(&self, cx: &Cx, area: Rect) {
        let Some(title) = cx.line("More", Style::StartLabel) else {
            return;
        };
        let small = cx
            .line("Back", Style::PillSmall)
            .map_or(0.0, |word| word.height)
            + cx.px(2.0 * SMALL_PADDING.0);
        let spacing = cx.px(MORE_SPACING);
        let row = self.row_height(cx);
        let total = 2.0 * small + 3.0 * row + 4.0 * spacing;
        let mut y = (area.y + (area.h - total) / 2.0).round();

        let end = |word: &str| {
            cx.line(word, Style::PillSmall)
                .map_or(0.0, |word| word.width)
                + cx.px(2.0 * SMALL_PADDING.1)
        };
        let back = Rect::new(area.x, y, end("Back"), small);
        let done = end("Done");
        let done = Rect::new(area.right() - done, y, done, small);
        for (pill, word) in [(back, "Back"), (done, "Done")] {
            self.draw_grey(cx, pill, true);
            self.draw_small(cx, pill, word, 0.0, true, Ask::More(false));
        }
        let _ = title.draw(
            cx.context,
            area.x + (area.w - title.width) / 2.0,
            y + (small - title.height) / 2.0,
            cx.white(1.0),
        );
        y += small + spacing;

        // The presets and Custom, as wide as each other; under the pair the timer holds a white ground, which slides
        // to the next one picked.
        let locked = self.locked(Length::Work);
        let picked = timer::preset_of(&self.config).unwrap_or(PILLS - 1);
        let each = (area.w - (PILLS - 1) as f64 * spacing) / PILLS as f64;
        let pills: [Rect; PILLS] = std::array::from_fn(|index| {
            let x = (area.x + index as f64 * (each + spacing)).round();
            Rect::new(x, y, each.floor(), small)
        });
        for (index, &pill) in pills.iter().enumerate() {
            self.draw_grey(cx, pill, !locked && index != picked);
        }
        let ground = cx.ground((-2, 0, 0, 0), Some((picked, pills[picked])));
        if let Some((cx, ground)) = &ground {
            cx.pill(*ground, ground.h / 2.0, cx.white(1.0));
        }
        for (index, &pill) in pills.iter().enumerate() {
            let lit = ground.map_or(0.0, |(_, ground)| pill.covered(ground));
            match timer::PRESETS.get(index) {
                Some(&(work, rest)) => {
                    let word = format!("{work} / {rest}");
                    self.draw_small(cx, pill, &word, lit, !locked, Ask::Preset(index));
                }
                // Custom: any other pair, typed or stepped below; pressed, it hands the keys to Work's field.
                None => {
                    let ask = Ask::Field(Length::Work);
                    self.draw_small(cx, pill, "Custom", lit, !locked, ask);
                }
            }
        }
        y += small + spacing;

        // Row by row, left then right: Work and Break, Long break and Sessions, the two switches.
        let gap = cx.px(COLUMNS_SPACING);
        let width = ((area.w - gap) / 2.0).floor();
        let at = |column: usize, line: usize| {
            Rect::new(
                area.x + column as f64 * (width + gap),
                y + line as f64 * (row + spacing),
                width,
                row,
            )
        };
        self.draw_stepper(cx, at(0, 0), Length::Work);
        self.draw_stepper(cx, at(1, 0), Length::Break);
        self.draw_stepper(cx, at(0, 1), Length::LongBreak);
        self.draw_stepper(cx, at(1, 1), Length::Sessions);
        self.draw_switch(cx, at(0, 2), Auto::Breaks);
        self.draw_switch(cx, at(1, 2), Auto::Focus);
    }
}

/// A button's sign, if it has one, then its word, centred in `pill`; in `ink`, at `opacity`.
fn control(
    cx: &Cx,
    pill: Rect,
    sign: Option<&'static str>,
    word: &paint::Text,
    ink: [f64; 3],
    opacity: f64,
) {
    let icon = cx.px(START_ICON);
    let lead = sign.map_or(0.0, |_| icon + cx.px(START_SPACING));
    let (_, cy) = pill.middle();
    let x = pill.x + (pill.w - lead - word.width) / 2.0;
    cx.pressed(pill, lead + word.width, || {
        if let Some(sign) = sign {
            cx.sign(pill, sign, (x + icon / 2.0, cy), |sign, shown| {
                let opacity = opacity * shown * cx.alpha;
                let top = cy - icon / 2.0;
                cx.icons
                    .draw_colored(cx.context, sign, x, top, icon, opacity, ink);
            });
        }
        let _ = word.draw(
            cx.context,
            x + lead,
            cy - word.height / 2.0,
            cx.rgba(ink, opacity),
        );
    });
}
