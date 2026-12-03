// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Codex as an app server, as isled drives it (crates/isle-daemon/src/assistant/codex.rs): one process per
//! conversation, kept up between turns, read-only with web search, in a home of Isle's own that shares only the
//! user's sign-in. Here is what is said to it and read from it, over any pipe; starting the program and its home
//! are Windows' (`win/assistant/codex.rs`). Its sign-in is the user's own Codex's, never handled by Isle.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use isle_assistant::answer::{self, Answer, SCHEMA};
use isle_assistant::provider::EFFORT;
use serde_json::{Value, json};

use super::events::{Events, Hears};

/// Blank space an answer ends in once its model is stuck (see `stuck`): far more than JSON ever needs.
const STUCK_BLANKS: usize = 200;

/// Isle's Codex only answers, with web search: no shell, no files, no browser or desktop control, no plugins or
/// apps. Unknown keys are ignored, so names a Codex version lacks do no harm. Its sign-in stays a file, the one
/// shared with the user's own Codex.
pub const CONFIG: &str =
    "# Written by Isle on every start: Codex here only answers; Isle runs the actions.
web_search = \"live\"
cli_auth_credentials_store = \"file\"
# Isle's own job and context say all: none of Codex's coding-agent notes about its sandbox (which would
# make it think it cannot act; Isle acts for it), its environment, apps or collaboration modes.
include_permissions_instructions = false
include_environment_context = false
include_apps_instructions = false
include_collaboration_mode_instructions = false
[features]
shell_tool = false
unified_exec = false
unified_exec_tty = false
shell_snapshot = false
apply_patch_freeform = false
view_image = false
computer_use = false
browser_use = false
browser_use_external = false
browser_use_full_cdp_access = false
in_app_browser = false
in_app_local_automation = false
apps = false
plugins = false
remote_plugin = false
plugin_sharing = false
hooks = false
multi_agent = false
image_generation = false
skill_search = false
skill_mcp_dependency_install = false
tool_suggest = false
goals = false
worktrees = false
workspace_dependencies = false
sleep_tool = false
memories = false
";

/// What follows the program's name: the app server, read-only whatever its settings say.
pub const ARGUMENTS: [&str; 3] = ["app-server", "-c", "sandbox_mode=\"read-only\""];

/// One `codex app-server`, spoken to over `R` and `W`, and the conversation it holds.
pub struct Server<R, W> {
    events: Events<R>,
    writer: W,
    model: String,
    /// The folder it works in, as it is told with each conversation.
    cwd: String,
    instructions: String,
    schema: Value,
    next_id: u64,
    /// The thread is loaded in this process (started, or resumed from `conversation`).
    ready: bool,
    /// A turn was stopped mid-way and never seen to end: this server is not asked again.
    interrupted: bool,
    pub conversation: Option<String>,
}

impl<R: BufRead, W: Write> Server<R, W> {
    /// A server just started, not yet greeted (`hello`). The conversation (`resume`, else a new one with
    /// `instructions` as its job) is opened with the first turn. `model` "" is Codex's own default.
    pub fn new(
        reader: R,
        writer: W,
        model: &str,
        cwd: &Path,
        instructions: &str,
        resume: Option<&str>,
    ) -> Result<Self, String> {
        let schema = serde_json::from_str(&strict(SCHEMA)?).map_err(|e| e.to_string())?;
        Ok(Self {
            events: Events::new(reader),
            writer,
            model: model.to_owned(),
            cwd: cwd.to_string_lossy().into_owned(),
            instructions: instructions.to_owned(),
            schema,
            next_id: 0,
            ready: false,
            interrupted: false,
            conversation: resume.map(str::to_owned),
        })
    }

    /// Says hello, as every app server wants before anything else.
    pub fn hello(&mut self) -> Result<(), String> {
        let version = env!("CARGO_PKG_VERSION");
        self.request(
            "initialize",
            json!({"clientInfo": {"name": "isle", "version": version}}),
        )?;
        self.write(&json!({"jsonrpc": "2.0", "method": "initialized"}))
    }

