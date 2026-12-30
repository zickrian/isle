// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::path::Path;

use serde::{Deserialize, Serialize};

/// How the closed island hides itself (GNOME's `auto-hide`; its "top-bar" is GNOME's alone): never; once the
/// pointer has been off it a while; or while an app's window reaches the top of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AutoHide {
    #[default]
    Off,
    Always,
    Windows,
}

/// The display the island is on (GNOME's `island-monitor`): the main one, the one with the window in use, or all of
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Monitor {
    #[default]
    Primary,
    Active,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// Hanging from the screen's top edge.
    #[default]
    Notch,
    /// Floating below it, round all over.
    Pill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    #[default]
    Black,
    /// The desktop showing through clear glass, blurred. GNOME's Clear Glass
    /// ("clear", which a settings file may still say) is Glass here.
    #[serde(alias = "clear")]
    Glass,
}

impl Look {
    /// Whether the island shows what is behind it (glass), with all on it made to match.
    pub fn translucent(self) -> bool {
        self != Look::Black
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ClockFormat {
    /// As Windows has it (Settings → Time & language).
    Windows,
    #[default]
    #[serde(rename = "24h")]
    TwentyFour,
    #[serde(rename = "12h")]
    Twelve,
}

/// How the AI plans show on the Usage page with more than one (GNOME's usage-layout).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum UsageLayout {
    /// One plan at a time, scrolled through.
    #[default]
    Single,
    /// Every plan on the page, a line each, its limits side by side.
    Rows,
    /// Every plan on the page side by side, each one's limits below it.
    Columns,
}

/// How Home's System card looks (GNOME's `system-card-look`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SystemCard {
    /// CPU and memory, a bar each.
    Bars,
    /// CPU, GPU, memory and disk, a small ring each.
    #[default]
    Tiles,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub look: Look,
    /// The glass from dark (0) to light (100, GNOME's Crystal, as it comes), in steps of 5.
    pub glass_light: u8,
    pub shape: Shape,
    /// The second and third activities in pills of their own at the closed island's right edge (GNOME's
    /// `split-pills`; only with the pill shape).
    pub split_pills: bool,
    /// A button in the open island's header that starts Snipping Tool's capture (GNOME's `capture-button`); off
    /// until said.
    pub capture_button: bool,
    /// Optional wallpaper switcher icon in the open island's header; off until enabled.
    pub wallpaper_switcher: bool,
    /// Default directory opened by the wallpaper switcher's native image picker and gallery.
    pub wallpaper_dir: String,
    /// Whether the quick switcher shows favourite wallpapers alongside recent ones.
    pub wallpaper_show_favourites: bool,
    /// Whether Windows' native wallpaper transition animation is requested.
    pub wallpaper_smooth_transition: bool,
    /// No tab says its name, the open one a small pill round its icon (GNOME's `icon-only-tabs`), so the island
    /// stays narrow with many tabs on.
    pub icon_only_tabs: bool,
    pub clock_format: ClockFormat,
    /// Seconds on the island's clocks (GNOME's `clock-seconds`): as the taskbar's clock (Windows' "Show seconds in
    /// system tray clock"), always, or never.
    pub clock_seconds: crate::clock::Seconds,
    /// AM or PM beside the island's 12-hour clock (Time format on 12-hour; as Windows, its own format says).
    pub show_am_pm: bool,
    /// The clock in the closed island (`island-clock`): off, the island keeps its size with nothing in it but what
    /// comes and goes (the taskbar has the time).
    pub island_clock: bool,
    /// The day before the time on the closed island ("Thu 26").
    pub show_date: bool,
    /// The top of the island's display kept for it (Windows' own way, as the taskbar keeps its edge): windows,
    /// maximised or snapped, start below the closed island rather than under it. On in a new Isle, off in one from
    /// before it (`parse`).
    pub reserve_top: bool,
    /// That strip from see-through glass (0, as it always was) to black (100) for a black notch to blend into, in
    /// steps of 5 (GNOME's `top-bar-opacity`).
    pub top_bar_opacity: u8,
    /// What that strip shows beside the island (while it is kept): the app in front at its left; the microphone in
    /// use, the volume, the network, the battery, and the date and time at its right. Each can be turned off, and all of them with `top_bar`.
    pub top_bar: bool,
    pub bar_app: bool,
    pub bar_network: bool,
    pub bar_battery: bool,
    /// The sound's volume (its speaker, slashed while muted), and the microphone while an app uses it.
    pub bar_volume: bool,
    pub bar_microphone: bool,
    pub bar_clock: bool,
    /// Opening when the pointer rests on it, after `hover_delay_ms`.
    pub open_on_hover: bool,
    pub hover_delay_ms: u32,
    /// How long the island takes to open, close or change size (`motion_ms`: 250 to 1000, in steps of 50).
    pub motion_ms: u32,
    /// Hidden while an app or a game is full screen; its alerts wait until it is not.
    pub hide_in_fullscreen: bool,
    /// The song's title in the closed island, instead of the clock.
    pub song_title: bool,
    /// A new song shows for a moment as it starts (`track-peek`).
    pub new_song_alert: bool,
    /// Songs' covers are shown (GNOME's `album-covers`); off, a music note stands where one would be.
    pub album_covers: bool,
    /// Resting the pointer on a tab turns to its page (`hover-tabs`).
    pub hover_tabs: bool,
    /// Alerts over a full-screen app, the island hidden again between them (`alerts-over-fullscreen`).
    pub alerts_over_fullscreen: bool,
    /// Hidden by a full-screen app, the island comes out while the pointer is pushed against the top of the screen
    /// where it is (`reveal-in-fullscreen`).
    pub reveal_in_fullscreen: bool,
    /// The closed island hiding itself, and after how long (1 to 60 s) off it (`auto-hide`, `auto-hide-delay`).
    pub auto_hide: AutoHide,
    pub auto_hide_delay_s: u32,
    /// A small tab left at the top while the island hides itself, to point at (GNOME's `auto-hide-rest` "tab").
    pub small_tab: bool,
    /// The display it is on (`island-monitor`).
    pub island_monitor: Monitor,
    /// Each page's shortcut, by the page's name ("music": "Ctrl+Alt+M"); none at first (`shortcut-music`…).
    pub shortcuts: std::collections::BTreeMap<String, String>,
    /// Looking for a new version of Isle once a day.
    pub check_updates: bool,
    /// An alert before each calendar event with a time, `event_alert_minutes` (0 to 60) before it — and another
    /// as it starts (0: the start's only).
    pub event_alerts: bool,
    pub event_alert_minutes: u32,
    /// The world clocks (Windows' additional clocks) on the Calendar page.
    pub world_clocks: bool,
    /// The Apps page, timing the application in front (GNOME's `app-usage`); off, nothing is timed.
    pub app_usage: bool,
    /// The Devices page, while a Bluetooth device is connected (`devices-page`).
    pub devices_page: bool,
    /// The dots on the closed island while the camera or the microphone is in use (`privacy-indicators`).
    pub privacy_indicators: bool,
    /// Alerts: the charger and the battery (`alert-power`), Bluetooth devices connecting (`alert-bluetooth`), and
    /// a device's battery low (`alert-bluetooth-battery`).
    pub alert_power: bool,
    pub alert_bluetooth: bool,
    pub alert_bluetooth_battery: bool,
    /// The playing song's lyrics looked up on LRCLIB (lyrics-online), and on NetEase too when LRCLIB has none
    /// (lyrics-netease).
    pub lyrics_online: bool,
    pub lyrics_netease: bool,
    /// The Usage page and its warnings (usage-enabled), which plans it shows (usage-claude, usage-codex, usage-agy),
    /// how (usage-layout), in what order (usage-order: claude, codex, agy; empty for Isle's own).
    pub usage_enabled: bool,
    pub usage_claude: bool,
    pub usage_codex: bool,
    pub usage_agy: bool,
    pub usage_layout: UsageLayout,
    pub usage_order: Vec<String>,
    pub usage_warn: u8,
    pub usage_critical: u8,
    /// The System page (`system-enabled`), and how its card on Home looks (`system-card-look`).
    pub system_enabled: bool,
    pub system_card_look: SystemCard,
    /// The volume and the brightness show in the island as they change (`replace-osd`); Windows' own still shows.
    pub replace_osd: bool,
    /// An alert when the network drops (`alert-network`), and as Caps Lock turns on or off (`alert-caps-lock`).
    pub alert_network: bool,
    pub alert_caps_lock: bool,
    /// The seekbar's played part waves with the music while the player is open (`seekbar-wave`).
    pub seekbar_wave: bool,
    /// A sound as a focus session or a break ends, and for reminders (`chimes`).
    pub chimes: bool,
    /// Isle's alerts that aren't urgent wait during a focus session (`focus-dnd`; see focus.rs).
    pub focus_dnd: bool,
    /// Said once, the first time a focus session started with Windows' own Do not disturb off: other apps' banners
    /// still show, and where Windows' own is turned on (never said again).
    pub focus_dnd_hinted: bool,
    /// Notifications left to Windows' own banners: no alert in the island (GNOME's `gnome-banners`).
    pub windows_banners: bool,
    /// The Notifications page taller, by up to three more cards, within the display's top half (GNOME's
    /// `tall-notifications`).
    pub tall_notifications: bool,
    /// With `tall_notifications`, the page grows only by the rows its notifications need, never more
    /// (GNOME's `tall-notifications-fit`).
    pub tall_notifications_fit: bool,
    /// Other apps' notifications read from Windows' own list where Windows keeps it, for an Isle Windows shares
    /// none with (not signed): the user's own yes, off until given (the Notifications page offers it).
    pub notifications_direct: bool,
    /// The island left out of screenshots, recordings and shared screens (Windows' own display affinity), so a
    /// notification's words or the clipboard are never shown to others.
    pub hide_from_capture: bool,
    /// Calls in the island (`call-activity`): an app holding the microphone for a call, its length, mute and a way
    /// back to it; and the call's window live on its page (`call-preview`).
    pub call_activity: bool,
    pub call_preview: bool,
    /// Pages left out of the island, by GNOME's names (`hidden-pages`): "shelf" and the others that have no tab.
    pub hidden_pages: Vec<String>,
    /// The pages whose card Home shows, by the same names (GNOME's `home-cards`), in the tabs' order whatever the
    /// order here: each only while its page has a tab, Music's only with a track.
    pub home_cards: Vec<String>,
    /// The open island's tabs in the order wanted (`page-order`), by the same names; none for Isle's own order.
    pub page_order: Vec<String>,
    /// Keeping a history of what is copied (`clipboard-history`), and the programs whose copies are never kept, by
    /// their file's name (`clipboard-ignored-apps`).
    pub clipboard_history: bool,
    pub clipboard_ignored_apps: Vec<String>,
    /// Answering Claude Code and Codex from the island: Isle's hook in their settings while on
    /// (`agent-alerts-claude`, `agent-alerts-codex`).
    pub agent_alerts_claude: bool,
    pub agent_alerts_codex: bool,
    /// Codex's permissions asked in the island (`agent-asks-codex`); off, each goes straight back to Codex, which asks
    /// or approves by itself, and its "is done" stays.
    pub agent_asks_codex: bool,
    /// The AIs already told they are connected, so it is said once (`agents-announced`).
    pub agents_announced: Vec<String>,
    /// The assistant (GNOME's `voice-*` and `bot-*` keys): on, its shortcut, the AI it asks and the model each answers
    /// with ("" its own default), speech recognition's model and language, how long a conversation is kept.
    pub voice_assistant: bool,
    pub voice_shortcut: String,
    pub voice_provider: String,
    pub voice_claude_model: String,
    pub voice_codex_model: String,
    pub voice_agy_model: String,
    pub voice_language: String,
    pub voice_keep_chat: String,
    pub voice_use_selection: bool,
    pub voice_read_notifications: bool,
    pub bot_shape: String,
    pub bot_color: String,
    pub bot_glow: String,
    /// What another Isle saved that this one doesn't know (a newer one's settings, an older one's AIs Isle on
    /// Windows no longer asks): kept, and written back as it was.
    #[serde(flatten)]
    pub newer: serde_json::Map<String, serde_json::Value>,
}

