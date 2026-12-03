// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Claude Code on Windows, as isled asks it (`isle_assistant::claude`): stream-json print mode, one process per
//! conversation, kept to the web tools, without the user's settings, hooks, memory or MCP servers.

use std::io::{BufRead, Write};
use std::process::Child;
use std::sync::{Arc, Mutex};

use isle_assistant::answer::Answer;
use isle_assistant::claude as shared;
use isle_assistant::provider::Provider;

use super::Request;
use super::engine::{self, Engine, Out, Process};

/// A line of its output longer than this is skipped.
const MAX_LINE: usize = 8 * 1024 * 1024;

/// A running Claude Code.
pub struct Claude {
    process: Process,
    model: String,
}

impl Claude {
    /// Starts Claude Code for `request`.
    pub fn start(request: &Request, child: &Arc<Mutex<Option<Child>>>) -> Result<Self, String> {
        let mut command = engine::command(&request.launch, &request.workspace);
        command.args(shared::arguments(&request.instructions));
        if let Some(sign_in) = &request.sign_in {
            command.arg("--settings").arg(sign_in);
        }
        if !request.model.is_empty() {
            command.args(["--model", &request.model]);
        }
        if let Some(id) = &request.resume {
            command.args(["--resume", id]);
        }
        Ok(Self {
            process: Process::spawn(&mut command, "claude", child)?,
            model: request.model.clone(),
        })
    }
}

impl Engine for Claude {
    /// One turn (isled's claude.rs `turn`): the prompt sent, its events read until its answer, its steps and its
    /// words told as they come.
    fn ask(&mut self, prompt: &str, out: &Out) -> Result<Answer, String> {
        self.process.kept.clear_stderr();
        // Claude Code that quit at once (signed out) still left its reason on stdout: read it then.
        let _sent = self
            .process
            .stdin
            .write_all(shared::message(prompt).as_bytes())
            .and_then(|()| self.process.stdin.flush());
        let mut written = String::new();
        let mut draft = crate::voice::Draft::default();
        let mut line = Vec::new();
        loop {
            line.clear();
            match self.process.stdout.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => return Err(self.process.kept.stopped()),
                Ok(_) => {}
            }
            if line.len() > MAX_LINE {
                continue;
            }
            let Ok(text) = std::str::from_utf8(&line) else {
                continue;
            };
            if !shared::EVENTS.iter().any(|word| text.contains(word)) {
                continue;
            }
            let Ok(event) = serde_json::from_str::<serde_json::Value>(text.trim_end()) else {
                continue;
            };
            if let Some(id) = event["session_id"].as_str() {
                out.conversation(id);
            }
            match event["type"].as_str() {
                Some("result") => return shared::parse_result(&event),
                Some("stream_event") => {
                    let delta = &event["event"]["delta"];
                    if delta["type"] == "input_json_delta" {
                        written.push_str(delta["partial_json"].as_str().unwrap_or_default());
                        if let Some(say) = draft.after(&written) {
                            out.draft(say);
                        }
                    } else if event["event"]["type"] == "content_block_start" {
                        written.clear();
                    }
                }
                Some("assistant") => {
                    if let Some(step) = shared::steps(&event).pop() {
                        out.activity(step);
                    }
                }
                _ => {}
            }
        }
    }

    fn provider(&self) -> Provider {
        Provider::Claude
    }

    fn model(&self) -> &str {
        &self.model
    }
}
