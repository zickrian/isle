// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Connected Bluetooth devices and the computer's battery, apart from Windows: which device shows and when it is
//! told of (isled's system/bluetooth.rs), when the battery is worth an alert (its system/power.rs), each device's
//! icon (BlueZ's names for a device's class, then widgets.js's `deviceIcon`), and what each alert says
//! (alerts.js's `system`).

use isle_core::battery::{DeviceBatteries, low_level};

/// At or under this a battery is low: its level turns red (LOW_BATTERY in widgets.js).
pub const LOW_BATTERY: u8 = 20;
/// A device that connects is told of once it has held this long, its battery read by then (BATTERY_GRACE).
pub const BATTERY_GRACE_MS: i64 = 2500;
/// Plugged in and out again within this, as a charge limit can make a battery seem to, alerts once (FLAP_WINDOW).
pub const FLAP_WINDOW_MS: i64 = 30_000;
/// How long an alert shows: a change (STATUS_DURATION), and a low battery (REMINDER_DURATION) in alerts.js.
pub const STATUS_MS: u32 = 2600;
pub const REMINDER_MS: u32 = 8000;

/// BlueZ's icon name for a classic device's class of device (`class_to_icon` in BlueZ's dbus-common.c), which
/// GNOME shows: the class's major and minor parts rebuilt as one number.
pub fn class_icon(major: u32, minor: u32) -> Option<&'static str> {
    let class = (major & 0x1f) << 8 | (minor & 0x3f) << 2;
    match (class & 0x1f00) >> 8 {
        0x01 => Some("computer"),
        0x02 => match (class & 0xfc) >> 2 {
            0x01 | 0x02 | 0x03 | 0x05 => Some("phone"),
            0x04 => Some("modem"),
            _ => None,
        },
        0x03 => Some("network-wireless"),
        0x04 => match (class & 0xfc) >> 2 {
            0x01 | 0x02 => Some("audio-headset"),
            0x06 => Some("audio-headphones"),
            0x0b..=0x0d => Some("camera-video"),
            _ => Some("audio-card"),
        },
        0x05 => match (class & 0xc0) >> 6 {
            0x00 => matches!((class & 0x1e) >> 2, 0x01 | 0x02).then_some("input-gaming"),
            0x01 => Some("input-keyboard"),
            0x02 => Some(if (class & 0x1e) >> 2 == 0x05 {
                "input-tablet"
            } else {
                "input-mouse"
            }),
            _ => None,
        },
        0x06 if class & 0x80 != 0 => Some("printer"),
        0x06 if class & 0x20 != 0 => Some("camera-photo"),
        _ => None,
    }
}

/// BlueZ's icon name for a Bluetooth LE device's appearance (`gap_appearance_to_icon`), and the Bluetooth SIG's
/// audio categories newer BlueZ names the same way (a speaker, earbuds or a headset).
pub fn appearance_icon(appearance: u32) -> Option<&'static str> {
    match (appearance & 0xffc0) >> 6 {
        0x01 => Some("phone"),
        0x02 => Some("computer"),
        0x05 => Some("video-display"),
        0x0a => Some("multimedia-player"),
        0x0b => Some("scanner"),
        0x0f => match appearance & 0x3f {
            0x01 => Some("input-keyboard"),
            0x02 => Some("input-mouse"),
            0x03 | 0x04 => Some("input-gaming"),
            0x05 => Some("input-tablet"),
            0x08 => Some("scanner"),
            _ => None,
        },
        0x21 => Some("audio-speakers"),
        0x25 => Some("audio-headphones"),
        _ => None,
    }
}

/// Isle's own icon for a device by BlueZ's name for its kind (widgets.js's `deviceIcon` through OWN_ICONS): one
/// Isle has none for (a printer, a watch) gets Bluetooth's.
pub fn device_icon(name: &str) -> &'static str {
    // OWN_ICONS' keys a device's kind can have, longest first as `ownName` tries them; a "-symbolic" at the end, and
    // a part after a key (BlueZ's "camera-video"), go by the key.
    const OWN: [(&str, &str); 13] = [
        ("network-wireless", "isle-wifi-symbolic"),
        ("audio-headphones", "isle-headphones-symbolic"),
        ("audio-speakers", "isle-speaker-device-symbolic"),
        ("input-keyboard", "isle-keyboard-symbolic"),
        ("video-display", "isle-display-symbolic"),
        ("audio-headset", "isle-headphones-symbolic"),
        ("input-gaming", "isle-gamepad-symbolic"),
        ("input-tablet", "isle-tablet-symbolic"),
        ("input-mouse", "isle-mouse-symbolic"),
        ("audio-card", "isle-speaker-2-symbolic"),
        ("computer", "isle-laptop-symbolic"),
        ("camera", "isle-video-symbolic"),
        ("phone", "isle-phone-symbolic"),
    ];
    let base = name.strip_suffix("-symbolic").unwrap_or(name);
    OWN.iter()
        .find(|(key, _)| {
            base == *key
                || base
                    .strip_prefix(key)
                    .and_then(|rest| rest.strip_prefix('-'))
                    .is_some_and(|state| !other_state(state))
        })
        .map_or("isle-bluetooth-symbolic", |(_, icon)| icon)
}

