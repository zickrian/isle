// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::path::{Path, PathBuf};

use isle_core::agents::hooks::{self, Spec};
use isle_core::agents::{Event, Request};
use serde::{Deserialize, Serialize};

/// An AI whose hooks Isle puts in (Settings' "AI Agents").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Codex,
}

impl Agent {
    pub const ALL: [Agent; 2] = [Agent::Claude, Agent::Codex];

    /// As Settings and the hooks name it.
    pub fn id(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
        }
    }

    /// What the island calls it (AGENT_APPS in alerts.js).
    pub fn name(self) -> &'static str {
        app(self.id())
    }

    /// Settings' row for it (agentsFound in prefs.js).
    pub fn row(self) -> (&'static str, &'static str) {
        match self {
            Agent::Claude => (
                "Claude Code",
                "Allow, deny or always allow, and when it is done",
            ),
            Agent::Codex => (
                "Codex",
                "Allow or deny, and when it is done · in Codex, type /hooks once and allow Isle",
            ),
        }
    }

    /// Which of its hooks are Isle's: the same events and mark as isled's.
    pub fn spec(self) -> &'static Spec {
        match self {
            Agent::Claude => &hooks::CLAUDE,
            Agent::Codex => &hooks::CODEX,
        }
    }

    /// Where it keeps its settings: `%CLAUDE_CONFIG_DIR%` or `%CODEX_HOME%`, else `.claude` or `.codex` in the
    /// user's folder (as Claude Code's and Codex's documentation have it on Windows).
    pub fn home(self, env: impl Fn(&str) -> Option<String>, profile: &Path) -> PathBuf {
        let (variable, folder) = match self {
            Agent::Claude => ("CLAUDE_CONFIG_DIR", ".claude"),
            Agent::Codex => ("CODEX_HOME", ".codex"),
        };
        env(variable)
            .filter(|dir| !dir.is_empty())
            .map_or_else(|| profile.join(folder), PathBuf::from)
    }

    /// The file its hooks go in: Claude Code's settings.json, Codex's hooks.json.
    pub fn hooks_file(self, home: &Path) -> PathBuf {
        home.join(match self {
            Agent::Claude => "settings.json",
            Agent::Codex => "hooks.json",
        })
    }

    /// Its program's names on Windows: the native one, and npm's shim.
    fn programs(self) -> [&'static str; 2] {
        match self {
            Agent::Claude => ["claude.exe", "claude.cmd"],
            Agent::Codex => ["codex.exe", "codex.cmd"],
        }
    }

    /// Whether it is on this computer: its program in one of `dirs`, or its settings' folder made by its first run
    /// (an editor's extension runs the same hooks without a program on the PATH).
    pub fn found(self, dirs: &[PathBuf], home: &Path) -> bool {
        home.is_dir()
            || dirs
                .iter()
                .any(|dir| self.programs().iter().any(|name| dir.join(name).is_file()))
    }

    /// The hook it runs, for Isle at `exe` (`short`, its 8.3 name if it has one): Claude Code runs a program as it is
    /// with its arguments (no shell, so a folder with a space needs no quoting).
    pub fn hook(self, exe: &str, short: Option<&str>) -> (String, &'static [&'static str]) {
        match self {
            Agent::Claude => (exe.to_owned(), &["--agent-hook", "claude"]),
            Agent::Codex => (command_line(exe, short, "codex"), &[]),
        }
    }
}

/// `exe --agent-hook <ai>` for a Windows shell: as it is when nothing in it needs quoting, else by its 8.3 name
/// when that has nothing to quote (the user's folder with a space in it), else in double quotes (read by cmd.exe).
pub fn command_line(exe: &str, short: Option<&str>, ai: &str) -> String {
    let plain = |path: &str| {
        !path.is_empty()
            && path
                .chars()
                .all(|c| c.is_alphanumeric() || "\\:._-~".contains(c))
    };
    match [Some(exe), short]
        .into_iter()
        .flatten()
        .find(|path| plain(path))
    {
        Some(path) => format!("{path} --agent-hook {ai}"),
        None => format!("\"{exe}\" --agent-hook {ai}"),
    }
}

