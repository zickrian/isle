// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What an edit would change, as the island shows it before the user allows it: whole, or not at all.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::hides;

const MAX_LINES: usize = 200;
const MAX_LINE: usize = 400;
/// Lines kept around the change.
const AROUND: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Same,
    Removed,
    Added,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// The first line's number in the file, when known.
    pub from: Option<usize>,
    pub lines: Vec<Line>,
    pub added: usize,
    pub removed: usize,
    /// Every place the old text is found changes, not only this one.
    #[serde(default)]
    pub every: bool,
}

/// What is at a path a tool would write to.
pub enum Found {
    Nothing,
    Text(String),
    /// Something the island cannot compare with: too big, no text, no file.
    Unread,
}

/// What Claude Code's `Edit` or `Write`, given `input`, would change, or the `diff` OpenCode sends of an edit; `at` looks
/// at a path. `None` when it cannot be
/// shown whole, or for another tool.
pub fn of(tool: &str, input: &Value, at: impl FnOnce(&Path) -> Found) -> Option<Change> {
    let text = |key: &str| input[key].as_str();
    let path = Path::new(text("file_path")?);
    match tool {
        "Edit" if input["diff"].is_string() => from_diff(text("diff")?),
        "Edit" => {
            let (old, new) = (text("old_string")?, text("new_string")?);
            let every = input["replace_all"] == true;
            let first = match at(path) {
                // Several places have no one line number.
                Found::Text(file) if !every => line_of(&file, old),
                _ => None,
            };
            // Nothing before: a new file, or text put in an empty one.
            let old = Some(old).filter(|old| !old.is_empty());
            Some(Change {
                every,
                ..change(old, new, first)?
            })
        }
        "Write" => {
            let new = text("content")?;
            match at(path) {
                Found::Nothing => change(None, new.strip_suffix('\n').unwrap_or(new), Some(1)),
                Found::Text(file) => change(Some(&file), new, Some(1)),
                Found::Unread => None,
            }
        }
        _ => None,
    }
}

/// Whether `line` can be shown as it is. One that ends in a carriage return is a Windows file's: the same to read.
fn shows(line: &str) -> bool {
    let line = line.strip_suffix('\r').unwrap_or(line);
    line.chars().count() <= MAX_LINE && !line.chars().any(|c| c != '\t' && hides(c))
}

impl Change {
    /// One another program sent: within the same limits, its counts its own lines'.
    pub fn checked(mut self) -> Option<Self> {
        let count = |kind| self.lines.iter().filter(|line| line.kind == kind).count();
        (self.added, self.removed) = (count(Kind::Added), count(Kind::Removed));
        let shown =
            self.lines.len() <= MAX_LINES && self.lines.iter().all(|line| shows(&line.text));
        (shown && self.added + self.removed > 0).then_some(self)
    }
}

/// The lines that go and the lines that come, in one block: every changed line is in it. `None` when it
/// would not show whole, or as it is. With no `old`, all of `new` comes; `first` is the number of the first line.
fn change(old: Option<&str>, new: &str, first: Option<usize>) -> Option<Change> {
    let before: Vec<&str> = old.map_or(Vec::new(), |old| old.split('\n').collect());
    let after: Vec<&str> = new.split('\n').collect();
    let same = before
        .iter()
        .zip(&after)
        .take_while(|(a, b)| a == b)
        .count();
    let most = before.len().min(after.len()) - same;
    let tail = before
        .iter()
        .rev()
        .zip(after.iter().rev())
        .take(most)
        .take_while(|(a, b)| a == b)
        .count();
    let start = same.saturating_sub(AROUND);
    let removed = &before[same..before.len() - tail];
    let added = &after[same..after.len() - tail];
    if removed.is_empty() && added.is_empty() {
        return None;
    }
    let rest = &before[before.len() - tail..];
    let lines: Vec<(Kind, &str)> = before[start..same]
        .iter()
        .map(|line| (Kind::Same, *line))
        .chain(removed.iter().map(|line| (Kind::Removed, *line)))
        .chain(added.iter().map(|line| (Kind::Added, *line)))
        .chain(rest.iter().take(AROUND).map(|line| (Kind::Same, *line)))
        .collect();
    if lines.len() > MAX_LINES || !lines.iter().all(|(_, line)| shows(line)) {
        return None;
    }
    Some(Change {
        from: first.map(|first| first + start),
        added: added.len(),
        removed: removed.len(),
        every: false,
        lines: lines
            .into_iter()
            .map(|(kind, text)| Line {
                kind,
                text: text.to_owned(),
            })
            .collect(),
    })
}

