// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The top bar's menus as GNOME's Quick Settings have them, what `win/bar_menu.rs` draws: under a sign, a card
//! that does the job in place (the volume's slider, the microphone's and Wi-Fi's switches, the networks nearby, the
//! battery's time), with the page of Windows' Settings for the rest last. Measures in CSS px.

use crate::bar::wifi_arcs;

/// The card: how wide, its room inside, its head (the sign and the state), the line under it, how round, and how
/// far under the bar.
pub const WIDTH: f64 = 280.0;
pub const PAD: f64 = 6.0;
pub const HEAD: f64 = 46.0;
pub const LINE: f64 = 9.0;
pub const RADIUS: f64 = 14.0;
pub const BELOW: f64 = 6.0;
/// Each kind of line's height.
pub const SLIDER: f64 = 40.0;
pub const SWITCH: f64 = 36.0;
pub const ENTRY: f64 = 38.0;
pub const FACT: f64 = 26.0;
pub const ROW: f64 = 32.0;
/// From a line's edge to what is in it, a sign's size, and the switch's own size.
pub const INSET: f64 = 12.0;
pub const SIGN: f64 = 18.0;
pub const KNOB: (f64, f64) = (36.0, 20.0);
/// The slider: its track's thickness and its knob's size.
pub const TRACK: f64 = 4.0;
pub const THUMB: f64 = 16.0;
/// Networks nearby shown at most.
pub const MOST_NETWORKS: usize = 6;
/// A notch of the wheel, or an arrow key, moves the volume this much (Windows' own volume flyout's step).
pub const STEP: f64 = 0.02;
/// What Windows counts as one notch of the wheel (WHEEL_DELTA).
pub const NOTCH: f64 = 120.0;

/// What a line does when clicked, or with Enter or Space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// The default output muted (true) or heard again.
    Mute(bool),
    /// The default microphone muted, or heard again.
    MicrophoneMute(bool),
    /// Wi-Fi's radio on or off.
    WiFi(bool),
    /// Joins the network nearby with this name.
    Join(String),
    /// Opens a page of Windows' Settings.
    Open(&'static str),
}

/// The sign at the start of an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sign {
    /// An app's own icon, by the key its picture is kept under.
    App(String),
    /// Wi-Fi with its arcs lit (0 to 3).
    WiFi(u8),
}

/// A line of the card.
#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    /// The volume, 0 to 1, from its speaker (slashed while muted) to its end.
    Slider { level: f64, muted: bool },
    /// A switch, its words before it.
    Switch {
        label: &'static str,
        on: bool,
        act: Act,
    },
    /// Something to read.
    Fact(String),
    /// An app or a network: its sign, its name, a word under it, and what a click does (none: only to read).
    Entry {
        sign: Sign,
        name: String,
        detail: String,
        act: Option<Act>,
    },
    /// A page of Windows' Settings: always the last line, for all the card does not do.
    Open(&'static str, &'static str),
}

impl Control {
    pub fn height(&self) -> f64 {
        match self {
            Control::Slider { .. } => SLIDER,
            Control::Switch { .. } => SWITCH,
            Control::Fact(_) => FACT,
            Control::Entry { .. } => ENTRY,
            Control::Open(..) => ROW,
        }
    }

    /// What it does when clicked, or chosen from the keyboard: the slider has its own ways.
    pub fn act(&self) -> Option<Act> {
        match self {
            Control::Switch { act, .. } => Some(act.clone()),
            Control::Entry { act, .. } => act.clone(),
            Control::Open(_, page) => Some(Act::Open(page)),
            Control::Slider { .. } | Control::Fact(_) => None,
        }
    }

    /// Whether Tab stops at it.
    pub fn focusable(&self) -> bool {
        matches!(self, Control::Slider { .. }) || self.act().is_some()
    }
}

/// A card: its head's words, then its lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub title: String,
    pub state: String,
    pub controls: Vec<Control>,
}

impl Menu {
    /// Where its lines start, below its head and the line under it.
    pub fn first_top() -> f64 {
        PAD + HEAD + LINE
    }