    /// Whether a turn was stopped and never seen to end: start another server (resuming the conversation).
    pub fn interrupted(&self) -> bool {
        self.interrupted
    }

    /// The conversation loaded in this process: resumed (once its process had to go), else started.
    fn open(&mut self) -> Result<(), String> {
        if self.ready {
            return Ok(());
        }
        let model = (!self.model.is_empty()).then(|| self.model.clone());
        let resumed = match self.conversation.clone() {
            Some(id) => self
                .request(
                    "thread/resume",
                    json!({"threadId": id, "model": model, "cwd": self.cwd,
                        "approvalPolicy": "never", "sandbox": "read-only"}),
                )
                .ok(),
            None => None,
        };
        let thread = match resumed {
            Some(thread) => thread,
            // Gone (deleted as its day ended, say): a new one.
            None => self.request(
                "thread/start",
                json!({"model": model, "cwd": self.cwd, "approvalPolicy": "never",
                    "sandbox": "read-only", "baseInstructions": self.instructions}),
            )?,
        };
        self.conversation = thread["thread"]["id"].as_str().map(str::to_owned);
        if self.conversation.is_none() {
            return Err("codex opened no conversation".into());
        }
        self.ready = true;
        Ok(())
    }

    /// One turn: its events read until Codex is done, `hears` told its web searches, its words as they stream in
    /// and the conversation's id; anything it asks of Isle is refused.
    pub fn turn(&mut self, prompt: &str, hears: &dyn Hears) -> Result<Answer, String> {
        if self.interrupted {
            return Err("codex was stopped mid-answer".into());
        }
        self.open()?;
        let thread = self.conversation.clone().unwrap_or_default();
        hears.conversation(&thread);
        let params = json!({"threadId": thread, "input": [{"type": "text", "text": prompt}],
            "outputSchema": self.schema, "effort": EFFORT});
        let started = self.send("turn/start", params)?;
        let mut turn: Option<String> = None;
        let mut answer = None;
        let mut written = String::new();
        let mut draft = crate::voice::Draft::default();
        while let Some(message) = self.next()? {
            // Refused (the thread busy or gone, say), it says why now rather than never start.
            if let Some(reply) = reply_to(&message, started) {
                turn = reply?["turn"]["id"].as_str().map(str::to_owned);
                continue;
            }
            match message["method"].as_str() {
                Some("item/agentMessage/delta") => {
                    written.push_str(message["params"]["delta"].as_str().unwrap_or_default());
                    if stuck(&written) {
                        self.interrupt(&thread, turn.as_deref());
                        return salvage(&written)
                            .ok_or_else(|| "codex got stuck writing its answer".to_owned())
                            .and_then(|text| parse_answer(&text));
                    }
                    if let Some(say) = draft.after(&written) {
                        hears.draft(say);
                    }
                }
                Some("item/started") => {
                    if let Some(step) = step(&message["params"]["item"]) {
                        hears.activity(step);
                    }
                }
                Some("item/completed") => {
                    let item = &message["params"]["item"];
                    if item["type"] == "agentMessage" {
                        answer = item["text"].as_str().map(str::to_owned);
                    }
                }
                Some("turn/completed") => {
                    if let Some(reason) = message["params"]["turn"]["error"]["message"].as_str() {
                        return Err(reason.to_owned());
                    }
                    return match answer {
                        Some(text) => parse_answer(&text),
                        None => Err("codex answered nothing".into()),
                    };
                }
                Some("error") if message["params"]["willRetry"] != true => {
                    return Err(message["params"]["error"]["message"]
                        .as_str()
                        .unwrap_or("codex failed")
                        .to_owned());
                }
                // It asks something of Isle (an approval, say): never granted; this Codex only answers.
                Some(_) if message.get("id").is_some() => self.reply_error(&message["id"])?,
                _ => {}
            }
        }
        Err("codex stopped".into())
    }

