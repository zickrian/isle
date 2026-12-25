// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

mod claude;
mod codex;
mod file;
pub mod hook;
mod json_hooks;
mod live;
mod version;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use futures_util::StreamExt;
use inotify::{EventMask, Inotify, WatchMask};
use log::{debug, warn};
use serde::Serialize;
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep_until};
use zbus::names::UniqueName;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{fdo, interface};

use self::live::Live;
use crate::assistant::{Installed, Provider};

/// A config file is looked at again once it has been quiet this long.
const SETTLE: Duration = Duration::from_millis(250);

// What a hook sends and how it is checked are every system's: isle-core's agents.
use isle_core::agents::{ANSWER_WITHIN, Limiter, MAX_WAITING, STILL_ASKING, cut};
pub use isle_core::agents::{Event, Request};

/// The AIs whose alerts Isle can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ai {
    Claude,
    Codex,
}

impl Ai {
    const ALL: [Ai; 2] = [Ai::Claude, Ai::Codex];

    /// As Settings and the hooks name it.
    fn id(self) -> &'static str {
        match self {
            Ai::Claude => "claude",
            Ai::Codex => "codex",
        }
    }

    /// Settings' or a hook's name back to the AI; `None` for one Isle has no hooks for.
    fn from_id(id: &str) -> Option<Ai> {
        Self::ALL.into_iter().find(|ai| ai.id() == id)
    }

    /// What the island calls it.
    fn name(self) -> &'static str {
        match self {
            Ai::Claude => "Claude Code",
            Ai::Codex => "Codex",
        }
    }

    /// The config file its hooks go in.
    fn config(self) -> PathBuf {
        match self {
            Ai::Claude => claude::settings_path(),
            Ai::Codex => codex::config_path(),
        }
    }

    /// Where Isle's hooks are: Codex's hooks.json, or its config.toml's `notify` for an older Codex.
    fn hooks_file(self) -> PathBuf {
        match self {
            Ai::Codex if json_hooks::hooked(&codex::hooks_path(), &codex::SPEC) => {
                codex::hooks_path()
            }
            _ => self.config(),
        }
    }

    /// When its config files (Codex's hooks.json and config.toml) last changed, in ms since the epoch; 0 for none.
    fn edited_ms(self) -> u64 {
        let files = match self {
            Ai::Claude => vec![self.config()],
            Ai::Codex => vec![self.config(), codex::hooks_path()],
        };
        files
            .iter()
            .filter_map(|file| {
                std::fs::metadata(file)
                    .and_then(|meta| meta.modified())
                    .ok()
            })
            .filter_map(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|since| since.as_millis() as u64)
            .max()
            .unwrap_or(0)
    }

    /// Whether its program is installed.
    fn found(self) -> bool {
        match self {
            Ai::Claude => Provider::Claude.program().is_some(),
            Ai::Codex => Provider::Codex.program().is_some(),
        }
    }

    /// Whether Isle's hook is in its config now.
    fn hooked(self) -> bool {
        match self {
            Ai::Claude => claude::hooked(&self.config()),
            Ai::Codex => codex::hooked(&self.config()),
        }
    }

    /// Puts Isle's hooks in its config, pointing at this isled, with each step of its sessions if `live`;
    /// whether that changed them.
    fn hook(self, live: bool) -> anyhow::Result<bool> {
        let isled = isled_path()?;
        let isled = isled
            .to_str()
            .with_context(|| format!("isled's path {} is not UTF-8", isled.display()))?;
        match self {
            Ai::Claude => {
                let command = claude::command(isled, "claude");
                claude::install(&self.config(), &command, claude::spec(live))
            }
            Ai::Codex => {
                let command = claude::command(isled, "codex");
                codex::install(&self.config(), isled, &command, live)
            }
        }
    }

    /// Whether there was a hook to take out.
    fn unhook(self) -> anyhow::Result<bool> {
        match self {
            Ai::Claude => claude::remove(&self.config()),
            Ai::Codex => codex::remove(&self.config()),
        }
    }
}