/// A state a key's glyph does not show ("camera-disabled" is not "camera"): OTHER_STATE in widgets.js.
fn other_state(rest: &str) -> bool {
    const STATES: [&str; 10] = [
        "disabled",
        "muted",
        "off",
        "offline",
        "disconnected",
        "none",
        "no-route",
        "acquiring",
        "error",
        "blocked",
    ];
    STATES.iter().any(|state| {
        rest == *state
            || rest.starts_with(&format!("{state}-"))
            || rest.ends_with(&format!("-{state}"))
            || rest.contains(&format!("-{state}-"))
    })
}

/// A battery on its side; at or under LOW_BATTERY the low one (alerts.js's `batteryIcon`).
pub fn battery_icon(percent: f64) -> &'static str {
    if percent <= f64::from(LOW_BATTERY) {
        "isle-battery-low-symbolic"
    } else {
        "isle-battery-symbolic"
    }
}

/// "42%", rounded (alerts.js's `percentText`).
pub fn percent_text(value: f64) -> String {
    format!("{}%", value.round() as i64)
}

/// A connected device as the page and its alerts show it.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// What tells it from the others (its place in Windows' list of devices).
    pub id: String,
    pub name: String,
    /// Isle's icon for its kind.
    pub icon: &'static str,
    /// Its battery, 0 to 100, if it says.
    pub battery: Option<u8>,
}

/// What is worth telling of a device.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Connected(Device),
    Disconnected(Device),
    /// Its battery went under a low level (20, 10 or 5%), its level now in `battery`.
    Low(Device),
}

/// The connected devices shown, in the order they came, and those still settling.
#[derive(Debug, Default)]
pub struct Bluetooth {
    shown: Vec<Device>,
    /// Connected, told of once BATTERY_GRACE_MS has passed (by their id, and since when).
    waiting: Vec<(String, i64)>,
    lows: DeviceBatteries,
    /// Windows has listed what was there as Isle started: those are shown without an alert.
    started: bool,
}

impl Bluetooth {
    /// The devices shown, in order.
    pub fn devices(&self) -> &[Device] {
        &self.shown
    }

    /// The devices connected `now` (epoch ms) as Windows says; `complete` once it has listed all it knew at the
    /// start. What to tell of.
    pub fn update(&mut self, now: i64, connected: &[Device], complete: bool) -> Vec<Event> {
        if !self.started {
            if complete {
                self.started = true;
                self.shown = connected.to_vec();
            }
            return Vec::new();
        }
        let mut events = Vec::new();
        let here = |id: &str| connected.iter().find(|device| device.id == id);
        // Gone: told of, if it had been shown; one that went before it was is no news.
        let mut kept = Vec::new();
        for device in std::mem::take(&mut self.shown) {
            match here(&device.id) {
                Some(now) => {
                    let mut next = now.clone();
                    // Its first reading (or one before it is told of) is no way down.
                    if let (Some(before), Some(level)) = (device.battery, now.battery)
                        && self.lows.reading(&device.id, before, level).is_some()
                    {
                        events.push(Event::Low(next.clone()));
                    }
                    if next.battery.is_none() {
                        next.battery = device.battery;
                    }
                    kept.push(next);
                }
                None => {
                    self.lows.forget(&device.id);
                    events.push(Event::Disconnected(device));
                }
            }
        }
        self.shown = kept;
        self.waiting.retain(|(id, _)| here(id).is_some());
        for device in connected {
            let known = self.shown.iter().any(|d| d.id == device.id)
                || self.waiting.iter().any(|(id, _)| *id == device.id);
            if !known {
                self.waiting.push((device.id.clone(), now));
            }
        }
        // Held long enough: shown at the end, and told of with its battery as it is by now.
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|(_, since)| now - since >= BATTERY_GRACE_MS);
        self.waiting = waiting;
        for (id, _) in due {
            if let Some(device) = here(&id) {
                self.shown.push(device.clone());
                events.push(Event::Connected(device.clone()));
            }
        }
        events
    }

    /// When the next device waiting is due to be told of (epoch ms).
    pub fn next_due(&self) -> Option<i64> {
        self.waiting
            .iter()
            .map(|(_, since)| since + BATTERY_GRACE_MS)
            .min()
    }
}

