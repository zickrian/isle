// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What makes a call, as the GNOME island decides it (gnome-extension/src/callServices.js, and the rules of call.js),
//! with nothing of Windows in it so it is tested on Linux: which apps are made for calls, which are browsers whose
//! tabs may hold one, which call service a window's title names and whether it shows a call under way; when a call
//! begins and ends as apps take and let go of the microphone (`Tracker`); and which window the call is in, as its
//! tab moves between windows (`Follow`).

/// The microphone must be held this long to count: sites open it briefly to ask for permission (START_DELAY_MS).
pub const START_DELAY_MS: i64 = 2000;
/// Held by no call yet known (a browser whose call's page may still come): looked at again this often
/// (NOT_CALL_RECHECK_MS).
pub const NOT_CALL_RECHECK_MS: i64 = 3000;
/// A call outlasts the microphone closing this long, as apps reopen it to switch devices (END_DELAY_MS).
pub const END_DELAY_MS: i64 = 4000;
/// A tab named after a call service only names the call this early on, while it is the call's tab
/// (SERVICE_GRACE_US).
pub const SERVICE_GRACE_MS: i64 = 15_000;
/// A window's title settles this soon after it changes, before the call's window is looked at again (RECHECK_MS).
pub const RECHECK_MS: i64 = 500;
/// A tab moving: its old window stops showing the call and another starts within this long (MOVE_WITHIN_US).
pub const MOVE_WITHIN_MS: i64 = 2000;

/// The Call page's preview of the call's window (pages/call.js): 128 px tall, as wide as the window's shape between 168
/// and 228 (cropping what is wider), 196 while it shows only the app's icon (PREVIEW_HEIGHT, PREVIEW_MIN_WIDTH,
/// PREVIEW_MAX_WIDTH, PLACEHOLDER_WIDTH).
pub const PREVIEW_HEIGHT: f64 = 128.0;
const PREVIEW_MIN_WIDTH: f64 = 168.0;
const PREVIEW_MAX_WIDTH: f64 = 228.0;
const PLACEHOLDER_WIDTH: f64 = 196.0;

/// The preview's width, in CSS pixels, for a window `frame` (its width and height, none while it isn't shown)
/// (GNOME's `_layout`).
pub fn preview_width(frame: Option<(f64, f64)>) -> f64 {
    match frame {
        Some((width, height)) if width > 0.0 && height > 0.0 => (PREVIEW_HEIGHT * width / height)
            .round()
            .clamp(PREVIEW_MIN_WIDTH, PREVIEW_MAX_WIDTH),
        _ => PLACEHOLDER_WIDTH,
    }
}

/// Of a window's frame ([left, top, right, bottom]), the middle part as wide for its height as `aspect`: what fills the
/// preview, as GNOME scales the window to cover it, centred.
pub fn cover(frame: [f64; 4], aspect: f64) -> [f64; 4] {
    let [left, top, right, bottom] = frame;
    let (width, height) = (right - left, bottom - top);
    if width <= 0.0 || height <= 0.0 || aspect <= 0.0 {
        return frame;
    }
    if width / height > aspect {
        let wide = height * aspect;
        let x = left + (width - wide) / 2.0;
        [x, top, x + wide, bottom]
    } else {
        let tall = width / aspect;
        let y = top + (height - tall) / 2.0;
        [left, y, right, y + tall]
    }
}

/// A call service named in window titles, for calls in a browser (SERVICES): its name, the words that name it
/// anywhere, and those that must stand alone (`\bmeet\b`).
struct Service {
    name: &'static str,
    part: &'static [&'static str],
    whole: &'static [&'static str],
}

const SERVICES: [Service; 12] = [
    Service {
        name: "Google Meet",
        part: &["google meet"],
        whole: &["meet"],
    },
    Service {
        name: "WhatsApp",
        part: &["whatsapp"],
        whole: &[],
    },
    Service {
        name: "Telegram",
        part: &["telegram"],
        whole: &[],
    },
    Service {
        name: "Discord",
        part: &["discord"],
        whole: &[],
    },
    Service {
        name: "Zoom",
        part: &["zoom"],
        whole: &[],
    },
    Service {
        name: "Microsoft Teams",
        part: &["microsoft teams"],
        whole: &["teams"],
    },
    Service {
        name: "Jitsi Meet",
        part: &["jitsi"],
        whole: &[],
    },
    Service {
        name: "Slack",
        part: &["slack"],
        whole: &[],
    },
    Service {
        name: "Messenger",
        part: &["messenger"],
        whole: &[],
    },
    Service {
        name: "Signal",
        part: &["signal"],
        whole: &[],
    },
    Service {
        name: "Skype",
        part: &["skype"],
        whole: &[],
    },
    Service {
        name: "Webex",
        part: &["webex"],
        whole: &[],
    },
];

