// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Claude Code (`claude`) in stream-json print mode, with the user's own sign-in: one process per
//! conversation, kept to the web tools, without the user's settings, hooks, memory or MCP servers.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use anyhow::{Context, bail};
use jiff::civil::Date;

use crate::clock::local_date;
use isle_assistant::claude::{self as shared, EVENTS};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc::UnboundedSender;

use super::answer::Answer;
use super::child::{self, Events, Group};

const STDERR_LINES: usize = 20;

/// A running `claude`, with the last lines of its stderr kept to explain a failure.
pub struct Claude {
    _child: Group,
    stdin: ChildStdin,
    events: Events<ChildStdout>,
    stderr: Arc<Mutex<VecDeque<String>>>,
    pub conversation: Option<String>,
}

impl Claude {
    /// Starts Claude Code with Isle's job (`instructions`) in place of its own coding-agent prompt.
    pub fn start(
        program: &Path,
        model: &str,
        resume: Option<&str>,
        workspace: &Path,
        instructions: &str,
    ) -> anyhow::Result<Self> {
        std::fs::create_dir_all(workspace)?;
        let mut command = Command::new(program);
        // Kept to the web, none of the user's own settings, Isle's job and answer (isle-assistant's `arguments`).
        command.args(shared::arguments(instructions));
        // A file only the user can read: on the command line, any user could read an API key in it.
        let sign_in = crate::store::data_dir().join("claude-sign-in.json");
        match sign_in_settings() {
            Some(json) => {
                write_sign_in(&sign_in, &json).context("could not hand Claude its sign-in")?;
                command.arg("--settings").arg(&sign_in);
            }
            None => {
                std::fs::remove_file(&sign_in).ok();
            }
        }
        if !model.is_empty() {
            command.args(["--model", model]);
        }
        if let Some(id) = resume {
            command.args(["--resume", id]);
        }
        command
            .current_dir(workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = child::spawn(&mut command)
            .context("could not start claude; is Claude Code installed?")?;
        let stdin = child.stdin.take().expect("piped stdin");
        let events = Events::new(child.stdout.take().expect("piped stdout"));
        let stderr = Arc::new(Mutex::new(VecDeque::new()));
        let mut lines = BufReader::new(child.stderr.take().expect("piped stderr")).lines();
        let kept = stderr.clone();
        tokio::spawn(async move {
            while let Ok(Some(line)) = lines.next_line().await {
                let mut kept = kept.lock().unwrap();
                if kept.len() == STDERR_LINES {
                    kept.pop_front();
                }
                kept.push_back(line);
            }
        });
        Ok(Self {
            _child: child,
            stdin,
            events,
            stderr,
            conversation: resume.map(str::to_owned),
        })
    }

    /// One turn; an error carries what Claude Code printed to stderr meanwhile.
    pub async fn ask(
        &mut self,
        prompt: &str,
        images: &[PathBuf],
        activity: Option<&UnboundedSender<String>>,
        draft: Option<&UnboundedSender<String>>,
    ) -> anyhow::Result<Answer> {
        self.stderr.lock().unwrap().clear();
        self.turn(prompt, images, activity, draft)
            .await
            .map_err(|err| {
                let stderr = Vec::from(self.stderr.lock().unwrap().clone()).join(" | ");
                if stderr.is_empty() {
                    err
                } else {
                    err.context(stderr)
                }
            })
    }

    /// Sends the prompt and reads events until the result, passing on steps and the draft as they come.
    async fn turn(
        &mut self,
        prompt: &str,
        images: &[PathBuf],
        activity: Option<&UnboundedSender<String>>,
        draft: Option<&UnboundedSender<String>>,
    ) -> anyhow::Result<Answer> {
        // Claude Code that quit at once (signed out) still left its reason on stdout: read it then.
        let payload =
            shared::message_with_images(prompt, images).context("could not read attached image")?;
        let sent = self.stdin.write_all(payload.as_bytes()).await;
        // Its first event and its answer carry the conversation's id; tool results, the bulk, are skipped.
        let words: &[&str] = &EVENTS;
        let mut written = String::new();
        let mut shown = super::answer::Draft::default();
        while let Some(event) = self.events.next(words).await? {
            if let Some(id) = event["session_id"].as_str() {
                self.conversation = Some(id.to_owned());
            }
            match event["type"].as_str() {
                Some("result") => {
                    return shared::parse_result(&event).map_err(anyhow::Error::msg);
                }
                Some("stream_event") => {
                    let delta = &event["event"]["delta"];
                    if delta["type"] == "input_json_delta" {
                        written.push_str(delta["partial_json"].as_str().unwrap_or_default());
                        if let (Some(draft), Some(say)) = (draft, shown.after(&written)) {
                            draft.send(say.to_owned()).ok();
                        }
                    } else if event["event"]["type"] == "content_block_start" {
                        written.clear();
                    }
                }
                Some("assistant") => {
                    if let Some(activity) = activity {
                        shared::steps(&event).into_iter().for_each(|step| {
                            activity.send(step).ok();
                        });
                    }
                }
                _ => {}
            }
        }
        sent.context("claude stopped")?;
        bail!("claude stopped")
    }
}

/// `$CLAUDE_CONFIG_DIR`, else `~/.claude`: where Claude Code keeps its sign-in, settings and chats.
pub fn config_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|dir| !dir.is_empty())
        .map_or_else(
            || dirs::home_dir().unwrap_or_default().join(".claude"),
            PathBuf::from,
        )
}