/// The computer's battery as Windows reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Battery {
    pub percent: f64,
    /// On the charger, charging or not.
    pub plugged: bool,
    /// On the charger and full.
    pub full: bool,
}

/// What is worth telling of the computer's battery.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PowerEvent {
    Plugged { plugged: bool, percent: f64 },
    Low { percent: f64 },
    Full,
}

/// The battery's last reading and its alerts so far (power.rs's watch loop).
#[derive(Debug, Default)]
pub struct Power {
    previous: Option<Battery>,
    /// When the charger last was told of (epoch ms).
    told_plug: Option<i64>,
    /// The lowest level warned about since the charger was unplugged.
    warned: Option<f64>,
}

impl Power {
    /// A new reading at `now` (epoch ms), none without a battery; what to tell of.
    pub fn reading(&mut self, now: i64, current: Option<Battery>) -> Option<PowerEvent> {
        let event = match (self.previous, current) {
            (Some(before), Some(after)) if before.plugged != after.plugged => {
                let flapping = self.told_plug.is_some_and(|at| now - at < FLAP_WINDOW_MS);
                self.told_plug = Some(now);
                (!flapping).then_some(PowerEvent::Plugged {
                    plugged: after.plugged,
                    percent: after.percent,
                })
            }
            (Some(before), Some(after)) if !before.full && after.full && after.plugged => {
                Some(PowerEvent::Full)
            }
            (Some(before), Some(after)) if !after.plugged => {
                low_level(before.percent, after.percent, self.warned).map(|level| {
                    self.warned = Some(level);
                    PowerEvent::Low {
                        percent: after.percent,
                    }
                })
            }
            _ => None,
        };
        if current.is_some_and(|battery| battery.plugged) {
            self.warned = None;
        }
        self.previous = current;
        event
    }
}

/// How an alert looks: good (green), bad (red), or neutral (white on grey).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Bad,
    Neutral,
}

/// What an alert says and shows (alerts.js's `system`).
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    /// Its key: one with the same replaces it.
    pub key: String,
    pub icon: &'static str,
    /// The ring round the icon, 0 to 1, and the icon's size in it; none for the icon alone on its badge.
    pub ring: Option<(f64, f64)>,
    pub title: String,
    pub subtitle: &'static str,
    /// The figure at its right end.
    pub value: Option<String>,
    pub tone: Tone,
    pub millis: u32,
}

/// The battery's alert for `event` (`power`, `battery_low`, `battery_full`).
pub fn power_told(event: PowerEvent) -> Told {
    match event {
        PowerEvent::Plugged { plugged, percent } => Told {
            key: "power".into(),
            icon: if plugged {
                "isle-bolt"
            } else {
                battery_icon(percent)
            },
            // The bolt at the ring's own size (12), the battery a little larger (ringIconSize 14).
            ring: Some((percent / 100.0, if plugged { 12.0 } else { 14.0 })),
            title: if plugged { "Charging" } else { "On battery" }.into(),
            subtitle: if plugged {
                "Charger connected"
            } else {
                "Charger disconnected"
            },
            value: Some(percent_text(percent)),
            tone: if plugged {
                Tone::Good
            } else if percent <= f64::from(LOW_BATTERY) {
                Tone::Bad
            } else {
                Tone::Neutral
            },
            millis: STATUS_MS,
        },
        PowerEvent::Low { percent } => Told {
            key: "power".into(),
            icon: battery_icon(percent),
            ring: Some((percent / 100.0, 14.0)),
            title: "Low battery".into(),
            subtitle: "Plug in your charger soon",
            value: Some(percent_text(percent)),
            tone: Tone::Bad,
            millis: REMINDER_MS,
        },
        PowerEvent::Full => Told {
            key: "power".into(),
            icon: "isle-bolt",
            ring: Some((1.0, 12.0)),
            title: "Fully charged".into(),
            subtitle: "You can unplug your charger",
            value: Some("100%".into()),
            tone: Tone::Good,
            millis: STATUS_MS,
        },
    }
}

