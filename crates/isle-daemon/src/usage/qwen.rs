// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Quota for the Alibaba Cloud plans used in Qwen Code, via the Bailian CLI's Console sign-in.

use std::path::PathBuf;

use serde_json::Value;
use tokio::process::Command;

use super::{Provider, Window, run_quota_cli};
use crate::clock::now_ms;

const UNAVAILABLE: &str = "Could not read the Qwen Code quota";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    Token,
    Coding,
}

impl Plan {
    fn command(self) -> &'static str {
        match self {
            Self::Token => "token-plan",
            Self::Coding => "coding-plan",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Token => "Token Plan",
            Self::Coding => "Coding Plan",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Site {
    China,
    International,
}

impl Site {
    fn console(self) -> (&'static str, &'static str) {
        match self {
            Self::China => ("domestic", "cn-beijing"),
            Self::International => ("international", "ap-southeast-1"),
        }
    }

    /// The Aliyun OAuth sign-in, which `bl` renews by itself: a `--console` one is a bare token that the Console
    /// stops taking after a day, so the card would ask to sign in again every day.
    fn login_hint(self) -> &'static str {
        match self {
            Self::China => "Sign in with bl auth login --oauth to see this quota.",
            Self::International => {
                "Sign in with bl auth login --oauth --console-site international to see this quota."
            }
        }
    }
}

pub(super) fn read() -> Option<Result<Provider, &'static str>> {
    let home = dirs::home_dir()?;
    let qwen = std::env::var_os("QWEN_HOME")
        .filter(|path| !path.is_empty())
        .map_or_else(|| home.join(".qwen"), PathBuf::from);
    let settings = std::fs::read(qwen.join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .unwrap_or_default();
    let configured = configured_plan(&settings).or_else(|| {
        std::env::var("OPENAI_BASE_URL")
            .ok()
            .as_deref()
            .and_then(plan_at)
    });
    if let Some((plan, site)) = configured {
        return Some(read_plan(plan, site));
    }
    qwen.join("subscription_credentials.json")
        .is_file()
        .then(|| {
            Ok(Provider {
                plan: "Qwen Subscription".into(),
                empty: "Qwen Code does not expose quota for this subscription".into(),
                ..shell()
            })
        })
}

pub(super) fn shell() -> Provider {
    Provider {
        id: "qwen".into(),
        name: "Qwen Code".into(),
        ..Provider::default()
    }
}

fn configured_plan(settings: &Value) -> Option<(Plan, Site)> {
    let providers = settings["modelProviders"]["openai"].as_array()?;
    let active = settings["model"]["name"].as_str().unwrap_or_default();
    let active_plan = match active.split_once('/').map(|(prefix, _)| prefix) {
        Some("token-plan") => Some(Plan::Token),
        Some("coding-plan") => Some(Plan::Coding),
        _ => None,
    };
    let configured = providers.iter().filter_map(|entry| {
        let plan = plan_at(entry["baseUrl"].as_str()?)?;
        Some((entry["id"].as_str(), plan))
    });
    configured
        .clone()
        .find_map(|(id, plan)| (id == Some(active) || active_plan == Some(plan.0)).then_some(plan))
        .or_else(|| configured.map(|(_, plan)| plan).next())
}

fn plan_at(url: &str) -> Option<(Plan, Site)> {
    let host = url.strip_prefix("https://")?.split('/').next()?;
    match host {
        "token-plan.ap-southeast-1.maas.aliyuncs.com" => Some((Plan::Token, Site::International)),
        "token-plan.cn-beijing.maas.aliyuncs.com" => Some((Plan::Token, Site::China)),
        "coding-intl.dashscope.aliyuncs.com" => Some((Plan::Coding, Site::International)),
        "coding.dashscope.aliyuncs.com" => Some((Plan::Coding, Site::China)),
        _ => None,
    }
}

fn read_plan(plan: Plan, site: Site) -> Result<Provider, &'static str> {
    let empty = |message: &str| Provider {
        plan: plan.label().into(),
        empty: message.into(),
        ..shell()
    };
    let Some(bl) = find_bl() else {
        return Ok(empty("Install the Bailian CLI (bl) to see this quota."));
    };
    let (site_name, region) = site.console();
    let mut command = Command::new(bl);
    command
        .args([
            "usage",
            plan.command(),
            "--console-site",
            site_name,
            "--console-region",
            region,
            "--output",
            "json",
            "--timeout",
            "8",
            "--quiet",
            "--biz-from",
            "isle",
        ])
        .env("BAILIAN_CALLER_TYPE", "script")
        .env("BAILIAN_CALLER_NAME", "codex");
    let output = run_quota_cli(&mut command).map_err(|_| UNAVAILABLE)?;
    if !output.status.success() {
        let auth_required = output.status.code() == Some(3)
            && [&output.stderr, &output.stdout]
                .into_iter()
                .filter_map(|bytes| serde_json::from_slice::<Value>(bytes).ok())
                .any(|error| error["error"]["code"] == 3);
        return if auth_required {
            Ok(empty(site.login_hint()))
        } else {
            Err(UNAVAILABLE)
        };
    }
    let value: Value = serde_json::from_slice(&output.stdout).map_err(|_| UNAVAILABLE)?;
    let windows = windows(plan, &value);
    if windows.is_empty() {
        if (plan == Plan::Token && value["hasQuotaData"] == false)
            || (plan == Plan::Coding && value.as_object().is_some_and(|value| value.is_empty()))
        {
            return Ok(empty("No active quota reported for this account."));
        }
        return Err(UNAVAILABLE);
    }
    Ok(Provider {
        plan: plan.label().into(),
        windows,
        updated_ms: now_ms(),
        ..shell()
    })
}

