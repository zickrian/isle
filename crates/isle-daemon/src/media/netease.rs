// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::time::Duration;

use isle_core::lrc::{self, LyricLine};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::lyrics::{LyricsStatus, TrackQuery, USER_AGENT};

const API: &str = "https://music.163.com/api";
const TIMEOUT: Duration = Duration::from_secs(10);
/// The most of an answer that is read: a search of ten songs is about 20 kB, a long song's lyrics less.
const MAX_ANSWER: u64 = 512 * 1024;
/// How far a song's length may differ from the track's, in seconds; with only the title to go by, less.
const DURATION_TOLERANCE: f64 = 3.0;
const TITLE_TOLERANCE: f64 = 2.0;
/// The credits NetEase puts before the words ("作词 : …", "Producer : …") have a name this long at most.
const CREDIT_NAME: usize = 20;

#[derive(Deserialize)]
struct Search {
    code: Option<i64>,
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
struct Answer {
    code: Option<i64>,
    /// "Pure music": a song without words.
    nolyric: Option<bool>,
    lrc: Option<Words>,
}

#[derive(Deserialize)]
struct Words {
    lyric: Option<String>,
}

/// The lyrics NetEase has for the track, `None` for none; an error says why it could not be asked.
/// Blocking.
pub(super) fn lookup(
    query: &TrackQuery,
    title: &str,
    artist: &str,
) -> Result<Option<(LyricsStatus, Vec<LyricLine>)>, String> {
    let terms = format!("{title} {artist}");
    let search: Search = get_json(
        "search/get",
        &[
            ("s", &terms),
            ("type", "1"),
            ("offset", "0"),
            ("limit", "10"),
        ],
    )?;
    accepted("search/get", search.code)?;
    let songs = search.result.map(|found| found.songs).unwrap_or_default();
    let Some(song) = pick(&songs, title, artist, query.length_s) else {
        return Ok(None);
    };
    let id = song.id.to_string();
    let answer: Answer = get_json(
        "song/lyric",
        &[("id", &id), ("lv", "-1"), ("kv", "-1"), ("tv", "-1")],
    )?;
    accepted("song/lyric", answer.code)?;
    Ok(read(&answer))
}

/// An error when NetEase's own `code` turns the request down (too many of them, say), its HTTP status 200 all the
/// same: that is not a song without lyrics.
fn accepted(endpoint: &str, code: Option<i64>) -> Result<(), String> {
    match code {
        None | Some(200) => Ok(()),
        Some(code) => Err(format!("NetEase {endpoint} answered code {code}")),
    }
}

/// GETs `{API}/{endpoint}` and reads at most [`MAX_ANSWER`] of its JSON.
fn get_json<T: DeserializeOwned>(endpoint: &str, params: &[(&str, &str)]) -> Result<T, String> {
    let mut response = crate::http::get(&format!("{API}/{endpoint}"), TIMEOUT)
        .config()
        .user_agent(USER_AGENT)
        .http_status_as_error(false)
        .build()
        .query_pairs(params.iter().copied())
        .call()
        .map_err(|err| format!("could not reach NetEase: {err}"))?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("NetEase {endpoint} answered HTTP {status}"));
    }
    response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER)
        .read_json()
        .map_err(|err| format!("NetEase sent an unreadable {endpoint} answer: {err}"))
}

/// Whether one name holds the other, whatever the case: "Queen" and "Queen & David Bowie".
fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim().to_lowercase(), b.trim().to_lowercase());
    !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
}

/// The song among `songs` that is this track: the same artist and title, its length fitting when both are known; or,
/// the artist written another way, the same title and a length that fits closely. None rather than another song.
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
                same_title(song) && off(song).is_some_and(|off| off <= TITLE_TOLERANCE)
            })
        })
}

/// An answer's lyrics: synced lines, else plain ones, a song without words, or none.
fn read(answer: &Answer) -> Option<(LyricsStatus, Vec<LyricLine>)> {
    if answer.nolyric == Some(true) {
        return Some((LyricsStatus::Instrumental, Vec::new()));
    }
    let text = answer.lrc.as_ref()?.lyric.as_deref()?;
    let synced = without_credits(lrc::parse(text));
    if !synced.is_empty() {
        return Some((LyricsStatus::Synced, synced));
    }
    let plain = without_credits(lrc::plain(text.trim()));
    (plain.iter().any(|line| !line.text.is_empty())).then_some((LyricsStatus::Plain, plain))
}

