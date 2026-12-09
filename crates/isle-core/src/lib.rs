// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Platform-independent core of Isle: no D-Bus, GTK or network, so every rule that decides
//! what the island shows can be unit tested in isolation.

pub mod agents;
pub mod app_usage;
pub mod battery;
pub mod calendar;
pub mod clipboard;
pub mod lrc;
pub mod pomodoro;
pub mod release;
pub mod reminders;
pub mod shelf;
pub mod speech;
pub mod todo;
pub mod track;
pub mod voice;

pub const SHARE_PAGE_HTML: &str = include_str!("share_page.html");

#[cfg(test)]
mod property_tests {
    use super::*;

    fn next_u64(state: &mut u64) -> u64 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *state
    }

    #[test]
    fn share_page_html_preserves_nonce_and_structure() {
        assert!(
            SHARE_PAGE_HTML.contains("<!DOCTYPE html>")
                || SHARE_PAGE_HTML.contains("<!doctype html>")
        );
        assert!(SHARE_PAGE_HTML.contains("{{NONCE}}"));
        assert!(SHARE_PAGE_HTML.contains("</html>"));
    }

    #[test]
    fn property_pomodoro_ticks_never_underflow_or_panic() {
        let mut rng = 0x151E_0001_u64;
        for _ in 0..200 {
            let work = ((next_u64(&mut rng) % 90) + 1) as u32;
            let short = ((next_u64(&mut rng) % 30) + 1) as u32;
            let long = ((next_u64(&mut rng) % 45) + 1) as u32;
            let rounds = ((next_u64(&mut rng) % 8) + 1) as u32;
            let mut p = pomodoro::Pomodoro::new(pomodoro::PomodoroConfig {
                focus_minutes: work,
                short_break_minutes: short,
                long_break_minutes: long,
                sessions_before_long_break: rounds,
                auto_start_breaks: (next_u64(&mut rng) & 1) == 1,
                auto_start_focus: (next_u64(&mut rng) & 1) == 1,
            });
            let mut now = 1_000_000_i64;
            p.start(now);
            for _ in 0..25 {
                let step = ((next_u64(&mut rng) % 600_000) + 1) as i64;
                now += step;
                let _ = p.tick(now);
                let view = p.view(now);
                assert!(view.remaining_ms >= 0);
            }
        }
    }

    #[test]
    fn property_lrc_parser_monotonic_timestamps_on_arbitrary_input() {
        let mut rng = 0x151E_0002_u64;
        for _ in 0..200 {
            let lines_n = (next_u64(&mut rng) % 20) + 1;
            let mut doc = String::new();
            for _ in 0..lines_n {
                let m = next_u64(&mut rng) % 10;
                let s = next_u64(&mut rng) % 60;
                let cs = next_u64(&mut rng) % 100;
                doc.push_str(&format!("[{m:02}:{s:02}.{cs:02}] line\n"));
            }
            let parsed = lrc::parse(&doc);
            for pair in parsed.windows(2) {
                assert!(pair[0].time_ms <= pair[1].time_ms);
            }
        }
    }

    #[test]
    fn property_clipboard_history_respects_capacity_and_roundtrips_json() {
        let mut rng = 0x151E_0003_u64;
        let mut hist = clipboard::ClipboardHistory::default();
        for i in 0..100_i64 {
            let text = format!("clip-{}", next_u64(&mut rng) % 40);
            if let Ok(clip) = clipboard::Clip::from_text(&text) {
                hist.add(clip, "test.app", 1000 + i * 10);
            }
            assert!(hist.items().len() <= 50);
        }
        let json = serde_json::to_string(&hist).expect("serialize");
        let restored: clipboard::ClipboardHistory =
            serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored.items().len(), hist.items().len());
    }
}
