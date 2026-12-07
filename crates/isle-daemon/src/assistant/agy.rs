// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Antigravity CLI (`agy`) in stream-json print mode: one process per voice session,
//! started while the user speaks so its start-up is hidden, and one turn per request.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex};

use anyhow::{Context, bail};
use jiff::civil::Date;

use crate::clock::local_date;
use serde::Deserialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc::UnboundedSender;

use super::answer::{Answer, SCHEMA};
use super::child::{self, Events, Group};

/// agy may only search and read the web: its own settings may let it run anything unasked. The tool's name is
/// the one just before `transcriptPath`, so a "name" in its arguments cannot pass; other layouts are refused.
const HOOKS: &str = r#"{"isle-guard": {"PreToolUse": [{"matcher": "*", "hooks": [{"timeout": 5, "command":
"grep -qE '\"name\": *\"(search_web|read_url_content|finish|wait)\" *[}] *, *\"transcriptPath\"' && echo '{\"decision\":\"allow\"}' || echo '{\"decision\":\"deny\",\"reason\":\"Isle allows only web search and reading pages; answer with actions instead.\"}'"}]}]}}"#;

/// Writes the hooks above in `workspace`, where agy reads them.
fn write_hooks(workspace: &Path) -> std::io::Result<()> {
    let agents = workspace.join(".agents");
    std::fs::create_dir_all(&agents)?;
    std::fs::write(agents.join("hooks.json"), HOOKS)
}

/// agy's own home: Isle's conversations stay apart from the user's own agy and are cleared each day.
pub fn home() -> PathBuf {
    crate::store::data_dir().join("agy")
}

/// Where agy keeps its conversations, under `home()`.
fn store() -> PathBuf {
    home().join(".gemini/antigravity-cli")
}

/// What agy keeps per conversation, each named by its id: `<id>.db`, `brain/<id>/` and the like.
const PER_CONVERSATION: &[&str] = &[
    "conversations",
    "brain",
    "annotations",
    "presence",
    "implicit",
];

/// Where agy keeps its sign-in, under its home: before agy 1.4, and since (beside the system keyring).
pub const LOGIN: &str = ".gemini/antigravity-cli/antigravity-oauth-token";
const STANDALONE_LOGIN: &str = ".gemini/jetski-standalone-oauth-token";

/// Whether the user signed in to agy in `home`, as either version keeps it.
pub fn signed_in_at(home: &Path) -> bool {
    [LOGIN, STANDALONE_LOGIN]
        .iter()
        .any(|login| home.join(login).exists())
}

/// Links Isle's agy home to the user's agy sign-in, so signing in once (in `user`'s home) is enough
/// (see sign_in.rs).
fn link_login(user: &Path, isle: &Path) {
    for login in [LOGIN, STANDALONE_LOGIN] {
        super::sign_in::share(&user.join(login), &isle.join(login));
    }
}

/// Whether the user signed in to agy: in the keyring (agy 1.5 and later), or in a file in their own home.
pub fn signed_in() -> bool {
    super::keyring::agy() || dirs::home_dir().is_some_and(|home| signed_in_at(&home))
}

// Antigravity's plan usage (Settings → AI Usage → Antigravity, off by default), after @naufalgholib's work (#32).
// Read with the official agy only, `agy --print /usage`, which since agy 1.1.11 answers from the quota without
// starting a model turn or spending any of it; an older agy is never asked. usage.rs asks only when the Usage page
// opens, at most every 30 minutes.

/// `--print /usage` takes at most this long (3 seconds as a rule, more on a slow network); then agy and all it
/// started are killed.
const USAGE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
/// `agy --version` takes at most this long; it is asked once per installed agy.
const VERSION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// Why agy's usage could not be read: it picks the note shown and when to try again (see usage.rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageError {
    /// Older than 1.1.11, where `/usage` would have started a model turn: never asked.
    NeedsUpdate,
    SignIn,
    Offline,
    Busy,
}

