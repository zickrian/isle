// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Answering Claude Code and Codex from the island, as GNOME's controller.js does (`_onAgentAsking`,
//! `_onAgentEvent`, `_syncAgents`, `_hookAgent`): an AI's ask shows at once with Deny, Always and Allow, unless no
//! one would see it (the island hidden, the screen locked, the AI's own window in front: then it asks in its
//! terminal); it waits through the island opening and comes back after. Its hooks follow Settings' switches.

pub mod hook;
mod pipe;
mod service;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use isle_core::agents::{Event, Request};
use windows::Win32::Foundation::{HWND, LPARAM, TRUE};
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory, WTSINFOEXW,
    WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetForegroundWindow, GetWindow, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, KillTimer, SW_RESTORE,
    SetForegroundWindow, SetTimer, ShowWindow, WM_APP,
};
use windows::core::{BOOL, PWSTR};

use self::service::News;
pub use self::service::{Service, unhook_all};
use super::App;
use super::alert::{Alert, Lead};
use super::decision::{Button, Decision, Glow, Glyph};
use super::pages::Action;
use crate::agents::{self, Agent};
use crate::layout::State;

/// What its work off the island's thread sends the island's window.
pub const MESSAGE: u32 = WM_APP + 30;
/// Its timers on the island's window: an answer shown (decision.rs), a permission's word settling.
pub const TIMERS: [usize; 2] = [super::decision::ANSWERED_TIMER, SETTLE_TIMER];
const SETTLE_TIMER: usize = 51;
/// A permission word waits this long for its ask, and is not shown if the island asked that session this lately
/// (ASK_SETTLE_MS, ASKED_RECENTLY_MS in controller.js).
const ASK_SETTLE: Duration = Duration::from_millis(1500);
const ASKED_RECENTLY: Duration = Duration::from_secs(60);
/// How long alerts show (REMINDER_DURATION in alerts.js); one waiting on the user, a little longer; an ask, as
/// long as the AI may wait.
const REMINDER_MS: u32 = 8000;
const WAITING_MS: u32 = REMINDER_MS + 4000;
const ASK_MS: u32 = 600_000;
/// An agent's ask's alerts are of this key; its own id is the ask's.
const ASK_KEY: &str = "agent-ask";

/// What a click on an agent's alert asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// The user's answer to ask `id`: "allow", "always" or "deny".
    Answer(String, &'static str),
    /// The agent's window, to the front.
    Show(HWND),
    /// Settings, where the agents' switches are.
    Settings,
    /// Seen.
    Ok,
}

/// What the island keeps of the agents between their news.
#[derive(Default)]
pub struct Agents {
    pub service: Option<Service>,
    /// When the island last asked for each session (`provider:session`).
    asked_at: HashMap<String, Instant>,
    /// Permission words waiting for their ask to come first.
    settling: Vec<(Instant, Event)>,
    /// The asks on show or waiting, and the window of the agent asking.
    windows: HashMap<String, Option<HWND>>,
    /// What was last heard of the AIs: none before the first word.
    status: Option<([bool; 2], [bool; 2])>,
    /// Why each AI's hook could not go in, as Settings' row says it, until it does or its switch is turned.
    refused: [Option<String>; 2],
}

impl Agents {
    pub fn start(hwnd: HWND) -> Self {
        Self {
            service: Some(Service::start(hwnd)),
            ..Self::default()
        }
    }

    /// Which AIs are on this computer, and why a hook could not go in, for Settings (`panel::Notes`).
    pub fn noted(&self) -> ([bool; 2], [Option<String>; 2]) {
        let found = self.status.map_or([false; 2], |(found, _)| found);
        (found, self.refused.clone())
    }
}

impl App {
    /// Its MESSAGE came: what the hooks and the watcher heard.
    pub(super) fn agents_message(&mut self) {
        let news = self
            .agents
            .service
            .as_ref()
            .map(Service::news)
            .unwrap_or_default();
        for news in news {
            match news {
                News::Event(event) => self.agent_event(event),
                News::Asking(request) => self.agent_asking(request),
                News::Withdrawn(id) => self.agent_withdrawn(&id),
                News::Status { found, hooked } => self.agents_status(found, hooked),
                News::Hooked { agent, on, error } => self.agent_hooked(agent, on, error),
            }
        }
    }

