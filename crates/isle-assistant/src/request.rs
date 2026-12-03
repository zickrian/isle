// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! A request as every AI is given it: the user's words quoted, said to be English when they plainly are, and
//! anything from outside (a selection, a notification, a window's title) on one line with its quotes softened, so
//! it can never pose as the prompt's own structure.

/// Words that mark a request as English, and ones that mark it as Indonesian.
const ENGLISH: &[&str] = &[
    "the", "my", "me", "is", "are", "what", "why", "how", "please", "open", "close", "to", "in",
    "of", "and", "for", "it", "this", "that", "can", "you", "your", "i", "play", "turn", "set",
    "find", "show", "remind", "not", "with", "on", "off", "make", "file",
];
const INDONESIAN: &[&str] = &[
    "aku",
    "kamu",
    "gw",
    "gue",
    "lu",
    "yang",
    "dan",
    "di",
    "ke",
    "ini",
    "itu",
    "apa",
    "kenapa",
    "gimana",
    "bagaimana",
    "tolong",
    "buka",
    "tutup",
    "bisa",
    "mau",
    "ya",
    "dong",
    "sama",
    "buat",
    "jadi",
    "lagi",
    "udah",
    "sudah",
    "belum",
    "nggak",
    "gak",
    "ga",
    "tidak",
    "isinya",
    "dari",
    "untuk",
    "pake",
    "pakai",
    "cari",
];

/// The request in the prompt; one plainly in English says so, as the instructions' Indonesian examples
/// pull some AIs (Codex) into answering English in Indonesian.
pub fn said(text: &str) -> String {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let indonesian = words
        .iter()
        .any(|word| INDONESIAN.contains(&word.as_str()) || word.ends_with("nya"));
    let english = words.iter().any(|word| ENGLISH.contains(&word.as_str()));
    if english && !indonesian {
        format!("The user said, in English (so reply in English): \"{text}\"")
    } else {
        format!("The user said: \"{text}\"")
    }
}

/// `text` on one line with its quotes softened, so it cannot pose as the prompt's own structure.
pub fn one_line(text: &str) -> String {
    soften(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// `text` with every run of quotes cut to one, so no number of them adds up to a closing \"\"\".
pub fn soften(text: &str) -> String {
    let mut softened = String::with_capacity(text.len());
    for c in text.chars() {
        if c != '"' || !softened.ends_with('"') {
            softened.push(c);
        }
    }
    softened
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_when_a_request_is_english() {
        let english = "The user said, in English (so reply in English): ";
        assert!(said("remind me to call mom in 2 hours").starts_with(english));
        assert!(said("find my CV and open it").starts_with(english));
        assert!(said("close spotify").starts_with(english));
        assert!(said("spotify").starts_with("The user said: "));
        assert!(said("buka spotify dong").starts_with("The user said: "));
        assert!(said("tolong open file nya").starts_with("The user said: "));
        assert!(said("kenapa laptop aku lemot").starts_with("The user said: "));
    }

    #[test]
    fn no_run_of_quotes_closes_the_quote() {
        assert_eq!(soften("a\"\"\"\"\"b\"c"), "a\"b\"c");
        assert_eq!(one_line(" a\n b\t\"\"c "), "a b \"c");
    }
}