/// A title showing a call under way, not only the service (IN_CALL): these words, or a Meet code ("kgm-mwyq-mge").
const IN_CALL_WORDS: [&str; 6] = ["call", "calling", "meeting", "huddle", "panggilan", "rapat"];

/// Apps made for calls, by their names (CALL_APPS): holding the microphone, they are in one (or recording a voice
/// note). Anything else that holds it (dictation, a voice assistant, a recorder) is the microphone in use, not a call.
const CALL_APPS: [&str; 37] = [
    "discord",
    "vesktop",
    "webcord",
    "legcord",
    "armcord",
    "zoom",
    "slack",
    "teams",
    "skype",
    "telegram",
    "signal",
    "whatsapp",
    "zapzap",
    "whatsie",
    "wasistlos",
    "mumble",
    "teamspeak",
    "jitsi",
    "webex",
    "viber",
    "jami",
    "linphone",
    "org.gnome.calls",
    "ferdium",
    "rambox",
    "beeper",
    "mattermost",
    "rocket.chat",
    "nextcloud",
    "caprine",
    "nheko",
    "neochat",
    "zoiper",
    // Windows' own and Windows-only call apps: Phone Link (a phone's calls on the PC), Messenger, RingCentral, GoTo
    // Meeting.
    "phone link",
    "messenger",
    "ringcentral",
    "goto meeting",
];
/// Those of CALL_APPS that must stand alone (`\belement\b`, `\bwire\b`, `\bdino\b`).
const CALL_APPS_WHOLE: [&str; 4] = ["element", "wire", "dino", "line"];

/// Browsers, whose tabs hold web calls (BROWSERS).
const BROWSERS: [&str; 9] = [
    "chrom",
    "firefox",
    "brave",
    "edge",
    "vivaldi",
    "opera",
    "epiphany",
    "librewolf",
    "zen",
];
/// The web view Windows gives apps to draw pages in (its program "msedgewebview2"): never a browser of its own, its
/// app (the program that started it) is the one holding the microphone.
const WEB_VIEW: &str = "webview";

/// Names a voice engine gives its recording in place of its app's (ENGINE_NAMES).
const ENGINE_NAMES: [&str; 3] = ["webrtc", "voiceengine", "voice engine"];

/// Apps that record rather than call, matched in their names (RECORDERS).
const RECORDERS: [&str; 7] = [
    "obs", "audacity", "tenacity", "recorder", "kooha", "kdenlive", "ardour",
];

/// Windows programs whose file names don't say which app they are, by the name GNOME's lists know the app by.
const EXECUTABLES: [(&str, &str); 7] = [
    ("ts3client_win64", "TeamSpeak"),
    ("ts3client_win32", "TeamSpeak"),
    ("ciscocollabhost", "Webex"),
    ("atmgr", "Webex"),
    ("phoneexperiencehost", "Phone Link"),
    ("g2mcomm", "GoTo Meeting"),
    ("g2mstart", "GoTo Meeting"),
];

/// A letter of a word as a JavaScript `\b` sees it (ASCII letters, digits and `_`).
fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether `word` (lower case) is in `text` (lower case) standing alone: nothing of a word just before or after it.
fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(word_char) && !after.is_some_and(word_char)
    })
}

/// Whether a Meet code ("kgm-mwyq-mge", lower case only, as GNOME's pattern) stands in `text`.
fn has_meet_code(text: &str) -> bool {
    let bytes = text.as_bytes();
    let lower = |b: &u8| b.is_ascii_lowercase();
    (0..bytes.len().saturating_sub(11)).any(|at| {
        let code = &bytes[at..at + 12];
        code[..3].iter().all(lower)
            && code[3] == b'-'
            && code[4..8].iter().all(lower)
            && code[8] == b'-'
            && code[9..].iter().all(lower)
            && !(at > 0 && word_char(bytes[at - 1] as char))
            && !bytes.get(at + 12).is_some_and(|&b| word_char(b as char))
    })
}

