// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::PropertiesSystem::PSGetPropertyKeyFromName;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_CommonPrograms, FOLDERID_Programs, IEnumShellItems, IShellItem,
    IShellItem2, SHCreateItemFromParsingName, SIGDN, SIGDN_NORMALDISPLAY,
    SIGDN_PARENTRELATIVEPARSING,
};
use windows::core::{Interface, PCWSTR, w};

use super::{reg, window};
use crate::desk::{self, Outcome};
use crate::report::OnPanic;

/// How long an app just started is waited for to show a window, and one asked to close to be gone.
const OPEN_WAIT: Duration = Duration::from_secs(5);
const CLOSE_WAIT: Duration = Duration::from_secs(4);
/// The most apps `find_apps` names.
const MOST_FOUND: usize = 24;
pub const MOST_ALL: usize = 220;

/// An app in the Start menu's list: its name there, and what Windows starts it by.
pub struct App {
    pub name: String,
    pub id: String,
    pub search: String,
    pub executable: String,
}

/// What the Start menu lists beside apps: their manuals, websites and uninstallers.
const NOT_APPS: [&str; 9] = [
    "uninstall",
    "readme",
    "read me",
    "release notes",
    "documentation",
    "user guide",
    "license",
    "website",
    "manual",
];
const NOT_PROGRAMS: [&str; 7] = [".url", ".chm", ".html", ".htm", ".txt", ".pdf", ".rtf"];

/// The Start menu's list as last read: when, the Start menu folders' times then, and the apps.
struct Listed {
    at: Instant,
    stamp: [Option<SystemTime>; 2],
    apps: Arc<Vec<App>>,
}

/// Kept between asks (a hundred names and ids, some ten kilobytes): reading the Start menu takes a second or more.
static LISTED: Mutex<Option<Listed>> = Mutex::new(None);
/// A read of it is under way on a thread of its own.
static READING: AtomicBool = AtomicBool::new(false);
/// The list is read again when it is older than this, whatever the folders say (a Store app leaves them alone).
const LIST_KEPT: Duration = Duration::from_secs(10 * 60);

/// When the Start menu's folders (the user's and everyone's) last changed: an app installed or removed changes them.
fn stamp() -> [Option<SystemTime>; 2] {
    [&FOLDERID_Programs, &FOLDERID_CommonPrograms].map(|folder| {
        std::fs::metadata(super::known(folder)?)
            .and_then(|meta| meta.modified())
            .ok()
    })
}

/// Every app the Start menu lists, by name: the list kept, read anew only when there is none yet; one gone stale is
/// handed out as it is while a thread reads it again.
pub fn installed() -> Arc<Vec<App>> {
    let kept = LISTED.lock().ok().and_then(|listed| {
        listed.as_ref().map(|listed| {
            (
                Arc::clone(&listed.apps),
                listed.at.elapsed() > LIST_KEPT || listed.stamp != stamp(),
            )
        })
    });
    match kept {
        Some((apps, false)) => apps,
        Some((apps, true)) => {
            warm();
            apps
        }
        None => fresh(),
    }
}

/// Reads the Start menu's list now and keeps it.
pub fn fresh() -> Arc<Vec<App>> {
    let stamp = stamp();
    let apps = Arc::new(super::shell(read));
    if let Ok(mut listed) = LISTED.lock() {
        *listed = Some(Listed {
            at: Instant::now(),
            stamp,
            apps: Arc::clone(&apps),
        });
    }
    apps
}

/// Reads the Start menu's list again on a thread of its own, unless one already does.
pub fn warm() {
    if READING.swap(true, Ordering::AcqRel) {
        return;
    }
    let started = std::thread::Builder::new()
        .name("isle-desk-apps".into())
        .spawn(|| {
            let _gone = OnPanic(|| READING.store(false, Ordering::Release));
            super::ready();
            fresh();
            READING.store(false, Ordering::Release);
        });
    if started.is_err() {
        READING.store(false, Ordering::Release);
    }
}

