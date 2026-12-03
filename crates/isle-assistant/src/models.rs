// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Which models each AI's plan allows, by their own names, and the plan, as each system reads them and keeps them in
//! models.json: Claude Code's cached catalog, Codex's `account/read` and `model/list`, `agy models`; when each is
//! looked at again (`due`); what is kept (`Saved`: the catalogs, every model's name once listed, the models an AI
//! refused, the stand-ins told of). Reading the files and starting the AIs is each system's own (isled's
//! models.rs, Isle for Windows' win/assistant/models.rs).

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::provider::{EFFORT, Provider};

/// Claude's aliases Isle offers, in order; never Fable (the user's decision).
pub const CLAUDE_ALIASES: [&str; 3] = ["opus", "sonnet", "haiku"];
/// Settings or a refused model asks again no sooner than this after the last look.
const ASKED_EVERY: Duration = Duration::from_secs(60);
/// A plan change seen in the usage: no sooner than this after the last look.
const PLAN_EVERY: Duration = Duration::from_secs(10 * 60);
/// As the assistant opens: agy's, Grok's and opencode's lists (they ask servers) at most this often, and
/// Codex's only if never.
const WARM_EVERY: Duration = Duration::from_secs(6 * 3600);
/// How long a model the AI refused stays out of Settings' list.
const REFUSED_FOR: i64 = 7 * 24 * 60 * 60 * 1000;

/// One AI's plan and the models it allows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Catalog {
    /// As the account has it ("Team", "Pro"); empty when it cannot be read (agy) or there is none (opencode).
    pub plan: String,
    /// What it answers with when Settings says "default" (empty: the CLI's own choice), and its name.
    pub default: String,
    pub default_name: String,
    pub models: Vec<Model>,
    pub checked_ms: i64,
}

/// A model as the CLI lists it: the id it takes and the name people see.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Model {
    pub id: String,
    pub name: String,
}

/// By provider id ("claude", "codex", "agy"): only those installed and signed in.
pub type Catalogs = BTreeMap<String, Catalog>;

impl Catalog {
    /// Whether the plan allows `model`: listed, or its default (empty: the CLI's own).
    pub fn allows(&self, model: &str) -> bool {
        model.is_empty() || model == self.default || self.models.iter().any(|m| m.id == model)
    }

    /// What it says, the time it was looked at aside: to tell whether it changed.
    pub fn signature(&self) -> String {
        let ids: Vec<&str> = self.models.iter().map(|m| m.id.as_str()).collect();
        format!("{}|{}|{}", self.plan, self.default, ids.join(","))
    }

    /// A listed model's name, or the default's.
    pub fn name_of(&self, id: &str) -> Option<&str> {
        let listed = self
            .models
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.name.as_str());
        listed.or((id == self.default).then_some(self.default_name.as_str()))
    }
}

/// Why its models are looked at; each has its own pace (see `due`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Settings opened (`RefreshModels`).
    Asked,
    /// The usage shows another plan than the catalog's.
    Plan,
    /// The assistant opens.
    Warm,
    /// The AI refused the model it was asked with.
    Refused,
}

/// What looking found.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    /// Not installed, or signed out: it is left out.
    Gone,
    Catalog(Catalog),
    /// Offline, or it failed: the last catalog stands.
    Failed,
}

/// What is kept in models.json.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub catalogs: Catalogs,
    /// Every model's name once listed ("codex/gpt-6-astra"), to name a pick the plan no longer has.
    pub names: BTreeMap<String, String>,
    /// Per provider, the pick last told as stood in for (see `tell`).
    pub switched: BTreeMap<String, String>,
    /// Per provider, the models it refused and when (ms): left out of its list for [`REFUSED_FOR`], then
    /// offered again (a plan may have changed meanwhile).
    pub refused: BTreeMap<String, BTreeMap<String, i64>>,
}

/// What the island is told of a model stood in for: (plan, picked, used), by their names.
pub type Switch = (String, String, String);

impl Saved {
    /// `provider` refused `model` at `now` (ms): left out of its list for a while (see [`Saved::refused`]).
    pub fn refuse(&mut self, provider: Provider, model: &str, now: i64) {
        if model.is_empty() {
            return;
        }
        self.refused
            .entry(provider.id().to_owned())
            .or_default()
            .insert(model.to_owned(), now);
    }