/// The agy last asked for its version, its modification time, and whether it reads `/usage`.
type VersionCheck = (PathBuf, Option<std::time::SystemTime>, bool);

/// agy is asked its version again only when it changes (updated, or another one).
static VERSION_OK: std::sync::LazyLock<Mutex<Option<VersionCheck>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));

/// The usage `agy --print /usage` reports for the user's sign-in, as its JSON, read in Isle's home for agy.
pub async fn usage(program: &Path) -> Result<Value, UsageError> {
    let user = dirs::home_dir();
    if let Some(user) = &user {
        link_login(user, &home());
    }
    let read = usage_in(program, &home()).await;
    // It may have renewed its sign-in meanwhile: the user's own agy gets it (see sign_in.rs).
    if let Some(user) = &user {
        link_login(user, &home());
    }
    read
}

/// `usage`, with agy's home at `home`.
async fn usage_in(program: &Path, home: &Path) -> Result<Value, UsageError> {
    version_supports_usage(program, home).await?;
    std::fs::create_dir_all(home).map_err(|_| UsageError::Busy)?;
    write_hooks(home).map_err(|_| UsageError::Busy)?;
    let mut command = isolated(program, home);
    command
        .args([
            "--print",
            "/usage",
            "--output-format",
            "json",
            "--log-file",
            "/dev/null",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = child::spawn(&mut command).map_err(|_| UsageError::Busy)?;
    // Dropped at the timeout, the group takes agy and anything it started with it.
    match tokio::time::timeout(USAGE_TIMEOUT, read_all(child)).await {
        Ok(Ok((stdout, stderr, status))) => parse_usage(&stdout, &stderr, status.success()),
        _ => Err(UsageError::Busy),
    }
}

/// agy run in `home`, its own updates off, the user's XDG folders out of reach.
fn isolated(program: &Path, home: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(home)
        .env("HOME", home)
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "1")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_DATA_HOME")
        .env_remove("XDG_STATE_HOME")
        .env_remove("XDG_CACHE_HOME")
        .stdin(Stdio::null());
    command
}

/// Whether `agy --version` ("1.4.12", "agy 1.4.12") is 1.1.11 or newer, where `--print /usage` reads the quota
/// instead of starting a turn.
pub fn supports_usage(version: &str) -> bool {
    let token = version
        .split_whitespace()
        .map(|word| word.trim_start_matches(['v', 'V']))
        .find(|word| word.bytes().next().is_some_and(|b| b.is_ascii_digit()))
        .unwrap_or_default();
    let mut parts = token.split('.');
    let (Some(major), Some(minor), Some(patch)) = (
        parts.next().and_then(|s| s.parse::<u32>().ok()),
        parts.next().and_then(|s| s.parse::<u32>().ok()),
        parts.next().and_then(|s| s.parse::<u32>().ok()),
    ) else {
        return false;
    };
    parts.next().is_none() && (major, minor, patch) >= (1, 1, 11)
}

/// Whether this agy reads `/usage` instead of starting a turn, from `agy --version` once per installed agy.
async fn version_supports_usage(program: &Path, home: &Path) -> Result<(), UsageError> {
    let modified = std::fs::metadata(program)
        .and_then(|meta| meta.modified())
        .ok();
    {
        let asked = VERSION_OK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((path, when, ok)) = asked.as_ref()
            && path.as_path() == program
            && *when == modified
        {
            return if *ok {
                Ok(())
            } else {
                Err(UsageError::NeedsUpdate)
            };
        }
    }
    // A version that could not be read says nothing: it is asked again next time.
    let version = version_of(program, home).await.ok_or(UsageError::Busy)?;
    let ok = supports_usage(&version);
    *VERSION_OK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) =
        Some((program.to_path_buf(), modified, ok));
    if ok {
        Ok(())
    } else {
        Err(UsageError::NeedsUpdate)
    }
}

