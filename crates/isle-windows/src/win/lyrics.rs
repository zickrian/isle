// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The playing song's lyrics on Windows: looked up as isled looks them up (`crate::lyrics`: LRCLIB, and NetEase
//! when Settings allow), on a thread of its own so the island never waits on the network, kept on disk in
//! %LOCALAPPDATA%\Isle (the newest 500 songs), and handed to the island with a message when they change. A lookup
//! that failed (offline, LRCLIB busy) is tried again after a growing wait for as long as the song plays, as isled's
//! media watcher does (crates/isle-daemon/src/media/mpris.rs), and at once when Windows says the network is back.
//! It also finds the playing app's name, for a song with neither artist nor album (media.js's `identity`).

use crate::layout::State;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Networking::Connectivity::{
    NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler,
};
use windows::Web::Http::HttpClient;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SetTimer, WM_APP};
use windows::core::HSTRING;

use super::pages::music::Ask;
use super::{App, http};
use crate::lyrics::{self, Answer, Lyrics, Status, TrackQuery, Web};
use crate::media::Playing;

/// What its thread sends the island's window when the lyrics changed.
pub const MESSAGE: u32 = WM_APP + 20;
/// A song's changes come in a few messages (its title, then its length): looked up once they settle.
const SETTLE: Duration = Duration::from_millis(400);
/// The lyrics pinned open wait this long with no song (between one and the next) before they close and unpin
/// (PINNED_GAP_MS in controller.js); let go otherwise, the island closes as the pointer leaving would close it.
const PINNED_GAP_MS: u32 = 5000;
const LEAVE_MS: u32 = 300;
/// The network back after a lookup couldn't reach the server: tried again once it has settled this long.
const NETWORK_SETTLE: Duration = Duration::from_secs(2);
/// The cache is pruned to the newest songs as the thread starts, and again after this many lookups.
const PRUNE_EVERY: u32 = 100;
/// The apps' names kept (one per player heard from since Isle started, seldom more than a few).
const PLAYERS: usize = 16;

enum Work {
    /// The song now, or none.
    Track(Option<TrackQuery>),
    /// Settings: lyrics looked up online at all, and on NetEase too.
    Settings { online: bool, netease: bool },
    /// Windows says the network changed (heard only while a lookup waits to be tried again).
    Network,
}

pub struct Service {
    work: Sender<Work>,
    now: Arc<Mutex<Option<Arc<Lyrics>>>>,
    /// The song last told of, so the same one is not told again.
    told: Option<TrackQuery>,
    /// The players' apps' ids and names, as found; and the apps asked about.
    players: Arc<Mutex<Vec<(String, String)>>>,
    asked: Vec<String>,
    window: Window,
}

/// The island's window, as a number the thread can carry.
#[derive(Clone, Copy)]
struct Window(usize);

impl Service {
    pub fn start(hwnd: HWND) -> Self {
        let (work, inbox) = channel();
        let now = Arc::new(Mutex::new(None));
        let shared = now.clone();
        let window = Window(hwnd.0 as usize);
        let again = work.clone();
        let _ = std::thread::Builder::new()
            .name("isle-lyrics".into())
            .spawn(move || run(window, inbox, again, shared));
        Self {
            work,
            now,
            told: None,
            players: Arc::default(),
            asked: Vec::new(),
            window,
        }
    }

    /// What plays changed: its lyrics are looked up if it is another song; its app's name if it is another app.
    fn track(&mut self, playing: Option<&Playing>) {
        if let Some(app) = playing
            .map(|p| p.song.app.as_str())
            .filter(|app| !app.is_empty() && !self.asked.iter().any(|asked| asked == app))
        {
            if self.asked.len() >= PLAYERS {
                self.asked.remove(0);
            }
            self.asked.push(app.to_owned());
            let (app, found, window) = (app.to_owned(), self.players.clone(), self.window);
            // The shell may ask another process: never on the island's thread, which would answer other messages
            // meanwhile with none of its own state.
            let _ = std::thread::Builder::new()
                .name("isle-player-name".into())
                .stack_size(256 * 1024)
                .spawn(move || {
                    if let Some(name) = app_name(&app)
                        && let Ok(mut found) = found.lock()
                    {
                        if found.len() >= PLAYERS {
                            found.remove(0);
                        }
                        found.push((app, name));
                        tell(window);
                    }
                });
        }
        let query = playing
            .filter(|p| !p.song.title.is_empty())
            .map(|p| TrackQuery {
                title: p.song.title.clone(),
                artist: p.song.artist.clone(),
                album: p.song.album.clone(),
                length_s: p.length_ms / 1000.0,
            });
        if query.as_ref().map(TrackQuery::key) == self.told.as_ref().map(TrackQuery::key) {
            return;
        }
        self.told.clone_from(&query);
        let _ = self.work.send(Work::Track(query));
    }

