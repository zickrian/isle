// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

mod opencode;
mod qwen;

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use log::warn;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::Notify;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{fdo, interface};

use crate::assistant::AgyUsageError;
use crate::assistant::Installed;
use crate::clock::now_ms;
use crate::store::Store;

/// Codex's local logs are read each minute while signed in; Claude is asked every 10, backing off to an
/// hour after failures so its server is never pressed. Nothing runs while locked or with usage off.
const LOCAL_EVERY: Duration = Duration::from_secs(60);
const CLAUDE_EVERY: Duration = Duration::from_secs(10 * 60);
const CLAUDE_BACKOFF: Duration = Duration::from_secs(60 * 60);
/// Without Codex signed in, the sign-in files are looked for this often, or when Claude is due.
const NOTHING_SIGNED_IN_EVERY: Duration = Duration::from_secs(30 * 60);
/// The shortest sleep, so a deadline just missed never spins.
const MIN_WAIT: Duration = Duration::from_secs(1);
/// Offline (as at login, before the network is up), Claude is asked again after these, then as usual.
const OFFLINE_RETRIES: [Duration; 4] = [
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(2 * 60),
    Duration::from_secs(5 * 60),
];
/// After a server's first and second failure in a row (a passing error), it is asked again after these; then
/// ever later, up to CLAUDE_BACKOFF.
const BUSY_RETRIES: [Duration; 2] = [Duration::from_secs(60), Duration::from_secs(5 * 60)];
/// Only the end of a Codex log is read: its newest limits are written last.
const CODEX_TAIL: u64 = 256 * 1024;
/// Asked to refresh (the page opened), Claude is asked again only after this long.
const CLAUDE_AT_MOST: Duration = Duration::from_secs(2 * 60);
/// Antigravity is read only when the page opens, and then at most this often (see `agy_wait_after`).
const AGY_AT_MOST: Duration = Duration::from_secs(30 * 60);
/// After a failed read, opening the page asks again after this long.
const AGY_AFTER_FAILURE: Duration = Duration::from_secs(5 * 60);
/// A failed read (the network slow, agy busy starting up at login) is tried again by itself this long after the
/// first, second and third failure in a row; after that, on opening the page.
const AGY_RETRIES: [Duration; 3] = [
    Duration::from_secs(20),
    Duration::from_secs(60),
    Duration::from_secs(3 * 60),
];
const CLAUDE_TIMEOUT: Duration = Duration::from_secs(10);
/// Only Codex's newest session logs are looked at.
const CODEX_FILES: usize = 8;
/// Where Codex's /status reads the plan and its limits.
const CODEX_USAGE: &str = "https://chatgpt.com/backend-api/wham/usage";
const QUOTA_EVERY: Duration = Duration::from_secs(5 * 60);
const QUOTA_AT_MOST: Duration = Duration::from_secs(2 * 60);
const QUOTA_BACKOFF: Duration = Duration::from_secs(15 * 60);

/// Every plan's limits, as the page draws them.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Usage {
    pub providers: Vec<Provider>,
}

/// One AI's plan and its limits.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub plan: String,
    /// Each limit the plan has, as it reports them: a 5-hour session, a week, a model's week…
    pub windows: Vec<Window>,
    /// When the numbers were read; 0 when never.
    pub updated_ms: i64,
    /// Why the numbers may be old ("Open Claude Code to refresh its sign-in"); empty when fresh.
    pub note: String,
    /// With no limits to show, why ("Grok doesn’t share…"); empty for the page's own words.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub empty: String,
}

/// One limit: how much is used and when it starts over.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Window {
    pub label: String,
    pub percent: f64,
    /// 0 when unknown.
    pub resets_at_ms: i64,
}

/// What the extension sends from Settings.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default)]
struct Config {
    enabled: bool,
    claude: bool,
    codex: bool,
    /// Missing from an older extension: on, like the setting's own default.
    #[serde(default = "on")]
    grok: bool,
    /// Antigravity, off unless Settings turn it on.
    agy: bool,
    opencode: bool,
    qwen: bool,
    /// The AI assistant turned on: off, a plan seen here starts no AI to list its models.
    #[serde(default = "on")]
    assistant: bool,
    warn: f64,
    critical: f64,
}

/// Serde default for settings an older extension leaves out.
fn on() -> bool {
    true
}

impl Default for Config {
    /// Usage off, warnings at 80% and 95%.
    fn default() -> Self {
        // Off until the extension says otherwise, so nothing is asked of Claude unbidden.
        Self {
            enabled: false,
            claude: true,
            codex: true,
            grok: true,
            agy: false,
            opencode: false,
            qwen: false,
            assistant: true,
            warn: 80.0,
            critical: 95.0,
        }
    }
}

/// The usage page's D-Bus side: its config and the last numbers.
pub struct UsageService {
    usage: Usage,
    config: Config,
    refresh: Arc<Notify>,
    /// The page opened since the loop last looked (`Refresh`): only then is Antigravity asked.
    opened: AtomicBool,
}

impl UsageService {
    /// Also returns the handle that wakes the reading loop.
    pub fn new() -> (Self, Arc<Notify>) {
        let refresh = Arc::new(Notify::new());
        (
            Self {
                usage: Usage::default(),
                config: Config::default(),
                refresh: refresh.clone(),
                opened: AtomicBool::new(false),
            },
            refresh,
        )
    }
}

#[interface(name = "io.github.zickrian.isle.Usage1")]
impl UsageService {
    /// JSON `{enabled, claude, codex, grok, agy, assistant, warn, critical}`, from Settings.
    fn set_config(&mut self, config: &str) -> fdo::Result<()> {
        self.config =
            serde_json::from_str(config).map_err(|err| fdo::Error::InvalidArgs(err.to_string()))?;
        crate::assistant::set_assistant_on(self.config.assistant);
        self.refresh.notify_one();
        Ok(())
    }

    /// Reads the usage again now, Claude's too: the page opened.
    fn refresh(&self) {
        self.opened.store(true, Ordering::Relaxed);
        self.refresh.notify_one();
    }

    /// JSON `{providers: [{id, name, plan, windows: [{label, percent, resets_at_ms}], updated_ms, note}]}`.
    #[zbus(property)]
    fn usage(&self) -> String {
        serde_json::to_string(&self.usage).unwrap_or_default()
    }

    /// A limit passed `percent` (the warning or the critical mark) of its window.
    #[zbus(signal)]
    async fn alert(
        emitter: &SignalEmitter<'_>,
        provider: &str,
        window: &str,
        percent: f64,
        resets_at_ms: i64,
    ) -> zbus::Result<()>;
}

/// The marks already warned about, by "provider/window/reset": 1 the warning, 2 the critical one.
type Alerted = BTreeMap<String, u8>;

/// Cached quota for a plan queried independently of the other providers.
#[derive(Default)]
struct QuotaReader {
    provider: Option<Provider>,
    last_read: Option<Instant>,
    failed: bool,
}

impl QuotaReader {
    fn interval(&self) -> Duration {
        if self.failed {
            QUOTA_BACKOFF
        } else if self.provider.is_none() {
            NOTHING_SIGNED_IN_EVERY
        } else {
            QUOTA_EVERY
        }
    }

    fn due_in(&self) -> Duration {
        self.last_read.map_or(Duration::ZERO, |read| {
            self.interval().saturating_sub(read.elapsed())
        })
    }

    async fn refresh(
        &mut self,
        enabled: bool,
        paused: bool,
        forced: bool,
        read: fn() -> Option<Result<Provider, &'static str>>,
        shell: fn() -> Provider,
    ) {
        if !enabled {
            *self = Self::default();
            return;
        }
        let manual = forced
            && !self.failed
            && self
                .last_read
                .is_some_and(|read| read.elapsed() >= QUOTA_AT_MOST);
        if paused || (!manual && !self.due_in().is_zero()) {
            return;
        }

        match tokio::task::spawn_blocking(read).await {
            Ok(None) => {
                self.provider = None;
                self.failed = false;
            }
            Ok(Some(Ok(provider))) => {
                self.provider = Some(provider);
                self.failed = false;
            }
            outcome => {
                let note = match outcome {
                    Ok(Some(Err(note))) => note,
                    _ => "Could not read the plan's limits",
                };
                let mut provider = self.provider.take().unwrap_or_else(shell);
                provider.note = note.into();
                self.provider = Some(provider);
                self.failed = true;
            }
        }
        self.last_read = Some(Instant::now());
    }
}

/// Invoked from a blocking quota worker. Bound the wait and output of both read-only CLIs.
fn run_quota_cli(command: &mut Command) -> io::Result<Output> {
    const MAX_OUTPUT: u64 = 64 * 1024;
    const TIMEOUT: Duration = Duration::from_secs(12);

    tokio::runtime::Handle::current().block_on(async {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = crate::assistant::child::spawn(command)?;
        let mut stdout = child
            .stdout
            .take()
            .expect("piped stdout")
            .take(MAX_OUTPUT + 1);
        let mut stderr = child
            .stderr
            .take()
            .expect("piped stderr")
            .take(MAX_OUTPUT + 1);
        let mut out = Vec::new();
        let mut err = Vec::new();
        let (status, out_len, err_len) = tokio::time::timeout(TIMEOUT, async {
            tokio::try_join!(
                child.wait(),
                stdout.read_to_end(&mut out),
                stderr.read_to_end(&mut err)
            )
        })
        .await
        .map_err(io::Error::other)??;
        if out_len as u64 > MAX_OUTPUT || err_len as u64 > MAX_OUTPUT {
            return Err(io::Error::other("quota CLI response too long"));
        }
        Ok(Output {
            status,
            stdout: out,
            stderr: err,
        })
    })
}

