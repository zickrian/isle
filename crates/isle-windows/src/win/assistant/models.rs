// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The AIs' models on Windows, read where each keeps them, as isled reads them (models.rs): Claude Code's catalog
//! from its own cache, Codex's from a short-lived app server of Isle's, `agy models` (only with reason to think agy
//! is signed in: signed out, it opens a sign-in page). Looked at only when Settings' Assistant page opens or the
//! assistant asks, and then only when due (`isle_assistant::models::due`), one AI at a time in a thread that ends
//! once nothing is left to look at; never at rest, never on a timer. Kept in %APPDATA%\Isle\models.json. The
//! choice each request is asked with (`crate::ai::models`) is made here, a model the AI refuses is asked again once
//! with the plan's default, and the island tells of a model used instead (alerts.js's `modelSwitched`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use isle_assistant::models::{
    Catalog, Found, Saved, Switch, Why, agy_catalog, claude_catalog, claude_plan_of, codex_catalog,
    due, is_claude_catalog, prefer,
};
use isle_assistant::provider::{Provider, explain};
use serde_json::Value;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use super::engine::{self, Engine};
use super::{Request, claude_config};
use crate::ai::{self, models as known};
use crate::report::OnPanic;
use crate::win::App;

/// What the looking thread sends the island's window: the models known changed, or a model was used instead.
pub const MESSAGE: u32 = WM_APP + 57;

/// The island's window, told when the models known change.
static WINDOW: AtomicIsize = AtomicIsize::new(0);

/// The thread that looks, while it has something to look at; when each AI was last looked at; the model used
/// instead to tell of; and the AI and pick the last request was asked with.
#[derive(Default)]
struct Looking {
    send: Option<Sender<(Provider, Why)>>,
    tried: HashMap<&'static str, Instant>,
    switch: Option<(Provider, Switch)>,
    asked: Option<(Provider, String)>,
}

static LOOKING: Mutex<Option<Looking>> = Mutex::new(None);

fn looking<R>(change: impl FnOnce(&mut Looking) -> R) -> R {
    let mut looking = LOOKING.lock().unwrap_or_else(PoisonError::into_inner);
    change(looking.get_or_insert_with(Looking::default))
}

/// models.json, beside Isle's other state of the user's own.
fn path() -> PathBuf {
    crate::win::paths::roaming().join("models.json")
}

/// models.json read, the first time anything is wanted of it. It is only what the AIs said: one that isn't read whole
/// is taken away, to be made anew.
fn load() {
    if known::read(|known| known.loaded) {
        return;
    }
    let saved: Saved = match std::fs::read(path()) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let _ = std::fs::remove_file(path());
            Saved::default()
        }),
        Err(_) => Saved::default(),
    };
    known::change(|known| {
        if !known.loaded {
            known.saved = saved;
            known.loaded = true;
        }
    });
}

/// models.json written whole, through a file beside it, so a half-written one is never read.
fn save(saved: &Saved) {
    let path = path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_string(saved) {
        let temporary = path.with_extension("json.new");
        if std::fs::write(&temporary, json).is_ok() {
            let _ = std::fs::rename(&temporary, &path);
        }
    }
}

/// Tells the island's window (`MESSAGE`).
fn tell() {
    let window = WINDOW.load(Ordering::Relaxed);
    if window != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(window as *mut _)), MESSAGE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Has `providers`' models looked at again, for `why`, each as soon as it is due; in a thread of its own, started
/// for it and ended once nothing is left to look at (it reads models.json first, never the island's thread).
fn refresh(providers: &[Provider], why: Why) {
    looking(|looking| {
        if looking.send.is_none() {
            let (send, receive) = channel();
            let started = std::thread::Builder::new()
                .name("isle-models".into())
                .spawn(move || look_all(&receive));
            if started.is_ok() {
                looking.send = Some(send);
            }
        }
        if let Some(send) = &looking.send {
            for provider in providers {
                let _ = send.send((*provider, why));
            }
        }
    });
}

