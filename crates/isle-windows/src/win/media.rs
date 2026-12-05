// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What plays, from Windows' own media controls (the ones its volume flyout shows: Spotify, a browser's video, any
//! player that tells Windows): read on a thread of its own, so a slow player never holds the island up, and
//! handed to the island with a message when it changes. Play, pause, next, previous and seeking go back the same
//! way.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::media::{Playing, Song};

/// What the island's window is sent when what plays changed.
pub const MEDIA_MESSAGE: u32 = WM_APP + 4;
/// A cover larger than this is left out (a player giving a poster, not a cover).
const MOST_COVER: u64 = 8 * 1024 * 1024;

/// What the island asks of the player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    PlayPause,
    Next,
    Previous,
    /// To this many milliseconds in.
    Seek(f64),
}

enum Work {
    /// Look again; whether the song's details (its cover among them) may have changed.
    Look(bool),
    /// Windows' own choice of player changed (one started playing).
    Current,
    Do(Command),
    /// Show this player (its app id): the Music page's switch (media.js's `Choose`).
    Choose(String),
    /// Put the player on show away until it plays again: the paused player's × (media.js's `Dismiss`).
    Dismiss,
}

/// The media thread, and what it last read: the song on show, and every player with a song (their app ids, in
/// Windows' order), the switch's to go through.
pub struct Media {
    work: Sender<Work>,
    now: Arc<Mutex<Option<Playing>>>,
    players: Arc<Mutex<Vec<String>>>,
}

/// The island's window, as a number the thread can carry.
#[derive(Clone, Copy)]
struct Window(usize);

impl Media {
    pub fn start(hwnd: HWND) -> Self {
        let (work, inbox) = channel();
        let now = Arc::new(Mutex::new(None));
        let players = Arc::new(Mutex::new(Vec::new()));
        let (shared, listed) = (now.clone(), players.clone());
        let again = work.clone();
        let window = Window(hwnd.0 as usize);
        let _ = std::thread::Builder::new()
            .name("isle-media".into())
            .spawn(move || run(window, inbox, again, (shared, listed)));
        Self { work, now, players }
    }

    /// Every player with a song, by app id, in Windows' order (the one on show among them).
    pub fn players(&self) -> Vec<String> {
        self.players
            .lock()
            .map(|players| players.clone())
            .unwrap_or_default()
    }

    /// Shows this player instead (the switch).
    pub fn choose(&self, app: &str) {
        let _ = self.work.send(Work::Choose(app.to_owned()));
    }

    /// Puts the player on show away until it plays again (the ×).
    pub fn dismiss(&self) {
        let _ = self.work.send(Work::Dismiss);
    }

    /// What plays now (as last read), if anything.
    pub fn now(&self) -> Option<Playing> {
        self.now.lock().ok().and_then(|now| now.clone())
    }

    pub fn ask(&self, command: Command) {
        let _ = self.work.send(Work::Do(command));
    }
}

type Shared = (Arc<Mutex<Option<Playing>>>, Arc<Mutex<Vec<String>>>);

