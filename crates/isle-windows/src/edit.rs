// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Typing in a field on the island: its words, the caret and what is selected, and what each key does to them.
//! What GNOME's fields do (ClutterText: a word selected by a double click, the line by a triple click), with the
//! keys a Windows field has (Ctrl+arrows to the start of a word, Shift+Delete and Ctrl+Insert, Shift+Insert).
//!
//! Positions are byte offsets into the words, always where one character as the reader sees it (a grapheme
//! cluster) meets the next: a letter and its accents, an emoji and its skin tone or the emoji joined to it, a
//! flag's pair of letters move and go as one. Clusters are found without Unicode's tables, by a few rules: marks
//! of Latin, Greek, Cyrillic, Hebrew, Arabic, Devanagari, Bengali and Thai, Hangul's jamo, variation selectors,
//! skin tones, tags, the zero-width joiner, and flags in pairs. What they leave out: an Indic conjunct (a virama
//! joining two consonants) is moved through a letter at a time, marks of scripts not named above are a cluster of
//! their own, and a run of Chinese or Japanese is one word.

use std::ops::Range;

/// The zero-width joiner: what comes after it is part of the cluster before (an emoji sequence: a family, a flag
/// with a rainbow).
const ZWJ: char = '\u{200D}';

/// A one-line field's words, its caret, and the other end of what is selected (the caret's own place when none
/// is), at most `max` characters long.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    text: String,
    caret: usize,
    anchor: usize,
    max: usize,
}

impl Edit {
    /// An empty field taking at most `max` characters.
    pub fn new(max: usize) -> Self {
        Self {
            text: String::new(),
            caret: 0,
            anchor: 0,
            max,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    /// What is selected, from its start to its end (empty at the caret when nothing is).
    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    /// `text` in place of what it held (on one line, cut to its length), the caret at its end.
    pub fn set_text(&mut self, text: &str) {
        self.text = clip(&clean(text), self.max);
        self.caret = self.text.len();
        self.anchor = self.caret;
    }

    pub fn clear(&mut self) {
        self.set_text("");
    }

    /// Ctrl+A, or a triple click: all of it.
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }

    /// The caret to `at` (the nearest edge of a character before it); `extend` keeps the other end of the
    /// selection where it was (Shift held, or the pointer dragged).
    pub fn place(&mut self, at: usize, extend: bool) {
        self.caret = snap(&self.text, at);
        if !extend {
            self.anchor = self.caret;
        }
    }

    /// Left: a character back, or a word with Ctrl; without Shift, a selection is left at its start.
    pub fn left(&mut self, word: bool, extend: bool) {
        if !extend && !word && self.has_selection() {
            self.place(self.selection().start, false);
            return;
        }
        let to = if word {
            previous_word(&self.text, self.caret)
        } else {
            previous_boundary(&self.text, self.caret)
        };
        self.place(to, extend);
    }

    /// Right: a character on, or to the start of the next word with Ctrl; without Shift, a selection is left at its
    /// end.
    pub fn right(&mut self, word: bool, extend: bool) {
        if !extend && !word && self.has_selection() {
            self.place(self.selection().end, false);
            return;
        }
        let to = if word {
            next_word(&self.text, self.caret)
        } else {
            next_boundary(&self.text, self.caret)
        };
        self.place(to, extend);
    }

    /// Home and End.
    pub fn home(&mut self, extend: bool) {
        self.place(0, extend);
    }

    pub fn end(&mut self, extend: bool) {
        self.place(self.text.len(), extend);
    }

    /// Typed or pasted words in place of what is selected (on one line, as much as there is room for); whether
    /// anything changed.
    pub fn insert(&mut self, typed: &str) -> bool {
        let range = self.selection();
        let kept = self.text.chars().count() - self.text[range.clone()].chars().count();
        let typed = clip(&clean(typed), self.max.saturating_sub(kept));
        if typed.is_empty() && range.is_empty() {
            return false;
        }
        self.text.replace_range(range.clone(), &typed);
        self.caret = range.start + typed.len();
        self.anchor = self.caret;
        true
    }

    /// Backspace: what is selected, else the character before the caret (the word before it with Ctrl).
    pub fn backspace(&mut self, word: bool) -> bool {
        if self.has_selection() {
            return self.insert("");
        }
        let from = if word {
            previous_word(&self.text, self.caret)
        } else {
            previous_boundary(&self.text, self.caret)
        };
        self.remove(from..self.caret)
    }

    /// Delete: what is selected, else the character after the caret (up to the next word with Ctrl).
    pub fn delete(&mut self, word: bool) -> bool {
        if self.has_selection() {
            return self.insert("");
        }
        let to = if word {
            next_word(&self.text, self.caret)
        } else {
            next_boundary(&self.text, self.caret)
        };
        self.remove(self.caret..to)
    }

    /// Ctrl+X: what is selected, taken out.
    pub fn cut(&mut self) -> Option<String> {
        if !self.has_selection() {
            return None;
        }
        let taken = self.selected().to_owned();
        self.insert("");
        Some(taken)
    }

    /// A double click on the character at `at`: its word (or the spaces, or the run of punctuation, it is in).
    pub fn select_word(&mut self, at: usize) {
        let word = word_at(&self.text, at);
        self.anchor = word.start;
        self.caret = word.end;
    }

    fn remove(&mut self, range: Range<usize>) -> bool {
        if range.is_empty() {
            return false;
        }
        self.text.replace_range(range.clone(), "");
        self.caret = range.start;
        self.anchor = range.start;
        true
    }
}

/// On one line: line breaks and tabs become spaces (a pasted address, a copied cell); other control characters go.
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(' ');
            }
            '\n' | '\t' | '\u{2028}' | '\u{2029}' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// `text`'s first `max` characters, never cutting one in two (a flag, an accent).
fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    // Counted as it goes (a long paste is cut in one pass).
    let (mut end, mut count) = (0, 0);
    for at in boundaries(text).into_iter().skip(1) {
        count += text[end..at].chars().count();
        if count > max {
            break;
        }
        end = at;
    }
    text[..end].to_owned()
}

/// Whether `c` belongs with the character before it rather than starting a cluster of its own.
fn extends(c: char) -> bool {
    matches!(c as u32,
        // Combining diacritical marks, and their extensions and supplement; for symbols; half marks.
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
        // Cyrillic's, Hebrew's points, Arabic's marks.
        | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2 | 0x05C4..=0x05C5 | 0x05C7
        | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7..=0x06E8
        | 0x06EA..=0x06ED
        // Devanagari's and Bengali's signs and vowel signs.
        | 0x0900..=0x0903 | 0x093A..=0x093C | 0x093E..=0x094F | 0x0951..=0x0957 | 0x0962..=0x0963
        | 0x0981..=0x0983 | 0x09BC | 0x09BE..=0x09CD | 0x09D7 | 0x09E2..=0x09E3
        // Thai's vowels and tone marks above and below.
        | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E
        // Hangul's vowel and final jamo, after a leading one or a syllable.
        | 0x1160..=0x11FF | 0xD7B0..=0xD7FF
        // Zero-width non-joiner and joiner, variation selectors (text or emoji style), skin tones, tags.
        | 0x200C..=0x200D | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F
    )
}

/// A regional indicator: two make a flag.
fn regional(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

/// Where each cluster starts, and the end: `[0]` for no words.
fn boundaries(text: &str) -> Vec<usize> {
    let mut out = vec![0];
    let mut previous: Option<char> = None;
    // Regional indicators in a row so far: the second of each pair joins the first.
    let mut flags = 0;
    for (at, c) in text.char_indices() {
        let joins = previous.is_some_and(|p| {
            extends(c)
                || p == ZWJ
                || (p == '\r' && c == '\n')
                || (regional(c) && regional(p) && flags % 2 == 1)
        });
        flags = if regional(c) { flags + 1 } else { 0 };
        if at > 0 && !joins {
            out.push(at);
        }
        previous = Some(c);
    }
    if !text.is_empty() {
        out.push(text.len());
    }
    out
}

/// The edge of a character at or before `at`.
pub fn snap(text: &str, at: usize) -> usize {
    let at = at.min(text.len());
    boundaries(text)
        .into_iter()
        .take_while(|&b| b <= at)
        .last()
        .unwrap_or(0)
}

/// The edge of the character before `at`.
pub fn previous_boundary(text: &str, at: usize) -> usize {
    boundaries(text)
        .into_iter()
        .take_while(|&b| b < at)
        .last()
        .unwrap_or(0)
}

/// The edge of the character after `at`.
pub fn next_boundary(text: &str, at: usize) -> usize {
    boundaries(text)
        .into_iter()
        .find(|&b| b > at)
        .unwrap_or(text.len())
}

/// What a cluster is, for moving by words: spaces, a word's letters and digits, or anything else (punctuation,
/// symbols, emoji), each run of a kind moved over at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    Space,
    Word,
    Other,
}

fn sort(text: &str, at: usize) -> Sort {
    match text[at..].chars().next() {
        Some(c) if c.is_whitespace() => Sort::Space,
        Some(c) if c.is_alphanumeric() || c == '_' => Sort::Word,
        _ => Sort::Other,
    }
}

/// The clusters' starts and the end, and which of them `at` is at (or the last before it).
fn indexed(text: &str, at: usize) -> (Vec<usize>, usize) {
    let bounds = boundaries(text);
    let index = bounds
        .iter()
        .rposition(|&b| b <= at.min(text.len()))
        .unwrap_or(0);
    (bounds, index)
}

