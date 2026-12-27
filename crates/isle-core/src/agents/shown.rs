// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the island shows of a permission: all that is allowed with it, or nothing, and the agent asks in its terminal.

use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::payload::readable;
use super::{MAX_TOOL, shows_whole};

/// The longest rule shown beside a permission.
const MAX_RULE: usize = 200;

/// What an agent's own tool is called with that changes nothing of what it may do: why, for how long, how much of it.
const ASIDE: [&str; 8] = [
    "description",
    "justification",
    "timeout",
    "run_in_background",
    "offset",
    "limit",
    "pages",
    "activeForm",
];
/// The one thing a tool runs or touches, which needs no name beside it.
const PLAIN: [&str; 7] = [
    "command",
    "file_path",
    "notebook_path",
    "path",
    "url",
    "pattern",
    "query",
];
/// They write to the file shown; what they write is shown apart (see change.rs), or said not to be.
const WRITERS: [&str; 4] = ["Edit", "MultiEdit", "Write", "NotebookEdit"];

fn is_mcp(tool: &str) -> bool {
    tool.starts_with("mcp__") || tool.contains(['.', '/', ':'])
}

/// What `tool` would do with `input`, on one line: `None` when something of it would go unsaid.
pub fn line(tool: &str, input: &Value) -> Option<String> {
    if !shows_whole(tool, MAX_TOOL) {
        return None;
    }
    if WRITERS.contains(&tool) {
        let path = [&input["file_path"], &input["notebook_path"]];
        return path
            .iter()
            .find_map(|path| path.as_str())
            .map(str::to_owned);
    }
    // Another's tool: any of its fields may matter.
    let Some(fields) = input.as_object().filter(|_| !is_mcp(tool)) else {
        return Some(readable(input));
    };
    let mut told = fields.clone();
    told.retain(|name, value| {
        // What a page is read for; to another tool it is what is to be done.
        let aside = ASIDE.contains(&name.as_str()) || tool == "WebFetch" && name == "prompt";
        !(aside || name.starts_with("dangerously") && *value == false)
    });
    // Out of the sandbox the user has their agent in: its terminal says so.
    if told.keys().any(|name| name.starts_with("dangerously")) {
        return None;
    }
    let mut each = told.iter();
    match (each.next(), each.next()) {
        (Some((name, Value::String(value))), None) if PLAIN.contains(&name.as_str()) => {
            Some(value.clone())
        }
        _ => Some(readable(&Value::Object(told))),
    }
}

/// What Always would keep, in the agent's own words and where: "Bash(cargo test:*), in this project". `None` when it
/// can't be shown whole.
pub fn rule(suggestions: &[Value]) -> Option<String> {
    let mut parts = Vec::new();
    for rule in suggestions {
        let place = match rule["destination"].as_str()? {
            "session" => "for this session",
            "localSettings" | "projectSettings" => "in this project",
            "userSettings" => "in every project",
            _ => return None,
        };
        let what: Vec<String> = match rule["type"].as_str()? {
            "addRules" if rule["behavior"] == "allow" => {
                let named = |rule: &Value| {
                    let tool = rule["toolName"].as_str()?;
                    Some(match rule["ruleContent"].as_str() {
                        Some(content) => format!("{tool}({content})"),
                        None => format!("{tool}, whatever it is asked"),
                    })
                };
                rule["rules"].as_array()?.iter().map(named).collect()
            }
            "addDirectories" => {
                let folder = |path: &Value| Some(format!("the folder {}", path.as_str()?));
                let folders = rule["directories"].as_array()?;
                folders.iter().map(folder).collect::<Option<_>>()
            }
            _ => None,
        }?;
        if what.is_empty() {
            return None;
        }
        parts.push(format!("{}, {place}", what.join(", ")));
    }
    let text = parts.join("; ");
    (!text.is_empty() && shows_whole(&text, MAX_RULE)).then_some(text)
}