/// The call service a window title names ("Google Meet"), or none (`serviceOf`).
pub fn service_of(title: &str) -> Option<&'static str> {
    let title = title.to_lowercase();
    SERVICES
        .iter()
        .find(|service| {
            service.part.iter().any(|part| title.contains(part))
                || service.whole.iter().any(|word| has_word(&title, word))
        })
        .map(|service| service.name)
}

/// Whether a title shows a call under way, not only the service (IN_CALL).
pub fn shows_call(title: &str) -> bool {
    has_meet_code(title) || {
        let title = title.to_lowercase();
        IN_CALL_WORDS.iter().any(|word| has_word(&title, word))
    }
}

/// Whether an app named `name` is made for calls (`isCallApp`).
pub fn is_call_app(name: &str) -> bool {
    let name = name.to_lowercase();
    CALL_APPS.iter().any(|app| name.contains(app))
        || CALL_APPS_WHOLE.iter().any(|word| has_word(&name, word))
}

/// Whether a program named `name` is a browser (BROWSERS), not an app's web view.
pub fn is_browser(name: &str) -> bool {
    let name = name.to_lowercase();
    !name.contains(WEB_VIEW) && BROWSERS.iter().any(|browser| name.contains(browser))
}

/// The browser a program named `name` is (its word in BROWSERS: "chrom", "firefox"…), so a Meet tab in one is no
/// call in another.
pub fn browser_family(name: &str) -> Option<&'static str> {
    let name = name.to_lowercase();
    if name.contains(WEB_VIEW) {
        return None;
    }
    BROWSERS
        .iter()
        .copied()
        .find(|browser| name.contains(browser))
}

/// Whether a recording's name is its voice engine's, not its app's (`isEngineName`).
pub fn is_engine_name(name: &str) -> bool {
    let name = name.to_lowercase();
    ENGINE_NAMES.iter().any(|engine| name.contains(engine))
}

/// Whether a program named `name` records rather than calls (RECORDERS).
pub fn is_recorder(name: &str) -> bool {
    let name = name.to_lowercase();
    RECORDERS.iter().any(|recorder| name.contains(recorder))
}

/// The app a Windows program is, by its file's name without ".exe": the name GNOME's lists know it by where the file
/// doesn't say it (TeamSpeak's "ts3client_win64"), else the file's name itself.
pub fn app_of_program(stem: &str) -> &str {
    EXECUTABLES
        .iter()
        .find(|(program, _)| stem.eq_ignore_ascii_case(program))
        .map(|(_, app)| *app)
        .unwrap_or(stem)
}

/// A window a call may be in, as Windows lists them: most recently used first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub id: isize,
    pub title: String,
    /// In front (as the microphone opened, for `web_call_shown`; now, for `call_window_index`).
    pub focused: bool,
}

/// Whether a browser's `windows` show a web call: one on a call service's page that shows a call under way, or was
/// in front as the microphone opened (`webCallShown`). WhatsApp Web open behind is none.
pub fn web_call_shown(windows: &[Window]) -> bool {
    windows.iter().any(|window| {
        service_of(&window.title).is_some() && (window.focused || shows_call(&window.title))
    })
}

/// Of `windows`, the one a call that just began is in, or none when none names a service (`callWindowIndex`).
/// WhatsApp Web open all day must not take a Meet call: a title showing a call under way comes first, then the
/// window in front, then the most recently used.
pub fn call_window_index(windows: &[Window]) -> Option<usize> {
    let mut best = None;
    let mut best_score = 0;
    for (index, window) in windows.iter().enumerate() {
        if service_of(&window.title).is_none() {
            continue;
        }
        let score =
            1 + if shows_call(&window.title) { 4 } else { 0 } + if window.focused { 2 } else { 0 };
        if score > best_score {
            best = Some(index);
            best_score = score;
        }
    }
    best
}

/// Of the recordings a call could be on (the system's order), the call's `current` one while still there: another
/// app opening the microphone mid-call doesn't take the call over. Else the first (`callStreamOf`).
pub fn call_stream_of<'a>(streams: &[&'a str], current: Option<&str>) -> Option<&'a str> {
    current
        .and_then(|current| streams.iter().copied().find(|s| *s == current))
        .or_else(|| streams.first().copied())
}

/// What the app holding the microphone is to a call: made for calls, a browser (of this family, see
/// `browser_family`), or anything else (dictation, a voice assistant).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKind {
    Call,
    Browser(&'static str),
    Other,
}

