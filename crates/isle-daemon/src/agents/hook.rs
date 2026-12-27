// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use isle_core::agents::ask::{self, Ask};
use isle_core::agents::change::{self, Found};
use isle_core::agents::payload::{
    self, ANSWER, ANSWERED_EVERY, FIND_CALL_FOR, ai_of, decision, has_result, pending_call, read_on,
};
use isle_core::agents::{form, message, model, session::Origin, shown, signal, title};
use serde_json::Value;
use zbus::proxy::{CacheProperties, MethodFlags};

use super::Asked;
use super::live::{Sent, ended, now, space};

/// All a hook may take to tell of something, connecting included: the agent may wait for it.
const TELL_WITHIN: Duration = Duration::from_millis(700);
/// A hook waits this long for a message: as long as Claude Code lets it (see isle-core's hooks.rs).
const HOOK_LISTENS: Duration = Duration::from_secs(24 * 60 * 60);
/// The biggest file read to show what would change in it.
const MAX_COMPARED: u64 = 1024 * 1024;
/// Between an agent and its hook, or what an orphan is left with: never the agent.
const NOT_AGENTS: [&str; 7] = ["sh", "bash", "dash", "zsh", "fish", "systemd", "init"];

/// `args` are what follows `--agent-hook`: the AI, then (Codex) its JSON as the last.
pub async fn run(args: &[String]) {
    // First, so steps are told in the order they happened however long each hook takes.
    let at = now();
    // Grok runs Claude's hooks itself, so a claude hook whose parent is grok is Grok.
    let ai = ai_of(args.first().map(String::as_str), &parent_names());
    // Codex's old `notify` passes its JSON as the last argument; hooks pass theirs on stdin.
    let rest = args.get(1..).unwrap_or_default();
    let payload = payload::payload_of(ai, rest, || payload::read_payload(std::io::stdin()));
    let Some(payload) = payload else { return };
    let payloads = match payload {
        // OpenCode's plugin sends the steps of an instant at once.
        Value::Array(several) if ai == Some("opencode") => several,
        one => vec![one],
    };
    let told = tokio::time::timeout(TELL_WITHIN, tell_all(ai, &payloads, at)).await;
    let [payload] = payloads.as_slice() else {
        return;
    };
    // Nobody there, or no answer in time: nor would there be one to a permission.
    if !matches!(told, Ok(Ok(()))) {
        return;
    }
    let at = told_at(ai, payload, at);
    if payload::asks(payload) {
        print_answer(ai, payload, at).await;
    }
}

/// Has the island answer what `payload` asks. Answered in its terminal first, the AI leaves its hook waiting: it ends
/// itself, and with it the island's alert.
async fn print_answer(ai: Option<&str>, payload: &Value, at: u64) {
    tokio::select! {
        answer = tokio::time::timeout(ANSWER, answer(ai.unwrap_or_default(), payload, at)) => {
            if let Ok(Some(output)) = answer {
                println!("{output}");
            }
        }
        () = answered_elsewhere(payload), if payload::watches_transcript(ai) && !of_connector(payload) => {}
        () = gone(agent(&ancestors())) => {}
    }
}

/// Whether a connector asks: Claude shows its dialog only after this hook, so it is answered nowhere else meanwhile.
fn of_connector(payload: &Value) -> bool {
    payload["hook_event_name"] == form::ASKS
}

/// `isled --answer --agent-hook codex`: Codex waits for this one alone as it asks the user something, which another
/// hook tells of. Nothing printed, it asks in its terminal.
pub async fn answer_only(args: &[String]) {
    let at = now();
    let ai = ai_of(args.first().map(String::as_str), &parent_names());
    let payload = payload::payload_of(ai, &[], || payload::read_payload(std::io::stdin()));
    if let Some(payload) = payload.filter(|_| ai == Some("codex")) {
        print_answer(ai, &payload, at).await;
    }
}