    /// Takes in what was found for `provider` at `now` (ms); whether its catalog changed.
    pub fn take(&mut self, provider: Provider, found: Found, now: i64) -> bool {
        let id = provider.id();
        let before = self.catalogs.get(id).cloned();
        match found {
            Found::Failed => return false,
            Found::Gone => {
                self.catalogs.remove(id);
            }
            Found::Catalog(mut catalog) => {
                // What it refused lately is not offered (its default stays: it answers when nothing else does).
                if let Some(refused) = self.refused.get_mut(id) {
                    refused.retain(|_, at| now - *at < REFUSED_FOR);
                    catalog
                        .models
                        .retain(|m| m.id == catalog.default || !refused.contains_key(&m.id));
                }
                // Claude's is read whenever asked: unchanged, it is not news.
                if let Some(before) = before.as_ref().filter(|_| provider == Provider::Claude)
                    && before.signature() == catalog.signature()
                {
                    catalog.checked_ms = before.checked_ms;
                }
                for model in &catalog.models {
                    let key = format!("{id}/{}", model.id);
                    self.names.insert(key, model.name.clone());
                }
                self.catalogs.insert(id.to_owned(), catalog);
            }
        }
        self.catalogs.get(id) != before.as_ref()
    }

    /// `model`'s name for `provider` ("Opus 5.5", "GPT-6-Astra"), as last listed; "" is its default.
    pub fn name(&self, provider: Provider, model: &str) -> String {
        let catalog = self.catalogs.get(provider.id());
        if let Some(name) = catalog
            .and_then(|c| c.name_of(model))
            .filter(|n| !n.is_empty())
        {
            return name.to_owned();
        }
        if model.is_empty() {
            return format!("{}’s default", provider.name());
        }
        let known = self.names.get(&format!("{}/{model}", provider.id()));
        known.cloned().unwrap_or_else(|| match provider {
            Provider::Claude => title_case(model),
            // "grok-4.6", never listed here: "Grok 4.6", as Grok names its models.
            Provider::Grok => title_case(&model.replace('-', " ")),
            _ => model.to_owned(),
        })
    }

    /// `provider` runs `used` instead of `instead_of` (`None`: what was picked). Told once per pick, and
    /// anew once it was allowed again in between.
    pub fn tell(
        &mut self,
        provider: Provider,
        instead_of: Option<&str>,
        used: &str,
    ) -> Option<Switch> {
        let tell = told(&mut self.switched, provider.id(), instead_of);
        let picked = instead_of.filter(|_| tell)?;
        // Refused though its plan lists it, or Fable (Isle's choice, not the plan's): no plan is named.
        let plan = self
            .catalogs
            .get(provider.id())
            .filter(|c| !c.allows(picked) && !is_fable(picked))
            .map(|c| c.plan.clone())
            .unwrap_or_default();
        Some((plan, self.name(provider, picked), self.name(provider, used)))
    }
}

/// Whether `instead_of` is news for `provider`, kept in `switched` (see `tell`).
fn told(switched: &mut BTreeMap<String, String>, provider: &str, instead_of: Option<&str>) -> bool {
    match instead_of {
        None => {
            switched.remove(provider);
            false
        }
        Some(picked) => {
            switched
                .insert(provider.to_owned(), picked.to_owned())
                .as_deref()
                != Some(picked)
        }
    }
}

/// What `provider` answers with when what was wanted cannot be: its catalog's default, else Claude's
/// Opus (never Fable), else the CLI's own.
pub fn fallback(provider: Provider, catalog: Option<&Catalog>) -> String {
    match catalog
        .map(|c| c.default.as_str())
        .filter(|d| !d.is_empty())
    {
        Some(default) => default.to_owned(),
        None if provider == Provider::Claude => "opus".into(),
        None => String::new(),
    }
}

/// Whether `model` is a Fable one, which Isle never uses.
pub fn is_fable(model: &str) -> bool {
    model.to_lowercase().contains("fable")
}

/// Whether to look at `provider`'s models now (`now`, ms), for `why`, last tried `since` ago (`None`: never).
pub fn due(
    provider: Provider,
    why: Why,
    catalog: Option<&Catalog>,
    since: Option<Duration>,
    now: i64,
) -> bool {
    let waited = |least: Duration| since.is_none_or(|since| since >= least);
    if provider == Provider::Claude {
        // A file of Claude Code's own: nothing to start, so whenever asked.
        return true;
    }
    match why {
        Why::Asked | Why::Refused => waited(ASKED_EVERY),
        Why::Plan => waited(PLAN_EVERY),
        Why::Warm => {
            let old = catalog.is_none_or(|c| {
                matches!(
                    provider,
                    Provider::Agy | Provider::Grok | Provider::Opencode | Provider::Pi
                ) && now - c.checked_ms >= i64::try_from(WARM_EVERY.as_millis()).unwrap_or(0)
            });
            old && waited(WARM_EVERY)
        }
    }
}