/// What a recording is to the call (call.js's `_isCall`): a call's, maybe one (a browser whose call's page may yet
/// show), or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Call,
    Maybe,
    No,
}

/// A recording, first seen: when, and the window then in front (`_held`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Holder {
    pub since: i64,
    pub held_in: isize,
}

/// What a step did to the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Began,
    /// Still on (maybe on another of its app's recordings).
    Kept,
    Ended,
}

/// When a call begins and ends (call.js's `_sync`, `_begin` and `_end`), its times in milliseconds on the caller's
/// clock. The caller steps it whenever the recordings change, and again at `deadline`.
#[derive(Debug, Default)]
pub struct Tracker {
    pub active: bool,
    /// When the call's recording was first seen.
    pub since: i64,
    /// The call's recording, by its key.
    pub stream: Option<String>,
    start_at: Option<i64>,
    end_at: Option<i64>,
    /// The recordings last found to be no call: not asked again until they change (GNOME asks only as they do).
    declined: Option<Vec<String>>,
    holders: Vec<(String, Holder)>,
}

impl Tracker {
    /// The recordings that could be a call's now (`keys`): new ones noted with `now` and the window in `front`, those
    /// gone forgotten.
    pub fn hold(&mut self, keys: &[String], now: i64, front: isize) {
        self.holders.retain(|(key, _)| keys.contains(key));
        for key in keys {
            if !self.holders.iter().any(|(held, _)| held == key) {
                self.holders.push((
                    key.clone(),
                    Holder {
                        since: now,
                        held_in: front,
                    },
                ));
            }
        }
    }

    /// What is known of recording `key`.
    pub fn holder(&self, key: &str) -> Option<Holder> {
        self.holders
            .iter()
            .find(|(held, _)| held == key)
            .map(|(_, holder)| *holder)
    }

    /// One look: `verdicts` of the recordings that could be a call's (in the system's order), `enabled` whether
    /// Settings shows calls. A call begins once one of its recordings has been held long enough, and ends a while
    /// after it is let go (at once, turned off in Settings).
    pub fn step(&mut self, verdicts: &[(String, Verdict)], now: i64, enabled: bool) -> Step {
        let verdicts: &[(String, Verdict)] = if enabled { verdicts } else { &[] };
        if self.active {
            let calls: Vec<&str> = verdicts
                .iter()
                .filter(|(key, verdict)| {
                    Some(key) == self.stream.as_ref() || *verdict == Verdict::Call
                })
                .map(|(key, _)| key.as_str())
                .collect();
            if let Some(stream) = call_stream_of(&calls, self.stream.as_deref()) {
                self.stream = Some(stream.to_owned());
                self.end_at = None;
                return Step::Kept;
            }
            let end = *self
                .end_at
                .get_or_insert(now + if enabled { END_DELAY_MS } else { 0 });
            if now >= end {
                self.end();
                return Step::Ended;
            }
            return Step::Nothing;
        }
        if verdicts.is_empty() {
            self.start_at = None;
            self.declined = None;
            return Step::Nothing;
        }
        let keys: Vec<String> = verdicts.iter().map(|(key, _)| key.clone()).collect();
        if self.declined.as_ref() == Some(&keys) {
            return Step::Nothing;
        }
        self.declined = None;
        let start = *self.start_at.get_or_insert(now + START_DELAY_MS);
        if now < start {
            return Step::Nothing;
        }
        if let Some((key, _)) = verdicts.iter().find(|(_, v)| *v == Verdict::Call) {
            self.active = true;
            self.since = self.holder(key).map(|h| h.since).unwrap_or(now);
            self.stream = Some(key.clone());
            self.start_at = None;
            return Step::Began;
        }
        if verdicts.iter().any(|(_, v)| *v == Verdict::Maybe) {
            self.start_at = Some(now + NOT_CALL_RECHECK_MS);
        } else {
            self.start_at = None;
            self.declined = Some(keys);
        }
        Step::Nothing
    }

