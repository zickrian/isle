// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The phone sharing server: isled's (crates/isle-daemon/src/share/server.rs), its routes, answers and limits as
//! they are, on threads and blocking sockets: one thread takes connections, one per connection answers it (at most
//! MAX_CONNECTIONS, as the session counts them), one keeps the session's time. A connection that says nothing gives
//! its place back soon; one a moment past the session's end is cut.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use isle_core::shelf::{CAPACITY, ShelfItem};
use serde_json::json;

use super::files;
use super::http::{self, Body, Pace, Response, Unread};
use super::session::{
    self, Busy, Config, Ended, Phone, Refusal, Reservation, Session, Status, Turned,
};
use crate::shelf::path_from_uri;

const PAGE: &str = isle_core::SHARE_PAGE_HTML;
const COOKIE: &str = "isle";
/// A connection must say something within this, and its request's head within this.
const FIRST_BYTE_WITHIN: Duration = Duration::from_secs(3);
const HEAD_WITHIN: Duration = Duration::from_secs(10);
/// Requests still running when the session ends get this long to finish.
const GRACE: Duration = Duration::from_millis(500);
/// A refused body still coming is read and dropped for this long, up to this much, so the phone sees the answer.
const DRAIN_FOR: Duration = Duration::from_secs(2);
const DRAIN_BYTES: u64 = 16 * 1024 * 1024;
/// While a file comes in, the disk's free space is looked at again after each this many bytes.
const FREE_CHECK_EVERY: u64 = 32 * 1024 * 1024;
/// A page waiting for a change looks every this long whether it went away meanwhile.
const CLOSED_EVERY: Duration = Duration::from_secs(1);

/// What the server needs of the rest of Isle: the shelf, and the island to tell. Called on the server's threads.
pub trait Host: Clone + Send + Sync + 'static {
    /// The shelf's items, newest first.
    fn items(&self) -> Vec<ShelfItem>;
    /// Puts a received file on the shelf; false when it is full.
    fn shelve(&self, path: PathBuf) -> bool;
    /// The session changed in a way the island shows (a phone asks, gets through).
    fn changed(&self);
    /// A file arrived from a phone, under this name.
    fn received(&self, name: String);
}

/// The connections open, to cut once the session ends.
#[derive(Default)]
struct Streams {
    next: AtomicU64,
    open: Mutex<HashMap<u64, TcpStream>>,
}

