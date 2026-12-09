// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The assistant on Windows: the AI the user picked, found as isled finds it (`crate::ai`), asked in a worker thread
//! as isled asks it (one process per conversation, kept up a while for a follow-up; `engine.rs` has what every AI
//! shares, each AI's own way a module beside it), its words shown as it writes them, and the conversation kept as
//! isled keeps it. Its view is `voice.rs`; this is what the app does with it: opening, typing, asking, answering,
//! closing.

mod act;
mod agent;
mod agy;
mod claude;
mod codex;
mod context;
mod engine;
pub(super) mod models;

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use engine::{Engine, Out};
use isle_assistant::claude as shared;
use isle_assistant::provider::{Failure, Provider, explain};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, SetFocus, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetForegroundWindow, GetShellWindow, GetWindowLongPtrW, IsWindow, IsWindowVisible,
    KillTimer, PostMessageW, SetForegroundWindow, SetTimer, SetWindowLongPtrW, WM_APP,
    WS_EX_NOACTIVATE,
};

use super::App;
use super::alert::{Alert, Lead};
use super::voice::Ask;
use crate::ai;
use crate::ai::files;
use crate::ai::think::{STOPPED, TOO_LONG, after_close, is_tool};
use crate::desk::{Command as Offered, Outcome};
use crate::layout::State;
use crate::voice::{Chat, Item, Keep, Phase, Report, Role};

/// What its worker sends the island's window: a new report (its wparam 0), actions for the island's thread to run
/// (ACT), or a command to offer the user or to withdraw (OFFER).
pub const MESSAGE: u32 = WM_APP + 24;
const ACT: usize = 1;
const OFFER: usize = 2;
/// The AIs were looked for (`ai::lookup`): a request waiting for that is asked, and Settings drawn again.
const LOOKED: usize = 3;
/// The shortcut's id with Windows.
pub const HOTKEY: usize = 0x1515;
/// The island's window, for the AIs' lookup to tell when it is done.
static ISLAND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Its timers on the island's window: the answer goes, the AI quits after a while unused, the field comes back
/// in the conversation, New chat's Undo ends, Windows' question for a command is looked for.
pub const TIMERS: [usize; 5] = [80, 81, 82, 83, 84];
const CLOSE_TIMER: usize = 80;
const WARM_TIMER: usize = 81;
const TYPE_TIMER: usize = 82;
const UNDO_TIMER: usize = 83;
pub(super) const PROMPT_TIMER: usize = 84;
/// How often Windows' question is looked for while a command that may need an administrator runs.
pub(super) const PROMPT_MS: u32 = 500;
/// The AI stays up this long after its last use, so a follow-up needs no start-up (isled's KEEP_WARM).
const KEEP_WARM_MS: u32 = 3 * 60 * 1000;
/// The sign-in console is one of its own.
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// What the worker and the island share: the report on show and the conversation's id at the AI.
#[derive(Default)]
pub(super) struct Shared {
    pub report: Report,
    pub conversation: Option<String>,
    /// Counts requests: a stopped one's late words are not shown.
    request: u64,
    /// Actions the worker hands the island's thread, and where how each went goes back.
    acts: Option<(Vec<serde_json::Value>, Sender<Vec<Outcome>>)>,
    /// The command on offer, waiting for Run or Deny.
    offer: Option<Offer>,
    /// The commands the last answer ran on its way, and how each went, for the conversation.
    ran: Vec<(String, String)>,
}

/// A command the AI asks to run, on offer: let go of unanswered (the request stopped), the worker hears it.
struct Offer {
    command: Offered,
    answer: Sender<bool>,
}

/// What the worker is asked to do.
enum Work {
    Ask(Box<Request>),
    /// Let the AI go (unused a while, another AI or a new chat).
    Quit,
}

pub(super) struct Request {
    id: u64,
    pub provider: Provider,
    pub launch: ai::Launch,
    pub model: String,
    pub resume: Option<String>,
    /// Isle's job, put together by the worker when the AI starts or takes it with the first request.
    pub instructions: String,
    /// The request as sent: `asking` with the windows open, put together by the worker.
    pub prompt: String,
    pub workspace: PathBuf,
    pub sign_in: Option<PathBuf>,
    /// Where the user's files are, for the file tools.
    pub places: files::Places,
    asking: Asking,
    /// Set when this request is stopped: a command it runs ends.
    halt: Arc<AtomicBool>,
}

/// A request's words and what comes with them, but for the windows open: naming each window's app may take the
/// Start menu a moment, so the worker gathers them, not the island's thread.
struct Asking {
    text: String,
    data: String,
    now: String,
    sent: Option<String>,
    /// Isle's job, for an AI that takes no instructions of its own.
    job: String,
    selection: String,
    notifications: Option<Vec<(String, String, String, String)>>,
}

impl Asking {
    fn prompt(&self, windows: &str) -> String {
        let extra = ai::extra(windows, &self.selection, self.notifications.as_deref());
        ai::prompt(
            &self.text,
            &self.data,
            &self.now,
            self.sent.as_deref(),
            &self.job,
            &extra,
        )
    }
}

