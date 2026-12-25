// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The model a session runs on, by a name short enough for the island.

use serde_json::Value;

/// In the end of a Claude Code transcript: the one that answered last. A subagent's is not the session's, and what
/// Claude Code says itself ("<synthetic>") is no model's.
pub fn claude(transcript: &str) -> Option<String> {
    transcript
        .lines()
        .rev()
        .filter(|line| line.contains("\"model\""))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|line| line["type"] == "assistant" && line["isSidechain"] != true)
        .filter_map(|line| line["message"]["model"].as_str().map(str::to_owned))
        .find(|model| !model.starts_with('<'))
}

/// `claude-opus-5-6` is "Opus 5.6", `gpt-5.6-codex` "GPT-5.6 Codex"; any other keeps its id, without who serves it.
pub fn named(id: &str) -> String {
    let id = id.rsplit('/').next().unwrap_or_default();
    let id = id.split('[').next().unwrap_or_default().trim();
    if let Some((_, model)) = id.split_once("claude-") {
        let all = |part: &&str, is: fn(&char) -> bool| part.chars().all(|c| is(&c));
        let family: Vec<String> = model
            .split('-')
            .filter(|part| all(part, char::is_ascii_alphabetic))
            .map(capital)
            .collect();
        // A long number is the day it came out.
        let version: Vec<&str> = model
            .split('-')
            .filter(|part| part.len() < 3 && all(part, char::is_ascii_digit))
            .collect();
        return format!("{} {}", family.join(" "), version.join("."))
            .trim()
            .to_owned();
    }
    if let Some(model) = id.strip_prefix("gpt-") {
        let words: Vec<String> = model.split('-').map(capital).collect();
        return format!("GPT-{}", words.join(" "));
    }
    id.to_owned()
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_have_short_names() {
        for (id, name) in [
            ("claude-opus-5-6", "Opus 5.6"),
            ("claude-opus-5-6[1m]", "Opus 5.6"),
            ("claude-haiku-4-5-20251001", "Haiku 4.5"),
            ("claude-3-5-sonnet-20241022", "Sonnet 3.5"),
            ("us.anthropic.claude-sonnet-5-v1:0", "Sonnet 5"),
            ("anthropic/claude-fable-5", "Fable 5"),
            ("gpt-5.6", "GPT-5.6"),
            ("gpt-5.6-codex", "GPT-5.6 Codex"),
            ("qwen3-coder", "qwen3-coder"),
            ("", ""),
        ] {
            assert_eq!(named(id), name, "{id}");
        }
    }

    #[test]
    fn the_one_that_answered_last() {
        let line = |model: &str, side: bool| {
            format!(
                r#"{{"type":"assistant","isSidechain":{side},"message":{{"model":"{model}"}}}}"#
            )
        };
        let text = [
            line("a", false),
            line("b", false),
            line("helper", true),
            line("<synthetic>", false),
            r#"{"type":"user","message":{"model":"said"}}"#.to_owned(),
        ];
        assert_eq!(claude(&text.join("\n")).as_deref(), Some("b"));
        assert_eq!(claude(""), None);
    }
}
