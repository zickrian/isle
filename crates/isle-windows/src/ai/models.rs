// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Which model the AI that answers uses on Windows, as isled chooses it: the one picked in Settings while the plan
//! has it, else the plan's default, never left stuck on one the AI refused (isled's `Session::choice` and
//! `refuse`). And Settings' model row, as GNOME's Settings shows it: the plan's models by their own names, "Default"
//! first, a pick the plan lacks marked so, the plan named; honest words where no list is known. What each plan
//! allows is read and kept as isled reads and keeps it (`isle_assistant::models`, models.json); reading it is
//! Windows' own (`win/assistant/models.rs`). All of it platform-free, tested on Linux.

use std::sync::{Mutex, PoisonError};

use isle_assistant::models::{CLAUDE_ALIASES, Catalog, Saved, agy_medium, fallback, is_fable};
use isle_assistant::provider::Provider;

/// What Isle knows of the AIs' models now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Known {
    /// What models.json keeps, once read (`loaded`).
    pub saved: Saved,
    pub loaded: bool,
    /// The AIs whose models are being looked at now, and those whose last look failed (offline, no answer in
    /// time), by id.
    pub looking: Vec<&'static str>,
    pub failed: Vec<&'static str>,
    /// The AIs that answered since Isle started, by id: reason to think them signed in (see `may_ask`).
    pub answered: Vec<&'static str>,
    /// Models an AI said it cannot use since Isle started, with its catalog then: not asked for again until that
    /// changes (isled's `Session::refused`).
    pub refused: Vec<(Provider, String, String)>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

/// What is known now, read in `read`.
pub fn read<R>(read: impl FnOnce(&Known) -> R) -> R {
    let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    match known.as_ref() {
        Some(known) => read(known),
        None => read(&Known::default()),
    }
}

/// Changes what is known in `change`, which says what came of it.
pub fn change<R>(change: impl FnOnce(&mut Known) -> R) -> R {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    change(known.get_or_insert_with(Known::default))
}

/// `provider`'s catalog, when it lists any model.
fn catalog_of(known: &Known, provider: Provider) -> Option<&Catalog> {
    known
        .saved
        .catalogs
        .get(provider.id())
        .filter(|c| !c.models.is_empty())
}

/// The model `provider` answers with for `picked` (Settings' choice for it, "" for its default), and the pick it
/// stands in for when the plan lacks it or the AI refused it (isled's `Session::choice`). Settings' pick is never
/// changed: it comes back once allowed. `own` is the model the user's own Codex uses, Codex's default here.
pub fn choice(
    known: &Known,
    provider: Provider,
    picked: &str,
    own: impl FnOnce() -> Option<String>,
) -> (String, Option<String>) {
    let catalog = catalog_of(known, provider);
    let wanted = match provider {
        // agy's efforts are models of their own: one picked at another, at medium.
        Provider::Agy if !picked.is_empty() => agy_medium(picked),
        _ if !picked.is_empty() => picked.to_owned(),
        // The account's default (never Fable), else Sonnet: Claude Code's own could be Fable.
        Provider::Claude => catalog
            .map(|c| c.default.clone())
            .filter(|default| !default.is_empty())
            .unwrap_or_else(|| "sonnet".into()),
        Provider::Codex => own().unwrap_or_default(),
        // Its catalog's first model at medium; agy's own default could think at another effort.
        _ => catalog.map(|c| c.default.clone()).unwrap_or_default(),
    };
    let usable = |model: &str| {
        let signature = catalog.map(Catalog::signature).unwrap_or_default();
        let refused = known
            .refused
            .iter()
            .any(|(by, refused, then)| *by == provider && refused == model && *then == signature);
        !(provider == Provider::Claude && is_fable(model))
            && catalog.is_none_or(|c| c.allows(model))
            && !refused
    };
    if usable(&wanted) {
        return (wanted, None);
    }
    // The plan's default, else another model it has. Never "" for Claude (its default may be Fable); "" is Codex's
    // own default when nothing else is left, and agy's is always on its plan.
    let claude = if provider == Provider::Claude {
        CLAUDE_ALIASES.as_slice()
    } else {
        &[]
    };
    let others = catalog.filter(|_| provider != Provider::Agy);
    let used = std::iter::once(fallback(provider, catalog))
        .chain(
            others
                .into_iter()
                .flat_map(|c| c.models.iter().map(|m| m.id.clone())),
        )
        .chain(claude.iter().map(|alias| (*alias).to_owned()))
        .find(|model| !model.is_empty() && *model != wanted && usable(model))
        .unwrap_or_else(|| match provider {
            Provider::Claude => "sonnet".into(),
            _ => String::new(),
        });
    (used, Some(picked.to_owned()).filter(|p| !p.is_empty()))
}

