// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// GNOME's Text Size for the island (#92): `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {textZoom, zoomedStylesheet} from '../../gnome-extension/src/textSizeRules.js';

const FULL_HD = [[1920, 1080]];

test('the usual Text Size draws the island at its own size', () => {
    assert.equal(textZoom(1, FULL_HD, {widest: 720, tallest: 218, usual: 600}), 1);
});

test('a larger Text Size makes the island as much larger while the displays hold it', () => {
    assert.equal(textZoom(1.25, FULL_HD, {widest: 720, tallest: 218, usual: 600}), 1.25);
    assert.equal(textZoom(1.5, FULL_HD, {widest: 720, tallest: 218, usual: 600}), 1.5);
});

test('it stops where the open island at its widest would no longer fit a display', () => {
    // 1280 wide: (1280 - 32) / 720 = 1.73; Large's lyrics (840) on 1366: 1.59.
    assert.equal(textZoom(2, [[1280, 800]], {widest: 720, tallest: 218, usual: 600}), 1.73);
    assert.equal(textZoom(2, [[1366, 768]], {widest: 840, tallest: 278, usual: 600}), 1.59);
    // Every display must hold it: the smaller one decides.
    assert.equal(textZoom(2, [[2560, 1440], [1280, 1024]], {widest: 720, tallest: 218, usual: 600}), 1.73);
});

test('or where it would take more than three quarters of a display’s height', () => {
    // 720 tall: 540 / 278 = 1.94 is not the limit there, its width is; 1920 × 600 is limited by height.
    assert.equal(textZoom(2, [[1920, 600]], {widest: 720, tallest: 278, usual: 600}), 1.62);
});

test('on a display narrow in logical pixels the open island keeps to half its width, to 80%', () => {
    const usual = {widest: 720, tallest: 218, usual: 600};
    // 1920 × 1080 at 200% (960 wide) and at 175% (1097 wide).
    assert.equal(textZoom(1, [[960, 540]], usual), 0.8);
    assert.equal(textZoom(1, [[1097, 617]], usual), 0.91);
    // A larger Text Size there too: still no more than half of it.
    assert.equal(textZoom(1.5, [[960, 540]], usual), 0.8);
    assert.equal(textZoom(1, [[640, 480]], usual), 0.8);
});

test('the usual displays keep the island at its own size', () => {
    const usual = {widest: 720, tallest: 218, usual: 600};
    for (const display of [[1366, 768], [1280, 800], [1280, 720], [1536, 864], [1920, 1080], [2560, 1440]])
        assert.equal(textZoom(1, [display], usual), 1, `${display}`);
});

test('only a Text Size under 100% shrinks it', () => {
    assert.equal(textZoom(0.8, FULL_HD, {widest: 720, tallest: 218, usual: 600}), 0.8);
    assert.equal(textZoom(undefined, FULL_HD, {widest: 720, tallest: 218, usual: 600}), 1);
});

test('the stylesheet’s px lengths grow by the zoom, its comments and other units left as they are', () => {
    const css = '/* 24px in a comment */\n.a { padding: 0 24px; margin: -2px 0.5px; height: 2.34em; font-size: 12px; }\n#x1px {}';
    assert.equal(zoomedStylesheet(css, 1.5),
        '/* 24px in a comment */\n.a { padding: 0 36px; margin: -3px 0.75px; height: 2.34em; font-size: 18px; }\n#x1px {}');
});
