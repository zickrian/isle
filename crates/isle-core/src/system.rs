// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! The System monitor's sums: what two readings of a computer's counters say of its processor, graphics card,
//! memory, disk and network, and how that is written.

use std::collections::HashMap;

/// Two readings further apart than this (seconds) say nothing of now: the computer slept, or the reader was held up.
const LATE: f64 = 10.0;
/// The lowest rate (bytes a second) the network's graph scales to, so background chatter stays a flat line.
pub const NETWORK_FLOOR: f64 = 64.0 * 1024.0;

/// Whether two readings `seconds` apart give a rate that is true of now.
pub fn steady(seconds: f64) -> bool {
    seconds > 0.0 && seconds <= LATE
}

/// The processors' time since the computer started, idle and in all (the idle with it), in any one unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTimes {
    pub idle: u64,
    pub total: u64,
}

/// The processors' use (0 to 1) between two readings; none when the counters went back or stood still.
pub fn cpu_share(before: CpuTimes, now: CpuTimes) -> Option<f64> {
    let total = now.total.checked_sub(before.total).filter(|&t| t > 0)?;
    let idle = now.idle.checked_sub(before.idle)?;
    Some((1.0 - idle as f64 / total as f64).clamp(0.0, 1.0))
}

/// How much of `total` bytes is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amount {
    pub used: u64,
    pub total: u64,
}

impl Amount {
    /// From what is free of `total`; none of nothing.
    pub fn of_free(free: u64, total: u64) -> Option<Self> {
        (total > 0).then(|| Self {
            used: total.saturating_sub(free),
            total,
        })
    }

    pub fn share(self) -> f64 {
        self.used as f64 / self.total as f64
    }

    /// "7.4 of 15.9 GB": both in the total's unit, said once.
    pub fn words(self) -> String {
        let (name, size) = unit(self.total as f64);
        let [used, total] = [self.used, self.total].map(|bytes| digits(bytes as f64 / size));
        format!("{used} of {total} {name}")
    }
}

/// Each graphics card's use (0 to 1), by its id, from Windows' "GPU Engine" counters: each instance a program's use
/// (%) of one engine ("pid_4716_luid_0x00000000_0x0000C5A8_phys_0_eng_3_engtype_VideoDecode"). A card is as busy as
/// its busiest engine, all programs on it together, as Task Manager has it.
pub fn gpu_shares<'a>(uses: impl Iterator<Item = (&'a str, f64)>) -> Vec<(u64, f64)> {
    let mut engines: HashMap<&str, f64> = HashMap::new();
    for (instance, percent) in uses {
        if let Some(at) = instance.find("luid_")
            && percent.is_finite()
        {
            *engines.entry(&instance[at..]).or_default() += percent.max(0.0);
        }
    }
    let mut cards: Vec<(u64, f64)> = Vec::new();
    for (engine, percent) in engines {
        let Some(id) = card_id(engine) else {
            continue;
        };
        let share = (percent / 100.0).min(1.0);
        match cards.iter_mut().find(|card| card.0 == id) {
            Some(card) => card.1 = card.1.max(share),
            None => cards.push((id, share)),
        }
    }
    cards
}

/// The card's id in an engine's name: "luid_0xHIGH_0xLOW_…".
fn card_id(engine: &str) -> Option<u64> {
    let mut parts = engine.strip_prefix("luid_")?.split('_');
    let mut half = || u64::from_str_radix(parts.next()?.strip_prefix("0x")?, 16).ok();
    Some(half()? << 32 | half()?)
}

/// A graphics card's name as there is room for it: without its maker's and the marks, which model it is comes first.
pub fn card_name(name: &str) -> String {
    let name = name.replace("(R)", "").replace("(TM)", "");
    let words: Vec<&str> = name.split_whitespace().collect();
    match words[..] {
        ["NVIDIA" | "AMD" | "Intel", ref model @ ..] if !model.is_empty() => model.join(" "),
        _ => words.join(" "),
    }
}

