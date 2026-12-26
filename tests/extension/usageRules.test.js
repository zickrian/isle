// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {STANDARD_PAGE_HEIGHT, usageCentered} from '../../gnome-extension/src/usageRules.js';

test('the default usage page keeps its block under the header', () => {
    assert.equal(STANDARD_PAGE_HEIGHT, 150);
    assert.equal(usageCentered(150), false);
    assert.equal(usageCentered(STANDARD_PAGE_HEIGHT), false);
});

test('the large usage page centres its block in the taller room', () => {
    assert.equal(usageCentered(210), true);
    assert.equal(usageCentered(151), true);
});