    /// One of its TIMERS fired.
    pub(super) fn agents_timer(&mut self, id: usize) {
        if id == super::decision::ANSWERED_TIMER {
            self.answered_done();
            return;
        }
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), SETTLE_TIMER);
        }
        let now = Instant::now();
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.agents.settling)
            .into_iter()
            .partition(|(at, _)| *at <= now);
        self.agents.settling = later;
        for (_, event) in due {
            let key = format!("{}:{}", event.provider, event.session);
            let asked = self
                .agents
                .asked_at
                .get(&key)
                .is_some_and(|at| at.elapsed() <= ASKED_RECENTLY);
            if !asked {
                self.show_agent_event(&event);
            }
        }
        self.settle_later();
    }

    /// A click on one of its alerts.
    pub(super) fn agents_ask(&mut self, ask: Ask) {
        match ask {
            Ask::Answer(id, answer) => {
                self.agents.windows.remove(&id);
                if let Some(service) = &self.agents.service {
                    service.resolve(&id, answer);
                }
            }
            Ask::Show(window) => unsafe {
                if IsIconic(window).as_bool() {
                    let _ = ShowWindow(window, SW_RESTORE);
                }
                let _ = SetForegroundWindow(window);
            },
            Ask::Settings => self.open_settings(),
            Ask::Ok => {}
        }
    }

    /// Settings changed: a switch turned puts its hook in or takes it out.
    pub(super) fn agents_adopted(&mut self, before: &crate::settings::Settings) {
        let mut turned = false;
        for agent in Agent::ALL {
            if switch(before, agent) != switch(&self.settings, agent)
                && let Some(service) = &self.agents.service
            {
                service.set(agent, switch(&self.settings, agent));
                // Tried anew: said again if it is refused again.
                self.agents.refused[agent as usize] = None;
                turned = true;
            }
        }
        if turned {
            self.draw_settings();
        }
    }

    /// The island closed: asks it kept while open come back.
    pub(super) fn agents_resume(&mut self) {
        if self.island.state != State::Closed
            || self.alerts_held()
            || self.island.alerts.shown.is_some()
            || !self.island.alerts.any_waiting()
        {
            return;
        }
        if let Some(millis) = self.island.alerts.next().map(|a| a.millis) {
            self.island.go(&self.graphics, State::Alert, &self.settings);
            unsafe {
                SetTimer(Some(self.island.hwnd), super::ALERT_TIMER, millis, None);
            }
            self.follow_ticks();
        }
    }

    /// Something else came to the front, or the island hid: hidden (full screen), every ask goes back to its
    /// terminal; an ask whose own window came to the front asks there (`_passAgentAsks`, `_passToAgentWindow`).
    pub(super) fn agents_follow(&mut self) {
        let front = unsafe { GetForegroundWindow() };
        let passed: Vec<String> = self
            .agents
            .windows
            .iter()
            .filter(|(_, window)| self.island.hidden || **window == Some(front))
            .map(|(id, _)| id.clone())
            .collect();
        for id in passed {
            self.pass(&id);
        }
    }

    /// Ask `id` goes back to the AI's terminal, its alert with it.
    fn pass(&mut self, id: &str) {
        self.agents.windows.remove(id);
        if let Some(service) = &self.agents.service {
            service.resolve(id, "");
        }
        self.agent_withdrawn(id);
    }

    /// Claude Code, Codex or Grok needs the user, or is done (`_onAgentEvent`).
    fn agent_event(&mut self, event: Event) {
        if !self.alerts_on(&event.provider) {
            return;
        }
        // A permission the island asked for itself needs no second alert; one it could not ask (a long command,
        // too many waiting) does. Its ask may come a moment after this.
        if event.kind == "permission" {
            self.agents
                .settling
                .push((Instant::now() + ASK_SETTLE, event));
            self.settle_later();
            return;
        }
        self.show_agent_event(&event);
    }

    /// The settle timer for the next permission word, or none.
    fn settle_later(&mut self) {
        let next = self.agents.settling.iter().map(|(at, _)| *at).min();
        if let Some(next) = next {
            let wait = next.saturating_duration_since(Instant::now());
            unsafe {
                SetTimer(
                    Some(self.island.hwnd),
                    SETTLE_TIMER,
                    (wait.as_millis() as u32).max(10),
                    None,
                );
            }
        }
    }

    /// The alert for `event`, unless the agent's window is the one in front (`_showAgentEvent`).
    fn show_agent_event(&mut self, event: &Event) {
        let window = agent_window(&event.pids, &event.project);
        if window.is_some() && window == Some(unsafe { GetForegroundWindow() }) {
            return;
        }
        let id = agents::event_key(event);
        let alert = if event.kind == "done" {
            // alerts.js's `agentDone`: the assistant, glad, its first sentence; Open terminal and OK.
            let words = agents::done_words(event);
            let mut buttons: Vec<Button> = window
                .map(|w| Button::new("Open terminal", Action::Agents(Ask::Show(w))))
                .into_iter()
                .collect();
            buttons.push(Button {
                primary: true,
                ..Button::new("OK", Action::Agents(Ask::Ok))
            });
            Alert {
                key: "agent",
                id,
                lead: Lead::Icon(agents::agent_icon(&event.provider)),
                title: words.title,
                title_lines: 2,
                subtitle: words.subtitle,
                tone: Some(crate::look::GREEN),
                millis: REMINDER_MS,
                decision: Some(Box::new(Decision {
                    bot: Some(Glyph::Check),
                    buttons,
                    glow: Some(Glow::Done),
                    ..Decision::default()
                })),
                ..Alert::default()
            }
        } else {
            // alerts.js's `agent`: it needs an OK, or waits; Show brings its window up.
            let words = agents::event_words(event);
            Alert {
                key: "agent",
                motion: Some(if agents::waits(event) {
                    crate::motion::IconMotion::Ring
                } else {
                    crate::motion::IconMotion::Bounce
                }),
                id,
                lead: Lead::Icon(agents::agent_icon(&event.provider)),
                title: words.title,
                subtitle: words.subtitle,
                tone: Some(agents::agent_tone(&event.provider)),
                action: window.map(|w| ("Show", Action::Agents(Ask::Show(w)))),
                millis: if agents::waits(event) {
                    WAITING_MS
                } else {
                    REMINDER_MS
                },
                ..Alert::default()
            }
        };
        self.agents_post(alert, false);
    }

    /// Claude Code or Codex asks a permission: an alert to answer it, unless the user would not see it (its
    /// window in front, the island hidden, the screen locked, its alerts off); then it asks in its own terminal
    /// (`_onAgentAsking`).
    fn agent_asking(&mut self, request: Request) {
        let now = Instant::now();
        self.agents
            .asked_at
            .retain(|_, at| now.duration_since(*at) <= ASKED_RECENTLY);
        self.agents
            .asked_at
            .insert(format!("{}:{}", request.provider, request.session), now);
        let window = agent_window(&request.pids, &request.project);
        let unseen = !self.alerts_on(&request.provider)
            || self.island.hidden
            || locked()
            || (window.is_some() && window == Some(unsafe { GetForegroundWindow() }));
        if unseen {
            if let Some(service) = &self.agents.service {
                service.resolve(&request.id, "");
            }
            return;
        }
        let (words, code) = agents::asks_words(&request);
        let id = request.id.clone();
        let answer = |choice| Action::Agents(Ask::Answer(id.clone(), choice));
        // Allow is the one to press; Always (Claude keeps a rule for next time) is offered, never pressed for you.
        let mut buttons = vec![Button {
            answer: Some(false),
            ..Button::new("Deny", answer("deny"))
        }];
        if request.always {
            buttons.push(Button {
                answer: Some(true),
                done: Some("Always allowed here"),
                ..Button::new("Always", answer("always"))
            });
        }
        buttons.push(Button {
            answer: Some(true),
            primary: true,
            ..Button::new("Allow", answer("allow"))
        });
        self.agents.windows.insert(request.id.clone(), window);
        self.agents_post(
            Alert {
                key: ASK_KEY,
                id: request.id,
                lead: Lead::Icon(agents::agent_icon(&request.provider)),
                title: words.title,
                subtitle: words.subtitle,
                tone: Some(crate::look::ORANGE),
                // It waits on the user: it stays until answered, or until the agent stops asking.
                millis: ASK_MS,
                decision: Some(Box::new(Decision {
                    bot: Some(Glyph::Ask),
                    code: Some(code),
                    buttons,
                    glow: Some(Glow::Asking),
                    waits: true,
                    ..Decision::default()
                })),
                ..Alert::default()
            },
            true,
        );
    }

    /// Ask `id` needs no answer any more: its alert goes, wherever it is.
    fn agent_withdrawn(&mut self, id: &str) {
        self.agents.windows.remove(id);
        let answered = self
            .island
            .alerts
            .of(ASK_KEY)
            .any(|a| a.id == id && a.decision.as_ref().is_some_and(|d| d.answered.is_some()));
        // Answered on the island, it says so its moment first (decision.rs).
        if answered {
            return;
        }
        if self.island.alerts.remove(ASK_KEY, id) && self.island.state == State::Alert {
            // The next in line, or closed.
            self.island.alerts.shown = None;
            self.alert_done();
        }
    }

    /// Shows `alert` now, or keeps it for when the island closes (it is open) or the one on show is done; `instant`
    /// (an ask) takes the place of the one on show, which waits first in line.
    pub(super) fn agents_post(&mut self, alert: Alert, instant: bool) {
        if self.island.hidden {
            return;
        }
        if self.island.state == State::Open {
            self.island.alerts.wait(alert);
            return;
        }
        let other = self
            .island
            .alerts
            .shown
            .as_ref()
            .is_some_and(|shown| (shown.key, &shown.id) != (alert.key, &alert.id));
        if instant && other {
            self.island.alerts.shelve();
        }
        self.post(alert);
    }

    /// The AIs here and hooked: hooks as the switches say (`agents::hook_now`), and Settings shows them.
    fn agents_status(&mut self, found: [bool; 2], hooked: [bool; 2]) {
        let before = self.agents.status.replace((found, hooked));
        for (i, agent) in Agent::ALL.into_iter().enumerate() {
            let on = switch(&self.settings, agent);
            if hooked[i] {
                self.agents.refused[i] = None;
            }
            let refused = self.agents.refused[i].is_some();
            let set = agents::hook_now(
                before.map(|(was, _)| was[i]),
                found[i],
                hooked[i],
                on,
                refused,
            );
            if set && let Some(service) = &self.agents.service {
                service.set(agent, on);
            }
        }
        self.draw_settings();
    }

    /// A hook put in or taken out (`_setHooked`): the first time one connects, it says so once; refused, its
    /// switch stays as the user set it, and the island and Settings' row say why.
    fn agent_hooked(&mut self, agent: Agent, on: bool, error: Option<String>) {
        if !on || on != switch(&self.settings, agent) {
            return;
        }
        let refused = error
            .as_deref()
            .map(|error| isle_core::agents::refusal(agent.name(), error));
        let told = self.agents.refused[agent as usize] == refused;
        self.agents.refused[agent as usize] = refused;
        self.draw_settings();
        match error {
            None => {
                if self
                    .settings
                    .agents_announced
                    .iter()
                    .any(|a| a == agent.id())
                {
                    return;
                }
                let mut next = self.settings.clone();
                next.agents_announced.push(agent.id().to_owned());
                self.adopt(next);
                let words = agents::connected_words(agent);
                self.agents_post(
                    Alert {
                        key: "agent-connected",
                        id: agent.id().to_owned(),
                        lead: Lead::Icon(agents::agent_icon(agent.id())),
                        title: words.title,
                        subtitle: words.subtitle,
                        tone: Some(crate::look::GREEN),
                        millis: REMINDER_MS,
                        decision: Some(Box::new(Decision {
                            bot: Some(Glyph::Check),
                            buttons: vec![
                                Button::new("Settings", Action::Agents(Ask::Settings)),
                                Button {
                                    primary: true,
                                    ..Button::new("OK", Action::Agents(Ask::Ok))
                                },
                            ],
                            ..Decision::default()
                        })),
                        ..Alert::default()
                    },
                    false,
                );
            }
            // Said once for each reason, not again as it is tried again; while the island is hidden or open, it
            // waits for it.
            Some(error) if !told => self.post(Alert {
                key: "agent-refused",
                motion: Some(crate::motion::IconMotion::Shake),
                id: agent.id().to_owned(),
                lead: Lead::Icon(agents::agent_icon(agent.id())),
                title: agents::refused_title(agent.id()),
                subtitle: isle_core::agents::refusal(agent.name(), &error),
                tone: Some(crate::look::RED),
                millis: REMINDER_MS,
                ..Alert::default()
            }),
            Some(_) => {}
        }
    }

    /// Whether alerts are on for `provider`. Grok runs Claude's hooks, so it follows Claude's switch.
    fn alerts_on(&self, provider: &str) -> bool {
        match provider {
            "codex" => self.settings.agent_alerts_codex,
            _ => self.settings.agent_alerts_claude,
        }
    }
}

