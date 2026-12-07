// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! AI plan usage: Claude's, ChatGPT's (as Codex sees it), Grok's and Antigravity's limits, read where each CLI's own
//! /usage or /status reads them, and a warning once as a limit nears. These are isled's rules
//! (crates/isle-daemon/src/usage.rs, with the plan names of assistant/models.rs and the sign-ins of
//! assistant/grok.rs and assistant/agy.rs), copied so Isle for Windows reads, waits, backs off and warns exactly as
//! it does; and the Usage page's own (gnome-extension/src/pages/usage.js, alerts.js's `usage`). Nothing here asks
//! the network or starts a program: that is `Io`'s, on Windows win/usage.rs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Codex's local logs are read each minute while signed in; Claude is asked every 10, backing off to an hour after
/// failures so its server is never pressed. Nothing runs while locked or with usage off.
pub const LOCAL_EVERY: Duration = Duration::from_secs(60);
pub const CLAUDE_EVERY: Duration = Duration::from_secs(10 * 60);
pub const CLAUDE_BACKOFF: Duration = Duration::from_secs(60 * 60);
/// Without Codex signed in, the sign-in files are looked for this often, or when Claude is due.
pub const NOTHING_SIGNED_IN_EVERY: Duration = Duration::from_secs(30 * 60);
/// The shortest sleep, so a deadline just missed never spins.
pub const MIN_WAIT: Duration = Duration::from_secs(1);
/// Offline (as at sign-in, before the network is up), Claude is asked again after these, then as usual.
pub const OFFLINE_RETRIES: [Duration; 4] = [
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(2 * 60),
    Duration::from_secs(5 * 60),
];
/// After a server's first and second failure in a row (a passing error), it is asked again after these; then ever
/// later, up to CLAUDE_BACKOFF.
pub const BUSY_RETRIES: [Duration; 2] = [Duration::from_secs(60), Duration::from_secs(5 * 60)];
/// Only the end of a Codex log is read: its newest limits are written last.
const CODEX_TAIL: u64 = 256 * 1024;
/// Asked to refresh (the page opened), Claude is asked again only after this long.
pub const CLAUDE_AT_MOST: Duration = Duration::from_secs(2 * 60);
/// Antigravity is read only when the page opens, and then at most this often (see `agy_wait_after`).
pub const AGY_AT_MOST: Duration = Duration::from_secs(30 * 60);
/// After a failed read, opening the page asks again after this long.
pub const AGY_AFTER_FAILURE: Duration = Duration::from_secs(5 * 60);
/// A failed read (the network slow, agy busy starting up) is tried again by itself this long after the first,
/// second and third failure in a row; after that, on opening the page.
pub const AGY_RETRIES: [Duration; 3] = [
    Duration::from_secs(20),
    Duration::from_secs(60),
    Duration::from_secs(3 * 60),
];
/// Every request waits at most this long for its answer.
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// Only Codex's newest session logs are looked at.
const CODEX_FILES: usize = 8;
/// Where Codex's /status reads the plan and its limits.
pub const CODEX_USAGE: &str = "https://chatgpt.com/backend-api/wham/usage";
/// Where Claude Code's /usage reads them.
pub const CLAUDE_USAGE: &str = "https://api.anthropic.com/api/oauth/usage";
/// Said plainly who asks, never another app.
pub const USER_AGENT: &str = concat!("Isle/", env!("CARGO_PKG_VERSION"));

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

/// What Settings say (GNOME's usage-enabled, usage-claude, usage-codex, usage-grok, usage-agy, usage-warn,
/// usage-critical).
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub claude: bool,
    pub codex: bool,
    pub grok: bool,
    pub agy: bool,
    pub warn: f64,
    pub critical: f64,
}

impl Default for Config {
    /// Usage off, warnings at 80% and 95%.
    fn default() -> Self {
        Self {
            enabled: false,
            claude: true,
            codex: true,
            grok: true,
            agy: false,
            warn: 80.0,
            critical: 95.0,
        }
    }
}

/// Why Claude's or Grok's limits could not be read (isled's ClaudeError and GrokError, which back off alike).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The sign-in ran out; the app renews it once opened.
    NeedsRefresh,
    /// No sign-in, or the server turned it down.
    SignIn,
    /// No network (yet).
    Offline,
    /// The server failed or answered in a way not understood.
    Busy,
}

impl Failure {
    /// What Claude's card says, under the last numbers.
    pub fn claude_note(self) -> &'static str {
        match self {
            Failure::NeedsRefresh => "Open Claude Code to refresh its sign-in",
            Failure::SignIn => "Sign in again with Claude Code",
            Failure::Offline => "Offline; showing the last numbers",
            Failure::Busy => "Could not reach Claude; showing the last numbers",
        }
    }

    /// What Grok's card says, under the last numbers.
    pub fn grok_note(self) -> &'static str {
        match self {
            Failure::NeedsRefresh => "Open Grok to refresh its sign-in",
            Failure::SignIn => "Sign in again with Grok",
            Failure::Offline => "Offline; showing the last numbers",
            Failure::Busy => "Could not reach Grok; showing the last numbers",
        }
    }

    /// How a request that went wrong reads: refused (401, 403), answered badly, or never answered.
    pub fn of_status(status: Option<u16>) -> Failure {
        match status {
            Some(401 | 403) => Failure::SignIn,
            Some(_) => Failure::Busy,
            None => Failure::Offline,
        }
    }
}

/// Why agy's usage could not be read: it picks the note shown and when to try again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgyError {
    /// Older than 1.1.11, where `/usage` would have started a model turn: never asked.
    NeedsUpdate,
    SignIn,
    Offline,
    Busy,
}

/// The marks already warned about, by "provider/window/reset": 1 the warning, 2 the critical one.
pub type Alerted = BTreeMap<String, u8>;

/// A mark newly passed: the provider's name, the window, its share and its reset (isled's Alert signal).
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub provider: String,
    pub window: String,
    pub percent: f64,
    pub resets_at_ms: i64,
}

/// What reading asks of the system: the files, the network and agy (win/usage.rs on Windows).
pub trait Io {
    fn now_ms(&self) -> i64;
    /// Whether Claude Code's sign-in file is there.
    fn claude_signed_in(&self) -> bool;
    /// Claude's plan as Claude Code names it, for its card before any limits are read.
    fn claude_plan(&self) -> String;
    /// Grok's plan as Grok last cached it.
    fn grok_plan(&self) -> String;
    /// Claude's limits now (`read_claude` in isled).
    fn read_claude(&mut self) -> Result<Provider, Failure>;
    /// Whether Grok's sign-in file is there.
    fn grok_signed_in(&self) -> bool;
    fn read_grok(&mut self) -> Result<Provider, Failure>;
    /// Whether Codex is signed in, so its logs may yet bring limits worth a look each minute.
    fn codex_signed_in(&self) -> bool;
    /// ChatGPT's plan and limits now; `None` when signed out, offline or refused.
    fn read_codex_live(&mut self) -> Option<Provider>;
    /// Whether agy is installed and signed in: nothing is asked of it otherwise.
    fn agy_ready(&self) -> bool;
    /// What `agy --print /usage` answers.
    fn agy_usage(&mut self) -> Result<Value, AgyError>;
    /// Shows `usage` now, before a slow read finishes (Antigravity's).
    fn publish(&mut self, usage: &Usage);
    fn save_alerted(&mut self, alerted: &Alerted);
    fn save_agy(&mut self, cards: &[Provider]);
    fn load_agy(&mut self) -> Vec<Provider>;
}

/// What one read gives: the numbers, the marks newly passed, and how long to sleep (`None`: until woken).
#[derive(Debug)]
pub struct Step {
    pub usage: Usage,
    pub marks: Vec<Mark>,
    pub next: Option<Duration>,
}

/// isled's reading loop (`run`), one turn at a time: what it keeps between turns.
pub struct Reader {
    alerted: Alerted,
    claude: Option<Provider>,
    asked_claude: Option<Instant>,
    claude_wait: Duration,
    /// Failures in a row, and how the last ask went wrong (`None`: it did not).
    failures: usize,
    last_error: Option<Failure>,
    grok: Option<Provider>,
    asked_grok: Option<Instant>,
    grok_wait: Duration,
    grok_failures: usize,
    grok_last_error: Option<Failure>,
    codex: CodexReader,
    /// Antigravity's last numbers are kept, so its cards show them from the start, as old as they say.
    agy: Vec<Provider>,
    agy_loaded: bool,
    asked_agy: Option<Instant>,
    agy_wait: Duration,
    agy_failures: usize,
    /// A failed read's one retry: when it is due.
    agy_retry: Option<Instant>,
}

impl Reader {
    /// With the marks warned about before (kept on disk), Codex's session logs in `codex_sessions`.
    pub fn new(alerted: Alerted, codex_sessions: Vec<PathBuf>) -> Self {
        Self {
            alerted,
            claude: None,
            asked_claude: None,
            claude_wait: CLAUDE_EVERY,
            failures: 0,
            last_error: None,
            grok: None,
            asked_grok: None,
            grok_wait: CLAUDE_EVERY,
            grok_failures: 0,
            grok_last_error: None,
            codex: CodexReader {
                sessions: codex_sessions,
                ..CodexReader::default()
            },
            agy: Vec::new(),
            agy_loaded: false,
            asked_agy: None,
            agy_wait: AGY_AT_MOST,
            agy_failures: 0,
            agy_retry: None,
        }
    }

