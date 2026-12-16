// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** Whether a full-screen app takes a display from the island: windows shown (not the overview), the app full screen
 * there, and no top bar over it: one another extension shows there. */
export function fullscreenTakes({windowsShown, inFullscreen, onBar, barHidden}) {
    return windowsShown && inFullscreen && (!onBar || barHidden);
}

/** When the closed island on screen hides ('now', 'later' after Settings' wait, or false) for `mode` (off, always,
 * top-bar or windows); at once over a full-screen app, unless `revealInFullscreen` holds it shown while `hovered`,
 * and in the `overview` where the island would cover its search. */
export function autoHide({mode, presentation, visible, hovered, fullscreen, revealInFullscreen = false, barHidden, windowAtTop, overview = false}) {
    if (!visible || presentation !== 'compact')
        return false;
    if (fullscreen)
        return revealInFullscreen && hovered ? false : 'now';
    if (mode === 'top-bar' && barHidden)
        return 'now';
    if (hovered)
        return false;
    if (overview)
        return 'now';
    if (mode === 'always' || (mode === 'windows' && windowAtTop))
        return 'later';
    return false;
}

/** How much of the hidden island's top takes the pointer to bring it back, in px: none over a full-screen app (the
 * top edge is the app's, #128: a push against it brings the island back instead), none with a hidden bar. */
export function revealBand({mode, fullscreen, barHeight, edge}) {
    if (fullscreen || mode === 'top-bar')
        return 0;
    return Math.max(barHeight, edge);
}

/** The standalone island's hover target follows its settled width on its own display. */
export function atIslandEdge(monitor, width, depth, x, y) {
    return y >= monitor.y && y < monitor.y + depth &&
        Math.abs(x - (monitor.x + monitor.width / 2)) < width / 2;
}
