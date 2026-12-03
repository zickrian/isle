// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Lyrics, as isled finds them (crates/isle-daemon/src/media/lyrics.rs and netease.rs): from LRCLIB
//! (<https://lrclib.net>), a free database of synced lyrics, matched by title, artist, album and length; with
//! Settings' say, a song LRCLIB has none for is looked up on NetEase Cloud Music too. Each song is looked up once and
//! kept on disk (a song without any, for a week), only the newest few hundred. And what the lyrics view needs to
//! follow the song (pages/lyrics.js, playback.js) and to wash the island in the cover's colour (colors.js). Nothing
//! here asks the network: that is `Web`'s, on Windows win/lyrics.rs.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use isle_core::lrc::{self, LyricLine};
use isle_core::track::{full_title, search_terms};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

const API: &str = "https://lrclib.net/api";
const NETEASE_API: &str = "https://music.163.com/api";
/// Every request waits at most this long for its answer.
pub const TIMEOUT: Duration = Duration::from_secs(10);
pub const USER_AGENT: &str = concat!(
    "Isle/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/zickrian/isle)"
);
/// How far a search result's length may differ from the track's, in seconds.
const DURATION_TOLERANCE: f64 = 3.0;
/// LRCLIB often answers "busy" (HTTP 503) or "slow down" (429) for a moment; asked again this many times before
/// the lookup gives up.
const BUSY_RETRIES: u32 = 2;
/// The wait before asking again, unless the server says (`Retry-After`), and the most it waits however long it
/// asks for.
const BUSY_WAIT: Duration = Duration::from_secs(1);
const BUSY_WAIT_MAX: Duration = Duration::from_secs(5);
/// A song LRCLIB had no lyrics for is looked up again after this, as they may have been added.
const NOT_FOUND_RETRY: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// LRCLIB knows nothing longer (it refuses the length with HTTP 400): a mix, a podcast or a stream.
const LONGEST_SONG_S: f64 = 3600.0;
/// The first wait before a failed lookup is tried again; it doubles with every failure for the same song, up to
/// RETRY_MAX (LYRICS_RETRY and LYRICS_RETRY_MAX in mpris.rs).
const RETRY: Duration = Duration::from_secs(30);
const RETRY_MAX: Duration = Duration::from_secs(10 * 60);
/// Songs whose lyrics stay cached (CACHED_SONGS in isled's main.rs).
pub const CACHED_SONGS: usize = 500;
/// The most of a NetEase answer that is read: a search of ten songs is about 20 kB, a long song's lyrics less.
pub const NETEASE_MAX_ANSWER: usize = 512 * 1024;
/// How far a NetEase song's length may differ from the track's; with only the title to go by, less.
const NETEASE_TITLE_TOLERANCE: f64 = 2.0;
/// The credits NetEase puts before the words ("作词 : …") have a name this long at most.
const CREDIT_NAME: usize = 20;

/// What the lyrics view shows for the track.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// No track is playing.
    #[default]
    None,
    Loading,
    /// Lines have times; the sung one is lit as the song plays.
    Synced,
    /// Lines have no times (`time_ms` is -1).
    Plain,
    Instrumental,
    NotFound,
    /// LRCLIB could not be reached, e.g. while offline. Never cached, and tried again after a growing wait for as
    /// long as the song plays.
    Error,
    /// LRCLIB answered but could not give the lyrics now (busy, slowing Isle down, broken). Never cached, and tried
    /// again as an error is.
    Unavailable,
    /// Looking lyrics up online is turned off in Settings.
    Off,
}

impl Status {
    /// Whether the lookup failed and is tried again later.
    pub fn is_failure(self) -> bool {
        matches!(self, Self::Error | Self::Unavailable)
    }
}

/// A track's lyrics, as shown and as kept in the cache.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    /// The track these lyrics belong to (`TrackQuery::key`).
    pub track: String,
    pub status: Status,
    pub lines: Vec<LyricLine>,
}

/// What is known about a track to look its lyrics up.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackQuery {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub length_s: f64,
}

impl TrackQuery {
    /// One string per track, for the cache file's name and to match lyrics to the track.
    pub fn key(&self) -> String {
        format!(
            "{}\u{1f}{}\u{1f}{}\u{1f}{:.0}",
            self.artist, self.title, self.album, self.length_s
        )
    }

    /// Lyrics with no lines, only a status, for this track.
    pub fn status(&self, status: Status) -> Lyrics {
        Lyrics {
            track: self.key(),
            status,
            lines: Vec::new(),
        }
    }
}