/// What `agy --version` says, if it answers in time.
async fn version_of(program: &Path, home: &Path) -> Option<String> {
    std::fs::create_dir_all(home).ok()?;
    let mut command = isolated(program, home);
    command
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = child::spawn(&mut command).ok()?;
    tokio::time::timeout(VERSION_TIMEOUT, async {
        let mut version = String::new();
        child
            .stdout
            .take()?
            .read_to_string(&mut version)
            .await
            .ok()?;
        let status = child.wait().await.ok()?;
        status.success().then_some(version)
    })
    .await
    .ok()?
}

/// All of agy's output and how it ended, both pipes read at once (it would block on a full one otherwise).
async fn read_all(mut child: Group) -> std::io::Result<(String, String, ExitStatus)> {
    let mut out = child.stdout.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
    let mut err = child.stderr.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
    let (stdout, stderr) = tokio::join!(drain(&mut out), drain(&mut err));
    let (stdout, stderr) = (stdout?, stderr?);
    let status = child.wait().await?;
    Ok((stdout, stderr, status))
}

/// Everything a pipe says.
async fn drain<P: AsyncRead + Unpin>(pipe: &mut P) -> std::io::Result<String> {
    let mut text = String::new();
    pipe.read_to_string(&mut text).await?;
    Ok(text)
}

/// What agy says when its sign-in is gone or was refused.
const SIGN_IN_WORDS: &[&str] = &[
    "not logged in",
    "authentication",
    "sign in",
    "login",
    "unauthenticated",
];
/// What agy says when the quota service could not be reached.
const OFFLINE_WORDS: &[&str] = &[
    "network",
    "dial tcp",
    "connection refused",
    "no such host",
    "context deadline exceeded",
    "timed out",
];

/// agy's usage JSON when it says SUCCESS, else why there is none: its sign-in, the network, or anything else.
fn parse_usage(stdout: &str, stderr: &str, success: bool) -> Result<Value, UsageError> {
    let json = match serde_json::from_str::<Value>(stdout).ok() {
        Some(json) if success && json["status"] == "SUCCESS" => return Ok(json),
        json => json,
    };
    let error = json.as_ref().and_then(|json| json["error"].as_str());
    let said = [stdout, stderr, error.unwrap_or_default()]
        .join("\n")
        .to_lowercase();
    if SIGN_IN_WORDS.iter().any(|words| said.contains(*words)) {
        return Err(UsageError::SignIn);
    }
    if OFFLINE_WORDS.iter().any(|words| said.contains(*words)) {
        return Err(UsageError::Offline);
    }
    Err(UsageError::Busy)
}

/// The model the user's own agy uses (`model` in its settings.json, by name, "Orchestrator (Argon)"), so
/// Isle's agy answers with it too unless Settings pick another.
pub fn user_model() -> Option<String> {
    let path = dirs::home_dir()?.join(".gemini/antigravity-cli/settings.json");
    model_in(&std::fs::read_to_string(path).ok()?)
}

/// `model` in agy's settings.json text.
fn model_in(settings: &str) -> Option<String> {
    let settings: serde_json::Value = serde_json::from_str(settings).ok()?;
    settings["model"]
        .as_str()
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .map(str::to_owned)
}

