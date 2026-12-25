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

/** Whether two axis-aligned rectangles ({x, y, width, height}) overlap. Touching edges do not overlap. */
export function rectsOverlap(a, b) {
    return a.x < b.x + b.width && a.x + a.width > b.x &&
        a.y < b.y + b.height && a.y + a.height > b.y;
}

/** Whether the dock should slide away for `mode` ('off', 'overlap', 'always'). It stays visible in the overview,
 * while the pointer is on it (or its bottom edge trigger), or while a menu or drag holds it open. */
export function shouldHideDock({mode, overview, hovered, held, overlapped}) {
    if (overview || hovered || held)
        return false;
    if (mode === 'always')
        return true;
    if (mode === 'overlap')
        return Boolean(overlapped);
    return false;
}
