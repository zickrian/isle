// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Asks Super Productivity's local API. Blocking: called off the runtime's own thread.

use std::os::linux::fs::MetadataExt;
use std::sync::LazyLock;
use std::time::Duration;

use isle_core::super_productivity::answer;
use oo7::Secret;
use serde::de::DeserializeOwned;
use serde_json::Value;
use ureq::Agent;
use ureq::http::{Method, Request};

/// Where it listens, on this computer alone; it can't be changed there.
pub const PORT: u16 = 3876;
const READ: Duration = Duration::from_secs(5);
/// It gives its own window 15 s for a change.
const WRITE: Duration = Duration::from_secs(16);
/// Every open task with its notes: some thousands fit.
const MAX_ANSWER: u64 = 8 * 1024 * 1024;

/// Never through a proxy, nor on to wherever an answer points: the token goes to this computer's port and no further.
static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        // A kept connection the app has just closed would make a change that never went out look unsure.
        .max_idle_connections(0)
        .http_status_as_error(false)
        .build()
        .into()
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// It isn't running, or its API is off.
    Closed,
    /// It runs, and is still reading its data.
    Starting,
    /// It takes no such token, or there is none.
    Token,
    /// The keyring with the token is locked, or isn't there.
    Locked,
    /// No such task or project.
    Gone,
    /// A change was sent, and no word came back.
    Unsure,
    Failed,
}

/// Asks for `path` with `method`, and `body` for a change.
pub fn ask<T: DeserializeOwned>(
    port: u16,
    token: &Secret,
    method: Method,
    path: &str,
    body: Option<&Value>,
) -> Result<T, Trouble> {
    // Another user of this computer could be listening there, for the token.
    if !is_ours(port) {
        return Err(Trouble::Closed);
    }
    let token = token
        .as_str()
        .filter(|token| is_token(token))
        .ok_or(Trouble::Token)?;
    let reads = method == Method::GET;
    let request = Request::builder()
        .method(method)
        .uri(format!("http://127.0.0.1:{port}{path}"))
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .body(body.map(Value::to_string).unwrap_or_default())
        .map_err(|_| Trouble::Failed)?;
    let request = AGENT
        .configure_request(request)
        .timeout_global(Some(if reads { READ } else { WRITE }))
        .build();
    // Out of reach before a change was sent, it was not made; after, nobody knows.
    let lost = |error: ureq::Error| match error {
        ureq::Error::ConnectionFailed => Trouble::Closed,
        ureq::Error::Io(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
            Trouble::Closed
        }
        _ if reads => Trouble::Failed,
        _ => Trouble::Unsure,
    };
    let mut response = AGENT.run(request).map_err(lost)?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER)
        .read_to_string()
        .map_err(lost)?;
    let error = match answer(&text) {
        Ok(data) if (200..300).contains(&status) => return Ok(data),
        Ok(_) => None,
        Err(error) => error,
    };
    Err(match (status, error.as_deref()) {
        (401, _) => Trouble::Token,
        (404, _) => Trouble::Gone,
        (503, Some("API_DISABLED")) => Trouble::Closed,
        (503, _) => Trouble::Starting,
        // Its window took too long over a change, or answered it in words Isle doesn't know.
        (504 | 200..300, _) if !reads => Trouble::Unsure,
        _ => Trouble::Failed,
    })
}

/// Whether `token` can go in a header as it is.
fn is_token(token: &str) -> bool {
    (1..=200).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_graphic())
}

/// Whether what listens on `port` of this computer is a program of this user's.
fn is_ours(port: u16) -> bool {
    let Ok(me) = std::fs::metadata("/proc/self").map(|own| own.st_uid()) else {
        return false;
    };
    std::fs::read_to_string("/proc/net/tcp").is_ok_and(|table| listener(&table, port) == Some(me))
}

