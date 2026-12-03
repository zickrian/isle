// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Codex on Windows, as isled asks it (`crate::ai::codex` has its words): `codex app-server`, one per conversation,
//! kept up between turns so a reply needs no start-up, in a home of Isle's own (%LOCALAPPDATA%\Isle\codex) apart
//! from the user's chats and settings. Only the user's sign-in is shared with it (`crate::ai::share`): a token it
//! renews goes back to the user's own Codex after every turn and as it quits.

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use isle_assistant::answer::Answer;
use isle_assistant::provider::Provider;
use serde_json::{Value, json};

use super::Request;
use super::engine::{self, Engine, Kept, Out, Process};
use crate::ai::codex::{self as words, Server};
use crate::ai::{self, Launch, share};

/// Deleting a conversation waits this long for Codex's word, a few times (the Codex that had it may still be
/// letting go of it, a moment after it was stopped).
const DELETE_WAIT: Duration = Duration::from_secs(8);
const DELETE_TRIES: usize = 4;
const DELETE_AGAIN: Duration = Duration::from_millis(500);
/// Listing the models waits this long for Codex (isled's CODEX_TIMEOUT), reading at most this many pages.
const MODELS_WAIT: Duration = Duration::from_secs(30);
const MODEL_PAGES: usize = 5;

/// Held while one of Isle's Codexes starts: two making their databases at once all but one stop ("failed to
/// initialize sqlite state runtime").
static STARTING: Mutex<()> = Mutex::new(());

/// Codex's home for Isle, in Isle's own folder (`local`); it shares only the user's sign-in.
fn home(local: &Path) -> PathBuf {
    local.join("codex")
}

/// The user's own Codex home: `%CODEX_HOME%`, else `.codex` in their folder.
fn user_home() -> PathBuf {
    let moved = std::env::var_os("CODEX_HOME").map(PathBuf::from);
    words::user_home(moved, &ai::places_here().home)
}

/// Where the user's own Codex keeps its sign-in.
fn user_auth() -> PathBuf {
    user_home().join("auth.json")
}

/// The model the user's own Codex answers with, which Isle's answers with too unless Settings pick another (see
/// `models::choice`).
pub(super) fn user_model() -> Option<String> {
    words::model_in(&std::fs::read_to_string(user_home().join("config.toml")).ok()?)
}

/// Isle's Codex home made ready: its settings written anew, and the user's sign-in shared into it.
fn ready(home: &Path) -> Result<(), String> {
    std::fs::create_dir_all(home).map_err(|e| format!("could not make Codex's folder: {e}"))?;
    share::share(&user_auth(), &home.join("auth.json"));
    std::fs::write(home.join("config.toml"), words::CONFIG)
        .map_err(|e| format!("could not write Codex's settings: {e}"))
}

/// One app server, greeted.
struct Running {
    server: Server<BufReader<ChildStdout>, ChildStdin>,
    kept: Kept,
}

/// Starts an app server in `home` and says hello to it.
fn serve(
    launch: &Launch,
    workspace: &Path,
    home: &Path,
    model: &str,
    instructions: &str,
    resume: Option<&str>,
    child: &Arc<Mutex<Option<Child>>>,
) -> Result<Running, String> {
    ready(home)?;
    let mut command = engine::command(launch, workspace);
    command.args(words::ARGUMENTS).env("CODEX_HOME", home);
    let starting = STARTING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Process {
        stdin,
        stdout,
        kept,
    } = Process::spawn(&mut command, "codex", child)?;
    let mut server = Server::new(stdout, stdin, model, workspace, instructions, resume)?;
    server.hello().map_err(|why| kept.explained(why))?;
    drop(starting);
    Ok(Running { server, kept })
}

/// Codex for one conversation.
pub struct Codex {
    running: Option<Running>,
    launch: Launch,
    workspace: PathBuf,
    home: PathBuf,
    /// The model it was started with ("" for Codex's own default), and the one it answers with.
    model: String,
    answers_with: String,
    instructions: String,
    conversation: Option<String>,
    child: Arc<Mutex<Option<Child>>>,
}

