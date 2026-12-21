// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import test from 'node:test';

import {dragOpacity, goesOut} from '../../gnome-extension/src/alertSwipeRules.js';

test('an alert let go past 40% of its width goes out, either way; short of it, it comes back', () => {
    assert.equal(goesOut(116, 290), true);
    assert.equal(goesOut(-116, 290), true);
    assert.equal(goesOut(115, 290), false);
    assert.equal(goesOut(-115, 290), false);
    assert.equal(goesOut(0, 290), false);
    // Not laid out yet: nothing to drag.
    assert.equal(goesOut(50, 0), false);
});

test('a dragged alert fades as it goes, never away entirely', () => {
    assert.equal(dragOpacity(0, 300), 255);
    assert.equal(dragOpacity(150, 300), dragOpacity(-150, 300));
    assert.ok(dragOpacity(150, 300) < 255);
    assert.equal(dragOpacity(300, 300), Math.round(255 * 0.35));
    assert.equal(dragOpacity(900, 300), Math.round(255 * 0.35));
    assert.equal(dragOpacity(10, 0), 255);
});
