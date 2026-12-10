// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Which notification cards are built, how tall the taller page is, and how much text they lay out:
// `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {CARD_STEP, LARGE_CARD_STEP, MORE_CARDS, SHOWN_TEXT, listChanges, shownText, tallPageHeight} from '../../gnome-extension/src/notificationRules.js';

test('a short text is shown whole', () => {
    assert.equal(shownText('Ann: see you at 8'), 'Ann: see you at 8');
    assert.equal(shownText(''), '');
});

test('a 100 KB text is cut long before a label lays it out', () => {
    const cut = shownText('word '.repeat(20480));
    assert.equal(cut.length, SHOWN_TEXT);
    assert.ok(cut.startsWith('word word'));
});

test('a cut never splits a character in two', () => {
    const cut = shownText(`${'a'.repeat(SHOWN_TEXT - 1)}🙂🙂`);
    assert.equal(cut, 'a'.repeat(SHOWN_TEXT - 1));
    assert.doesNotThrow(() => encodeURIComponent(cut));
});

test('one notification coming makes one card and removes none', () => {
    assert.deepEqual(listChanges(['b', 'a'], ['c', 'b', 'a']), {remove: [], add: ['c']});
});

test('one dismissed removes its card alone', () => {
    assert.deepEqual(listChanges(['c', 'b', 'a'], ['c', 'a']), {remove: ['b'], add: []});
});

test('past the cards built, the oldest card goes as a new one comes', () => {
    const built = Array.from({length: 50}, (_, i) => `n${49 - i}`);
    const wanted = ['n50', ...built.slice(0, 49)];
    assert.deepEqual(listChanges(built, wanted), {remove: ['n0'], add: ['n50']});
});

test('the taller Notifications page holds three cards more: 327 px on Standard, 399 on Large', () => {
    assert.equal(tallPageHeight(150, 1000, false), 150 + MORE_CARDS * CARD_STEP);
    assert.equal(tallPageHeight(150, 1000, false), 327);
    assert.equal(tallPageHeight(210, 1000, true), 210 + MORE_CARDS * LARGE_CARD_STEP);
    assert.equal(tallPageHeight(210, 1000, true), 399);
});

test('on a small display it grows by the whole cards that fit above the middle', () => {
    // 1280×720 with the notch in a 32 px bar: 360 − 32 − 20 below the page leaves 308, two cards.
    assert.equal(tallPageHeight(150, 308, false), 268);
    // A pill below the bar (a 78 px header): 262, one card.
    assert.equal(tallPageHeight(150, 262, false), 209);
    // 1366×768, Large in a 36 px bar: 328, one card.
    assert.equal(tallPageHeight(210, 328, true), 273);
    // Exactly three cards' room is room enough.
    assert.equal(tallPageHeight(150, 327, false), 327);
    assert.equal(tallPageHeight(150, 326.9, false), 268);
});

test('the taller page grows only by the cards its notifications need', () => {
    // None, or one: as tall as the others.
    assert.equal(tallPageHeight(150, 1000, false, 0), 150);
    assert.equal(tallPageHeight(150, 1000, false, 1), 150);
    // The second card ends 6 px past the usual page: one card more shows it whole.
    assert.equal(tallPageHeight(150, 1000, false, 2), 209);
    assert.equal(tallPageHeight(150, 1000, false, 3), 268);
    assert.equal(tallPageHeight(150, 1000, false, 4), 327);
    assert.equal(tallPageHeight(150, 1000, false, 40), 327);
    // Large's page already holds two.
    assert.equal(tallPageHeight(210, 1000, true, 2), 210);
    assert.equal(tallPageHeight(210, 1000, true, 3), 273);
    assert.equal(tallPageHeight(210, 1000, true, 9), 399);
    // Never past the room there is.
    assert.equal(tallPageHeight(150, 262, false, 9), 209);
});

test('with no room for a whole card more the page is as tall as the others, never shorter', () => {
    assert.equal(tallPageHeight(150, 208, false), 150);
    assert.equal(tallPageHeight(210, 258, true), 210);
    assert.equal(tallPageHeight(150, 120, false), 150);
    assert.equal(tallPageHeight(210, -40, true), 210);
});
