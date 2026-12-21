// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::time::Instant;

/// A song as the player tells it.
#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The cover, as the player gives it (PNG or JPEG bytes), if any.
    pub cover: Option<std::sync::Arc<Vec<u8>>>,
    /// The program playing it (its app id), for its icon.
    pub app: String,
}

/// A title, artist or album is cut to this many characters: more than any of the island's lines shows, and each line
/// is laid out whole before it is ellipsized.
const MOST_CHARS: usize = 1000;

/// A song's title, artist or album as a player says it, at most MOST_CHARS.
pub fn said(words: &str) -> String {
    isle_core::agents::clip(words, MOST_CHARS)
}

/// The fastest a player is taken to play at.
const FASTEST: f64 = 16.0;

/// The speed a player's place moves at, from the `rate` it says: 1 where that is no speed one plays at (none, 0 or
/// less, past FASTEST, not a number). The seekbar and the wait for its next frame come from it.
pub fn rate(said: f64) -> f64 {
    if said > 0.0 && said <= FASTEST {
        said
    } else {
        1.0
    }
}

/// The player's state at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Playing {
    pub song: Song,
    pub playing: bool,
    /// Where it was, and how long it is, in milliseconds; at `at`, moving at `rate` while it plays.
    pub position_ms: f64,
    pub length_ms: f64,
    pub rate: f64,
    pub at: Instant,
}

impl Playing {
    /// Where it is at `now`: on from the sample at its speed while it plays, never past its end.
    pub fn position_at(&self, now: Instant) -> f64 {
        let moved = if self.playing {
            now.saturating_duration_since(self.at).as_secs_f64() * 1000.0 * rate(self.rate)
        } else {
            0.0
        };
        let position = self.position_ms + moved;
        if self.length_ms > 0.0 {
            position.clamp(0.0, self.length_ms)
        } else {
            position.max(0.0)
        }
    }

    /// Whether `other` (read later) says nothing new: the same song, playing or not alike, and its place where this one
    /// has it by then (within a second and a half: players say their place late, and roughly).
    pub fn same_as(&self, other: &Playing) -> bool {
        self.song == other.song
            && self.playing == other.playing
            && self.length_ms == other.length_ms
            && self.rate == other.rate
            && (self.position_at(other.at) - other.position_ms).abs() < 1500.0
    }

    /// The share played (0 to 1), for the seekbar; 0 with no length.
    pub fn fraction_at(&self, now: Instant) -> f64 {
        if self.length_ms > 0.0 {
            self.position_at(now) / self.length_ms
        } else {
            0.0
        }
    }

    /// The line under the title: "artist — album", or the artist alone, as the GNOME island writes it.
    pub fn subtitle(&self) -> String {
        match (self.song.artist.is_empty(), self.song.album.is_empty()) {
            (false, false) => format!("{} \u{2014} {}", self.song.artist, self.song.album),
            (false, true) => self.song.artist.clone(),
            (true, false) => self.song.album.clone(),
            (true, true) => String::new(),
        }
    }
}

/// "1:46", "−2:31", "1:02:03": a time as the seekbar shows it (playback.js and format.js's duration).
pub fn next_change_ms(playing: &Playing, now: Instant, track: Option<f64>) -> Option<f64> {
    if !playing.playing {
        return None;
    }
    let position = playing.position_at(now);
    if playing.length_ms > 0.0 && position >= playing.length_ms {
        return None;
    }
    let mut wait = 1000.0 - position.rem_euclid(1000.0);
    if playing.length_ms > 0.0 {
        let left = (playing.length_ms - position).max(0.0);
        let turn = left.rem_euclid(1000.0);
        if turn > 0.0 {
            wait = wait.min(turn);
        }
        if let Some(track) = track.filter(|t| *t >= 1.0) {
            let per_pixel = playing.length_ms / track;
            let filled = position / per_pixel;
            wait = wait.min((filled.floor() + 1.0 - filled) * per_pixel);
        }
    }
    Some((wait / rate(playing.rate)).clamp(1.0, 1000.0))
}

/// A song's time left as players show it: whole seconds to go, so "−0:00" only once it has ended (GNOME's
/// `songTimes`).
pub fn left(ms: f64) -> String {
    duration((ms.max(0.0) / 1000.0).ceil() * 1000.0)
}

pub fn duration(ms: f64) -> String {
    let total = (ms.max(0.0) / 1000.0).floor() as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// A new song's alert waits at most this long for the song's cover, which a player often gives a moment after the
/// title.
pub const COVER_WAIT: std::time::Duration = std::time::Duration::from_millis(400);

/// What a new song's alert leads with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SongLead {
    /// The new song's own cover.
    Cover,
    /// Its player's logo: the song has no cover, even after COVER_WAIT.
    Logo,
    /// Not yet: its cover may still come.
    Wait,
}

