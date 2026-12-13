// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! What the assistant can do on this Windows desktop beyond Isle's own pages and the user's files: apps, windows,
//! what loads the computer, Windows' own switches, and the commands it may run once the user says so. Here is what
//! each is called, how the AI is told of it, and the sums (which window goes where, which name is meant, which look
//! and which command is allowed); the calls to Windows are `win/desk`. Platform-free, tested on Linux.
//!
//! Nothing here or there goes through a shell: a look (`check`) is a word Isle answers itself or one of a few
//! Windows programs in exactly the shapes listed, and a command (`run`) is winget for one named package or one of
//! three power actions, each shown to the user first.

use serde_json::Value;

/// The action kinds `win::desk::act` runs: done at once, each telling whether it worked. A `volume` that names an
/// output or the microphone is its too (see `takes`).
pub const ACTIONS: &[&str] = &[
    "open_app",
    "close_app",
    "window",
    "arrange",
    "play_music",
    "chrome_profile",
    "dark_mode",
    "wifi",
    "bluetooth",
    "brightness",
    "power_mode",
    "night_light",
    "dnd",
    "terminal",
];

/// The kinds that only look, for the AI: `win::desk::tool` answers each with text.
pub const TOOLS: &[&str] = &["find_apps", "top_processes", "chrome_profiles", "check"];

/// The `volume` commands that are the desk's: which device plays, and the microphone. Its level and mute are Isle's.
const SOUND_COMMANDS: [&str; 3] = ["output", "mic_mute", "mic_unmute"];

/// Whether `action` is one `win::desk::act` runs: one of `ACTIONS`, or a `volume` with one of `SOUND_COMMANDS`.
pub fn takes(action: &Value) -> bool {
    let kind = action["type"].as_str().unwrap_or_default();
    ACTIONS.contains(&kind)
        || (kind == "volume"
            && action["command"]
                .as_str()
                .is_some_and(|command| SOUND_COMMANDS.contains(&command)))
}

/// Their lines in the AI's job (`ai::instructions`), one "- kind {fields}: what it does" each, as the others are.
pub const INSTRUCTIONS: &str = "\
- open_app {app}: launch an installed app by its name, as the Start menu lists it; close_app {app}: ask an open \
app to close, as its X does (it may ask the user to save first)\n\
- window {command: focus | close | minimize | maximize | unmaximize | left | right | top | bottom | top_left | \
top_right | bottom_left | bottom_right | center, title, app}: the window in front (\"tutup jendela ini\"); with \
title, the open window whose title contains it (\"tutup YouTube\" closes that window, not the whole browser); with \
app, that app's. left, right and the rest put it on that part of the screen (\"taruh vscode di kanan\"). Windows has \
no full screen every app obeys: use maximize\n\
- arrange {layout: halves | rows | quarters | thirds | grid, apps}: tile open windows next to each other over the \
whole screen: halves two side by side (\"split 50 50\"), rows one above the other, quarters four in a 2×2 grid, \
thirds three columns, grid whatever fits their number. apps names the apps to lay out, in order (left to right, top \
to bottom): one window each, or every window of a single app (\"tata 4 chrome jadi 4 kotak\" is quarters with apps \
[\"Google Chrome\"]; \"chrome kiri vscode kanan\" is halves with apps [\"Google Chrome\", \"Visual Studio \
Code\"]); without apps, the windows in front. Use it instead of several window actions\n\
- arrange {mode: extend | duplicate | internal | external}: how a second display or projector is used, as Win+P\n\
- play_music {query, uri}: play a song, album, artist or playlist on Spotify. query names it (\"Akad Payung \
Teduh\"); for uri, search the web for its open.spotify.com link and give it only when found there, never made up. \
Without one Isle searches Spotify for the query; without Spotify it opens in the browser. Not when the conversation \
is on a site: after opening YouTube, \"terus cari X\" searches YouTube with open_url\n\
- chrome_profile {profile, app}: open Chrome in a profile, by its folder (\"Profile 2\") from chrome_profiles; app \
\"edge\" for Microsoft Edge's\n\
- dark_mode {on}: Windows' dark or light mode, for apps and the taskbar\n\
- wifi {on}, bluetooth {on}: turn Wi-Fi or Bluetooth on or off; wifi {title}: join a Wi-Fi network this PC \
already knows, by its name\n\
- brightness {level: 0-100} or {command: up | down}: a laptop's own screen; an external monitor has no brightness \
Windows can set\n\
- power_mode {mode: power-saver | balanced | performance}: the power plan (hemat daya, seimbang, performa); a PC \
without that plan keeps its power mode in Settings, which Isle then opens for the user\n\
- night_light, dnd: Windows lets no app switch Night light or Do not disturb, so Isle opens their page in Settings \
for the user to flip the switch; say that, never that it was switched\n\
- volume {command: output, title}: play sound through another output device, by its name (check sound lists \
them); volume {command: mic_mute | mic_unmute}: the microphone\n\
- terminal {command}: open a terminal with a command typed in, not run: the user presses Enter. Only for what the \
user must do there themselves (an interactive program, signing in to a CLI)\n\
These return their results to you (list them in actions with done false):\n\
- find_apps {terms}: installed apps whose names contain any of terms; when none does (or without terms) the name \
of every installed app, for you to pick the one that does what was asked. Whenever the user asks for an app by what \
it does rather than its name, look with this first, then open the one found\n\
- top_processes: the apps using the most CPU and memory right now; use it when the computer is slow or hot, then \
offer to close the heavy ones\n\
- chrome_profiles: Chrome's and Edge's profiles, with each one's folder, name and account\n\
- check {command}: a look at this computer, at once, with what it found returned to you; give several in one \
answer when you need several. command is one of these words: system (Windows' version, the PC, its processor, \
memory and uptime), disk (drives, free space, their health), power (battery, its charge and wear, the power plan \
and mode), startup (what starts with Windows), installed x (installed programs whose name contains x; installed \
alone counts them), sound (output devices, volume, the microphone), network (adapters, addresses, Wi-Fi, the radios), \
errors (the system log's latest errors; errors app for apps that crashed), devices (hardware with a problem). Or one \
of these Windows programs, exactly so, x a name: systeminfo, tasklist, ipconfig /all, netsh wlan show interfaces \
(or networks, profiles, drivers), netsh interface show interface, powercfg /list (or /getactivescheme, /a, \
/devicequery wake_armed), driverquery, getmac, hostname, whoami, ping x, nslookup x, sc query x, where x, winget \
list x, winget search x, winget show x, winget upgrade (what has an update). Anything else is refused and comes \
back saying what does work: then use one of those, never tell the user you were not allowed to look\n\
- run {command, why, detail}: something that changes the computer. Isle shows it to the user, who presses Run or \
Deny; you get how it ended and the end of what it printed. On Windows command is one of: winget install x, winget \
upgrade x, winget uninstall x (x the package's exact id, from winget search or winget list), winget upgrade --all, \
restart, shut down, sleep. why is a short title (\"Install VLC\"); detail one plain line on what it does or where it \
comes from. One per answer. Anything else is refused: then say how the user does it themselves";

/// How one action went: `detail` goes back to the AI ("Opened Spotify", "No app called Spotfy; closest: Spotify").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub ok: bool,
    pub detail: String,
}

impl Outcome {
    pub fn done(detail: impl Into<String>) -> Self {
        Self {
            ok: true,
            detail: detail.into(),
        }
    }

    pub fn failed(detail: impl Into<String>) -> Self {
        Self {
            ok: false,
            detail: detail.into(),
        }
    }
}

/// What the island says while `call` (one of `TOOLS`) runs ("Looking through your apps…").
pub fn describe(call: &Value) -> Option<String> {
    Some(match call["type"].as_str()? {
        "find_apps" => match words(&call["terms"]).first() {
            Some(term) => format!("Looking for an app for \u{201c}{term}\u{201d}\u{2026}"),
            None => "Looking through your apps\u{2026}".into(),
        },
        "top_processes" => "Checking what\u{2019}s using the computer\u{2026}".into(),
        "chrome_profiles" => "Looking at your browser\u{2019}s profiles\u{2026}".into(),
        "check" => match check(call["command"].as_str().unwrap_or_default()) {
            Ok(Check::Fact(Fact::Network, _)) => "Checking the network\u{2026}",
            Ok(Check::Fact(Fact::Errors, _)) => "Reading the system log\u{2026}",
            Ok(Check::Fact(Fact::Installed | Fact::Startup, _)) => {
                "Checking what\u{2019}s installed\u{2026}"
            }
            Ok(Check::Program(program)) => match program.program {
                "winget" | "where" => "Checking what\u{2019}s installed\u{2026}",
                "ipconfig" | "netsh" | "ping" | "nslookup" | "getmac" => {
                    "Checking the network\u{2026}"
                }
                _ => "Checking this computer\u{2026}",
            },
            _ => "Checking this computer\u{2026}",
        }
        .into(),
        _ => return None,
    })
}