/// `lines` without the credits NetEase opens them with ("作词 : …", "作曲 : …"), and the empty lines
/// among those.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: u64, name: &str, artist: &str, seconds: f64) -> Song {
        Song {
            id,
            name: Some(name.into()),
            artists: vec![Artist {
                name: Some(artist.into()),
            }],
            duration: Some(seconds * 1000.0),
        }
    }

    /// Asks NetEase itself: `cargo test -p isle-daemon netease -- --ignored`.
    #[test]
    #[ignore = "goes online"]
    fn a_known_song_is_found_online() {
        let query = TrackQuery {
            title: "Bohemian Rhapsody".into(),
            artist: "Queen".into(),
            album: String::new(),
            length_s: 355.0,
        };
        let (status, lines) = lookup(&query, &query.title, &query.artist)
            .unwrap()
            .unwrap();
        assert_eq!(status, LyricsStatus::Synced);
        assert!(lines.len() > 20);
        assert!(!lines[0].text.contains(" : "));
    }

    #[test]
    fn the_same_artist_title_and_length_is_picked() {
        let songs = [
            song(1, "Tidewater (Live)", "Aya Rin", 301.0),
            song(2, "Tidewater", "Aya Rin", 214.0),
            song(3, "Tidewater", "Someone Else", 214.0),
        ];
        assert_eq!(pick(&songs, "Tidewater", "Aya Rin", 215.0).unwrap().id, 2);
    }

    #[test]
    fn an_artist_written_another_way_needs_the_length_to_fit_closely() {
        let songs = [song(1, "Tidewater", "綾凛", 214.0)];
        assert_eq!(pick(&songs, "Tidewater", "Aya Rin", 215.0).unwrap().id, 1);
        assert!(pick(&songs, "Tidewater", "Aya Rin", 219.0).is_none());
        // Without the track's length, only the artist can tell it is the song.
        assert!(pick(&songs, "Tidewater", "Aya Rin", 0.0).is_none());
    }

    #[test]
    fn another_song_by_the_artist_is_never_picked() {
        let songs = [song(1, "Harbor Lights", "Aya Rin", 214.0)];
        assert!(pick(&songs, "Tidewater", "Aya Rin", 214.0).is_none());
        assert!(pick(&songs, "Tidewater", "Aya Rin", 0.0).is_none());
    }

    #[test]
    fn answers_with_nulls_and_extra_fields_parse() {
        let search: Search = serde_json::from_str(
            r#"{"result":{"songs":[{"id":7,"name":null,"artists":[{"name":null,"id":1}],
                "duration":null,"album":{}}],"songCount":1},"code":200}"#,
        )
        .unwrap();
        assert_eq!(search.result.unwrap().songs[0].id, 7);
        let none: Search = serde_json::from_str(r#"{"result":{},"code":200}"#).unwrap();
        assert!(none.result.as_ref().unwrap().songs.is_empty());
        assert!(accepted("search/get", none.code).is_ok());
        // Turned down: an error, never "no lyrics".
        let other: Search = serde_json::from_str(r#"{"code":-460,"msg":"Cheating"}"#).unwrap();
        assert!(accepted("search/get", other.code).is_err());
        // What a changed API might send instead of songs: read as none, not as an error.
        let other: Search = serde_json::from_str("{}").unwrap();
        assert!(accepted("search/get", other.code).is_ok() && other.result.is_none());
    }

    #[test]
    fn credits_before_the_words_are_left_out() {
        let answer: Answer = serde_json::from_str(
            r#"{"lrc":{"version":1,"lyric":"[00:00.000] 作词 : A\n[00:00.025] 作曲 : B\n[00:00.100]\n[00:01.500]Is this the real life\n[00:03.800]Note: this stays"},"code":200}"#,
        )
        .unwrap();
        let (status, lines) = read(&answer).unwrap();
        assert_eq!(status, LyricsStatus::Synced);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 1500);
        assert_eq!(lines[1].text, "Note: this stays");
    }

    #[test]
    fn words_without_times_are_plain_and_none_are_none() {
        let plain: Answer = serde_json::from_str(r#"{"lrc":{"lyric":"la la\nla"}}"#).unwrap();
        assert_eq!(read(&plain).unwrap().0, LyricsStatus::Plain);
        let credits: Answer =
            serde_json::from_str(r#"{"lrc":{"lyric":"[00:00.000] 作词 : A"}}"#).unwrap();
        assert!(read(&credits).is_none());
        let empty: Answer = serde_json::from_str(r#"{"lrc":{"lyric":""}}"#).unwrap();
        assert!(read(&empty).is_none());
        let pure: Answer = serde_json::from_str(r#"{"nolyric":true}"#).unwrap();
        assert_eq!(read(&pure).unwrap().0, LyricsStatus::Instrumental);
    }
}