pub struct Service {
    hwnd: HWND,
    shared: Arc<Mutex<Shared>>,
    work: Option<Sender<Work>>,
    /// The AI's process, to stop it from the island's thread.
    child: Arc<Mutex<Option<Child>>>,
    chat_path: PathBuf,
    /// %LOCALAPPDATA%\Isle: the AI's workspace and its sign-in file.
    local: PathBuf,
    pub chat: Chat,
    /// The conversation New chat put away, while Undo can bring it back.
    undone: Option<Chat>,
    /// The turn last shown, so each answer is handled once.
    handled: u64,
    /// The failure last told with the assistant closed (see `tell_closed`): told once.
    told: String,
    /// The AI the conversation is with, and the model it answers with.
    provider: Option<Provider>,
    model: String,
    /// The selection and notifications gathered as the assistant opened, for its next request.
    gathered: Arc<Mutex<super::selection::Gathered>>,
    /// Its shortcut is registered with Windows.
    shortcut: bool,
    /// The window that had the keys before the assistant took them, given them back as it closes.
    pub(super) keys_from: Option<isize>,
    /// The island came to the front for a command that may make Windows ask for an administrator (`act.rs`).
    pub(super) fronted: bool,
    /// The island says Windows' own question waits on the taskbar (`assistant_prompt`).
    pub(super) prompt_told: bool,
    /// The request at work's stop (see `Request::halt`).
    halt: Arc<AtomicBool>,
    /// What the last answer asked for that waits until its words were read: run as the assistant closes.
    later: Vec<serde_json::Value>,
    /// What Isle knew as the AI was last told it, and as the request at work tells it: told again only when it
    /// changed (isled's `sent_data`).
    sent: Option<String>,
    asked: String,
    /// A request asked before the AIs were looked for: asked once they are (`LOOKED`).
    waiting: Option<String>,
}

impl Service {
    pub fn start(hwnd: HWND, dir: &Path) -> Self {
        let chat_path = dir.join("chat.json");
        let chat = std::fs::read_to_string(&chat_path)
            .map(|text| Chat::parse(&text))
            .unwrap_or_default();
        let local = super::paths::local();
        // The AIs are looked for off this thread, and leave out the PATH's folders on other computers.
        ISLAND.store(hwnd.0 as isize, Ordering::Relaxed);
        ai::lookup::tell_when_looked(looked);
        // The island, made first, began the first look: done already, it told no one, and the ✦ would wait for
        // the next look (five minutes) to show.
        looked();
        ai::network_from(super::paths::network);
        Self {
            hwnd,
            shared: Arc::default(),
            work: None,
            child: Arc::default(),
            chat_path,
            local,
            chat,
            undone: None,
            handled: 0,
            told: String::new(),
            provider: None,
            model: String::new(),
            gathered: Arc::default(),
            shortcut: false,
            keys_from: None,
            fronted: false,
            prompt_told: false,
            halt: Arc::default(),
            later: Vec::new(),
            sent: None,
            asked: String::new(),
            waiting: None,
        }
    }

    pub fn report(&self) -> Report {
        self.shared
            .lock()
            .map(|s| s.report.clone())
            .unwrap_or_default()
    }

    fn set_report(&self, report: Report) {
        if let Ok(mut shared) = self.shared.lock() {
            shared.report = report;
        }
    }

    fn save(&self) {
        if let Some(dir) = self.chat_path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string(&self.chat) {
            let temporary = self.chat_path.with_extension("json.new");
            if std::fs::write(&temporary, json).is_ok() {
                let _ = std::fs::rename(&temporary, &self.chat_path);
            }
        }
    }

    /// The worker, started the first time it is needed.
    fn worker(&mut self) -> Option<&Sender<Work>> {
        if self.work.is_none() {
            let (send, receive) = channel();
            let shared = self.shared.clone();
            let child = self.child.clone();
            let hwnd = self.hwnd.0 as isize;
            let started = std::thread::Builder::new()
                .name("isle-assistant".into())
                .spawn(move || work(receive, shared, child, HWND(hwnd as *mut _)));
            if started.is_ok() {
                self.work = Some(send);
            }
        }
        self.work.as_ref()
    }

    /// Stops what the AI is doing now: its process goes (it starts again, resuming, for the next request).
    fn stop(&mut self) {
        self.waiting = None;
        self.halt.store(true, Ordering::Relaxed);
        if let Ok(mut shared) = self.shared.lock() {
            shared.request += 1;
            // A command on offer is offered no longer, and actions waiting for the island are not run.
            shared.offer = None;
            shared.acts = None;
        }
        if let Ok(mut child) = self.child.lock()
            && let Some(child) = child.as_mut()
        {
            let _ = child.kill();
        }
    }

    /// Lets the AI go, and with `forget` deletes its copy of the conversation (isled's `drop_conversation`).
    fn drop_conversation(&mut self, forget: bool) {
        self.stop();
        if let Some(work) = &self.work {
            let _ = work.send(Work::Quit);
        }
        if forget {
            forget_conversation(&self.local, &self.chat.provider, &self.chat.conversation);
        }
        if let Ok(mut shared) = self.shared.lock() {
            shared.conversation = None;
        }
        self.sent = None;
        self.provider = None;
    }
}

/// Claude Code's folder: %CLAUDE_CONFIG_DIR%, else ~\.claude.
fn claude_config() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".claude")
        })
}

/// Tells the island's window the AIs were looked for (from the lookup's thread).
fn looked() {
    let hwnd = HWND(ISLAND.load(Ordering::Relaxed) as *mut _);
    unsafe {
        let _ = PostMessageW(Some(hwnd), MESSAGE, WPARAM(LOOKED), LPARAM(0));
    }
}

/// Deletes the copy `provider` (its id) keeps of Isle's conversation `id` (isled's `Brain::forget`): the AI was
/// let go before (`drop_conversation`), or has been gone a while (New chat's Undo ended).
fn forget_conversation(local: &Path, provider: &str, id: &str) {
    if id.is_empty() {
        return;
    }
    match Provider::from_id(provider) {
        Some(Provider::Claude) => forget_claude(&local.join("assistant"), id),
        Some(Provider::Codex) => codex::forget(local, id),
        Some(Provider::Agy) => agy::forget(local, id),
        _ => {}
    }
}

