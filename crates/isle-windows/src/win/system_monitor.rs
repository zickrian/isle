// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use isle_core::system::{
    Amount, CpuTimes, Rate, Traffic, Zones, busiest, card_name, cpu_share, gpu_shares,
    network_rate, steady,
};
use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
    PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{HSTRING, PCWSTR, w};

use super::App;
use super::pages::Kind;
use crate::settings::SystemCard;

/// What it sends the island's window when a reading is there.
pub const MESSAGE: u32 = WM_APP + 43;
/// The time between two readings; the first two come closer, as a rate needs both.
const EVERY: Duration = Duration::from_secs(2);
const FIRST: Duration = Duration::from_millis(500);

/// One reading of the computer.
#[derive(Debug, Clone)]
pub struct Sample {
    pub at: Instant,
    /// The processors' use, 0 to 1.
    pub cpu: Option<f64>,
    pub memory: Option<Amount>,
    /// The rest: not read for Home's card while it shows bars.
    pub rest: Option<Rest>,
}

#[derive(Debug, Clone)]
pub struct Rest {
    /// The processor's temperature (°C), where Windows tells one that can be believed.
    pub degrees: Option<i32>,
    /// The graphics card at work: its use, 0 to 1, and its name.
    pub gpu: Option<(f64, String)>,
    /// The drive Windows is on.
    pub disk: Option<Amount>,
    /// Whether a network adapter is up, and what the network carries.
    pub connected: bool,
    pub network: Option<Rate>,
}

/// Reads the computer on a thread of its own, only while what it reads is on screen.
pub struct Monitor {
    window: usize,
    latest: Arc<Mutex<Option<Sample>>>,
    /// Kept from one run to the next: which of the firmware's temperatures move.
    zones: Arc<Mutex<Zones>>,
    /// The thread under way: whether it reads the rest too, and what ends it once dropped.
    running: Option<(bool, Sender<()>)>,
}

impl Monitor {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            window: hwnd.0 as usize,
            latest: Arc::default(),
            zones: Arc::default(),
            running: None,
        }
    }

    /// Reads on (with the `rest`, or only the processor and the memory), or stops.
    fn run(&mut self, wanted: Option<bool>) {
        if self.running.as_ref().map(|(rest, _)| *rest) == wanted {
            return;
        }
        self.running = wanted.and_then(|rest| {
            let (stop, stopped) = channel();
            let (window, latest, zones) = (self.window, self.latest.clone(), self.zones.clone());
            std::thread::Builder::new()
                .name("isle-system".into())
                .spawn(move || read(rest, window, &latest, &zones, &stopped))
                .ok()
                .map(|_| (rest, stop))
        });
    }

    fn take(&self) -> Option<Sample> {
        self.latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// The counters as they stood at one moment.
struct Reading {
    at: Instant,
    cpu: Option<CpuTimes>,
    traffic: Vec<Traffic>,
}

impl Reading {
    fn now(rest: bool) -> Self {
        Self {
            at: Instant::now(),
            cpu: cpu_times(),
            traffic: if rest { traffic() } else { Vec::new() },
        }
    }
}

fn read(
    rest: bool,
    window: usize,
    latest: &Mutex<Option<Sample>>,
    zones: &Mutex<Zones>,
    stopped: &Receiver<()>,
) {
    let mut hardware: Option<Hardware> = None;
    let mut before = Reading::now(rest);
    let mut wait = FIRST;
    while stopped.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
        let now = Reading::now(rest);
        let was = std::mem::replace(&mut before, now);
        let seconds = before.at.duration_since(was.at).as_secs_f64();
        let read = hardware.as_mut().map(|hardware| {
            let (gpu, degrees) = hardware.counters(zones);
            Rest {
                degrees,
                gpu,
                disk: hardware.disk(),
                connected: !before.traffic.is_empty(),
                network: network_rate(&was.traffic, &before.traffic, seconds),
            }
        });
        // The computer slept in between: counted from here again, what shows kept a moment longer.
        if !steady(seconds) {
            wait = FIRST;
            continue;
        }
        let sample = Sample {
            at: before.at,
            cpu: was
                .cpu
                .zip(before.cpu)
                .and_then(|(was, now)| cpu_share(was, now)),
            memory: memory(),
            rest: read,
        };
        *latest.lock().unwrap_or_else(PoisonError::into_inner) = Some(sample);
        unsafe {
            let _ = PostMessageW(Some(HWND(window as *mut _)), MESSAGE, WPARAM(0), LPARAM(0));
        }
        // Windows takes seconds over its counters the first time after it starts: the processor and the memory show
        // before.
        wait = if rest && hardware.is_none() {
            hardware = Some(Hardware::open());
            FIRST
        } else {
            EVERY
        };
    }
}