/// The plan of a Claude sign-in (`claudeAiOauth` in `.credentials.json`) and its account (`oauthAccount` in
/// `.claude.json`), as Claude Code names it ("Team", "Max"); empty without one.
pub fn claude_plan_of(sign_in: &Value, account: &Value) -> String {
    let named = ["plan_display_name", "planDisplayName"]
        .iter()
        .find_map(|key| {
            account[key]
                .as_str()
                .or(account["organization"][key].as_str())
        });
    if let Some(name) = named.filter(|name| !name.is_empty()) {
        return name.to_owned();
    }
    let text = |value: &Value| value.as_str().unwrap_or_default().to_lowercase();
    let mut kind = text(&sign_in["subscriptionType"]);
    if kind.is_empty() {
        kind = text(&account["organizationType"])
            .trim_start_matches("claude_")
            .to_owned();
    }
    // As Claude Code names them ("Claude Team"): no seat or usage tier.
    match kind.as_str() {
        "" => String::new(),
        "pro" => "Pro".into(),
        "max" => "Max".into(),
        "team" => "Team".into(),
        "enterprise" => "Enterprise".into(),
        other => title_case(other),
    }
}

/// The file name Claude Code caches its catalog in for organization `org`: `<orgUuid>-<hash>-cc.json` (another
/// organization's is another account's).
pub fn is_claude_catalog(file: &str, org: &str) -> bool {
    !org.is_empty() && file.starts_with(&format!("{org}-")) && file.ends_with("-cc.json")
}

/// Claude's aliases this plan has, each named as the model it means now ("opus": "Opus 5.5"), and the
/// account's default (Fable's stands as Opus). Without a catalog, the aliases by family name.
pub fn claude_catalog(cached: &Value, plan: String) -> Catalog {
    // As cached: `{catalog: {config, state}}`; as the server sends it, `model_selector_config: [{…}]`.
    let root = if cached["catalog"].is_object() {
        &cached["catalog"]
    } else {
        cached
    };
    let first = |key: &str| match &root[key] {
        Value::Array(items) => items.first().cloned().unwrap_or_default(),
        other => other.clone(),
    };
    let config = match first("config") {
        Value::Null => first("model_selector_config"),
        config => config,
    };
    let state = match first("state") {
        Value::Null => first("model_selector_state"),
        state => state,
    };
    let listed: Vec<&Value> = config["models"].as_array().into_iter().flatten().collect();
    let model = |id: &str| listed.iter().find(|m| m["id"] == id).copied();
    let family = |m: &Value| {
        m["runtime"]["family"]
            .as_str()
            .or(m["short_name"].as_str())
            .unwrap_or_default()
            .to_lowercase()
    };
    // What each alias means now: as the catalog says, else its family's newest main model.
    let targets: Vec<(&str, &Value)> = CLAUDE_ALIASES
        .iter()
        .filter_map(|alias| {
            let target = config["provider_alias_targets"][alias]["default"].as_str();
            let found = match target {
                Some(id) => model(id),
                None => listed
                    .iter()
                    .find(|m| m["section"] == "main" && family(m) == *alias)
                    .copied(),
            };
            Some((*alias, found?))
        })
        .collect();
    let name_of = |m: &Value| m["name"].as_str().unwrap_or_default().to_owned();
    let models: Vec<Model> = if listed.is_empty() {
        CLAUDE_ALIASES
            .iter()
            .map(|alias| Model {
                id: (*alias).into(),
                name: title_case(alias),
            })
            .collect()
    } else {
        targets
            .iter()
            .map(|(alias, m)| Model {
                id: (*alias).into(),
                name: name_of(m),
            })
            .collect()
    };
    let wanted = state["model"].as_str().unwrap_or_default();
    // "claude-opus-5-5[1m]" is Opus 5.5 with more context.
    let wanted = wanted.split('[').next().unwrap_or_default();
    let alias = |id: &str| targets.iter().find(|(_, m)| m["id"] == id);
    let (default, default_name) = if wanted.is_empty() {
        (String::new(), String::new())
    } else if is_fable(wanted) || model(wanted).is_some_and(|m| is_fable(&family(m))) {
        let opus = models.iter().find(|m| m.id == "opus");
        opus.map_or_else(Default::default, |m| (m.id.clone(), m.name.clone()))
    } else if let Some((alias, m)) = alias(wanted) {
        ((*alias).into(), name_of(m))
    } else {
        (
            wanted.to_owned(),
            model(wanted).map(name_of).unwrap_or_default(),
        )
    };
    Catalog {
        plan,
        default,
        default_name,
        models,
        checked_ms: 0,
    }
}

