// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The seekbar's wave (`seekbar-wave`, off unless turned on, as GNOME's): what the computer plays, heard from
//! Windows' default output (WASAPI's loopback: the mix as it goes out, nothing recorded, nothing kept), worked into
//! cava's levels 60 times a second (crate::cava), as GNOME's Isle runs cava (gnome-extension/src/cava.js).
//!
//! As on GNOME, it is heard only while Settings wants it, the island is open on the player and a song plays: closed,
//! on another page or paused, the hearing stops at once and the line is plain again. A thread of its own hears and
//! works out the levels; the island takes the newest as it draws. One that couldn't hear (no output) isn't tried
//! again for a minute (FAILED_PAUSE_MS).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, SetWaitableTimer,
    TIMER_ALL_ACCESS, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{GUID, PCWSTR, Result};

use super::App;
use super::pages::Kind;
use crate::cava::{Cava, LEVELS, SAMPLE_SCALE};

/// What the hearing thread sends the island's window as the wave starts or stops moving.
pub const MESSAGE: u32 = WM_APP + 38;
/// The newest levels, while there are any.
pub type Feed = Arc<Mutex<Option<[f64; LEVELS]>>>;
/// After hearing failed, it isn't tried again for this long (FAILED_PAUSE_MS in cava.js).
const FAILED_PAUSE: Duration = Duration::from_secs(60);
/// A frame (cava's 60 a second), in Windows' 100 ns; and the room Windows keeps for what it hands over meanwhile.
const FRAME_HNS: i64 = 166_667;
const BUFFER_HNS: i64 = 2_000_000;
/// The output gone (another plugged in): heard again from the new default after this long. Another output made the
/// default while the old one stays (headphones chosen in Windows' flyout) is looked for this often, as the frames
/// go: the old one would be heard on, silent.
const REOPEN: Duration = Duration::from_secs(1);
const DEFAULT_LOOK: Duration = Duration::from_secs(1);
/// Windows' sample formats: float and whole numbers (KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, _PCM; their tags).
const FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
const PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const TAG_PCM: u16 = 1;
const TAG_FLOAT: u16 = 3;
const TAG_EXTENSIBLE: u16 = 0xFFFE;

pub struct Wave {
    window: usize,
    /// The thread hearing now: told to stop through this.
    stop: Option<Arc<AtomicBool>>,
    failed_at: Arc<Mutex<Option<Instant>>>,
}

impl Wave {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            window: hwnd.0 as usize,
            stop: None,
            failed_at: Arc::default(),
        }
    }

    /// Starts hearing (unless it failed less than a minute ago): where its levels come.
    fn start(&mut self) -> Option<Feed> {
        let failed = self
            .failed_at
            .lock()
            .ok()
            .and_then(|at| *at)
            .is_some_and(|at| at.elapsed() < FAILED_PAUSE);
        if failed {
            return None;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let feed = Feed::default();
        let (window, failed_at) = (self.window, self.failed_at.clone());
        let (stopped, slot) = (stop.clone(), feed.clone());
        std::thread::Builder::new()
            .name("isle-wave".into())
            .stack_size(256 * 1024)
            .spawn(move || run(window, &stopped, &slot, &failed_at))
            .ok()?;
        self.stop = Some(stop);
        Some(feed)
    }

    /// Stops hearing: the thread ends within a frame.
    fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

/// Hears until told to stop; marks a failure if it never heard anything.
fn run(
    window: usize,
    stop: &AtomicBool,
    feed: &Mutex<Option<[f64; LEVELS]>>,
    failed_at: &Mutex<Option<Instant>>,
) {
    // COM for this thread alone, let go of once all it made is.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let heard = if com {
        let heard = hear(window, stop, feed);
        unsafe { CoUninitialize() };
        heard
    } else {
        Ok(false)
    };
    if !heard.unwrap_or(false)
        && let Ok(mut at) = failed_at.lock()
    {
        *at = Some(Instant::now());
    }
    let had = feed.lock().ok().and_then(|mut slot| slot.take()).is_some();
    if had {
        tell(window);
    }
}

fn tell(window: usize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(window as *mut _)), MESSAGE, WPARAM(0), LPARAM(0));
    }
}

