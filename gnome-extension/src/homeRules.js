// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** Per Settings → Size: the page's height and the open island's least width (expanded.js's EXPANDED_WIDTH,
 * LARGE_WIDTH). */
export const SIZES = {
    standard: {page: 150, least: 600},
    large: {page: 210, least: 720},
};

/** Each card's `[minimum, preferred]` widths in CSS px. The row fills all space after meeting preferences. None is
 * narrower than its ideal (its least): a card that doesn't fit goes to another row. System's is what its tiles need for
 * their words whole (see systemTileRules.js). */
export const WIDTHS = {
    standard: {card: [152, 168], calendar: [164, 176], system: [176, 188], music: [224, 256]},
    large: {card: [168, 188], calendar: [180, 196], system: [200, 208], music: [248, 288]},
};
/** Between two cards, and the row's room from the island's sides (and bottom), as on every page. */
export const GAP = 8;
export const EDGE = 20;
/** Left clear each side of the open island on its display, as textSizeRules.js keeps it. */
export const SIDE_ROOM = 16;

/** Pages with a card of their own. Agents, Shelf, Call and Home itself have none. */
export const CARD_PAGES = ['music', 'notifications', 'focus', 'reminders', 'calendar', 'apps', 'devices', 'usage',
    'system'];

const evenUp = n => Math.ceil(n / 2) * 2;
const evenDown = n => Math.floor(n / 2) * 2;

/** The widest the open island's body may be on a display `monitor` logical px wide at Text Size's `zoom`, in CSS px
 * (even): `side` logical px clear each side beyond its `shoulder`s (CSS px; 0 for a pill). */
export function islandRoom({monitor, zoom = 1, shoulder = 0, side = SIDE_ROOM}) {
    return evenDown((monitor - 2 * Math.max(SIDE_ROOM, side)) / zoom - 2 * shoulder);
}

/** A card's minimum and preferred widths. */
export function cardWidths(name, large = false) {
    const widths = large ? WIDTHS.large : WIDTHS.standard;
    return widths[name] ?? widths.card;
}

/** A card's ideal width. */
export function cardWidth(name, large = false) {
    return cardWidths(name, large)[0];
}

/** The row's width for `names`' cards at their ideal widths (with `preferred`, their preferred), with its edges:
 * 20 + cards + gaps + 20. */
export function rowWidth(names, large = false, preferred = false) {
    return names.reduce((sum, name, at) => sum + cardWidths(name, large)[preferred ? 1 : 0] + (at ? GAP : 0), 2 * EDGE);
}

/** The page's room above its cards (CSS px; the stylesheet's `.isle-page` top padding): a row of cards is the page's
 * height less it, and each further row adds that and a GAP. */
export const PAGE_TOP = 6;

/** `cards` in `count` rows in order, as even as can be: the earlier rows take one more. */
export function balancedRows(cards, count) {
    const rows = [];
    for (let at = 0, row = 0; row < count; row++) {
        const size = Math.floor(cards.length / count) + (row < cards.length % count ? 1 : 0);
        rows.push(cards.slice(at, at + size));
        at += size;
    }
    return rows;
}

/** Home keeps up to this many cards in one row; more go in two. */
export const ONE_ROW_CARDS = 3;

/** How many slots `cards` take, to balance two rows by width: two for the music card, one for any other. */
export function slotsOf(cards) {
    return cards.reduce((slots, card) => slots + (card === 'music' ? 2 : 1), 0);
}

/** `cards` as Home lays them out where there is room: one row up to `ONE_ROW_CARDS`; else two, in order, the top one
 * taking half the slots, or the larger half (as near as the cards allow), and the music card never alone in its row,
 * where it would stretch into a banner. */
export function slotRows(cards) {
    if (cards.length <= ONE_ROW_CARDS)
        return [cards];
    const slots = slotsOf(cards);
    const half = Math.ceil(slots / 2);
    let split = 1, best = Infinity;
    for (let at = 1; at < cards.length; at++) {
        const top = slotsOf(cards.slice(0, at));
        const alone = [cards.slice(0, at), cards.slice(at)].some(row => row.length === 1 && row[0] === 'music');
        // Off the half by as little as can be; of two as far off, the one with the larger top row.
        const off = (alone ? slots : 0) + Math.abs(top - half) + (top < slots - top ? 0.5 : 0);
        if (off < best) {
            best = off;
            split = at;
        }
    }
    return [cards.slice(0, split), cards.slice(split)];
}

/** The Home page's cards and the open island's size (CSS px, even width) for `pages` (the picked pages with a card
 * now, in tab order), on a display `monitor` logical px wide at Text Size's `zoom`. */
export function homeLayout({pages, monitor, header = 0, large = false, zoom = 1, shoulder = 0, side, height = Infinity}) {
    const room = islandRoom({monitor, zoom, shoulder, side});
    const size = large ? SIZES.large : SIZES.standard;
    const step = size.page - PAGE_TOP + GAP;
    const most = Math.max(1, 1 + Math.floor((height - size.page) / step));
    const eligible = pages.filter(page => CARD_PAGES.includes(page));
    let rows = [];
    for (let count = eligible.length; count > 0 && !rows.length; count--) {
        const cards = eligible.slice(0, count);
        // As many rows as the cards ask for (see `slotRows`), fewer only where the height has no room for them, and
        // more only where the display is too narrow.
        const wanted = slotRows(cards);
        for (let lines = Math.min(wanted.length, most); lines <= Math.min(most, count); lines++) {
            const tried = lines === wanted.length ? wanted : balancedRows(cards, lines);
            if (tried.every(row => rowWidth(row, large) <= room)) {
                rows = tried;
                break;
            }
        }
    }
    const least = Math.max(size.least, evenUp(header));
    const widest = Math.max(0, ...rows.map(row => rowWidth(row, large, true)));
    return {
        cards: rows.flat(),
        rows,
        width: Math.min(room, Math.max(least, evenUp(widest))),
        height: size.page + step * Math.max(0, rows.length - 1),
    };
}

/** Share space up to preferred widths first, then divide the rest without widening the page margins. */
export function placeCards(cards, {width, edge = EDGE, gap = GAP}) {
    const sizes = cards.map(([ideal]) => ideal);
    const natural = sizes.reduce((sum, each) => sum + each, 0) + gap * Math.max(0, cards.length - 1);
    let over = width - 2 * edge - natural;
    for (let growing = cards.map((_, at) => at); over > 0 && growing.length;) {
        const share = Math.floor(over / growing.length);
        if (share === 0)
            break;
        for (const at of growing) {
            const take = Math.min(share, cards[at][1] - sizes[at]);
            sizes[at] += take;
            over -= take;
        }
        growing = growing.filter(at => sizes[at] < cards[at][1]);
    }
    let x = edge;
    return sizes.map((size, at) => {
        const extra = Math.round(over / (sizes.length - at));
        over -= extra;
        const card = {x, width: size + extra};
        x += card.width + gap;
        return card;
    });
}

/** Home's narrowest (CSS px): the usual open island, or one card (the music card) with its edges. */
export function homeLeast(large = false) {
    const size = large ? SIZES.large : SIZES.standard;
    return Math.max(size.least, 2 * EDGE + cardWidth('music', large));
}
