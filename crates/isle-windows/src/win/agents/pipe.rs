// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The named pipe between an AI's hook and the running Isle: `\\.\pipe\isle-agents-<user's SID>-<session>`, which
//! only this user can open, never from another computer, one JSON line each way. Each end checks the other is this
//! user: a pipe of that name made first by someone else is never answered by, nor told anything.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ,
    GENERIC_WRITE, HANDLE, HLOCAL, LocalFree, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    EqualSid, GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_SHARE_MODE,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
    WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientSessionId, GetNamedPipeServerProcessId,
    GetNamedPipeServerSessionId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, GetCurrentProcessId, INFINITE, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION, WaitForSingleObject,
};
use windows::core::{HSTRING, PWSTR};

use crate::agents::{MAX_LINE, pipe_name};

/// A handle closed when dropped.
pub struct Owned(pub HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// A process's user, as its token says (a TOKEN_USER and the SID it points into).
pub struct User(Vec<u64>);

impl User {
    /// This process's.
    pub fn current() -> Option<Self> {
        Self::of(unsafe { GetCurrentProcess() })
    }

    /// Process `pid`'s, if this user may ask (another user's is not, unless Isle runs as administrator).
    fn of_pid(pid: u32) -> Option<Self> {
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let process = Owned(process);
        Self::of(process.0)
    }

    fn of(process: HANDLE) -> Option<Self> {
        let mut token = HANDLE::default();
        unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
        let token = Owned(token);
        let mut size = 0u32;
        let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut size) };
        if size == 0 {
            return None;
        }
        // In u64s: the SID inside needs its alignment.
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        unsafe {
            GetTokenInformation(
                token.0,
                TokenUser,
                Some(buffer.as_mut_ptr().cast()),
                size,
                &mut size,
            )
        }
        .ok()?;
        Some(Self(buffer))
    }

    fn token(&self) -> &TOKEN_USER {
        // Filled by GetTokenInformation(TokenUser), at least a TOKEN_USER long.
        unsafe { &*self.0.as_ptr().cast::<TOKEN_USER>() }
    }

    /// "S-1-5-21-…".
    pub fn sid(&self) -> Option<String> {
        let mut text = PWSTR::null();
        unsafe { ConvertSidToStringSidW(self.token().User.Sid, &mut text) }.ok()?;
        let sid = unsafe { text.to_string() }.ok();
        unsafe {
            let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        }
        sid
    }

    pub fn same(&self, other: &User) -> bool {
        unsafe { EqualSid(self.token().User.Sid, other.token().User.Sid) }.is_ok()
    }
}

/// This process's session (another user signed in beside, or a remote desktop, has its own island).
pub fn session() -> u32 {
    let mut session = 0;
    let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    session
}

/// The pipe's name for this user in this session.
pub fn name(user: &User) -> Option<HSTRING> {
    Some(HSTRING::from(pipe_name(&user.sid()?, session())))
}

/// Who may open the pipe: this user alone (a DACL with them only, none inherited).
pub struct Security {
    descriptor: PSECURITY_DESCRIPTOR,
}

// The descriptor is only read, by CreateNamedPipeW, from the one thread that keeps it.
unsafe impl Send for Security {}

impl Security {
    pub fn for_user(user: &User) -> Option<Self> {
        let sddl = HSTRING::from(format!("D:P(A;;GA;;;{})", user.sid()?));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &sddl,
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .ok()?;
        Some(Self { descriptor })
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.descriptor.0,
            bInheritHandle: false.into(),
        }
    }
}

impl Drop for Security {
    fn drop(&mut self) {
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.descriptor.0)));
        }
    }
}

/// A new instance of the pipe, for the next hook; `first` says no other may exist yet (one made by someone
/// else first is never taken over).
pub fn listen(name: &HSTRING, security: &Security, first: bool) -> Option<Owned> {
    let mode = PIPE_ACCESS_DUPLEX
        | FILE_FLAG_OVERLAPPED
        | if first {
            FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            Default::default()
        };
    let attributes = security.attributes();
    let handle = unsafe {
        CreateNamedPipeW(
            name,
            mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            4096,
            4096,
            0,
            Some(&attributes),
        )
    };
    (!handle.is_invalid()).then_some(Owned(handle))
}

/// Waits (on this thread, which does nothing else) for a hook to open `pipe`.
pub fn accept(pipe: &Owned) -> bool {
    let Ok(event) = (unsafe { CreateEventW(None, true, false, None) }) else {
        return false;
    };
    let event = Owned(event);
    let mut overlapped = OVERLAPPED {
        hEvent: event.0,
        ..Default::default()
    };
    match unsafe { ConnectNamedPipe(pipe.0, Some(&mut overlapped)) } {
        Ok(()) => true,
        Err(err) if err.code() == ERROR_PIPE_CONNECTED.to_hresult() => true,
        Err(err) if err.code() == ERROR_IO_PENDING.to_hresult() => {
            let mut moved = 0;
            unsafe {
                WaitForSingleObject(event.0, INFINITE);
                GetOverlappedResult(pipe.0, &overlapped, &mut moved, true).is_ok()
            }
        }
        Err(_) => false,
    }
}

/// Whether the hook that opened `pipe` runs in this session: the pipe's rights let only this user open it, and one
/// of theirs elsewhere (another session, a task with no desktop) is not this island's to answer.
pub fn client_here(pipe: &Owned) -> bool {
    let mut session_id = u32::MAX;
    unsafe { GetNamedPipeClientSessionId(pipe.0, &mut session_id) }.is_ok()
        && session_id == session()
}

