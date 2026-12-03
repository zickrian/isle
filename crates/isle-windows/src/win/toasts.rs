// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Windows' own notification list, read where Windows keeps it: for an Isle without a package identity (not
//! signed), which Windows' notification listener turns away. The user turns this on themselves (the Notifications
//! page offers it; Settings has its switch); with an identity the listener is used instead (`notifications.rs`).
//!
//! The list is a database in the user's own folder (%LOCALAPPDATA%\Microsoft\Windows\Notifications), each
//! notification as the XML its app sent (`crate::toast`). It is opened read-only through Windows' own SQLite
//! (winsqlite3.dll, from System32 only), read in one go and closed again, so Isle never holds it while Windows
//! writes. Nothing is polled: the thread sleeps until Windows writes the database's log (an oplock on it breaks:
//! `Written`), waits a moment for the writing to settle, and reads once. Windows' list is never changed from here:
//! what the user puts away in Isle is
//! remembered in a small file of Isle's own until Windows lets go of it too.
//!
//! This is not a way Windows documents. Where its library or its database is missing, or its tables are not the
//! ones known here, the page says so and nothing else of Isle is touched.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, FILETIME, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE,
    WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, FindCloseChangeNotification, FindFirstChangeNotificationW,
    FindNextChangeNotification, OPEN_EXISTING,
};
use windows::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects,
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::{
    IShellItem, SHCreateItemFromParsingName, SHLoadIndirectString, SIGDN_NORMALDISPLAY,
};
use windows::core::{HSTRING, PCSTR, PCWSTR, s, w};

use super::notifications::Work;
use crate::notifications::{self, Item};
use crate::toast::{self, PutAway};

/// Windows' folder for it, in %LOCALAPPDATA%, and its database there.
const FOLDER: &str = r"Microsoft\Windows\Notifications";
const DATABASE: &str = "wpndatabase.db";
/// Its log, where Windows writes each change first (SQLite's write-ahead log).
const LOG: &str = "wpndatabase.db-wal";
/// FSCTL_REQUEST_OPLOCK, and what is asked with it: read caching only (one whose break nobody waits for, as one
/// with handle caching would make them), a new request.
const REQUEST_OPLOCK: u32 = 0x0009_0240;
const OPLOCK_READ: u32 = 0x1;
const OPLOCK_REQUEST: u32 = 0x1;
/// The newest rows read: the list keeps `notifications::KEPT`, and some of the newest may be put away.
const MOST_ROWS: usize = 150;
/// After Windows writes, this long for the writing to settle before the read (a burst of toasts is one read).
const SETTLE: Duration = Duration::from_millis(120);
/// Windows busy with the database as Isle looked: tried again this soon, a few times.
const BUSY_AGAIN: Duration = Duration::from_millis(400);
const BUSY_TRIES: u32 = 5;
/// A read waits this long for Windows to finish a write.
const BUSY_WAIT_MS: i32 = 250;
/// After Windows wrote, a look that finds the list as it was is made again this much later, a few times: Windows
/// makes a new notification seen only once its write is safely on disk, which on a slow disk comes after the
/// write that woke Isle.
const AGAIN: [Duration; 3] = [
    Duration::from_millis(250),
    Duration::from_millis(750),
    Duration::from_millis(2000),
];
/// A picture or logo larger than this is left out.
const MOST_PICTURE: u64 = 1024 * 1024;
/// SQLite's words: opened only to read; a row is ready, the rows are done, the database is busy or locked.
const OPEN_READONLY: i32 = 1;
const ROW: i32 = 100;
const DONE: i32 = 101;
const BUSY: i32 = 5;
const LOCKED: i32 = 6;

/// Whether the list is read this way now (the assistant's "read my notifications" then reads it here too).
static ON: AtomicBool = AtomicBool::new(false);

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Why the list could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// No winsqlite3.dll in System32, or not the one known here.
    Library,
    /// No folder to watch: this Windows keeps its notifications elsewhere.
    Folder,
    /// The database is there but not as known here (other tables).
    Tables,
    /// Windows held it each time Isle looked.
    Busy,
}

type Db = *mut c_void;
type Statement = *mut c_void;

