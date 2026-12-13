// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the assistant does on the island's thread, for the AI: the actions on Isle's own pages and lists (the
//! timer, the music, to-dos, events, reminders), the sound, Windows' Settings pages, and the user's files and
//! folders opened as a double click opens them. Each says how it went, in a few words that go back to the AI. A
//! command the AI wants run is offered here too: Deny and Run, as an alert.

use isle_core::calendar::format_time;
use serde_json::Value;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    AssocIsDangerous, SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetForegroundWindow, IsIconic, KillTimer, SW_RESTORE, SW_SHOWNORMAL, SetTimer,
    ShowWindow,
};
use windows::core::{HSTRING, PCWSTR, w};

use super::super::App;
use super::super::alert::{Alert, Lead};
use super::super::island::now_ms;
use super::super::pages::{Action, Kind};
use super::super::voice::Ask;
use super::{ACT, OFFER};
use crate::ai::files::{self, Places};
use crate::ai::{self};
use crate::calendar::{DAY_MS, MINUTE_MS};
use crate::desk::Outcome;
use crate::layout::State;

/// The alert a command on offer shows as (`agents::task_asks`).
const OFFER_ALERT: &str = "task-ask";
/// The alert that says Windows' own question waits on the taskbar: it shows while that does, this long at most.
const PROMPT_ALERT: &str = "assistant-prompt";
const PROMPT_ALERT_MS: u32 = 600_000;
/// The sound goes up or down by this much when no level is named.
const VOLUME_STEP: f64 = 0.1;

fn done(detail: impl Into<String>) -> Outcome {
    Outcome {
        ok: true,
        detail: detail.into(),
    }
}

fn failed(detail: impl Into<String>) -> Outcome {
    Outcome {
        ok: false,
        detail: detail.into(),
    }
}

/// `target` opened as Windows opens it (a web page in the browser, a Settings page, a file in its app); whether
/// Windows took it.
pub(super) fn open(target: &str) -> bool {
    // ShellExecute answers above 32 when it worked.
    let answer = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    answer.0 as usize > 32
}

/// Whether Windows itself counts files of `kind` (".chm") as dangerous to open, as its own warnings do.
fn dangerous(kind: &str) -> bool {
    unsafe { AssocIsDangerous(&HSTRING::from(kind)) }.as_bool()
}

/// File Explorer on `path`'s folder with it selected; whether Windows did.
fn reveal(path: &std::path::Path) -> bool {
    unsafe {
        let mut item: *mut ITEMIDLIST = std::ptr::null_mut();
        if SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut item, 0, None).is_err()
            || item.is_null()
        {
            return false;
        }
        let shown = SHOpenFolderAndSelectItems(item, None, 0).is_ok();
        CoTaskMemFree(Some(item.cast()));
        shown
    }
}

/// An id as AIs write it: a number, or "#7".
fn id_of(action: &Value) -> Option<u64> {
    let id = &action["id"];
    id.as_u64()
        .or_else(|| id.as_f64().filter(|n| *n >= 0.0).map(|n| n as u64))
        .or_else(|| id.as_str()?.trim().trim_start_matches('#').parse().ok())
}

impl App {
    pub(in super::super) fn open_capture(&mut self) {
        if !open("ms-screenclip:") {
            self.post(Alert {
                key: "capture",
                title: "Could not open Snipping Tool".into(),
                subtitle: "Check that Snipping Tool is installed".into(),
                ..Alert::default()
            });
        }
    }

    /// The worker's word came with `what`: actions to run here (ACT), or a command to offer or withdraw (OFFER).
    pub(in super::super) fn assistant_asked(&mut self, what: usize) {
        match what {
            ACT => {
                let acts = self
                    .assistant
                    .shared
                    .lock()
                    .ok()
                    .and_then(|mut shared| shared.acts.take());
                let Some((actions, reply)) = acts else {
                    return;
                };
                let places = super::context::places();
                let outcomes: Vec<Outcome> = actions
                    .iter()
                    .map(|action| self.act_now(action, &places))
                    .collect();
                let _ = reply.send(outcomes);
            }
            OFFER => self.assistant_offer(),
            _ => {}
        }
    }