/// One GET's answer: its HTTP status, its body, and how long the server asks to wait (Retry-After, in seconds).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Answer {
    pub status: u16,
    pub body: String,
    pub retry_after: Option<u64>,
}

/// What asks the network (on Windows, WinRT's HttpClient on the lyrics' own thread).
pub trait Web {
    /// GETs `url` with Isle's User-Agent; `Err` when the server could not be reached.
    fn get(&mut self, url: &str) -> Result<Answer, String>;
    fn sleep(&mut self, wait: Duration);
}

/// One LRCLIB entry, as its API sends it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(default)]
    artist_name: Option<String>,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
    // `Option` so a `null` reads as `false` instead of failing the whole list.
    #[serde(default)]
    instrumental: Option<bool>,
    duration: Option<f64>,
}

impl Record {
    fn instrumental(&self) -> bool {
        self.instrumental.unwrap_or(false)
    }
}

/// Why a lookup failed, which decides what the island tells the user.
#[derive(Debug)]
enum Failure {
    /// LRCLIB could not be reached: offline, its name unknown, a timeout.
    Network,
    /// LRCLIB answered with an error, or with something not understood.
    Service,
}

impl Failure {
    /// Offline shows as an error; a refusing server as unavailable.
    fn status(&self) -> Status {
        match self {
            Self::Network => Status::Error,
            Self::Service => Status::Unavailable,
        }
    }
}

/// Looks the track's lyrics up, the cache in `cache` first; with `netease`, there too when LRCLIB has none.
/// Blocking.
pub fn fetch(query: &TrackQuery, netease: bool, cache: &Path, web: &mut impl Web) -> Lyrics {
    let (title, artist) = search_terms(&query.title, &query.artist);
    // Without an artist it is rarely a song (a browser tab called "Instagram"), and searching would match any song
    // of that name.
    if title.is_empty() || artist.is_empty() || query.length_s > LONGEST_SONG_S {
        return query.status(Status::NotFound);
    }
    let path = cache_path(cache, query, "lyrics");
    let lyrics = match cached(&path) {
        Some(cached) => cached,
        None => {
            let lyrics = match lookup(query, &title, &artist, web) {
                Ok(Some(record)) => from_record(query, record),
                Ok(None) => query.status(Status::NotFound),
                Err(failure) => return query.status(failure.status()),
            };
            // Misses too, with the file's time saying when (see `cached`).
            store(&path, &lyrics);
            lyrics
        }
    };
    if !netease || lyrics.status != Status::NotFound {
        return lyrics;
    }
    // Its answers in a cache of their own: LRCLIB's miss stays one with NetEase turned off again.
    let path = cache_path(cache, query, "lyrics-netease");
    if let Some(cached) = cached(&path) {
        return cached;
    }
    match netease_lookup(query, &title, &artist, web) {
        Ok(found) => {
            let (status, lines) = found.unwrap_or((Status::NotFound, Vec::new()));
            let lyrics = Lyrics {
                track: query.key(),
                status,
                lines,
            };
            store(&path, &lyrics);
            lyrics
        }
        // Not kept, so the song is asked for again when it next plays; LRCLIB's answer stands.
        Err(()) => lyrics,
    }
}

/// Keeps `lyrics` at `path`, for `cached`.
fn store(path: &Path, lyrics: &Lyrics) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(lyrics) {
        let _ = fs::write(path, json);
    }
}

/// The cached lyrics at `path`; a miss only while younger than NOT_FOUND_RETRY.
fn cached(path: &Path) -> Option<Lyrics> {
    let lyrics: Lyrics = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    if lyrics.status == Status::NotFound {
        let written = fs::metadata(path).and_then(|m| m.modified()).ok()?;
        if written.elapsed().unwrap_or_default() >= NOT_FOUND_RETRY {
            return None;
        }
    }
    Some(lyrics)
}

/// Where the track's lyrics are cached in `folder` under `cache`, named by a hash of its key.
fn cache_path(cache: &Path, query: &TrackQuery, folder: &str) -> PathBuf {
    cache
        .join(folder)
        .join(format!("{:016x}.json", fnv1a(&query.key())))
}

/// FNV-1a, 64 bits: a short, stable name for a song's file (art.rs's `fnv1a`).
fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Keeps the `keep` newest files in `dir` and deletes the rest (one per song would otherwise pile up). Never
/// follows links, and leaves folders alone (store.rs's `prune_newest`).
pub fn prune_newest(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    if files.len() <= keep {
        return;
    }
    files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    for (_, path) in files.into_iter().skip(keep) {
        fs::remove_file(path).ok();
    }
}