/// A unified diff of one file with one block of changes, whole: every line its header counts is there and no other.
fn from_diff(diff: &str) -> Option<Change> {
    let at = diff.find("@@ ")?;
    let (head, block) = diff[at..].split_once('\n')?;
    let named = |mark| diff[..at].lines().filter(|l| l.starts_with(mark)).count();
    if named("--- ") > 1 || named("+++ ") > 1 {
        return None;
    }
    let mut ranges = head.strip_prefix("@@ -")?.split(" @@").next()?.split(" +");
    let range = |text: &str| {
        let (from, count) = text.split_once(',').unwrap_or((text, "1"));
        Some((from.parse::<usize>().ok()?, count.parse::<usize>().ok()?))
    };
    let (_, before) = range(ranges.next()?)?;
    let (from, after) = range(ranges.next()?)?;
    let mut lines = Vec::new();
    for line in block.strip_suffix('\n').unwrap_or(block).split('\n') {
        let kind = match line.as_bytes().first() {
            Some(b' ') => Kind::Same,
            Some(b'-') => Kind::Removed,
            Some(b'+') => Kind::Added,
            // "\ No newline at end of file", or an empty line whose space was trimmed.
            Some(b'\\') => continue,
            None => Kind::Same,
            _ => return None,
        };
        lines.push(Line {
            kind,
            text: line.get(1..).unwrap_or_default().to_owned(),
        });
    }
    let count = |but| lines.iter().filter(|line| line.kind != but).count();
    let whole = count(Kind::Added) == before && count(Kind::Removed) == after;
    whole
        .then_some(Change {
            from: Some(from.max(1)),
            lines,
            added: 0,
            removed: 0,
            every: false,
        })?
        .checked()
}

