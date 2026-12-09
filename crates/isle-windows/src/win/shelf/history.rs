// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The clipboard history on Windows: what isled's Clipboard1 keeps on Linux (crates/isle-daemon/src/clipboard.rs),
//! kept here with isle-core's rules (at most 20 recent items and 10 pinned, text up to 512 KB, pictures by their
//! content), saved beside Settings; and what GNOME's clipboard.js and Shelf page do with it: a copy kept as Windows
//! says the clipboard changed, unless it is Isle's own, private, or from a program left out; a password manager's
//! copy cleared soon after leaves the history too; an item put back, pinned, handed to Files, removed or cleared.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use isle_core::clipboard::{Clip, ClipboardHistory, MAX_PINNED};
use isle_core::shelf::{CAPACITY, ShelfItem};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, GetClipboardSequenceNumber, RemoveClipboardFormatListener,
};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use super::clipboard::{self, Read, Reader, Rules, image_path, thumb_path};
use super::os;
use super::previews::What;
use super::{MESSAGE, PICTURE, SHELVED};
use crate::clips::{self as rules, SECRET_CLEARED_MS};
use crate::layout::State;
use crate::shelf::{file_name, path_from_uri, uri_from_path};
use crate::win::App;
use crate::win::island::now_ms;
use crate::win::pages::Kind;
use crate::win::pages::shelf::{ClipAsk, Need};

/// A private copy that couldn't be read stands for any copy this soon after it: better one copy left out
/// (UNREAD_SECRET_US).
const UNREAD_SECRET_MS: i64 = 30_000;
/// A card's program icon and a file type's (clips.js: 13 and 28 px).
const APP_ICON: f64 = 13.0;
const TYPE_ICON: f64 = 28.0;

pub struct History {
    pub items: ClipboardHistory,
    path: PathBuf,
    /// Where pictures are kept: `<hash>.png` and `<hash>.card.png`.
    pub dir: PathBuf,
    pub reader: Reader,
    /// The clipboard's number after Isle last put an item back: that change is not a copy to keep.
    own: Option<u32>,
    /// The text last kept and when, for a password manager clearing it soon after.
    last_text: Option<(u64, i64)>,
    /// A private copy's text's salted hash (none if unread), and when: the same text copied again without its mark
    /// is not kept either.
    secret: Option<(Option<u64>, i64)>,
    /// Items put back while the page is open, moved to the front as it goes.
    copied: Vec<u64>,
    /// Pictures copied onto the Files tab, by their new paths, as they are written.
    pub shelved: Arc<Mutex<Vec<String>>>,
    /// The newest save asked for; saves are written one at a time, and one a newer has passed is left.
    saves: Arc<(Mutex<()>, AtomicU64)>,
    /// Whether Windows tells the island's window of each copy: only while copies are kept.
    listening: bool,
    /// Whether the history may be saved: not over a file there but unreadable (`rules::load`).
    writable: bool,
}

impl History {
    /// The saved history, without pictures gone from disk; Windows tells `hwnd` of copies once `listen` asks.
    pub fn start(hwnd: HWND, dir: &Path, message: u32, kind: usize) -> Self {
        let path = dir.join("clipboard.json");
        let pictures = dir.join("clips");
        let (mut items, writable, tidy) = rules::load(&path);
        let before = items.items().len();
        items.retain(|item| {
            item.clip
                .image_hash()
                .is_none_or(|hash| image_path(&pictures, hash).is_file())
        });
        let gone = items.prune();
        let history = Self {
            items,
            path,
            dir: pictures,
            reader: Reader::new(hwnd, message, kind),
            own: None,
            last_text: None,
            secret: None,
            copied: Vec::new(),
            shelved: Arc::default(),
            saves: Arc::default(),
            listening: false,
            writable,
        };
        if history.items.items().len() != before {
            history.save();
        }
        history.forget(&gone);
        if tidy {
            history.remove_orphans();
        }
        history
    }