fn switch(settings: &crate::settings::Settings, agent: Agent) -> bool {
    match agent {
        Agent::Claude => settings.agent_alerts_claude,
        Agent::Codex => settings.agent_alerts_codex,
    }
}

/// The assistant asks to run `command` while the island is closed (alerts.js's `taskAsks`): Deny and Run, its
/// light in the assistant's own colours. The assistant posts it, with its own actions.
pub fn task_asks(
    id: &str,
    why: &str,
    command: &str,
    root: bool,
    glow: [[f64; 3]; 3],
    deny: Action,
    run: Action,
) -> Alert {
    Alert {
        key: "task-ask",
        id: id.to_owned(),
        title: why.to_owned(),
        subtitle: if root {
            "Isle wants to run this \u{b7} asks for your password"
        } else {
            "Isle wants to run this"
        }
        .to_owned(),
        tone: Some(crate::look::ORANGE),
        millis: ASK_MS,
        decision: Some(Box::new(Decision {
            bot: Some(Glyph::Ask),
            code: Some(command.to_owned()),
            buttons: vec![
                Button {
                    answer: Some(false),
                    ..Button::new("Deny", deny)
                },
                Button {
                    answer: Some(true),
                    primary: true,
                    done: Some("Running"),
                    ..Button::new("Run", run)
                },
            ],
            glow: Some(Glow::Colors(glow)),
            waits: true,
            ..Decision::default()
        })),
        ..Alert::default()
    }
}

