// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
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
    /// A player came or went: every player heard anew, and looked at.
    Sessions,
    /// The one more look after a change (`crate::media::Settle`).
    Again,
    /// The player on show said where it is: a look, but no change for `Settle` (players say it often).
    Place,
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

type Session = GlobalSystemMediaTransportControlsSession;

/// Windows' players, asked for until it gives them: just after sign-in its media service may not be up yet, and a
/// first refusal left Isle without music until it started again.
fn manager() -> GlobalSystemMediaTransportControlsSessionManager {
    let mut tries = 0;
    loop {
        if let Ok(manager) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .and_then(|request| request.join())
        {
            return manager;
        }
        std::thread::sleep(crate::media::players_again(tries));
        tries += 1;
    }
}

fn run(window: Window, inbox: Receiver<Work>, again: Sender<Work>, (now, players): Shared) {
    unsafe {
        if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
            return;
        }
    }
    let manager = manager();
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
    let listed = again.clone();
    let _ = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = listed.send(Work::Sessions);
        Ok(())
    }));
    // Every player's song and state are heard, by app id, not only the one on show: Windows' own choice of player
    // does not always move to one that starts playing, so that start (or a player's first song, told after it
    // came) was missed until something else made Isle look.
    let mut heard: HashMap<String, (Session, [i64; 2])> = HashMap::new();
    // The one on show is heard for its place too (players say it often; the others' would only cost looks).
    let mut watched: Option<(String, Session, Option<i64>)> = None;
    // The last song's timeline still told for a new song (see `read`), by when the player said it.
    let mut stale: Option<i64> = None;
    // The player chosen with the switch, and the one put away with the ×.
    let (mut chosen, mut dismissed): (Option<String>, Option<String>) = (None, None);
    let mut settle = crate::media::Settle::default();
    let mut waiting: VecDeque<Work> = VecDeque::new();
    let _ = again.send(Work::Sessions);
    loop {
        let work = match waiting.pop_front() {
            Some(work) => work,
            None => match settle.wait(Instant::now()) {
                Some(wait) => match inbox.recv_timeout(wait) {
                    Ok(work) => work,
                    Err(RecvTimeoutError::Timeout) => Work::Again,
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                None => match inbox.recv() {
                    Ok(work) => work,
                    Err(_) => break,
                },
            },
        };
        // The one more read after a change (`Settle`) is a look like any other, but schedules none of its own.
        let mut told = !matches!(work, Work::Again | Work::Place | Work::Do(_));
        let mut fresh = matches!(work, Work::Sessions);
        let mut work = match work {
            Work::Again => {
                settle.done();
                Work::Look(false)
            }
            Work::Sessions => Work::Look(true),
            Work::Place => Work::Look(false),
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
                dismissed = watched.as_ref().map(|(app, ..)| app.clone());
                if dismissed == chosen {
                    chosen = None;
                }
                Work::Look(true)
            }
            other => other,
        };
        // Players say several things at once (a song, its cover, that it plays, its place): one look for all that
        // has come meanwhile, rather than one after another, each behind the last.
        if let Work::Look(song) = &mut work {
            while let Ok(next) = inbox.try_recv() {
                match next {
                    Work::Look(more) => (*song, told) = (*song | more, true),
                    Work::Sessions => (*song, fresh, told) = (true, true, true),
                    Work::Place => {}
                    other => {
                        waiting.push_back(other);
                        break;
                    }
                }
            }
        }
        if told {
            settle.told(Instant::now());
        }
        // A player came or went: every one heard anew (a closed one's app id may be a new player's now).
        if fresh {
            for (_, (session, tokens)) in heard.drain() {
                let _ = session.RemoveMediaPropertiesChanged(tokens[0]);
                let _ = session.RemovePlaybackInfoChanged(tokens[1]);
            }
            unwatch(&mut watched);
        }
        let sessions: Vec<Session> = manager
            .GetSessions()
            .map(|list| list.into_iter().collect())
            .unwrap_or_default();
        for session in &sessions {
            let app = app_of(session);
            if heard.contains_key(&app) {
                continue;
            }
            let (a, b) = (look.clone(), look.clone());
            let tokens = [
                session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                    a(true);
                    Ok(())
                })),
                session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                    b(false);
                    Ok(())
                })),
            ];
            if let [Ok(a), Ok(b)] = tokens {
                heard.insert(app, (session.clone(), [a, b]));
            }
        }
        let (session, list) = pick(&manager, &sessions, &mut chosen, &mut dismissed);
        match work {
            Work::Again
            | Work::Place
            | Work::Sessions
            | Work::Current
            | Work::Choose(_)
            | Work::Dismiss => {}
            Work::Look(song) => {
                // Another player: its place heard instead of the last one's. Told apart by app id, as `pick` does:
                // Windows hands out another object for the same player each time it is asked.
                let app = session.as_ref().map(app_of);
                let same = app.as_deref() == watched.as_ref().map(|(app, ..)| app.as_str());
                if !same {
                    unwatch(&mut watched);
                    if let (Some(session), Some(app)) = (&session, app) {
                        let place = again.clone();
                        let token = session
                            .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                                let _ = place.send(Work::Place);
                                Ok(())
                            }))
                            .ok();
                        watched = Some((app, session.clone(), token));
                    }
                }
                // Another player's song is read afresh.
                let song = song || !same;
                let read = session.as_ref().and_then(|session| {
                    read(
                        session,
                        now.lock().ok().and_then(|n| n.clone()),
                        song,
                        &mut stale,
                    )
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

/// The player on show no longer heard for its place.
fn unwatch(watched: &mut Option<(String, Session, Option<i64>)>) {
    if let Some((_, session, Some(token))) = watched.take() {
        let _ = session.RemoveTimelinePropertiesChanged(token);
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

/// The player to show, and every player with a song (their app ids, the one put away left out: the switch's): the one
/// chosen with the switch while it is there, else Windows' own choice while it plays, else one playing.
fn pick(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    sessions: &[Session],
    chosen: &mut Option<String>,
    dismissed: &mut Option<String>,
) -> (Option<Session>, Vec<String>) {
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
    let open: Vec<&Session> = sessions
        .iter()
        .filter(|s| dismissed.as_deref() != Some(app_of(s).as_str()))
        .collect();
    let list: Vec<String> = open
        .iter()
        .filter(|s| has_song(s))
        .map(|s| app_of(s))
        .collect();
    // Windows' choice, found by its app id: GetCurrentSession hands back another object for the same session than
    // GetSessions does, so comparing the objects never matches (#136: a paused player kept over the one playing).
    let current = manager
        .GetCurrentSession()
        .ok()
        .and_then(|current| open.iter().find(|s| app_of(s) == app_of(&current)));
    let with_song = |s: &&&Session| list.contains(&app_of(s));
    let picked = chosen
        .as_deref()
        .and_then(|app| open.iter().find(|s| app_of(s) == app))
        // Windows' choice while it plays; one that plays over a choice of Windows' that only sits there (an app
        // left open with nothing on); then, all paused, Windows' choice or another with a song to show (a browser
        // with nothing on can be Windows' choice over a paused song); then Windows' choice, then any.
        .or_else(|| current.filter(|current| is_playing(current)))
        .or_else(|| open.iter().find(|s| is_playing(s)))
        .or_else(|| current.filter(with_song))
        .or_else(|| open.iter().find(with_song))
        .or(current)
        .or_else(|| open.first())
        .map(|s| (*s).clone());
    (picked, list)
}

/// The player's song and state now.
fn read(
    session: &GlobalSystemMediaTransportControlsSession,
    before: Option<Playing>,
    song: bool,
    stale: &mut Option<i64>,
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
    // A player names the next song before it tells that song's timeline (Media Player, paused after a song ended,
    // never does): the last song's, as long as it stands, is no time of this one's.
    if before.as_ref().is_some_and(|before| {
        !same_song && length_ms > 0.0 && (before.length_ms - length_ms).abs() < 1.0
    }) {
        *stale = Some(said);
    } else if *stale != Some(said) {
        *stale = None;
    }
    let (position_ms, length_ms) = if stale.is_some() {
        (0.0, 0.0)
    } else {
        (position_ms, length_ms)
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

/// The player of the song on show brought to the front, as GNOME's cover asks MPRIS to `Raise` it: a packaged app (its
/// app id has a "!": the Media Player, Spotify from the Store) by its id, which Windows brings forward; a desktop one.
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

/// A player's icon, as the Start menu shows its app; for a player Windows names by its program's file
/// ("Spotify.exe", which the Start menu knows by another id) or its path, the program's own icon.
pub(super) fn player_logo(app: &str) -> Option<Arc<Vec<u8>>> {
    super::notifications::start_menu_logo(app).or_else(|| {
        let path = match crate::media::program_of(app) {
            Some(file) => program_path(file)?,
            None if app.contains(":\\") => app.to_owned(),
            None => return None,
        };
        super::notifications::shell_logo(&path)
    })
}

/// The visible top-level windows (not owned by another), each with its program's path ("" where it can't be read).
fn top_windows() -> Vec<(HWND, String)> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
    };
    use windows::core::BOOL;

    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
        list.push(window);
        BOOL(1)
    }
    let mut windows: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut windows as isize));
    }
    windows
        .into_iter()
        .filter(|&window| unsafe {
            let mut rect = RECT::default();
            IsWindowVisible(window).as_bool()
                && !GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid())
                && GetWindowRect(window, &mut rect).is_ok()
                && rect.right > rect.left
        })
        .map(|window| {
            let mut pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(window, Some(&raw mut pid));
            }
            let path = process_path(pid).unwrap_or_default();
            (window, path)
        })
        .collect()
}

