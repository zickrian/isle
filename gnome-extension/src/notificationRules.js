// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Which cards the Notifications page builds, and how much of a notification's text a card or an alert lays out,
// kept apart so tests run it anywhere (tests/).

/** Cards built at first, newest first; as the list is scrolled near its end, as many again. */
export const ROWS_AT_ONCE = 50;
/** Characters of a notification's text given to a label: far more than its few lines show, while a whole
 * 100 KB body took a third of a second to lay out, each time the list changed. */
export const SHOWN_TEXT = 500;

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
