// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::path::{Path, PathBuf};

use super::json_hooks::{self, Spec};
use super::version::{self, Version};
use crate::assistant::Provider;

/// The hook events Isle listens to, and what marks a hook as Isle's whichever isled it runs (isle-core's, the
/// same on Windows); a permission waits for the user's answer up to ten minutes.
pub const SPEC: Spec = isle_core::agents::hooks::CLAUDE;
/// The first Claude Code that knows every step of a session Isle listens to.
const LIVE_SINCE: Version = (2, 1, 335);

const LIVE: Spec = isle_core::agents::hooks::CLAUDE_LIVE;

/// The version of Claude Code installed, if it says.
pub fn version() -> Option<Version> {
    version::of(Provider::Claude)
}

/// The hooks to put in the settings file at `path`, for the version `found`: with each step of the sessions if `live`, unless this Claude Code
/// may not know them all (one it does not know stops it at its start with a warning).
pub fn spec(live: bool, found: Option<Version>, path: &Path) -> &'static Spec {
    if live && json_hooks::knows(found, LIVE_SINCE, path, &LIVE) {
        &LIVE
    } else {
        &SPEC
    }
}

/// Whether Isle's hooks are in the settings file.
pub fn hooked(path: &Path) -> bool {
    json_hooks::hooked(path, &SPEC)
}

/// Whether the settings file has the hooks for each step of its sessions too.
pub fn follows(path: &Path) -> bool {
    json_hooks::hooked(path, &LIVE)
}

/// Adds Isle's hooks beside the user's own, keeping a backup of the file; whether that changed it.
pub fn install(path: &Path, command: &str, spec: &Spec) -> anyhow::Result<bool> {
    json_hooks::install(path, command, spec)
}

/// Takes Isle's hooks out again; false if none were there.
pub fn remove(path: &Path) -> anyhow::Result<bool> {
    json_hooks::remove(path, &SPEC)
}

/// `$CLAUDE_CONFIG_DIR/settings.json`, else `~/.claude/settings.json`.
pub fn settings_path() -> PathBuf {
    crate::accounts::Account::usual().settings()
}

/// The settings of the user's other accounts, a file they share once and not when it is the usual one's.
pub fn other_settings() -> Vec<PathBuf> {
    let files = crate::accounts::folders();
    distinct(
        files
            .iter()
            .map(crate::accounts::Account::settings)
            .collect(),
    )
}

/// Where Isle's hooks may be, other than the usual one's: in any folder an account had, though it is one no longer.
pub fn any_settings() -> Vec<PathBuf> {
    let settings = |dir: PathBuf| dir.join("settings.json");
    let mut files = other_settings();
    files.extend(crate::accounts::any_folders().into_iter().map(settings));
    files.sort();
    files.dedup();
    files
}

/// `files` without the first and those that are the same file as an earlier one.
fn distinct(files: Vec<PathBuf>) -> Vec<PathBuf> {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut seen = Vec::new();
    let kept = files.into_iter().filter(|path| {
        let real = real(path);
        let new = !seen.contains(&real);
        seen.push(real);
        new
    });
    kept.skip(1).collect()
}

/// The command each hook runs for `ai` ("claude", "codex"): `isled` quoted for the shell it runs in.
pub fn command(isled: &str, ai: &str) -> String {
    format!("{} --agent-hook {ai}", shell_quote(isled))
}