fn find_bl() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("bl"))
        .find(|program| program.is_file())
}

fn windows(plan: Plan, value: &Value) -> Vec<Window> {
    let entries = match plan {
        Plan::Token => [
            ("per5Hour", "5 hours"),
            ("per1Week", "Weekly"),
            ("per1Month", "Monthly"),
        ],
        Plan::Coding => [
            ("per5Hour", "5 hours"),
            ("perWeek", "Weekly"),
            ("perBillMonth", "Monthly"),
        ],
    };
    entries
        .into_iter()
        .filter_map(|(key, label)| {
            let (percent, reset) = match plan {
                Plan::Token => (
                    value[format!("{key}Percentage")].as_f64(),
                    value[format!("{key}ResetTime")].as_i64(),
                ),
                Plan::Coding => (
                    value[key]["percentage"].as_f64(),
                    value[key]["resetTime"].as_i64(),
                ),
            };
            let percent = percent.filter(|ratio| (0.0..=1.0).contains(ratio))? * 100.0;
            Some(Window {
                label: label.into(),
                percent,
                resets_at_ms: reset.unwrap_or(0).max(0),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_the_international_token_plan_configured_in_qwen_code() {
        let settings = json!({
            "model": {"name": "token-plan/qwen4-max"},
            "modelProviders": {"openai": [
                {"id": "older", "baseUrl": "https://coding.dashscope.aliyuncs.com/v1"},
                {"id": "qwen3.8-max", "baseUrl": "https://token-plan.ap-southeast-1.maas.aliyuncs.com/v1"}
            ]}
        });
        assert_eq!(
            configured_plan(&settings),
            Some((Plan::Token, Site::International))
        );
        assert_eq!(
            plan_at("https://token-plan.cn-beijing.maas.aliyuncs.com/v1"),
            Some((Plan::Token, Site::China))
        );
        assert_eq!(
            plan_at("https://coding-intl.dashscope.aliyuncs.com/v1"),
            Some((Plan::Coding, Site::International))
        );
        assert_eq!(
            plan_at("https://coding-intl.dashscope.aliyuncs.com.example/v1"),
            None
        );
    }

    #[test]
    fn asks_for_the_sign_in_that_renews_itself() {
        for site in [Site::China, Site::International] {
            assert!(site.login_hint().contains("bl auth login --oauth"));
            assert!(!site.login_hint().contains("--console "));
        }
        assert!(
            Site::International
                .login_hint()
                .contains("--console-site international")
        );
    }

    #[test]
    fn reads_token_plan_monthly_quota() {
        let result = windows(
            Plan::Token,
            &json!({
                "per1MonthPercentage": 0.25, "per1MonthResetTime": 1_790_000_000_000i64,
                "hasQuotaData": true
            }),
        );
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].label, "Monthly");
        assert_eq!(result[0].percent, 25.0);
        assert_eq!(result[0].resets_at_ms, 1_790_000_000_000);
        assert!(windows(Plan::Token, &json!({"hasQuotaData": false})).is_empty());
    }

    #[test]
    fn reads_coding_plan_quota_without_inventing_missing_windows() {
        let result = windows(
            Plan::Coding,
            &json!({
                "per5Hour": {"percentage": 0.5, "resetTime": -5},
                "perWeek": {"percentage": 1.1},
                "perBillMonth": {"percentage": 0, "resetTime": 1_790_000_000_000i64}
            }),
        );
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].percent, 50.0);
        assert_eq!(result[0].resets_at_ms, 0);
        assert_eq!(result[1].percent, 0.0);
    }
}