/// Opens the island's pipe, waiting for a free instance up to `wait`; none when Isle is not running, or the pipe
/// is not this user's Isle in this session.
pub fn connect(wait: Duration) -> Option<Pipe> {
    let user = User::current()?;
    let name = name(&user)?;
    let until = Instant::now() + wait;
    let handle = loop {
        let opened = unsafe {
            CreateFileW(
                &name,
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_MODE(0),
                None,
                OPEN_EXISTING,
                // The island only identifies the hook, never acts as it.
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                None,
            )
        };
        match opened {
            Ok(handle) => break Owned(handle),
            Err(err) if err.code() == ERROR_PIPE_BUSY.to_hresult() => {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return None;
                }
                let _ = unsafe { WaitNamedPipeW(&name, (left.as_millis() as u32).max(1)) };
            }
            Err(_) => return None,
        }
    };
    let (mut pid, mut session_id) = (0u32, u32::MAX);
    unsafe {
        GetNamedPipeServerProcessId(handle.0, &mut pid).ok()?;
        GetNamedPipeServerSessionId(handle.0, &mut session_id).ok()?;
    }
    let theirs = User::of_pid(pid)?;
    if !theirs.same(&user) || session_id != session() {
        return None;
    }
    Pipe::new(handle)
}

/// What a wait for a line gave.
pub enum Step {
    Line(Vec<u8>),
    /// Nothing yet: still open.
    Pending,
    /// The other end went, or broke the rules (a line too long).
    Closed,
}

/// One end of the pipe: a line read at a time, written whole; nothing waits longer than asked.
pub struct Pipe {
    handle: Owned,
    read_event: Owned,
    write_event: Owned,
    /// The read under way, and where its bytes land: boxed, as the system writes there until it is done.
    overlapped: Box<OVERLAPPED>,
    chunk: Box<[u8; 4096]>,
    reading: bool,
    got: Vec<u8>,
}

// Moved whole to the thread that serves it; used there alone.
unsafe impl Send for Pipe {}

impl Pipe {
    pub fn new(handle: Owned) -> Option<Self> {
        let read_event = Owned(unsafe { CreateEventW(None, true, false, None) }.ok()?);
        let write_event = Owned(unsafe { CreateEventW(None, true, false, None) }.ok()?);
        Some(Self {
            handle,
            overlapped: Box::new(OVERLAPPED {
                hEvent: read_event.0,
                ..Default::default()
            }),
            read_event,
            write_event,
            chunk: Box::new([0; 4096]),
            reading: false,
            got: Vec::new(),
        })
    }

    /// The next line, waiting up to `wait` for it.
    pub fn line(&mut self, wait: Duration) -> Step {
        let until = Instant::now() + wait;
        loop {
            if let Some(end) = self.got.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.got.drain(..=end).collect();
                return Step::Line(line);
            }
            if self.got.len() > MAX_LINE {
                return Step::Closed;
            }
            if !self.reading {
                let started = unsafe {
                    ReadFile(
                        self.handle.0,
                        Some(&mut self.chunk[..]),
                        None,
                        Some(&mut *self.overlapped),
                    )
                };
                match started {
                    Ok(()) => {}
                    Err(err) if err.code() == ERROR_IO_PENDING.to_hresult() => {}
                    Err(_) => return Step::Closed,
                }
                self.reading = true;
            }
            let left = until.saturating_duration_since(Instant::now());
            match unsafe { WaitForSingleObject(self.read_event.0, left.as_millis() as u32) } {
                WAIT_OBJECT_0 => {
                    let mut moved = 0u32;
                    let done = unsafe {
                        GetOverlappedResult(self.handle.0, &*self.overlapped, &mut moved, false)
                    };
                    self.reading = false;
                    if done.is_err() || moved == 0 {
                        return Step::Closed;
                    }
                    self.got
                        .extend_from_slice(&self.chunk[..(moved as usize).min(self.chunk.len())]);
                }
                WAIT_TIMEOUT => return Step::Pending,
                _ => return Step::Closed,
            }
        }
    }

    /// Writes `bytes` whole, within a second; whether it did.
    pub fn write(&mut self, bytes: &[u8]) -> bool {
        let mut overlapped = OVERLAPPED {
            hEvent: self.write_event.0,
            ..Default::default()
        };
        let started = unsafe { WriteFile(self.handle.0, Some(bytes), None, Some(&mut overlapped)) };
        match started {
            Ok(()) => {}
            Err(err) if err.code() == ERROR_IO_PENDING.to_hresult() => {}
            Err(_) => return false,
        }
        let mut moved = 0u32;
        unsafe {
            if WaitForSingleObject(self.write_event.0, 1000) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(self.handle.0, Some(&overlapped));
            }
            // Done or cancelled: the system no longer reads `bytes` once this returns.
            GetOverlappedResult(self.handle.0, &overlapped, &mut moved, true).is_ok()
                && moved as usize == bytes.len()
        }
    }

    /// Whether the other end is still there: a hook that ended (the AI answered in its terminal) breaks it.
    pub fn open(&self) -> bool {
        unsafe {
            windows::Win32::System::Pipes::PeekNamedPipe(self.handle.0, None, 0, None, None, None)
        }
        .is_ok()
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        if self.reading {
            let mut moved = 0;
            unsafe {
                let _ = CancelIoEx(self.handle.0, Some(&*self.overlapped));
                // The read is over before its buffer goes.
                let _ = GetOverlappedResult(self.handle.0, &*self.overlapped, &mut moved, true);
            }
        }
    }
}
