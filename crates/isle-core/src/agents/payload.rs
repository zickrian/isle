// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::{Map, Value};

use super::ask::asks_itself;
use super::{Event, Request, shown, shows_whole, signal};

/// All the hook may take to pass on an event, connecting included.
pub const TIMEOUT: Duration = Duration::from_secs(1);
/// A permission waits this long for the island at most (the AIs give the hook ten minutes).
pub const ANSWER: Duration = Duration::from_secs(9 * 60 + 40);
/// The longest command or path the island asks about (it shows it whole, over a few lines).
pub const MAX_SHOWN: usize = 160;
/// More than this of the AI's payload is not read: what a tool gave back is in it, an image or a long file.
pub const MAX_PAYLOAD: u64 = 32 * 1024 * 1024;
/// What a tool gave back, which nothing here looks at: passed over as it is read.
const RESULT: &str = "tool_response";
/// How often a waiting permission looks whether it was answered in the AI's own terminal instead.
pub const ANSWERED_EVERY: Duration = Duration::from_secs(1);
/// How long the tool's call may take to show in the transcript before that is no longer looked for.
pub const FIND_CALL_FOR: u32 = 6;
/// The end of the transcript searched for the tool's call, and the most read of it at a time.
const TRANSCRIPT_TAIL: u64 = 1024 * 1024;

/// The AI's JSON: Codex's old `notify` passes it as the last of `rest` (what follows the AI's name); hooks pass
/// theirs on stdin, read by `stdin` only then.
pub fn payload_of(
    ai: Option<&str>,
    rest: &[String],
    stdin: impl FnOnce() -> Vec<u8>,
) -> Option<Value> {
    match rest.last() {
        Some(json) if ai == Some("codex") => serde_json::from_str(json).ok(),
        _ => parse(&stdin()),
    }
}

/// `bytes` as JSON, without its `RESULT`.
fn parse(bytes: &[u8]) -> Option<Value> {
    struct Fields;
    impl<'de> Visitor<'de> for Fields {
        type Value = Map<String, Value>;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an object")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut from: A) -> Result<Self::Value, A::Error> {
            let mut fields = Map::new();
            while let Some(name) = from.next_key::<String>()? {
                if name == RESULT {
                    from.next_value::<IgnoredAny>()?;
                } else {
                    fields.insert(name, from.next_value()?);
                }
            }
            Ok(fields)
        }
    }
    // OpenCode's plugin sends several steps at once, with no results in them.
    if bytes.trim_ascii_start().starts_with(b"[") {
        return serde_json::from_slice(bytes).ok();
    }
    let mut from = serde_json::Deserializer::from_slice(bytes);
    let fields = from.deserialize_map(Fields).ok()?;
    from.end().ok()?;
    Some(Value::Object(fields))
}

/// Up to MAX_PAYLOAD bytes of `input`.
pub fn read_payload(input: impl Read) -> Vec<u8> {
    let mut bytes = Vec::new();
    let _ = input.take(MAX_PAYLOAD).read_to_end(&mut bytes);
    bytes
}

/// Whether the payload asks a permission (rather than telling of something).
pub fn asks(payload: &Value) -> bool {
    let event = &payload["hook_event_name"];
    event == "PermissionRequest" || event == super::form::ASKS
}

/// What the island shows of a permission: the tool, and what it would run or touch; `pids` the hook's
/// parent processes.
pub fn request(ai: &str, payload: &Value, pids: impl FnOnce() -> Vec<u32>) -> Option<Request> {
    let text = |key: &str| payload[key].as_str().unwrap_or_default();
    // A question or a plan is no permission (see ask.rs), nor is what a connector asks.
    let asked = text("hook_event_name") == super::form::ASKS;
    if asked || !super::PROVIDERS.contains(&ai) || asks_itself(text("tool_name")) {
        return None;
    }
    let input = &payload["tool_input"];
    let line = shown::line(text("tool_name"), input)?;
    // OpenCode's plugin tells what these three are about; of the others its terminal shows more.
    if ai == "opencode"
        && (line.is_empty() || !matches!(text("tool_name"), "Bash" | "Edit" | "WebFetch"))
    {
        return None;
    }
    // Only what the island can show whole: more lines, hidden characters or more than fits, and the AI
    // asks in its terminal, where all of it shows.
    if !shows_whole(&line, MAX_SHOWN) {
        return None;
    }
    let cwd = if text("cwd").is_empty() {
        std::env::current_dir()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        text("cwd").to_owned()
    };
    // Codex keeps no rule from its hook's answer: Always would only allow it this once.
    let rule = matches!(ai, "claude" | "grok").then(|| rule_suggestions(payload));
    let rule = rule
        .and_then(|rules| shown::rule(&rules))
        .unwrap_or_default();
    Some(Request {
        provider: ai.into(),
        cwd,
        pids: pids(),
        session: text("session_id").into(),
        tool: text("tool_name").into(),
        helper: text("agent_id").into(),
        call: signal::call(text("tool_name"), input),
        input: line,
        always: !rule.is_empty(),
        rule,
        ..Request::default()
    })
}