/// `isled --listen --agent-hook claude|opencode`: waits for a message the user writes on the island to this session.
/// Claude Code hears a hook that ends with 2, by what it wrote as an error; OpenCode's plugin reads it as it is.
pub async fn listen(args: &[String]) {
    let at = now();
    let ai = ai_of(args.first().map(String::as_str), &parent_names());
    let payload = payload::payload_of(None, &[], || payload::read_payload(std::io::stdin()));
    let (Some(ai @ ("claude" | "opencode")), Some(payload)) = (ai, payload) else {
        return;
    };
    let Some(from) = origin(ai, &payload, at).filter(|from| from.helper.is_empty()) else {
        return;
    };
    let heard = tokio::select! {
        heard = wait("Listen", &from, HOOK_LISTENS) => heard.unwrap_or_default(),
        () = gone(agent(&from.pids)) => return,
    };
    match ai {
        _ if heard.is_empty() => {}
        "claude" => {
            eprintln!("{}", message::to_claude(&heard));
            std::process::exit(2);
        }
        _ => print!("{heard}"),
    }
}

/// Tells isled what `payloads` say, in their order, over one connection: each step, then what the user should hear of.
async fn tell_all(ai: Option<&str>, payloads: &[Value], at: u64) -> zbus::Result<()> {
    let mut proxy = None;
    for payload in payloads {
        let step = step(ai.unwrap_or_default(), payload, told_at(ai, payload, at));
        let event = Some(payload)
            .filter(|payload| !payload::asks(payload))
            .and_then(|payload| payload::event_of(ai, payload, ancestors));
        if step.is_none() && event.is_none() {
            continue;
        }
        let proxy = match &proxy {
            Some(proxy) => proxy,
            None => proxy.insert(connect(zbus::conn::Builder::session()).await?),
        };
        if let Some(step) = step {
            heard(tell(proxy, "Signal", &step).await)?;
        }
        if let Some(mut event) = event {
            event.account = account(&event.provider);
            heard(tell(proxy, "Report", &event).await)?;
        }
    }
    Ok(())
}

/// Fails only with nobody there: an isled that takes no such step (an older one, still running) may take what follows.
fn heard(told: zbus::Result<()>) -> zbus::Result<()> {
    match told {
        Err(zbus::Error::MethodError(name, ..))
            if !matches!(
                name.as_str(),
                "org.freedesktop.DBus.Error.ServiceUnknown"
                    | "org.freedesktop.DBus.Error.NameHasNoOwner"
                    | "org.freedesktop.DBus.Error.NoReply"
            ) =>
        {
            Ok(())
        }
        told => told,
    }
}

/// When this happened: OpenCode's plugin says, as it runs a hook for each step and knows their order; never later
/// than `now`, but for the steps of one instant.
fn told_at(ai: Option<&str>, payload: &Value, now: u64) -> u64 {
    let told = payload["at"].as_u64().filter(|_| ai == Some("opencode"));
    told.map_or(now, |at| at.min(now + 1000))
}

/// Which of the user's accounts this agent runs on: Claude Code tells its hooks its folder.
fn account(ai: &str) -> String {
    if ai != "claude" {
        return String::new();
    }
    let folder = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let usual = dirs::home_dir().unwrap_or_default().join(".claude");
    isle_core::agents::account::of(folder.as_deref(), &usual)
}

/// The title of the session `payload` is from and the model it runs on, where its agent says; "" for what it does not.
/// A subagent's step is told without.
fn known(ai: &str, payload: &Value) -> (String, String) {
    let text = |field: &str| payload[field].as_str().map(str::to_owned);
    if text("agent_id").is_some_and(|id| !id.is_empty()) {
        return Default::default();
    }
    let (title, model) = match ai {
        "claude" => {
            let transcript = text("transcript_path").map(|path| title::tail(Path::new(&path)));
            let transcript = transcript.unwrap_or_default();
            (title::claude(&transcript), model::claude(&transcript))
        }
        "codex" => {
            let index = title::tail(&crate::assistant::codex_home().join("session_index.jsonl"));
            let title = text("session_id").and_then(|session| title::codex(&index, &session));
            (title, None)
        }
        "opencode" => (text("session_title"), None),
        _ => return Default::default(),
    };
    let model = model.or_else(|| text("model"));
    (
        title.unwrap_or_default(),
        model::named(&model.unwrap_or_default()),
    )
}