impl Streams {
    fn add(&self, stream: &TcpStream) -> Option<u64> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let clone = stream.try_clone().ok()?;
        self.open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, clone);
        Some(id)
    }

    fn remove(&self, id: u64) {
        self.open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
    }

    fn cut_all(&self) {
        for stream in self
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
        {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

/// Starts listening on the session's network; the session runs until it ends (see `Session::end`).
pub fn start<H: Host>(config: Config, host: H) -> io::Result<Arc<Session>> {
    let listener = bind(&config)?;
    let session = Arc::new(Session::new(config, listener.local_addr()?));
    let streams = Arc::new(Streams::default());
    let wake = Arc::new(Wake::new(&listener, session.addr)?);
    {
        let (session, host, streams, wake) =
            (session.clone(), host.clone(), streams.clone(), wake.clone());
        std::thread::Builder::new()
            .name("isle-share".into())
            .spawn(move || serve(&session, &listener, &host, &streams, &wake))?;
    }
    let started = {
        let (session, wake) = (session.clone(), wake.clone());
        std::thread::Builder::new()
            .name("isle-share-time".into())
            .spawn(move || keep_time(&session, &host, &streams, &wake))
    };
    if let Err(err) = started {
        // Nothing would end it: it ends now, and the thread taking connections with it.
        session.end(Ended::Stopped);
        wake.stop();
        return Err(err);
    }
    Ok(session)
}

/// What wakes the thread taking connections as the session ends. On Windows, an event it waits on beside the
/// listener's own: a connection to itself (as on Linux) can't be made once the network it listened on is gone (Wi-Fi
/// off), and the port would be held open until Isle quits.
#[cfg(windows)]
struct Wake {
    accept: windows::Win32::Networking::WinSock::WSAEVENT,
    stop: windows::Win32::Networking::WinSock::WSAEVENT,
}

// Two event handles, which any thread may wait on or set.
#[cfg(windows)]
unsafe impl Send for Wake {}
#[cfg(windows)]
unsafe impl Sync for Wake {}

#[cfg(windows)]
impl Wake {
    /// `listener`'s connections set an event (and it stops blocking: `serve` waits on the events instead).
    fn new(listener: &TcpListener, _addr: std::net::SocketAddr) -> io::Result<Self> {
        use std::os::windows::io::AsRawSocket;
        use windows::Win32::Networking::WinSock::{
            FD_ACCEPT, SOCKET, WSACloseEvent, WSACreateEvent, WSAEventSelect,
        };
        unsafe {
            let accept = WSACreateEvent().map_err(io::Error::other)?;
            let stop = match WSACreateEvent() {
                Ok(stop) => stop,
                Err(err) => {
                    let _ = WSACloseEvent(accept);
                    return Err(io::Error::other(err));
                }
            };
            let wake = Self { accept, stop };
            let socket = SOCKET(listener.as_raw_socket() as usize);
            if WSAEventSelect(socket, Some(accept), FD_ACCEPT as i32) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(wake)
        }
    }

    /// Waits for a connection to take; false once the session has ended.
    fn wait(&self) -> bool {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Networking::WinSock::{
            WSA_INFINITE, WSAResetEvent, WSAWaitForMultipleEvents,
        };
        let events = [
            HANDLE(self.accept.0 as *mut _),
            HANDLE(self.stop.0 as *mut _),
        ];
        let woke = unsafe { WSAWaitForMultipleEvents(&events, false, WSA_INFINITE, false) };
        if woke.0 != 0 {
            return false;
        }
        // Each connection waiting is taken before the next wait; one coming after sets the event again.
        unsafe {
            let _ = WSAResetEvent(self.accept);
        }
        true
    }

    /// A connection taken: blocking, and without the listener's event, as the request's thread reads it.
    fn adopt(stream: &TcpStream) -> io::Result<()> {
        use std::os::windows::io::AsRawSocket;
        use windows::Win32::Networking::WinSock::{SOCKET, WSAEventSelect};
        let socket = SOCKET(stream.as_raw_socket() as usize);
        if unsafe { WSAEventSelect(socket, None, 0) } != 0 {
            return Err(io::Error::last_os_error());
        }
        stream.set_nonblocking(false)
    }

    /// The session ended: `serve` stops waiting.
    fn stop(&self) {
        unsafe {
            let _ = windows::Win32::Networking::WinSock::WSASetEvent(self.stop);
        }
    }
}

#[cfg(windows)]
impl Drop for Wake {
    fn drop(&mut self) {
        use windows::Win32::Networking::WinSock::WSACloseEvent;
        unsafe {
            let _ = WSACloseEvent(self.accept);
            let _ = WSACloseEvent(self.stop);
        }
    }
}

/// What wakes the thread taking connections as the session ends: on Linux (the tests), a connection of its own.
#[cfg(not(windows))]
struct Wake(std::net::SocketAddr);

#[cfg(not(windows))]
impl Wake {
    fn new(_listener: &TcpListener, addr: std::net::SocketAddr) -> io::Result<Self> {
        Ok(Self(addr))
    }

    /// The listener blocks: never asked.
    fn wait(&self) -> bool {
        true
    }

    fn adopt(_stream: &TcpStream) -> io::Result<()> {
        Ok(())
    }

    fn stop(&self) {
        let _ = TcpStream::connect_timeout(&self.0, Duration::from_secs(1));
    }
}

/// A port in `config.ports`, from a random one on (the system's pick for `(0, 0)`, in tests). All of them taken is
/// an error: a port outside the range would be one the firewall's rule doesn't cover.
fn bind(config: &Config) -> io::Result<TcpListener> {
    let (first, last) = config.ports;
    let ip = config.lan.ip;
    if first == 0 {
        return TcpListener::bind((ip, 0));
    }
    let count = u32::from(last.saturating_sub(first)) + 1;
    let start = u32::from_ne_bytes(session::random::<4>()) % count;
    for n in 0..count {
        let port = first + ((start + n) % count) as u16;
        if let Ok(listener) = TcpListener::bind((ip, port)) {
            return Ok(listener);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AddrInUse,
        format!("ports {first}\u{2013}{last} are all in use"),
    ))
}

/// Takes connections from the session's network until the session ends (`keep_time` wakes it then).
fn serve<H: Host>(
    session: &Arc<Session>,
    listener: &TcpListener,
    host: &H,
    streams: &Arc<Streams>,
    wake: &Wake,
) {
    while session.ended().is_none() {
        let (stream, peer) = match listener.accept() {
            Ok(accepted) => accepted,
            // None waiting (Windows): until one comes, or the end.
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                if !wake.wait() {
                    break;
                }
                continue;
            }
            Err(_) => {
                // Out of handles, say: a moment, rather than spinning.
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        if session.ended().is_some() {
            break;
        }
        if Wake::adopt(&stream).is_err() {
            continue;
        }
        let ip = peer.ip().to_canonical();
        // Not on this network, this computer, shut out, or too many: closed without a word.
        let Some(open) = session.connect(ip) else {
            continue;
        };
        let (session, host, streams) = (session.clone(), host.clone(), streams.clone());
        let _ = std::thread::Builder::new()
            .name("isle-share-request".into())
            .spawn(move || {
                let id = streams.add(&stream);
                let mut stream = stream;
                handle(&session, &host, &mut stream, ip);
                if let Some(id) = id {
                    streams.remove(id);
                }
                drop(open);
            });
    }
}

/// How fast this session's transfers must go.
fn pace(session: &Session) -> Pace {
    let limits = &session.config.limits;
    Pace {
        min_rate: limits.min_rate,
        grace: limits.grace,
        started: Instant::now(),
        cut: None,
    }
}

/// Reads from a stream until `until`, each read given only what time is left.
struct Within<'a> {
    stream: &'a TcpStream,
    until: Instant,
}

impl Read for Within<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        let mut stream = self.stream;
        stream.read(buf)
    }
}

