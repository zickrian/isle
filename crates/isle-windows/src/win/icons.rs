// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::{ID2D1DeviceContext5, ID2D1SvgDocument};

use super::paint;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        /// Every icon the island draws, by its file's name.
        static FILES: &[(&str, &str)] = &[
            $(($name, include_str!(concat!("../../../../gnome-extension/icons/", $name, ".svg")))),*
        ];
    };
}

icons![
    "isle-home",
    "isle-home-fill",
    "isle-music",
    "isle-music-fill",
    "isle-bell",
    "isle-bell-fill",
    "isle-timer",
    "isle-timer-fill",
    "isle-timer-symbolic",
    "isle-tasks",
    "isle-tasks-fill",
    "isle-shelf",
    "isle-shelf-fill",
    "isle-calendar",
    "isle-calendar-fill",
    "isle-calendar-check",
    "isle-apps",
    "isle-apps-fill",
    "isle-headphones",
    "isle-headphones-fill",
    "isle-gauge",
    "isle-gauge-fill",
    "isle-laptop-fill",
    "isle-cpu",
    "isle-gpu",
    "isle-memory",
    "isle-disk",
    "isle-lyrics",
    "isle-lyrics-fill",
    "isle-output",
    "isle-output-fill",
    "isle-settings",
    "isle-capture",
    "isle-play-symbolic",
    "isle-pause-symbolic",
    "isle-backward-symbolic",
    "isle-forward-symbolic",
    "isle-reset",
    "isle-plus-symbolic",
    "isle-minus-symbolic",
    "isle-close-symbolic",
    "isle-check-symbolic",
    "isle-chevron-left-symbolic",
    "isle-chevron-right-symbolic",
    "isle-chevron-down-symbolic",
    "isle-chevron-up-symbolic",
    "isle-trash",
    "isle-edit-symbolic",
    "isle-clock-symbolic",
    "isle-info-symbolic",
    "isle-warning-symbolic",
    "isle-battery-symbolic",
    "isle-battery-low-symbolic",
    "isle-bolt",
    "isle-moon",
    "isle-bell-off",
    "isle-bell-off-fill",
    "isle-file",
    "isle-image",
    "isle-open-symbolic",
    "isle-pin",
    "isle-pin-fill",
    "isle-mic-symbolic",
    "isle-mic-off-symbolic",
    "isle-phone",
    "isle-phone-fill",
    "isle-phone-symbolic",
    "isle-video-symbolic",
    "isle-speaker-device-symbolic",
    "isle-bluetooth-symbolic",
    "isle-smartphone-symbolic",
    "isle-laptop-symbolic",
    "isle-mouse-symbolic",
    "isle-keyboard-symbolic",
    "isle-gamepad-symbolic",
    "isle-headphones-symbolic",
    "isle-sparkle-symbolic",
    "isle-send-symbolic",
    "isle-stop-symbolic",
    "isle-update-symbolic",
    "isle-globe",
    "isle-sun-symbolic",
    "isle-sunset-symbolic",
    "isle-tablet-symbolic",
    "isle-speaker-2-symbolic",
    "isle-display-symbolic",
    "isle-wifi-symbolic",
    "isle-claude",
    "isle-openai",
    "isle-agy",
    "isle-speaker-0-symbolic",
    "isle-speaker-1-symbolic",
    "isle-speaker-3-symbolic",
    "isle-speaker-off-symbolic",
    "isle-speaker-wave-1-symbolic",
    "isle-speaker-wave-2-symbolic",
    "isle-speaker-wave-3-symbolic",
    "isle-capslock-symbolic",
    "isle-wifi-off-symbolic",
    "isle-wifi-symbolic",
    "isle-save-symbolic",
    "isle-text",
    "isle-link",
    "isle-search",
    "isle-clipboard",
];

