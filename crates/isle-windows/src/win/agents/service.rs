// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Isle's side of the agents' hooks, off the island's thread (as isled's agents/mod.rs is on Linux): a thread
//! waits for hooks on the pipe, each hook served on a small thread of its own (an ask waits for the user up to
//! ANSWER_WITHIN, looking every STILL_ASKING whether its hook is still there); another puts Isle's hooks in or
//! takes them out when asked, and watches for Claude Code or Codex being installed. What they hear goes to the
//! island in `News`, with a message to its window.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use isle_core::agents::hooks::{self, Hook};
use isle_core::agents::{ANSWER_WITHIN, Event, Limiter, MAX_WAITING, Request, STILL_ASKING};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    GetShortPathNameW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    REPLACEFILE_WRITE_THROUGH, ReplaceFileW,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::HSTRING;

use super::MESSAGE;
use super::pipe::{self, Owned, Pipe, Security, Step, User};
use crate::agents::{ANSWERS, Agent, Answer, Said, Stamp, line, program_dirs, stamp};

/// A hook has this long to say what it wants.
const SAY_WITHIN: Duration = Duration::from_secs(1);
/// Files and folders are looked at again once they have been quiet this long (isled's SETTLE).
const SETTLE: Duration = Duration::from_millis(250);
/// A hook is served on a thread this small: it only reads a line, waits and writes one.
const STACK: usize = 64 * 1024;

/// What the island hears.
pub enum News {
    /// An AI needs the user, or is done.
    Event(Event),
    /// An AI asks a permission; answered with `Service::resolve`.
    Asking(Request),
    /// Permission `id` needs no answer any more (answered in the terminal, the hook gone, or it waited too long).
    Withdrawn(String),
    /// Which AIs are on this computer, and which have Isle's hook, in `Agent::ALL`'s order.
    Status { found: [bool; 2], hooked: [bool; 2] },
    /// Isle's hook put in (`on`) or taken out, or why not.
    Hooked {
        agent: Agent,
        on: bool,
        error: Option<String>,
    },
}

#[derive(Default)]
struct Shared {
    news: VecDeque<News>,
    /// The asks waiting, by id, and where each answer goes.
    waiting: HashMap<String, mpsc::Sender<String>>,
    limiter: Limiter,
    asked: u64,
    /// Hooks to put in (true) or take out, in turn.
    commands: VecDeque<(Agent, bool)>,
}

/// The island's window, for the threads (a window handle is only a number to them).
#[derive(Clone, Copy)]
struct Window(usize);

impl Window {
    fn tell(self) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as *mut _)), MESSAGE, WPARAM(0), LPARAM(0));
        }
    }
}

/// The event that wakes the watcher for a command.
struct Wake(Owned);

// An event handle is the system's, usable from any thread.
unsafe impl Send for Wake {}
unsafe impl Sync for Wake {}

pub struct Service {
    shared: Arc<Mutex<Shared>>,
    wake: Option<Arc<Wake>>,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Service {
    /// Starts serving hooks and watching for the AIs, telling `hwnd`.
    pub fn start(hwnd: HWND) -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let window = Window(hwnd.0 as usize);
        let serving = shared.clone();
        let _ = std::thread::Builder::new()
            .name("isle-agents".into())
            .stack_size(STACK * 2)
            .spawn(move || serve(window, &serving));
        let wake = unsafe { CreateEventW(None, false, false, None) }
            .ok()
            .map(|event| Arc::new(Wake(Owned(event))));
        if let Some(wake) = wake.clone() {
            let watching = shared.clone();
            let _ = std::thread::Builder::new()
                .name("isle-agents-watch".into())
                .stack_size(STACK * 4)
                .spawn(move || watch(window, &watching, &wake));
        }
        Self { shared, wake }
    }

    /// What was heard since last asked.
    pub fn news(&self) -> Vec<News> {
        lock(&self.shared).news.drain(..).collect()
    }

    /// The island's answer to ask `id`: "allow", "always", "deny", or "" (the AI asks in its terminal).
    pub fn resolve(&self, id: &str, answer: &str) {
        let sender = lock(&self.shared).waiting.remove(id);
        if let Some(sender) = sender {
            let _ = sender.send(answer.to_owned());
        }
    }

    /// Puts `agent`'s hook in, or takes it out, off the island's thread; `News::Hooked` says how it went.
    pub fn set(&self, agent: Agent, on: bool) {
        let Some(wake) = &self.wake else {
            lock(&self.shared).news.push_back(News::Hooked {
                agent,
                on,
                error: Some(format!(
                    "Isle couldn\u{2019}t change {}\u{2019}s settings. Try again.",
                    agent.name()
                )),
            });
            return;
        };
        lock(&self.shared).commands.push_back((agent, on));
        unsafe {
            let _ = SetEvent(wake.0.0);
        }
    }
}