    /// Deletes thread `id`, in Codex's databases too (`thread/delete`).
    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        self.request("thread/delete", json!({"threadId": id}))
            .map(|_| ())
    }

    /// Sends a request and waits for its result, refusing whatever Codex asks meanwhile.
    pub fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.send(method, params)?;
        while let Some(message) = self.next()? {
            if let Some(reply) = reply_to(&message, id) {
                return reply;
            }
            if message.get("id").is_some() && message.get("method").is_some() {
                self.reply_error(&message["id"])?;
            }
        }
        Err("codex stopped".into())
    }

    fn next(&mut self) -> Result<Option<Value>, String> {
        self.events
            .next(&[""])
            .map_err(|_| "codex stopped".to_owned())
    }

    /// Sends a JSON-RPC request without waiting; returns its id.
    fn send(&mut self, method: &str, params: Value) -> Result<u64, String> {
        self.next_id += 1;
        let id = self.next_id;
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        Ok(id)
    }

    /// Asks Codex to stop `turn`. Whether it does is not waited for (a read from its pipe cannot be given up on):
    /// this server is not asked again, and the next request starts another, resuming the conversation.
    fn interrupt(&mut self, thread: &str, turn: Option<&str>) {
        self.interrupted = true;
        if let Some(turn) = turn {
            let _ = self.send(
                "turn/interrupt",
                json!({"threadId": thread, "turnId": turn}),
            );
        }
    }

    /// Refuses a request from Codex, such as an approval.
    fn reply_error(&mut self, id: &Value) -> Result<(), String> {
        self.write(&json!({"jsonrpc": "2.0", "id": id,
            "error": {"code": -32601, "message": "Isle's Codex only answers"}}))
    }

    /// One message per line, as the app server reads them.
    fn write(&mut self, message: &Value) -> Result<(), String> {
        self.writer
            .write_all(format!("{message}\n").as_bytes())
            .and_then(|()| self.writer.flush())
            .map_err(|_| "codex stopped".to_owned())
    }
}

/// Codex's reply to request `id`, if `message` is it: its result, or why it refused.
fn reply_to(message: &Value, id: u64) -> Option<Result<Value, String>> {
    if message["id"] != id || message.get("method").is_some() {
        return None;
    }
    Some(match message.get("error") {
        Some(error) => Err(error["message"]
            .as_str()
            .unwrap_or("codex refused")
            .to_owned()),
        None => Ok(message["result"].clone()),
    })
}

/// What Codex starts doing, for the island: its web searches.
fn step(item: &Value) -> Option<String> {
    if item["type"] != "webSearch" {
        return None;
    }
    Some(match item["query"].as_str().filter(|q| !q.is_empty()) {
        Some(query) => format!("Searching the web for \u{201c}{query}\u{201d}\u{2026}"),
        None => "Searching the web\u{2026}".into(),
    })
}

/// Its answer; without the JSON asked for, the text as said, as the other AIs' (see `answer::from_text`).
fn parse_answer(text: &str) -> Result<Answer, String> {
    let Ok(mut value) = serde_json::from_str::<Value>(text.trim()) else {
        if text.trim().is_empty() {
            return Err("codex answered nothing".into());
        }
        return Ok(answer::from_text(text));
    };
    // Its schema has every field, unused ones null: only what was given is kept.
    if let Some(answer) = value.as_object_mut() {
        answer.retain(|_, field| !field.is_null());
    }
    if let Some(actions) = value["actions"].as_array_mut() {
        for action in actions.iter_mut().filter_map(Value::as_object_mut) {
            action.retain(|_, field| !field.is_null());
        }
    }
    let mut answer: Answer = serde::Deserialize::deserialize(&value)
        .map_err(|e| format!("codex answered oddly: {e}"))?;
    answer.actions.iter_mut().for_each(answer::window_focus);
    Ok(answer)
}

/// Whether the answer only grows by blank space: held to the schema, a model can find no way on (an action's other
/// fields still owed) and writes spaces, which JSON allows, until it is stopped.
fn stuck(written: &str) -> bool {
    written.len() - written.trim_end().len() >= STUCK_BLANKS
}

