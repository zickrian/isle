// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The Shelf on Windows: what isled's Shelf1 keeps on Linux (crates/isle-daemon/src/shelf.rs), kept here, and what
//! GNOME's Shelf page and controller do with it (gnome-extension/src/pages/shelf.js, controller.js). Files are kept
//! by their `file://` address, at most six (isle-core's `CAPACITY`), saved beside Settings so they stay across
//! restarts; the Shelf's own copies (a clipboard picture, a file from a phone) live in its folder and go when taken
//! off. Files dropped on the island, closed or open, land on it (`os::Target`); a tile dragged out goes to any app.

pub mod clipboard;
pub mod history;
pub mod os;
pub mod phone;
pub mod previews;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use isle_core::shelf::{Shelf, ShelfItem};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, RegisterDragDrop,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetDoubleClickTime, ReleaseCapture, SetCapture, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, KillTimer, PostMessageW, SM_CXDRAG, SM_CYDRAG, SetTimer, WM_APP,
};

use self::history::History;
use self::os::{Carried, Picture, Saved};
use self::previews::{Previews, What};
use super::App;
use super::alert::{Alert, Lead};
use super::pages::shelf::{Ask, Tab};
use super::pages::{Action, Kind};
use super::with_app;
use crate::layout::State;
use crate::report::OnPanic;
use crate::shelf::{self as rules, file_name, is_copy, path_from_uri, uri_from_path};

/// What its work off the island's thread sends the island's window; its wParam says what is ready.
pub const MESSAGE: u32 = WM_APP + 8;
const STARTED: usize = 0;
const PREVIEWS: usize = 1;
const PRUNED: usize = 2;
const SAVED: usize = 3;
const PICTURE: usize = 4;
const CLIPS: usize = 5;
const SHELVED: usize = 6;
const PHONE: usize = 7;
/// Its timers' ids on the island's window: 14 wakes the page when something on it changes by itself (a "Copied"
/// fades, the hint forgets a file added, a landing gives up waiting for the file's colour); 15 watches a drag that
/// left the island.
pub const TIMERS: [usize; 3] = [14, 15, 24];
const WAKE: usize = TIMERS[0];
const WATCH: usize = TIMERS[1];
/// A clipboard card removed goes from the history once it has shrunk away.
pub(super) const REMOVE_TIMER: usize = TIMERS[2];
/// A drag that left the island is looked at this often while its button is held: Windows tells a window nothing of
/// a drag elsewhere.
const WATCH_MS: u32 = 100;
/// A drag that opened the shelf and goes this far off closes it again (DRAG_AWAY, CSS px).
const DRAG_AWAY: f64 = 260.0;
/// A dragged file's colour is read within this long or not at all (COLOR_LATE_MS); the flare waits this long for a
/// new file's colour, then lights in the shelf's own (COLOR_WAIT_MS).
const COLOR_LATE: Duration = Duration::from_millis(1500);
const COLOR_WAIT: Duration = Duration::from_millis(400);
/// A tile's preview and a file's own icon (files.js's PREVIEW_SIZE, ICON_SIZE), pictures cut at twice the tile's
/// size at least, sharp on a display at 200% (thumbnails.js's PIXELS).
const PREVIEW: f64 = 52.0;
const ICON: f64 = 46.0;
/// The save alerts show this long (NOTIFICATION_DURATION).
const ALERT_MS: u32 = 4000;

pub struct Service {
    path: PathBuf,
    /// Whether the shelf may be saved: not over a file there but unreadable (`rules::load`).
    writable: bool,
    own_dir: PathBuf,
    shelf: Shelf,
    previews: Previews,
    pruning: Arc<AtomicBool>,
    pruned: Arc<Mutex<Vec<String>>>,
    saved: Arc<Mutex<Vec<(String, Saved)>>>,
    /// Files being saved into Downloads: a second ↓ on one is let be.
    saving: HashSet<String>,
    picture: Picture,
    /// The clipboard's history.
    history: History,
    /// Sharing with a phone.
    phone: phone::Phone,
    /// A press on a tile, where, which may become a drag out.
    press: Option<(String, i32, i32)>,
    /// The file to drag out once the app is free, and whether a file is being dragged out now.
    drag_path: Option<String>,
    dragging_out: bool,
    /// When a drag came in (its files' colours are waited on for a while).
    drag_since: Option<Instant>,
    /// The last click on a tile, for a double click.
    last_click: Option<(String, Instant)>,
    /// A file that just landed, waiting a moment for its colour.
    landing: Option<(String, Instant)>,
    /// Whether the Shelf page is on screen (open on it), as last looked.
    active: bool,
    /// Alerts that came while the island was open, shown once it closes (as GNOME queues them).
    waiting: Vec<Alert>,
    /// The island's window takes drops (it may not, if Windows refused it).
    _target: Option<IDropTarget>,
}