    /// Enables or disables Windows clipboard notifications; returns true when newly enabled.
    pub fn listen(&mut self, hwnd: HWND, on: bool) -> bool {
        if on == self.listening {
            return false;
        }
        self.listening = if on {
            unsafe { AddClipboardFormatListener(hwnd) }.is_ok()
        } else {
            let _ = unsafe { RemoveClipboardFormatListener(hwnd) };
            false
        };
        self.listening
    }

    /// The clipboard's number after Isle put something there itself.
    pub fn set_own(&mut self, own: Option<u32>) {
        if own.is_some() {
            self.own = own;
        }
    }

    /// Saved on a thread of its own: whole or not at all, written beside it, then moved over it. Two copies close
    /// together are two saves: written one after the other, never both into the same file at once, and an older
    /// one never over a newer.
    pub fn save(&self) {
        if !self.writable {
            return;
        }
        let Some(json) = rules::to_json(&self.items) else {
            return;
        };
        let path = self.path.clone();
        let saves = self.saves.clone();
        let this = saves.1.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = std::thread::Builder::new()
            .name("isle-clipboard-save".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let (writing, newest) = &*saves;
                let _one = writing.lock().unwrap_or_else(PoisonError::into_inner);
                if newest.load(Ordering::Acquire) != this {
                    return;
                }
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let temporary = path.with_extension("json.new");
                if std::fs::write(&temporary, json).is_ok() {
                    let _ = std::fs::rename(&temporary, &path);
                }
            });
    }

    /// Deletes the files of pictures no item refers to any more.
    fn forget(&self, hashes: &[String]) {
        for hash in hashes {
            let _ = std::fs::remove_file(image_path(&self.dir, hash));
            let _ = std::fs::remove_file(thumb_path(&self.dir, hash));
        }
    }

    /// Deletes files no item refers to (pictures dropped while Isle was off, half-written ones), on a thread.
    fn remove_orphans(&self) {
        let kept: Vec<String> = self.items.image_hashes().map(str::to_owned).collect();
        let dir = self.dir.clone();
        let _ = std::thread::Builder::new()
            .name("isle-clipboard-tidy".into())
            .spawn(move || {
                let Ok(entries) = std::fs::read_dir(&dir) else {
                    return;
                };
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let hash = name
                        .strip_suffix(".card.png")
                        .or_else(|| name.strip_suffix(".png"));
                    if !hash.is_some_and(|hash| kept.iter().any(|k| k == hash)) {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            });
    }
}

/// How far this computer's clock is ahead of UTC, in ms.
pub(in crate::win) fn clock_offset() -> i64 {
    let ms = |t: windows::Win32::Foundation::SYSTEMTIME| {
        rules::days_from_civil(i64::from(t.wYear), u32::from(t.wMonth), u32::from(t.wDay))
            * 86_400_000
            + i64::from(t.wHour) * 3_600_000
            + i64::from(t.wMinute) * 60_000
            + i64::from(t.wSecond) * 1000
    };
    unsafe { ms(GetLocalTime()) - ms(GetSystemTime()) }
}

impl App {
    /// Whether copies are kept: on in Settings, and the Shelf page in the island (nothing kept that can't be seen).
    fn clips_on(&self) -> bool {
        self.settings.clipboard_history && self.island.shelf.shown
    }

    /// The clipboard changed (WM_CLIPBOARDUPDATE): read it, unless it is Isle's own putting back.
    pub(in crate::win) fn shelf_clipboard(&mut self) {
        let now = unsafe { GetClipboardSequenceNumber() };
        if self.shelf.history.own.take() == Some(now) {
            return;
        }
        if !self.clips_on() {
            return;
        }
        self.shelf.history.reader.read(Rules {
            dir: self.shelf.history.dir.clone(),
            ignored: self.settings.clipboard_ignored_apps.clone(),
        });
    }