/// A list of words, or one word on its own, as AIs write either.
pub fn words(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        Value::String(text) => vec![text.clone()],
        _ => Vec::new(),
    }
}

// Names: which app or window is meant.

/// Letters and digits only, lowercased, so "vs code" matches "VS-Code".
pub fn squash(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// What people call some of Windows' apps, as the Start menu lists them.
const ALSO_CALLED: [(&str, &str); 8] = [
    ("vscode", "visualstudiocode"),
    ("code", "visualstudiocode"),
    ("files", "fileexplorer"),
    ("explorer", "fileexplorer"),
    ("cmd", "commandprompt"),
    ("chrome", "googlechrome"),
    ("edge", "microsoftedge"),
    ("store", "microsoftstore"),
];

/// Which of `things` is called `wanted`, each thing by every name it goes by (its name in the Start menu, its
/// program's file): the one called exactly so, then what people call it, then a word of its name, then any part of it.
pub fn pick<S: AsRef<str>>(wanted: &str, things: &[Vec<S>]) -> Option<usize> {
    let lower = wanted.trim().to_lowercase();
    let squashed = squash(wanted);
    if squashed.is_empty() {
        return None;
    }
    let find = |fits: &dyn Fn(&str) -> bool| {
        things
            .iter()
            .position(|names| names.iter().any(|name| fits(name.as_ref())))
    };
    let also = ALSO_CALLED
        .iter()
        .find(|(short, _)| *short == squashed)
        .map(|(_, long)| *long);
    find(&|name| name.to_lowercase() == lower)
        .or_else(|| find(&|name| squash(name) == squashed))
        .or_else(|| also.and_then(|long| find(&|name| squash(name) == long)))
        .or_else(|| {
            find(&|name| {
                name.to_lowercase()
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| word == lower)
            })
        })
        // A part of a name only when it is a few letters long: "x" is not File Explorer.
        .or_else(|| {
            (squashed.chars().count() >= LOOSE_LETTERS)
                .then(|| find(&|name| squash(name).contains(&squashed)))
                .flatten()
        })
        // "google chrome browser" for Google Chrome: the name's whole words inside what was asked, if it is a name of
        // some length ("photoshop" is not Photos).
        .or_else(|| {
            let asked = format!(" {} ", spaced(wanted));
            find(&|name| {
                let name = spaced(name);
                name.chars().count() >= 4 && asked.contains(&format!(" {name} "))
            })
        })
}

/// `text`'s words, lowercased, one space between each.
fn spaced(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The few of `names` nearest to `wanted`, for "no app called Spotfy; closest: Spotify".
pub fn closest<'a>(wanted: &str, names: &[&'a str], most: usize) -> Vec<&'a str> {
    let wanted = squash(wanted);
    let length = wanted.chars().count();
    if length == 0 {
        return Vec::new();
    }
    let mut near: Vec<(usize, &str)> = names
        .iter()
        .filter_map(|name| {
            let squashed = squash(name);
            // The start of the name as long as what was asked, so "spotfy" is near "Spotify Premium" too.
            let start: String = squashed.chars().take(length + 1).collect();
            let far = distance(&wanted, &squashed).min(distance(&wanted, &start));
            (far <= (length / 4).max(1)).then_some((far, *name))
        })
        .collect();
    near.sort_by_key(|(far, name)| (*far, name.len()));
    near.dedup_by_key(|(_, name)| *name);
    near.into_iter().take(most).map(|(_, name)| name).collect()
}

/// How many letters must change, come or go to make `a` into `b`.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (last + usize::from(x != *y)).min(above + 1).min(row[j] + 1);
            last = above;
        }
    }
    row[b.len()]
}

/// Which of `titles` (windows, front to back) `wanted` means: the whole title, a word of it, then any part
/// ("youtube" is the browser's YouTube tab before "youtube_notes.txt").
pub fn titled<S: AsRef<str>>(wanted: &str, titles: &[S]) -> Option<usize> {
    let wanted = wanted.trim().to_lowercase();
    if wanted.is_empty() {
        return None;
    }
    let find = |fits: &dyn Fn(&str) -> bool| {
        titles
            .iter()
            .position(|title| fits(&one_line(title.as_ref(), usize::MAX).to_lowercase()))
    };
    find(&|title| title == wanted)
        .or_else(|| {
            find(&|title| {
                title
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| word == wanted)
            })
        })
        .or_else(|| {
            (wanted.chars().count() >= LOOSE_LETTERS)
                .then(|| find(&|title| title.contains(&wanted)))
                .flatten()
        })
}

/// The fewest letters a part of a name or title must have to be taken for the whole.
const LOOSE_LETTERS: usize = 3;

// Windows: what is done to one, and where each goes.

/// What `window` does to a window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowCommand {
    Focus,
    Close,
    Minimize,
    Maximize,
    Restore,
    /// Put on a part of its screen's work area: x, y, width and height, each a share of it.
    Tile([f64; 4]),
}

impl WindowCommand {
    /// Whether a window now `minimized`, `maximized` and still there (`exists`) shows this was done: Windows takes
    /// these as requests and may not carry them out (an app that refuses, a window asking to save first). Focus
    /// and Tile are checked as they are done.
    pub fn took_effect(self, minimized: bool, maximized: bool, exists: bool) -> bool {
        match self {
            Self::Close => !exists,
            Self::Minimize => !exists || minimized,
            Self::Maximize => exists && maximized && !minimized,
            Self::Restore => exists && !maximized && !minimized,
            Self::Focus | Self::Tile(_) => true,
        }
    }
}

const LEFT: [f64; 4] = [0.0, 0.0, 0.5, 1.0];
const RIGHT: [f64; 4] = [0.5, 0.0, 0.5, 1.0];
const TOP: [f64; 4] = [0.0, 0.0, 1.0, 0.5];
const BOTTOM: [f64; 4] = [0.0, 0.5, 1.0, 0.5];
const TOP_LEFT: [f64; 4] = [0.0, 0.0, 0.5, 0.5];
const TOP_RIGHT: [f64; 4] = [0.5, 0.0, 0.5, 0.5];
const BOTTOM_LEFT: [f64; 4] = [0.0, 0.5, 0.5, 0.5];
const BOTTOM_RIGHT: [f64; 4] = [0.5, 0.5, 0.5, 0.5];
const CENTER: [f64; 4] = [0.125, 0.1, 0.75, 0.8];

impl WindowCommand {
    /// The command the AI named; full screen, which Windows has for no app but its own, is maximized.
    pub fn parse(command: &str) -> Option<Self> {
        Some(match command {
            "focus" => Self::Focus,
            "close" => Self::Close,
            "minimize" => Self::Minimize,
            "maximize" | "fullscreen" => Self::Maximize,
            "unmaximize" | "unfullscreen" | "restore" => Self::Restore,
            "left" => Self::Tile(LEFT),
            "right" => Self::Tile(RIGHT),
            "top" => Self::Tile(TOP),
            "bottom" => Self::Tile(BOTTOM),
            "top_left" => Self::Tile(TOP_LEFT),
            "top_right" => Self::Tile(TOP_RIGHT),
            "bottom_left" => Self::Tile(BOTTOM_LEFT),
            "bottom_right" => Self::Tile(BOTTOM_RIGHT),
            "center" => Self::Tile(CENTER),
            _ => return None,
        })
    }
}

/// The places for `count` windows in `layout`, left to right and top to bottom, or in a grid that fits them when it
/// names none (actionRules.js's `slotsFor`).
pub fn slots_for(layout: &str, count: usize) -> Vec<[f64; 4]> {
    let thirds = || {
        (0..3)
            .map(|i| [f64::from(i) / 3.0, 0.0, 1.0 / 3.0, 1.0])
            .collect()
    };
    match layout {
        "halves" => vec![LEFT, RIGHT],
        "rows" => vec![TOP, BOTTOM],
        "quarters" => vec![TOP_LEFT, TOP_RIGHT, BOTTOM_LEFT, BOTTOM_RIGHT],
        "thirds" => thirds(),
        _ => match count {
            0 | 1 => vec![[0.0, 0.0, 1.0, 1.0]],
            2 => vec![LEFT, RIGHT],
            3 => thirds(),
            4 => vec![TOP_LEFT, TOP_RIGHT, BOTTOM_LEFT, BOTTOM_RIGHT],
            _ => {
                let columns = 3;
                let rows = count.div_ceil(columns);
                (0..count)
                    .map(|i| {
                        [
                            (i % columns) as f64 / columns as f64,
                            (i / columns) as f64 / rows as f64,
                            1.0 / columns as f64,
                            1.0 / rows as f64,
                        ]
                    })
                    .collect()
            }
        },
    }
}

