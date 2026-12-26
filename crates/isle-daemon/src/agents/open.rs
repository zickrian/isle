// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The sessions of Claude Code open before Isle followed them: their hooks tell of them only once they do something.
//! Claude Code itself lists them for scripts (`claude agents --json`).

use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use isle_core::agents::account;
use isle_core::agents::session::Origin;
use isle_core::agents::signal::Signal;
use log::debug;
use serde::Deserialize;
use tokio::process::Command;

use super::claude;
use super::hook::ancestors_from;
use super::live::{Live, Sent, now, space};
use crate::accounts::Account;
use crate::assistant::{Installed, Provider};

/// One slower than this to list them is left.
const TIMEOUT: Duration = Duration::from_secs(5);

/// One of the list; what else it says of it is left.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    session_id: String,
    #[serde(default)]
    pid: Option<u32>,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    status: String,
}

/// Has `live` know of the sessions open now on each account whose hooks are in.
pub async fn tell(live: Arc<Live>) {
    let Some(program) = Provider::Claude.program() else {
        return;
    };
    let accounts = tokio::task::spawn_blocking(|| {
        let mut accounts = crate::accounts::folders();
        accounts.retain(|account| claude::follows(&account.settings()));
        accounts
    });
    for account in accounts.await.unwrap_or_default() {
        let at = now();
        let listed = list(&program, &account).await;
        for one in listed.unwrap_or_default() {
            if let Some(sent) = sent(one, &account.dir, at) {
                live.opened(sent);
            }
        }
    }
}

async fn list(program: &Path, account: &Account) -> Option<Vec<Listed>> {
    let mut command = Command::new(program);
    command.args(["agents", "--json"]);
    // The usual one is as Claude Code finds it by itself.
    if !account.name.is_empty() {
        command.env("CLAUDE_CONFIG_DIR", &account.dir);
    }
    command
        .env("DISABLE_AUTOUPDATER", "1")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(TIMEOUT, command.output()).await;
    let output = output.ok()?.ok().filter(|output| output.status.success())?;
    serde_json::from_slice(&output.stdout)
        .inspect_err(|err| debug!("could not read Claude Code's sessions: {err}"))
        .ok()
}

/// `one`, as its hook would tell of it; `None` for one nobody is at (in the background, or a program's).
fn sent(one: Listed, folder: &Path, at: u64) -> Option<Sent> {
    let pid = one.pid.filter(|_| one.kind == "interactive")?;
    let environ = std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    let (entry, host) = started_by(&environ);
    if entry.starts_with("sdk") {
        return None;
    }
    let project = Path::new(&one.cwd).file_name();
    let project = project.map_or(String::new(), |name| name.to_string_lossy().into_owned());
    let in_app = entry == "claude-desktop";
    let usual = dirs::home_dir().unwrap_or_default().join(".claude");
    let from = Origin {
        provider: "claude".into(),
        account: account::of(Some(folder), &usual),
        session: one.session_id,
        title: if made_up(&one.name, &project) {
            String::new()
        } else {
            one.name
        },
        project,
        pids: ancestors_from(pid),
        in_app,
        host: if in_app { host } else { String::new() },
        at,
        ..Origin::default()
    };
    Some(Sent {
        from: from.checked().ok()?,
        signal: if one.status == "busy" {
            Signal::Prompted
        } else {
            Signal::Started
        },
        agent: Some(pid),
        space: space(),
        woken: true,
    })
}

/// What started an agent, and its session's id there, in its `environ`: these two, and no other of it is looked at.
fn started_by(environ: &[u8]) -> (String, String) {
    let of = |name: &str| {
        let mut all = environ.split(|&byte| byte == 0);
        let value = all.find_map(|one| one.strip_prefix(name.as_bytes())?.strip_prefix(b"="));
        String::from_utf8_lossy(value.unwrap_or_default()).into_owned()
    };
    (
        of("CLAUDE_CODE_ENTRYPOINT"),
        of("CLAUDE_CODE_HOST_SESSION_ID"),
    )
}

/// Whether `name` is the one Claude Code gives a session with no title: its folder's, and two digits ("isle-e3").
fn made_up(name: &str, project: &str) -> bool {
    let rest = name
        .rsplit_once('-')
        .filter(|(start, _)| start.eq_ignore_ascii_case(project) || project.is_empty());
    rest.is_some_and(|(_, end)| end.len() == 2 && end.chars().all(|c| c.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(json: &str) -> Vec<Listed> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn those_somebody_is_at_are_told_as_their_hooks_would() {
        let me = std::process::id();
        let json = format!(
            r#"[{{"id":"x","cwd":"/w/isle","kind":"background","sessionId":"b","name":"n","state":"blocked"}},
            {{"pid":{me},"cwd":"/w/isle","kind":"interactive","startedAt":5,"sessionId":"a","name":"Fix it","status":"busy"}},
            {{"pid":{me},"cwd":"/w/isle","kind":"interactive","sessionId":"c","name":"isle-e3","status":"idle"}}]"#
        );
        let folder = dirs::home_dir().unwrap().join(".claude-work");
        let told: Vec<Sent> = listed(&json)
            .into_iter()
            .filter_map(|one| sent(one, &folder, 9))
            .collect();
        let [busy, idle] = told.as_slice() else {
            panic!("{}", told.len());
        };
        assert_eq!(busy.from.account, "work");
        assert_eq!(
            (busy.from.title.as_str(), busy.from.project.as_str()),
            ("Fix it", "isle")
        );
        assert_eq!((busy.agent, busy.from.pids[0]), (Some(me), me));
        assert_eq!(busy.signal, Signal::Prompted);
        assert_eq!(
            (idle.from.title.as_str(), &idle.signal),
            ("", &Signal::Started)
        );
    }

    #[test]
    fn only_what_started_it_is_read_of_its_surroundings() {
        let environ = b"KEY=secret\0CLAUDE_CODE_ENTRYPOINT=claude-desktop\0CLAUDE_CODE_HOST_SESSION_ID=local_1\0";
        assert_eq!(
            started_by(environ),
            ("claude-desktop".into(), "local_1".into())
        );
        assert_eq!(started_by(b""), (String::new(), String::new()));
    }

    #[test]
    fn a_name_made_up_from_the_folder_is_no_title() {
        assert!(made_up("isle-e3", "isle"));
        assert!(!made_up("isle-core", "isle") && !made_up("Fix-e3", "isle"));
    }
}