    /// When to step again though nothing changed (a call to begin, a look again, a call to end), if ever.
    pub fn deadline(&self) -> Option<i64> {
        match (self.start_at, self.end_at) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn end(&mut self) {
        self.active = false;
        self.since = 0;
        self.stream = None;
        self.start_at = None;
        self.end_at = None;
        self.declined = None;
    }
}

/// Which window the call is in (call.js's `_chooseWindow` and the window and title signals it follows): one titled
/// after a call service, else its app's window in front as it began. A guess gives way to a service's window;
/// switching tabs moves nothing; a tab moved to another window is followed there.
#[derive(Debug, Default)]
pub struct Follow {
    pub window: Option<isize>,
    /// The call service its window named, kept for the whole call.
    pub service: Option<&'static str>,
    since: i64,
    /// When the call's window last stopped showing the call: closed, or another tab in front.
    lost_at: Option<i64>,
    /// Each window's title during the call: the service it came to name, and when (`_watched`).
    gained: Vec<(isize, Option<&'static str>, i64)>,
    /// The call's window is a guess made as its own closed, until this time unless its tab shows where it went.
    stand_in_until: Option<i64>,
    /// Whether the call's window's title names its service.
    named: bool,
}

impl Follow {
    /// A call began at `since`: nothing known of its window yet.
    pub fn begin(since: i64) -> Self {
        Self {
            since,
            ..Self::default()
        }
    }

    fn arrived(&self, window: &Window, current: Option<isize>) -> bool {
        let Some(lost) = self.lost_at else {
            return false;
        };
        Some(window.id) != current
            && self.service.is_some()
            && self.gained.iter().any(|(id, gained, at)| {
                *id == window.id && *gained == self.service && (at - lost).abs() <= MOVE_WITHIN_MS
            })
            && service_of(&window.title) == self.service
    }

    fn stand_in(&self, now: i64) -> bool {
        self.stand_in_until.is_some_and(|until| now < until)
    }

    /// The window the call is in, of its app's `windows` (most recently used first), but `leaving` (closing).
    pub fn choose(
        &mut self,
        windows: &[Window],
        leaving: Option<isize>,
        now: i64,
    ) -> Option<isize> {
        let usable: Vec<&Window> = windows.iter().filter(|w| Some(w.id) != leaving).collect();
        let current = self
            .window
            .filter(|id| usable.iter().any(|w| w.id == *id))
            .and_then(|id| usable.iter().find(|w| w.id == id).copied());
        let current_id = current.map(|w| w.id);
        if let (Some(current), Some(service)) = (current, self.service) {
            // A stand-in picked as the call's window closed gives way to the window its tab really went to.
            let left = service_of(&current.title) != Some(service) || self.stand_in(now);
            let moved = if left {
                usable.iter().find(|w| self.arrived(w, current_id))
            } else {
                None
            };
            if moved.is_some() {
                self.stand_in_until = None;
            }
            return Some(moved.map(|w| w.id).unwrap_or(current.id));
        }
        // A known call keeps its service: the window its tab just went to, else one showing it.
        if self.service.is_some()
            && let Some(went) = usable.iter().find(|w| self.arrived(w, current_id))
        {
            return Some(went.id);
        }
        let named = match self.service {
            Some(service) => usable
                .iter()
                .find(|w| service_of(&w.title) == Some(service))
                .copied(),
            None => {
                let listed: Vec<Window> = usable.iter().map(|w| (*w).clone()).collect();
                call_window_index(&listed).map(|index| usable[index])
            }
        };
        if let Some(named) = named {
            if self.service.is_none() {
                self.service = service_of(&named.title);
            }
            return Some(named.id);
        }
        current_id
            .or_else(|| usable.iter().find(|w| w.focused).map(|w| w.id))
            .or_else(|| usable.first().map(|w| w.id))
    }

    /// A window closed: what its titles said is forgotten.
    pub fn forget(&mut self, id: isize) {
        self.gained.retain(|(window, ..)| *window != id);
    }

    /// The call is in `window` from now on (titled `title`).
    pub fn set(&mut self, window: Option<isize>, title: &str) {
        if window == self.window {
            return;
        }
        self.window = window;
        self.named = self.service.is_some() && service_of(title) == self.service;
    }

    /// A window's title changed to `title`: noted, and whether the call's window should be looked at again soon
    /// (RECHECK_MS from now).
    pub fn retitled(&mut self, id: isize, title: &str, now: i64) -> bool {
        let names = service_of(title);
        match self.gained.iter_mut().find(|(window, ..)| *window == id) {
            Some(entry) => *entry = (id, names, now),
            None => self.gained.push((id, names, now)),
        }
        if Some(id) != self.window {
            // Only a title naming the call's service can move it; others' (a terminal's spinner) can't.
            return names.is_some() && names == self.service;
        }
        // The call's tab came to the front: now the window is known for sure.
        if now - self.since < SERVICE_GRACE_MS && self.service.is_none() {
            self.service = names;
        }
        let named = self.service.is_some() && names == self.service;
        // Its tab leaving: the moment a window gaining it must come close to.
        if self.named && !named {
            self.lost_at = Some(now);
        }
        self.named = named;
        self.service.is_some()
    }