/// Reads the usage now and then, publishes it, and warns as limits near.
pub async fn run(iface: InterfaceRef<UsageService>, refresh: Arc<Notify>) {
    let mut store: Store<Alerted> = Store::new("usage-alerts");
    let mut alerted = store.load();
    let mut claude: Option<Provider> = None;
    let mut asked_claude: Option<Instant> = None;
    let mut claude_wait = CLAUDE_EVERY;
    // Failures in a row, and how the last ask went wrong (`None`: it did not).
    let mut failures = 0;
    let mut last_error = None;
    let mut grok: Option<Provider> = None;
    let mut asked_grok: Option<Instant> = None;
    let mut grok_wait = CLAUDE_EVERY;
    let mut grok_failures = 0;
    let mut grok_last_error = None;
    let mut codex = CodexReader::default();
    // Antigravity's last numbers are kept, so its cards show them from the start, as old as they say.
    let mut agy_store: Store<Vec<Provider>> = Store::new("usage-agy");
    let mut agy: Vec<Provider> = Vec::new();
    let mut agy_loaded = false;
    let mut asked_agy: Option<Instant> = None;
    let mut agy_wait = AGY_AT_MOST;
    let mut agy_failures = 0;
    // A failed read's one retry: when it is due.
    let mut agy_retry: Option<Instant> = None;
    let mut opencode = QuotaReader::default();
    let mut qwen = QuotaReader::default();
    // Unlocking wakes the loop, to ask Claude if it came due meanwhile.
    let mut locked = crate::system::locked();
    // Until Settings sends its config, and while usage is off, no timer at all: `None`.
    let mut next = None;
    loop {
        let forced = match next {
            None => {
                refresh.notified().await;
                true
            }
            Some(wait) => tokio::select! {
                () = tokio::time::sleep(wait) => false,
                () = refresh.notified() => true,
                Ok(()) = locked.changed() => false,
            },
        };
        let paused = *locked.borrow_and_update();
        let (config, opened) = {
            let service = iface.get().await;
            (
                service.config.clone(),
                service.opened.swap(false, Ordering::Relaxed),
            )
        };
        if !config.enabled {
            next = None;
            opencode = QuotaReader::default();
            qwen = QuotaReader::default();
            publish(&iface, Usage::default()).await;
            continue;
        }
        let mut providers = Vec::new();
        if config.claude && claude_sign_in().exists() {
            let due = |every| asked_claude.is_none_or(|at: Instant| at.elapsed() >= every);
            // Opening the page asks sooner, but never while Claude's server is given time after failing.
            if (forced && page_wait(last_error).is_some_and(due)) || (!paused && due(claude_wait)) {
                asked_claude = Some(Instant::now());
                let fresh = tokio::task::spawn_blocking(read_claude).await.ok();
                failures = if matches!(fresh, Some(Ok(_))) {
                    0
                } else {
                    failures + 1
                };
                last_error = match &fresh {
                    Some(Err(why)) => Some(*why),
                    _ => None,
                };
                claude_wait = wait_after(fresh.as_ref().map(|r| r.as_ref().map(|_| ())), failures);
                // Another plan than the assistant knows: it looks at the models again.
                if let Some(Ok(fresh)) = &fresh {
                    crate::assistant::plan_seen("claude", &fresh.plan);
                }
                claude = match (fresh, claude.take()) {
                    (Some(Ok(fresh)), _) => Some(fresh),
                    // The last numbers stay, saying why they are old.
                    (Some(Err(why)), Some(mut last)) => Some(Provider {
                        note: why.note().into(),
                        ..std::mem::take(&mut last)
                    }),
                    (Some(Err(why)), None) => Some(Provider {
                        note: why.note().into(),
                        ..claude_shell()
                    }),
                    (None, last) => last,
                };
            }
            providers.extend(claude.clone());
        } else {
            // Turned off (or signed out): turned on again, it is read at once, not after a wait left from before.
            claude = None;
            asked_claude = None;
            failures = 0;
            last_error = None;
        }
        if config.grok && grok_auth().exists() {
            let due = |every| asked_grok.is_none_or(|at: Instant| at.elapsed() >= every);
            if (forced && grok_page_wait(grok_last_error).is_some_and(due))
                || (!paused && due(grok_wait))
            {
                asked_grok = Some(Instant::now());
                let fresh = tokio::task::spawn_blocking(read_grok).await.ok();
                grok_failures = if matches!(fresh, Some(Ok(_))) {
                    0
                } else {
                    grok_failures + 1
                };
                grok_last_error = match &fresh {
                    Some(Err(why)) => Some(*why),
                    _ => None,
                };
                grok_wait = grok_wait_after(
                    fresh.as_ref().map(|r| r.as_ref().map(|_| ())),
                    grok_failures,
                );
                if let Some(Ok(fresh)) = &fresh {
                    crate::assistant::plan_seen("grok", &fresh.plan);
                }
                grok = match (fresh, grok.take()) {
                    (Some(Ok(fresh)), _) => Some(fresh),
                    (Some(Err(why)), Some(mut last)) => Some(Provider {
                        note: why.note().into(),
                        ..std::mem::take(&mut last)
                    }),
                    (Some(Err(why)), None) => Some(Provider {
                        note: why.note().into(),
                        ..grok_shell()
                    }),
                    (None, last) => last,
                };
            }
            providers.extend(grok.clone());
        } else {
            // Turned off (or signed out): turned on again, it is read at once, not after a wait left from before.
            grok = None;
            asked_grok = None;
            grok_failures = 0;
            grok_last_error = None;
        }
        if config.codex && paused && !forced {
            // Locked, nobody sees them: the last numbers stand until unlocking wakes the loop.
            providers.extend(codex.shown.clone());
        } else if config.codex {
            // File work and a request: done on a blocking thread, as Claude's request is.
            let mut reader = std::mem::take(&mut codex);
            if let Ok((back, read)) = tokio::task::spawn_blocking(move || {
                let read = reader.read(forced, paused);
                (reader, read)
            })
            .await
            {
                codex = back;
                providers.extend(read);
            }
        }
        // Not on a timer: only on opening the page, at most every 30 minutes, with nobody looking never.
        let agy_from = providers.len();
        if config.agy
            && config.assistant
            && let Some(program) = agy_program()
        {
            // The numbers kept from before (a login, isled restarted, signed out and in) first: a read that fails
            // now keeps them, saying why they are old, rather than the kept ones hiding why.
            if !agy_loaded {
                agy_loaded = true;
                agy = agy_store.load();
            }
            let retry = agy_retry.is_some_and(|at| Instant::now() >= at);
            let due = asked_agy.is_none_or(|at| at.elapsed() >= agy_wait);
            if !paused && (retry || (opened && due)) {
                asked_agy = Some(Instant::now());
                // The others show at once: agy may take a few seconds.
                // With no numbers yet, its card says it is being read, not that it waits for the page.
                let reading = Provider {
                    empty: "Reading from Antigravity…".into(),
                    ..agy_shell()
                };
                let cards = if agy.iter().any(|card| card.updated_ms > 0) {
                    agy.clone()
                } else {
                    vec![reading]
                };
                let shown = providers.iter().chain(&cards).cloned().collect();
                publish(&iface, Usage { providers: shown }).await;
                let fresh = crate::assistant::agy_usage(&program)
                    .await
                    .and_then(|response| agy_cards(&response, now_ms()));
                agy_wait = agy_wait_after(fresh.as_ref().map(|_| ()).map_err(|why| *why));
                agy_failures = if fresh.is_ok() { 0 } else { agy_failures + 1 };
                agy_retry = match fresh {
                    Err(AgyUsageError::Offline | AgyUsageError::Busy) => AGY_RETRIES
                        .get(agy_failures - 1)
                        .map(|wait| Instant::now() + *wait),
                    _ => None,
                };
                if let Ok(cards) = &fresh {
                    agy_store.save(cards);
                }
                if let Err(why) = &fresh {
                    warn!("could not read Antigravity's usage: {why:?}");
                }
                agy = match fresh {
                    Ok(cards) => cards,
                    // The last numbers stay, saying why they are old.
                    Err(why) if !agy.is_empty() && agy[0].updated_ms > 0 => agy
                        .into_iter()
                        .map(|card| Provider {
                            note: agy_note(why).into(),
                            ..card
                        })
                        .collect(),
                    Err(why) => vec![Provider {
                        empty: agy_note(why).into(),
                        ..agy_shell()
                    }],
                };
            }
            if agy.is_empty() {
                agy.push(agy_shell());
            }
            providers.extend(agy.clone());
        } else {
            // Turned off (or signed out): turned on again, it is read at once.
            agy.clear();
            agy_loaded = false;
            asked_agy = None;
            agy_retry = None;
            agy_failures = 0;
            // On in Settings but not to be read now: its card says why rather than going, and the numbers come
            // back by themselves once the cause is gone.
            if config.agy {
                providers.push(agy_unavailable(
                    config.assistant,
                    crate::assistant::Provider::Agy.program().is_some(),
                ));
            }
        }
        tokio::join!(
            opencode.refresh(
                config.opencode,
                paused,
                forced,
                opencode::read,
                opencode::shell
            ),
            qwen.refresh(config.qwen, paused, forced, qwen::read, qwen::shell),
        );
        providers.extend(opencode.provider.clone());
        providers.extend(qwen.provider.clone());

        // A switch may have changed while a provider was answering. Use the new settings before
        // publishing or warning; SetConfig has already queued a wake-up for this loop.
        if iface.get().await.config != config {
            next = None;
            continue;
        }
        for provider in &mut providers {
            settle(provider, now_ms());
        }
        let warnings = marks_passed(&providers, &config, &mut alerted, now_ms());
        if !warnings.is_empty() {
            store.save(&alerted);
        }
        for (provider, window, percent, resets_at_ms) in warnings {
            let emitter = iface.signal_emitter();
            if let Err(err) =
                UsageService::alert(emitter, &provider, &window, percent, resets_at_ms).await
            {
                warn!("could not send a usage alert: {err}");
            }
        }
        let due_in = |asked: Option<Instant>, wait: Duration| {
            wait.saturating_sub(asked.map_or(Duration::ZERO, |at| at.elapsed()))
        };
        let claude_due_in = claude
            .as_ref()
            .filter(|_| !paused)
            .map(|_| due_in(asked_claude, claude_wait));
        let grok_due_in = grok
            .as_ref()
            .filter(|_| !paused)
            .map(|_| due_in(asked_grok, grok_wait));
        let agy_due_in = agy_retry
            .filter(|_| !paused)
            .map(|at| at.saturating_duration_since(Instant::now()));
        let remote_due = [
            claude_due_in,
            grok_due_in,
            agy_due_in,
            (config.opencode && !paused).then(|| opencode.due_in()),
            (config.qwen && !paused).then(|| qwen.due_in()),
        ]
        .into_iter()
        .flatten()
        .min();
        // Antigravity's resets wake nothing: it is read again only on opening the page.
        next = Some(next_wait(
            config.codex && !paused && codex_signed_in(),
            remote_due,
            next_reset(&providers[..agy_from], now_ms()),
        ));
        publish(&iface, Usage { providers }).await;
    }
}

