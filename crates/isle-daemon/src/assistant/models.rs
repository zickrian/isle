// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Which models each AI's plan allows, by their own names, and the plan: Claude Code's cached catalog,
//! Codex's `model/list`, `agy models`, `grok models`, `opencode models`. Looked at only when due (see `due`);
//! kept in models.json. What every system reads and keeps alike is the shared crate's (`isle_assistant::models`);
//! here are the files and programs isled reads them from, and the lists only isled has (Grok, opencode, Pi).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use log::warn;
use serde_json::Value;
use tokio::sync::mpsc;
use zbus::object_server::InterfaceRef;

pub use isle_assistant::models::{
    CLAUDE_ALIASES, Catalog, Catalogs, Model, Switch, Why, agy_medium, codex_plan, fallback,
    is_fable,
};
use isle_assistant::models::{
    Found, Saved, agy_catalog, claude_catalog, claude_plan_of, codex_catalog, due,
    is_claude_catalog, prefer, title_case,
};

use super::AssistantService;
use super::brain::{Installed, Provider};
use crate::clock::now_ms;
use crate::store::Store;

const CODEX_TIMEOUT: Duration = Duration::from_secs(30);
const AGY_TIMEOUT: Duration = Duration::from_secs(20);
const GROK_TIMEOUT: Duration = Duration::from_secs(30);
const OPENCODE_TIMEOUT: Duration = Duration::from_secs(30);
const PI_TIMEOUT: Duration = Duration::from_secs(30);

/// `provider` refused `model`: left out of its list for a while (see [`Saved::refused`]); its list is looked
/// at again by the caller.
pub fn refused(provider: Provider, model: &str) {
    // Unit tests refuse models too: they must not write the user's own models.json.
    if model.is_empty() || cfg!(test) {
        return;
    }
    let mut shared = shared();
    shared.saved.refuse(provider, model, now_ms());
    shared.store.save(&shared.saved);
}

/// The catalogs and the plan looks in progress, behind one lock.
struct Shared {
    saved: Saved,
    store: Store<Saved>,
    /// The plan the usage read saw last, per AI, until a look for it runs (see `run`).
    plan_pending: HashMap<&'static str, String>,
    /// The plan a look ran for last, per AI: not looked at again for it, even if looking failed.
    plan_looked: HashMap<&'static str, String>,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(|| {
    let mut store = Store::new("models");
    Mutex::new(Shared {
        saved: store.load(),
        store,
        plan_pending: HashMap::new(),
        plan_looked: HashMap::new(),
    })
});

/// Where `refresh` hands its requests to `run`.
static REQUESTS: OnceLock<mpsc::UnboundedSender<(Provider, Why)>> = OnceLock::new();

/// Locks the shared state, carrying on past a panic that poisoned it.
fn shared() -> MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Every catalog as last found.
pub fn current() -> Catalogs {
    shared().saved.catalogs.clone()
}

/// The `Models` property: JSON `{claude: {plan, default, default_name, models: [{id, name}], checked_ms}, …}`.
pub fn json() -> String {
    serde_json::to_string(&shared().saved.catalogs).unwrap_or_else(|_| "{}".into())
}

/// Asks `run` to look at `providers`' models again, in the background, as `why` allows.
pub fn refresh(providers: &[Provider], why: Why) {
    if let Some(requests) = REQUESTS.get() {
        for provider in providers {
            requests.send((*provider, why)).ok();
        }
    }
}

/// Whether the AI assistant is turned on in Settings (see `plan_seen`).
static ASSISTANT_ON: AtomicBool = AtomicBool::new(true);

/// The assistant turned on or off in Settings: off, no AI is started to list its models for a plan.
pub fn set_assistant_on(on: bool) {
    ASSISTANT_ON.store(on, Ordering::Relaxed);
}

/// The usage read `provider`'s plan: if it differs from the catalog's, the models are looked at again.
/// Only for a catalog already listed, so no AI is started while the assistant is unused or off.
pub fn plan_seen(provider: &str, plan: &str) {
    let Some(provider) = Provider::from_id(provider) else {
        return;
    };
    if !ASSISTANT_ON.load(Ordering::Relaxed) {
        return;
    }
    let mut shared = shared();
    let other = shared
        .saved
        .catalogs
        .get(provider.id())
        .is_some_and(|c| c.plan != plan);
    // A look that ran for this plan (failed, or the CLI names the plan otherwise) is not asked for again.
    let looked = shared
        .plan_looked
        .get(provider.id())
        .is_some_and(|last| last == plan);
    if plan.is_empty() || !other || looked {
        return;
    }
    shared.plan_pending.insert(provider.id(), plan.to_owned());
    drop(shared);
    refresh(&[provider], Why::Plan);
}

