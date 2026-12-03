// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! An AI CLI's JSON events, a line at a time (isled's `child::Events`, without its async): lines that cannot matter
//! are skipped unparsed, and one too long to keep (a whole file it read, say) is never held in memory. And who
//! hears what an AI does as it answers.

use std::io::BufRead;

use serde_json::Value;

/// A line of an AI CLI's output longer than this is skipped, never kept.
const MAX_LINE: usize = 8 * 1024 * 1024;

/// What an AI does while it answers, for the island to show.
pub trait Hears {
    /// What it started doing ("Searching the web for …").
    fn activity(&self, step: String);
    /// Its answer's words so far.
    fn draft(&self, say: &str);
    /// Its conversation's id, to resume it later.
    fn conversation(&self, id: &str);
}

/// The events an AI CLI prints, read from `R`.
pub struct Events<R> {
    reader: R,
    line: Vec<u8>,
    limit: usize,
}

impl<R: BufRead> Events<R> {
    pub fn new(reader: R) -> Self {
        Self::with_limit(reader, MAX_LINE)
    }

    /// As `new`, with a smaller line limit for tests.
    fn with_limit(reader: R, limit: usize) -> Self {
        Self {
            reader,
            line: Vec::new(),
            limit,
        }
    }

    /// The next event holding one of `words` (each with its quotes, e.g. `"result"`: a key or a value; `""` takes
    /// every line), parsed; `None` once the output ends.
    pub fn next(&mut self, words: &[&str]) -> std::io::Result<Option<Value>> {
        loop {
            let Some(line) = self.next_line()? else {
                return Ok(None);
            };
            if !words.iter().any(|word| line.contains(word)) {
                continue;
            }
            if let Ok(event) = serde_json::from_str(line) {
                return Ok(Some(event));
            }
        }
    }

    /// The next line, empty when it was too long to keep; `None` at the end.
    fn next_line(&mut self) -> std::io::Result<Option<&str>> {
        self.line.clear();
        let mut skipped = false;
        let mut read_any = false;
        loop {
            let buffer = self.reader.fill_buf()?;
            if buffer.is_empty() {
                if !read_any {
                    return Ok(None);
                }
                break;
            }
            read_any = true;
            let (part, ends) = match buffer.iter().position(|&byte| byte == b'\n') {
                Some(at) => (&buffer[..at], true),
                None => (buffer, false),
            };
            if skipped || self.line.len() + part.len() > self.limit {
                skipped = true;
                self.line.clear();
            } else {
                self.line.extend_from_slice(part);
            }
            let used = part.len() + usize::from(ends);
            self.reader.consume(used);
            if ends {
                break;
            }
        }
        if self.line.last() == Some(&b'\r') {
            self.line.pop();
        }
        Ok(Some(std::str::from_utf8(&self.line).unwrap_or_default()))
    }
}

#[cfg(test)]
pub mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Keeps what it hears, for the tests of each AI's protocol.
    #[derive(Default)]
    pub struct Heard {
        pub steps: RefCell<Vec<String>>,
        pub drafts: RefCell<Vec<String>>,
        pub conversation: RefCell<Option<String>>,
    }

    impl Hears for Heard {
        fn activity(&self, step: String) {
            self.steps.borrow_mut().push(step);
        }

        fn draft(&self, say: &str) {
            self.drafts.borrow_mut().push(say.to_owned());
        }

        fn conversation(&self, id: &str) {
            *self.conversation.borrow_mut() = Some(id.to_owned());
        }
    }

    #[test]
    fn skips_lines_that_cannot_matter() {
        let output: &[u8] = b"{\"type\":\"user\",\"content\":\"x\"}\nnot json \"result\"\n\
            {\"type\":\"result\",\"n\":1}\r\n{\"type\":\"result\",\"n\":2}";
        let mut events = Events::new(output);
        let words = ["\"result\""];
        assert_eq!(events.next(&words).unwrap().unwrap()["n"], 1);
        // The last line may end without a newline.
        assert_eq!(events.next(&words).unwrap().unwrap()["n"], 2);
        assert!(events.next(&words).unwrap().is_none());
    }

    #[test]
    fn skips_lines_too_long_to_keep() {
        let long = format!("{{\"type\":\"result\",\"text\":\"{}\"}}\n", "x".repeat(100));
        let output = format!("{long}{{\"type\":\"result\",\"n\":3}}\n");
        let mut events = Events::with_limit(output.as_bytes(), 64);
        let event = events.next(&["\"result\""]).unwrap().unwrap();
        assert_eq!(event["n"], 3);
    }
}