    /// Each line's top and height.
    pub fn layout(&self) -> Vec<(f64, f64)> {
        let mut top = Self::first_top();
        self.controls
            .iter()
            .map(|control| {
                let at = (top, control.height());
                top += at.1;
                at
            })
            .collect()
    }

    pub fn height(&self) -> f64 {
        Self::first_top() + self.controls.iter().map(Control::height).sum::<f64>() + PAD
    }

    /// As tall as `room` lets it be: networks nearby left out from the last (the weakest) until it fits; what it
    /// does besides is never left out.
    pub fn fit(mut self, room: f64) -> Self {
        while self.height() > room {
            let Some(last) = self.controls.iter().rposition(|control| {
                matches!(
                    control,
                    Control::Entry {
                        sign: Sign::WiFi(..),
                        ..
                    }
                )
            }) else {
                break;
            };
            self.controls.remove(last);
        }
        self
    }

    /// The next line Tab (`forward`) or Shift+Tab stops at from `now`, round from the end to the start.
    pub fn next_focus(&self, now: Option<usize>, forward: bool) -> Option<usize> {
        let stops: Vec<usize> = (0..self.controls.len())
            .filter(|&i| self.controls[i].focusable())
            .collect();
        let at = now.and_then(|now| stops.iter().position(|&i| i == now));
        let next = match (at, forward) {
            (None, true) => 0,
            (None, false) => stops.len().checked_sub(1)?,
            (Some(at), true) => (at + 1) % stops.len(),
            (Some(at), false) => (at + stops.len() - 1) % stops.len(),
        };
        stops.get(next).copied()
    }
}

/// The slider's track across a card `width` wide (both in pixels at `scale`): from after the speaker to before
/// the card's inset at the right.
pub fn track(width: f64, scale: f64) -> (f64, f64) {
    (
        (PAD + INSET + SIGN + 10.0) * scale,
        width - (PAD + INSET) * scale,
    )
}

/// The level at `x` on a track from `left` to `right`: 0 to 1, whatever beyond its ends.
pub fn level_at(x: f64, (left, right): (f64, f64)) -> f64 {
    if right <= left {
        return 0.0;
    }
    ((x - left) / (right - left)).clamp(0.0, 1.0)
}

/// The volume after the wheel turned `delta` (WHEEL_DELTA a notch, up louder), or an arrow key (`delta` NOTCH).
pub fn stepped(level: f64, delta: f64) -> f64 {
    let level = if level.is_finite() { level } else { 0.0 };
    // Onto Windows' own steps, so the wheel goes 40, 42, 44 and not 41.3, 43.3.
    (((level + delta / NOTCH * STEP) / STEP).round() * STEP).clamp(0.0, 1.0)
}

/// The volume's card: its level and its output's name above, the slider, a switch for mute.
pub fn volume_menu(level: f32, muted: bool, device: &str) -> Menu {
    let reading = crate::osd::volume(level, muted, device);
    Menu {
        title: if muted {
            "Volume muted".into()
        } else {
            format!("Volume {}", reading.text)
        },
        state: if reading.subtitle.is_empty() {
            "Sound output".into()
        } else {
            reading.subtitle
        },
        controls: vec![
            Control::Slider {
                level: f64::from(level).clamp(0.0, 1.0),
                muted,
            },
            Control::Switch {
                label: "Mute",
                on: muted,
                act: Act::Mute(!muted),
            },
            Control::Open("Sound settings", "ms-settings:sound"),
        ],
    }
}

/// An app that uses the microphone, as the consent store names it: a program by its path ("#" for each "\"), or
/// an app by its package's family name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Consenting {
    Program(String),
    Package(String),
}

/// What the consent store's key `key` (under "NonPackaged" when `program`) names.
pub fn consenting(key: &str, program: bool) -> Consenting {
    if program {
        Consenting::Program(key.replace('#', "\\"))
    } else {
        Consenting::Package(key.to_owned())
    }
}