/// How long after the `failures`th failure in a row the lookup is tried again.
pub fn retry_delay(failures: u32) -> Duration {
    RETRY.saturating_mul(1 << failures.min(8)).min(RETRY_MAX)
}

/// LRCLIB asked in three steps, from the most exact to the loosest.
fn lookup(
    query: &TrackQuery,
    title: &str,
    artist: &str,
    web: &mut impl Web,
) -> Result<Option<Record>, Failure> {
    let duration = format!("{:.0}", query.length_s);
    // An exact match on title, artist, album and length is the most precise. LRCLIB takes a length of 1 s to an
    // hour; under a second rounds to 0, which it refuses.
    if !artist.is_empty() && query.length_s >= 0.5 {
        let exact = get_json::<Record>(
            web,
            "get",
            &[
                ("track_name", title),
                ("artist_name", artist),
                ("album_name", &query.album),
                ("duration", &duration),
            ],
        )?;
        if let Some(record) = exact.filter(has_lyrics) {
            return Ok(Some(record));
        }
    }
    // Otherwise a search, preferring synced lyrics of about the right length. Without an artist any song of that
    // name matches, so the length must fit.
    let mut params = vec![("track_name", title)];
    if !artist.is_empty() {
        params.push(("artist_name", artist));
    }
    let results = get_json::<Vec<Record>>(web, "search", &params)?.unwrap_or_default();
    if let Some(record) = best_match(results, query.length_s, artist, artist.is_empty()) {
        return Ok(Some(record));
    }
    // Last, for titles as videos have them, the whole title as free text (catches a wrongly split "Artist - Song").
    // Any song can turn up here, so the length must fit.
    let text = full_title(&query.title);
    if text == title && !text.contains(" - ") {
        return Ok(None);
    }
    let results = get_json::<Vec<Record>>(web, "search", &[("q", &text)])?.unwrap_or_default();
    Ok(best_match(results, query.length_s, artist, true))
}

/// GETs LRCLIB's `endpoint` and reads its JSON; `None` on HTTP 404. Asked again a few times while LRCLIB says it is
/// busy.
fn get_json<T: DeserializeOwned>(
    web: &mut impl Web,
    endpoint: &str,
    params: &[(&str, &str)],
) -> Result<Option<T>, Failure> {
    let url = url(&format!("{API}/{endpoint}"), params);
    let mut attempt = 0;
    loop {
        let answer = web.get(&url).map_err(|_| Failure::Network)?;
        match answer.status {
            200 => {
                return serde_json::from_str(&answer.body)
                    .map(Some)
                    .map_err(|_| Failure::Service);
            }
            404 => return Ok(None),
            429 | 502..=504 if attempt < BUSY_RETRIES => {
                attempt += 1;
                let wait = answer
                    .retry_after
                    .map(Duration::from_secs)
                    .unwrap_or(BUSY_WAIT * attempt)
                    .min(BUSY_WAIT_MAX);
                web.sleep(wait);
            }
            _ => return Err(Failure::Service),
        }
    }
}

/// `base` with `params` as its query, each part percent-encoded.
pub fn url(base: &str, params: &[(&str, &str)]) -> String {
    let encode = |text: &str| {
        text.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    char::from(b).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect::<String>()
    };
    let query: Vec<String> = params
        .iter()
        .map(|(name, value)| format!("{}={}", encode(name), encode(value)))
        .collect();
    if query.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{}", query.join("&"))
    }
}

/// Some lines to show, or marked instrumental.
fn has_lyrics(record: &Record) -> bool {
    record
        .synced_lyrics
        .as_deref()
        .is_some_and(|l| !l.trim().is_empty())
        || record
            .plain_lyrics
            .as_deref()
            .is_some_and(|l| !l.trim().is_empty())
        || record.instrumental()
}

/// The best result: the right artist and length first, then synced over plain lyrics. With `strict`, a result
/// whose known length does not fit is never picked.
fn best_match(results: Vec<Record>, length_s: f64, artist: &str, strict: bool) -> Option<Record> {
    let fits = |record: &Record| {
        length_s <= 0.0
            || record
                .duration
                .is_none_or(|duration| (duration - length_s).abs() <= DURATION_TOLERANCE)
    };
    let artist = artist.to_lowercase();
    let same_artist = |record: &Record| {
        !artist.is_empty()
            && record
                .artist_name
                .as_deref()
                .is_some_and(|name| name.to_lowercase().contains(&artist))
    };
    let score = |record: &Record| {
        (
            same_artist(record),
            fits(record),
            record.synced_lyrics.is_some(),
            record.plain_lyrics.is_some(),
        )
    };
    results
        .into_iter()
        .filter(has_lyrics)
        .filter(|record| !strict || fits(record))
        .max_by_key(score)
}

