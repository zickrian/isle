// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

mod app_log;
mod asks;
mod claude;
mod codex;
mod codex_server;
mod file;
pub mod hook;
mod json_hooks;
mod live;
mod messages;
mod open;
mod opencode;
mod version;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use futures_util::StreamExt;
use inotify::{EventMask, Inotify, WatchMask};
use log::{debug, warn};
use serde::{Deserialize, Serialize};
use tokio::time::{Instant, sleep_until};
use zbus::names::UniqueName;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{fdo, interface};

use self::asks::{Asks, Island, Refused, Turn, on_bus, screen_locked, wait_for_answer};
use self::live::Live;
use self::messages::{Messages, Reads};
use crate::assistant::{Installed, Provider};

/// A config file is looked at again once it has been quiet this long.
const SETTLE: Duration = Duration::from_millis(250);

// What a hook sends and how it is checked are every system's: isle-core's agents.
use isle_core::agents::ask::Ask;
use isle_core::agents::session::{Origin, Phase};
use isle_core::agents::signal::Signal;
pub use isle_core::agents::{Event, Request};
use isle_core::agents::{Limiter, cut, message, signal};

/// The AIs whose alerts Isle can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ai {
    Claude,
    Codex,
    Opencode,
}

impl Ai {
    const ALL: [Ai; 3] = [Ai::Claude, Ai::Codex, Ai::Opencode];