fn handle<H: Host>(session: &Arc<Session>, host: &H, stream: &mut TcpStream, ip: IpAddr) {
    // A connection that says nothing gives its place back soon.
    if stream.set_read_timeout(Some(FIRST_BYTE_WITHIN)).is_err() {
        return;
    }
    match stream.peek(&mut [0u8; 1]) {
        Ok(read) if read > 0 => {}
        _ => return,
    }
    let stall = session.config.limits.stall;
    let _ = stream.set_write_timeout(Some(stall));
    let mut buf = Vec::new();
    let read = {
        let mut within = Within {
            stream,
            until: Instant::now() + HEAD_WITHIN,
        };
        http::read_head(&mut within, &mut buf)
    };
    let (head, length) = match read {
        Ok(read) => read,
        Err(Unread::Bad) => {
            let bad = Response::bytes(400, "text/plain; charset=utf-8", b"Bad request".to_vec());
            let _ = http::send(stream, bad, pace(session));
            return;
        }
        Err(Unread::Closed) => return,
    };
    let _ = stream.set_read_timeout(Some(stall));
    let answer = if session.allow_request(ip) {
        route(session, host, &head, &buf[length..], stream, ip)
    } else {
        Answer::new(Response::json(429, &json!({"error": "slow-down"})))
    };
    // A file for a phone stops being sent once the phone is taken off.
    let mut sending = pace(session);
    sending.cut = answer.cut.clone();
    // What it holds busy (a download) stays held while it is sent.
    let Answer {
        response,
        busy: _busy,
        held: _held,
        unread_body,
        ..
    } = answer;
    // A body not read (a refused upload, or one sent where none is wanted) is drained after.
    let sent_more = head
        .content_length
        .is_some_and(|body| body > (buf.len() - length) as u64);
    let unread = sent_more && (unread_body || head.method != "PUT");
    if http::send(stream, response, sending).is_err() {
        return;
    }
    if unread {
        drain(stream);
    }
}

/// Reads and drops what the phone still sends of a body that was refused, then closes: closed with unread data,
/// the connection would be reset and the phone never see the answer.
fn drain(stream: &mut TcpStream) {
    let _ = stream.shutdown(Shutdown::Write);
    let until = Instant::now() + DRAIN_FOR;
    let mut chunk = vec![0u8; 64 * 1024];
    let mut dropped = 0u64;
    let mut within = Within { stream, until };
    while dropped < DRAIN_BYTES {
        match within.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => dropped += read as u64,
        }
    }
}

/// The answer to one request, what it holds busy while it is sent, and whether a body went unread.
struct Answer {
    response: Response,
    busy: Option<Busy>,
    unread_body: bool,
    /// The phone's cut flag, for a file sent to it, and its presence while that goes.
    cut: Option<Arc<std::sync::atomic::AtomicBool>>,
    held: Option<session::Held>,
}