/// `ms` as the open and close speed's slider keeps it: within its range, in its steps.
pub fn motion(ms: u32) -> u32 {
    use crate::motion::{MOTION_LEAST_MS, MOTION_MOST_MS, MOTION_STEP_MS};
    (ms.clamp(MOTION_LEAST_MS, MOTION_MOST_MS) + MOTION_STEP_MS / 2) / MOTION_STEP_MS
        * MOTION_STEP_MS
}

/// The assistant's shortcut at first: GNOME's Super+I, with Alt, as Windows keeps Win+I for its own Settings.
pub const VOICE_SHORTCUT: &str = "Win+Alt+I";

/// `level` as the top bar's slider keeps it: 0 to 100, in steps of 5 (prefs.js's `topBarRow`).
pub fn top_bar(level: u8) -> u8 {
    (level.min(100) + 2) / 5 * 5
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            look: Look::Black,
            glass_light: 100,
            shape: Shape::Notch,
            clock_format: ClockFormat::TwentyFour,
            clock_seconds: crate::clock::Seconds::System,
            show_am_pm: true,
            island_clock: true,
            reserve_top: true,
            top_bar_opacity: 0,
            top_bar: true,
            bar_app: true,
            bar_network: true,
            bar_battery: true,
            bar_volume: true,
            bar_microphone: true,
            bar_clock: true,
            show_date: false,
            open_on_hover: true,
            hover_delay_ms: 120,
            motion_ms: crate::motion::MOTION_MS,
            hide_in_fullscreen: true,
            song_title: false,
            new_song_alert: true,
            album_covers: true,
            hover_tabs: false,
            alerts_over_fullscreen: false,
            reveal_in_fullscreen: false,
            auto_hide: AutoHide::Off,
            auto_hide_delay_s: 3,
            small_tab: false,
            island_monitor: Monitor::Primary,
            shortcuts: Default::default(),
            check_updates: true,
            event_alerts: true,
            event_alert_minutes: 5,
            world_clocks: true,
            app_usage: false,
            devices_page: false,
            privacy_indicators: true,
            alert_power: true,
            alert_bluetooth: true,
            alert_bluetooth_battery: true,
            lyrics_online: true,
            lyrics_netease: false,
            usage_enabled: true,
            usage_claude: true,
            usage_codex: true,
            usage_agy: false,
            usage_layout: UsageLayout::Single,
            usage_order: Vec::new(),
            usage_warn: 80,
            usage_critical: 95,
            system_enabled: false,
            system_card_look: SystemCard::Tiles,
            replace_osd: true,
            alert_network: true,
            alert_caps_lock: true,
            seekbar_wave: false,
            chimes: true,
            focus_dnd: true,
            focus_dnd_hinted: false,
            windows_banners: false,
            tall_notifications: true,
            tall_notifications_fit: true,
            split_pills: false,
            capture_button: false,
            wallpaper_switcher: false,
            wallpaper_dir: String::new(),
            wallpaper_show_favourites: true,
            wallpaper_smooth_transition: true,
            icon_only_tabs: false,
            notifications_direct: false,
            hide_from_capture: false,
            call_activity: true,
            call_preview: true,
            hidden_pages: Vec::new(),
            home_cards: ["notifications", "focus", "reminders", "calendar"]
                .map(String::from)
                .to_vec(),
            page_order: Vec::new(),
            clipboard_history: true,
            clipboard_ignored_apps: crate::clips::default_ignored_apps(),
            agent_alerts_claude: true,
            agent_alerts_codex: true,
            agent_asks_codex: true,
            agents_announced: Vec::new(),
            voice_assistant: true,
            voice_shortcut: VOICE_SHORTCUT.into(),
            voice_provider: "auto".into(),
            voice_claude_model: "sonnet".into(),
            voice_codex_model: String::new(),
            voice_agy_model: "gemini-3.8-flash-low".into(),
            voice_language: String::new(),
            voice_keep_chat: "day".into(),
            voice_use_selection: false,
            voice_read_notifications: false,
            bot_shape: "circle".into(),
            bot_color: "cloud".into(),
            bot_glow: "match".into(),
            newer: serde_json::Map::new(),
        }
    }
}