/// The card shown of `cards`: the busiest, but the one `shown` last until another is clearly busier, so its name
/// doesn't flicker between two idle ones.
pub fn busiest(cards: &[(u64, f64)], shown: Option<u64>) -> Option<(u64, f64)> {
    let most = cards.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1))?;
    cards
        .iter()
        .copied()
        .find(|&(card, share)| Some(card) == shown && most.1 - share < 0.05)
        .or(Some(most))
}

/// What a network adapter has carried so far (bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Traffic {
    pub adapter: u64,
    pub received: u64,
    pub sent: u64,
}

/// Bytes a second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rate {
    pub received: f64,
    pub sent: f64,
}

/// The network's rate between two readings `seconds` apart, over the adapters in both: one that just came has no
/// start to count from, and one whose count went back (it wrapped, or the adapter started over) is left out of this
/// reading.
pub fn network_rate(before: &[Traffic], now: &[Traffic], seconds: f64) -> Option<Rate> {
    if !steady(seconds) {
        return None;
    }
    let moved: Vec<(u64, u64)> = now
        .iter()
        .filter_map(|now| {
            let was = before.iter().find(|was| was.adapter == now.adapter)?;
            Some((
                now.received.checked_sub(was.received)?,
                now.sent.checked_sub(was.sent)?,
            ))
        })
        .collect();
    (!moved.is_empty()).then(|| Rate {
        received: moved.iter().map(|m| m.0 as f64).sum::<f64>() / seconds,
        sent: moved.iter().map(|m| m.1 as f64).sum::<f64>() / seconds,
    })
}

/// The firmware's temperature zones, watched for one that measures the processor: many boards report a fixed figure
/// in place of a sensor's, so a zone counts once its reading has moved.
#[derive(Debug, Default)]
pub struct Zones {
    /// Each zone's first reading, and whether it has moved since.
    seen: HashMap<String, (f64, bool)>,
}

impl Zones {
    /// The processor's temperature (°C) from `zones` (each its name and °C): the zone named for the processor, else
    /// the only one that measures anything; none where there is no telling.
    pub fn read(&mut self, zones: &[(String, f64)]) -> Option<i32> {
        let mut live = Vec::new();
        for (name, degrees) in zones {
            let (first, moved) = self.seen.entry(name.clone()).or_insert((*degrees, false));
            *moved |= (*degrees - *first).abs() >= 0.1;
            if *moved && (15.0..=115.0).contains(degrees) {
                live.push((name.to_ascii_uppercase(), *degrees));
            }
        }
        live.iter()
            .find(|(name, _)| name.contains("CPU"))
            .or(live.first().filter(|_| live.len() == 1))
            .map(|(_, degrees)| degrees.round() as i32)
    }
}

/// How loaded something is, for its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    Calm,
    Warm,
    Hot,
}

/// The processor's, graphics' or memory's load at `share` (0 to 1).
pub fn load(share: f64) -> Load {
    if share >= 0.9 {
        Load::Hot
    } else if share >= 0.7 {
        Load::Warm
    } else {
        Load::Calm
    }
}

/// A disk's: mostly full is how disks are, so only its last tenth is told.
pub fn disk_load(share: f64) -> Load {
    if share >= 0.95 {
        Load::Hot
    } else if share >= 0.9 {
        Load::Warm
    } else {
        Load::Calm
    }
}

/// A processor's temperature (°C): from 95 it is about to slow itself down.
pub fn heat(degrees: i32) -> Load {
    match degrees {
        95.. => Load::Hot,
        80.. => Load::Warm,
        _ => Load::Calm,
    }
}

/// `share` as "42%".
pub fn percent(share: f64) -> String {
    format!("{:.0}%", share * 100.0)
}