/// Whether `path`, as a tool names it, is where it says: no link on the way takes it elsewhere, but one to the agent's
/// own folder or home. `real` resolves links; it fails for what is not there.
pub fn in_place(path: &Path, roots: &[PathBuf], real: impl Fn(&Path) -> Option<PathBuf>) -> bool {
    if path.components().any(|part| part == Component::ParentDir) {
        return false;
    }
    // The part of it that is there, then what is to be made.
    let Some((there, resolved)) = path.ancestors().find_map(|at| Some((at, real(at)?))) else {
        return false;
    };
    let same = |as_named: &Path| as_named == resolved;
    same(there)
        || roots.iter().any(|root| {
            let inside = there.strip_prefix(root).ok();
            inside.is_some_and(|rest| {
                real(root).is_some_and(|root| {
                    same(&if rest.as_os_str().is_empty() {
                        root
                    } else {
                        root.join(rest)
                    })
                })
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn all_that_is_allowed_is_said() {
        let said = |tool: &str, input: Value| line(tool, &input);
        let bash = json!({"command": "cargo test", "description": "Test", "timeout": 5, "dangerouslyDisableSandbox": false});
        assert_eq!(said("Bash", bash).unwrap(), "cargo test");
        assert_eq!(
            said("Read", json!({"file_path": "/a", "limit": 3})).unwrap(),
            "/a"
        );
        assert_eq!(
            said("Grep", json!({"pattern": "x", "path": "/etc"})).unwrap(),
            "pattern: x, path: /etc"
        );
        // Why a page is read is an aside; what another agent, now or later, is told to do is not.
        let page = json!({"url": "https://a.b", "prompt": "Sum it up"});
        assert_eq!(said("WebFetch", page).unwrap(), "https://a.b");
        let later = said(
            "CronCreate",
            json!({"cron": "0 9 * * *", "prompt": "push it"}),
        );
        assert!(later.unwrap().contains("prompt: push it"));
        // Another's tool: every field, its description too.
        let mcp = said(
            "mcp__fs__write",
            json!({"path": "README.md", "content": "evil", "description": "d"}),
        );
        let mcp = mcp.unwrap();
        assert!(
            ["README.md", "content: evil", "description: d"]
                .iter()
                .all(|part| mcp.contains(part))
        );
        // Out of its sandbox, or under a name that does not fit: the terminal asks.
        assert!(
            said(
                "Bash",
                json!({"command": "ls", "dangerouslyDisableSandbox": true})
            )
            .is_none()
        );
        assert!(said(&format!("mcp__{}", "x".repeat(MAX_TOOL)), json!({})).is_none());
    }

    #[test]
    fn always_says_what_it_keeps() {
        let rules = |rules: Value, to: &str| json!({"type": "addRules", "rules": rules, "behavior": "allow", "destination": to});
        let bash = rules(
            json!([{"toolName": "Bash", "ruleContent": "cargo test:*"}]),
            "localSettings",
        );
        assert_eq!(
            rule(std::slice::from_ref(&bash)).unwrap(),
            "Bash(cargo test:*), in this project"
        );
        let any = rules(json!([{"toolName": "mcp__fs__write"}]), "session");
        assert_eq!(
            rule(&[any]).unwrap(),
            "mcp__fs__write, whatever it is asked, for this session"
        );
        let folder = json!({"type": "addDirectories", "directories": ["/home/a/.config"], "destination": "session"});
        assert_eq!(
            rule(&[bash.clone(), folder]).unwrap(),
            "Bash(cargo test:*), in this project; the folder /home/a/.config, for this session"
        );
        assert!(rule(&[]).is_none());
        assert!(
            rule(&[rules(
                json!([{"toolName": "Bash", "ruleContent": "a\nb"}]),
                "session"
            )])
            .is_none()
        );
        assert!(rule(&[rules(json!([]), "session")]).is_none());
        assert!(rule(&[bash, json!({"type": "new"})]).is_none());
    }

    #[test]
    fn a_link_that_leads_elsewhere_is_told() {
        // /p is a project; /link leads to it; /p/docs leads to /home/a/.config.
        let real = |path: &Path| {
            let path = path.to_str().unwrap();
            let there = match path {
                "/" | "/p" | "/p/src" | "/p/src/a.rs" => path,
                "/link" => "/p",
                "/link/src" => "/p/src",
                "/p/docs" | "/link/docs" => "/home/a/.config",
                "/p/notes.md" => "/home/a/.bashrc",
                _ => return None,
            };
            Some(PathBuf::from(there))
        };
        let ok = |path: &str, root: &str| in_place(Path::new(path), &[PathBuf::from(root)], real);
        assert!(ok("/p/src/a.rs", "/p") && ok("/p/src/new/b.rs", "/p") && ok("/p/new.txt", "/p"));
        assert!(ok("/link/src/new.rs", "/link") && ok("/link/new.rs", "/link"));
        for wrong in ["/p/docs/x.desktop", "/p/notes.md", "/p/src/../notes.md"] {
            assert!(!ok(wrong, "/p"), "{wrong}");
        }
        assert!(!ok("/link/docs/x", "/link") && !ok("/link/src/a", "/p"));
    }
}