    /// As Settings and the hooks name it.
    fn id(self) -> &'static str {
        match self {
            Ai::Claude => "claude",
            Ai::Codex => "codex",
            Ai::Opencode => "opencode",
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
            Ai::Opencode => "OpenCode",
        }
    }

    /// The config file its hooks go in, or the plugin they are.
    fn config(self) -> PathBuf {
        match self {
            Ai::Claude => claude::settings_path(),
            Ai::Codex => codex::config_path(),
            Ai::Opencode => opencode::plugin_path(),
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
            Ai::Opencode => vec![self.config(), opencode::package_path()],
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
            Ai::Opencode => opencode::found(),
        }
    }

    /// Whether Isle's hook is in its config now.
    fn hooked(self) -> bool {
        match self {
            Ai::Claude => claude::hooked(&self.config()),
            Ai::Codex => codex::hooked(&self.config()),
            Ai::Opencode => opencode::hooked(&self.config()),
        }
    }

    /// The configs of the user's other accounts.
    fn others(self) -> Vec<PathBuf> {
        match self {
            Ai::Claude => claude::other_settings(),
            Ai::Codex | Ai::Opencode => Vec::new(),
        }
    }

    /// The names of the user's accounts, the usual one's ("") first; none for an AI that has one alone.
    fn accounts(self) -> Vec<String> {
        match self {
            Ai::Claude => crate::accounts::folders()
                .into_iter()
                .map(|account| account.name)
                .collect(),
            Ai::Codex | Ai::Opencode => Vec::new(),
        }
    }

    /// Puts Isle's hooks in its config, pointing at this isled, with each step of its sessions if `live`, and in
    /// those of `others`; whether that changed them. One of those that can't be written is only logged.
    fn hook(self, live: bool, others: &[PathBuf]) -> anyhow::Result<bool> {
        let isled = isled_path()?;
        let isled = isled
            .to_str()
            .with_context(|| format!("isled's path {} is not UTF-8", isled.display()))?;
        match self {
            Ai::Claude => {
                let command = claude::command(isled, "claude");
                // Asked once for all the accounts: one slow to say it holds this up once.
                let found = live.then(claude::version).flatten();
                let install =
                    |path: &Path| claude::install(path, &command, claude::spec(live, found, path));
                let mut changed = install(&self.config())?;
                for path in others {
                    changed |= install(path).unwrap_or_else(|err| {
                        warn!("could not add the hooks of another account: {err:#}");
                        false
                    });
                }
                Ok(changed)
            }
            Ai::Codex => {
                let command = claude::command(isled, "codex");
                codex::install(&self.config(), isled, &command, live)
            }
            Ai::Opencode => {
                opencode::install(&self.config(), &opencode::package_path(), isled, live)
            }
        }
    }

    /// Whether there was a hook to take out.
    fn unhook(self) -> anyhow::Result<bool> {
        match self {
            Ai::Claude => {
                // Each on its own: one that can't be read keeps no other from being cleaned.
                let files = std::iter::once(self.config()).chain(claude::any_settings());
                let done: Vec<_> = files.map(|path| claude::remove(&path)).collect();
                done.into_iter().try_fold(false, |any, one| Ok(any | one?))
            }
            Ai::Codex => codex::remove(&self.config()),
            Ai::Opencode => opencode::remove(&self.config()),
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
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
struct Status {
    found: bool,
    hooked: bool,
    edited_ms: u64,
    /// The user's accounts, by name ("" for the usual one), of an AI that can have several.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    accounts: Vec<String>,
}

/// Each AI's status, for the `Agents` property.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
struct Agents {
    claude: Status,
    codex: Status,
    opencode: Status,
}

impl Agents {
    /// `read`, off the threads that serve the bus: an AI may be asked its version.
    async fn now() -> Self {
        let read = tokio::task::spawn_blocking(Self::read).await;
        read.unwrap_or_default()
    }

    /// Read from disk each time, so a hook added or removed by hand shows.
    fn read() -> Self {
        let status = |ai: Ai| Status {
            found: ai.found(),
            hooked: ai.hooked(),
            edited_ms: ai.edited_ms(),
            accounts: ai.accounts(),
        };
        Self {
            claude: status(Ai::Claude),
            codex: status(Ai::Codex),
            opencode: status(Ai::Opencode),
        }
    }
}

/// Why `ai`'s alerts couldn't be turned on or off, in a line for the island, from the `error` logged.
fn refusal(ai: Ai, error: &str) -> String {
    isle_core::agents::refusal(ai.name(), error)
}

/// The longest question or plan a hook sends.
const MAX_ASKED: usize = 256 * 1024;
/// The longest permission or event it sends, an edit's change in it: any program can send one.
const MAX_SENT: usize = 1024 * 1024;

fn read_sent<T: serde::de::DeserializeOwned>(json: &str) -> fdo::Result<T> {
    if json.len() > MAX_SENT {
        return Err(fdo::Error::InvalidArgs("too long".into()));
    }
    serde_json::from_str(json).map_err(|err| fdo::Error::InvalidArgs(err.to_string()))
}

/// What `isled --agent-hook` sends of a question or a plan: whose it is, the subagent's name if one asks, and the
/// tool call as the agent made it.
#[derive(Debug, Serialize, Deserialize)]
struct Asked {
    from: Origin,
    #[serde(default)]
    name: String,
    tool: String,
    input: serde_json::Value,
}

impl Asked {
    fn read(json: &str) -> Result<Self, String> {
        if json.len() > MAX_ASKED {
            return Err("too long".into());
        }
        let asked: Asked = serde_json::from_str(json).map_err(|err| err.to_string())?;
        Ok(Self {
            from: asked.from.checked()?,
            name: cut(&asked.name, 40),
            ..asked
        })
    }
}

/// Agent alerts and permission asks, between the hooks and the island.
#[derive(Default)]
pub struct AgentsService {
    limiter: std::sync::Mutex<Limiter>,
    asks: std::sync::Mutex<Asks>,
    live: Arc<Live>,
    /// Held while the AIs' configs are written, one change at a time: the other accounts' given hooks so far, so one
    /// the user takes them out of by hand is let be.
    configs: tokio::sync::Mutex<Vec<PathBuf>>,
}

impl AgentsService {
    /// The asks waiting, and the island.
    fn asks(&self) -> std::sync::MutexGuard<'_, Asks> {
        self.asks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn messages(&self) -> std::sync::MutexGuard<'_, Messages> {
        self.live.messages()
    }

    /// Has the island ask what `turn` does, told of it by `show` with its id, and waits for the answer; "" when
    /// the island will not answer.
    async fn put(
        &self,
        connection: &zbus::Connection,
        header: &zbus::message::Header<'_>,
        emitter: &SignalEmitter<'_>,
        turn: Turn,
        ask: Option<(Ask, Option<u32>)>,
        show: impl AsyncFnOnce(&SignalEmitter<'_>, String) -> zbus::Result<()>,
    ) -> fdo::Result<String> {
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
        let Some(emitter) = crate::caller::to_shell(emitter).await else {
            return Ok(String::new());
        };
        let (id, answered, shell) = {
            let mut asks = self.asks();
            let (ask, server) = ask.unzip();
            let Some((id, answered)) = asks.wait(turn.clone(), ask, server.flatten()) else {
                return Ok(String::new());
            };
            (id, answered, asks.island.shell())
        };
        if let Err(err) = show(&emitter, id.clone()).await {
            self.asks().over(&id);
            return Err(err.into());
        }
        let asker = header.sender().map(|name| name.to_owned());
        let watched: Vec<UniqueName<'static>> = asker.into_iter().chain(shell).collect();
        let answer = wait_for_answer(dbus.as_ref(), &watched, answered).await;
        // Over, one way or another: the island lets it go, unless it can answer it in the terminal still.
        let gone = {
            let mut asks = self.asks();
            (asks.lapse(&id) || answer.is_empty()) && !asks.keeps(&id)
        };
        if gone {
            Self::withdrawn(&emitter, &id).await.ok();
        }
        if !answer.is_empty() {
            self.live
                .answered(&turn.provider, &turn.session, &turn.helper, turn.call);
        }
        Ok(answer)
    }

    /// Has the island let go of `over`.
    async fn withdraw(emitter: &SignalEmitter<'_>, over: Vec<String>) {
        if over.is_empty() {
            return;
        }
        if let Some(emitter) = crate::caller::to_shell(emitter).await {
            for id in over {
                Self::withdrawn(&emitter, &id).await.ok();
            }
        }
    }

    /// Whether another account was found since the last `refresh`.
    async fn unhooked(&self) -> bool {
        let given = self.configs.lock().await;
        claude::other_settings()
            .iter()
            .any(|path| !given.contains(path))
    }

    /// Gives the AIs already hooked the hooks they should have now: the sessions wanted or not, or an AI
    /// updated. The ids of those whose hooks changed.
    async fn refresh(&self) -> Vec<String> {
        let mut given = self.configs.lock().await;
        let live = self.live.on();
        let before = given.clone();
        let changed = tokio::task::spawn_blocking(move || {
            let mut after = Vec::new();
            let hooked = Ai::ALL.into_iter().filter(|ai| ai.hooked());
            let changed = hooked
                .filter(|ai| {
                    let mut others = ai.others();
                    others.retain(|path| !before.contains(path) || claude::hooked(path));
                    after.extend(others.iter().cloned());
                    ai.hook(live, &others).unwrap_or_else(|err| {
                        warn!("could not change {}'s hooks: {err:#}", ai.name());
                        false
                    })
                })
                .map(|ai| ai.id().to_owned())
                .collect();
            (changed, after)
        });
        let (changed, after) = changed.await.unwrap_or_default();
        for path in after {
            if !given.contains(&path) {
                given.push(path);
            }
        }
        changed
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
            tokio::task::spawn_blocking(move || {
                if on {
                    ai.hook(live, &ai.others())
                } else {
                    ai.unhook()
                }
            })
            .await
            .map_err(|err| fdo::Error::Failed(err.to_string()))?
        };
        if !on && done.is_ok() {
            self.live.forget(ai.id());
        }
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
        let changed = self.refresh().await;
        if on {
            tokio::spawn(open::tell(self.live.clone()));
        }
        Ok(changed)
    }

    /// From `isled --agent-hook`: one step of a session, as JSON `{from, signal, agent}`.
    async fn signal(
        &self,
        json: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let sent = live::Sent::read(json).map_err(fdo::Error::InvalidArgs)?;
        let over = self.asks().passed(&sent);
        Self::withdraw(&emitter, over).await;
        if sent.from.helper.is_empty() {
            let (provider, session) = (&sent.from.provider, &sent.from.session);
            match sent.signal {
                Signal::Prompted if !sent.woken => self.messages().prompted(provider, session),
                Signal::Ended => self.messages().over(provider, session),
                _ => {}
            }
        }
        let held = self.asks().held(&sent.from);
        self.live.take(sent, &held);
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
        let event: Event = read_sent(json)?;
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
        let request: Request = read_sent(json)?;
        let mut request = request.checked().map_err(fdo::Error::InvalidArgs)?;
        let turn = Turn {
            provider: request.provider.clone(),
            session: request.session.clone(),
            helper: std::mem::take(&mut request.helper),
            call: std::mem::take(&mut request.call),
            at: live::now(),
        };
        let show = async |emitter: &SignalEmitter<'_>, id: String| {
            request.id = id;
            let shown = serde_json::to_string(&request).unwrap_or_default();
            Self::asking(emitter, &shown).await
        };
        self.put(connection, &header, &emitter, turn, None, show)
            .await
    }

    /// From `isled --agent-hook`: a question or a plan, as JSON `{from, name, tool, input}`. Waits for the user's
    /// reply, as JSON (see isle-core's `ask::Reply`); "" when the island will not answer: the terminal asks too.
    async fn ask(
        &self,
        json: &str,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<String> {
        if !self.asks().questions() {
            return Ok(String::new());
        }
        let asked = Asked::read(json).map_err(fdo::Error::InvalidArgs)?;
        // Read here, not in the hook: any program of the session can call this.
        let ask = Ask::of(&asked.tool, &asked.input)
            .ok_or_else(|| fdo::Error::InvalidArgs("nothing the island can show whole".into()))?;
        let turn = Turn {
            provider: asked.from.provider.clone(),
            session: asked.from.session.clone(),
            helper: asked.from.helper.clone(),
            call: signal::call(&asked.tool, &asked.input),
            at: asked.from.at,
        };
        let codex = turn.provider == "codex" && turn.helper.is_empty();
        let server = match codex && message::is_thread(&turn.session) {
            true => codex_server::serving(&asked.from.pids).await,
            false => None,
        };
        let show = async |emitter: &SignalEmitter<'_>, id: String| {
            let from = &asked.from;
            let shown = serde_json::json!({
                "id": id, "provider": from.provider, "account": from.account, "session": from.session,
                "project": from.project, "pids": from.pids, "helper": asked.name, "ask": ask,
                "stays": server.is_some(), "held": matches!(ask, Ask::Form { .. }),
            });
            Self::questioned(emitter, &shown.to_string()).await
        };
        let what = Some((ask.clone(), server));
        self.put(connection, &header, &emitter, turn, what, show)
            .await
    }

    /// Whether the island takes the agents' questions and plans too; off, those waiting go back to their
    /// terminals. GNOME Shell's only.
    async fn set_questions(
        &self,
        on: bool,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        crate::caller::shell_only(connection, &header).await?;
        let over = self.asks().set_questions(on);
        Self::withdraw(&emitter, over).await;
        Ok(())
    }

    /// The user's reply, as JSON, to question or plan `id`. Refused if it does not answer just what was asked, which
    /// goes on waiting. One already back in Codex's terminal is answered there: `Failed` if that did not take
    /// it, and it can be answered again. `Failed` too for one over, which is `Withdrawn`. GNOME Shell's only.
    async fn answer(
        &self,
        id: &str,
        reply: &str,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        crate::caller::shell_only(connection, &header).await?;
        let kept = self.asks().answer(id, reply);
        let (kept, reply) = match kept {
            Ok(None) => return Ok(()),
            Ok(Some(kept)) => kept,
            Err(Refused::Misfit(why)) => return Err(fdo::Error::InvalidArgs(why)),
            Err(Refused::Over) => {
                Self::withdraw(&emitter, vec![id.to_owned()]).await;
                return Err(fdo::Error::Failed("It is not asked any more".into()));
            }
        };
        let turn = &kept.turn;
        let given = codex_server::answer(kept.server, &turn.session, &kept.ask, &reply).await;
        if let Err(err) = given {
            warn!("could not answer Codex's question in its terminal: {err:#}");
            // Otherwise it stays, to be answered again.
            if err.is::<codex_server::Closed>() && self.asks().taken(id) {
                Self::withdraw(&emitter, vec![id.to_owned()]).await;
            }
            return Err(fdo::Error::Failed("Codex did not take it".into()));
        }
        self.asks().taken(id);
        self.live
            .answered(&turn.provider, &turn.session, &turn.helper, turn.call);
        Ok(())
    }

    /// From `isled --listen --agent-hook`: waits for what the user writes on the island to the session of an `Origin`,
    /// as JSON. "" once another waits for it, or with messages off. An isled's only: what the user writes is for the agent.
    async fn listen(
        &self,
        json: &str,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> fdo::Result<String> {
        crate::caller::isled_only(connection, &header, &isled_path()).await?;
        let from: Origin = read_sent(json)?;
        let from = from.checked().map_err(fdo::Error::InvalidArgs)?;
        let Some(name) = header.sender().map(|name| name.to_owned()) else {
            return Ok(String::new());
        };
        let dbus = fdo::DBusProxy::new(connection).await?;
        let mut leaves = dbus
            .receive_name_owner_changed_with_args(&[(0, name.as_str())])
            .await?;
        let listening = self.messages().listen(&from.provider, &from.session);
        let Some((number, given)) = listening else {
            return Ok(String::new());
        };
        // Gone before that was watched for.
        let left = !on_bus(Some(&dbus), &name).await;
        let heard = tokio::select! {
            biased;
            heard = given => heard.unwrap_or_default(),
            _ = async { if left { None } else { leaves.next().await } } => String::new(),
        };
        self.messages().left(number);
        Ok(heard)
    }

    /// Sends what the user wrote to a session of `provider`'s: whether it reads it "now", "later" (its turn over) or
    /// "next" (Codex stopped by the user: once they write in its terminal).
    /// GNOME Shell's only.
    async fn send(
        &self,
        provider: &str,
        session: &str,
        text: &str,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> fdo::Result<String> {
        crate::caller::shell_only(connection, &header).await?;
        let text = message::checked(text)
            .ok_or_else(|| fdo::Error::InvalidArgs("Too long, or nothing to send".into()))?;
        let refused = |why: &str| fdo::Error::Failed(why.into());
        if !self.messages().on() {
            return Err(refused("Messages are off in Settings"));
        }
        let phase = self.live.phase(provider, session);
        let phase = phase.ok_or_else(|| refused("That session is over"))?;
        let reads = match provider {
            "claude" | "opencode" => self
                .messages()
                .give(provider, session, text, phase == Phase::Working)
                .map_err(refused)?,
            "codex" => {
                messages::to_codex(session, &text).await.map_err(|err| {
                    warn!("could not send Codex a message: {err:#}");
                    refused("Codex did not take it")
                })?;
                match phase {
                    Phase::Working => Reads::Later,
                    Phase::Idle => Reads::Next,
                    _ => Reads::Now,
                }
            }
            _ => return Err(refused("It takes no messages from here")),
        };
        Ok(reads.word().into())
    }

    /// Whether the user writes to the agents from the island; off, none waits for it. GNOME Shell's only.
    async fn set_messages(
        &self,
        on: bool,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> fdo::Result<()> {
        crate::caller::shell_only(connection, &header).await?;
        self.messages().set(on);
        Ok(())
    }

    /// To GNOME Shell alone: an agent has a question or a plan, as JSON `{id, provider, account, session, project,
    /// pids, helper, ask, stays}`, with its `id` for `Answer`; `stays` when that takes it after `Resolve` gave it back.
    #[zbus(signal)]
    async fn questioned(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;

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

    /// The island's answer to permission `id`: "allow", "always" or "deny" ("" lets the AI ask itself, a question or a
    /// plan too). Whether its agent still waited for it.
    async fn resolve(
        &self,
        id: &str,
        decision: &str,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> fdo::Result<bool> {
        crate::caller::shell_only(connection, &header).await?;
        if !["allow", "always", "deny", ""].contains(&decision) {
            return Err(fdo::Error::InvalidArgs(format!(
                "no such answer `{}`",
                cut(decision, 20)
            )));
        }
        Ok(self.asks().resolve(id, decision))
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
    async fn agents(&self) -> String {
        serde_json::to_string(&Agents::now().await).unwrap_or_default()
    }

    /// To GNOME Shell alone: an AI needs the user or finished, the checked event as JSON.
    #[zbus(signal)]
    async fn event(emitter: &SignalEmitter<'_>, json: &str) -> zbus::Result<()>;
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

/// Tells of what the agents' apps ask by themselves, for which there is no hook.
pub async fn follow_apps(iface: InterfaceRef<AgentsService>) {
    let live = iface.get().await.live.clone();
    app_log::follow(live).await;
}

/// Publishes `Agents` again whenever an AI's config file changes (the user, or the AI, edited it).
pub async fn watch(iface: InterfaceRef<AgentsService>) {
    let mut published = Agents::now().await;
    loop {
        if let Err(err) = watch_configs(&iface, &mut published).await {
            debug!("stopped watching the AIs' configs: {err}");
            return;
        }
    }
}

/// Whether a folder in home may be another account's of Claude Code.
fn is_account(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .and_then(isle_core::agents::account::named)
        .is_some()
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
        .chain([codex::hooks_path(), opencode::package_path()])
        .chain(claude::other_settings())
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
    // Another account's folder, as Claude Code is first run with it or signs in there.
    let at_home = watches
        .add(
            &home,
            WatchMask::CREATE | WatchMask::MOVED_TO | WatchMask::MASK_ADD,
        )
        .ok();
    // One is an account's once Claude Code's state is in it; written all the time from then on, it is watched only
    // until it is there.
    let state = std::ffi::OsStr::new(".claude.json");
    let empty: Vec<_> = std::fs::read_dir(&home)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| is_account(&entry.file_name()) && !entry.path().join(state).exists())
        .filter_map(|entry| {
            let appear = WatchMask::CREATE | WatchMask::MOVED_TO | WatchMask::ONLYDIR;
            watches.add(entry.path(), appear | WatchMask::MASK_ADD).ok()
        })
        .collect();
    let mut watched = false;
    for file in &files {
        let Some(dir) = file.parent() else { continue };
        let changes = WatchMask::CLOSE_WRITE
            | WatchMask::MOVED_TO
            | WatchMask::MOVED_FROM
            | WatchMask::CREATE
            | WatchMask::DELETE
            | WatchMask::DELETE_SELF
            | WatchMask::MOVE_SELF
            | WatchMask::MASK_ADD;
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
        std::ffi::OsStr::new("opencode"),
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
                let new_node = nodes.as_ref() == Some(&event.wd)
                    || (at_home.as_ref() == Some(&event.wd) && event.name.as_deref().is_some_and(is_account))
                    || (empty.contains(&event.wd) && event.name.as_deref() == Some(state));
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
                // Another version may know more of a session's steps, or fewer; another account has none yet.
                if service.live.on() || service.unhooked().await {
                    service.refresh().await;
                }
                let now = Agents::now().await;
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
    fn agents_are_published_as_json() {
        let agents = Agents {
            claude: Status {
                found: true,
                hooked: false,
                edited_ms: 42,
                accounts: vec![String::new(), "pro".into()],
            },
            ..Agents::default()
        };
        assert_eq!(
            serde_json::to_string(&agents).unwrap(),
            r#"{"claude":{"found":true,"hooked":false,"edited_ms":42,"accounts":["","pro"]},"codex":{"found":false,"hooked":false,"edited_ms":0},"opencode":{"found":false,"hooked":false,"edited_ms":0}}"#
        );
    }
}
