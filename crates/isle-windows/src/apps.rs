// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::path::Path;

use isle_core::app_usage::{AppTotal, AppUsage, KEEP_DAYS, MAX_REPORT_MS};

/// The app in front counts until five minutes without input, unless something holds the session awake
/// (IDLE_MS in appUsage.js); what is timed is kept at most once a minute (REPORT_MS).
pub const IDLE_MS: u32 = 5 * 60 * 1000;
pub const REPORT_MS: u32 = 60 * 1000;
/// A stretch shorter than this (passing an app on the way to another) is no row (AppUsageReports' `minMs`).
pub const MIN_STRETCH_MS: i64 = 1000;

/// An app as it is timed: what names it from one run to the next, and its name as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub name: String,
}

/// A stretch of one app in front: when it began (milliseconds since the epoch) and how long it lasted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    pub id: String,
    pub name: String,
    pub start_ms: i64,
    pub ms: i64,
}

/// The app in front's running time (AppUsageSession): `now` a clock that never jumps and stands still while the
/// computer sleeps, `wall` the epoch clock, both in milliseconds.
#[derive(Debug, Default)]
pub struct Session {
    app: Option<App>,
    since: i64,
    since_wall: i64,
}

impl Session {
    /// Times `app`, or nothing with none. The same app keeps the session it has, so two of its windows do not
    /// split the time. The previous app's stretch, if any.
    pub fn switch_to(&mut self, app: Option<&App>, now: i64, wall: i64) -> Option<Stretch> {
        if app.map(|a| &a.id) == self.app.as_ref().map(|a| &a.id) {
            return None;
        }
        let ended = self.flush(now, wall);
        self.app = app.cloned();
        (self.since, self.since_wall) = if self.app.is_some() {
            (now, wall)
        } else {
            (0, 0)
        };
        ended
    }

    /// The time since the last stretch, and goes on timing; none when nothing is timed.
    pub fn flush(&mut self, now: i64, wall: i64) -> Option<Stretch> {
        let app = self.app.as_ref()?;
        let stretch = Stretch {
            id: app.id.clone(),
            name: app.name.clone(),
            start_ms: self.since_wall,
            ms: (now - self.since).max(0),
        };
        self.since = now;
        self.since_wall = wall;
        Some(stretch)
    }

    /// Ends the session, with its last stretch; nothing is timed afterwards.
    pub fn end(&mut self, now: i64, wall: i64) -> Option<Stretch> {
        let ended = self.flush(now, wall);
        self.app = None;
        self.since = 0;
        self.since_wall = 0;
        ended
    }

    /// The app timed now, and how long since its last stretch.
    pub fn current(&self, now: i64) -> Option<(&App, i64)> {
        self.app
            .as_ref()
            .map(|app| (app, (now - self.since).max(0)))
    }
}

/// Adds `stretch` to `usage`, split at local midnights: `local` gives an instant's local day (`YYYY-MM-DD`) and the
/// next local midnight, both from the epoch milliseconds.
pub fn record_span(
    usage: &mut AppUsage,
    stretch: &Stretch,
    local: impl Fn(i64) -> Option<(String, i64)>,
) -> bool {
    if stretch.start_ms <= 0 || !(1..=MAX_REPORT_MS).contains(&stretch.ms) {
        return false;
    }
    let end = stretch.start_ms.saturating_add(stretch.ms);
    let mut cursor = stretch.start_ms;
    let mut parts = Vec::new();
    loop {
        let Some((day, midnight)) = local(cursor) else {
            return false;
        };
        // A day ends after it began; at most 24 hours cross two midnights (three days, with a short one).
        if midnight <= cursor || parts.len() > 3 {
            return false;
        }
        let until = end.min(midnight);
        parts.push((day, until - cursor));
        if until >= end {
            break;
        }
        cursor = midnight;
    }
    for (day, ms) in parts {
        if ms > 0 {
            usage.record(&day, &stretch.id, &stretch.name, ms);
        }
    }
    true
}

/// The `count` days up to `today` (year, month, day), oldest first, as `YYYY-MM-DD` (isled's `days_back`).
pub fn days_back((year, month, day): (i32, u32, u32), count: u32) -> Vec<String> {
    let today = days_from_civil(year, month, day);
    (0..i64::from(count))
        .rev()
        .map(|back| {
            let (y, m, d) = civil_from_days(today - back);
            format!("{y:04}-{m:02}-{d:02}")
        })
        .collect()
}