/// The Start menu's list, read: every app it lists, by name.
fn read() -> Vec<App> {
    let mut apps = Vec::new();
    let mut seen = std::collections::HashSet::new();
    unsafe {
        let Ok(folder) =
            SHCreateItemFromParsingName::<_, _, IShellItem>(w!("shell:AppsFolder"), None)
        else {
            return apps;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else {
            return apps;
        };
        let key = |name: PCWSTR| {
            let mut key = PROPERTYKEY::default();
            PSGetPropertyKeyFromName(name, &mut key).ok().map(|()| key)
        };
        let executable_key = key(w!("System.Link.TargetParsingPath"));
        let id_key = key(w!("System.AppUserModel.ID"));
        // A bounded cache of launchable Shell identities, including registered packaged apps.
        while apps.len() < 2048 {
            let mut item = [None];
            let mut fetched = 0u32;
            if items.Next(&mut item, Some(&mut fetched)).is_err() || fetched != 1 {
                break;
            }
            let Some(item) = item[0].take() else {
                break;
            };
            let (Some(name), Some(parsing)) = (
                shown(&item, SIGDN_NORMALDISPLAY),
                shown(&item, SIGDN_PARENTRELATIVEPARSING),
            ) else {
                continue;
            };
            let properties = item.cast::<IShellItem2>().ok();
            let property = |key: Option<&PROPERTYKEY>| {
                let value = properties.as_ref()?.GetString(key?).ok()?;
                let string = value.to_string().ok();
                CoTaskMemFree(Some(value.0.cast()));
                string.filter(|value| !value.is_empty())
            };
            let id = property(id_key.as_ref()).unwrap_or(parsing);
            let lower = name.to_lowercase();
            let id_lower = id.to_lowercase();
            if NOT_APPS.iter().any(|word| lower.contains(word))
                || NOT_PROGRAMS.iter().any(|kind| id_lower.ends_with(kind))
                || !seen.insert(id_lower.clone())
            {
                continue;
            }
            let executable = property(executable_key.as_ref()).unwrap_or_default();
            let filename = executable.rsplit(['\\', '/']).next().unwrap_or_default();
            let search = format!("{lower}\n{id_lower}\n{}", filename.to_lowercase());
            apps.push(App {
                name,
                id,
                search,
                executable,
            });
        }
    }
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

/// One of `item`'s names.
fn shown(item: &IShellItem, which: SIGDN) -> Option<String> {
    unsafe {
        let name = item.GetDisplayName(which).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        text.map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
    }
}

/// The app among `apps` that `wanted` names: by its name, else by what Windows starts it by ("msedge", "chrome").
fn named<'a>(wanted: &str, apps: &'a [App]) -> Option<&'a App> {
    let names: Vec<Vec<&str>> = apps.iter().map(|app| vec![app.name.as_str()]).collect();
    desk::pick(wanted, &names)
        .or_else(|| {
            let ids: Vec<Vec<String>> = apps
                .iter()
                .map(|app| {
                    // The program's own name, or a Store app's ("Microsoft.WindowsNotepad_…!App").
                    let file = app.id.rsplit('\\').next().unwrap_or(&app.id);
                    let file = file.split(['_', '!']).next().unwrap_or(file);
                    vec![file.trim_end_matches(".exe").to_owned()]
                })
                .collect();
            let wanted = desk::squash(wanted);
            ids.iter()
                .position(|id| !wanted.is_empty() && desk::squash(&id[0]) == wanted)
        })
        .map(|index| &apps[index])
}

/// "No app called X is installed", with the nearest names.
fn no_such(wanted: &str, apps: &[App]) -> Outcome {
    let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();
    let near = desk::closest(wanted, &names, 3);
    Outcome::failed(if near.is_empty() {
        format!(
            "No app called \u{201c}{}\u{201d} is installed; find_apps lists what is.",
            desk::one_line(wanted, 60)
        )
    } else {
        format!(
            "No app called \u{201c}{}\u{201d} is installed; closest: {}.",
            desk::one_line(wanted, 60),
            near.join(", ")
        )
    })
}

