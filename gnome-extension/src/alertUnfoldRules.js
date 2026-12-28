// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** Lines a notification's words may take unfolded: more than all that is kept of them needs (`SHOWN_TEXT` in
 * notificationRules.js). */
export const UNFOLDED_LINES = 99;

/** How an alert whose words are cut shows them after `event`, from `state`: null, cut; 'hover', whole while the
 * pointer is on it; 'kept', whole until it is closed. */
export function unfold(state, event) {
    switch (event) {
    case 'rest':
        return state ?? 'hover';
    case 'chevron':
        return state === 'kept' ? null : 'kept';
    // The pointer left, or another alert took its place a while (the volume).
    case 'leave':
    case 'again':
        return state === 'kept' ? 'kept' : null;
    // A press elsewhere.
    default:
        return null;
    }
}

/** How much taller (stage px) an alert is with its words `more` taller: an even number of whole pixels, so what is
 * centred beside the words, moved up by half of it, stays where it was to the pixel at any scale. */
export function growth(more) {
    return 2 * Math.ceil(more / 2);
}