/// The user whose program listens on 127.0.0.1:`port`, from the kernel's `table`.
fn listener(table: &str, port: u16) -> Option<u32> {
    // The address as its bytes lie in memory, which differs between processors.
    let address = u32::from_ne_bytes([127, 0, 0, 1]);
    let local = format!("{address:08X}:{port:04X}");
    table.lines().skip(1).find_map(|line| {
        let mut fields = line.split_whitespace().skip(1);
        let here = fields.next()? == local;
        // 0A: listening.
        let listens = fields.nth(1)? == "0A";
        let user = fields.nth(3)?.parse().ok()?;
        (here && listens).then_some(user)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::pretend::App;
    use super::*;

    fn get(app: &App) -> Result<Value, Trouble> {
        ask(
            app.port,
            &Secret::text("good"),
            Method::GET,
            "/status",
            None,
        )
    }

    #[test]
    fn asks_with_the_token_and_reads_the_data() {
        let app = App::answering(200, r#"{"ok":true,"data":{"taskCount":2}}"#);
        assert_eq!(get(&app).unwrap(), json!({"taskCount": 2}));
        let asked = app.asked();
        assert!(asked[0].starts_with("GET /status HTTP/1.1"));
        assert!(
            asked[0]
                .to_lowercase()
                .contains("authorization: bearer good")
        );
    }

    #[test]
    fn trouble_is_told_apart() {
        for (status, code, trouble) in [
            (401, "UNAUTHORIZED", Trouble::Token),
            (404, "TASK_NOT_FOUND", Trouble::Gone),
            (503, "API_DISABLED", Trouble::Closed),
            (503, "APP_NOT_READY", Trouble::Starting),
            (500, "INTERNAL_ERROR", Trouble::Failed),
            (504, "RENDERER_TIMEOUT", Trouble::Failed),
        ] {
            let app = App::answering(
                status,
                &json!({"ok": false, "error": {"code": code}}).to_string(),
            );
            assert_eq!(get(&app), Err(trouble), "{code}");
        }
        let odd = App::answering(200, "<html>");
        assert_eq!(get(&odd), Err(Trouble::Failed));
    }

    #[test]
    fn a_change_with_no_word_back_is_unsure_and_one_never_sent_is_not() {
        let change = |port| -> Result<Value, Trouble> {
            ask(
                port,
                &Secret::text("good"),
                Method::POST,
                "/tasks",
                Some(&json!({"title": "x"})),
            )
        };
        // Hangs up on the change.
        let app = App::answering(0, "");
        assert_eq!(change(app.port), Err(Trouble::Unsure));
        assert_eq!(app.asked().len(), 1, "sent once only");
        let app = App::answering(504, r#"{"ok":false,"error":{"code":"RENDERER_TIMEOUT"}}"#);
        assert_eq!(change(app.port), Err(Trouble::Unsure));
        assert_eq!(change(1), Err(Trouble::Closed));
    }

    #[test]
    fn it_is_not_sent_on_to_another_address() {
        let other = App::answering(200, r#"{"ok":true,"data":1}"#);
        let app = App::redirecting(&format!("http://127.0.0.1:{}/status", other.port));
        assert_eq!(get(&app), Err(Trouble::Failed));
        assert!(other.asked().is_empty());
    }

    #[test]
    fn too_long_an_answer_is_refused() {
        let app = App::answering(200, &" ".repeat(MAX_ANSWER as usize + 10));
        assert_eq!(get(&app), Err(Trouble::Failed));
    }

    #[test]
    fn a_token_that_would_add_a_header_is_not_sent() {
        let app = App::answering(200, r#"{"ok":true,"data":1}"#);
        for bad in ["", "a\r\nX: y", "a b", &"a".repeat(201)] {
            let got = ask::<Value>(app.port, &Secret::text(bad), Method::GET, "/status", None);
            assert_eq!(got, Err(Trouble::Token));
        }
        assert!(app.asked().is_empty());
    }

    #[test]
    fn whose_port_it_is_comes_from_the_kernel() {
        let address = format!("{:08X}", u32::from_ne_bytes([127, 0, 0, 1]));
        let table = format!(
            "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid\n   \
             0: {address}:0F24 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1001        0 9 1\n   \
             1: {address}:0F25 00000000:0000 01 00000000:00000000 00:00000000 00000000  1000        0 9 1\n"
        );
        assert_eq!(listener(&table, 3876), Some(1001));
        assert_eq!(listener(&table, 3877), None, "not listening");
        assert_eq!(listener(&table, 1), None);
        assert_eq!(listener("", 3876), None);
    }
}
