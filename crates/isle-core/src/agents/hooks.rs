// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::fmt;
use std::path::Path;

use serde_json::{Map, Value, json};

/// Which hooks are Isle's: the events with the time (s) each may take, those it only listens to (the agent does
/// not wait for them), the mark in their command, and events it uses only with others of these, or no longer:
/// their hooks go as this is put in, and when it is turned off.
pub struct Spec {
    pub events: &'static [(&'static str, Option<u64>)],
    pub quiet: &'static [&'static str],
    pub mark: &'static str,
    pub retired: &'static [&'static str],
}

/// Claude Code: `PermissionRequest` (its permission prompt, answered from the island), `Notification` (it waits
/// for the user) and `Stop` (done); a permission waits for the user's answer up to ten minutes.
pub const CLAUDE: Spec = Spec {
    events: &[
        ("PermissionRequest", Some(600)),
        ("Notification", None),
        ("Stop", None),
    ],
    quiet: &[],
    mark: "--agent-hook claude",
    retired: CLAUDE_STEPS,
};

/// Claude Code's steps in a session. One a Claude Code does not know stops it at its start with a warning, so
/// these go only in one new enough (see isled's agents/version.rs).
const CLAUDE_STEPS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "SubagentStart",
    "SubagentStop",
    "TaskCreated",
    "TaskCompleted",
    "PreCompact",
    "PostCompact",
    "StopFailure",
    "Interrupt",
    "SessionEnd",
];

/// `CLAUDE`, and each step of its sessions.
pub const CLAUDE_LIVE: Spec = Spec {
    quiet: CLAUDE_STEPS,
    retired: &[],
    ..CLAUDE
};

/// Codex: approvals and done; an approval waits for the user's answer up to ten minutes.
pub const CODEX: Spec = Spec {
    events: &[("PermissionRequest", Some(600)), ("Stop", None)],
    quiet: &[],
    mark: "--agent-hook codex",
    retired: CODEX_STEPS,
};

const CODEX_STEPS: &[&str] = &[
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "SubagentStart",
    "SubagentStop",
    "PreCompact",
    "PostCompact",
    "Interrupt",
    "SessionEnd",
];

/// `CODEX`, and each step of its sessions. Codex has the user trust each hook by its exact words, so those of
/// `CODEX` are the same here.
pub const CODEX_LIVE: Spec = Spec {
    quiet: CODEX_STEPS,
    retired: &[],
    ..CODEX
};

impl Spec {
    /// Every hook to put in: its event, the time (s) it may take, and whether the agent goes on without it.
    fn wanted(&self) -> impl Iterator<Item = (&'static str, Option<u64>, bool)> {
        let asked = self
            .events
            .iter()
            .map(|(event, timeout)| (*event, *timeout, false));
        asked.chain(self.quiet.iter().map(|event| (*event, None, true)))
    }
}

/// The hook Isle puts in: the command, run by the AI's shell (`args` empty), or a program run as it is with
/// `args` (Claude Code's exec form: no shell, so a path with spaces needs no quoting).
#[derive(Debug, Clone, Copy)]
pub struct Hook<'a> {
    pub command: &'a str,
    pub args: &'a [&'a str],
}

impl<'a> Hook<'a> {
    /// A command line for the AI's shell.
    pub fn shell(command: &'a str) -> Self {
        Self { command, args: &[] }
    }

    /// The hook's entry, with the time it may take, or run beside the agent (`quiet`).
    fn entry(&self, timeout: Option<u64>, quiet: bool) -> Value {
        let mut wanted = json!({"type": "command", "command": self.command});
        if !self.args.is_empty() {
            wanted["args"] = json!(self.args);
        }
        if let Some(timeout) = timeout {
            wanted["timeout"] = json!(timeout);
        }
        if quiet {
            wanted["async"] = json!(true);
        }
        wanted
    }
}

/// A settings file of the wrong shape: said in the words `agents::refusal` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake(String);

impl fmt::Display for Mistake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Mistake {}

/// The file's JSON; a missing or empty file is an empty object.
pub fn parse(text: Option<&str>) -> Result<Value, serde_json::Error> {
    match text {
        Some(text) if !text.trim().is_empty() => serde_json::from_str(text),
        _ => Ok(json!({})),
    }
}

/// Written as the AIs write it: two spaces, and the old file's final newline.
pub fn render(settings: &Value, old: Option<&str>) -> Result<String, serde_json::Error> {
    let mut text = serde_json::to_string_pretty(settings)?;
    if old.is_none_or(|old| old.ends_with('\n')) {
        text.push('\n');
    }
    Ok(text)
}