/// SQLite's calls as it declares them (winsqlite3 exports them with the system's calling convention), and one as
/// Windows hands it over before it is known which it is.
type Found = unsafe extern "system" fn() -> isize;
type OpenV2 = unsafe extern "system" fn(*const u8, *mut Db, i32, *const u8) -> i32;
type OfDb = unsafe extern "system" fn(Db) -> i32;
type BusyTimeout = unsafe extern "system" fn(Db, i32) -> i32;
type Prepare = unsafe extern "system" fn(Db, *const u8, i32, *mut Statement, *mut *const u8) -> i32;
type OfStatement = unsafe extern "system" fn(Statement) -> i32;
type ColumnInt64 = unsafe extern "system" fn(Statement, i32) -> i64;
type ColumnBytes = unsafe extern "system" fn(Statement, i32) -> *const u8;
type ColumnSize = unsafe extern "system" fn(Statement, i32) -> i32;

/// The few calls of SQLite's that reading takes, found in Windows' own copy as Isle first needs them.
struct Sqlite {
    open: OpenV2,
    close: OfDb,
    busy_timeout: BusyTimeout,
    prepare: Prepare,
    step: OfStatement,
    finalize: OfStatement,
    column_int64: ColumnInt64,
    column_text: ColumnBytes,
    column_blob: ColumnBytes,
    column_bytes: ColumnSize,
}

/// Windows' SQLite, loaded once from System32 and nowhere else; none where it is missing a call.
fn sqlite() -> Option<&'static Sqlite> {
    static SQLITE: OnceLock<Option<Sqlite>> = OnceLock::new();
    SQLITE
        .get_or_init(|| unsafe {
            let library =
                LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let find = |name: PCSTR| GetProcAddress(library, name);
            use std::mem::transmute;
            Some(Sqlite {
                open: transmute::<Found, OpenV2>(find(s!("sqlite3_open_v2"))?),
                close: transmute::<Found, OfDb>(find(s!("sqlite3_close"))?),
                busy_timeout: transmute::<Found, BusyTimeout>(find(s!("sqlite3_busy_timeout"))?),
                prepare: transmute::<Found, Prepare>(find(s!("sqlite3_prepare_v2"))?),
                step: transmute::<Found, OfStatement>(find(s!("sqlite3_step"))?),
                finalize: transmute::<Found, OfStatement>(find(s!("sqlite3_finalize"))?),
                column_int64: transmute::<Found, ColumnInt64>(find(s!("sqlite3_column_int64"))?),
                column_text: transmute::<Found, ColumnBytes>(find(s!("sqlite3_column_text"))?),
                column_blob: transmute::<Found, ColumnBytes>(find(s!("sqlite3_column_blob"))?),
                column_bytes: transmute::<Found, ColumnSize>(find(s!("sqlite3_column_bytes"))?),
            })
        })
        .as_ref()
}

/// The database open to read, closed as it is dropped.
struct Open {
    sqlite: &'static Sqlite,
    db: Db,
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            (self.sqlite.close)(self.db);
        }
    }
}

impl Open {
    fn at(path: &Path) -> Result<Self, Failed> {
        let sqlite = sqlite().ok_or(Failed::Library)?;
        let mut name = path.to_string_lossy().into_owned().into_bytes();
        name.push(0);
        let mut db: Db = std::ptr::null_mut();
        let opened =
            unsafe { (sqlite.open)(name.as_ptr(), &mut db, OPEN_READONLY, std::ptr::null()) };
        // SQLite gives a handle even for one it could not open: closed all the same.
        let open = Self { sqlite, db };
        if db.is_null() {
            std::mem::forget(open);
            return Err(Failed::Tables);
        }
        if opened != 0 {
            return Err(if matches!(opened, BUSY | LOCKED) {
                Failed::Busy
            } else {
                Failed::Tables
            });
        }
        unsafe {
            (sqlite.busy_timeout)(db, BUSY_WAIT_MS);
        }
        Ok(open)
    }

    /// Every row `sql` gives, each through `row`.
    fn each(&self, sql: &str, mut row: impl FnMut(&Columns)) -> Result<(), Failed> {
        let mut text = sql.as_bytes().to_vec();
        text.push(0);
        let mut statement: Statement = std::ptr::null_mut();
        let prepared = unsafe {
            (self.sqlite.prepare)(
                self.db,
                text.as_ptr(),
                -1,
                &mut statement,
                std::ptr::null_mut(),
            )
        };
        if prepared != 0 || statement.is_null() {
            return Err(if matches!(prepared, BUSY | LOCKED) {
                Failed::Busy
            } else {
                Failed::Tables
            });
        }
        let columns = Columns {
            sqlite: self.sqlite,
            statement,
        };
        let ended = loop {
            match unsafe { (self.sqlite.step)(statement) } {
                ROW => row(&columns),
                other => break other,
            }
        };
        unsafe {
            (self.sqlite.finalize)(statement);
        }
        match ended {
            DONE => Ok(()),
            BUSY | LOCKED => Err(Failed::Busy),
            _ => Err(Failed::Tables),
        }
    }
}

