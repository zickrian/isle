// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The assistant's answer as it is written (GNOME's `textGlow.js`): its newest words come in the colours of its
//! glow, each turning white as the writing moves on. The arithmetic only: which characters carry which colour and
//! how far the white has come; `win/voice.rs` owns the text and the frame clock.

/// This many characters behind the newest still carry colour, less the further back.
pub const GLOW_BAND: f64 = 26.0;
/// One turn through the glow's colours takes this many characters.
const TURN: f64 = 32.0;
/// Characters share a colour in runs this long, in this many strengths: a few spans, not one per letter.
const RUN: usize = 2;
const SHADES: f64 = 8.0;
/// The colours are lifted this far towards white, so a dark glow still reads on the island.
const LIFT: f64 = 0.25;
/// How fast the white follows the writing: this share of what is left each second, never slower than `MIN_SPEED`
/// characters a second.
const FOLLOW: f64 = 2.0;
const MIN_SPEED: f64 = 18.0;
/// An answer goes on from the one before when it starts with this much of it (`ANSWER_SAME`).
const SAME: usize = 24;

const WHITE: [f64; 3] = [1.0, 1.0, 1.0];

fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Whether `now` is `before` written further, not another answer.
pub fn goes_on(before: &str, now: &str) -> bool {
    let start: String = before.chars().take(SAME).collect();
    now.starts_with(&start)
}

/// The colour of character `index` at `strength` (0 white .. 1 the glow's own): `colors` flow along the text, one
/// into the next.
pub fn glow_color(colors: &[[f64; 3]; 3], index: usize, strength: f64) -> [f64; 3] {
    let at = index as f64 / TURN * colors.len() as f64;
    let from = at.floor() as usize;
    let own = mix(
        colors[from % colors.len()],
        colors[(from + 1) % colors.len()],
        at.fract(),
    );
    mix(WHITE, mix(own, WHITE, LIFT), strength.clamp(0.0, 1.0))
}

/// The parts of `text` after its first `head` characters that glow in `colors`, each as its start and length in
/// UTF-16 units (DirectWrite's) and its colour: full strength `GLOW_BAND` past `head`, white at it.
pub fn spans(text: &str, head: f64, colors: &[[f64; 3]; 3]) -> Vec<(u32, u32, [f64; 3])> {
    let mut spans: Vec<(u32, u32, [f64; 3])> = Vec::new();
    let mut open: Option<(usize, u64)> = None;
    let mut at = 0u32;
    for (index, char) in text.chars().enumerate() {
        let length = char.len_utf16() as u32;
        let strength = (((index + 1) as f64 - head) / GLOW_BAND).min(1.0);
        let shade = (strength * SHADES).ceil().max(0.0) as u64;
        let key = (shade > 0).then_some((index / RUN, shade));
        match (key, spans.last_mut()) {
            (Some(key), Some(last)) if open == Some(key) => last.1 += length,
            (Some((run, shade)), _) => spans.push((
                at,
                length,
                glow_color(colors, run * RUN, shade as f64 / SHADES),
            )),
            (None, _) => {}
        }
        open = key;
        at += length;
    }
    spans
}

/// How far the white has come in an answer being written: `head` characters are white, those after it glow.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reveal {
    pub head: f64,
    length: f64,
}

impl Reveal {
    /// The answer is now `length` characters; `fresh` for another answer, which starts all in colour.
    pub fn extend(&mut self, length: usize, fresh: bool) {
        if fresh {
            self.head = 0.0;
        }
        self.length = length as f64;
        self.head = self.head.min(self.length);
    }

    /// All white at once: nothing is being written, or animations are off.
    pub fn finish(&mut self) {
        self.head = self.length;
    }

    /// Whether any of it still glows.
    pub fn lit(&self) -> bool {
        self.length - self.head > 0.0
    }

    /// Advances by `dt` seconds; returns whether it was lit, so the text is to be painted again.
    pub fn step(&mut self, dt: f64) -> bool {
        if !self.lit() {
            return false;
        }
        let left = self.length - self.head;
        let moved = (left * (1.0 - (-dt * FOLLOW).exp())).max(MIN_SPEED * dt);
        self.head = (self.head + moved).min(self.length);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOW: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    #[test]
    fn only_what_is_past_the_head_glows_and_more_the_newer() {
        let text = "a".repeat(40);
        assert!(spans(&text, 40.0, &GLOW).is_empty());
        let lit = spans(&text, 10.0, &GLOW);
        assert_eq!(lit.first().map(|span| span.0), Some(10));
        assert_eq!(lit.iter().map(|span| span.1).sum::<u32>(), 30);
        // Each span begins where the last ended, and none is longer than a run.
        assert!(
            lit.windows(2)
                .all(|pair| pair[0].0 + pair[0].1 == pair[1].0)
        );
        assert!(lit.iter().all(|span| span.1 <= RUN as u32));
        // The first is nearly white, the last far from it.
        let whiteness = |rgb: [f64; 3]| rgb.iter().copied().fold(1.0, f64::min);
        assert!(whiteness(lit[0].2) > 0.8);
        assert!(whiteness(lit[lit.len() - 1].2) < 0.4);
    }

    #[test]
    fn spans_count_in_utf16_units() {
        // An emoji is two units: the letter after it starts at 2.
        let lit = spans("\u{1F600}b", 1.0, &GLOW);
        assert_eq!(lit.first().map(|span| (span.0, span.1)), Some((2, 1)));
    }

    #[test]
    fn full_strength_is_the_glow_lifted_and_none_is_white() {
        assert_eq!(glow_color(&GLOW, 0, 0.0), WHITE);
        assert_eq!(glow_color(&GLOW, 0, 1.0), [1.0, 0.25, 0.25]);
    }

    #[test]
    fn the_white_follows_the_writing_and_catches_up() {
        let mut reveal = Reveal::default();
        assert!(!reveal.lit());
        reveal.extend(100, true);
        assert!(reveal.lit());
        assert!(reveal.step(0.1));
        assert!(reveal.head > 1.5 && reveal.head < 100.0);
        // More written: the head stays; another answer: it starts over.
        let head = reveal.head;
        reveal.extend(140, false);
        assert_eq!(reveal.head, head);
        reveal.extend(20, true);
        assert_eq!(reveal.head, 0.0);
        for _ in 0..180 {
            reveal.step(1.0 / 60.0);
        }
        assert!(!reveal.lit());
        assert!(!reveal.step(0.1));
    }

    #[test]
    fn an_answer_goes_on_from_its_own_start_only() {
        assert!(goes_on("Paris is", "Paris is the capital"));
        assert!(!goes_on("Paris is", "Rome is"));
        assert!(goes_on("", "anything"));
    }
}
