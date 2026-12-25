// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {colouredLook, lift, lifted, LIFT_SCALE, LIFT_UP, DOCK_SHOWN, dockStep, gapBetween} from '../../gnome-extension/src/dockRules.js';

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

/** The dock's comings and goings (['came' or 'went', ms]) as `events` ([ms, what changed]) go by, looked at again whenever
 * `dockStep` asks for it; from away, unless `start` says otherwise. */
function played(events, start = {}) {
    let see = {mode: 'always', overview: false, held: false, fullscreen: false, busy: false, pressed: false, dragging: false,
        at: null, gap: Infinity, ...start};
    let mind = DOCK_SHOWN;
    const moves = [];
    const look = (now, used) => {
        const was = mind.shown;
        mind = dockStep(mind, now, {...see, used});
        if (mind.shown !== was)
            moves.push([mind.shown ? 'came' : 'went', now]);
    };
    const until = time => {
        for (let looks = 0; mind.next !== null && mind.next < time; looks++) {
            assert.ok(looks < 100, 'it looks again without end');
            look(mind.next);
        }
    };
    look(-10000);
    until(0);
    moves.length = 0;
    for (const [time, {used, ...change}] of events) {
        until(time);
        see = {...see, ...change};
        look(time, used);
    }
    until(Infinity);
    return moves;
}

const REST = {at: 500}, AWAY = {at: null}, OVER = {gap: -50}, CLEAR = {gap: 200};

test('the hidden dock comes to a pointer that rests on the edge, not to one that passes', () => {
    assert.deepEqual(played([[0, REST]]), [['came', 120]]);
    assert.deepEqual(played([[0, REST], [80, AWAY]]), [], 'flicked past');
    const along = Array.from({length: 40}, (_, i) => [i * 16, {at: 300 + i * 10}]);
    assert.deepEqual(played([...along, [640, AWAY]]), [], 'along the edge');
    assert.deepEqual(played(along), [['came', 624 + 104]], 'along it, then at rest: 120 ms after its last 12 px');
    assert.deepEqual(played([[0, REST], [50, {at: 504}], [90, {at: 497}]]), [['came', 120]], 'pushed on against it');
});

test('a button held brings nothing, a file dragged there does, a little later', () => {
    assert.deepEqual(played([[0, {pressed: true}], [100, REST], [2000, AWAY], [2100, {pressed: false}]]), []);
    assert.deepEqual(played([[0, REST], [60, {pressed: true}], [2000, AWAY]]), [], 'pressed as it rests');
    assert.deepEqual(played([[0, {pressed: true}], [100, REST], [900, {pressed: false}]]), [['came', 1020]], 'let go there');
    assert.deepEqual(played([[0, {pressed: true, dragging: true}], [100, REST]]), [['came', 400]]);
    assert.deepEqual(played([[0, {pressed: true, dragging: true}], [100, REST], [300, AWAY]]), [], 'dragged past');
});

test('nothing brings it over a full-screen app, or while a menu or the open island has the pointer', () => {
    assert.deepEqual(played([[0, REST]], {fullscreen: true}), []);
    assert.deepEqual(played([[0, REST]], {busy: true}), []);
});

test('it waits a moment once the pointer left, and less once it was clicked', () => {
    const there = [[0, REST]];
    assert.deepEqual(played([...there, [1000, AWAY]]), [['came', 120], ['went', 1300]]);
    assert.deepEqual(played([...there, [1000, AWAY], [1250, REST], [3000, AWAY]]), [['came', 120], ['went', 3300]], 'back in time');
    assert.deepEqual(played([...there, [1000, {used: true}], [2000, AWAY]]), [['came', 120], ['went', 2100]]);
    assert.deepEqual(played([...there, [1000, {used: true}], [2000, AWAY], [2050, REST], [3000, AWAY]]),
        [['came', 120], ['went', 3300]], 'back on it, it is as new');
    assert.deepEqual(played([...there, [900, {held: true}], [1000, AWAY], [5000, {held: false}]]), [['came', 120], ['went', 5000]],
        'an open menu holds it');
});

test('it shows in the overview and goes with it', () => {
    assert.deepEqual(played([[0, {overview: true}], [3000, {overview: false}]]), [['came', 0], ['went', 3000]]);
});

test('under windows: it goes as one comes over its place, and comes back by itself once they are clear of it', () => {
    const start = {mode: 'overlap'};
    assert.deepEqual(played([[0, OVER], [5000, CLEAR]], start), [['went', 100], ['came', 5250]]);
    assert.deepEqual(played([[0, {gap: 5}], [1000, {gap: 0}]], start), [], 'beside it is not over it');
    assert.deepEqual(played([[0, REST], [100, OVER], [3000, AWAY]], start), [['went', 3300]], 'not from under the pointer');
    assert.deepEqual(played([[0, OVER], [1000, REST], [2000, CLEAR], [3000, AWAY]], start), [['went', 100], ['came', 1120]],
        'pointed at, then clear: it is there to stay');
});

test('a window held at its border, one that opens in steps, or workspaces turned move it once or not at all', () => {
    const start = {mode: 'overlap'};
    const border = Array.from({length: 60}, (_, i) => [i * 50, {gap: i % 2 ? 6 : -4}]);
    assert.deepEqual(played([[0, OVER], ...border.map(([t, see]) => [1000 + t, see])], start), [['went', 100]]);
    const steps = [-80, 40, -20, 60, -90].map((gap, i) => [i * 30, {gap}]);
    assert.deepEqual(played(steps, start), [['went', 220]], 'opened, sized in steps');
    const passed = [[0, OVER], [2000, CLEAR], [2200, OVER]];
    assert.deepEqual(played(passed, start), [['went', 100]], 'past an empty workspace to a full one');
    assert.deepEqual(played([[0, OVER], [60, CLEAR]], start), [], 'past a full one to an empty one');
});

test('off, it is always there', () => {
    assert.deepEqual(played([[0, OVER], [500, REST], [900, AWAY]], {mode: 'off'}), []);
});

test('the gap between two boxes is the wider of the two ways apart, under 0 where they overlap', () => {
    const dock = {x: 100, y: 800, width: 400, height: 70};
    assert.equal(gapBetween({x: 100, y: 500, width: 400, height: 290}, dock), 10);
    assert.equal(gapBetween({x: 520, y: 0, width: 300, height: 900}, dock), 20);
    assert.equal(gapBetween({x: 0, y: 0, width: 1600, height: 805}, dock), -5);
});
