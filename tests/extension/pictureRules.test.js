// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// How a picture is sized in its frame, as St's background-size: `node --experimental-default-type=module --test
// tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {backgroundScale} from '../../gnome-extension/src/pictureRules.js';

test('cover fills the frame, cutting the longer side', () => {
    assert.deepEqual(backgroundScale('cover', 104, 104, 256, 256, 1), [104 / 256, 104 / 256]);
    assert.deepEqual(backgroundScale('cover', 136, 108, 272, 56, 1), [108 / 56, 108 / 56]);
});

test('contain shows it whole', () => {
    assert.deepEqual(backgroundScale('contain', 104, 52, 256, 256, 1), [52 / 256, 52 / 256]);
});

test('a width in CSS px scales both sides alike, at the screen scale', () => {
    assert.deepEqual(backgroundScale('272px', 136, 108, 272, 56, 1), [1, 1]);
    assert.deepEqual(backgroundScale('136px', 272, 216, 272, 56, 2), [1, 1]);
});

test('a height alone, after auto, sets the scale by the height', () => {
    assert.deepEqual(backgroundScale('auto 108px', 136, 108, 272, 216, 1), [0.5, 0.5]);
});

test('auto keeps the picture at its own pixels', () => {
    assert.deepEqual(backgroundScale('auto', 52, 52, 80, 104, 1), [1, 1]);
});