impl Answer {
    fn new(response: Response) -> Self {
        Self {
            response,
            busy: None,
            unread_body: false,
            cut: None,
            held: None,
        }
    }

    /// A refusal sent before the body was read.
    fn refused(status: u16, error: &str) -> Self {
        Self {
            unread_body: true,
            ..Self::new(Response::json(status, &json!({ "error": error })))
        }
    }
}

fn route<H: Host>(
    session: &Arc<Session>,
    host: &H,
    head: &http::Head,
    body_start: &[u8],
    stream: &mut TcpStream,
    ip: IpAddr,
) -> Answer {
    // Only this address and port: a page elsewhere can't reach it by another name (DNS rebinding).
    if !head.host.eq_ignore_ascii_case(&session.addr.to_string()) {
        return Answer::new(Response::not_found());
    }
    let path = head.path.strip_prefix('/').unwrap_or_default();
    let (token, rest) = path.split_once('/').unwrap_or((path, ""));
    if !session.token_matches(token) {
        // A guess counts; a browser's own asks (`/favicon.ico`) don't.
        if token.len() == session.token.len() {
            session.missed(ip);
        }
        return Answer::new(Response::not_found());
    }
    if session.reached() {
        host.changed();
    }
    let cookie = http::cookie(&head.cookie, COOKIE);
    // Any request but a goodbye is a sign of life: a phone that was away is listed as here again.
    if rest != "api/bye" && cookie.is_some_and(|secret| session.saw(secret, ip)) {
        host.changed();
    }
    let phone = session
        .phone(cookie, ip)
        .filter(|phone| phone.status == Status::Allowed);
    match (head.method.as_str(), rest) {
        ("GET", "") => Answer::new(page()),
        ("POST", "api/hello") => Answer::new(hello(session, host, head, cookie, ip)),
        ("GET", "api/state") => Answer::new(state(session, host, head, cookie, ip, stream)),
        ("POST", "api/bye") => {
            if let Some(secret) = cookie {
                session.bye(secret, ip);
            }
            Answer::new(Response::json(200, &json!({})))
        }
        ("POST", "api/picking") => {
            if let Some(secret) = cookie {
                session.choosing(secret, ip);
            }
            Answer::new(Response::json(200, &json!({})))
        }
        (_, _) if phone.is_none() => Answer::refused(403, "not-allowed"),
        ("PUT", "api/upload") => match phone {
            // A phone sending a file is there all along, however long it takes.
            Some(phone) => {
                let _held = session.hold(&phone.secret, ip);
                upload(session, host, head, body_start, stream, phone)
            }
            None => Answer::refused(403, "not-allowed"),
        },
        ("GET", rest) if rest.starts_with("f/") => Answer {
            cut: phone.map(|phone| phone.cut),
            held: cookie.and_then(|secret| session.hold(secret, ip)),
            ..download(session, host, head, &rest[2..])
        },
        ("GET", rest) if rest.starts_with("t/") => preview(session, host, &rest[2..]),
        _ => Answer::new(Response::not_found()),
    }
}

/// The phone page, its script and style allowed by a fresh nonce and nothing else.
fn page() -> Response {
    let nonce = session::hex(&session::random::<16>());
    let csp = format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; img-src 'self'; \
         connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    );
    Response::bytes(
        200,
        "text/html; charset=utf-8",
        PAGE.replace("{{NONCE}}", &nonce).into_bytes(),
    )
    .with("Content-Security-Policy", csp)
}

/// What a page is told of where its phone stands.
fn status_word(phone: &Phone) -> &'static str {
    match phone.status {
        Status::Asking => "asking",
        Status::Allowed => "allowed",
        Status::Denied => "denied",
        Status::Expired => "expired",
        Status::Removed => "removed",
    }
}