/// This isled, as hooks run it. Replaced while running (an update), the kernel adds " (deleted)".
fn isled_path() -> anyhow::Result<PathBuf> {
    let exe = std::env::current_exe().context("could not find isled's own path")?;
    let exe = exe
        .to_str()
        .and_then(|path| path.strip_suffix(" (deleted)"))
        .map_or(exe.clone(), PathBuf::from);
    Ok(std::fs::canonicalize(&exe).unwrap_or(exe))
}

/// One AI as Settings shows it: installed, and hooked; and when its config files last changed (ms since the epoch, 0
/// for none), so an edit is published too and the island tries a hook refused before.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
struct Status {
    found: bool,
    hooked: bool,
    edited_ms: u64,
}

/// Both AIs' status, for the `Agents` property.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
struct Agents {
    claude: Status,
    codex: Status,
}

impl Agents {
    /// Read from disk each time, so a hook added or removed by hand shows.
    fn read() -> Self {
        let status = |ai: Ai| Status {
            found: ai.found(),
            hooked: ai.hooked(),
            edited_ms: ai.edited_ms(),
        };
        Self {
            claude: status(Ai::Claude),
            codex: status(Ai::Codex),
        }
    }
}

/// Why `ai`'s alerts couldn't be turned on or off, in a line for the island, from the `error` logged.
fn refusal(ai: Ai, error: &str) -> String {
    isle_core::agents::refusal(ai.name(), error)
}

/// Whether GNOME's screen is locked (its ScreenSaver says so within a second); unknown counts as not.
async fn screen_locked(bus: &zbus::Connection) -> bool {
    let call = bus.call_method(
        Some("org.gnome.ScreenSaver"),
        "/org/gnome/ScreenSaver",
        Some("org.gnome.ScreenSaver"),
        "GetActive",
        &(),
    );
    match tokio::time::timeout(Duration::from_secs(1), call).await {
        Ok(Ok(reply)) => reply.body().deserialize::<bool>().unwrap_or(false),
        _ => false,
    }
}

/// Whether the island is there to answer asks, as the extension last said (see `SetPresent`).
#[derive(Debug, Clone, Default, PartialEq)]
enum Island {
    /// Never told (an older extension never says): taken as there, as before.
    #[default]
    Unknown,
    /// There, in GNOME Shell on this bus name: the name leaving the bus takes the island with it.
    There(UniqueName<'static>),
    Gone,
}

impl Island {
    /// GNOME Shell's bus name, while it has the island.
    fn shell(&self) -> Option<UniqueName<'static>> {
        match self {
            Island::There(shell) => Some(shell.clone()),
            _ => None,
        }
    }
}

/// Permissions waiting for the user, by id, and where each answer goes; and whether anyone can answer.
#[derive(Default)]
struct Asks {
    waiting: HashMap<String, oneshot::Sender<String>>,
    island: Island,
}

impl Asks {
    /// The island came, in GNOME Shell on bus name `shell`, or went (`None`): then every ask waiting is
    /// let go, and the AIs ask in their terminals.
    fn island(&mut self, shell: Option<UniqueName<'static>>) {
        self.island = match shell {
            Some(shell) => Island::There(shell),
            None => {
                for (_, answer) in self.waiting.drain() {
                    answer.send(String::new()).ok();
                }
                Island::Gone
            }
        };
    }

    /// GNOME Shell's `shell` left the bus: the island it had is gone, not one a newer shell has.
    fn left(&mut self, shell: &UniqueName<'_>) {
        if matches!(&self.island, Island::There(there) if there == shell) {
            self.island(None);
        }
    }

    /// Takes ask `id` to wait for `answer`; false with no island there, or too many waiting already.
    fn wait(&mut self, id: String, answer: oneshot::Sender<String>) -> bool {
        if self.island == Island::Gone || self.waiting.len() >= MAX_WAITING {
            return false;
        }
        self.waiting.insert(id, answer);
        true
    }
}