/// A package's family name as words for a person: "Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe" is "Windows Sound
/// Recorder" (its name's last part, its words apart).
pub fn package_words(family: &str) -> String {
    let name = family.split('_').next().unwrap_or(family);
    let last = name.rsplit('.').next().unwrap_or(name);
    let mut words = String::new();
    let mut before: Option<char> = None;
    for c in last.chars() {
        if c.is_uppercase() && before.is_some_and(|b| b.is_lowercase()) {
            words.push(' ');
        }
        words.push(c);
        before = Some(c);
    }
    if words.is_empty() {
        family.to_owned()
    } else {
        words
    }
}

/// The microphone's card: the apps using it now, by name with their icon (key), and a switch to mute it (none
/// where there is no microphone to mute).
pub fn microphone_menu(apps: &[(String, String)], muted: Option<bool>) -> Menu {
    let state = match (muted, apps) {
        (Some(true), _) => "Muted".to_owned(),
        (_, [one]) => format!("In use by {}", one.0),
        (_, []) => "In use by an app".to_owned(),
        (_, many) => format!("In use by {} apps", many.len()),
    };
    let mut controls: Vec<Control> = apps
        .iter()
        .map(|(name, key)| Control::Entry {
            sign: Sign::App(key.clone()),
            name: name.clone(),
            detail: "Using the microphone".into(),
            act: None,
        })
        .collect();
    if let Some(muted) = muted {
        controls.push(Control::Switch {
            label: "Mute microphone",
            on: muted,
            act: Act::MicrophoneMute(!muted),
        });
    }
    controls.push(Control::Open(
        "Microphone settings",
        "ms-settings:privacy-microphone",
    ));
    Menu {
        title: "Microphone".into(),
        state,
        controls,
    }
}

/// A Wi-Fi network nearby.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nearby {
    pub name: String,
    /// Windows' signal quality, 0 to 100.
    pub quality: u8,
    pub secured: bool,
    /// Windows has a profile for it: it joins it with what it knows.
    pub known: bool,
    pub connected: bool,
}

/// Wi-Fi's arcs for Windows' signal quality (0 to 100), as its bars (`wifi_arcs`).
pub fn quality_arcs(quality: u8) -> u8 {
    wifi_arcs(Some(((u16::from(quality.min(100)) + 10) / 20) as u8))
}

/// The signal in words, for the card's head.
pub fn signal_words(arcs: u8) -> &'static str {
    match arcs {
        0 => "Weak signal",
        1 => "Fair signal",
        2 => "Good signal",
        _ => "Excellent signal",
    }
}

/// What Isle knows of the network: what it is on (`crate::win` names it), its name, Wi-Fi's radio (none where
/// Windows lets no app switch it, or there is none), and the networks nearby (none where Windows does not let Isle
/// see them).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetworkState {
    /// None, a cable, or Wi-Fi with its arcs.
    pub wifi_arcs: Option<u8>,
    pub online: bool,
    pub name: Option<String>,
    pub radio: Option<bool>,
    pub nearby: Option<Vec<Nearby>>,
}

