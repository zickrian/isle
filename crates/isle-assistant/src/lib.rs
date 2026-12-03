// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The assistant's rules every system shares, with no process, window or bus of their own: what every AI answers
//! with (`answer`), the AIs themselves and their failures in the island's words (`provider`), how a request is
//! worded (`request`), how Claude Code's output is read (`claude`), and which models each AI's plan allows (`models`).
//! isled (Linux) and Isle for Windows both run them.

pub mod answer;
pub mod claude;
pub mod models;
pub mod provider;
pub mod request;