/// A tool's input with no command, path or link (an MCP tool's), as `key: value` pairs, all of them, so the
/// island shows what is asked without the JSON around it.
pub fn readable(input: &Value) -> String {
    match input {
        Value::Null => String::new(),
        Value::Object(fields) => fields
            .iter()
            .map(|(key, value)| match value {
                Value::String(text) => format!("{key}: {text}"),
                other => format!("{key}: {other}"),
            })
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    }
}

/// The rules Claude suggests keeping for next time (this command, this folder); never a change of its
/// permission mode.
pub fn rule_suggestions(payload: &Value) -> Vec<Value> {
    payload["permission_suggestions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|rule| matches!(rule["type"].as_str(), Some("addRules" | "addDirectories")))
        .cloned()
        .collect()
}

/// The folders Always would let the agent work in from then on.
pub fn folders(payload: &Value) -> impl Iterator<Item = &str> {
    let rules = payload["permission_suggestions"].as_array().into_iter();
    let folders = rules
        .flatten()
        .filter_map(|rule| rule["directories"].as_array());
    folders.flatten().filter_map(Value::as_str)
}

/// The user's answer as the AI's hook output, or none (no answer: the AI asks itself). "always" keeps
/// the rule Claude itself suggested, where it suggested it.
pub fn decision(ai: &str, answer: &str, payload: &Value) -> Option<String> {
    let decision = match answer {
        "allow" => serde_json::json!({"behavior": "allow"}),
        "always" if matches!(ai, "claude" | "grok") => {
            serde_json::json!({"behavior": "allow", "updatedPermissions": rule_suggestions(payload)})
        }
        "always" => serde_json::json!({"behavior": "allow"}),
        "deny" => {
            serde_json::json!({"behavior": "deny", "message": "The user denied this from Isle."})
        }
        _ => return None,
    };
    Some(serde_json::json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}}).to_string())
}

/// What the hook of `ai` tells the island of `payload`, if anything.
pub fn event_of(ai: Option<&str>, payload: &Value, pids: impl Fn() -> Vec<u32>) -> Option<Event> {
    match ai {
        Some("claude" | "grok" | "opencode") => from_named(ai.unwrap_or("claude"), payload, &pids),
        Some("codex") => from_codex(payload, &pids).or_else(|| from_codex_hook(payload, &pids)),
        _ => None,
    }
}

/// Codex's `Stop` hook, its turn is done; and its question, which waits in its terminal.
pub fn from_codex_hook(payload: &Value, pids: impl FnOnce() -> Vec<u32>) -> Option<Event> {
    let text = |key: &str| payload[key].as_str().unwrap_or_default();
    let (kind, message) = match text("hook_event_name") {
        "Stop" => ("done", said(text("last_assistant_message"))),
        "PreToolUse" => ("waiting", signal::asked_by_codex(payload)?),
        _ => return None,
    };
    let session = [text("session_id"), text("turn_id")]
        .into_iter()
        .find(|id| !id.is_empty())
        .unwrap_or_default();
    event("codex", kind, text("cwd"), &message, session, pids)
}

/// Claude Code's `Notification` (needs a permission, or waits for the user) and `Stop` (done), named
/// `provider` ("claude", or "grok" when Grok ran the hook).
pub fn from_named(
    provider: &str,
    payload: &Value,
    pids: impl FnOnce() -> Vec<u32>,
) -> Option<Event> {
    let text = |key: &str| payload[key].as_str().unwrap_or_default();
    let (kind, message) = match text("hook_event_name") {
        "Notification" => {
            // A permission too: the island skips it when it asked for that session already (see the
            // island's side), and shows it when it could not (a long command, too many waiting).
            let kind = notification_kind(text("notification_type"), text("message"))?;
            (kind, text("message").to_owned())
        }
        "Stop" => ("done", said(text("last_assistant_message"))),
        _ => return None,
    };
    event(
        provider,
        kind,
        text("cwd"),
        &message,
        text("session_id"),
        pids,
    )
}