/// Whether all of Isle's hooks of `spec` are in the file's `text` (none: no file).
pub fn hooked_in(text: Option<&str>, spec: &Spec) -> bool {
    text.and_then(|text| serde_json::from_str::<Value>(text).ok())
        .is_some_and(|settings| has_hooks(&settings, spec))
}

/// Isle's hooks end in its mark, or have just that as their arguments (exec form); one of the user's that only
/// mentions it is theirs.
pub fn is_ours(hook: &Value, spec: &Spec) -> bool {
    let in_command = hook["command"]
        .as_str()
        .is_some_and(|c| c.trim_end().ends_with(spec.mark));
    let in_args = hook["args"].as_array().is_some_and(|args| {
        let words: Vec<&str> = args.iter().filter_map(Value::as_str).collect();
        words.join(" ") == spec.mark
    });
    in_command || in_args
}

/// Every hook listed under `event`, whatever its matcher.
fn hooks_of<'a>(settings: &'a Value, event: &str) -> impl Iterator<Item = &'a Value> {
    settings["hooks"][event]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["hooks"].as_array())
        .flatten()
}

/// Every event has Isle's hook, with the right timeout and a program still there.
pub fn has_hooks(settings: &Value, spec: &Spec) -> bool {
    spec.wanted().all(|(event, timeout, quiet)| {
        hooks_of(settings, event).any(|hook| {
            is_ours(hook, spec)
                && hook["timeout"].as_u64() == timeout
                && hook["async"].as_bool().unwrap_or(false) == quiet
                && runs_something(hook)
        })
    })
}

/// The program a hook runs: exec form's command as it is; else the command line's first word, or the first
/// quoted one ('…' as a POSIX shell quotes it, "…" as Windows' do).
pub fn program(hook: &Value) -> &str {
    let command = hook["command"].as_str().unwrap_or_default();
    if hook["args"].is_array() {
        return command;
    }
    if let Some(quoted) = command.strip_prefix('\'') {
        return quoted.split('\'').next().unwrap_or_default();
    }
    if let Some(quoted) = command.strip_prefix('"') {
        return quoted.split('"').next().unwrap_or_default();
    }
    command.split_whitespace().next().unwrap_or_default()
}

/// Whether the program a hook runs is still there (not moved by a reinstall): else it is put in again.
fn runs_something(hook: &Value) -> bool {
    Path::new(program(hook)).is_file()
}

/// Puts `hook` in for every event of `spec` (or points Isle's at it); whether anything changed.
pub fn add_hooks(settings: &mut Value, hook: &Hook, spec: &Spec) -> Result<bool, Mistake> {
    let Some(settings) = settings.as_object_mut() else {
        return Err(Mistake("the settings are not a JSON object".into()));
    };
    let Some(hooks) = settings
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
    else {
        return Err(Mistake("`hooks` is not a JSON object".into()));
    };
    let mut changed = false;
    for event in spec.retired {
        changed |= take_out(hooks, event, spec);
    }
    for (event, timeout, quiet) in spec.wanted() {
        let Some(list) = hooks
            .entry(event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
        else {
            return Err(Mistake(format!("`hooks.{event}` is not a list")));
        };
        let ours = list
            .iter_mut()
            .filter_map(|entry| entry.get_mut("hooks").and_then(Value::as_array_mut))
            .flatten()
            .find(|each| is_ours(each, spec));
        let wanted = hook.entry(timeout, quiet);
        match ours {
            Some(found)
                if found["command"] == wanted["command"]
                    && found["args"] == wanted["args"]
                    && found["async"] == wanted["async"]
                    && found["timeout"].as_u64() == timeout => {}
            // Kept, but run by this program (an older one may be gone), with the time it may take.
            Some(found) => {
                *found = wanted;
                changed = true;
            }
            None => {
                list.push(json!({"hooks": [wanted]}));
                changed = true;
            }
        }
    }
    Ok(changed)
}

/// Whether anything changed. Only lists Isle emptied go, with `hooks` if that empties it.
pub fn remove_hooks(settings: &mut Value, spec: &Spec) -> bool {
    let Some(settings) = settings.as_object_mut() else {
        return false;
    };
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
        return false;
    };
    let mut removed = false;
    // Every event Isle ever used, so one it no longer uses goes too.
    for event in spec
        .events
        .iter()
        .map(|(event, _)| *event)
        .chain(spec.quiet.iter().chain(spec.retired).copied())
    {
        removed |= take_out(hooks, event, spec);
    }
    if removed && hooks.is_empty() {
        settings.shift_remove("hooks");
    }
    removed
}