/// `bytes` a second as "1.2 MB/s".
pub fn rate(bytes: f64) -> String {
    let (name, size) = unit(bytes);
    if size == 1.0 {
        format!("{bytes:.0} {name}/s")
    } else {
        format!("{} {name}/s", digits(bytes / size))
    }
}

/// The unit `bytes` is said in, and its size: the next one before a figure of four digits.
fn unit(bytes: f64) -> (&'static str, f64) {
    let mut size = 1.0;
    for name in ["B", "KB", "MB", "GB"] {
        if bytes / size < 999.5 {
            return (name, size);
        }
        size *= 1024.0;
    }
    ("TB", size)
}

/// A figure with a decimal under a hundred.
fn digits(value: f64) -> String {
    if value >= 99.95 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    #[test]
    fn the_processors_use_is_the_time_not_idle_between_two_readings() {
        let at = |idle, total| CpuTimes { idle, total };
        assert_eq!(cpu_share(at(1000, 4000), at(1300, 4400)), Some(0.25));
        assert_eq!(cpu_share(at(0, 100), at(0, 200)), Some(1.0));
        // Idle counted a moment past the rest: none, not less than none.
        assert_eq!(cpu_share(at(0, 0), at(101, 100)), Some(0.0));
        assert_eq!(cpu_share(at(10, 100), at(10, 100)), None);
        assert_eq!(cpu_share(at(10, 100), at(5, 200)), None);
        assert_eq!(cpu_share(at(10, 100), at(20, 50)), None);
    }

    #[test]
    fn readings_across_a_sleep_give_no_rate() {
        assert!(steady(0.5) && steady(2.0) && steady(10.0));
        assert!(!steady(0.0) && !steady(-1.0) && !steady(10.1) && !steady(f64::NAN));
        let at = |received| {
            [Traffic {
                adapter: 1,
                received,
                sent: 0,
            }]
        };
        assert_eq!(network_rate(&at(0), &at(1 << 20), 3600.0), None);
    }

    #[test]
    fn a_card_is_as_busy_as_its_busiest_engine_over_all_programs() {
        let engine = |pid, card, engine| format!("pid_{pid}_luid_{card}_phys_0_eng_{engine}");
        let (one, two) = ("0x00000000_0x0000C5A8", "0x00000001_0x00000002");
        let uses = [
            (engine(4, one, "0_engtype_3D"), 20.0),
            (engine(9, one, "0_engtype_3D"), 15.0),
            // Two copy engines: neither is as busy as both together.
            (engine(9, one, "1_engtype_Copy"), 30.0),
            (engine(9, one, "2_engtype_Copy"), 30.0),
            (engine(9, two, "0_engtype_3D"), 70.0),
            (engine(11, two, "0_engtype_3D"), 60.0),
            ("_Total".into(), 99.0),
            ("pid_1_luid_nonsense".into(), 99.0),
        ];
        let mut cards = gpu_shares(uses.iter().map(|(name, use_)| (name.as_str(), *use_)));
        cards.sort_by_key(|card| card.0);
        assert_eq!(cards, [(0xC5A8, 0.35), (1 << 32 | 2, 1.0)]);
        assert_eq!(gpu_shares(std::iter::empty()), []);
    }

    #[test]
    fn the_card_shown_changes_only_for_one_clearly_busier() {
        assert_eq!(busiest(&[], None), None);
        assert_eq!(busiest(&[(1, 0.02), (2, 0.03)], None), Some((2, 0.03)));
        assert_eq!(busiest(&[(1, 0.02), (2, 0.03)], Some(1)), Some((1, 0.02)));
        assert_eq!(busiest(&[(1, 0.02), (2, 0.6)], Some(1)), Some((2, 0.6)));
        assert_eq!(busiest(&[(2, 0.1)], Some(1)), Some((2, 0.1)));
    }

    #[test]
    fn a_card_is_named_by_its_model() {
        assert_eq!(
            [
                "NVIDIA GeForce RTX 4070 Laptop GPU",
                "AMD Radeon(TM) Graphics",
                "Intel(R) Iris(R) Xe Graphics",
                "AMD",
                "Virtio GPU",
            ]
            .map(card_name),
            [
                "GeForce RTX 4070 Laptop GPU",
                "Radeon Graphics",
                "Iris Xe Graphics",
                "AMD",
                "Virtio GPU",
            ]
        );
    }

    #[test]
    fn the_networks_rate_is_over_the_adapters_in_both_readings() {
        let at = |adapter, received, sent| Traffic {
            adapter,
            received,
            sent,
        };
        let before = [at(1, 1000, 100), at(2, 5000, 5000)];
        // One wrapped or started over, one new: only the first counts.
        let now = [at(1, 5000, 300), at(2, 10, 6000), at(3, 1 << 40, 1 << 40)];
        let rate = Rate {
            received: 2000.0,
            sent: 100.0,
        };
        assert_eq!(network_rate(&before, &now, 2.0), Some(rate));
        assert_eq!(network_rate(&before, &[at(3, 9, 9)], 2.0), None);
        assert_eq!(network_rate(&before, &[], 2.0), None);
    }

    #[test]
    fn a_temperature_counts_once_its_zone_has_moved_and_is_the_processors() {
        let mut zones = Zones::default();
        let mut read = |list: &[(&str, f64)]| {
            zones.read(
                &list
                    .iter()
                    .map(|&(name, degrees)| (name.to_owned(), degrees))
                    .collect::<Vec<_>>(),
            )
        };
        // A board's fixed figure is never a temperature.
        assert_eq!(read(&[("TZ00", 27.85)]), None);
        assert_eq!(read(&[("TZ00", 27.85)]), None);
        assert_eq!(read(&[("TZ00", 28.85)]), Some(29));
        // Two that move, neither named for the processor: no telling which.
        read(&[("TZ00", 28.85), ("TZ01", 40.0)]);
        assert_eq!(read(&[("TZ00", 28.85), ("TZ01", 41.0)]), None);
        read(&[("CPUZ", 50.0)]);
        assert_eq!(read(&[("TZ00", 28.85), ("CPUZ", 51.4)]), Some(51));
        assert_eq!(read(&[("CPUZ", 3000.0)]), None);
        assert_eq!(read(&[]), None);
    }

    #[test]
    fn loads_and_heat_have_their_colours() {
        use Load::{Calm, Hot, Warm};
        assert_eq!(
            [0.0, 0.69, 0.7, 0.89, 0.9].map(load),
            [Calm, Calm, Warm, Warm, Hot]
        );
        assert_eq!([0.75, 0.9, 0.95].map(disk_load), [Calm, Warm, Hot]);
        assert_eq!([48, 80, 95].map(heat), [Calm, Warm, Hot]);
    }

    #[test]
    fn figures_never_take_four_digits() {
        assert_eq!([0.0, 0.426, 1.0].map(percent), ["0%", "43%", "100%"]);
        assert_eq!(
            [0.0, 999.0, 1000.0, 1.25 * 1024.0 * 1024.0, 99.97 * 1024.0].map(rate),
            ["0 B/s", "999 B/s", "1.0 KB/s", "1.2 MB/s", "100 KB/s"]
        );
        let memory = Amount::of_free(8 * GB, 16 * GB).unwrap();
        assert_eq!(memory.words(), "8.0 of 16.0 GB");
        assert_eq!(memory.share(), 0.5);
        let disk = |used, total| Amount { used, total }.words();
        assert_eq!(disk(356 * GB, 476 * GB), "356 of 476 GB");
        assert_eq!(disk(512 * GB, 2048 * GB), "0.5 of 2.0 TB");
        assert_eq!(Amount::of_free(0, 0), None);
        // More free than there is (a quota): none used, not less.
        assert_eq!(Amount::of_free(9, 8).unwrap().used, 0);
    }
}