/// `provider` runs `used` instead of `instead_of` (`None`: what was picked). Told once per pick, and
/// anew once it was allowed again in between.
pub fn tell(provider: Provider, instead_of: Option<&str>, used: &str) -> Option<Switch> {
    let mut shared = shared();
    let before = shared.saved.switched.clone();
    let switch = shared.saved.tell(provider, instead_of, used);
    if shared.saved.switched != before {
        let shared = &*shared;
        shared.store.save(&shared.saved);
    }
    switch
}

/// Looks at the models as `refresh` asks, one AI at a time, and publishes what changed (`Models`).
pub async fn run(iface: InterfaceRef<AssistantService>) {
    let (sender, mut requests) = mpsc::unbounded_channel();
    if REQUESTS.set(sender).is_err() {
        return;
    }
    let mut tried: HashMap<&'static str, Instant> = HashMap::new();
    while let Some((provider, why)) = requests.recv().await {
        let catalog = current().remove(provider.id());
        let since = tried.get(provider.id()).map(Instant::elapsed);
        if !due(provider, why, catalog.as_ref(), since, now_ms()) {
            continue;
        }
        tried.insert(provider.id(), Instant::now());
        // Any look counts for the plan the usage saw: it is not asked for again.
        {
            let mut shared = shared();
            if let Some(plan) = shared.plan_pending.remove(provider.id()) {
                shared.plan_looked.insert(provider.id(), plan);
            }
        }
        let found = read(provider).await;
        if !shared().update(provider, found) {
            continue;
        }
        let service = iface.get().await;
        if let Err(err) = service.models_changed(iface.signal_emitter()).await {
            warn!("could not publish the AIs' models: {err}");
        }
    }
}

impl Shared {
    /// Takes in what was found for `provider`; whether `Models` changed.
    fn update(&mut self, provider: Provider, found: Found) -> bool {
        let changed = self.saved.take(provider, found, now_ms());
        if changed {
            self.store.save(&self.saved);
        }
        changed
    }
}

