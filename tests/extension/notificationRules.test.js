// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Which notification cards are built and how much text they lay out:
// `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {SHOWN_TEXT, listChanges, shownText} from '../../gnome-extension/src/notificationRules.js';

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
