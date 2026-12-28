// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {alongTop, blendsWithBar, centreRoom, clockUnderIsland, fitCount, isTopBar, lightBar, overflowRange} from '../../gnome-extension/src/barRules.js';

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
    // Isle's bar with the space below the island: a 30 px body, the cover as it is, ring and bars as wide.
    assert.deepEqual(fitSigns(sizes, 30), {...sizes, ring: 24, bars: 20});
    // A 28 px bar with the space: a 24 px island, the cover 20 px and everything with it.
    assert.deepEqual(fitSigns(sizes, 24), {...sizes, art: 20, artRadius: 5, ring: 20, bars: 16, bot: 16});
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

test('items of the bar stay in order for as long as they fit', () => {
    assert.equal(fitCount([20, 30, 40], 100), 3);
    assert.equal(fitCount([20, 30, 40], 89), 2);
    assert.equal(fitCount([20, 30, 40], 50), 2);
    assert.equal(fitCount([20, 30, 40], 19), 0);
    assert.equal(fitCount([], 0), 0);
    // One too wide hides those after it too, however narrow.
    assert.equal(fitCount([20, 300, 10], 100), 1);
});

test('other extensions’ items all show while they fit, with no “+n”', () => {
    assert.deepEqual(overflowRange([30, 30, 30], 90, 28), {from: 0, to: 3, hidden: 0, pages: 1});
    assert.deepEqual(overflowRange([], 0, 28), {from: 0, to: 0, hidden: 0, pages: 1});
});

test('those with no room wait behind “+n”: the ones nearest the system’s stay, each click shows the ones before, round again', () => {
    const widths = [30, 30, 30, 30, 30];
    // 100 px less the 28 of "+n": two fit.
    assert.deepEqual(overflowRange(widths, 100, 28), {from: 3, to: 5, hidden: 3, pages: 3});
    assert.deepEqual(overflowRange(widths, 100, 28, 1), {from: 1, to: 3, hidden: 3, pages: 3});
    assert.deepEqual(overflowRange(widths, 100, 28, 2), {from: 0, to: 1, hidden: 4, pages: 3});
    assert.deepEqual(overflowRange(widths, 100, 28, 3), {from: 3, to: 5, hidden: 3, pages: 3});
    // Every one of them shows on some page, once.
    const many = Array.from({length: 40}, (_item, i) => 20 + (i % 7) * 9);
    const seen = [];
    for (let page = 0; page < overflowRange(many, 300, 28).pages; page++) {
        const {from, to} = overflowRange(many, 300, 28, page);
        for (let i = from; i < to; i++)
            seen.push(i);
    }
    assert.deepEqual(seen.sort((a, b) => a - b), many.map((_item, i) => i));
    // No room even for "+n" beside one: none shows, all are counted.
    assert.deepEqual(overflowRange(widths, 40, 28), {from: 5, to: 5, hidden: 5, pages: 1});
    assert.deepEqual(overflowRange(widths, -10, 28), {from: 5, to: 5, hidden: 5, pages: 1});
    // What shows never takes more than the room.
    for (let room = 0; room < 200; room += 7) {
        const {from, to, hidden} = overflowRange(widths, room, 28);
        assert.equal(to - from + hidden, widths.length);
        assert.ok(!hidden || (to - from) * 30 + 28 <= Math.max(room, 28));
    }
});

const black = {red: 0, green: 0, blue: 0, alpha: 255};

test('a black island grows out of a bar Isle colours black, not a lighter one', () => {
    assert.equal(blendsWithBar({theme: 'black', colors: true, opacity: 100}), true);
    assert.equal(blendsWithBar({theme: 'black', colors: true, opacity: 80}), false);
    assert.equal(blendsWithBar({theme: 'black', colors: true, opacity: 100, light: true}), false);
});

test('a bar set to Black or White is that in GNOME\'s light and dark style alike', () => {
    for (const lightStyle of [true, false]) {
        assert.equal(lightBar({tone: 'dark', lightStyle}), false);
        assert.equal(lightBar({tone: 'light', lightStyle}), true);
        // Black top bar beside windows.
        assert.equal(lightBar({tone: 'light', lightStyle, windowAtBar: true}), false);
    }
});

test('a bar that follows GNOME is light in its light style, beside a window too', () => {
    for (const windowAtBar of [true, false]) {
        assert.equal(lightBar({tone: 'gnome', lightStyle: true, windowAtBar}), true);
        assert.equal(lightBar({tone: 'gnome', lightStyle: false, windowAtBar}), false);
    }
});

test('no bar is light over the overview', () => {
    for (const tone of ['dark', 'light', 'gnome'])
        assert.equal(lightBar({tone, lightStyle: true, overview: true}), false);
});

test('a bar Isle leaves to the theme blends in while the theme draws it black, as GNOME\'s own', () => {
    // 1.9.0 left the bar's colour to GNOME by default: its black bar hid the open island's shoulders.
    assert.equal(blendsWithBar({theme: 'black', colors: false, background: black}), true);
    // The overview's see-through bar, GNOME's light style, a dark grey theme, and a bar not styled yet.
    assert.equal(blendsWithBar({theme: 'black', colors: false, background: {...black, alpha: 0}}), false);
    assert.equal(blendsWithBar({theme: 'black', colors: false, background: {red: 250, green: 250, blue: 251, alpha: 255}}), false);
    assert.equal(blendsWithBar({theme: 'black', colors: false, background: {red: 48, green: 48, blue: 48, alpha: 255}}), false);
    assert.equal(blendsWithBar({theme: 'black', colors: false, background: null}), false);
});

test('a glass island never blends in, however black the bar', () => {
    for (const theme of ['glass', 'clear', 'crystal', 'followed']) {
        assert.equal(blendsWithBar({theme, colors: true, opacity: 100}), false);
        assert.equal(blendsWithBar({theme, colors: false, background: black}), false);
    }
});

test("another extension's bar along a display's top is told from what else the shell shows there", () => {
    const monitor = {x: 1920, y: 0, width: 1280, height: 720};
    assert.ok(isTopBar({x: 1920, y: 0, width: 1280, height: 32}, monitor));
    assert.ok(isTopBar({x: 1920, y: -32, width: 1280, height: 32}, monitor), 'slid out of sight');
    assert.ok(!isTopBar({x: 0, y: 0, width: 1920, height: 32}, monitor), 'on another display');
    assert.ok(!isTopBar({x: 1920, y: 688, width: 1280, height: 32}, monitor), 'along the bottom');
    assert.ok(!isTopBar({x: 2400, y: 0, width: 300, height: 32}, monitor), 'the island');
    assert.ok(!isTopBar({x: 1920, y: 0, width: 1280, height: 720}, monitor), 'the desktop');
});

test('only a clock in the middle of its bar is under the island', () => {
    const monitor = {x: 1920, y: 0, width: 1280, height: 720};
    assert.ok(clockUnderIsland({centre: 2560, monitor, island: 150}));
    assert.ok(clockUnderIsland({centre: 2640, monitor, island: 150}), 'beside a weather item');
    assert.ok(!clockUnderIsland({centre: 2000, monitor, island: 150}), 'at the left');
    assert.ok(!clockUnderIsland({centre: 3140, monitor, island: 150}), 'at the right');
});