/// The row a statement stands on.
struct Columns {
    sqlite: &'static Sqlite,
    statement: Statement,
}

impl Columns {
    fn number(&self, column: i32) -> i64 {
        unsafe { (self.sqlite.column_int64)(self.statement, column) }
    }

    fn text(&self, column: i32) -> String {
        unsafe {
            let text = (self.sqlite.column_text)(self.statement, column);
            let bytes = (self.sqlite.column_bytes)(self.statement, column);
            if text.is_null() || bytes <= 0 {
                return String::new();
            }
            String::from_utf8_lossy(std::slice::from_raw_parts(text, bytes as usize)).into_owned()
        }
    }

    /// A toast's XML, kept as bytes: UTF-8 as a rule, UTF-16 from some older apps.
    fn xml(&self, column: i32) -> String {
        unsafe {
            let blob = (self.sqlite.column_blob)(self.statement, column);
            let bytes = (self.sqlite.column_bytes)(self.statement, column);
            if blob.is_null() || bytes <= 0 {
                return String::new();
            }
            let bytes = std::slice::from_raw_parts(blob, bytes as usize);
            let wide = bytes.starts_with(&[0xFF, 0xFE])
                || (bytes.len() >= 2 && bytes[1] == 0 && bytes[0] != 0);
            if wide {
                let units: Vec<u16> = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&pair| u16::from_le_bytes(pair))
                    .collect();
                String::from_utf16_lossy(&units)
                    .trim_start_matches('\u{feff}')
                    .to_owned()
            } else {
                String::from_utf8_lossy(bytes)
                    .trim_start_matches('\u{feff}')
                    .to_owned()
            }
        }
    }
}

/// One toast as Windows keeps it.
struct Row {
    id: u32,
    app: String,
    arrived: i64,
    xml: String,
    data: Vec<(String, String)>,
}

/// The toasts in Windows' list now, newest first; none while the database is not there yet (a new account).
fn rows(local: &Path) -> Result<Vec<Row>, Failed> {
    let path = local.join(FOLDER).join(DATABASE);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let open = Open::at(&path)?;
    let now = now();
    let mut rows = Vec::new();
    open.each(
        &format!(
            "select n.Id, h.PrimaryId, n.ArrivalTime, n.ExpiryTime, n.Type, n.Payload \
             from Notification n join NotificationHandler h on h.RecordId = n.HandlerId \
             where n.Type = 'toast' order by n.ArrivalTime desc, n.Id desc limit {MOST_ROWS}"
        ),
        |row| {
            let id = row.number(0);
            if toast::shows(&row.text(4), row.number(3), now)
                && let Ok(id) = u32::try_from(id)
            {
                rows.push(Row {
                    id,
                    app: row.text(1),
                    arrived: row.number(2),
                    xml: row.xml(5),
                    data: Vec::new(),
                });
            }
        },
    )?;
    // What an app bound to its toast since (a download's progress): asked only for a toast that names any.
    if rows.iter().any(|row| row.xml.contains("=\"{")) {
        // A Windows without this table has no such toasts to fill in: its rows read as they are.
        let _ = open.each(
            "select NotificationId, Key, Value from NotificationData",
            |data| {
                if let Some(row) = rows
                    .iter_mut()
                    .find(|row| i64::from(row.id) == data.number(0))
                {
                    row.data.push((data.text(1), data.text(2)));
                }
            },
        );
    }
    Ok(rows)
}

/// How Windows' list stands, at the cost of counting it: for each kind of row (toasts, and the Start menu's badges
/// and tiles), how many, the newest number and the newest arrival; then the same of what apps bound to their
/// toasts since (`NotificationData`, kind "data").
type Look = Vec<(String, i64, i64, i64)>;