/// `provider` refused `ran`, the model a request for `picked` was asked with, at `now` (ms): not asked for again
/// (see `choice`), and left out of Settings' list a while. The model it was and the one to ask with instead; `None`
/// when it was its CLI's own default, with nothing else to try (isled's `Session::refuse`).
pub fn refuse(
    known: &mut Known,
    provider: Provider,
    picked: &str,
    ran: &str,
    own: impl Fn() -> Option<String>,
    now: i64,
) -> Option<(String, String)> {
    if ran.is_empty() {
        return None;
    }
    let signature = catalog_of(known, provider)
        .map(Catalog::signature)
        .unwrap_or_default();
    known.refused.push((provider, ran.to_owned(), signature));
    known.saved.refuse(provider, ran, now);
    let (next, _) = choice(known, provider, picked, &own);
    (next != ran).then(|| (ran.to_owned(), next))
}

/// Whether there is reason to think `provider` is signed in, so its models may be asked of it: its sign-in found
/// (`signed_in`), or, for Antigravity, whose sign-in Windows may keep where Isle does not look, a list it gave
/// before or an answer since Isle started. A signed-out agy opens a sign-in page in the browser: it is never asked
/// for no reason.
pub fn may_ask(known: &Known, provider: Provider, signed_in: bool) -> bool {
    let id = provider.id();
    signed_in
        || (provider == Provider::Agy
            && (known.saved.catalogs.contains_key(id) || known.answered.contains(&id)))
}

/// The model row in Settings for the AI that answers: each choice's id and name, "Default" first, and what the row
/// says under its title.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub ids: Vec<String>,
    pub names: Vec<String>,
    pub subtitle: String,
}

impl Row {
    /// Where `picked` is among the choices (an agy pick at another effort is its medium), else the first.
    pub fn place(&self, provider: Provider, picked: &str) -> usize {
        let medium = if provider == Provider::Agy {
            agy_medium(picked)
        } else {
            picked.to_owned()
        };
        self.ids
            .iter()
            .position(|id| *id == picked)
            .or_else(|| self.ids.iter().position(|id| *id == medium))
            .unwrap_or(0)
    }
}

/// How the AI's plan is named in Settings, as GNOME's Settings names it ("Claude Max", "ChatGPT Plus").
fn plan_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "Claude",
        Provider::Codex => "ChatGPT",
        _ => "Antigravity",
    }
}

/// What the model row says it chooses (prefs.js's `about`).
fn about(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "What Claude answers with",
        Provider::Codex => "What ChatGPT answers with, quickly",
        _ => "What Antigravity answers with",
    }
}