/// The looking thread: each request in turn; it ends once none is left (a new one starts it again).
fn look_all(receive: &Receiver<(Provider, Why)>) {
    // Stopped on an error, the next look starts a thread again.
    let _gone = OnPanic(|| looking(|looking| looking.send = None));
    load();
    loop {
        let next = looking(|looking| {
            let next = receive.try_recv().ok();
            if next.is_none() {
                looking.send = None;
            }
            next
        });
        let Some((provider, why)) = next else {
            return;
        };
        look(provider, why);
    }
}

/// Looks at `provider`'s models for `why` if due, and keeps what was found.
fn look(provider: Provider, why: Why) {
    let id = provider.id();
    let catalog = known::read(|known| known.saved.catalogs.get(id).cloned());
    let since = looking(|looking| looking.tried.get(id).map(Instant::elapsed));
    if !due(
        provider,
        why,
        catalog.as_ref(),
        since,
        crate::win::island::now_ms(),
    ) {
        return;
    }
    // This thread may wait on the disk; the island's only reads what was found.
    let found = ai::lookup::found_now()
        .into_iter()
        .map(|(found, _)| found)
        .find(|found| found.provider == provider);
    let installed = found.is_some_and(|found| found.installed);
    let signed_in = found.is_some_and(|found| found.signed_in);
    let may = known::read(|known| known::may_ask(known, provider, signed_in));
    // agy with no reason to think it signed in is not asked: nothing is known of it, and nothing goes.
    if installed && !may && provider == Provider::Agy {
        return;
    }
    looking(|looking| looking.tried.insert(id, Instant::now()));
    let found = if !installed || !may {
        Found::Gone
    } else {
        // Claude's is a file: read at once, with nothing to wait for.
        if provider != Provider::Claude {
            known::change(|known| known.looking.push(id));
            tell();
        }
        read(provider)
    };
    let failed = found == Found::Failed;
    let gone = found == Found::Gone;
    let saved = known::change(|known| {
        known.looking.retain(|looked| *looked != id);
        known.failed.retain(|looked| *looked != id);
        if failed {
            known.failed.push(id);
        }
        // Signed out after all (agy said so): no more reason to think otherwise.
        if gone {
            known.answered.retain(|answered| *answered != id);
        }
        let now = crate::win::island::now_ms();
        known
            .saved
            .take(provider, found, now)
            .then(|| known.saved.clone())
    });
    if let Some(saved) = saved {
        save(&saved);
    }
    tell();
}

/// `provider`'s plan and models now.
fn read(provider: Provider) -> Found {
    let local = crate::win::paths::local();
    let listed = match provider {
        Provider::Claude => Ok(read_claude()),
        Provider::Codex => super::codex::models(&local).map(|(account, pages)| {
            let mut catalog = codex_catalog(&account, &pages);
            prefer(&mut catalog, super::codex::user_model().as_deref());
            catalog
        }),
        Provider::Agy => match super::agy::models(&local) {
            Ok(Some(listed)) => {
                let mut catalog = agy_catalog(&listed);
                prefer(&mut catalog, super::agy::user_model().as_deref());
                Ok(catalog)
            }
            // Signed out after all.
            Ok(None) => return Found::Gone,
            Err(why) => Err(why),
        },
        _ => return Found::Gone,
    };
    match listed {
        Ok(catalog) if !catalog.models.is_empty() => Found::Catalog(Catalog {
            checked_ms: crate::win::island::now_ms(),
            ..catalog
        }),
        Ok(_) => {
            crate::report::trouble(&format!("{} listed no models", provider.name()));
            Found::Failed
        }
        // What it said may name the account: only Isle's own words go in the bug report.
        Err(_) => {
            crate::report::trouble(&format!(
                "Couldn\u{2019}t list {}\u{2019}s models",
                provider.name()
            ));
            Found::Failed
        }
    }
}