/// A browser asks to connect, or says it is still there: it gets its cookie, where it stands and, while it asks,
/// the code the island asks with.
fn hello<H: Host>(
    session: &Session,
    host: &H,
    head: &http::Head,
    cookie: Option<&str>,
    ip: IpAddr,
) -> Response {
    let (phone, new) = match session.hello(cookie, ip, device_name(&head.user_agent)) {
        Ok(hello) => hello,
        Err(Turned::Refused) => return Response::json(403, &json!({ "status": "denied" })),
        Err(Turned::Full) => return Response::json(403, &json!({ "status": "busy" })),
        // Asked a moment ago from here (another browser on the phone, cookies cleared): wait a little.
        Err(Turned::Soon(wait)) => {
            return Response::json(
                403,
                &json!({ "status": "later", "wait": wait.as_secs().max(1) }),
            );
        }
    };
    if new {
        host.changed();
    }
    let status = status_word(&phone);
    let code = (phone.status == Status::Asking).then_some(phone.code.as_str());
    Response::json(200, &json!({ "status": status, "code": code })).with(
        "Set-Cookie",
        format!(
            "{COOKIE}={}; Path=/{}; HttpOnly; SameSite=Strict; Max-Age=86400",
            phone.secret, session.token
        ),
    )
}

/// Whether the peer has closed its side (or the connection failed); what it sends meanwhile is left.
fn closed(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let gone = match stream.peek(&mut [0u8; 1]) {
        Ok(0) => true,
        Ok(_) => false,
        Err(err) => err.kind() != io::ErrorKind::WouldBlock,
    };
    let _ = stream.set_nonblocking(false);
    gone
}

/// Where the page stands, and the shelf once allowed; with `v`, waits until that version changes or the page goes
/// away.
fn state<H: Host>(
    session: &Arc<Session>,
    host: &H,
    head: &http::Head,
    cookie: Option<&str>,
    ip: IpAddr,
    stream: &mut TcpStream,
) -> Response {
    let since = http::query_param(&head.query, "v").and_then(|v| v.parse::<u64>().ok());
    // While it waits here, the phone is there.
    let _held = cookie.and_then(|secret| session.hold(secret, ip));
    let version = session.version();
    if since == Some(version.get()) && session.ended().is_none() {
        let until = Instant::now() + session.config.limits.poll_for;
        let mut seen = version.get();
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let now = version.wait(seen, left.min(CLOSED_EVERY));
            // A page closed or reloaded gives its connection back at once, not after the wait.
            if now != seen || session.ended().is_some() || closed(stream) {
                break;
            }
            seen = now;
        }
    }
    let v = version.get();
    let phone = session.phone(cookie, ip);
    let status = match (session.ended(), &phone) {
        (Some(_), _) => "stopped",
        (None, Some(phone)) => status_word(phone),
        (None, None) => "unknown",
    };
    if status != "allowed" {
        let code = phone
            .filter(|phone| phone.status == Status::Asking)
            .map(|phone| phone.code);
        return Response::json(200, &json!({ "v": v, "status": status, "code": code }));
    }
    let items = host.items();
    let mut listed = Vec::new();
    for item in &items {
        let Some(path) = path_from_uri(&item.uri) else {
            continue;
        };
        // Files only: a folder isn't sent.
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let kind = files::kind(&item.name);
        let thumb =
            kind == "image" && session::preview(&session.config.previews, &item.uri).is_file();
        listed.push(json!({
            "id": session::item_id(&session.token, &item.uri),
            "name": item.name,
            "size": meta.len(),
            "kind": kind,
            "thumb": thumb,
            "view": files::shows_inline(&item.name),
        }));
    }
    let room = CAPACITY.saturating_sub(items.len() + session.uploading());
    Response::json(
        200,
        &json!({
            "v": v,
            "status": status,
            "items": listed,
            "room": room,
            "capacity": CAPACITY,
            "max_file": session.config.limits.max_file,
            "left": session.room_left(),
        }),
    )
}

/// A file on the shelf, by its id; never by a path the phone names.
fn download<H: Host>(session: &Arc<Session>, host: &H, head: &http::Head, id: &str) -> Answer {
    let items = host.items();
    let Some(item) = session::find(&session.token, &items, id) else {
        return Answer::new(Response::not_found());
    };
    let Some((file, length)) = open_file(path_from_uri(&item.uri).map(PathBuf::from)) else {
        return Answer::new(Response::not_found());
    };
    let view = http::query_param(&head.query, "view").as_deref() == Some("1");
    let inline = view && files::shows_inline(&item.name);
    let response = Response {
        status: 200,
        headers: vec![
            ("Content-Type", files::content_type(&item.name).to_owned()),
            (
                "Content-Disposition",
                files::disposition(&item.name, inline),
            ),
            ("Content-Security-Policy", SANDBOX.to_owned()),
        ],
        body: Body::File(file, length),
    };
    Answer {
        busy: Some(session.busy()),
        ..Answer::new(response)
    }
}

