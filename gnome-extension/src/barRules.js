// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Where the top bar is and the room the island keeps in it, beside other extensions that move, hide or fill the bar:
// no GNOME imports, so it can be tested without a shell.

/** Whether the bar (its box at `x`, `y`) runs along the top of `monitor` ({x, y, width, height}): where GNOME puts it,
 * or above, slid out of sight for a moment (Hide Top Bar). Not moved to the bottom half (to the bottom of the screen,
 * say), nor kept for the overview alone (`overviewOnly`, as Just Perfection hides it): the desktop has no bar then. */
export function alongTop({monitor, x, y, overviewOnly = false}) {
    if (!monitor)
        return true;
    return !overviewOnly && y < monitor.y + monitor.height / 2 && x >= monitor.x && x < monitor.x + monitor.width;
}

/** The width to keep in the bar's centre box for the island, `island` px wide with its shoulders, when the box's other
 * items (another extension's) take `before` px left of that room and `after` px right of it. GNOME centres the
 * whole box, the island is centred on the display: the room grows on the lighter side by the difference, so the
 * island's place stays all of it and the items line up beside it. */
export function centreRoom(island, before, after) {
    return island + Math.abs(before - after);
}