/// The model row for `provider` with `picked` set (prefs.js's `fillModel`): the plan's models by their own names
/// once listed. `installed` and `signed_in` are what was found of it here. Never an empty list: "Default" is always
/// there, and the pick, so the row says what is set.
pub fn row(
    known: &Known,
    provider: Provider,
    picked: &str,
    installed: bool,
    signed_in: bool,
) -> Row {
    let catalog = catalog_of(known, provider);
    let name = provider.name();
    // Claude without a known default answers with Sonnet (see `choice`): said so, as Isle on Windows always has.
    let default = match catalog.filter(|c| !c.default_name.is_empty()) {
        Some(c) => format!("Default ({})", c.default_name),
        None if provider == Provider::Claude => {
            let sonnet = catalog
                .and_then(|c| c.name_of("sonnet"))
                .unwrap_or("Sonnet");
            format!("Default ({sonnet})")
        }
        None => format!("{name}\u{2019}s default"),
    };
    // What it refused lately is not offered, though its list may still have it until it is looked at again.
    let refused = |model: &str| {
        let lately = known.saved.refused.get(provider.id());
        lately.is_some_and(|models| models.contains_key(model))
            || known
                .refused
                .iter()
                .any(|(by, refused, _)| *by == provider && refused == model)
    };
    let mut ids = vec![String::new()];
    let mut names = vec![default];
    let listed = catalog.into_iter().flat_map(|c| &c.models);
    for model in listed.filter(|m| !refused(&m.id)) {
        ids.push(model.id.clone());
        names.push(model.name.clone());
    }
    let mut row = Row {
        ids,
        names,
        subtitle: String::new(),
    };
    // A pick the plan doesn't list stays (it comes back once allowed), marked as not used now: the plan lacks it, or
    // the AI refused it though listed (a model retired, say).
    if !picked.is_empty() && row.place(provider, picked) == 0 {
        let shown = known.saved.name(provider, picked);
        let shown = match shown.chars().next() {
            Some(first) if first.is_lowercase() => {
                first.to_uppercase().chain(shown.chars().skip(1)).collect()
            }
            _ => shown,
        };
        row.ids.push(picked.to_owned());
        row.names
            .push(if catalog.is_some_and(|c| !c.allows(picked)) {
                format!("{shown} \u{b7} not on your plan")
            } else if refused(picked) {
                format!("{shown} \u{b7} not available now")
            } else {
                shown
            });
    }
    let id = provider.id();
    row.subtitle = if !installed {
        format!("{name} isn\u{2019}t installed")
    } else if let Some(catalog) = catalog {
        // "Claude Max", "ChatGPT Plus"; Antigravity's plan cannot be read.
        if catalog.plan.is_empty() {
            about(provider).to_owned()
        } else {
            let plan = plan_name(provider);
            let named = if catalog.plan.to_lowercase().contains(&plan.to_lowercase()) {
                catalog.plan.clone()
            } else {
                format!("{plan} {}", catalog.plan)
            };
            format!("{named} \u{b7} {}", about(provider))
        }
    } else if known.looking.contains(&id) {
        "Checking which models your plan includes\u{2026}".to_owned()
    } else if !may_ask(known, provider, signed_in) {
        if provider == Provider::Agy {
            "Its models show here once it has answered you, signed in".to_owned()
        } else {
            format!("Sign in to {name} to choose from your plan\u{2019}s models")
        }
    } else if known.failed.contains(&id) {
        "Couldn\u{2019}t check your plan\u{2019}s models; its default answers".to_owned()
    } else {
        // Not looked at yet: the assistant is off, or the look is about to start.
        about(provider).to_owned()
    };
    row
}

#[cfg(test)]
mod tests {
    use isle_assistant::models::{Found, Model};

    use super::*;

    /// A catalog of `models` (ids, named in capitals), `default` the first; for `plan`.
    fn catalog(plan: &str, models: &[&str]) -> Catalog {
        Catalog {
            plan: plan.into(),
            default: models[0].into(),
            default_name: models[0].to_uppercase(),
            models: models
                .iter()
                .map(|id| Model {
                    id: (*id).into(),
                    name: id.to_uppercase(),
                })
                .collect(),
            checked_ms: 1,
        }
    }

    fn with(provider: Provider, catalog: Catalog) -> Known {
        let mut known = Known::default();
        known.saved.take(provider, Found::Catalog(catalog), 1);
        known
    }

    fn none() -> Option<String> {
        None
    }

    /// `provider` refuses the model a request for `picked` is asked with now.
    fn refused(known: &mut Known, provider: Provider, picked: &str) -> Option<(String, String)> {
        let (ran, _) = choice(known, provider, picked, none);
        refuse(known, provider, picked, &ran, none, 5)
    }

    #[test]
    fn a_pick_the_plan_lacks_gives_way_to_the_default_until_it_has_it() {
        // Not known yet: the pick is tried.
        let mut known = Known::default();
        assert_eq!(
            choice(&known, Provider::Codex, "gpt-6-astra", none),
            ("gpt-6-astra".into(), None)
        );
        let free = catalog("Free", &["gpt-6-luna", "gpt-5.6-terra"]);
        known.saved.take(Provider::Codex, Found::Catalog(free), 1);
        assert_eq!(
            choice(&known, Provider::Codex, "gpt-6-astra", none),
            ("gpt-6-luna".into(), Some("gpt-6-astra".into()))
        );
        // Back on Pro, it answers with it again.
        let pro = catalog("Pro", &["gpt-6.1-sol", "gpt-6-astra"]);
        known.saved.take(Provider::Codex, Found::Catalog(pro), 2);
        assert_eq!(
            choice(&known, Provider::Codex, "gpt-6-astra", none),
            ("gpt-6-astra".into(), None)
        );
        // No pick: the user's own Codex's model, while the plan has it.
        let own = || Some("gpt-6-astra".to_owned());
        assert_eq!(
            choice(&known, Provider::Codex, "", own),
            ("gpt-6-astra".into(), None)
        );
        let gone = || Some("gpt-4".to_owned());
        assert_eq!(
            choice(&known, Provider::Codex, "", gone),
            ("gpt-6.1-sol".into(), None)
        );
        // An agy model gone from its list: agy's own default; one at another effort, its medium.
        let mut agy = with(Provider::Agy, catalog("", &["gemini-3.8-flash-medium"]));
        assert_eq!(
            choice(&agy, Provider::Agy, "gemini-3.8-flash-low", none),
            ("gemini-3.8-flash-medium".into(), None)
        );
        agy.saved.catalogs.get_mut("agy").unwrap().default.clear();
        assert_eq!(
            choice(&agy, Provider::Agy, "gemini-old", none),
            (String::new(), Some("gemini-old".into()))
        );
    }