/// What a file sent to the phone may do once opened there: nothing.
const SANDBOX: &str = "sandbox; default-src 'none'; img-src 'self'; style-src 'unsafe-inline'";

/// A picture's square preview, if one was made.
fn preview<H: Host>(session: &Session, host: &H, id: &str) -> Answer {
    let items = host.items();
    let Some(item) = session::find(&session.token, &items, id) else {
        return Answer::new(Response::not_found());
    };
    if files::kind(&item.name) != "image" {
        return Answer::new(Response::not_found());
    }
    let path = session::preview(&session.config.previews, &item.uri);
    let Some((file, length)) = open_file(Some(path)) else {
        return Answer::new(Response::not_found());
    };
    Answer::new(Response {
        status: 200,
        headers: vec![
            ("Content-Type", "image/png".to_owned()),
            ("Content-Security-Policy", SANDBOX.to_owned()),
        ],
        body: Body::File(file, length),
    })
}

/// A regular file, open, and its length.
fn open_file(path: Option<PathBuf>) -> Option<(std::fs::File, u64)> {
    let file = std::fs::File::open(path?).ok()?;
    let meta = file.metadata().ok()?;
    meta.is_file().then_some((file, meta.len()))
}

/// A file from the phone: streamed to disk as it comes (never held whole), then put on the shelf under a safe name.
fn upload<H: Host>(
    session: &Arc<Session>,
    host: &H,
    head: &http::Head,
    body_start: &[u8],
    stream: &mut TcpStream,
    phone: Phone,
) -> Answer {
    let Some(length) = head.content_length else {
        return Answer::refused(411, "length");
    };
    let name = files::sanitize(&http::query_param(&head.query, "name").unwrap_or_default());
    let dir = &session.config.dir;
    if std::fs::create_dir_all(dir).is_err() {
        return Answer::refused(507, "disk");
    }
    let shelved = host.items().len();
    let reservation = match session.reserve(length, shelved, CAPACITY, super::free_space(dir)) {
        Ok(reservation) => reservation,
        Err(Refusal::TooBig) => return Answer::refused(413, "too-big"),
        Err(Refusal::SessionFull) => return Answer::refused(413, "session-full"),
        Err(Refusal::ShelfFull) => return Answer::refused(409, "shelf-full"),
        Err(Refusal::Disk) => return Answer::refused(507, "disk"),
    };
    let busy = session.busy();
    if head.expects_continue && stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").is_err() {
        return Answer::refused(400, "closed");
    }
    let Ok((part, mut file)) = Part::create(dir) else {
        return Answer::refused(507, "disk");
    };
    let keep = session.config.limits.keep_free / 2;
    let mut pace = pace(session);
    pace.cut = Some(phone.cut.clone());
    if let Err(cut) = receive(&mut file, length, body_start, stream, &pace, dir, keep) {
        return match cut {
            Cut::Disk => Answer::refused(507, "disk"),
            Cut::Short => Answer::refused(400, "incomplete"),
        };
    }
    drop(file);
    // Whole now: it lands (or goes) even if the connection or the session ends meanwhile, so nothing is ever left
    // half done in the shelf's folder.
    match land(host, session, &phone, part, &name, reservation) {
        Ok(saved) => Answer::new(Response::json(201, &json!({ "name": saved }))),
        Err((status, error)) => Answer::new(Response::json(status, &json!({ "error": error }))),
    }
    .with_busy(busy)
}

impl Answer {
    fn with_busy(self, busy: Busy) -> Self {
        drop(busy);
        self
    }
}

/// Names the file and puts it on the shelf; a phone taken off meanwhile has it dropped.
fn land<H: Host>(
    host: &H,
    session: &Session,
    phone: &Phone,
    part: Part,
    name: &str,
    reservation: Reservation,
) -> Result<String, (u16, &'static str)> {
    let allowed = session
        .phone(Some(&phone.secret), phone.ip)
        .is_some_and(|phone| phone.status == Status::Allowed);
    if !allowed {
        return Err((403, "not-allowed"));
    }
    let Ok(path) = files::publish(&part.path, &session.config.dir, name) else {
        return Err((507, "disk"));
    };
    part.disarm();
    if !host.shelve(path.clone()) {
        let _ = std::fs::remove_file(&path);
        return Err((409, "shelf-full"));
    }
    reservation.done();
    let saved = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    host.received(saved.clone());
    Ok(saved)
}

