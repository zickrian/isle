// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// How large GNOME's Text Size makes the island (#92), kept apart so tests run it anywhere (tests/).

/** Room left clear each side of the open island at its widest, and the share of a display's height it may take. */
const SIDE_ROOM = 16;
const HEIGHT_SHARE = 0.75;
/** The open island at its usual width takes at most this share of a display's width: on a display narrow in logical
 * pixels (1920 × 1080 at 175% or 200%, 960 wide) it would take two thirds. Never smaller than LEAST for that. */
const WIDTH_SHARE = 0.5;
const LEAST = 0.8;

/** How many times its CSS sizes the island is drawn (`displays`: [width, height] in logical px): GNOME's Text Size
 * `text`, no larger than lets the open island at its widest and tallest (`widest`, `tallest`, CSS px) fit every display;
 * and on a display too narrow for it at its usual width (`usual`), as much smaller as keeps that to half the display's
 * width, to LEAST. Exactly 1 on every usual display at the usual size. */
export function textZoom(text, displays, {widest, tallest, usual}) {
    const least = (measure, room) => Math.min(...displays.map(display => room(display) / measure));
    const fits = least(1, ([width, height]) => Math.min((width - 2 * SIDE_ROOM) / widest, height * HEIGHT_SHARE / tallest));
    const share = least(usual, ([width]) => width * WIDTH_SHARE);
    let zoom = text > 0 ? text : 1;
    if (zoom > 1)
        zoom = Math.max(1, Math.min(zoom, fits));
    if (share < 1)
        zoom = Math.min(zoom, Math.max(LEAST, share));
    // To the hundredth below: rounded up, the island at its widest could pass the display by a pixel or two.
    return Math.floor(zoom * 100 + 1e-6) / 100;
}

/** The open island's header at the usual size (CSS px), measured on GNOME 50 with Inter: each tab (icon, pill and the
 * room between), the longest name a tab says while open ("Notifications"), the status at its fullest that stays
 * (music bars, the timer's ring, the assistant's sparkle, date, time and gear), the capture button with its spacing
 * (Settings → Look → Capture button), and the header's edges and gap. */
const HEADER = {tab: 38.5, name: 97, status: 215, capture: 33, edges: 56};
/** How wide the header is with `tabs` tabs (CSS px), the capture button if `capture`, and without the open tab's name
 * (Settings → Icon-only tabs: the tabs as ever, the name alone gone) if `iconOnly`: with every page on and a call, it
 * is the open island's widest part, wider than the lyrics. */
export function headerWidth(tabs, capture = false, iconOnly = false) {
    const named = tabs * HEADER.tab + (iconOnly ? 0 : HEADER.name);
    return Math.ceil(named + HEADER.status + (capture ? HEADER.capture : 0) + HEADER.edges);
}

/** `css` with every px length outside its comments `zoom` times as large, to the hundredth of a pixel. */
export function zoomedStylesheet(css, zoom) {
    return css.split(/(\/\*[\s\S]*?\*\/)/).map((part, i) => i % 2 ? part
        : part.replace(/(^|[^\w.#-])(-?\d*\.?\d+)px\b/g, (_, lead, n) => `${lead}${+(n * zoom).toFixed(2)}px`)).join('');
}
