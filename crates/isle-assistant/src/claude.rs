// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Claude Code (`claude`) in stream-json print mode, as every system reads it: what it may use, how it is told to
//! answer, what its events say it does, its answer, and which of the user's settings say how they sign in. Starting
//! it and reading its output are each system's own (isled's tokio, Isle for Windows' threads).

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::Value;

use crate::answer::{self, Answer, SCHEMA};
use crate::provider::EFFORT;

/// The tools it may use: the web, nothing on this computer.
pub const TOOLS: &str = "WebSearch,WebFetch";

/// What every Claude Code Isle starts is told: stream-json both ways with its words as they come, only the web
/// tools, none of the user's settings, hooks, CLAUDE.md or MCP servers, Isle's job as its system prompt, the answer
/// as Isle's JSON, and Isle's effort. Its sign-in settings, the model and the conversation to resume come after.
pub fn arguments(instructions: &str) -> Vec<String> {
    [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        // Its words as they come, for the island to show while it writes.
        "--include-partial-messages",
        "--tools",
        TOOLS,
        "--allowedTools",
        TOOLS,
        // None of the user's settings, hooks, CLAUDE.md or MCP servers: only its sign-in, and how they sign in
        // (an API key helper, Bedrock or Vertex in their settings' `env`).
        "--setting-sources",
        "",
        "--strict-mcp-config",
        "--system-prompt",
        instructions,
        "--json-schema",
        SCHEMA,
        // The user's own effort setting is not read (no setting sources): Isle's, for every model.
        "--effort",
        EFFORT,
    ]
    .map(str::to_owned)
    .into()
}

/// A request as Claude Code reads it on its stdin: one line of JSON.
pub fn message(prompt: &str) -> String {
    let message =
        serde_json::json!({"type": "user", "message": {"role": "user", "content": prompt}});
    format!("{message}\n")
}

/// A request with attached PNG images as Claude Code reads it on its stdin: one line of JSON.
pub fn message_with_images(prompt: &str, images: &[PathBuf]) -> std::io::Result<String> {
    if images.is_empty() {
        return Ok(message(prompt));
    }
    let mut content = Vec::with_capacity(images.len() + 1);
    for path in images {
        let bytes = std::fs::read(path)?;
        content.push(serde_json::json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": "image/png",
                "data": encode_base64(&bytes),
            }
        }));
    }
    content.push(serde_json::json!({"type": "text", "text": prompt}));
    let message =
        serde_json::json!({"type": "user", "message": {"role": "user", "content": content}});
    Ok(format!("{message}\n"))
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// The events worth parsing (each with its quotes): its first event and its answer carry the conversation's id;
/// tool results, the bulk, are skipped. Its answer is written into the StructuredOutput tool: that JSON, as it
/// comes, is the draft.
pub const EVENTS: [&str; 4] = [
    "\"init\"",
    "\"result\"",
    "\"tool_use\"",
    "\"input_json_delta\"",
];

/// What Claude starts doing in a message, for the island: its web searches and the pages it reads.
pub fn steps(event: &Value) -> Vec<String> {
    let Some(content) = event["message"]["content"].as_array() else {
        return Vec::new();
    };
    content
        .iter()
        .filter(|part| part["type"] == "tool_use")
        .filter_map(|tool| match tool["name"].as_str()? {
            "WebSearch" => Some(match tool["input"]["query"].as_str() {
                Some(query) => format!("Searching the web for “{query}”…"),
                None => "Searching the web…".into(),
            }),
            "WebFetch" => {
                let url = tool["input"]["url"].as_str().unwrap_or_default();
                let host = url
                    .split("://")
                    .nth(1)
                    .and_then(|rest| rest.split('/').next());
                Some(format!("Reading {}…", host.unwrap_or("a page")))
            }
            _ => None,
        })
        .collect()
}

