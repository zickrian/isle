// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The top bar beside other extensions: `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {alongTop, centreRoom} from '../../gnome-extension/src/barRules.js';

const monitor = {x: 0, y: 0, width: 1280, height: 720};

test('the bar where GNOME puts it, or floating a little lower, runs along the top', () => {
    assert.equal(alongTop({monitor, x: 0, y: 0}), true);
    // Dash to Panel's margins.
    assert.equal(alongTop({monitor, x: 8, y: 8}), true);
});

test('a bar slid above the display for a moment is still the top bar', () => {
    // Hide Top Bar slides it up by its height: the island keeps its place, the bar comes back to it.
    assert.equal(alongTop({monitor, x: 0, y: -34}), true);
});

test('a bar at the bottom, or on another display, is not along the top', () => {
    // Just Perfection's and Dash to Panel's bottom bar.
    assert.equal(alongTop({monitor, x: 0, y: 686}), false);
    assert.equal(alongTop({monitor, x: 0, y: 672}), false);
    assert.equal(alongTop({monitor: {x: 1280, y: 0, width: 1920, height: 1080}, x: 0, y: 0}), false);
});

test('a bar kept for the overview alone leaves the desktop without one', () => {
    // Just Perfection's Panel off: GNOME's bar shows in the overview only.
    assert.equal(alongTop({monitor, x: 0, y: 0, overviewOnly: true}), false);
});

test('with no display yet, the bar is taken as along the top', () => {
    assert.equal(alongTop({monitor: null, x: 0, y: 0}), true);
});

test('alone in the centre, the island keeps its own width', () => {
    assert.equal(centreRoom(154, 0, 0), 154);
});

test('items on one side of the island widen its room on the other, so it stays all the island\'s', () => {
    // GNOME centres the whole box: [room][items] round the bar's middle. The room grows by the items' width, and its
    // right edge lands on the island's right edge.
    const island = 154, items = 228;
    const room = centreRoom(island, 0, items);
    assert.equal(room, island + items);
    const boxLeft = -(room + items) / 2;
    assert.equal(boxLeft + room, island / 2);
    assert.ok(boxLeft <= -island / 2);
    // Mirrored for items before it.
    assert.equal(centreRoom(island, items, 0), island + items);
});

test('items on both sides widen the room by what one side has more', () => {
    assert.equal(centreRoom(154, 40, 100), 214);
    assert.equal(centreRoom(154, 100, 100), 154);
});

test('a sign in a short bar keeps clear of the island, and is as it was in the bar Isle makes', async () => {
    const {SIGN_CLEAR, fitSigns} = await import('../../gnome-extension/src/barRules.js');
    const sizes = {clock: 140, art: 24, artRadius: 6, moon: 14, call: 16, bot: 19};
    // Isle's 34 px bar with the space below the island: a 30 px body, the cover as it is, ring and bars as wide.
    assert.deepEqual(fitSigns(sizes, 30), {...sizes, ring: 24, bars: 16});
    // A 28 px bar with the space: a 24 px island, the cover 20 px and everything with it.
    assert.deepEqual(fitSigns(sizes, 24), {...sizes, art: 20, artRadius: 5, ring: 20, bars: 12, bot: 16});
    assert.equal(fitSigns(sizes, 24).art, 24 - 2 * SIGN_CLEAR);
    // Never smaller than can be made out.
    assert.equal(fitSigns(sizes, 4).art, 12);
});

test('every sign is centred to the pixel: as odd or even as the body it sits in', async () => {
    const {fitSigns} = await import('../../gnome-extension/src/barRules.js');
    const sizes = {clock: 140, art: 24, artRadius: 6, moon: 14, call: 16, bot: 19};
    for (let body = 16; body <= 48; body++) {
        const fitted = fitSigns(sizes, body);
        for (const sign of ['art', 'ring', 'bars'])
            assert.equal((body - fitted[sign]) % 2, 0, `${sign} in a ${body} px body`);
        assert.equal(fitted.ring, fitted.art);
        assert.ok(fitted.art <= sizes.art);
    }
    // At a display's scale or Text Size's zoom too, in the stage pixels it is drawn in.
    for (const scale of [1.25, 1.5, 1.73, 2, 2.5, 3.46]) {
        for (const body of [28, 30, 32, 34].map(height => Math.round(height * scale))) {
            const fitted = fitSigns(sizes, body, scale);
            const art = Math.round(fitted.art * scale), bars = Math.round(fitted.bars * scale);
            assert.ok(Math.abs(fitted.art * scale - art) < 1e-9, `whole stage px at ${scale}`);
            assert.equal((body - art) % 2, 0, `cover in a ${body} px body at ${scale}`);
            assert.equal((body - bars) % 2, 0, `bars in a ${body} px body at ${scale}`);
            assert.equal((body - Math.round(fitted.moon * scale)) % 2, 0, `the moon in a ${body} px body at ${scale}`);
        }
    }
});
