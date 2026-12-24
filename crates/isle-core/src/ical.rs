// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/// Joins folded lines (a long line goes on in the next, after a space or tab).
pub fn unfold(ical: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in ical.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_owned()),
        }
    }
    lines
}

/// A content line's name and value: `DESCRIPTION;LANGUAGE=en:Join…` gives `DESCRIPTION`, `Join…`.
pub fn split(line: &str) -> Option<(&str, &str)> {
    let name_end = line.find([';', ':'])?;
    let mut quoted = false;
    for (at, c) in line.char_indices().skip_while(|(at, _)| *at < name_end) {
        match c {
            '"' => quoted = !quoted,
            ':' if !quoted => return Some((&line[..name_end], &line[at + 1..])),
            _ => {}
        }
    }
    None
}

/// Undoes iCalendar's escapes: `\\`, `\n`, `\,` and `\;`.
pub fn unescape(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => text.push('\n'),
            Some(other) => text.push(other),
            None => text.push('\\'),
        }
    }
    text
}

/// Text as an iCalendar value: backslashes, commas, semicolons and line breaks escaped, a lone
/// carriage return too, which some readers end a line at.
pub fn escape(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaped_text_is_one_line_and_reads_back() {
        for text in ["a, b; c \\ d", "two\nlines", "\\n is not a break"] {
            assert!(!escape(text).contains(['\r', '\n']));
            assert_eq!(unescape(&escape(text)), text);
        }
        assert_eq!(escape("a\r\nb\rc"), "a\\nb\\nc");
    }
}