/// Days since 1970-01-01 of a date in the proleptic Gregorian calendar (H. Hinnant's `days_from_civil`).
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let month = i64::from(month);
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let of_era_day = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_era_day - 719_468
}

/// The date of a day since 1970-01-01 (`civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * shifted + 2) / 5 + 1) as u32;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    } as u32;
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// Which days the page sums: today, the last seven or the last 30 (PERIODS in pages/apps.js).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Period {
    #[default]
    Today,
    Week,
    Month,
}

impl Period {
    pub const ALL: [Period; 3] = [Period::Today, Period::Week, Period::Month];

    /// Its segment's word.
    pub fn label(self) -> &'static str {
        match self {
            Period::Today => "Today",
            Period::Week => "7 days",
            Period::Month => "30 days",
        }
    }

    /// What follows its total ("2h 5m today").
    pub fn total(self) -> &'static str {
        match self {
            Period::Today => "today",
            Period::Week => "in 7 days",
            Period::Month => "in 30 days",
        }
    }
}

/// Each app's time today, in the last seven days and in the last 30 (all that is kept), most used first, as isled's
/// `GetStats` answers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub today: Vec<AppTotal>,
    pub week: Vec<AppTotal>,
    pub month: Vec<AppTotal>,
}

impl Stats {
    /// From `usage`, `days` the 30 kept, oldest first.
    pub fn of(usage: &AppUsage, days: &[String]) -> Self {
        let today = days.last().map_or("", String::as_str);
        let week = &days[days.len().saturating_sub(7)..];
        Self {
            today: usage.totals([today]),
            week: usage.totals(week.iter().map(String::as_str)),
            month: usage.totals(days.iter().map(String::as_str)),
        }
    }

    pub fn period(&self, period: Period) -> &[AppTotal] {
        match period {
            Period::Today => &self.today,
            Period::Week => &self.week,
            Period::Month => &self.month,
        }
    }
}