/// A device's alert for `event` (`bluetooth`, `bluetooth_low`).
pub fn device_told(event: &Event) -> Told {
    let (device, connected, low) = match event {
        Event::Connected(device) => (device, true, false),
        Event::Disconnected(device) => (device, false, false),
        Event::Low(device) => (device, true, true),
    };
    let battery = if connected { device.battery } else { None };
    let percent = battery.map(f64::from);
    Told {
        key: format!("bluetooth:{}", device.id),
        icon: device.icon,
        ring: percent.map(|percent| (percent / 100.0, 12.0)),
        title: device.name.clone(),
        subtitle: if low {
            "Low battery"
        } else if connected {
            "Connected"
        } else {
            "Disconnected"
        },
        value: percent.map(percent_text),
        tone: if low {
            Tone::Bad
        } else if !connected {
            Tone::Neutral
        } else if battery.is_some_and(|level| level <= LOW_BATTERY) {
            Tone::Bad
        } else {
            Tone::Good
        },
        millis: if low { REMINDER_MS } else { STATUS_MS },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, battery: Option<u8>) -> Device {
        Device {
            id: id.into(),
            name: format!("Device {id}"),
            icon: "isle-headphones-symbolic",
            battery,
        }
    }

    #[test]
    fn classes_read_as_bluez_names_them() {
        // Headphones: audio/video, minor 6; a headset, minor 1; a mouse; a keyboard; a gamepad; a phone; a laptop.
        assert_eq!(class_icon(0x04, 0x06), Some("audio-headphones"));
        assert_eq!(class_icon(0x04, 0x01), Some("audio-headset"));
        assert_eq!(class_icon(0x04, 0x05), Some("audio-card"));
        assert_eq!(class_icon(0x05, 0x20), Some("input-mouse"));
        assert_eq!(class_icon(0x05, 0x10), Some("input-keyboard"));
        assert_eq!(class_icon(0x05, 0x02), Some("input-gaming"));
        assert_eq!(class_icon(0x02, 0x03), Some("phone"));
        assert_eq!(class_icon(0x01, 0x03), Some("computer"));
        assert_eq!(class_icon(0x07, 0x01), None);
        assert_eq!(appearance_icon(0x03c2), Some("input-mouse"));
        assert_eq!(appearance_icon(0x03c1), Some("input-keyboard"));
        assert_eq!(appearance_icon(0x0941), Some("audio-headphones"));
        assert_eq!(appearance_icon(0x00c1), None);
    }

    #[test]
    fn icons_are_isles_own_or_bluetooths() {
        assert_eq!(device_icon("audio-headphones"), "isle-headphones-symbolic");
        assert_eq!(device_icon("audio-headset"), "isle-headphones-symbolic");
        assert_eq!(device_icon("input-mouse"), "isle-mouse-symbolic");
        assert_eq!(device_icon("phone"), "isle-phone-symbolic");
        assert_eq!(device_icon("computer"), "isle-laptop-symbolic");
        assert_eq!(device_icon("camera-video"), "isle-video-symbolic");
        assert_eq!(device_icon("video-display"), "isle-display-symbolic");
        assert_eq!(device_icon("network-wireless"), "isle-wifi-symbolic");
        assert_eq!(
            device_icon("audio-speakers"),
            "isle-speaker-device-symbolic"
        );
        assert_eq!(device_icon("camera-disabled"), "isle-bluetooth-symbolic");
        assert_eq!(device_icon("printer"), "isle-bluetooth-symbolic");
        assert_eq!(device_icon("modem"), "isle-bluetooth-symbolic");
    }

    #[test]
    fn what_was_there_at_the_start_is_shown_without_a_word() {
        let mut bluetooth = Bluetooth::default();
        assert!(
            bluetooth
                .update(0, &[device("a", Some(50))], false)
                .is_empty()
        );
        assert!(bluetooth.devices().is_empty());
        assert!(
            bluetooth
                .update(10, &[device("a", Some(50))], true)
                .is_empty()
        );
        assert_eq!(bluetooth.devices().len(), 1);
    }

    #[test]
    fn a_device_is_told_of_once_it_has_held() {
        let mut bluetooth = Bluetooth::default();
        bluetooth.update(0, &[], true);
        assert!(
            bluetooth
                .update(1_000, &[device("a", None)], true)
                .is_empty()
        );
        assert_eq!(bluetooth.next_due(), Some(3_500));
        // Its battery came meanwhile: told of with it.
        let events = bluetooth.update(3_500, &[device("a", Some(80))], true);
        assert_eq!(events, [Event::Connected(device("a", Some(80)))]);
        assert_eq!(bluetooth.next_due(), None);
        let events = bluetooth.update(9_000, &[], true);
        assert_eq!(events, [Event::Disconnected(device("a", Some(80)))]);
        assert!(bluetooth.devices().is_empty());
    }

    #[test]
    fn a_device_that_bounces_is_never_told_of() {
        let mut bluetooth = Bluetooth::default();
        bluetooth.update(0, &[], true);
        bluetooth.update(1_000, &[device("a", None)], true);
        assert!(bluetooth.update(2_000, &[], true).is_empty());
        assert!(bluetooth.update(5_000, &[], true).is_empty());
        assert_eq!(bluetooth.next_due(), None);
    }

    #[test]
    fn a_battery_going_low_is_told_once_per_level() {
        let mut bluetooth = Bluetooth::default();
        bluetooth.update(0, &[device("a", Some(25))], true);
        assert!(
            bluetooth
                .update(1, &[device("a", Some(21))], true)
                .is_empty()
        );
        assert_eq!(
            bluetooth.update(2, &[device("a", Some(20))], true),
            [Event::Low(device("a", Some(20)))]
        );
        assert!(
            bluetooth
                .update(3, &[device("a", Some(19))], true)
                .is_empty()
        );
        // A reading without a level keeps the last one.
        bluetooth.update(4, &[device("a", None)], true);
        assert_eq!(bluetooth.devices()[0].battery, Some(19));
    }

    fn battery(percent: f64, plugged: bool) -> Option<Battery> {
        Some(Battery {
            percent,
            plugged,
            full: plugged && percent >= 100.0,
        })
    }

    #[test]
    fn the_charger_is_told_of_once_in_a_while() {
        let mut power = Power::default();
        assert_eq!(power.reading(0, battery(50.0, false)), None);
        assert_eq!(
            power.reading(1_000, battery(50.0, true)),
            Some(PowerEvent::Plugged {
                plugged: true,
                percent: 50.0
            })
        );
        // Out and in again at once: said already.
        assert_eq!(power.reading(5_000, battery(50.0, false)), None);
        assert_eq!(
            power.reading(60_000, battery(50.0, true)),
            Some(PowerEvent::Plugged {
                plugged: true,
                percent: 50.0
            })
        );
        assert_eq!(
            power.reading(70_000, battery(100.0, true)),
            Some(PowerEvent::Full)
        );
        assert_eq!(power.reading(80_000, battery(100.0, true)), None);
    }

    #[test]
    fn a_low_battery_is_told_at_each_level_until_plugged_in() {
        let mut power = Power::default();
        power.reading(0, battery(21.0, false));
        assert_eq!(
            power.reading(1, battery(20.0, false)),
            Some(PowerEvent::Low { percent: 20.0 })
        );
        assert_eq!(power.reading(2, battery(19.0, false)), None);
        assert_eq!(
            power.reading(3, battery(10.0, false)),
            Some(PowerEvent::Low { percent: 10.0 })
        );
        // Plugged in and out: each level again.
        power.reading(100_000, battery(10.0, true));
        power.reading(200_000, battery(11.0, false));
        assert_eq!(
            power.reading(200_001, battery(10.0, false)),
            Some(PowerEvent::Low { percent: 10.0 })
        );
        // No battery: nothing.
        assert_eq!(power.reading(300_000, None), None);
    }

    #[test]
    fn alerts_say_what_gnome_says() {
        let told = power_told(PowerEvent::Plugged {
            plugged: true,
            percent: 42.4,
        });
        assert_eq!(
            (
                told.title.as_str(),
                told.subtitle,
                told.value.as_deref(),
                told.tone
            ),
            ("Charging", "Charger connected", Some("42%"), Tone::Good)
        );
        let told = power_told(PowerEvent::Plugged {
            plugged: false,
            percent: 15.0,
        });
        assert_eq!(
            (told.icon, told.subtitle, told.tone),
            (
                "isle-battery-low-symbolic",
                "Charger disconnected",
                Tone::Bad
            )
        );
        let told = power_told(PowerEvent::Low { percent: 10.0 });
        assert_eq!(
            (told.title.as_str(), told.millis),
            ("Low battery", REMINDER_MS)
        );
        let told = device_told(&Event::Connected(device("a", Some(15))));
        assert_eq!(
            (told.subtitle, told.tone, told.value.as_deref()),
            ("Connected", Tone::Bad, Some("15%"))
        );
        let told = device_told(&Event::Disconnected(device("a", Some(15))));
        assert_eq!(
            (told.subtitle, told.tone, told.ring),
            ("Disconnected", Tone::Neutral, None)
        );
        let told = device_told(&Event::Low(device("a", Some(5))));
        assert_eq!((told.subtitle, told.millis), ("Low battery", REMINDER_MS));
        assert_eq!(told.key, "bluetooth:a");
    }
}
