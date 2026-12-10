// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Antigravity CLI (`agy`) in stream-json print mode, as isled drives it
//! (crates/isle-daemon/src/assistant/agy.rs): one process per conversation, one turn per request, in a home of
//! Isle's own, held to searching and reading the web by a hook. Here is what it is started with, said to it and
//! read from it, and the hook's own judgement; starting it and its home are Windows' (`win/assistant/agy.rs`).

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use isle_assistant::answer::{self, Answer, SCHEMA};
use serde::Deserialize;
use serde_json::Value;

use super::events::{Events, Hears};

/// The tools agy may use for Isle: searching the web, reading a page, and its own two for ending a turn.
const ALLOWED: [&str; 4] = ["search_web", "read_url_content", "finish", "wait"];

/// What Isle itself is started with to judge a tool call (`guard`).
pub const GUARD_ARGUMENT: &str = "--agy-guard";

/// agy may only search and read the web: its own settings may let it run anything unasked. Every tool call is put
/// to Isle itself (`isle.exe --agy-guard`, see `guard`), `program` being the file name Isle runs as. agy on Windows
/// hands a hook's line to cmd.exe: Isle is named bare and found first on the PATH agy is given (its folder put
/// before all others), so no folder's name (a space, an ampersand, a bracket) has to pass cmd.exe's reading of the
/// line, whichever way the line is given to it. A name cmd.exe would read apart is quoted, and kept whole while
/// it has no space.
pub fn hooks(program: &str) -> String {
    let program = if program.is_empty() {
        "isle.exe"
    } else {
        program
    };
    let plain = program
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    let program = if plain {
        program.to_owned()
    } else {
        format!("\"{}\"", program.replace('"', ""))
    };
    let command = format!("{program} {GUARD_ARGUMENT}");
    serde_json::json!({"isle-guard": {"PreToolUse": [{"matcher": "*", "hooks": [{"timeout": 5, "command": command}]}]}})
        .to_string()
}

/// Where agy reads a workspace's hooks, under the workspace.
pub const HOOKS_FILE: [&str; 2] = [".agents", "hooks.json"];

/// Where agy keeps its sign-in as a file, under its home, when the system has no place for secrets or it is told
/// to: before agy 1.4, and since.
pub const LOGINS: [&str; 2] = [
    ".gemini/antigravity-cli/antigravity-oauth-token",
    ".gemini/jetski-standalone-oauth-token",
];

/// What agy says on stderr when it is not signed in: in print mode on Windows it then opens the sign-in page and
/// waits a minute for a code pasted on its stdin, which is Isle's pipe. It is ended at these words, and the island
/// offers the sign-in (`explain` reads "authentication").
pub const WAITS_FOR_SIGN_IN: [&str; 2] = ["Authentication required", "Waiting for authentication"];

/// Where agy keeps its conversations, under its home.
pub const STORE: &str = ".gemini/antigravity-cli";

/// What agy keeps per conversation, each named by its id: `<id>.db`, `brain/<id>/` and the like.
const PER_CONVERSATION: [&str; 5] = [
    "conversations",
    "brain",
    "annotations",
    "presence",
    "implicit",
];

/// What follows the program's name: print mode fed and read as stream-json, no slash commands, the answer as
/// Isle's JSON, then the model (`model`, "" for its own) and the conversation to resume.
pub fn arguments(model: &str, resume: Option<&str>) -> Vec<String> {
    let mut arguments: Vec<String> = [
        "--print=",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--disable-slash-commands",
        "--json-schema",
        SCHEMA,
    ]
    .map(str::to_owned)
    .into();
    if !model.is_empty() {
        arguments.extend(["--model".to_owned(), model.to_owned()]);
    }
    if let Some(id) = resume {
        arguments.extend(["--conversation".to_owned(), id.to_owned()]);
    }
    arguments
}

/// `isle.exe --agy-guard`: reads what agy wrote on the hook's stdin, prints Isle's word on it (`guard`) and ends.
/// Nothing of the island starts.
pub fn run_guard() {
    use std::io::Read;
    // A tool call is small; one that is not is cut short, which is refused as anything Isle cannot read.
    let mut input = String::new();
    let _ = std::io::stdin()
        .take(4 * 1024 * 1024)
        .read_to_string(&mut input);
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{}", guard(&input));
    let _ = out.flush();
}