/// Why an upload stopped part way: the disk ran low as it came, or the phone went quiet, too slow, or away.
enum Cut {
    Disk,
    Short,
}

/// Reads exactly `length` bytes of body into `file`: first what came with the head, then the rest, as fast as
/// `pace` asks (each read within the stream's `stall`), stopping if `dir`'s disk falls under `keep` bytes free.
fn receive(
    file: &mut std::fs::File,
    length: u64,
    body_start: &[u8],
    stream: &mut TcpStream,
    pace: &Pace,
    dir: &Path,
    keep: u64,
) -> Result<(), Cut> {
    if body_start.len() as u64 > length {
        return Err(Cut::Short);
    }
    file.write_all(body_start).map_err(|_| Cut::Short)?;
    let mut done = body_start.len() as u64;
    let mut checked = 0u64;
    let mut chunk = vec![0u8; 64 * 1024];
    while done < length {
        let want = chunk
            .len()
            .min(usize::try_from(length - done).unwrap_or(chunk.len()));
        let read = stream.read(&mut chunk[..want]).map_err(|_| Cut::Short)?;
        if read == 0 {
            return Err(Cut::Short);
        }
        file.write_all(&chunk[..read]).map_err(|_| Cut::Short)?;
        done += read as u64;
        pace.check(done).map_err(|_| Cut::Short)?;
        if done - checked >= FREE_CHECK_EVERY {
            checked = done;
            if super::free_space(dir).is_some_and(|free| free < keep) {
                return Err(Cut::Disk);
            }
        }
    }
    file.sync_all().map_err(|_| Cut::Short)
}

/// A file on its way in, deleted unless it arrives whole (`disarm`).
struct Part {
    path: PathBuf,
    armed: bool,
}

impl Part {
    /// A new, empty file in `dir`, never one already there, and the open file to write.
    fn create(dir: &Path) -> io::Result<(Self, std::fs::File)> {
        let path = dir.join(format!(
            ".phone-{}.part",
            session::hex(&session::random::<8>())
        ));
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        Ok((Self { path, armed: true }, file))
    }

    /// It arrived and was moved to its name: nothing to delete.
    fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Ends asks nobody answered, and sharing once idle; once the session ends, cuts what still runs a moment later,
/// and wakes the thread taking connections so it stops.
fn keep_time<H: Host>(session: &Arc<Session>, host: &H, streams: &Streams, wake: &Wake) {
    let clock = &session.clock;
    let mut seen = clock.get();
    while session.ended().is_none() {
        let deadline = session.next_deadline();
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            // Asks unanswered, and phones gone (page closed, phone locked or away), end.
            if session.expire_asks() | session.sweep() {
                host.changed();
            }
            if session.idle() {
                session.end(Ended::Idle);
            }
            // Never a spin should the next deadline not have moved on yet.
            seen = clock.wait(seen, Duration::from_millis(50));
            continue;
        }
        seen = clock.wait(seen, left);
    }
    host.changed();
    // `serve` stops taking connections at once; those under way get a moment to finish.
    wake.stop();
    std::thread::sleep(GRACE);
    streams.cut_all();
}