/// What `agy models` lists for this account (`id<TAB>name` lines): run in Isle's home for agy, as every
/// agy here, and asking nothing of the AI.
pub async fn models(program: &Path) -> anyhow::Result<String> {
    use tokio::io::AsyncReadExt;
    let user = dirs::home_dir();
    if let Some(user) = &user {
        link_login(user, &home());
    }
    std::fs::create_dir_all(home())?;
    let mut command = Command::new(program);
    command
        .arg("models")
        .current_dir(home())
        .env("HOME", home())
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_DATA_HOME")
        .env_remove("XDG_STATE_HOME")
        .env_remove("XDG_CACHE_HOME")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = child::spawn(&mut command).context("could not start agy")?;
    let (mut stdout, mut stderr) = (String::new(), String::new());
    let mut out = child.stdout.take().expect("piped stdout");
    let mut err = child.stderr.take().expect("piped stderr");
    let (read, _) = tokio::join!(
        out.read_to_string(&mut stdout),
        err.read_to_string(&mut stderr)
    );
    read?;
    let status = child.wait().await?;
    // It may have renewed its sign-in meanwhile: the user's own agy gets it (see sign_in.rs).
    if let Some(user) = &user {
        link_login(user, &home());
    }
    anyhow::ensure!(status.success(), "agy models failed: {}", stderr.trim());
    Ok(stdout)
}

/// Deletes the conversations last used before `today`, all of a conversation's files together.
pub fn prune(today: Date) {
    prune_in(&store(), today);
}

/// `prune` on a given store folder, so tests can use a temporary one.
fn prune_in(store: &Path, today: Date) {
    let mut last_used: HashMap<String, (Date, Vec<PathBuf>)> = HashMap::new();
    for dir in PER_CONVERSATION {
        let Ok(entries) = std::fs::read_dir(store.join(dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let id = name.split('.').next().unwrap_or_default().to_owned();
            let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else {
                continue;
            };
            let Some(day) = local_date(modified) else {
                continue;
            };
            let (latest, paths) = last_used.entry(id).or_insert((day, Vec::new()));
            *latest = (*latest).max(day);
            paths.push(entry.path());
        }
    }
    for (latest, paths) in last_used.into_values() {
        if latest < today {
            paths.iter().for_each(remove);
        }
    }
    // agy writes a log per run: those from before today go too.
    if let Ok(entries) = std::fs::read_dir(store.join("log")) {
        for entry in entries.flatten() {
            let old = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .is_ok_and(|modified| local_date(modified).is_some_and(|day| day < today));
            if old && entry.file_type().is_ok_and(|kind| kind.is_file()) {
                std::fs::remove_file(entry.path()).ok();
            }
        }
    }
}

/// Deletes the conversation `id` now.
pub fn forget(id: &str) {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return;
    }
    for dir in PER_CONVERSATION {
        if let Ok(entries) = std::fs::read_dir(store().join(dir)) {
            entries
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().starts_with(id))
                .for_each(|entry| remove(&entry.path()));
        }
    }
}

/// Deletes a conversation's file or folder, logging anything but "already gone".
fn remove(path: &PathBuf) {
    let removed = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    // Already gone (agy cleaned up itself) is what was wanted.
    if let Err(err) = removed
        && err.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("could not delete {}: {err}", path.display());
    }
}

/// Lines of agy's stderr kept to explain a failure (it prints sign-in problems there).
const STDERR_LINES: usize = 20;

impl Drop for Agy {
    // Quitting, agy may have renewed its sign-in: the user's own agy gets it (see sign_in.rs).
    fn drop(&mut self) {
        if let Some(user) = dirs::home_dir() {
            link_login(&user, &home());
        }
    }
}

/// A running agy for one voice session, read a turn at a time.
pub struct Agy {
    _child: Group,
    stdin: ChildStdin,
    events: Events<ChildStdout>,
    stderr: Arc<Mutex<VecDeque<String>>>,
    /// Set from agy's first event; a later session can resume it.
    pub conversation: Option<String>,
}