/// Waits for hooks on the pipe, one after another; each served on its own thread.
fn serve(window: Window, shared: &Arc<Mutex<Shared>>) {
    let Some(user) = User::current() else { return };
    let (Some(name), Some(security)) = (pipe::name(&user), Security::for_user(&user)) else {
        return;
    };
    let mut first = true;
    let mut failures = 0u32;
    loop {
        // Made first by another program (a second Isle cannot run: the name was taken by someone else): no hook is
        // ever told anything there; the hooks ask in their terminals.
        let Some(instance) = pipe::listen(&name, &security, first) else {
            if first {
                return;
            }
            failures += 1;
            std::thread::sleep(Duration::from_secs(u64::from(failures.min(30))));
            continue;
        };
        first = false;
        if !pipe::accept(&instance) {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        failures = 0;
        // A hook of this user's in another session is that session's island's: closed without a word.
        if !pipe::client_here(&instance) {
            continue;
        }
        let Some(pipe) = Pipe::new(instance) else {
            continue;
        };
        let shared = shared.clone();
        let _ = std::thread::Builder::new()
            .name("isle-agents-hook".into())
            .stack_size(STACK)
            .spawn(move || hook(window, &shared, pipe));
    }
}

/// One hook: what it says, and (an ask) the user's answer back.
fn hook(window: Window, shared: &Mutex<Shared>, mut pipe: Pipe) {
    let Step::Line(said) = pipe.line(SAY_WITHIN) else {
        return;
    };
    match serde_json::from_slice::<Said>(&said) {
        Ok(Said::Report(event)) => {
            let Ok(event) = event.checked() else { return };
            let mut shared = lock(shared);
            if shared.limiter.allow(&event, Instant::now()) {
                shared.news.push_back(News::Event(event));
                drop(shared);
                window.tell();
            }
        }
        Ok(Said::Decide(request)) => {
            let answer = decide(window, shared, &pipe, request);
            pipe.write(&line(&Answer { answer }));
        }
        Err(_) => {}
    }
}

/// Shows the ask and waits for the user's answer; "" if none comes in time, or the hook goes (answered in the
/// terminal), or too many wait already.
fn decide(window: Window, shared: &Mutex<Shared>, pipe: &Pipe, request: Request) -> String {
    let Ok(mut request) = request.checked() else {
        return String::new();
    };
    let (answer, answered) = mpsc::channel();
    {
        let mut shared = lock(shared);
        if shared.waiting.len() >= MAX_WAITING {
            return String::new();
        }
        request.id = format!("{}-{}", request.provider, shared.asked);
        shared.asked += 1;
        shared.waiting.insert(request.id.clone(), answer);
        shared.news.push_back(News::Asking(request.clone()));
    }
    window.tell();
    let deadline = Instant::now() + ANSWER_WITHIN;
    let decision = loop {
        match answered.recv_timeout(STILL_ASKING) {
            Ok(answer) => break answer,
            Err(mpsc::RecvTimeoutError::Disconnected) => break String::new(),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if Instant::now() >= deadline || !pipe.open() {
                    break String::new();
                }
            }
        }
    };
    // Over, one way or another: the island lets it go.
    let mut shared = lock(shared);
    if shared.waiting.remove(&request.id).is_some() {
        shared.news.push_back(News::Withdrawn(request.id));
        drop(shared);
        window.tell();
    }
    if ANSWERS.contains(&decision.as_str()) {
        decision
    } else {
        String::new()
    }
}

/// Where this user's things are.
struct Places {
    profile: PathBuf,
    roaming: Option<PathBuf>,
    local: Option<PathBuf>,
}