fn look(local: &Path) -> Result<Look, Failed> {
    let path = local.join(FOLDER).join(DATABASE);
    if !path.is_file() {
        return Ok(Look::new());
    }
    let open = Open::at(&path)?;
    let mut look = Look::new();
    open.each(
        "select Type, count(*), max(Id), max(ArrivalTime) from Notification group by Type order by Type",
        |row| look.push((row.text(0), row.number(1), row.number(2), row.number(3))),
    )?;
    // A Windows without this table has nothing bound to count.
    let _ = open.each("select count(*), max(rowid) from NotificationData", |row| {
        look.push(("data".to_owned(), row.number(0), row.number(1), 0))
    });
    Ok(look)
}

/// What of a `Look` the island shows: the toasts and what is bound to them.
fn shown(look: &Look) -> impl Iterator<Item = &(String, i64, i64, i64)> {
    look.iter()
        .filter(|(kind, ..)| kind == "toast" || kind == "data")
}

/// Now, as Windows counts it (100 ns since 1601).
fn now() -> i64 {
    let time = unsafe { GetSystemTimeAsFileTime() };
    (i64::from(time.dwHighDateTime) << 32) | i64::from(time.dwLowDateTime)
}

/// REQUEST_OPLOCK_INPUT_BUFFER.
#[repr(C)]
struct OplockAsk {
    version: u16,
    length: u16,
    level: u32,
    flags: u32,
}

/// REQUEST_OPLOCK_OUTPUT_BUFFER, which Windows fills as the oplock breaks.
#[repr(C)]
#[derive(Default)]
struct OplockAnswer {
    version: u16,
    length: u16,
    original: u32,
    new: u32,
    flags: u32,
    access: u32,
    share: u16,
}

/// Windows' word that it wrote its list. A change to a file Windows keeps open (the database's log) is not told in
/// its folder until the file is closed, which Windows never does while it runs; but a read oplock on the log, held
/// only to be told, breaks the moment another program writes to it, and its event is set (seen within a second of a
/// toast in the VM; Isle's own reads leave it be). Its break waits for no one, so Windows' write goes on at once.
/// Isle lets go of the file then and asks again just before its next read. The file is opened sharing everything
/// (Windows deletes it while Isle holds it, as it may when it closes its list: the name goes at once, the folder's
/// word comes, and Isle lets go of it), to read nothing from it.
struct Written {
    path: HSTRING,
    event: HANDLE,
    file: Option<HANDLE>,
    overlapped: Box<OVERLAPPED>,
    answer: Box<OplockAnswer>,
}

impl Written {
    fn new(path: &Path) -> Option<Self> {
        // Set by Windows as the oplock breaks; reset by hand as it is asked again.
        let event = unsafe { CreateEventW(None, true, false, None) }.ok()?;
        Some(Self {
            path: HSTRING::from(path.as_os_str()),
            event,
            file: None,
            overlapped: Box::default(),
            answer: Box::default(),
        })
    }

    /// Asks for the oplock if it is not held: whether it is now (not where the log is not there yet, or another
    /// program holds the file so that it can't be given).
    fn arm(&mut self) -> bool {
        if self.file.is_some() {
            return true;
        }
        unsafe {
            let _ = ResetEvent(self.event);
            let Ok(file) = CreateFileW(
                &self.path,
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            ) else {
                return false;
            };
            *self.overlapped = OVERLAPPED {
                hEvent: self.event,
                ..Default::default()
            };
            *self.answer = OplockAnswer {
                version: 1,
                length: size_of::<OplockAnswer>() as u16,
                ..Default::default()
            };
            let ask = OplockAsk {
                version: 1,
                length: size_of::<OplockAsk>() as u16,
                level: OPLOCK_READ,
                flags: OPLOCK_REQUEST,
            };
            let asked = DeviceIoControl(
                file,
                REQUEST_OPLOCK,
                Some((&raw const ask).cast()),
                size_of::<OplockAsk>() as u32,
                Some((&raw mut *self.answer).cast()),
                size_of::<OplockAnswer>() as u32,
                None,
                Some(&raw mut *self.overlapped),
            );
            match asked {
                Err(error) if error.code() == ERROR_IO_PENDING.to_hresult() => {
                    self.file = Some(file);
                    true
                }
                // Granted and broken at once, or not granted: no word will come through this one.
                _ => {
                    let _ = CloseHandle(file);
                    false
                }
            }
        }
    }