/// The icons drawn here rather than from a file the extension ships: Settings' sections' own, in colour as
/// Windows 11's Settings has one for each.
static UNMASKED: &[(&str, &str)] = &[
    // Settings' sections, in colour, as Windows 11's Settings has its own: Isle's, drawn here.
    (
        "isle-nav-island",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 48 48"><defs><linearGradient id="f" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#A7B0BA"/><stop offset="1" stop-color="#5D6670"/></linearGradient><linearGradient id="s" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#6CC4FF"/><stop offset="1" stop-color="#1D6FE0"/></linearGradient></defs><rect x="3" y="7" width="42" height="29" rx="5" fill="url(#f)"/><rect x="5.5" y="9.5" width="37" height="24" rx="3" fill="url(#s)"/><path d="M18 9.5H30V12.5A3.5 3.5 0 0 1 26.5 16H21.5A3.5 3.5 0 0 1 18 12.5Z" fill="#0C1117"/><path d="M5.5 26L16 19L26 25L33 21L42.5 27V30.5A3 3 0 0 1 39.5 33.5H8.5A3 3 0 0 1 5.5 30.5Z" fill="#ffffff" fill-opacity="0.18"/><rect x="20" y="36" width="8" height="4.5" fill="#6E7782"/><rect x="13" y="40" width="22" height="3.5" rx="1.75" fill="#8A939E"/></svg>"##,
    ),
    (
        "isle-nav-bar",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 48 48"><defs><linearGradient id="w" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#9B8CFF"/><stop offset="1" stop-color="#5A45D6"/></linearGradient></defs><rect x="4" y="6" width="40" height="36" rx="7" fill="url(#w)"/><rect x="8" y="10" width="32" height="6" rx="3" fill="#FFFFFF" fill-opacity="0.9"/><rect x="19" y="11.5" width="10" height="3" rx="1.5" fill="#2B2170"/></svg>"##,
    ),
    // Wi-Fi with only the arcs its signal reaches (the extension's sign, cut short): over the whole sign, faint.
    (
        "isle-wifi-0-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#ffffff" fill-rule="evenodd" d="M9.08 14.06C9.08 14.66 8.6 15.14 8 15.14C7.4 15.14 6.92 14.66 6.92 14.06C6.92 13.46 7.4 12.98 8 12.98C8.6 12.98 9.08 13.46 9.08 14.06Z"/></svg>"##,
    ),
    (
        "isle-wifi-1-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#ffffff" fill-rule="evenodd" d="M5.29 10.84Q8 8.56 10.7 10.84Q11.28 11.32 10.79 11.89Q10.31 12.47 9.74 11.98Q7.99 10.52 6.25 11.98Q5.97 12.23 5.7 12.2Q5.44 12.18 5.2 11.89Q4.71 11.32 5.29 10.84ZM9.08 14.06C9.08 14.66 8.6 15.14 8 15.14C7.4 15.14 6.92 14.66 6.92 14.06C6.92 13.46 7.4 12.98 8 12.98C8.6 12.98 9.08 13.46 9.08 14.06Z"/></svg>"##,
    ),
    (
        "isle-wifi-2-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path fill="#ffffff" fill-rule="evenodd" d="M3.2 8.34Q7.99 4.31 12.79 8.34Q13.37 8.82 12.88 9.39Q12.4 9.97 11.83 9.48Q7.99 6.27 4.16 9.48Q3.59 9.97 3.11 9.39Q2.86 9.11 2.89 8.84Q2.91 8.58 3.2 8.34ZM5.29 10.84Q8 8.56 10.7 10.84Q11.28 11.32 10.79 11.89Q10.31 12.47 9.74 11.98Q7.99 10.52 6.25 11.98Q5.97 12.23 5.7 12.2Q5.44 12.18 5.2 11.89Q4.71 11.32 5.29 10.84ZM9.08 14.06C9.08 14.66 8.6 15.14 8 15.14C7.4 15.14 6.92 14.66 6.92 14.06C6.92 13.46 7.4 12.98 8 12.98C8.6 12.98 9.08 13.46 9.08 14.06Z"/></svg>"##,
    ),
    // A wired network, in the icons' own line style (the extension ships none: GNOME's bar has its own).
    (
        "isle-ethernet-symbolic",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#ffffff" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="5.5" y="2" width="5" height="4" rx="1"/><rect x="1.5" y="10.5" width="4" height="3.5" rx="1"/><rect x="10.5" y="10.5" width="4" height="3.5" rx="1"/><path d="M8 6v2.25M3.5 10.5V8.25h9v2.25"/></svg>"##,
    ),
    (
        "isle-workspaces",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#ffffff" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="1.75" y="2.25" width="6" height="11.5" rx="1.5"/><rect x="9.75" y="2.25" width="4.5" height="5" rx="1.5"/><rect x="9.75" y="8.75" width="4.5" height="5" rx="1.5"/></svg>"##,
    ),
    (
        "isle-workspaces-fill",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="#ffffff"><rect x="1.5" y="2" width="6.5" height="12" rx="1.8"/><rect x="9.5" y="2" width="5" height="5.25" rx="1.6"/><rect x="9.5" y="8.75" width="5" height="5.25" rx="1.6"/></svg>"##,
    ),
    (
        "isle-layout-split",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#ffffff" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><rect x="1.8" y="3" width="12.4" height="10" rx="1.5"/><path d="M8 3v10"/></svg>"##,
    ),
    (
        "isle-layout-grid",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#ffffff" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><rect x="1.8" y="3" width="12.4" height="10" rx="1.5"/><path d="M8 3v10M1.8 8h12.4"/></svg>"##,
    ),
    (
        "isle-layout-max",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#ffffff" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><rect x="1.8" y="3" width="12.4" height="10" rx="1.5"/></svg>"##,
    ),
    (
        "isle-layout-custom",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#ffffff" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><rect x="1.8" y="3" width="7.2" height="6.2" rx="1.2"/><rect x="6.8" y="6.8" width="7.4" height="6.2" rx="1.2"/></svg>"##,
    ),
    (
        "isle-code",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#ffffff" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5.5 4.5L2 8l3.5 3.5M10.5 4.5L14 8l-3.5 3.5M9 3l-2 10"/></svg>"##,
    ),
    (
        "isle-more",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="#ffffff"><circle cx="3.5" cy="8" r="1.2"/><circle cx="8" cy="8" r="1.2"/><circle cx="12.5" cy="8" r="1.2"/></svg>"##,
    ),
    (
        "isle-folder",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="#ffffff" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M2 4.5A1.5 1.5 0 0 1 3.5 3h3l1.4 1.6h4.6A1.5 1.5 0 0 1 14 6.1v5.4a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5v-7z"/></svg>"##,
    ),
    (
        "isle-nav-pages",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 48 48"><defs><linearGradient id="a" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#6CC4FF"/><stop offset="1" stop-color="#2A78E4"/></linearGradient><linearGradient id="b" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#C39BFF"/><stop offset="1" stop-color="#7B4BE6"/></linearGradient><linearGradient id="c" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#7FE3A0"/><stop offset="1" stop-color="#24A85A"/></linearGradient><linearGradient id="d" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#FFC56B"/><stop offset="1" stop-color="#F0832A"/></linearGradient></defs><rect x="5" y="5" width="17" height="17" rx="5" fill="url(#a)"/><rect x="26" y="5" width="17" height="17" rx="5" fill="url(#b)"/><rect x="5" y="26" width="17" height="17" rx="5" fill="url(#c)"/><rect x="26" y="26" width="17" height="17" rx="5" fill="url(#d)"/></svg>"##,
    ),
    (
        "isle-nav-calendar",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 48 48"><defs><linearGradient id="r" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FF7A6E"/><stop offset="1" stop-color="#E23B33"/></linearGradient><linearGradient id="p" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#DDE3EA"/></linearGradient></defs><rect x="5" y="9" width="38" height="34" rx="6" fill="url(#p)"/><path d="M5 15A6 6 0 0 1 11 9H37A6 6 0 0 1 43 15V19H5Z" fill="url(#r)"/><rect x="14" y="5" width="4" height="9" rx="2" fill="#6E7782"/><rect x="30" y="5" width="4" height="9" rx="2" fill="#6E7782"/><rect x="11" y="24" width="6" height="5" rx="1.5" fill="#B9C2CC"/><rect x="21" y="24" width="6" height="5" rx="1.5" fill="#B9C2CC"/><rect x="31" y="24" width="6" height="5" rx="1.5" fill="#E23B33"/><rect x="11" y="32" width="6" height="5" rx="1.5" fill="#B9C2CC"/><rect x="21" y="32" width="6" height="5" rx="1.5" fill="#B9C2CC"/><rect x="31" y="32" width="6" height="5" rx="1.5" fill="#B9C2CC"/></svg>"##,
    ),
    (
        "isle-nav-alerts",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 48 48"><defs><linearGradient id="y" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFD966"/><stop offset="1" stop-color="#F59E0B"/></linearGradient><linearGradient id="k" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#F2A33A"/><stop offset="1" stop-color="#C86A10"/></linearGradient></defs><path d="M24 5C16.3 5 11.5 11 11.5 18.3V25.6L8 31.6A2.1 2.1 0 0 0 9.8 34.8H38.2A2.1 2.1 0 0 0 40 31.6L36.5 25.6V18.3C36.5 11 31.7 5 24 5Z" fill="url(#y)"/><path d="M18.5 37.5A5.5 5.5 0 0 0 29.5 37.5Z" fill="url(#k)"/><path d="M16 17.5C16.6 13.6 19.3 10.6 23 10" stroke="#FFFFFF" stroke-opacity="0.55" stroke-width="2.4" stroke-linecap="round" fill="none"/></svg>"##,
    ),
    (
        "isle-nav-usage",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 48 48"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#2FBF71"/><stop offset="0.6" stop-color="#F5C542"/><stop offset="1" stop-color="#F0533F"/></linearGradient><linearGradient id="d" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#D3DAE2"/></linearGradient></defs><circle cx="24" cy="26" r="19" fill="url(#d)"/><path d="M11 32A13.5 13.5 0 0 1 37 32" stroke="url(#g)" stroke-width="5" stroke-linecap="round" fill="none"/><path d="M24 31L31.5 20.5" stroke="#3A4450" stroke-width="3" stroke-linecap="round"/><circle cx="24" cy="31" r="3.4" fill="#3A4450"/></svg>"##,
    ),
    (
        "isle-nav-assistant",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 48 48"><defs><linearGradient id="p" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#C7A4FF"/><stop offset="0.55" stop-color="#7C5CFF"/><stop offset="1" stop-color="#3E8BFF"/></linearGradient><linearGradient id="q" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#9FE7FF"/><stop offset="1" stop-color="#3E8BFF"/></linearGradient></defs><path d="M21 4C22.2 13.4 26.6 17.8 36 19C26.6 20.2 22.2 24.6 21 34C19.8 24.6 15.4 20.2 6 19C15.4 17.8 19.8 13.4 21 4Z" fill="url(#p)"/><path d="M36 27C36.7 31.3 38.7 33.3 43 34C38.7 34.7 36.7 36.7 36 41C35.3 36.7 33.3 34.7 29 34C33.3 33.3 35.3 31.3 36 27Z" fill="url(#q)"/></svg>"##,
    ),
    (
        "isle-nav-about",
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 48 48"><defs><linearGradient id="b" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#8FD3FF"/><stop offset="1" stop-color="#2468D6"/></linearGradient></defs><circle cx="24" cy="24" r="19" fill="url(#b)"/><circle cx="24" cy="15" r="3" fill="#FFFFFF"/><rect x="21.5" y="20.5" width="5" height="15" rx="2.5" fill="#FFFFFF"/></svg>"##,
    ),
];