/// Whose session `payload` is from; `None` for one Isle does not follow.
fn origin(ai: &str, payload: &Value, at: u64) -> Option<Origin> {
    let text = |field: &str| payload[field].as_str().unwrap_or_default().to_owned();
    // Where the session started, which it may have left since.
    let started = std::env::var("CLAUDE_PROJECT_DIR").ok();
    let folder = started
        .filter(|_| ai != "opencode")
        .unwrap_or_else(|| text("cwd"));
    let project = Path::new(&folder).file_name();
    let (title, model) = known(ai, payload);
    let host = std::env::var("CLAUDE_CODE_HOST_SESSION_ID").ok();
    let in_app = match ai {
        "claude" => std::env::var("CLAUDE_CODE_ENTRYPOINT").is_ok_and(|by| by == "claude-desktop"),
        "codex" => payload["transcript_path"]
            .as_str()
            .is_some_and(by_codex_app),
        _ => false,
    };
    let mut pids = ancestors();
    if ai == "codex" && !in_app {
        pids.extend(codex_terminal(&pids, &text("cwd")));
    }
    let from = Origin {
        provider: ai.to_owned(),
        account: account(ai),
        session: text("session_id"),
        helper: text("agent_id"),
        project: project.map_or(String::new(), |name| name.to_string_lossy().into_owned()),
        title,
        model,
        pids,
        in_app,
        host: host
            .filter(|_| ai == "claude" && in_app)
            .unwrap_or_default(),
        at,
    };
    from.checked().ok()
}