/// Synced lines if any, else plain ones, else instrumental or not found.
fn from_record(query: &TrackQuery, record: Record) -> Lyrics {
    let synced = record
        .synced_lyrics
        .as_deref()
        .map(lrc::parse)
        .unwrap_or_default();
    let (status, lines) = if !synced.is_empty() {
        (Status::Synced, synced)
    } else if let Some(plain) = record
        .plain_lyrics
        .as_deref()
        .filter(|p| !p.trim().is_empty())
    {
        (Status::Plain, lrc::plain(plain))
    } else if record.instrumental() {
        (Status::Instrumental, Vec::new())
    } else {
        (Status::NotFound, Vec::new())
    };
    Lyrics {
        track: query.key(),
        status,
        lines,
    }
}

// NetEase Cloud Music's public web API, asked only when Settings turn it on and LRCLIB has none. It is not a
// documented API: an answer it no longer gives reads as "no lyrics", never as an error.

#[derive(Deserialize)]
struct Search {
    result: Option<Found>,
}

#[derive(Deserialize)]
struct Found {
    #[serde(default)]
    songs: Vec<Song>,
}

#[derive(Deserialize)]
struct Song {
    id: u64,
    name: Option<String>,
    #[serde(default)]
    artists: Vec<Artist>,
    /// In milliseconds.
    duration: Option<f64>,
}

#[derive(Deserialize)]
struct Artist {
    name: Option<String>,
}

#[derive(Deserialize)]
struct NeteaseAnswer {
    /// "Pure music": a song without words.
    nolyric: Option<bool>,
    lrc: Option<Words>,
}

#[derive(Deserialize)]
struct Words {
    lyric: Option<String>,
}

/// The lyrics NetEase has for the track, `None` for none; `Err` when it could not be asked.
fn netease_lookup(
    query: &TrackQuery,
    title: &str,
    artist: &str,
    web: &mut impl Web,
) -> Result<Option<(Status, Vec<LyricLine>)>, ()> {
    let terms = format!("{title} {artist}");
    let search: Search = netease_json(
        web,
        "search/get",
        &[
            ("s", &terms),
            ("type", "1"),
            ("offset", "0"),
            ("limit", "10"),
        ],
    )?;
    let songs = search.result.map(|found| found.songs).unwrap_or_default();
    let Some(song) = pick(&songs, title, artist, query.length_s) else {
        return Ok(None);
    };
    let id = song.id.to_string();
    let answer: NeteaseAnswer = netease_json(
        web,
        "song/lyric",
        &[("id", &id), ("lv", "-1"), ("kv", "-1"), ("tv", "-1")],
    )?;
    Ok(netease_read(&answer))
}

/// GETs NetEase's `endpoint` and reads at most NETEASE_MAX_ANSWER of its JSON.
fn netease_json<T: DeserializeOwned>(
    web: &mut impl Web,
    endpoint: &str,
    params: &[(&str, &str)],
) -> Result<T, ()> {
    let answer = web
        .get(&url(&format!("{NETEASE_API}/{endpoint}"), params))
        .map_err(|_| ())?;
    if answer.status != 200 || answer.body.len() > NETEASE_MAX_ANSWER {
        return Err(());
    }
    serde_json::from_str(&answer.body).map_err(|_| ())
}

/// Whether one name holds the other, whatever the case: "Queen" and "Queen & David Bowie".
fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim().to_lowercase(), b.trim().to_lowercase());
    !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
}

/// The song among `songs` that is this track: the same artist and title, its length fitting when both are known;
/// or, the artist written another way, the same title and a length that fits closely. None rather than another song.
fn pick<'a>(songs: &'a [Song], title: &str, artist: &str, length_s: f64) -> Option<&'a Song> {
    let off = |song: &Song| {
        song.duration
            .filter(|&ms| ms > 0.0 && length_s > 0.0)
            .map(|ms| (ms / 1000.0 - length_s).abs())
    };
    let same_title = |song: &Song| same_name(song.name.as_deref().unwrap_or_default(), title);
    let same_artist = |song: &Song| {
        song.artists
            .iter()
            .any(|each| same_name(each.name.as_deref().unwrap_or_default(), artist))
    };
    songs
        .iter()
        .find(|song| {
            same_artist(song)
                && same_title(song)
                && off(song).is_none_or(|off| off <= DURATION_TOLERANCE)
        })
        .or_else(|| {
            songs.iter().find(|song| {
                same_title(song) && off(song).is_some_and(|off| off <= NETEASE_TITLE_TOLERANCE)
            })
        })
}