/// ChatGPT's plan as Codex names it ("prolite" is Pro, "pro" Pro (More)).
pub fn codex_plan(plan: &str) -> String {
    match plan.to_lowercase().as_str() {
        "free" => "Free".into(),
        "go" => "Go".into(),
        "plus" => "Plus".into(),
        "prolite" | "pro_lite" => "Pro".into(),
        "pro" => "Pro (More)".into(),
        "promax" | "pro_max" => "Pro (Max)".into(),
        "team" => "Team".into(),
        "business" => "Business".into(),
        "enterprise" => "Enterprise".into(),
        "edu" => "Edu".into(),
        other => title_case(other),
    }
}

/// Makes `wanted`, the model the user's own CLI uses (its config, or agy's settings by name), the catalog's
/// default when the catalog lists it, so Settings' "Default (…)" names the model a turn really uses. A model the
/// account doesn't have leaves the CLI's own default.
pub fn prefer(catalog: &mut Catalog, wanted: Option<&str>) {
    let Some(wanted) = wanted.map(str::trim).filter(|w| !w.is_empty()) else {
        return;
    };
    // agy keeps one model per effort; Isle lists each at medium, named without the effort.
    let medium = agy_medium(wanted);
    let named = wanted
        .trim_end_matches(" (Medium)")
        .trim_end_matches(" (medium)");
    let found = catalog.models.iter().find(|m| m.id == wanted).or_else(|| {
        catalog
            .models
            .iter()
            .find(|m| m.id == medium || m.name == wanted || m.name == named)
    });
    if let Some(model) = found {
        catalog.default.clone_from(&model.id);
        catalog.default_name.clone_from(&model.name);
    }
}

/// Codex's catalog from `account/read` and the pages of `model/list`: the models it shows, by name.
pub fn codex_catalog(account: &Value, pages: &[Value]) -> Catalog {
    let account = &account["account"];
    let plan = match account["planType"].as_str() {
        Some(plan) if !plan.is_empty() => codex_plan(plan),
        _ if account["type"] == "apiKey" => "API key".into(),
        _ => String::new(),
    };
    let mut catalog = Catalog {
        plan,
        ..Catalog::default()
    };
    let listed = pages
        .iter()
        .flat_map(|page| page["data"].as_array().into_iter().flatten());
    for model in listed.filter(|m| m["hidden"] != true) {
        let Some(id) = model["model"].as_str().or(model["id"].as_str()) else {
            continue;
        };
        let name = model["displayName"]
            .as_str()
            .filter(|n| !n.is_empty())
            .unwrap_or(id);
        if model["isDefault"] == true {
            catalog.default = id.to_owned();
            catalog.default_name = name.to_owned();
        }
        catalog.models.push(Model {
            id: id.to_owned(),
            name: name.to_owned(),
        });
    }
    catalog
}

/// The efforts agy puts at the end of a model's id ("gemini-4-argon-high"), each a model of its own.
const AGY_EFFORTS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// An agy model's id without its effort, and the effort: ("gemini-4-argon", "high").
fn agy_effort(id: &str) -> (&str, &str) {
    AGY_EFFORTS
        .iter()
        .find_map(|effort| Some((id.strip_suffix(effort)?.strip_suffix('-')?, *effort)))
        .unwrap_or((id, ""))
}

/// The medium of an agy model picked at another effort (a pick from before Isle offered medium only).
pub fn agy_medium(id: &str) -> String {
    match agy_effort(id) {
        (base, effort) if !effort.is_empty() => format!("{base}-{EFFORT}"),
        _ => id.to_owned(),
    }
}

