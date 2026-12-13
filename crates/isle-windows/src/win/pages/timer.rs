// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Timer page (gnome-extension/src/pages/timer.js): a ring with the time left and the phase inside it, the
//! lengths of work and break as steppers, and Reset and Start (Pause, Resume) at the right.
//!
//! Everything else the timer can be set to is on the page too, a press on "More" away (GNOME keeps it in its
//! Settings; on Windows the page that counts is where its lengths are set): the long break, how many sessions come
//! before it, and whether breaks and focus sessions start on their own. Each number is a field: pressed, it is
//! typed in (digits, Enter or a press elsewhere keeps it within its limits, Esc puts it back).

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
/// Reset and Start sit at the right, 8 px apart (`.isle-timer-controls`).
const CONTROLS_SPACING: f64 = 8.0;
/// Reset: a 14 px icon, 10 px round it (`.isle-timer-controls .isle-button-round`).
const RESET_ICON: f64 = 14.0;
const RESET_PADDING: f64 = 10.0;
/// Start: 8 px above and below, 18 at the sides; its 13 px icon 7 px from its word (`.isle-start-pill`).
const START_PADDING: (f64, f64) = (8.0, 18.0);
const START_ICON: f64 = 13.0;
const START_SPACING: f64 = 7.0;
/// A stepper (`.isle-stepper`): 3 px above and below, 12 at its left, 6 at its right, 8 between its parts; its
/// name 40 px wide, its value three digits wide and 10 px in at both sides (FIELD_INSET), its − and + a 12 px icon
/// with 6 px round it; the two 8 px apart (`.isle-steppers`).
const STEPPER_PADDING: (f64, f64, f64) = (3.0, 12.0, 6.0);
const STEPPER_SPACING: f64 = 8.0;
const STEPPER_NAME: f64 = 40.0;
const STEPPER_BUTTON_ICON: f64 = 12.0;
const STEPPER_BUTTON_PADDING: f64 = 6.0;
const STEPPERS_SPACING: f64 = 8.0;
/// A length's value: three digits of its 15 px (2.4 em) and its insets, whole.
const STEPPER_VALUE: f64 = 2.4 * 15.0 + 2.0 * crate::calendar::FIELD_INSET;
/// With every length on show, a name has room for the longest ("Long break"); the two columns are 8 px apart, and
/// Done is Reset's round button with a tick.
const WIDE_NAME: f64 = 68.0;
const DONE_ICON: f64 = 14.0;
/// The header gear's icon (GEAR_ICON in widgets.js), which Done hangs under.
const GEAR_ICON: f64 = 15.0;
/// A switch (what starts on its own): 30 by 18 with a 14 px knob, 8 px from the row's end.
const SWITCH: (f64, f64) = (30.0, 18.0);
const SWITCH_KNOB: f64 = 14.0;
const SWITCH_END: f64 = 8.0;
/// "More": a 10 px chevron, 10 px from the row's end.
const MORE_ICON: f64 = 10.0;
const MORE_END: f64 = 10.0;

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
    /// Every length and what starts on its own in the steppers' and Start's place, or back to them.
    More(bool),
    /// Whether breaks, or focus sessions, start on their own.
    Auto(Auto, bool),
}

/// The ring's colour: white while focusing (or before), green on a break (compact.js's `timerColor`).
pub fn color(phase: Phase) -> [f64; 3] {
    match phase {
        Phase::Idle | Phase::Focus => [1.0, 1.0, 1.0],
        Phase::ShortBreak | Phase::LongBreak => crate::look::GREEN,
    }
}

pub struct TimerPage {
    pub view: Option<PomodoroView>,
    pub config: PomodoroConfig,
    /// Every length on show (after "More") in place of the two steppers and Start.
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
        let shown = self.more || matches!(length, Length::Work | Length::Break);
        (shown && !self.locked(length)).then_some(length)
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

