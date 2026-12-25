// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {colouredLook, lift, lifted, LIFT_SCALE, LIFT_UP, rectsOverlap, shouldHideDock} from '../../gnome-extension/src/dockRules.js';

const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);
const row = n => Array.from({length: n}, (_v, i) => ({x: i * 60, width: 60}));

test('an icon lifts fully under the pointer, half beside it, and not from the second on, on a smooth curve', () => {
    [[0, 1], [1, 0.5], [2, 0], [3, 0], [9, 0]].forEach(([d, up]) => near(lift(d), up));
    near(lift(-1), 0.5);
    near(lift(0.5), (1 + Math.SQRT1_2) / 2);
    assert.equal(lift(NaN), 0);
    // No corner: as flat just beside the pointer and at its reach as on them.
    assert.ok(1 - lift(0.01) < 1e-3 && lift(1.99) < 1e-3);
});

test('at rest nothing is lifted', () => {
    assert.ok(lifted(row(7), 200, 60, 0).every(({scale, up}) => scale === 1 && up === 0));
});

test('over the fourth icon it and its neighbours lift, the same on both sides, and grow no wider than their room', () => {
    const items = lifted(row(7), 210, 60, 1);
    [0, 0, 0.5, 1, 0.5, 0, 0].forEach((up, i) => near(items[i].up, up));
    near(items[3].scale, LIFT_SCALE);
    // 40 px icons 50 px apart never overlap: not under the pointer, nor with it between two.
    assert.ok(40 * (LIFT_SCALE + 1 + (LIFT_SCALE - 1) * lift(1)) / 2 <= 50);
    assert.ok(40 * (1 + (LIFT_SCALE - 1) * lift(0.5)) <= 50.5);
    assert.ok(LIFT_UP > 0);
});

test('the lift moves without a jump as the pointer crosses from one icon to the next', () => {
    const a = lifted(row(7), 180 - 1e-7, 60, 1), b = lifted(row(7), 180 + 1e-7, 60, 1);
    a.forEach(({scale, up}, i) => {
        assert.ok(Math.abs(scale - b[i].scale) < 1e-6);
        assert.ok(Math.abs(up - b[i].up) < 1e-6);
    });
});

test('a separator stays as it is; an empty dock has nothing to lift', () => {
    const items = [{x: 0, width: 60}, {x: 60, width: 10, fixed: true}, {x: 70, width: 60}];
    const result = lifted(items, 30, 60, 1);
    assert.deepEqual(result[1], {scale: 1, up: 0});
    assert.deepEqual(lifted([], 0, 60, 1), []);
    assert.ok(lifted(items, 30, 0, 1).every(({scale}) => scale === 1));
});

test('half lifted is half the way', () => {
    near(lifted(row(3), 90, 60, 0.5)[1].up, 0.5);
});

test('a dock in a colour of the user\'s: solid at 100%, blurred glass under it below that', () => {
    const glass = {name: 'glass', fill: [0, 0, 0, 0.2], blur: {radius: 30}, edge: {top: 0.1}};
    const solid = colouredLook(glass, '#ff8000', 100);
    assert.deepEqual(solid.fill.map(v => Math.round(v * 255)), [255, 128, 0, 255]);
    assert.equal(solid.blur, null);
    assert.equal(solid.name, 'color');
    assert.deepEqual(solid.edge, glass.edge);
    const half = colouredLook(glass, '#ff8000', 50);
    assert.equal(half.fill[3], 0.5);
    assert.equal(half.blur, glass.blur);
    assert.equal(colouredLook(glass, '#000000', 0).fill[3], 0);
});

test('a light colour laid on thickly has dark signs; a dark or a thin one keeps them white', () => {
    const glass = {fill: [0, 0, 0, 0], blur: {}};
    assert.equal(colouredLook(glass, '#ffffff', 100).pale, true);
    assert.equal(colouredLook(glass, '#ffffff', 30).pale, false);
    assert.equal(colouredLook(glass, '#1c1c1e', 100).pale, false);
});

test('a colour that is not #rrggbb reads as black, an opacity out of range is held to 0..100', () => {
    const glass = {fill: [0, 0, 0, 0], blur: {}};
    assert.deepEqual(colouredLook(glass, 'red', 100).fill, [0, 0, 0, 1]);
    assert.deepEqual(colouredLook(glass, undefined, 250).fill, [0, 0, 0, 1]);
    assert.equal(colouredLook(glass, '#ffffff', -5).fill[3], 0);
    assert.equal(colouredLook(glass, '#ffffff', NaN).fill[3], 1);
});

test('rectsOverlap detects overlapping rectangles and ignores touching edges', () => {
    const dock = {x: 400, y: 1020, width: 400, height: 60};
    assert.equal(rectsOverlap(dock, {x: 0, y: 0, width: 1920, height: 1080}), true);
    assert.equal(rectsOverlap(dock, {x: 500, y: 1000, width: 200, height: 40}), true);
    assert.equal(rectsOverlap(dock, {x: 0, y: 0, width: 1920, height: 1020}), false);
    assert.equal(rectsOverlap(dock, {x: 800, y: 1020, width: 200, height: 60}), false);
    assert.equal(rectsOverlap(dock, {x: 100, y: 100, width: 200, height: 200}), false);
});

test('shouldHideDock honours mode, overview, hover, holds and overlap', () => {
    assert.equal(shouldHideDock({mode: 'off', overview: false, hovered: false, held: false, overlapped: true}), false);
    assert.equal(shouldHideDock({mode: 'overlap', overview: false, hovered: false, held: false, overlapped: false}), false);
    assert.equal(shouldHideDock({mode: 'overlap', overview: false, hovered: false, held: false, overlapped: true}), true);
    assert.equal(shouldHideDock({mode: 'always', overview: false, hovered: false, held: false, overlapped: false}), true);
    for (const override of [{overview: true}, {hovered: true}, {held: true}]) {
        for (const mode of ['overlap', 'always']) {
            assert.equal(shouldHideDock({mode, overview: false, hovered: false, held: false, overlapped: true, ...override}), false);
        }
    }
});