/// `provider`'s plan and models now.
async fn read(provider: Provider) -> Found {
    // opencode answers with OpenCode's free models signed in or not.
    let usable = provider == Provider::Opencode || provider.signed_in();
    let Some(program) = provider.program().filter(|_| usable) else {
        return Found::Gone;
    };
    let read = match provider {
        Provider::Claude => tokio::task::spawn_blocking(read_claude)
            .await
            .map_err(anyhow::Error::from),
        Provider::Codex => {
            tokio::time::timeout(CODEX_TIMEOUT, super::codex::Codex::models(&program))
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("no answer in time")))
                .map(|(account, pages)| {
                    let mut catalog = codex_catalog(&account, &pages);
                    prefer(&mut catalog, super::codex::user_model().as_deref());
                    catalog
                })
        }
        Provider::Agy => tokio::time::timeout(AGY_TIMEOUT, super::agy::models(&program))
            .await
            .unwrap_or_else(|_| Err(anyhow::anyhow!("no answer in time")))
            .map(|listed| {
                let mut catalog = agy_catalog(&listed);
                prefer(&mut catalog, super::agy::user_model().as_deref());
                catalog
            }),
        Provider::Grok => tokio::time::timeout(GROK_TIMEOUT, super::grok::models(&program))
            .await
            .unwrap_or_else(|_| Err(anyhow::anyhow!("no answer in time")))
            .map(|(listed, cache, settings)| {
                let mut catalog = grok_catalog(&listed, &cache, &settings);
                prefer(&mut catalog, super::grok::user_model().as_deref());
                catalog
            }),
        Provider::Opencode => {
            let listed = tokio::time::timeout(OPENCODE_TIMEOUT, super::opencode::models(&program))
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("no answer in time")));
            let plan = tokio::task::spawn_blocking(super::opencode::plan)
                .await
                .unwrap_or("Free models");
            // Go's own list, for a Go plan only: a model Go dropped is not offered though opencode lists it.
            let go = match (&listed, plan) {
                (Ok(_), "OpenCode Go") => super::opencode::go_models().await,
                _ => None,
            };
            // Signed in to OpenAI with ChatGPT, opencode can use only what Codex lists for that account.
            let chatgpt = tokio::task::spawn_blocking(super::opencode::chatgpt_sign_in)
                .await
                .unwrap_or(false);
            let codex: Option<Vec<String>> = chatgpt
                .then(|| current().remove(Provider::Codex.id()))
                .flatten()
                .map(|codex| codex.models.into_iter().map(|m| m.id).collect())
                .filter(|ids: &Vec<String>| !ids.is_empty());
            listed.map(|listed| {
                opencode_catalog(
                    &listed,
                    &super::opencode::preferred(),
                    plan,
                    go.as_deref(),
                    codex.as_deref(),
                )
            })
        }
        Provider::Pi => {
            let listed = tokio::time::timeout(PI_TIMEOUT, super::pi::models(&program))
                .await
                .unwrap_or_else(|_| Err(anyhow::anyhow!("no answer in time")));
            // Signed in to ChatGPT in Pi (its openai-codex provider), Pi can use only what Codex lists for that
            // account: the rest it lists are refused ("not supported when using Codex with a ChatGPT account").
            let codex: Option<Vec<String>> = current()
                .remove(Provider::Codex.id())
                .map(|codex| codex.models.into_iter().map(|m| m.id).collect())
                .filter(|ids: &Vec<String>| !ids.is_empty());
            listed.map(|listed| {
                pi_catalog(
                    &listed,
                    super::pi::user_model().as_deref(),
                    codex.as_deref(),
                )
            })
        }
    };
    match read {
        Ok(catalog) if !catalog.models.is_empty() => Found::Catalog(Catalog {
            checked_ms: now_ms(),
            ..catalog
        }),
        Ok(_) => {
            warn!("{} listed no models", provider.name());
            Found::Failed
        }
        Err(err) => {
            warn!("could not list {}'s models: {err:#}", provider.name());
            Found::Failed
        }
    }
}

/// Null when the file is missing or not JSON.
fn read_json(path: &std::path::Path) -> Value {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Claude's plan as its sign-in says and Claude Code names it ("Team", "Max"); empty without one.
pub fn claude_plan() -> String {
    let credentials = read_json(&super::claude::config_dir().join(".credentials.json"));
    let state = read_json(&super::claude::state_file());
    claude_plan_of(&credentials["claudeAiOauth"], &state["oauthAccount"])
}

/// Claude's catalog as Claude Code keeps it for the account signed in, else its aliases by family name.
fn read_claude() -> Catalog {
    let state = read_json(&super::claude::state_file());
    let plan = if super::claude::uses_api_key() {
        "API key".to_owned()
    } else {
        let credentials = read_json(&super::claude::config_dir().join(".credentials.json"));
        match claude_plan_of(&credentials["claudeAiOauth"], &state["oauthAccount"]) {
            plan if plan.is_empty() => "API key".to_owned(),
            plan => plan,
        }
    };
    // `<orgUuid>-<hash>-cc.json`, the newest for this organization: another one is another account's.
    let org = state["oauthAccount"]["organizationUuid"]
        .as_str()
        .filter(|org| !org.is_empty() && plan != "API key");
    let dir = super::claude::config_dir().join("cache/model-catalog");
    let cached = org.and_then(|org| {
        let modified =
            |path: &std::path::PathBuf| std::fs::metadata(path).and_then(|m| m.modified()).ok();
        std::fs::read_dir(&dir)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                is_claude_catalog(&name, org)
            })
            .max_by_key(modified)
    });
    claude_catalog(
        &cached.map(|path| read_json(&path)).unwrap_or_default(),
        plan,
    )
}