/// An answer's lyrics: synced lines, else plain ones, a song without words, or none.
fn netease_read(answer: &NeteaseAnswer) -> Option<(Status, Vec<LyricLine>)> {
    if answer.nolyric == Some(true) {
        return Some((Status::Instrumental, Vec::new()));
    }
    let text = answer.lrc.as_ref()?.lyric.as_deref()?;
    let synced = without_credits(lrc::parse(text));
    if !synced.is_empty() {
        return Some((Status::Synced, synced));
    }
    let plain = without_credits(lrc::plain(text.trim()));
    (plain.iter().any(|line| !line.text.is_empty())).then_some((Status::Plain, plain))
}

/// `lines` without the credits NetEase opens them with, and the empty lines among those.
fn without_credits(lines: Vec<LyricLine>) -> Vec<LyricLine> {
    let credit = |text: &str| {
        text.split_once(" : ")
            .or_else(|| text.split_once('：'))
            .is_some_and(|(name, _)| !name.trim().is_empty() && name.chars().count() <= CREDIT_NAME)
    };
    let words = lines
        .iter()
        .position(|line| !line.text.is_empty() && !credit(&line.text));
    match words {
        Some(first) if lines[..first].iter().any(|line| credit(&line.text)) => {
            lines.into_iter().skip(first).collect()
        }
        Some(_) => lines,
        // Nothing but credits: no words to show.
        None => Vec::new(),
    }
}

// The lyrics view (pages/lyrics.js, playback.js).

/// A song whose first line comes this late opens with the pause dots (INTRO_MS).
pub const INTRO_MS: i64 = 3000;

/// The lines the view shows: synced ones open with a pause when the first comes late.
pub fn shown_lines(lyrics: &Lyrics) -> Vec<LyricLine> {
    let mut lines = lyrics.lines.clone();
    if lyrics.status == Status::Synced && lines.first().is_some_and(|l| l.time_ms > INTRO_MS) {
        lines.insert(
            0,
            LyricLine {
                time_ms: 0,
                text: String::new(),
            },
        );
    }
    lines
}

/// The line sung at `position` (ms), or -1 before the first (playback.js's `lineIndexAt`).
pub fn line_index_at(lines: &[LyricLine], position: f64) -> isize {
    // The last line starting at or before `position`; the lines are in time order.
    lines.partition_point(|line| line.time_ms as f64 <= position) as isize - 1
}

/// How long until the line after `index` starts at `rate`, or `None` with none (or stalled; `msUntilLine`).
pub fn ms_until_line(lines: &[LyricLine], index: isize, position: f64, rate: f64) -> Option<f64> {
    let next = lines.get(usize::try_from(index + 1).ok()?)?;
    (rate > 0.0).then(|| ((next.time_ms as f64 - position) / rate).max(0.0))
}

/// A line's brightness: the sung one whole, those to come by how far off (150, 115 then 90 of 255), those sung
/// 75 (CURRENT_OPACITY, COMING_OPACITY, SUNG_OPACITY).
pub fn line_opacity(line: isize, sung: isize) -> f64 {
    const COMING: [f64; 3] = [150.0, 115.0, 90.0];
    let opacity = if line == sung {
        255.0
    } else if line < sung {
        75.0
    } else {
        COMING[((line - sung - 1) as usize).min(COMING.len() - 1)]
    };
    opacity / 255.0
}

/// What the view says when there are no lines to show (STATES in lyrics.js): an icon (or the breathing dots
/// while looking), a title and a hint.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub icon: Option<&'static str>,
    pub dots: bool,
    pub title: &'static str,
    pub hint: Option<&'static str>,
}