/// Deletes Isle's Claude conversation `id` (Claude names a project's folder after its path, every character but
/// letters and digits a dash; isled's claude.rs `forget`).
fn forget_claude(workspace: &Path, id: &str) {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return;
    }
    let name: String = workspace
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let _ = std::fs::remove_file(
        claude_config()
            .join("projects")
            .join(name)
            .join(format!("{id}.jsonl")),
    );
}

/// The worker: one request at a time, the AI kept up between them.
fn work(
    receive: Receiver<Work>,
    shared: Arc<Mutex<Shared>>,
    child: Arc<Mutex<Option<Child>>>,
    hwnd: HWND,
) {
    let mut running: Option<Box<dyn Engine>> = None;
    let tell = || unsafe {
        let _ = PostMessageW(Some(hwnd), MESSAGE, WPARAM(0), LPARAM(0));
    };
    // Stopped on an error: said so rather than at work for ever (the next request starts another worker).
    let _gone = crate::report::OnPanic(|| {
        let mut shared = shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        shared.report.phase = Phase::Error;
        shared.report.error = "The assistant stopped on an error".into();
        shared.report.hint = "Ask again.".into();
        tell();
    });
    while let Ok(work) = receive.recv() {
        let mut request = match work {
            Work::Quit => {
                running = None;
                if let Ok(mut child) = child.lock() {
                    *child = None;
                }
                continue;
            }
            Work::Ask(request) => request,
        };
        let id = request.id;
        // Settings' pick made the model the plan allows (models.rs).
        models::resolve(&mut request);
        let current = || shared.lock().map(|s| s.request == id).unwrap_or(false);
        // Another AI or another model since: started again with it.
        if running
            .as_ref()
            .is_some_and(|e| e.provider() != request.provider || e.model() != request.model)
        {
            running = None;
        }
        // Isle's job, for an AI that starts now, or that takes it with a conversation's first request.
        let job = !request.provider.takes_instructions() && request.asking.sent.is_none();
        if running.is_none() || job {
            let apps = super::desk::app_names();
            request.instructions = ai::instructions(request.asking.notifications.is_some(), &apps);
        }
        if job {
            request.asking.job = request.instructions.clone();
        }
        request.prompt = request.asking.prompt(&context::windows_now());
        if running.is_none() && request.provider == Provider::Claude {
            request.sign_in = sign_in_file(&engine::local(&request));
        }
        if running.is_none() {
            match engine::start(&request, &child) {
                Ok(started) => running = Some(started),
                Err(why) => {
                    if current() {
                        fail(&shared, request.provider, &why);
                        tell();
                    }
                    continue;
                }
            }
        }
        let Some(engine) = running.as_mut() else {
            continue;
        };
        let out = Out {
            shared: &shared,
            current: &current,
            tell: &tell,
        };
        let answered = agent::answer(engine.as_mut(), &request, &out, &child, hwnd);
        // A model the plan refused: asked once more with the plan's default (models.rs).
        let again = |engine: &mut dyn Engine, request: &Request| {
            agent::answer(engine, request, &out, &child, hwnd)
        };
        match models::or_again(answered, &mut running, &mut request, &child, again) {
            Ok(answer) if current() => {
                if let Ok(mut shared) = shared.lock() {
                    let report = &mut shared.report;
                    report.phase = Phase::Reply;
                    report.reply = answer.say.trim().to_owned();
                    report.listen = answer.listen;
                    report.draft.clear();
                    report.activity.clear();
                    report.turn += 1;
                    // What it did on the way counts as done, as what is left to do with the reply does.
                    let worked = answer.checked || !answer.tools.is_empty();
                    shared.ran = answer.ran;
                    actions_for(answer.actions, answer.checked, worked, &mut shared);
                }
                tell();
            }
            Ok(_) => {}
            Err(why) => {
                // Stopped or out of time, its process is gone; after any other failure it may be half way.
                running = None;
                if current() {
                    if why == TOO_LONG {
                        let error = format!("{} took too long", request.provider.name());
                        let failure =
                            Failure::from((error.as_str(), "Try again, or ask for less at once."));
                        show_failure(&shared, request.provider, failure);
                    } else if why != STOPPED {
                        fail(&shared, request.provider, &why);
                    }
                    tell();
                }
            }
        }
    }
}

/// The actions an answer asked for that are still to run, kept for the island's thread: those run and `checked`
/// on the way are not run again, bar what waits for the island to close (isled's `answer.checked`).
fn actions_for(actions: Vec<serde_json::Value>, checked: bool, worked: bool, shared: &mut Shared) {
    let runnable: Vec<serde_json::Value> = actions
        .into_iter()
        .filter(|action| !checked || after_close(action))
        .filter(|action| {
            let kind = action["type"].as_str().unwrap_or_default();
            ai::known(kind) && !is_tool(action) && kind != "run"
        })
        .collect();
    shared.report.acted = worked || !runnable.is_empty();
    if let Ok(mut pending) = ACTIONS.lock() {
        *pending = runnable;
    }
}

/// The last answer's actions, waiting for the island's thread.
static ACTIONS: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());

/// `why` explained in the island's words (isled's `brain::explain`), as the report.
fn fail(shared: &Arc<Mutex<Shared>>, provider: Provider, why: &str) {
    let failure = explain(provider, why);
    show_failure(shared, provider, failure);
}

fn show_failure(shared: &Arc<Mutex<Shared>>, provider: Provider, failure: Failure) {
    if let Ok(mut shared) = shared.lock() {
        let report = &mut shared.report;
        report.phase = Phase::Error;
        report.error = failure.error;
        report.hint = failure.hint;
        report.sign_in = failure.sign_in;
        report.provider = provider.id().into();
        report.draft.clear();
        report.activity.clear();
        report.reply.clear();
    }
}