/// The network's card: what it is on and how well, Wi-Fi's switch, the networks nearby (the one on first, then the
/// strongest), those it can join with a click.
pub fn network_menu(state: &NetworkState) -> Menu {
    let (title, words) = match (state.online, state.wifi_arcs) {
        (false, _) => ("No network".to_owned(), "Not connected".to_owned()),
        (true, Some(arcs)) => (
            state.name.clone().unwrap_or_else(|| "Wi-Fi".into()),
            format!("Connected \u{2022} {}", signal_words(arcs)),
        ),
        (true, None) => ("Ethernet".to_owned(), "Connected".to_owned()),
    };
    let mut controls = Vec::new();
    if let Some(on) = state.radio {
        controls.push(Control::Switch {
            label: "Wi-Fi",
            on,
            act: Act::WiFi(!on),
        });
    }
    match (&state.nearby, state.radio) {
        (_, Some(false)) => {}
        (Some(nearby), _) => {
            let mut nearby = nearby.clone();
            nearby.sort_by(|a, b| {
                b.connected
                    .cmp(&a.connected)
                    .then(b.quality.cmp(&a.quality))
            });
            nearby.dedup_by(|a, b| a.name == b.name);
            controls.extend(nearby.into_iter().take(MOST_NETWORKS).map(|network| {
                let detail = match (network.connected, network.known, network.secured) {
                    (true, ..) => "Connected",
                    (_, true, _) => "Saved",
                    (_, _, false) => "Open",
                    _ => "Secured \u{2022} join in Settings",
                };
                let act = match (network.connected, network.known, network.secured) {
                    (true, ..) => None,
                    (_, true, _) | (_, _, false) => Some(Act::Join(network.name.clone())),
                    _ => Some(Act::Open("ms-settings:network-wifi")),
                };
                Control::Entry {
                    sign: Sign::WiFi(quality_arcs(network.quality)),
                    name: network.name,
                    detail: detail.into(),
                    act,
                }
            }));
        }
        (None, _) if state.radio.is_some() => controls.push(Control::Fact(
            "Windows shows networks nearby only to apps it lets use the location".into(),
        )),
        _ => {}
    }
    controls.push(Control::Open("Network settings", "ms-settings:network"));
    Menu {
        title,
        state: words,
        controls,
    }
}

/// The battery as Windows says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BatteryState {
    pub percent: u8,
    pub plugged: bool,
    pub charging: bool,
    /// Seconds left on the battery, as Windows reckons them (none while it can't).
    pub left: Option<u32>,
    /// Seconds until full, at the rate it charges now.
    pub to_full: Option<u32>,
    pub saver: bool,
}