impl Settings {
    /// The model picked for `provider` ("claude"…), "" for its own default.
    pub fn model_for(&self, provider: &str) -> &str {
        match provider {
            "claude" => &self.voice_claude_model,
            "codex" => &self.voice_codex_model,
            "agy" => &self.voice_agy_model,
            _ => "",
        }
    }

    /// From `text`: what it has, the rest at its defaults; anything that isn't settings, all at their defaults.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::read(without_bom(text));
        // The top bar comes on with a new Isle; one kept from before it was asked about has windows go on starting at
        // the screen's top.
        if let Ok(serde_json::Value::Object(file)) = serde_json::from_str(without_bom(text)) {
            settings.reserve_top &= file.contains_key("reserve_top");
            settings.top_bar &= file.contains_key("top_bar");
        }
        settings.top_bar_opacity = top_bar(settings.top_bar_opacity);
        settings.glass_light = top_bar(settings.glass_light);
        // The schema's ranges.
        settings.hover_delay_ms = settings.hover_delay_ms.clamp(60, 1000);
        settings.motion_ms = motion(settings.motion_ms);
        settings.auto_hide_delay_s = settings.auto_hide_delay_s.clamp(1, 60);
        settings.event_alert_minutes = settings.event_alert_minutes.clamp(0, 60);
        // 50 to 99 and 50 to 100, the second never before the first (the schema's ranges, prefs.js).
        settings.usage_warn = settings.usage_warn.clamp(50, 99);
        settings.usage_critical = settings.usage_critical.clamp(settings.usage_warn, 100);
        // One Isle on Windows doesn't ask (an older Isle's pick) is Automatic, as any value this Isle can't read.
        if !isle_assistant::provider::Provider::from_id(&settings.voice_provider)
            .is_some_and(crate::ai::runs_here)
        {
            settings.voice_provider = "auto".into();
        }
        settings
    }

    /// The file's values: all of it at once, as nearly always; else each value on its own, so one this Isle can't read
    /// (a newer Isle's choice, a slip by hand) costs nothing else: what of it can be read is kept.
    fn read(text: &str) -> Self {
        use serde_json::Value;
        if let Ok(settings) = serde_json::from_str(text) {
            return settings;
        }
        let Ok(Value::Object(file)) = serde_json::from_str::<Value>(text) else {
            return Self::default();
        };
        let Ok(Value::Object(mut merged)) = serde_json::to_value(Self::default()) else {
            return Self::default();
        };
        // A value is tried alone, the rest at their defaults, and a list's or a map's items each alone: tried within
        // all that was read, a long file would be read again whole for each of them.
        let fits = |key: &str, value: &Value| {
            let tried = serde_json::Map::from_iter([(key.to_owned(), value.clone())]);
            serde_json::from_value::<Self>(Value::Object(tried)).is_ok()
        };
        for (key, value) in file {
            let readable = match value {
                value if fits(&key, &value) => Some(value),
                Value::Array(items) => Some(Value::Array(
                    items
                        .into_iter()
                        .filter(|item| fits(&key, &Value::Array(vec![item.clone()])))
                        .collect(),
                )),
                Value::Object(entries) => Some(Value::Object(
                    entries
                        .into_iter()
                        .filter(|(name, entry)| {
                            let one = serde_json::Map::from_iter([(name.clone(), entry.clone())]);
                            fits(&key, &Value::Object(one))
                        })
                        .collect(),
                )),
                // Every number in the settings is a u32 or a u8.
                Value::Number(number) => number.as_f64().and_then(|number| {
                    [u32::MAX, u32::from(u8::MAX)]
                        .map(|most| Value::from(number.round().clamp(0.0, f64::from(most)) as u32))
                        .into_iter()
                        .find(|value| fits(&key, value))
                }),
                _ => None,
            };
            if let Some(value) = readable.filter(|value| fits(&key, value)) {
                merged.insert(key, value);
            }
        }
        serde_json::from_value(Value::Object(merged)).unwrap_or_default()
    }

    /// From the file at `path`, or the defaults with none; and whether it may be saved there.
    pub fn load(path: &Path) -> (Self, bool) {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return (Self::default(), true);
            }
            Err(_) => return (Self::default(), false),
        };
        let text = String::from_utf8_lossy(&bytes);
        let whole = matches!(text, std::borrow::Cow::Borrowed(_))
            && (text.trim().is_empty() || serde_json::from_str::<Self>(without_bom(&text)).is_ok());
        let may_save = whole || keep_aside(path, &bytes);
        if !whole {
            crate::report::trouble(
                "The settings couldn\u{2019}t all be read; the rest are as Isle came, the file kept beside them",
            );
        }
        (Self::parse(&text), may_save)
    }

    /// To `path`, whole or not at all: written beside it and onto the disk, then moved over it (a crash or a power
    /// cut leaves the old file or the new, never half of one).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let temporary = path.with_extension("json.new");
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, path)
    }
}