impl Service {
    /// Starts it for the island's window `hwnd`, its files in `dir` (beside Settings).
    pub fn start(hwnd: HWND, dir: &Path) -> Self {
        let path = dir.join("shelf.json");
        let own_dir = dir.join("shelf");
        let (shelf, writable, tidy) = rules::load(&path);
        if tidy {
            remove_unlisted_copies(&shelf, &own_dir);
        }
        // OLE is set up on this thread before the window is made (`run`).
        let target: IDropTarget = os::Target::new(hwnd).into();
        let target = unsafe { RegisterDragDrop(hwnd, &target) }
            .is_ok()
            .then_some(target);
        unsafe {
            let _ = PostMessageW(Some(hwnd), MESSAGE, WPARAM(STARTED), LPARAM(0));
        }
        Self {
            path,
            writable,
            own_dir,
            shelf,
            previews: Previews::new(hwnd, MESSAGE, PREVIEWS),
            pruning: Arc::default(),
            pruned: Arc::default(),
            saved: Arc::default(),
            saving: HashSet::new(),
            picture: Arc::default(),
            history: History::start(hwnd, dir, MESSAGE, CLIPS),
            phone: phone::Phone::new(hwnd),
            press: None,
            drag_path: None,
            dragging_out: false,
            drag_since: None,
            last_click: None,
            landing: None,
            active: false,
            waiting: Vec::new(),
            _target: target,
        }
    }

    fn own_dir(&self) -> String {
        self.own_dir.to_string_lossy().into_owned()
    }

    /// Takes `uri` off the shelf, deleting it only if it is the Shelf's own copy; whether it was there.
    fn remove(&mut self, uri: &str) -> bool {
        if !self.shelf.remove(uri) {
            return false;
        }
        if let Some(path) = path_from_uri(uri)
            && is_copy(&path, &self.own_dir())
        {
            let _ = std::fs::remove_file(path);
        }
        true
    }

    fn save(&self) {
        if self.writable {
            let _ = rules::save(&self.shelf, &self.path);
        }
    }

    /// The clipboard's number after Isle put something there itself: not a copy to keep.
    fn set_own(&mut self, own: Option<u32>) {
        self.history.set_own(own);
    }
}

/// Deletes copies in the Shelf's folder no longer on the shelf (taken off while Isle was not running), on a thread
/// of its own.
fn remove_unlisted_copies(shelf: &Shelf, dir: &Path) {
    let listed: Vec<String> = shelf
        .items()
        .iter()
        .filter_map(|item| path_from_uri(&item.uri))
        .map(|path| path.to_lowercase())
        .collect();
    let dir = dir.to_path_buf();
    let _ = std::thread::Builder::new()
        .name("isle-shelf-tidy".into())
        .spawn(move || {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                return;
            };
            for path in entries.flatten().map(|entry| entry.path()) {
                let name = path.to_string_lossy().to_lowercase();
                if path.is_file() && !listed.contains(&name) {
                    let _ = std::fs::remove_file(&path);
                }
            }
        });
}

/// Drags the file pressed on out of the island, with the app free meanwhile (Windows runs the drag's own loop of
/// messages); the island stays open while it goes.
pub fn drag_out() {
    let Some((hwnd, path)) = with_app(|app| {
        let path = app.shelf.drag_path.take()?;
        app.shelf.dragging_out = true;
        Some((app.island.hwnd, path))
    })
    .flatten() else {
        return;
    };
    os::drag_out(hwnd, &path);
    with_app(|app| {
        app.shelf.dragging_out = false;
        // Closes after the usual wait unless the pointer is back on it (GNOME's drag-end).
        app.tracking = false;
        app.leave_later();
    });
}