/// "2 h 5 min", "40 min", "under a minute".
pub fn duration_words(seconds: u32) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) => "under a minute".into(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Seconds until full from what the battery holds and can hold (mWh) and how fast it charges (mW); none while it
/// doesn't charge or can't say.
pub fn to_full(remaining: Option<i32>, full: Option<i32>, rate: Option<i32>) -> Option<u32> {
    let (remaining, full, rate) = (remaining?, full?, rate?);
    (rate > 0 && full > remaining)
        .then(|| (f64::from(full - remaining) / f64::from(rate) * 3600.0).round() as u32)
}

/// The battery's card: how full, whether it charges, how long it lasts or until full, and Battery saver's state
/// (Windows gives no app a way to switch it).
pub fn battery_menu(state: &BatteryState) -> Menu {
    let full = state.plugged && state.percent >= 100 && !state.charging;
    let words = match (state.plugged, state.charging, full) {
        (_, _, true) => "Fully charged",
        (true, true, _) => "Charging",
        (true, false, _) => "Plugged in, not charging",
        _ => "On battery",
    };
    let mut controls = Vec::new();
    let time = match (state.plugged, state.charging) {
        (false, _) => state
            .left
            .map(|left| format!("{} left", duration_words(left))),
        (true, true) => state
            .to_full
            .map(|to_full| format!("Full in {}", duration_words(to_full))),
        _ => None,
    };
    controls.extend(time.map(Control::Fact));
    controls.push(Control::Fact(
        if state.saver {
            "Battery saver is on"
        } else {
            "Battery saver is off"
        }
        .into(),
    ));
    controls.push(Control::Open(
        "Battery settings",
        "ms-settings:batterysaver",
    ));
    Menu {
        title: format!("Battery {}%", state.percent.min(100)),
        state: words.into(),
        controls,
    }
}

/// Where the card goes (its left and top, screen pixels): its middle under its `button` (left, right), within the
/// display's `left`..`right` less `edge`, `below` under the bar's `bottom`.
pub fn place(
    button: (i32, i32),
    width: i32,
    (left, right): (i32, i32),
    bottom: i32,
    edge: i32,
) -> (i32, i32) {
    let x = ((button.0 + button.1 - width) / 2)
        .min(right - edge - width)
        .max(left + edge);
    (x, bottom + edge)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(name: &str, quality: u8, secured: bool, known: bool, connected: bool) -> Nearby {
        Nearby {
            name: name.into(),
            quality,
            secured,
            known,
            connected,
        }
    }

    #[test]
    fn the_volume_card_slides_mutes_and_opens_settings_last() {
        let menu = volume_menu(0.42, false, "Speakers");
        assert_eq!(
            (menu.title.as_str(), menu.state.as_str()),
            ("Volume 42%", "Speakers")
        );
        assert!(matches!(
            menu.controls[0],
            Control::Slider { muted: false, .. }
        ));
        assert_eq!(menu.controls[1].act(), Some(Act::Mute(true)));
        assert_eq!(
            menu.controls.last().unwrap().act(),
            Some(Act::Open("ms-settings:sound"))
        );
        let muted = volume_menu(0.42, true, "");
        assert_eq!(
            (muted.title.as_str(), muted.state.as_str()),
            ("Volume muted", "Sound output")
        );
        assert_eq!(muted.controls[1].act(), Some(Act::Mute(false)));
    }

    #[test]
    fn the_slider_maps_its_track_and_steps_as_windows() {
        let (left, right) = track(280.0, 1.0);
        assert!(left > (PAD + INSET + SIGN) && right == 280.0 - PAD - INSET);
        assert_eq!(level_at(left, (left, right)), 0.0);
        assert_eq!(level_at(right, (left, right)), 1.0);
        assert_eq!(level_at((left + right) / 2.0, (left, right)), 0.5);
        assert_eq!(level_at(-50.0, (left, right)), 0.0);
        assert_eq!(level_at(900.0, (left, right)), 1.0);
        assert_eq!(level_at(5.0, (10.0, 10.0)), 0.0);
        // At every scale the track keeps its insets in proportion.
        for scale in [1.0, 1.25, 1.5, 1.75, 2.625] {
            let (l, r) = track(WIDTH * scale, scale);
            assert!((l - left * scale).abs() < 1e-9 && (r - right * scale).abs() < 1e-9);
        }
        // A notch up or down is 2%, onto Windows' steps, never past the ends.
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(close(stepped(0.40, NOTCH), 0.42));
        assert!(close(stepped(0.40, -NOTCH), 0.38));
        assert!(close(stepped(0.413, NOTCH), 0.44));
        assert!(close(stepped(0.40, 3.0 * NOTCH), 0.46));
        assert_eq!(stepped(0.99, NOTCH), 1.0);
        assert_eq!(stepped(0.01, -NOTCH), 0.0);
        assert_eq!(stepped(f64::NAN, NOTCH), STEP);
    }

    #[test]
    fn the_microphone_card_names_who_uses_it_and_mutes_it() {
        let apps = vec![("Firefox".to_owned(), "C:\\firefox.exe".to_owned())];
        let menu = microphone_menu(&apps, Some(false));
        assert_eq!(menu.state, "In use by Firefox");
        assert!(
            matches!(&menu.controls[0], Control::Entry { name, act: None, .. } if name == "Firefox")
        );
        assert_eq!(menu.controls[1].act(), Some(Act::MicrophoneMute(true)));
        assert_eq!(
            menu.controls.last().unwrap().act(),
            Some(Act::Open("ms-settings:privacy-microphone"))
        );
        assert_eq!(microphone_menu(&apps, Some(true)).state, "Muted");
        let two = [apps[0].clone(), ("Teams".into(), "teams".into())];
        assert_eq!(microphone_menu(&two, None).state, "In use by 2 apps");
        // No microphone to mute: no switch.
        let none = microphone_menu(&[], None);
        assert_eq!(none.state, "In use by an app");
        assert_eq!(none.controls.len(), 1);
    }

    #[test]
    fn the_consent_store_s_apps_read_as_names() {
        assert_eq!(
            consenting("C:#Program Files#Mozilla Firefox#firefox.exe", true),
            Consenting::Program(r"C:\Program Files\Mozilla Firefox\firefox.exe".into())
        );
        assert_eq!(
            consenting("Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe", false),
            Consenting::Package("Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe".into())
        );
        assert_eq!(
            package_words("Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe"),
            "Windows Sound Recorder"
        );
        assert_eq!(package_words("MSTeams_8wekyb3d8bbwe"), "MSTeams");
        assert_eq!(package_words("Zoom"), "Zoom");
        assert_eq!(package_words(""), "");
    }

    #[test]
    fn the_network_card_says_what_it_is_on_and_joins_what_it_can() {
        let state = NetworkState {
            wifi_arcs: Some(2),
            online: true,
            name: Some("Home".into()),
            radio: Some(true),
            nearby: Some(vec![
                network("Cafe", 90, false, false, false),
                network("Home", 60, true, true, true),
                network("Office", 30, true, true, false),
                network("Neighbour", 95, true, false, false),
                network("Cafe", 40, false, false, false),
            ]),
        };
        let menu = network_menu(&state);
        assert_eq!(
            (menu.title.as_str(), menu.state.as_str()),
            ("Home", "Connected \u{2022} Good signal")
        );
        assert_eq!(menu.controls[0].act(), Some(Act::WiFi(false)));
        let names: Vec<(&str, Option<Act>)> = menu.controls[1..menu.controls.len() - 1]
            .iter()
            .map(|c| match c {
                Control::Entry { name, act, .. } => (name.as_str(), act.clone()),
                other => panic!("{other:?}"),
            })
            .collect();
        // The one on first, then the strongest; a name once; a secured unknown one opens Settings.
        assert_eq!(
            names,
            [
                ("Home", None),
                ("Neighbour", Some(Act::Open("ms-settings:network-wifi"))),
                ("Cafe", Some(Act::Join("Cafe".into()))),
                ("Office", Some(Act::Join("Office".into()))),
            ]
        );
        assert_eq!(
            menu.controls.last().unwrap().act(),
            Some(Act::Open("ms-settings:network"))
        );
        // Wi-Fi off: its switch, nothing nearby.
        let off = network_menu(&NetworkState {
            radio: Some(false),
            online: false,
            wifi_arcs: None,
            ..state.clone()
        });
        assert_eq!(off.title, "No network");
        assert_eq!(off.controls.len(), 2);
        // Nearby not to be seen: said so. No radio to switch (or not allowed): no switch.
        let blind = network_menu(&NetworkState {
            nearby: None,
            ..state.clone()
        });
        assert!(matches!(blind.controls[1], Control::Fact(_)));
        let cable = network_menu(&NetworkState {
            online: true,
            wifi_arcs: None,
            radio: None,
            nearby: None,
            name: None,
        });
        assert_eq!(
            (cable.title.as_str(), cable.state.as_str()),
            ("Ethernet", "Connected")
        );
        assert_eq!(cable.controls.len(), 1);
        // Signal quality onto the arcs.
        assert_eq!(
            [0, 9, 10, 49, 50, 89, 90, 100].map(quality_arcs),
            [0, 0, 1, 1, 2, 2, 3, 3]
        );
    }

    #[test]
    fn the_battery_card_says_how_long_and_battery_saver() {
        let on_battery = BatteryState {
            percent: 64,
            left: Some(2 * 3600 + 15 * 60),
            ..Default::default()
        };
        let menu = battery_menu(&on_battery);
        assert_eq!(
            (menu.title.as_str(), menu.state.as_str()),
            ("Battery 64%", "On battery")
        );
        assert_eq!(menu.controls[0], Control::Fact("2 h 15 min left".into()));
        assert_eq!(
            menu.controls[1],
            Control::Fact("Battery saver is off".into())
        );
        let charging = BatteryState {
            percent: 40,
            plugged: true,
            charging: true,
            to_full: Some(40 * 60),
            saver: true,
            ..Default::default()
        };
        let menu = battery_menu(&charging);
        assert_eq!(menu.state, "Charging");
        assert_eq!(menu.controls[0], Control::Fact("Full in 40 min".into()));
        assert_eq!(
            menu.controls[1],
            Control::Fact("Battery saver is on".into())
        );
        let full = BatteryState {
            percent: 100,
            plugged: true,
            ..Default::default()
        };
        assert_eq!(battery_menu(&full).state, "Fully charged");
        let held = BatteryState {
            percent: 80,
            plugged: true,
            ..Default::default()
        };
        assert_eq!(battery_menu(&held).state, "Plugged in, not charging");
        assert_eq!(battery_menu(&held).controls.len(), 2);
        // The time to full from the battery's report; none while it doesn't charge.
        assert_eq!(
            to_full(Some(20_000), Some(50_000), Some(30_000)),
            Some(3600)
        );
        assert_eq!(to_full(Some(20_000), Some(50_000), Some(0)), None);
        assert_eq!(to_full(Some(50_000), Some(50_000), Some(10_000)), None);
        assert_eq!(to_full(None, Some(50_000), Some(10_000)), None);
        assert_eq!(duration_words(30), "under a minute");
        assert_eq!(duration_words(7200), "2 h");
        assert_eq!(duration_words(65 * 60), "1 h 5 min");
    }

    #[test]
    fn tab_goes_round_what_can_be_used() {
        let menu = Menu {
            title: String::new(),
            state: String::new(),
            controls: vec![
                Control::Slider {
                    level: 0.5,
                    muted: false,
                },
                Control::Fact("read".into()),
                Control::Switch {
                    label: "Mute",
                    on: false,
                    act: Act::Mute(true),
                },
                Control::Entry {
                    sign: Sign::App(String::new()),
                    name: String::new(),
                    detail: String::new(),
                    act: None,
                },
                Control::Open("Settings", "ms-settings:sound"),
            ],
        };
        assert_eq!(menu.next_focus(None, true), Some(0));
        assert_eq!(menu.next_focus(Some(0), true), Some(2));
        assert_eq!(menu.next_focus(Some(2), true), Some(4));
        assert_eq!(menu.next_focus(Some(4), true), Some(0));
        assert_eq!(menu.next_focus(None, false), Some(4));
        assert_eq!(menu.next_focus(Some(0), false), Some(4));
        let none = Menu {
            controls: vec![Control::Fact(String::new())],
            ..menu
        };
        assert_eq!(none.next_focus(None, true), None);
    }

    #[test]
    fn the_card_fits_the_screen_below_the_bar() {
        let many = NetworkState {
            wifi_arcs: Some(3),
            online: true,
            name: Some("A".into()),
            radio: Some(true),
            nearby: Some(
                (0..6)
                    .map(|i| network(&format!("N{i}"), 90 - i * 10, false, false, i == 0))
                    .collect(),
            ),
        };
        let menu = network_menu(&many);
        let tall = menu.height();
        assert_eq!(tall, PAD + HEAD + LINE + SWITCH + 6.0 * ENTRY + ROW + PAD);
        // Each line's place follows the last.
        let layout = menu.layout();
        assert_eq!(layout[0].0, PAD + HEAD + LINE);
        for pair in layout.windows(2) {
            assert_eq!(pair[1].0, pair[0].0 + pair[0].1);
        }
        // Short of room, the weakest networks go first, the switch and Settings stay.
        let fitted = menu.clone().fit(tall - ENTRY - 1.0);
        assert!(fitted.height() <= tall - ENTRY - 1.0);
        assert_eq!(fitted.controls.len(), menu.controls.len() - 2);
        assert!(matches!(fitted.controls[0], Control::Switch { .. }));
        assert!(matches!(fitted.controls.last(), Some(Control::Open(..))));
        assert_eq!(menu.clone().fit(10.0).controls.len(), 2);
        // Under its button, never past the display's edges.
        assert_eq!(place((900, 940), 280, (0, 1920), 40, 6), (780, 46));
        assert_eq!(place((1880, 1910), 280, (0, 1920), 40, 6), (1634, 46));
        assert_eq!(place((0, 20), 280, (0, 1920), 40, 6), (6, 46));
        assert_eq!(place((1900, 1910), 490, (1920, 3840), 40, 6), (1926, 46));
    }
}