/// How long to sleep: until Claude or Grok is due (`None`: not asked) or a window resets, and at most a
/// minute while Codex is signed in; otherwise only now and then, for a sign-in to come.
fn next_wait(
    codex_signed_in: bool,
    claude_due_in: Option<Duration>,
    next_reset: Option<Duration>,
) -> Duration {
    let longest = if codex_signed_in {
        LOCAL_EVERY
    } else {
        NOTHING_SIGNED_IN_EVERY
    };
    [claude_due_in, next_reset]
        .into_iter()
        .flatten()
        .fold(longest, Duration::min)
        .max(MIN_WAIT)
}

/// How long until the next window resets, when `settle` starts it over.
fn next_reset(providers: &[Provider], now: i64) -> Option<Duration> {
    providers
        .iter()
        .flat_map(|provider| &provider.windows)
        .filter(|window| window.resets_at_ms > now)
        .map(|window| Duration::from_millis((window.resets_at_ms - now) as u64))
        .min()
}

/// How long until Claude is asked again after `outcome` (`None` when the read itself broke), the
/// `failures`th failure in a row.
fn wait_after(outcome: Option<Result<(), &ClaudeError>>, failures: usize) -> Duration {
    match outcome {
        Some(Ok(())) => CLAUDE_EVERY,
        // Only the sign-in file was read: look again soon, for Claude Code renewing it.
        Some(Err(ClaudeError::NeedsRefresh)) => CLAUDE_AT_MOST,
        Some(Err(ClaudeError::Offline)) => OFFLINE_RETRIES
            .get(failures.saturating_sub(1))
            .copied()
            .unwrap_or(CLAUDE_EVERY),
        Some(Err(ClaudeError::SignIn)) => CLAUDE_EVERY,
        // A server that failed once (a 503 in passing) is asked again soon; one that keeps failing, ever later.
        Some(Err(ClaudeError::Busy)) | None => match failures {
            0 | 1 => BUSY_RETRIES[0],
            2 => BUSY_RETRIES[1],
            more => {
                let doubled = 2u32.saturating_pow(u32::try_from(more - 2).unwrap_or(u32::MAX));
                CLAUDE_EVERY.saturating_mul(doubled).min(CLAUDE_BACKOFF)
            }
        },
    }
}

/// How soon after the last ask opening the page asks Claude again, after `last` went wrong (`None`: it
/// did not); `None` while its server is given time after failing.
fn page_wait(last: Option<ClaudeError>) -> Option<Duration> {
    match last {
        Some(ClaudeError::Busy) => None,
        // Nothing reached the server: offline, or only the sign-in file was read.
        Some(ClaudeError::Offline | ClaudeError::NeedsRefresh) => Some(OFFLINE_RETRIES[0]),
        Some(ClaudeError::SignIn) | None => Some(CLAUDE_AT_MOST),
    }
}

/// Whether Codex is signed in, so its logs may yet bring limits worth a look each minute.
fn codex_signed_in() -> bool {
    crate::assistant::codex_home().join("auth.json").exists()
}

/// Stores and signals new numbers; the same ones again send nothing.
async fn publish(iface: &InterfaceRef<UsageService>, usage: Usage) {
    let mut service = iface.get_mut().await;
    if service.usage == usage {
        return;
    }
    service.usage = usage;
    if let Err(err) = service.usage_changed(iface.signal_emitter()).await {
        warn!("could not publish the AI usage: {err}");
    }
}

/// A window whose reset has passed starts over at 0, until the numbers are read again.
fn settle(provider: &mut Provider, now: i64) {
    for window in &mut provider.windows {
        if window.resets_at_ms > 0 && window.resets_at_ms <= now {
            window.percent = 0.0;
        }
    }
}

/// The marks newly passed, as (provider, window, percent, reset); each is warned about once per window.
fn marks_passed(
    providers: &[Provider],
    config: &Config,
    alerted: &mut Alerted,
    now: i64,
) -> Vec<(String, String, f64, i64)> {
    // Windows that have reset are forgotten; one with no known reset (0) only once it is low again.
    alerted.retain(|key, _| {
        key.rsplit('/')
            .next()
            .and_then(|r| r.parse::<i64>().ok())
            .is_none_or(|r| r == 0 || r > now)
    });
    let mut passed = Vec::new();
    for provider in providers {
        for window in &provider.windows {
            let level = if window.percent >= config.critical {
                2
            } else if window.percent >= config.warn {
                1
            } else {
                0
            };
            // A reset read again a moment off (its fraction of a second changes) is the same window.
            let prefix = format!("{}/{}/", provider.id, window.label);
            let key = alerted
                .keys()
                .find(|key| {
                    key.strip_prefix(&prefix)
                        .and_then(|r| r.parse::<i64>().ok())
                        .is_some_and(|r| (r - window.resets_at_ms).abs() < 60_000)
                })
                .cloned()
                .unwrap_or_else(|| format!("{prefix}{}", window.resets_at_ms));
            if level == 0 && window.resets_at_ms == 0 {
                alerted.remove(&key);
            }
            if level > alerted.get(&key).copied().unwrap_or(0) {
                alerted.insert(key, level);
                // "Antigravity Gemini": the pool's name alone would read as another AI.
                let name = if provider.id.starts_with("agy") {
                    format!("Antigravity {}", provider.name)
                } else {
                    provider.name.clone()
                };
                passed.push((
                    name,
                    window.label.clone(),
                    window.percent,
                    window.resets_at_ms,
                ));
            }
        }
    }
    passed
}

/// Why Claude's limits could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClaudeError {
    /// The sign-in ran out; Claude Code renews it once opened.
    NeedsRefresh,
    /// No sign-in, or the server turned it down.
    SignIn,
    /// No network (yet).
    Offline,
    /// The server failed or answered in a way not understood.
    Busy,
}

impl ClaudeError {
    /// What the page says, under the last numbers.
    fn note(self) -> &'static str {
        match self {
            ClaudeError::NeedsRefresh => "Open Claude Code to refresh its sign-in",
            ClaudeError::SignIn => "Sign in again with Claude Code",
            ClaudeError::Offline => "Offline; showing the last numbers",
            ClaudeError::Busy => "Could not reach Claude; showing the last numbers",
        }
    }
}

/// Where Claude Code keeps its sign-in.
fn claude_sign_in() -> std::path::PathBuf {
    crate::assistant::claude_config_dir().join(".credentials.json")
}

/// Claude with its plan, before any limits are read.
fn claude_shell() -> Provider {
    Provider {
        id: "claude".into(),
        name: "Claude".into(),
        // As the assistant's Settings and Claude Code name it ("Team").
        plan: crate::assistant::claude_plan(),
        ..Provider::default()
    }
}