/// What a new song's alert leads with, `has_cover` whether the song's cover is in and `waited` how long since the song
/// came: its own cover as soon as it is there, its player's logo once COVER_WAIT is up without one.
pub fn song_lead(has_cover: bool, waited: std::time::Duration) -> SongLead {
    if has_cover {
        SongLead::Cover
    } else if waited >= COVER_WAIT {
        SongLead::Logo
    } else {
        SongLead::Wait
    }
}

/// A player is read once more this long after it last said something changed: players say a change in steps (the
/// title, then the cover, then that it plays), and the last step can come with no word of its own, or be read before
/// the player has it in place.
pub const SETTLE_AGAIN: std::time::Duration = std::time::Duration::from_millis(1000);

/// When that one more read is due: once, SETTLE_AGAIN after the last change a player told of.
#[derive(Debug, Default)]
pub struct Settle {
    due: Option<Instant>,
}

impl Settle {
    /// A player told of a change at `now`.
    pub fn told(&mut self, now: Instant) {
        self.due = Some(now + SETTLE_AGAIN);
    }

    /// How long until the read is due; none with none to make.
    pub fn wait(&self, now: Instant) -> Option<std::time::Duration> {
        self.due.map(|due| due.saturating_duration_since(now))
    }

    /// The read made: none due until the next change.
    pub fn done(&mut self) {
        self.due = None;
    }
}

/// How long to wait before asking Windows for its players again after it gave none (just after sign-in its media
/// service may not be up yet): a second, doubling to half a minute at most.
pub fn players_again(tries: u32) -> std::time::Duration {
    std::time::Duration::from_secs(1u64 << tries.min(5)).min(std::time::Duration::from_secs(30))
}