/// Ctrl+Left and Ctrl+Backspace: back over spaces, then to the start of the word (or run of punctuation) before.
pub fn previous_word(text: &str, at: usize) -> usize {
    let (bounds, mut i) = indexed(text, at);
    while i > 0 && sort(text, bounds[i - 1]) == Sort::Space {
        i -= 1;
    }
    if i > 0 {
        let kind = sort(text, bounds[i - 1]);
        while i > 0 && sort(text, bounds[i - 1]) == kind {
            i -= 1;
        }
    }
    bounds[i]
}

/// Ctrl+Right and Ctrl+Delete, as on Windows: over the rest of this word and the spaces after it, to the start
/// of the next.
pub fn next_word(text: &str, at: usize) -> usize {
    let (bounds, mut i) = indexed(text, at);
    let last = bounds.len() - 1;
    if i < last {
        let kind = sort(text, bounds[i]);
        if kind != Sort::Space {
            while i < last && sort(text, bounds[i]) == kind {
                i += 1;
            }
        }
    }
    while i < last && sort(text, bounds[i]) == Sort::Space {
        i += 1;
    }
    bounds[i]
}

/// The run of one kind (a word, spaces, punctuation) holding the character at `at` (the last one, at the end).
pub fn word_at(text: &str, at: usize) -> Range<usize> {
    if text.is_empty() {
        return 0..0;
    }
    let (bounds, mut i) = indexed(text, at);
    let last = bounds.len() - 1;
    if i == last {
        i -= 1;
    }
    let kind = sort(text, bounds[i]);
    let mut start = i;
    while start > 0 && sort(text, bounds[start - 1]) == kind {
        start -= 1;
    }
    let mut end = i + 1;
    while end < last && sort(text, bounds[end]) == kind {
        end += 1;
    }
    bounds[start]..bounds[end]
}

/// How many UTF-16 units (DirectWrite's positions) come before byte `at`.
pub fn utf16_at(text: &str, at: usize) -> u32 {
    let at = snap_char(text, at);
    text[..at].encode_utf16().count() as u32
}

/// The byte where UTF-16 unit `unit` falls (the start of its character), or the end.
pub fn byte_at(text: &str, unit: u32) -> usize {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        let next = units + c.len_utf16() as u32;
        if unit < next {
            return at;
        }
        units = next;
    }
    text.len()
}