    /// Its event was set (the oplock broke), or the log was made or deleted: the file is let go of.
    fn broke(&mut self) {
        if let Some(file) = self.file.take() {
            unsafe {
                let mut moved = 0;
                let _ = GetOverlappedResult(file, &*self.overlapped, &mut moved, false);
                let _ = CloseHandle(file);
            }
        }
        unsafe {
            let _ = ResetEvent(self.event);
        }
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        if let Some(file) = self.file.take() {
            unsafe {
                // The request is ended before the memory it writes to goes.
                let _ = CancelIoEx(file, Some(&*self.overlapped));
                let mut moved = 0;
                let _ = GetOverlappedResult(file, &*self.overlapped, &mut moved, true);
                let _ = CloseHandle(file);
            }
        }
        unsafe {
            let _ = CloseHandle(self.event);
        }
    }
}

/// An event the island's thread sets to wake the reading thread (it sleeps on Windows' word, not on its inbox).
pub struct Wake(isize);

// A handle to an event, which any thread may set.
unsafe impl Send for Wake {}
unsafe impl Sync for Wake {}

impl Wake {
    pub fn new() -> Option<Self> {
        unsafe { CreateEventW(None, false, false, None) }
            .ok()
            .map(|event| Self(event.0 as isize))
    }

    pub fn set(&self) {
        unsafe {
            let _ = SetEvent(self.handle());
        }
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.0 as *mut _)
    }
}

impl Drop for Wake {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle());
        }
    }
}

/// What the reading thread tells: a new read (the notifications, and each picture by its name), or that reading
/// failed.
pub enum Told {
    Read(Vec<Item>, HashMap<String, Arc<Vec<u8>>>),
    Failed(Failed),
}

/// What is known of an app by its id: its name, its logo if it has one, and which link schemes Windows registered
/// to it (asked as its toasts name them).
struct App {
    name: String,
    logo: Option<Arc<Vec<u8>>>,
    schemes: RefCell<HashMap<String, bool>>,
}

impl App {
    fn new(app: &str) -> Self {
        let (name, logo) = known(app);
        Self {
            name,
            logo,
            schemes: RefCell::default(),
        }
    }

    /// Whether `scheme` is `app`'s (this one's id) own, as Windows registered it.
    fn owns(&self, app: &str, scheme: &str) -> bool {
        *self
            .schemes
            .borrow_mut()
            .entry(scheme.to_owned())
            .or_insert_with(|| registered_to(app, scheme))
    }
}

/// A picture's bytes, shared with the island.
type Picture = Option<Arc<Vec<u8>>>;

/// What the reading thread keeps from read to read, so a write of Windows' costs only what it changed: each app,
/// and each notification's own picture (a sender's face) by its number and arrival, read from disk once.
#[derive(Default)]
struct Known {
    apps: HashMap<String, App>,
    pictures: HashMap<u32, (i64, Picture)>,
}

