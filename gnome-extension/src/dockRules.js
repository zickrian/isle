// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The rules of Isle's dock that need no GNOME: how far an icon lifts under the pointer,
// and which other docks are known.

/** How many icons to each side of the pointer still lift. */
export const LIFT_REACH = 2;
/** At its full lift an icon is this many times its size, grown from its foot, and this far up (CSS px): within its
 * own room even between two icons, so the dock stays as long as it is. */
export const LIFT_SCALE = 1.3;
export const LIFT_UP = 4;

/** Other extensions' docks Isle can stand in for, with the name each is asked about by. */
export const OTHER_DOCKS = {
    'dash-to-dock@micxgx.gmail.com': 'Dash to Dock',
    'ubuntu-dock@ubuntu.com': 'Ubuntu Dock',
};

/** How far towards its full lift (0 to 1) an icon is whose middle is `distance` icons from the pointer: all the way
 * under it, half beside it, none from LIFT_REACH on, on a curve with no corner in it (a raised cosine), so the icons
 * swell and settle as the pointer passes instead of stepping. */
export function lift(distance) {
    const d = Math.abs(distance);
    if (!(d < LIFT_REACH))
        return 0;
    return (1 + Math.cos(Math.PI * d / LIFT_REACH)) / 2;
}

/** The dock's items under a pointer at `pointer`: `items` are {x, width, fixed} in the order they stand (a `fixed`
 * one, a separator, stays as it is), `pitch` an icon's width, `amount` 0 (at rest) to 1 how far the lifting has come.
 * For each its `scale` and how far up it is (`up`, 0 to 1 of LIFT_UP). None moves sideways: the dock keeps its
 * length. */
export function lifted(items, pointer, pitch, amount) {
    return items.map(({x, width, fixed}) => {
        const up = fixed || !(pitch > 0) ? 0 : lift((x + width / 2 - pointer) / pitch) * amount;
        return {scale: 1 + (LIFT_SCALE - 1) * up, up};
    });
}

/** A dock in a colour of the user's: `glass` (Isle's Glass look) under `hex` (#rrggbb, else black) laid on `opacity`
 * % solid. At 100 it is the colour alone, nothing blurred behind it. `pale` for a light colour laid on thickly: the
 * dock's own signs (Show Apps, the running dots, the line) are then dark, to read on it. */
export function colouredLook(glass, hex, opacity) {
    const found = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex ?? '');
    const [r, g, b] = found ? found.slice(1).map(part => parseInt(part, 16) / 255) : [0, 0, 0];
    const a = Math.min(1, Math.max(0, (Number.isFinite(opacity) ? opacity : 100) / 100));
    return {
        ...glass,
        name: 'color',
        fill: [r, g, b, a],
        blur: a < 1 ? glass.blur : null,
        pale: 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.6 && a >= 0.5,
    };
}

/** Auto-hide's times (ms). Away, the dock comes once the pointer has rested this long on the screen's edge under it, or
 * something dragged has: passing along the edge is no rest. */
const REST_MS = 120, DRAG_REST_MS = 300;
/** It goes this long after the pointer left it, sooner once it was clicked: what was asked of it is done. */
const LEAVE_MS = 300, USED_MS = 100;
/** A window counts as over its place, or as gone from it, once it has been for this long: one that opens and takes its
 * size in steps, or a workspace passed through, moves the dock once or not at all. */
const COVER_MS = 100, CLEAR_MS = 250;
/** And (CSS px): a pointer that moved no further rests; a window is gone from its place once this far from it. */
const REST_REACH = 12, CLEAR_GAP = 12;

/** Auto-hide's memory as the dock comes: shown, until something says it should go. */
export const DOCK_SHOWN = {shown: true, covered: false, turning: null, over: false, since: null, from: null, used: false, next: null};

/** Whether the dock is shown at `now` (ms), from its memory `was` and what there is to see: Settings' `mode` ('off',
 * 'overlap', 'always'); the `overview` up; `held` by a menu, a drag or the keyboard; an app `fullscreen` there; `busy`
 * with a menu or the open island; a mouse button `pressed`, or something `dragging`; `at`, how far across the pointer is
 * on the dock (away: on the edge under it), else null; `used`, it was clicked just now; and the `gap` to the nearest
 * window, under 0 over its place. Returns its new memory, with when to look again (`next`, null: once something changes). */
export function dockStep(was, now, {mode, overview, held, fullscreen, busy, pressed, dragging, at, used, gap}) {
    const looks = [];
    const by = due => {
        if (now < due)
            looks.push(due);
        return now >= due;
    };
    let {covered} = was;
    const over = at !== null && !fullscreen, under = gap < (covered ? CLEAR_GAP : 0);
    let turning = under === covered ? null : was.turning ?? now;
    if (turning !== null && by(turning + (under ? COVER_MS : CLEAR_MS))) {
        covered = under;
        turning = null;
    }
    const stays = overview || held || !(mode === 'always' || (mode === 'overlap' && covered));
    const to = {shown: true, covered, turning, over, since: null, from: null, used: false};
    if (was.shown) {
        // `since`: when the pointer left it.
        to.used = Boolean(used) || (was.used && !(over && !was.over));
        if (!over) {
            to.since = was.over ? now : was.since;
            to.shown = stays || (to.since !== null && !by(to.since + (to.used ? USED_MS : LEAVE_MS)));
        }
    } else if (!stays) {
        // `since`, `from`: when and where the pointer came to rest. A button held is a selection or a window's edge.
        to.shown = false;
        if (over && !busy && (!pressed || dragging)) {
            const rests = was.since !== null && Math.abs(at - was.from) <= REST_REACH;
            to.since = rests ? was.since : now;
            to.from = rests ? was.from : at;
            to.shown = by(to.since + (dragging ? DRAG_REST_MS : REST_MS));
        }
    }
    return {...to, next: looks.length ? Math.min(...looks) : null};
}

/** How far apart two boxes ({x, y, width, height}) are, along the axis they are further apart on: under 0 where they
 * overlap. */
export function gapBetween(a, b) {
    return Math.max(b.x - (a.x + a.width), a.x - (b.x + b.width), b.y - (a.y + a.height), a.y - (b.y + b.height));
}
