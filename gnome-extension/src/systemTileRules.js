// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** Home's System card as tiles, in reading order: each metric and its name. */
export const TILES = [['cpu', 'CPU'], ['gpu', 'GPU'], ['memory', 'Memory'], ['disk', 'Disk']];

/** The metrics of `readings` (by name; null for one switched off) with a tile: one nothing on this computer tells is
 * left out, one not read yet keeps its place. */
export function shownTiles(readings) {
    return TILES.map(([name]) => name).filter(name => readings[name] && !readings[name].missing);
}

/** Where `count` tiles go in `width` × `height`, `gap` apart, on whole pixels: two by two; three close up, the last
 * across both columns; one or two are as wide as the card, a row each. Always as tall as two rows leave them,
 * and both columns as wide (a pixel over goes to the gap), so all are laid out alike. */
export function tilePlaces(count, {width, height, gap}) {
    const columns = count > 2 ? 2 : 1;
    const wide = Math.floor((width - gap * (columns - 1)) / columns);
    const tall = Math.floor((height - gap) / 2);
    return Array.from({length: count}, (_, at) => {
        const column = at % columns;
        const across = column === 0 && at === count - 1;
        return {x: column * (width - wide), y: Math.floor(at / columns) * (tall + gap), width: across ? width : wide, height: tall};
    });
}

/** A tile's sizes (CSS px) on Standard and Large: its ring, at its widest and its least; from the tile's side to the ring
 * and from it to the words, with room and `tight`; the words' width at most ("Memory", "100%"), and that of the figure
 * with the temperature beside it. */
const TILE = {
    standard: {ring: 28, least: 20, inset: 8, tight: 5, words: 41, beside: 68},
    large: {ring: 36, least: 26, inset: 10, tight: 6, words: 45, beside: 76},
};

/** How a tile `width` CSS px wide is laid out: its ring's size and place (`x`), where its words start, and whether the
 * temperature has room on the figure's line (`beside`), else it goes on the name's. The words come first: in a tight
 * tile the ring is as large as they leave it (even, to sit in the tile's middle). */
export function tileParts(width, large) {
    const {ring, least, inset, tight, words, beside} = large ? TILE.large : TILE.standard;
    if (width >= 3 * inset + ring + words)
        return {x: inset, ring, words: 2 * inset + ring, beside: width >= 3 * inset + ring + beside};
    const size = Math.max(least, Math.min(ring, 2 * Math.floor((width - words - 2 * tight - 2) / 2)));
    return {x: tight, ring: size, words: 2 * tight + size, beside: false};
}

/** The share (0..1) of a disk in use from its `used` and `free` bytes, as `df` counts it: of what a user may fill, the
 * room kept for the system left out. Null when the file system tells neither. */
export function diskShare(used, free) {
    return Number.isFinite(used) && Number.isFinite(free) && used >= 0 && free >= 0 && used + free > 0
        ? used / (used + free) : null;
}

/** How full a disk is, for its colour: 'warm' from 90 %, 'hot' from 95 %, where GNOME warns of a full disk. Memory's
 * steps (70 and 90 %) would keep an ordinary disk amber for good. */
export function diskLevel(share) {
    if (!(share >= 0.9))
        return 'calm';
    return share >= 0.95 ? 'hot' : 'warm';
}