impl App {
    /// Another tab: typing in the Clipboard's search stops as its controls go (its words kept for its return).
    fn shelf_tab(&mut self, tab: Tab) {
        if tab != Tab::Clipboard && self.island.shelf.clips.searching {
            self.stop_typing(true);
        }
        self.island.shelf.show_tab(tab);
    }

    /// A click on its page.
    pub(super) fn shelf_ask(&mut self, ask: Ask) {
        match ask {
            Ask::Tab(tab) => {
                self.shelf_tab(tab);
                self.shelf_redraw();
            }
            Ask::Copy(uri) => self.shelf_copy(uri),
            Ask::Remove(uri) => {
                if self.shelf.remove(&uri) {
                    self.shelf.save();
                    self.shelf_sync();
                }
            }
            Ask::Save(uri) => self.shelf_save(uri),
            Ask::Clip(ask) => self.clips_ask(ask),
            Ask::Phone(ask) => self.phone_ask(ask),
            Ask::Show(path) => {
                os::show_in_folder(&path);
                if self.island.state == State::Alert {
                    self.alert_done();
                }
            }
        }
    }

    /// Its MESSAGE came: work done off the island's thread.
    pub(super) fn shelf_message(&mut self, wparam: WPARAM, _lparam: LPARAM) {
        match wparam.0 {
            STARTED => {
                self.shelf_settings();
                self.shelf_sync();
                self.clips_sync();
            }
            CLIPS => self.clips_reads(),
            PHONE => self.phone_message(_lparam.0 == 1),
            SHELVED => self.clips_shelved(),
            PREVIEWS => self.shelf_previews(),
            PRUNED => {
                let gone = self
                    .shelf
                    .pruned
                    .lock()
                    .map(|mut gone| std::mem::take(&mut *gone))
                    .unwrap_or_default();
                let mut changed = false;
                for uri in gone {
                    changed |= self.shelf.remove(&uri);
                }
                if changed {
                    self.shelf.save();
                    self.shelf_sync();
                }
            }
            SAVED => {
                let saved = self
                    .shelf
                    .saved
                    .lock()
                    .map(|mut saved| std::mem::take(&mut *saved))
                    .unwrap_or_default();
                for (uri, result) in saved {
                    self.shelf.saving.remove(&uri);
                    self.shelf_tell(saved_alert(result));
                }
            }
            PICTURE => {
                let picture = self.shelf.picture.lock().ok().and_then(|mut p| p.take());
                if let Some((picture, own)) = picture {
                    self.clips_picture(picture, own);
                }
            }
            _ => {}
        }
    }