/// The time as isled writes it in a request ("Thursday 2026-11-26 14:02"), and today's local day (days since 1970).
fn now_and_today() -> (String, i64) {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe { GetLocalTime() };
    let days = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let now = format!(
        "{} {:04}-{:02}-{:02} {:02}:{:02}",
        days[usize::from(t.wDayOfWeek) % 7],
        t.wYear,
        t.wMonth,
        t.wDay,
        t.wHour,
        t.wMinute
    );
    // Days since 1970 of the local date (the civil calendar's own arithmetic).
    let (y, m, d) = (i64::from(t.wYear), i64::from(t.wMonth), i64::from(t.wDay));
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (now, era * 146_097 + doe - 719_468)
}

/// The key of the alert an answer comes as while the assistant is closed: a click on it opens the assistant.
pub const ASSISTANT_ALERT: &str = "assistant";

impl App {
    /// Opens the assistant ready to type to, the conversation above it when there is one (`_openVoice` with the
    /// mouse).
    /// Whether the assistant is there to use: Settings has it on, and an AI Isle can ask is on this PC (signed in
    /// or not: the island offers the sign-in). With none its ✦, its shortcut and its face stay away, as nothing
    /// would answer; they come by themselves once one is found.
    pub(super) fn assistant_usable(&self) -> bool {
        self.settings.voice_assistant && !ai::installed_here().is_empty()
    }

    /// The closed island's sign that the assistant works: while a request is at work and its view is not open.
    fn assistant_sign(&mut self) {
        let busy = self.island.state != State::Voice && self.assistant.report().phase.working();
        let _ = self
            .island
            .set_assistant_busy(&self.graphics, busy, &self.settings);
        self.follow_ticks();
    }

    /// The closed island opened by a press or by the pointer resting on it: on the assistant while it works there,
    /// else on its pages.
    pub(super) fn open_closed(&mut self) {
        if self.island.assistant_busy() {
            self.assistant_open();
        } else {
            self.open();
        }
    }

    /// The AIs were looked for: the assistant shows or goes with what was found.
    fn assistant_presence(&mut self) {
        let usable = self.assistant_usable();
        if self.island.set_voice_on(usable) {
            self.assistant_shortcut();
            self.island.changed(&self.graphics, &self.settings);
            self.redraw();
        }
    }

    pub(super) fn assistant_open(&mut self) {
        if !self.assistant_usable() {
            return;
        }
        self.expire_chat();
        self.assistant_gather();
        // The installed apps' names read now, off this thread, so the first answer need not wait for them.
        super::desk::warm();
        let history = self.assistant.chat.items.clone();
        let voice = &mut self.island.voice;
        voice.restart();
        voice.close_chat();
        voice.set_history(history);
        // A request still at work shows its progress.
        let report = self.assistant.report();
        if report.phase.working() {
            voice.set_report(report);
        } else {
            voice.start_typing("");
            voice.open_chat();
        }
        self.island.alerts.clear();
        self.island.go(&self.graphics, State::Voice, &self.settings);
        self.take_keys();
        self.assistant_sign();
    }

    /// The selection and the notifications Settings allows, gathered now for the next request (before anything can
    /// move the selection).
    pub(super) fn assistant_gather(&mut self) {
        self.assistant.gathered = super::selection::gather(
            self.settings.voice_use_selection,
            self.settings.voice_read_notifications,
        );
    }

    /// The keys come to the field: the island's window in front, which takes none otherwise (WS_EX_NOACTIVATE),
    /// the window that had them noted to be given them back. Windows may keep them where they are (another window
    /// holds the foreground): the field then shows no caret, and a click on it asks again.
    fn take_keys(&mut self) {
        if self.front() {
            self.island.voice.focused = true;
        }
    }