/// The reading thread: reads Windows' list now, then each time Windows wrote in its folder, and puts away what the
/// island asks (`inbox`, with `wake` set). Ends when the island lets go of the inbox. `local` is %LOCALAPPDATA%;
/// the notifications put away are kept in `kept`.
pub fn follow(
    inbox: Receiver<Work>,
    wake: Arc<Wake>,
    local: PathBuf,
    kept: PathBuf,
    tell: impl Fn(Told),
) {
    unsafe {
        if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
            return;
        }
    }
    ON.store(true, Ordering::Relaxed);
    let folder = local.join(FOLDER);
    // A file made or gone in Windows' folder (its log, as Windows starts or stops): told there. Writes to the log
    // are told by the oplock (`Written`).
    let change = unsafe {
        FindFirstChangeNotificationW(
            &HSTRING::from(folder.as_os_str()),
            false,
            FILE_NOTIFY_CHANGE_FILE_NAME,
        )
    }
    .ok()
    .filter(|handle| *handle != INVALID_HANDLE_VALUE && !handle.is_invalid());
    let written = change.and_then(|_| Written::new(&folder.join(LOG)));
    let (Some(change), Some(mut written)) = (change, written) else {
        if let Some(change) = change {
            unsafe {
                let _ = FindCloseChangeNotification(change);
            }
        }
        ON.store(false, Ordering::Relaxed);
        tell(Told::Failed(Failed::Folder));
        // Still here to end with the inbox, nothing more.
        while inbox.recv().is_ok() {}
        return;
    };
    let mut put_away = std::fs::read_to_string(&kept)
        .map(|text| PutAway::parse(&text))
        .unwrap_or_default();
    let mut known = Known::default();
    // What the island last heard, and those Windows' list held then (number and time).
    let mut last: Option<Vec<Item>> = None;
    let mut failed: Option<Failed> = None;
    let mut present: Vec<(u32, i64)> = Vec::new();
    let mut due = Some(Instant::now());
    let mut tries = 0;
    // Since Windows last wrote, the looks made again that found nothing new yet (AGAIN).
    let mut settling: Option<usize> = None;
    // How the list stood at the last look; and whether a whole read is owed whatever it shows (the first, one the
    // island asked for, one put away).
    let mut seen: Option<Look> = None;
    let mut owed = true;
    loop {
        if due.is_some_and(|at| at <= Instant::now()) {
            due = None;
            // Asked before the read, so a write while it reads is told too.
            written.arm();
            // Counted first: a write to the Start menu's badges and tiles costs no more; one not to be seen yet is
            // looked at again a little later.
            let now = look(&local).ok();
            let whole = match (&now, &seen) {
                (Some(now), Some(was)) if !owed => {
                    if now == was {
                        settling = settling.and_then(|made| {
                            let after = AGAIN.get(made)?;
                            due = Some(Instant::now() + *after);
                            Some(made + 1)
                        });
                        false
                    } else {
                        settling = None;
                        !shown(now).eq(shown(was))
                    }
                }
                _ => true,
            };
            if now.is_some() {
                seen = now;
            }
            owed = false;
            if !whole {
                continue;
            }
            settling = None;
            match read(&local, &mut known, &put_away) {
                Ok((items, pictures, held)) => {
                    tries = 0;
                    present = held;
                    if put_away.keep_only(&present) {
                        save(&kept, &put_away);
                    }
                    if failed.take().is_some() || last.as_ref() != Some(&items) {
                        last = Some(items.clone());
                        tell(Told::Read(items, pictures));
                    }
                }
                // Windows in the middle of a write: once more in a moment; still busy after a few, said so.
                Err(Failed::Busy) if tries < BUSY_TRIES => {
                    tries += 1;
                    owed = true;
                    due = Some(Instant::now() + BUSY_AGAIN);
                }
                Err(why) => {
                    tries = 0;
                    if failed != Some(why) {
                        failed = Some(why);
                        last = None;
                        tell(Told::Failed(why));
                    }
                }
            }
        }
        let wait = match due {
            Some(at) => at
                .saturating_duration_since(Instant::now())
                .as_millis()
                .clamp(1, 60_000) as u32,
            None => INFINITE,
        };
        let woke =
            unsafe { WaitForMultipleObjects(&[wake.handle(), change, written.event], false, wait) };
        if woke.0 == WAIT_OBJECT_0.0 {
            loop {
                match inbox.try_recv() {
                    Ok(Work::Read | Work::Changed) => {
                        owed = true;
                        due = due.or(Some(Instant::now()));
                    }
                    Ok(Work::Remove(id)) => {
                        if let Some(&(id, at)) = present.iter().find(|(held, _)| *held == id)
                            && put_away.add(id, at)
                        {
                            save(&kept, &put_away);
                        }
                        owed = true;
                        due = Some(Instant::now());
                    }
                    Ok(Work::Clear) => {
                        for &(id, at) in &present {
                            put_away.add(id, at);
                        }
                        save(&kept, &put_away);
                        owed = true;
                        due = Some(Instant::now());
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        unsafe {
                            let _ = FindCloseChangeNotification(change);
                        }
                        ON.store(false, Ordering::Relaxed);
                        return;
                    }
                }
            }
        } else if woke.0 == WAIT_OBJECT_0.0 + 1 || woke.0 == WAIT_OBJECT_0.0 + 2 {
            if woke.0 == WAIT_OBJECT_0.0 + 1 {
                unsafe {
                    let _ = FindNextChangeNotification(change);
                }
            }
            // The log written, or made or gone: the file let go of, and asked for again before the read.
            written.broke();
            settling = Some(0);
            // Windows wrote: read once the writing has settled (sooner where a read was due anyway).
            let settled = Instant::now() + SETTLE;
            due = Some(due.map_or(settled, |at| at.min(settled)));
        } else if due.is_none() {
            // Neither (the wait failed): never spinning on it.
            std::thread::sleep(Duration::from_secs(5));
        }
    }
}

fn save(kept: &Path, put_away: &PutAway) {
    let temporary = kept.with_extension("new");
    if std::fs::write(&temporary, put_away.text()).is_ok() {
        let _ = std::fs::rename(&temporary, kept);
    }
}

