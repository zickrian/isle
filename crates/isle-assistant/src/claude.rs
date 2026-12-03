// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Claude Code (`claude`) in stream-json print mode, as every system reads it: what it may use, how it is told to
//! answer, what its events say it does, its answer, and which of the user's settings say how they sign in. Starting
//! it and reading its output are each system's own (isled's tokio, Isle for Windows' threads).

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
}