    /// The command on offer shows as an alert that asks (Deny, Run); with none on offer any more (its time ran
    /// out), the alert goes.
    fn assistant_offer(&mut self) {
        let offered = self
            .assistant
            .shared
            .lock()
            .ok()
            .and_then(|shared| shared.offer.as_ref().map(|offer| offer.command.clone()));
        let Some(command) = offered else {
            self.assistant_unoffer();
            // The command the island came to the front for has ended: the keys go back to the window that had
            // them, unless the field took them meanwhile.
            unsafe {
                let _ = KillTimer(Some(self.island.hwnd), super::PROMPT_TIMER);
            }
            self.assistant_prompt_gone();
            if std::mem::take(&mut self.assistant.fronted) && !self.island.voice.typing() {
                self.give_keys(true);
            }
            return;
        };
        // The assistant gives way to its question, which needs no keys.
        if self.island.state == State::Voice {
            self.assistant_close();
        }
        let glow = self.island.voice.glow();
        self.post(super::super::agents::task_asks(
            "assistant",
            &command.title,
            &command.line,
            false,
            glow,
            Action::Assistant(Ask::Deny),
            Action::Assistant(Ask::Run),
        ));
    }

    /// While a command the island came to the front for runs: Windows' question for an administrator's leave,
    /// asked by a program with no window of its own (winget starting an installer), waits as a minimised window
    /// on the taskbar, its shield blinking, and shows only once that window is brought up. The user pressed Run a
    /// moment ago and nothing has come in front since, so Isle brings it up as its taskbar button would; where
    /// Windows keeps it down, the island says where it waits, for as long as it does. (The window's class is
    /// Windows' own name for it, the same since Windows Vista; without it the shield blinks as before.)
    pub(super) fn assistant_prompt(&mut self) {
        let hwnd = self.island.hwnd;
        if !self.assistant.fronted {
            return;
        }
        let waiting = unsafe {
            FindWindowW(
                w!("$$$Secure UAP Dummy Window Class For Interim Dialog"),
                PCWSTR::null(),
            )
        }
        .ok()
        .filter(|prompt| !prompt.is_invalid());
        match waiting {
            Some(prompt) if !self.assistant.prompt_told => {
                let down = unsafe {
                    // Only from in front: with another window there, the user is at something else.
                    if GetForegroundWindow() == hwnd {
                        let _ = ShowWindow(prompt, SW_RESTORE);
                    }
                    IsIconic(prompt).as_bool()
                };
                if down {
                    self.assistant.prompt_told = true;
                    self.post(Alert {
                        key: PROMPT_ALERT,
                        lead: Lead::Icon("isle-warning-symbolic"),
                        title: "Windows asks for your permission".to_owned(),
                        subtitle: "Click the blinking shield on the taskbar".to_owned(),
                        tone: Some(crate::look::ORANGE),
                        millis: PROMPT_ALERT_MS,
                        ..Default::default()
                    });
                }
            }
            // Answered, or withdrawn: nothing waits any more.
            None if self.assistant.prompt_told => self.assistant_prompt_gone(),
            _ => {}
        }
        unsafe {
            SetTimer(Some(hwnd), super::PROMPT_TIMER, super::PROMPT_MS, None);
        }
    }

    /// Windows' question waits no more: the island's word about it goes.
    fn assistant_prompt_gone(&mut self) {
        self.assistant.prompt_told = false;
        if self.island.alerts.remove(PROMPT_ALERT, "") && self.island.state == State::Alert {
            self.alert_done();
        }
    }

    /// The offer's alert goes (answered elsewhere, stopped, or out of time).
    pub(super) fn assistant_unoffer(&mut self) {
        if self.island.alerts.remove(OFFER_ALERT, "assistant") && self.island.state == State::Alert
        {
            self.alert_done();
        }
    }

    /// Run or Deny was pressed on the offer.
    pub(super) fn assistant_answer_offer(&mut self, run: bool) {
        let offer = self
            .assistant
            .shared
            .lock()
            .ok()
            .and_then(|mut shared| shared.offer.take());
        if let Some(offer) = offer {
            // An installer that needs an administrator makes Windows ask (User Account Control). Windows shows
            // that in front only when the program asking was started by the one in front; else it waits unseen,
            // a shield blinking on the taskbar. The press was this window's, so it may come to the front while
            // the command runs; the keys go back as it ends (`assistant_offer`), or as the user takes up another
            // window.
            if run && offer.command.program == crate::desk::WINGET {
                self.assistant.fronted = self.front();
                if self.assistant.fronted {
                    unsafe {
                        SetTimer(
                            Some(self.island.hwnd),
                            super::PROMPT_TIMER,
                            super::PROMPT_MS,
                            None,
                        );
                    }
                }
            }
            let _ = offer.answer.send(run);
        }
    }