/// Windows' list as the island shows it: its toasts but those put away, each picture by its name, and every toast
/// the list holds (number and time). Only a notification's picture not read before is read from disk.
#[allow(clippy::type_complexity)]
fn read(
    local: &Path,
    known: &mut Known,
    put_away: &PutAway,
) -> Result<(Vec<Item>, HashMap<String, Arc<Vec<u8>>>, Vec<(u32, i64)>), Failed> {
    let rows = rows(local)?;
    let present: Vec<(u32, i64)> = rows.iter().map(|row| (row.id, row.arrived)).collect();
    let Known {
        apps,
        pictures: kept_pictures,
    } = known;
    let mut items = Vec::new();
    let mut pictures = HashMap::new();
    let mut from_disk = 0;
    for row in rows {
        if put_away.has(row.id, row.arrived) || items.len() >= notifications::KEPT || own(&row.app)
        {
            continue;
        }
        let app = apps
            .entry(row.app.clone())
            .or_insert_with(|| App::new(&row.app));
        let said = toast::parse(&row.xml, &row.data, &|scheme| app.owns(&row.app, scheme));
        let (title, body) = notifications::texts(&said.texts, &app.name);
        if title.is_empty() && body.is_empty() {
            continue;
        }
        // The toast's own picture first (a sender's face), kept under the notification's number; else its app's.
        let own_picture = match kept_pictures.get(&row.id) {
            Some((at, picture)) if *at == row.arrived => picture.clone(),
            _ => {
                let picture = toast::picture_file(&said.picture, &row.app, local).and_then(|p| {
                    from_disk += 1;
                    file(&p)
                });
                kept_pictures.insert(row.id, (row.arrived, picture.clone()));
                picture
            }
        };
        let logo_name = match (own_picture, &app.logo) {
            (Some(picture), _) => {
                let name = format!("#{}", row.id);
                pictures.insert(name.clone(), picture);
                name
            }
            (None, Some(logo)) => {
                pictures.entry(row.app.clone()).or_insert(logo.clone());
                row.app.clone()
            }
            (None, None) => String::new(),
        };
        let (weekday, day, month) = local_day(row.arrived);
        items.push(Item {
            id: row.id,
            app_name: app.name.clone(),
            app: row.app,
            title,
            body,
            at_ms: notifications::unix_ms(row.arrived),
            weekday,
            day,
            month,
            logo: logo_name,
            link: said.link,
            buttons: said.buttons,
            urgent: said.urgent,
        });
    }
    // Apps and pictures with nothing in the list any more are looked up again should they come back.
    apps.retain(|app, _| items.iter().any(|item| &item.app == app));
    kept_pictures.retain(|id, (at, _)| present.contains(&(*id, *at)));
    super::island::frames::event(&format!(
        "notifications read: {} rows, {from_disk} pictures from disk",
        present.len()
    ));
    Ok((items, pictures, present))
}

/// Isle's own, should it ever send any: never listed back to itself.
fn own(app: &str) -> bool {
    app.to_ascii_lowercase().contains("zickrian.isle")
}

/// A picture file's bytes, if it is there and not too large.
fn file(path: &Path) -> Option<Arc<Vec<u8>>> {
    let size = std::fs::metadata(path).ok()?.len();
    if size == 0 || size > MOST_PICTURE {
        return None;
    }
    std::fs::read(path).ok().map(Arc::new)
}

/// An app by its id: its name as the Start menu has it, else as it registered itself for notifications, else from
/// its id; its logo the same way.
fn known(app: &str) -> (String, Option<Arc<Vec<u8>>>) {
    if app.is_empty() {
        return (String::new(), None);
    }
    let registered = |value: PCWSTR| {
        let key = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{app}"));
        [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
            .into_iter()
            .find_map(|root| super::paths::registry_text(root, PCWSTR(key.as_ptr()), value))
            .filter(|text| !text.trim().is_empty())
    };
    let name = start_menu_name(app)
        .or_else(|| registered(w!("DisplayName")).map(|name| indirect(&name)))
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| toast::name_from_id(app));
    let logo = super::notifications::start_menu_logo(app).or_else(|| {
        let icon = registered(w!("IconUri"))?;
        toast::picture_file(&indirect(&icon), app, Path::new("")).and_then(|path| file(&path))
    });
    (name, logo)
}

/// `app`'s name as the Start menu shows it.
fn start_menu_name(app: &str) -> Option<String> {
    unsafe {
        let item: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{app}")), None)
                .ok()?;
        let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let text = name.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(name.0.cast()));
        text
    }
}