/// One turn: `prompt` sent on `writer`, its events read until the result, `hears` told the tools it starts and
/// the conversation's id.
pub fn turn<R: BufRead, W: Write>(
    events: &mut Events<R>,
    writer: &mut W,
    prompt: &str,
    hears: &dyn Hears,
) -> Result<Answer, String> {
    let message = serde_json::json!({"event": "user", "message": {"content": prompt}});
    // agy that stopped at once (signed out, say) still left its reason on stdout: read it then.
    let _sent = writer
        .write_all(format!("{message}\n").as_bytes())
        .and_then(|()| writer.flush());
    let words = ["\"init\"", "\"result\"", "\"step_update\""];
    while let Some(event) = events.next(&words).map_err(|_| "agy stopped".to_owned())? {
        match event["event"].as_str() {
            Some("init") => {
                if let Some(id) = event["conversation_id"].as_str() {
                    hears.conversation(id);
                }
            }
            Some("result") => return parse_result(&event["result"]),
            Some("step_update") => {
                if let Some(step) = step(&event["step_update"]) {
                    hears.activity(step);
                }
            }
            _ => {}
        }
    }
    Err("agy stopped".into())
}

/// What a tool agy starts is doing, for the island; `None` for anything else.
fn step(update: &Value) -> Option<String> {
    if update["step_type"] != "tool" || update["state"] != "ACTIVE" {
        return None;
    }
    let args = &update["tool_info"]["parameters"];
    match update["tool_name"].as_str()? {
        "search_web" => Some(match args["query"].as_str() {
            Some(query) => format!("Searching the web for \u{201c}{query}\u{201d}\u{2026}"),
            None => "Searching the web\u{2026}".into(),
        }),
        "read_url_content" => {
            let url = args["Url"]
                .as_str()
                .or(args["url"].as_str())
                .unwrap_or_default();
            let host = url
                .split("://")
                .nth(1)
                .and_then(|rest| rest.split('/').next());
            Some(format!("Reading {}\u{2026}", host.unwrap_or("a page")))
        }
        _ => None,
    }
}

/// The answer from agy's result event, or its error.
fn parse_result(result: &Value) -> Result<Answer, String> {
    if result["status"] != "SUCCESS" {
        return Err(result["error"].as_str().unwrap_or("agy failed").to_owned());
    }
    if let Ok(answer) = Answer::deserialize(&result["structured_output"]) {
        return Ok(answer);
    }
    // No structured output: the reply as said, without actions.
    Ok(answer::from_text(
        result["response"].as_str().unwrap_or_default(),
    ))
}

/// Isle's word on one tool call, as agy's hook reads it: what agy wrote on the hook's stdin (`input`) names the
/// tool in `toolCall.name`; anything but the web tools, and anything Isle cannot read, is refused.
pub fn guard(input: &str) -> &'static str {
    let allowed = serde_json::from_str::<Value>(input)
        .ok()
        .is_some_and(|call| {
            call["toolCall"]["name"]
                .as_str()
                .is_some_and(|name| ALLOWED.contains(&name))
        });
    if allowed {
        r#"{"decision":"allow"}"#
    } else {
        r#"{"decision":"deny","reason":"Isle allows only web search and reading pages; answer with actions instead."}"#
    }
}

/// Deletes the conversation `id` now, from agy's `store` (its `STORE` under Isle's home for it); whether nothing
/// of it is left (a file still held open stays, for another try).
pub fn forget(store: &Path, id: &str) -> bool {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return true;
    }
    let mut gone = true;
    for dir in PER_CONVERSATION {
        let Ok(entries) = std::fs::read_dir(store.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_name().to_string_lossy().starts_with(id) {
                continue;
            }
            let path = entry.path();
            let removed = if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            // Already gone (agy cleaned up itself) is what was wanted.
            gone &= removed.is_ok() || !path.exists();
        }
    }
    gone
}