/// agy's catalog from `agy models` (`id<TAB>name` lines); its plan cannot be read. Each model once, at medium
/// (where agy has it, else as listed), named without the effort; the first, agy's own first, is the default.
pub fn agy_catalog(listed: &str) -> Catalog {
    let listed: Vec<Model> = listed
        .lines()
        .filter_map(|line| {
            let (id, name) = line.split_once('\t')?;
            let (id, name) = (id.trim(), name.trim());
            (!id.is_empty() && !id.contains(char::is_whitespace)).then(|| Model {
                id: id.to_owned(),
                name: if name.is_empty() { id } else { name }.to_owned(),
            })
        })
        .collect();
    let mut models: Vec<Model> = Vec::new();
    for model in &listed {
        let (base, effort) = agy_effort(&model.id);
        let medium = format!("{base}-{EFFORT}");
        let has_medium = listed.iter().any(|m| m.id == medium);
        if !effort.is_empty() && has_medium && effort != EFFORT {
            continue;
        }
        // "Gemini 4 Argon (Medium)": the effort is the same for all, so it goes.
        let name = if effort == EFFORT {
            model
                .name
                .trim_end_matches(" (Medium)")
                .trim_end_matches(" (medium)")
                .to_owned()
        } else {
            model.name.clone()
        };
        models.push(Model {
            id: model.id.clone(),
            name,
        });
    }
    let (default, default_name) = models
        .first()
        .map(|m| (m.id.clone(), m.name.clone()))
        .unwrap_or_default();
    Catalog {
        default,
        default_name,
        models,
        ..Catalog::default()
    }
}

