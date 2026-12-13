// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// When the closed island auto-hides: no GNOME imports, so it can be tested without a shell.

/** Whether a full-screen app takes a display from the island: windows shown (not the overview), the app full screen
 * there, and no top bar over it: one another extension shows there (`onBar`, not `barHidden`) holds the island as on
 * any desktop (#83, #116). */
export function fullscreenTakes({windowsShown, inFullscreen, onBar, barHidden}) {
    return windowsShown && inFullscreen && (!onBar || barHidden);
}

/** When the closed island on screen hides ('now', 'later' after Settings' wait, or false) for `mode` (off, always,
 * top-bar or windows); at once over a full-screen app, unless `revealInFullscreen` holds it shown while `hovered`
 * (or just pushed up against the top edge). */
export function autoHide({mode, presentation, visible, hovered, fullscreen, revealInFullscreen = false, barHidden, windowAtTop}) {
    if (!visible || presentation !== 'compact')
        return false;
    if (fullscreen)
        return revealInFullscreen && hovered ? false : 'now';
    if (mode === 'top-bar' && barHidden)
        return 'now';
    if (hovered)
        return false;
    if (mode === 'always' || (mode === 'windows' && windowAtTop))
        return 'later';
    return false;
}

/** How much of the hidden island's top takes the pointer to bring it back, in px: none over a full-screen app (the top
 * edge is the app's, #128: a push against it brings the island back instead), none with a hidden bar (that bar comes
 * back first), else the bar's band, or `edge` at a display's top. */
export function revealBand({mode, fullscreen, barHeight, edge}) {
    if (fullscreen || mode === 'top-bar')
        return 0;
    return Math.max(barHeight, edge);
}
