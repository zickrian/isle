// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

#![cfg_attr(windows, windows_subsystem = "windows")]

// On Linux only their tests use them.
#[cfg_attr(not(windows), allow(dead_code))]
mod agents;
#[cfg_attr(not(windows), allow(dead_code))]
mod ai;
#[cfg_attr(not(windows), allow(dead_code))]
mod apps;
#[cfg_attr(not(windows), allow(dead_code))]
mod aura;
#[cfg_attr(not(windows), allow(dead_code))]
mod bar;
#[cfg_attr(not(windows), allow(dead_code))]
mod battery;
// Its gestures and forms beyond what the assistant's view and the alerts that ask use yet are kept with it, as
// bot.js has them.
#[allow(dead_code)]
mod bot;
#[cfg_attr(not(windows), allow(dead_code))]
mod calendar;
#[cfg_attr(not(windows), allow(dead_code))]
mod call;
#[cfg_attr(not(windows), allow(dead_code))]
mod cava;
#[cfg_attr(not(windows), allow(dead_code))]
mod clips;
#[cfg_attr(not(windows), allow(dead_code))]
mod clock;
#[cfg_attr(not(windows), allow(dead_code))]
mod desk;
#[cfg_attr(not(windows), allow(dead_code))]
mod devices;
#[cfg_attr(not(windows), allow(dead_code))]
mod drop_light;
#[cfg_attr(not(windows), allow(dead_code))]
mod edit;
#[cfg_attr(not(windows), allow(dead_code))]
mod fetch;
#[cfg_attr(not(windows), allow(dead_code))]
mod focus;
#[cfg_attr(not(windows), allow(dead_code))]
mod header;
#[cfg_attr(not(windows), allow(dead_code))]
mod home;
#[cfg_attr(not(windows), allow(dead_code))]
mod layout;
#[cfg_attr(not(windows), allow(dead_code))]
mod look;
#[cfg_attr(not(windows), allow(dead_code))]
mod lyrics;
#[cfg_attr(not(windows), allow(dead_code))]
mod media;
#[cfg_attr(not(windows), allow(dead_code))]
mod motion;
#[cfg_attr(not(windows), allow(dead_code))]
mod notifications;
#[cfg_attr(not(windows), allow(dead_code))]
mod osd;
#[cfg_attr(not(windows), allow(dead_code))]
mod package;
#[cfg_attr(not(windows), allow(dead_code))]
mod panel;
#[cfg_attr(not(windows), allow(dead_code))]
mod privacy;
#[cfg_attr(not(windows), allow(dead_code))]
mod push;
#[cfg_attr(not(windows), allow(dead_code))]
mod questions;
#[cfg_attr(not(windows), allow(dead_code))]
mod quick;
#[cfg_attr(not(windows), allow(dead_code))]
mod reminders;
#[cfg_attr(not(windows), allow(dead_code))]
mod report;
#[cfg_attr(not(windows), allow(dead_code))]
mod rim;
#[cfg_attr(not(windows), allow(dead_code))]
mod settings;
#[cfg_attr(not(windows), allow(dead_code))]
mod shape;
#[cfg_attr(not(windows), allow(dead_code))]
mod share;
#[cfg_attr(not(windows), allow(dead_code))]
mod shelf;
#[cfg_attr(not(windows), allow(dead_code))]
mod spring;
#[cfg_attr(not(windows), allow(dead_code))]
mod swipe;
#[cfg_attr(not(windows), allow(dead_code))]
mod system;
#[cfg_attr(not(windows), allow(dead_code))]
mod text_glow;
#[cfg_attr(not(windows), allow(dead_code))]
mod timer;
#[cfg_attr(not(windows), allow(dead_code))]
mod toast;
#[cfg_attr(not(windows), allow(dead_code))]
mod updating;
#[cfg_attr(not(windows), allow(dead_code))]
mod usage;
#[cfg_attr(not(windows), allow(dead_code))]
mod voice;
#[cfg_attr(not(windows), allow(dead_code))]
mod workspace;

#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args_os()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    match args.get(1).map(String::as_str) {
        // Run by Claude Code or Codex: their hook, and nothing of the island (win/agents/hook.rs).
        Some("--agent-hook") => win::agents::hook::run(&args[2..]),
        // Run by Antigravity while it answers Isle: Isle's word on one tool call, and nothing of the island.
        Some(ai::agy::GUARD_ARGUMENT) => ai::agy::run_guard(),
        // As Isle is uninstalled: its hooks out of the AIs' settings.
        Some("--unhook-all") => win::agents::unhook_all(),
        // Started bare by an AI that knows no arguments (its hook's stdin a pipe): nothing to do.
        None if win::agents::hook::piped_in() => {}
        _ => win::run(),
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "Isle for Windows runs on Windows 10 and 11. On Linux, Isle is the GNOME extension (see the README)."
    );
    std::process::exit(1);
}