fn cpu_times() -> Option<CpuTimes> {
    let (mut idle, mut kernel, mut user) = <(FILETIME, FILETIME, FILETIME)>::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let ticks =
        |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    // The kernel's time has the idle in it.
    Some(CpuTimes {
        idle: ticks(idle),
        total: ticks(kernel) + ticks(user),
    })
}

fn memory() -> Option<Amount> {
    let mut memory = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut memory) }.ok()?;
    Amount::of_free(memory.ullAvailPhys, memory.ullTotalPhys)
}

/// What each network adapter that is hardware and up has carried. Windows lists every filter and virtual adapter over
/// one too, with the same bytes again: those are left out (MIB_IF_ROW2's HardwareInterface and FilterInterface bits).
fn traffic() -> Vec<Traffic> {
    const HARDWARE: u8 = 1;
    const FILTER: u8 = 2;
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return Vec::new();
        }
        let rows = std::slice::from_raw_parts(
            (&raw const (*table).Table).cast(),
            (*table).NumEntries as usize,
        );
        let traffic = rows
            .iter()
            .filter(
                |row: &&windows::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2| {
                    row.OperStatus == IfOperStatusUp
                        && row.InterfaceAndOperStatusFlags._bitfield & (HARDWARE | FILTER)
                            == HARDWARE
                },
            )
            .map(|row| Traffic {
                adapter: row.InterfaceLuid.Value,
                received: row.InOctets,
                sent: row.OutOctets,
            })
            .collect();
        FreeMibTable(table.cast());
        traffic
    }
}

/// Windows' performance counters for the graphics cards and the firmware's temperatures, and the drive Windows is on.
struct Hardware {
    query: PDH_HQUERY,
    engines: Option<PDH_HCOUNTER>,
    zones: Option<PDH_HCOUNTER>,
    /// The graphics cards there are (not Windows' own software one), by the id their counters go by; and the one shown.
    cards: Vec<(u64, String)>,
    shown: Option<u64>,
    /// "C:".
    drive: String,
}

impl Drop for Hardware {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

impl Hardware {
    fn open() -> Self {
        let mut query = PDH_HQUERY::default();
        // By their English names, whatever Windows' language. Where one is not there, no counter.
        let add = |query, path: PCWSTR| unsafe {
            let mut counter = PDH_HCOUNTER::default();
            (PdhAddEnglishCounterW(query, path, 0, &mut counter) == 0).then_some(counter)
        };
        let opened = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } == 0;
        let cards = cards();
        let engines = (opened && !cards.is_empty())
            .then(|| add(query, w!("\\GPU Engine(*)\\Utilization Percentage")))
            .flatten();
        let zones = opened
            .then(|| {
                add(
                    query,
                    w!("\\Thermal Zone Information(*)\\High Precision Temperature"),
                )
            })
            .flatten();
        unsafe { PdhCollectQueryData(query) };
        Self {
            query,
            engines,
            zones,
            cards,
            shown: None,
            drive: std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()),
        }
    }

    /// The graphics card at work and its use, and the processor's temperature.
    fn counters(&mut self, zones: &Mutex<Zones>) -> (Option<(f64, String)>, Option<i32>) {
        unsafe { PdhCollectQueryData(self.query) };
        let uses = self.engines.map(values).unwrap_or_default();
        let mut shares = gpu_shares(uses.iter().map(|(name, value)| (name.as_str(), *value)));
        shares.retain(|(id, _)| self.cards.iter().any(|card| card.0 == *id));
        let card = busiest(&shares, self.shown);
        self.shown = card.map(|(id, _)| id);
        let gpu = card.and_then(|(id, share)| {
            let (_, name) = self.cards.iter().find(|card| card.0 == id)?;
            Some((share, name.clone()))
        });
        // Tenths of a kelvin.
        let warm: Vec<(String, f64)> = self
            .zones
            .map(values)
            .unwrap_or_default()
            .into_iter()
            .map(|(name, value)| (name, value / 10.0 - 273.15))
            .collect();
        let degrees = zones
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .read(&warm);
        (gpu, degrees)
    }

    fn disk(&self) -> Option<Amount> {
        let root = HSTRING::from(format!("{}\\", self.drive));
        let (mut total, mut free) = (0, 0);
        unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut total), Some(&mut free)) }.ok()?;
        Amount::of_free(free, total)
    }
}