/// A rectangle on the screen, in pixels: its left and top, its width and height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Where a window's own rectangle goes for it to show in `slot` of the work area `area`. `frame` is how far its
/// rectangle reaches beyond what shows on each side (left, top, right, bottom: the unseen border Windows gives a
/// window to be resized by), so two windows side by side meet as Snap's do. Edges are rounded, never the sizes, so
/// neighbours share theirs.
pub fn place(area: Rect, slot: [f64; 4], frame: [i32; 4]) -> Rect {
    let edge = |start: i32, size: i32, share: f64| start + (f64::from(size) * share).round() as i32;
    let left = edge(area.x, area.width, slot[0]);
    let top = edge(area.y, area.height, slot[1]);
    let right = edge(area.x, area.width, slot[0] + slot[2]);
    let bottom = edge(area.y, area.height, slot[1] + slot[3]);
    Rect {
        x: left - frame[0],
        y: top - frame[1],
        width: right - left + frame[0] + frame[2],
        height: bottom - top + frame[1] + frame[3],
    }
}

/// How a second display is used (`arrange {mode}`), as Win+P names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Projection {
    Internal,
    Duplicate,
    Extend,
    External,
}

impl Projection {
    pub fn parse(mode: &str) -> Option<Self> {
        Some(match squash(mode).as_str() {
            "internal" | "pcscreenonly" | "pconly" => Self::Internal,
            "duplicate" | "clone" | "mirror" => Self::Duplicate,
            "extend" => Self::Extend,
            "external" | "secondscreenonly" | "secondonly" => Self::External,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Internal => "PC screen only",
            Self::Duplicate => "Duplicate",
            Self::Extend => "Extend",
            Self::External => "Second screen only",
        }
    }
}

/// The power plan `power_mode` names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerMode {
    Saver,
    Balanced,
    Performance,
}

impl PowerMode {
    pub fn parse(mode: &str) -> Option<Self> {
        Some(match squash(mode).as_str() {
            "powersaver" | "saver" | "batterysaver" | "efficiency" => Self::Saver,
            "balanced" => Self::Balanced,
            "performance" | "highperformance" => Self::Performance,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Saver => "Power saver",
            Self::Balanced => "Balanced",
            Self::Performance => "High performance",
        }
    }
}

// Music and browsers.

/// What `play_music` opens, and what it then says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Music {
    pub target: String,
    pub said: &'static str,
}

/// What to open for `query` or `uri` (a Spotify link the AI found on the web), with Spotify `installed` or not: its
/// own link in Spotify, else a search there; without Spotify the link's page, else YouTube Music's search.
pub fn music(query: &str, uri: &str, installed: bool) -> Result<Music, &'static str> {
    let query = query.trim();
    let link = spotify_link(uri);
    match (installed, link, query.is_empty()) {
        (true, Some((kind, id)), _) => Ok(Music {
            target: format!("spotify:{kind}:{id}"),
            said: "opened in Spotify",
        }),
        (true, None, false) => Ok(Music {
            target: format!("spotify:search:{}", encoded(query)),
            said: "searched Spotify",
        }),
        (false, Some((kind, id)), _) => Ok(Music {
            target: format!("https://open.spotify.com/{kind}/{id}"),
            said: "Spotify is not installed: opened it on Spotify's website",
        }),
        (false, None, false) => Ok(Music {
            target: format!("https://music.youtube.com/search?q={}", encoded(query)),
            said: "Spotify is not installed: searched YouTube Music in the browser",
        }),
        (true, None, true) => Err("nothing was named to play"),
        (false, None, true) => Err("Spotify is not installed and nothing was named to play"),
    }
}

/// The kind and id a Spotify link names (`spotify:track:…`, `https://open.spotify.com/track/…`), if it is one.
fn spotify_link(uri: &str) -> Option<(&str, &str)> {
    const KINDS: [&str; 6] = ["track", "album", "artist", "playlist", "episode", "show"];
    let uri = uri.trim();
    let (kind, id) = if let Some(rest) = uri.strip_prefix("spotify:") {
        rest.split_once(':')?
    } else {
        let rest = uri.strip_prefix("https://open.spotify.com/")?;
        let rest = rest.split(['?', '#']).next()?;
        let mut parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
        // A language in front: /intl-id/track/….
        if parts.first().is_some_and(|p| p.starts_with("intl-")) {
            parts.remove(0);
        }
        match parts[..] {
            [kind, id] => (kind, id),
            _ => return None,
        }
    };
    let whole = id.len() == 22 && id.chars().all(|c| c.is_ascii_alphanumeric());
    (KINDS.contains(&kind) && whole).then_some((kind, id))
}

/// `text` as a link carries it.
fn encoded(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// One profile of Chrome or Edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// Its folder ("Default", "Profile 2"), which starts the browser in it.
    pub folder: String,
    pub name: String,
    pub account: String,
}

/// The profiles a browser's `Local State` file lists, by folder.
pub fn profiles(local_state: &str) -> Vec<Profile> {
    let Ok(state) = serde_json::from_str::<Value>(local_state) else {
        return Vec::new();
    };
    let Some(cache) = state["profile"]["info_cache"].as_object() else {
        return Vec::new();
    };
    let mut found: Vec<Profile> = cache
        .iter()
        .filter(|(folder, _)| profile_folder(folder))
        .map(|(folder, info)| Profile {
            folder: folder.clone(),
            name: one_line(info["name"].as_str().unwrap_or_default(), 60),
            account: one_line(info["user_name"].as_str().unwrap_or_default(), 80),
        })
        .collect();
    found.sort_by(|a, b| a.folder.cmp(&b.folder));
    found
}

/// Whether `folder` is a profile's folder as browsers name them: no path, nothing an argument could hide in.
pub fn profile_folder(folder: &str) -> bool {
    !folder.is_empty()
        && folder.len() <= 64
        && folder
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-'))
        && !folder.starts_with([' ', '-'])
}

/// `text` on one line, at most `most` characters, without the unseen marks some titles carry (Edge's "Microsoft​
/// Edge" has a zero-width space).
pub fn one_line(text: &str, most: usize) -> String {
    let line: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}'))
        .take(most)
        .collect();
    line
}

// What loads the computer.

/// How many apps `top_processes` names in each list.
pub const MOST_LISTED: usize = 8;

/// `top_processes` as the AI reads it (isled's apps.rs): CPU over the moment measured (100% is one core) and memory,
/// summed by program; `unread` counts the processes Windows would not show.
pub fn top(
    cores: usize,
    mut by_cpu: Vec<(String, f64)>,
    mut by_memory: Vec<(String, u64)>,
    unread: usize,
) -> String {
    let total: f64 = by_cpu.iter().map(|(_, used)| used).sum();
    by_cpu.retain(|(_, used)| *used >= 1.0);
    by_cpu.sort_by(|a, b| b.1.total_cmp(&a.1));
    by_memory.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    let mut text = format!(
        "top_processes: CPU {total:.0}% of {cores} cores in use (100% = one core).\nBy CPU:"
    );
    if by_cpu.is_empty() {
        text.push_str("\n- nothing above 1%");
    }
    for (name, used) in by_cpu.iter().take(MOST_LISTED) {
        text.push_str(&format!("\n- {name}: {used:.0}%"));
    }
    text.push_str("\nBy memory:");
    for (name, bytes) in by_memory.iter().take(MOST_LISTED) {
        text.push_str(&format!("\n- {name}: {} MB", bytes >> 20));
    }
    if unread > 0 {
        text.push_str(&format!(
            "\n({unread} of Windows' own protected processes cannot be read.)"
        ));
    }
    text
}

// Looks: `check`.

/// What Isle reads itself for a `check`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fact {
    System,
    Disk,
    Power,
    Startup,
    Installed,
    Sound,
    Network,
    Errors,
    Devices,
}