/// Agent alerts and permission asks, between the hooks and the island.
#[derive(Default)]
pub struct AgentsService {
    limiter: std::sync::Mutex<Limiter>,
    asks: std::sync::Mutex<Asks>,
    asked: std::sync::atomic::AtomicU64,
    live: Arc<Live>,
    /// Held while the AIs' configs are written, one change at a time.
    configs: tokio::sync::Mutex<()>,
}

impl AgentsService {
    /// The asks waiting, and the island.
    fn asks(&self) -> std::sync::MutexGuard<'_, Asks> {
        self.asks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Gives the AIs already hooked the hooks they should have now: the sessions wanted or not, or an AI
    /// updated. The ids of those whose hooks changed.
    async fn refresh(&self) -> Vec<String> {
        let _turn = self.configs.lock().await;
        let live = self.live.on();
        let changed = tokio::task::spawn_blocking(move || {
            let hooked = Ai::ALL.into_iter().filter(|ai| ai.hooked());
            hooked
                .filter(|ai| {
                    ai.hook(live).unwrap_or_else(|err| {
                        warn!("could not change {}'s hooks: {err:#}", ai.name());
                        false
                    })
                })
                .map(|ai| ai.id().to_owned())
                .collect()
        });
        changed.await.unwrap_or_default()
    }
}