/// `grok models` ("* grok-4.7 (default)", "- grok-4.6"), named from its cache, with the plan its
/// settings cache names ("Free", "SuperGrok").
fn grok_catalog(listed: &str, cache: &Value, settings: &Value) -> Catalog {
    let mut catalog = Catalog::default();
    for line in listed.lines().map(str::trim) {
        // "* grok-4.7 (default)", "- grok-4.6", or another bullet a newer Grok may use.
        let Some(rest) = ['*', '-', '•']
            .iter()
            .find_map(|bullet| line.strip_prefix(*bullet))
            .map(str::trim_start)
        else {
            continue;
        };
        let (id, default) = match rest.strip_suffix(" (default)") {
            Some(id) => (id.trim(), true),
            None => (rest.trim(), false),
        };
        if id.is_empty() || id.contains(' ') {
            continue;
        }
        let name = cache["models"][id]["info"]["name"]
            .as_str()
            .filter(|n| !n.is_empty())
            .map_or_else(|| title_case(&id.replace('-', " ")), str::to_owned);
        if default {
            catalog.default = id.to_owned();
            catalog.default_name.clone_from(&name);
        }
        catalog.models.push(Model {
            id: id.to_owned(),
            name,
        });
    }
    catalog.plan = super::grok::plan_in(settings);
    catalog
}

/// Most of the user's recent opencode models offered.
const OPENCODE_RECENT: usize = 8;

/// `opencode models`, kept to what the user uses: the models they used last in opencode, OpenCode's free
/// ones, and their plan's (Zen's; Go's as OpenCode Go lists them now, `go`, when known). Never a model opencode
/// doesn't list now. The default is their own pick.
fn opencode_catalog(
    listed: &str,
    preferred: &[String],
    plan: &str,
    go: Option<&[String]>,
    chatgpt: Option<&[String]>,
) -> Catalog {
    let mut listed = super::opencode::listed_models(listed);
    // With a ChatGPT sign-in, an OpenAI model Codex does not list for the account is refused when asked.
    if let Some(allowed) = chatgpt {
        listed.retain(|m| m.provider != "openai" || allowed.contains(&m.base));
    }
    // Free: OpenCode's own free models. A plan's (ChatGPT's) lists at no cost too, but is not free.
    let label = |model: &super::opencode::Listed| {
        if model.free && model.provider == "opencode" {
            format!("{} · free", model.name)
        } else {
            model.name.clone()
        }
    };
    let mut models: Vec<Model> = Vec::new();
    let mut add = |id: &str, name: String| {
        if !models.iter().any(|m| m.id == id) {
            models.push(Model {
                id: id.to_owned(),
                name,
            });
        }
    };
    preferred
        .iter()
        .filter_map(|id| listed.iter().find(|m| m.id == *id))
        .take(OPENCODE_RECENT)
        .for_each(|m| add(&m.id, format!("Recent · {}", label(m))));
    // Then each provider the user signed in to in opencode (it lists those alone), newest version first.
    let mut theirs: Vec<_> = listed
        .iter()
        .filter(|m| !matches!(m.provider.as_str(), "opencode" | "opencode-go"))
        .collect();
    theirs.sort_by(|a, b| {
        a.provider
            .cmp(&b.provider)
            .then(version(&b.id).total_cmp(&version(&a.id)))
    });
    for m in theirs {
        add(
            &m.id,
            format!("{} · {}", provider_name(&m.provider), m.name),
        );
    }
    for m in &listed {
        if m.provider == "opencode" && m.free {
            add(&m.id, format!("Free · {}", m.name));
        } else if m.provider == "opencode" && plan == "OpenCode Zen" {
            add(&m.id, format!("Zen · {}", m.name));
        } else if m.provider == "opencode-go"
            && plan == "OpenCode Go"
            && go.is_none_or(|go| go.contains(&m.id))
        {
            add(&m.id, format!("Go · {}", m.name));
        }
    }
    let default = preferred
        .iter()
        .find_map(|id| listed.iter().find(|m| m.id == *id))
        .map(|m| (m.id.clone(), label(m)))
        .unwrap_or_default();
    Catalog {
        plan: plan.to_owned(),
        default: default.0,
        default_name: default.1,
        models,
        ..Catalog::default()
    }
}

/// The first version number in a model id: "openai/gpt-6.1-sol" is 6.1; none is 0.
fn version(id: &str) -> f64 {
    let model = id.split_once('/').map_or(id, |(_, model)| model);
    model
        .find(|c: char| c.is_ascii_digit())
        .map(|at| {
            let digits: String = model[at..]
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            digits.trim_end_matches('.').parse().unwrap_or(0.0)
        })
        .unwrap_or(0.0)
}