impl Agy {
    /// Starts agy in its own home with Isle's hook in `workspace`, resuming `resume` if given.
    pub(super) fn start_program(
        program: &Path,
        model: &str,
        resume: Option<&str>,
        workspace: &Path,
    ) -> anyhow::Result<Self> {
        if let Some(user) = dirs::home_dir() {
            link_login(&user, &home());
        }
        write_hooks(workspace).context("could not write agy's hooks")?;
        let mut command = Command::new(program);
        command
            .args(["--print=", "--input-format", "stream-json"])
            .args(["--output-format", "stream-json", "--disable-slash-commands"])
            .args(["--json-schema", SCHEMA]);
        if !model.is_empty() {
            command.args(["--model", model]);
        }
        if let Some(id) = resume {
            command.args(["--conversation", id]);
        }
        command
            .current_dir(workspace)
            .env("HOME", home())
            // Its own home only: folders the session moved elsewhere would lead it out of it.
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_DATA_HOME")
            .env_remove("XDG_STATE_HOME")
            .env_remove("XDG_CACHE_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = child::spawn(&mut command)
            .context("could not start agy; is the Antigravity CLI installed?")?;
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

    /// One turn; `activity` hears what agy does meanwhile ("Searching the web for …").
    pub async fn ask(
        &mut self,
        prompt: &str,
        images: &[PathBuf],
        activity: Option<&UnboundedSender<String>>,
    ) -> anyhow::Result<Answer> {
        if !images.is_empty() {
            bail!("Antigravity does not support pasted images in Isle yet");
        }
        // Only this turn's lines explain this turn's failure.
        self.stderr.lock().unwrap().clear();
        self.turn(prompt, activity).await.map_err(|err| {
            let stderr = Vec::from(self.stderr.lock().unwrap().clone()).join(" | ");
            if stderr.is_empty() {
                err
            } else {
                err.context(stderr)
            }
        })
    }

    /// Sends the prompt and reads events until the result, passing tool steps to `activity`.
    async fn turn(
        &mut self,
        prompt: &str,
        activity: Option<&UnboundedSender<String>>,
    ) -> anyhow::Result<Answer> {
        let message = serde_json::json!({"event": "user", "message": {"content": prompt}});
        // agy that stopped at once (signed out, say) still left its reason on stdout: read it then.
        let sent = self
            .stdin
            .write_all(format!("{message}\n").as_bytes())
            .await;
        let words: &[&str] = match activity {
            Some(_) => &["\"init\"", "\"result\"", "\"step_update\""],
            None => &["\"init\"", "\"result\""],
        };
        while let Some(event) = self.events.next(words).await? {
            match event["event"].as_str() {
                Some("init") => {
                    self.conversation = event["conversation_id"].as_str().map(str::to_owned);
                }
                Some("result") => return parse_result(&event["result"]),
                Some("step_update") => {
                    if let (Some(activity), Some(step)) = (activity, step(&event["step_update"])) {
                        activity.send(step).ok();
                    }
                }
                _ => {}
            }
        }
        sent.context("agy stopped")?;
        bail!("agy stopped")
    }
}

/// What a tool agy starts is doing, for the island; `None` for anything else.
fn step(update: &Value) -> Option<String> {
    if update["step_type"] != "tool" || update["state"] != "ACTIVE" {
        return None;
    }
    let args = &update["tool_info"]["parameters"];
    match update["tool_name"].as_str()? {
        "search_web" => Some(match args["query"].as_str() {
            Some(query) => format!("Searching the web for “{query}”…"),
            None => "Searching the web…".into(),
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
            Some(format!("Reading {}…", host.unwrap_or("a page")))
        }
        _ => None,
    }
}

/// The answer from agy's result event, or its error.
fn parse_result(result: &Value) -> anyhow::Result<Answer> {
    if result["status"] != "SUCCESS" {
        let error = result["error"].as_str().unwrap_or("agy failed");
        bail!("{error}");
    }
    if let Ok(answer) = Answer::deserialize(&result["structured_output"]) {
        return Ok(answer);
    }
    // No structured output: the reply as said, without actions.
    Ok(super::answer::from_text(
        result["response"].as_str().unwrap_or_default(),
    ))
}

#[cfg(test)]
mod tests {

    #[test]
    fn either_versions_sign_in_counts() {
        // Its own folder: the tests run at once, and another removes its own when done.
        let home = std::env::temp_dir().join(format!("isle-agy-signed-in-{}", std::process::id()));
        std::fs::create_dir_all(home.join(".gemini/antigravity-cli")).unwrap();
        assert!(!signed_in_at(&home));
        // agy 1.4 and later.
        std::fs::write(home.join(STANDALONE_LOGIN), "token").unwrap();
        assert!(signed_in_at(&home));
        std::fs::remove_file(home.join(STANDALONE_LOGIN)).unwrap();
        // Before.
        std::fs::write(home.join(LOGIN), "token").unwrap();
        assert!(signed_in_at(&home));
        std::fs::remove_dir_all(&home).unwrap();
    }
    use super::*;

    #[test]
    fn only_agy_1_1_11_and_newer_reads_usage() {
        // Before 1.1.11, `--print /usage` started a model turn.
        assert!(!supports_usage("1.1.10"));
        assert!(!supports_usage("1.1.11-rc.1"));
        assert!(supports_usage("1.1.11"));
        assert!(supports_usage("1.5.14"));
        assert!(supports_usage("agy 1.4.12"));
        assert!(supports_usage("v1.4.12"));
        assert!(!supports_usage(""));
        assert!(!supports_usage("1.1"));
        assert!(!supports_usage("1.2.0.1"));
    }

    #[test]
    fn tells_why_reading_usage_failed() {
        let reported = serde_json::json!({"status": "SUCCESS", "command": {"name": "usage"}});
        let text = reported.to_string();
        assert_eq!(parse_usage(&text, "", true), Ok(reported.clone()));
        // agy's own notes on stderr don't count against it.
        assert_eq!(
            parse_usage(
                &text,
                "Using keyring for authentication; network metrics disabled",
                true
            ),
            Ok(reported)
        );
        assert_eq!(parse_usage(&text, "", false), Err(UsageError::Busy));
        assert_eq!(
            parse_usage(r#"{"status":"ERROR"}"#, "", true),
            Err(UsageError::Busy)
        );
        assert_eq!(
            parse_usage("", "Error: authentication required.", false),
            Err(UsageError::SignIn)
        );
        assert_eq!(
            parse_usage(r#"{"status":"ERROR","error":"not logged in"}"#, "", false),
            Err(UsageError::SignIn)
        );
        assert_eq!(
            parse_usage("", "dial tcp: no such host", false),
            Err(UsageError::Offline)
        );
        assert_eq!(
            parse_usage("", "Error: something else", false),
            Err(UsageError::Busy)
        );
        assert_eq!(parse_usage("", "", true), Err(UsageError::Busy));
    }

    /// Runs `script` as a stand-in agy in a folder of its own, asking it for its usage. A script just written may
    /// be "busy" a moment while another test starts a process: it is tried again.
    async fn fake_agy_usage(name: &str, script: &str) -> (Result<Value, UsageError>, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("isle-agy-usage-{name}-{}", std::process::id()));
        std::fs::create_dir_all(root.join("home")).unwrap();
        let fake = root.join("agy");
        std::fs::write(&fake, script).unwrap();
        std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let mut read = Err(UsageError::Busy);
        for _ in 0..5 {
            read = usage_in(&fake, &root.join("home")).await;
            if read != Err(UsageError::Busy) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        (read, root)
    }

    #[tokio::test]
    async fn an_old_agy_is_never_asked_for_its_usage() {
        let (read, root) = fake_agy_usage(
            "old",
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 1.1.10; exit 0; fi\ntouch \"$HOME/asked\"\n",
        )
        .await;
        assert_eq!(read, Err(UsageError::NeedsUpdate));
        assert!(
            !root.join("home/asked").exists(),
            "an old agy was asked for /usage"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_new_agy_is_asked_in_isles_home_with_its_hooks() {
        let (read, root) = fake_agy_usage(
            "new",
            r#"#!/bin/sh
[ "$PWD" = "$HOME" ] && [ "$AGY_CLI_DISABLE_AUTO_UPDATE" = 1 ] || exit 2
[ -z "${XDG_CONFIG_HOME+x}${XDG_DATA_HOME+x}${XDG_STATE_HOME+x}${XDG_CACHE_HOME+x}" ] || exit 3
if [ "$1" = --version ]; then echo 'agy 1.5.14'; exit 0; fi
[ "$1 $2" = "--print /usage" ] && grep -q isle-guard .agents/hooks.json || exit 4
echo '{"status":"SUCCESS","command":{"name":"usage"}}'
"#,
        )
        .await;
        assert_eq!(
            read,
            Ok(serde_json::json!({"status": "SUCCESS", "command": {"name": "usage"}}))
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_users_model_is_read_from_agys_settings() {
        assert_eq!(
            model_in(r#"{"model": "Orchestrator (Argon)", "theme": "dark"}"#).as_deref(),
            Some("Orchestrator (Argon)")
        );
        assert_eq!(model_in(r#"{"model": " "}"#), None);
        assert_eq!(model_in("not json"), None);
    }

    #[test]
    fn prunes_whole_conversations_last_used_before_today() {
        // Not store.rs's folder of the same kind: the tests run at once.
        let store = std::env::temp_dir().join(format!("isle-agy-prune-{}", std::process::id()));
        let today = crate::clock::local_today();
        let touch = |path: &str, days_ago: u64| {
            let path = store.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            let when =
                std::time::SystemTime::now() - std::time::Duration::from_secs(days_ago * 86_400);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(when)
                .unwrap();
        };
        touch("conversations/old.db", 2);
        touch("brain/old/plan.md", 2);
        // A conversation's folder is as old as what was last written in it.
        let two_days_ago =
            std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400);
        let brain = std::fs::File::open(store.join("brain/old")).unwrap();
        brain.set_modified(two_days_ago).unwrap();
        touch("conversations/new.db", 2);
        // Its write-ahead log was used today, so the conversation is today's.
        touch("conversations/new.db-wal", 0);
        touch("log/cli-old.log", 2);
        touch("log/cli-new.log", 0);
        prune_in(&store, today);
        assert!(!store.join("log/cli-old.log").exists());
        assert!(store.join("log/cli-new.log").exists());
        assert!(!store.join("conversations/old.db").exists());
        assert!(!store.join("brain/old").exists());
        assert!(store.join("conversations/new.db").exists());
        std::fs::remove_dir_all(&store).unwrap();
    }

    /// agy signed out prints its reason and quits before reading the request; the island must say
    /// to sign in, not that agy stopped.
    #[tokio::test]
    async fn a_signed_out_agy_asks_to_sign_in() {
        let root = std::env::temp_dir().join(format!("isle-signed-out-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let fake = root.join("agy");
        std::fs::write(
            &fake,
            "#!/bin/sh\necho 'Error: authentication required.' >&2\n\
             echo '{\"event\":\"result\",\"result\":{\"status\":\"ERROR\",\"error\":\"authentication failed or timed out\"}}'\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        // A test running a program at the same moment may still hold the new script open ("Text file
        // busy") for a blink: try again then.
        let mut agy = loop {
            match Agy::start_program(&fake, "", None, &root.join("workspace")) {
                Ok(agy) => break agy,
                Err(err) if format!("{err:#}").contains("Text file busy") => {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
                Err(err) => panic!("{err:#}"),
            }
        };
        // Give it the moment to quit, as a signed-out agy does.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let err = agy.ask("hi", &[], None).await.unwrap_err();
        let failure =
            super::super::brain::explain(super::super::brain::Provider::Agy, &format!("{err:#}"));
        assert!(failure.sign_in, "{err:#}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn shares_the_users_sign_in() {
        let root = std::env::temp_dir().join(format!("isle-agy-login-{}", std::process::id()));
        let (user, isle) = (root.join("user"), root.join("isle"));
        std::fs::create_dir_all(user.join(LOGIN).parent().unwrap()).unwrap();
        // Not signed in yet: nothing to link.
        link_login(&user, &isle);
        assert!(!isle.join(LOGIN).exists());
        std::fs::write(user.join(LOGIN), "token").unwrap();
        link_login(&user, &isle);
        assert_eq!(std::fs::read_to_string(isle.join(LOGIN)).unwrap(), "token");
        // agy replaced the link with a copy older than the user's: linked again.
        std::fs::remove_file(isle.join(LOGIN)).unwrap();
        std::fs::write(isle.join(LOGIN), "stale").unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        std::fs::File::options()
            .write(true)
            .open(isle.join(LOGIN))
            .unwrap()
            .set_modified(old)
            .unwrap();
        link_login(&user, &isle);
        assert_eq!(
            std::fs::read_link(isle.join(LOGIN)).unwrap(),
            user.join(LOGIN)
        );
        assert_eq!(std::fs::read_to_string(user.join(LOGIN)).unwrap(), "token");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn tells_what_agy_does() {
        let search = serde_json::json!({"step_type": "tool", "state": "ACTIVE", "tool_name": "search_web",
            "tool_info": {"parameters": {"query": "cuaca jakarta"}}});
        assert_eq!(
            step(&search).unwrap(),
            "Searching the web for “cuaca jakarta”…"
        );
        let read = serde_json::json!({"step_type": "tool", "state": "ACTIVE", "tool_name": "read_url_content",
            "tool_info": {"parameters": {"Url": "https://www.bmkg.go.id/cuaca"}}});
        assert_eq!(step(&read).unwrap(), "Reading www.bmkg.go.id…");
        assert_eq!(
            step(&serde_json::json!({"step_type": "agent_response"})),
            None
        );
    }

    #[test]
    fn schema_and_hooks_are_valid_json() {
        serde_json::from_str::<Value>(SCHEMA).unwrap();
        let hooks: Value = serde_json::from_str(HOOKS).unwrap();
        let command = hooks["isle-guard"]["PreToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        // Run as agy runs it, with what agy sends.
        let decide = |input: &str| {
            let mut child = std::process::Command::new("sh")
                .args(["-c", command])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            use std::io::Write;
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
            let out = child.wait_with_output().unwrap();
            serde_json::from_slice::<Value>(&out.stdout).unwrap()["decision"].clone()
        };
        let call = |tool_call: &str| {
            format!(r#"{{"conversationId":"c","toolCall":{tool_call},"transcriptPath":"/t"}}"#)
        };
        assert_eq!(
            decide(&call(r#"{"args":{"query":"weather"},"name":"search_web"}"#)),
            "allow"
        );
        assert_eq!(
            decide(&call(
                r#"{"args":{"CommandLine":"ls"},"name":"run_command"}"#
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
        assert_eq!(decide(r#"{"name":"search_web"}"#), "deny");
    }

    #[test]
    fn reads_structured_output() {
        let result = serde_json::json!({"status": "SUCCESS", "response": "",
            "structured_output": {"say": "Opening Google.", "actions": [{"type": "open_url", "url": "https://google.com"}]}});
        let answer = parse_result(&result).unwrap();
        assert_eq!(answer.say, "Opening Google.");
        assert_eq!(answer.actions[0]["url"], "https://google.com");
    }

    #[test]
    fn falls_back_to_the_plain_reply() {
        let result = serde_json::json!({"status": "SUCCESS", "response": "Hi there\n"});
        assert_eq!(parse_result(&result).unwrap().say, "Hi there");
        let failed = serde_json::json!({"status": "ERROR", "error": "not signed in"});
        assert_eq!(
            parse_result(&failed).unwrap_err().to_string(),
            "not signed in"
        );
    }
}