    /// One turn: `forced` when woken (the page opened, or Settings changed), `opened` when the page opened since
    /// the last, `paused` while the screen is locked.
    pub fn step(
        &mut self,
        io: &mut impl Io,
        config: &Config,
        forced: bool,
        opened: bool,
        paused: bool,
    ) -> Step {
        if !config.enabled {
            return Step {
                usage: Usage::default(),
                marks: Vec::new(),
                next: None,
            };
        }
        let mut providers = Vec::new();
        if config.claude && io.claude_signed_in() {
            let asked = self.asked_claude;
            let due = |every| asked.is_none_or(|at: Instant| at.elapsed() >= every);
            // Opening the page asks sooner, but never while Claude's server is given time after failing.
            if (forced && page_wait(self.last_error).is_some_and(due))
                || (!paused && due(self.claude_wait))
            {
                self.asked_claude = Some(Instant::now());
                let fresh = io.read_claude();
                self.failures = if fresh.is_ok() { 0 } else { self.failures + 1 };
                self.last_error = fresh.as_ref().err().copied();
                self.claude_wait = wait_after(Some(fresh.as_ref().map(|_| ())), self.failures);
                self.claude = match (fresh, self.claude.take()) {
                    (Ok(fresh), _) => Some(fresh),
                    // The last numbers stay, saying why they are old.
                    (Err(why), Some(last)) => Some(Provider {
                        note: why.claude_note().into(),
                        ..last
                    }),
                    (Err(why), None) => Some(Provider {
                        note: why.claude_note().into(),
                        ..shell("claude", "Claude", io.claude_plan())
                    }),
                };
            }
            providers.extend(self.claude.clone());
        } else {
            // Turned off (or signed out): turned on again, it is read at once, not after a wait left from before.
            self.claude = None;
            self.asked_claude = None;
            self.failures = 0;
            self.last_error = None;
        }
        if config.grok && io.grok_signed_in() {
            let asked = self.asked_grok;
            let due = |every| asked.is_none_or(|at: Instant| at.elapsed() >= every);
            if (forced && page_wait(self.grok_last_error).is_some_and(due))
                || (!paused && due(self.grok_wait))
            {
                self.asked_grok = Some(Instant::now());
                let fresh = io.read_grok();
                self.grok_failures = if fresh.is_ok() {
                    0
                } else {
                    self.grok_failures + 1
                };
                self.grok_last_error = fresh.as_ref().err().copied();
                self.grok_wait = wait_after(Some(fresh.as_ref().map(|_| ())), self.grok_failures);
                self.grok = match (fresh, self.grok.take()) {
                    (Ok(fresh), _) => Some(fresh),
                    (Err(why), Some(last)) => Some(Provider {
                        note: why.grok_note().into(),
                        ..last
                    }),
                    (Err(why), None) => Some(Provider {
                        note: why.grok_note().into(),
                        ..shell("grok", "Grok", io.grok_plan())
                    }),
                };
            }
            providers.extend(self.grok.clone());
        } else {
            self.grok = None;
            self.asked_grok = None;
            self.grok_failures = 0;
            self.grok_last_error = None;
        }
        if config.codex && paused && !forced {
            // Locked, nobody sees them: the last numbers stand until unlocking.
            providers.extend(self.codex.shown.clone());
        } else if config.codex {
            providers.extend(self.codex.read(io, forced, paused));
        }
        // Not on a timer: only on opening the page, at most every 30 minutes, with nobody looking never.
        let agy_from = providers.len();
        if config.agy && io.agy_ready() {
            let retry = self.agy_retry.is_some_and(|at| Instant::now() >= at);
            let due = self
                .asked_agy
                .is_none_or(|at| at.elapsed() >= self.agy_wait);
            if !paused && (retry || (opened && due)) {
                self.asked_agy = Some(Instant::now());
                // The others show at once: agy may take a few seconds. With no numbers yet, its card says it is
                // being read, not that it waits for the page.
                let reading = Provider {
                    empty: "Reading from Antigravity…".into(),
                    ..agy_shell()
                };
                let cards = if self.agy.iter().any(|card| card.updated_ms > 0) {
                    self.agy.clone()
                } else {
                    vec![reading]
                };
                let shown = providers.iter().chain(&cards).cloned().collect();
                io.publish(&Usage { providers: shown });
                let now = io.now_ms();
                let fresh = io
                    .agy_usage()
                    .and_then(|response| agy_cards(&response, now));
                self.agy_wait = agy_wait_after(fresh.as_ref().map(|_| ()).map_err(|why| *why));
                self.agy_failures = if fresh.is_ok() {
                    0
                } else {
                    self.agy_failures + 1
                };
                self.agy_retry = match fresh {
                    Err(AgyError::Offline | AgyError::Busy) => AGY_RETRIES
                        .get(self.agy_failures - 1)
                        .map(|wait| Instant::now() + *wait),
                    _ => None,
                };
                if let Ok(cards) = &fresh {
                    io.save_agy(cards);
                }
                let last = std::mem::take(&mut self.agy);
                self.agy = match fresh {
                    Ok(cards) => cards,
                    // The last numbers stay, saying why they are old.
                    Err(why) if !last.is_empty() && last[0].updated_ms > 0 => last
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
            if !self.agy_loaded {
                self.agy_loaded = true;
                if self.agy.is_empty() {
                    self.agy = io.load_agy();
                }
            }
            if self.agy.is_empty() {
                self.agy.push(agy_shell());
            }
            providers.extend(self.agy.clone());
        } else {
            // Turned off (or signed out): turned on again, it is read at once.
            self.agy.clear();
            self.agy_loaded = false;
            self.asked_agy = None;
            self.agy_retry = None;
            self.agy_failures = 0;
            // On in Settings but not installed now: its card says why rather than going, and the numbers come back
            // by themselves once it is (isled's `agy_unavailable`).
            if config.agy {
                providers.push(Provider {
                    empty: "Install Antigravity (agy) to read its limits".into(),
                    ..agy_shell()
                });
            }
        }
        let now = io.now_ms();
        for provider in &mut providers {
            settle(provider, now);
        }
        let marks = marks_passed(&providers, config, &mut self.alerted, now);
        if !marks.is_empty() {
            io.save_alerted(&self.alerted);
        }
        let due_in = |asked: Option<Instant>, wait: Duration| {
            wait.saturating_sub(asked.map_or(Duration::ZERO, |at| at.elapsed()))
        };
        let claude_due_in = self
            .claude
            .as_ref()
            .filter(|_| !paused)
            .map(|_| due_in(self.asked_claude, self.claude_wait));
        let grok_due_in = self
            .grok
            .as_ref()
            .filter(|_| !paused)
            .map(|_| due_in(self.asked_grok, self.grok_wait));
        let agy_due_in = self
            .agy_retry
            .filter(|_| !paused)
            .map(|at| at.saturating_duration_since(Instant::now()));
        let remote_due = [claude_due_in, grok_due_in, agy_due_in]
            .into_iter()
            .flatten()
            .min();
        // Antigravity's resets wake nothing: it is read again only on opening the page.
        let next = next_wait(
            config.codex && !paused && io.codex_signed_in(),
            remote_due,
            next_reset(&providers[..agy_from], now),
        );
        Step {
            usage: Usage { providers },
            marks,
            next: Some(next),
        }
    }
}

/// How long to sleep: until Claude or Grok is due (`None`: not asked) or a window resets, and at most a minute while
/// Codex is signed in; otherwise only now and then, for a sign-in to come.
pub fn next_wait(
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
pub fn next_reset(providers: &[Provider], now: i64) -> Option<Duration> {
    providers
        .iter()
        .flat_map(|provider| &provider.windows)
        .filter(|window| window.resets_at_ms > now)
        .map(|window| Duration::from_millis((window.resets_at_ms - now) as u64))
        .min()
}

/// How long until Claude (or Grok) is asked again after `outcome` (`None` when the read itself broke), the
/// `failures`th failure in a row.
pub fn wait_after(outcome: Option<Result<(), &Failure>>, failures: usize) -> Duration {
    match outcome {
        Some(Ok(())) => CLAUDE_EVERY,
        // Only the sign-in file was read: look again soon, for the app renewing it.
        Some(Err(Failure::NeedsRefresh)) => CLAUDE_AT_MOST,
        Some(Err(Failure::Offline)) => OFFLINE_RETRIES
            .get(failures.saturating_sub(1))
            .copied()
            .unwrap_or(CLAUDE_EVERY),
        Some(Err(Failure::SignIn)) => CLAUDE_EVERY,
        // A server that failed once (a 503 in passing) is asked again soon; one that keeps failing, ever later.
        Some(Err(Failure::Busy)) | None => match failures {
            0 | 1 => BUSY_RETRIES[0],
            2 => BUSY_RETRIES[1],
            more => {
                let doubled = 2u32.saturating_pow(u32::try_from(more - 2).unwrap_or(u32::MAX));
                CLAUDE_EVERY.saturating_mul(doubled).min(CLAUDE_BACKOFF)
            }
        },
    }
}

/// How soon after the last ask opening the page asks again, after `last` went wrong (`None`: it did not);
/// `None` while its server is given time after failing.
pub fn page_wait(last: Option<Failure>) -> Option<Duration> {
    match last {
        Some(Failure::Busy) => None,
        // Nothing reached the server: offline, or only the sign-in file was read.
        Some(Failure::Offline | Failure::NeedsRefresh) => Some(OFFLINE_RETRIES[0]),
        Some(Failure::SignIn) | None => Some(CLAUDE_AT_MOST),
    }
}

/// A window whose reset has passed starts over at 0, until the numbers are read again.
pub fn settle(provider: &mut Provider, now: i64) {
    for window in &mut provider.windows {
        if window.resets_at_ms > 0 && window.resets_at_ms <= now {
            window.percent = 0.0;
        }
    }
}

/// The marks newly passed; each is warned about once per window.
pub fn marks_passed(
    providers: &[Provider],
    config: &Config,
    alerted: &mut Alerted,
    now: i64,
) -> Vec<Mark> {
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
                passed.push(Mark {
                    provider: name,
                    window: window.label.clone(),
                    percent: window.percent,
                    resets_at_ms: window.resets_at_ms,
                });
            }
        }
    }
    passed
}

/// A provider with its plan, before any limits are read.
pub fn shell(id: &str, name: &str, plan: String) -> Provider {
    Provider {
        id: id.into(),
        name: name.into(),
        plan,
        ..Provider::default()
    }
}

// Where each app keeps its sign-in. On Windows as elsewhere they keep their folders in the user's own: Claude Code
// in %USERPROFILE%\.claude (or CLAUDE_CONFIG_DIR) with its account in .claude.json beside it, Codex in
// %USERPROFILE%\.codex (CODEX_HOME), Grok in %USERPROFILE%\.grok (GROK_HOME), agy in %USERPROFILE%\.gemini.