/// What Pi can answer with: each model of the providers the user can use there (`provider/model`, as Pi takes
/// it), named with its provider; the user's own Pi's model first and the default, else Pi's own choice. Pi has no
/// plan of its own. Its ChatGPT sign-in (`openai-codex`) takes only the models Codex lists for that account
/// (`codex`, when known).
fn pi_catalog(
    listed: &[(String, String)],
    user: Option<&str>,
    codex: Option<&[String]>,
) -> Catalog {
    let mut models: Vec<Model> = listed
        .iter()
        .filter(|(provider, model)| {
            provider != "openai-codex" || codex.is_none_or(|ids| ids.contains(model))
        })
        .map(|(provider, model)| Model {
            id: format!("{provider}/{model}"),
            name: format!("{} · {model}", provider_name(provider)),
        })
        .collect();
    // As Pi itself matches a model, whatever its case.
    let default = user
        .and_then(|user| models.iter().position(|m| m.id.eq_ignore_ascii_case(user)))
        .map(|at| models.remove(at));
    let (default, default_name) = match default {
        Some(model) => {
            let named = (model.id.clone(), model.name.clone());
            models.insert(0, model);
            named
        }
        None => Default::default(),
    };
    Catalog {
        default,
        default_name,
        models,
        ..Catalog::default()
    }
}

