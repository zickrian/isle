// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import {test} from 'node:test';
import assert from 'node:assert/strict';

import {barColor, iconColor} from '../../gnome-extension/src/appsRules.js';

const image = (...pixels) => [Uint8Array.from(pixels.flat()), pixels.length, 1, pixels.length * 4];

test('an icon is the colour of its vivid pixels, not its white, grey or clear ones', () => {
    assert.deepEqual(iconColor(...image([230, 40, 30, 255], [255, 255, 255, 255], [90, 90, 90, 255], [0, 0, 255, 0])), [230, 40, 30]);
});

test('a dark colour is lifted to read on black, its hue kept', () => {
    assert.deepEqual(iconColor(...image([20, 60, 100, 255])), [40, 120, 200]);
});

test('a grey or empty icon has no colour', () => {
    assert.equal(iconColor(...image([120, 120, 120, 255], [0, 0, 0, 255])), null);
    assert.equal(iconColor(...image([255, 0, 0, 20])), null);
});

test('bars take the app\'s colour on black and four whites on glass', () => {
    assert.equal(barColor([10, 20, 30], 3, false), 'rgb(10, 20, 30)');
    assert.equal(barColor(null, 0, false), 'rgb(255, 255, 255)');
    assert.equal(barColor([10, 20, 30], 0, true), 'rgba(255, 255, 255, 1)');
    assert.equal(barColor(null, 9, true), barColor(null, 3, true));
});