/// The folders Claude Code and Codex install their programs in, with those on the PATH.
pub fn program_dirs(
    path: Option<&str>,
    profile: &Path,
    roaming: Option<&Path>,
    local: Option<&Path>,
) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = path
        .map(|path| {
            path.split(';')
                .map(str::trim)
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    // Claude Code's own installer, and npm's global programs (not on the PATH Isle started with, if installed since).
    dirs.push(profile.join(".local").join("bin"));
    if let Some(roaming) = roaming {
        dirs.push(roaming.join("npm"));
    }
    // Codex's own installer (its install.ps1).
    if let Some(local) = local {
        dirs.push(
            local
                .join("Programs")
                .join("OpenAI")
                .join("Codex")
                .join("bin"),
        );
    }
    dirs
}

/// What a hook says to the running Isle, as one line of JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Said {
    /// Something to show: it needs the user, or it is done.
    Report(Event),
    /// A permission to answer: the answer comes back as an `Answer`.
    Decide(Request),
}

/// The island's answer to a `Decide`: "allow", "always", "deny", or "" (the AI asks in its terminal).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Answer {
    pub answer: String,
}

/// The most a line on the pipe may be: a request is a few hundred characters, its folder at most a thousand.
pub const MAX_LINE: usize = 64 * 1024;

/// The answers the island gives.
pub const ANSWERS: [&str; 4] = ["allow", "always", "deny", ""];

/// `value` as a line for the pipe.
pub fn line<T: Serialize>(value: &T) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(value).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

/// The pipe of the island of this user (`sid`) in this session: only they can open it.
pub fn pipe_name(sid: &str, session: u32) -> String {
    format!(r"\\.\pipe\isle-agents-{sid}-{session}")
}

// The island's words, as alerts.js has them.

/// AGENT_NAMES: what an alert calls the AI.
pub fn agent_name(provider: &str) -> &'static str {
    match provider {
        "claude" => "Claude",
        "codex" => "Codex",
        _ => "Your AI",
    }
}

/// AGENT_APPS: the AI's program.
pub fn app(provider: &str) -> &'static str {
    match provider {
        "claude" => "Claude Code",
        "codex" => "Codex",
        _ => "",
    }
}

/// The AI's icon (agentIcon), Antigravity's its own; Claude's for anything unknown.
pub fn agent_icon(provider: &str) -> &'static str {
    match provider {
        "codex" => "isle-openai",
        "agy" => "isle-agy",
        _ => "isle-claude",
    }
}

/// The AI's colour, each its own (`usage::accent`, the plans' colours on the Usage page); Claude's for anything
/// unknown, as its icon.
pub fn agent_tone(provider: &str) -> [f64; 3] {
    match provider {
        "codex" | "agy" => crate::usage::accent(provider),
        _ => crate::usage::accent("claude"),
    }
}

/// The light round an alert that asks (amber), and one that tells an agent is done (green); on glass each runs one
/// way, deep to light (ASKING_GLOW, DONE_GLOW, GLASS_ASKING_GLOW, GLASS_DONE_GLOW in alerts.js).
pub const ASKING_GLOW: [[f64; 3]; 3] = [[1.0, 0.62, 0.04], [1.0, 0.42, 0.25], [1.0, 0.8, 0.3]];
pub const DONE_GLOW: [[f64; 3]; 3] = [[0.19, 0.82, 0.35], [0.35, 0.88, 0.75], [0.7, 0.94, 0.35]];
pub const GLASS_ASKING_GLOW: [[f64; 3]; 3] =
    [[0.99, 0.48, 0.06], [0.93, 0.62, 0.07], [0.86, 0.75, 0.33]];
pub const GLASS_DONE_GLOW: [[f64; 3]; 3] =
    [[0.21, 0.64, 0.05], [0.07, 0.72, 0.45], [0.31, 0.86, 0.74]];

/// An alert's words: its title and the line under it.
#[derive(Debug, Clone, PartialEq)]
pub struct Words {
    pub title: String,
    pub subtitle: String,
}

