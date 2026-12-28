// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import test from 'node:test';

import {growth, unfold} from '../../gnome-extension/src/alertUnfoldRules.js';

test('the pointer resting on an alert unfolds it, and leaving folds it', () => {
    assert.equal(unfold(null, 'rest'), 'hover');
    assert.equal(unfold(undefined, 'rest'), 'hover');
    assert.equal(unfold('hover', 'leave'), null);
    assert.equal(unfold(null, 'leave'), null);
});

test('its chevron keeps it open, the pointer away or back on it, until pressed again', () => {
    assert.equal(unfold(null, 'chevron'), 'kept');
    assert.equal(unfold('hover', 'chevron'), 'kept');
    assert.equal(unfold('kept', 'leave'), 'kept');
    assert.equal(unfold('kept', 'rest'), 'kept');
    assert.equal(unfold('kept', 'chevron'), null);
});

test('shown again after another alert, only one kept open is unfolded', () => {
    assert.equal(unfold('kept', 'again'), 'kept');
    assert.equal(unfold('hover', 'again'), null);
    assert.equal(unfold(undefined, 'again'), null);
});

test('a press elsewhere folds one kept open', () => {
    assert.equal(unfold('kept', 'elsewhere'), null);
    assert.equal(unfold('hover', 'elsewhere'), null);
});

test('what is beside the words stays where it was, to the pixel, however tall the alert grows', () => {
    // Where the layout puts something `height` tall centred in an alert `tall`.
    const centred = (tall, height) => Math.floor((tall - height) / 2);
    for (const [folded, height, lineHeight] of [[67, 28, 17], [68, 28, 18], [84.5, 35, 22.4], [134, 56, 35]]) {
        for (let lines = 0; lines < 30; lines++) {
            const more = lines * lineHeight;
            const taller = growth(more);
            assert.equal(centred(folded + taller, height) - taller / 2, centred(folded, height));
            assert.ok(taller >= more && taller < more + 2);
        }
    }
});