    /// One of its TIMERS fired.
    pub(super) fn shelf_timer(&mut self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), id);
        }
        match id {
            REMOVE_TIMER => self.clips_removed(),
            WAKE => {
                if let Some((_, until)) = &self.shelf.landing
                    && *until <= Instant::now()
                {
                    self.shelf.landing = None;
                    self.shelf_land(None);
                }
                self.shelf_redraw();
            }
            WATCH => self.shelf_watch(),
            _ => {}
        }
    }

    /// Settings changed: the Shelf's tab shows unless it is left out (`hidden-pages`).
    pub(super) fn shelf_settings(&mut self) {
        let shown = !self
            .settings
            .hidden_pages
            .iter()
            .any(|page| page == "shelf");
        if shown != self.island.shelf.shown {
            self.island.shelf.shown = shown;
            self.island.changed(&self.graphics, &self.settings);
        }
        // History on or off (or the Shelf left out): the cards say so.
        self.clips_sync();
    }

    /// The island moved on (opened, closed, another page): the Shelf page comes on screen or goes (its
    /// `onActivate`, `onDeactivate`); alerts held while it was open show once it closes.
    pub(super) fn shelf_follow(&mut self) {
        let active = self.island.state == State::Open && self.island.page() == Kind::Shelf;
        if active != self.shelf.active {
            self.shelf.active = active;
            if active {
                self.shelf_prune();
                self.clips_activate();
            } else {
                self.island.shelf.deactivate();
                self.clips_deactivate();
            }
        }
        if self.island.state == State::Closed && !self.shelf.waiting.is_empty() {
            for alert in std::mem::take(&mut self.shelf.waiting) {
                self.post(alert);
            }
        }
    }

    /// Whether the island stays open whatever the pointer does: a file is dragged out of it, or into it.
    pub(super) fn shelf_holds_open(&self) -> bool {
        self.shelf.dragging_out || self.island.shelf.dropping()
    }

    /// Closes the island after the usual wait (COLLAPSE_DELAY_MS) unless the pointer is on it by then.
    fn leave_later(&self) {
        unsafe {
            SetTimer(
                Some(self.island.hwnd),
                super::LEAVE_TIMER,
                super::LEAVE_MS,
                None,
            );
        }
    }

    /// The shelf changed: the page shows it, its previews are made, and a file that just landed flares the light.
    fn shelf_sync(&mut self) {
        let items: Vec<ShelfItem> = self.shelf.shelf.items().to_vec();
        let own_dir = self.shelf.own_dir();
        let landed = self.island.shelf.set_items(items.clone(), &own_dir);
        self.shelf.phone.shelf_changed(&items);
        let dragged: Vec<String> = self.island.shelf.dragged().unwrap_or_default().to_vec();
        let wanted = |uri: &str| {
            items.iter().any(|item| item.uri == uri) || dragged.iter().any(|d| d == uri)
        };
        self.island.shelf.keep_previews(wanted);
        self.shelf.previews.keep_only(wanted);
        for item in &items {
            self.shelf_preview(&item.uri);
        }
        if let Some(uri) = landed
            && self.shelf.active
            && self.island.shelf.tab() == Tab::Files
        {
            match self.island.shelf.preview_color(&uri) {
                Some(color) => self.shelf_land(Some(color)),
                None => self.shelf.landing = Some((uri, Instant::now() + COLOR_WAIT)),
            }
        }
        self.island.changed(&self.graphics, &self.settings);
        self.shelf_wake();
    }

    /// Asks for `uri`'s preview unless it is made.
    fn shelf_preview(&mut self, uri: &str) {
        if self.island.shelf.preview_color(uri).is_some() {
            return;
        }
        let Some(path) = path_from_uri(uri) else {
            return;
        };
        let scale = self.scale().max(1.0);
        let picture = (PREVIEW * scale).ceil().max(2.0 * PREVIEW) as u32;
        let icon = (ICON * scale).ceil() as u32;
        self.shelf
            .previews
            .ask(uri, &path, What::Preview { picture, icon });
    }

    /// Previews came: on their tiles; a dragged file's colour into the light; a landed file's into its flare.
    fn shelf_previews(&mut self) {
        let made = self.shelf.previews.take();
        if made.is_empty() {
            return;
        }
        let landing = self.shelf.landing.clone();
        for preview in made {
            if ["app:", "type:", "thumb:"]
                .iter()
                .any(|prefix| preview.uri.starts_with(prefix))
            {
                self.island.shelf.clips.set_image(preview);
                continue;
            }
            if let Some((uri, _)) = &landing
                && *uri == preview.uri
            {
                self.shelf.landing = None;
                let color = preview.color;
                self.island.shelf.set_preview(preview);
                self.shelf_land(Some(color));
                continue;
            }
            self.island.shelf.set_preview(preview);
        }
        self.shelf_drag_colors();
        self.shelf_redraw();
    }

    /// The light takes the dragged files' colours, at most three, those read in time.
    fn shelf_drag_colors(&mut self) {
        if !self
            .shelf
            .drag_since
            .is_some_and(|since| since.elapsed() < COLOR_LATE)
        {
            return;
        }
        let Some(dragged) = self.island.shelf.dragged() else {
            return;
        };
        let colors: Vec<[f64; 3]> = dragged
            .iter()
            .take(3)
            .filter_map(|uri| self.island.shelf.preview_color(uri))
            .collect();
        let (mut light, _) = self.island.shelf.light();
        light.set_file_colors(&colors);
    }

    /// A file landed: the light flares in its colour, and the hint says so for a moment.
    fn shelf_land(&mut self, color: Option<[f64; 3]>) {
        {
            let (mut light, now) = self.island.shelf.light();
            light.land(color, now);
        }
        self.island.shelf.set_added(true);
        self.shelf_redraw();
    }

    /// Draws the island again unless frames are on their way anyway, and sets the page's wake.
    fn shelf_redraw(&mut self) {
        if !self.island.moving() {
            let _ = self.island.draw(&self.graphics);
        }
        self.shelf_wake();
    }

    /// The timer for the next change the page makes by itself, if any.
    fn shelf_wake(&mut self) {
        let landing = self
            .shelf
            .landing
            .as_ref()
            .map(|(_, until)| until.saturating_duration_since(Instant::now()));
        let next = match (self.island.shelf.wake_in(), landing) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        unsafe {
            match next {
                Some(wait) => {
                    SetTimer(
                        Some(self.island.hwnd),
                        WAKE,
                        (wait.as_millis() as u32).max(10),
                        None,
                    );
                }
                None => {
                    let _ = KillTimer(Some(self.island.hwnd), WAKE);
                }
            }
        }
    }

    /// Drops files gone since (moved or deleted, maybe while Isle was off), checked on a thread of their own: one on
    /// a share that went away can hang, and holds up nothing else.
    fn shelf_prune(&mut self) {
        if self.shelf.pruning.swap(true, Ordering::AcqRel) {
            return;
        }
        let files: Vec<(String, String)> = self
            .shelf
            .shelf
            .items()
            .iter()
            .filter_map(|item| path_from_uri(&item.uri).map(|path| (item.uri.clone(), path)))
            .collect();
        let (pruning, pruned, window) = (
            self.shelf.pruning.clone(),
            self.shelf.pruned.clone(),
            self.island.hwnd.0 as usize,
        );
        let started = std::thread::Builder::new()
            .name("isle-shelf-check".into())
            .spawn(move || {
                let _gone = OnPanic(|| pruning.store(false, Ordering::Release));
                let gone: Vec<String> = files
                    .into_iter()
                    .filter(|(_, path)| !Path::new(path).exists())
                    .map(|(uri, _)| uri)
                    .collect();
                if !gone.is_empty()
                    && let Ok(mut pruned) = pruned.lock()
                {
                    pruned.extend(gone);
                }
                pruning.store(false, Ordering::Release);
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(window as *mut _)),
                        MESSAGE,
                        WPARAM(PRUNED),
                        LPARAM(0),
                    );
                }
            })
            .is_ok();
        if !started {
            self.shelf.pruning.store(false, Ordering::Release);
        }
    }

    /// A click copies the file; a second one soon after opens it (files.js's `_onClicked`).
    fn shelf_copy(&mut self, uri: String) {
        let now = Instant::now();
        let window = Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
        let double = self
            .shelf
            .last_click
            .as_ref()
            .is_some_and(|(last, at)| *last == uri && now.duration_since(*at) < window);
        self.shelf.last_click = (!double).then(|| (uri.clone(), now));
        let Some(path) = path_from_uri(&uri) else {
            return;
        };
        if double {
            os::open(&path);
            return;
        }
        os::copy(
            self.island.hwnd,
            &path,
            MESSAGE,
            PICTURE,
            self.shelf.picture.clone(),
        );
        self.island.shelf.flash_copied(&uri);
        self.shelf_redraw();
    }

    /// ↓ on a file the Shelf keeps itself: into Downloads, then an alert says so, with Show (controller.js's
    /// `_saveToDownloads`). Only the Shelf's own copies, whoever asks.
    fn shelf_save(&mut self, uri: String) {
        let own_dir = self.shelf.own_dir();
        let Some(path) = path_from_uri(&uri).filter(|path| is_copy(path, &own_dir)) else {
            return;
        };
        if !self.shelf.saving.insert(uri.clone()) {
            return;
        }
        let (saved, window) = (self.shelf.saved.clone(), self.island.hwnd.0 as usize);
        os::save_to_downloads(&path, move |result| {
            if let Ok(mut saved) = saved.lock() {
                saved.push((uri, result));
            }
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(window as *mut _)),
                    MESSAGE,
                    WPARAM(SAVED),
                    LPARAM(0),
                );
            }
        });
    }

    /// The alert with `key` is no longer needed: off the island, or out of those waiting.
    fn shelf_forget_alert(&mut self, key: &str) {
        self.shelf.waiting.retain(|alert| alert.key != key);
        if self.island.state == State::Alert
            && self
                .island
                .alerts
                .shown
                .as_ref()
                .is_some_and(|alert| alert.key == key)
        {
            self.alert_done();
        }
    }

    /// Shows `alert` now, or once the island closes if it is open (GNOME queues alerts while it is open).
    fn shelf_tell(&mut self, alert: Alert) {
        if self.island.state == State::Open {
            self.shelf
                .waiting
                .retain(|waiting| waiting.key != alert.key);
            self.shelf.waiting.push(alert);
        } else {
            self.post(alert);
        }
    }

    /// A press on the open island: on a file's tile it may become a drag out, so the pointer is followed even off
    /// the island until it is let go.
    pub(super) fn shelf_press(&mut self, x: i32, y: i32) {
        if self.island.state != State::Open {
            return;
        }
        if let Some(Action::Shelf(Ask::Copy(uri))) = self.island.hit(x, y) {
            self.shelf.press = Some((uri, x, y));
            unsafe {
                SetCapture(self.island.hwnd);
            }
        }
    }

    /// Whether the pointer, pressed on a tile, has moved far enough to drag the file out (Windows' own drag
    /// distance); the drag is then made once the app is free (`drag_out`).
    pub(super) fn shelf_drags(&mut self, x: i32, y: i32) -> bool {
        let Some((_, from_x, from_y)) = &self.shelf.press else {
            return false;
        };
        let (reach_x, reach_y) =
            unsafe { (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG)) };
        if (x - from_x).abs() <= reach_x && (y - from_y).abs() <= reach_y {
            return false;
        }
        let Some((uri, ..)) = self.shelf.press.take() else {
            return false;
        };
        unsafe {
            let _ = ReleaseCapture();
        }
        self.shelf.drag_path = path_from_uri(&uri);
        self.shelf.drag_path.is_some()
    }

    /// The button came up: no drag after all.
    pub(super) fn shelf_release(&mut self) {
        if self.shelf.press.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
    }

    /// A drag came onto the island: files open it on the Shelf's Files tab, the light ready (controller.js's
    /// `drag-near`); anything else is left alone.
    pub(super) fn shelf_drag_enter(&mut self, what: Carried, at: (i32, i32)) -> DROPEFFECT {
        if self.shelf.dragging_out || !self.island.shelf.shown || self.island.hidden {
            return DROPEFFECT_NONE;
        }
        let uris: Vec<String> = match what {
            Carried::Nothing => return DROPEFFECT_NONE,
            Carried::Files(paths) => paths.iter().map(|path| uri_from_path(path)).collect(),
            Carried::Online => Vec::new(),
        };
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), WATCH);
        }
        if !self.island.shelf.dropping() {
            self.shelf_tab(Tab::Files);
            self.island.shelf.set_dropping(true);
            self.shelf.drag_since = Some(Instant::now());
            if self.island.state != State::Open || self.island.page() != Kind::Shelf {
                self.open_on(Kind::Shelf);
            }
        }
        for uri in uris.iter().take(3) {
            self.shelf_preview(uri);
        }
        self.island.shelf.set_dragged(uris);
        self.shelf_drag_colors();
        self.shelf_drag_over(at)
    }

    /// The drag moves over the island: over it once it is open, where a drop lands; whether it may.
    pub(super) fn shelf_drag_over(&mut self, _at: (i32, i32)) -> DROPEFFECT {
        if !self.island.shelf.dropping() {
            return DROPEFFECT_NONE;
        }
        let over = self.island.state == State::Open;
        let before = (self.island.shelf.refusal(), self.island.shelf.over());
        self.island.shelf.set_over(over);
        if before != (self.island.shelf.refusal(), self.island.shelf.over()) {
            self.shelf_redraw();
        }
        if over && self.island.shelf.refusal().is_none() {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        }
    }

    /// The drag left the island; it may come back, end elsewhere, or go far off (watched until then).
    pub(super) fn shelf_drag_leave(&mut self) {
        if !self.island.shelf.dropping() {
            return;
        }
        self.island.shelf.set_over(false);
        unsafe {
            SetTimer(Some(self.island.hwnd), WATCH, WATCH_MS, None);
        }
        self.shelf_redraw();
    }

    /// Files let go over the island: on the shelf unless they can't all land (shelf.js's `endDrop`); the light
    /// waits for them, then flares.
    pub(super) fn shelf_drop(&mut self, what: Carried) -> DROPEFFECT {
        unsafe {
            let _ = KillTimer(Some(self.island.hwnd), WATCH);
        }
        if self.shelf.dragging_out || !self.island.shelf.dropping() {
            return DROPEFFECT_NONE;
        }
        let paths = match what {
            Carried::Files(paths) => paths,
            Carried::Online | Carried::Nothing => Vec::new(),
        };
        let uris: Vec<String> = paths.iter().map(|path| uri_from_path(path)).collect();
        self.island.shelf.set_dragged(uris.clone());
        let over = self.island.state == State::Open;
        let landed = over && self.island.shelf.refusal().is_none();
        if landed {
            {
                let (mut light, now) = self.island.shelf.light();
                light.release(now);
            }
            self.island.shelf.flash_landed();
            let now = rules_now_ms();
            for (uri, path) in uris.iter().zip(&paths) {
                self.shelf.shelf.add(ShelfItem {
                    uri: uri.clone(),
                    name: file_name(path).to_owned(),
                    added_at_ms: now,
                });
            }
            self.shelf.save();
        }
        self.island.shelf.set_dropping(false);
        self.shelf.drag_since = None;
        self.shelf_sync();
        // The pointer is on it: it stays open, and closes as usual once the pointer leaves.
        self.tracking = false;
        self.leave_later();
        if landed {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        }
    }

    /// A drag that left the island: ended elsewhere (its button let go), or gone far off (DRAG_AWAY); else looked
    /// at again in a moment.
    fn shelf_watch(&mut self) {
        if !self.island.shelf.dropping() {
            return;
        }
        let held = unsafe {
            (GetAsyncKeyState(i32::from(VK_LBUTTON.0)) as u16 & 0x8000 != 0)
                || (GetAsyncKeyState(i32::from(VK_RBUTTON.0)) as u16 & 0x8000 != 0)
        };
        if !held {
            self.island.shelf.set_dropping(false);
            self.shelf.drag_since = None;
            self.shelf_redraw();
            self.leave_later();
            return;
        }
        if self.shelf_distance() > DRAG_AWAY * self.scale() {
            self.island.shelf.set_dropping(false);
            self.shelf.drag_since = None;
            if !self.pointer_on_island() {
                self.island
                    .go(&self.graphics, State::Closed, &self.settings);
                self.follow_ticks();
            }
            self.shelf_redraw();
            return;
        }
        unsafe {
            SetTimer(Some(self.island.hwnd), WATCH, WATCH_MS, None);
        }
    }

    /// How far the pointer is from the island's shape, in pixels.
    fn shelf_distance(&self) -> f64 {
        unsafe {
            let mut at = POINT::default();
            if GetCursorPos(&mut at).is_err() {
                return 0.0;
            }
            let _ = ScreenToClient(self.island.hwnd, &mut at);
            let Some(shape) = self.island.shape_box() else {
                return 0.0;
            };
            let dx = (shape.left - at.x).max(0).max(at.x - shape.right);
            let dy = (shape.top - at.y).max(0).max(at.y - shape.bottom);
            f64::from(dx).hypot(f64::from(dy))
        }
    }
}