/// The program file a player's app id names ("Spotify.exe"): Windows gives that for a desktop program that set no
/// app id of its own, and the apps folder knows no app by it. None for an app id ("Spotify.Spotify", "MSEdge",
/// "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic") or a full path (which names its icon as it is).
pub fn program_of(app: &str) -> Option<&str> {
    let lower = app.to_ascii_lowercase();
    (lower.len() > ".exe".len() && lower.ends_with(".exe") && !app.contains(['\\', '/', '!', ':']))
        .then_some(app)
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_new_song_s_alert_waits_briefly_for_its_own_cover() {
        // Its cover in: at once.
        assert_eq!(song_lead(true, Duration::ZERO), SongLead::Cover);
        // Not yet: it waits, up to COVER_WAIT.
        assert_eq!(song_lead(false, Duration::ZERO), SongLead::Wait);
        assert_eq!(song_lead(false, Duration::from_millis(399)), SongLead::Wait);
        // The cover coming while it waits: the cover.
        assert_eq!(song_lead(true, Duration::from_millis(250)), SongLead::Cover);
        // None by then: the player's logo, never the plain sign.
        assert_eq!(song_lead(false, COVER_WAIT), SongLead::Logo);
    }

    use super::*;
    use std::time::Duration;

    fn song() -> Playing {
        Playing {
            song: Song {
                title: "Bohemian Rhapsody".into(),
                artist: "Queen".into(),
                album: "A Night at the Opera".into(),
                cover: None,
                app: String::new(),
            },
            playing: true,
            position_ms: 60_000.0,
            length_ms: 354_000.0,
            rate: 1.0,
            at: Instant::now(),
        }
    }

    #[test]
    fn a_player_is_read_once_more_after_its_last_change() {
        let start = Instant::now();
        let mut settle = Settle::default();
        // Nothing told: nothing to wait for.
        assert_eq!(settle.wait(start), None);
        settle.told(start);
        assert_eq!(settle.wait(start), Some(SETTLE_AGAIN));
        // Another change meanwhile: from that one.
        let later = start + Duration::from_millis(600);
        settle.told(later);
        assert_eq!(
            settle.wait(start + SETTLE_AGAIN),
            Some(Duration::from_millis(600))
        );
        // Made once, then none until the next change.
        settle.done();
        assert_eq!(settle.wait(later + SETTLE_AGAIN), None);
        settle.told(later + SETTLE_AGAIN);
        assert_eq!(settle.wait(later + SETTLE_AGAIN), Some(SETTLE_AGAIN));
    }

    #[test]
    fn windows_is_asked_for_its_players_again_sooner_then_less_often() {
        assert_eq!(players_again(0), Duration::from_secs(1));
        assert_eq!(players_again(1), Duration::from_secs(2));
        assert_eq!(players_again(4), Duration::from_secs(16));
        assert_eq!(players_again(5), Duration::from_secs(30));
        assert_eq!(players_again(u32::MAX), Duration::from_secs(30));
    }

    #[test]
    fn a_desktop_program_s_player_is_named_by_its_file() {
        assert_eq!(program_of("Spotify.exe"), Some("Spotify.exe"));
        assert_eq!(program_of("foobar2000.EXE"), Some("foobar2000.EXE"));
        for app in [
            "",
            ".exe",
            "Spotify.Spotify",
            "MSEdge",
            "Chrome",
            "Chrome._crx_abcdef",
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
            r"C:\Program Files\VideoLAN\VLC\vlc.exe",
            "308046B0AF4A39CB",
        ] {
            assert_eq!(program_of(app), None, "{app}");
        }
    }

    #[test]
    fn a_players_words_are_cut_where_they_come_in() {
        assert_eq!(said("Bohemian Rhapsody"), "Bohemian Rhapsody");
        let huge = "e\u{301}\u{1F3B5}".repeat(50_000);
        let title = said(&huge);
        assert!(title.chars().count() <= MOST_CHARS);
        assert!(huge.starts_with(title.trim_end_matches('\u{2026}')));
    }

    #[test]
    fn the_player_is_drawn_again_only_as_what_it_shows_changes() {
        let mut playing = song();
        let now = playing.at;
        // 60.000 s in, 294 s left: the next second turns over in a second; a 354 px seekbar fills a pixel a
        // second too.
        assert_eq!(next_change_ms(&playing, now, None), Some(1000.0));
        playing.position_ms = 60_400.0;
        // 600 ms to 61 s, and to 293 s left.
        assert_eq!(next_change_ms(&playing, now, None), Some(600.0));
        // A song 354.5 s long: its time left turns over first, in 100 ms.
        playing.length_ms = 354_500.0;
        assert!((next_change_ms(&playing, now, None).unwrap() - 100.0).abs() < 1e-6);
        playing.length_ms = 354_000.0;
        // A 3540 px seekbar fills a pixel every 100 ms.
        assert!((next_change_ms(&playing, now, Some(3540.0)).unwrap() - 100.0).abs() < 1e-6);
        // Twice as fast, half the wait; paused, none.
        playing.rate = 2.0;
        assert_eq!(next_change_ms(&playing, now, None), Some(300.0));
        playing.playing = false;
        assert_eq!(next_change_ms(&playing, now, None), None);
        // At its end while the player still says it plays (it is held there): nothing shown changes any more.
        playing.playing = true;
        playing.rate = 1.0;
        playing.position_ms = playing.length_ms;
        assert_eq!(next_change_ms(&playing, now, Some(354.0)), None);
        assert_eq!(
            next_change_ms(&playing, now + Duration::from_secs(3), Some(354.0)),
            None
        );
    }

    #[test]
    fn a_rate_no_player_plays_at_moves_it_at_normal_speed() {
        let mut playing = song();
        let now = playing.at + Duration::from_millis(500);
        for said in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 0.0, -2.0, 1e12] {
            playing.rate = said;
            assert_eq!(playing.position_at(now), 60_500.0, "{said}");
            assert!(playing.fraction_at(now).is_finite());
            let wait = next_change_ms(&playing, now, Some(354.0)).unwrap();
            assert!((1.0..=1000.0).contains(&wait), "{said}: {wait}");
        }
        // A speed one plays at is kept.
        playing.rate = 16.0;
        assert_eq!(playing.position_at(now), 68_000.0);
    }

    #[test]
    fn its_place_told_again_is_nothing_new() {
        let before = song();
        let later = before.at + Duration::from_secs(10);
        let told = Playing {
            position_ms: 70_400.0,
            at: later,
            ..song()
        };
        assert!(before.same_as(&told));
        let sought = Playing {
            position_ms: 120_000.0,
            at: later,
            ..song()
        };
        assert!(!before.same_as(&sought));
        let paused = Playing {
            playing: false,
            ..song()
        };
        assert!(!before.same_as(&paused));
    }

    #[test]
    fn it_moves_on_while_it_plays_and_stops_at_its_end() {
        let playing = song();
        let later = playing.at + Duration::from_secs(5);
        assert!((playing.position_at(later) - 65_000.0).abs() < 1.0);
        let paused = Playing {
            playing: false,
            ..song()
        };
        assert_eq!(paused.position_at(later), 60_000.0);
        let faster = Playing {
            rate: 1.5,
            ..song()
        };
        assert!((faster.position_at(later) - 67_500.0).abs() < 1.0);
        assert_eq!(
            playing.position_at(playing.at + Duration::from_secs(1000)),
            354_000.0
        );
    }

    #[test]
    fn as_gnome_writes_it() {
        assert_eq!(song().subtitle(), "Queen \u{2014} A Night at the Opera");
        assert_eq!(duration(106_000.0), "1:46");
        assert_eq!(duration(3_723_000.0), "1:02:03");
        assert_eq!(duration(-5.0), "0:00");
        // Time left: "−0:00" only at the very end.
        assert_eq!(left(500.0), "0:01");
        assert_eq!(left(1_000.0), "0:01");
        assert_eq!(left(1_001.0), "0:02");
        assert_eq!(left(0.0), "0:00");
    }
}