/// Takes Isle's hooks out of `event`'s list, and the list if that empties it; whether there were any.
fn take_out(hooks: &mut Map<String, Value>, event: &str, spec: &Spec) -> bool {
    let Some(list) = hooks.get_mut(event).and_then(Value::as_array_mut) else {
        return false;
    };
    let mut found = false;
    list.retain_mut(|entry| {
        let Some(inner) = entry.get_mut("hooks").and_then(Value::as_array_mut) else {
            return true;
        };
        let count = inner.len();
        inner.retain(|hook| !is_ours(hook, spec));
        found |= inner.len() < count;
        !(inner.is_empty() && count > 0)
    });
    if found && list.is_empty() {
        hooks.shift_remove(event);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    // A program that is there, as an installed isled would be (a hook to a missing one counts as out).
    const COMMAND: &str = "/bin/sh --agent-hook claude";

    #[test]
    fn hooks_go_in_beside_the_users_own_keeping_their_order() {
        let before = r#"{
  "model": "opus",
  "hooks": {
    "Stop": [
      {
        "matcher": "",
        "hooks": [
          {
            "type": "command",
            "command": "notify-send done"
          }
        ]
      }
    ],
    "PreToolUse": []
  },
  "env": {
    "B": "1",
    "A": "2"
  }
}
"#;
        let mut settings = parse(Some(before)).unwrap();
        assert!(!has_hooks(&settings, &CLAUDE));
        assert!(add_hooks(&mut settings, &Hook::shell(COMMAND), &CLAUDE).unwrap());
        #[cfg(unix)]
        assert!(has_hooks(&settings, &CLAUDE));
        let keys: Vec<&String> = settings.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["model", "hooks", "env"]);
        let env: Vec<&String> = settings["env"].as_object().unwrap().keys().collect();
        assert_eq!(env, ["B", "A"]);
        assert_eq!(
            settings["hooks"]["Stop"][1],
            json!({"hooks": [{"type": "command", "command": COMMAND}]})
        );
        assert_eq!(
            settings["hooks"]["PermissionRequest"][0],
            json!({"hooks": [{"type": "command", "command": COMMAND, "timeout": 600}]})
        );
        let text = render(&settings, Some(before)).unwrap();
        assert!(text.contains("\n  \"model\": \"opus\",\n") && text.ends_with("}\n"));
        // Twice is once; off again, the file is as it was.
        assert!(!add_hooks(&mut settings, &Hook::shell(COMMAND), &CLAUDE).unwrap());
        assert!(remove_hooks(&mut settings, &CLAUDE));
        assert_eq!(render(&settings, Some(before)).unwrap(), before);
        assert!(!remove_hooks(&mut settings, &CLAUDE));
    }

    #[test]
    fn a_sessions_steps_go_in_beside_the_others_and_out_alone() {
        let mine = json!([{"hooks": [{"type": "command", "command": "mine"}]}]);
        let mut settings = json!({"hooks": {"PreToolUse": mine}});
        add_hooks(&mut settings, &Hook::shell(COMMAND), &CLAUDE).unwrap();
        let before = settings.clone();
        assert!(add_hooks(&mut settings, &Hook::shell(COMMAND), &CLAUDE_LIVE).unwrap());
        let ours = &settings["hooks"]["PreToolUse"][1]["hooks"][0];
        assert_eq!(
            *ours,
            json!({"type": "command", "command": COMMAND, "async": true})
        );
        // Codex trusts each hook by its exact words: those there before are as they were.
        let asks = &settings["hooks"]["PermissionRequest"];
        assert_eq!(*asks, before["hooks"]["PermissionRequest"]);
        #[cfg(unix)]
        assert!(has_hooks(&settings, &CLAUDE_LIVE) && has_hooks(&settings, &CLAUDE));
        assert!(!add_hooks(&mut settings, &Hook::shell(COMMAND), &CLAUDE_LIVE).unwrap());
        // Live sessions off: only those go.
        assert!(add_hooks(&mut settings, &Hook::shell(COMMAND), &CLAUDE).unwrap());
        assert_eq!(settings, before);
        // All off, from either: the user's own stay.
        add_hooks(&mut settings, &Hook::shell(COMMAND), &CLAUDE_LIVE).unwrap();
        assert!(remove_hooks(&mut settings, &CLAUDE));
        assert_eq!(settings, json!({"hooks": {"PreToolUse": mine}}));
    }

    #[test]
    fn a_program_run_as_it_is_takes_its_arguments() {
        let exe = r"C:\Users\A B\AppData\Local\Programs\Isle\isle.exe";
        let hook = Hook {
            command: exe,
            args: &["--agent-hook", "claude"],
        };
        let mut settings = json!({});
        assert!(add_hooks(&mut settings, &hook, &CLAUDE).unwrap());
        let entry = &settings["hooks"]["PermissionRequest"][0]["hooks"][0];
        assert_eq!(
            *entry,
            json!({"type": "command", "command": exe, "args": ["--agent-hook", "claude"], "timeout": 600})
        );
        assert!(is_ours(entry, &CLAUDE) && !is_ours(entry, &CODEX));
        let theirs = json!({"type": "command", "command": "log 'ran --agent-hook claude' >> ~/a"});
        assert!(!is_ours(&theirs, &CLAUDE));
        assert_eq!(program(entry), exe);
        assert!(!add_hooks(&mut settings, &hook, &CLAUDE).unwrap());
        // The same program moved to a shell's command line: pointed at it again.
        assert!(add_hooks(&mut settings, &Hook::shell(COMMAND), &CLAUDE).unwrap());
        assert!(settings["hooks"]["Stop"][0]["hooks"][0]["args"].is_null());
        assert!(remove_hooks(&mut settings, &CLAUDE));
        assert_eq!(settings, json!({}));
    }

    #[test]
    fn programs_are_read_as_their_shells_quote_them() {
        let read = |command: &str| program(&json!({"command": command})).to_owned();
        assert_eq!(read("/usr/bin/isled --agent-hook claude"), "/usr/bin/isled");
        assert_eq!(
            read("'/home/a b/isled' --agent-hook claude"),
            "/home/a b/isled"
        );
        assert_eq!(
            read(r#""C:\Users\A B\isle.exe" --agent-hook codex"#),
            r"C:\Users\A B\isle.exe"
        );
        assert_eq!(read(""), "");
    }

    #[test]
    fn files_of_the_wrong_shape_are_refused() {
        for broken in [
            json!([]),
            json!({"hooks": 1}),
            json!({"hooks": {"Stop": 1}}),
        ] {
            let err = add_hooks(&mut broken.clone(), &Hook::shell("isled"), &CODEX).unwrap_err();
            let said = crate::agents::refusal("Codex", &err.to_string());
            assert!(said.contains("settings file has a mistake"), "{said}");
        }
        assert!(parse(Some("{\"model\": ")).is_err());
        assert_eq!(parse(Some("  \n")).unwrap(), json!({}));
        assert_eq!(parse(None).unwrap(), json!({}));
    }

    #[test]
    fn a_moved_program_is_followed() {
        let mut settings = json!({});
        assert!(
            add_hooks(
                &mut settings,
                &Hook::shell("/old/isled --agent-hook claude"),
                &CLAUDE
            )
            .unwrap()
        );
        assert!(add_hooks(&mut settings, &Hook::shell(COMMAND), &CLAUDE).unwrap());
        assert!(!add_hooks(&mut settings, &Hook::shell(COMMAND), &CLAUDE).unwrap());
        assert_eq!(settings["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert_eq!(settings["hooks"]["Stop"][0]["hooks"][0]["command"], COMMAND);
    }

    #[test]
    fn only_isles_hooks_are_removed() {
        let mut settings = json!({
            "hooks": {
                "Notification": [
                    {"hooks": [
                        {"type": "command", "command": "mine"},
                        {"type": "command", "command": COMMAND}
                    ]}
                ],
                "Stop": [{"hooks": [{"type": "command", "command": COMMAND}]}],
                "SessionStart": []
            }
        });
        assert!(remove_hooks(&mut settings, &CLAUDE));
        assert_eq!(
            settings,
            json!({
                "hooks": {
                    "Notification": [{"hooks": [{"type": "command", "command": "mine"}]}],
                    "SessionStart": []
                }
            })
        );
        assert!(!remove_hooks(&mut settings, &CLAUDE));
        // A list already empty is the user's to keep.
        let mut settings = json!({"hooks": {"Stop": []}});
        assert!(!remove_hooks(&mut settings, &CLAUDE));
        assert_eq!(settings, json!({"hooks": {"Stop": []}}));
    }
}
