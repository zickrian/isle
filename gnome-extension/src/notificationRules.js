// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Which cards the Notifications page builds, how tall it is with Taller page on, and how much of a notification's
// text a card or an alert lays out, kept apart so tests run it anywhere (tests/).

/** Cards built at first, newest first; as the list is scrolled near its end, as many again. */
export const ROWS_AT_ONCE = 50;
/** Characters of a notification's text given to a label: far more than its few lines show, while a whole
 * 100 KB body took a third of a second to lay out, each time the list changed. */
export const SHOWN_TEXT = 500;

/** Settings → Alerts → Taller page (#94): the Notifications page grows by up to this many cards. */
export const MORE_CARDS = 3;
/** A card with a line of text and the gap below it (CSS px), and on Large: grown by whole cards, the page ends on as
 * much of the next card as the others' height shows, never on the sliver of one. */
export const CARD_STEP = 59;
export const LARGE_CARD_STEP = 63;

/** The page above its first card (its padding and the bar with Clear; CSS px), and on Large. */
export const ABOVE_CARDS = 38;
export const LARGE_ABOVE_CARDS = 40;

/** The Notifications page's height (CSS px) with the others `normal` tall and `cards` notifications to show: as
 * many cards more as they need past `normal`, `MORE_CARDS` at most; fewer when only `room` is left of the display's
 * top half below the open island's header, none when not even one fits. */
export function tallPageHeight(normal, room, large, cards = Infinity) {
    const step = large ? LARGE_CARD_STEP : CARD_STEP;
    const above = large ? LARGE_ABOVE_CARDS : ABOVE_CARDS;
    const needed = Math.ceil((above + cards * step - normal) / step);
    return normal + step * Math.max(0, Math.min(MORE_CARDS, needed, Math.floor((room - normal) / step)));
}

/** `text` cut to `SHOWN_TEXT` UTF-16 units, never between the two halves of one character. */
export function shownText(text) {
    if (text.length <= SHOWN_TEXT)
        return text;
    const last = text.charCodeAt(SHOWN_TEXT - 1);
    return text.slice(0, last >= 0xd800 && last <= 0xdbff ? SHOWN_TEXT - 1 : SHOWN_TEXT);
}

/** From the cards `built` to those `wanted` (each a list of keys, newest first): the keys whose cards go, and
 * those whose cards are to be made. */
export function listChanges(built, wanted) {
    const keep = new Set(wanted);
    const have = new Set(built);
    return {
        remove: built.filter(key => !keep.has(key)),
        add: wanted.filter(key => !have.has(key)),
    };
}