/// The model picked for the assistant isn't on `provider`'s plan now (alerts.js's `modelSwitched`), posted by the
/// assistant's side (assistant/models.rs).
pub fn model_switched(provider: &str, plan: &str, picked: &str, used: &str) -> Alert {
    let (icon, words) = agents::model_switched_words(provider, plan, picked, used);
    Alert {
        key: "model-switched",
        id: provider.to_owned(),
        lead: Lead::Icon(icon),
        title: words.title,
        // A long model name wraps rather than being cut.
        title_lines: 2,
        subtitle: words.subtitle,
        millis: REMINDER_MS,
        ..Alert::default()
    }
}

/// Whether the screen is locked (the island can't be seen: the AI asks in its terminal).
fn locked() -> bool {
    let mut info = PWSTR::null();
    let mut bytes = 0u32;
    let asked = unsafe {
        WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut info,
            &mut bytes,
        )
    };
    if asked.is_err() || info.is_null() {
        return false;
    }
    let locked = (bytes as usize >= size_of::<WTSINFOEXW>()).then(|| unsafe {
        let ex = &*info.0.cast::<WTSINFOEXW>();
        ex.Level == 1 && ex.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32
    });
    unsafe { WTSFreeMemory(info.0.cast()) };
    locked.unwrap_or(false)
}