/// Deletes what is left in agy's `store` from before `cutoff` (isled's `prune`): whole conversations last used
/// before it, all their files together, and the log agy writes per run. Isle's conversations never outlive their
/// day, and each is deleted as it ends (`forget`): this takes what a crash or a file held open left behind.
pub fn prune(store: &Path, cutoff: SystemTime) {
    let before = |entry: &std::fs::DirEntry| {
        entry
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|modified| modified < cutoff)
    };
    let mut kept: Vec<String> = Vec::new();
    let mut old: Vec<(String, PathBuf, bool)> = Vec::new();
    for dir in PER_CONVERSATION {
        let Ok(entries) = std::fs::read_dir(store.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let id = name.split('.').next().unwrap_or_default().to_owned();
            if before(&entry) {
                let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
                old.push((id, entry.path(), folder));
            } else {
                kept.push(id);
            }
        }
    }
    // A conversation any of whose files was used since stays whole.
    for (_, path, folder) in old.iter().filter(|(id, ..)| !kept.contains(id)) {
        let _ = if *folder {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
    }
    for entry in std::fs::read_dir(store.join("log"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if before(&entry) && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The model the user's own agy uses (`model` in its settings.json, by name, "Orchestrator (Argon)"), so Isle's
/// agy answers with it too unless Settings pick another.
pub fn model_in(settings: &str) -> Option<String> {
    let settings: Value = serde_json::from_str(settings).ok()?;
    settings["model"]
        .as_str()
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::super::events::tests::Heard;
    use super::*;

    #[test]
    fn a_turn_is_asked_and_read_as_isled_does() {
        let said = concat!(
            r#"{"event":"init","conversation_id":"0a1b-2c3d"}"#,
            "\n",
            r#"{"event":"step_update","step_update":{"step_type":"tool","state":"ACTIVE","tool_name":"search_web","tool_info":{"parameters":{"query":"cuaca jakarta"}}}}"#,
            "\n",
            r#"{"event":"step_update","step_update":{"step_type":"agent_response"}}"#,
            "\n",
            r#"{"event":"result","result":{"status":"SUCCESS","response":"","structured_output":{"say":"Cerah.","actions":[]}}}"#,
            "\n",
        );
        let mut events = Events::new(said.as_bytes());
        let mut written = Vec::new();
        let heard = Heard::default();
        let answer = turn(&mut events, &mut written, "cuaca?", &heard).unwrap();
        assert_eq!(answer.say, "Cerah.");
        assert_eq!(heard.conversation.borrow().as_deref(), Some("0a1b-2c3d"));
        assert_eq!(
            *heard.steps.borrow(),
            ["Searching the web for \u{201c}cuaca jakarta\u{201d}\u{2026}"]
        );
        let sent: Value = serde_json::from_slice(&written).unwrap();
        assert_eq!(sent["event"], "user");
        assert_eq!(sent["message"]["content"], "cuaca?");
        assert!(written.ends_with(b"\n"));
        // Signed out, it prints its reason and quits before reading the request: the reason is what is told.
        let quit = r#"{"event":"result","result":{"status":"ERROR","error":"authentication failed or timed out"}}"#;
        let mut events = Events::new(quit.as_bytes());
        let why = turn(&mut events, &mut Vec::new(), "hi", &heard).unwrap_err();
        let failure =
            isle_assistant::provider::explain(isle_assistant::provider::Provider::Agy, &why);
        assert!(failure.sign_in, "{why}");
        // Signed out on Windows, it waits for a sign-in instead: ended at its words, those words are what is told.
        let waited = "Authentication required. Please visit the URL to log in: | \
            https://accounts.google.com/o/oauth2/auth?access_type=offline&scope=openid | \
            Waiting for authentication (timeout 60s)...: agy stopped";
        assert!(WAITS_FOR_SIGN_IN.iter().all(|words| waited.contains(words)));
        let failure =
            isle_assistant::provider::explain(isle_assistant::provider::Provider::Agy, waited);
        assert!(failure.sign_in, "{waited}");
        let mut events = Events::new(&b""[..]);
        assert_eq!(
            turn(&mut events, &mut Vec::new(), "hi", &heard).unwrap_err(),
            "agy stopped"
        );
    }

    #[test]
    fn is_started_as_isled_starts_it() {
        let plain = arguments("", None);
        assert_eq!(plain[0], "--print=");
        assert!(
            plain
                .windows(2)
                .any(|w| w == ["--input-format", "stream-json"])
        );
        assert!(
            plain
                .windows(2)
                .any(|w| w == ["--output-format", "stream-json"])
        );
        assert!(plain.contains(&"--disable-slash-commands".to_owned()));
        assert!(!plain.contains(&"--model".to_owned()));
        let picked = arguments("Orchestrator (Argon)", Some("0a1b"));
        assert!(
            picked
                .windows(2)
                .any(|w| w == ["--model", "Orchestrator (Argon)"])
        );
        assert!(picked.windows(2).any(|w| w == ["--conversation", "0a1b"]));
        serde_json::from_str::<Value>(SCHEMA).unwrap();
    }

    #[test]
    fn the_guard_lets_only_the_web_tools_through() {
        let command = |program: &str| {
            let hooks: Value = serde_json::from_str(&hooks(program)).unwrap();
            hooks["isle-guard"]["PreToolUse"][0]["hooks"][0]["command"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        assert_eq!(command("isle.exe"), "isle.exe --agy-guard");
        assert_eq!(command("isle (2).exe"), "\"isle (2).exe\" --agy-guard");
        assert_eq!(command(""), "isle.exe --agy-guard");
        let decide = |input: &str| {
            serde_json::from_str::<Value>(guard(input)).unwrap()["decision"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        // What agy sends.
        let call = |tool_call: &str| {
            format!(r#"{{"conversationId":"c","toolCall":{tool_call},"transcriptPath":"C:\\t"}}"#)
        };
        assert_eq!(
            decide(&call(r#"{"args":{"query":"weather"},"name":"search_web"}"#)),
            "allow"
        );
        assert_eq!(
            decide(&call(
                r#"{"args":{"Url":"https://a.b"},"name":"read_url_content"}"#
            )),
            "allow"
        );
        assert_eq!(
            decide(&call(
                r#"{"args":{"CommandLine":"dir"},"name":"run_command"}"#
            )),
            "deny"
        );
        // A "name" in the arguments is not the tool's.
        assert_eq!(
            decide(&call(
                r#"{"args":{"name":"search_web"},"name":"run_command"}"#
            )),
            "deny"
        );
        // Other layouts, and what is no JSON at all, are refused.
        assert_eq!(decide(r#"{"name":"search_web"}"#), "deny");
        assert_eq!(decide(r#"{"toolCall":"search_web"}"#), "deny");
        assert_eq!(decide(""), "deny");
        assert_eq!(decide("search_web"), "deny");
    }

    #[test]
    fn reads_the_result_however_it_comes() {
        let result = serde_json::json!({"status": "SUCCESS", "response": "",
            "structured_output": {"say": "Opening Google.", "actions": [{"type": "open_url", "url": "https://google.com"}]}});
        let answer = parse_result(&result).unwrap();
        assert_eq!(answer.say, "Opening Google.");
        assert_eq!(answer.actions[0]["url"], "https://google.com");
        let plain = serde_json::json!({"status": "SUCCESS", "response": "Hi there\n"});
        assert_eq!(parse_result(&plain).unwrap().say, "Hi there");
        let failed = serde_json::json!({"status": "ERROR", "error": "not signed in"});
        assert_eq!(parse_result(&failed).unwrap_err(), "not signed in");
        let read = serde_json::json!({"step_type": "tool", "state": "ACTIVE", "tool_name": "read_url_content",
            "tool_info": {"parameters": {"Url": "https://www.bmkg.go.id/cuaca"}}});
        assert_eq!(step(&read).unwrap(), "Reading www.bmkg.go.id\u{2026}");
        assert_eq!(
            model_in(r#"{"model": "Orchestrator (Argon)", "theme": "dark"}"#).as_deref(),
            Some("Orchestrator (Argon)")
        );
        assert_eq!(model_in(r#"{"model": " "}"#), None);
        assert_eq!(model_in("not json"), None);
    }

    #[test]
    fn forgets_a_whole_conversation_and_no_other() {
        let store = std::env::temp_dir().join(format!("isle-agy-forget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&store);
        for path in [
            "conversations/0a1b.db",
            "conversations/0a1b.db-wal",
            "brain/0a1b/plan.md",
            "conversations/ffff.db",
        ] {
            let path = store.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        // Not an id: nothing is looked for (an empty one would name every file).
        assert!(forget(&store, ""));
        assert!(forget(&store, "../x"));
        assert!(store.join("conversations/0a1b.db").exists());
        assert!(forget(&store, "0a1b"));
        assert!(!store.join("conversations/0a1b.db").exists());
        assert!(!store.join("conversations/0a1b.db-wal").exists());
        assert!(!store.join("brain/0a1b").exists());
        assert!(store.join("conversations/ffff.db").exists());
        std::fs::remove_dir_all(&store).unwrap();
    }

    #[test]
    fn prunes_whole_conversations_left_from_before() {
        let store = std::env::temp_dir().join(format!("isle-agy-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&store);
        let day = std::time::Duration::from_secs(86_400);
        let touch = |path: &str, days_ago: u32| {
            let path = store.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(SystemTime::now() - day * days_ago)
                .unwrap();
        };
        touch("conversations/old.db", 3);
        touch("brain/old/plan.md", 3);
        // A conversation's folder is as old as what was last written in it.
        // Windows opens a folder only when asked to (FILE_FLAG_BACKUP_SEMANTICS) and dates it only if it may write;
        // elsewhere a folder is opened to read.
        let mut folder = std::fs::File::options();
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::custom_flags(folder.write(true), 0x0200_0000);
        #[cfg(not(windows))]
        folder.read(true);
        folder
            .open(store.join("brain/old"))
            .unwrap()
            .set_modified(SystemTime::now() - day * 3)
            .unwrap();
        touch("conversations/new.db", 3);
        // Its write-ahead log was used today, so the whole conversation stays.
        touch("conversations/new.db-wal", 0);
        touch("log/cli-old.log", 3);
        touch("log/cli-new.log", 0);
        prune(&store, SystemTime::now() - day * 2);
        assert!(!store.join("conversations/old.db").exists());
        assert!(!store.join("brain/old").exists());
        assert!(store.join("conversations/new.db").exists());
        assert!(!store.join("log/cli-old.log").exists());
        assert!(store.join("log/cli-new.log").exists());
        std::fs::remove_dir_all(&store).unwrap();
    }
}