fn run(window: Window, inbox: Receiver<Work>, again: Sender<Work>, (now, players): Shared) {
    unsafe {
        if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
            return;
        }
    }
    let Ok(manager) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .and_then(|request| request.join())
    else {
        return;
    };
    // A look again whenever Windows says something changed: which player, its song, its state, its place.
    let look = {
        let again = again.clone();
        move |song: bool| {
            let _ = again.send(Work::Look(song));
        }
    };
    let current = again.clone();
    let _ = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = current.send(Work::Current);
        Ok(())
    }));
    // A player came or went (a tab closed, an app quit).
    let listed = look.clone();
    let _ = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        listed(true);
        Ok(())
    }));
    let mut watched: Option<(GlobalSystemMediaTransportControlsSession, [i64; 3])> = None;
    // The player chosen with the switch, and the one put away with the ×.
    let (mut chosen, mut dismissed): (Option<String>, Option<String>) = (None, None);
    // The one put away is still heard for one thing, its starting to play: that is what brings it back, and no
    // other player says so for it.
    let mut away: Option<(GlobalSystemMediaTransportControlsSession, i64)> = None;
    look(true);
    for work in inbox {
        let work = match work {
            // Another player started playing: Windows' choice again, over the switch's.
            Work::Current => {
                if let Some(app) = chosen.as_deref()
                    && let Ok(current) = manager.GetCurrentSession()
                    && app_of(&current) != app
                    && is_playing(&current)
                {
                    chosen = None;
                }
                Work::Look(true)
            }
            Work::Choose(app) => {
                chosen = Some(app);
                dismissed = None;
                Work::Look(true)
            }
            Work::Dismiss => {
                dismissed = watched.as_ref().map(|(session, _)| app_of(session));
                if dismissed == chosen {
                    chosen = None;
                }
                if let Some((session, _)) = &watched {
                    let heard = look.clone();
                    let token =
                        session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                            heard(true);
                            Ok(())
                        }));
                    if let Ok(token) = token
                        && let Some((before, old)) = away.replace((session.clone(), token))
                    {
                        let _ = before.RemovePlaybackInfoChanged(old);
                    }
                }
                Work::Look(true)
            }
            other => other,
        };
        let (session, list) = pick(&manager, &mut chosen, &mut dismissed);
        // Back (it plays again, it was chosen with the switch) or gone: nothing more to hear of it apart.
        if dismissed.is_none()
            && let Some((session, token)) = away.take()
        {
            let _ = session.RemovePlaybackInfoChanged(token);
        }
        match work {
            Work::Current | Work::Choose(_) | Work::Dismiss => {}
            Work::Look(song) => {
                // Another player: its changes heard instead of the last one's.
                let same = match (&session, &watched) {
                    (Some(session), Some((old, _))) => session == old,
                    (None, None) => true,
                    _ => false,
                };
                if !same {
                    if let Some((old, tokens)) = watched.take() {
                        let _ = old.RemoveMediaPropertiesChanged(tokens[0]);
                        let _ = old.RemovePlaybackInfoChanged(tokens[1]);
                        let _ = old.RemoveTimelinePropertiesChanged(tokens[2]);
                    }
                    if let Some(session) = &session {
                        let (a, b, c) = (look.clone(), look.clone(), look.clone());
                        let tokens = [
                            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                                a(true);
                                Ok(())
                            })),
                            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                                b(false);
                                Ok(())
                            })),
                            session.TimelinePropertiesChanged(&TypedEventHandler::new(
                                move |_, _| {
                                    c(false);
                                    Ok(())
                                },
                            )),
                        ];
                        if let [Ok(a), Ok(b), Ok(c)] = tokens {
                            watched = Some((session.clone(), [a, b, c]));
                        }
                    }
                }
                // Another player's song is read afresh.
                let song = song || !same;
                let read = session.as_ref().and_then(|session| {
                    read(session, now.lock().ok().and_then(|n| n.clone()), song)
                });
                // Told only of what changed (players say their place often, and it moves on its own anyway).
                let listed = match players.lock() {
                    Ok(mut slot) if *slot != list => {
                        *slot = list;
                        true
                    }
                    _ => false,
                };
                let changed = listed
                    | match now.lock() {
                        Ok(mut slot) => {
                            let changed = match (slot.as_ref(), read.as_ref()) {
                                (Some(before), Some(after)) => !before.same_as(after),
                                (None, None) => false,
                                _ => true,
                            };
                            if changed {
                                *slot = read;
                            }
                            changed
                        }
                        Err(_) => false,
                    };
                if changed {
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(window.0 as *mut _)),
                            MEDIA_MESSAGE,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            }
            Work::Do(command) => {
                if let Some(session) = &session {
                    let _ = match command {
                        Command::PlayPause => {
                            session.TryTogglePlayPauseAsync().and_then(|a| a.join())
                        }
                        Command::Next => session.TrySkipNextAsync().and_then(|a| a.join()),
                        Command::Previous => session.TrySkipPreviousAsync().and_then(|a| a.join()),
                        // In 100 ns units.
                        Command::Seek(ms) => session
                            .TryChangePlaybackPositionAsync((ms * 10_000.0) as i64)
                            .and_then(|a| a.join()),
                    };
                }
            }
        }
    }
}

/// A player's app id ("Spotify.exe", "MSEdge"); empty where Windows gives none.
fn app_of(session: &GlobalSystemMediaTransportControlsSession) -> String {
    session
        .SourceAppUserModelId()
        .map(|id| id.to_string_lossy())
        .unwrap_or_default()
}

fn is_playing(session: &GlobalSystemMediaTransportControlsSession) -> bool {
    session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .ok()
        == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
}

/// Whether a player has a song to show (one that is open but has none, a browser between videos, is no choice).
fn has_song(session: &GlobalSystemMediaTransportControlsSession) -> bool {
    session
        .TryGetMediaPropertiesAsync()
        .and_then(|properties| properties.join())
        .and_then(|properties| properties.Title())
        .is_ok_and(|title| !title.is_empty())
}