/// The folders the apps keep their sign-ins in, from the environment (`env`) and the user's own folder (`home`).
#[derive(Debug, Clone, PartialEq)]
pub struct Homes {
    pub claude: PathBuf,
    /// Claude Code's `.claude.json` (its account: the plan's name).
    pub claude_state: PathBuf,
    pub codex: PathBuf,
    pub grok: PathBuf,
    pub user: PathBuf,
    /// Whether agy's program is on this computer: on Windows it may keep its sign-in with Windows (its Credential
    /// Manager) rather than in a file, so there the program being installed is what says it is here.
    pub agy_installed: bool,
}

impl Homes {
    pub fn new(env: impl Fn(&str) -> Option<String>, home: &Path) -> Self {
        let var = |name: &str| {
            env(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let claude_root = var("CLAUDE_CONFIG_DIR");
        Self {
            claude: claude_root.clone().unwrap_or_else(|| home.join(".claude")),
            claude_state: claude_root
                .unwrap_or_else(|| home.to_path_buf())
                .join(".claude.json"),
            codex: var("CODEX_HOME").unwrap_or_else(|| home.join(".codex")),
            grok: var("GROK_HOME").unwrap_or_else(|| home.join(".grok")),
            user: home.to_path_buf(),
            agy_installed: false,
        }
    }

    pub fn claude_sign_in(&self) -> PathBuf {
        self.claude.join(".credentials.json")
    }

    pub fn codex_auth(&self) -> PathBuf {
        self.codex.join("auth.json")
    }

    pub fn grok_auth(&self) -> PathBuf {
        self.grok.join("auth.json")
    }

    /// Whether the user signed in to agy, as either of its versions keeps it (agy.rs's LOGIN and STANDALONE_LOGIN).
    pub fn agy_signed_in(&self) -> bool {
        AGY_LOGINS
            .iter()
            .any(|login| self.user.join(login).exists())
    }

    /// The plans found among those Isle for Windows offers, as Settings lists them (prefs.js's `usageProviders`):
    /// Claude Code's sign-in, Codex's (or its logs), and agy's (or its program).
    pub fn found(&self) -> Vec<&'static str> {
        let mut found = Vec::new();
        if self.claude_sign_in().exists() {
            found.push("claude");
        }
        if self.codex_auth().exists() || self.codex.join("sessions").is_dir() {
            found.push("codex");
        }
        if self.agy_signed_in() || self.agy_installed {
            found.push("agy");
        }
        found
    }
}

/// This user's folders: their own (%USERPROFILE% on Windows, $HOME elsewhere) and what the environment moves.
pub fn homes_here() -> Homes {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut homes = Homes::new(|name| std::env::var(name).ok(), &home);
    // As last looked for: looking may wait on the disk, and Settings asks as it draws.
    homes.agy_installed =
        crate::ai::installed_here().contains(&isle_assistant::provider::Provider::Agy);
    homes
}

/// The plans signed in on this computer (`Homes::found`), looked for again at most every few seconds: Settings
/// asks each time it draws.
pub fn found_here() -> Vec<&'static str> {
    static FOUND: std::sync::Mutex<Option<(Instant, Vec<&'static str>)>> =
        std::sync::Mutex::new(None);
    let mut kept = FOUND
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, found)) = kept.as_ref()
        && at.elapsed() < Duration::from_secs(5)
    {
        return found.clone();
    }
    let found = homes_here().found();
    *kept = Some((Instant::now(), found.clone()));
    found
}

/// Claude's limits as Claude Code's sign-in (`.credentials.json`) holds it: its token, or why not.
pub fn claude_token(sign_in: &str, now: i64) -> Result<String, Failure> {
    let sign_in: Value = serde_json::from_str(sign_in).map_err(|_| Failure::SignIn)?;
    let oauth = &sign_in["claudeAiOauth"];
    let token = oauth["accessToken"].as_str().ok_or(Failure::SignIn)?;
    if oauth["expiresAt"]
        .as_i64()
        .is_some_and(|expires| expires <= now)
    {
        return Err(Failure::NeedsRefresh);
    }
    Ok(token.to_owned())
}

/// Claude's plan as its sign-in says and Claude Code names it ("Team", "Max"); empty without one (models.rs).
pub fn claude_plan(credentials: &Value, state: &Value) -> String {
    let sign_in = &credentials["claudeAiOauth"];
    let account = &state["oauthAccount"];
    let named = ["plan_display_name", "planDisplayName"]
        .iter()
        .find_map(|key| {
            account[key]
                .as_str()
                .or(account["organization"][key].as_str())
        });
    if let Some(name) = named.filter(|name| !name.is_empty()) {
        return name.to_owned();
    }
    let text = |value: &Value| value.as_str().unwrap_or_default().to_lowercase();
    let mut kind = text(&sign_in["subscriptionType"]);
    if kind.is_empty() {
        kind = text(&account["organizationType"])
            .trim_start_matches("claude_")
            .to_owned();
    }
    // As Claude Code names them ("Claude Team"): no seat or usage tier.
    match kind.as_str() {
        "" => String::new(),
        "pro" => "Pro".into(),
        "max" => "Max".into(),
        "team" => "Team".into(),
        "enterprise" => "Enterprise".into(),
        other => title_case(other),
    }
}