/// A name the registry holds as "@file,-number" (words in a program's own language) as those words; any other as
/// it is.
fn indirect(text: &str) -> String {
    if !text.starts_with('@') {
        return text.to_owned();
    }
    let mut out = [0u16; 512];
    let loaded = unsafe { SHLoadIndirectString(&HSTRING::from(text), &mut out, None) };
    if loaded.is_err() {
        return String::new();
    }
    let end = out.iter().position(|&unit| unit == 0).unwrap_or(out.len());
    String::from_utf16_lossy(&out[..end])
}

/// Whether Windows registered the link scheme `scheme` to `app` (by its id): the app it names as the scheme's
/// (packaged apps, and programs that gave their own id), else, for a program known by its path, the program that
/// opens it.
fn registered_to(app: &str, scheme: &str) -> bool {
    use windows::Win32::UI::Shell::{
        ASSOCF_IS_PROTOCOL, ASSOCF_NOTRUNCATE, ASSOCSTR, ASSOCSTR_APPID, ASSOCSTR_EXECUTABLE,
        AssocQueryStringW,
    };
    let ask = |what: ASSOCSTR| {
        let mut out = [0u16; 1024];
        let mut length = out.len() as u32;
        let asked = unsafe {
            AssocQueryStringW(
                ASSOCF_IS_PROTOCOL | ASSOCF_NOTRUNCATE,
                what,
                &HSTRING::from(scheme),
                PCWSTR::null(),
                Some(windows::core::PWSTR(out.as_mut_ptr())),
                &mut length,
            )
        };
        let end = out.iter().position(|&unit| unit == 0).unwrap_or(0);
        (asked.is_ok() && end > 0).then(|| String::from_utf16_lossy(&out[..end]))
    };
    if ask(ASSOCSTR_APPID).is_some_and(|id| id.eq_ignore_ascii_case(app)) {
        return true;
    }
    program_path(app).is_some_and(|program| {
        ask(ASSOCSTR_EXECUTABLE)
            .is_some_and(|opens| opens.eq_ignore_ascii_case(&program.to_string_lossy()))
    })
}

/// The program a desktop app's id names by its path (`{known folder}\…\x.exe`, or a whole path), if it does.
fn program_path(app: &str) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    if !app.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    let Some(rest) = app.strip_prefix('{') else {
        return Some(PathBuf::from(app)).filter(|path| path.is_absolute());
    };
    let (folder, inside) = rest.split_once('}')?;
    let folder = windows::core::GUID::try_from(folder).ok()?;
    let root = unsafe {
        let found = SHGetKnownFolderPath(&folder, KF_FLAG_DEFAULT, None).ok()?;
        let text = found.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(found.0.cast()));
        text?
    };
    Some(Path::new(&root).join(inside.trim_start_matches('\\')))
}

/// The day a Windows time was where Isle is: its weekday (0 Sunday), day and month.
fn local_day(time: i64) -> (u32, u32, u32) {
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let time = FILETIME {
        dwLowDateTime: time as u32,
        dwHighDateTime: (time >> 32) as u32,
    };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&time, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
        {
            local = utc;
        }
    }
    (
        u32::from(local.wDayOfWeek),
        u32::from(local.wDay),
        u32::from(local.wMonth),
    )
}

/// The newest toasts for the assistant (`selection.rs`), each as its time in Windows' count, its app's name, its
/// title and what it says; none where the list cannot be read. The same toasts the page lists (none put away).
pub fn newest(
    local: &Path,
    kept: &Path,
    most: usize,
) -> Option<Vec<(i64, String, String, String)>> {
    let put_away = std::fs::read_to_string(kept)
        .map(|text| PutAway::parse(&text))
        .unwrap_or_default();
    let rows = rows(local).ok()?;
    let mut names: HashMap<String, String> = HashMap::new();
    Some(
        rows.into_iter()
            .filter(|row| !put_away.has(row.id, row.arrived) && !own(&row.app))
            .filter_map(|row| {
                let said = toast::parse(&row.xml, &row.data, &|_| false);
                let name = names
                    .entry(row.app.clone())
                    .or_insert_with(|| {
                        start_menu_name(&row.app).unwrap_or_else(|| toast::name_from_id(&row.app))
                    })
                    .clone();
                let (title, body) = notifications::texts(&said.texts, &name);
                (!(title.is_empty() && body.is_empty())).then_some((row.arrived, name, title, body))
            })
            .take(most)
            .collect(),
    )
}