/// The answer from the `result` event: its structured output, else its plain text; a failure's own words.
pub fn parse_result(event: &Value) -> Result<Answer, String> {
    if event["is_error"].as_bool() == Some(true) || event["subtype"] != "success" {
        let reason = event["result"]
            .as_str()
            .or(event["error"].as_str())
            .unwrap_or("claude failed")
            .to_owned();
        return Err(reason);
    }
    if let Ok(answer) = Answer::deserialize(&event["structured_output"]) {
        return Ok(answer);
    }
    Ok(answer::from_text(
        event["result"].as_str().unwrap_or_default(),
    ))
}

/// The keys of the user's settings.json that say how they sign in.
pub const SIGN_IN_KEYS: &[&str] = &[
    "env",
    "apiKeyHelper",
    "awsAuthRefresh",
    "awsCredentialExport",
    "forceLoginMethod",
];

/// The parts of the user's settings.json (`text`) that say how they sign in, as `--settings` JSON, if any.
pub fn sign_in_settings(text: &str) -> Option<String> {
    let settings: Value = serde_json::from_str(text).ok()?;
    let kept: serde_json::Map<String, Value> = SIGN_IN_KEYS
        .iter()
        .filter_map(|key| Some(((*key).to_owned(), settings.get(*key)?.clone())))
        .collect();
    (!kept.is_empty()).then(|| Value::Object(kept).to_string())
}

/// Whether those settings (`sign_in_settings`) sign in with an API key or a cloud rather than a Claude plan.
pub fn settings_use_api_key(json: &str) -> bool {
    [
        "apiKeyHelper",
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "CLAUDE_CODE_USE_",
    ]
    .iter()
    .any(|key| json.contains(key))
}

/// The variables that sign Claude Code in with an API key or a cloud, from the environment.
pub const API_KEY_VARIABLES: [&str; 4] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
];

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_claudes_answer_and_steps() {
        let done = json!({"type": "result", "subtype": "success", "is_error": false, "result": "{}",
            "structured_output": {"say": "Oke, aku bukain YouTube.", "actions": [{"type": "open_url", "url": "https://youtube.com"}]}});
        let answer = parse_result(&done).unwrap();
        assert_eq!(
            (answer.say.as_str(), answer.actions.len()),
            ("Oke, aku bukain YouTube.", 1)
        );
        let signed_out = json!({"type": "result", "subtype": "success", "is_error": true, "result": "Invalid API key · Please run /login"});
        assert!(parse_result(&signed_out).unwrap_err().contains("/login"));
        let search = json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "x"},
            {"type": "tool_use", "name": "WebSearch", "input": {"query": "cuaca jakarta"}}]}});
        assert_eq!(steps(&search), ["Searching the web for “cuaca jakarta”…"]);
    }

    #[test]
    fn keeps_only_how_the_user_signs_in() {
        let text = r#"{"env": {"ANTHROPIC_API_KEY": "k"}, "hooks": {"Stop": []}, "model": "opus"}"#;
        let kept = sign_in_settings(text).unwrap();
        assert!(
            kept.contains("ANTHROPIC_API_KEY") && !kept.contains("hooks") && !kept.contains("opus")
        );
        assert!(settings_use_api_key(&kept));
        assert_eq!(sign_in_settings(r#"{"model": "opus"}"#), None);
        assert_eq!(sign_in_settings("not json"), None);
        let args = arguments("job");
        assert_eq!(args[0], "-p");
        assert!(args.windows(2).any(|w| w == ["--system-prompt", "job"]));
        let line = message("hi");
        assert!(line.ends_with('\n'));
        let sent: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(sent["message"]["content"], "hi");
    }

    #[test]
    fn encodes_images_in_claude_message() {
        let dir = std::env::temp_dir().join(format!("isle-claude-img-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.png");
        std::fs::write(&path, b"PNG!").unwrap();
        let line = message_with_images("look", std::slice::from_ref(&path)).unwrap();
        let sent: Value = serde_json::from_str(&line).unwrap();
        let content = sent["message"]["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[0]["source"]["data"], "UE5HIQ==");
        assert_eq!(content[1]["type"], "text");
        assert_eq!(content[1]["text"], "look");
        std::fs::remove_dir_all(dir).ok();
    }
}