/// Claude's limits now, with Claude Code's sign-in (read, never refreshed: that is Claude Code's to do).
fn read_claude() -> Result<Provider, ClaudeError> {
    let text = std::fs::read_to_string(claude_sign_in()).map_err(|_| ClaudeError::SignIn)?;
    let sign_in: Value = serde_json::from_str(&text).map_err(|_| ClaudeError::SignIn)?;
    let oauth = &sign_in["claudeAiOauth"];
    let token = oauth["accessToken"].as_str().ok_or(ClaudeError::SignIn)?;
    if oauth["expiresAt"]
        .as_i64()
        .is_some_and(|expires| expires <= now_ms())
    {
        return Err(ClaudeError::NeedsRefresh);
    }
    let response: Value =
        crate::http::get("https://api.anthropic.com/api/oauth/usage", CLAUDE_TIMEOUT)
            .header("Authorization", &format!("Bearer {token}"))
            .header("anthropic-beta", "oauth-2025-04-20")
            // Said plainly who asks, never another app.
            .header("User-Agent", concat!("Isle/", env!("CARGO_PKG_VERSION")))
            .call()
            .and_then(|mut reply| reply.body_mut().read_json())
            .map_err(|err| {
                warn!("could not read Claude's usage: {err}");
                match err {
                    ureq::Error::StatusCode(401 | 403) => ClaudeError::SignIn,
                    ureq::Error::StatusCode(_) | ureq::Error::Json(_) => ClaudeError::Busy,
                    _ => ClaudeError::Offline,
                }
            })?;
    Ok(Provider {
        windows: claude_windows(&response),
        updated_ms: now_ms(),
        ..claude_shell()
    })
}

/// The limits Claude reports for this plan, in its order: "5 hours", "Week", "Week · Opus"…
fn claude_windows(response: &Value) -> Vec<Window> {
    if let Some(limits) = response["limits"].as_array() {
        return limits
            .iter()
            .filter_map(|limit| {
                let label = match limit["group"].as_str().or(limit["kind"].as_str())? {
                    "session" => "5 hours".to_owned(),
                    "weekly" | "weekly_all" | "weekly_scoped" => "Week".to_owned(),
                    other => title_case(other),
                };
                let model = limit["scope"]["model"]["display_name"]
                    .as_str()
                    .filter(|m| !m.is_empty());
                Some(Window {
                    label: model.map_or(label.clone(), |model| format!("{label} · {model}")),
                    percent: limit["percent"].as_f64()?,
                    resets_at_ms: limit["resets_at"].as_str().map_or(0, rfc3339_ms),
                })
            })
            .collect();
    }
    // The older shape: one object per window.
    [
        ("five_hour", "5 hours"),
        ("seven_day", "Week"),
        ("seven_day_opus", "Week · Opus"),
    ]
    .iter()
    .filter_map(|(key, label)| {
        let window = response.get(*key).filter(|w| !w.is_null())?;
        Some(Window {
            label: (*label).into(),
            percent: window["utilization"].as_f64()?,
            resets_at_ms: window["resets_at"].as_str().map_or(0, rfc3339_ms),
        })
    })
    .collect()
}

/// Why Grok's allowance could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GrokError {
    /// The sign-in ran out; Grok renews it once opened.
    NeedsRefresh,
    /// No sign-in, or the server turned it down.
    SignIn,
    /// No network (yet).
    Offline,
    /// The server failed or answered in a way not understood.
    Busy,
}

impl GrokError {
    /// What the page says, under the last numbers.
    fn note(self) -> &'static str {
        match self {
            GrokError::NeedsRefresh => "Open Grok to refresh its sign-in",
            GrokError::SignIn => "Sign in again with Grok",
            GrokError::Offline => "Offline; showing the last numbers",
            GrokError::Busy => "Could not reach Grok; showing the last numbers",
        }
    }

    /// Grok's failures map onto Claude's, so both back off alike.
    fn as_claude(self) -> ClaudeError {
        match self {
            GrokError::NeedsRefresh => ClaudeError::NeedsRefresh,
            GrokError::SignIn => ClaudeError::SignIn,
            GrokError::Offline => ClaudeError::Offline,
            GrokError::Busy => ClaudeError::Busy,
        }
    }
}

/// Where Grok keeps its sign-in.
fn grok_auth() -> std::path::PathBuf {
    crate::assistant::grok_home().join("auth.json")
}

/// Grok with its plan, before its allowance is read.
fn grok_shell() -> Provider {
    Provider {
        id: "grok".into(),
        name: "Grok".into(),
        plan: crate::assistant::grok_plan(),
        ..Provider::default()
    }
}

/// How long until Grok is asked again; the same pauses as Claude's, it is the same kind of request.
fn grok_wait_after(outcome: Option<Result<(), &GrokError>>, failures: usize) -> Duration {
    let mapped = outcome.map(|result| result.map_err(|err| err.as_claude()));
    wait_after(
        mapped.as_ref().map(|result| result.as_ref().map(|_| ())),
        failures,
    )
}

/// Grok's take on `page_wait`.
fn grok_page_wait(last: Option<GrokError>) -> Option<Duration> {
    page_wait(last.map(GrokError::as_claude))
}

/// Grok's allowance now. Current Grok prints the plan's windows from `grok usage --json`, and that
/// command renews an expired sign-in itself. Older Grok still answers on the billing endpoint.
fn read_grok() -> Result<Provider, GrokError> {
    if crate::assistant::Provider::Grok.program().is_some() {
        match grok_cli_usage() {
            Ok(provider) => return Ok(provider),
            Err(cli_err) => {
                return match grok_billing() {
                    Ok(response) => Ok(grok_live(&response, now_ms())),
                    Err(_) => Err(cli_err),
                };
            }
        }
    }
    Ok(grok_live(&grok_billing()?, now_ms()))
}

/// The plan's usage as `grok usage --json` prints it.
fn grok_cli_usage() -> Result<Provider, GrokError> {
    let program = crate::assistant::Provider::Grok
        .program()
        .ok_or(GrokError::Busy)?;
    let mut command = Command::new(program);
    command.args(["usage", "--json"]);
    let output = run_quota_cli(&mut command).map_err(|err| {
        warn!("could not run Grok's usage command: {err}");
        GrokError::Busy
    })?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
        warn!("Grok's usage command failed");
        if err.contains("not signed in") || err.contains("sign in") || err.contains("login") {
            return Err(GrokError::SignIn);
        }
        return Err(GrokError::Busy);
    }
    let response: Value = serde_json::from_slice(&output.stdout).map_err(|_| GrokError::Busy)?;
    grok_from_cli(&response, now_ms()).ok_or(GrokError::Busy)
}

/// Plan usage from `grok usage --json`. Older Grok printed session tokens instead, which this skips.
fn grok_from_cli(response: &Value, now: i64) -> Option<Provider> {
    if !grok_cli_plan_usage(response) {
        return None;
    }
    let mut windows = Vec::new();
    let resets = grok_cli_reset(response);
    if let Some(percent) = grok_percent(response, "usedPercent") {
        windows.push(Window {
            label: grok_period(response["period"].as_str().unwrap_or_default()),
            percent,
            resets_at_ms: resets,
        });
    }
    if let Some(window) = grok_payg(&response["payAsYouGo"], resets) {
        windows.push(window);
    }
    let status = response["status"].as_str().unwrap_or("ok");
    let empty = if windows.is_empty() {
        grok_cli_empty(status)
    } else {
        String::new()
    };
    let note = match &response["partialFailure"] {
        Value::String(text) if !text.is_empty() => text.clone(),
        _ => String::new(),
    };
    let plan = response["plan"]
        .as_str()
        .filter(|plan| !plan.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| grok_shell().plan);
    Some(Provider {
        plan,
        windows,
        updated_ms: now,
        note,
        empty,
        ..grok_shell()
    })
}

/// Whether `response` is the plan-limit JSON, rather than a session's token totals.
fn grok_cli_plan_usage(response: &Value) -> bool {
    response.get("usedPercent").is_some()
        || response.get("period").is_some()
        || response.get("plan").is_some()
        || response.get("payAsYouGo").is_some()
        || matches!(
            response["status"].as_str(),
            Some(
                "ok" | "managedByTeam"
                    | "noBillingData"
                    | "apiKey"
                    | "selfMetered"
                    | "modelEndpoint"
                    | "noPersonalLimit"
                    | "onDemandOnly"
            )
        )
}

fn grok_cli_reset(response: &Value) -> i64 {
    response["resetsAtMs"]
        .as_i64()
        .or_else(|| response["resets_at_ms"].as_i64())
        .unwrap_or_else(|| {
            response["resetsAt"]
                .as_str()
                .or(response["resets_at"].as_str())
                .map_or(0, rfc3339_ms)
        })
}

fn grok_percent(value: &Value, key: &str) -> Option<f64> {
    value[key]
        .as_f64()
        .or_else(|| value[key].as_i64().map(|n| n as f64))
}