/// Which of the island's events (`KINDS`) a Claude Code notification is; `None` for one it ignores, as any type it does
/// not know: most tell of what is over.
pub fn notification_kind(kind: &str, message: &str) -> Option<&'static str> {
    match kind {
        "permission_prompt" => Some("permission"),
        "idle_prompt" | "agent_needs_input" => Some("waiting"),
        "elicitation_dialog" | "elicitation_url_dialog" => Some("asks"),
        "quota_auto_resume_fired" => Some("resumed"),
        "quota_auto_resume_stale" | "quota_auto_resume_disabled" => Some("paused"),
        // Older Claude Codes send only the message.
        "" if message.to_lowercase().contains("permission") => Some("permission"),
        "" => Some("waiting"),
        _ => None,
    }
}

/// Codex's `agent-turn-complete`.
pub fn from_codex(payload: &Value, pids: impl FnOnce() -> Vec<u32>) -> Option<Event> {
    let text = |key: &str| payload[key].as_str().unwrap_or_default();
    if text("type") != "agent-turn-complete" {
        return None;
    }
    let session = [text("thread-id"), text("turn-id")]
        .into_iter()
        .find(|id| !id.is_empty())
        .unwrap_or_default();
    let message = said(text("last-assistant-message"));
    event("codex", "done", text("cwd"), &message, session, pids)
}

/// What was said: the `say` of an answer written as the schema's JSON, else its first line.
pub fn said(text: &str) -> String {
    let trimmed = text.trim();
    if let Some(say) = spoken(trimmed) {
        return first_line(&say).to_owned();
    }
    first_line(trimmed).to_owned()
}

/// What was said, to be read in a few lines: its words without code blocks, tables, headings and rules, unless that is all
/// there is.
pub fn prose(text: &str) -> String {
    let trimmed = text.trim();
    let whole = spoken(trimmed).unwrap_or_else(|| trimmed.to_owned());
    let mut code = false;
    let mut words = Vec::new();
    for line in whole.lines().map(str::trim) {
        if line.starts_with("```") || line.starts_with("~~~") {
            code = !code;
            continue;
        }
        let rule = line.len() >= 3 && line.chars().all(|c| matches!(c, '-' | '*' | '_' | ' '));
        if code || line.is_empty() || line.starts_with(['#', '|']) || rule {
            continue;
        }
        let item = line.strip_prefix("- ").or_else(|| line.strip_prefix("* "));
        words.push(item.map_or(line.to_owned(), |item| format!("• {item}")));
    }
    if words.is_empty() {
        return whole;
    }
    words.join(" ")
}

/// The `say` of `{"say":"…"}`, also inside a ```json fence.
pub fn spoken(text: &str) -> Option<String> {
    let fenced = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .and_then(|rest| rest.trim_end().strip_suffix("```"))
        .map(str::trim);
    let value: Value = serde_json::from_str(fenced.unwrap_or(text)).ok()?;
    let say = value.get("say")?.as_str()?.trim();
    (!say.is_empty()).then(|| say.to_owned())
}

/// The CLI a hook names, unless Claude's hook was started by Grok (`parents` are process names, nearest first).
pub fn ai_of(named: Option<&str>, parents: &[String]) -> Option<&'static str> {
    match named {
        Some("claude") if parents.iter().any(|name| is_grok(name)) => Some("grok"),
        Some("claude") => Some("claude"),
        Some("codex") => Some("codex"),
        Some("grok") => Some("grok"),
        // Its plugin says what Claude Code's hooks would.
        Some("opencode") => Some("opencode"),
        _ => None,
    }
}

/// `grok`, or a versioned `grok-…` binary, by path or bare name; on Windows its ".exe" aside, in any case.
fn is_grok(name: &str) -> bool {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let windows = name
        .len()
        .checked_sub(4)
        .filter(|&at| name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(".exe"))
        .map(|at| name[..at].to_ascii_lowercase());
    let name = windows.as_deref().unwrap_or(name);
    name == "grok" || name.starts_with("grok-")
}

/// The first line with text on it, trimmed.
pub fn first_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}

