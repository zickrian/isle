// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {barStrip, isLight, meanLuminance} from '../../gnome-extension/src/backdropRules.js';

const monitor = {width: 1920, height: 1080};

test('the part of the wallpaper behind the bar, by how GNOME lays it out', () => {
    // Zoomed: a square image covers the display's width, its top and bottom cut off alike.
    assert.deepEqual(barStrip({width: 200, height: 200}, monitor, 54, 'zoom'), {x: 0, y: 43.75, width: 200, height: 5.625});
    // A wider image: its sides are cut off instead.
    assert.deepEqual(barStrip({width: 3840, height: 1080}, monitor, 54, 'zoom'), {x: 960, y: 0, width: 1920, height: 54});
    assert.deepEqual(barStrip({width: 192, height: 192}, monitor, 54, 'stretched'), {x: 0, y: 0, width: 192, height: 9.6});
    // Scaled to fit: a wide image leaves the display's top empty, so nothing of it is behind the bar.
    assert.equal(barStrip({width: 400, height: 100}, monitor, 54, 'scaled'), null);
    assert.deepEqual(barStrip({width: 192, height: 108}, monitor, 54, 'scaled'), {x: 0, y: 0, width: 192, height: 5.4});
    // Centred at its own size: a larger image is cut all round, a small one doesn't reach the bar.
    assert.deepEqual(barStrip({width: 3840, height: 2160}, monitor, 54, 'centered'), {x: 960, y: 540, width: 1920, height: 54});
    assert.equal(barStrip({width: 100, height: 100}, monitor, 54, 'centered'), null);
    for (const mode of ['wallpaper', 'none', ''])
        assert.equal(barStrip({width: 200, height: 200}, monitor, 54, mode), null);
    assert.equal(barStrip({width: 0, height: 200}, monitor, 54, 'zoom'), null);
    assert.equal(barStrip({width: 200, height: 200}, monitor, 0, 'zoom'), null);
    assert.equal(barStrip(null, monitor, 54, 'zoom'), null);
});

test('the brightness of that part alone, at least one pixel of it', () => {
    // 2 × 2, three bytes a pixel and a byte of padding a row: white over black.
    const pixels = Uint8Array.from([255, 255, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0]);
    const image = {width: 2, height: 2, rowstride: 7, channels: 3};
    const near = (value, wanted) => assert.ok(Math.abs(value - wanted) < 1e-9, `${value} is not ${wanted}`);
    near(meanLuminance(pixels, image, {x: 0, y: 0, width: 2, height: 1}), 1);
    near(meanLuminance(pixels, image, {x: 0, y: 1, width: 2, height: 1}), 0);
    near(meanLuminance(pixels, image, {x: 0, y: 0, width: 2, height: 2}), 0.5);
    near(meanLuminance(pixels, image, {x: 0, y: 0, width: 2, height: 0.1}), 1);
    near(meanLuminance(pixels, image, {x: 5, y: 5, width: 1, height: 1}), 0);
    const green = Uint8Array.from([0, 255, 0, 255]);
    assert.ok(Math.abs(meanLuminance(green, {width: 1, height: 1, rowstride: 4, channels: 4}, {x: 0, y: 0, width: 1, height: 1}) - 0.7152) < 1e-9);
});

test('light past a mark, and light until well under it', () => {
    assert.equal(isLight(0.7), true);
    assert.equal(isLight(0.6), false);
    assert.equal(isLight(0.6, true), true);
    assert.equal(isLight(0.5, true), false);
});