/// On-demand spend, once Grok reports a cap that is actually in use.
fn grok_payg(value: &Value, resets: i64) -> Option<Window> {
    let body = if value.get("usedCents").is_some() || value.get("limitCents").is_some() {
        value
    } else if value["limited"].is_object() {
        &value["limited"]
    } else {
        return None;
    };
    let mode = value["mode"]
        .as_str()
        .or_else(|| value.get("limited").map(|_| "limited"))
        .unwrap_or_default();
    if mode != "limited" && mode != "onDemandOnly" {
        return None;
    }
    let used = body["usedCents"]
        .as_i64()
        .or_else(|| body["usedCents"].as_f64().map(|n| n as i64))?;
    let cap = body["limitCents"]
        .as_i64()
        .or_else(|| body["limitCents"].as_f64().map(|n| n as i64))?;
    if cap <= 0 || used <= 0 {
        return None;
    }
    Some(Window {
        label: "On demand".into(),
        percent: used as f64 / cap as f64 * 100.0,
        resets_at_ms: resets,
    })
}

fn grok_cli_empty(status: &str) -> String {
    match status {
        "managedByTeam" => "Usage limits are managed by your team".into(),
        "noBillingData" => "No billing data available".into(),
        "apiKey" | "selfMetered" | "modelEndpoint" => {
            "Grok doesn’t share how much of this plan is used".into()
        }
        _ => "Grok doesn’t share how much of this plan is used".into(),
    }
}

/// What Grok's billing says for this sign-in, as its CLI's /usage asks.
fn grok_billing() -> Result<Value, GrokError> {
    let sign_in = crate::assistant::grok_sign_in().ok_or(GrokError::SignIn)?;
    if sign_in.expires_ms > 0 && sign_in.expires_ms <= now_ms() {
        return Err(GrokError::NeedsRefresh);
    }
    let mut request = crate::http::get(&crate::assistant::grok_billing_url(), CLAUDE_TIMEOUT)
        .header("Authorization", &format!("Bearer {}", sign_in.token))
        .header("X-XAI-Token-Auth", "xai-grok-cli")
        .header("x-userid", &sign_in.user_id)
        // Said plainly who asks, never another app.
        .header("User-Agent", concat!("Isle/", env!("CARGO_PKG_VERSION")));
    if let Some(version) = crate::assistant::grok_client_version() {
        request = request.header("x-grok-client-version", &version);
    }
    let response: Value = request
        .call()
        .and_then(|mut reply| reply.body_mut().read_json())
        .map_err(|err| {
            warn!("could not read Grok's usage: {err}");
            match err {
                ureq::Error::StatusCode(401 | 403) => GrokError::SignIn,
                ureq::Error::StatusCode(_) | ureq::Error::Json(_) => GrokError::Busy,
                _ => GrokError::Offline,
            }
        })?;
    Ok(response)
}

/// The allowance Grok's /usage shows: the included share of this period, and on-demand once it is used.
fn grok_live(response: &Value, now: i64) -> Provider {
    let config = &response["config"];
    let mut windows = Vec::new();
    let resets = config["currentPeriod"]["end"]
        .as_str()
        .or(config["billingPeriodEnd"].as_str())
        .map(rfc3339_ms)
        .unwrap_or(0);
    if let Some(percent) = config["creditUsagePercent"].as_f64() {
        windows.push(Window {
            label: grok_period(config["currentPeriod"]["type"].as_str().unwrap_or_default()),
            percent,
            resets_at_ms: resets,
        });
    } else if let (Some(limit), Some(used)) = (
        config["monthlyLimit"]["val"]
            .as_i64()
            .or(config["monthly_limit"]["val"].as_i64()),
        config["used"]["val"].as_i64(),
    ) && limit > 0
    {
        windows.push(Window {
            label: "Month".into(),
            percent: used as f64 / limit as f64 * 100.0,
            resets_at_ms: resets,
        });
    }
    let cap = config["onDemandCap"]["val"].as_i64().unwrap_or(0);
    let extra = config["onDemandUsed"]["val"].as_i64().unwrap_or(0);
    if cap > 0 && extra > 0 {
        windows.push(Window {
            label: "On demand".into(),
            percent: extra as f64 / cap as f64 * 100.0,
            resets_at_ms: resets,
        });
    }
    // A Free plan reports its week but no share of it: nothing to draw, so the page says why.
    let empty = if windows.is_empty() {
        "Grok doesn’t share how much of this plan is used".into()
    } else {
        String::new()
    };
    Provider {
        windows,
        updated_ms: now,
        empty,
        ..grok_shell()
    }
}

/// Grok's period type ("WEEKLY") as a window label.
fn grok_period(kind: &str) -> String {
    let kind = kind.to_ascii_lowercase();
    if kind.contains("week") {
        "Week".into()
    } else if kind.contains("month") {
        "Month".into()
    } else if kind.contains("day") {
        "Day".into()
    } else {
        "Limit".into()
    }
}

/// Antigravity's limits, as one `agy --print /usage` answers: a card for each pool it lists for the plan (Gemini,
/// Claude and GPT, Argon), each with its 5-hour and weekly windows. After @naufalgholib's work (#32).
fn agy_cards(response: &Value, now: i64) -> Result<Vec<Provider>, AgyUsageError> {
    let groups = response["command"]["data"]["groups"]
        .as_array()
        .ok_or(AgyUsageError::Busy)?;
    let mut pools: [(&str, &str, Vec<Window>); 3] = [
        ("agy", "Gemini", Vec::new()),
        ("agy-claude-gpt", "Claude and GPT", Vec::new()),
        ("agy-argon", "Argon", Vec::new()),
    ];
    for group in groups {
        if let (Some(pool), Some(buckets)) = (agy_pool(group), group["buckets"].as_array()) {
            pools[pool].2.extend(buckets.iter().filter_map(agy_window));
        }
    }
    let cards: Vec<Provider> = pools
        .into_iter()
        .filter(|(_, _, windows)| !windows.is_empty())
        .map(|(id, name, mut windows)| {
            // agy lists the week first; the 5-hour session goes above it, as on the other cards.
            windows.sort_by_key(|window| window.label != "5 hours");
            Provider {
                id: id.into(),
                name: name.into(),
                plan: "Antigravity".into(),
                windows,
                updated_ms: now,
                ..Provider::default()
            }
        })
        .collect();
    if cards.is_empty() {
        return Err(AgyUsageError::Busy);
    }
    Ok(cards)
}