/// `bytes` kept beside `path` as `settings.json.unreadable`, or the next `.unreadable.2`, `.3`… not yet there, unless
/// one of those already holds them (the same file read again); whether they are kept.
fn keep_aside(path: &Path, bytes: &[u8]) -> bool {
    use std::io::Write;
    for n in 1..1000 {
        let aside = match n {
            1 => path.with_extension("json.unreadable"),
            n => path.with_extension(format!("json.unreadable.{n}")),
        };
        match std::fs::File::create_new(&aside) {
            Ok(mut file) => return file.write_all(bytes).and_then(|()| file.sync_all()).is_ok(),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                if std::fs::read(&aside).is_ok_and(|kept| kept == bytes) {
                    return true;
                }
            }
            Err(_) => return false,
        }
    }
    false
}

/// The pages that can be moved, in Isle's own order (pageOrder.js's DEFAULT_ORDER); the Call's tab is not among
/// them: it comes first, and only during a call.
pub const PAGE_ORDER: [&str; 11] = [
    "home",
    "music",
    "notifications",
    "focus",
    "reminders",
    "shelf",
    "calendar",
    "apps",
    "devices",
    "usage",
    "system",
];

/// `wanted` (`page-order`) made whole (pageOrder.js's `pageOrder`): names Isle doesn't know and repeats dropped, and
/// a page it leaves out (one new in this version) after the page it follows in Isle's own order, or first.
pub fn page_order(wanted: &[String]) -> Vec<&'static str> {
    let mut order: Vec<&'static str> = Vec::new();
    for name in wanted {
        if let Some(known) = PAGE_ORDER.iter().find(|k| **k == name.as_str())
            && !order.contains(known)
        {
            order.push(known);
        }
    }
    for (index, name) in PAGE_ORDER.iter().enumerate() {
        if order.contains(name) {
            continue;
        }
        let before = PAGE_ORDER[..index]
            .iter()
            .rev()
            .find(|other| order.contains(other));
        let at = before.map_or(0, |b| order.iter().position(|o| o == b).unwrap_or(0) + 1);
        order.insert(at, name);
    }
    order
}