    /// The last answer's own actions, those not run and checked on the way (what waits for the island to close, or
    /// an answer out of steps): Isle's here, the desktop's on a thread of their own, so the island never waits.
    pub(super) fn run_actions(&mut self) {
        let actions = super::ACTIONS
            .lock()
            .map(|mut a| std::mem::take(&mut *a))
            .unwrap_or_default();
        if actions.is_empty() {
            return;
        }
        let places = super::context::places();
        let mut desk = Vec::new();
        for action in actions {
            let kind = action["type"].as_str().unwrap_or_default();
            // The Notifications page would take the answer's place: it opens once the answer was read.
            if kind == "notifications" && self.island.state == State::Voice {
                self.assistant.later.push(action);
            } else if ai::island_runs(&action) {
                let _ = self.act_now(&action, &places);
            } else {
                desk.push(action);
            }
        }
        if !desk.is_empty() {
            let _ = std::thread::Builder::new()
                .name("isle-assistant-desk".into())
                .spawn(move || {
                    for action in desk {
                        let _ = super::super::desk::act(&action);
                    }
                });
        }
    }

    /// The assistant closed: what waited for its answer to be read runs now.
    pub(super) fn run_later(&mut self) {
        let later = std::mem::take(&mut self.assistant.later);
        if later.is_empty() {
            return;
        }
        let places = super::context::places();
        for action in later {
            let _ = self.act_now(&action, &places);
        }
    }