/// The pool a group of agy's limits belongs to (an index into `agy_cards`' pools), from its name and its
/// buckets' ids ("gemini-5h", "3p-weekly", "gemini-argon-wtu-weekly").
fn agy_pool(group: &Value) -> Option<usize> {
    let name = group["name"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let starts = |prefix: &str| {
        group["buckets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|bucket| bucket["id"].as_str())
            .any(|id| id.starts_with(prefix))
    };
    if name.contains("argon") || starts("gemini-argon") {
        Some(2)
    } else if name.contains("claude") || name.contains("gpt") || starts("3p-") {
        Some(1)
    } else if name.contains("gemini") || starts("gemini-") {
        Some(0)
    } else {
        None
    }
}

/// One of agy's buckets as a window: agy says what is left, Isle shows what is used, as on every card.
fn agy_window(bucket: &Value) -> Option<Window> {
    let remaining = bucket["remaining_fraction"].as_f64()?;
    if !(0.0..=1.0).contains(&remaining) {
        return None;
    }
    let label = match bucket["window"].as_str().unwrap_or_default() {
        "5h" => "5 hours".to_owned(),
        "weekly" => "Week".to_owned(),
        "daily" => "Day".to_owned(),
        "" => "Limit".to_owned(),
        other => title_case(other),
    };
    Some(Window {
        label,
        percent: (1.0 - remaining) * 100.0,
        resets_at_ms: bucket["reset_time"].as_str().map_or(0, rfc3339_ms),
    })
}

/// What Antigravity's card says when its numbers could not be read.
fn agy_note(why: AgyUsageError) -> &'static str {
    match why {
        AgyUsageError::NeedsUpdate => "Update Antigravity (agy) to 1.1.11 or newer",
        AgyUsageError::SignIn => "Sign in again with Antigravity",
        AgyUsageError::Offline => "Offline; open this page again in a few minutes",
        AgyUsageError::Busy => "Antigravity didn’t answer; open this page again in a few minutes",
    }
}

/// How long before opening the page asks Antigravity again, after how the last ask went.
fn agy_wait_after(outcome: Result<(), AgyUsageError>) -> Duration {
    match outcome {
        Ok(()) | Err(AgyUsageError::SignIn | AgyUsageError::NeedsUpdate) => AGY_AT_MOST,
        Err(AgyUsageError::Offline | AgyUsageError::Busy) => AGY_AFTER_FAILURE,
    }
}

/// Antigravity's card while it is on in Settings but cannot be read: with the assistant off (Isle asks no AI
/// then), with agy not installed, or not signed in to.
fn agy_unavailable(assistant: bool, installed: bool) -> Provider {
    let why = if !assistant {
        "Turn on the AI Assistant (Settings → Assistant) to read Antigravity"
    } else if !installed {
        "Install Antigravity (agy) to read its limits"
    } else {
        "Sign in with Antigravity (agy) to read its limits"
    };
    Provider {
        empty: why.into(),
        ..agy_shell()
    }
}

/// Antigravity before its first numbers.
fn agy_shell() -> Provider {
    Provider {
        id: "agy".into(),
        name: "Antigravity".into(),
        empty: "Read from Antigravity when this page opens, at most every 30 minutes".into(),
        ..Provider::default()
    }
}

/// `agy`, when it is installed and signed in: nothing is asked of it otherwise.
fn agy_program() -> Option<PathBuf> {
    crate::assistant::agy_signed_in()
        .then(|| crate::assistant::Provider::Agy.program())
        .flatten()
}

/// ChatGPT's plan and limits: asked as Codex's /status does, as often as Claude's, and in between as Codex
/// last saw them in its logs (read again only when its newest log changed).
#[derive(Default)]
struct CodexReader {
    seen: Option<(PathBuf, std::time::SystemTime)>,
    last: Option<Provider>,
    live: Option<Provider>,
    asked: Option<Instant>,
    /// What `read` gave last, shown again while the screen is locked.
    shown: Option<Provider>,
}

impl CodexReader {
    /// The newest of what ChatGPT said and what Codex logged, with the plan as ChatGPT says it now (an
    /// upgrade shows at once); `None` without Codex. `forced`: the page opened; `paused`: the screen is locked.
    fn read(&mut self, forced: bool, paused: bool) -> Option<Provider> {
        let due = |every| self.asked.is_none_or(|at: Instant| at.elapsed() >= every);
        if (forced && due(CLAUDE_AT_MOST)) || (!paused && due(CLAUDE_EVERY)) {
            self.asked = Some(Instant::now());
            // Failed (offline, signed out), the last answer stands and the logs fill in.
            if let Some(fresh) = read_codex_live() {
                // Another plan than the assistant knows: it looks at the models again.
                crate::assistant::plan_seen("codex", &fresh.plan);
                self.live = Some(fresh);
            }
        }
        let logged = self.read_logs();
        self.shown = match (self.live.clone(), logged) {
            (Some(live), Some(logged)) if logged.updated_ms > live.updated_ms => Some(Provider {
                plan: live.plan,
                ..logged
            }),
            (Some(live), _) => Some(live),
            (None, logged) => logged,
        };
        self.shown.clone()
    }

    /// The limits in Codex's newest logs. Both the user's Codex and Isle's are looked at.
    fn read_logs(&mut self) -> Option<Provider> {
        // Each folder's newest, so a long history of the user's own never hides Isle's fresh ones.
        let mut files = Vec::new();
        for sessions in [
            crate::assistant::codex_home().join("sessions"),
            crate::store::data_dir().join("codex/sessions"),
        ] {
            let mut newest = Vec::new();
            newest_logs(&sessions, &mut newest);
            files.extend(newest);
        }
        let modified = |file: &PathBuf| std::fs::metadata(file).and_then(|m| m.modified()).ok();
        files.sort_by_key(|file| std::cmp::Reverse(modified(file)));
        let newest = files
            .first()
            .and_then(|file| Some((file.clone(), modified(file)?)));
        if newest.is_some() && newest == self.seen {
            return self.last.clone();
        }
        self.seen = newest;
        self.last = files
            .iter()
            .take(CODEX_FILES)
            .find_map(|file| codex_limits(file));
        self.last.clone()
    }
}

/// ChatGPT's plan and limits now, with Codex's sign-in (read, never refreshed: that is Codex's to do);
/// `None` when signed out, offline or refused.
fn read_codex_live() -> Option<Provider> {
    let text = std::fs::read_to_string(crate::assistant::codex_home().join("auth.json")).ok()?;
    let sign_in: Value = serde_json::from_str(&text).ok()?;
    let token = sign_in["tokens"]["access_token"].as_str()?;
    let mut request = crate::http::get(CODEX_USAGE, CLAUDE_TIMEOUT)
        .header("Authorization", &format!("Bearer {token}"))
        // Said plainly who asks, never another app.
        .header("User-Agent", concat!("Isle/", env!("CARGO_PKG_VERSION")));
    if let Some(account) = sign_in["tokens"]["account_id"].as_str() {
        request = request.header("ChatGPT-Account-Id", account);
    }
    let response: Value = request
        .call()
        .and_then(|mut reply| reply.body_mut().read_json())
        .map_err(|err| warn!("could not read ChatGPT's usage: {err}"))
        .ok()?;
    Some(codex_live(&response, now_ms()))
}

/// The answer of ChatGPT's usage endpoint as a provider read at `now`.
fn codex_live(response: &Value, now: i64) -> Provider {
    let limits = &response["rate_limit"];
    let windows = ["primary_window", "secondary_window"]
        .iter()
        .filter_map(|key| {
            let window = limits.get(*key).filter(|w| !w.is_null())?;
            Some(Window {
                label: window_label(window["limit_window_seconds"].as_i64().unwrap_or(0) / 60),
                percent: window["used_percent"].as_f64()?,
                resets_at_ms: window["reset_at"].as_i64().map_or(0, |s| s * 1000),
            })
        })
        .collect();
    Provider {
        id: "codex".into(),
        name: "ChatGPT".into(),
        plan: crate::assistant::codex_plan(response["plan_type"].as_str().unwrap_or_default()),
        windows,
        updated_ms: now,
        ..Provider::default()
    }
}

/// The newest limits in one Codex log, from its last part.
fn codex_limits(file: &Path) -> Option<Provider> {
    use std::io::{Read, Seek, SeekFrom};
    let mut log = std::fs::File::open(file).ok()?;
    let length = log.metadata().ok()?.len();
    log.seek(SeekFrom::Start(length.saturating_sub(CODEX_TAIL)))
        .ok()?;
    let mut tail = Vec::new();
    log.read_to_end(&mut tail).ok()?;
    let text = String::from_utf8_lossy(&tail);
    let (limits, at) = text.lines().rev().find_map(|line| {
        // Most lines are messages; only parse the ones that can hold limits.
        if !line.contains("rate_limits") {
            return None;
        }
        let event: Value = serde_json::from_str(line).ok()?;
        let limits = find_key(&event, "rate_limits")?.clone();
        Some((limits, event["timestamp"].as_str().map_or(0, rfc3339_ms)))
    })?;
    let modified = std::fs::metadata(file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| jiff::Timestamp::try_from(t).ok())
        .map(jiff::Timestamp::as_millisecond)
        .unwrap_or(0);
    Some(Provider {
        id: "codex".into(),
        name: "ChatGPT".into(),
        plan: crate::assistant::codex_plan(limits["plan_type"].as_str().unwrap_or_default()),
        windows: codex_windows(&limits),
        updated_ms: if at > 0 { at } else { modified },
        note: "As of Codex’s last use".into(),
        ..Provider::default()
    })
}

/// Codex's session logs, newest first: sessions/<year>/<month>/<day>/*.jsonl.
fn newest_logs(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort_by(|a, b| b.cmp(a));
    for path in entries {
        if files.len() >= CODEX_FILES {
            return;
        }
        if path.is_dir() {
            newest_logs(&path, files);
        } else if path.extension().is_some_and(|e| e == "jsonl") {
            files.push(path);
        }
    }
}

/// The primary and secondary limits ChatGPT reports.
fn codex_windows(limits: &Value) -> Vec<Window> {
    ["primary", "secondary"]
        .iter()
        .filter_map(|key| {
            let window = limits.get(*key).filter(|w| !w.is_null())?;
            Some(Window {
                label: window_label(window["window_minutes"].as_i64().unwrap_or(0)),
                percent: window["used_percent"].as_f64()?,
                resets_at_ms: window["resets_at"].as_i64().map_or(0, |s| s * 1000),
            })
        })
        .collect()
}

/// A window of `minutes` as people say it: "5 hours", "Week", "30 days".
fn window_label(minutes: i64) -> String {
    match minutes {
        300 => "5 hours".to_owned(),
        10080 => "Week".to_owned(),
        m if m > 0 && m % 1440 == 0 => format!("{} days", m / 1440),
        m if m > 0 => format!("{} hours", (m + 30) / 60),
        _ => "Limit".to_owned(),
    }
}

/// The first value under `key`, at any depth.
fn find_key<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map
            .get(key)
            .filter(|v| !v.is_null())
            .or_else(|| map.values().find_map(|v| find_key(v, key))),
        Value::Array(items) => items.iter().find_map(|v| find_key(v, key)),
        _ => None,
    }
}

/// 0 when the time does not parse.
fn rfc3339_ms(text: &str) -> i64 {
    text.parse::<jiff::Timestamp>()
        .map_or(0, jiff::Timestamp::as_millisecond)
}