/// Single quotes unless the path is plain, so a folder with a space still runs.
fn shell_quote(text: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._+-".contains(c);
    if !text.is_empty() && text.chars().all(plain) {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::{Value, json};

    use super::*;
    use crate::agents::file;
    use crate::agents::file::tests::scratch;
    use crate::agents::json_hooks::{add_hooks, remove_hooks};

    // A program that is there, as an installed isled would be (a hook to a missing one counts as out).
    const COMMAND: &str = "/bin/sh --agent-hook claude";

    #[test]
    fn hooks_go_in_beside_the_users_own() {
        let dir = scratch("claude-install");
        let path = dir.join("settings.json");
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
        fs::write(&path, before).unwrap();
        assert!(!hooked(&path));
        install(&path, COMMAND, &SPEC).unwrap();
        assert!(hooked(&path));
        let text = fs::read_to_string(&path).unwrap();
        let settings: Value = serde_json::from_str(&text).unwrap();
        // Keys keep their order; the user's own hook stays first.
        let keys: Vec<&String> = settings.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["model", "hooks", "env"]);
        let env: Vec<&String> = settings["env"].as_object().unwrap().keys().collect();
        assert_eq!(env, ["B", "A"]);
        assert_eq!(
            settings["hooks"]["Stop"][0]["hooks"][0]["command"],
            "notify-send done"
        );
        assert_eq!(
            settings["hooks"]["Stop"][1],
            json!({"hooks": [{"type": "command", "command": COMMAND}]})
        );
        assert_eq!(
            settings["hooks"]["Notification"][0]["hooks"][0]["command"],
            COMMAND
        );
        assert_eq!(
            settings["hooks"]["PermissionRequest"][0],
            json!({"hooks": [{"type": "command", "command": COMMAND, "timeout": 600}]})
        );
        assert!(text.contains("\n  \"model\": \"opus\",\n") && text.ends_with("}\n"));
        assert_eq!(
            fs::read_to_string(file::sibling(&path, ".isle-backup")).unwrap(),
            before
        );

        // Twice is once.
        install(&path, COMMAND, &SPEC).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text);

        // Off again: the file is as it was.
        assert!(remove(&path).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        assert!(!remove(&path).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_file_is_made_and_emptied_again() {
        let dir = scratch("claude-new");
        let path = dir.join("sub/settings.json");
        // An isled in a folder with a space, quoted in the hook; once it is gone, the hook counts as out.
        let isled = dir.join("my bin/isled");
        fs::create_dir_all(isled.parent().unwrap()).unwrap();
        fs::write(&isled, "").unwrap();
        install(&path, &command(&isled.to_string_lossy(), "claude"), &SPEC).unwrap();
        assert!(hooked(&path));
        fs::remove_file(&isled).unwrap();
        assert!(!hooked(&path));
        assert!(!file::sibling(&path, ".isle-backup").exists());
        assert!(remove(&path).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{}\n");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bad_json_is_never_written() {
        let dir = scratch("claude-bad");
        let path = dir.join("settings.json");
        fs::write(&path, "{\"model\": ").unwrap();
        let err = install(&path, COMMAND, &SPEC).unwrap_err();
        assert!(err.to_string().contains("not valid JSON"), "{err}");
        // Nothing of Isle's to take out of it.
        assert!(!remove(&path).unwrap());
        fs::write(&path, r#"{"hooks": []}"#).unwrap();
        assert!(install(&path, COMMAND, &SPEC).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"hooks": []}"#);
        assert!(!file::sibling(&path, ".isle-backup").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_moved_isled_is_followed() {
        let mut settings = json!({});
        assert!(add_hooks(&mut settings, "/old/isled --agent-hook claude", &SPEC).unwrap());
        assert!(add_hooks(&mut settings, COMMAND, &SPEC).unwrap());
        assert!(!add_hooks(&mut settings, COMMAND, &SPEC).unwrap());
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
        assert!(remove_hooks(&mut settings, &SPEC));
        assert_eq!(
            settings,
            json!({
                "hooks": {
                    "Notification": [{"hooks": [{"type": "command", "command": "mine"}]}],
                    "SessionStart": []
                }
            })
        );
        assert!(!remove_hooks(&mut settings, &SPEC));
        // A list already empty is the user's to keep.
        let mut settings = json!({"hooks": {"Stop": []}});
        assert!(!remove_hooks(&mut settings, &SPEC));
        assert_eq!(settings, json!({"hooks": {"Stop": []}}));
    }

    #[test]
    fn settings_two_accounts_share_are_written_once() {
        let dir = scratch("claude-shared");
        let path = |name: &str| dir.join(name).join("settings.json");
        for name in ["usual", "linked", "own", "none"] {
            fs::create_dir_all(dir.join(name)).unwrap();
        }
        fs::write(path("usual"), "{}").unwrap();
        fs::write(path("own"), "{}").unwrap();
        std::os::unix::fs::symlink(path("usual"), path("linked")).unwrap();
        let files = ["usual", "linked", "own", "none"].map(path).to_vec();
        assert_eq!(distinct(files), [path("own"), path("none")]);
        // Through a link, the shared file changes and the link stays.
        assert!(install(&path("linked"), COMMAND, &SPEC).unwrap());
        assert!(hooked(&path("usual")));
        assert!(path("linked").symlink_metadata().unwrap().is_symlink());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn odd_paths_are_quoted() {
        assert_eq!(
            command("/usr/bin/isled", "claude"),
            "/usr/bin/isled --agent-hook claude"
        );
        assert_eq!(
            command("/home/a b/it's/isled", "claude"),
            r"'/home/a b/it'\''s/isled' --agent-hook claude"
        );
    }
}