/// The time now in epoch milliseconds, as the shelf dates its files.
fn rules_now_ms() -> i64 {
    super::island::now_ms()
}

/// How a save into Downloads went, as an alert (alerts.js's `savedToDownloads`, `saveFailed`).
fn saved_alert(result: Saved) -> Alert {
    match result {
        Ok(target) => {
            let name = target
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            Alert {
                key: "shelf-saved",
                motion: Some(crate::motion::IconMotion::Bounce),
                lead: Lead::Icon("isle-save-symbolic"),
                title: "Saved to Downloads".into(),
                subtitle: name,
                tone: Some(crate::look::GREEN),
                action: Some((
                    "Show",
                    Action::Shelf(Ask::Show(target.to_string_lossy().into_owned())),
                )),
                millis: ALERT_MS,
                page: None,
                trail: crate::win::osd::Trail::None,
                ..Default::default()
            }
        }
        Err(why) => Alert {
            key: "shelf-saved",
            lead: Lead::Icon("isle-warning-symbolic"),
            title: "Couldn\u{2019}t save to Downloads".into(),
            subtitle: why,
            tone: Some(crate::look::RED),
            action: None,
            millis: ALERT_MS,
            page: None,
            trail: crate::win::osd::Trail::None,
            ..Default::default()
        },
    }
}