/// `wanted` with `name` swapped with its neighbour `step` (-1, 1) away (`movePage`), as it is to be stored: none
/// when that is Isle's own order (`storedOrder`).
pub fn move_page(wanted: &[String], name: &str, step: i32) -> Vec<String> {
    let mut order = page_order(wanted);
    if let Some(from) = order.iter().position(|n| *n == name) {
        let to = from as i32 + step;
        if to >= 0 && (to as usize) < order.len() {
            order.swap(from, to as usize);
        }
    }
    if order == PAGE_ORDER {
        Vec::new()
    } else {
        order.into_iter().map(str::to_owned).collect()
    }
}

/// `text` without the byte-order mark an editor may write first (Notepad of old, PowerShell 5's `-Encoding utf8`),
/// which JSON doesn't allow: a file edited so is still read, not taken as no settings at all.
fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(order: &[&str]) -> Vec<String> {
        order.iter().map(|n| (*n).to_owned()).collect()
    }

    #[test]
    fn a_file_with_a_byte_order_mark_is_still_read() {
        let settings = Settings::parse("\u{feff}{\"reserve_top\": true, \"shape\": \"pill\"}");
        assert!(settings.reserve_top);
        assert_eq!(settings.shape, Shape::Pill);
    }

    #[test]
    fn the_tabs_go_in_the_order_wanted_and_pages_new_find_their_place() {
        assert_eq!(page_order(&[]), PAGE_ORDER);
        // As pageOrder.js: unknown and repeated names dropped, those left out after the one they follow in Isle's own
        // order (Apps after Calendar, and so on).
        assert_eq!(
            page_order(&names(&["calendar", "music", "nope", "music"])),
            [
                "home",
                "calendar",
                "apps",
                "devices",
                "usage",
                "system",
                "music",
                "notifications",
                "focus",
                "reminders",
                "shelf"
            ]
        );
        // Moved up, it swaps with the one before; at an end it stays; back in Isle's order, nothing is stored.
        let moved = move_page(&[], "focus", -1);
        assert_eq!(&moved[..4], ["home", "music", "focus", "notifications"]);
        assert_eq!(move_page(&[], "home", -1), Vec::<String>::new());
        assert_eq!(move_page(&moved, "focus", 1), Vec::<String>::new());
    }

    #[test]
    fn home_comes_first_and_on_for_settings_from_before_it() {
        // An order and pages left out saved by an Isle without Home: Home is the first tab, and on.
        let older = Settings::parse(
            r#"{"page_order": ["notifications", "music", "focus"], "hidden_pages": ["focus"]}"#,
        );
        let order = page_order(&older.page_order);
        assert_eq!(&order[..3], ["home", "notifications", "music"]);
        assert!(!older.hidden_pages.iter().any(|page| page == "home"));
        assert!(Settings::default().hidden_pages.is_empty());
        assert_eq!(page_order(&[])[0], "home");
    }

    #[test]
    fn missing_and_unknown_values_take_their_defaults() {
        // A look this Isle doesn't know (a newer one's, or a slip by hand) takes its default; the rest is kept, and
        // unknown keys, including the legacy size string, are kept on save.
        let settings = Settings::parse(
            r#"{"shape": "pill", "glass_tint": 40, "colour": "teal", "look": "neon", "size": "large", "show_date": 3}"#,
        );
        assert_eq!(settings.look, Look::Black);
        assert_eq!(settings.shape, Shape::Pill);
        // An older Isle's glass tint is no setting any more: kept as any unknown key.
        assert_eq!(settings.newer.get("glass_tint"), Some(&40.into()));
        assert!(!settings.show_date);
        assert_eq!(settings.newer.get("colour"), Some(&"teal".into()));
        let text = serde_json::to_string(&settings).unwrap();
        assert!(text.contains(r#""colour":"teal""#));
        assert_eq!(Settings::parse(&text), settings);
        assert_eq!(Settings::parse("not json"), Settings::default());
        assert_eq!(Settings::parse("[1, 2]"), Settings::default());
        // The top bar comes on with a new Isle, in its own space, the island's clock on too; one kept from before it
        // stays as it was, and what was chosen is kept.
        let older = Settings::parse(r#"{"reserve_top": false, "shape": "pill"}"#);
        assert!(!older.reserve_top && !older.top_bar && older.island_clock);
        let new = Settings::default();
        assert!(new.reserve_top && new.top_bar && new.island_clock);
        let kept = Settings::parse(&serde_json::to_string(&new).unwrap());
        assert_eq!(kept, new);
        for before in ["{}", r#"{"shape": "pill"}"#] {
            let old = Settings::parse(before);
            assert!(!old.reserve_top && !old.top_bar, "{before}");
        }
        assert!(Settings::parse(r#"{"top_bar": true}"#).top_bar);
        let off = Settings::parse(r#"{"reserve_top": true, "top_bar": false}"#);
        assert!(off.reserve_top && !off.top_bar);
        let marks = Settings::parse(r#"{"usage_warn": 120, "usage_critical": 60}"#);
        assert_eq!((marks.usage_warn, marks.usage_critical), (99, 99));
        // From before the agents' switches: on, as GNOME's are by default.
        let settings = Settings::parse(r#"{"shape": "pill"}"#);
        assert!(settings.agent_alerts_claude && settings.agent_alerts_codex);
        // From before the focus hint: not said yet.
        assert!(!Settings::parse(r#"{"focus_dnd": true}"#).focus_dnd_hinted);
        // From before AM/PM could be left out: shown, as it always was.
        assert!(Settings::parse("{}").clock_format == ClockFormat::TwentyFour);
        assert!(Settings::parse("{}").system_card_look == SystemCard::Tiles);
        let kept = Settings::parse(r#"{"clock_format": "windows"}"#);
        assert!(kept.clock_format == ClockFormat::Windows);
        let settings = Settings::parse(r#"{"clock_format": "12h"}"#);
        assert!(settings.clock_format == ClockFormat::Twelve && settings.show_am_pm);
        let settings = Settings::parse(r#"{"clock_format": "12h", "show_am_pm": false}"#);
        assert!(!settings.show_am_pm);
        // From before the top bar could be shaded: see-through, as the strip always was; a value off the steps of 5
        // goes to the nearest, one past black to black.
        assert_eq!(
            Settings::parse(r#"{"reserve_top": true}"#).top_bar_opacity,
            0
        );
        // From before the strip showed anything: what it shows now, each part on.
        let old = Settings::parse(r#"{"reserve_top": true}"#);
        assert!(!old.top_bar && old.bar_app && old.bar_network && old.bar_battery && old.bar_clock);
        assert!(!Settings::parse(r#"{"top_bar": false}"#).top_bar);
        assert_eq!(
            Settings::parse(r#"{"top_bar_opacity": 37}"#).top_bar_opacity,
            35
        );
        assert_eq!(
            Settings::parse(r#"{"top_bar_opacity": 200}"#).top_bar_opacity,
            100
        );
        assert_eq!(
            Settings::parse(&serde_json::to_string(&settings).unwrap()),
            settings
        );
    }

    #[test]
    fn a_list_keeps_its_good_items_and_a_number_comes_within_range() {
        let settings = Settings::parse(
            r#"{"clipboard_ignored_apps": ["Mine.exe", 5, "Other.exe"], "shortcuts": {"music": "Ctrl+Alt+M", "focus": 1},
                "usage_warn": 300, "hover_delay_ms": -5, "auto_hide_delay_s": 7.6, "shape": "pill"}"#,
        );
        assert_eq!(settings.clipboard_ignored_apps, ["Mine.exe", "Other.exe"]);
        assert_eq!(
            settings.shortcuts,
            [("music".to_owned(), "Ctrl+Alt+M".to_owned())].into()
        );
        assert_eq!(
            (
                settings.usage_warn,
                settings.hover_delay_ms,
                settings.auto_hide_delay_s
            ),
            (99, 60, 8)
        );
        assert_eq!(settings.shape, Shape::Pill);
    }

    #[test]
    fn the_speed_keeps_to_its_range_and_steps_and_is_as_it_was_without_one() {
        let speed = |text: &str| Settings::parse(text).motion_ms;
        assert_eq!(speed(r#"{"shape": "pill"}"#), 550);
        for (written, kept) in [
            ("0", 250),
            ("-40", 250),
            ("250", 250),
            ("574", 550),
            ("575", 600),
            ("1000", 1000),
            ("99999999999", 1000),
            ("true", 550),
        ] {
            assert_eq!(speed(&format!(r#"{{"motion_ms": {written}}}"#)), kept);
        }
    }

    #[test]
    fn codex_asks_in_the_island_until_said_otherwise() {
        assert!(Settings::parse(r#"{"agent_alerts_codex": true}"#).agent_asks_codex);
        let off = Settings::parse(r#"{"agent_asks_codex": false}"#);
        assert!(!off.agent_asks_codex && off.agent_alerts_codex);
        assert_eq!(Settings::parse(&serde_json::to_string(&off).unwrap()), off);
    }

    #[test]
    fn the_taller_page_fit_is_on_and_the_new_switches_off_until_said() {
        // From before the fit: the page only as tall as needed (as GNOME's `tall-notifications-fit` true).
        let settings = Settings::parse(r#"{"shape": "pill"}"#);
        // And no second pill, no capture button: off until said (as GNOME's).
        assert!(!settings.split_pills);
        assert!(!settings.capture_button);
        assert!(!settings.wallpaper_switcher);
        assert!(settings.wallpaper_dir.is_empty());
        // Covers show until switched off.
        assert!(settings.album_covers);
        assert!(!Settings::parse(r#"{"album_covers": false}"#).album_covers);
        assert!(!settings.icon_only_tabs);
        assert!(Settings::parse(r#"{"icon_only_tabs": true}"#).icon_only_tabs);
        assert!(settings.tall_notifications);
        assert!(settings.tall_notifications_fit);
        let on = Settings::parse(
            r#"{"split_pills": true, "capture_button": true, "tall_notifications_fit": false}"#,
        );
        assert!(on.capture_button);
        assert!(on.split_pills);
        assert!(!on.tall_notifications_fit);
        let text = serde_json::to_string(&on).unwrap();
        assert!(text.contains(r#""split_pills":true"#));
        assert_eq!(Settings::parse(&serde_json::to_string(&on).unwrap()), on);
        let wall =
            Settings::parse(r#"{"wallpaper_switcher": true, "wallpaper_dir": "C:\\Wallpapers"}"#);
        assert!(wall.wallpaper_switcher);
        assert_eq!(wall.wallpaper_dir, "C:\\Wallpapers");
        assert_eq!(
            Settings::parse(&serde_json::to_string(&wall).unwrap()),
            wall
        );
        // The Large size of a build before it was taken out: loads, and changes nothing.
        let large = Settings::parse(r#"{"shape": "pill", "large": true}"#);
        assert_eq!(large.shape, Shape::Pill);
        assert_eq!(
            Settings {
                newer: Default::default(),
                ..large
            },
            Settings {
                newer: Default::default(),
                ..Settings::parse(r#"{"shape": "pill"}"#)
            }
        );
    }

    #[test]
    fn a_long_file_not_read_whole_is_read_as_fast_as_its_length() {
        // Read again whole for every item and every key, 4,000 unknown keys took 43 s in a test build.
        let apps: Vec<String> = (0..5000).map(|n| format!("\"App{n}.exe\"")).collect();
        let keys: Vec<String> = (0..5000).map(|n| format!("\"newer{n}\": {n}")).collect();
        let text = format!(
            r#"{{"clipboard_ignored_apps": [{}, 5], {}, "shape": "pill", "show_date": 3}}"#,
            apps.join(","),
            keys.join(",")
        );
        let started = std::time::Instant::now();
        let settings = Settings::parse(&text);
        let took = started.elapsed();
        assert_eq!(settings.clipboard_ignored_apps.len(), 5000);
        assert_eq!(settings.clipboard_ignored_apps[4999], "App4999.exe");
        assert_eq!(settings.newer.len(), 5000);
        assert_eq!(settings.newer.get("newer4999"), Some(&4999.into()));
        assert_eq!(settings.shape, Shape::Pill);
        assert!(took < std::time::Duration::from_secs(2), "took {took:?}");
    }

    #[test]
    fn gnome_s_clear_look_is_read_as_glass_and_never_written() {
        let settings = Settings::parse(r#"{"look": "clear"}"#);
        assert_eq!(settings.look, Look::Glass);
        let text = serde_json::to_string(&settings).unwrap();
        assert!(text.contains(r#""look":"glass""#), "{text}");
        for look in [Look::Black, Look::Glass] {
            let text = serde_json::to_string(&Settings {
                look,
                ..settings.clone()
            })
            .unwrap();
            assert!(!text.contains(r#""clear""#), "{text}");
        }
    }

    #[test]
    fn an_older_isles_other_ais_are_automatic_and_their_keys_kept() {
        // As 1.8.2 saved them: the plans and models of AIs Isle on Windows doesn't ask, and one of them picked.
        let dir =
            std::env::temp_dir().join(format!("isle-windows-older-ais-{}", std::process::id()));
        let path = dir.join("settings.json");
        std::fs::create_dir_all(&dir).unwrap();
        let older = r#"{"usage_grok": false, "voice_provider": "grok", "voice_grok_model": "grok-4",
            "voice_opencode_model": "opencode/big-pickle", "voice_pi_model": "pi-model", "voice_agy_model": "m"}"#;
        std::fs::write(&path, older).unwrap();
        let (settings, may_save) = Settings::load(&path);
        // Read whole: nothing kept aside, and it may be saved.
        assert!(may_save && !dir.join("settings.json.unreadable").exists());
        assert_eq!(settings.voice_provider, "auto");
        assert_eq!(settings.voice_agy_model, "m");
        settings.save(&path).unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for (key, value) in [
            ("usage_grok", serde_json::json!(false)),
            ("voice_grok_model", "grok-4".into()),
            ("voice_opencode_model", "opencode/big-pickle".into()),
            ("voice_pi_model", "pi-model".into()),
        ] {
            assert_eq!(saved[key], value, "{key}");
        }
        for picked in ["auto", "claude", "codex", "agy"] {
            let text = format!(r#"{{"voice_provider": "{picked}"}}"#);
            assert_eq!(Settings::parse(&text).voice_provider, picked);
        }
        assert_eq!(
            Settings::parse(r#"{"voice_provider": ""}"#).voice_provider,
            "auto"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_from_a_build_with_the_dock_is_read_whole() {
        // The dock was in builds before 1.9.0 and is gone: its keys are kept as any unknown one, and nothing else
        // in such a file falls back to its default.
        let text = r#"{"dock": true, "dock_look": "glass", "dock_glass_light": 40, "top_bar": true, "shape": "pill"}"#;
        let settings = Settings::parse(text);
        assert!(settings.top_bar);
        assert_eq!(settings.shape, Shape::Pill);
        assert_eq!(settings.newer.get("dock"), Some(&true.into()));
        assert_eq!(settings.newer.get("dock_look"), Some(&"glass".into()));
        let saved = serde_json::to_string(&settings).unwrap();
        assert_eq!(Settings::parse(&saved), settings);
    }

    #[test]
    fn saved_settings_read_back_the_same() {
        let dir =
            std::env::temp_dir().join(format!("isle-windows-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        let settings = Settings {
            look: Look::Glass,
            clock_format: ClockFormat::Twelve,
            ..Settings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), (settings, true));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_not_read_whole_is_kept_aside_first_and_read_as_far_as_it_can_be() {
        let dir = std::env::temp_dir().join(format!("isle-windows-aside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        assert_eq!(Settings::load(&path), (Settings::default(), true));
        // Saved by an editor in an older code page ("café.exe" in Latin-1): not UTF-8.
        let mut first =
            br#"{"shape": "pill", "usage_agy": true, "clipboard_ignored_apps": ["caf"#.to_vec();
        first.push(0xE9);
        first.extend_from_slice(br#".exe"]}"#);
        std::fs::write(&path, &first).unwrap();
        let (settings, may_save) = Settings::load(&path);
        assert!(may_save);
        assert_eq!(settings.shape, Shape::Pill);
        assert!(settings.usage_agy);
        assert_eq!(
            std::fs::read(path.with_extension("json.unreadable")).unwrap(),
            first
        );
        // The bug report says so.
        assert!(crate::report::troubles().iter().any(|line| line.ends_with(
            "The settings couldn\u{2019}t all be read; the rest are as Isle came, the file kept beside them"
        )));
        // A later file cut short is kept beside the first, never over it.
        std::fs::write(&path, r#"{"shape": "pill","#).unwrap();
        assert_eq!(Settings::load(&path), (Settings::default(), true));
        assert_eq!(
            std::fs::read(path.with_extension("json.unreadable")).unwrap(),
            first
        );
        assert_eq!(
            std::fs::read_to_string(path.with_extension("json.unreadable.2")).unwrap(),
            r#"{"shape": "pill","#
        );
        // One value this Isle can't read: kept aside too, the rest read.
        std::fs::write(
            &path,
            r#"{"shape": "pill", "island_monitor": "everywhere"}"#,
        )
        .unwrap();
        assert_eq!(Settings::load(&path).0.shape, Shape::Pill);
        assert!(path.with_extension("json.unreadable.3").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_same_bad_file_is_kept_aside_once() {
        let dir = std::env::temp_dir().join(format!("isle-windows-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        // A newer Isle's choice: not read whole at each start until a setting is saved.
        std::fs::write(&path, r#"{"island_monitor": "everywhere"}"#).unwrap();
        for _ in 0..3 {
            assert!(Settings::load(&path).1);
        }
        let kept = std::fs::read_dir(&dir)
            .unwrap()
            .filter(|entry| {
                let name = entry.as_ref().unwrap().file_name();
                name.to_string_lossy().contains("unreadable")
            })
            .count();
        assert_eq!(kept, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn seconds_follow_the_taskbar_until_said() {
        use crate::clock::Seconds;
        assert_eq!(Settings::default().clock_seconds, Seconds::System);
        assert_eq!(
            Settings::parse(r#"{"clock_seconds": "show"}"#).clock_seconds,
            Seconds::Show
        );
        let hide = Settings::parse(r#"{"clock_seconds": "hide"}"#);
        assert_eq!(hide.clock_seconds, Seconds::Hide);
        assert!(
            serde_json::to_string(&hide)
                .unwrap()
                .contains(r#""clock_seconds":"hide""#)
        );
    }

    #[test]
    fn home_shows_the_cards_picked_four_until_said() {
        // As GNOME's `home-cards`: four pages on until said that always have something to show, Notifications, the
        // Timer (its name "focus", as every page setting has it), Reminders and the Calendar; Music only if picked.
        assert_eq!(
            Settings::default().home_cards,
            ["notifications", "focus", "reminders", "calendar"]
        );
        // A file from before, with the unreleased hidden cards: it loads, Home's own four; the key ignored (kept as
        // any key this Isle doesn't know).
        let older = Settings::parse(r#"{"shape": "pill", "home_hidden_cards": ["usage"]}"#);
        assert_eq!(older.shape, Shape::Pill);
        assert_eq!(older.home_cards, Settings::default().home_cards);
        assert!(older.newer.contains_key("home_hidden_cards"));
        // None picked stays none.
        assert!(
            Settings::parse(r#"{"home_cards": []}"#)
                .home_cards
                .is_empty()
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_file_that_cannot_be_read_is_never_saved_over() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("isle-windows-locked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, r#"{"shape": "pill"}"#).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads it anyway: nothing to see then.
        if std::fs::read(&path).is_err() {
            assert_eq!(Settings::load(&path), (Settings::default(), false));
            assert!(!path.with_extension("json.unreadable").exists());
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