/// Starts the app `wanted` names, as a click in the Start menu does, and waits a moment for its window.
pub fn open(wanted: &str) -> Outcome {
    if wanted.is_empty() {
        return Outcome::failed("open_app needs the app's name.");
    }
    let mut apps = installed();
    // One installed since the list was read.
    if named(wanted, &apps).is_none() {
        apps = fresh();
    }
    let Some(app) = named(wanted, &apps) else {
        return no_such(wanted, &apps);
    };
    if !super::open(&format!("shell:AppsFolder\\{}", app.id)) {
        return Outcome::failed(format!("Windows would not start {}.", app.name));
    }
    let until = Instant::now() + OPEN_WAIT;
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(250));
        let showing = window::open_windows()
            .iter()
            .any(|open| desk::pick(&app.name, std::slice::from_ref(&open.names)).is_some());
        if showing {
            return Outcome::done(format!("Opened {}.", app.name));
        }
    }
    Outcome::done(format!(
        "Started {}; its window has not shown yet.",
        app.name
    ))
}

/// The apps whose names contain any of `terms`; when none does, every app's name, for the AI to pick from.
pub fn find(terms: &[String]) -> String {
    let apps = installed();
    let terms: Vec<String> = terms
        .iter()
        .map(|term| desk::squash(term))
        .filter(|term| !term.is_empty())
        .collect();
    let found: Vec<&App> = apps
        .iter()
        .filter(|app| {
            let name = desk::squash(&app.name);
            terms.iter().any(|term| name.contains(term.as_str()))
        })
        .collect();
    if !found.is_empty() {
        let mut text = format!("find_apps {terms:?}: {} found.", found.len());
        for app in found.iter().take(MOST_FOUND) {
            text.push_str(&format!("\n- {}", app.name));
        }
        return text;
    }
    let mut text = if terms.is_empty() {
        format!("find_apps: {} apps are installed:", apps.len())
    } else {
        format!(
            "find_apps {terms:?}: no app has that in its name. Windows does not say what an app is for, so here \
             are all {} installed; pick the one that does it:",
            apps.len()
        )
    };
    let names: Vec<&str> = apps
        .iter()
        .take(MOST_ALL)
        .map(|app| app.name.as_str())
        .collect();
    text.push('\n');
    text.push_str(&names.join(", "));
    text
}

/// Asks the open app `wanted` names to close, each of its windows as its X does, and waits a moment for them to go.
pub fn close(wanted: &str) -> Outcome {
    if wanted.is_empty() {
        return Outcome::failed("close_app needs the app's name.");
    }
    let open = window::open_windows();
    let names: Vec<Vec<String>> = open.iter().map(|window| window.names.clone()).collect();
    let Some(index) = desk::pick(wanted, &names) else {
        return Outcome::failed(format!("{} is not open.", desk::one_line(wanted, 60)));
    };
    let name = open[index].name().to_owned();
    let its: Vec<&window::Open> = open.iter().filter(|window| window.name() == name).collect();
    let mut refused = false;
    for window in &its {
        refused |= window::above_isle(window.hwnd) || !window::ask_to_close(window.hwnd);
    }
    if refused {
        return Outcome::failed(format!(
            "{name} runs as administrator: Windows lets Isle not close it."
        ));
    }
    let until = Instant::now() + CLOSE_WAIT;
    loop {
        std::thread::sleep(Duration::from_millis(150));
        if its.iter().all(|window| !window::still_open(window.hwnd)) {
            return Outcome::done(format!("{name} closed."));
        }
        if Instant::now() >= until {
            return Outcome::failed(format!("{name} is still open; it may be asking to save."));
        }
    }
}