    /// The call's window closed: another showing the call (`windows` without it), a stand-in for as long as a tab's
    /// move can still come.
    pub fn closed(&mut self, windows: &[Window], now: i64) -> Option<isize> {
        let leaving = self.window;
        self.lost_at = Some(now);
        self.gained.retain(|(id, ..)| Some(*id) != leaving);
        let next = self.choose(windows, leaving, now);
        let moved_here = next.is_some_and(|next| {
            self.gained.iter().any(|(id, gained, at)| {
                *id == next && *gained == self.service && (at - now).abs() <= MOVE_WITHIN_MS
            })
        });
        self.stand_in_until = (next.is_some() && self.service.is_some() && !moved_here)
            .then_some(now + MOVE_WITHIN_MS);
        let title = next
            .and_then(|id| windows.iter().find(|w| w.id == id))
            .map(|w| w.title.as_str())
            .unwrap_or_default();
        self.window = None;
        self.set(next, title);
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: isize, title: &str, focused: bool) -> Window {
        Window {
            id,
            title: title.to_owned(),
            focused,
        }
    }

    #[test]
    fn the_preview_takes_the_window_s_shape_within_its_bounds() {
        // A wide window: as wide as it may be; a square one, the narrowest; none, the icon's width.
        assert_eq!(preview_width(Some((1920.0, 1080.0))), 228.0);
        assert_eq!(preview_width(Some((800.0, 800.0))), 168.0);
        assert_eq!(preview_width(Some((1200.0, 800.0))), 192.0);
        assert_eq!(preview_width(None), 196.0);
    }