/// The limits Claude reports for this plan, in its order: "5 hours", "Week", "Week · Opus"…
pub fn claude_windows(response: &Value) -> Vec<Window> {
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

/// A sign-in Grok stored: the session token, the user id the billing call names, and when it runs out (0 when it
/// did not say).
#[derive(Debug, Clone, PartialEq)]
pub struct GrokSignIn {
    pub token: String,
    pub user_id: String,
    pub expires_ms: i64,
}

/// Whether `origin` is on x.ai or grok.com: `auth.json` can hold third-party sessions (such as
/// `cursor::session` with `oidc_issuer: "https://cursor.com"`) whose tokens Grok's billing proxy
/// rejects with 401.
fn is_xai_origin(origin: &str) -> bool {
    let Some(rest) = origin.strip_prefix("https://") else {
        return false;
    };
    let host = rest
        .split(['/', ':', '?'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    host == "x.ai" || host.ends_with(".x.ai") || host == "grok.com" || host.ends_with(".grok.com")
}

/// The newest xAI sign-in in Grok's `auth.json` (several accounts: the one that lasts longest; grok.rs).
pub fn grok_sign_in(auth: &Value) -> Option<GrokSignIn> {
    let mut best: Option<GrokSignIn> = None;
    for (key, entry) in auth.as_object()? {
        let origin = entry["oidc_issuer"].as_str().unwrap_or(key);
        if !is_xai_origin(origin) {
            continue;
        }
        let Some(token) = entry["key"].as_str().filter(|token| !token.is_empty()) else {
            continue;
        };
        let Some(user_id) = entry["user_id"].as_str().filter(|id| !id.is_empty()) else {
            continue;
        };
        let expires_ms = entry["expires_at"].as_str().map(rfc3339_ms).unwrap_or(0);
        if best
            .as_ref()
            .is_none_or(|have| expires_ms >= have.expires_ms)
        {
            best = Some(GrokSignIn {
                token: token.to_owned(),
                user_id: user_id.to_owned(),
                expires_ms,
            });
        }
    }
    best
}

/// The plan a settings cache of Grok's names ("Free", "SuperGrok"); its payload is kept as a JSON string.
pub fn grok_plan(settings: &Value) -> String {
    let payload = settings["payload"]
        .as_str()
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .unwrap_or_else(|| settings["payload"].clone());
    payload["settings"]["subscription_tier_display"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// The installed Grok's version, as it last wrote it (`version.json`), for the billing call that asks.
pub fn grok_client_version(version: &Value) -> Option<String> {
    version["version"]
        .as_str()
        .filter(|version| !version.is_empty())
        .map(str::to_owned)
}

/// Where Grok reads the plan's allowance: `proxy` (GROK_CLI_CHAT_PROXY_BASE_URL), else `[endpoints]` in the user's
/// `config` (config.toml), else Grok's own proxy. Only over https: the request carries the sign-in's token.
pub fn grok_billing_url(proxy: Option<&str>, config: Option<&str>) -> String {
    let base = proxy
        .map(str::trim)
        .filter(|url| url.starts_with("https://"))
        .map(str::to_owned)
        .or_else(|| config.and_then(grok_proxy_from_config))
        .unwrap_or_else(|| "https://cli-chat-proxy.grok.com/v1".to_owned());
    format!(
        "{}/billing?format=credits",
        base.trim().trim_end_matches('/')
    )
}

/// `cli_chat_proxy_base_url` in the `[endpoints]` table of Grok's config, https only.
fn grok_proxy_from_config(config: &str) -> Option<String> {
    let mut in_endpoints = false;
    for line in config.lines() {
        let line = line.trim();
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            in_endpoints = name.trim() == "endpoints";
            continue;
        }
        if !in_endpoints {
            continue;
        }
        // Other keys of the table come first too: only this one counts.
        let Some(value) = line
            .strip_prefix("cli_chat_proxy_base_url")
            .and_then(|rest| rest.trim_start().strip_prefix('='))
        else {
            continue;
        };
        let value = toml_string(value);
        if value.starts_with("https://") {
            return Some(value.to_owned());
        }
    }
    None
}

/// A TOML value as text: what is between its quotes, or up to a comment.
fn toml_string(value: &str) -> &str {
    let value = value.trim();
    match value.chars().next() {
        Some(quote @ ('"' | '\'')) => value[1..].split(quote).next().unwrap_or_default(),
        _ => value.split('#').next().unwrap_or_default().trim(),
    }
}

/// The allowance Grok's /usage shows: the included share of this period, and on-demand once it is used.
pub fn grok_live(response: &Value, now: i64, plan: String) -> Provider {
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
        ..shell("grok", "Grok", plan)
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

/// ChatGPT's plan as Codex names it ("prolite" is Pro, "pro" Pro (More); models.rs).
pub fn codex_plan(plan: &str) -> String {
    match plan.to_lowercase().as_str() {
        "free" => "Free".into(),
        "go" => "Go".into(),
        "plus" => "Plus".into(),
        "prolite" | "pro_lite" => "Pro".into(),
        "pro" => "Pro (More)".into(),
        "promax" | "pro_max" => "Pro (Max)".into(),
        "team" => "Team".into(),
        "business" => "Business".into(),
        "enterprise" => "Enterprise".into(),
        "edu" => "Edu".into(),
        other => title_case(other),
    }
}

/// Codex's sign-in (`auth.json`): its token, and the account it names if any.
pub fn codex_token(auth: &Value) -> Option<(String, Option<String>)> {
    let token = auth["tokens"]["access_token"].as_str()?;
    let account = auth["tokens"]["account_id"].as_str().map(str::to_owned);
    Some((token.to_owned(), account))
}

/// The answer of ChatGPT's usage endpoint as a provider read at `now`.
pub fn codex_live(response: &Value, now: i64) -> Provider {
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
        windows,
        updated_ms: now,
        ..shell(
            "codex",
            "ChatGPT",
            codex_plan(response["plan_type"].as_str().unwrap_or_default()),
        )
    }
}

/// ChatGPT's plan and limits: asked as Codex's /status does, as often as Claude's, and in between as Codex last
/// saw them in its logs (read again only when its newest log changed).
#[derive(Default)]
struct CodexReader {
    sessions: Vec<PathBuf>,
    seen: Option<(PathBuf, std::time::SystemTime)>,
    last: Option<Provider>,
    live: Option<Provider>,
    asked: Option<Instant>,
    /// What `read` gave last, shown again while the screen is locked.
    shown: Option<Provider>,
}

impl CodexReader {
    /// The newest of what ChatGPT said and what Codex logged, with the plan as ChatGPT says it now (an upgrade
    /// shows at once); `None` without Codex. `forced`: the page opened; `paused`: the screen is locked.
    fn read(&mut self, io: &mut impl Io, forced: bool, paused: bool) -> Option<Provider> {
        let asked = self.asked;
        let due = |every| asked.is_none_or(|at: Instant| at.elapsed() >= every);
        if (forced && due(CLAUDE_AT_MOST)) || (!paused && due(CLAUDE_EVERY)) {
            self.asked = Some(Instant::now());
            // Failed (offline, signed out), the last answer stands and the logs fill in.
            if let Some(fresh) = io.read_codex_live() {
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

    /// The limits in Codex's newest logs.
    fn read_logs(&mut self) -> Option<Provider> {
        // Each folder's newest, so a long history in one never hides fresh ones in another.
        let mut files = Vec::new();
        for sessions in &self.sessions {
            let mut newest = Vec::new();
            newest_logs(sessions, &mut newest);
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

/// The newest limits in one Codex log, from its last part.
pub fn codex_limits(file: &Path) -> Option<Provider> {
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
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64);
    Some(Provider {
        windows: codex_windows(&limits),
        updated_ms: if at > 0 { at } else { modified },
        note: "As of Codex’s last use".into(),
        ..shell(
            "codex",
            "ChatGPT",
            codex_plan(limits["plan_type"].as_str().unwrap_or_default()),
        )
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

/// Antigravity's limits, as one `agy --print /usage` answers: a card for each pool it lists for the plan (Gemini,
/// Claude and GPT, Argon), each with its 5-hour and weekly windows.
pub fn agy_cards(response: &Value, now: i64) -> Result<Vec<Provider>, AgyError> {
    let groups = response["command"]["data"]["groups"]
        .as_array()
        .ok_or(AgyError::Busy)?;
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
                windows,
                updated_ms: now,
                ..shell(id, name, "Antigravity".into())
            }
        })
        .collect();
    if cards.is_empty() {
        return Err(AgyError::Busy);
    }
    Ok(cards)
}

/// The pool a group of agy's limits belongs to (an index into `agy_cards`' pools), from its name and its buckets'
/// ids ("gemini-5h", "3p-weekly", "gemini-argon-wtu-weekly").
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

/// What Antigravity's card says when its numbers could not be read; signed out, how to sign in (agy signs in when
/// run with no arguments).
pub fn agy_note(why: AgyError) -> &'static str {
    match why {
        AgyError::NeedsUpdate => "Update Antigravity (agy) to 1.1.11 or newer",
        AgyError::SignIn => "Run agy in a terminal to sign in to Antigravity",
        AgyError::Offline => "Offline; open this page again in a few minutes",
        AgyError::Busy => "Antigravity didn’t answer; open this page again in a few minutes",
    }
}

/// How long before opening the page asks Antigravity again, after how the last ask went. Signed out, soon: agy is
/// not run again until the user's own agy has (`agy_may_ask`), so a sign-in shows the next time the page opens.
pub fn agy_wait_after(outcome: Result<(), AgyError>) -> Duration {
    match outcome {
        Ok(()) | Err(AgyError::NeedsUpdate) => AGY_AT_MOST,
        Err(AgyError::SignIn | AgyError::Offline | AgyError::Busy) => AGY_AFTER_FAILURE,
    }
}

/// Where agy keeps its sign-in when it is a file (with AGY_CLI_FORCE_FILE_TOKEN_STORAGE; else Windows' Credential
/// Manager keeps it), under its home: before agy 1.4, and since (agy.rs's LOGIN, STANDALONE_LOGIN).
pub const AGY_LOGINS: [&str; 2] = [
    ".gemini/antigravity-cli/antigravity-oauth-token",
    ".gemini/jetski-standalone-oauth-token",
];

/// What the user's own agy leaves under their home each time it runs (its folder, a new file in `implicit`, its
/// state, its update check), and its sign-in files.
const AGY_TRACES: [&str; 7] = [
    ".gemini/antigravity-cli",
    ".gemini/antigravity-cli/implicit",
    ".gemini/antigravity-cli/conversations",
    ".gemini/antigravity-cli/jetski_state.pbtxt",
    ".gemini/antigravity-cli/last_check.timestamp",
    AGY_LOGINS[0],
    AGY_LOGINS[1],
];

/// When the user's own agy last left a trace under `home` (Unix ms), `None` when it never ran there: Isle runs agy
/// in a home of its own, so only the user's agy changes these.
pub fn agy_last_ran(home: &Path) -> Option<i64> {
    AGY_TRACES
        .iter()
        .filter_map(|trace| std::fs::metadata(home.join(trace)).ok()?.modified().ok())
        .filter_map(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| since.as_millis() as i64)
        .max()
}

/// Whether agy may be asked for its usage. Signed out, agy opens a Google sign-in in the browser and waits for it,
/// so it is never asked when the user's own agy never ran here (`last_ran` none: it cannot have signed in), nor
/// again after it said it is signed out (`refused`: when the user's agy had last run then) until the user's agy ran
/// since, which is how they sign in.
pub fn agy_may_ask(last_ran: Option<i64>, refused: Option<i64>) -> bool {
    last_ran.is_some() && last_ran != refused
}

/// What agy writes on stderr as it starts a sign-in instead of answering (before its sign-in page's address): it is
/// ended there.
const AGY_SIGNING_IN: [&str; 2] = ["authentication required", "not logged into antigravity"];

/// Whether agy, saying `said`, is starting a sign-in.
pub fn agy_signing_in(said: &str) -> bool {
    let said = said.to_lowercase();
    AGY_SIGNING_IN.iter().any(|words| said.contains(words))
}

/// What a program said, kept up to KEPT (agy's answer is a few kilobytes; more is noise), and looked at as it comes
/// with `look` (`agy_signing_in`): only what is new each time, with as much of what came before as the words could
/// begin in.
pub struct Heard {
    pub text: Vec<u8>,
    tail: Vec<u8>,
    look: fn(&str) -> bool,
}

impl Heard {
    pub const KEPT: usize = 64 * 1024;
    /// One byte less than the longest words looked for: what a read may have cut them after.
    const OVERLAP: usize = 26;

    pub fn new(look: fn(&str) -> bool) -> Self {
        Self {
            text: Vec::new(),
            tail: Vec::new(),
            look,
        }
    }

    /// Takes `bytes`, the next it said; whether they (with the end of what came before) hold what `look` seeks.
    pub fn hear(&mut self, bytes: &[u8]) -> bool {
        let room = Self::KEPT.saturating_sub(self.text.len());
        self.text.extend_from_slice(&bytes[..bytes.len().min(room)]);
        self.tail.extend_from_slice(bytes);
        let found = (self.look)(&String::from_utf8_lossy(&self.tail));
        let cut = self.tail.len().saturating_sub(Self::OVERLAP);
        self.tail.drain(..cut);
        found
    }
}

/// Isle's agy home (`isle`) shares the user's sign-in files from their home (`user`), when agy keeps them as files:
/// as the assistant shares them (`ai::share`), so one renewed on either side is the other's too, and signing out in
/// their own agy signs Isle's out.
pub fn share_agy_sign_in(user: &Path, isle: &Path) {
    for login in AGY_LOGINS {
        crate::ai::share::share(&user.join(login), &isle.join(login));
    }
}

/// Antigravity before its first numbers.
pub fn agy_shell() -> Provider {
    Provider {
        empty: "Read from Antigravity when this page opens, at most every 30 minutes".into(),
        ..shell("agy", "Antigravity", String::new())
    }
}

/// What agy says when its sign-in is gone or was refused.
const SIGN_IN_WORDS: &[&str] = &[
    "not logged in",
    "authentication",
    "sign in",
    "login",
    "unauthenticated",
];
/// What agy says when the quota service could not be reached.
const OFFLINE_WORDS: &[&str] = &[
    "network",
    "dial tcp",
    "connection refused",
    "no such host",
    "context deadline exceeded",
    "timed out",
];

/// agy's usage JSON when it says SUCCESS, else why there is none: its sign-in, the network, or anything else.
pub fn agy_answer(stdout: &str, stderr: &str, success: bool) -> Result<Value, AgyError> {
    let json = match serde_json::from_str::<Value>(stdout).ok() {
        Some(json) if success && json["status"] == "SUCCESS" => return Ok(json),
        json => json,
    };
    let error = json.as_ref().and_then(|json| json["error"].as_str());
    let said = [stdout, stderr, error.unwrap_or_default()]
        .join("\n")
        .to_lowercase();
    if SIGN_IN_WORDS.iter().any(|words| said.contains(*words)) {
        return Err(AgyError::SignIn);
    }
    if OFFLINE_WORDS.iter().any(|words| said.contains(*words)) {
        return Err(AgyError::Offline);
    }
    Err(AgyError::Busy)
}

/// Whether `agy --version` ("1.4.12", "agy 1.4.12") is 1.1.11 or newer, where `--print /usage` reads the quota
/// instead of starting a turn.
pub fn agy_supports_usage(version: &str) -> bool {
    let token = version
        .split_whitespace()
        .map(|word| word.trim_start_matches(['v', 'V']))
        .find(|word| word.bytes().next().is_some_and(|b| b.is_ascii_digit()))
        .unwrap_or_default();
    let mut parts = token.split('.');
    let (Some(major), Some(minor), Some(patch)) = (
        parts.next().and_then(|s| s.parse::<u32>().ok()),
        parts.next().and_then(|s| s.parse::<u32>().ok()),
        parts.next().and_then(|s| s.parse::<u32>().ok()),
    ) else {
        return false;
    };
    parts.next().is_none() && (major, minor, patch) >= (1, 1, 11)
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

/// An RFC 3339 time ("2026-10-21T16:10:00+00:00", "2026-11-29T03:51:45.281618Z") in Unix milliseconds; 0 when it
/// does not parse (as isled's, which reads them with jiff).
pub fn rfc3339_ms(text: &str) -> i64 {
    parse_rfc3339(text.trim()).unwrap_or(0)
}

fn parse_rfc3339(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let number = |from: usize, to: usize| -> Option<i64> {
        let part = text.get(from..to)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    if bytes.len() < 16 || bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
        return None;
    }
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    if !matches!(bytes[10], b'T' | b't' | b' ') || bytes.get(13) != Some(&b':') {
        return None;
    }
    let (hour, minute) = (number(11, 13)?, number(14, 16)?);
    let mut at = 16;
    let mut second = 0;
    let mut millis = 0;
    if bytes.get(at) == Some(&b':') {
        second = number(at + 1, at + 3)?;
        at += 3;
        if matches!(bytes.get(at), Some(b'.' | b',')) {
            let digits = bytes[at + 1..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
            if digits == 0 {
                return None;
            }
            let fraction = &text[at + 1..at + 1 + digits];
            let first: String = fraction.chars().chain("000".chars()).take(3).collect();
            millis = first.parse::<i64>().ok()?;
            at += 1 + digits;
        }
    }
    let offset_minutes = match bytes.get(at) {
        Some(b'Z' | b'z') if at + 1 == bytes.len() => 0,
        Some(&sign @ (b'+' | b'-')) => {
            let rest = &text[at + 1..];
            let (h, m) = match rest.len() {
                2 => (number(at + 1, at + 3)?, 0),
                4 => (number(at + 1, at + 3)?, number(at + 3, at + 5)?),
                5 if rest.as_bytes()[2] == b':' => {
                    (number(at + 1, at + 3)?, number(at + 4, at + 6)?)
                }
                _ => return None,
            };
            let minutes = h * 60 + m;
            if sign == b'-' { -minutes } else { minutes }
        }
        _ => return None,
    };
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset_minutes * 60;
    Some(seconds * 1000 + millis)
}

/// Days since 1970-01-01 of a date in the proleptic Gregorian calendar (H. Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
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

// What the Usage page and its alerts show (pages/usage.js, alerts.js, peek.js).

/// The AI plans in Isle's own order (PROVIDER_ORDER in pageOrder.js).
pub const PROVIDER_ORDER: [&str; 4] = ["claude", "codex", "grok", "agy"];

/// "rrggbb" as RGB 0..1 (palette.js's `rgb`).
const fn rgb(hex: u32) -> [f64; 3] {
    [
        (hex >> 16 & 0xff) as f64 / 255.0,
        (hex >> 8 & 0xff) as f64 / 255.0,
        (hex & 0xff) as f64 / 255.0,
    ]
}

/// Each AI's own colour, as its mark has it (palette.js's `AI`: Claude's orange and Antigravity's blue from their
/// logos, OpenAI's green, Grok's white): its plan's bars, and its alerts' ring and badge. Shown as it is on every
/// look, never lifted towards white as Isle's own signal colours are on glass. One Isle doesn't know, blue
/// (FALLBACK, palette.js's BLUE).
pub fn accent(id: &str) -> [f64; 3] {
    match own(id) {
        "claude" => rgb(0xd97757),
        "codex" => rgb(0x10a37f),
        "grok" => rgb(0xedf0f5),
        "agy" => rgb(0x3186ff),
        _ => rgb(0x0a84ff),
    }
}

/// Whether `logo` is drawn in its AI's own colour (Claude's, Antigravity's; alerts.js's COLOURED_MARKS): its badge
/// then stays grey, where the colour reads, while a white mark (OpenAI's, Grok's) stands on a badge of its colour.
pub fn coloured_mark(logo: &str) -> bool {
    matches!(logo, "isle-claude" | "isle-agy")
}

/// Whether `icon` is an AI's mark (`logo`), drawn in its own colours wherever it shows.
pub fn is_mark(icon: &str) -> bool {
    matches!(
        icon,
        "isle-claude" | "isle-openai" | "isle-grok" | "isle-agy"
    )
}

/// The plans Isle for Windows offers: Claude Code's, Codex's and Antigravity's, the AIs it supports. Grok's is
/// still read as isled reads it (below), but nothing here lists it or turns it on for now.
pub const OFFERED: [&str; 3] = ["claude", "codex", "agy"];

/// Whether Isle for Windows offers `id`'s plan (`OFFERED`).
pub fn offered(id: &str) -> bool {
    OFFERED.contains(&own(id))
}

/// A provider's own id for its colour and logo: Antigravity's pools ("agy-argon") are Antigravity's.
pub fn own(id: &str) -> &str {
    id.split('-').next().unwrap_or(id)
}

/// Each provider's logo (LOGOS in usage.js), shown by its name; none for one Isle doesn't know.
pub fn logo(id: &str) -> Option<&'static str> {
    match own(id) {
        "claude" => Some("isle-claude"),
        "codex" => Some("isle-openai"),
        "grok" => Some("isle-grok"),
        "agy" => Some("isle-agy"),
        _ => None,
    }
}

/// `wanted` (the usage-order setting) made whole (pageOrder.js's `pageOrder` with PROVIDER_ORDER): names Isle
/// doesn't know and repeats dropped, each one left out back after the one it follows in Isle's own order, or first.
pub fn provider_order(wanted: &[String]) -> Vec<&'static str> {
    let mut order: Vec<&'static str> = Vec::new();
    for name in wanted {
        if let Some(known) = PROVIDER_ORDER.iter().find(|k| **k == name.as_str())
            && !order.contains(known)
        {
            order.push(known);
        }
    }
    for (index, name) in PROVIDER_ORDER.iter().enumerate() {
        if order.contains(name) {
            continue;
        }
        let before = PROVIDER_ORDER[..index]
            .iter()
            .rev()
            .find(|other| order.contains(other));
        let at = before.map_or(0, |b| order.iter().position(|o| o == b).unwrap_or(0) + 1);
        order.insert(at, name);
    }
    order
}

/// `order` with `name` moved to place `to` (0 first) among `listed` (the plans Settings lists); the plans not
/// listed keep their places, given for when they are back. What to store: none when it is Isle's own order.
pub fn moved(wanted: &[String], listed: &[&str], name: &str, to: usize) -> Vec<String> {
    let order = provider_order(wanted);
    let mut shown: Vec<&str> = order
        .iter()
        .copied()
        .filter(|id| listed.contains(id))
        .collect();
    if let Some(from) = shown.iter().position(|id| *id == name) {
        let id = shown.remove(from);
        shown.insert(to.min(shown.len()), id);
    }
    let mut shown = shown.into_iter();
    let whole: Vec<String> = order
        .iter()
        .map(|id| {
            if listed.contains(id) {
                shown.next().unwrap_or(id)
            } else {
                id
            }
        })
        .map(str::to_owned)
        .collect();
    let named: Vec<&str> = whole.iter().map(String::as_str).collect();
    if named == PROVIDER_ORDER {
        Vec::new()
    } else {
        whole
    }
}

/// The providers in the order Settings gives (one Isle doesn't know goes last); Antigravity's pools go with it in
/// the order isled gives them (usage.js's `_providers`).
pub fn ordered(providers: &[Provider], wanted: &[String]) -> Vec<Provider> {
    let order = provider_order(wanted);
    let place = |id: &str| {
        order
            .iter()
            .position(|o| *o == own(id))
            .map_or(order.len() + 1, |at| at + 1)
    };
    let mut sorted = providers.to_vec();
    sorted.sort_by_key(|provider| place(&provider.id));
    sorted
}

/// With every plan on the page, Antigravity's pools as one plan: a limit for each pool, the one most used of its
/// windows, named short enough for a column ("Gemini 5h", "Claude/GPT wk"); one at a time, each pool keeps its own
/// card with every window (usage.js's `grouped`).
pub fn grouped(providers: &[Provider]) -> Vec<Provider> {
    let pools: Vec<&Provider> = providers
        .iter()
        .filter(|provider| own(&provider.id) == "agy" && !provider.windows.is_empty())
        .collect();
    if pools.len() < 2 {
        return providers.to_vec();
    }
    let windows = pools
        .iter()
        .filter_map(|pool| {
            let most = pool.windows.iter().fold(None::<&Window>, |a, b| match a {
                Some(a) if b.percent <= a.percent => Some(a),
                _ => Some(b),
            })?;
            let window = match most.label.as_str() {
                "5 hours" => "5h",
                "Week" => "wk",
                "Day" => "day",
                other => other,
            };
            Some(Window {
                label: format!("{} {window}", pool.name.replacen(" and ", "/", 1)),
                ..most.clone()
            })
        })
        .collect();
    let first = pools[0].id.clone();
    let merged = Provider {
        name: "Antigravity".into(),
        plan: String::new(),
        windows,
        ..pools[0].clone()
    };
    providers
        .iter()
        .filter(|provider| {
            provider.id == first || !(own(&provider.id) == "agy" && !provider.windows.is_empty())
        })
        .map(|provider| {
            if provider.id == first {
                merged.clone()
            } else {
                provider.clone()
            }
        })
        .collect()
}

/// A limit's colour from the number shown ("80%" is never left white for a 79.6): its plan's colour, warned, or red.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Normal,
    Warn,
    Critical,
}

/// The share shown (0 to 100, whole) and its level, with the marks at `warn` and `critical`.
pub fn level(percent: f64, warn: f64, critical: f64) -> (u32, Level) {
    let shown = percent.clamp(0.0, 100.0).round();
    let level = if shown >= critical {
        Level::Critical
    } else if shown >= warn {
        Level::Warn
    } else {
        Level::Normal
    };
    (shown as u32, level)
}

/// "resets in 1h 20m", "resets in 2d 5h", "resets in 12m"; `short`, the time alone ("1h 20m", "soon").
pub fn resets(ms: i64, short: bool, now: i64) -> String {
    let minutes = ((ms - now) as f64 / 60_000.0).round().max(0.0) as i64;
    let days = minutes / 1440;
    let hours = (minutes % 1440) / 60;
    let left = if minutes < 1 {
        "soon".to_owned()
    } else if days > 0 {
        if hours > 0 {
            format!("{days}d {hours}h")
        } else {
            format!("{days}d")
        }
    } else if hours > 0 {
        if minutes % 60 > 0 {
            format!("{hours}h {}m", minutes % 60)
        } else {
            format!("{hours}h")
        }
    } else {
        format!("{minutes}m")
    };
    if short || minutes < 1 {
        format!("{}{left}", if short { "" } else { "resets " })
    } else {
        format!("resets in {left}")
    }
}

/// Whether a provider's note says how old Codex's numbers are ("As of Codex’s last use") rather than what is wrong.
pub fn from_codex(note: &str) -> bool {
    note.starts_with("As of")
}

/// "Updated 14:32", or "From Codex, 14:32" for numbers as of Codex's last use; `when` is the time, and on another
/// day its name ("Mon 14:32"; usage.js's `updated`).
pub fn updated(when: &str, from_codex: bool) -> String {
    if from_codex {
        format!("From Codex, {when}")
    } else {
        format!("Updated {when}")
    }
}

/// "5 hours" is a "5-hour limit", "Week · Opus" a "Weekly Opus limit" (alerts.js's `limitName`).
pub fn limit_name(window: &str) -> String {
    if window == "5 hours" {
        return "5-hour limit".into();
    }
    let (span, model) = match window.split_once(" · ") {
        Some((span, model)) => (span, Some(model)),
        None => (window, None),
    };
    let kind = if span == "Week" { "Weekly" } else { span };
    match model {
        Some(model) => format!("{kind} {model} limit"),
        None => format!("{kind} limit"),
    }
}

/// An alert's logo by the provider's name (Antigravity first: its "Claude and GPT" pool names other AIs), and its
/// tone's plan; none for a plan Isle doesn't know (alerts.js's `usage`).
pub fn alert_plan(provider: &str) -> Option<&'static str> {
    let name = provider.to_lowercase();
    if name.contains("antigravity") {
        Some("agy")
    } else if name.contains("claude") {
        Some("claude")
    } else if name.contains("grok") {
        Some("grok")
    } else if name.contains("gpt") || name.contains("codex") {
        Some("codex")
    } else {
        None
    }
}

/// A usage alert's line: "5-hour limit · resets 14:32", `when` the reset as the alert says it, if known.
pub fn alert_subtitle(window: &str, when: Option<&str>) -> String {
    match when {
        Some(when) => format!("{} · resets {when}", limit_name(window)),
        None => limit_name(window),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn each_ai_is_shown_in_the_colour_of_its_own_mark() {
        // The first colour its logo paints, as GNOME's palette.js has it too.
        let fill = |svg: &str| {
            let at = svg.find("fill=\"#").expect("a fill") + 7;
            u32::from_str_radix(&svg[at..at + 6], 16).expect("a colour")
        };
        let claude = fill(include_str!(
            "../../../gnome-extension/icons/isle-claude.svg"
        ));
        let agy = fill(include_str!("../../../gnome-extension/icons/isle-agy.svg"));
        assert_eq!((claude, agy), (0xd97757, 0x3186ff));
        assert_eq!(accent("claude"), rgb(claude));
        assert_eq!(accent("agy-argon"), rgb(agy));
        assert_eq!(accent("codex"), rgb(0x10a37f));
        // The same table in GNOME's palette.js.
        let palette = include_str!("../../../gnome-extension/src/palette.js");
        for hex in ["d97757", "10a37f", "edf0f5", "3186ff"] {
            assert!(palette.contains(&format!("rgb('{hex}')")), "{hex}");
        }
        // A mark in its own colour stands on grey; a white one on its AI's colour.
        assert!(coloured_mark("isle-claude") && coloured_mark("isle-agy"));
        assert!(!coloured_mark("isle-openai") && !coloured_mark("isle-gauge"));
        assert!(is_mark("isle-openai") && !is_mark("isle-bell"));
    }

    #[test]
    fn windows_offers_claude_codex_and_antigravity_only() {
        let home = std::env::temp_dir().join(format!("isle-offered-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for (folder, file) in [
            (".claude", ".credentials.json"),
            (".codex", "auth.json"),
            (".grok", "auth.json"),
        ] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
            std::fs::write(home.join(folder).join(file), "{}").unwrap();
        }
        let mut homes = Homes::new(|_| None, &home);
        // Grok signed in is not listed; Antigravity is once its program is here.
        assert_eq!(homes.found(), ["claude", "codex"]);
        homes.agy_installed = true;
        assert_eq!(homes.found(), ["claude", "codex", "agy"]);
        assert!(offered("agy-argon") && !offered("grok"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn reads_antigravitys_pools_as_agy_lists_them() {
        let response = json!({"status": "SUCCESS", "command": {"name": "usage", "data": {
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
        assert_eq!(ids, ["agy", "agy-claude-gpt"]);
        assert_eq!(
            (cards[0].name.as_str(), cards[0].plan.as_str()),
            ("Gemini", "Antigravity")
        );
        let gemini: Vec<(&str, f64)> = cards[0]
            .windows
            .iter()
            .map(|w| (w.label.as_str(), w.percent))
            .collect();
        assert_eq!(gemini, [("5 hours", 0.0), ("Week", 25.0)]);
        assert_eq!(cards[0].windows[1].resets_at_ms, 1_795_924_305_000);
        assert_eq!(
            agy_cards(&json!({"command": {"data": {"groups": []}}}), 0),
            Err(AgyError::Busy)
        );
        // With every plan on the page, the pools are one card: each pool's most used window.
        let together = grouped(&cards);
        assert_eq!(together.len(), 1);
        assert_eq!(together[0].name, "Antigravity");
        let labels: Vec<&str> = together[0]
            .windows
            .iter()
            .map(|w| w.label.as_str())
            .collect();
        assert_eq!(labels, ["Gemini wk", "Claude/GPT 5h"]);
    }

    #[test]
    fn agy_answers_and_versions() {
        assert!(agy_answer(r#"{"status":"SUCCESS"}"#, "", true).is_ok());
        assert_eq!(
            agy_answer("", "Error: not logged in", false),
            Err(AgyError::SignIn)
        );
        assert_eq!(
            agy_answer("", "dial tcp: lookup failed", false),
            Err(AgyError::Offline)
        );
        assert_eq!(agy_answer("garbage", "", true), Err(AgyError::Busy));
        assert!(agy_supports_usage("agy 1.4.12"));
        assert!(agy_supports_usage("v1.1.11"));
        assert!(!agy_supports_usage("1.1.10"));
        assert!(!agy_supports_usage("1.2"));
        assert_eq!(agy_wait_after(Ok(())), AGY_AT_MOST);
        assert_eq!(agy_wait_after(Err(AgyError::Busy)), AGY_AFTER_FAILURE);
        assert_eq!(agy_wait_after(Err(AgyError::SignIn)), AGY_AFTER_FAILURE);
    }

    #[test]
    fn agy_is_never_asked_where_it_would_open_a_sign_in() {
        let home = std::env::temp_dir().join(format!("isle-agy-traces-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        // Never run here: never signed in, never asked.
        assert_eq!(agy_last_ran(&home), None);
        assert!(!agy_may_ask(None, None));
        // The user's agy ran: asked once; signed out, not again until it runs again.
        std::fs::create_dir_all(home.join(".gemini/antigravity-cli/implicit")).unwrap();
        let ran = agy_last_ran(&home);
        assert!(ran.is_some() && agy_may_ask(ran, None));
        assert!(!agy_may_ask(ran, ran));
        assert!(agy_may_ask(ran.map(|at| at + 1), ran));
        // What 1.5.20 says signed out, on stderr; a signed-in agy's own words about its keyring are not that.
        assert!(agy_signing_in(
            "Authentication required. Please visit the URL to log in:\n  https://accounts.google.com/…"
        ));
        assert!(!agy_signing_in(
            "Using keyring for authentication; network metrics disabled"
        ));
        // Heard as it comes: words cut between two reads are still found, and only so much is kept.
        let longest = AGY_SIGNING_IN.iter().map(|words| words.len()).max();
        assert_eq!(longest, Some(Heard::OVERLAP + 1));
        let mut heard = Heard::new(agy_signing_in);
        assert!(!heard.hear(&[b'x'; 70 * 1024]));
        assert!(!heard.hear(b"Authentication req"));
        assert!(heard.hear(b"uired. Please visit"));
        assert_eq!(heard.text.len(), Heard::KEPT);
        let mut heard = Heard::new(agy_signing_in);
        assert!(!heard.hear(b"You are not logged into Anti"));
        assert!(heard.hear(b"gravity."));
        assert!(!Heard::new(agy_signing_in).hear(b"{\"status\":\"SUCCESS\"}"));
        assert_eq!(
            agy_note(AgyError::SignIn),
            "Run agy in a terminal to sign in to Antigravity"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn isles_agy_home_follows_the_users_sign_in_files() {
        let root = std::env::temp_dir().join(format!("isle-agy-share-{}", std::process::id()));
        let (user, isle) = (root.join("user"), root.join("isle"));
        let _ = std::fs::remove_dir_all(&root);
        let login = |home: &Path| home.join(AGY_LOGINS[1]);
        // Kept by Windows' Credential Manager: nothing to copy.
        share_agy_sign_in(&user, &isle);
        assert!(!login(&isle).exists());
        std::fs::create_dir_all(login(&user).parent().unwrap()).unwrap();
        std::fs::write(login(&user), "token").unwrap();
        share_agy_sign_in(&user, &isle);
        assert_eq!(std::fs::read_to_string(login(&isle)).unwrap(), "token");
        // Renewed in Isle's home, it is not overwritten with the user's older one (theirs gets it too).
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(login(&isle), "renewed").unwrap();
        share_agy_sign_in(&user, &isle);
        assert_eq!(std::fs::read_to_string(login(&isle)).unwrap(), "renewed");
        // Signed out in their own agy: signed out in Isle's too.
        std::fs::remove_file(login(&user)).unwrap();
        share_agy_sign_in(&user, &isle);
        assert!(!login(&isle).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reads_chatgpts_plan_and_limits_as_status_does() {
        let free = json!({"plan_type": "free", "rate_limit": {
            "primary_window": {"used_percent": 82, "limit_window_seconds": 2_592_000, "reset_at": 1_795_444_424},
            "secondary_window": null}});
        let codex = codex_live(&free, 1_000);
        assert_eq!((codex.id.as_str(), codex.plan.as_str()), ("codex", "Free"));
        assert_eq!(
            codex.windows,
            [Window {
                label: "30 days".into(),
                percent: 82.0,
                resets_at_ms: 1_795_444_424_000
            }]
        );
        let pro = json!({"plan_type": "prolite", "rate_limit": {
            "primary_window": {"used_percent": 5, "limit_window_seconds": 18_000, "reset_at": 10},
            "secondary_window": {"used_percent": 23, "limit_window_seconds": 604_800, "reset_at": 20}}});
        let codex = codex_live(&pro, 0);
        assert_eq!(codex.plan, "Pro");
        let labels: Vec<&str> = codex.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["5 hours", "Week"]);
        assert_eq!(
            codex_token(&json!({"tokens": {"access_token": "t", "account_id": "a"}})),
            Some(("t".into(), Some("a".into())))
        );
    }

    #[test]
    fn reads_groks_allowance_and_sign_in() {
        let response = json!({"config": {
            "creditUsagePercent": 51.0,
            "currentPeriod": {"type": "USAGE_PERIOD_TYPE_WEEKLY", "end": "2026-10-27T09:17:29.281618+00:00"},
            "onDemandCap": {"val": 10}, "onDemandUsed": {"val": 0}}});
        let grok = grok_live(&response, 1_000, "SuperGrok".into());
        assert_eq!(
            (grok.id.as_str(), grok.plan.as_str()),
            ("grok", "SuperGrok")
        );
        assert_eq!(grok.windows.len(), 1);
        assert_eq!(grok.windows[0].label, "Week");
        assert_eq!(
            grok.windows[0].resets_at_ms,
            rfc3339_ms("2026-10-27T09:17:29.281Z")
        );
        let over = json!({"config": {"creditUsagePercent": 100.0,
            "currentPeriod": {"type": "USAGE_PERIOD_TYPE_MONTHLY", "end": "2026-11-01T00:00:00Z"},
            "onDemandCap": {"val": 500}, "onDemandUsed": {"val": 125}}});
        let labels: Vec<String> = grok_live(&over, 0, String::new())
            .windows
            .into_iter()
            .map(|w| w.label)
            .collect();
        assert_eq!(labels, ["Month", "On demand"]);
        let free = grok_live(&json!({"config": {}}), 0, String::new());
        assert!(free.windows.is_empty() && !free.empty.is_empty());
        let auth = json!({
            "https://auth.x.ai::a": {"key": "old", "user_id": "a", "expires_at": "2026-01-01T00:00:00Z"},
            "https://auth.x.ai::b": {"key": "new", "user_id": "b", "expires_at": "2027-01-01T00:00:00Z"},
            "https://auth.x.ai::c": {"key": "", "user_id": "c"},
            "cursor::session": {"key": "cursor-tok", "user_id": "grok|user_1",
                "oidc_issuer": "https://cursor.com", "expires_at": "2028-01-01T00:00:00Z"}});
        let sign_in = grok_sign_in(&auth).unwrap();
        assert_eq!(
            (sign_in.token.as_str(), sign_in.user_id.as_str()),
            ("new", "b")
        );
        assert!(
            grok_sign_in(&json!({
                "cursor::session": {"key": "cursor-tok", "user_id": "grok|user_1",
                    "oidc_issuer": "https://cursor.com", "expires_at": "2028-01-01T00:00:00Z"}
            }))
            .is_none()
        );
        assert_eq!(
            grok_plan(
                &json!({"payload": "{\"settings\":{\"subscription_tier_display\":\"SuperGrok\"}}"})
            ),
            "SuperGrok"
        );
        assert_eq!(
            grok_billing_url(None, None),
            "https://cli-chat-proxy.grok.com/v1/billing?format=credits"
        );
        assert_eq!(
            grok_billing_url(
                Some("http://plain.example"),
                Some(
                    "[endpoints]\ncli_chat_proxy_base_url = \"https://proxy.example/v1/\" # mine\n"
                )
            ),
            "https://proxy.example/v1/billing?format=credits"
        );
        assert_eq!(
            grok_client_version(&json!({"version": "0.1.2"})).as_deref(),
            Some("0.1.2")
        );
    }

    #[test]
    fn reads_claudes_limits_plan_and_sign_in() {
        let team = json!({"limits": [
            {"kind": "session", "group": "session", "percent": 21, "resets_at": "2026-10-21T16:10:00+00:00"},
            {"kind": "weekly_scoped", "group": "weekly", "percent": 0, "resets_at": "2026-10-24T21:00:00+00:00",
             "scope": {"model": {"display_name": "Opus"}}}]});
        let windows = claude_windows(&team);
        assert_eq!(
            (windows[0].label.as_str(), windows[0].percent),
            ("5 hours", 21.0)
        );
        assert_eq!(windows[1].label, "Week · Opus");
        let older = json!({"five_hour": {"utilization": 4.0}, "seven_day": {"utilization": 31.5},
            "seven_day_opus": null});
        let labels: Vec<String> = claude_windows(&older)
            .into_iter()
            .map(|w| w.label)
            .collect();
        assert_eq!(labels, ["5 hours", "Week"]);
        let sign_in = r#"{"claudeAiOauth": {"accessToken": "t", "expiresAt": 2000, "subscriptionType": "max"}}"#;
        assert_eq!(claude_token(sign_in, 1_000), Ok("t".into()));
        assert_eq!(claude_token(sign_in, 3_000), Err(Failure::NeedsRefresh));
        assert_eq!(claude_token("{}", 0), Err(Failure::SignIn));
        let credentials: Value = serde_json::from_str(sign_in).unwrap();
        assert_eq!(claude_plan(&credentials, &Value::Null), "Max");
        assert_eq!(
            claude_plan(
                &Value::Null,
                &json!({"oauthAccount": {"organizationType": "claude_team"}})
            ),
            "Team"
        );
    }

    #[test]
    fn reads_times_as_jiff_does() {
        assert_eq!(rfc3339_ms("2026-11-29T03:51:45Z"), 1_795_924_305_000);
        assert_eq!(rfc3339_ms("2026-11-29T04:51:45+01:00"), 1_795_924_305_000);
        assert_eq!(rfc3339_ms("2026-11-28T22:51:45.5-05:00"), 1_795_924_305_500);
        assert_eq!(rfc3339_ms("1970-01-01T00:00:00Z"), 0);
        assert_eq!(rfc3339_ms("2000-02-29T12:00:00Z"), 951_825_600_000);
        assert_eq!(rfc3339_ms(""), 0);
        assert_eq!(rfc3339_ms("2026-11-29T03:51:45"), 0);
        assert_eq!(rfc3339_ms("2026-13-29T03:51:45Z"), 0);
    }

    #[test]
    fn sleeps_until_something_is_due() {
        let minutes = |m: u64| Duration::from_secs(m * 60);
        assert_eq!(next_wait(true, Some(minutes(10)), None), LOCAL_EVERY);
        assert_eq!(next_wait(false, Some(minutes(10)), None), minutes(10));
        assert_eq!(next_wait(false, Some(minutes(60)), None), minutes(30));
        assert_eq!(
            next_wait(false, Some(minutes(10)), Some(minutes(3))),
            minutes(3)
        );
        assert_eq!(next_wait(false, None, None), NOTHING_SIGNED_IN_EVERY);
        assert_eq!(next_wait(true, Some(Duration::ZERO), None), MIN_WAIT);
    }

    #[test]
    fn offline_is_tried_again_soon_and_a_failing_server_ever_later() {
        let offline = Some(Err(&Failure::Offline));
        let waits: Vec<u64> = (1..=6).map(|n| wait_after(offline, n).as_secs()).collect();
        assert_eq!(waits, [30, 60, 120, 300, 600, 600]);
        let busy = Some(Err(&Failure::Busy));
        let waits: Vec<u64> = (1..=5).map(|n| wait_after(busy, n).as_secs()).collect();
        assert_eq!(waits, [60, 300, 1200, 2400, 3600]);
        assert_eq!(wait_after(busy, 9), CLAUDE_BACKOFF);
        assert_eq!(page_wait(None), Some(CLAUDE_AT_MOST));
        assert_eq!(page_wait(Some(Failure::Offline)), Some(OFFLINE_RETRIES[0]));
        assert_eq!(page_wait(Some(Failure::Busy)), None);
        assert_eq!(Failure::of_status(Some(403)), Failure::SignIn);
        assert_eq!(Failure::of_status(Some(503)), Failure::Busy);
        assert_eq!(Failure::of_status(None), Failure::Offline);
    }

    fn claude_at(percent: f64, resets_at_ms: i64) -> Vec<Provider> {
        vec![Provider {
            windows: vec![Window {
                label: "5 hours".into(),
                percent,
                resets_at_ms,
            }],
            ..shell("claude", "Claude", String::new())
        }]
    }

    #[test]
    fn warns_once_per_mark_and_window() {
        let config = Config {
            enabled: true,
            ..Config::default()
        };
        let mut alerted = Alerted::new();
        let at = |p| claude_at(p, 2_000);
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
        assert!(marks_passed(&[], &config, &mut alerted, 3_000).is_empty() && alerted.is_empty());
        // A reset read a moment off is the same window.
        let reset = 1_793_084_579_000;
        assert_eq!(
            marks_passed(&claude_at(82.0, reset + 123), &config, &mut alerted, 0).len(),
            1
        );
        assert!(marks_passed(&claude_at(83.0, reset - 80), &config, &mut alerted, 0).is_empty());
        // Antigravity's pools say whose they are.
        let pool = vec![Provider {
            windows: vec![Window {
                label: "Week".into(),
                percent: 90.0,
                resets_at_ms: 0,
            }],
            ..shell("agy-argon", "Argon", String::new())
        }];
        assert_eq!(
            marks_passed(&pool, &config, &mut alerted, 0)[0].provider,
            "Antigravity Argon"
        );
    }

    #[test]
    fn a_window_past_its_reset_starts_over() {
        let mut provider = claude_at(70.0, 1_000).remove(0);
        settle(&mut provider, 2_000);
        assert_eq!(provider.windows[0].percent, 0.0);
    }

    #[test]
    fn reads_the_newest_limits_from_the_end_of_a_codex_log() {
        let dir = std::env::temp_dir().join(format!("isle-windows-codex-{}", std::process::id()));
        let day = dir.join("2026/10/21");
        std::fs::create_dir_all(&day).unwrap();
        let line = |percent: f64| {
            json!({"timestamp": "2026-10-21T08:00:00Z", "payload": {"rate_limits": {"plan_type": "plus",
                "primary": {"used_percent": percent, "window_minutes": 300, "resets_at": 1793084579}}}})
            .to_string()
        };
        let filler = "x".repeat(300 * 1024);
        let file = day.join("rollout.jsonl");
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
        assert_eq!(codex.updated_ms, rfc3339_ms("2026-10-21T08:00:00Z"));
        let mut reader = CodexReader {
            sessions: vec![dir.clone()],
            ..CodexReader::default()
        };
        assert_eq!(reader.read_logs().unwrap().windows[0].percent, 42.0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn homes_follow_the_environment() {
        let home = Path::new("/users/someone");
        let none = Homes::new(|_| None, home);
        assert_eq!(
            none.claude_sign_in(),
            home.join(".claude/.credentials.json")
        );
        assert_eq!(none.claude_state, home.join(".claude.json"));
        assert_eq!(none.codex_auth(), home.join(".codex/auth.json"));
        assert_eq!(none.grok_auth(), home.join(".grok/auth.json"));
        let set = Homes::new(
            |name| match name {
                "CLAUDE_CONFIG_DIR" => Some("/elsewhere/claude".into()),
                "CODEX_HOME" => Some(String::new()),
                _ => None,
            },
            home,
        );
        assert_eq!(set.claude, Path::new("/elsewhere/claude"));
        assert_eq!(
            set.claude_state,
            Path::new("/elsewhere/claude/.claude.json")
        );
        assert_eq!(set.codex, home.join(".codex"));
    }

    #[test]
    fn the_page_words_are_gnome_s() {
        let now = 1_000_000_000;
        let min = 60_000;
        assert_eq!(resets(now + 80 * min, false, now), "resets in 1h 20m");
        assert_eq!(
            resets(now + (2 * 1440 + 300) * min, false, now),
            "resets in 2d 5h"
        );
        assert_eq!(resets(now + 12 * min, false, now), "resets in 12m");
        assert_eq!(resets(now + 60 * min, false, now), "resets in 1h");
        assert_eq!(resets(now + 1440 * min, false, now), "resets in 1d");
        assert_eq!(resets(now + 80 * min, true, now), "1h 20m");
        assert_eq!(resets(now - min, false, now), "resets soon");
        assert_eq!(resets(now, true, now), "soon");
        assert_eq!(level(79.6, 80.0, 95.0), (80, Level::Warn));
        assert_eq!(level(94.4, 80.0, 95.0), (94, Level::Warn));
        assert_eq!(level(120.0, 80.0, 95.0), (100, Level::Critical));
        assert_eq!(level(-3.0, 80.0, 95.0), (0, Level::Normal));
        assert_eq!(limit_name("5 hours"), "5-hour limit");
        assert_eq!(limit_name("Week · Opus"), "Weekly Opus limit");
        assert_eq!(limit_name("Month"), "Month limit");
        assert_eq!(
            alert_subtitle("Week", Some("Mon 9:00")),
            "Weekly limit · resets Mon 9:00"
        );
        assert_eq!(alert_plan("Antigravity Claude and GPT"), Some("agy"));
        assert_eq!(alert_plan("ChatGPT"), Some("codex"));
        assert_eq!(alert_plan("Someone"), None);
        assert_eq!(updated("14:32", false), "Updated 14:32");
        assert_eq!(updated("Mon 14:32", true), "From Codex, Mon 14:32");
        assert!(from_codex("As of Codex’s last use"));
    }

    #[test]
    fn plans_go_in_the_order_settings_give() {
        assert_eq!(provider_order(&[]), PROVIDER_ORDER);
        // As pageOrder.js: one left out goes after the one it follows in Isle's own order, or first.
        let wanted: Vec<String> = ["codex", "nobody", "claude", "codex"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(provider_order(&wanted), ["codex", "grok", "agy", "claude"]);
        assert_eq!(provider_order(&["grok".to_owned()]), PROVIDER_ORDER);
        let providers: Vec<Provider> = ["agy", "codex", "agy-argon", "claude", "other"]
            .iter()
            .map(|id| shell(id, id, String::new()))
            .collect();
        let wanted: Vec<String> = ["agy", "claude", "codex", "grok"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let ids: Vec<String> = ordered(&providers, &wanted)
            .into_iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(ids, ["agy", "agy-argon", "claude", "codex", "other"]);
        // Moved among those listed; Isle's own order is stored as none.
        let listed = ["claude", "codex"];
        assert_eq!(
            moved(&[], &listed, "codex", 0),
            ["codex", "claude", "grok", "agy"]
        );
        assert!(moved(&["codex".to_owned()], &listed, "claude", 0).is_empty());
        // A plan not listed now (signed out) keeps the place it was given.
        let wanted = ["agy", "claude", "codex"].map(String::from);
        assert_eq!(
            moved(&wanted, &listed, "codex", 0),
            ["agy", "codex", "claude", "grok"]
        );
    }

    /// A system with Claude signed in, answering as told.
    struct Fake {
        claude: Result<Provider, Failure>,
        asked: usize,
        published: usize,
        saved: usize,
    }

    impl Io for Fake {
        fn now_ms(&self) -> i64 {
            1_000
        }
        fn claude_signed_in(&self) -> bool {
            true
        }
        fn claude_plan(&self) -> String {
            "Max".into()
        }
        fn grok_plan(&self) -> String {
            String::new()
        }
        fn read_claude(&mut self) -> Result<Provider, Failure> {
            self.asked += 1;
            self.claude.clone()
        }
        fn grok_signed_in(&self) -> bool {
            false
        }
        fn read_grok(&mut self) -> Result<Provider, Failure> {
            Err(Failure::SignIn)
        }
        fn codex_signed_in(&self) -> bool {
            false
        }
        fn read_codex_live(&mut self) -> Option<Provider> {
            None
        }
        fn agy_ready(&self) -> bool {
            false
        }
        fn agy_usage(&mut self) -> Result<Value, AgyError> {
            Err(AgyError::Busy)
        }
        fn publish(&mut self, _usage: &Usage) {
            self.published += 1;
        }
        fn save_alerted(&mut self, _alerted: &Alerted) {
            self.saved += 1;
        }
        fn save_agy(&mut self, _cards: &[Provider]) {}
        fn load_agy(&mut self) -> Vec<Provider> {
            Vec::new()
        }
    }

    #[test]
    fn reads_as_isled_does() {
        let mut io = Fake {
            claude: Ok(claude_at(90.0, 5_000).remove(0)),
            asked: 0,
            published: 0,
            saved: 0,
        };
        let mut reader = Reader::new(Alerted::new(), Vec::new());
        let on = Config {
            enabled: true,
            ..Config::default()
        };
        // Off: nothing asked, nothing shown, no timer.
        let off = reader.step(&mut io, &Config::default(), true, true, false);
        assert!(off.usage.providers.is_empty() && off.next.is_none() && io.asked == 0);
        // On: Claude asked once, its warning once; the next look when its window resets.
        let first = reader.step(&mut io, &on, true, true, false);
        assert_eq!((io.asked, first.marks.len(), io.saved), (1, 1, 1));
        assert_eq!(first.next, Some(Duration::from_secs(4)));
        // Opened again at once: not asked again within two minutes.
        let again = reader.step(&mut io, &on, true, true, false);
        assert_eq!((io.asked, again.marks.len()), (1, 0));
        assert_eq!(again.usage, first.usage);
        // A failure keeps the last numbers, saying why they are old.
        io.claude = Err(Failure::Offline);
        reader.asked_claude = None;
        let failed = reader.step(&mut io, &on, false, false, false);
        assert_eq!(failed.usage.providers[0].windows[0].percent, 90.0);
        assert_eq!(
            failed.usage.providers[0].note,
            "Offline; showing the last numbers"
        );
        // Locked: nothing asked.
        reader.asked_claude = None;
        reader.step(&mut io, &on, false, false, true);
        assert_eq!(io.asked, 2);
    }

    #[test]
    fn antigravity_on_but_not_installed_keeps_its_card_and_says_why() {
        let mut io = Fake {
            claude: Ok(claude_at(10.0, 5_000).remove(0)),
            asked: 0,
            published: 0,
            saved: 0,
        };
        let mut reader = Reader::new(Alerted::new(), Vec::new());
        let config = Config {
            enabled: true,
            agy: true,
            ..Config::default()
        };
        let step = reader.step(&mut io, &config, true, true, false);
        let card = step
            .usage
            .providers
            .iter()
            .find(|card| card.id == "agy")
            .expect("Antigravity's card stays while it is on");
        assert!(card.windows.is_empty());
        assert_eq!(card.empty, "Install Antigravity (agy) to read its limits");
        // Off in Settings: no card.
        let off = reader.step(
            &mut io,
            &Config {
                agy: false,
                ..config.clone()
            },
            true,
            true,
            false,
        );
        assert!(off.usage.providers.iter().all(|card| card.id != "agy"));
    }
}