/// A limit's kind as a label: "weekly_opus" reads "Weekly Opus".
fn title_case(text: &str) -> String {
    text.split(['_', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or(String::new(), |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn antigravity_on_but_unreadable_keeps_its_card_and_says_why() {
        let card = |assistant, installed| {
            let card = agy_unavailable(assistant, installed);
            assert_eq!((card.id.as_str(), card.windows.len()), ("agy", 0));
            card.empty
        };
        assert!(card(false, true).contains("Turn on the AI Assistant"));
        assert!(card(true, false).contains("Install Antigravity"));
        assert!(card(true, true).contains("Sign in with Antigravity"));
    }

    #[test]
    fn reads_antigravitys_pools_as_agy_lists_them() {
        // As agy 1.5.14 answers `--print /usage --output-format json`, with some of each limit used.
        let response = serde_json::json!({"status": "SUCCESS", "command": {"name": "usage", "data": {
            "description": "For paid Pro plans, Argon quota is separate.",
            "groups": [
                {"name": "Gemini Models", "buckets": [
                    {"id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.75, "reset_time": "2026-11-29T03:51:45Z"},
                    {"id": "gemini-5h", "window": "5h", "remaining_fraction": 1, "reset_time": "2026-11-22T08:51:45Z"}]},
                {"name": "Claude and GPT models", "buckets": [
                    {"id": "3p-weekly", "window": "weekly", "remaining_fraction": 0.5, "reset_time": "2026-11-29T03:51:45Z"},
                    {"id": "3p-5h", "window": "5h", "remaining_fraction": 0.1, "reset_time": "2026-11-22T08:51:45Z"}]},
                {"name": "Gemini 4 Argon", "buckets": [
                    {"id": "gemini-argon-wtu-weekly", "window": "weekly", "remaining_fraction": 2, "reset_time": ""}]}]}}});
        let cards = agy_cards(&response, 42).unwrap();
        let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
        // Argon's only bucket is no real share: no card for it.
        assert_eq!(ids, ["agy", "agy-claude-gpt"]);
        assert_eq!(
            (cards[0].name.as_str(), cards[0].plan.as_str()),
            ("Gemini", "Antigravity")
        );
        // Used, not left; the 5-hour session first; no plan guessed from agy's words.
        let gemini: Vec<(&str, f64)> = cards[0]
            .windows
            .iter()
            .map(|w| (w.label.as_str(), w.percent))
            .collect();
        assert_eq!(gemini, [("5 hours", 0.0), ("Week", 25.0)]);
        assert_eq!(cards[1].windows[0].label, "5 hours");
        assert!((cards[1].windows[0].percent - 90.0).abs() < 1e-9);
        assert_eq!(cards[0].windows[1].resets_at_ms, 1_795_924_305_000);
        assert_eq!(cards[0].updated_ms, 42);
        // Nothing it knows: no cards.
        assert_eq!(
            agy_cards(&serde_json::json!({"command": {"data": {"groups": []}}}), 0),
            Err(AgyUsageError::Busy)
        );
        assert_eq!(
            agy_cards(&serde_json::json!({}), 0),
            Err(AgyUsageError::Busy)
        );
    }

    #[test]
    fn antigravity_is_asked_again_at_most_every_half_hour() {
        assert_eq!(agy_wait_after(Ok(())), AGY_AT_MOST);
        assert_eq!(agy_wait_after(Err(AgyUsageError::SignIn)), AGY_AT_MOST);
        assert_eq!(
            agy_wait_after(Err(AgyUsageError::Offline)),
            AGY_AFTER_FAILURE
        );
        assert_eq!(agy_wait_after(Err(AgyUsageError::Busy)), AGY_AFTER_FAILURE);
        assert_eq!(agy_wait_after(Err(AgyUsageError::NeedsUpdate)), AGY_AT_MOST);
        // Off unless Settings say otherwise, also from an extension that doesn't send it.
        let config: Config = serde_json::from_str(r#"{"enabled": true}"#).unwrap();
        assert!(!config.agy);
    }

    #[test]
    fn reads_chatgpts_plan_and_limits_as_status_does() {
        // A free account, as the endpoint answered on 2026-10-26: one 30-day window.
        let free = json!({"plan_type": "free", "rate_limit": {"allowed": true, "limit_reached": false,
            "primary_window": {"used_percent": 82, "limit_window_seconds": 2_592_000,
                "reset_after_seconds": 2_464_312, "reset_at": 1_795_444_424},
            "secondary_window": null}});
        let codex = codex_live(&free, 1_000);
        assert_eq!((codex.id.as_str(), codex.plan.as_str()), ("codex", "Free"));
        assert_eq!(codex.updated_ms, 1_000);
        assert_eq!(
            codex.windows,
            [Window {
                label: "30 days".into(),
                percent: 82.0,
                resets_at_ms: 1_795_444_424_000
            }]
        );
        // A paid one: 5 hours and a week.
        let pro = json!({"plan_type": "prolite", "rate_limit": {
            "primary_window": {"used_percent": 5, "limit_window_seconds": 18_000, "reset_at": 10},
            "secondary_window": {"used_percent": 23, "limit_window_seconds": 604_800, "reset_at": 20}}});
        let codex = codex_live(&pro, 0);
        // As Codex names it.
        assert_eq!(codex.plan, "Pro");
        let labels: Vec<&str> = codex.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["5 hours", "Week"]);
    }

    #[test]
    fn reads_groks_weekly_allowance() {
        // As Grok's billing endpoint answered: one weekly pool, on-demand unused, products are slices of it.
        let response = json!({"config": {
            "creditUsagePercent": 51.0,
            "currentPeriod": {"type": "USAGE_PERIOD_TYPE_WEEKLY",
                "end": "2026-10-27T09:17:29.281618+00:00"},
            "onDemandCap": {"val": 10},
            "onDemandUsed": {"val": 0},
            "productUsage": [{"product": "GrokBuild", "usagePercent": 14.0}]
        }});
        let grok = grok_live(&response, 1_000);
        assert_eq!((grok.id.as_str(), grok.name.as_str()), ("grok", "Grok"));
        assert_eq!(grok.updated_ms, 1_000);
        assert_eq!(grok.windows.len(), 1);
        assert_eq!(grok.windows[0].label, "Week");
        assert_eq!(grok.windows[0].percent, 51.0);
        assert!(grok.windows[0].resets_at_ms > 0);
        // On-demand shows once it is actually used.
        let over = json!({"config": {"creditUsagePercent": 100.0,
            "currentPeriod": {"type": "USAGE_PERIOD_TYPE_MONTHLY", "end": "2026-11-01T00:00:00Z"},
            "onDemandCap": {"val": 500}, "onDemandUsed": {"val": 125}}});
        let grok = grok_live(&over, 0);
        let labels: Vec<&str> = grok.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["Month", "On demand"]);
        assert_eq!(grok.windows[1].percent, 25.0);
    }

    #[test]
    fn reads_groks_plan_usage_from_the_cli() {
        // As `grok usage --json` answered on 2026-12-22: a weekly Premium limit, pay-as-you-go unused.
        let response = json!({
            "status": "ok",
            "plan": "Premium",
            "period": "weekly",
            "usedPercent": 36.57638136511376,
            "resetsAt": "2026-12-23T23:44:39Z",
            "payAsYouGo": {"mode": "unlimited", "usedCents": 0},
            "partialFailure": null
        });
        let grok = grok_from_cli(&response, 1_000).unwrap();
        assert_eq!(
            (grok.id.as_str(), grok.name.as_str(), grok.plan.as_str()),
            ("grok", "Grok", "Premium")
        );
        assert_eq!(grok.updated_ms, 1_000);
        assert_eq!(grok.windows.len(), 1);
        assert_eq!(grok.windows[0].label, "Week");
        assert_eq!(grok.windows[0].percent, 36.57638136511376);
        assert_eq!(
            grok.windows[0].resets_at_ms,
            rfc3339_ms("2026-12-23T23:44:39Z")
        );
        assert!(grok.empty.is_empty());
        // A capped on-demand pool shows once it is used.
        let over = json!({
            "status": "ok",
            "plan": "Premium",
            "period": "monthly",
            "usedPercent": 100,
            "resetsAtMs": 1_800_000_000_000i64,
            "payAsYouGo": {"mode": "limited", "usedCents": 125, "limitCents": 500}
        });
        let grok = grok_from_cli(&over, 0).unwrap();
        let labels: Vec<&str> = grok.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["Month", "On demand"]);
        assert_eq!(grok.windows[1].percent, 25.0);
        // Older `grok usage --json` dumped session tokens, which are not a plan window.
        assert!(grok_from_cli(&json!({"inputTokens": 12, "outputTokens": 3}), 0).is_none());
        let team =
            grok_from_cli(&json!({"status": "managedByTeam", "plan": "Premium"}), 0).unwrap();
        assert!(team.windows.is_empty());
        assert_eq!(team.empty, "Usage limits are managed by your team");
    }

    #[test]
    fn sleeps_until_something_is_due() {
        let minutes = |m: u64| Duration::from_secs(m * 60);
        // Codex signed in: its logs each minute.
        assert_eq!(next_wait(true, Some(minutes(10)), None), LOCAL_EVERY);
        // Only Claude: until it is due, not each minute.
        assert_eq!(next_wait(false, Some(minutes(10)), None), minutes(10));
        assert_eq!(next_wait(false, Some(minutes(60)), None), minutes(30));
        // A window that resets sooner wakes it, to start that window over.
        assert_eq!(
            next_wait(false, Some(minutes(10)), Some(minutes(3))),
            minutes(3)
        );
        // Claude not asked (locked, or signed out): only for a sign-in.
        assert_eq!(next_wait(false, None, None), NOTHING_SIGNED_IN_EVERY);
        // Overdue never spins.
        assert_eq!(next_wait(true, Some(Duration::ZERO), None), MIN_WAIT);
    }

    #[test]
    fn finds_the_next_reset() {
        let provider = |resets: &[i64]| Provider {
            windows: resets
                .iter()
                .map(|&resets_at_ms| Window {
                    resets_at_ms,
                    ..Window::default()
                })
                .collect(),
            ..Provider::default()
        };
        let providers = [provider(&[0, 5_000]), provider(&[900, 3_000])];
        assert_eq!(
            next_reset(&providers, 1_000),
            Some(Duration::from_millis(2_000))
        );
        assert_eq!(next_reset(&providers, 6_000), None);
    }

    #[test]
    fn offline_is_tried_again_soon_and_a_failing_server_ever_later() {
        let offline = Some(Err(&ClaudeError::Offline));
        let waits: Vec<u64> = (1..=6).map(|n| wait_after(offline, n).as_secs()).collect();
        assert_eq!(waits, [30, 60, 120, 300, 600, 600]);
        let busy = Some(Err(&ClaudeError::Busy));
        let waits: Vec<u64> = (1..=5).map(|n| wait_after(busy, n).as_secs()).collect();
        assert_eq!(waits, [60, 300, 1200, 2400, 3600]);
        assert_eq!(wait_after(busy, 9), CLAUDE_BACKOFF);
        assert_eq!(wait_after(Some(Ok(())), 0), CLAUDE_EVERY);
        assert_eq!(
            wait_after(Some(Err(&ClaudeError::NeedsRefresh)), 3),
            CLAUDE_AT_MOST
        );
    }

    #[test]
    fn opening_the_page_asks_claude_at_most_every_two_minutes() {
        assert_eq!(page_wait(None), Some(CLAUDE_AT_MOST));
        assert_eq!(page_wait(Some(ClaudeError::SignIn)), Some(CLAUDE_AT_MOST));
        assert_eq!(
            page_wait(Some(ClaudeError::Offline)),
            Some(OFFLINE_RETRIES[0])
        );
        assert_eq!(page_wait(Some(ClaudeError::Busy)), None);
    }

    #[test]
    fn reads_claudes_limits_whatever_the_plan_has() {
        let team = json!({"five_hour": {"utilization": 21.0}, "limits": [
            {"kind": "session", "group": "session", "percent": 21, "resets_at": "2026-10-21T16:10:00+00:00"},
            {"kind": "weekly_scoped", "group": "weekly", "percent": 0, "resets_at": "2026-10-24T21:00:00+00:00",
             "scope": {"model": {"display_name": "Fable"}}}]});
        let windows = claude_windows(&team);
        assert_eq!(windows.len(), 2);
        assert_eq!(
            (windows[0].label.as_str(), windows[0].percent),
            ("5 hours", 21.0)
        );
        assert_eq!(
            windows[0].resets_at_ms,
            rfc3339_ms("2026-10-21T16:10:00+00:00")
        );
        assert_eq!(windows[1].label, "Week · Fable");
        let older = json!({"five_hour": {"utilization": 4.0, "resets_at": null}, "seven_day": {"utilization": 31.5},
            "seven_day_opus": null});
        let windows = claude_windows(&older);
        assert_eq!(
            windows.iter().map(|w| w.label.as_str()).collect::<Vec<_>>(),
            ["5 hours", "Week"]
        );
    }

    #[test]
    fn reads_what_codex_saw() {
        let pro = json!({"primary": {"used_percent": 9.0, "window_minutes": 10080, "resets_at": 1793084579},
            "secondary": null, "plan_type": "prolite"});
        let windows = codex_windows(&pro);
        assert_eq!(windows.len(), 1);
        assert_eq!(
            (windows[0].label.as_str(), windows[0].percent),
            ("Week", 9.0)
        );
        assert_eq!(windows[0].resets_at_ms, 1_793_084_579_000);
        assert_eq!(crate::assistant::codex_plan("prolite"), "Pro");
        let plus = json!({"primary": {"used_percent": 50.0, "window_minutes": 300}, "secondary":
            {"used_percent": 20.0, "window_minutes": 10080}});
        let labels: Vec<_> = codex_windows(&plus).into_iter().map(|w| w.label).collect();
        assert_eq!(labels, ["5 hours", "Week"]);
        let line = json!({"timestamp": "2026-10-21T08:59:00Z", "payload": {"info": {}, "rate_limits": pro}});
        assert_eq!(
            find_key(&line, "rate_limits").unwrap()["plan_type"],
            "prolite"
        );
    }

    #[test]
    fn warns_once_per_mark_and_window() {
        let config = Config {
            enabled: true,
            ..Config::default()
        };
        let mut alerted = Alerted::new();
        let at = |percent: f64| {
            vec![Provider {
                id: "claude".into(),
                name: "Claude".into(),
                windows: vec![Window {
                    label: "5 hours".into(),
                    percent,
                    resets_at_ms: 2_000,
                }],
                ..Provider::default()
            }]
        };
        assert!(marks_passed(&at(50.0), &config, &mut alerted, 1_000).is_empty());
        assert_eq!(
            marks_passed(&at(82.0), &config, &mut alerted, 1_000).len(),
            1
        );
        assert!(marks_passed(&at(85.0), &config, &mut alerted, 1_000).is_empty());
        assert_eq!(
            marks_passed(&at(96.0), &config, &mut alerted, 1_000).len(),
            1
        );
        assert!(marks_passed(&at(99.0), &config, &mut alerted, 1_000).is_empty());
        // Once the window has reset, it may warn again.
        assert!(marks_passed(&[], &config, &mut alerted, 3_000).is_empty() && alerted.is_empty());
    }

    #[test]
    fn a_reset_read_a_moment_off_is_the_same_window() {
        let config = Config {
            enabled: true,
            ..Config::default()
        };
        let mut alerted = Alerted::new();
        let at = |percent: f64, resets_at_ms: i64| {
            vec![Provider {
                id: "claude".into(),
                name: "Claude".into(),
                windows: vec![Window {
                    label: "5 hours".into(),
                    percent,
                    resets_at_ms,
                }],
                ..Provider::default()
            }]
        };
        let reset = 1_793_084_579_000;
        assert_eq!(
            marks_passed(&at(82.0, reset + 123), &config, &mut alerted, 1_000).len(),
            1
        );
        assert!(marks_passed(&at(83.0, reset + 456), &config, &mut alerted, 2_000).is_empty());
        assert!(marks_passed(&at(84.0, reset - 80), &config, &mut alerted, 3_000).is_empty());
        assert_eq!(
            marks_passed(&at(96.0, reset + 7), &config, &mut alerted, 4_000).len(),
            1
        );
        // The next window, hours later, warns again.
        let next = reset + 5 * 3600 * 1000;
        assert_eq!(
            marks_passed(&at(82.0, next), &config, &mut alerted, 5_000).len(),
            1
        );
    }

    #[test]
    fn a_limit_with_no_known_reset_warns_once_until_it_is_low_again() {
        let config = Config {
            enabled: true,
            ..Config::default()
        };
        let mut alerted = Alerted::new();
        let at = |percent: f64| {
            vec![Provider {
                id: "codex".into(),
                name: "ChatGPT".into(),
                windows: vec![Window {
                    label: "Week".into(),
                    percent,
                    resets_at_ms: 0,
                }],
                ..Provider::default()
            }]
        };
        assert_eq!(
            marks_passed(&at(85.0), &config, &mut alerted, 1_000).len(),
            1
        );
        // A minute later, and later still: no repeat.
        assert!(marks_passed(&at(85.0), &config, &mut alerted, 61_000).is_empty());
        assert!(marks_passed(&at(86.0), &config, &mut alerted, 121_000).is_empty());
        // Low again (a reset nobody announced), then high: a new warning.
        assert!(marks_passed(&at(5.0), &config, &mut alerted, 181_000).is_empty());
        assert_eq!(
            marks_passed(&at(83.0), &config, &mut alerted, 241_000).len(),
            1
        );
    }

    #[test]
    fn reads_the_newest_limits_from_the_end_of_a_codex_log() {
        let file = std::env::temp_dir().join(format!("isle-codex-{}.jsonl", std::process::id()));
        let line = |percent: f64| {
            json!({"timestamp": "2026-10-21T08:00:00Z", "payload": {"rate_limits": {"plan_type": "plus",
                "primary": {"used_percent": percent, "window_minutes": 300, "resets_at": 1793084579}}}})
            .to_string()
        };
        let filler = "x".repeat(300 * 1024);
        std::fs::write(
            &file,
            format!(
                "{}\n{filler}\n{}\n{{\"other\":1}}\n",
                line(10.0),
                line(42.0)
            ),
        )
        .unwrap();
        let codex = codex_limits(&file).unwrap();
        assert_eq!(
            (codex.plan.as_str(), codex.windows[0].percent),
            ("Plus", 42.0)
        );
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn a_window_past_its_reset_starts_over() {
        let mut provider = Provider {
            windows: vec![Window {
                label: "Week".into(),
                percent: 70.0,
                resets_at_ms: 1_000,
            }],
            ..Provider::default()
        };
        settle(&mut provider, 2_000);
        assert_eq!(provider.windows[0].percent, 0.0);
    }

    #[test]
    #[ignore = "asks Grok with this computer's sign-in"]
    fn reads_the_real_grok_usage() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            match tokio::task::spawn_blocking(read_grok).await.unwrap() {
                Ok(provider) => println!(
                    "grok plan={} windows={:?} empty={:?} note={:?}",
                    provider.plan, provider.windows, provider.empty, provider.note
                ),
                Err(err) => println!("grok: {err:?}"),
            }
        });
    }
}