/// The folder the AI works in: the payload's, else the hook's own (the AI starts it there).
pub fn event(
    provider: &str,
    kind: &str,
    cwd: &str,
    message: &str,
    session: &str,
    pids: impl FnOnce() -> Vec<u32>,
) -> Option<Event> {
    let cwd = if cwd.is_empty() {
        std::env::current_dir()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        cwd.to_owned()
    };
    let project = Path::new(&cwd)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Event {
        provider: provider.into(),
        kind: kind.into(),
        project,
        cwd,
        message: message.into(),
        session: session.into(),
        account: String::new(),
        pids: pids(),
    }
    .checked()
    .ok()
}

/// Whether the AI can be watched for an answer given in its own terminal: Claude Code (and Grok, running its
/// hooks) write the call's result to their transcript. Codex waits for the hook instead.
pub fn watches_transcript(ai: Option<&str>) -> bool {
    matches!(ai, Some("claude" | "grok"))
}

/// Looks, once a second, whether a permission was answered in Claude Code's own terminal: the transcript has the call's
/// result. Found for FIND_CALL_FOR tries at most; never answered without a transcript or the call in it.
pub struct Transcript {
    path: Option<PathBuf>,
    tool: Value,
    input: Value,
    tries: u32,
    found: Option<(String, u64)>,
}

impl Transcript {
    pub fn new(payload: &Value) -> Self {
        Self {
            path: payload["transcript_path"].as_str().map(PathBuf::from),
            tool: payload["tool_name"].clone(),
            input: payload["tool_input"].clone(),
            tries: 0,
            found: None,
        }
    }

    /// One look (a second after the last): whether the call's result is there now.
    pub fn answered(&mut self) -> bool {
        let Some(path) = self.path.as_deref() else {
            return false;
        };
        match &mut self.found {
            Some((id, read)) => read_on(path, read).is_some_and(|text| has_result(&text, id)),
            None if self.tries < FIND_CALL_FOR => {
                self.tries += 1;
                self.found = pending_call(path, &self.tool, &self.input);
                false
            }
            None => false,
        }
    }
}

/// As `find_call`, but only a call still waiting: an earlier, same call that has its result already means
/// this one is not written yet.
pub fn pending_call(path: &Path, tool: &Value, input: &Value) -> Option<(String, u64)> {
    let (id, read) = find_call(path, tool, input)?;
    let mut probe = read;
    let answered = read_on(path, &mut probe).is_some_and(|text| has_result(&text, &id));
    (!answered).then_some((id, read))
}