/// The parts of the user's settings.json that say how they sign in, as `--settings` JSON, if any.
fn sign_in_settings() -> Option<String> {
    let text = std::fs::read_to_string(config_dir().join("settings.json")).ok()?;
    shared::sign_in_settings(&text)
}

/// Writes `json` to `path` made anew, so it is the user's alone whatever an older file was.
fn write_sign_in(path: &Path, json: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        crate::store::create_private_dir(dir)?;
    }
    match std::fs::remove_file(path) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err),
        _ => {}
    }
    crate::store::write_private(path, json.as_bytes())
}

/// Whether Claude Code has a way to sign in: its own sign-in, an API key, or a cloud it is set to use.
pub fn signed_in() -> bool {
    config_dir().join(".credentials.json").exists() || uses_api_key()
}

/// Whether it signs in with an API key or a cloud (Bedrock, Vertex), from isled's environment or the
/// user's settings, rather than with a Claude plan.
pub fn uses_api_key() -> bool {
    let env_says = shared::API_KEY_VARIABLES
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
    let settings_say = sign_in_settings().is_some_and(|json| shared::settings_use_api_key(&json));
    env_says || settings_say
}

/// Claude Code's own state (the account, its plan): `.claude.json` in `$CLAUDE_CONFIG_DIR`, else in home.
pub fn state_file() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| dirs::home_dir().unwrap_or_default(), PathBuf::from)
        .join(".claude.json")
}

/// Where Claude Code keeps the conversations it had in Isle's workspace (and only those).
fn store() -> Option<PathBuf> {
    let workspace = crate::store::data_dir().join("assistant");
    // Claude Code names a project's folder after its path, every character but letters and digits a dash.
    let name: String = workspace
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    Some(config_dir().join("projects").join(name))
}

/// Deletes Isle's Claude conversation `id` now (an id as Claude makes them, never a path).
pub fn forget(id: &str) {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return;
    }
    if let Some(dir) = store() {
        std::fs::remove_file(dir.join(format!("{id}.jsonl"))).ok();
    }
}

/// Deletes Isle's Claude conversations last changed before `today`.
pub fn prune(today: Date) {
    let Some(entries) = store().and_then(|dir| std::fs::read_dir(dir).ok()) else {
        return;
    };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|time| local_date(time).is_some_and(|day| day < today));
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !old || kind.is_symlink() {
            continue;
        }
        // A conversation is `<id>.jsonl`, and a `<id>/` folder beside it for what its tools kept.
        if kind.is_dir() {
            std::fs::remove_dir_all(entry.path()).ok();
        } else if entry.path().extension().is_some_and(|e| e == "jsonl") {
            std::fs::remove_file(entry.path()).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_sign_in_is_the_users_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("isle-claude-{}", std::process::id()));
        let path = dir.join("claude-sign-in.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_sign_in(&path, r#"{"env":{"ANTHROPIC_API_KEY":"k"}}"#).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("ANTHROPIC_API_KEY")
        );
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn keeps_to_isles_own_conversations() {
        let dir = store().unwrap();
        assert!(dir.starts_with(dirs::home_dir().unwrap().join(".claude/projects")));
        // Named after Isle's own workspace, wherever its data folder is (XDG_DATA_HOME moves it).
        let workspace = crate::store::data_dir().join("assistant");
        assert!(
            dir.to_string_lossy()
                .ends_with(&*workspace.to_string_lossy().replace(['/', '.'], "-")),
            "{}",
            dir.display()
        );
    }
}