/// Plays (or finds) `query` or `uri` in Spotify, else on the web.
pub fn music(query: &str, uri: &str) -> Outcome {
    let installed = installed()
        .iter()
        .any(|app| desk::squash(&app.name).starts_with("spotify"));
    match desk::music(query, uri, installed) {
        Ok(music) if super::open(&music.target) => Outcome::done(music.said),
        Ok(_) => Outcome::failed("Windows would not open it."),
        Err(why) => Outcome::failed(why),
    }
}

/// A browser whose profiles Isle reads: its name, where it keeps them under the user's local folder, its program.
struct Browser {
    name: &'static str,
    data: [&'static str; 3],
    program: &'static str,
}

const BROWSERS: [Browser; 2] = [
    Browser {
        name: "Chrome",
        data: ["Google", "Chrome", "User Data"],
        program: "chrome.exe",
    },
    Browser {
        name: "Edge",
        data: ["Microsoft", "Edge", "User Data"],
        program: "msedge.exe",
    },
];

impl Browser {
    fn profiles(&self) -> Vec<desk::Profile> {
        let mut path = super::local_app_data();
        path.extend(self.data);
        std::fs::read_to_string(path.join("Local State"))
            .map(|state| desk::profiles(&state))
            .unwrap_or_default()
    }

    /// Where its program is, as Windows' "App Paths" say.
    fn path(&self) -> Option<PathBuf> {
        let key = format!(
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{}",
            self.program
        );
        [reg::USER, reg::MACHINE, reg::MACHINE32]
            .into_iter()
            .find_map(|hive| reg::text(hive, &key, ""))
            .map(|path| PathBuf::from(path.trim_matches('"')))
            .filter(|path| path.is_file())
    }
}

/// Chrome's and Edge's profiles, with each one's folder, name and account.
pub fn profiles() -> String {
    let mut text = String::from("chrome_profiles:");
    let mut any = false;
    for browser in &BROWSERS {
        let found = browser.profiles();
        if found.is_empty() {
            continue;
        }
        any = true;
        let count = match found.len() {
            1 => "1 profile".to_owned(),
            count => format!("{count} profiles"),
        };
        text.push_str(&format!("\n{} ({count}):", browser.name));
        for profile in found {
            text.push_str(&format!(
                "\n- folder \u{201c}{}\u{201d}: {}{}",
                profile.folder,
                profile.name,
                if profile.account.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", profile.account)
                }
            ));
        }
    }
    if !any {
        text.push_str(" neither Chrome nor Edge has a profile on this PC.");
    }
    text
}

/// Opens Chrome (or Edge, when `app` says so or only Edge has it) in `profile`: its folder, or its name.
pub fn profile(profile: &str, app: &str) -> Outcome {
    if profile.is_empty() {
        return Outcome::failed(
            "chrome_profile needs the profile's folder; chrome_profiles lists them.",
        );
    }
    let edge = desk::squash(app).contains("edge");
    let order: Vec<&Browser> = if edge {
        vec![&BROWSERS[1]]
    } else {
        BROWSERS.iter().collect()
    };
    for browser in order {
        let found = browser.profiles();
        let Some(folder) = found
            .iter()
            .find(|p| p.folder.eq_ignore_ascii_case(profile))
            .or_else(|| found.iter().find(|p| p.name.eq_ignore_ascii_case(profile)))
            .map(|p| p.folder.clone())
        else {
            continue;
        };
        let Some(path) = browser.path() else {
            return Outcome::failed(format!("{} could not be found to start.", browser.name));
        };
        return match std::process::Command::new(path)
            .arg(format!("--profile-directory={folder}"))
            .spawn()
        {
            Ok(_) => Outcome::done(format!("Opened {} in {folder}.", browser.name)),
            Err(e) => Outcome::failed(format!("{} would not start: {e}.", browser.name)),
        };
    }
    Outcome::failed(format!(
        "No profile \u{201c}{}\u{201d}; chrome_profiles lists them by folder.",
        desk::one_line(profile, 40)
    ))
}