/// One of Windows' own programs that only look, as `check` runs it: by name from Windows' folder (never a path),
/// with exactly these arguments, for at most `seconds`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub program: &'static str,
    pub arguments: Vec<String>,
    pub seconds: u64,
}

/// A `check` Isle may make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// A fact, and the word after it ("installed vlc", "errors app").
    Fact(Fact, String),
    Program(Program),
}

/// What a refused `check` is told.
pub const CHECKS: &str = "check on Windows takes one of these words: system, disk, power, startup, installed x, \
sound, network, errors, errors app, devices; or one of these programs exactly so (x a name): systeminfo, tasklist, \
ipconfig /all, netsh wlan show interfaces, netsh wlan show networks, netsh wlan show profiles, netsh wlan show \
drivers, netsh interface show interface, powercfg /list, powercfg /getactivescheme, powercfg /a, powercfg \
/devicequery wake_armed, driverquery, getmac, hostname, whoami, ping x, nslookup x, sc query x, where x, winget list \
x, winget search x, winget show x, winget upgrade. Use one of those.";

/// What comes after a program's fixed words.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rest {
    Nothing,
    /// One name: a package's id, a host, a service, a program.
    Name,
    /// Some plain words, taken as one argument ("winget search visual studio"), or none.
    Words,
}

/// The programs `check` runs and the shapes it runs them in; `adds` goes after what the AI wrote (winget kept from
/// asking anything).
struct Shape {
    words: &'static [&'static str],
    rest: Rest,
    adds: &'static [&'static str],
    seconds: u64,
}

const WINGET_QUIET: &[&str] = &["--accept-source-agreements", "--disable-interactivity"];

const SHAPES: &[Shape] = &[
    shape(&["systeminfo"], Rest::Nothing, &[], 45),
    shape(&["tasklist"], Rest::Nothing, &[], 20),
    shape(&["ipconfig"], Rest::Nothing, &[], 15),
    shape(&["ipconfig", "/all"], Rest::Nothing, &[], 15),
    shape(
        &["netsh", "wlan", "show", "interfaces"],
        Rest::Nothing,
        &[],
        15,
    ),
    shape(
        &["netsh", "wlan", "show", "networks"],
        Rest::Nothing,
        &[],
        15,
    ),
    shape(
        &["netsh", "wlan", "show", "profiles"],
        Rest::Nothing,
        &[],
        15,
    ),
    shape(
        &["netsh", "wlan", "show", "drivers"],
        Rest::Nothing,
        &[],
        15,
    ),
    shape(
        &["netsh", "interface", "show", "interface"],
        Rest::Nothing,
        &[],
        15,
    ),
    shape(&["powercfg", "/list"], Rest::Nothing, &[], 15),
    shape(&["powercfg", "/getactivescheme"], Rest::Nothing, &[], 15),
    shape(&["powercfg", "/a"], Rest::Nothing, &[], 15),
    shape(
        &["powercfg", "/devicequery", "wake_armed"],
        Rest::Nothing,
        &[],
        15,
    ),
    shape(&["driverquery"], Rest::Nothing, &[], 30),
    shape(&["getmac"], Rest::Nothing, &[], 15),
    shape(&["hostname"], Rest::Nothing, &[], 10),
    shape(&["whoami"], Rest::Nothing, &[], 10),
    shape(&["ping"], Rest::Name, &["-n", "3"], 20),
    shape(&["nslookup"], Rest::Name, &[], 15),
    shape(&["sc", "query"], Rest::Name, &[], 15),
    shape(&["where"], Rest::Name, &[], 15),
    shape(&["winget", "list"], Rest::Words, WINGET_QUIET, 45),
    shape(&["winget", "search"], Rest::Words, WINGET_QUIET, 45),
    shape(&["winget", "show"], Rest::Name, WINGET_QUIET, 45),
    shape(&["winget", "upgrade"], Rest::Nothing, WINGET_QUIET, 60),
    shape(&["winget", "--version"], Rest::Nothing, &[], 15),
];

const fn shape(
    words: &'static [&'static str],
    rest: Rest,
    adds: &'static [&'static str],
    seconds: u64,
) -> Shape {
    Shape {
        words,
        rest,
        adds,
        seconds,
    }
}

/// The look `command` asks for, if it is one Isle makes; else what does work, for the AI.
pub fn check(command: &str) -> Result<Check, String> {
    let refused = || {
        format!(
            "check: \u{201c}{}\u{201d} is not a look Isle makes. {CHECKS}",
            one_line(command, 80)
        )
    };
    let words = split(command).ok_or_else(refused)?;
    let lower: Vec<String> = words.iter().map(|word| word.to_lowercase()).collect();
    let Some(first) = lower.first() else {
        return Err(refused());
    };
    let fact = match first.as_str() {
        "system" | "os" | "windows" | "memory" | "cpu" | "uptime" => Some(Fact::System),
        "disk" | "disks" | "drives" | "storage" => Some(Fact::Disk),
        "power" | "battery" => Some(Fact::Power),
        "startup" => Some(Fact::Startup),
        "installed" | "apps" | "programs" => Some(Fact::Installed),
        "sound" | "audio" => Some(Fact::Sound),
        "network" | "wifi" | "internet" | "bluetooth" => Some(Fact::Network),
        "errors" | "logs" | "log" | "events" => Some(Fact::Errors),
        "devices" | "hardware" | "drivers" => Some(Fact::Devices),
        _ => None,
    };
    if let Some(fact) = fact {
        let rest = words[1..].join(" ");
        // A fact's word is a name to look for, never anything else.
        return if plain_words(&rest) || rest.is_empty() {
            Ok(Check::Fact(fact, rest))
        } else {
            Err(refused())
        };
    }
    // The longest shape first, so "ipconfig /all" is not "ipconfig" with a name.
    let mut shapes: Vec<&Shape> = SHAPES.iter().collect();
    shapes.sort_by_key(|shape| std::cmp::Reverse(shape.words.len()));
    for shape in shapes {
        let fixed = shape.words.len();
        if lower.len() < fixed || lower[..fixed] != *shape.words {
            continue;
        }
        let rest = &words[fixed..];
        let mut arguments: Vec<String> = shape.words[1..].iter().map(|w| (*w).to_owned()).collect();
        match shape.rest {
            Rest::Nothing if rest.is_empty() => {}
            Rest::Name if rest.len() == 1 && name(&rest[0]) => {
                arguments.extend(shape.adds.iter().map(|w| (*w).to_owned()));
                arguments.push(rest[0].clone());
                return Ok(Check::Program(Program {
                    program: shape.words[0],
                    arguments,
                    seconds: shape.seconds,
                }));
            }
            Rest::Words if rest.is_empty() || plain_words(&rest.join(" ")) => {
                if !rest.is_empty() {
                    arguments.push(rest.join(" "));
                }
            }
            _ => continue,
        }
        arguments.extend(shape.adds.iter().map(|w| (*w).to_owned()));
        return Ok(Check::Program(Program {
            program: shape.words[0],
            arguments,
            seconds: shape.seconds,
        }));
    }
    Err(refused())
}

/// `line` as its words, a quoted stretch one word; `None` for anything a shell would read as more than words
/// (pipes, redirects, variables, a second command), or a quote left open.
pub fn split(line: &str) -> Option<Vec<String>> {
    const NEVER: [char; 14] = [
        '|', '&', ';', '<', '>', '^', '%', '!', '`', '$', '(', ')', '\n', '\r',
    ];
    if line.contains(NEVER) {
        return None;
    }
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if quoted {
        return None;
    }
    if started {
        words.push(word);
    }
    Some(words)
}

/// A name a program takes as one argument: a package's id, a host, a service, a program. Nothing that starts an
/// option, no path.
fn name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text.starts_with(|c: char| c.is_ascii_alphanumeric())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
}

/// Some words to look for: letters, digits and the marks names carry, none of them starting an option.
fn plain_words(text: &str) -> bool {
    !text.is_empty()
        && text.chars().count() <= 80
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '+' | '-' | '#'))
        && text.split(' ').all(|word| !word.starts_with('-'))
}

/// The end of `output`, at most `most` characters, cut at a line where it can be; what a tool hands the AI.
pub fn tail(output: &str, most: usize) -> String {
    let output = output.trim();
    let count = output.chars().count();
    if count <= most {
        return output.to_owned();
    }
    let cut: String = output.chars().skip(count - most).collect();
    let cut = cut.split_once('\n').map_or(cut.as_str(), |(_, rest)| rest);
    format!("(the end of a longer output)\n{cut}")
}