    /// The island's window in front, its keys Isle's (Esc to close it), the window that had them noted to be given
    /// them back; whether it is (Windows may keep them where they are).
    pub(super) fn front(&mut self) -> bool {
        let hwnd = self.island.hwnd;
        unsafe {
            let before = GetForegroundWindow();
            if before != hwnd {
                let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !(WS_EX_NOACTIVATE.0 as isize));
                // Allowed: the click, the shortcut or the face that asks for it was this window's.
                let _ = SetForegroundWindow(hwnd);
                if GetForegroundWindow() != hwnd {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
                    return false;
                }
                self.assistant.keys_from = (!before.is_invalid()).then_some(before.0 as isize);
            }
            let _ = SetFocus(Some(hwnd));
        }
        true
    }

    /// The keys go back: the island takes none again until asked, and (`back`, while it still has them) the window
    /// that had them gets them again, or the desktop if that one is gone. With none noted (already given up as
    /// another window took them) nothing is handed on: a window of Isle's own clicked (Settings) deactivates the
    /// island before it is in front itself, and the desktop would take its place.
    pub(super) fn give_keys(&mut self, back: bool) {
        let hwnd = self.island.hwnd;
        let before = self.assistant.keys_from.take();
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
            if back && before.is_some() && GetForegroundWindow() == hwnd {
                let to = before
                    .map(|window| HWND(window as *mut _))
                    .filter(|&window| {
                        IsWindow(Some(window)).as_bool() && IsWindowVisible(window).as_bool()
                    })
                    .unwrap_or_else(|| GetShellWindow());
                if !to.is_invalid() {
                    let _ = SetForegroundWindow(to);
                }
            }
        }
        self.island.voice.focused = false;
    }

    /// Closes the assistant; what it works on carries on, and its AI stays up a while.
    pub(super) fn assistant_close(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), CLOSE_TIMER);
            let _ = KillTimer(Some(self.island.hwnd), TYPE_TIMER);
        }
        self.give_keys(true);
        self.island
            .go(&self.graphics, State::Closed, &self.settings);
        self.run_later();
        self.assistant_sign();
    }

    /// The shortcut let go (Windows gives its keys to whoever has them next).
    pub(super) fn assistant_shortcut_away(&mut self) {
        if self.assistant.shortcut {
            unsafe {
                let _ = UnregisterHotKey(Some(self.island.hwnd), HOTKEY as i32);
            }
            self.assistant.shortcut = false;
        }
    }

    /// The shortcut, registered with Windows as Settings has it (none while the assistant is off).
    pub(super) fn assistant_shortcut(&mut self) {
        self.assistant_shortcut_away();
        if !self.assistant_usable() {
            return;
        }
        if let Some((modifiers, key)) = crate::voice::shortcut(&self.settings.voice_shortcut) {
            // Taken by another app, it simply isn't there (the ✦ still opens it).
            self.assistant.shortcut = unsafe {
                RegisterHotKey(
                    Some(self.island.hwnd),
                    HOTKEY as i32,
                    HOT_KEY_MODIFIERS(modifiers) | MOD_NOREPEAT,
                    key,
                )
            }
            .is_ok();
        }
    }

    /// The shortcut pressed: the assistant opens with its field ready; open already, the keys come to the field.
    pub(super) fn assistant_hotkey(&mut self) {
        if self.island.hidden || !self.assistant_usable() {
            return;
        }
        if self.island.state != State::Voice {
            self.assistant_open();
        } else if !self.island.voice.phase().working() {
            self.assistant_ask(Ask::Type);
        }
    }

    /// A click on the assistant.
    pub(super) fn assistant_ask(&mut self, ask: Ask) {
        let ideas = crate::voice::IDEAS;
        match ask {
            Ask::Open => self.assistant_open(),
            // The face too: on Windows a request is typed.
            Ask::Type | Ask::Field | Ask::Face => {
                if !self.island.voice.typing() {
                    self.island.voice.start_typing("");
                }
                self.take_keys();
                self.refit();
            }
            Ask::Send => self.assistant_send(),
            Ask::Idea(index) => {
                let (_, words, send) = ideas[index.min(ideas.len() - 1)];
                self.island.voice.entry = crate::voice::Entry::with(words);
                self.island.voice.changed();
                self.take_keys();
                if send {
                    self.assistant_send();
                } else {
                    self.refit();
                }
            }
            Ask::Run => self.assistant_answer_offer(true),
            Ask::Deny => self.assistant_answer_offer(false),
            Ask::Stop => {
                self.assistant.stop();
                self.assistant_unoffer();
                let report = Report {
                    phase: Phase::Reply,
                    heard: self.island.voice.report.heard.clone(),
                    reply: "Stopped.".into(),
                    turn: self.assistant.handled,
                    ..Report::default()
                };
                self.assistant.set_report(report.clone());
                self.island.voice.set_report(report);
                self.refit();
                self.close_later(crate::voice::ERROR_MS);
            }
            Ask::SignIn => {
                let provider = Provider::from_id(&self.island.voice.report.provider)
                    .unwrap_or(Provider::Claude);
                if !sign_in(provider) {
                    let mut report = self.island.voice.report.clone();
                    report.hint = format!(
                        "Open a terminal, type \u{201c}{}\u{201d} to sign in, then ask again.",
                        provider.sign_in_command()
                    );
                    self.island.voice.set_report(report);
                    self.refit();
                }
            }
            Ask::OpenChat => {
                self.island.voice.open_chat();
                if !self.island.voice.phase().working() {
                    self.island.voice.start_typing("");
                    self.take_keys();
                }
                self.refit();
            }
            Ask::CloseChat => {
                self.island.voice.close_chat();
                self.refit();
            }
            Ask::NewChat => {
                // The old one goes, though Undo brings it back for a moment; then it is deleted.
                let old = std::mem::take(&mut self.assistant.chat);
                self.assistant.drop_conversation(false);
                self.assistant.undone = Some(old);
                self.island.voice.undo = true;
                self.island.voice.set_history(Vec::new());
                self.island.voice.start_typing("");
                self.assistant.save();
                unsafe {
                    SetTimer(
                        Some(self.island.hwnd),
                        UNDO_TIMER,
                        crate::voice::UNDO_MS,
                        None,
                    );
                }
                self.refit();
            }
            Ask::Undo => {
                unsafe {
                    let _ = KillTimer(Some(self.island.hwnd), UNDO_TIMER);
                }
                if let Some(old) = self.assistant.undone.take() {
                    self.assistant.chat = old;
                    self.assistant.save();
                }
                self.island.voice.undo = false;
                self.island
                    .voice
                    .set_history(self.assistant.chat.items.clone());
                self.island.voice.open_chat();
                self.refit();
            }
            Ask::Close => self.assistant_close(),
        }
    }

    /// Fits the island to the view again.
    fn refit(&mut self) {
        self.island.voice.changed();
        if self.island.state == State::Voice {
            self.island.go(&self.graphics, State::Voice, &self.settings);
        }
    }

    fn close_later(&mut self, millis: u32) {
        // An open conversation stays until put away.
        if self.island.voice.chat_open {
            return;
        }
        unsafe {
            SetTimer(Some(self.island.hwnd), CLOSE_TIMER, millis, None);
        }
    }

    /// The conversation is over (its day, its quiet, its length): it goes, with the AI's copy.
    fn expire_chat(&mut self) {
        let (_, today) = now_and_today();
        let keep = Keep::parse(&self.settings.voice_keep_chat);
        if self
            .assistant
            .chat
            .expired(super::island::now_ms(), today, keep)
        {
            self.assistant.drop_conversation(true);
            self.assistant.chat = Chat::default();
            self.assistant.save();
        }
    }

    /// Settings' "Clear the conversation now": gone here and the AI's copy, whatever its age, and the one New chat
    /// put away a moment ago with it.
    pub(super) fn assistant_clear(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), UNDO_TIMER);
        }
        if let Some(old) = self.assistant.undone.take() {
            forget_conversation(&self.assistant.local, &old.provider, &old.conversation);
        }
        self.assistant.drop_conversation(true);
        self.assistant.chat = Chat::default();
        self.assistant.save();
        self.island.voice.undo = false;
        self.island.voice.set_history(Vec::new());
        self.refit();
    }

    /// Sends what was typed (`_ask`): shown at once in the conversation, then asked.
    fn assistant_send(&mut self) {
        let Some(text) = self.island.voice.entry.request() else {
            return;
        };
        self.island.voice.entry = crate::voice::Entry::default();
        self.ask(text, false);
    }

    /// Asks `text` (typed, or `spoken`), with what Isle knows.
    pub(super) fn ask(&mut self, text: String, spoken: bool) {
        self.assistant.told.clear();
        self.assistant.later.clear();
        // A stop of its own: one for the last request, still ending, must not be undone.
        self.assistant.halt = Arc::default();
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), CLOSE_TIMER);
            let _ = KillTimer(Some(self.island.hwnd), WARM_TIMER);
        }
        self.expire_chat();
        let now = super::island::now_ms();
        let (_, today) = now_and_today();
        if self.assistant.chat.items.is_empty() && self.assistant.chat.conversation.is_empty() {
            self.assistant.chat.day = today;
        }
        self.assistant.chat.push(Item {
            role: Role::User,
            text: text.clone(),
            spoken,
            command: String::new(),
            status: String::new(),
            at: now,
        });
        self.assistant.save();
        let report = Report {
            phase: Phase::Thinking,
            heard: text.clone(),
            turn: self.assistant.handled,
            ..Report::default()
        };
        self.assistant.set_report(report.clone());
        self.island
            .voice
            .set_history(self.assistant.chat.items.clone());
        self.island.voice.set_report(report);
        self.refit();
        // The AIs looked for anew for each request, off this thread, and asked once they are (`LOOKED`): one
        // installed or signed in to since the last look is there to answer at once, as on GNOME. A look takes a
        // few milliseconds; the AI's own start, seconds.
        ai::lookup::stale();
        match ai::lookup::looked() {
            Some(found) => self.ask_with(text, &found),
            None => self.assistant.waiting = Some(text),
        }
    }

    /// Asks `text`, already in the conversation, of the AI picked from those `found`.
    fn ask_with(&mut self, text: String, found: &ai::lookup::Looked) {
        let (time, _) = now_and_today();
        let picked = ai::pick(
            &self.settings.voice_provider,
            &found
                .iter()
                .map(|(f, _)| ai::known_of(*f))
                .collect::<Vec<_>>(),
        );
        let provider = match picked {
            Ok(provider) => provider,
            Err(failure) => {
                let provider =
                    Provider::from_id(&self.settings.voice_provider).unwrap_or(Provider::Claude);
                show_failure(&self.assistant.shared, provider, failure);
                self.assistant_message(0);
                return;
            }
        };
        let Some(launch) = found
            .iter()
            .find(|(f, _)| f.provider == provider)
            .and_then(|(_, l)| l.clone())
        else {
            return;
        };
        let model = self.assistant_model(provider);
        // Another AI picked: the conversation with the last one goes, and this one starts anew.
        if self.assistant.chat.provider != provider.id() && !self.assistant.chat.provider.is_empty()
        {
            self.assistant.drop_conversation(true);
            self.assistant.chat.conversation.clear();
            self.assistant.chat.turns = 0;
        }
        self.assistant.chat.provider = provider.id().into();
        self.assistant.provider = Some(provider);
        self.assistant.model = model.clone();
        // A conversation carried on after Isle started again: what the AI was told then is not known, so it is
        // told anew.
        if self.assistant.chat.turns == 0 {
            self.assistant.sent = None;
        } else if self.assistant.sent.is_none() {
            self.assistant.sent = Some(String::new());
        }
        let gathered = self
            .assistant
            .gathered
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let selection = if self.settings.voice_use_selection {
            gathered.selection
        } else {
            String::new()
        };
        let notifications = gathered
            .notifications
            .filter(|_| self.settings.voice_read_notifications);
        let data = self.assistant_data();
        let asking = Asking {
            text,
            data: data.clone(),
            now: time,
            sent: self.assistant.sent.clone(),
            job: String::new(),
            selection,
            notifications,
        };
        self.assistant.asked = data;
        let workspace = self.assistant.local.join("assistant");
        let resume = Some(self.assistant.chat.conversation.clone()).filter(|c| !c.is_empty());
        let id = {
            let Ok(mut shared) = self.assistant.shared.lock() else {
                return;
            };
            shared.request += 1;
            shared.report.provider = provider.id().into();
            shared.request
        };
        let request = Request {
            id,
            provider,
            launch,
            model,
            resume,
            instructions: String::new(),
            prompt: String::new(),
            workspace,
            sign_in: None,
            places: context::places(),
            asking,
            halt: self.assistant.halt.clone(),
        };
        let work = Work::Ask(Box::new(request));
        // One that stopped on an error is gone: another is started for this request.
        if let Some(Err(std::sync::mpsc::SendError(work))) =
            self.assistant.worker().map(|worker| worker.send(work))
        {
            self.assistant.work = None;
            if let Some(worker) = self.assistant.worker() {
                let _ = worker.send(work);
            }
        }
    }

    /// Its MESSAGE came: the worker has work for the island's thread (`what`: ACT, OFFER), or a new report: shown,
    /// an answer kept in the conversation, the view closing on its own time.
    pub(super) fn assistant_message(&mut self, what: usize) {
        if what == LOOKED {
            if let Some(text) = self.assistant.waiting.take() {
                self.ask_with(text, &ai::lookup::last_looked());
            }
            self.assistant_presence();
            if self.settings_window.is_some() {
                self.draw_settings();
            }
            return;
        }
        if what != 0 {
            return self.assistant_asked(what);
        }
        let report = self.assistant.report();
        self.assistant_sign();
        let conversation = self
            .assistant
            .shared
            .lock()
            .ok()
            .and_then(|s| s.conversation.clone());
        if let Some(id) = conversation
            && id != self.assistant.chat.conversation
        {
            self.assistant.chat.conversation = id;
            self.assistant.save();
        }
        let answered = report.phase == Phase::Reply && report.turn != self.assistant.handled;
        if answered {
            self.assistant.handled = report.turn;
            let now = super::island::now_ms();
            // Into the conversation: the commands it ran on its way, then the answer.
            let ran = self
                .assistant
                .shared
                .lock()
                .map(|mut shared| std::mem::take(&mut shared.ran))
                .unwrap_or_default();
            for (command, status) in ran {
                self.assistant
                    .chat
                    .push(Item::command(&command, &status, now));
            }
            // An answer of actions alone ("lock the screen") says nothing to keep.
            if !report.reply.trim().is_empty() {
                self.assistant.chat.push(Item {
                    role: Role::Assistant,
                    text: report.reply.clone(),
                    spoken: false,
                    command: String::new(),
                    status: String::new(),
                    at: now,
                });
            }
            self.assistant.chat.turns += 1;
            // What Isle knew is what the AI now knows.
            self.assistant.sent = Some(std::mem::take(&mut self.assistant.asked));
            self.assistant.save();
            self.run_actions();
            // The AI stays up a while for a follow-up, then goes.
            unsafe {
                SetTimer(Some(self.island.hwnd), WARM_TIMER, KEEP_WARM_MS, None);
            }
        }
        if self.island.state != State::Voice {
            // Closed meanwhile (another window taken up, Esc): the answer comes as an alert, as GNOME's does.
            self.tell_closed(&report, answered);
            return;
        }
        // Typing a new request: the last one's late news is not shown over the field.
        if self.island.voice.typing() && !answered && report.phase != Phase::Error {
            return;
        }
        let phase = report.phase;
        self.island
            .voice
            .set_history(self.assistant.chat.items.clone());
        self.island.voice.set_report(report.clone());
        self.refit();
        if answered {
            // On Windows the assistant is typed to: any answer opens the conversation with the field ready for a
            // follow-up (a question back included), rather than the island closing on it after the reading time.
            // The first answer of a new conversation came with none open (`open_chat` wants a history).
            if !self.island.voice.chat_open {
                self.island.voice.open_chat();
                self.refit();
            }
            if self.island.voice.chat_open {
                // In the conversation the answer is already in the list: the field is ready for the next word.
                unsafe {
                    SetTimer(
                        Some(self.island.hwnd),
                        TYPE_TIMER,
                        crate::voice::TYPE_AGAIN_MS,
                        None,
                    );
                }
            } else {
                self.island.voice.focused = false;
                self.close_later(crate::voice::close_after(&report));
            }
        } else if phase == Phase::Error {
            self.island.voice.focused = false;
            self.close_later(crate::voice::close_after(&report));
        }
    }

    /// One of its TIMERS fired.
    pub(super) fn assistant_timer(&mut self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), id);
        }
        match id {
            CLOSE_TIMER if self.island.state == State::Voice => {
                // Not while the pointer rests on it: it goes once the pointer leaves.
                if self.island.voice.pointer_on && !self.island.voice.typing() {
                    self.close_later(1200);
                } else if !self.island.voice.typing() {
                    self.assistant_close();
                }
            }
            WARM_TIMER => {
                // The phase as last reported, not the view's: an answer that came with the island closed never
                // reached the view, which would say "thinking" for good and keep the AI up.
                if !self.assistant.report().phase.working()
                    && let Some(work) = &self.assistant.work
                {
                    let _ = work.send(Work::Quit);
                }
            }
            TYPE_TIMER if self.island.state == State::Voice && self.island.voice.chat_open => {
                self.island.voice.start_typing("");
                self.take_keys();
                self.refit();
            }
            PROMPT_TIMER => self.assistant_prompt(),
            UNDO_TIMER => {
                // Undo's moment is over: the old conversation is deleted, here and the AI's copy.
                if let Some(old) = self.assistant.undone.take() {
                    forget_conversation(&self.assistant.local, &old.provider, &old.conversation);
                }
                self.island.voice.undo = false;
                self.refit();
            }
            _ => {}
        }
    }

    /// A key while the field has the keys: whether it was the field's.
    pub(super) fn assistant_key(&mut self, message: u32, wparam: WPARAM) -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
            VK_RETURN, VK_RIGHT,
        };
        use windows::Win32::UI::WindowsAndMessaging::{WM_CHAR, WM_KEYDOWN};
        if self.island.state != State::Voice {
            return false;
        }
        let key = wparam.0 as u16;
        if message == WM_KEYDOWN && key == VK_ESCAPE.0 {
            // Esc closes the assistant, conversation and all, at once (controller.js's `collapse`).
            self.assistant_close();
            return true;
        }
        if !self.island.voice.typing() {
            // An answer or an error on show, the island still holding the keys: a letter typed brings the field
            // back with it, as a click on the keyboard does (it was swallowed before).
            let letter = message == WM_CHAR && key >= 0x20 && key != 0x7F;
            if !letter || self.island.voice.phase().working() {
                return false;
            }
            self.island.voice.start_typing("");
        }
        let control = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
        let entry = &mut self.island.voice.entry;
        match message {
            WM_CHAR => {
                let unit = key;
                // A character outside the first plane comes as two halves.
                if (0xD800..0xDC00).contains(&unit) {
                    self.high_surrogate = Some(unit);
                    return true;
                }
                let units: Vec<u16> = match self.high_surrogate.take() {
                    Some(high) if (0xDC00..0xE000).contains(&unit) => vec![high, unit],
                    _ => vec![unit],
                };
                let text = String::from_utf16_lossy(&units);
                if text.chars().all(|c| !c.is_control()) {
                    entry.insert(&text);
                }
            }
            WM_KEYDOWN => match key {
                k if k == VK_RETURN.0 => {
                    self.assistant_send();
                    return true;
                }
                k if k == VK_BACK.0 => entry.backspace(control),
                k if k == VK_DELETE.0 => entry.delete(),
                k if k == VK_LEFT.0 => entry.left(),
                k if k == VK_RIGHT.0 => entry.right(),
                k if k == VK_HOME.0 => entry.home(),
                k if k == VK_END.0 => entry.end(),
                // Ctrl+V: the clipboard's text, on one line.
                0x56 if control => {
                    let pasted = super::selection::clipboard_text();
                    let entry = &mut self.island.voice.entry;
                    entry.insert(&pasted);
                }
                _ => return false,
            },
            _ => return false,
        }
        self.island.voice.typed();
        self.refit();
        true
    }

    /// The window lost the keys (another window in front): the island takes none again until asked, and the
    /// assistant closes, as a click outside GNOME's closes it (its grab; controller.js's `_setKeyboard`). Left open
    /// it would have no keys, so Esc could not close it. What it works on carries on, and its answer comes as an
    /// alert (`tell_closed`).
    pub(super) fn assistant_inactive(&mut self) {
        if self.island.voice.focused || self.assistant.keys_from.is_some() {
            self.give_keys(false);
            self.island.voice.changed();
        }
        if self.island.state == State::Voice {
            self.assistant_close();
        }
    }

    /// An answer, or what went wrong, come with the assistant closed: an alert that opens it again when clicked
    /// (alerts.js's `assistant`). A failure is told once; nothing for speech in which nothing was heard.
    fn tell_closed(&mut self, report: &Report, answered: bool) {
        let failed = report.phase == Phase::Error;
        if !(answered || failed) || (failed && report.heard_nothing) {
            return;
        }
        let said = if failed {
            if report.error.is_empty() {
                "Something went wrong".to_owned()
            } else {
                report.error.clone()
            }
        } else {
            let plain = crate::voice::plain(&report.reply);
            if plain.trim().is_empty() {
                "Done".to_owned()
            } else {
                plain
            }
        };
        if failed {
            if self.assistant.told == said {
                return;
            }
            self.assistant.told = said.clone();
        }
        let length = said.chars().count() as u32;
        self.post(Alert {
            key: ASSISTANT_ALERT,
            lead: Lead::Icon(if failed {
                "isle-warning-symbolic"
            } else {
                "isle-sparkle-symbolic"
            }),
            title: said,
            // An answer may take three lines, so a question at its end still shows.
            title_lines: 3,
            subtitle: if failed {
                report.hint.clone()
            } else {
                "Isle Assistant".into()
            },
            tone: Some(if failed {
                crate::look::RED
            } else {
                crate::look::GREEN
            }),
            motion: Some(if failed {
                crate::motion::IconMotion::Shake
            } else {
                crate::motion::IconMotion::Bounce
            }),
            // Long enough to read, as the open assistant gives it (STATUS_DURATION, ANSWER_MAX_DURATION).
            millis: (2600 + 45 * length).min(8000),
            ..Alert::default()
        });
    }
}