/// An opencode provider id as people write it: "openai" as "OpenAI", "my-proxy" as "My Proxy".
fn provider_name(id: &str) -> String {
    match id {
        "openai" => "OpenAI".into(),
        "anthropic" => "Anthropic".into(),
        "google" => "Google".into(),
        "openrouter" => "OpenRouter".into(),
        "github-copilot" => "GitHub Copilot".into(),
        "xai" => "xAI".into(),
        "deepseek" => "DeepSeek".into(),
        "mistral" => "Mistral".into(),
        "groq" => "Groq".into(),
        "amazon-bedrock" => "Amazon Bedrock".into(),
        "azure" => "Azure".into(),
        "openai-codex" => "ChatGPT".into(),
        _ => title_case(&id.replace('-', " ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grok_lists_with_any_bullet() {
        let catalog = grok_catalog(
            "Available models:\n* grok-4.7 (default)\n•grok-4.6\n-  grok-code\n",
            &Value::Null,
            &Value::Null,
        );
        let ids: Vec<&str> = catalog.models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["grok-4.7", "grok-4.6", "grok-code"]);
        assert_eq!(catalog.default, "grok-4.7");
    }

    fn ids_and_names(catalog: &Catalog) -> Vec<(&str, &str)> {
        let models = catalog.models.iter();
        models.map(|m| (m.id.as_str(), m.name.as_str())).collect()
    }

    #[test]
    fn offers_a_chatgpt_sign_in_only_the_models_codex_lists() {
        let listed = "openai/gpt-6.1-sol\n{\"name\": \"GPT-6.1 Sol\", \"api\": {\"id\": \"gpt-6.1-sol\"}}\n\
                      openai/gpt-6.1-sol-fast\n{\"name\": \"GPT-6.1 Sol Fast\", \"api\": {\"id\": \"gpt-6.1-sol\"}}\n\
                      openai/gpt-5.5\n{\"name\": \"GPT-5.5\", \"api\": {\"id\": \"gpt-5.5\"}}\n\
                      opencode/big-pickle\n{\"name\": \"Big Pickle\", \"cost\": {\"input\": 0, \"output\": 0}}\n";
        let ids = |catalog: Catalog| catalog.models.into_iter().map(|m| m.id).collect::<Vec<_>>();
        let codex = ["gpt-6.1-sol".to_owned(), "gpt-6-astra".to_owned()];
        assert_eq!(
            ids(opencode_catalog(
                listed,
                &[],
                "Free models",
                None,
                Some(&codex)
            )),
            [
                "openai/gpt-6.1-sol",
                "openai/gpt-6.1-sol-fast",
                "opencode/big-pickle"
            ]
        );
        // An API key, or no Codex to ask: all of them.
        assert_eq!(
            ids(opencode_catalog(listed, &[], "Free models", None, None)).len(),
            4
        );
    }

    /// The real catalogs on this computer, as Settings would get them.
    #[tokio::test]
    #[ignore = "asks the real AIs' CLIs"]
    async fn lists_the_real_models() {
        for provider in Provider::all() {
            match read(provider).await {
                Found::Catalog(catalog) => println!(
                    "{}: {}",
                    provider.id(),
                    serde_json::to_string(&catalog).unwrap()
                ),
                Found::Gone => println!("{}: not installed or signed out", provider.id()),
                Found::Failed => println!("{}: failed", provider.id()),
            }
        }
    }

    #[test]
    fn a_providers_newest_models_come_first() {
        let listed: String = [
            "gpt-5.4",
            "gpt-5.4-mini",
            "gpt-6-sol",
            "gpt-6.1-sol",
            "gpt-6.1-sol-fast",
        ]
        .iter()
        .map(|id| format!("openai/{id}\n{{\n  \"name\": \"{id}\"\n}}\n"))
        .collect();
        let names: Vec<String> = opencode_catalog(&listed, &[], "Free models", None, None)
            .models
            .into_iter()
            .map(|m| m.name)
            .collect();
        assert_eq!(
            names,
            [
                "OpenAI · gpt-6.1-sol",
                "OpenAI · gpt-6.1-sol-fast",
                "OpenAI · gpt-6-sol",
                "OpenAI · gpt-5.4",
                "OpenAI · gpt-5.4-mini"
            ]
        );
    }

    #[test]
    fn opencode_offers_recent_your_providers_free_and_go_models_only() {
        let free = "\"cost\": {\"input\": 0, \"output\": 0}";
        let paid = "\"cost\": {\"input\": 3, \"output\": 15}";
        let listed = format!(
            "opencode/big-pickle\n{{\n  \"name\": \"Big Pickle\", {free}\n}}\n\
             opencode/claude-opus\n{{\n  \"name\": \"Claude Opus\", {paid}\n}}\n\
             opencode/mimo-free\n{{\n  \"name\": \"MiMo\", {free}\n}}\n\
             opencode-go/qwen-max\n{{\n  \"name\": \"Qwen Max\", {paid}\n}}\n\
             anthropic/claude-sonnet-5\n{{\n  \"name\": \"Claude Sonnet 5\", {paid}\n}}\n\
             openrouter/some-model\n{{\n  \"name\": \"Some Model\", {paid}\n}}\n\
             openai/gpt-6\n{{\n  \"name\": \"GPT-6\", {free}\n}}\n"
        );
        // Used last in opencode: one gone, one paid, one free.
        let preferred = [
            "openai/gone".to_owned(),
            "anthropic/claude-sonnet-5".to_owned(),
            "opencode/mimo-free".to_owned(),
        ];
        let catalog = opencode_catalog(&listed, &preferred, "OpenCode Go", None, None);
        assert_eq!(
            ids_and_names(&catalog),
            [
                ("anthropic/claude-sonnet-5", "Recent · Claude Sonnet 5"),
                ("opencode/mimo-free", "Recent · MiMo · free"),
                // Signed in to them in opencode; ChatGPT's at no cost is still not "free".
                ("openai/gpt-6", "OpenAI · GPT-6"),
                ("openrouter/some-model", "OpenRouter · Some Model"),
                ("opencode/big-pickle", "Free · Big Pickle"),
                ("opencode-go/qwen-max", "Go · Qwen Max"),
            ]
        );
        // The first pick it still lists; none, and opencode chooses.
        assert_eq!(
            (catalog.default.as_str(), catalog.default_name.as_str()),
            ("anthropic/claude-sonnet-5", "Claude Sonnet 5")
        );
        assert_eq!(catalog.plan, "OpenCode Go");
        assert_eq!(
            opencode_catalog(&listed, &[], "Free models", None, None).default,
            ""
        );
        // Nothing listed, nothing offered: never a made-up model.
        assert!(
            opencode_catalog("", &preferred, "Free models", None, None)
                .models
                .is_empty()
        );
        let names = |plan, go| -> Vec<String> {
            let catalog = opencode_catalog(&listed, &[], plan, go, None);
            catalog.models.into_iter().map(|m| m.name).collect()
        };
        // Go's own list now: a model it dropped goes, though opencode still lists it.
        let go = ["opencode-go/other".to_owned()];
        assert!(
            !names("OpenCode Go", Some(&go))
                .iter()
                .any(|n| n.starts_with("Go ·"))
        );
        // A Zen key: its paid models too; without one, only the free.
        assert!(names("OpenCode Zen", None).contains(&"Zen · Claude Opus".to_owned()));
        let free = names("Free models", None);
        assert!(
            !free
                .iter()
                .any(|n| n.starts_with("Zen ·") || n.starts_with("Go ·"))
        );
    }

    #[test]
    fn grok_lists_its_models_by_name_with_the_plan() {
        let listed = "You are logged in with grok.com.\n\nDefault model: grok-4.7\n\nAvailable models:\n  * grok-4.7 (default)\n  - grok-4.6\n";
        let cache = serde_json::json!({"models": {"grok-4.7": {"info": {"id": "grok-4.7", "name": "Grok 4.7"}}}});
        let payload =
            serde_json::json!({"settings": {"subscription_tier_display": "Free"}}).to_string();
        let catalog = grok_catalog(listed, &cache, &serde_json::json!({"payload": payload}));
        assert_eq!(catalog.plan, "Free");
        assert_eq!(
            (catalog.default.as_str(), catalog.default_name.as_str()),
            ("grok-4.7", "Grok 4.7")
        );
        let names: Vec<&str> = catalog.models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Grok 4.7", "Grok 4.6"]);
        // "Default model: grok-4.7" is not a model line.
        assert!(!catalog.allows("Default"));
    }

    #[test]
    fn pi_offers_its_providers_models_the_users_own_first() {
        let listed = [
            ("anthropic".to_owned(), "claude-sonnet-4-5".to_owned()),
            ("openai-codex".to_owned(), "gpt-5.4-mini".to_owned()),
        ];
        let catalog = pi_catalog(&listed, Some("openai-codex/gpt-5.4-mini"), None);
        assert_eq!(catalog.default, "openai-codex/gpt-5.4-mini");
        assert_eq!(catalog.default_name, "ChatGPT · gpt-5.4-mini");
        let ids: Vec<&str> = catalog.models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            ["openai-codex/gpt-5.4-mini", "anthropic/claude-sonnet-4-5"]
        );
        assert_eq!(catalog.models[1].name, "Anthropic · claude-sonnet-4-5");
        // Its own model in another case, as Pi takes it too.
        let catalog = pi_catalog(&listed, Some("OpenAI-Codex/GPT-5.4-mini"), None);
        assert_eq!(catalog.default, "openai-codex/gpt-5.4-mini");
        // Its own model gone (or none set): Pi chooses.
        let catalog = pi_catalog(&listed, Some("google/gemini"), None);
        assert_eq!((catalog.default.as_str(), catalog.models.len()), ("", 2));
        assert!(catalog.plan.is_empty());
    }

    #[test]
    fn pis_chatgpt_sign_in_offers_only_what_codex_lists() {
        // As Pi 0.85 lists them for a ChatGPT sign-in, and as Codex lists that account's (the rest Pi's ChatGPT
        // refuses: "not supported when using Codex with a ChatGPT account").
        let listed: Vec<(String, String)> = [
            "gpt-5.3-codex-spark",
            "gpt-5.4",
            "gpt-5.6-luna",
            "gpt-5.6-sol",
            "gpt-6-astra",
        ]
        .iter()
        .map(|m| ("openai-codex".to_owned(), (*m).to_owned()))
        .chain([("anthropic".to_owned(), "claude-sonnet-4-5".to_owned())])
        .collect();
        let codex = [
            "gpt-5.6-luna".to_owned(),
            "gpt-5.6-sol".to_owned(),
            "gpt-6-astra".to_owned(),
        ];
        let catalog = pi_catalog(
            &listed,
            Some("openai-codex/gpt-5.3-codex-spark"),
            Some(&codex),
        );
        let ids: Vec<&str> = catalog.models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "openai-codex/gpt-5.6-luna",
                "openai-codex/gpt-5.6-sol",
                "openai-codex/gpt-6-astra",
                "anthropic/claude-sonnet-4-5"
            ]
        );
        // The user's own Pi's model is one ChatGPT refuses: not the default; Isle picks a listed one (see `choice`).
        assert_eq!(catalog.default, "");
        assert!(!catalog.allows("openai-codex/gpt-5.3-codex-spark"));
        // Codex's list unknown (not installed): Pi's own list stands.
        assert_eq!(pi_catalog(&listed, None, None).models.len(), 6);
    }
}