/// An AI needs the user (`permission`, `waiting`): alerts.js's `agent`. Done is `done_words`.
pub fn event_words(event: &Event) -> Words {
    let name = agent_name(&event.provider);
    let title = match event.kind.as_str() {
        "permission" => format!("{name} needs your OK"),
        "waiting" | "paused" => format!("{name} is waiting for you"),
        "asks" => format!("{name} asks you"),
        "resumed" => format!("{name} goes on"),
        _ => format!("{name} is done"),
    };
    // Said once: the title already says it needs an OK; the tool it asks for, as a question.
    let detail = match event.kind.as_str() {
        "permission" => permission_tool(&event.message)
            .map(|tool| format!("Allow {tool}?"))
            .unwrap_or_default(),
        "waiting" | "asks" => String::new(),
        _ => event.message.trim().to_owned(),
    };
    Words {
        title,
        subtitle: joined(&[&event.project, &detail], " · "),
    }
}

/// Whether an event waits on the user (it shows longer, and rings).
pub fn waits(event: &Event) -> bool {
    matches!(
        event.kind.as_str(),
        "permission" | "waiting" | "asks" | "paused"
    )
}

/// Whether the island asks `provider`'s permissions; else each goes back at once, and the AI asks or decides itself.
pub fn asks_here(settings: &crate::settings::Settings, provider: &str) -> bool {
    match provider {
        "codex" => settings.agent_alerts_codex && settings.agent_asks_codex,
        _ => settings.agent_alerts_claude,
    }
}

/// One alert per AI session: a newer word from the same one replaces it.
pub fn event_key(event: &Event) -> String {
    let session = if event.session.is_empty() {
        &event.project
    } else {
        &event.session
    };
    format!("agent:{}:{session}", event.provider)
}

/// "Claude needs your permission to use Bash." → "Bash" (`/permission to use (.+?)\.?$/i`).
fn permission_tool(message: &str) -> Option<String> {
    const SAID: &str = "permission to use ";
    let at = message.to_ascii_lowercase().find(SAID)?;
    let rest = &message[at + SAID.len()..];
    let tool = rest
        .strip_suffix('.')
        .filter(|t| !t.is_empty())
        .unwrap_or(rest);
    (!tool.is_empty()).then(|| tool.to_owned())
}

/// An AI finished: its last words' first sentence, and where (alerts.js's `agentDone`).
pub fn done_words(event: &Event) -> Words {
    let summary = first_sentence(&event.message);
    Words {
        title: if summary.is_empty() {
            "Finished".to_owned()
        } else {
            summary
        },
        subtitle: format!(
            "{} finished",
            joined(&[&event.project, app(&event.provider)], " · ")
        ),
    }
}

/// An AI asks to run something (alerts.js's `agentAsks`): its title and line, and the command it would run.
pub fn asks_words(request: &Request) -> (Words, String) {
    let app = app(&request.provider);
    let who = if request.project.is_empty() {
        app
    } else {
        &request.project
    };
    let words = Words {
        title: format!("{who} needs permission"),
        subtitle: if request.project.is_empty() {
            String::new()
        } else {
            app.to_owned()
        },
    };
    let mut code = tool_line(&request.tool, &request.input);
    if request.always {
        code = joined(&[&code, &format!("Always keeps: {}", request.rule)], "\n");
    }
    (words, code)
}

/// What a tool call asks to do, on one line: a shell command as it is, else the tool and what it touches.
pub fn tool_line(tool: &str, input: &str) -> String {
    let line = input.split('\n').next().unwrap_or_default();
    let shell = ["bash", "shell", "exec_command", "local_shell"]
        .iter()
        .any(|name| tool.eq_ignore_ascii_case(name));
    if shell && !line.is_empty() {
        return line.to_owned();
    }
    joined(&[tool, line], " ")
}

/// Isle connected to `agent` for the first time (alerts.js's `agentConnected`).
pub fn connected_words(agent: Agent) -> Words {
    Words {
        title: format!("{} is connected", agent.name()),
        subtitle: match agent {
            Agent::Codex => "In Codex, type /hooks once and allow Isle",
            Agent::Claude => "Answer it from here when it asks",
        }
        .to_owned(),
    }
}