/// "opus" as "Opus", "gpt_5" as "Gpt 5".
pub fn title_case(text: &str) -> String {
    text.split(['_', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or(String::new(), |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_default_is_the_model_the_users_own_cli_uses() {
        let model = |id: &str, name: &str| Model {
            id: id.into(),
            name: name.into(),
        };
        let catalog = || Catalog {
            default: "gemini-4-neon-medium".into(),
            default_name: "Gemini 4 Neon".into(),
            models: vec![
                model("gemini-4-neon-medium", "Gemini 4 Neon"),
                model("gemini-4-argon-medium", "Gemini 4 Argon"),
                model("gemini-pro-orchestrator-g1-pro", "Orchestrator (Argon)"),
            ],
            ..Catalog::default()
        };
        // By name, as agy keeps it.
        let mut by_name = catalog();
        prefer(&mut by_name, Some("Orchestrator (Argon)"));
        assert_eq!(by_name.default, "gemini-pro-orchestrator-g1-pro");
        // By id at another effort: its medium.
        let mut by_effort = catalog();
        prefer(&mut by_effort, Some("gemini-4-argon-high"));
        assert_eq!(
            (by_effort.default.as_str(), by_effort.default_name.as_str()),
            ("gemini-4-argon-medium", "Gemini 4 Argon")
        );
        // Not on the account, or none: the CLI's own default stays.
        let mut missing = catalog();
        prefer(&mut missing, Some("gpt-5.3-codex-spark"));
        prefer(&mut missing, None);
        assert_eq!(missing.default, "gemini-4-neon-medium");
    }

    /// Claude Code's cached catalog for a Team account, as on 2026-10-26 (trimmed).
    fn claude_cached(default: &str) -> Value {
        let model = |id: &str, name: &str, section: &str, family: &str| {
            json!({"id": id, "name": name, "short_name": title_case(family), "section": section,
                "runtime": {"family": family}})
        };
        json!({"version": 2, "catalog": {"surface": "cc", "config": {"id": "cc", "models": [
            model("claude-opus-5-5", "Opus 5.5", "main", "opus"),
            model("claude-fable-5-1", "Fable 5.1", "main", "fable"),
            model("claude-sonnet-5-5", "Sonnet 5.5", "main", "sonnet"),
            model("claude-haiku-5-5", "Haiku 5.5", "main", "haiku"),
            model("claude-opus-5", "Opus 5", "overflow", "opus"),
            model("claude-sonnet-4-6", "Sonnet 4.6", "overflow", "sonnet")],
            "provider_alias_targets": {"fable": {"default": "claude-fable-5-1"},
                "haiku": {"default": "claude-haiku-5-5"}, "opus": {"default": "claude-opus-5-5"},
                "sonnet": {"default": "claude-sonnet-5-5"}}},
            "state": {"id": "cc", "model": default}}})
    }

    fn ids_and_names(catalog: &Catalog) -> Vec<(&str, &str)> {
        let models = catalog.models.iter();
        models.map(|m| (m.id.as_str(), m.name.as_str())).collect()
    }

    #[test]
    fn reads_claudes_catalog_without_fable() {
        let catalog = claude_catalog(&claude_cached("claude-opus-5-5"), "Team".into());
        assert_eq!(
            ids_and_names(&catalog),
            [
                ("opus", "Opus 5.5"),
                ("sonnet", "Sonnet 5.5"),
                ("haiku", "Haiku 5.5")
            ]
        );
        assert_eq!(
            (catalog.default.as_str(), catalog.default_name.as_str()),
            ("opus", "Opus 5.5")
        );
        assert_eq!(catalog.plan, "Team");
        // An account whose default is Fable runs with Opus.
        let fable = claude_catalog(&claude_cached("claude-fable-5-1[1m]"), String::new());
        assert_eq!(
            (fable.default.as_str(), fable.default_name.as_str()),
            ("opus", "Opus 5.5")
        );
        assert!(!fable.allows("fable") && fable.allows("sonnet") && fable.allows(""));
        // A default that is no alias's stays as it is.
        let older = claude_catalog(&claude_cached("claude-sonnet-4-6"), String::new());
        assert_eq!(older.default, "claude-sonnet-4-6");
        assert_eq!(older.default_name, "Sonnet 4.6");
        assert!(older.allows("claude-sonnet-4-6"));
    }

    #[test]
    fn reads_claudes_catalog_in_its_other_shapes() {
        // As the server sends it, and from a Claude Code that kept no alias targets.
        let cached = claude_cached("claude-haiku-5-5");
        let mut config = cached["catalog"]["config"].clone();
        config
            .as_object_mut()
            .unwrap()
            .remove("provider_alias_targets");
        let sent = json!({"model_selector_config": [config],
            "model_selector_state": [cached["catalog"]["state"]]});
        let catalog = claude_catalog(&sent, String::new());
        assert_eq!(
            ids_and_names(&catalog),
            [
                ("opus", "Opus 5.5"),
                ("sonnet", "Sonnet 5.5"),
                ("haiku", "Haiku 5.5")
            ]
        );
        assert_eq!(catalog.default, "haiku");
        // No catalog at all: the aliases by family name, Claude Code's own default.
        let none = claude_catalog(&Value::Null, "API key".into());
        assert_eq!(
            ids_and_names(&none),
            [("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku")]
        );
        assert_eq!(none.default, "");
        // Only this organization's cached catalog is its.
        let org = "9f1c2d3e-0000-4000-8000-000000000001";
        assert!(is_claude_catalog(&format!("{org}-a1b2c3-cc.json"), org));
        assert!(!is_claude_catalog(&format!("{org}-a1b2c3-web.json"), org));
        assert!(!is_claude_catalog("other-a1b2c3-cc.json", org));
        assert!(!is_claude_catalog("-a1b2c3-cc.json", ""));
    }

    #[test]
    fn names_claudes_plans_as_the_account_has_them() {
        let plan = |kind: &str, tier: &str, account: Value| {
            claude_plan_of(
                &json!({"subscriptionType": kind, "rateLimitTier": tier}),
                &account,
            )
        };
        assert_eq!(plan("pro", "default_claude_pro", Value::Null), "Pro");
        // Claude Code says "Claude Max" and "Claude Team" whatever the usage tier or seat.
        assert_eq!(plan("max", "default_claude_max_20x", Value::Null), "Max");
        let team = json!({"seatTier": "team_tier_1", "organizationType": "claude_team"});
        assert_eq!(plan("team", "default_claude_max_5x", team), "Team");
        assert_eq!(plan("enterprise", "", Value::Null), "Enterprise");
        // The account's own words win; without a sign-in's word, its organization's kind.
        let named = json!({"organization": {"plan_display_name": "Team Plus"}});
        assert_eq!(plan("team", "", named), "Team Plus");
        let only_account = json!({"organizationType": "claude_team"});
        assert_eq!(plan("", "", only_account), "Team");
        assert_eq!(plan("", "", Value::Null), "");
    }

    #[test]
    fn reads_codexs_models_and_plan() {
        let model = |id: &str, name: &str, default: bool, hidden: bool| {
            json!({"id": id, "model": id, "displayName": name, "hidden": hidden, "isDefault": default,
                "upgrade": null, "supportedReasoningEfforts": []})
        };
        let pages = [
            json!({"data": [model("gpt-6.1-sol", "GPT-6.1-Sol", true, false),
                model("gpt-6-astra", "GPT-6-Astra", false, false)], "nextCursor": "2"}),
            json!({"data": [model("gpt-5.6-luna", "GPT-5.6-Luna", false, false),
                model("codex-auto-review", "Auto review", false, true)], "nextCursor": null}),
        ];
        let account = json!({"account": {"type": "chatgpt", "planType": "prolite"}});
        let catalog = codex_catalog(&account, &pages);
        assert_eq!(catalog.plan, "Pro");
        assert_eq!(
            ids_and_names(&catalog),
            [
                ("gpt-6.1-sol", "GPT-6.1-Sol"),
                ("gpt-6-astra", "GPT-6-Astra"),
                ("gpt-5.6-luna", "GPT-5.6-Luna")
            ]
        );
        assert_eq!(
            (catalog.default.as_str(), catalog.default_name.as_str()),
            ("gpt-6.1-sol", "GPT-6.1-Sol")
        );
        let api_key = json!({"account": {"type": "apiKey"}});
        assert_eq!(codex_catalog(&api_key, &[]).plan, "API key");
        let names: Vec<String> = [
            "free", "go", "plus", "prolite", "pro", "promax", "team", "business",
        ]
        .into_iter()
        .map(codex_plan)
        .collect();
        assert_eq!(
            names,
            [
                "Free",
                "Go",
                "Plus",
                "Pro",
                "Pro (More)",
                "Pro (Max)",
                "Team",
                "Business"
            ]
        );
        assert_eq!(
            (codex_plan("enterprise"), codex_plan("edu")),
            ("Enterprise".into(), "Edu".into())
        );
    }

    #[test]
    fn reads_agys_models() {
        let listed = "gemini-3.8-flash-high\tGemini 3.8 Flash (High)\n\
                      gemini-3.8-flash-low\tGemini 3.8 Flash (Low)\n\
                      claude-sonnet-4-6\tClaude Sonnet 4.6 (Thinking)\n\
                      Fetching available models...\n\
                      gpt-oss-120b-medium\t\n";
        let catalog = agy_catalog(listed);
        // A model with no medium stays at each effort it has; the first listed is the default.
        assert_eq!(
            ids_and_names(&catalog),
            [
                ("gemini-3.8-flash-high", "Gemini 3.8 Flash (High)"),
                ("gemini-3.8-flash-low", "Gemini 3.8 Flash (Low)"),
                ("claude-sonnet-4-6", "Claude Sonnet 4.6 (Thinking)"),
                ("gpt-oss-120b-medium", "gpt-oss-120b-medium")
            ]
        );
        assert_eq!(
            (catalog.plan.as_str(), catalog.default.as_str()),
            ("", "gemini-3.8-flash-high")
        );
    }

    #[test]
    fn offers_each_agy_model_once_at_medium() {
        let listed = "gemini-4-argon-medium\tGemini 4 Argon (Medium)\n\
                      gemini-4-argon-high\tGemini 4 Argon (High)\n\
                      gemini-4-argon-low\tGemini 4 Argon (Low)\n\
                      claude-opus-5-5-low\tClaude Opus 5.5 (Low)\n\
                      claude-opus-5-5-medium\tClaude Opus 5.5 (Medium)\n\
                      claude-opus-5-5-high\tClaude Opus 5.5 (High)\n\
                      gpt-oss-120b-medium\tGPT-OSS 120B (Medium)\n";
        let catalog = agy_catalog(listed);
        assert_eq!(
            ids_and_names(&catalog),
            [
                ("gemini-4-argon-medium", "Gemini 4 Argon"),
                ("claude-opus-5-5-medium", "Claude Opus 5.5"),
                ("gpt-oss-120b-medium", "GPT-OSS 120B")
            ]
        );
        assert_eq!(
            (catalog.default.as_str(), catalog.default_name.as_str()),
            ("gemini-4-argon-medium", "Gemini 4 Argon")
        );
        // A pick from before, at another effort: its medium.
        assert_eq!(agy_medium("gemini-4-argon-high"), "gemini-4-argon-medium");
        assert_eq!(agy_medium("claude-opus-5-5-low"), "claude-opus-5-5-medium");
        assert_eq!(agy_medium("claude-sonnet-4-6"), "claude-sonnet-4-6");
    }

    #[test]
    fn tells_of_a_stand_in_once_per_pick() {
        let mut switched = BTreeMap::new();
        assert!(told(&mut switched, "codex", Some("gpt-6-astra")));
        assert!(!told(&mut switched, "codex", Some("gpt-6-astra")));
        // Another pick is news; so is the same one after it was allowed again.
        assert!(told(&mut switched, "codex", Some("gpt-6-sol")));
        assert!(!told(&mut switched, "codex", None));
        assert!(told(&mut switched, "codex", Some("gpt-6-sol")));
        assert!(told(&mut switched, "claude", Some("opus")));
    }

    #[test]
    fn a_stand_in_is_told_by_names_with_the_plan_that_lacks_it() {
        let mut saved = Saved::default();
        let listed = Catalog {
            plan: "Plus".into(),
            default: "gpt-6.1-sol".into(),
            default_name: "GPT-6.1-Sol".into(),
            models: vec![Model {
                id: "gpt-6.1-sol".into(),
                name: "GPT-6.1-Sol".into(),
            }],
            checked_ms: 1,
        };
        // Named once from an older list, on Pro.
        saved
            .names
            .insert("codex/gpt-6-astra".into(), "GPT-6-Astra".into());
        assert!(saved.take(Provider::Codex, Found::Catalog(listed.clone()), 5));
        assert!(!saved.take(Provider::Codex, Found::Failed, 6));
        assert_eq!(
            saved.tell(Provider::Codex, Some("gpt-6-astra"), "gpt-6.1-sol"),
            Some(("Plus".into(), "GPT-6-Astra".into(), "GPT-6.1-Sol".into()))
        );
        assert_eq!(
            saved.tell(Provider::Codex, Some("gpt-6-astra"), "gpt-6.1-sol"),
            None
        );
        // Refused though listed: no plan is blamed, and it is left out a while (never its default).
        saved.refuse(Provider::Codex, "gpt-6.1-sol", 10);
        saved.refuse(Provider::Codex, "gpt-5.6-luna", 10);
        let more = Catalog {
            models: vec![
                listed.models[0].clone(),
                Model {
                    id: "gpt-5.6-luna".into(),
                    name: "GPT-5.6-Luna".into(),
                },
            ],
            ..listed
        };
        // The one it refused is left out: the list is as it was.
        assert!(!saved.take(Provider::Codex, Found::Catalog(more.clone()), 20));
        assert_eq!(saved.catalogs["codex"].models.len(), 1);
        assert_eq!(
            saved.tell(Provider::Codex, Some("gpt-5.6-luna"), ""),
            Some((
                "Plus".into(),
                "gpt-5.6-luna".into(),
                "Codex’s default".into()
            ))
        );
        // A week on, offered again.
        assert!(saved.take(Provider::Codex, Found::Catalog(more), 20 + REFUSED_FOR));
        assert_eq!(saved.catalogs["codex"].models.len(), 2);
        // Signed out: gone.
        assert!(saved.take(Provider::Codex, Found::Gone, 30));
        assert!(saved.catalogs.is_empty());
        assert_eq!(saved.name(Provider::Claude, "opus"), "Opus");
    }

    #[test]
    fn looks_again_only_as_often_as_each_reason_allows() {
        let minutes = |m: u64| Some(Duration::from_secs(m * 60));
        let now = 100 * 3_600_000;
        let fresh = Catalog {
            checked_ms: now - 3_600_000,
            ..Catalog::default()
        };
        let stale = Catalog {
            checked_ms: now - 7 * 3_600_000,
            ..Catalog::default()
        };
        // Claude's own file: whenever.
        assert!(due(
            Provider::Claude,
            Why::Warm,
            Some(&fresh),
            minutes(0),
            now
        ));
        assert!(due(Provider::Codex, Why::Asked, None, None, now));
        assert!(!due(
            Provider::Codex,
            Why::Asked,
            None,
            Some(Duration::from_secs(5)),
            now
        ));
        assert!(!due(Provider::Codex, Why::Plan, None, minutes(5), now));
        assert!(due(Provider::Codex, Why::Plan, None, minutes(10), now));
        // Opening the assistant: agy's list every 6 hours, Codex's only when there is none.
        assert!(!due(Provider::Agy, Why::Warm, Some(&fresh), None, now));
        assert!(due(Provider::Agy, Why::Warm, Some(&stale), None, now));
        assert!(!due(
            Provider::Agy,
            Why::Warm,
            Some(&stale),
            minutes(30),
            now
        ));
        assert!(!due(Provider::Codex, Why::Warm, Some(&stale), None, now));
        assert!(due(Provider::Codex, Why::Warm, None, None, now));
    }
}
