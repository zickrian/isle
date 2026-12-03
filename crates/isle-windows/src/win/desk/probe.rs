// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! A test build's own door to the desk (the cargo feature `probe`, never in a release): `isle.exe --desk file.json`
//! does what the file asks, on a thread of its own as the assistant's worker would, writes what came of it to
//! `file.json.out`, and leaves. The file holds one of `{"act": {…}}`, `{"tool": {…}}`, `{"run": {…}}` (the command
//! is made by `desk::command` and run at once, the tester being the one who pressed Run; with `"dry": true` only
//! made, with `"stop_after": seconds` stopped then, as Stop does) or `{"names": true}`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use crate::desk;

/// Whether Isle was started to probe the desk; then it has, and Isle leaves.
pub fn asked() -> bool {
    let mut arguments = std::env::args().skip(1);
    let Some(file) = arguments
        .by_ref()
        .skip_while(|argument| argument != "--desk")
        .nth(1)
    else {
        return false;
    };
    let answer = std::thread::spawn(move || {
        let asked: Value = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str(text.trim_start_matches('\u{feff}')).ok())
            .unwrap_or(Value::Null);
        let started = std::time::Instant::now();
        let outcome = |outcome: desk::Outcome| json!({"ok": outcome.ok, "detail": outcome.detail});
        let mut answer = if !asked["act"].is_null() {
            json!({"takes": desk::takes(&asked["act"]), "outcome": outcome(super::act(&asked["act"]))})
        } else if !asked["tool"].is_null() {
            json!({"says": desk::describe(&asked["tool"]), "text": super::tool(&asked["tool"])})
        } else if !asked["run"].is_null() {
            match desk::command(&asked["run"]) {
                Ok(command) if asked["dry"] == true => {
                    json!({"title": command.title, "line": command.line, "detail": command.detail,
                    "program": command.program, "arguments": command.arguments})
                }
                Ok(command) => {
                    // The tester's Stop, pressed after `stop_after` seconds.
                    let stop = Arc::new(AtomicBool::new(false));
                    if let Some(seconds) = asked["stop_after"].as_f64() {
                        let stop = Arc::clone(&stop);
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_secs_f64(seconds));
                            stop.store(true, Ordering::Relaxed);
                        });
                    }
                    json!({"title": command.title, "line": command.line, "detail": command.detail,
                    "outcome": outcome(super::run(&command, &stop))})
                }
                Err(refused) => json!({"refused": refused}),
            }
        } else if asked["names"] == true {
            let names = super::app_names();
            // The second ask finds the list kept.
            let again = std::time::Instant::now();
            let _ = super::app_names();
            json!({"names": names, "again_ms": again.elapsed().as_millis() as u64})
        } else {
            json!({"error": "nothing asked"})
        };
        answer["ms"] = json!(started.elapsed().as_millis() as u64);
        let text = serde_json::to_string_pretty(&answer).unwrap_or_default();
        let _ = std::fs::write(format!("{file}.out"), text);
    });
    let _ = answer.join();
    true
}