/// The alerts from `provider` could not be turned on (alerts.js's `agentRefused`).
pub fn refused_title(provider: &str) -> String {
    format!("Couldn\u{2019}t turn on {} alerts", agent_name(provider))
}

/// The model picked for the assistant isn't on `provider`'s plan now: its icon and words (alerts.js's
/// `modelSwitched`).
pub fn model_switched_words(
    provider: &str,
    plan: &str,
    picked: &str,
    used: &str,
) -> (&'static str, Words) {
    let name = match provider {
        "claude" => "Claude",
        "codex" => "ChatGPT",
        "agy" => "Antigravity",
        _ => "Your AI",
    };
    let icon = match provider {
        "claude" => "isle-claude",
        "codex" => "isle-openai",
        "agy" => "isle-agy",
        _ => "isle-sparkle-symbolic",
    };
    let title = if plan.is_empty() {
        format!("{picked} isn\u{2019}t available")
    } else {
        format!("{name} {plan} doesn\u{2019}t include {picked}")
    };
    (
        icon,
        Words {
            title,
            subtitle: format!("Using {used} for now"),
        },
    )
}

/// The parts that say something, joined by `with`.
fn joined(parts: &[&str], with: &str) -> String {
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(with)
}

/// Whether a window `title` names `project` as a word of its own: "isle — Terminal", not "WhatsApp" for "app"
/// (actionRules.js's `namesProject`).
pub fn names_project(title: &str, project: &str) -> bool {
    if project.is_empty() {
        return false;
    }
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    title.match_indices(project).any(|(at, _)| {
        let before = title[..at].chars().next_back();
        let after = title[at + project.len()..].chars().next();
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

/// The first sentence of an AI's last words, cut to a line's worth (alerts.js's `firstSentence`): its words first
/// (`{"say":"…"}` is that sentence), then the first line that says something, not a heading alone ("## Summary").
pub fn first_sentence(text: &str) -> String {
    let words = spoken(text);
    let lines_of = |part: &str| -> Vec<String> {
        part.split('\n')
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let line = lines_of(&without_fences(&words))
        .into_iter()
        .find(|line| !heading_or_rule(line))
        .or_else(|| lines_of(&words).into_iter().next())
        .unwrap_or_default();
    let plain = answer_plain(first_of(&line));
    let plain = plain.trim_start_matches(|c: char| c == '#' || c == '>' || c.is_whitespace());
    let plain = unmarked(&unmarked(plain, '_'), '*');
    let first = plain.trim();
    if first.chars().count() > 140 {
        let short: String = first.chars().take(139).collect();
        format!("{}…", short.trim_end())
    } else {
        first.to_owned()
    }
}

/// Format.spoken: the `say` of an answer written as `{"say":"…"}` (also fenced), else the text.
fn spoken(text: &str) -> String {
    isle_core::agents::payload::spoken(text.trim()).unwrap_or_else(|| text.to_owned())
}

/// Format.answerPlain: lines as one, a list's dash as "•", bold and code marks taken off.
fn answer_plain(text: &str) -> String {
    spoken(text)
        .split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            let bullet = trimmed
                .strip_prefix(['-', '*', '•'])
                .filter(|rest| rest.starts_with(char::is_whitespace));
            let line = match bullet {
                Some(rest) => format!("• {}", rest.trim_start()),
                None => line.to_owned(),
            };
            let line = paired(&line, "**", false);
            paired(&line, "`", true).trim().to_owned()
        })
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` with `mark`…`mark` pairs replaced by what is between them (at least a character; `plain`: none of the
/// mark inside).
fn paired(text: &str, mark: &str, plain: bool) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find(mark) {
        let inside = &rest[open + mark.len()..];
        let close = inside
            .char_indices()
            .skip(1)
            .map(|(at, _)| at)
            .find(|&at| inside[at..].starts_with(mark));
        match close {
            Some(close) if !(plain && inside[..close].contains(mark)) => {
                out.push_str(&rest[..open]);
                out.push_str(&inside[..close]);
                rest = &inside[close + mark.len()..];
            }
            _ => {
                out.push_str(&rest[..open + mark.len()]);
                rest = inside;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Fenced code (```…```, or to the end) taken out.
fn without_fences(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find("```") {
        out.push_str(&rest[..open]);
        let inside = &rest[open + 3..];
        rest = match inside.find("```") {
            Some(close) => &inside[close + 3..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// A heading alone ("## Summary") or a rule ("---", "* * *").
fn heading_or_rule(line: &str) -> bool {
    let hashes = line.chars().take_while(|&c| c == '#').count();
    let heading = (1..=6).contains(&hashes) && line[hashes..].starts_with(char::is_whitespace);
    let marks = line.chars().filter(|c| "-*_".contains(*c)).count();
    let rule = line.starts_with(['-', '*', '_'])
        && marks >= 3
        && line.chars().all(|c| "-*_".contains(c) || c.is_whitespace());
    heading || rule
}

/// Up to the first sentence's end: a ".", "!" or "?" and the space after it.
fn first_of(line: &str) -> &str {
    let mut last = None;
    for (at, c) in line.char_indices() {
        if c.is_whitespace() && matches!(last, Some('.' | '!' | '?')) {
            return &line[..at];
        }
        last = Some(c);
    }
    line
}

/// `_word_` (or `*word*`) as "word"; a name's own underscore stays ("user_id").
fn unmarked(text: &str, mark: char) -> String {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || (mark == '*' && c == '*');
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == mark && (i == 0 || !word(chars[i - 1])) {
            let close = chars[i + 1..]
                .iter()
                .position(|&c| c == mark)
                .map(|at| i + 1 + at);
            if let Some(close) = close
                && close > i + 1
                && chars.get(close + 1).is_none_or(|&c| !word(c))
            {
                out.extend(&chars[i + 1..close]);
                i = close + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// How an AI's hooks file stood (when it was last written, and its length; none while there is no such file): a hook
/// refused is tried again once this changes, the user having fixed the file.
pub type Stamp = Option<(Option<std::time::SystemTime>, u64)>;

pub fn stamp(file: &Path) -> Stamp {
    std::fs::metadata(file)
        .ok()
        .map(|file| (file.modified().ok(), file.len()))
}

/// Whether an AI's hook is put in or taken out as Isle hears of the AIs anew (`_syncAgents`, `_hookNewAgents`): at the
/// first word (`was_found` none), as its switch (`on`) says, a hook left behind going when it is off; after.
pub fn hook_now(
    was_found: Option<bool>,
    found: bool,
    hooked: bool,
    on: bool,
    refused: bool,
) -> bool {
    match was_found {
        None => (found || hooked) && hooked != on,
        Some(was) => on && found && !hooked && (!was || refused),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_hook_waits_for_its_file_to_change() {
        let dir = std::env::temp_dir().join(format!("isle-windows-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        let missing = stamp(&file);
        std::fs::write(&file, "{\"model\": \"opus\",}").unwrap();
        let refused = stamp(&file);
        assert_ne!(refused, missing);
        // Isle's own try that failed (its file beside it made and gone), or the AI's other files: not a fix.
        std::fs::write(dir.join("settings.json.isle-tmp"), "{}").unwrap();
        std::fs::remove_file(dir.join("settings.json.isle-tmp")).unwrap();
        std::fs::write(dir.join("history.jsonl"), "{}").unwrap();
        assert_eq!(stamp(&file), refused);
        // The user's fix.
        std::fs::write(&file, "{\"model\": \"opus\"}").unwrap();
        assert_ne!(stamp(&file), refused);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn codex_s_cards_have_a_switch_of_their_own() {
        use crate::settings::Settings;
        let asks = |settings: &Settings| ["claude", "codex"].map(|ai| asks_here(settings, ai));
        let on = Settings::default();
        assert_eq!(asks(&on), [true, true]);
        let off = Settings {
            agent_asks_codex: false,
            ..on.clone()
        };
        assert_eq!(asks(&off), [true, false]);
        // With Codex's alerts off, its cards are too, whatever theirs says.
        let quiet = Settings {
            agent_alerts_codex: false,
            ..on
        };
        assert_eq!(asks(&quiet), [true, false]);
    }

    #[test]
    fn a_refused_hook_is_tried_again_and_one_taken_out_by_hand_stays_out() {
        // At first, as the switch says.
        assert!(hook_now(None, true, false, true, false));
        assert!(hook_now(None, false, true, false, false));
        assert!(!hook_now(None, true, true, true, false));
        // Just installed, its switch on.
        assert!(hook_now(Some(false), true, false, true, false));
        // Taken out by hand: left out; refused: tried again; its switch off: never.
        assert!(!hook_now(Some(true), true, false, true, false));
        assert!(hook_now(Some(true), true, false, true, true));
        assert!(!hook_now(Some(true), true, false, false, true));
    }

    #[test]
    fn hooks_run_isle_as_each_ai_runs_them() {
        let exe = r"C:\Users\A B\AppData\Local\Programs\Isle\isle.exe";
        let (command, args) = Agent::Claude.hook(exe, None);
        assert_eq!(
            (command.as_str(), args),
            (exe, &["--agent-hook", "claude"][..])
        );
        let short = r"C:\Users\AB~1\AppData\Local\Programs\Isle\isle.exe";
        assert_eq!(
            Agent::Codex.hook(exe, Some(short)).0,
            format!("{short} --agent-hook codex")
        );
        assert_eq!(
            Agent::Codex.hook(exe, None).0,
            format!("\"{exe}\" --agent-hook codex")
        );
        let plain = r"C:\Users\ana\AppData\Local\Programs\Isle\isle.exe";
        assert_eq!(
            Agent::Codex.hook(plain, Some(short)).0,
            format!("{plain} --agent-hook codex")
        );
        // Isle's mark, as isled's: the same hooks are Isle's on either system.
        let entry = serde_json::json!({"command": command, "args": args});
        assert!(hooks::is_ours(&entry, Agent::Claude.spec()));
        let codex = serde_json::json!({"command": Agent::Codex.hook(exe, None).0});
        assert!(hooks::is_ours(&codex, Agent::Codex.spec()));
        assert_eq!(hooks::program(&codex), exe);
    }

    #[test]
    fn settings_are_where_each_ai_keeps_them() {
        let profile = Path::new(r"C:\Users\ana");
        let none = |_: &str| None;
        assert_eq!(
            Agent::Claude.hooks_file(&Agent::Claude.home(none, profile)),
            profile.join(".claude").join("settings.json")
        );
        assert_eq!(
            Agent::Codex.hooks_file(&Agent::Codex.home(none, profile)),
            profile.join(".codex").join("hooks.json")
        );
        let moved = |name: &str| (name == "CODEX_HOME").then(|| r"D:\codex".to_owned());
        assert_eq!(
            Agent::Codex.home(moved, profile),
            PathBuf::from(r"D:\codex")
        );
        let empty = |_: &str| Some(String::new());
        assert_eq!(Agent::Claude.home(empty, profile), profile.join(".claude"));
    }

    #[test]
    fn an_ai_is_found_by_its_program_or_its_folder() {
        let dir = std::env::temp_dir().join(format!("isle-windows-agents-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let dirs = program_dirs(Some(&format!("{};;", bin.display())), &dir, None, None);
        assert!(!Agent::Claude.found(&dirs, &dir.join(".claude")));
        std::fs::write(bin.join("claude.cmd"), "").unwrap();
        assert!(Agent::Claude.found(&dirs, &dir.join(".claude")));
        assert!(!Agent::Codex.found(&dirs, &dir.join(".codex")));
        std::fs::create_dir_all(dir.join(".codex")).unwrap();
        assert!(Agent::Codex.found(&dirs, &dir.join(".codex")));
        assert_eq!(dirs.len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn lines_on_the_pipe_read_back() {
        let said = Said::Decide(Request {
            provider: "claude".into(),
            tool: "Bash".into(),
            input: "npm test".into(),
            ..Request::default()
        });
        let bytes = line(&said);
        assert_eq!(bytes.last(), Some(&b'\n'));
        assert!(bytes.starts_with(br#"{"decide":{"#));
        assert_eq!(serde_json::from_slice::<Said>(&bytes).unwrap(), said);
        let answer: Answer = serde_json::from_str(r#"{"answer": "deny"}"#).unwrap();
        assert!(ANSWERS.contains(&answer.answer.as_str()));
        assert_eq!(
            pipe_name("S-1-5-21-1", 2),
            r"\\.\pipe\isle-agents-S-1-5-21-1-2"
        );
    }

    fn event(kind: &str, message: &str) -> Event {
        Event {
            provider: "claude".into(),
            kind: kind.into(),
            project: "isle".into(),
            message: message.into(),
            session: "s1".into(),
            ..Event::default()
        }
    }

    #[test]
    fn alerts_say_what_gnome_s_say() {
        let asked = event_words(&event(
            "permission",
            "Claude needs your permission to use Bash.",
        ));
        assert_eq!(asked.title, "Claude needs your OK");
        assert_eq!(asked.subtitle, "isle · Allow Bash?");
        let waiting = event_words(&event("waiting", "Claude is waiting for your input"));
        assert_eq!(
            (waiting.title.as_str(), waiting.subtitle.as_str()),
            ("Claude is waiting for you", "isle")
        );
        assert_eq!(event_key(&event("waiting", "")), "agent:claude:s1");
        let done = done_words(&event("done", "Fixed the build. Then more."));
        assert_eq!(
            (done.title.as_str(), done.subtitle.as_str()),
            ("Fixed the build.", "isle · Claude Code finished")
        );
        assert_eq!(done_words(&event("done", "")).title, "Finished");
        let request = Request {
            provider: "codex".into(),
            tool: "shell".into(),
            input: "cargo test".into(),
            ..Request::default()
        };
        let (words, code) = asks_words(&request);
        assert_eq!(
            (words.title.as_str(), words.subtitle.as_str(), code.as_str()),
            ("Codex needs permission", "", "cargo test")
        );
        let kept = Request {
            always: true,
            rule: "Bash(cargo test:*), in this project".into(),
            ..request
        };
        assert_eq!(
            asks_words(&kept).1,
            "cargo test\nAlways keeps: Bash(cargo test:*), in this project"
        );
        assert_eq!(tool_line("Edit", "src/main.rs"), "Edit src/main.rs");
        assert_eq!(tool_line("Bash", ""), "Bash");
        assert_eq!(
            connected_words(Agent::Codex).subtitle,
            "In Codex, type /hooks once and allow Isle"
        );
        assert_eq!(refused_title("codex"), "Couldn’t turn on Codex alerts");
        let (icon, switched) = model_switched_words("codex", "Plus", "o5", "o4");
        assert_eq!(icon, "isle-openai");
        assert_eq!(switched.title, "ChatGPT Plus doesn’t include o5");
        assert_eq!(
            model_switched_words("claude", "", "M", "N").1.title,
            "M isn’t available"
        );
        // Antigravity in its own mark and colour, never Claude's or the sparkle.
        assert_eq!(model_switched_words("agy", "Pro", "M", "N").0, "isle-agy");
        assert_eq!(agent_icon("agy"), "isle-agy");
        assert_eq!(agent_tone("agy"), crate::usage::accent("agy"));
        assert_eq!(agent_tone("someone"), crate::usage::accent("claude"));
    }

    #[test]
    fn the_first_sentence_is_read_plainly() {
        assert_eq!(
            first_sentence("## Summary\n\n**Fixed** the `user_id` bug. And more."),
            "Fixed the user_id bug."
        );
        assert_eq!(first_sentence("{\"say\": \"Done! Next.\"}"), "Done!");
        assert_eq!(first_sentence("```\ncode\n```\n> _All_ good"), "All good");
        assert_eq!(first_sentence("- a *list* item"), "• a list item");
        assert_eq!(first_sentence("---"), "---");
        assert_eq!(first_sentence(""), "");
        let long = first_sentence(&"word ".repeat(60));
        assert!(long.chars().count() == 140 && long.ends_with('…'));
    }

    #[test]
    fn a_window_names_a_project_as_a_word() {
        assert!(names_project("isle — Terminal", "isle"));
        assert!(names_project("C:\\code\\isle", "isle"));
        assert!(!names_project("WhatsApp", "app"));
        assert!(!names_project("isle-site", "isle"));
        assert!(!names_project("anything", ""));
    }
}