/// "iPhone · Safari", "Android phone · Chrome": what the island names a browser by. Only these fixed words reach
/// the island, never the browser's own text.
pub fn device_name(agent: &str) -> String {
    let device = [
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        (
            "Android",
            if agent.contains("Mobile") {
                "Android phone"
            } else {
                "Android tablet"
            },
        ),
        ("CrOS", "Chromebook"),
        ("Windows", "Windows PC"),
        ("Linux", "Linux PC"),
    ]
    .into_iter()
    .find_map(|(mark, name)| agent.contains(mark).then_some(name));
    let browser = [
        ("EdgiOS", "Edge"),
        ("EdgA/", "Edge"),
        ("Edg/", "Edge"),
        ("SamsungBrowser", "Samsung Internet"),
        ("OPR/", "Opera"),
        ("OPT/", "Opera"),
        ("FxiOS", "Firefox"),
        ("Firefox/", "Firefox"),
        ("CriOS", "Chrome"),
        ("Chrome/", "Chrome"),
        ("Safari/", "Safari"),
    ]
    .into_iter()
    .find_map(|(mark, name)| agent.contains(mark).then_some(name));
    match (device, browser) {
        (Some(device), Some(browser)) => format!("{device} \u{b7} {browser}"),
        (Some(name), None) | (None, Some(name)) => name.to_owned(),
        (None, None) => "A browser".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::share::{Lan, session::Limits};
    use std::net::Ipv4Addr;

    #[derive(Clone, Default)]
    struct Fake {
        items: Arc<Mutex<Vec<ShelfItem>>>,
        received: Arc<Mutex<Vec<String>>>,
    }

    impl Host for Fake {
        fn items(&self) -> Vec<ShelfItem> {
            self.items.lock().unwrap().clone()
        }
        fn shelve(&self, path: PathBuf) -> bool {
            let mut items = self.items.lock().unwrap();
            items.insert(
                0,
                ShelfItem {
                    uri: format!("file:///C:/{}", path.file_name().unwrap().to_string_lossy()),
                    name: path.file_name().unwrap().to_string_lossy().into_owned(),
                    added_at_ms: 0,
                },
            );
            true
        }
        fn changed(&self) {}
        fn received(&self, name: String) {
            self.received.lock().unwrap().push(name);
        }
    }

    /// A request over a real socket, and the answer's status line and body.
    fn ask(session: &Session, request: &str) -> (String, String) {
        let mut stream = TcpStream::connect(session.addr).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        let status = answer.lines().next().unwrap_or_default().to_owned();
        let body = answer
            .split("\r\n\r\n")
            .nth(1)
            .unwrap_or_default()
            .to_owned();
        (status, body)
    }

    #[test]
    fn a_phone_asks_is_allowed_and_sends_a_file() {
        let dir = std::env::temp_dir().join(format!("isle-windows-share-{}", std::process::id()));
        let config = Config {
            lan: Lan {
                ip: Ipv4Addr::LOCALHOST,
                prefix: 8,
                interface: "lo".into(),
            },
            own: Vec::new(),
            ports: (0, 0),
            dir: dir.clone(),
            previews: dir.clone(),
            limits: Limits::default(),
        };
        let host = Fake::default();
        let session = start(config, host.clone()).unwrap();
        let (addr, token) = (session.addr, session.token.clone());
        // Without the token, nothing is there.
        let (status, _) = ask(
            &session,
            &format!("GET /x/ HTTP/1.1\r\nHost: {addr}\r\n\r\n"),
        );
        assert!(status.contains("404"), "{status}");
        let (status, body) = ask(
            &session,
            &format!("GET /{token}/ HTTP/1.1\r\nHost: {addr}\r\n\r\n"),
        );
        assert!(status.contains("200") && body.contains("<html"), "{status}");
        // It asks, and gets its cookie and its code.
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .write_all(
                format!(
                    "POST /{token}/api/hello HTTP/1.1\r\nHost: {addr}\r\nUser-Agent: iPhone Safari/1\r\nContent-Length: 0\r\n\r\n"
                )
                .as_bytes(),
            )
            .unwrap();
        let mut hello = String::new();
        stream.read_to_string(&mut hello).unwrap();
        assert!(hello.contains("\"status\":\"asking\""), "{hello}");
        let cookie = hello
            .split("isle=")
            .nth(1)
            .and_then(|rest| rest.split(';').next())
            .unwrap()
            .to_owned();
        let asking = session.phones(Status::Asking);
        assert_eq!(asking.len(), 1);
        assert_eq!(asking[0].device, "iPhone \u{b7} Safari");
        // Not yet allowed: no file goes in.
        let put = |body: &str| {
            ask(
                &session,
                &format!(
                    "PUT /{token}/api/upload?name=a%20b.txt HTTP/1.1\r\nHost: {addr}\r\nCookie: isle={cookie}\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                ),
            )
        };
        assert!(put("hello").0.contains("403"));
        assert!(session.answer(&asking[0].id, true));
        let (status, body) = put("hello");
        assert!(status.contains("201"), "{status} {body}");
        assert_eq!(
            std::fs::read_to_string(dir.join("a b.txt")).unwrap(),
            "hello"
        );
        assert_eq!(host.received.lock().unwrap().as_slice(), ["a b.txt"]);
        session.end(Ended::Stopped);
        let _ = std::fs::remove_dir_all(dir);
    }
}