/// The player to show, and every player with a song (their app ids, the one put away left out: the switch's): the
/// one chosen with the switch while it is there, else Windows' own choice while it plays, else one playing, else
/// Windows' choice, else the first. Any player
/// may be the one shown, one whose song is still coming too (it is watched, so its song is heard as it comes); only the
/// switch's list wants a song. One put away with the × comes back once it plays again; a chosen one gone is forgotten.
fn pick(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    chosen: &mut Option<String>,
    dismissed: &mut Option<String>,
) -> (
    Option<GlobalSystemMediaTransportControlsSession>,
    Vec<String>,
) {
    let sessions: Vec<GlobalSystemMediaTransportControlsSession> = manager
        .GetSessions()
        .map(|list| list.into_iter().collect())
        .unwrap_or_default();
    // Put away no longer once it plays again, or once it is gone: the app opened anew is a player like any other.
    if let Some(app) = dismissed.as_deref()
        && (sessions.iter().any(|s| app_of(s) == app && is_playing(s))
            || !sessions.iter().any(|s| app_of(s) == app))
    {
        *dismissed = None;
    }
    if let Some(app) = chosen.as_deref()
        && !sessions.iter().any(|s| app_of(s) == app)
    {
        *chosen = None;
    }
    let open: Vec<&GlobalSystemMediaTransportControlsSession> = sessions
        .iter()
        .filter(|s| dismissed.as_deref() != Some(app_of(s).as_str()))
        .collect();
    let list = open
        .iter()
        .filter(|s| has_song(s))
        .map(|s| app_of(s))
        .collect();
    let current = manager.GetCurrentSession().ok();
    let picked = chosen
        .as_deref()
        .and_then(|app| open.iter().find(|s| app_of(s) == app))
        // Windows' choice while it plays; one that plays over a choice of Windows' that only sits there (an app
        // left open with nothing on); then Windows' choice, then any.
        .or_else(|| {
            current
                .as_ref()
                .filter(|current| is_playing(current))
                .and_then(|current| open.iter().find(|s| *s == &current))
        })
        .or_else(|| open.iter().find(|s| is_playing(s)))
        .or_else(|| {
            current
                .as_ref()
                .and_then(|current| open.iter().find(|s| *s == &current))
        })
        .or_else(|| open.first())
        .map(|s| (*s).clone());
    (picked, list)
}

/// The player's song and state now. Its cover is read again when the player said its song's details changed
/// (`song`: players often give the cover a moment after the title) or there was none yet; otherwise `before`'s is
/// kept, as players say their place often.
fn read(
    session: &GlobalSystemMediaTransportControlsSession,
    before: Option<Playing>,
    song: bool,
) -> Option<Playing> {
    let properties = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let title = properties
        .Title()
        .map(|t| crate::media::said(&t.to_string_lossy()))
        .unwrap_or_default();
    if title.is_empty() {
        return None;
    }
    let artist = properties
        .Artist()
        .map(|t| crate::media::said(&t.to_string_lossy()))
        .unwrap_or_default();
    let album = properties
        .AlbumTitle()
        .map(|t| crate::media::said(&t.to_string_lossy()))
        .unwrap_or_default();
    let app = session
        .SourceAppUserModelId()
        .map(|t| t.to_string_lossy())
        .unwrap_or_default();
    let same_song = before
        .as_ref()
        .is_some_and(|b| b.song.title == title && b.song.artist == artist && b.song.app == app);
    let kept = before
        .as_ref()
        .filter(|before| same_song && !song && before.song.cover.is_some());
    let cover = match kept {
        Some(before) => before.song.cover.clone(),
        None => properties.Thumbnail().ok().and_then(|thumbnail| {
            let stream = thumbnail.OpenReadAsync().ok()?.join().ok()?;
            let size = stream
                .Size()
                .ok()
                .filter(|&size| size > 0 && size <= MOST_COVER)?;
            let reader = DataReader::CreateDataReader(&stream).ok()?;
            let loaded = reader.LoadAsync(size as u32).ok()?;
            let operation: windows_future::IAsyncOperation<u32> =
                windows::core::Interface::cast(&loaded).ok()?;
            operation.join().ok()?;
            let mut bytes = vec![0u8; size as usize];
            reader.ReadBytes(&mut bytes).ok()?;
            Some(Arc::new(bytes))
        }),
    };
    let info = session.GetPlaybackInfo().ok()?;
    let playing = info.PlaybackStatus().ok()
        == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
    let rate = info
        .PlaybackRate()
        .ok()
        .and_then(|rate| rate.Value().ok())
        .map_or(1.0, crate::media::rate);
    let timeline = session.GetTimelineProperties().ok()?;
    let length_ms = timeline
        .EndTime()
        .map(|t| t.duration as f64 / 10_000.0)
        .unwrap_or(0.0);
    let position_ms = timeline
        .Position()
        .map(|t| t.duration as f64 / 10_000.0)
        .unwrap_or(0.0);
    // The position is as of when the player last said it; on from there to now while it plays.
    let said = timeline
        .LastUpdatedTime()
        .map(|t| t.universal_time)
        .unwrap_or(0);
    let since_ms = if said > 0 {
        (now_filetime() - said).max(0) as f64 / 10_000.0
    } else {
        0.0
    };
    let position_ms = if playing {
        position_ms + since_ms * rate
    } else {
        position_ms
    };
    let song = Song {
        title,
        artist,
        album,
        cover,
        app,
    };
    Some(Playing {
        song,
        playing,
        position_ms,
        length_ms,
        rate,
        at: Instant::now(),
    })
}