/// A JSON file, or null when it is missing or no JSON.
fn read_json(path: &std::path::Path) -> Value {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Claude's catalog as Claude Code keeps it for the account signed in (`cache\model-catalog` in its folder), else
/// its aliases by family name (isled's `read_claude`).
fn read_claude() -> Catalog {
    use isle_assistant::claude as shared;
    let homes = crate::usage::Homes::new(|name| std::env::var(name).ok(), &ai::places_here().home);
    let state = read_json(&homes.claude_state);
    let api_key = shared::API_KEY_VARIABLES
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
        || std::fs::read_to_string(claude_config().join("settings.json"))
            .ok()
            .and_then(|text| shared::sign_in_settings(&text))
            .is_some_and(|json| shared::settings_use_api_key(&json));
    let plan = if api_key {
        "API key".to_owned()
    } else {
        let credentials = read_json(&homes.claude_sign_in());
        match claude_plan_of(&credentials["claudeAiOauth"], &state["oauthAccount"]) {
            plan if plan.is_empty() => "API key".to_owned(),
            plan => plan,
        }
    };
    let org = state["oauthAccount"]["organizationUuid"]
        .as_str()
        .filter(|_| plan != "API key")
        .unwrap_or_default();
    let dir = claude_config().join("cache").join("model-catalog");
    let modified = |path: &PathBuf| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let cached = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            is_claude_catalog(&name, org)
        })
        .max_by_key(modified);
    claude_catalog(
        &cached.map(|path| read_json(&path)).unwrap_or_default(),
        plan,
    )
}

/// Whether `why`, from `provider`, is it saying it cannot use the model it was asked with.
fn refuses_model(provider: Provider, why: &str) -> bool {
    explain(provider, why)
        .error
        .ends_with("can\u{2019}t use that model")
}

/// What a request `answered`, or, when the AI refused its model, the answer to it asked `again` once with the plan's
/// default (isled's `retry_model`): the model refused is not asked for again (see `ai::models::choice`), its list is
/// looked at again, and the island tells of the model used instead.
pub(super) fn or_again<T>(
    answered: Result<T, String>,
    running: &mut Option<Box<dyn Engine>>,
    request: &mut Request,
    child: &Arc<Mutex<Option<Child>>>,
    again: impl FnOnce(&mut dyn Engine, &Request) -> Result<T, String>,
) -> Result<T, String> {
    let provider = request.provider;
    let Err(why) = &answered else {
        signed_in(provider);
        return answered;
    };
    signed_out(provider, why);
    if !refuses_model(provider, why) {
        return answered;
    }
    let picked = looking(|looking| {
        looking
            .asked
            .clone()
            .filter(|(asked, _)| *asked == provider)
            .map(|(_, picked)| picked)
    })
    .unwrap_or_default();
    let now = crate::win::island::now_ms();
    let own = own(provider);
    let refused = known::change(|known| {
        let ran = &request.model;
        let refused = known::refuse(known, provider, &picked, ran, || own.clone(), now);
        (refused, known.saved.clone())
    });
    save(&refused.1);
    // The plan may have changed: its models are looked at again, also when nothing is left to ask with.
    refresh(&[provider], Why::Refused);
    let Some((from, to)) = refused.0 else {
        return answered;
    };
    *running = None;
    request.model.clone_from(&to);
    let engine = running.insert(engine::start(request, child)?);
    let again = again(engine.as_mut(), request);
    if again.is_ok() {
        signed_in(provider);
        let switch = known::change(|known| {
            let switch = known.saved.tell(provider, Some(&from), &to);
            (switch, known.saved.clone())
        });
        save(&switch.1);
        if let Some(switch) = switch.0 {
            looking(|looking| looking.switch = Some((provider, switch)));
            tell();
        }
    } else {
        *running = None;
    }
    again
}

/// `provider` answered: an agy is signed in after all, so its models may be asked for (`ai::models::may_ask`).
fn signed_in(provider: Provider) {
    if provider == Provider::Agy && !known::read(|known| known.answered.contains(&"agy")) {
        known::change(|known| known.answered.push("agy"));
        refresh(&[provider], Why::Warm);
    }
}