/// `text`, cut off mid-way, with its open string, arrays and objects closed:
/// `{"say":"Ok","actions":[{"type":"lock"` gives `{"say":"Ok","actions":[{"type":"lock"}]}`.
fn closed(text: &str) -> String {
    let mut open = Vec::new();
    let (mut in_string, mut escaped) = (false, false);
    for c in text.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            '{' if !in_string => open.push('}'),
            '[' if !in_string => open.push(']'),
            '}' | ']' if !in_string => {
                open.pop();
            }
            _ => {}
        }
    }
    let mut out = text.to_owned();
    if in_string {
        out.push('"');
    }
    out.extend(open.iter().rev());
    out
}

/// The JSON a stuck answer was writing, closed after its last whole field; None if none parses.
fn salvage(written: &str) -> Option<String> {
    let mut text = written.trim_end();
    // A field cut off (a key without its value) is dropped back to the comma before it.
    for _ in 0..8 {
        let whole = closed(text);
        if serde_json::from_str::<Value>(&whole).is_ok() {
            return Some(whole);
        }
        text = text[..text.rfind(',')?].trim_end();
    }
    None
}

/// `schema` as Codex's structured output needs it: every field required (optional ones may be null), and no others
/// allowed.
fn strict(schema: &str) -> Result<String, String> {
    /// Tightens one object, then its properties and items in turn.
    fn tighten(node: &mut Value) {
        let Some(object) = node.as_object_mut() else {
            return;
        };
        let required: Vec<String> = object
            .get("required")
            .and_then(Value::as_array)
            .map(|r| {
                r.iter()
                    .filter_map(|k| k.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let keys = match object.get_mut("properties") {
            Some(Value::Object(properties)) => {
                for (key, property) in properties.iter_mut() {
                    tighten(property);
                    if !required.contains(key) {
                        if let Some(kind) = property.get("type").cloned() {
                            property["type"] = Value::Array(vec![kind, Value::from("null")]);
                        }
                        // A field that may be null may not also be held to a list of values.
                        if let Some(property) = property.as_object_mut() {
                            property.remove("enum");
                        }
                    }
                }
                Some(
                    properties
                        .keys()
                        .map(|k| Value::from(k.as_str()))
                        .collect::<Vec<_>>(),
                )
            }
            _ => None,
        };
        if let Some(all) = keys {
            object.insert("required".into(), Value::Array(all));
            object.insert("additionalProperties".into(), Value::Bool(false));
        }
        if let Some(items) = object.get_mut("items") {
            tighten(items);
        }
    }
    let mut value: Value = serde_json::from_str(schema).map_err(|e| e.to_string())?;
    tighten(&mut value);
    Ok(value.to_string())
}

/// The user's own Codex home: `%CODEX_HOME%` (`moved`), else `.codex` in their folder.
pub fn user_home(moved: Option<PathBuf>, home: &Path) -> PathBuf {
    moved
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| home.join(".codex"))
}

/// The model the user's own Codex answers with, from its config.toml (`config`): `model = "…"` before the first
/// table (a profile's does not count), so Isle's answers with it too unless Settings pick another. None with a
/// provider of the user's own (Azure, Ollama…): OpenAI's service, which Isle's Codex uses, would not know it.
pub fn model_in(config: &str) -> Option<String> {
    let top = config
        .lines()
        .map(str::trim)
        .take_while(|line| !line.starts_with('['));
    let mut model = None;
    for line in top {
        if line.starts_with("model_provider") {
            return None;
        }
        if model.is_none()
            && let Some(value) = line
                .strip_prefix("model")
                .map(str::trim_start)
                .and_then(|rest| rest.strip_prefix('='))
        {
            model = Some(value.trim().trim_matches('"').to_owned());
        }
    }
    model.filter(|model| !model.is_empty())
}

/// Deletes the files of conversation `id` left in Isle's Codex home (`home`).
pub fn forget_files(home: &Path, id: &str) {
    /// Removes every file under `dir` whose path names `id`.
    fn walk(dir: &Path, id: &str) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            // Never through a link, which could lead out of Isle's own folder.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                walk(&path, id);
            } else if path.to_string_lossy().contains(id) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    if valid_id(id) {
        walk(&home.join("sessions"), id);
    }
}

/// Deletes the conversations' files in Isle's Codex home (`home`) last changed before `cutoff`, then the folders
/// left empty (isled's `prune`). Isle's conversations never outlive their day, and each is deleted as it ends
/// (`forget`): this takes what a crash left behind.
pub fn prune(home: &Path, cutoff: std::time::SystemTime) {
    /// Removes old files under `dir`, then the folders emptied.
    fn walk(dir: &Path, cutoff: std::time::SystemTime) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            // Never through a link, which could lead out of Isle's own folder.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                walk(&path, cutoff);
                let _ = std::fs::remove_dir(&path);
            } else if entry
                .metadata()
                .and_then(|meta| meta.modified())
                .is_ok_and(|modified| modified < cutoff)
            {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    walk(&home.join("sessions"), cutoff);
}

/// Whether `id` is a conversation's id as Codex makes them (letters, digits and dashes): nothing else is ever
/// looked for in file names or sent to it.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::super::events::tests::Heard;
    use super::*;

    /// A server that says `lines`, and what was written to it.
    fn server<'a>(
        lines: &[&str],
        written: &'a mut Vec<u8>,
        resume: Option<&str>,
    ) -> Server<Cursor<Vec<u8>>, &'a mut Vec<u8>> {
        let said = lines.join("\n").into_bytes();
        Server::new(
            Cursor::new(said),
            written,
            "",
            Path::new("C:/isle/assistant"),
            "You are Isle",
            resume,
        )
        .unwrap()
    }

    fn sent(written: &[u8]) -> Vec<Value> {
        String::from_utf8_lossy(written)
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn a_turn_is_asked_and_read_as_isled_does() {
        let mut written = Vec::new();
        let mut codex = server(
            &[
                r#"{"id":1,"result":{"userAgent":"codex"}}"#,
                r#"{"id":2,"result":{"thread":{"id":"t-1"}}}"#,
                r#"{"method":"turn/started","params":{}}"#,
                r#"{"id":3,"result":{"turn":{"id":"u-1"}}}"#,
                r#"{"method":"item/started","params":{"item":{"type":"webSearch","query":"cuaca"}}}"#,
                r#"{"method":"item/agentMessage/delta","params":{"delta":"{\"say\":\"Hal"}}"#,
                r#"{"id":"ask-9","method":"item/commandExecution/requestApproval","params":{}}"#,
                r#"{"method":"item/agentMessage/delta","params":{"delta":"o\",\"actions\":[]}"}}"#,
                r#"{"method":"item/completed","params":{"item":{"type":"agentMessage","text":"{\"say\":\"Halo\",\"listen\":null,\"actions\":[]}"}}}"#,
                r#"{"method":"turn/completed","params":{"turn":{"id":"u-1"}}}"#,
            ],
            &mut written,
            None,
        );
        codex.hello().unwrap();
        let heard = Heard::default();
        let answer = codex.turn("hai", &heard).unwrap();
        assert_eq!(answer.say, "Halo");
        assert!(!codex.interrupted());
        assert_eq!(codex.conversation.as_deref(), Some("t-1"));
        assert_eq!(heard.conversation.borrow().as_deref(), Some("t-1"));
        assert_eq!(
            *heard.steps.borrow(),
            ["Searching the web for \u{201c}cuaca\u{201d}\u{2026}"]
        );
        assert_eq!(*heard.drafts.borrow(), ["Hal", "Halo"]);
        drop(codex);
        let sent = sent(&written);
        let methods: Vec<&str> = sent
            .iter()
            .map(|m| m["method"].as_str().unwrap_or("(reply)"))
            .collect();
        assert_eq!(
            methods,
            [
                "initialize",
                "initialized",
                "thread/start",
                "turn/start",
                "(reply)"
            ]
        );
        assert_eq!(sent[2]["params"]["baseInstructions"], "You are Isle");
        assert_eq!(sent[2]["params"]["sandbox"], "read-only");
        assert_eq!(sent[2]["params"]["approvalPolicy"], "never");
        assert_eq!(sent[3]["params"]["input"][0]["text"], "hai");
        assert_eq!(sent[3]["params"]["threadId"], "t-1");
        assert_eq!(
            sent[3]["params"]["outputSchema"]["additionalProperties"],
            false
        );
        // What it asked of Isle was refused, under its own id.
        assert_eq!(sent[4]["id"], "ask-9");
        assert!(sent[4]["error"]["message"].is_string());
    }

    #[test]
    fn a_conversation_is_resumed_or_started_anew_once_gone() {
        let mut written = Vec::new();
        let mut codex = server(
            &[
                r#"{"id":1,"error":{"code":-32600,"message":"no rollout found for thread t-old"}}"#,
                r#"{"id":2,"result":{"thread":{"id":"t-new"}}}"#,
                r#"{"id":3,"result":{"turn":{"id":"u-1"}}}"#,
                r#"{"method":"turn/completed","params":{"turn":{"id":"u-1","error":{"message":"You've hit your usage limit"}}}}"#,
            ],
            &mut written,
            Some("t-old"),
        );
        let heard = Heard::default();
        assert_eq!(
            codex.turn("hai", &heard).unwrap_err(),
            "You've hit your usage limit"
        );
        assert_eq!(codex.conversation.as_deref(), Some("t-new"));
        drop(codex);
        let sent = sent(&written);
        assert_eq!(sent[0]["method"], "thread/resume");
        assert_eq!(sent[0]["params"]["threadId"], "t-old");
        assert_eq!(sent[1]["method"], "thread/start");
        // Stopped before it answered: said so, not waited for.
        let mut written = Vec::new();
        let mut codex = server(
            &[r#"{"id":1,"result":{"thread":{"id":"t"}}}"#],
            &mut written,
            None,
        );
        assert_eq!(codex.turn("hai", &heard).unwrap_err(), "codex stopped");
    }

    #[test]
    fn a_stuck_answer_is_kept_and_its_turn_stopped() {
        let blanks = " ".repeat(STUCK_BLANKS);
        let stuck = json!({"method": "item/agentMessage/delta",
            "params": {"delta": format!("{{\"say\":\"Aku kunci layarnya.\",\"actions\":[{{\"type\":\"lock\"{blanks}")}});
        let mut written = Vec::new();
        let mut codex = server(
            &[
                r#"{"id":1,"result":{"thread":{"id":"t"}}}"#,
                r#"{"id":2,"result":{"turn":{"id":"u"}}}"#,
                &stuck.to_string(),
            ],
            &mut written,
            None,
        );
        let heard = Heard::default();
        let answer = codex.turn("kunci layar", &heard).unwrap();
        assert_eq!(answer.say, "Aku kunci layarnya.");
        assert_eq!(answer.actions, vec![json!({"type": "lock"})]);
        assert!(codex.interrupted());
        assert!(codex.turn("lagi", &heard).is_err());
        drop(codex);
        let last = sent(&written).pop().unwrap();
        assert_eq!(last["method"], "turn/interrupt");
        assert_eq!(last["params"]["turnId"], "u");
    }

    #[test]
    fn makes_the_schema_strict() {
        let strict: Value = serde_json::from_str(&strict(SCHEMA).unwrap()).unwrap();
        assert_eq!(strict["additionalProperties"], false);
        assert_eq!(
            strict["properties"]["listen"]["type"],
            json!(["boolean", "null"])
        );
        let item = &strict["properties"]["actions"]["items"];
        assert_eq!(item["additionalProperties"], false);
        let fields = item["properties"].as_object().unwrap().len();
        assert!(fields > 15 && item["required"].as_array().unwrap().len() == fields);
        // The action type stays required and limited to the known ones.
        assert_eq!(item["properties"]["type"]["type"], "string");
        assert!(item["properties"]["type"]["enum"].is_array());
        assert_eq!(
            item["properties"]["terms"]["type"],
            json!(["array", "null"])
        );
    }

    #[test]
    fn a_refused_request_says_why() {
        let busy = json!({"jsonrpc": "2.0", "id": 3,
            "error": {"code": -32600, "message": "thread t1 is busy"}});
        assert_eq!(
            reply_to(&busy, 3).unwrap().unwrap_err(),
            "thread t1 is busy"
        );
        let started = json!({"id": 3, "result": {"turn": {"id": "u1"}}});
        assert_eq!(reply_to(&started, 3).unwrap().unwrap()["turn"]["id"], "u1");
        // Another request's reply, an event, or Codex asking something of its own under the same number.
        assert!(reply_to(&busy, 2).is_none());
        assert!(reply_to(&json!({"method": "turn/started", "params": {}}), 3).is_none());
        let asks = json!({"id": 3, "method": "item/commandExecution/requestApproval"});
        assert!(reply_to(&asks, 3).is_none());
    }

    #[test]
    fn reads_codexs_answer() {
        let text = r#"{"say":"Membuka YouTube.","listen":false,"actions":[{"type":"open_url","url":"https://www.youtube.com","app":null,"minutes":null}]}"#;
        let answer = parse_answer(text).unwrap();
        assert_eq!(answer.say, "Membuka YouTube.");
        assert_eq!(
            answer.actions[0],
            json!({"type": "open_url", "url": "https://www.youtube.com"})
        );
        assert_eq!(
            parse_answer("Sure, it is 3 pm.").unwrap().say,
            "Sure, it is 3 pm."
        );
        assert!(parse_answer("  ").is_err());
        assert_eq!(step(&json!({"type": "agentMessage"})), None);
    }

    #[test]
    fn keeps_what_a_stuck_answer_wrote() {
        // Its first action cut off after its type, then only blank space (as seen with "kunci layar").
        let written = format!(
            "{}{}",
            r#"{"say":"Aku kunci layarnya.","listen":false,"done":true,"actions":[{"type":"lock""#,
            " \n\t".repeat(80)
        );
        assert!(stuck(&written));
        assert!(!stuck(r#"{"say":"ok",   "actions":[]}"#));
        let answer = parse_answer(&salvage(&written).unwrap()).unwrap();
        assert_eq!(answer.say, "Aku kunci layarnya.");
        assert_eq!(answer.actions, vec![json!({"type": "lock"})]);
        // A key without its value goes; a string cut off is closed; quotes and brackets inside it count not.
        let answer = parse_answer(
            &salvage(r#"{"say":"Done [\"a\" {b}","actions":[{"type":"lock","url""#).unwrap(),
        )
        .unwrap();
        assert_eq!(answer.say, r#"Done ["a" {b}"#);
        assert_eq!(answer.actions, vec![json!({"type": "lock"})]);
        assert_eq!(closed(r#"{"say":"Half a sen"#), r#"{"say":"Half a sen"}"#);
        assert!(salvage("   ").is_none());
    }

    #[test]
    fn forgets_only_the_conversation_named() {
        let home = std::env::temp_dir().join(format!("isle-codex-forget-{}", std::process::id()));
        let day = home.join("sessions/2026/11/29");
        std::fs::create_dir_all(&day).unwrap();
        let gone = day.join("rollout-2026-11-29T10-00-00-0199aaaa-bbbb.jsonl");
        let kept = day.join("rollout-2026-11-29T11-00-00-0199cccc-dddd.jsonl");
        std::fs::write(&gone, "{}").unwrap();
        std::fs::write(&kept, "{}").unwrap();
        // Nothing that is not an id is looked for (it would name every file).
        forget_files(&home, "");
        forget_files(&home, "..");
        assert!(gone.exists() && kept.exists());
        forget_files(&home, "0199aaaa-bbbb");
        assert!(!gone.exists() && kept.exists());
        // What a crash left from days before goes, with the folders it empties; today's stays.
        let old = home.join("sessions/2026/11/26");
        std::fs::create_dir_all(&old).unwrap();
        let left = old.join("rollout-2026-11-26T10-00-00-0199eeee-ffff.jsonl");
        std::fs::write(&left, "{}").unwrap();
        let three_days = std::time::Duration::from_secs(3 * 86_400);
        std::fs::File::options()
            .write(true)
            .open(&left)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - three_days)
            .unwrap();
        prune(&home, std::time::SystemTime::now() - three_days / 3 * 2);
        assert!(!old.exists() && kept.exists());
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(
            user_home(None, Path::new("C:/Users/a")),
            Path::new("C:/Users/a/.codex")
        );
        assert_eq!(
            user_home(Some(PathBuf::from("D:/codex")), Path::new("C:/Users/a")),
            Path::new("D:/codex")
        );
        assert!(CONFIG.contains("shell_tool = false") && ARGUMENTS[0] == "app-server");
    }

    #[test]
    fn takes_only_the_users_top_level_model() {
        assert_eq!(
            model_in("model = \"gpt-5.5\"\n[profiles.fast]\nmodel = \"mini\"\n").as_deref(),
            Some("gpt-5.5")
        );
        assert_eq!(model_in("[profiles.fast]\nmodel = \"mini\"\n"), None);
        // `model_reasoning_effort` is not the model.
        assert_eq!(
            model_in("model_reasoning_effort = \"high\"\nmodel = \"o4\"\n").as_deref(),
            Some("o4")
        );
        // A provider of their own, wherever it is said before the first table.
        assert_eq!(
            model_in("model = \"llama3\"\nmodel_provider = \"ollama\"\n"),
            None
        );
        assert_eq!(model_in("model = \"\"\n"), None);
    }

    #[test]
    fn an_answer_streamed_a_letter_at_a_time_costs_no_more_than_its_length() {
        // Keeps only the last draft: every one kept would be the test's own cost.
        #[derive(Default)]
        struct Last(std::cell::RefCell<String>);
        impl Hears for Last {
            fn activity(&self, _: String) {}
            fn draft(&self, say: &str) {
                say.clone_into(&mut self.0.borrow_mut());
            }
            fn conversation(&self, _: &str) {}
        }
        // Each piece reading the whole answer again, 40,000 letters took 48 s in a test build.
        let letters = 60_000;
        let delta = |text: &str| {
            json!({"method": "item/agentMessage/delta", "params": {"delta": text}}).to_string()
        };
        let mut lines = vec![
            r#"{"id":1,"result":{"thread":{"id":"t"}}}"#.to_owned(),
            r#"{"id":2,"result":{"turn":{"id":"u"}}}"#.to_owned(),
            delta("{\"say\":\""),
        ];
        lines.extend((0..letters).map(|i| delta(if i % 5 == 4 { " " } else { "a" })));
        lines.push(delta("\",\"actions\":[]}"));
        lines.push(
            json!({"method": "item/completed", "params": {"item": {"type": "agentMessage",
                "text": format!("{{\"say\":\"{}\",\"actions\":[]}}", "aaaa ".repeat(letters / 5))}}})
            .to_string(),
        );
        lines.push(r#"{"method":"turn/completed","params":{"turn":{"id":"u"}}}"#.to_owned());
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let mut written = Vec::new();
        let mut codex = server(&lines, &mut written, None);
        let heard = Last::default();
        let started = std::time::Instant::now();
        let answer = codex.turn("hai", &heard).unwrap();
        let took = started.elapsed();
        assert_eq!(answer.say.len(), letters);
        // The island shows a draft cut to MAX_REPLY: what it shows of the last one is what it shows of the answer.
        assert!(crate::voice::clip(&heard.0.borrow()) == crate::voice::clip(&answer.say));
        assert!(took < std::time::Duration::from_secs(3), "took {took:?}");
    }
}