/// Each instance of `counter` as last collected: its name and its value.
fn values(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
    let (mut size, mut count) = (0, 0);
    // Whole items, so aligned as they must be; the names lie after them in the same room.
    let mut items: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = Vec::new();
    let mut told = PDH_MORE_DATA;
    // Asked again with the room it said it needs, which may have grown meanwhile.
    for _ in 0..3 {
        told = unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                (!items.is_empty()).then_some(items.as_mut_ptr()),
            )
        };
        if told != PDH_MORE_DATA {
            break;
        }
        let room = (size as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
        items = vec![Default::default(); room];
        size = (room * size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()) as u32;
    }
    if told != 0 {
        return Vec::new();
    }
    items
        .iter()
        .take(count as usize)
        .filter(|item| {
            [PDH_CSTATUS_VALID_DATA, PDH_CSTATUS_NEW_DATA].contains(&item.FmtValue.CStatus)
        })
        .filter_map(|item| unsafe {
            Some((
                item.szName.to_string().ok()?,
                item.FmtValue.Anonymous.doubleValue,
            ))
        })
        .collect()
}

/// The graphics cards Windows draws with, by the id their counters go by.
fn cards() -> Vec<(u64, String)> {
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
    };
    (0..)
        .map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok())
        .filter_map(|adapter| unsafe { adapter.GetDesc1() }.ok())
        .filter(|card| card.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
        .map(|card| {
            let id = u64::from(card.AdapterLuid.HighPart as u32) << 32
                | u64::from(card.AdapterLuid.LowPart);
            let name = String::from_utf16_lossy(&card.Description);
            (id, card_name(name.trim_end_matches('\0')))
        })
        .collect()
}

impl App {
    /// Settings changed (or Isle started): the page on or off, and how its card looks.
    pub(super) fn system_settings(&mut self) {
        let wanted = (self.settings.system_enabled, self.settings.system_card_look);
        let page = &mut self.island.system;
        if (page.on, page.look) != wanted {
            (page.on, page.look) = wanted;
            self.island.changed(&self.graphics, &self.settings);
        }
        self.system_follow();
    }

    /// Reads while the page or its card is on screen, and never otherwise. Looked at after every message, so nothing
    /// that opens, closes or hides the island has to say so.
    pub(super) fn system_follow(&mut self) {
        let shown = self.settings.system_enabled
            && !self.session_locked
            && self.island.shows_data(Kind::System);
        let rest = self.island.page() == Kind::System
            || self.settings.system_card_look == SystemCard::Tiles;
        self.system.run(shown.then_some(rest));
    }

    /// A reading is there: drawn where it shows, by the frames under way if the island moves.
    pub(super) fn system_message(&mut self) {
        let Some(sample) = self.system.take() else {
            return;
        };
        let shown = self.island.shows_data(Kind::System);
        let animate = shown && self.island.animations;
        self.island.system.set(sample, Instant::now(), animate);
        if shown && !self.island.moving() {
            let _ = self.island.draw(&self.graphics);
        }
    }
}
