// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// How clipboard cards show thumbnails: `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {LARGE_PICTURE, clipsVisibility, thumbSize} from '../../gnome-extension/src/clipRules.js';

test('a full thumbnail covers the card at 1× and 2×', () => {
    assert.equal(thumbSize(272, 216, 1), 'cover');
    assert.equal(thumbSize(272, 216, 2), 'cover');
    // Past 2× it still fills the card, a little soft.
    assert.equal(thumbSize(272, 216, 3), 'cover');
});

test('a thin strip is shown at its own pixels, not blown up', () => {
    // 1913×56 becomes 272×56: 56 rows never stretched to the card's height.
    assert.equal(thumbSize(272, 56, 1), '272px');
    assert.equal(thumbSize(272, 56, 2), '136px');
});

test('a short screenshot covers at 1× and keeps its pixels at 2×', () => {
    // 417×137 becomes 272×137.
    assert.equal(thumbSize(272, 137, 1), 'cover');
    assert.equal(thumbSize(272, 137, 2), '136px');
    assert.equal(thumbSize(272, 137, 1.5), '181px');
});

test('a tall image is sized by its height', () => {
    assert.equal(thumbSize(100, 216, 1), 'auto 216px');
    assert.equal(thumbSize(100, 216, 2), 'auto 108px');
});

test('a small icon stays its own size', () => {
    assert.equal(thumbSize(32, 32, 1), '32px');
    assert.equal(thumbSize(32, 32, 2), '16px');
});

test("an older isled's thumbnail covers, as before", () => {
    assert.equal(thumbSize(undefined, undefined, 2), 'cover');
    assert.equal(thumbSize(null, null, 1), 'cover');
});

test("Large's thumbnail covers its taller card at 1× and 2×", () => {
    assert.equal(thumbSize(332, 324, 1, LARGE_PICTURE), 'cover');
    assert.equal(thumbSize(332, 324, 2, LARGE_PICTURE), 'cover');
    // 300×80 is kept whole: its own pixels on Large's card too.
    assert.equal(thumbSize(300, 80, 2, LARGE_PICTURE), '150px');
});

test("the card's thumbnail stands in on Large's card without being blown up", () => {
    // Until isled has made Large's: enough for 1×, at its own pixels at 2×.
    assert.equal(thumbSize(272, 216, 1, LARGE_PICTURE), 'cover');
    assert.equal(thumbSize(272, 216, 2, LARGE_PICTURE), '136px');
});

test('sharing the screen hides the history unless Settings lets it show', () => {
    assert.deepEqual(clipsVisibility({history: true, sharing: false, hideWhileSharing: true}), {off: false, hidden: false});
    assert.deepEqual(clipsVisibility({history: true, sharing: true, hideWhileSharing: true}), {off: false, hidden: true});
    assert.deepEqual(clipsVisibility({history: true, sharing: true, hideWhileSharing: false}), {off: false, hidden: false});
});

test('history off stays off, sharing or not', () => {
    assert.deepEqual(clipsVisibility({history: false, sharing: false, hideWhileSharing: true}), {off: true, hidden: false});
    assert.deepEqual(clipsVisibility({history: false, sharing: true, hideWhileSharing: false}), {off: true, hidden: false});
});
