// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// What the island does with GNOME's top bar inside it (Settings → Top bar in the island), with nothing of GNOME
// Shell's: the sums and choices behind panelHost.js and barPins.js.

const MODES = ['strip', 'full'];
/** The least the pointer rests on the pinned icons before the bar opens (ms): time to press one, or turn the wheel. */
const ICONS_REST_MS = 700;
/** `bar-notification-icons`: as many as keep the closed island even. */
export const AS_WIDE = -1;
/** Ids many apps share (one toolkit's default), so they tell no app from another. */
const SHARED_TRAY_ID = /^(chrome_status_icon|electron|tray|indicator|status[-_ ]?icon)/i;
/** Bar items GNOME has a name of its own for, as Isle names them. */
const SYSTEM_ROLES = {keyboard: 'keyboard', a11y: 'accessibility', activities: 'activities'};
const SYSTEM_LABELS = {keyboard: 'Keyboard layout', a11y: 'Accessibility', activities: 'Activities'};
/** Items not offered to pin: the clock is the island's own, the system menu's parts are offered one by one, and the
 * recording signs come and go by themselves (the closed island shows its own). */
const NOT_OFFERED = ['dateMenu', 'quickSettings', 'isle-clock', 'isle-notch-clock', 'screenRecording', 'screenSharing', 'dwellClick'];

/** The design in use from its setting, or null for GNOME's bar left where it is (anything unknown included). */
export function hostMode(setting) {
    return MODES.includes(setting) ? setting : null;
}

/** Whether the bar may be taken into the island: only from GNOME's own place for it (another extension's panel keeps
 * it), never on the lock screen, nor again once it was `refused` (taken away, or taking it failed). */
export function canHost({mode, inPlace, locked, refused}) {
    return mode !== null && inPlace && !locked && !refused;
}

/** How wide the strip is for sides `left` and `right` px wide round a `centre`, in a display leaving `most`: both sides
 * as wide as the wider, so the centre is in the middle, or as near it as the display lets it. With one side empty (the
 * workspaces off) there is nothing to balance: only as wide as the rest. */
export function stripWidth({left, centre, right, most}) {
    return Math.min(most, left && right ? 2 * Math.max(left, right) + centre : left + centre + right);
}

/** How to lay GNOME's bar out in a strip `width` px wide with nothing cut. GNOME gives each side at most half of what
 * its centre leaves, so an uneven bar is made wider than the strip (`width` from `x`) and its sides are drawn back in by
 * `leftShift` and `rightShift`. `offset` is how far GNOME moves the centre for a dock at one side. All as seen on
 * screen: in a right-to-left session `left` is the bar's right box. */
export function barPlaces({left, centre, right, width, offset = 0}) {
    // Not enough even packed: GNOME's own way of sharing it out.
    if (left + centre + right > width)
        return {x: 0, width, leftShift: 0, rightShift: 0};
    const side = Math.max(Math.ceil((width - centre) / 2), left, right);
    const bar = 2 * side + centre - offset;
    // The centre takes an empty side's end, or it would leave half the strip blank.
    const wanted = left && right ? Math.floor((width - centre) / 2) : (right ? 0 : width);
    const middle = Math.min(Math.max(wanted, left), width - right - centre);
    const x = middle - side;
    return {x, width: bar, leftShift: 0 - x, rightShift: width - bar - x};
}

/** How long the pointer rests on the closed island before it opens, from the setting `delay` (ms): longer `overIcons`. */
export function restBeforeOpening({delay, overIcons}) {
    return overIcons ? Math.max(delay, ICONS_REST_MS) : delay;
}

/** How long the pointer stays at the island's top edge before GNOME's bar takes the header's place, from the setting
 * `hold` (ms), or null for not at all: not `atEdge`, with the bar there already, or with a button down (a drag). An
 * island opened by a pointer already there (`opened`) takes twice as long, as it went there for the island. */
export function edgeHold({hold, atEdge, shown, pressed, opened}) {
    if (!atEdge || shown || pressed)
        return null;
    return opened ? 2 * hold : hold;
}

/** What opens from the part of the closed island pointed at: `bar` (the strip alone) or `island` (the
 * pages). The icons always lead to the bar and a click in the middle to the whole island, in every design. */
export function openTarget({mode, zone, click = false}) {
    if (mode === null)
        return 'island';
    if (zone === 'icons')
        return 'bar';
    return mode === 'strip' && !click ? 'bar' : 'island';
}

/** How many of the icons, `widths` px wide and `spacing` apart, fit in `room`. */
export function fitIcons(widths, spacing, room) {
    let used = 0;
    for (const [i, width] of widths.entries()) {
        used += width + (i ? spacing : 0);
        if (used > room)
            return i;
    }
    return widths.length;
}

/** How many of `count` apps' notification icons show beside the clock, each `width` px and `spacing` apart, after what
 * takes `taken` px of their side. `most` is the setting: 0 for none, or `AS_WIDE` for as many as the other side's
 * `balance` px hold, so the island grows for one at most. Never more than fit in `room`. */
export function notesShown({most, count, width, spacing, taken, balance, room}) {
    const fit = space => Math.max(0, Math.floor((space - taken - (taken ? spacing : 0) + spacing) / (width + spacing)));
    const wanted = most === AS_WIDE ? Math.max(1, fit(balance)) : most;
    return Math.min(count, wanted, fit(room));
}

/** The side of the clock a pinned icon is at: the one picked in Settings (`sides`, by id), else GNOME's status icons after
 * it and the rest before it, the workspaces as in GNOME's bar. */
export function iconSide(id, sides = {}) {
    if (['start', 'end'].includes(sides[id]))
        return sides[id];
    return id.startsWith('system:') && id !== 'system:activities' ? 'end' : 'start';
}

/** What a tray icon is remembered by: the id its app gives it, or its app where that id is one many share. */
export function trayKey(id, app) {
    if (id && !SHARED_TRAY_ID.test(id))
        return id;
    return app || id || null;
}

/** What Settings call a bar item: GNOME's own by Isle's name, else its `name` or `title`, else a tray icon's `key` without
 * what a toolkit adds to it. A tray icon's role is never shown: it holds a bus name, another each time its app starts. */
export function iconLabel({role, name, title, key}) {
    const tray = key?.replace(/_status_icon_\d+$/, '').replace(/\.desktop$/, '');
    return SYSTEM_LABELS[role] || name || title || tray || role;
}

/** The bar item with `role` as Settings store it, or null for one not offered. `tray` is a tray icon's key: its role
 * holds a bus name, another each time the app starts. */
export function iconId(role, tray = null) {
    if (role.startsWith('appindicator-'))
        return tray ? `tray:${tray}` : null;
    if (NOT_OFFERED.includes(role))
        return null;
    return Object.hasOwn(SYSTEM_ROLES, role) ? `system:${SYSTEM_ROLES[role]}` : `panel:${role}`;
}