/// agy said it waits for a sign-in (`why`): no more reason to think it signed in, so Automatic passes it by and its
/// models are not asked for, until it answers again.
fn signed_out(provider: Provider, why: &str) {
    if provider != Provider::Agy
        || !ai::agy::WAITS_FOR_SIGN_IN
            .iter()
            .any(|words| why.contains(words))
    {
        return;
    }
    let saved = known::change(|known| {
        known.answered.retain(|answered| *answered != "agy");
        let now = crate::win::island::now_ms();
        known
            .saved
            .take(provider, Found::Gone, now)
            .then(|| known.saved.clone())
    });
    if let Some(saved) = saved {
        save(&saved);
    }
    tell();
}

/// What `provider`'s own CLI answers with by default, where Isle answers with it too: the user's own Codex's model
/// (its config.toml read, so never on the island's thread nor under the lock of what is known).
fn own(provider: Provider) -> Option<String> {
    match provider {
        Provider::Codex => super::codex::user_model(),
        _ => None,
    }
}

/// The model `request` is asked with, for the pick it carries (Settings' choice for its AI; `ai::models::choice`),
/// worked out on the assistant's worker: a pick the plan lacks is told of, once (`MESSAGE`), and the AI's list is
/// looked at again as it is due.
pub(super) fn resolve(request: &mut Request) {
    load();
    let provider = request.provider;
    let picked = std::mem::take(&mut request.model);
    let own = own(provider);
    let (model, instead_of) =
        known::read(|known| known::choice(known, provider, &picked, || own.clone()));
    looking(|looking| looking.asked = Some((provider, picked)));
    let (switch, saved) = known::change(|known| {
        let before = known.saved.switched.clone();
        let switch = known.saved.tell(provider, instead_of.as_deref(), &model);
        let changed = known.saved.switched != before;
        (switch, changed.then(|| known.saved.clone()))
    });
    if let Some(saved) = saved {
        save(&saved);
    }
    if let Some(switch) = switch {
        looking(|looking| looking.switch = Some((provider, switch)));
        tell();
    }
    refresh(&[provider], Why::Warm);
    request.model = model;
}

impl App {
    /// What `provider` is asked with: Settings' pick for it, which the assistant's worker makes the model it really
    /// answers with (`resolve`), as nothing here may wait on a file.
    pub(super) fn assistant_model(&mut self, provider: Provider) -> String {
        WINDOW.store(self.island.hwnd.0 as isize, Ordering::Relaxed);
        self.settings.model_for(provider.id()).to_owned()
    }

    /// The island tells that `provider` answers with another model than the one picked (alerts.js's
    /// `modelSwitched`).
    fn tell_switch(&mut self, provider: Provider, (plan, picked, used): &Switch) {
        let alert = crate::win::agents::model_switched(provider.id(), plan, picked, used);
        self.post(alert);
    }

    /// The looking thread's MESSAGE: Settings shows what is known now, and the island tells of a model used
    /// instead.
    pub(in crate::win) fn models_message(&mut self) {
        if let Some((provider, switch)) = looking(|looking| looking.switch.take()) {
            self.tell_switch(provider, &switch);
        }
        self.draw_settings();
    }

    /// Settings drawn, its Assistant page on show (`shown`) in its window `settings`: the first time on this
    /// window, every AI's models are looked at again, as each is due (GNOME's `RefreshModels`).
    pub(in crate::win) fn models_shown(&mut self, settings: HWND, shown: bool) {
        static SHOWN_ON: AtomicIsize = AtomicIsize::new(0);
        let window = settings.0 as isize;
        if !shown {
            SHOWN_ON.store(0, Ordering::Relaxed);
            return;
        }
        // With the assistant off Isle asks no AI: only once it is turned on.
        if !self.settings.voice_assistant || SHOWN_ON.swap(window, Ordering::Relaxed) == window {
            return;
        }
        WINDOW.store(self.island.hwnd.0 as isize, Ordering::Relaxed);
        let providers: Vec<Provider> = Provider::all()
            .into_iter()
            .filter(|&provider| ai::runs_here(provider))
            .collect();
        refresh(&providers, Why::Asked);
    }
}
