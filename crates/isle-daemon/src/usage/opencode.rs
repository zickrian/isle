// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! OpenCode Go quota from the OpenCode 2 Console API or Go's API-key endpoint.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;
use tokio::process::Command;

use super::{Provider, Window, rfc3339_ms, run_quota_cli};
use crate::assistant::Installed;
use crate::clock::now_ms;

const GO_USAGE: &str = "https://opencode.ai/inference/go/v1/usage";
const UNAVAILABLE: &str = "Could not read the OpenCode quota";
const SIGN_IN: &str = "Sign in again with OpenCode";

pub(super) fn read() -> Option<Result<Provider, &'static str>> {
    let data = dirs::data_dir()?.join("opencode");
    let program = crate::assistant::Provider::Opencode.program();
    let mut console = None;
    let mut console_failed = false;
    if data.join("opencode.db").is_file()
        && let Some(program) = &program
    {
        match cli_json(program, &data, &["api", "experimental.usage.limits"]) {
            Ok(response) => {
                let data = &response["data"];
                if data["go"].is_object() {
                    return Some(Ok(go_provider(&data["go"])));
                }
                if data["workspace"].is_object() {
                    console = Some(Provider {
                        plan: "Console".into(),
                        empty: "No OpenCode Go quota reported for this workspace".into(),
                        updated_ms: now_ms(),
                        ..shell()
                    });
                }
            }
            Err(()) => console_failed = true,
        }
    }

    // OpenCode 1 stores Go keys in auth.json. OpenCode 2 can export just the Go integration.
    let auth: Value = std::fs::read(data.join("auth.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    if let Some(key) = go_key(&auth["opencode-go"]) {
        return Some(read_go(key));
    }
    if data.join("opencode.db").is_file()
        && let Some(program) = &program
        && let Ok(rows) = cli_json(
            program,
            &data,
            &["auth", "export", "opencode-go", "--standalone"],
        )
        && let Some(key) = exported_go_key(&rows)
    {
        return Some(read_go(key));
    }
    if let Some(console) = console {
        return Some(Ok(console));
    }
    // OpenCode 1 may have a database, too. A failed v2 request by itself is not evidence of a plan.
    (console_failed && auth["opencode"]["type"] == "oauth").then_some(Err(UNAVAILABLE))
}

pub(super) fn shell() -> Provider {
    Provider {
        id: "opencode".into(),
        name: "OpenCode".into(),
        ..Provider::default()
    }
}

fn cli_json(program: &Path, cwd: &Path, args: &[&str]) -> Result<Value, ()> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .env("OPENCODE_DISABLE_PROJECT_CONFIG", "1")
        .env("OPENCODE_PURE", "1")
        .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
        .env_remove("OPENCODE_CONFIG")
        .env_remove("OPENCODE_CONFIG_CONTENT")
        .env_remove("OPENCODE_CONFIG_DIR");
    let output = run_quota_cli(&mut command).map_err(|_| ())?;
    if !output.status.success() {
        return Err(());
    }
    serde_json::from_slice(&output.stdout).map_err(|_| ())
}

fn go_key(credential: &Value) -> Option<&str> {
    if !matches!(credential["type"].as_str(), Some("api" | "key")) {
        return None;
    }
    credential["key"].as_str().filter(|key| !key.is_empty())
}

fn exported_go_key(rows: &Value) -> Option<&str> {
    rows.as_array()?
        .iter()
        .filter(|row| row["integrationID"] == "opencode-go")
        .find_map(|row| go_key(&row["value"]))
}

fn read_go(key: &str) -> Result<Provider, &'static str> {
    let answer: Value = crate::http::get(GO_USAGE, Duration::from_secs(10))
        .header("Authorization", &format!("Bearer {key}"))
        .header("Accept", "application/json")
        .call()
        .and_then(|mut reply| reply.body_mut().read_json())
        .map_err(|err| match err {
            ureq::Error::StatusCode(401 | 403) => SIGN_IN,
            _ => UNAVAILABLE,
        })?;
    answer["usage"].as_object().ok_or(UNAVAILABLE)?;
    Ok(go_provider(&answer["usage"]))
}

fn go_provider(usage: &Value) -> Provider {
    let windows: Vec<_> = [
        ("rolling", "5 hours"),
        ("weekly", "Weekly"),
        ("monthly", "Monthly"),
    ]
    .into_iter()
    .filter_map(|(key, label)| {
        let limit = &usage[key];
        let percent = limit["percent"]
            .as_f64()
            .filter(|value| (0.0..=100.0).contains(value))?;
        let reset = &limit["resetsAt"];
        let resets_at_ms = reset
            .as_i64()
            .unwrap_or_else(|| reset.as_str().map_or(0, rfc3339_ms));
        Some(Window {
            label: label.into(),
            percent,
            resets_at_ms: resets_at_ms.max(0),
        })
    })
    .collect();
    Provider {
        plan: "Go".into(),
        empty: if windows.is_empty() {
            "No Go limits reported".into()
        } else {
            String::new()
        },
        windows,
        updated_ms: now_ms(),
        ..shell()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_go_from_the_console() {
        let response = json!({"data": {"go": {
            "rolling": {"percent": 0.6, "resetsAt": 1_790_000_000_000i64},
            "weekly": {"percent": 13, "resetsAt": 1_791_000_000_000i64},
            "monthly": {"percent": 40, "resetsAt": 1_792_000_000_000i64}
        }}});
        let provider = go_provider(&response["data"]["go"]);
        let labels: Vec<_> = provider
            .windows
            .iter()
            .map(|window| window.label.as_str())
            .collect();
        assert_eq!(labels, ["5 hours", "Weekly", "Monthly"]);
        assert_eq!(provider.windows[0].percent, 0.6);
        assert_eq!(provider.windows[0].resets_at_ms, 1_790_000_000_000);
    }

    #[test]
    fn parses_go_endpoint_and_ignores_bad_limits() {
        let response = json!({"usage": {
            "rolling": {"status": "rate-limited", "percent": 100, "resetsAt": "2026-11-29T18:00:00Z"},
            "weekly": {"percent": 101},
            "monthly": {"percent": "nope"}
        }});
        let provider = go_provider(&response["usage"]);
        assert_eq!(provider.windows.len(), 1);
        assert_eq!(provider.windows[0].percent, 100.0);
        assert_eq!(
            provider.windows[0].resets_at_ms,
            rfc3339_ms("2026-11-29T18:00:00Z")
        );
        assert!(go_provider(&json!({})).windows.is_empty());
    }

    #[test]
    fn accepts_only_go_keys_from_the_export() {
        let rows = json!([
            {"integrationID": "opencode", "value": {"type": "key", "key": "wrong"}},
            {"integrationID": "opencode-go", "value": {"type": "oauth", "key": "wrong"}},
            {"integrationID": "opencode-go", "value": {"type": "key", "key": "go"}}
        ]);
        assert_eq!(exported_go_key(&rows), Some("go"));
        assert_eq!(
            go_key(&json!({"type": "api", "key": "legacy"})),
            Some("legacy")
        );
    }
}
