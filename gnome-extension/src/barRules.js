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

/** In the bar a sign keeps this clear of the island above and below (CSS px), however short another theme, font or
 * extension makes the bar (#94: a cover as tall as the island with the space below it), and is never smaller. */
export const SIGN_CLEAR = 2;
const SIGN_LEAST = 12;

/** `sizes` with its cover, ring and assistant no taller than `room`, each as much smaller as the cover is. */
export function fitSigns(sizes, room) {
    const art = Math.max(SIGN_LEAST, Math.min(sizes.art, Math.floor(room)));
    if (art === sizes.art)
        return sizes;
    const share = art / sizes.art;
    return {
        ...sizes,
        art,
        artRadius: Math.max(3, Math.round(sizes.artRadius * share)),
        ring: Math.round(sizes.ring * share),
        bars: Math.round(sizes.bars * share),
        bot: Math.round(sizes.bot * share * 2) / 2,
    };
}