    /// Runs one action of `ai::ACTIONS` (or `write`), and says how it went.
    fn act_now(&mut self, action: &Value, places: &Places) -> Outcome {
        let text = |key: &str| action[key].as_str().unwrap_or_default().trim().to_owned();
        match action["type"].as_str().unwrap_or_default() {
            "open_url" => {
                let url = text("url");
                let lower = url.to_ascii_lowercase();
                let web = ["https://", "http://", "mailto:"]
                    .iter()
                    .any(|scheme| lower.starts_with(scheme));
                if !web {
                    return failed("url must start with https://, http:// or mailto:");
                }
                if open(&url) {
                    done("opened in the browser")
                } else {
                    failed("Windows could not open it")
                }
            }
            "media" => {
                let command = match text("command").as_str() {
                    "play_pause" | "play" | "pause" => super::super::media::Command::PlayPause,
                    "next" => super::super::media::Command::Next,
                    "previous" => super::super::media::Command::Previous,
                    _ => return failed("command must be play_pause, next or previous"),
                };
                if self.island.music.playing.is_none() {
                    return failed("no player is open: nothing to play, pause or skip");
                }
                self.media.ask(command);
                done("")
            }
            "focus" => {
                let running = self.timer.view(now_ms()).running;
                let wanted = text("command") != "stop";
                if running != wanted {
                    self.timer.toggle(now_ms());
                    self.timer_changed();
                }
                done(if wanted {
                    "the focus timer runs"
                } else {
                    "the focus timer is stopped"
                })
            }
            "settings" => match ai::settings_page(&text("panel")) {
                Some(page) if open(&format!("ms-settings:{page}")) => done("Settings opened there"),
                Some(_) => failed("Windows could not open Settings"),
                None => failed("no such panel: use one of those in your instructions"),
            },
            "screenshot" => {
                if self.island.state == State::Voice {
                    self.assistant_close();
                }
                if open("ms-screenclip:") {
                    done("the screenshot tool is open")
                } else {
                    failed("Windows could not open its screenshot tool")
                }
            }
            "lock" => {
                if self.island.state == State::Voice {
                    self.assistant_close();
                }
                match unsafe { windows::Win32::System::Shutdown::LockWorkStation() } {
                    Ok(()) => done("locked"),
                    Err(_) => failed("Windows did not lock"),
                }
            }
            "add_task" => match self.todo_add(&text("text")) {
                Ok(id) => done(format!("added as [#{id}]")),
                Err(why) => failed(why),
            },
            "done_task" | "remove_task" => {
                let Some(id) = id_of(action) else {
                    return failed("id must be the number of a [#n] in what Isle knows");
                };
                let worked = if action["type"] == "done_task" {
                    self.todo_done(id)
                } else {
                    self.todo_remove(id)
                };
                if worked {
                    done("")
                } else {
                    failed(format!("there is no open to-do [#{id}]"))
                }
            }
            "add_event" => match self.calendar_add_on(&text("date"), &text("text")) {
                Ok(id) => {
                    let event = self
                        .island
                        .calendar
                        .own
                        .events()
                        .iter()
                        .find(|event| event.id == id);
                    let when = event
                        .and_then(|event| event.start.clone())
                        .unwrap_or_else(|| "all day".into());
                    done(format!("added as [#{id}] on {}, {when}", text("date")))
                }
                Err(why) => failed(why),
            },
            "remove_event" => match id_of(action) {
                Some(id) if self.calendar_remove(id) => done(""),
                Some(id) => failed(format!(
                    "there is no event [#{id}] of Isle's own (one from a Windows calendar cannot be removed here)"
                )),
                None => failed("id must be the number of a [#n] in what Isle knows"),
            },
            "remind" => {
                let minutes = action["minutes"].as_f64().unwrap_or(0.0);
                let words = text("text");
                if words.is_empty() {
                    return failed("text must say what to remind of");
                }
                if minutes <= 0.0 || !minutes.is_finite() {
                    return failed("minutes must be how many minutes from now, above 0");
                }
                let delay = (minutes * MINUTE_MS as f64).round() as i64;
                match self.remind(&words, delay) {
                    Some(id) => {
                        let due = super::super::calendar::now_wall() + delay;
                        let clock = format_time((due.rem_euclid(DAY_MS) / MINUTE_MS) as u32);
                        done(format!("set as [#{id}], due at {clock}"))
                    }
                    None => failed(format!(
                        "not set: a reminder is at most a week away, its text at most {} characters, and fifty \
                         may wait at once (for a date further off, add an event instead)",
                        crate::reminders::MAX_TEXT
                    )),
                }
            }
            "cancel_reminder" => match id_of(action) {
                Some(id) if self.reminder_cancel(id) => done(""),
                Some(id) => failed(format!("there is no reminder [#{id}]")),
                None => failed("id must be the number of a [#n] in what Isle knows"),
            },
            "volume" => self.act_volume(action),
            "open_folder" | "open_file" => {
                let folder = action["type"] == "open_folder";
                let path = match files::openable(&text("path"), places, dangerous) {
                    Ok(path) => path,
                    Err(why) => return failed(why),
                };
                if folder && !path.is_dir() {
                    return failed(
                        "that is a file: open it with open_file, or show it with reveal_file",
                    );
                }
                if open(&path.to_string_lossy()) {
                    done(format!("opened {}", files::shorten(&path, places)))
                } else {
                    failed("Windows has no app that opens it")
                }
            }
            // A program may be shown in its folder; only opening one is refused.
            "reveal_file" => match files::root(&text("path"), places) {
                Ok(path) if !path.exists() => {
                    failed(format!("{} does not exist", files::shorten(&path, places)))
                }
                Ok(path) if reveal(&path) => done(format!(
                    "shown in File Explorer: {}",
                    files::shorten(&path, places)
                )),
                Ok(_) => failed("File Explorer could not show it"),
                Err(why) => failed(why),
            },
            "notifications" => {
                self.open_on(Kind::Notifications);
                done("Isle's Notifications page is open")
            }
            ai::WRITE => {
                let words = action["text"].as_str().unwrap_or_default();
                if words.trim().is_empty() {
                    return failed("text must hold the finished text");
                }
                super::super::field::set_clipboard(self.island.hwnd, words);
                done("copied to the clipboard: tell the user to paste it with Ctrl+V")
            }
            other => failed(format!(
                "Isle on Windows has no action called \u{201c}{other}\u{201d}."
            )),
        }
    }

    /// `volume`: a level (0 to 100), or up, down, mute, unmute.
    fn act_volume(&mut self, action: &Value) -> Outcome {
        use super::super::audio;
        let Some(now) = audio::volume() else {
            return failed("this computer has no sound output now");
        };
        let level = action["level"].as_f64().or_else(|| {
            action["level"]
                .as_str()?
                .trim()
                .trim_end_matches('%')
                .parse()
                .ok()
        });
        match (level, action["command"].as_str().unwrap_or_default()) {
            (Some(level), _) if (0.0..=100.0).contains(&level) => audio::set_level(level / 100.0),
            (Some(_), _) => return failed("level must be from 0 to 100"),
            (None, "up") => audio::set_level((now.level + VOLUME_STEP).min(1.0)),
            (None, "down") => audio::set_level((now.level - VOLUME_STEP).max(0.0)),
            (None, "mute") => audio::set_muted(true),
            (None, "unmute") => audio::set_muted(false),
            _ => return failed("give a level from 0 to 100, or command up, down, mute or unmute"),
        }
        match audio::volume() {
            Some(after) => done(format!(
                "the sound is at {}%{}",
                (after.level * 100.0).round(),
                if after.muted { ", muted" } else { "" }
            )),
            None => done(""),
        }
    }
}
