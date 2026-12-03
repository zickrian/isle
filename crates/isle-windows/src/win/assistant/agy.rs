// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Antigravity (`agy`) on Windows, as isled asks it (`crate::ai::agy` has its words): stream-json print mode, one
//! process per conversation, in a home of Isle's own (%LOCALAPPDATA%\Isle\agy, given to it as its user folder), so
//! Isle's conversations stay apart from the user's own agy. Its sign-in is the user's: Windows keeps it for agy
//! (the Credential Manager), which every agy of this user reads; where agy keeps it in a file instead, that file is
//! shared (`crate::ai::share`). Every tool it would use is put to Isle first (`isle.exe --agy-guard`): only
//! searching and reading the web pass.

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use isle_assistant::answer::Answer;
use isle_assistant::provider::Provider;

use super::Request;
use super::engine::{self, Engine, Kept, Out, Process};
use crate::ai::agy as words;
use crate::ai::events::Events;
use crate::ai::{self, share};

/// A conversation's files are let go of a moment after its agy was stopped: deleting them is tried this often.
const FORGET_TRIES: usize = 6;
const FORGET_AGAIN: Duration = Duration::from_millis(500);
/// `agy models` waits this long for agy's servers (isled's AGY_TIMEOUT).
const MODELS_WAIT: Duration = Duration::from_secs(20);

/// agy's home for Isle, in Isle's own folder (`local`).
fn home(local: &Path) -> PathBuf {
    local.join("agy")
}

/// Shares the user's agy sign-in, where it is a file, into Isle's home for agy; a renewed one goes back.
fn share_sign_in(home: &Path) {
    let user = ai::places_here().home;
    if user.as_os_str().is_empty() {
        return;
    }
    for login in words::LOGINS {
        share::share(&user.join(login), &home.join(login));
    }
}

/// The model the user's own agy uses, which Isle's answers with too unless Settings pick another.
pub(super) fn user_model() -> Option<String> {
    let settings = ai::places_here()
        .home
        .join(words::STORE)
        .join("settings.json");
    words::model_in(&std::fs::read_to_string(settings).ok()?)
}

/// A running agy.
pub struct Agy {
    stdin: ChildStdin,
    events: Events<BufReader<ChildStdout>>,
    /// Gone before the sign-in is handed back (`drop`).
    kept: Option<Kept>,
    home: PathBuf,
    model: String,
    /// Isle's job, said with a new conversation's first request: agy takes no instructions of its own
    /// (`Provider::takes_instructions`).
    job: Option<String>,
}

impl Agy {
    /// Starts agy for `request` in its own home, with Isle's guard on its tools.
    pub fn start(request: &Request, child: &Arc<Mutex<Option<Child>>>) -> Result<Self, String> {
        let home = home(&engine::local(request));
        std::fs::create_dir_all(&home).map_err(|e| format!("could not make agy's folder: {e}"))?;
        words::prune(&home.join(words::STORE), engine::left_over());
        share_sign_in(&home);
        let isle = std::env::current_exe().map_err(|e| format!("could not find Isle: {e}"))?;
        let program = isle.file_name().unwrap_or_default().to_string_lossy();
        let hooks = request.workspace.join(words::HOOKS_FILE[0]);
        std::fs::create_dir_all(&hooks)
            .and_then(|()| std::fs::write(hooks.join(words::HOOKS_FILE[1]), words::hooks(&program)))
            .map_err(|e| format!("could not write agy's hooks: {e}"))?;
        let model = if request.model.is_empty() {
            user_model().unwrap_or_default()
        } else {
            request.model.clone()
        };
        let mut command = engine::command(&request.launch, &request.workspace);
        // Isle's folder before all others, so the hook's bare name is this Isle (`words::hooks`).
        let path = std::env::var_os("PATH").unwrap_or_default();
        let folders = isle
            .parent()
            .into_iter()
            .chain(request.launch.program.parent())
            .map(Path::to_path_buf)
            .chain(std::env::split_paths(&path));
        if let Ok(joined) = std::env::join_paths(folders) {
            command.env("PATH", joined);
        }
        command
            .args(words::arguments(&model, request.resume.as_deref()))
            // Its own home only, and no update of itself in the middle of an answer.
            .env("USERPROFILE", &home)
            .env("HOME", &home)
            .env("AGY_CLI_DISABLE_AUTO_UPDATE", "1")
            // The guard's bare name is never looked for in the folder its hook runs in, only on the PATH.
            .env("NoDefaultCurrentDirectoryInExePath", "1");
        let Process {
            stdin,
            stdout,
            kept,
        } = Process::spawn_until(&mut command, "agy", child, &words::WAITS_FOR_SIGN_IN)?;
        Ok(Self {
            stdin,
            events: Events::new(stdout),
            kept: Some(kept),
            home,
            model: request.model.clone(),
            job: request
                .resume
                .is_none()
                .then(|| request.instructions.clone()),
        })
    }
}