    #[test]
    fn the_window_is_cropped_to_the_preview_from_its_middle() {
        assert_eq!(
            cover([0.0, 0.0, 400.0, 100.0], 2.0),
            [100.0, 0.0, 300.0, 100.0]
        );
        assert_eq!(
            cover([10.0, 0.0, 110.0, 400.0], 1.0),
            [10.0, 150.0, 110.0, 250.0]
        );
        assert_eq!(cover([0.0, 0.0, 0.0, 0.0], 1.0), [0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn services_by_their_titles() {
        assert_eq!(service_of("Meet - kgm-mwyq-mge"), Some("Google Meet"));
        assert_eq!(service_of("Google Meet"), Some("Google Meet"));
        // "meet" only as a word of its own: "meeting" names no service.
        assert_eq!(service_of("Weekly meeting notes"), None);
        assert_eq!(service_of("(3) WhatsApp"), Some("WhatsApp"));
        assert_eq!(
            service_of("Chat | Microsoft Teams"),
            Some("Microsoft Teams")
        );
        assert_eq!(service_of("ms-teams"), Some("Microsoft Teams"));
        assert_eq!(service_of("steams"), None);
        assert_eq!(service_of("Notes - Editor"), None);
    }

    #[test]
    fn a_call_under_way_by_its_title() {
        assert!(shows_call("Meet - kgm-mwyq-mge"));
        assert!(shows_call("Huddle with Ana"));
        assert!(shows_call("Rapat mingguan"));
        assert!(!shows_call("Meet - KGM-MWYQ-MGE"));
        assert!(!shows_call("Google Meet"));
        assert!(!shows_call("recall"));
    }

    #[test]
    fn call_apps_browsers_and_recorders() {
        for app in [
            "Discord",
            "ms-teams",
            "Zoom",
            "WhatsApp.Root",
            "Telegram",
            "Element",
            "Rocket.Chat",
            "TeamSpeak",
        ] {
            assert!(is_call_app(app), "{app}");
        }
        assert!(is_call_app(app_of_program("ts3client_win64")));
        assert!(is_call_app(app_of_program("CiscoCollabHost")));
        for program in [
            "PhoneExperienceHost",
            "Messenger",
            "LINE",
            "RingCentral",
            "g2mcomm",
        ] {
            assert!(is_call_app(app_of_program(program)), "{program}");
        }
        // LINE alone, not inside another word.
        assert!(!is_call_app("Outline") && !is_call_app("Timeline"));
        assert!(!is_call_app("elements"));
        assert!(!is_call_app("notepad"));
        assert!(!is_call_app("chrome"));
        assert!(is_browser("chrome") && is_browser("msedge") && is_browser("firefox"));
        // An app's web view is never a browser: its app decides.
        assert!(!is_browser("msedgewebview2"));
        assert_eq!(browser_family("msedgewebview2"), None);
        assert_eq!(browser_family("chrome"), Some("chrom"));
        assert!(is_engine_name("WEBRTC VoiceEngine"));
        assert!(is_recorder("obs64") && is_recorder("SoundRecorder"));
        assert!(!is_recorder("Discord"));
    }

    #[test]
    fn a_web_call_needs_its_page_in_view() {
        // WhatsApp Web open behind, not in front as the microphone opened: no call.
        assert!(!web_call_shown(&[window(1, "WhatsApp", false)]));
        assert!(web_call_shown(&[window(1, "WhatsApp", true)]));
        assert!(web_call_shown(&[
            window(1, "WhatsApp", false),
            window(2, "Meet - kgm-mwyq-mge", false),
        ]));
        assert!(!web_call_shown(&[window(1, "Docs", true)]));
    }

    #[test]
    fn the_call_s_window_over_one_open_all_day() {
        let windows = [
            window(1, "(2) WhatsApp", true),
            window(2, "Meet - kgm-mwyq-mge", false),
            window(3, "Docs", false),
        ];
        assert_eq!(call_window_index(&windows), Some(1));
        assert_eq!(call_window_index(&[window(3, "Docs", true)]), None);
    }

    #[test]
    fn the_call_keeps_its_recording() {
        assert_eq!(call_stream_of(&["a", "b"], Some("b")), Some("b"));
        assert_eq!(call_stream_of(&["a", "b"], Some("c")), Some("a"));
        assert_eq!(call_stream_of(&[], Some("c")), None);
    }

    fn keys(verdicts: &[(String, Verdict)]) -> Vec<String> {
        verdicts.iter().map(|(k, _)| k.clone()).collect()
    }

    #[test]
    fn a_call_begins_after_the_delay_and_ends_after_its_own() {
        let mut tracker = Tracker::default();
        let call = vec![("s1".to_owned(), Verdict::Call)];
        tracker.hold(&keys(&call), 1000, 7);
        assert_eq!(tracker.step(&call, 1000, true), Step::Nothing);
        assert_eq!(tracker.deadline(), Some(1000 + START_DELAY_MS));
        assert_eq!(tracker.step(&call, 2000, true), Step::Nothing);
        assert_eq!(tracker.step(&call, 3000, true), Step::Began);
        // Its length counts from when the microphone was first held.
        assert_eq!(tracker.since, 1000);
        assert_eq!(tracker.holder("s1").map(|h| h.held_in), Some(7));
        // Let go: it lasts END_DELAY_MS more, unless it comes back.
        tracker.hold(&[], 5000, 0);
        assert_eq!(tracker.step(&[], 5000, true), Step::Nothing);
        assert_eq!(tracker.deadline(), Some(5000 + END_DELAY_MS));
        tracker.hold(&keys(&call), 6000, 0);
        assert_eq!(tracker.step(&call, 6000, true), Step::Kept);
        assert_eq!(tracker.step(&[], 7000, true), Step::Nothing);
        assert_eq!(tracker.step(&[], 7000 + END_DELAY_MS, true), Step::Ended);
        assert!(!tracker.active);
        assert_eq!(tracker.deadline(), None);
    }

    #[test]
    fn a_brief_hold_is_no_call() {
        let mut tracker = Tracker::default();
        let call = vec![("s1".to_owned(), Verdict::Call)];
        tracker.step(&call, 0, true);
        assert_eq!(tracker.step(&[], 1000, true), Step::Nothing);
        assert_eq!(tracker.deadline(), None);
    }

    #[test]
    fn a_maybe_is_looked_at_again_and_a_no_is_not() {
        let mut tracker = Tracker::default();
        let maybe = vec![("b".to_owned(), Verdict::Maybe)];
        tracker.step(&maybe, 0, true);
        assert_eq!(tracker.step(&maybe, START_DELAY_MS, true), Step::Nothing);
        assert_eq!(
            tracker.deadline(),
            Some(START_DELAY_MS + NOT_CALL_RECHECK_MS)
        );
        let no = vec![("d".to_owned(), Verdict::No)];
        let mut tracker = Tracker::default();
        tracker.step(&no, 0, true);
        tracker.step(&no, START_DELAY_MS, true);
        assert_eq!(tracker.deadline(), None);
        // The same recordings again: not looked at again.
        assert_eq!(tracker.step(&no, 10_000, true), Step::Nothing);
        assert_eq!(tracker.deadline(), None);
    }

    #[test]
    fn another_app_mid_call_doesn_t_take_it_over() {
        let mut tracker = Tracker::default();
        let one = vec![("s1".to_owned(), Verdict::Call)];
        tracker.step(&one, 0, true);
        tracker.step(&one, START_DELAY_MS, true);
        let both = vec![
            ("s2".to_owned(), Verdict::Call),
            ("s1".to_owned(), Verdict::Call),
        ];
        assert_eq!(tracker.step(&both, 5000, true), Step::Kept);
        assert_eq!(tracker.stream.as_deref(), Some("s1"));
    }

    #[test]
    fn turned_off_a_call_ends_at_once() {
        let mut tracker = Tracker::default();
        let one = vec![("s1".to_owned(), Verdict::Call)];
        tracker.step(&one, 0, true);
        tracker.step(&one, START_DELAY_MS, true);
        assert_eq!(tracker.step(&one, 5000, false), Step::Ended);
        assert_eq!(tracker.step(&one, 6000, false), Step::Nothing);
        assert_eq!(tracker.deadline(), None);
    }

    #[test]
    fn a_new_call_takes_the_window_showing_it() {
        let windows = [
            window(1, "(2) WhatsApp", false),
            window(2, "Meet - kgm-mwyq-mge", false),
        ];
        let mut follow = Follow::begin(0);
        let chosen = follow.choose(&windows, None, 0);
        assert_eq!(chosen, Some(2));
        assert_eq!(follow.service, Some("Google Meet"));
        follow.set(chosen, &windows[1].title);
        // Another tab in front of the call's: the window stays the call's.
        let windows = [window(1, "(2) WhatsApp", false), window(2, "Inbox", false)];
        assert!(follow.retitled(2, "Inbox", 5000));
        assert_eq!(follow.choose(&windows, None, 5500), Some(2));
    }

    #[test]
    fn a_tab_moved_to_its_own_window_is_followed() {
        let mut follow = Follow::begin(0);
        let before = [window(2, "Meet - kgm-mwyq-mge", false)];
        let chosen = follow.choose(&before, None, 0);
        follow.set(chosen, &before[0].title);
        // The tab leaves window 2 (another tab in front there) and window 3 comes with it.
        follow.retitled(2, "Inbox", 20_000);
        assert!(follow.retitled(3, "Meet - kgm-mwyq-mge", 20_400));
        let after = [
            window(3, "Meet - kgm-mwyq-mge", true),
            window(2, "Inbox", false),
        ];
        assert_eq!(follow.choose(&after, None, 20_900), Some(3));
        // Another Meet page opened much later is no move.
        let mut follow = Follow::begin(0);
        let chosen = follow.choose(&before, None, 0);
        follow.set(chosen, &before[0].title);
        follow.retitled(2, "Inbox", 20_000);
        follow.retitled(3, "Meet - kgm-mwyq-mge", 40_000);
        assert_eq!(follow.choose(&after, None, 40_500), Some(2));
    }

    #[test]
    fn a_closed_window_gives_way_to_where_its_tab_went() {
        let mut follow = Follow::begin(0);
        let before = [
            window(2, "Meet - kgm-mwyq-mge", false),
            window(4, "Inbox", false),
        ];
        let chosen = follow.choose(&before, None, 0);
        follow.set(chosen, &before[0].title);
        // Window 2 closes: no window shows the call yet, so the browser's other window stands in.
        let left = [window(4, "Inbox", false)];
        assert_eq!(follow.closed(&left, 30_000), Some(4));
        // Its tab shows up in a new window a moment later: the call goes there.
        assert!(follow.retitled(5, "Meet - kgm-mwyq-mge", 30_500));
        let now = [
            window(5, "Meet - kgm-mwyq-mge", true),
            window(4, "Inbox", false),
        ];
        assert_eq!(follow.choose(&now, None, 31_000), Some(5));
    }

    #[test]
    fn a_call_app_without_a_service_window_keeps_its_front_one() {
        let mut follow = Follow::begin(0);
        let windows = [window(8, "Friends", false), window(9, "Settings", true)];
        assert_eq!(follow.choose(&windows, None, 0), Some(9));
        assert_eq!(follow.service, None);
        assert_eq!(follow.choose(&[], None, 0), None);
    }
}