    /// Copies were read: kept, or left out (clipboard.js's `_addCopy`, `_noteSecret`, `_forgetSecret`).
    pub(super) fn clips_reads(&mut self) {
        let reads = self.shelf.history.reader.take();
        let on = self.clips_on();
        let now = now_ms();
        let mut changed = false;
        let history = &mut self.shelf.history;
        for read in reads {
            let (clip, app) = match read {
                Read::Text { text, app } => {
                    if let Some((hash, at)) = history.secret {
                        let unread = hash.is_none() && now - at < UNREAD_SECRET_MS;
                        if unread || hash == Some(history.reader.hash(&text)) {
                            continue;
                        }
                    }
                    (Clip::from_text(&text).ok(), app)
                }
                Read::Files { uris, app } => (Clip::from_uris(uris).ok(), app),
                Read::Image {
                    hash,
                    width,
                    height,
                    app,
                } => (
                    Some(Clip::Image {
                        hash,
                        width,
                        height,
                    }),
                    app,
                ),
                Read::Secret(hash) => {
                    history.secret = Some((hash, now));
                    history.last_text = None;
                    continue;
                }
                Read::Cleared => {
                    history.secret = None;
                    if let Some((id, at)) = history.last_text.take()
                        && now - at <= SECRET_CLEARED_MS
                        && history.items.get(id).is_some_and(|item| !item.pinned)
                        && let Some(gone) = history.items.remove(id)
                    {
                        history.forget(&gone);
                        changed = true;
                    }
                    continue;
                }
                Read::Nothing => continue,
            };
            let Some(clip) = clip.filter(|_| on) else {
                continue;
            };
            let text = matches!(clip, Clip::Text { .. } | Clip::Link { .. });
            history.secret = None;
            let added = history.items.add(clip, &app, now);
            history.forget(&added.unreferenced);
            history.last_text = text.then_some((added.id, now));
            changed = true;
        }
        if changed {
            self.shelf.history.save();
            self.clips_sync();
        }
    }

    /// The cards show the history as it is.
    pub(super) fn clips_sync(&mut self) {
        let items = rules::ordered(self.shelf.history.items.items())
            .into_iter()
            .cloned()
            .collect();
        let off = !self.clips_on();
        let started = self.shelf.history.listen(self.island.hwnd, !off);
        self.island.shelf.clips.set(items, off);
        self.clips_needs();
        self.island.changed(&self.graphics, &self.settings);
        self.shelf_redraw();
        if started {
            self.shelf_clipboard();
        }
    }

    /// Asks for the icons and thumbnails the cards want.
    pub(super) fn clips_needs(&mut self) {
        let scale = self.scale().max(1.0);
        for need in self.island.shelf.clips.needs() {
            let key = need.key();
            match need {
                Need::App(path) => self.shelf.previews.ask(
                    &key,
                    &path,
                    What::Icon((APP_ICON * scale).ceil() as u32),
                ),
                Need::Type(path) => self.shelf.previews.ask(
                    &key,
                    &path,
                    What::Icon((TYPE_ICON * scale).ceil() as u32),
                ),
                Need::Thumb(hash) => {
                    let path = thumb_path(&self.shelf.history.dir, &hash);
                    self.shelf
                        .previews
                        .ask(&key, &path.to_string_lossy(), What::Png);
                }
            }
        }
    }

    /// The page came on screen: the ages are told from now (`refreshAges`).
    pub(super) fn clips_activate(&mut self) {
        self.island.shelf.clips.age_at(now_ms(), clock_offset());
    }

    /// The page went: items put back while it was open move to the front, "Clear all" gives way (`onDeactivate`).
    pub(super) fn clips_deactivate(&mut self) {
        self.island.shelf.clips.end_confirm();
        let copied = std::mem::take(&mut self.shelf.history.copied);
        if copied.is_empty() {
            return;
        }
        let now = now_ms();
        for id in copied {
            self.shelf.history.items.touch(id, now);
        }
        self.shelf.history.save();
        self.clips_sync();
    }