/// `name`'s SVG as Direct2D draws it.
fn file(name: &str) -> Option<&'static str> {
    UNMASKED
        .iter()
        .chain(FILES)
        .find(|(file, _)| *file == name)
        .map(|(_, svg)| *svg)
}

/// The AI plans' logos (pages/usage.js's LOGOS), drawn in their own colours, as GNOME shows them.
const LOGOS: [&str; 3] = ["isle-claude", "isle-openai", "isle-agy"];

/// A logo as Direct2D's SVG can draw it: made 16 units square (its viewBox keeps it whole), and what it masks or
/// blurs left out, Direct2D's SVG having neither: Antigravity's mark is then its shape in its own blue.
fn drawable(svg: &str) -> String {
    let mut svg = svg.to_owned();
    if let Some(start) = svg.find("<svg")
        && let Some(length) = svg[start..].find('>')
    {
        let mut tag = svg[start..start + length].to_owned();
        for name in [" width=\"", " height=\""] {
            if let Some(at) = tag.find(name)
                && let Some(end) = tag[at + name.len()..].find('"')
            {
                tag.replace_range(at + name.len()..at + name.len() + end, "16");
            }
        }
        svg.replace_range(start..start + length, &tag);
    }
    for (open, close) in [("<mask", "</mask>"), ("<defs", "</defs>")] {
        while let Some(at) = svg.find(open) {
            let Some(length) = svg[at..].find(close) else {
                break;
            };
            svg.replace_range(at..at + length + close.len(), "");
        }
    }
    // A masked group, with every group inside it.
    while let Some(at) = svg.find("<g mask=") {
        let mut depth = 0;
        let mut end = None;
        let mut i = at;
        while i < svg.len() {
            let rest = &svg[i..];
            if rest.starts_with("</g>") {
                depth -= 1;
                if depth == 0 {
                    end = Some(i + 4);
                    break;
                }
                i += 4;
            } else if rest.starts_with("<g ") || rest.starts_with("<g>") {
                depth += 1;
                i += 2;
            } else {
                i += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
        match end {
            Some(end) => svg.replace_range(at..end, ""),
            None => break,
        }
    }
    svg
}

/// The documents read so far, on the island's device.
#[derive(Default)]
pub struct Icons {
    read: RefCell<HashMap<&'static str, ID2D1SvgDocument>>,
    /// Those drawn in a colour of their own (a green timer, a red warning), by name and colour.
    colored: RefCell<HashMap<(&'static str, u32), ID2D1SvgDocument>>,
}

/// The coloured documents kept at most: the colours are a few (the timer's phases, a call's green and red, the
/// alerts' tones), but nothing keeps growing unseen.
const MOST_COLORED: usize = 64;

impl Icons {
    /// The documents dropped: the device they were read on is gone (graphics.rs's `recover`).
    pub fn forget(&self) {
        self.read.borrow_mut().clear();
        self.colored.borrow_mut().clear();
    }

    /// `name`'s document (its file's name without ".svg"), read on first use.
    pub fn get(
        &self,
        context: &ID2D1DeviceContext5,
        name: &'static str,
    ) -> Option<ID2D1SvgDocument> {
        if let Some(document) = self.read.borrow().get(name) {
            return Some(document.clone());
        }
        let svg = file(name)?;
        // Settings' sections' own icons, in colour: as they are, their gradients and all.
        let svg = if name.starts_with("isle-nav-") {
            svg.to_owned()
        } else if LOGOS.contains(&name) {
            drawable(svg)
        } else {
            paint::white_svg(svg)
        };
        let document = paint::icon(context, &svg, 16.0).ok()?;
        self.read.borrow_mut().insert(name, document.clone());
        Some(document)
    }

    /// Draws `name` `size` pixels square with its top left at (`x`, `y`), at `opacity`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        context: &ID2D1DeviceContext5,
        name: &'static str,
        x: f64,
        y: f64,
        size: f64,
        opacity: f64,
    ) {
        // On the island under a contrast theme, its white lines in the theme's text colour.
        let white = !name.starts_with("isle-nav-") && !LOGOS.contains(&name);
        if white && paint::shown(paint::WHITE) != paint::WHITE {
            self.draw_colored(context, name, x, y, size, opacity, [1.0; 3]);
            return;
        }
        if let Some(icon) = self.get(context, name) {
            paint::draw_icon(context, &icon, x, y, size, opacity);
        }
    }

    /// Draws `name` in `rgb` (its file's white lines in that colour).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_colored(
        &self,
        context: &ID2D1DeviceContext5,
        name: &'static str,
        x: f64,
        y: f64,
        size: f64,
        opacity: f64,
        rgb: [f64; 3],
    ) {
        let shown = paint::shown(paint::color(rgb[0], rgb[1], rgb[2], 1.0));
        let rgb = [shown.r, shown.g, shown.b].map(f64::from);
        let [r, g, b] = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u32);
        let key = (name, r << 16 | g << 8 | b);
        let kept = self.colored.borrow().get(&key).cloned();
        let document = kept.or_else(|| {
            let svg = paint::white_svg(file(name)?).replace("#ffffff", &format!("#{:06x}", key.1));
            let document = paint::icon(context, &svg, 16.0).ok()?;
            let mut colored = self.colored.borrow_mut();
            if colored.len() >= MOST_COLORED {
                colored.clear();
            }
            colored.insert(key, document.clone());
            Some(document)
        });
        if let Some(document) = document {
            paint::draw_icon(context, &document, x, y, size, opacity);
        }
    }
}