    #[test]
    fn claude_never_answers_with_fable() {
        let mut known = Known::default();
        assert_eq!(choice(&known, Provider::Claude, "", none).0, "sonnet");
        assert_eq!(
            choice(&known, Provider::Claude, "fable", none),
            ("opus".into(), Some("fable".into()))
        );
        known = with(
            Provider::Claude,
            catalog("Team", &["opus", "sonnet", "haiku"]),
        );
        assert_eq!(
            choice(&known, Provider::Claude, "", none),
            ("opus".into(), None)
        );
        // Every model refused but one: that one; none left: Sonnet, never Claude Code's own (maybe Fable).
        assert_eq!(
            refused(&mut known, Provider::Claude, ""),
            Some(("opus".into(), "sonnet".into()))
        );
        assert_eq!(
            refused(&mut known, Provider::Claude, ""),
            Some(("sonnet".into(), "haiku".into()))
        );
        assert_eq!(
            refused(&mut known, Provider::Claude, ""),
            Some(("haiku".into(), "sonnet".into()))
        );
    }

    #[test]
    fn a_refused_model_is_asked_again_with_the_default() {
        // The catalog still lists it (from before the plan changed), but Codex refuses it.
        let mut known = with(
            Provider::Codex,
            catalog("Pro", &["gpt-6.1-sol", "gpt-6-astra"]),
        );
        assert_eq!(
            refused(&mut known, Provider::Codex, "gpt-6-astra"),
            Some(("gpt-6-astra".into(), "gpt-6.1-sol".into()))
        );
        assert_eq!(
            choice(&known, Provider::Codex, "gpt-6-astra", none),
            ("gpt-6.1-sol".into(), Some("gpt-6-astra".into()))
        );
        // Settings stops offering it a while.
        assert!(known.saved.refused["codex"].contains_key("gpt-6-astra"));
        // The default refused too: Codex's own choice is all that is left; then nothing.
        assert_eq!(
            refused(&mut known, Provider::Codex, "gpt-6-astra"),
            Some(("gpt-6.1-sol".into(), String::new()))
        );
        assert_eq!(refused(&mut known, Provider::Codex, "gpt-6-astra"), None);
        // What the request ran with is what is marked, whatever the list says by now.
        let mut other = with(
            Provider::Codex,
            catalog("Pro", &["gpt-6.1-sol", "gpt-6-astra"]),
        );
        assert_eq!(
            refuse(&mut other, Provider::Codex, "", "gpt-6-astra", none, 5),
            Some(("gpt-6-astra".into(), String::new()))
        );
        assert!(other.saved.refused["codex"].contains_key("gpt-6-astra"));
        // A plan that changed since: the pick is tried again.
        known.saved.catalogs.insert(
            "codex".into(),
            catalog("Pro (More)", &["gpt-6.1-sol", "gpt-6-astra"]),
        );
        assert_eq!(
            choice(&known, Provider::Codex, "gpt-6-astra", none),
            ("gpt-6-astra".into(), None)
        );
    }

    #[test]
    fn agy_is_asked_for_its_models_only_with_reason_to_think_it_is_signed_in() {
        let known = Known::default();
        assert!(!may_ask(&known, Provider::Agy, false));
        assert!(may_ask(&known, Provider::Agy, true));
        assert!(!may_ask(&known, Provider::Codex, false));
        let listed = with(Provider::Agy, catalog("", &["gemini-4-argon-medium"]));
        assert!(may_ask(&listed, Provider::Agy, false));
        assert!(!may_ask(&listed, Provider::Claude, false));
        let answered = Known {
            answered: vec!["agy"],
            ..Known::default()
        };
        assert!(may_ask(&answered, Provider::Agy, false));
    }