    /// A click on the Clipboard tab.
    pub(super) fn clips_ask(&mut self, ask: ClipAsk) {
        match ask {
            ClipAsk::Copy(id) => self.clips_copy(id),
            ClipAsk::Pin(id) => {
                let Some(pinned) = self.shelf.history.items.get(id).map(|item| item.pinned) else {
                    return;
                };
                if !pinned && self.island.shelf.clips.pinned() >= MAX_PINNED {
                    self.island
                        .shelf
                        .clips
                        .flash(id, "isle-pin", "Pins full \u{b7} unpin one");
                } else if self.shelf.history.items.set_pinned(id, !pinned).is_ok() {
                    if !pinned {
                        self.island.shelf.clips.flash(id, "isle-pin-fill", "Pinned");
                    }
                    self.shelf.history.save();
                    self.clips_sync();
                    return;
                }
                self.shelf_redraw();
            }
            ClipAsk::Shelve(id) => self.clips_shelve(id),
            // Its first line with words, at most 120 characters, as a reminder (clips.js's "Add to Reminders").
            ClipAsk::Remind(id) => {
                let title = self
                    .shelf
                    .history
                    .items
                    .get(id)
                    .and_then(|item| crate::clips::reminder_title(&item.clip.preview()));
                if let Some(title) = title
                    && self.reminders_add(&title)
                {
                    self.island
                        .shelf
                        .clips
                        .flash(id, "isle-tasks", "Added to Reminders");
                }
                self.shelf_redraw();
            }
            // The card shrinks away first; its item goes once it has (`clips_removed`).
            ClipAsk::Remove(id) => {
                self.clips_removed();
                self.island.shelf.clips.remove_later(id);
                unsafe {
                    windows::Win32::UI::WindowsAndMessaging::SetTimer(
                        Some(self.island.hwnd),
                        super::REMOVE_TIMER,
                        crate::win::pages::shelf::CLIP_REMOVE.as_millis() as u32,
                        None,
                    );
                }
                self.shelf_redraw();
            }
            ClipAsk::Filter(kind) => {
                self.island.shelf.clips.set_filter(kind);
                self.clips_needs();
                self.shelf_redraw();
            }
            ClipAsk::Clear => {
                self.island.shelf.clips.confirm();
                self.shelf_redraw();
            }
            // The field in the button's place, typed in at once (`_openSearch`).
            ClipAsk::SearchOpen => {
                self.island.shelf.clips.searching = true;
                self.shelf_redraw();
                if !self.focus_field((Kind::Shelf, 0)) {
                    self.island.shelf.clips.searching = false;
                }
                self.shelf_redraw();
            }
            // A press in the field: the field's own (it takes the keys).
            ClipAsk::Search => {}
            ClipAsk::ClearAll => {
                self.island.shelf.clips.end_confirm();
                let gone = self.shelf.history.items.clear();
                self.shelf.history.forget(&gone);
                self.shelf.history.save();
                self.clips_sync();
            }
        }
    }

    /// The programs the copies kept came from (their files' paths, "" where not known), newest copy first.
    pub(in crate::win) fn clips_copied_from(&self) -> Vec<String> {
        self.shelf
            .history
            .items
            .items()
            .iter()
            .map(|item| item.app_id.clone())
            .collect()
    }

    /// Settings' "Clear history": every item but the pinned ones, as the page's own "Clear all".
    pub(in crate::win) fn clips_clear(&mut self) {
        self.clips_ask(ClipAsk::ClearAll);
    }

    /// An arrow key in the search: the card before or after the one chosen (`moveSelection`).
    pub(in crate::win) fn clips_choose(&mut self, step: i32) {
        if self.island.shelf.clips.choose(step) {
            self.clips_needs();
            self.shelf_redraw();
        }
    }