impl Places {
    fn now() -> Option<Self> {
        let profile = std::env::var_os("USERPROFILE")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)?;
        let folder = |name: &str| {
            std::env::var_os(name)
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from)
        };
        Some(Self {
            profile,
            roaming: folder("APPDATA"),
            local: folder("LOCALAPPDATA"),
        })
    }

    fn home(&self, agent: Agent) -> PathBuf {
        agent.home(|name| std::env::var(name).ok(), &self.profile)
    }

    fn file(&self, agent: Agent) -> PathBuf {
        agent.hooks_file(&self.home(agent))
    }

    fn dirs(&self) -> Vec<PathBuf> {
        // The PATH Isle started with, and what Windows has it as now (an AI installed since).
        let mut path = std::env::var("PATH").unwrap_or_default();
        for dir in crate::win::paths::path_now() {
            path.push(';');
            path.push_str(&dir.to_string_lossy());
        }
        // Not on a network: a share that cannot be reached would hold each look up for many seconds.
        program_dirs(
            Some(&path),
            &self.profile,
            self.roaming.as_deref(),
            self.local.as_deref(),
        )
        .into_iter()
        .filter(|dir| {
            let text = dir.to_string_lossy();
            !(text.starts_with(r"\\") || text.starts_with("//") || crate::win::paths::network(dir))
        })
        .collect()
    }

    fn status(&self) -> ([bool; 2], [bool; 2]) {
        let dirs = self.dirs();
        let found = Agent::ALL.map(|agent| agent.found(&dirs, &self.home(agent)));
        let hooked = Agent::ALL.map(|agent| hooked(&self.file(agent), agent));
        (found, hooked)
    }
}

/// Puts hooks in or takes them out when asked, and says which AIs are here and hooked whenever that may have
/// changed (their folders or programs appearing). A hook refused is tried again once the AI's file has changed
/// (the user fixed it), its folder watched meanwhile.
fn watch(window: Window, shared: &Mutex<Shared>, wake: &Wake) {
    let Some(places) = Places::now() else { return };
    let mut told = None;
    let mut due = Some(Instant::now());
    let mut refused: [Option<Stamp>; 2] = [None, None];
    loop {
        // What is watched: the user's folder (an AI's settings folder made), and where their programs land.
        let mut folders = vec![(places.profile.clone(), FILE_NOTIFY_CHANGE_DIR_NAME)];
        folders.extend(
            [places.profile.join(".local").join("bin")]
                .into_iter()
                .chain(places.roaming.as_ref().map(|r| r.join("npm")))
                .filter(|dir| dir.is_dir())
                .map(|dir| (dir, FILE_NOTIFY_CHANGE_FILE_NAME)),
        );
        folders.extend(
            Agent::ALL
                .into_iter()
                .filter(|agent| refused[*agent as usize].is_some())
                .map(|agent| places.home(agent))
                .filter(|dir| dir.is_dir())
                .map(|dir| {
                    (
                        dir,
                        FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                    )
                }),
        );
        let changes: Vec<Owned> = folders
            .iter()
            .filter_map(|(dir, what)| unsafe {
                FindFirstChangeNotificationW(&HSTRING::from(dir.as_os_str()), false, *what).ok()
            })
            .map(Owned)
            .collect();
        let mut handles: Vec<HANDLE> = vec![wake.0.0];
        handles.extend(changes.iter().map(|c| c.0));
        loop {
            let wait = due.map_or(INFINITE, |at| {
                at.saturating_duration_since(Instant::now()).as_millis() as u32
            });
            let woke = unsafe { WaitForMultipleObjects(&handles, false, wait) };
            if woke == WAIT_OBJECT_0 {
                let commands: Vec<(Agent, bool)> = lock(shared).commands.drain(..).collect();
                for (agent, on) in commands {
                    let error = if on {
                        install(&places.file(agent), agent).err()
                    } else {
                        remove(&places.file(agent), agent).err()
                    };
                    refused[agent as usize] =
                        (on && error.is_some()).then(|| stamp(&places.file(agent)));
                    lock(shared)
                        .news
                        .push_back(News::Hooked { agent, on, error });
                    window.tell();
                }
                due = Some(Instant::now());
            } else if woke == WAIT_TIMEOUT {
                due = None;
                for agent in Agent::ALL {
                    let file = places.file(agent);
                    if refused[agent as usize].is_some_and(|was| was != stamp(&file)) {
                        let error = install(&file, agent).err();
                        refused[agent as usize] = error.is_some().then(|| stamp(&file));
                        lock(shared).news.push_back(News::Hooked {
                            agent,
                            on: true,
                            error,
                        });
                        window.tell();
                    }
                }
                let (found, hooked) = places.status();
                if told != Some((found, hooked)) {
                    told = Some((found, hooked));
                    lock(shared).news.push_back(News::Status { found, hooked });
                    window.tell();
                }
                // A folder may have come or gone: watched afresh.
                break;
            } else if woke.0 > WAIT_OBJECT_0.0 && (woke.0 as usize) < handles.len() {
                let change = handles[woke.0 as usize];
                unsafe {
                    let _ = FindNextChangeNotification(change);
                }
                due = Some(Instant::now() + SETTLE);
            } else {
                // Something wrong with a watch: look again in a while rather than spin.
                std::thread::sleep(Duration::from_secs(5));
                due = Some(Instant::now());
                break;
            }
        }
        for change in changes {
            unsafe {
                let _ = FindCloseChangeNotification(change.0);
            }
            std::mem::forget(change);
        }
    }
}