    #[test]
    fn the_row_offers_the_plans_models_by_name_default_first() {
        let mut known = with(
            Provider::Claude,
            Catalog {
                default_name: "Opus 5.5".into(),
                models: vec![
                    Model {
                        id: "opus".into(),
                        name: "Opus 5.5".into(),
                    },
                    Model {
                        id: "sonnet".into(),
                        name: "Sonnet 5.5".into(),
                    },
                ],
                ..catalog("Max", &["opus"])
            },
        );
        let row = row(&known, Provider::Claude, "sonnet", true, true);
        assert_eq!(row.names, ["Default (Opus 5.5)", "Opus 5.5", "Sonnet 5.5"]);
        assert_eq!(row.ids, ["", "opus", "sonnet"]);
        assert_eq!(row.place(Provider::Claude, "sonnet"), 2);
        assert_eq!(row.subtitle, "Claude Max \u{b7} What Claude answers with");
        // A pick the plan lacks stays, marked, by its name once listed.
        known
            .saved
            .names
            .insert("claude/haiku".into(), "Haiku 5.5".into());
        let lacking = super::row(&known, Provider::Claude, "haiku", true, true);
        assert_eq!(lacking.names[3], "Haiku 5.5 \u{b7} not on your plan");
        assert_eq!(lacking.place(Provider::Claude, "haiku"), 3);
        // One it refused though listed is not offered; picked, it says so.
        known
            .refused
            .push((Provider::Claude, "sonnet".into(), String::new()));
        let refused = super::row(&known, Provider::Claude, "sonnet", true, true);
        assert_eq!(
            refused.names,
            [
                "Default (Opus 5.5)",
                "Opus 5.5",
                "Sonnet 5.5 \u{b7} not available now"
            ]
        );
        // A plan that names its AI already is not named twice.
        let codex = with(Provider::Codex, catalog("ChatGPT Business", &["gpt-6"]));
        let row = super::row(&codex, Provider::Codex, "", true, true);
        assert_eq!(row.names, ["Default (GPT-6)", "GPT-6"]);
        assert_eq!(
            row.subtitle,
            "ChatGPT Business \u{b7} What ChatGPT answers with, quickly"
        );
        // agy's plan cannot be read; a pick at another effort shows as its medium.
        let agy = with(Provider::Agy, catalog("", &["gemini-4-argon-medium"]));
        let row = super::row(&agy, Provider::Agy, "gemini-4-argon-high", true, false);
        assert_eq!(row.subtitle, "What Antigravity answers with");
        assert_eq!(row.place(Provider::Agy, "gemini-4-argon-high"), 1);
        assert_eq!(row.names.len(), 2);
    }

    #[test]
    fn with_no_list_the_row_says_why_and_still_offers_the_default() {
        let known = Known::default();
        let signed_out = row(&known, Provider::Codex, "", true, false);
        assert_eq!(signed_out.names, ["Codex\u{2019}s default"]);
        assert_eq!(
            signed_out.subtitle,
            "Sign in to Codex to choose from your plan\u{2019}s models"
        );
        // Claude's default without a list is Sonnet, as it answers; the pick is there, unmarked.
        let claude = row(&known, Provider::Claude, "opus", true, false);
        assert_eq!(claude.names, ["Default (Sonnet)", "Opus"]);
        assert_eq!(claude.place(Provider::Claude, "opus"), 1);
        let agy = row(&known, Provider::Agy, "", true, false);
        assert_eq!(
            agy.subtitle,
            "Its models show here once it has answered you, signed in"
        );
        assert_eq!(
            row(&known, Provider::Agy, "", false, false).subtitle,
            "Antigravity isn\u{2019}t installed"
        );
        let mut looking = Known::default();
        looking.looking.push("codex");
        assert_eq!(
            row(&looking, Provider::Codex, "", true, true).subtitle,
            "Checking which models your plan includes\u{2026}"
        );
        looking.looking.clear();
        assert_eq!(
            row(&looking, Provider::Codex, "", true, true).subtitle,
            "What ChatGPT answers with, quickly"
        );
        looking.failed.push("codex");
        assert_eq!(
            row(&looking, Provider::Codex, "", true, true).subtitle,
            "Couldn\u{2019}t check your plan\u{2019}s models; its default answers"
        );
    }
}
