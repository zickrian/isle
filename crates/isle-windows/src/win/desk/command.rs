// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The commands the assistant may run once the user pressed Run (`desk::command` says which: winget for one named
//! package, restart, shut down, sleep), and the terminal it opens with a command typed for the user to run
//! themselves. A command is a program in Windows' own place started with its arguments as they are, never a line
//! a shell reads; what it prints is followed to its end, and it can be stopped.

use std::os::windows::process::CommandExt;
use std::sync::atomic::AtomicBool;

use windows::Win32::Foundation::{CloseHandle, ERROR_NOT_ALL_ASSIGNED, GetLastError, HANDLE};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::{capture, program, system_dir};
use crate::desk::{self, Command, Outcome};

/// A command may take this long (a large app's download and setup); then it is stopped.
const MOST_SECONDS: u64 = 30 * 60;
/// The end of what a command printed, as the AI gets it.
const MOST_TOLD: usize = 2500;
/// The terminal is a console of its own.
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// Runs `command` to its end, or until `stop` is set.
pub fn run(command: &Command, stop: &AtomicBool) -> Outcome {
    if command.program == desk::SLEEP {
        // Returns once the PC wakes again.
        return if may_shut_down() && unsafe { SetSuspendState(false, false, false) } {
            Outcome::done("This PC slept, and is awake again.")
        } else {
            Outcome::failed(
                "Windows would not put this PC to sleep from an app (a PC with modern standby sleeps only from \
                 Start > Power > Sleep, or its power button).",
            )
        };
    }
    let Some(path) = program(&command.program) else {
        return Outcome::failed(if command.program == desk::WINGET {
            "winget is not on this PC: it comes with App Installer from the Microsoft Store."
                .to_owned()
        } else {
            format!("{} is not on this PC.", command.program)
        });
    };
    let mut ran = capture(&path, &command.arguments, MOST_SECONDS, Some(stop));
    // A PC without fast startup (hibernation off) refuses a hybrid shut down: then the full one.
    if command.program == desk::SHUTDOWN
        && command.arguments.iter().any(|flag| flag == desk::HYBRID)
        && ran
            .as_ref()
            .is_ok_and(|ran| ran.code != Some(0) && !ran.stopped)
    {
        let full: Vec<String> = command
            .arguments
            .iter()
            .filter(|flag| *flag != desk::HYBRID)
            .cloned()
            .collect();
        ran = capture(&path, &full, MOST_SECONDS, Some(stop));
    }
    // An app installed for everyone is removed by Windows Installer, which shown nothing cannot ask for an
    // administrator and fails: then once more as Settings > Apps removes one, the app's own uninstaller showing
    // and Windows asking.
    if command.program == desk::WINGET
        && command.arguments.first().map(String::as_str) == Some(desk::UNINSTALL)
        && command.arguments.iter().any(|flag| flag == desk::SILENT)
        && ran
            .as_ref()
            .is_ok_and(|ran| ran.code != Some(0) && !ran.stopped)
    {
        let shown: Vec<String> = command
            .arguments
            .iter()
            .filter(|flag| *flag != desk::SILENT)
            .cloned()
            .collect();
        ran = capture(&path, &shown, MOST_SECONDS, Some(stop));
    }
    match ran {
        Err(why) => Outcome::failed(format!("{}: {why}", command.line)),
        Ok(ran) => {
            let printed = desk::tail(&ran.output, MOST_TOLD);
            match ran.code {
                _ if ran.stopped => Outcome::failed(format!("Stopped before it ended.\n{printed}")),
                Some(0) => Outcome::done(if printed.is_empty() {
                    "Done.".to_owned()
                } else {
                    printed
                }),
                // winget's codes are Windows' own error numbers.
                Some(code) => Outcome::failed(format!(
                    "It failed (exit code {:#x}).\n{printed}",
                    code as u32
                )),
                None => Outcome::failed(format!("It ended without saying how.\n{printed}")),
            }
        }
    }
}

/// Isle's right to shut Windows down or put it to sleep, which every user holds but a program must switch on before
/// it asks; whether it is on.
fn may_shut_down() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token).is_err() {
            return false;
        }
        let mut privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            ..Default::default()
        };
        privileges.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let switched = LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut privileges.Privileges[0].Luid)
            .is_ok()
            && AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None).is_ok()
            // It says it worked also when the user lacks the right.
            && GetLastError() != ERROR_NOT_ALL_ASSIGNED;
        let _ = CloseHandle(token);
        switched
    }
}

/// Opens a terminal (Windows Terminal where it is the console's home, as on Windows 11) with `command` typed in,
/// not run: the user reads it and presses Enter.
pub fn terminal(command: &str) -> Outcome {
    let Some(line) = desk::typed(command) else {
        return Outcome::failed("terminal needs the command to type.");
    };
    if let Some(why) = desk::wrecks(&line) {
        return Outcome::failed(format!("Isle will not type that for the user: {why}."));
    }
    let shell = system_dir()
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    let started = std::process::Command::new(shell)
        .args(["-NoLogo", "-NoExit", "-Command", &desk::typing(&line)])
        .current_dir(super::profile())
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn();
    match started {
        Ok(_) => {
            Outcome::done("Opened a terminal with it typed in; the user presses Enter to run it.")
        }
        Err(e) => Outcome::failed(format!("The terminal would not open: {e}.")),
    }
}
