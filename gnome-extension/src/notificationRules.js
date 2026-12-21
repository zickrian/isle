// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** Cards built at first, newest first; as the list is scrolled near its end, as many again. */
export const ROWS_AT_ONCE = 50;
/** Characters of a notification's text given to a label: far more than its few lines show, while a whole
 * 100 KB body took a third of a second to lay out, each time the list changed. */
export const SHOWN_TEXT = 500;

/** Settings → Alerts → Taller page (#94): the Notifications page grows by up to this many cards. */
export const MORE_CARDS = 3;
/** A card (one line) and the gap below it (CSS px), and on Large: grown by whole cards, the page ends on as much of
 * the next card as the others' height shows, never on the sliver of one. */
export const CARD_STEP = 42;
export const LARGE_CARD_STEP = 44;

/** The page above its first card (its padding and the bar with Clear; CSS px), and on Large. */
export const ABOVE_CARDS = 38;
export const LARGE_ABOVE_CARDS = 40;

/** The Notifications page's height (CSS px) with the others `normal` tall and `cards` notifications to show: as many
 * cards more as they need past `normal`, `MORE_CARDS` at most. */
export function tallPageHeight(normal, room, large, cards = Infinity) {
    const step = large ? LARGE_CARD_STEP : CARD_STEP;
    const above = large ? LARGE_ABOVE_CARDS : ABOVE_CARDS;
    const needed = Math.ceil((above + cards * step - normal) / step);
    return normal + step * Math.max(0, Math.min(MORE_CARDS, needed, Math.floor((room - normal) / step)));
}

/** How a card says its notification's urgency (GNOME's MessageTray.Urgency: 0 low, 1 normal, 2 high, 3 critical;
 * #156): a low one's card is quieter, a critical one's marked in red, any other as it always was. */
export function urgencyClass(urgency) {
    return urgency === 0 ? 'low' : urgency === 3 ? 'critical' : '';
}

/** Where a card goes in the list by its urgency: critical ones first (0), then the rest (1), low ones last (2). */
export function urgencyRank(urgency) {
    return urgency === 3 ? 0 : urgency === 0 ? 2 : 1;
}

/** `notifications` (newest first) as the list shows them: by `urgencyRank`, newest first within each. */
export function listOrder(notifications) {
    return notifications
        .map((notification, index) => ({notification, index, rank: urgencyRank(notification.urgency)}))
        .sort((a, b) => a.rank - b.rank || a.index - b.index)
        .map(({notification}) => notification);
}

/** The words over each card of a list in `listOrder`, by its place (null for none), from the cards' `ranks`: "Now"
 * over the first that is neither critical nor low and "Earlier" over the first low one, but only in a list that
 * holds more than one kind; critical ones need no word, they are red. */
export function groupCaptions(ranks) {
    const mixed = new Set(ranks).size > 1;
    return ranks.map((rank, index) => {
        if (!mixed || rank === 0 || ranks[index - 1] === rank)
            return null;
        return rank === 1 ? 'Now' : 'Earlier';
    });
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