/// Whether Codex's app started the session kept at `path`: its first words say what did.
fn by_codex_app(path: &str) -> bool {
    // Only a file: a pipe would hold the hook, and the agent with it.
    if !Path::new(path).is_file() {
        return false;
    }
    let mut start = Vec::new();
    let read = std::fs::File::open(path).and_then(|file| file.take(4096).read_to_end(&mut start));
    read.is_ok() && String::from_utf8_lossy(&start).contains(r#""originator":"Codex Desktop""#)
}

/// The processes over the terminal of a session at work in `folder` that Codex's server runs, not the terminal's own
/// `codex` (`pids` has none in a terminal): that one's, or with several there, what they share. Empty when not known.
fn codex_terminal(pids: &[u32], folder: &str) -> Vec<u32> {
    let in_terminal = |pid: u32| {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok();
        stat.and_then(|stat| terminal_of(&stat))
            .is_some_and(|terminal| terminal != 0)
    };
    if agent(pids).is_none_or(in_terminal) {
        return Vec::new();
    }
    // SAFETY: it only reads this process's own user id.
    let user = unsafe { libc::getuid() };
    let running = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let its = running
        .filter(|entry| entry.metadata().is_ok_and(|of| of.uid() == user))
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .filter(|&pid| process_name(pid).is_some_and(|name| name == "codex"))
        .filter(|&pid| in_terminal(pid))
        .filter(|pid| {
            std::fs::read_link(format!("/proc/{pid}/cwd")).is_ok_and(|cwd| cwd == Path::new(folder))
        })
        .map(ancestors_from);
    its.reduce(|shared, other| {
        shared
            .into_iter()
            .filter(|pid| other.contains(pid))
            .collect()
    })
    .unwrap_or_default()
}

/// The step of a session `payload` tells of, if any: whose it is and a short label, nothing else of it.
fn step(ai: &str, payload: &Value, at: u64) -> Option<Sent> {
    let signal = signal::read(payload)?;
    let from = origin(ai, payload, at)?;
    let agent = agent(&from.pids);
    Some(Sent {
        from,
        signal,
        agent,
        space: space(),
        woken: message::woke(payload),
    })
}

/// The agent's own process among a hook's parents.
fn agent(pids: &[u32]) -> Option<u32> {
    pids.iter()
        .copied()
        .find(|&pid| process_name(pid).is_some_and(|name| !NOT_AGENTS.contains(&name.as_str())))
}

/// Resolves once the `agent` that waits for this hook has ended, killed perhaps: nobody is left to hear an answer.
/// Never, when that can't be told.
async fn gone(agent: Option<u32>) {
    match agent {
        Some(pid) if ended(pid).await.is_ok() => {}
        _ => std::future::pending().await,
    }
}

/// The question or plan in `payload`, if the island can show it whole.
fn question(ai: &str, payload: &Value, at: u64) -> Option<Asked> {
    if !matches!(ai, "claude" | "codex" | "opencode") {
        return None;
    }
    Ask::read(payload)?;
    let text = |field: &str| payload[field].as_str().unwrap_or_default().to_owned();
    let (tool, input) = if of_connector(payload) {
        let fields = ["mcp_server_name", "message", "mode", "requested_schema"];
        let input = fields.map(|field| (field.to_owned(), payload[field].clone()));
        (
            form::ASKS.to_owned(),
            Value::Object(input.into_iter().collect()),
        )
    } else {
        (text("tool_name"), payload["tool_input"].clone())
    };
    Some(Asked {
        from: origin(ai, payload, at)?,
        name: text("agent_type"),
        tool,
        input,
    })
}

/// What the island answers to `payload`, as the hook prints it; `None` for no answer.
async fn answer(ai: &str, payload: &Value, at: u64) -> Option<String> {
    if let Some(asked) = question(ai, payload, at) {
        let reply = wait("Ask", &asked, ANSWER).await.ok()?;
        return ask::output(payload, &serde_json::from_str(&reply).ok()?);
    }
    let mut request = payload::request(ai, payload, ancestors)?;
    let input = &payload["tool_input"];
    // A link on the way would have the island show one place and the agent write to another.
    let paths = ["file_path", "notebook_path", "path"].map(|field| input[field].as_str());
    if !paths
        .into_iter()
        .flatten()
        .all(|path| in_place(Path::new(path), &request.cwd))
    {
        return None;
    }
    // Nor would Always keep a folder other than the one named.
    if !payload::folders(payload).all(|path| in_place(Path::new(path), &request.cwd)) {
        request.always = false;
        request.rule.clear();
    }
    request.account = account(ai);
    request.change = match ai {
        "opencode" => input["diff"].as_str().and_then(change::from_diff),
        _ => change::of(&request.tool, input, found),
    };
    decision(ai, &wait("Decide", &request, ANSWER).await.ok()?, payload)
}

/// Whether `path`, for an agent at work in `folder`, is where it says.
fn in_place(path: &Path, folder: &str) -> bool {
    let started = std::env::var_os("CLAUDE_PROJECT_DIR").map(PathBuf::from);
    let roots: Vec<PathBuf> = [Some(folder.into()), started, dirs::home_dir()]
        .into_iter()
        .flatten()
        .filter(|root| root.is_absolute())
        .collect();
    shown::in_place(&Path::new(folder).join(path), &roots, |path| {
        let real = std::fs::canonicalize(path).ok();
        // A link to what is not there yet leads nowhere the island could name.
        real.or_else(|| path.symlink_metadata().is_ok().then(PathBuf::new))
    })
}

/// What is at `path`, for the island to show what a tool would change there. The agent's own user reads it.
fn found(path: &Path) -> Found {
    match std::fs::metadata(path) {
        Ok(file) if file.is_file() && file.len() <= MAX_COMPARED => {
            std::fs::read_to_string(path).map_or(Found::Unread, Found::Text)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound && path.is_absolute() => {
            Found::Nothing
        }
        _ => Found::Unread,
    }
}

/// Asks the island and waits `most`; "" for no answer. Never starts isled.
async fn wait(method: &str, what: &impl serde::Serialize, most: Duration) -> zbus::Result<String> {
    let proxy = connect(zbus::conn::Builder::session().method_timeout(most)).await?;
    let json = serde_json::to_string(what).unwrap_or_default();
    proxy
        .call_with_flags::<_, _, String>(method, MethodFlags::NO_AUTO_START, &(json,))
        .await?
        .ok_or_else(|| zbus::Error::Failure("no answer".into()))
}

/// Resolves once the permission was answered in Claude Code's own terminal: the transcript has the call's
/// result. Codex waits for the hook instead. Never resolves without a transcript or the call in it.
async fn answered_elsewhere(payload: &Value) {
    let path = payload["transcript_path"].as_str().map(PathBuf::from);
    let mut found = None;
    for _ in 0..FIND_CALL_FOR {
        found = path
            .as_deref()
            .and_then(|path| pending_call(path, &payload["tool_name"], &payload["tool_input"]));
        if found.is_some() {
            break;
        }
        tokio::time::sleep(ANSWERED_EVERY).await;
    }
    let (Some(path), Some((id, mut read))) = (path, found) else {
        return std::future::pending().await;
    };
    loop {
        if read_on(&path, &mut read).is_some_and(|text| has_result(&text, &id)) {
            return;
        }
        tokio::time::sleep(ANSWERED_EVERY).await;
    }
}

async fn connect(bus: zbus::conn::Builder<'_>) -> zbus::Result<zbus::Proxy<'static>> {
    zbus::proxy::Builder::new(&bus.build().await?)
        .destination(crate::BUS_NAME)
        .path(crate::OBJECT_PATH)
        .interface("io.github.zickrian.isle.Agents1")
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

/// Never starts isled: when it is not running there is no island to tell.
async fn tell(
    proxy: &zbus::Proxy<'_>,
    method: &str,
    what: &impl serde::Serialize,
) -> zbus::Result<()> {
    let json = serde_json::to_string(what).unwrap_or_default();
    proxy
        .call_with_flags::<_, _, ()>(method, MethodFlags::NO_AUTO_START, &(json,))
        .await?;
    Ok(())
}

/// Names of this hook's parent processes, nearest first.
fn parent_names() -> Vec<String> {
    ancestors().into_iter().filter_map(process_name).collect()
}

/// `comm`, else the executable's file name when that is blank.
fn process_name(pid: u32) -> Option<String> {
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok();
    let comm = comm
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    if let Some(name) = comm {
        return Some(name.to_owned());
    }
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
}

/// This hook's parent processes, nearest first, up to init: the AI, its shell, and the terminal or
/// editor whose window it runs in.
fn ancestors() -> Vec<u32> {
    ancestors_from(std::os::unix::process::parent_id())
}

/// `pid` and those over it.
pub(super) fn ancestors_from(mut pid: u32) -> Vec<u32> {
    let mut pids = Vec::new();
    while pid > 1 && pids.len() < 32 {
        pids.push(pid);
        let Some(parent) = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|stat| parent_of(&stat))
        else {
            break;
        };
        pid = parent;
    }
    pids
}

/// The parent's pid in a /proc/<pid>/stat line; the command name in brackets may hold spaces or ')'.
fn parent_of(stat: &str) -> Option<u32> {
    field(stat, 1)?.parse().ok()
}

/// The terminal a process is on, by number; 0 for none.
fn terminal_of(stat: &str) -> Option<i32> {
    field(stat, 4)?.parse().ok()
}

/// What `/proc/<pid>/stat` has `at` places after the name.
fn field(stat: &str, at: usize) -> Option<&str> {
    stat.rsplit_once(')')?.1.split_whitespace().nth(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_parent_from_a_stat_line() {
        assert_eq!(parent_of("1234 (bash) S 1200 1234 1234 0"), Some(1200));
        // A name with spaces and a closing bracket of its own.
        assert_eq!(parent_of("77 (Web Content) x) S 42 77 77 0"), Some(42));
        assert_eq!(parent_of("garbage"), None);
        assert_eq!(terminal_of("77 (x) S 42 77 77 34816 1"), Some(34816));
    }

    #[test]
    fn a_session_of_codexs_app_says_so() {
        let dir = std::env::temp_dir().join(format!("isle-app-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let kept = |by: &str| {
            let path = dir.join("rollout.jsonl");
            let meta = format!(
                r#"{{"type":"session_meta","payload":{{"cwd":"/x","originator":"{by}"}}}}"#
            );
            std::fs::write(&path, meta).unwrap();
            by_codex_app(path.to_str().unwrap())
        };
        assert!(kept("Codex Desktop") && !kept("codex-tui"));
        assert!(!by_codex_app("/nowhere"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn finds_its_parents() {
        let pids = ancestors();
        assert_eq!(pids.first(), Some(&std::os::unix::process::parent_id()));
        assert!(pids.iter().all(|&pid| pid > 1));
    }

    #[test]
    fn a_step_isled_does_not_know_stops_nothing() {
        let said = |name: &str| {
            let call = zbus::message::Message::method_call("/", "Signal");
            let name = zbus::names::OwnedErrorName::try_from(name).unwrap();
            let message = call.build(&()).unwrap();
            heard(Err(zbus::Error::MethodError(name, None, message)))
        };
        assert!(said("org.freedesktop.DBus.Error.UnknownMethod").is_ok());
        assert!(said("org.freedesktop.DBus.Error.InvalidArgs").is_ok());
        assert!(said("org.freedesktop.DBus.Error.ServiceUnknown").is_err());
        assert!(heard(Err(zbus::Error::InvalidReply)).is_err() && heard(Ok(())).is_ok());
    }

    #[test]
    fn a_step_leaves_out_what_a_tool_was_given_and_returned() {
        let payload = serde_json::json!({
            "hook_event_name": "PostToolUse", "session_id": "0a-1", "cwd": "/home/a/site",
            "tool_name": "Bash", "tool_use_id": "t1",
            "tool_input": {"command": "deploy --token hunter2"},
            "tool_response": {"stdout": "hunter2"},
        });
        let step = step("claude", &payload, 7).unwrap();
        assert_eq!((step.from.at, step.from.session.as_str()), (7, "0a-1"));
        let json = serde_json::to_string(&step).unwrap();
        assert!(
            !json.contains("hunter2") && !json.contains("deploy"),
            "{json}"
        );
        assert!(Sent::read(&json).is_ok());
        // What is no step of a session, or no agent's.
        assert!(
            super::step("claude", &serde_json::json!({"hook_event_name": "Else"}), 7).is_none()
        );
        assert!(super::step("", &payload, 7).is_none());
    }

    #[test]
    fn looks_at_text_files_alone() {
        let dir = std::env::temp_dir().join(format!("isle-found-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        assert!(matches!(found(&put("a", b"x\n")), Found::Text(text) if text == "x\n"));
        assert!(matches!(found(&put("b", &[0xff, 0xfe])), Found::Unread));
        let big = vec![b'a'; MAX_COMPARED as usize + 1];
        assert!(matches!(found(&put("c", &big)), Found::Unread));
        assert!(matches!(found(&dir), Found::Unread));
        assert!(matches!(found(Path::new("/dev/zero")), Found::Unread));
        assert!(matches!(found(&dir.join("none")), Found::Nothing));
        assert!(matches!(found(Path::new("none")), Found::Unread));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn events_carry_this_hooks_parents() {
        let done = payload::event_of(
            Some("codex"),
            &serde_json::json!({"type": "agent-turn-complete", "thread-id": "0199a", "cwd": "/home/a/code/site"}),
            ancestors,
        )
        .unwrap();
        // Where the hook runs: so its window is told from others that name the project.
        assert_eq!(done.pids, ancestors());
        assert_eq!(done.project, "site");
    }

    #[tokio::test]
    async fn waits_no_longer_than_its_agent_lives() {
        let mut child = tokio::process::Command::new("sleep")
            .arg("0.1")
            .spawn()
            .unwrap();
        let within = Duration::from_secs(3);
        assert!(tokio::time::timeout(within, gone(child.id())).await.is_ok());
        child.wait().await.unwrap();
        let soon = Duration::from_millis(50);
        assert!(tokio::time::timeout(soon, gone(None)).await.is_err());
    }

    #[test]
    fn a_link_out_of_its_folder_is_no_place_to_show() {
        let dir = std::env::temp_dir().join(format!("isle-links-{}", std::process::id()));
        let (inside, outside) = (dir.join("proj"), dir.join("home"));
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, inside.join("docs")).unwrap();
        std::os::unix::fs::symlink(outside.join("none"), inside.join("later")).unwrap();
        std::os::unix::fs::symlink(&inside, dir.join("link")).unwrap();
        let ok = |path: &Path, folder: &Path| in_place(path, folder.to_str().unwrap());
        assert!(ok(&inside.join("new/a.txt"), &inside) && ok(Path::new("a.txt"), &inside));
        assert!(ok(&dir.join("link/a.txt"), &dir.join("link")));
        assert!(!ok(&inside.join("docs/x.desktop"), &inside) && !ok(Path::new("docs"), &inside));
        // A link to what is not there yet: written to, it would be made there.
        assert!(!ok(&inside.join("later"), &inside));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn opencode_alone_says_when_a_step_was() {
        let payload = serde_json::json!({"at": 500});
        assert_eq!(told_at(Some("opencode"), &payload, 900), 500);
        assert_eq!(told_at(Some("claude"), &payload, 900), 900);
        let ahead = serde_json::json!({"at": u64::MAX});
        assert_eq!(told_at(Some("opencode"), &ahead, 900), 1900);
        assert_eq!(told_at(Some("opencode"), &Value::Null, 900), 900);
    }
}