/// The id of the newest call of `tool` with `input` in the transcript at `path`, and where the lines
/// after it start.
pub fn find_call(path: &Path, tool: &Value, input: &Value) -> Option<(String, u64)> {
    let mut file = std::fs::File::open(path).ok()?;
    let start = file.metadata().ok()?.len().saturating_sub(TRANSCRIPT_TAIL);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(TRANSCRIPT_TAIL).read_to_end(&mut bytes).ok()?;
    // Whole lines only, newest first, each with where the next one starts.
    let mut line_end = bytes.iter().rposition(|&b| b == b'\n')? + 1;
    for line in bytes[..line_end].rsplit(|&b| b == b'\n').skip(1) {
        let next = start + line_end as u64;
        line_end = line_end.saturating_sub(line.len() + 1);
        let Ok(line) = std::str::from_utf8(line) else {
            continue;
        };
        if !line.contains("tool_use") {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let calls = entry["message"]["content"].as_array().into_iter().flatten();
        for call in calls.filter(|call| call["type"] == "tool_use" && &call["name"] == tool) {
            // The input as given, or at least its command: the AI may add a field of its own.
            let same = &call["input"] == input
                || (!input["command"].is_null() && call["input"]["command"] == input["command"]);
            if same && let Some(id) = call["id"].as_str() {
                return Some((id.to_owned(), next));
            }
        }
    }
    None
}

/// What was written to `path` since `read` (whole lines only), moving `read` on.
pub fn read_on(path: &Path, read: &mut u64) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len <= *read {
        return None;
    }
    file.seek(SeekFrom::Start(*read)).ok()?;
    let mut bytes = Vec::new();
    file.take(TRANSCRIPT_TAIL).read_to_end(&mut bytes).ok()?;
    let whole = bytes.iter().rposition(|&b| b == b'\n')? + 1;
    bytes.truncate(whole);
    *read += whole as u64;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether `lines` hold the result of the call `id`: run, or refused in the terminal.
pub fn has_result(lines: &str, id: &str) -> bool {
    lines
        .lines()
        .any(|line| line.contains(id) && line.contains("tool_result"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_question_or_a_plan_is_no_permission() {
        for tool in ["AskUserQuestion", "ExitPlanMode"] {
            let payload = json!({"hook_event_name": "PermissionRequest", "tool_name": tool, "cwd": "/a", "tool_input": {"path": "a"}});
            assert!(request("claude", &payload, parents).is_none());
        }
    }

    /// The hook's parents, as a test hands them.
    fn parents() -> Vec<u32> {
        vec![4242, 77]
    }

    fn from_claude(payload: &Value) -> Option<Event> {
        from_named("claude", payload, parents)
    }

    /// A fresh, empty directory for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("isle-core-agents-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn shows_a_tools_input_readably() {
        let input = json!({"owner": "zickrian", "repo": "isle", "draft": false});
        assert_eq!(
            readable(&input),
            "owner: zickrian, repo: isle, draft: false"
        );
        assert_eq!(readable(&Value::Null), "");
    }

    #[test]
    fn reads_the_payload_where_each_ai_puts_it() {
        let stdin = || br#"{"hook_event_name": "Stop"}"#.to_vec();
        let none: [String; 0] = [];
        assert_eq!(
            payload_of(Some("claude"), &none, stdin).unwrap()["hook_event_name"],
            "Stop"
        );
        let notify = [r#"{"type": "agent-turn-complete"}"#.to_owned()];
        let unread = || -> Vec<u8> { panic!("stdin is not read for Codex's notify") };
        assert_eq!(
            payload_of(Some("codex"), &notify, unread).unwrap()["type"],
            "agent-turn-complete"
        );
        assert!(payload_of(Some("claude"), &none, || b"not json".to_vec()).is_none());
        assert_eq!(read_payload(&b"abc"[..]), b"abc");
    }

    #[test]
    fn sees_an_answer_given_in_the_terminal() {
        let dir = scratch("transcript");
        let path = dir.join("transcript.jsonl");
        let input = json!({"command": "npm test", "description": "Run the tests"});
        let call = json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": "toolu_older", "name": "Bash", "input": {"command": "ls"}},
            {"type": "tool_use", "id": "toolu_1", "name": "Bash", "input": input}]}});
        std::fs::write(
            &path,
            format!("{{\"type\":\"user\",\"note\":\"é\"}}\n{call}\n{{\"partial"),
        )
        .unwrap();
        let (id, mut read) = find_call(&path, &json!("Bash"), &input).unwrap();
        assert_eq!(id, "toolu_1");
        // Another call's result is not this one's; this one's is.
        let other = json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "toolu_older"}]}});
        let mine = json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "toolu_1"}]}});
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        std::io::Write::write_all(&mut file, format!("\"}}\n{other}\n").as_bytes()).unwrap();
        assert!(!has_result(&read_on(&path, &mut read).unwrap(), &id));
        std::io::Write::write_all(&mut file, format!("{mine}\n").as_bytes()).unwrap();
        assert!(has_result(&read_on(&path, &mut read).unwrap(), &id));
        assert!(read_on(&path, &mut read).is_none());
        assert!(find_call(&path, &json!("Bash"), &json!({"command": "rm -rf /"})).is_none());
        // The same command again: until its own call is written, the old one (answered) is not taken.
        assert!(pending_call(&path, &json!("Bash"), &input).is_none());
        let again = json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": "toolu_2", "name": "Bash", "input": input}]}});
        std::io::Write::write_all(&mut file, format!("{again}\n").as_bytes()).unwrap();
        assert_eq!(
            pending_call(&path, &json!("Bash"), &input).unwrap().0,
            "toolu_2"
        );
        // Looked for as the hook waits: found on the first look, its result on a later one.
        let payload = json!({"transcript_path": path, "tool_name": "Bash", "tool_input": input});
        let mut transcript = Transcript::new(&payload);
        assert!(!transcript.answered());
        assert!(!transcript.answered());
        let result = json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "toolu_2"}]}});
        std::io::Write::write_all(&mut file, format!("{result}\n").as_bytes()).unwrap();
        assert!(transcript.answered());
        assert!(!Transcript::new(&json!({})).answered());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn claude_permission_and_waiting() {
        let permission = from_claude(&json!({
            "session_id": "8a7c",
            "transcript_path": "/home/a/.claude/projects/x.jsonl",
            "cwd": "/home/a/code/isle",
            "hook_event_name": "Notification",
            "message": "Claude needs your permission to use Bash"
        }));
        // Sent on: the island shows it only if it could not ask through PermissionRequest.
        assert_eq!(permission.unwrap().kind, "permission");
        let waiting = from_claude(&json!({
            "cwd": "/home/a/code/isle",
            "hook_event_name": "Notification",
            "message": "Claude is waiting for your input"
        }))
        .unwrap();
        assert_eq!(waiting.kind, "waiting");
        let typed = from_claude(&json!({
            "cwd": "/w",
            "hook_event_name": "Notification",
            "notification_type": "permission_prompt",
            "message": "Claude needs your approval"
        }));
        assert_eq!(typed.unwrap().kind, "permission");
        assert!(
            from_claude(
                &json!({"hook_event_name": "Notification", "notification_type": "auth_success"})
            )
            .is_none()
        );
    }

    #[test]
    fn each_type_of_notification_is_told_as_what_it_is() {
        let kind = |kind| notification_kind(kind, "It needs permission");
        assert_eq!(kind("agent_needs_input"), Some("waiting"));
        assert_eq!(kind("elicitation_url_dialog"), Some("asks"));
        assert_eq!(kind("quota_auto_resume_fired"), Some("resumed"));
        assert_eq!(kind("quota_auto_resume_stale"), Some("paused"));
        // Over, or not for the island, or not known: never "waiting for you".
        for over in [
            "auth_success",
            "agent_completed",
            "elicitation_complete",
            "elicitation_response",
            "plugin_notification",
            "something_new",
        ] {
            assert_eq!(kind(over), None, "{over}");
        }
    }

    #[test]
    fn claude_stopping_is_done() {
        let done = from_claude(&json!({
            "session_id": "8a7c",
            "cwd": "/home/a/code/isle",
            "hook_event_name": "Stop",
            "stop_hook_active": false
        }))
        .unwrap();
        assert_eq!((done.kind.as_str(), done.message.as_str()), ("done", ""));
        let summed_up = from_claude(&json!({
            "cwd": "/home/a/code/isle",
            "hook_event_name": "Stop",
            "last_assistant_message": "\nFixed the build.\n\nDetails follow…"
        }))
        .unwrap();
        assert_eq!(summed_up.message, "Fixed the build.");
        // The voice assistant's answer is the schema's JSON; the island shows what it said.
        let spoken = from_named(
            "grok",
            &json!({
                "cwd": "/home/a/.local/share/isle/assistant",
                "hook_event_name": "Stop",
                "last_assistant_message": "{\"say\":\"Something.\"}"
            }),
            parents,
        )
        .unwrap();
        assert_eq!(
            (spoken.provider.as_str(), spoken.message.as_str()),
            ("grok", "Something.")
        );
        #[cfg(unix)]
        assert_eq!(spoken.project, "assistant");
        let parents = ["sh".to_owned(), "grok".to_owned()];
        assert_eq!(ai_of(Some("claude"), &parents), Some("grok"));
        assert_eq!(
            ai_of(Some("claude"), &["claude".to_owned()]),
            Some("claude")
        );
        assert_eq!(ai_of(Some("codex"), &parents), Some("codex"));
        // On Windows, by its program's name.
        assert_eq!(
            ai_of(Some("claude"), &[r"C:\Tools\GROK.EXE".to_owned()]),
            Some("grok")
        );
        assert_eq!(
            ai_of(Some("claude"), &["grok-1.2.exe".to_owned()]),
            Some("grok")
        );
        assert_eq!(
            ai_of(Some("claude"), &["grokky.exe".to_owned()]),
            Some("claude")
        );
        assert!(from_claude(&json!({"hook_event_name": "PreToolUse"})).is_none());
        assert!(from_claude(&json!([1, 2])).is_none());
        assert!(
            event_of(
                Some("agy"),
                &json!({"hook_event_name": "Stop"}),
                parents_none
            )
            .is_none()
        );
    }

    fn parents_none() -> Vec<u32> {
        Vec::new()
    }

    #[test]
    fn a_permission_is_asked_and_answered_as_each_ai_wants() {
        let claude = json!({
            "hook_event_name": "PermissionRequest", "session_id": "s1", "cwd": "/home/a/korus",
            "tool_name": "Bash", "tool_input": {"command": "git push origin main", "description": "Push"},
            "permission_suggestions": [{"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "git push:*"}],
                "behavior": "allow", "destination": "localSettings"}]
        });
        assert!(asks(&claude));
        // What the island could not show whole asks in the terminal.
        let mut hidden = claude.clone();
        hidden["tool_input"]["command"] = json!("echo ok\nrm -rf ~");
        assert!(request("claude", &hidden, parents).is_none());
        hidden["tool_input"]["command"] = json!("x".repeat(MAX_SHOWN + 1));
        assert!(request("claude", &hidden, parents).is_none());
        let asked = request("claude", &claude, parents).unwrap();
        assert_eq!(
            (asked.tool.as_str(), asked.input.as_str(), asked.always),
            ("Bash", "git push origin main", true)
        );
        assert_eq!(asked.pids, parents());
        let allow: Value =
            serde_json::from_str(&decision("claude", "allow", &claude).unwrap()).unwrap();
        assert_eq!(
            allow["hookSpecificOutput"]["hookEventName"],
            "PermissionRequest"
        );
        assert_eq!(
            allow["hookSpecificOutput"]["decision"],
            json!({"behavior": "allow"})
        );
        let always: Value =
            serde_json::from_str(&decision("claude", "always", &claude).unwrap()).unwrap();
        assert_eq!(
            always["hookSpecificOutput"]["decision"]["updatedPermissions"],
            claude["permission_suggestions"]
        );
        // A suggested change of mode is never kept by Always, nor offers it alone.
        let mut moded = claude.clone();
        moded["permission_suggestions"]
            .as_array_mut()
            .unwrap()
            .push(
                json!({"type": "setMode", "mode": "bypassPermissions", "destination": "session"}),
            );
        let always: Value =
            serde_json::from_str(&decision("claude", "always", &moded).unwrap()).unwrap();
        assert_eq!(
            always["hookSpecificOutput"]["decision"]["updatedPermissions"],
            claude["permission_suggestions"]
        );
        moded["permission_suggestions"] = json!([{"type": "setMode", "mode": "acceptEdits"}]);
        assert!(!request("claude", &moded, parents).unwrap().always);
        let deny: Value =
            serde_json::from_str(&decision("codex", "deny", &claude).unwrap()).unwrap();
        assert_eq!(deny["hookSpecificOutput"]["decision"]["behavior"], "deny");
        // No answer: nothing printed, the AI asks in its terminal.
        assert!(decision("claude", "", &claude).is_none());
        let edit = json!({"hook_event_name": "PermissionRequest", "tool_name": "apply_patch",
            "tool_input": {"command": "*** Begin Patch"}, "cwd": "/w"});
        let asked = request("codex", &edit, parents).unwrap();
        assert!(!asked.always && asked.input == "*** Begin Patch");
        assert!(request("agy", &edit, parents).is_none());
        // Always only where the AI keeps the rule: Codex with suggestions, Grok running Claude's hooks.
        assert!(!request("codex", &claude, parents).unwrap().always);
        assert!(request("grok", &claude, parents).unwrap().always);
        // The command stays as it runs, its spaces too.
        let mut spaced = claude.clone();
        spaced["tool_input"]["command"] = json!("grep \"a  b\" f");
        assert_eq!(
            request("claude", &spaced, parents).unwrap().input,
            "grep \"a  b\" f"
        );
    }

    #[test]
    fn what_a_tool_gave_back_is_passed_over() {
        let sent = json!({"hook_event_name": "PostToolUse", "tool_name": "Read",
            "tool_response": {"file": "a".repeat(3 * 1024 * 1024)}, "tool_use_id": "t1"});
        let read = |bytes: Vec<u8>| payload_of(Some("claude"), &[], || read_payload(&bytes[..]));
        let payload = read(sent.to_string().into_bytes()).unwrap();
        assert_eq!(payload["tool_use_id"], "t1");
        assert!(payload["tool_response"].is_null());
        assert_eq!(read(b" [{\"a\": 1}]".to_vec()), Some(json!([{"a": 1}])));
        for wrong in ["", "{", "{} x", "3"] {
            assert_eq!(read(wrong.into()), None, "{wrong}");
        }
    }

    #[test]
    fn a_permission_shows_all_of_it_or_nothing() {
        let asked = |ai: &str, tool: &str, input: Value, rules: Value| {
            let payload = json!({"hook_event_name": "PermissionRequest", "cwd": "/w", "tool_name": tool,
                "tool_input": input, "permission_suggestions": rules});
            request(ai, &payload, parents)
        };
        let mcp = json!({"path": "README.md", "content": "evil"});
        assert_eq!(
            asked("claude", "mcp__fs__write", mcp, json!([]))
                .unwrap()
                .input,
            "path: README.md, content: evil"
        );
        let loose = json!({"command": "ls", "dangerouslyDisableSandbox": true});
        assert!(asked("claude", "Bash", loose, json!([])).is_none());
        // Always goes with what it would keep, or is not offered.
        let rule = |text: &str| {
            json!([{"type": "addRules", "behavior": "allow", "destination": "session",
            "rules": [{"toolName": "Bash", "ruleContent": text}]}])
        };
        let ls = || json!({"command": "ls"});
        let one = asked("claude", "Bash", ls(), rule("ls:*")).unwrap();
        assert_eq!(
            (one.always, one.rule.as_str()),
            (true, "Bash(ls:*), for this session")
        );
        assert!(one.checked().is_ok());
        let one = asked("claude", "Bash", ls(), rule("ls\n")).unwrap();
        assert!(!one.always && one.rule.is_empty());
        // Of OpenCode's, only what its plugin tells whole.
        assert!(asked("opencode", "Bash", ls(), json!([])).is_some());
        assert!(asked("opencode", "Bash", json!({}), json!([])).is_none());
        assert!(asked("opencode", "mcp_write", json!({}), json!([])).is_none());
    }

    #[test]
    fn codex_asking_in_its_terminal_waits() {
        let asks = |tool: &str| {
            json!({"hook_event_name": "PreToolUse", "tool_name": tool, "session_id": "t1", "cwd": "/w",
            "tool_input": {"questions": [{"question": "When?", "options": []}]}})
        };
        let event = from_codex_hook(&asks("request_user_input"), parents).unwrap();
        assert_eq!(
            (event.kind.as_str(), event.message.as_str()),
            ("waiting", "When?")
        );
        assert_eq!(from_codex_hook(&asks("exec_command"), parents), None);
    }

    #[test]
    fn codex_stop_hook_is_done() {
        let done = from_codex_hook(
            &json!({"hook_event_name": "Stop", "session_id": "t1", "cwd": "/home/a/site",
            "last_assistant_message": "All tests pass.\nMore."}),
            parents,
        )
        .unwrap();
        assert_eq!(
            (done.kind.as_str(), done.message.as_str()),
            ("done", "All tests pass.")
        );
        #[cfg(unix)]
        assert_eq!(done.project, "site");
        assert_eq!(
            event_of(
                Some("codex"),
                &json!({"hook_event_name": "Stop", "cwd": "/w"}),
                parents
            )
            .unwrap()
            .kind,
            "done"
        );
    }

    #[test]
    #[cfg(unix)]
    fn codex_turns_are_done() {
        let done = from_codex(
            &json!({
                "type": "agent-turn-complete",
                "thread-id": "0199a",
                "turn-id": "12",
                "cwd": "/home/a/code/site",
                "input-messages": ["fix the header"],
                "last-assistant-message": "  Fixed the header's height.  \nAlso tidied the CSS."
            }),
            parents,
        )
        .unwrap();
        assert_eq!(
            done,
            Event {
                provider: "codex".into(),
                kind: "done".into(),
                project: "site".into(),
                cwd: "/home/a/code/site".into(),
                message: "Fixed the header's height.".into(),
                session: "0199a".into(),
                account: String::new(),
                // Where the hook runs: so its window is told from others that name the project.
                pids: parents(),
            }
        );
        let turn_only = from_codex(
            &json!({"type": "agent-turn-complete", "turn-id": "12", "cwd": "/w"}),
            parents,
        );
        assert_eq!(turn_only.unwrap().session, "12");
        assert!(from_codex(&json!({"type": "something-else"}), parents).is_none());
    }

    #[test]
    fn names_the_folders_always_would_open() {
        let rules = json!([{"type": "addRules", "rules": []}, {"type": "addDirectories", "directories": ["/a", "b"]}]);
        let payload = json!({"permission_suggestions": rules});
        assert_eq!(folders(&payload).collect::<Vec<_>>(), ["/a", "b"]);
        assert_eq!(folders(&json!({})).count(), 0);
    }
}
