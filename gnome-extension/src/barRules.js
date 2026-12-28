// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** Whether the bar (its box at `x`, `y`) runs along the top of `monitor` ({x, y, width, height}): where GNOME puts
 * it, or above, slid out of sight for a moment (Hide Top Bar). */
export function alongTop({monitor, x, y, overviewOnly = false}) {
    if (!monitor)
        return true;
    return !overviewOnly && y < monitor.y + monitor.height / 2 && x >= monitor.x && x < monitor.x + monitor.width;
}

/** Whether the island grows out of the bar, its shoulders below it, rather than hanging from the screen's top edge:
 * only a black island (`theme`) by a bar as black as it. A bar Isle colours (`colors`) is as Settings say: black at
 * `opacity` 100%, not `light`. One it doesn't is as its theme or another extension draws it, its `background`
 * ({red, green, blue, alpha}, 0 to 255; null before it is styled): GNOME's own is black, the overview's see-through. */
export function blendsWithBar({theme, colors, light = false, opacity = 0, background = null}) {
    if (theme !== 'black')
        return false;
    if (colors)
        return !light && opacity >= 100;
    return Boolean(background) && background.alpha === 255 &&
        background.red === 0 && background.green === 0 && background.blue === 0;
}

/** Whether a bar Isle colours is light (white at its opacity, its text dark) rather than black, as `tone` (Settings →
 * Colour) says: 'light' is, but for a window turning it black (`windowAtBar`); 'gnome' is as GNOME Shell's own style
 * (`lightStyle`), beside a window too, where it only turns solid. Never over the overview, dark behind the bar whatever
 * the wallpaper. */
export function lightBar({tone, lightStyle = false, windowAtBar = false, overview = false}) {
    if (overview)
        return false;
    return tone === 'gnome' ? lightStyle : tone === 'light' && !windowAtBar;
}

/** Whether `actor` ({x, y, width, height}), one of the shell's own, is a bar along the top of `monitor`. */
export function isTopBar({x, y, width, height}, monitor) {
    return x >= monitor.x && x + width <= monitor.x + monitor.width && width > monitor.width / 2 &&
        Math.abs(y - monitor.y) <= height && height > 0 && height < monitor.height / 8;
}

/** Whether a clock with its `centre` there has the island over it, `island` px wide in the middle of `monitor`: one
 * its extension keeps at the bar's left or right does not. */
export function clockUnderIsland({centre, monitor, island}) {
    return Math.abs(centre - monitor.x - monitor.width / 2) < island;
}

/** The width to keep in the bar's centre box for the island, `island` px wide with its shoulders, when the box's
 * other items (another extension's) take `before` px left of that room and `after` px right of it. */
export function centreRoom(island, before, after) {
    return island + Math.abs(before - after);
}

/** In the bar a sign keeps this clear of the island above and below (CSS px), however short another theme, font or
 * extension makes the bar (#94: a cover as tall as the island with the space below it), and is never smaller. */
export const SIGN_CLEAR = 2;
const SIGN_LEAST = 12;
/** The music bars are this much shorter than the cover (CSS px), as wide. */
const BARS_SHORTER = 4;

/** `sizes` (CSS px) for an island whose body (where the signs sit) is `body` stage px tall at `scale` stage px to a
 * CSS px: the cover whole stage pixels, no taller than the body leaves clear of its edge. */
export function fitSigns(sizes, body, scale = 1) {
    const height = Math.round(body);
    const least = Math.ceil(SIGN_LEAST * scale);
    let art = Math.max(least, Math.min(Math.round(sizes.art * scale), Math.floor(height - 2 * SIGN_CLEAR * scale)));
    if ((height - art) % 2)
        art -= art > least ? 1 : -1;
    const shorter = 2 * Math.round(BARS_SHORTER * scale / 2);
    const share = art / scale / sizes.art;
    const same = share === 1;
    // An icon (the moon, a call's phone) as odd or even as the body too, a pixel smaller if need be.
    const icon = size => {
        const stage = Math.round(size * scale);
        return (stage - (height - stage) % 2) / scale;
    };
    return {
        ...sizes,
        moon: icon(sizes.moon),
        call: icon(sizes.call),
        art: art / scale,
        artRadius: same ? sizes.artRadius : Math.max(3, Math.round(sizes.artRadius * share)),
        ring: art / scale,
        bars: (art - shorter) / scale,
        bot: same ? sizes.bot : Math.round(sizes.bot * share * 2) / 2,
    };
}

/** How many of `widths` (the items of one side of the bar, the one to keep longest first) fit in `room`: an item
 * goes with every one after it, so what stays reads in order. */
export function fitCount(widths, room) {
    let [count, used] = [0, 0];
    for (const width of widths) {
        used += width;
        if (used > room)
            break;
        count++;
    }
    return count;
}

/** Which of other extensions' items (`widths`, left to right) show in `room`, as `{from, to, hidden, pages}`: all
 * of them if they fit; else as many as fit beside a "+n" button `more` wide: the last ones (nearest the system's)
 * on `page` 0, and the ones before them a group at a time on each page after (a click on "+n"), round to the last
 * ones again, so every one of them can be reached. */
export function overflowRange(widths, room, more, page = 0) {
    const count = widths.length;
    if (fitCount(widths, room) === count)
        return {from: 0, to: count, hidden: 0, pages: 1};
    const groups = [];
    for (let to = count; to > 0;) {
        const shown = fitCount(widths.slice(0, to).reverse(), room - more);
        if (shown < 1)
            break;
        groups.push({from: to - shown, to});
        to -= shown;
    }
    // No room even for one beside "+n", or one of them wider than the room: only what leads up to it can show.
    if (!groups.length)
        return {from: count, to: count, hidden: count, pages: 1};
    const {from, to} = groups[page % groups.length];
    return {from, to, hidden: count - (to - from), pages: groups.length};
}
