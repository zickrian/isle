// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The island's outline for the pointer: `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {pickBoxes} from '../../gnome-extension/src/shapeRules.js';

/** Whether the pixel at `x`, `y` is in one of `boxes`. */
const inside = (boxes, x, y) => boxes.some(b => x >= b.x1 && x < b.x2 && y >= b.y1 && y < b.y2);

// The closed notch hanging from the top of the screen (a bar that is not black): 172 px wide with its shoulders, its
// body 152 from 10, 62 tall, shoulders flaring 10 px from the top.
const hanging = {height: 62, left: 10, right: 162, top: 0, radius: 14, shoulder: 10};

test('beside a hanging notch\'s body, below its shoulders, is not the island', () => {
    const {shape} = pickBoxes(hanging);
    // QA's click "beside its body, left" (558, 31) on an island from x 554: 4 px in.
    assert.equal(inside(shape, 4, 31), false);
    assert.equal(inside(shape, 166, 31), false);
    // The body and its edge are.
    assert.equal(inside(shape, 10, 31), true);
    assert.equal(inside(shape, 161, 31), true);
});

test('past a rounded bottom corner is not the island; inside it is', () => {
    const {shape, body} = pickBoxes(hanging);
    // QA's click "beside its bottom-left corner" (566, 60): 2 px into the body, 2 px above its bottom.
    assert.equal(inside(shape, 12, 60), false);
    assert.equal(inside(body, 12, 60), false);
    assert.equal(inside(shape, 30, 60), true);
    assert.equal(inside(shape, 86, 61), true);
});

test('the shoulders take the pointer where they are drawn, flaring out towards the top', () => {
    const {shape} = pickBoxes(hanging);
    assert.equal(inside(shape, 4, 0), true);
    assert.equal(inside(shape, 167, 0), true);
    // Halfway down the flare it is narrower.
    assert.equal(inside(shape, 1, 6), false);
    assert.equal(inside(shape, 9, 6), true);
});

test('a notch growing out of a black bar takes the bar\'s band, shoulders and all', () => {
    const inBar = {height: 62, left: 10, right: 162, top: 32, radius: 14, shoulder: 10};
    const {shape, body} = pickBoxes(inBar);
    assert.equal(inside(shape, 0, 20), true);
    assert.equal(inside(shape, 171, 31), true);
    assert.equal(inside(shape, 2, 40), false);
    // The views are only ever in the body.
    assert.equal(inside(body, 2, 20), false);
    assert.equal(inside(body, 10, 20), true);
});

test('a pill keeps the room above it; beside its round bottom is not the island', () => {
    const pill = {height: 40, left: 0, right: 150, top: 0, radius: 15, shoulder: 0, pill: true};
    const {shape} = pickBoxes(pill);
    assert.equal(inside(shape, 0, 2), true);
    assert.equal(inside(shape, 1, 38), false);
    assert.equal(inside(shape, 75, 39), true);
});

test('rows that are the same are one box, so picking stays cheap', () => {
    const {shape, body} = pickBoxes(hanging);
    // The flare and the corner a row each at most, the body's corner four rows a box, the rest one box.
    assert.ok(shape.length <= 1 + 10 + 14, `${shape.length} boxes`);
    assert.ok(body.length <= 1 + Math.ceil(14 / 4), `${body.length} boxes`);
    assert.deepEqual({...body[0], y2: 0}, {x1: 10, y1: 0, x2: 162, y2: 0});
    assert.ok(body[0].y2 >= 48, `the body whole down to its corners (${body[0].y2})`);
});