/// What a console program printed, without what it only drew: a line redrawn in place (a bar, a spinner) keeps its
/// last state, and bars and spinners themselves go, as winget draws them.
pub fn printed(output: &str) -> String {
    // Some of Windows' programs end their words with a zero (wevtutil).
    let output = output.replace('\0', "");
    let mut lines: Vec<&str> = Vec::new();
    for line in output.lines() {
        let line = line.rsplit('\r').next().unwrap_or_default().trim_end();
        let drawn = line.contains(['\u{2588}', '\u{2592}', '\u{2591}'])
            || (!line.trim().is_empty()
                && line
                    .trim()
                    .chars()
                    .all(|c| matches!(c, '-' | '\\' | '|' | '/' | ' ')));
        let blank = line.trim().is_empty();
        if drawn || (blank && lines.last().is_none_or(|last| last.is_empty())) {
            continue;
        }
        lines.push(if blank { "" } else { line });
    }
    lines.join("\n").trim().to_owned()
}

/// Windows' event log as wevtutil writes it with `/f:RenderedXml`, one line per event for the AI: when, what wrote
/// it, its id, and the start of what it says. Its element names are the same in every language, unlike its text form.
pub fn events(xml: &str) -> String {
    let mut found: Vec<String> = Vec::new();
    for event in xml.split("<Event ").skip(1) {
        let provider = attribute(event, "<Provider ", "Name").unwrap_or_default();
        let id = element(event, "EventID").unwrap_or_default();
        // "2026-11-29T21:24:04.3750000Z" as "2026-11-29 21:24" (UTC).
        let date = attribute(event, "<TimeCreated ", "SystemTime").unwrap_or_default();
        let date = date.get(..16).unwrap_or(&date).replace('T', " ");
        let said = element(event, "Message").unwrap_or_default();
        found.push(format!(
            "- {date} UTC, {provider} ({id}): {}",
            one_line(&said, 240)
        ));
    }
    if found.is_empty() {
        "none".into()
    } else {
        found.join("\n")
    }
}

/// The text of the first `<name …>…</name>` in `xml`, its entities read.
fn element(xml: &str, name: &str) -> Option<String> {
    let open = xml.find(&format!("<{name}"))?;
    let rest = &xml[open + name.len() + 1..];
    // `<EventID>` or `<EventID Qualifiers='…'>`, never `<EventIDs>`.
    if !rest.starts_with(['>', ' ']) {
        return None;
    }
    let body = &rest[rest.find('>')? + 1..];
    Some(unescaped(&body[..body.find(&format!("</{name}>"))?]))
}

/// The value of `name` in the first tag of `xml` that starts with `tag` (`<Provider `).
fn attribute(xml: &str, tag: &str, name: &str) -> Option<String> {
    let at = xml.find(tag)?;
    let tag = &xml[at..at + xml[at..].find('>')?];
    let value = &tag[tag.find(&format!("{name}="))? + name.len() + 1..];
    let quote = value.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let value = &value[1..];
    Some(unescaped(&value[..value.find(quote)?]))
}

/// XML's entities as the characters they stand for.
fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let read = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|n| n.parse().ok()))
                .and_then(char::from_u32),
        };
        match read {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// Commands: `run`.

/// The program a `Command` runs, by name: `win::desk::run` knows where each is, and `SLEEP` is Windows' own call.
pub const WINGET: &str = "winget";
pub const SHUTDOWN: &str = "shutdown";
pub const SLEEP: &str = "sleep";
/// shutdown's flag for fast startup's shut down.
pub const HYBRID: &str = "/hybrid";
/// winget's word for an installer that shows nothing: asked first, and left out where the installer must be able
/// to ask for an administrator (`win/desk/command.rs`).
pub const SILENT: &str = "--silent";
/// winget's word for removing an app.
pub const UNINSTALL: &str = "uninstall";

/// A command the AI asks to run (`run`), as the user is shown it before Run or Deny: never through a shell, and
/// only what `command` allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// What it does, in the user's words ("Install VLC").
    pub title: String,
    /// The command as it runs ("winget install --id VideoLAN.VLC --exact …"), shown under the title.
    pub line: String,
    /// The AI's one line on what it does or where it comes from; may be empty.
    pub detail: String,
    /// One of `WINGET`, `SHUTDOWN` and `SLEEP`: a name, never a path.
    pub program: String,
    pub arguments: Vec<String>,
}

/// What a refused `run` is told.
const COMMANDS: &str = "run on Windows takes only: winget install x, winget upgrade x, winget uninstall x (x the \
package's exact id), winget upgrade --all, restart, shut down, sleep. For anything else, tell the user how to do it \
themselves (or open a terminal with it typed, with terminal); never anything that could wreck Windows or their files.";

/// Packages other apps stand on, and Isle itself: never offered for removal.
const KEPT: [&str; 9] = [
    "microsoft.vcredist",
    "microsoft.vclibs",
    "microsoft.dotnet",
    "microsoft.windowsappruntime",
    "microsoft.ui.xaml",
    "microsoft.edgewebview2runtime",
    "microsoft.appinstaller",
    "microsoft.windowsstore",
    "zickrian.isle",
];

/// The command `action` (a `run`) asks for, if Isle may offer it; else why not, for the AI.
pub fn command(action: &Value) -> Result<Command, String> {
    let asked = action["command"].as_str().unwrap_or_default().trim();
    let refused = |why: &str| format!("run: {why} {COMMANDS}");
    let words = split(asked).ok_or_else(|| refused("Isle runs no shell lines."))?;
    let lower: Vec<String> = words.iter().map(|word| word.to_lowercase()).collect();
    let why = one_line(action["why"].as_str().unwrap_or_default(), 60);
    let detail = one_line(action["detail"].as_str().unwrap_or_default(), 160);
    let made = |title: &str, line: String, program: &str, arguments: Vec<String>| Command {
        title: if why.is_empty() {
            title.to_owned()
        } else {
            why.clone()
        },
        line,
        detail: detail.clone(),
        program: program.to_owned(),
        arguments,
    };
    // Shut down as Start's does, with fast startup's hybrid shut down (`win::desk::run` goes without it where the PC
    // has none); restart always in full.
    let power = |title: &str, flag: &str| {
        let mut arguments = vec![flag.to_owned()];
        if flag == "/s" {
            arguments.push(HYBRID.into());
        }
        arguments.extend(["/t".into(), "0".into()]);
        made(
            title,
            format!("shutdown {}", arguments.join(" ")),
            SHUTDOWN,
            arguments,
        )
    };
    match lower.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["sleep"] | ["suspend"] => Ok(made(
            "Put this PC to sleep",
            "Sleep, as Start > Power > Sleep".into(),
            SLEEP,
            Vec::new(),
        )),
        ["restart"] | ["reboot"] => Ok(power("Restart this PC", "/r")),
        ["shutdown"] | ["shut", "down"] | ["power", "off"] | ["poweroff"] => {
            Ok(power("Shut down this PC", "/s"))
        }
        // As the AI may write Windows' own: only the plain restart and shut down, never forced.
        ["shutdown" | "shutdown.exe", ref flags @ ..] => {
            let flags: Vec<String> = flags.iter().map(|flag| flag.replace('-', "/")).collect();
            match flags.iter().map(String::as_str).collect::<Vec<_>>()[..] {
                ["/r"] | ["/r", "/t", "0"] => Ok(power("Restart this PC", "/r")),
                ["/s"] | ["/s", "/t", "0"] | ["/s", "/hybrid"] | ["/s", "/hybrid", "/t", "0"] => {
                    Ok(power("Shut down this PC", "/s"))
                }
                _ => Err(refused(
                    "Isle only restarts or shuts down plainly, never forced or timed.",
                )),
            }
        }
        ["winget" | "winget.exe", verb, ..] => {
            winget(verb, &words[2..], &made).map_err(|why| refused(&why))
        }
        [] => Err(refused("No command was given.")),
        _ => Err(refused("That is not a command Isle offers.")),
    }
}

/// Makes a command of its title, the line shown, its program and its arguments.
type Made<'a> = &'a dyn Fn(&str, String, &str, Vec<String>) -> Command;