/// A timer's handle, closed with it.
struct Timer(HANDLE);

impl Drop for Timer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Hears frame by frame until told to stop; whether it heard anything.
fn hear(window: usize, stop: &AtomicBool, feed: &Mutex<Option<[f64; LEVELS]>>) -> Result<bool> {
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    // Windows' precise timer where it has one (Windows 10 1803 on), its ordinary one otherwise.
    let timer = unsafe {
        CreateWaitableTimerExW(
            None,
            PCWSTR::null(),
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        )
        .or_else(|_| CreateWaitableTimerExW(None, PCWSTR::null(), 0, TIMER_ALL_ACCESS.0))
        .map(Timer)?
    };
    let mut stream: Option<Stream> = None;
    let mut cava: Option<(u32, Cava)> = None;
    let mut heard = false;
    let mut samples = Vec::new();
    let mut last = Instant::now();
    let mut reopen_at = last;
    let mut looked_at = last;
    while !stop.load(Ordering::Relaxed) {
        if stream.is_some() && looked_at.elapsed() >= DEFAULT_LOOK {
            looked_at = Instant::now();
            if stream.as_ref().map(|s| s.id.as_str()) != default_output(&enumerator).as_deref() {
                stream = None;
            }
        }
        if stream.is_none() && Instant::now() >= reopen_at {
            match Stream::open(&enumerator) {
                Ok(opened) => {
                    if cava
                        .as_ref()
                        .is_none_or(|(rate, _)| *rate != opened.format.rate)
                    {
                        cava = Some((opened.format.rate, Cava::new(opened.format.rate)));
                    }
                    stream = Some(opened);
                }
                Err(error) if !heard => return Err(error),
                Err(_) => reopen_at = Instant::now() + REOPEN,
            }
        }
        unsafe {
            SetWaitableTimer(timer.0, &-FRAME_HNS, 0, None, None, false)?;
            WaitForSingleObject(timer.0, 100);
        }
        let now = Instant::now();
        let elapsed = now.duration_since(last);
        last = now;
        samples.clear();
        if let Some(open) = &stream
            && open.read(&mut samples).is_err()
        {
            stream = None;
            reopen_at = now + REOPEN;
        }
        let Some((rate, cava)) = cava.as_mut() else {
            continue;
        };
        // Nothing played meanwhile: silence, as a sound server gives it, so the wave settles flat.
        if samples.is_empty() {
            let count = (f64::from(*rate) * elapsed.as_secs_f64().min(0.1)) as usize;
            samples.resize(count, 0.0);
        }
        let levels = cava.frame(&samples);
        heard = true;
        let first = match feed.lock() {
            Ok(mut slot) => slot.replace(levels).is_none(),
            Err(_) => false,
        };
        if first {
            tell(window);
        }
    }
    Ok(heard)
}

/// How a sample is written.
#[derive(Clone, Copy)]
enum Sample {
    Float,
    Int16,
    Int24,
    Int32,
}

#[derive(Clone, Copy)]
struct Format {
    rate: u32,
    channels: usize,
    /// Bytes a frame (every channel's sample).
    block: usize,
    sample: Sample,
}

/// The default output's mix, heard as it goes out.
struct Stream {
    /// Its output's id, to know when another is the default.
    id: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
    format: Format,
}