    fn settings(&self, online: bool, netease: bool) {
        let _ = self.work.send(Work::Settings { online, netease });
    }

    /// The song's lyrics as last looked up.
    fn now(&self) -> Option<Arc<Lyrics>> {
        self.now.lock().ok().and_then(|now| now.clone())
    }

    /// The players' apps' ids and names, as found.
    fn players(&self) -> Vec<(String, String)> {
        self.players
            .lock()
            .map(|players| players.clone())
            .unwrap_or_default()
    }
}

/// Tells the island's window the lyrics (or the player's name) changed.
fn tell(window: Window) {
    unsafe {
        let _ = PostMessageW(
            Some(HWND(window.0 as *mut _)),
            MESSAGE,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

/// An app's name, by its id as Windows' media controls give it: as the Start menu lists it, else its program's
/// file ("Spotify.exe": Spotify).
fn app_name(id: &str) -> Option<String> {
    let listed = unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let name = SHCreateItemFromParsingName::<_, _, IShellItem>(
            &HSTRING::from(format!("shell:AppsFolder\\{id}")),
            None,
        )
        .and_then(|item| item.GetDisplayName(SIGDN_NORMALDISPLAY))
        .ok()
        .and_then(|name| {
            let text = name.to_string().ok();
            CoTaskMemFree(Some(name.0 as *const _));
            text
        });
        if com {
            CoUninitialize();
        }
        name
    };
    listed
        .or_else(|| {
            let file = id.rsplit(['\\', '/']).next().unwrap_or(id);
            let stem = file.len().checked_sub(4).filter(|&at| {
                file.is_char_boundary(at) && file[at..].eq_ignore_ascii_case(".exe")
            })?;
            Some(file[..stem].to_owned())
        })
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}

/// Whether Windows has a connection to the internet.
fn connected() -> bool {
    NetworkInformation::GetInternetConnectionProfile()
        .and_then(|profile| profile.GetNetworkConnectivityLevel())
        .is_ok_and(|level| level == NetworkConnectivityLevel::InternetAccess)
}

/// The network, for `crate::lyrics`: WinRT's HttpClient, asked with Isle's own name.
struct WinWeb(Option<HttpClient>);

impl Web for WinWeb {
    fn get(&mut self, url: &str) -> Result<Answer, String> {
        let client = self.0.as_ref().ok_or("no client")?;
        let reply = http::get(
            client,
            url,
            &[("User-Agent", lyrics::USER_AGENT)],
            lyrics::TIMEOUT,
        )
        .map_err(|()| "could not reach the server".to_owned())?;
        Ok(Answer {
            status: reply.status,
            body: reply.body,
            retry_after: reply.retry_after,
        })
    }

    fn sleep(&mut self, wait: Duration) {
        std::thread::sleep(wait);
    }
}

/// Windows' word of the network changing, heard while a lookup that couldn't reach the server waits.
struct Network {
    again: Sender<Work>,
    token: Option<i64>,
}

impl Network {
    fn hear(&mut self) {
        if self.token.is_some() {
            return;
        }
        let again = self.again.clone();
        let handler = NetworkStatusChangedEventHandler::new(move |_| {
            let _ = again.send(Work::Network);
            Ok(())
        });
        self.token = NetworkInformation::NetworkStatusChanged(&handler).ok();
    }

    fn stop(&mut self) {
        if let Some(token) = self.token.take() {
            let _ = NetworkInformation::RemoveNetworkStatusChanged(token);
        }
    }
}

/// The lookups, one song at a time: a song's lyrics shown as looking until found, a failure tried again later.
fn run(
    window: Window,
    inbox: Receiver<Work>,
    again: Sender<Work>,
    now: Arc<Mutex<Option<Arc<Lyrics>>>>,
) {
    unsafe {
        if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
            return;
        }
    }
    let cache = super::paths::local();
    // One file per song: only the newest few hundred are kept.
    let prune = || lyrics::prune_newest(&cache.join("lyrics"), lyrics::CACHED_SONGS);
    prune();
    let mut lookups = 0u32;
    let mut web = WinWeb(http::client());
    let mut network = Network { again, token: None };
    let publish = |lyrics: Lyrics| {
        let lyrics = Some(Arc::new(lyrics));
        let changed = match now.lock() {
            Ok(mut slot) => {
                let changed = *slot != lyrics;
                *slot = lyrics;
                changed
            }
            Err(_) => false,
        };
        if changed {
            tell(window);
        }
    };
    let mut query: Option<TrackQuery> = None;
    // Until Settings say, nothing is looked up (shown as looking).
    let mut online: Option<bool> = None;
    let mut netease = false;
    let mut failures = 0u32;
    // A lookup to do once the song settles, or a failed one to try again.
    let mut due: Option<Instant> = None;
    loop {
        let wait = due.map(|at| at.saturating_duration_since(Instant::now()));
        let work = match wait {
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(wait) => inbox.recv_timeout(wait),
        };
        match work {
            Ok(Work::Track(next)) => {
                query = next;
                failures = 0;
                due = None;
                network.stop();
                match (&query, online) {
                    (None, _) => publish(Lyrics::default()),
                    (Some(q), Some(false)) => publish(q.status(Status::Off)),
                    (Some(q), None) => publish(q.status(Status::Loading)),
                    (Some(q), Some(true)) => {
                        publish(q.status(Status::Loading));
                        due = Some(Instant::now() + SETTLE);
                    }
                }
            }
            Ok(Work::Settings {
                online: now_online,
                netease: now_netease,
            }) => {
                if Some(now_online) == online && now_netease == netease {
                    continue;
                }
                online = Some(now_online);
                netease = now_netease;
                // The song looked up again, with the new say.
                failures = 0;
                due = None;
                network.stop();
                if let Some(q) = &query {
                    if now_online {
                        publish(q.status(Status::Loading));
                        due = Some(Instant::now());
                    } else {
                        publish(q.status(Status::Off));
                    }
                }
            }
            // Back online while a lookup waits for the network: tried again in a moment, not minutes later.
            Ok(Work::Network) => {
                if network.token.is_some() && connected() {
                    let soon = Instant::now() + NETWORK_SETTLE;
                    due = due.map(|at| at.min(soon));
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                due = None;
                let Some(q) = query.clone().filter(|_| online == Some(true)) else {
                    continue;
                };
                let found = lyrics::fetch(&q, netease, &cache, &mut web);
                lookups += 1;
                if lookups.is_multiple_of(PRUNE_EVERY) {
                    prune();
                }
                // A song gone meanwhile: its lyrics are not shown. (Its next message comes after this one.)
                if found.status.is_failure() {
                    due = Some(Instant::now() + lyrics::retry_delay(failures));
                    failures += 1;
                }
                if found.status == Status::Error {
                    network.hear();
                } else {
                    network.stop();
                }
                // The failed state stays on screen until the next result is in.
                publish(found);
            }
            Err(RecvTimeoutError::Disconnected) => {
                network.stop();
                return;
            }
        }
    }
}

impl App {
    /// What plays changed (`was_held`: whether the pinned lyrics held the island open before): its lyrics looked
    /// up; the pinned lyrics with no song wait for the next, then close (controller.js's `_onLyricsHold`).
    pub(super) fn lyrics_track(&mut self, was_held: bool) {
        let playing = self.media.now();
        self.lyrics.track(playing.as_ref());
        if was_held && !self.island.held() && !self.pointer_on_island() {
            let between = self.island.music.waits_for_song();
            unsafe {
                SetTimer(
                    Some(self.island.hwnd),
                    super::LEAVE_TIMER,
                    if between { PINNED_GAP_MS } else { LEAVE_MS },
                    None,
                );
            }
        }
    }

    /// Its MESSAGE came: the song's lyrics changed.
    pub(super) fn lyrics_message(&mut self) {
        self.island.music.set_lyrics(self.lyrics.now());
        self.island.music.players = self.lyrics.players();
        if !self.island.moving() {
            let _ = self.island.draw(&self.graphics);
        }
        self.follow_ticks();
    }

    /// Settings changed (or Isle started): whether lyrics are looked up, and where.
    pub(super) fn lyrics_settings(&mut self) {
        self.lyrics
            .settings(self.settings.lyrics_online, self.settings.lyrics_netease);
        // And the seekbar's look for its wave, which the Music page draws with them.
        self.island.music.wave_on = self.settings.seekbar_wave;
    }

    /// A click on the Music page's lyrics: the lyrics' toggle, their pin, a line (it plays from there).
    /// Each player's icon (the Start menu's), looked for once per app off the island's thread (the shell may ask
    /// another process), and handed to the Music page as found.
    pub(super) fn player_logos(&mut self) {
        let mut apps = self.island.music.running.clone();
        if let Some(playing) = &self.island.music.playing {
            apps.push(playing.song.app.clone());
        }
        for app in apps {
            if app.is_empty() || self.logos_asked.contains(&app) {
                continue;
            }
            // A few dozen at most over a session; the oldest asked forgotten past that.
            if self.logos_asked.len() >= 32 {
                self.logos_asked.remove(0);
            }
            self.logos_asked.push(app.clone());
            let (found, hwnd) = (self.logos_found.clone(), self.island.hwnd.0 as usize);
            let _ = std::thread::Builder::new()
                .name("isle-player-icon".into())
                .stack_size(256 * 1024)
                .spawn(move || {
                    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
                    unsafe {
                        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                            return;
                        }
                    }
                    if let Some(logo) = super::notifications::start_menu_logo(&app)
                        && let Ok(mut found) = found.lock()
                    {
                        found.insert(app, logo);
                        unsafe {
                            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                                Some(HWND(hwnd as *mut _)),
                                super::media::MEDIA_MESSAGE,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                });
        }
        if let Ok(found) = self.logos_found.lock() {
            self.island.music.logos.clone_from(&found);
        }
    }

    /// "Volume and output" read afresh: the default output's volume and the outputs.
    pub(super) fn audio_read(&mut self) {
        self.island.music.volume = super::audio::volume();
        self.island.music.outputs = super::audio::outputs();
    }

    pub(super) fn music_ask(&mut self, ask: Ask) {
        match ask {
            Ask::Lyrics => {
                self.island.music.toggle_lyrics();
                // Wider with the lyrics, narrower without.
                self.island
                    .go(&self.graphics, self.island.state, &self.settings);
            }
            Ask::Pin => self.island.music.pinned = !self.island.music.pinned,
            Ask::Raise => {
                if let Some(playing) = &self.island.music.playing {
                    super::media::raise(&playing.song.app, &playing.song.title);
                }
            }
            Ask::Switch(app) => self.media.choose(&app),
            Ask::Dismiss => self.media.dismiss(),
            Ask::Audio => {
                self.island.music.toggle_audio();
                if self.island.music.audio_mode() {
                    self.audio_read();
                }
                // The lyrics' width gone, if they showed.
                self.island
                    .go(&self.graphics, self.island.state, &self.settings);
            }
            Ask::Mute => {
                let muted = self.island.music.volume.is_some_and(|v| v.muted);
                super::audio::set_muted(!muted);
                self.audio_read();
            }
            Ask::Level(level) => {
                if level.is_finite() {
                    super::audio::set_level(level);
                    self.audio_read();
                }
            }
            Ask::Output(id) => {
                if super::audio::activate(&id) {
                    self.audio_read();
                } else {
                    // Windows declined: its own Sound settings, where outputs are chosen, the island handing over.
                    super::notifications::open_link("ms-settings:sound");
                    self.island
                        .go(&self.graphics, State::Closed, &self.settings);
                }
            }
            Ask::Line(ms) => {
                self.island.music.follow_again();
                self.media.ask(super::media::Command::Seek(ms as f64));
            }
        }
        if !self.island.moving() {
            let _ = self.island.draw(&self.graphics);
        }
        self.follow_ticks();
    }
}