/// Isle as the AIs run it: this program, and its 8.3 name for a shell that can't take a space.
fn this_isle() -> Result<(String, Option<String>), String> {
    let exe =
        std::env::current_exe().map_err(|err| format!("could not find Isle's own path: {err}"))?;
    let exe = exe
        .to_str()
        .ok_or_else(|| format!("Isle's path {} is not Unicode", exe.display()))?
        .to_owned();
    let wide = HSTRING::from(exe.as_str());
    let mut short = vec![0u16; 1024];
    let length = unsafe { GetShortPathNameW(&wide, Some(&mut short)) } as usize;
    let short = (length > 0 && length < short.len())
        .then(|| String::from_utf16_lossy(&short[..length]))
        .filter(|short| *short != exe);
    Ok((exe, short))
}

/// Whether Isle's hooks are all in `file`, and the program they run is still there.
pub fn hooked(file: &Path, agent: Agent) -> bool {
    hooks::hooked_in(read(file).ok().flatten().as_deref(), agent.spec())
}

/// Puts Isle's hooks in `file` (or points them at this Isle); a file that is not JSON is never written.
pub fn install(file: &Path, agent: Agent) -> Result<(), String> {
    let (exe, short) = this_isle()?;
    let (command, args) = agent.hook(&exe, short.as_deref());
    let text = read(file).map_err(|err| format!("could not read {}: {err}", file.display()))?;
    let mut settings = hooks::parse(text.as_deref())
        .map_err(|err| format!("{} is not valid JSON; fix it first: {err}", file.display()))?;
    let hook = Hook {
        command: &command,
        args,
    };
    let changed = hooks::add_hooks(&mut settings, &hook, agent.spec())
        .map_err(|err| format!("in {}: {err}", file.display()))?;
    if changed {
        save(file, &settings, text.as_deref())?;
    }
    Ok(())
}

/// Takes Isle's hooks out of `file`; whether there were any.
pub fn remove(file: &Path, agent: Agent) -> Result<bool, String> {
    let Some(text) =
        read(file).map_err(|err| format!("could not read {}: {err}", file.display()))?
    else {
        return Ok(false);
    };
    let mut settings = hooks::parse(Some(&text))
        .map_err(|err| format!("{} is not valid JSON; fix it first: {err}", file.display()))?;
    let removed = hooks::remove_hooks(&mut settings, agent.spec());
    if removed {
        save(file, &settings, Some(&text))?;
    }
    Ok(removed)
}

/// `isle.exe --unhook-all`: Isle's hooks out of every AI's settings, as Isle is uninstalled.
pub fn unhook_all() {
    let Some(places) = Places::now() else { return };
    for agent in Agent::ALL {
        let _ = remove(&places.file(agent), agent);
    }
}

/// The file's text; none when there is no such file.
fn read(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// `settings` written as the AIs write them, the user's file first kept as `<name>.isle-backup` (once), then
/// the whole new file put in place at once, keeping the old one's permissions (ReplaceFileW). A link is followed,
/// so settings kept elsewhere stay there.
fn save(path: &Path, settings: &serde_json::Value, old: Option<&str>) -> Result<(), String> {
    let text = hooks::render(settings, old).map_err(|err| err.to_string())?;
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let sibling = |suffix: &str| {
        let mut name = target.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        target.with_file_name(name)
    };
    let backup = sibling(".isle-backup");
    if target.exists() && backup.symlink_metadata().is_err() {
        std::fs::copy(&target, &backup)
            .map_err(|err| format!("could not back up {}: {err}", path.display()))?;
    }
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|err| format!("could not write {}: {err}", path.display()))?;
    }
    let temporary = sibling(".isle-tmp");
    let _ = std::fs::remove_file(&temporary);
    let written = std::fs::write(&temporary, text)
        .map_err(|err| err.to_string())
        .and_then(|()| {
            let (from, to) = (
                HSTRING::from(temporary.as_os_str()),
                HSTRING::from(target.as_os_str()),
            );
            unsafe {
                if target.exists() {
                    ReplaceFileW(&to, &from, None, REPLACEFILE_WRITE_THROUGH, None, None)
                } else {
                    MoveFileExW(
                        &from,
                        &to,
                        MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                    )
                }
            }
            .map_err(|err| err.message())
        });
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written.map_err(|err| format!("could not write {}: {err}", path.display()))
}