impl Stream {
    fn open(enumerator: &IMMDeviceEnumerator) -> Result<Self> {
        unsafe {
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let id = device_id(&device).unwrap_or_default();
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let mix = client.GetMixFormat()?;
            let format = read_format(mix);
            let started = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                BUFFER_HNS,
                0,
                mix,
                None,
            );
            CoTaskMemFree(Some(mix.cast_const().cast()));
            started?;
            let format = format.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok(Self {
                id,
                client,
                capture,
                format,
            })
        }
    }

    /// What came since the last read, one channel (left and right averaged, cava's `channels = mono`), in 16-bit
    /// steps as cava takes it.
    fn read(&self, into: &mut Vec<f64>) -> Result<()> {
        let Format {
            channels,
            block,
            sample,
            ..
        } = self.format;
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let mut data = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let count = frames as usize;
                if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    into.resize(into.len() + count, 0.0);
                } else {
                    let bytes = std::slice::from_raw_parts(data, count * block);
                    let mixed = channels.min(2);
                    let width = block / channels.max(1);
                    for frame in bytes.chunks_exact(block) {
                        let sum: f64 = (0..mixed)
                            .map(|c| value(&frame[c * width..(c + 1) * width], sample))
                            .sum();
                        into.push(sum / mixed.max(1) as f64);
                    }
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

/// Windows' default output's id now.
fn default_output(enumerator: &IMMDeviceEnumerator) -> Option<String> {
    unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .ok()
        .and_then(|device| device_id(&device))
}

/// An output's id, as Windows names it.
fn device_id(device: &IMMDevice) -> Option<String> {
    unsafe {
        let id = device.GetId().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0 as *const _));
        text
    }
}

/// One sample, in 16-bit steps.
fn value(bytes: &[u8], sample: Sample) -> f64 {
    match (sample, bytes) {
        (Sample::Float, [a, b, c, d, ..]) => {
            // A broken sample (not a number) would spoil cava's sums for good: silence instead.
            let value = f32::from_le_bytes([*a, *b, *c, *d]);
            if value.is_finite() {
                f64::from(value.clamp(-1.0, 1.0)) * SAMPLE_SCALE
            } else {
                0.0
            }
        }
        (Sample::Int16, [a, b, ..]) => f64::from(i16::from_le_bytes([*a, *b])),
        (Sample::Int24, [a, b, c, ..]) => {
            f64::from(i32::from_le_bytes([0, *a, *b, *c]) >> 8) / 256.0
        }
        (Sample::Int32, [a, b, c, d, ..]) => {
            f64::from(i32::from_le_bytes([*a, *b, *c, *d])) / 65536.0
        }
        _ => 0.0,
    }
}

/// The mix's format, if it is one Isle reads (Windows' mix is 32-bit float nearly always).
unsafe fn read_format(mix: *const WAVEFORMATEX) -> Option<Format> {
    if mix.is_null() {
        return None;
    }
    let base = unsafe { std::ptr::read_unaligned(mix) };
    let (tag, bits, size) = (base.wFormatTag, base.wBitsPerSample, base.cbSize);
    let float = match tag {
        TAG_FLOAT => true,
        TAG_PCM => false,
        TAG_EXTENSIBLE if size >= 22 => {
            let extensible =
                unsafe { std::ptr::read_unaligned(mix.cast::<WAVEFORMATEXTENSIBLE>()) };
            let kind = extensible.SubFormat;
            if kind == FLOAT {
                true
            } else if kind == PCM {
                false
            } else {
                return None;
            }
        }
        _ => return None,
    };
    let sample = match (float, bits) {
        (true, 32) => Sample::Float,
        (false, 16) => Sample::Int16,
        (false, 24) => Sample::Int24,
        (false, 32) => Sample::Int32,
        _ => return None,
    };
    let (channels, block) = (usize::from(base.nChannels), usize::from(base.nBlockAlign));
    (channels > 0 && block >= channels * usize::from(bits / 8)).then_some(Format {
        rate: base.nSamplesPerSec,
        channels,
        block,
        sample,
    })
}

impl App {
    /// Hears the music for the wave while Settings wants it, the open island shows the player and a song plays;
    /// stops at once otherwise (`_syncWave` in pages/media.js).
    pub(super) fn follow_wave(&mut self) {
        let wanted = self.settings.seekbar_wave
            && self.island.shows(Kind::Music)
            && self.island.music.ticks();
        if wanted == self.island.music.feed.is_some() {
            return;
        }
        if wanted {
            self.island.music.feed = self.wave.start();
        } else {
            self.island.music.feed = None;
            self.wave.stop();
            if !self.island.moving() {
                let _ = self.island.draw(&self.graphics);
            }
        }
    }

    /// The wave started moving (its first levels) or stopped: drawn, and on each frame while it moves.
    pub(super) fn wave_message(&mut self) {
        if !self.island.moving() {
            let _ = self.island.draw(&self.graphics);
        }
    }
}
