// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {edgeStep, inOrder, moved, shifts, slotFor, stepped} from '../../gnome-extension/src/reorderRules.js';

const ids = lists => lists.map(({id}) => id);
const lists = (...names) => names.map(id => ({id}));
// Four rows of 27 with 2 between.
const ROWS = [0, 29, 58, 87].map(start => ({start, size: 27}));

test('lists stand in the order chosen, those it does not name after them as they came', () => {
    assert.deepEqual(ids(inOrder(lists('a', 'b', 'c', 'd'), ['c', 'gone', 'a'])), ['c', 'a', 'b', 'd']);
    assert.deepEqual(ids(inOrder(lists('a', 'b'), [])), ['a', 'b']);
});

test('one moved takes its new place among those shown', () => {
    assert.deepEqual(moved([], ['a', 'b', 'c'], 'c', 0), ['c', 'a', 'b']);
    assert.deepEqual(moved(['c', 'a', 'b'], ['c', 'a', 'b'], 'c', 2), ['a', 'b', 'c']);
    assert.deepEqual(moved([], ['a', 'b'], 'a', 9), ['b', 'a']);
    assert.deepEqual(moved(['b', 'a'], ['b', 'a'], 'gone', 0), ['b', 'a']);
});

test('lists out of sight just now (an app closed, a reminder list emptied) keep their places', () => {
    assert.deepEqual(moved(['a', 'sp:x', 'b', 'local'], ['a', 'b'], 'b', 0), ['b', 'sp:x', 'a', 'local']);
    // What stands in for Super Productivity's projects until they are read is none of them.
    assert.deepEqual(moved(['a'], ['a', 'sp:not read', 'b'], 'b', 0), ['b', 'a']);
});

test('one dragged past the middle of another takes its place', () => {
    assert.equal(slotFor(ROWS, 0, 0), 0);
    assert.equal(slotFor(ROWS, 0, 15), 0);
    assert.equal(slotFor(ROWS, 0, 16), 1);
    assert.equal(slotFor(ROWS, 0, 500), 3);
    assert.equal(slotFor(ROWS, 3, -15), 3);
    assert.equal(slotFor(ROWS, 3, -16), 2);
    assert.equal(slotFor(ROWS, 3, -500), 0);
    // Chips are each as wide as their name.
    const chips = [{start: 0, size: 60}, {start: 66, size: 120}, {start: 192, size: 40}];
    assert.equal(slotFor(chips, 0, 65), 0);
    assert.equal(slotFor(chips, 0, 67), 1);
});

test('the others make room, and it lands where they left it', () => {
    assert.deepEqual(shifts(ROWS, 0, 2), [58, -29, -29, 0]);
    assert.deepEqual(shifts(ROWS, 3, 1), [0, 29, 29, -58]);
    assert.deepEqual(shifts(ROWS, 1, 1), [0, 0, 0, 0]);
    const chips = [{start: 0, size: 60}, {start: 66, size: 120}, {start: 192, size: 40}];
    // What it moves by is their width, what they move by is its own.
    assert.deepEqual(shifts(chips, 0, 2), [172, -66, -66]);
});

test('held near an edge, the list scrolls on, faster the nearer', () => {
    assert.equal(edgeStep(60, 0, 120, 20), 0);
    assert.ok(edgeStep(15, 0, 120, 20) < 0);
    assert.ok(edgeStep(2, 0, 120, 20) < edgeStep(15, 0, 120, 20));
    assert.ok(edgeStep(118, 0, 120, 20) > 0);
    // Out past the edge: no faster than at it.
    assert.equal(edgeStep(900, 0, 120, 20), edgeStep(120, 0, 120, 20));
});

test('the keys move one a place, never past the ends', () => {
    assert.equal(stepped(0, 1, 3), 1);
    assert.equal(stepped(0, -1, 3), 0);
    assert.equal(stepped(2, 1, 3), 2);
});