/// The window (a terminal, an editor) the agent runs in: one of the hook's parent processes' (`pids`), the one
/// naming the project if that process has several; else the latest whose title names the project. None when
/// unsure, so nothing is held back or sent there by mistake (`_agentWindow`).
fn agent_window(pids: &[u32], project: &str) -> Option<HWND> {
    let mut windows: Vec<(HWND, u32, String)> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(listed), LPARAM(&raw mut windows as isize));
    }
    let own: Vec<&(HWND, u32, String)> = windows
        .iter()
        .filter(|(_, pid, _)| pids.contains(pid))
        .collect();
    match own.len() {
        1 => return Some(own[0].0),
        0 => {}
        _ => {
            let mine: Vec<_> = own
                .iter()
                .filter(|(_, _, title)| agents::names_project(title, project))
                .collect();
            return (mine.len() == 1).then(|| mine[0].0);
        }
    }
    if project.is_empty() {
        return None;
    }
    // Windows are listed front to back: the first naming it is the latest used.
    windows
        .iter()
        .find(|(_, _, title)| agents::names_project(title, project))
        .map(|(window, _, _)| *window)
}

/// EnumWindows' callback: each visible top-level window with a title, its process and title.
unsafe extern "system" fn listed(window: HWND, list: LPARAM) -> BOOL {
    unsafe {
        let windows = &mut *(list.0 as *mut Vec<(HWND, u32, String)>);
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.0.is_null());
        if !IsWindowVisible(window).as_bool() || owned {
            return TRUE;
        }
        let mut title = [0u16; 256];
        let length = GetWindowTextW(window, &mut title).max(0) as usize;
        if length == 0 {
            return TRUE;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        windows.push((window, pid, String::from_utf16_lossy(&title[..length])));
        TRUE
    }
}