/// `apps` with `live` (the app in front and the time it has run since it was last kept) added in, most used first,
/// as the page shows them the moment it opens (appUsage.js sends the stretch so far as the page opens).
pub fn with_live(apps: &[AppTotal], live: Option<(&App, i64)>) -> Vec<AppTotal> {
    let mut apps = apps.to_vec();
    let Some((app, ms)) = live.filter(|(_, ms)| *ms > 0) else {
        return apps;
    };
    match apps.iter_mut().find(|total| total.id == app.id) {
        Some(total) => total.ms = total.ms.saturating_add(ms),
        None => apps.push(AppTotal {
            id: app.id.clone(),
            name: app.name.clone(),
            ms,
        }),
    }
    // As isle-core sorts: the most time first, then by name, then by id.
    apps.sort_by(|a, b| {
        b.ms.cmp(&a.ms)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    apps
}

/// "<1m", "45m", "2h", "2h 5m" (format.js's `hoursMinutes`).
pub fn hours_minutes(ms: i64) -> String {
    if ms < 60_000 {
        return if ms > 0 { "<1m" } else { "0m" }.into();
    }
    let minutes = (ms as f64 / 60_000.0).round() as i64;
    let hours = minutes / 60;
    match (hours, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

/// The days kept, read from `path`: none yet, or none readable (a file that is not app usage is moved aside to
/// `.corrupt`, as isled's store does, so the next save does not lose it). Whether it may be saved over.
pub fn load(path: &Path) -> (AppUsage, bool) {
    match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(usage) => (usage, true),
            Err(_) => {
                crate::report::unreadable(path);
                let moved = std::fs::rename(path, path.with_extension("json.corrupt")).is_ok();
                (AppUsage::default(), moved)
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => (AppUsage::default(), true),
        // There but unreadable (locked by another program): never written over.
        Err(_) => {
            crate::report::unreadable(path);
            (AppUsage::default(), false)
        }
    }
}

/// To `path`, whole or not at all: written beside it, then moved over it.
pub fn save(path: &Path, usage: &AppUsage) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("json.new");
    std::fs::write(
        &temporary,
        serde_json::to_string(usage).map_err(std::io::Error::other)?,
    )?;
    std::fs::rename(&temporary, path)
}

/// The 30 days kept, as `days_back` gives them for today.
pub fn kept_days(today: (i32, u32, u32)) -> Vec<String> {
    days_back(today, KEEP_DAYS)
}

/// A window of Windows' own shell, by its class: the desktop (shown with Win+D), or a part that comes to the front
/// for a moment (the taskbar, its previews of an app's windows, its menus, Task View) and leaves the app before it
/// the one in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellPart {
    Desktop,
    Passing,
}

pub fn shell_part(class: &str) -> Option<ShellPart> {
    match class {
        "Progman" | "WorkerW" => Some(ShellPart::Desktop),
        "Shell_TrayWnd"
        | "Shell_SecondaryTrayWnd"
        | "XamlExplorerHostIslandWindow"
        | "TaskListThumbnailWnd"
        | "MultitaskingViewFrame"
        | "ForegroundStaging"
        | "NotifyIconOverflowWindow"
        | "TopLevelWindowForOverflowXamlIsland" => Some(ShellPart::Passing),
        _ => None,
    }
}

/// Programs that are Windows itself, never an app someone uses: the lock screen, Start and its search, the notification
/// centre and quick settings, the touch keyboard and emoji panel.
pub fn is_shell(file_name: &str) -> bool {
    const SHELL: [&str; 8] = [
        "lockapp.exe",
        "logonui.exe",
        "startmenuexperiencehost.exe",
        "searchhost.exe",
        "searchapp.exe",
        "shellexperiencehost.exe",
        "shellhost.exe",
        "textinputhost.exe",
    ];
    let name = file_name.to_ascii_lowercase();
    SHELL.contains(&name.as_str())
}

/// The program that holds a Store app's window: the app itself is the window inside it.
pub fn is_frame_host(file_name: &str) -> bool {
    file_name.eq_ignore_ascii_case("ApplicationFrameHost.exe")
}

/// A program's name from its path when it says none of its own: its file's, without ".exe".
pub fn name_from_path(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = file
        .len()
        .checked_sub(4)
        .filter(|&at| file.is_char_boundary(at) && file[at..].eq_ignore_ascii_case(".exe"))
        .map_or(file, |at| &file[..at]);
    if stem.is_empty() {
        file.to_owned()
    } else {
        stem.to_owned()
    }
}

/// A bar's white on glass, by the app's place in the list: the most used the brightest.
const GLASS_SHADES: [f64; 4] = [1.0, 0.78, 0.6, 0.45];

/// The colour an icon is mostly: the mean of its opaque, coloured pixels, each counted by how vivid it is, and
/// lifted to read on black; None for an icon with none (grey, black or white). `pixels` are premultiplied BGRA.
pub fn icon_color(pixels: &[u8]) -> Option<[u8; 3]> {
    let (mut sums, mut weight) = ([0.0f64; 3], 0.0f64);
    for pixel in pixels.as_chunks::<4>().0 {
        let alpha = f64::from(pixel[3]);
        if alpha < 128.0 {
            continue;
        }
        let straight = |channel: u8| (f64::from(channel) * 255.0 / alpha).min(255.0);
        let (b, g, r) = (straight(pixel[0]), straight(pixel[1]), straight(pixel[2]));
        let most = r.max(g).max(b);
        let vivid = most - r.min(g).min(b);
        // Near grey or near black: not the icon's colour.
        if vivid < 40.0 || most < 60.0 {
            continue;
        }
        for (sum, channel) in sums.iter_mut().zip([r, g, b]) {
            *sum += channel * vivid;
        }
        weight += vivid;
    }
    if weight <= 0.0 {
        return None;
    }
    let color = sums.map(|sum| sum / weight);
    // As bright as a bar on black needs: its strongest channel at 200 at least, its hue kept.
    let lift = (200.0 / color.iter().copied().fold(1.0, f64::max)).max(1.0);
    Some(color.map(|channel| (channel * lift).round().min(255.0) as u8))
}

/// A bar's colour and opacity: the app's own on black (white without one), white on glass, dimmer down the list
/// (`place` from 0).
pub fn bar_color(color: Option<[u8; 3]>, place: usize, glass: bool) -> ([u8; 3], f64) {
    if glass {
        ([255; 3], GLASS_SHADES[place.min(GLASS_SHADES.len() - 1)])
    } else {
        (color.unwrap_or([255; 3]), 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_own_shell_is_told_by_its_class() {
        assert_eq!(shell_part("Progman"), Some(ShellPart::Desktop));
        assert_eq!(shell_part("WorkerW"), Some(ShellPart::Desktop));
        for passing in [
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "XamlExplorerHostIslandWindow",
            "TaskListThumbnailWnd",
            "MultitaskingViewFrame",
        ] {
            assert_eq!(shell_part(passing), Some(ShellPart::Passing), "{passing}");
        }
        // Apps' own windows, File Explorer's among them, and a Store app's frame.
        for app in [
            "Chrome_WidgetWin_1",
            "CabinetWClass",
            "ApplicationFrameWindow",
            "",
        ] {
            assert_eq!(shell_part(app), None, "{app}");
        }
    }

    #[test]
    fn an_icon_is_the_colour_of_its_vivid_pixels() {
        // BGRA: a red, a white, a grey and a clear blue.
        let pixels = [
            [30, 40, 230, 255],
            [255, 255, 255, 255],
            [90, 90, 90, 255],
            [0, 0, 0, 0],
        ]
        .concat();
        assert_eq!(icon_color(&pixels), Some([230, 40, 30]));
        // A dark colour is lifted to read on black, its hue kept.
        assert_eq!(icon_color(&[100, 60, 20, 255]), Some([40, 120, 200]));
        // Premultiplied pixels are read as their own colour.
        assert_eq!(icon_color(&[50, 30, 10, 128]), Some([40, 120, 200]));
        assert_eq!(icon_color(&[120, 120, 120, 255, 0, 0, 0, 255]), None);
        assert_eq!(icon_color(&[0, 0, 20, 20]), None);
    }

    #[test]
    fn bars_take_the_apps_colour_on_black_and_four_whites_on_glass() {
        assert_eq!(bar_color(Some([10, 20, 30]), 3, false), ([10, 20, 30], 1.0));
        assert_eq!(bar_color(None, 0, false), ([255; 3], 1.0));
        assert_eq!(bar_color(Some([10, 20, 30]), 0, true), ([255; 3], 1.0));
        assert_eq!(bar_color(None, 9, true), bar_color(None, 3, true));
    }

    fn app(id: &str) -> App {
        App {
            id: id.into(),
            name: id.to_uppercase(),
        }
    }

    #[test]
    fn a_session_times_the_app_in_front_and_hands_over() {
        let mut session = Session::default();
        assert_eq!(session.switch_to(Some(&app("a")), 1_000, 10_000), None);
        // Another window of the same app: the session goes on.
        assert_eq!(session.switch_to(Some(&app("a")), 3_000, 12_000), None);
        let ended = session.switch_to(Some(&app("b")), 5_000, 14_000).unwrap();
        assert_eq!(
            (ended.id.as_str(), ended.start_ms, ended.ms),
            ("a", 10_000, 4_000)
        );
        let flushed = session.flush(6_000, 15_000).unwrap();
        assert_eq!(
            (flushed.id.as_str(), flushed.start_ms, flushed.ms),
            ("b", 14_000, 1_000)
        );
        assert_eq!(
            session.current(6_500).map(|(a, ms)| (a.id.as_str(), ms)),
            Some(("b", 500))
        );
        let last = session.end(9_000, 18_000).unwrap();
        assert_eq!((last.start_ms, last.ms), (15_000, 3_000));
        assert_eq!(session.flush(10_000, 19_000), None);
        assert_eq!(session.current(10_000), None);
    }

    #[test]
    fn nothing_in_front_ends_the_stretch() {
        let mut session = Session::default();
        session.switch_to(Some(&app("a")), 0, 100);
        let ended = session.switch_to(None, 2_000, 2_100).unwrap();
        assert_eq!(ended.ms, 2_000);
        assert_eq!(session.switch_to(None, 3_000, 3_100), None);
    }

    /// Days of 24 hours from 2026-10-20 00:00 at the epoch's 1_000_000_000 ms, for the split.
    fn local(ms: i64) -> Option<(String, i64)> {
        const DAY: i64 = 86_400_000;
        const START: i64 = 1_000_000_000;
        let index = (ms - START).div_euclid(DAY);
        let day = 20 + index;
        Some((format!("2026-10-{day:02}"), START + (index + 1) * DAY))
    }

    fn stretch(start_ms: i64, ms: i64) -> Stretch {
        Stretch {
            id: "app".into(),
            name: "App".into(),
            start_ms,
            ms,
        }
    }

    #[test]
    fn a_stretch_across_midnight_is_split_between_the_days() {
        let mut usage = AppUsage::default();
        let start = 1_000_000_000 + 86_400_000 - 10 * 60_000;
        assert!(record_span(&mut usage, &stretch(start, 20 * 60_000), local));
        assert_eq!(usage.totals(["2026-10-20"])[0].ms, 10 * 60_000);
        assert_eq!(usage.totals(["2026-10-21"])[0].ms, 10 * 60_000);
    }

    #[test]
    fn impossible_stretches_are_refused_whole() {
        let mut usage = AppUsage::default();
        assert!(!record_span(&mut usage, &stretch(0, 1_000), local));
        assert!(!record_span(&mut usage, &stretch(1_000_000_000, 0), local));
        assert!(!record_span(
            &mut usage,
            &stretch(1_000_000_000, MAX_REPORT_MS + 1),
            local
        ));
        // A clock that says a day ends before it begins.
        assert!(!record_span(
            &mut usage,
            &stretch(1_000_000_000, 5_000),
            |ms| { Some(("2026-10-20".into(), ms)) }
        ));
        assert!(usage.is_empty());
    }

    #[test]
    fn days_back_cross_months_years_and_leap_days() {
        assert_eq!(
            days_back((2026, 3, 2), 3),
            ["2026-02-28", "2026-03-01", "2026-03-02"]
        );
        assert_eq!(days_back((2028, 3, 1), 2), ["2028-02-29", "2028-03-01"]);
        assert_eq!(days_back((2027, 1, 1), 2), ["2026-12-31", "2027-01-01"]);
        let month = kept_days((2026, 11, 26));
        assert_eq!(month.len(), 30);
        assert_eq!(month.first().unwrap(), "2026-10-28");
        assert_eq!(month.last().unwrap(), "2026-11-26");
    }

    #[test]
    fn stats_sum_today_the_week_and_the_month() {
        let mut usage = AppUsage::default();
        let days = days_back((2026, 11, 26), 30);
        usage.record("2026-11-26", "a", "A", 60_000);
        usage.record("2026-11-22", "b", "B", 120_000);
        usage.record("2026-11-01", "c", "C", 600_000);
        let stats = Stats::of(&usage, &days);
        assert_eq!(stats.period(Period::Today).len(), 1);
        assert_eq!(stats.period(Period::Week)[0].id, "b");
        assert_eq!(stats.period(Period::Month)[0].id, "c");
        assert_eq!(stats.period(Period::Month).len(), 3);
    }

    #[test]
    fn the_time_so_far_counts_as_the_page_opens() {
        let totals = vec![
            AppTotal {
                id: "a".into(),
                name: "A".into(),
                ms: 5_000,
            },
            AppTotal {
                id: "b".into(),
                name: "B".into(),
                ms: 4_000,
            },
        ];
        let b = app("b");
        let live = with_live(&totals, Some((&b, 2_000)));
        assert_eq!(live[0].id, "b");
        assert_eq!(live[0].ms, 6_000);
        let c = app("c");
        assert_eq!(with_live(&totals, Some((&c, 1))).len(), 3);
        assert_eq!(with_live(&totals, None), totals);
    }

    #[test]
    fn times_read_as_gnome_writes_them() {
        assert_eq!(hours_minutes(0), "0m");
        assert_eq!(hours_minutes(59_999), "<1m");
        assert_eq!(hours_minutes(60_000), "1m");
        assert_eq!(hours_minutes(89_999), "1m");
        assert_eq!(hours_minutes(90_000), "2m");
        assert_eq!(hours_minutes(3_600_000), "1h");
        assert_eq!(hours_minutes(3_900_000), "1h 5m");
        assert_eq!(hours_minutes(7_170_000), "2h");
    }

    #[test]
    fn the_shell_and_names_from_paths() {
        assert!(is_shell("LockApp.exe"));
        assert!(is_shell("SearchHost.EXE"));
        assert!(!is_shell("explorer.exe"));
        assert!(is_frame_host("applicationframehost.exe"));
        assert_eq!(name_from_path(r"C:\Program Files\Tool\tool.exe"), "tool");
        assert_eq!(name_from_path(r"C:\Apps\Thing.EXE"), "Thing");
        assert_eq!(name_from_path("plain"), "plain");
        assert_eq!(name_from_path(".exe"), ".exe");
    }

    #[test]
    fn kept_days_read_back_and_a_bad_file_is_moved_aside() {
        let dir = std::env::temp_dir().join(format!("isle-windows-apps-{}", std::process::id()));
        let path = dir.join("app-usage.json");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&path), (AppUsage::default(), true));
        let mut usage = AppUsage::default();
        usage.record("2026-11-26", "a", "A", 1_000);
        save(&path, &usage).unwrap();
        assert_eq!(load(&path), (usage, true));
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(load(&path), (AppUsage::default(), true));
        assert!(path.with_extension("json.corrupt").exists());
        assert!(crate::report::troubles().iter().any(|line| {
            line.ends_with("app-usage.json couldn\u{2019}t be read; Isle started without it")
        }));
        let _ = std::fs::remove_dir_all(dir);
    }
}