/// The start of the character holding byte `at`.
fn snap_char(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clusters(text: &str) -> Vec<&str> {
        boundaries(text)
            .windows(2)
            .map(|pair| &text[pair[0]..pair[1]])
            .collect()
    }

    fn typed(text: &str) -> Edit {
        let mut edit = Edit::new(1000);
        edit.insert(text);
        edit
    }

    #[test]
    fn clusters_hold_what_reads_as_one() {
        assert_eq!(clusters("abc"), ["a", "b", "c"]);
        // An accent typed after its letter.
        assert_eq!(clusters("e\u{301}t\u{e9}"), ["e\u{301}", "t", "\u{e9}"]);
        // A thumb with a skin tone; a family joined by ZWJ; a heart drawn as an emoji; a keycap.
        assert_eq!(clusters("\u{1F44D}\u{1F3FD}!"), ["\u{1F44D}\u{1F3FD}", "!"]);
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        assert_eq!(clusters(family), [family]);
        assert_eq!(clusters("\u{2764}\u{FE0F}x"), ["\u{2764}\u{FE0F}", "x"]);
        assert_eq!(clusters("1\u{FE0F}\u{20E3}"), ["1\u{FE0F}\u{20E3}"]);
        // Two flags side by side, and a third letter left over.
        assert_eq!(
            clusters("\u{1F1EE}\u{1F1E9}\u{1F1EF}\u{1F1F5}\u{1F1EB}"),
            ["\u{1F1EE}\u{1F1E9}", "\u{1F1EF}\u{1F1F5}", "\u{1F1EB}"]
        );
        // Hangul written in jamo; Devanagari's vowel sign with its consonant.
        assert_eq!(
            clusters("\u{1100}\u{1161}\u{11A8}"),
            ["\u{1100}\u{1161}\u{11A8}"]
        );
        assert_eq!(clusters("\u{915}\u{93F}"), ["\u{915}\u{93F}"]);
        assert_eq!(clusters(""), Vec::<&str>::new());
    }

    #[test]
    fn backspace_and_delete_take_whole_characters() {
        let mut edit = typed("ok\u{1F44D}\u{1F3FD}");
        assert!(edit.backspace(false));
        assert_eq!(edit.text(), "ok");
        let mut edit = typed("e\u{301}x");
        edit.home(false);
        assert!(edit.delete(false));
        assert_eq!(edit.text(), "x");
        // Nothing before the start, nothing after the end.
        assert!(!edit.backspace(false));
        edit.end(false);
        assert!(!edit.delete(false));
    }

    #[test]
    fn arrows_step_over_characters_and_words() {
        let mut edit = typed("Buy milk, eggs");
        edit.left(true, false);
        assert_eq!(edit.caret(), "Buy milk, ".len());
        edit.left(true, false);
        assert_eq!(edit.caret(), "Buy milk".len());
        edit.left(true, false);
        assert_eq!(edit.caret(), "Buy ".len());
        edit.home(false);
        edit.right(true, false);
        assert_eq!(edit.caret(), "Buy ".len());
        edit.right(true, false);
        assert_eq!(edit.caret(), "Buy milk".len());
        edit.right(true, false);
        assert_eq!(edit.caret(), "Buy milk, ".len());
        edit.right(false, false);
        assert_eq!(edit.caret(), "Buy milk, e".len());
    }

    #[test]
    fn shift_selects_and_typing_replaces_it() {
        let mut edit = typed("Call mum");
        edit.left(true, true);
        assert_eq!(edit.selected(), "mum");
        assert!(edit.insert("dad"));
        assert_eq!(edit.text(), "Call dad");
        // An arrow without Shift leaves the selection at its end.
        edit.home(true);
        edit.right(false, false);
        assert_eq!(
            (edit.caret(), edit.has_selection()),
            ("Call dad".len(), false)
        );
        edit.select_all();
        assert_eq!(edit.cut().as_deref(), Some("Call dad"));
        assert_eq!(edit.text(), "");
        assert_eq!(edit.cut(), None);
    }

    #[test]
    fn ctrl_backspace_and_delete_take_a_word() {
        let mut edit = typed("water the plants");
        assert!(edit.backspace(true));
        assert_eq!(edit.text(), "water the ");
        assert!(edit.backspace(true));
        assert_eq!(edit.text(), "water ");
        edit.home(false);
        assert!(edit.delete(true));
        assert_eq!(edit.text(), "");
    }

    #[test]
    fn a_double_click_takes_the_word_under_it() {
        let mut edit = typed("Pay rent, today");
        edit.select_word(1);
        assert_eq!(edit.selected(), "Pay");
        edit.select_word("Pay rent".len());
        assert_eq!(edit.selected(), ",");
        edit.select_word("Pay ".len() - 1);
        assert_eq!(edit.selected(), " ");
        // At the very end: the last word.
        edit.select_word(edit.text().len());
        assert_eq!(edit.selected(), "today");
    }

    #[test]
    fn pasted_lines_become_one() {
        let edit = typed("milk\r\neggs\n\tbread\u{7}");
        assert_eq!(edit.text(), "milk eggs  bread");
    }

    #[test]
    fn it_holds_no_more_than_its_length_and_never_half_a_character() {
        let mut edit = Edit::new(5);
        edit.insert("abcd\u{1F44D}\u{1F3FD}");
        // The thumb and its skin tone are two characters: there is room for one, so neither goes in.
        assert_eq!(edit.text(), "abcd");
        assert!(edit.insert("e"));
        assert!(!edit.insert("f"));
        assert_eq!(edit.text(), "abcde");
        // A selection makes room for what replaces it.
        edit.left(false, true);
        assert!(edit.insert("xy"));
        assert_eq!(edit.text(), "abcdx");
    }

    #[test]
    fn a_long_paste_is_cut_to_the_length_at_once() {
        let mut edit = Edit::new(1000);
        let long = "e\u{301}".repeat(40_000);
        assert!(edit.insert(&long));
        // Each accented letter is two characters: 500 of them fit.
        assert_eq!(edit.text().chars().count(), 1000);
        assert_eq!(edit.text(), "e\u{301}".repeat(500));
    }

    #[test]
    fn positions_convert_to_directwrite_s_and_back() {
        let text = "a\u{1F44D}b";
        assert_eq!(utf16_at(text, 0), 0);
        assert_eq!(utf16_at(text, 1), 1);
        assert_eq!(utf16_at(text, 5), 3);
        assert_eq!(utf16_at(text, text.len()), 4);
        assert_eq!(byte_at(text, 0), 0);
        assert_eq!(byte_at(text, 1), 1);
        // The thumb's second half is still the thumb.
        assert_eq!(byte_at(text, 2), 1);
        assert_eq!(byte_at(text, 3), 5);
        assert_eq!(byte_at(text, 9), text.len());
        // Inside a character, a place snaps back to its start.
        assert_eq!(snap(text, 3), 1);
        assert_eq!(snap("e\u{301}", 2), 0);
    }
}