    /// The wheel over the cards moves them sideways; whether it did.
    pub(in crate::win) fn shelf_wheel(&mut self, delta: i32, x: i32, y: i32) -> bool {
        use crate::layout::State;
        use crate::win::pages::Kind;
        use crate::win::pages::shelf::Tab;
        if self.island.state != State::Open
            || self.island.page() != Kind::Shelf
            || self.island.shelf.tab() != Tab::Clipboard
        {
            return false;
        }
        let moved = self
            .island
            .shelf
            .clips
            .wheel(delta, f64::from(x), f64::from(y));
        if moved {
            self.clips_needs();
            self.shelf_redraw();
        }
        moved
    }

    /// The card that shrank away: its item off the history now, the list going on without it.
    pub(in crate::win) fn clips_removed(&mut self) {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(
                Some(self.island.hwnd),
                super::REMOVE_TIMER,
            );
        }
        let Some(id) = self.island.shelf.clips.take_removing() else {
            return;
        };
        if let Some(gone) = self.shelf.history.items.remove(id) {
            self.shelf.history.forget(&gone);
            self.shelf.history.save();
            self.clips_sync();
        }
    }

    /// What the search field said: Enter copies the first card shown (to paste where the keys go back to), Esc
    /// puts the search away, the keys gone elsewhere put an empty one away (`_closeSearch`), and a search left
    /// with its words is let go once the Shelf no longer shows.
    pub(in crate::win) fn clips_search_field(&mut self, said: super::super::field::Said) -> bool {
        use super::super::field::Said;
        match said {
            Said::Enter => {
                if let Some(id) = self.island.shelf.clips.first_shown() {
                    self.clips_copy(id);
                }
                false
            }
            Said::Escape => {
                self.island.shelf.clips.close_search();
                self.shelf_redraw();
                false
            }
            Said::Left => {
                let shown = self.island.state == State::Open
                    && !self.island.hidden
                    && self.island.page() == Kind::Shelf;
                let clips = &mut self.island.shelf.clips;
                if !shown || clips.search.edit.text().trim().is_empty() {
                    clips.close_search();
                }
                self.shelf_redraw();
                false
            }
        }
    }

    /// Puts an item back on the clipboard, left where it is in the list until the page goes (clips.js's
    /// `activated`, without `touch`); its card says "Copied".
    fn clips_copy(&mut self, id: u64) {
        let Some(item) = self.shelf.history.items.get(id).cloned() else {
            return;
        };
        let hwnd = self.island.hwnd;
        let own = match &item.clip {
            Clip::Text { text } | Clip::Link { text } => clipboard::put_text(hwnd, text),
            Clip::Files { uris } => {
                let paths: Vec<String> = uris.iter().filter_map(|uri| path_from_uri(uri)).collect();
                clipboard::put_files(hwnd, &paths)
            }
            Clip::Image { hash, .. } => {
                os::copy_picture(
                    hwnd,
                    &image_path(&self.shelf.history.dir, hash),
                    MESSAGE,
                    PICTURE,
                    self.shelf.picture.clone(),
                );
                None
            }
        };
        // Put there at once (a picture is read first, then put): another app holding the clipboard refused it.
        let at_once = !matches!(item.clip, Clip::Image { .. });
        if at_once && own.is_none() {
            self.island
                .shelf
                .clips
                .flash(id, "isle-warning-symbolic", "Couldn\u{2019}t copy");
            self.shelf_redraw();
            return;
        }
        if own.is_some() {
            self.shelf.history.own = own;
        }
        self.island
            .shelf
            .clips
            .flash(id, "isle-check-symbolic", "Copied");
        let copied = &mut self.shelf.history.copied;
        copied.retain(|other| *other != id);
        copied.push(id);
        self.shelf_redraw();
    }

    /// A picture read for the clipboard is put there; a history item's is not kept again.
    pub(super) fn clips_picture(&mut self, image: os::ClipboardImage, own: bool) {
        let number = clipboard::put_image(self.island.hwnd, image.png, image.dib);
        if own {
            self.shelf.history.own = number;
        }
    }

    /// A picture or files onto the Files tab, if they fit (clips.js's hand-off): a picture as a copy of its own in
    /// the Shelf's folder, under a name to read.
    fn clips_shelve(&mut self, id: u64) {
        let Some(item) = self.shelf.history.items.get(id).cloned() else {
            return;
        };
        let shelf: Vec<String> = self
            .shelf
            .shelf
            .items()
            .iter()
            .map(|item| item.uri.clone())
            .collect();
        let fresh = match &item.clip {
            Clip::Image { .. } => 1,
            Clip::Files { uris } => uris.iter().filter(|uri| !shelf.contains(uri)).count(),
            _ => return,
        };
        if shelf.len() + fresh > CAPACITY {
            self.island
                .shelf
                .clips
                .flash(id, "isle-shelf", "Files is full");
            self.shelf_redraw();
            return;
        }
        match &item.clip {
            Clip::Image { hash, .. } => {
                let source = image_path(&self.shelf.history.dir, hash);
                let dir = self.shelf.own_dir.clone();
                let time = unsafe { GetLocalTime() };
                let stamp = (
                    u32::from(time.wYear),
                    u32::from(time.wMonth),
                    u32::from(time.wDay),
                    u32::from(time.wHour),
                    u32::from(time.wMinute),
                    u32::from(time.wSecond),
                );
                let (shelved, window) = (self.shelf.history.shelved.clone(), hwnd_number(self));
                let _ = std::thread::Builder::new()
                    .name("isle-clipboard-shelve".into())
                    .spawn(move || {
                        if let Some(path) = shelve(&source, &dir, stamp)
                            && let Ok(mut shelved) = shelved.lock()
                        {
                            shelved.push(path.to_string_lossy().into_owned());
                            unsafe {
                                let _ = PostMessageW(
                                    Some(HWND(window as *mut _)),
                                    MESSAGE,
                                    WPARAM(SHELVED),
                                    LPARAM(0),
                                );
                            }
                        }
                    });
            }
            Clip::Files { uris } => {
                let now = now_ms();
                for uri in uris {
                    if let Some(path) = path_from_uri(uri) {
                        self.shelf.shelf.add(ShelfItem {
                            uri: uri.clone(),
                            name: file_name(&path).to_owned(),
                            added_at_ms: now,
                        });
                    }
                }
                self.shelf.save();
                self.shelf_sync();
            }
            _ => {}
        }
        self.island
            .shelf
            .clips
            .flash(id, "isle-shelf", "Added to Files");
        self.shelf_redraw();
    }

    /// Pictures copied into the Shelf's folder: on the shelf now.
    pub(super) fn clips_shelved(&mut self) {
        let paths = self
            .shelf
            .history
            .shelved
            .lock()
            .map(|mut paths| std::mem::take(&mut *paths))
            .unwrap_or_default();
        if paths.is_empty() {
            return;
        }
        let now = now_ms();
        for path in paths {
            self.shelf.shelf.add(ShelfItem {
                uri: uri_from_path(&path),
                name: file_name(&path).to_owned(),
                added_at_ms: now,
            });
        }
        self.shelf.save();
        self.shelf_sync();
    }
}

fn hwnd_number(app: &App) -> usize {
    app.island.hwnd.0 as usize
}

/// Copies the picture at `source` into `dir` as "Clipboard image <stamp>.png", " 2", " 3"… when the name is taken:
/// never one over another.
fn shelve(source: &Path, dir: &Path, stamp: (u32, u32, u32, u32, u32, u32)) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    for n in 1..50 {
        let target = dir.join(rules::shelved_name(stamp, n));
        let mut output = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(output) => output,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        };
        let copied = std::fs::File::open(source)
            .and_then(|mut input| std::io::copy(&mut input, &mut output));
        drop(output);
        return match copied {
            Ok(_) => Some(target),
            Err(_) => {
                let _ = std::fs::remove_file(&target);
                None
            }
        };
    }
    None
}