/// The number of the line where `part` starts in `file`; `None` unless it is there exactly once.
fn line_of(file: &str, part: &str) -> Option<usize> {
    let mut found = file.match_indices(part);
    let (at, _) = found.next().filter(|_| !part.is_empty())?;
    found
        .next()
        .is_none()
        .then(|| file[..at].matches('\n').count() + 1)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn read(old: &str, new: &str) -> Option<String> {
        let change = change(Some(old), new, Some(40))?;
        let mark = |kind| match kind {
            Kind::Same => ' ',
            Kind::Removed => '-',
            Kind::Added => '+',
        };
        Some(
            change
                .lines
                .iter()
                .map(|line| format!("{}{}", mark(line.kind), line.text))
                .collect::<Vec<_>>()
                .join("|"),
        )
    }

    #[test]
    fn shows_what_goes_and_what_comes_with_a_little_around() {
        assert_eq!(
            read("a\nb\nc\nold\nd\ne\nf", "a\nb\nc\nnew\nmore\nd\ne\nf").unwrap(),
            " b| c|-old|+new|+more| d| e"
        );
        assert_eq!(read("a", "a\nb").unwrap(), " a|+b");
        assert_eq!(read("a\na", "a").unwrap(), " a|-a");
        assert_eq!(read("", "x").unwrap(), "-|+x");
        assert_eq!(read("same", "same"), None);
        let one = change(Some("a\nb\nc\nold"), "a\nb\nc\nnew", Some(40)).unwrap();
        assert_eq!((one.from, one.added, one.removed), (Some(41), 1, 1));
    }

    #[test]
    fn never_shows_a_part_as_if_it_were_all() {
        let long = vec!["x"; MAX_LINES + 1].join("\n");
        assert_eq!(read("a", &long), None);
        assert_eq!(read("a", &"x".repeat(MAX_LINE + 1)), None);
        assert_eq!(read("a", "b\u{1b}[2K"), None);
        assert_eq!(read("a\r\nb", "a\r\nc").unwrap(), " a\r|-b|+c");
        assert_eq!(read("a", "b\rc"), None);
        assert_eq!(read("a", "b\u{202e}c"), None);
        assert_eq!(read("a", "\tb").unwrap(), "-a|+\tb");
    }

    #[test]
    fn every_changed_line_is_there() {
        // All pairs of short texts: put back together, the block gives the new text from the old one.
        let texts: Vec<String> = (0..81)
            .map(|n: usize| {
                (0..4)
                    .map(|i| ["a", "b", ""][n / 3_usize.pow(i) % 3])
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect();
        for old in &texts {
            for new in &texts {
                let Some(change) = change(Some(old), new, Some(0)) else {
                    assert_eq!(old, new);
                    continue;
                };
                let side = |not: Kind| {
                    change
                        .lines
                        .iter()
                        .filter(|l| l.kind != not)
                        .map(|l| l.text.as_str())
                        .collect::<Vec<_>>()
                };
                let mut lines: Vec<&str> = old.split('\n').collect();
                let from = change.from.unwrap();
                let gone = side(Kind::Added);
                assert_eq!(lines[from..from + gone.len()], gone);
                lines.splice(from..from + gone.len(), side(Kind::Removed));
                assert_eq!(&lines.join("\n"), new);
            }
        }
    }

    #[test]
    fn a_line_is_numbered_only_when_there_is_no_doubt() {
        assert_eq!(line_of("a\nb\nc", "b\nc"), Some(2));
        assert_eq!(line_of("a\nb\nb", "b"), None);
        assert_eq!(line_of("a", ""), None);
        assert_eq!(line_of("a", "z"), None);
    }

    #[test]
    fn reads_the_two_tools_that_change_files() {
        let edit = |more: Value| {
            let mut input =
                json!({"file_path": "/a/b.rs", "old_string": "x\nold", "new_string": "x\nnew"});
            input
                .as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            input
        };
        let file = |text: &str| Found::Text(text.into());
        let one = of("Edit", &edit(json!({})), |_| file("1\n2\nx\nold\n")).unwrap();
        assert_eq!(
            (one.from, one.added, one.removed, one.every),
            (Some(3), 1, 1, false)
        );
        // Found twice, or in no file that can be read: no number, the change all the same.
        assert_eq!(
            of("Edit", &edit(json!({})), |_| file("x\nold\nx\nold"))
                .unwrap()
                .from,
            None
        );
        assert_eq!(
            of("Edit", &edit(json!({})), |_| Found::Unread)
                .unwrap()
                .from,
            None
        );
        let all = of("Edit", &edit(json!({"replace_all": true})), |_| {
            file("x\nold")
        })
        .unwrap();
        assert_eq!((all.every, all.from), (true, None));
        let new = of("Edit", &edit(json!({"old_string": ""})), |_| Found::Nothing).unwrap();
        assert_eq!((new.added, new.removed), (2, 0));

        let write = json!({"file_path": "/a/b.rs", "content": "a\nb\n"});
        let new = of("Write", &write, |_| Found::Nothing).unwrap();
        assert_eq!((new.from, new.added, new.removed), (Some(1), 2, 0));
        let over = of("Write", &write, |_| file("a\nc\n")).unwrap();
        assert_eq!((over.added, over.removed, over.lines.len()), (1, 1, 4));
        // Nothing to compare with: never shown as if it were new.
        assert_eq!(of("Write", &write, |_| Found::Unread), None);
        assert_eq!(of("Bash", &write, |_| Found::Nothing), None);
        assert_eq!(
            of("Write", &json!({"content": "a"}), |_| Found::Nothing),
            None
        );
    }

    #[test]
    fn another_programs_change_is_checked_as_ours() {
        let line = |kind, text: &str| Line {
            kind,
            text: text.into(),
        };
        let sent = |lines| Change {
            from: None,
            lines,
            added: 0,
            removed: 9,
            every: false,
        };
        let good = sent(vec![line(Kind::Same, "a"), line(Kind::Added, "b")])
            .checked()
            .unwrap();
        assert_eq!((good.added, good.removed), (1, 0));
        assert_eq!(sent(vec![line(Kind::Same, "a")]).checked(), None);
        assert_eq!(sent(vec![line(Kind::Added, "a\nb")]).checked(), None);
        assert_eq!(sent(vec![line(Kind::Added, "a\u{200b}")]).checked(), None);
        assert_eq!(
            sent(vec![line(Kind::Added, "a"); MAX_LINES + 1]).checked(),
            None
        );
    }

    #[test]
    fn a_diff_shows_whole_or_not_at_all() {
        let of = |diff: &str| {
            let input = json!({"file_path": "/p/a.txt", "diff": diff});
            super::of("Edit", &input, |_| Found::Unread)
        };
        let head = "Index: /p/a.txt\n=====\n--- /p/a.txt\n+++ /p/a.txt\n";
        let one = of(&format!(
            "{head}@@ -3,3 +3,4 @@\n one\n-two\n+2\n+2b\n three\n"
        ))
        .unwrap();
        assert_eq!((one.from, one.added, one.removed), (Some(3), 2, 1));
        assert_eq!(one.lines.len(), 5);
        assert_eq!(one.lines[1].text, "two");
        let new = of(&format!(
            "{head}@@ -0,0 +1,2 @@\n+one\n+two\n\\ No newline at end of file\n"
        ))
        .unwrap();
        assert_eq!((new.from, new.added), (Some(1), 2));
        for wrong in [
            // A second block, or a second file, would go unseen.
            format!("{head}@@ -1,1 +1,1 @@\n-a\n+b\n@@ -9,1 +9,1 @@\n-c\n+d\n"),
            format!("{head}{head}@@ -1,1 +1,1 @@\n-a\n+b\n"),
            // Lines missing, or more than it says.
            format!("{head}@@ -1,3 +1,3 @@\n-a\n+b\n"),
            format!("{head}@@ -1,1 +1,1 @@\n-a\n+b\n+c\n"),
            // What hides or reorders text.
            format!("{head}@@ -1,1 +1,1 @@\n-a\n+b\u{202e}\n"),
            format!("{head}@@ -1,1 +1,1 @@\n a\n"),
            format!("{head}@@ nonsense"),
            String::new(),
        ] {
            assert!(of(&wrong).is_none(), "{wrong}");
        }
    }
}