pub fn said(status: Status) -> Option<Said> {
    let said = |icon, title, hint| Said {
        icon: Some(icon),
        dots: false,
        title,
        hint: Some(hint),
    };
    Some(match status {
        Status::Loading => Said {
            icon: None,
            dots: true,
            title: "Looking for lyrics",
            hint: None,
        },
        Status::NotFound => said("isle-lyrics", "No lyrics for this song", "Not on LRCLIB"),
        Status::Instrumental => said("isle-music", "Instrumental", "Nothing to sing along to"),
        Status::Off => said(
            "isle-lyrics",
            "Lyrics are off",
            "Turn them on in Isle\u{2019}s settings",
        ),
        Status::Error => said(
            "isle-lyrics",
            "Can\u{2019}t reach the lyrics",
            "Check your connection \u{b7} trying again soon",
        ),
        Status::Unavailable => said(
            "isle-lyrics",
            "Lyrics are busy right now",
            "Trying again in a moment",
        ),
        Status::None | Status::Synced | Status::Plain => return None,
    })
}

// The cover's colour, to wash the island in behind the lyrics (colors.js's `vividColor`).

/// Hues are grouped into this many slices to find the picture's main one.
const HUE_SLICES: usize = 12;
/// Less colour than about this many vivid pixels counts as a grey picture.
const MIN_COLOR_WEIGHT: f64 = 1.5;
/// Pictures are averaged at this size (SAMPLE_SIZE), which costs next to nothing.
pub const SAMPLE_SIZE: u32 = 12;

/// The picture's main colour (RGB 0..1) toned for a wash, or `None`: the heaviest hue group, so a blue-and-orange
/// sunset gives one of them, not grey. `pixels` are RGBA, a row after another.
pub fn vivid_color(pixels: &[[u8; 4]]) -> Option<[f64; 3]> {
    // Per hue slice, then one more for greys: weighted sums of r, g, b, weight.
    let mut groups = [[0.0f64; 4]; HUE_SLICES + 1];
    for &[r, g, b, a] in pixels {
        // See-through pixels say nothing about the colour.
        if a < 128 {
            continue;
        }
        let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
        let max = r.max(g).max(b);
        let chroma = max - r.min(g).min(b);
        let (mut group, mut weight) = (HUE_SLICES, 0.05);
        if chroma > 24.0 && max > 40.0 {
            group = (hue(r, g, b, max, chroma) / 360.0 * HUE_SLICES as f64).floor() as usize
                % HUE_SLICES;
            weight = (chroma / 255.0) * (0.4 + 0.6 * max / 255.0);
        }
        let sums = &mut groups[group];
        sums[0] += r * weight;
        sums[1] += g * weight;
        sums[2] += b * weight;
        sums[3] += weight;
    }
    // A slice and its neighbours together, so a hue split across two counts whole.
    let around = |index: usize| {
        [HUE_SLICES - 1, 0, 1]
            .iter()
            .map(|step| groups[(index + step) % HUE_SLICES][3])
            .sum::<f64>()
    };
    let mut best = HUE_SLICES;
    for (index, sums) in groups.iter().enumerate().take(HUE_SLICES) {
        if sums[3] > 0.0 && (best == HUE_SLICES || around(index) > around(best)) {
            best = index;
        }
    }
    // Mostly grey: a grey wash then, kept dark.
    if best != HUE_SLICES && groups[best][3] < MIN_COLOR_WEIGHT {
        best = HUE_SLICES;
    }
    let [r, g, b, total] = groups[best];
    if total <= 0.0 {
        return None;
    }
    let color = [r / total, g / total, b / total];
    let peak = color.iter().copied().fold(1.0, f64::max);
    let low = color.iter().copied().fold(f64::INFINITY, f64::min);
    // Vivid pictures wash bright; grey ones stay dark, so white text reads.
    let saturation = (peak - low) / peak;
    let brightness = 0.35 + 0.45 * (saturation * 2.0).min(1.0);
    Some(color.map(|channel| channel / peak * brightness))
}