/// Now, in 100 ns since 1601 (as WinRT's DateTime counts).
fn now_filetime() -> i64 {
    let time = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    (i64::from(time.dwHighDateTime) << 32) | i64::from(time.dwLowDateTime)
}

/// The player of the song on show brought to the front, as GNOME's cover asks MPRIS to `Raise` it: a packaged app
/// (its app id has a "!": the Media Player, Spotify from the Store) by its id, which Windows brings forward; a
/// desktop one (Spotify, a browser) by its own window, the one whose title has the song's in it first (a video's
/// tab); else by its id as Windows starts it. `app` is the session's app id, `title` the song's.
pub fn raise(app: &str, title: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    if app.is_empty() {
        return;
    }
    if !app.contains('!')
        && let Some(window) = player_window(app, title)
    {
        unsafe {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
        }
        return;
    }
    super::notifications::open_link(&format!("shell:AppsFolder\\{app}"));
}

/// A visible top-level window of the program `app` names ("Spotify.exe", "MSEdge", "Chrome"), the one titled with
/// `title` first; else any window titled with it (a browser whose app id names nothing on disk).
fn player_window(app: &str, title: &str) -> Option<HWND> {
    use windows::Win32::Foundation::{CloseHandle, RECT};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible,
    };
    use windows::core::{BOOL, PWSTR};

    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
        list.push(window);
        BOOL(1)
    }
    let mut windows: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut windows as isize));
    }
    let wanted = app
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .to_lowercase();
    let title = title.trim().to_lowercase();
    let mut by_program = None;
    let mut by_title = None;
    for window in windows {
        unsafe {
            if !IsWindowVisible(window).as_bool()
                || GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid())
            {
                continue;
            }
            let mut rect = RECT::default();
            if GetWindowRect(window, &mut rect).is_err() || rect.right <= rect.left {
                continue;
            }
        }
        let mut text = [0u16; 512];
        let length = unsafe { GetWindowTextW(window, &mut text) };
        let named = String::from_utf16_lossy(&text[..length.max(0) as usize]).to_lowercase();
        if named.is_empty() {
            continue;
        }
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(window, Some(&raw mut pid));
        }
        let program = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
            .ok()
            .and_then(|process| {
                let mut path = [0u16; 1024];
                let mut size = path.len() as u32;
                let read = unsafe {
                    QueryFullProcessImageNameW(
                        process,
                        PROCESS_NAME_WIN32,
                        PWSTR(path.as_mut_ptr()),
                        &mut size,
                    )
                };
                unsafe {
                    let _ = CloseHandle(process);
                }
                read.ok()?;
                let path = String::from_utf16_lossy(&path[..size as usize]);
                let stem = std::path::Path::new(&path)
                    .file_stem()?
                    .to_string_lossy()
                    .to_lowercase();
                Some(stem)
            })
            .unwrap_or_default();
        let titled = !title.is_empty() && named.contains(&title);
        let ours = !program.is_empty() && (program == wanted || wanted.contains(&program));
        if ours && titled {
            return Some(window);
        }
        if ours && by_program.is_none() {
            by_program = Some(window);
        }
        if titled && by_title.is_none() {
            by_title = Some(window);
        }
    }
    by_program.or(by_title)
}