/// The user's Claude Code sign-in settings, in a file of Isle's own (as isled hands them over): on the command line
/// any program could read an API key in them.
fn sign_in_file(local: &Path) -> Option<PathBuf> {
    let path = local.join("claude-sign-in.json");
    let text = std::fs::read_to_string(claude_config().join("settings.json")).ok();
    match text.as_deref().and_then(shared::sign_in_settings) {
        Some(json) => {
            let _ = std::fs::create_dir_all(local);
            std::fs::write(&path, json).ok().map(|()| path)
        }
        None => {
            let _ = std::fs::remove_file(&path);
            None
        }
    }
}

/// Opens a console with `provider`'s CLI to sign in (`openSignIn`): it asks there, and Isle never handles the code.
/// The CLI itself in a console of its own (an npm one run by Node), never through cmd.exe; the console goes once it
/// is done.
fn sign_in(provider: Provider) -> bool {
    // As last looked for (looking may wait on the disk); looked for again before the next request, signed in then.
    ai::lookup::stale();
    let Some(launch) = ai::lookup::last_looked()
        .into_iter()
        .find_map(|(found, launch)| launch.filter(|_| found.provider == provider))
    else {
        return false;
    };
    let rest: Vec<&str> = provider.sign_in_command().split(' ').skip(1).collect();
    Command::new(&launch.program)
        .args(&launch.before)
        .args(rest)
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .is_ok()
}