/// A winget command for one package (`rest`: its id, with the options an AI may write beside it), as Isle runs it:
/// the exact id, nothing asked, the installer's own windows kept away.
fn winget(verb: &str, rest: &[String], made: Made) -> Result<Command, String> {
    let (verb, title) = match verb {
        "install" | "add" => ("install", "Install"),
        "upgrade" | "update" => ("upgrade", "Update"),
        "uninstall" | "remove" | "rm" => ("uninstall", "Uninstall"),
        _ => return Err("winget here only installs, upgrades or uninstalls.".into()),
    };
    let mut id = None;
    let mut all = false;
    let mut source = None;
    let mut scope = None;
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        match word.to_lowercase().as_str() {
            "--all" | "-r" | "--recurse" if verb == "upgrade" => all = true,
            // What Isle adds itself, or what changes nothing here.
            "-e"
            | "--exact"
            | "-h"
            | "--silent"
            | "--accept-source-agreements"
            | "--accept-package-agreements"
            | "--disable-interactivity"
            | "--include-unknown" => {}
            "--id" => id = words.next().cloned(),
            "-s" | "--source" => match words.next().map(|s| s.to_lowercase()) {
                Some(s) if s == "winget" || s == "msstore" => source = Some(s),
                _ => return Err("winget's source is winget or msstore.".into()),
            },
            "--scope" => match words.next().map(|s| s.to_lowercase()) {
                Some(s) if s == "user" || s == "machine" => scope = Some(s),
                _ => return Err("winget's scope is user or machine.".into()),
            },
            option if option.starts_with('-') => {
                return Err(format!("Isle does not pass winget {option}."));
            }
            _ if id.is_none() => id = Some(word.clone()),
            _ => return Err("One package at a time, by its exact id (no spaces).".into()),
        }
    }
    let mut arguments = vec![verb.to_owned()];
    let what = match (id, all) {
        (None, true) => {
            arguments.push("--all".into());
            "every app that has an update".to_owned()
        }
        (Some(id), false) if name(&id) => {
            if verb == "uninstall" {
                let lower = id.to_lowercase();
                if KEPT.iter().any(|kept| lower.starts_with(kept)) {
                    return Err(format!(
                        "{id} is never removed by Isle: other apps (or Isle itself) need it."
                    ));
                }
            }
            arguments.extend(["--id".into(), id.clone(), "--exact".into()]);
            id
        }
        (Some(_), false) => {
            return Err(
                "That is not a package id: take the exact id from winget search or winget list."
                    .into(),
            );
        }
        _ => return Err("Name one package by its exact id.".into()),
    };
    if let Some(source) = source {
        arguments.extend(["--source".into(), source]);
    }
    if let Some(scope) = scope {
        arguments.extend(["--scope".into(), scope]);
    }
    arguments.push("--accept-source-agreements".into());
    if verb != "uninstall" {
        arguments.push("--accept-package-agreements".into());
    }
    arguments.extend(["--disable-interactivity".into(), SILENT.into()]);
    let line = format!("winget {}", arguments.join(" "));
    Ok(made(&format!("{title} {what}"), line, WINGET, arguments))
}

/// What goes into a terminal for the user to run: `command` on one line, without what would run it at once.
pub fn typed(command: &str) -> Option<String> {
    let line = command
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    let line: String = line.chars().filter(|c| !c.is_control()).take(600).collect();
    (!line.is_empty()).then_some(line)
}

/// Why `line` is never typed into a terminal for the user (nor offered in any other way): it could wreck Windows or
/// the user's files (isled's `tasks::refused`, for Windows' commands and PowerShell's).
pub fn wrecks(line: &str) -> Option<&'static str> {
    let lower = line.to_lowercase();
    if lower.replace(' ', "").contains("%0|%0") || lower.contains(":(){") {
        return Some("it would freeze the computer");
    }
    for part in lower.split(['&', '|', ';', '\n']) {
        let words: Vec<&str> = part
            .split_whitespace()
            .map(|word| word.trim_matches(['"', '\'']))
            .collect();
        let Some((first, rest)) = words.split_first() else {
            continue;
        };
        let program = first.rsplit(['\\', '/']).next().unwrap_or(first);
        let program = program.strip_suffix(".exe").unwrap_or(program);
        let has = |flag: &str| rest.contains(&flag);
        let recursive = rest.iter().any(|word| {
            matches!(*word, "/s" | "-s" | "/r" | "/t" | "-r" | "-rf" | "-fr")
                || word.starts_with("-rec")
        });
        let everything = rest.iter().any(|word| whole_place(word));
        match program {
            "format" | "format-volume" | "clear-disk" | "initialize-disk" | "remove-partition"
            | "diskpart" => return Some("it would erase a disk"),
            "del" | "erase" | "rd" | "rmdir" | "rm" | "ri" | "remove-item" | "rimraf"
                if recursive && everything =>
            {
                return Some("it would delete the whole system or the user's folder");
            }
            "bcdedit" if has("/delete") || has("/deletevalue") => {
                return Some("it would stop Windows from starting");
            }
            "reg" if has("delete") && rest.iter().any(|word| word.starts_with("hklm")) => {
                return Some("it would break Windows' own settings");
            }
            "vssadmin" | "wmic" if has("delete") => {
                return Some("it would delete Windows' restore points");
            }
            "takeown" | "icacls" if recursive && everything => {
                return Some("it would break Windows' permissions");
            }
            _ => {}
        }
    }
    None
}

/// Whether `word` names a whole drive, Windows' folders or the user's whole folder (`C:\`, `~`, `C:\Users\ana`).
fn whole_place(word: &str) -> bool {
    let place = word.trim_end_matches(['\\', '/', '*']).replace('/', "\\");
    let place = place.trim_end_matches('\\');
    let drive = place.len() == 2 && place.ends_with(':');
    let home = matches!(
        place,
        "" | "~"
            | "$home"
            | "$env:userprofile"
            | "%userprofile%"
            | "%homedrive%"
            | "$env:systemroot"
            | "%systemroot%"
            | "%windir%"
            | "$env:windir"
    );
    let system = [
        "windows",
        "users",
        "program files",
        "program files (x86)",
        "programdata",
    ]
    .iter()
    .any(|folder| place.get(3..) == Some(folder) && place.get(1..3) == Some(":\\"));
    // C:\Users\<someone>, and ~\ itself.
    let someone = place
        .get(3..)
        .and_then(|rest| rest.strip_prefix("users\\"))
        .is_some_and(|name| !name.is_empty() && !name.contains('\\'));
    drive || home || system || someone
}

/// What the terminal's PowerShell runs as it opens, for `line` (from `typed`): once it waits for the user, the line
/// is put on its prompt as if typed. The line is in it only as base64, whose letters cannot end the quote around them,
/// so nothing of it runs until the user presses Enter.
pub fn typing(line: &str) -> String {
    format!(
        "$null = Register-EngineEvent -SourceIdentifier PowerShell.OnIdle -MaxTriggerCount 1 -Action {{ \
         [Microsoft.PowerShell.PSConsoleReadLine]::Insert([Text.Encoding]::UTF8.GetString(\
         [Convert]::FromBase64String('{}'))) }}",
        base64(line.as_bytes())
    )
}