/// Hue in degrees of an RGB colour with the given max and chroma.
fn hue(r: f64, g: f64, b: f64, max: f64, chroma: f64) -> f64 {
    let h = if max == r {
        ((g - b) / chroma) % 6.0
    } else if max == g {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    (h * 60.0 + 360.0) % 360.0
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    fn record(artist: &str, duration: Option<f64>, synced: bool) -> Record {
        Record {
            artist_name: Some(artist.into()),
            synced_lyrics: synced.then(|| "[00:01.00] la".into()),
            plain_lyrics: Some("la".into()),
            instrumental: None,
            duration,
        }
    }

    fn query() -> TrackQuery {
        TrackQuery {
            title: "Paper Sky".into(),
            artist: "Lumen Coast".into(),
            album: "Tides".into(),
            length_s: 216.0,
        }
    }

    /// The network as a list of answers, in the order they are asked for; what was asked kept.
    struct Fake {
        answers: VecDeque<Result<Answer, String>>,
        asked: Vec<String>,
        slept: Vec<Duration>,
    }

    impl Fake {
        fn new(answers: Vec<Result<Answer, String>>) -> Self {
            Self {
                answers: answers.into(),
                asked: Vec::new(),
                slept: Vec::new(),
            }
        }
    }

    impl Web for Fake {
        fn get(&mut self, url: &str) -> Result<Answer, String> {
            self.asked.push(url.to_owned());
            self.answers.pop_front().unwrap_or(Err("none left".into()))
        }
        fn sleep(&mut self, wait: Duration) {
            self.slept.push(wait);
        }
    }

    fn ok(body: &str) -> Result<Answer, String> {
        Ok(Answer {
            status: 200,
            body: body.into(),
            retry_after: None,
        })
    }

    fn status(code: u16, retry_after: Option<u64>) -> Result<Answer, String> {
        Ok(Answer {
            status: code,
            body: String::new(),
            retry_after,
        })
    }

    fn cache() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "isle-windows-lyrics-{}-{}",
            std::process::id(),
            fnv1a(&format!("{:?}", std::thread::current().id()))
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_exact_match_is_asked_first_and_kept() {
        let dir = cache();
        let mut web = Fake::new(vec![ok(
            r#"{"artistName":"Lumen Coast","syncedLyrics":"[00:01.00]Hello\n[00:02.50]World","plainLyrics":"Hello","duration":216}"#,
        )]);
        let lyrics = fetch(&query(), false, &dir, &mut web);
        assert_eq!(lyrics.status, Status::Synced);
        assert_eq!(lyrics.lines.len(), 2);
        assert_eq!(
            web.asked[0],
            "https://lrclib.net/api/get?track_name=Paper%20Sky&artist_name=Lumen%20Coast&album_name=Tides&duration=216"
        );
        // Asked once: the second time it comes from the cache.
        let again = fetch(&query(), false, &dir, &mut web);
        assert_eq!((again, web.asked.len()), (lyrics, 1));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_busy_server_is_asked_again_then_the_lookup_says_so() {
        let dir = cache();
        let mut web = Fake::new(vec![
            status(503, Some(30)),
            status(429, None),
            status(503, None),
        ]);
        let lyrics = fetch(&query(), false, &dir, &mut web);
        assert_eq!(lyrics.status, Status::Unavailable);
        assert_eq!(web.slept, [BUSY_WAIT_MAX, Duration::from_secs(2)]);
        // Failures are never kept.
        let mut offline = Fake::new(vec![Err("offline".into())]);
        assert_eq!(
            fetch(&query(), false, &dir, &mut offline).status,
            Status::Error
        );
        assert!(!dir.join("lyrics").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn netease_is_asked_when_lrclib_has_none_and_settings_allow() {
        let dir = cache();
        let mut web = Fake::new(vec![
            status(404, None),
            ok("[]"),
            ok(
                r#"{"result":{"songs":[{"id":7,"name":"Paper Sky","artists":[{"name":"Lumen Coast"}],"duration":216000}]}}"#,
            ),
            ok(r#"{"lrc":{"lyric":"[00:00.000] 作词 : A\n[00:01.500]Words"}}"#),
        ]);
        let lyrics = fetch(&query(), true, &dir, &mut web);
        assert_eq!(lyrics.status, Status::Synced);
        assert_eq!(lyrics.lines[0].text, "Words");
        assert!(
            web.asked[2]
                .starts_with("https://music.163.com/api/search/get?s=Paper%20Sky%20Lumen%20Coast")
        );
        // Off again, LRCLIB's miss stands.
        let mut none = Fake::new(Vec::new());
        assert_eq!(
            fetch(&query(), false, &dir, &mut none).status,
            Status::NotFound
        );
        assert!(none.asked.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn nothing_without_an_artist_or_longer_than_an_hour_is_looked_up() {
        let mut web = Fake::new(Vec::new());
        let dir = cache();
        let long = TrackQuery {
            length_s: 3.0 * 3600.0,
            ..query()
        };
        assert_eq!(fetch(&long, true, &dir, &mut web).status, Status::NotFound);
        let tab = TrackQuery {
            title: "Instagram".into(),
            artist: String::new(),
            ..query()
        };
        assert_eq!(fetch(&tab, true, &dir, &mut web).status, Status::NotFound);
        assert!(web.asked.is_empty());
    }

    #[test]
    fn matching_is_isled_s() {
        let results = vec![
            record("Someone Else", Some(216.0), true),
            record("Lumen Coast", Some(216.0), false),
        ];
        let best = best_match(results, 216.0, "Lumen Coast", false).unwrap();
        assert_eq!(best.artist_name.as_deref(), Some("Lumen Coast"));
        assert!(
            best_match(
                vec![record("Lumen Coast", Some(198.0), true)],
                216.0,
                "Lumen Coast",
                true
            )
            .is_none()
        );
        assert!(
            best_match(
                vec![record("Lumen Coast", Some(198.0), true)],
                0.0,
                "",
                true
            )
            .is_some()
        );
        let records: Vec<Record> = serde_json::from_str(
            r#"[{"artistName":null,"syncedLyrics":null,"plainLyrics":"la","instrumental":null,"duration":null}]"#,
        )
        .unwrap();
        assert!(has_lyrics(&records[0]));
    }

    #[test]
    fn misses_are_kept_for_a_week() {
        let dir = cache();
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("miss.json");
        fs::write(
            &path,
            serde_json::to_string(&query().status(Status::NotFound)).unwrap(),
        )
        .unwrap();
        assert_eq!(cached(&path).unwrap().status, Status::NotFound);
        let old = std::time::SystemTime::now() - NOT_FOUND_RETRY;
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert!(cached(&path).is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn only_the_newest_are_kept() {
        let dir = cache();
        fs::create_dir_all(&dir).unwrap();
        let now = std::time::SystemTime::now();
        for i in 0..5u64 {
            let path = dir.join(format!("{i}.json"));
            fs::write(&path, "{}").unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(now - Duration::from_secs(100 - i))
                .unwrap();
        }
        prune_newest(&dir, 2);
        let mut left: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["3.json", "4.json"]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn failures_wait_longer_each_time() {
        let waits: Vec<u64> = (0..7).map(|n| retry_delay(n).as_secs()).collect();
        assert_eq!(waits, [30, 60, 120, 240, 480, 600, 600]);
        assert!(Status::Error.is_failure() && !Status::NotFound.is_failure());
    }

    #[test]
    fn the_sung_line_is_found_and_timed() {
        let lines = lrc::parse("[00:05.00]One\n[00:07.00]Two\n[00:09.00]Three");
        let lyrics = Lyrics {
            track: String::new(),
            status: Status::Synced,
            lines,
        };
        let shown = shown_lines(&lyrics);
        // A late first line opens with a pause.
        assert_eq!((shown.len(), shown[0].text.as_str()), (4, ""));
        assert_eq!(line_index_at(&lyrics.lines, 4_999.0), -1);
        assert_eq!(line_index_at(&lyrics.lines, 5_000.0), 0);
        assert_eq!(line_index_at(&lyrics.lines, 8_000.0), 1);
        assert_eq!(line_index_at(&lyrics.lines, 99_000.0), 2);
        assert_eq!(ms_until_line(&lyrics.lines, 0, 6_000.0, 1.0), Some(1_000.0));
        assert_eq!(ms_until_line(&lyrics.lines, -1, 4_000.0, 2.0), Some(500.0));
        assert_eq!(ms_until_line(&lyrics.lines, 2, 9_500.0, 1.0), None);
        assert_eq!(ms_until_line(&lyrics.lines, 0, 6_000.0, 0.0), None);
        assert_eq!(line_opacity(3, 3), 1.0);
        assert_eq!(line_opacity(2, 3), 75.0 / 255.0);
        assert_eq!(line_opacity(4, 3), 150.0 / 255.0);
        assert_eq!(line_opacity(9, 3), 90.0 / 255.0);
        assert_eq!(said(Status::Loading).unwrap().title, "Looking for lyrics");
        assert!(said(Status::Synced).is_none());
    }

    #[test]
    fn the_cover_s_main_colour() {
        // Mostly red with a little blue: red wins, toned.
        let mut pixels = vec![[220u8, 30, 30, 255]; 100];
        pixels.extend(vec![[30u8, 30, 220, 255]; 20]);
        let [r, g, b] = vivid_color(&pixels).unwrap();
        assert!(r > 0.7 && g < 0.2 && b < 0.2, "{r} {g} {b}");
        // Grey stays dark.
        let grey = vivid_color(&[[128u8, 128, 128, 255]; 144]).unwrap();
        assert!(grey.iter().all(|c| *c <= 0.36));
        // Nothing seen through.
        assert!(vivid_color(&[[255u8, 0, 0, 0]; 4]).is_none());
    }
}