impl Codex {
    /// Starts Codex for `request`; the conversation is opened with its first turn.
    pub fn start(request: &Request, child: &Arc<Mutex<Option<Child>>>) -> Result<Self, String> {
        let home = home(&engine::local(request));
        words::prune(&home, engine::left_over());
        let mut codex = Self {
            running: None,
            launch: request.launch.clone(),
            workspace: request.workspace.clone(),
            home,
            model: request.model.clone(),
            // Without a pick the user's own model is chosen already (`models::choice`): "" is Codex's own default.
            answers_with: request.model.clone(),
            instructions: request.instructions.clone(),
            conversation: request.resume.clone(),
            child: child.clone(),
        };
        codex.running = Some(codex.serve()?);
        Ok(codex)
    }

    fn serve(&self) -> Result<Running, String> {
        serve(
            &self.launch,
            &self.workspace,
            &self.home,
            &self.answers_with,
            &self.instructions,
            self.conversation.as_deref(),
            &self.child,
        )
    }
}

impl Engine for Codex {
    fn ask(&mut self, prompt: &str, out: &Out) -> Result<Answer, String> {
        // Its last server had a turn stopped mid-way: another, which resumes the conversation.
        if self.running.is_none() {
            self.running = Some(self.serve()?);
        }
        let Some(running) = self.running.as_mut() else {
            return Err("codex stopped".into());
        };
        running.kept.clear_stderr();
        let answer = running.server.turn(prompt, out);
        if let Some(id) = &running.server.conversation {
            self.conversation = Some(id.clone());
        }
        let answer = answer.map_err(|why| running.kept.explained(why));
        if running.server.interrupted() {
            self.running = None;
        }
        // A token it renewed meanwhile goes back to the user's own Codex.
        share::share(&user_auth(), &self.home.join("auth.json"));
        answer
    }

    fn provider(&self) -> Provider {
        Provider::Codex
    }

    fn model(&self) -> &str {
        &self.model
    }
}

impl Drop for Codex {
    fn drop(&mut self) {
        // Gone first, so what it last wrote of its sign-in is what goes back.
        self.running = None;
        share::share(&user_auth(), &self.home.join("auth.json"));
    }
}

/// Deletes Isle's Codex conversation `id` (isled's codex.rs `forget`): through Codex itself, which keeps it in its
/// databases too, then any file of it left. Off the island's thread: Codex takes a moment to start.
pub fn forget(local: &Path, id: &str) {
    if !words::valid_id(id) {
        return;
    }
    let (home, workspace, id) = (home(local), local.join("assistant"), id.to_owned());
    let _ = std::thread::Builder::new()
        .name("isle-codex-forget".into())
        .spawn(move || {
            for attempt in 0..DELETE_TRIES {
                if delete_thread(&home, &workspace, &id).is_ok() {
                    break;
                }
                if attempt + 1 < DELETE_TRIES {
                    std::thread::sleep(DELETE_AGAIN);
                }
            }
            words::forget_files(&home, &id);
        });
}

/// Asks a short-lived app server to delete thread `id`; ended if it has not answered within `DELETE_WAIT`.
fn delete_thread(home: &Path, workspace: &Path, id: &str) -> Result<(), String> {
    let launch = ai::launch_of("codex", &ai::places_here())
        .ok_or_else(|| "codex is not installed".to_owned())?;
    engine::ended_after(DELETE_WAIT, |child| {
        serve(&launch, workspace, home, "", "", None, child)
            .and_then(|mut running| running.server.delete(id))
    })
}

/// The account and the pages of `model/list` (isled's `Codex::models`), from a short-lived app server in Isle's home
/// for Codex (in `local`), which shares only the user's sign-in; ended if it has not answered within `MODELS_WAIT`.
pub(super) fn models(local: &Path) -> Result<(Value, Vec<Value>), String> {
    let launch = ai::launch_of("codex", &ai::places_here())
        .ok_or_else(|| "codex is not installed".to_owned())?;
    let (home, workspace) = (home(local), local.join("assistant"));
    engine::ended_after(MODELS_WAIT, |child| {
        let mut running = serve(&launch, &workspace, &home, "", "", None, child)?;
        let mut ask = |method: &str, params: Value| {
            let asked = running.server.request(method, params);
            asked.map_err(|why| running.kept.explained(why))
        };
        let account = ask("account/read", json!({}))?;
        let mut pages = Vec::new();
        let mut cursor = Value::Null;
        for _ in 0..MODEL_PAGES {
            let page = ask(
                "model/list",
                json!({"cursor": cursor, "includeHidden": false}),
            )?;
            cursor = page["nextCursor"].clone();
            pages.push(page);
            if cursor.is_null() {
                break;
            }
        }
        Ok((account, pages))
    })
}