/// `bytes` in base64, as .NET's `Convert.FromBase64String` reads it.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, byte)| n | u32::from(*byte) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(LETTERS[(n >> (18 - 6 * i) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_window_command_is_done_only_once_the_window_shows_it() {
        use WindowCommand::*;
        // Closed: gone. Still there (asking to save, or refusing) is not closed.
        assert!(Close.took_effect(false, false, false));
        assert!(!Close.took_effect(false, false, true));
        assert!(Minimize.took_effect(true, false, true));
        assert!(!Minimize.took_effect(false, false, true));
        assert!(Maximize.took_effect(false, true, true));
        assert!(!Maximize.took_effect(false, false, true));
        assert!(!Maximize.took_effect(false, true, false));
        assert!(Restore.took_effect(false, false, true));
        assert!(!Restore.took_effect(true, false, true));
        assert!(!Restore.took_effect(false, true, true));
    }

    #[test]
    fn knows_which_actions_are_its() {
        assert!(takes(&json!({"type": "open_app", "app": "Notepad"})));
        assert!(takes(
            &json!({"type": "volume", "command": "output", "title": "Headphones"})
        ));
        assert!(takes(&json!({"type": "volume", "command": "mic_mute"})));
        // The level and mute are Isle's own.
        assert!(!takes(&json!({"type": "volume", "level": 30})));
        assert!(!takes(&json!({"type": "volume", "command": "mute"})));
        assert!(!takes(
            &json!({"type": "open_url", "url": "https://example.com"})
        ));
        // Every kind told to the AI is one the schema knows.
        for kind in ACTIONS.iter().chain(TOOLS) {
            assert!(
                isle_assistant::answer::SCHEMA.contains(&format!("\"{kind}\"")),
                "{kind}"
            );
            assert!(INSTRUCTIONS.contains(kind), "{kind}");
        }
    }

    #[test]
    fn picks_the_app_that_was_meant() {
        let apps = vec![
            vec!["Visual Studio Code", "Code"],
            vec!["Google Chrome", "chrome"],
            vec!["Microsoft Edge", "msedge"],
            vec!["File Explorer", "explorer"],
            vec!["Notepad", "notepad"],
            vec!["Notepad++", "notepad++"],
            vec!["Spotify", "Spotify"],
            vec!["Photos", "Microsoft.Windows.Photos"],
        ];
        let named = |wanted: &str| pick(wanted, &apps).map(|i| apps[i][0]);
        assert_eq!(named("notepad"), Some("Notepad"));
        assert_eq!(named("Notepad++"), Some("Notepad++"));
        assert_eq!(named("vscode"), Some("Visual Studio Code"));
        assert_eq!(named("vs code"), Some("Visual Studio Code"));
        assert_eq!(named("chrome"), Some("Google Chrome"));
        assert_eq!(named("edge"), Some("Microsoft Edge"));
        assert_eq!(named("files"), Some("File Explorer"));
        assert_eq!(named("google chrome browser"), Some("Google Chrome"));
        assert_eq!(named("spotfy"), None);
        // A longer name that only starts with an app's is not that app.
        assert_eq!(named("Photoshop"), None);
        assert_eq!(named("photo"), Some("Photos"));
        // One or two letters name no app by a part of its name.
        assert_eq!(named("x"), None);
        assert_eq!(named("ex"), None);
        assert_eq!(named("exp"), Some("File Explorer"));
        assert_eq!(named("  "), None);
        let names: Vec<&str> = apps.iter().map(|names| names[0]).collect();
        assert_eq!(closest("spotfy", &names, 3), ["Spotify"]);
        assert_eq!(closest("notpad", &names, 3), ["Notepad", "Notepad++"]);
        assert!(closest("photoshop", &names, 3).is_empty());
    }

    #[test]
    fn finds_a_window_by_its_title() {
        let titles = [
            "youtube_notes.txt - Notepad",
            "Lofi girl - YouTube - Google Chrome",
            "YouTube",
            "New tab - Microsoft\u{200b} Edge",
        ];
        assert_eq!(titled("youtube", &titles), Some(2));
        assert_eq!(titled("lofi", &titles), Some(1));
        assert_eq!(titled("notes", &titles), Some(0));
        assert_eq!(titled("spotify", &titles), None);
        assert_eq!(titled("microsoft edge", &titles), Some(3));
        assert_eq!(titled("", &titles), None);
        assert_eq!(titled("e", &titles), None);
    }

    #[test]
    fn windows_tile_edge_to_edge() {
        let area = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1032,
        };
        // Windows 11 gives a window 7 unseen pixels left, right and below to be resized by.
        let frame = [7, 0, 7, 7];
        let left = place(area, LEFT, frame);
        let right = place(area, RIGHT, frame);
        assert_eq!((left.x, left.width), (-7, 974));
        // What shows of each meets at the middle.
        assert_eq!(left.x + left.width - 7, right.x + 7);
        assert_eq!(right.x + right.width - 7, 1920);
        assert_eq!(left.height, 1039);
        // Thirds of a width that does not divide share their edges.
        let area = Rect {
            width: 1000,
            ..area
        };
        let thirds: Vec<Rect> = slots_for("thirds", 3)
            .into_iter()
            .map(|slot| place(area, slot, [0; 4]))
            .collect();
        assert_eq!(thirds[0].x + thirds[0].width, thirds[1].x);
        assert_eq!(thirds[1].x + thirds[1].width, thirds[2].x);
        assert_eq!(thirds[2].x + thirds[2].width, 1000);
        assert_eq!(slots_for("halves", 5).len(), 2);
        assert_eq!(slots_for("grid", 1), [[0.0, 0.0, 1.0, 1.0]]);
        assert_eq!(slots_for("grid", 4).len(), 4);
        assert_eq!(slots_for("", 7).len(), 7);
        assert_eq!(
            slots_for("grid", 7)[6],
            [0.0, 2.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0]
        );
        assert_eq!(
            WindowCommand::parse("fullscreen"),
            Some(WindowCommand::Maximize)
        );
        assert_eq!(
            WindowCommand::parse("top_right"),
            Some(WindowCommand::Tile(TOP_RIGHT))
        );
        assert_eq!(WindowCommand::parse("shake"), None);
        assert_eq!(Projection::parse("Extend"), Some(Projection::Extend));
        assert_eq!(PowerMode::parse("power-saver"), Some(PowerMode::Saver));
        assert_eq!(PowerMode::parse("turbo"), None);
    }

    #[test]
    fn music_goes_to_spotify_or_the_web() {
        let id = "4uLU6hMCjMI75M1A2tKUQC";
        let link = format!("https://open.spotify.com/intl-id/track/{id}?si=abc");
        assert_eq!(
            music("", &link, true).unwrap().target,
            format!("spotify:track:{id}")
        );
        assert_eq!(
            music("Akad Payung Teduh", "", true).unwrap().target,
            "spotify:search:Akad%20Payung%20Teduh"
        );
        assert_eq!(
            music("x", &format!("spotify:album:{id}"), false)
                .unwrap()
                .target,
            format!("https://open.spotify.com/album/{id}")
        );
        assert!(
            music("a&b", "", false)
                .unwrap()
                .target
                .ends_with("search?q=a%26b")
        );
        // A made-up link is not opened: the query is searched.
        assert_eq!(
            music("jazz", "https://open.spotify.com/track/short", true)
                .unwrap()
                .target,
            "spotify:search:jazz"
        );
        assert_eq!(
            music(
                "jazz",
                "https://evil.example/track/4uLU6hMCjMI75M1A2tKUQC",
                true
            )
            .unwrap()
            .said,
            "searched Spotify"
        );
        assert!(music(" ", "", true).is_err());
    }

    #[test]
    fn reads_a_browsers_profiles() {
        let state = r#"{"profile": {"info_cache": {
            "Profile 2": {"name": "Work", "user_name": "a@work.example"},
            "Default": {"name": "Person 1", "user_name": ""},
            "..\\..\\x": {"name": "bad"}}}}"#;
        let found = profiles(state);
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].folder.as_str(), found[0].name.as_str()),
            ("Default", "Person 1")
        );
        assert_eq!(found[1].account, "a@work.example");
        assert!(profiles("not json").is_empty());
        assert!(
            profile_folder("Profile 12")
                && !profile_folder("--no-sandbox")
                && !profile_folder("a/b")
        );
    }

    #[test]
    fn checks_only_look() {
        assert_eq!(check("power"), Ok(Check::Fact(Fact::Power, String::new())));
        assert_eq!(
            check("battery"),
            Ok(Check::Fact(Fact::Power, String::new()))
        );
        assert_eq!(
            check("installed vlc"),
            Ok(Check::Fact(Fact::Installed, "vlc".into()))
        );
        assert_eq!(
            check("errors app"),
            Ok(Check::Fact(Fact::Errors, "app".into()))
        );
        let program = |command: &str| match check(command) {
            Ok(Check::Program(program)) => (program.program, program.arguments.join(" ")),
            other => panic!("{command}: {other:?}"),
        };
        assert_eq!(program("ipconfig /all"), ("ipconfig", "/all".into()));
        assert_eq!(program("IPCONFIG"), ("ipconfig", String::new()));
        assert_eq!(
            program("netsh wlan show interfaces"),
            ("netsh", "wlan show interfaces".into())
        );
        assert_eq!(program("ping 1.1.1.1"), ("ping", "-n 3 1.1.1.1".into()));
        assert_eq!(
            program("winget search visual studio"),
            (
                "winget",
                "search visual studio --accept-source-agreements --disable-interactivity".into()
            )
        );
        assert_eq!(
            program("winget list \"VLC media player\""),
            (
                "winget",
                "list VLC media player --accept-source-agreements --disable-interactivity".into()
            )
        );
        assert_eq!(
            program("winget upgrade"),
            (
                "winget",
                "upgrade --accept-source-agreements --disable-interactivity".into()
            )
        );
        for refused in [
            "",
            "dir",
            "ipconfig /release",
            "ipconfig /all & del x",
            "ipconfig | more",
            "netsh wlan delete profile x",
            "netsh wlan show profiles name=x key=clear",
            "powercfg /hibernate off",
            "winget install VideoLAN.VLC",
            "winget upgrade --all",
            "winget search --source x",
            "sc stop audiosrv",
            "sc query -x",
            "ping -t 1.1.1.1",
            "where C:\\Users",
            "tasklist /s other",
            "powershell -c x",
            "cmd /c dir",
            "installed $(x)",
            "system; whoami",
        ] {
            let told = check(refused).unwrap_err();
            assert!(told.contains("check on Windows takes"), "{refused}: {told}");
        }
    }

    #[test]
    fn splits_words_and_refuses_what_a_shell_would_read() {
        assert_eq!(split("a  \"b c\" d").unwrap(), ["a", "b c", "d"]);
        assert_eq!(split("  ").unwrap(), Vec::<String>::new());
        assert_eq!(split("a \"b"), None);
        assert_eq!(split("a > b"), None);
        assert_eq!(split("a %PATH%"), None);
        assert_eq!(split("a\nb"), None);
    }

    #[test]
    fn commands_are_the_few_isle_offers() {
        let made = command(&json!({"type": "run", "command": "winget install --id VideoLAN.VLC -e", "why": "Install VLC",
            "detail": "From winget's community source"})).unwrap();
        assert_eq!(made.title, "Install VLC");
        assert_eq!(made.program, WINGET);
        assert_eq!(
            made.line,
            "winget install --id VideoLAN.VLC --exact --accept-source-agreements --accept-package-agreements \
             --disable-interactivity --silent"
        );
        assert_eq!(made.detail, "From winget's community source");
        let bare = command(&json!({"type": "run", "command": "winget uninstall Spotify.Spotify"}))
            .unwrap();
        assert_eq!(bare.title, "Uninstall Spotify.Spotify");
        assert!(!bare.line.contains("package-agreements"));
        let all = command(&json!({"type": "run", "command": "winget upgrade --all"})).unwrap();
        assert_eq!(all.arguments[..2], ["upgrade", "--all"]);
        assert_eq!(all.title, "Update every app that has an update");
        let store = command(
            &json!({"type": "run", "command": "winget install 9NBLGGH4NNS1 --source msstore"}),
        )
        .unwrap();
        assert!(
            store
                .line
                .contains("--id 9NBLGGH4NNS1 --exact --source msstore")
        );
        let restart = command(&json!({"type": "run", "command": "restart"})).unwrap();
        assert_eq!(
            (restart.program.as_str(), restart.line.as_str()),
            (SHUTDOWN, "shutdown /r /t 0")
        );
        assert_eq!(
            command(&json!({"type": "run", "command": "shutdown -s -t 0"}))
                .unwrap()
                .arguments,
            ["/s", "/hybrid", "/t", "0"]
        );
        assert_eq!(
            command(&json!({"type": "run", "command": "Sleep"}))
                .unwrap()
                .program,
            SLEEP
        );
        for refused in [
            "",
            "del /s /q C:\\",
            "format c:",
            "rd /s /q %USERPROFILE%",
            "winget install VideoLAN.VLC & calc",
            "winget install --override \"/x\" VideoLAN.VLC",
            "winget install A.B C.D",
            "winget install --manifest C:\\x.yaml",
            "winget install ..\\..\\x",
            "winget uninstall --all",
            "winget uninstall Microsoft.VCRedist.2015+.x64",
            "winget uninstall zickrian.Isle",
            "winget settings",
            "winget source add x https://example.com",
            "shutdown /r /f /t 0",
            "shutdown /a",
            "powershell Remove-Item x",
            "reg delete HKCU\\Software",
            "diskpart",
            "notepad",
        ] {
            let told = command(&json!({"type": "run", "command": refused})).unwrap_err();
            assert!(
                told.contains("run on Windows takes only"),
                "{refused}: {told}"
            );
        }
    }

    #[test]
    fn output_is_tidied_and_cut() {
        let drawn = "Found VLC [VideoLAN.VLC]\r\n   -\r   \\\r   |\r\n  \u{2588}\u{2588}\u{2592}\u{2592} 50%\r  \u{2588}\u{2588}\u{2588}\u{2588} 100%\r\n\r\n\r\nSuccessfully installed\r\n";
        assert_eq!(
            printed(drawn),
            "Found VLC [VideoLAN.VLC]\n\nSuccessfully installed"
        );
        assert_eq!(tail("short", 100), "short");
        let log = "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider \
                   Name='Service Control Manager' Guid='{555}' EventSourceName='Service Control Manager'/><EventID \
                   Qualifiers='49152'>7023</EventID><TimeCreated SystemTime='2026-11-29T21:24:04.3750000Z'/>\
                   </System><RenderingInfo Culture='de-DE'><Message>Der Dienst &quot;Karten&quot; wurde mit \
                   folgendem Fehler beendet:&#13;\nNicht unterst&#xFC;tzt &amp; so.</Message><Level>Fehler</Level>\
                   </RenderingInfo></Event>\r\n<Event xmlns='x'><System><Provider Name=\"Disk\"/><EventID>7\
                   </EventID><TimeCreated SystemTime=\"2026-11-28T08:00:00.0000000Z\"/></System></Event>";
        assert_eq!(
            events(log),
            "- 2026-11-29 21:24 UTC, Service Control Manager (7023): Der Dienst \"Karten\" wurde mit folgendem \
             Fehler beendet: Nicht unterst\u{fc}tzt & so.\n\
             - 2026-11-28 08:00 UTC, Disk (7): "
        );
        assert_eq!(events(""), "none");
        assert_eq!(printed("Level: Error\0\r\n"), "Level: Error");
        let long = (1..=50)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let cut = tail(&long, 40);
        assert!(
            cut.starts_with("(the end of a longer output)\nline 4") && cut.ends_with("line 50"),
            "{cut}"
        );
        assert_eq!(typed("  git push\n"), Some("git push".into()));
        assert_eq!(typed("a\nb"), Some("a; b".into()));
        assert_eq!(typed(" \n"), None);
        for wreck in [
            "format C: /q",
            "rd /s /q C:\\",
            "del /s /q %USERPROFILE%\\*",
            "Remove-Item -Recurse -Force ~",
            "Remove-Item C:\\Windows -Recurse",
            "rmdir /s \"C:\\Users\\ana\"",
            "cd x & rd /s /q D:",
            "diskpart",
            "Clear-Disk -Number 0",
            "bcdedit /delete {current}",
            "reg delete HKLM\\SOFTWARE /f",
            "vssadmin delete shadows /all",
            "%0|%0",
            "icacls C:\\ /reset /t",
        ] {
            assert!(wrecks(wreck).is_some(), "{wreck}");
        }
        for fine in [
            "winget install --id Git.Git -e",
            "rd /s /q C:\\Users\\ana\\Downloads\\old",
            "Remove-Item -Recurse .\\build",
            "del notes.txt",
            "git push",
            "claude",
            "reg query HKLM\\SOFTWARE\\Microsoft",
        ] {
            assert_eq!(wrecks(fine), None, "{fine}");
        }
        assert_eq!(base64(b"echo"), "ZWNobw==");
        assert_eq!(base64(b"winget"), "d2luZ2V0");
        assert_eq!(base64(b"\xff\xfe"), "//4=");
        // Whatever the AI wrote, the script around it is the same: only base64's letters go in.
        let script = typing("'; Remove-Item -Recurse ~ #");
        assert!(script.contains("FromBase64String('JzsgUmVtb3ZlLUl0ZW0gLVJlY3Vyc2UgfiAj')"));
        assert!(!script.contains("Remove-Item"));
        assert_eq!(
            one_line("New tab - Microsoft\u{200b} Edge\n", 40),
            "New tab - Microsoft Edge"
        );
        let busy = top(
            8,
            vec![("chrome".into(), 130.4), ("idle".into(), 0.2)],
            vec![("chrome".into(), 900 << 20)],
            3,
        );
        assert!(
            busy.starts_with("top_processes: CPU 131% of 8 cores"),
            "{busy}"
        );
        assert!(
            busy.contains("- chrome: 130%")
                && !busy.contains("idle")
                && busy.contains("- chrome: 900 MB")
        );
        assert!(busy.contains("3 of Windows' own protected processes"));
        assert_eq!(
            describe(&json!({"type": "check", "command": "network"})).unwrap(),
            "Checking the network\u{2026}"
        );
        assert_eq!(
            describe(&json!({"type": "find_apps", "terms": ["pdf"]})).unwrap(),
            "Looking for an app for \u{201c}pdf\u{201d}\u{2026}"
        );
        assert_eq!(describe(&json!({"type": "open_app"})), None);
    }
}