/// The program process `pid` runs, by its path.
fn process_path(pid: u32) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::core::PWSTR;
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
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
    Some(String::from_utf16_lossy(&path[..size as usize]))
}

/// Where the running program `file` ("Spotify.exe") is: a player Windows names by its file alone has its icon
/// there. Looked for among the processes, not the windows: a player playing from the tray has none showing.
pub(super) fn program_path(file: &str) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = None;
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more && found.is_none() {
        let length = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        if String::from_utf16_lossy(&entry.szExeFile[..length]).eq_ignore_ascii_case(file) {
            found = process_path(entry.th32ProcessID);
        }
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    unsafe {
        let _ = CloseHandle(snapshot);
    }
    found
}

/// A visible top-level window of the program `app` names ("Spotify.exe", "MSEdge", "Chrome"), the one titled with
/// `title` first; else any window titled with it (a browser whose app id names nothing on disk).
fn player_window(app: &str, title: &str) -> Option<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowTextW;
    let wanted = app
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .to_lowercase();
    let title = title.trim().to_lowercase();
    let mut by_program = None;
    let mut by_title = None;
    for (window, path) in top_windows() {
        let mut text = [0u16; 512];
        let length = unsafe { GetWindowTextW(window, &mut text) };
        let named = String::from_utf16_lossy(&text[..length.max(0) as usize]).to_lowercase();
        if named.is_empty() {
            continue;
        }
        let program = std::path::Path::new(&path)
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_lowercase())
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