impl Engine for Agy {
    fn ask(&mut self, prompt: &str, out: &Out) -> Result<Answer, String> {
        if let Some(kept) = &self.kept {
            kept.clear_stderr();
        }
        let prompt = match self.job.take() {
            Some(job) => format!("{job}\n{prompt}"),
            None => prompt.to_owned(),
        };
        let answer = words::turn(&mut self.events, &mut self.stdin, &prompt, out);
        answer.map_err(|why| match &self.kept {
            Some(kept) => kept.explained(why),
            None => why,
        })
    }

    fn provider(&self) -> Provider {
        Provider::Agy
    }

    fn model(&self) -> &str {
        &self.model
    }
}

impl Drop for Agy {
    // Quitting, agy may have renewed its sign-in: the user's own agy gets it.
    fn drop(&mut self) {
        self.kept = None;
        share_sign_in(&self.home);
    }
}

/// Deletes Isle's agy conversation `id` (isled's agy.rs `forget`). Off the island's thread, and more than once: the
/// agy that had it holds its files a moment after it was stopped, and Windows deletes no file still open.
pub fn forget(local: &Path, id: &str) {
    let (store, id) = (home(local).join(words::STORE), id.to_owned());
    let _ = std::thread::Builder::new()
        .name("isle-agy-forget".into())
        .spawn(move || {
            for attempt in 0..FORGET_TRIES {
                if words::forget(&store, &id) {
                    break;
                }
                if attempt + 1 < FORGET_TRIES {
                    std::thread::sleep(FORGET_AGAIN);
                }
            }
        });
}

/// What `agy models` lists for this account (`id<TAB>name` lines; isled's agy.rs `models`), run in Isle's home for
/// agy (in `local`) as every agy here, asking nothing of the AI. `None` when agy says it waits for a sign-in: it is
/// ended there and then, never left waiting.
pub(super) fn models(local: &Path) -> Result<Option<String>, String> {
    use std::io::Read;
    let launch = ai::launch_of("agy", &ai::places_here())
        .ok_or_else(|| "agy is not installed".to_owned())?;
    let home = home(local);
    std::fs::create_dir_all(&home).map_err(|e| format!("could not make agy's folder: {e}"))?;
    share_sign_in(&home);
    let mut command = engine::command(&launch, &home);
    command
        .arg("models")
        .env("USERPROFILE", &home)
        .env("HOME", &home)
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "1");
    let listed = engine::ended_after(MODELS_WAIT, |child| {
        let Process {
            stdin,
            mut stdout,
            kept,
        } = Process::spawn_until(&mut command, "agy", child, &words::WAITS_FOR_SIGN_IN)?;
        drop(stdin);
        let mut listed = String::new();
        let read = stdout.read_to_string(&mut listed);
        let ended = child
            .lock()
            .ok()
            .and_then(|mut child| child.take())
            .and_then(|mut child| child.wait().ok());
        let said = kept.stopped();
        let waits = |text: &str| words::WAITS_FOR_SIGN_IN.iter().any(|w| text.contains(w));
        if waits(&said) || waits(&listed) {
            return Ok(None);
        }
        match (read, ended) {
            (Ok(_), Some(status)) if status.success() => Ok(Some(listed)),
            _ => Err(said),
        }
    });
    // It may have renewed its sign-in meanwhile: the user's own agy gets it.
    share_sign_in(&home);
    listed
}
