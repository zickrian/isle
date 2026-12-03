// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Where the glass is blurred: `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {backdropFrame} from '../../gnome-extension/src/glassRules.js';

const closed = {x: 563, y: 0, width: 154, height: 30};
const open = {x: 318, y: 0, width: 644, height: 204};
const over = {x: 312, y: 0, width: 657, height: 210};
/** Where a closing island is, from open to closed, in whole pixels. */
const closing = [{x: 318, y: 0, width: 644, height: 204}, {x: 322, y: 0, width: 636, height: 200},
    {x: 330, y: 0, width: 620, height: 192}, {x: 360, y: 0, width: 560, height: 170}, {x: 450, y: 0, width: 380, height: 110},
    {x: 540, y: 0, width: 200, height: 50}, {x: 566, y: 0, width: 148, height: 27}, {x: 563, y: 0, width: 154, height: 30}];

test('opening blurs over where the island opens to, from its first frame', () => {
    const first = backdropFrame({rest: open, now: closed, kept: closed, moving: true});
    assert.deepEqual(first, open);
    assert.deepEqual(backdropFrame({rest: open, now: {x: 420, y: 0, width: 440, height: 130}, kept: first, moving: true}), open);
});

test('an overshoot is taken in, held as it comes back, and let go of before the island settles', () => {
    const overshot = backdropFrame({rest: open, now: over, kept: open, moving: true});
    assert.deepEqual(overshot, over);
    const coming = backdropFrame({rest: open, now: {x: 314, y: 0, width: 652, height: 207}, kept: overshot, moving: true});
    assert.deepEqual(coming, over);
    const within = backdropFrame({rest: open, now: {x: 318, y: 0, width: 645, height: 205}, kept: coming, moving: true});
    assert.deepEqual(within, {x: 318, y: 0, width: 645, height: 205});
    assert.equal(backdropFrame({rest: open, now: open, kept: within, moving: false}), within);
});

test('closing lets go of the frame in steps, the last before it settles', () => {
    let frame = open;
    const frames = closing.map(now => (frame = backdropFrame({rest: closed, now, kept: frame, moving: true})));
    // Not a new frame (and a new blur) for every frame of the closing.
    assert.ok(new Set(frames.map(f => JSON.stringify(f))).size < frames.length - 2);
    frames.forEach((f, i) => assert.ok(f.x <= closing[i].x && f.x + f.width >= closing[i].x + closing[i].width &&
        f.height >= closing[i].height, `frame ${i} holds the island`));
    assert.deepEqual(frames.at(-1), closed);
    assert.equal(backdropFrame({rest: closed, now: closed, kept: frame, moving: false}), frame);
});

test('a pill closing has its glass start where it will rest from the first frame', () => {
    // A pill sits lower while open than closed: its frame's top is the closed one's all through.
    const pillClosed = {x: 602, y: 3, width: 116, height: 28};
    const pillOpen = {x: 340, y: 8, width: 600, height: 210};
    assert.equal(backdropFrame({rest: pillClosed, now: pillOpen, kept: pillOpen, moving: true}).y, 3);
});

test('a frame far from where the island rests is not kept at rest', () => {
    // Animations off, or moved to another display: the island takes its new place at once.
    assert.deepEqual(backdropFrame({rest: closed, now: closed, kept: open, moving: false}), closed);
    assert.deepEqual(backdropFrame({rest: open, now: open, kept: closed, moving: false}), open);
    assert.deepEqual(backdropFrame({rest: closed, now: closed, kept: {...closed, x: closed.x + 1300}, moving: false}), closed);
});

test('with room for the overshoot, an opening blurs at one size, and again only as it comes to rest', () => {
    // An opening, closed to open, its springs past where they rest by a few pixels and back.
    const opening = [[500, 280, 70], [420, 440, 130], [350, 580, 180], [320, 640, 200], [314, 652, 207], [312, 656, 209],
        [311, 658, 210], [313, 654, 209], [315, 650, 207], [317, 646, 205], [318, 645, 205]].map(([x, width, height]) => ({x, y: 0, width, height}));
    const rest = {x: 318, y: 0, width: 645, height: 205};
    // 4% of the way still to go, past where it rests, each frame.
    const reachFrom = now => {
        const width = rest.width + Math.max(0, 0.04 * (rest.width - now.width));
        const height = rest.height + Math.max(0, 0.04 * (rest.height - now.height));
        return {x: Math.round(rest.x - (width - rest.width) / 2), y: 0, width: Math.ceil(width), height: Math.ceil(height)};
    };
    const sizes = withRoom => {
        let kept = closed;
        const taken = [closed, ...opening].map(now =>
            (kept = backdropFrame({rest, now, reach: withRoom ? reachFrom(now) : rest, kept, moving: true})));
        assert.equal(backdropFrame({rest, now: rest, kept, moving: false}), kept);
        assert.ok(near(taken.at(-1)), `rests on the frame it settles with (${JSON.stringify(taken.at(-1))})`);
        return new Set(taken.map(f => JSON.stringify(f))).size;
    };
    const near = f => Math.abs(f.x - rest.x) <= 1 && Math.abs(f.width - rest.width) <= 2 && Math.abs(f.height - rest.height) <= 1;
    // Without the room, a frame for each pixel of the overshoot (9 to 11 in a real opening).
    assert.ok(sizes(false) >= 5, `${sizes(false)} sizes without the room`);
    assert.ok(sizes(true) <= 3, `${sizes(true)} sizes with it`);
});

test('passing where it rests on the way to its overshoot keeps the room; slowing there lets it go', () => {
    const rest = {x: 318, y: 0, width: 645, height: 205};
    const room = {x: 308, y: 0, width: 665, height: 212};
    // Fast through its resting place (QA's glass opening took the resting frame there, then one per pixel past it).
    const passing = backdropFrame({rest, now: {x: 318, y: 0, width: 645, height: 205}, reach: rest, kept: room, moving: true, slow: false});
    assert.deepEqual(passing, room);
    const past = backdropFrame({rest, now: {x: 312, y: 0, width: 657, height: 210}, reach: rest, kept: passing, moving: true, slow: false});
    assert.deepEqual(past, room);
    // Back within a pixel and slow: the frame it will settle on, kept as it settles.
    const settling = backdropFrame({rest, now: {x: 317, y: 0, width: 646, height: 205}, reach: rest, kept: past, moving: true, slow: true});
    assert.deepEqual(settling, {x: 317, y: 0, width: 646, height: 205});
    assert.equal(backdropFrame({rest, now: rest, kept: settling, moving: false}), settling);
});