    pub fn draw(&self, cx: &Cx, area: Rect, now_ms: i64) {
        let view = self
            .view
            .clone()
            .unwrap_or_else(|| timer::idle_view(&self.config));
        let idle = view.phase == Phase::Idle;
        let remaining = timer::remaining(&view, now_ms);
        let (_, middle) = area.middle();
        // The ring, its time and phase inside.
        let ring = (RING * 1.0 / 2.0).round() * 2.0;
        let side = cx.px(ring);
        let line = cx.px(RING_LINE);
        let rgb = color(view.phase);
        let progress = if idle || view.duration_ms <= 0 {
            0.0
        } else {
            1.0 - remaining as f64 / view.duration_ms as f64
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

        let start_word = cx.line("Start", Style::StartLabel);
        let pill_width =
            |label: f64| cx.px(2.0 * START_PADDING.1 + START_ICON + START_SPACING) + label;
        let start_width = pill_width(start_word.map(|w| w.width).unwrap_or(0.0));
        let left = area.x + side;
        if self.more {
            self.draw_more(cx, area, left);
            return;
        }

        // Start (Pause, Resume) at the right end, Reset before it once a session has begun.
        let word = if view.running {
            "Pause"
        } else if idle {
            "Start"
        } else {
            "Resume"
        };
        let Some(label) = cx.line(word, Style::StartLabel) else {
            return;
        };
        let pill_height = cx.px(2.0 * START_PADDING.0) + label.height.max(cx.px(START_ICON));
        let pill = Rect::new(
            area.right() - pill_width(label.width),
            middle - pill_height / 2.0,
            pill_width(label.width),
            pill_height,
        );
        let fill = cx.hover_fill(pill, |hover| match (cx.glass, hover) {
            (true, false) => cx.white(0.14),
            (true, true) => cx.white(0.2),
            (false, false) => cx.rgba([0.173, 0.173, 0.18], 1.0),
            (false, true) => cx.rgba([0.227, 0.227, 0.235], 1.0),
        });
        cx.pill(pill, pill.h / 2.0, fill);
        let icon = cx.px(START_ICON);
        let content = icon + cx.px(START_SPACING) + label.width;
        let x = pill.x + (pill.w - content) / 2.0;
        cx.icon(
            if view.running {
                "isle-pause-symbolic"
            } else {
                "isle-play-symbolic"
            },
            x,
            middle - icon / 2.0,
            icon,
            1.0,
        );
        let _ = label.draw(
            cx.context,
            x + icon + cx.px(START_SPACING),
            middle - label.height / 2.0,
            cx.white(1.0),
        );
        cx.target(pill, Action::Timer(Ask::Toggle));
        if !idle {
            let size = cx.px(RESET_ICON + 2.0 * RESET_PADDING);
            let reset = Rect::new(
                pill.x - cx.px(CONTROLS_SPACING) - size,
                middle - size / 2.0,
                size,
                size,
            );
            cx.round_button(reset, "isle-reset", RESET_ICON, Action::Timer(Ask::Reset));
        }

        // The steppers and "More" under them, midway between the ring and Start as it is before a session
        // (`_centreSteppers`): nothing moves as Reset and Pause take the room at the right.
        let right = area.right() - start_width;
        let (row_width, row_height) = self.row_size(cx, STEPPER_NAME);
        let total = 3.0 * row_height + 2.0 * cx.px(STEPPERS_SPACING);
        let x = ((left + right) / 2.0 - row_width / 2.0).round();
        let mut y = (middle - total / 2.0).round();
        for length in [Length::Work, Length::Break] {
            let row = Rect::new(x, y, row_width, row_height);
            self.draw_stepper(cx, row, length, STEPPER_NAME);
            y += row_height + cx.px(STEPPERS_SPACING);
        }
        self.draw_more_row(cx, Rect::new(x, y, row_width, row_height));
    }

    /// A stepper's width with `name` px for its name, and its height.
    fn row_size(&self, cx: &Cx, name: f64) -> (f64, f64) {
        let button = cx.px(STEPPER_BUTTON_ICON + 2.0 * STEPPER_BUTTON_PADDING);
        let width = cx.px(STEPPER_PADDING.1 + name + STEPPER_PADDING.2)
            + cx.px(STEPPER_VALUE)
            + 2.0 * button
            + 3.0 * cx.px(STEPPER_SPACING);
        (width.round(), button + 2.0 * cx.px(STEPPER_PADDING.0))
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

    /// "Work  25  −  +": a length to type, and buttons one down or up (`_buildStepper`); grey and still while a
    /// session holds it.
    fn draw_stepper(&self, cx: &Cx, row: Rect, length: Length, name: f64) {
        self.draw_row(cx, row, 0.0);
        self.draw_name(cx, row, length.name());
        let locked = self.locked(length);
        let button = cx.px(STEPPER_BUTTON_ICON + 2.0 * STEPPER_BUTTON_PADDING);
        let mut at = row.x + cx.px(STEPPER_PADDING.1 + name + STEPPER_SPACING);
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
        at += value.w + cx.px(STEPPER_SPACING);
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
            at += button + cx.px(STEPPER_SPACING);
        }
    }

    /// "More ›" under the two steppers: the rest of what the timer can be set to.
    fn draw_more_row(&self, cx: &Cx, row: Rect) {
        self.draw_row(cx, row, cx.hover(row, HOVER));
        self.draw_name(cx, row, "More");
        let icon = cx.px(MORE_ICON);
        cx.icon(
            "isle-chevron-right-symbolic",
            row.right() - cx.px(MORE_END) - icon,
            row.y + (row.h - icon) / 2.0,
            icon,
            if cx.hovered(row) { 1.0 } else { 0.7 },
        );
        cx.target(row, Action::Timer(Ask::More(true)));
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
        let spot = (
            track.x.round() as i64,
            track.y.round() as i64,
            track.w.round() as i64,
            -1,
        );
        let slid = cx.light(spot, on, HOVER, crate::motion::Curve::InOutQuad);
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

    /// Every length and what starts on its own, in two columns between the ring and Done.
    fn draw_more(&self, cx: &Cx, area: Rect, left: f64) {
        let (_, middle) = area.middle();
        let size = cx.px(DONE_ICON + 2.0 * RESET_PADDING);
        // Under the header's gear, as the other pages' last button hangs (`underGear`).
        let hang = (size - cx.px(GEAR_ICON)) / 2.0;
        let done = Rect::new(area.right() - size + hang, middle - size / 2.0, size, size);
        cx.round_button(
            done,
            "isle-check-symbolic",
            DONE_ICON,
            Action::Timer(Ask::More(false)),
        );
        let (row_width, row_height) = self.row_size(cx, WIDE_NAME);
        let spacing = cx.px(STEPPERS_SPACING);
        let total = 3.0 * row_height + 2.0 * spacing;
        let x = ((left + done.x) / 2.0 - (2.0 * row_width + spacing) / 2.0).round();
        let top = (middle - total / 2.0).round();
        let lengths = [Length::Work, Length::Break, Length::LongBreak];
        for (index, length) in lengths.into_iter().enumerate() {
            let y = top + index as f64 * (row_height + spacing);
            let row = Rect::new(x, y, row_width, row_height);
            self.draw_stepper(cx, row, length, WIDE_NAME);
        }
        let x = x + row_width + spacing;
        let row = |index: f64| {
            Rect::new(
                x,
                top + index * (row_height + spacing),
                row_width,
                row_height,
            )
        };
        self.draw_stepper(cx, row(0.0), Length::Sessions, WIDE_NAME);
        self.draw_switch(cx, row(1.0), Auto::Breaks);
        self.draw_switch(cx, row(2.0), Auto::Focus);
    }
}
