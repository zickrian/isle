// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {CARD_STEP, LARGE_CARD_STEP, MORE_CARDS, SHOWN_TEXT, groupCaptions, listChanges, listOrder, shownText, tallPageHeight,
    urgencyClass, urgencyRank} from '../../gnome-extension/src/notificationRules.js';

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

test('the taller Notifications page holds three cards more: 276 px on Standard, 342 on Large', () => {
    assert.equal(tallPageHeight(150, 1000, false), 150 + MORE_CARDS * CARD_STEP);
    assert.equal(tallPageHeight(150, 1000, false), 276);
    assert.equal(tallPageHeight(210, 1000, true), 210 + MORE_CARDS * LARGE_CARD_STEP);
    assert.equal(tallPageHeight(210, 1000, true), 342);
});

test('on a small display it grows by the whole cards that fit above the middle', () => {
    // A pill below the bar on a small display leaves 262: two cards.
    assert.equal(tallPageHeight(150, 262, false), 234);
    // Room for one card and a half: one.
    assert.equal(tallPageHeight(150, 210, false), 192);
    // Large with 328 of room: two cards.
    assert.equal(tallPageHeight(210, 328, true), 298);
    // Exactly three cards' room is room enough.
    assert.equal(tallPageHeight(150, 276, false), 276);
    assert.equal(tallPageHeight(150, 275.9, false), 234);
});

test('the taller page grows only by the cards its notifications need', () => {
    // None, or up to two: as tall as the others.
    assert.equal(tallPageHeight(150, 1000, false, 0), 150);
    assert.equal(tallPageHeight(150, 1000, false, 2), 150);
    // The third card ends past the usual page: one card more shows it whole.
    assert.equal(tallPageHeight(150, 1000, false, 3), 192);
    assert.equal(tallPageHeight(150, 1000, false, 4), 234);
    assert.equal(tallPageHeight(150, 1000, false, 5), 276);
    assert.equal(tallPageHeight(150, 1000, false, 40), 276);
    // Large's page already holds three.
    assert.equal(tallPageHeight(210, 1000, true, 3), 210);
    assert.equal(tallPageHeight(210, 1000, true, 4), 254);
    assert.equal(tallPageHeight(210, 1000, true, 9), 342);
    // Never past the room there is.
    assert.equal(tallPageHeight(150, 200, false, 9), 192);
});

test('critical notifications lead the list, low ones end it, newest first within each', () => {
    const n = (id, urgency) => ({id, urgency});
    const order = listOrder([n('a', 1), n('b', 0), n('c', 3), n('d', 2), n('e', 3), n('f', 0)]);
    assert.deepEqual(order.map(each => each.id), ['c', 'e', 'a', 'd', 'b', 'f']);
    assert.deepEqual(listOrder([]), []);
    assert.equal(urgencyRank(undefined), 1);
});

test('a list of more than one kind names them: Now over the ordinary ones, Earlier over the low ones', () => {
    assert.deepEqual(groupCaptions([0, 1, 1, 2]), [null, 'Now', null, 'Earlier']);
    assert.deepEqual(groupCaptions([1, 2, 2]), ['Now', 'Earlier', null]);
    assert.deepEqual(groupCaptions([0, 0, 2]), [null, null, 'Earlier']);
    // One kind alone needs no word.
    assert.deepEqual(groupCaptions([1, 1, 1]), [null, null, null]);
    assert.deepEqual(groupCaptions([0]), [null]);
    assert.deepEqual(groupCaptions([]), []);
});

test('with no room for a whole card more the page is as tall as the others, never shorter', () => {
    assert.equal(tallPageHeight(150, 191, false), 150);
    assert.equal(tallPageHeight(210, 253, true), 210);
    assert.equal(tallPageHeight(150, 120, false), 150);
    assert.equal(tallPageHeight(210, -40, true), 210);
});

test('a card says a low or a critical urgency, and nothing of any other (#156)', () => {
    assert.deepEqual([0, 1, 2, 3, undefined, null].map(urgencyClass), ['low', '', '', 'critical', '', '']);
});