#[interface(name = "io.github.zickrian.isle.Agents1")]
impl AgentsService {
    /// Puts Isle's hook in `provider`'s config, or takes it out. GNOME Shell's to ask, no other program's.
    async fn set_hooked(
        &self,
        provider: &str,
        on: bool,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        crate::caller::shell_only(connection, &header).await?;
        let ai = Ai::from_id(provider)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("no AI called `{provider}`")))?;
        let live = self.live.on();
        let done = {
            let _turn = self.configs.lock().await;
            tokio::task::spawn_blocking(move || if on { ai.hook(live) } else { ai.unhook() })
                .await
                .map_err(|err| fdo::Error::Failed(err.to_string()))?
        };
        if let Err(err) = self.agents_changed(&emitter).await {
            warn!("could not publish the AI alerts: {err}");
        }
        // The details go to the log; the island says it in a line anyone reads.
        done.map(drop).map_err(|err| {
            warn!("could not change {}'s hooks: {err:#}", ai.name());
            fdo::Error::Failed(refusal(ai, &format!("{err:#}")))
        })
    }

    /// Whether the island shows the agents' sessions: only then are they kept, and their hooks put in. The ids
    /// of the AIs whose hooks changed (Codex has the user look them over). GNOME Shell's only.
    async fn set_live(
        &self,
        on: bool,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        crate::caller::shell_only(connection, &header).await?;
        self.live.set(on);
        Ok(self.refresh().await)
    }

    /// From `isled --agent-hook`: one step of a session, as JSON `{from, signal, agent}`.
    async fn signal(&self, json: &str) -> fdo::Result<()> {
        let sent = live::Sent::read(json).map_err(fdo::Error::InvalidArgs)?;
        self.live.take(sent);
        Ok(())
    }

    /// The agents' sessions, as JSON. GNOME Shell's only.
    async fn sessions(
        &self,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> fdo::Result<String> {
        crate::caller::shell_only(connection, &header).await?;
        Ok(self.live.json())
    }

    /// To GNOME Shell alone: `Sessions` has something new.
    #[zbus(signal)]
    async fn sessions_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    /// From `isled --agent-hook`: JSON `{provider, kind, project, cwd, message, session}`.
    async fn report(
        &self,
        json: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let event: Event =
            serde_json::from_str(json).map_err(|err| fdo::Error::InvalidArgs(err.to_string()))?;
        let event = event.checked().map_err(fdo::Error::InvalidArgs)?;
        let allowed = self
            .limiter
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .allow(&event, std::time::Instant::now());
        if !allowed {
            debug!(
                "dropped a {} {} event: too soon",
                event.provider, event.kind
            );
            return Ok(());
        }
        // What an agent says is GNOME Shell's to hear, no other program's.
        let Some(emitter) = crate::caller::to_shell(&emitter).await else {
            return Ok(());
        };
        let json = serde_json::to_string(&event).unwrap_or_default();
        Ok(Self::event(&emitter, &json).await?)
    }

    /// From `isled --agent-hook`: a `Request` as JSON. Waits for the user's "allow", "always" or "deny";
    /// "" when the island will not answer, and the AI then asks in its own terminal.
    async fn decide(
        &self,
        json: &str,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<String> {
        let request: Request =
            serde_json::from_str(json).map_err(|err| fdo::Error::InvalidArgs(err.to_string()))?;
        let mut request = request.checked().map_err(fdo::Error::InvalidArgs)?;
        let number = self
            .asked
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        request.id = format!("{}-{number}", request.provider);
        let call = std::mem::take(&mut request.call);
        // No island to show it (Isle off, the screen locked): the AI asks in its terminal at once.
        let island = self.asks().island.clone();
        if island == Island::Gone {
            return Ok(String::new());
        }
        // Never told (isled restarted meanwhile): the screen locked has no island either.
        if island == Island::Unknown && screen_locked(connection).await {
            return Ok(String::new());
        }
        let dbus = zbus::fdo::DBusProxy::new(connection).await.ok();
        // GNOME Shell gone from the bus (it stopped or restarted) took the island with it.
        if let Some(shell) = island.shell()
            && !on_bus(dbus.as_ref(), &shell).await
        {
            self.asks().left(&shell);
        }
        // What an agent asks may hold secrets: GNOME Shell's to hear, no other program's. With none on the
        // bus nobody can answer.
        let Some(emitter) = crate::caller::to_shell(&emitter).await else {
            return Ok(String::new());
        };
        let (answer, answered) = oneshot::channel();
        let shell = {
            let mut asks = self.asks();
            if !asks.wait(request.id.clone(), answer) {
                return Ok(String::new());
            }
            asks.island.shell()
        };
        let shown = serde_json::to_string(&request).unwrap_or_default();
        Self::asking(&emitter, &shown).await?;
        let asker = header.sender().map(|name| name.to_owned());
        let watched: Vec<UniqueName<'static>> = asker.into_iter().chain(shell).collect();
        let decision = wait_for_answer(dbus.as_ref(), &watched, answered).await;
        // Over, one way or another: the island lets it go.
        let still = self.asks().waiting.remove(&request.id);
        if still.is_some() {
            Self::withdrawn(&emitter, &request.id).await.ok();
        }
        if !decision.is_empty() {
            self.live
                .answered(&request.provider, &request.session, call);
        }
        Ok(decision)
    }

    /// Whether the island is there to answer asks: the extension says so as it starts, and not as it goes
    /// (Isle turned off, the screen locked). GNOME Shell's only.
    async fn set_present(
        &self,
        present: bool,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> fdo::Result<()> {
        crate::caller::shell_only(connection, &header).await?;
        let shell = header
            .sender()
            .filter(|_| present)
            .map(|name| name.to_owned());
        self.asks().island(shell);
        Ok(())
    }

    /// The island's answer to permission `id`: "allow", "always" or "deny" ("" lets the AI ask itself).
    async fn resolve(
        &self,
        id: &str,
        decision: &str,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> fdo::Result<()> {
        crate::caller::shell_only(connection, &header).await?;
        if !["allow", "always", "deny", ""].contains(&decision) {
            return Err(fdo::Error::InvalidArgs(format!(
                "no such answer `{}`",
                cut(decision, 20)
            )));
        }
        let answer = self.asks().waiting.remove(id);
        if let Some(answer) = answer {
            answer.send(decision.to_owned()).ok();
        }
        Ok(())
    }

    /// To GNOME Shell alone: an AI asks a permission, the JSON `Decide` got, with its `id` for `Resolve`.
    #[zbus(signal)]
    async fn asking(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;

    /// To GNOME Shell alone: permission `id` needs no answer any more (answered in the terminal, or it waited
    /// too long).
    #[zbus(signal)]
    async fn withdrawn(emitter: &SignalEmitter<'_>, id: &str) -> zbus::Result<()>;

    /// JSON `{claude: {found, hooked}, codex: {found, hooked}}`, read afresh.
    #[zbus(property)]
    fn agents(&self) -> String {
        serde_json::to_string(&Agents::read()).unwrap_or_default()
    }

    /// To GNOME Shell alone: an AI needs the user or finished, the checked event as JSON.
    #[zbus(signal)]
    async fn event(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;
}

/// The user's answer, or "" if none comes in time or one of `watched` leaves the bus: the hook asking (the
/// AI moved on), or GNOME Shell with the island.
async fn wait_for_answer(
    dbus: Option<&fdo::DBusProxy<'_>>,
    watched: &[UniqueName<'static>],
    mut answered: oneshot::Receiver<String>,
) -> String {
    let deadline = Instant::now() + ANSWER_WITHIN;
    loop {
        tokio::select! {
            answer = &mut answered => return answer.unwrap_or_default(),
            () = tokio::time::sleep(STILL_ASKING) => {
                if Instant::now() >= deadline {
                    return String::new();
                }
                for name in watched {
                    if !on_bus(dbus, name).await {
                        return String::new();
                    }
                }
            }
        }
    }
}

/// Whether `name` is still on the bus; true when that can't be told.
async fn on_bus(dbus: Option<&fdo::DBusProxy<'_>>, name: &UniqueName<'_>) -> bool {
    match dbus {
        Some(dbus) => dbus
            .name_has_owner(name.as_ref().into())
            .await
            .unwrap_or(true),
        None => true,
    }
}

/// Tells GNOME Shell whenever the agents' sessions change.
pub async fn tell_sessions(iface: InterfaceRef<AgentsService>) {
    let live = iface.get().await.live.clone();
    loop {
        live.next_change().await;
        if let Some(emitter) = crate::caller::to_shell(iface.signal_emitter()).await
            && let Err(err) = AgentsService::sessions_changed(&emitter).await
        {
            debug!("could not tell of the agents' sessions: {err}");
        }
    }
}

/// Publishes `Agents` again whenever an AI's config file changes (the user, or the AI, edited it).
pub async fn watch(iface: InterfaceRef<AgentsService>) {
    let mut published = Agents::read();
    loop {
        if let Err(err) = watch_configs(&iface, &mut published).await {
            debug!("stopped watching the AIs' configs: {err}");
            return;
        }
    }
}

/// Returns when a config folder came or went, to watch afresh.
async fn watch_configs(
    iface: &InterfaceRef<AgentsService>,
    published: &mut Agents,
) -> anyhow::Result<()> {
    let inotify = Inotify::init()?;
    let mut watches = inotify.watches();
    let files: Vec<PathBuf> = Ai::ALL
        .into_iter()
        .map(Ai::config)
        .chain([codex::hooks_path()])
        .collect();
    // Also where their programs land when installed (npm, nvm, volta, bun…), so a new one is found at once.
    // A folder not there yet is watched through its nearest parent until it appears.
    let home = dirs::home_dir().unwrap_or_default();
    let mut ahead: Vec<(inotify::WatchDescriptor, std::ffi::OsString)> = Vec::new();
    let mut watch_or_ahead = |dir: &Path, mask: WatchMask| {
        if watches.add(dir, mask | WatchMask::MASK_ADD).is_ok() {
            return;
        }
        let mut below = dir;
        while let Some(parent) = below.parent() {
            if parent.is_dir() {
                let appear = WatchMask::CREATE | WatchMask::MOVED_TO | WatchMask::MASK_ADD;
                if let (Ok(wd), Some(name)) = (watches.add(parent, appear), below.file_name()) {
                    ahead.push((wd, name.to_owned()));
                }
                break;
            }
            below = parent;
        }
    };
    for dir in crate::assistant::install_dirs(&home)
        .into_iter()
        .chain([PathBuf::from("/usr/bin")])
        .filter(|dir| dir.starts_with(&home) || dir.is_dir())
    {
        watch_or_ahead(
            &dir,
            WatchMask::CREATE | WatchMask::MOVED_TO | WatchMask::DELETE,
        );
    }
    let nvm_nodes = std::env::var_os("NVM_DIR")
        .filter(|dir| !dir.is_empty())
        .map_or_else(|| home.join(".nvm"), PathBuf::from)
        .join("versions/node");
    watch_or_ahead(&nvm_nodes, WatchMask::CREATE | WatchMask::MOVED_TO);
    let nodes = watches
        .add(
            &nvm_nodes,
            WatchMask::CREATE | WatchMask::MOVED_TO | WatchMask::MASK_ADD,
        )
        .ok();
    let mut watched = false;
    for file in &files {
        let Some(dir) = file.parent() else { continue };
        let changes = WatchMask::CLOSE_WRITE
            | WatchMask::MOVED_TO
            | WatchMask::MOVED_FROM
            | WatchMask::CREATE
            | WatchMask::DELETE
            | WatchMask::DELETE_SELF
            | WatchMask::MOVE_SELF;
        if watches.add(dir, changes).is_ok() {
            watched = true;
        } else if let Some(parent) = dir.parent()
            && watches
                .add(parent, WatchMask::CREATE | WatchMask::MOVED_TO)
                .is_ok()
        {
            // The folder appearing (the AI's first run).
            watched = true;
        }
    }
    if !watched {
        std::future::pending::<()>().await;
    }
    let programs = [
        std::ffi::OsStr::new("claude"),
        std::ffi::OsStr::new("codex"),
    ];
    let names: Vec<&std::ffi::OsStr> = files
        .iter()
        .flat_map(|file| [file.file_name(), file.parent().and_then(Path::file_name)])
        .flatten()
        .chain(programs)
        .collect();
    let mut events = inotify.into_event_stream([0u8; 1024])?;
    let mut due = None;
    let mut again = false;
    loop {
        tokio::select! {
            event = events.next() => {
                let event = event.context("inotify stopped")??;
                let gone = EventMask::DELETE_SELF | EventMask::MOVE_SELF | EventMask::IGNORED | EventMask::Q_OVERFLOW;
                let named = event.name.as_deref().is_some_and(|name| names.contains(&name));
                let new_node = nodes.as_ref() == Some(&event.wd);
                let appeared = ahead
                    .iter()
                    .any(|(wd, name)| *wd == event.wd && event.name.as_deref() == Some(name.as_os_str()));
                if event.mask.intersects(gone) || new_node || appeared || (named && event.mask.contains(EventMask::ISDIR)) {
                    again = true;
                } else if !named {
                    continue;
                }
                due = Some(Instant::now() + SETTLE);
            }
            () = sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => {
                due = None;
                let service = iface.get().await;
                // Another version may know more of a session's steps, or fewer.
                if service.live.on() {
                    service.refresh().await;
                }
                let now = Agents::read();
                if now != *published {
                    *published = now;
                    if let Err(err) = service.agents_changed(iface.signal_emitter()).await {
                        warn!("could not publish the AI alerts: {err}");
                    }
                }
                if again {
                    return Ok(());
                }
            }
        }
    }
}

/// For `isled --doctor`: whether each AI's alerts are on.
pub fn report() -> String {
    let lines: Vec<String> = Ai::ALL
        .into_iter()
        .map(|ai| {
            let state = match (ai.found(), ai.hooked()) {
                (_, true) => format!("on ({})", ai.hooks_file().display()),
                (true, false) => "off".to_owned(),
                (false, false) => "off (not installed)".to_owned(),
            };
            format!("  {}: {state}", ai.name())
        })
        .collect();
    lines.join("\n")
}

/// `isled --unhook-all`: takes Isle's hooks out of every AI's config, as Isle is uninstalled.
pub fn unhook_all() {
    for ai in Ai::ALL {
        let name = ai.name();
        match ai.unhook() {
            Ok(true) => println!("{name}: alerts removed from {}", ai.config().display()),
            Ok(false) => println!("{name}: no alerts were set up"),
            Err(err) => println!("{name}: could not remove the alerts: {err:#}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_reads_plainly() {
        let broken = "/home/u/.claude/settings.json is not valid JSON; fix it first: expected value at line 3";
        let said = refusal(Ai::Claude, broken);
        assert_eq!(
            said,
            "Claude Code’s settings file has a mistake. Isle connects once it is fixed."
        );
        let taken = refusal(
            Ai::Codex,
            "Codex already sends its notifications to another program",
        );
        assert_eq!(taken, "Codex already sends its alerts to another app.");
        let denied = refusal(
            Ai::Codex,
            "could not write /home/u/.codex/hooks.json: Permission denied",
        );
        assert!(!denied.contains('/') && denied.starts_with("Isle couldn’t change Codex"));
        // The hooks file's own words for a file of the wrong shape.
        for broken in [
            serde_json::json!([]),
            serde_json::json!({"hooks": 1}),
            serde_json::json!({"hooks": {"Stop": 1}}),
        ] {
            let err = json_hooks::add_hooks(&mut broken.clone(), "isled", &codex::SPEC)
                .context("in /home/u/.codex/hooks.json")
                .unwrap_err();
            let said = refusal(Ai::Codex, &format!("{err:#}"));
            assert!(said.contains("settings file has a mistake"), "{said}");
        }
    }

    #[test]
    fn asks_wait_only_while_the_island_is_there() {
        let shell = UniqueName::try_from(":1.12").unwrap();
        let mut asks = Asks::default();
        // Never told (an older extension): asks wait, as before.
        let (answer, mut first) = oneshot::channel();
        assert!(asks.wait("claude-0".into(), answer));
        asks.island(Some(shell.clone()));
        let (answer, mut second) = oneshot::channel();
        assert!(asks.wait("codex-1".into(), answer));
        // Another shell leaving the bus changes nothing; this one leaving lets every ask go at once.
        asks.left(&UniqueName::try_from(":1.40").unwrap());
        assert!(first.try_recv().is_err() && asks.waiting.len() == 2);
        asks.left(&shell);
        assert_eq!(first.try_recv().unwrap(), "");
        assert_eq!(second.try_recv().unwrap(), "");
        assert!(asks.waiting.is_empty());
        // Gone: a new ask doesn't wait, until the island is back.
        let (answer, _) = oneshot::channel();
        assert!(!asks.wait("codex-2".into(), answer));
        asks.island(Some(UniqueName::try_from(":1.77").unwrap()));
        let (answer, _) = oneshot::channel();
        assert!(asks.wait("codex-3".into(), answer));
        // Turned off: the same.
        asks.island(None);
        assert!(asks.waiting.is_empty() && asks.island == Island::Gone);
        // At most `MAX_WAITING` at once.
        asks.island(Some(shell));
        for number in 0..MAX_WAITING {
            assert!(asks.wait(format!("claude-{number}"), oneshot::channel().0));
        }
        assert!(!asks.wait("claude-x".into(), oneshot::channel().0));
    }

    #[test]
    fn agents_are_published_as_json() {
        let agents = Agents {
            claude: Status {
                found: true,
                hooked: false,
                edited_ms: 42,
            },
            codex: Status::default(),
        };
        assert_eq!(
            serde_json::to_string(&agents).unwrap(),
            r#"{"claude":{"found":true,"hooked":false,"edited_ms":42},"codex":{"found":false,"hooked":false,"edited_ms":0}}"#
        );
    }
}
