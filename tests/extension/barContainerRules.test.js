// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import test from 'node:test';
import assert from 'node:assert/strict';

import {
    CONTAINERS, DEFAULT_LAYOUT, DEFAULT_SIDES, KNOWN_ITEMS, anchoredX, anyHovered, arrowEnabled, assignSide,
    containerFootprint, containerState, containerVisible, decodeLayout, encodeLayout, headerItems, moveToContainer,
    moveWithin, nextExpanded, openAfterClick, quickHost, rectsOverlap, resolveActive, resolveLayout, resolveSides, visibleItems, withQuick,
} from '../../gnome-extension/src/barContainerRules.js';

const RUNS = 200;
const SIDES = ['left', 'right'];

// A small seeded generator (mulberry32) so a failing run can be repeated.
function rng(seed) {
    let a = seed >>> 0;
    return () => {
        a = (a + 0x6D2B79F5) >>> 0;
        let t = a;
        t = Math.imul(t ^ (t >>> 15), t | 1);
        t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
}

function forAll(name, body) {
    test(name, () => {
        for (let i = 0; i < RUNS; i++) {
            const rand = rng(1000 + i);
            const int = n => Math.floor(rand() * n);
            const pick = list => list[int(list.length)];
            try {
                body({rand, int, pick, i});
            } catch (error) {
                error.message = `iteration ${i} (seed ${1000 + i}): ${error.message}`;
                throw error;
            }
        }
    });
}

const UNKNOWN = ['ghost', 'wifi', '', 'VITALS', 'a:b', ' clock'];

/** A raw layout with random placement, duplicates, unknown ids, junk values and missing containers. */
function rawLayout({rand, int, pick}) {
    const raw = {};
    for (const name of CONTAINERS) {
        const roll = rand();
        if (roll < 0.1)
            continue;
        if (roll < 0.15) {
            raw[name] = pick([null, 'clock', 7, {}]);
            continue;
        }
        raw[name] = Array.from({length: int(8)}, () => {
            const r = rand();
            if (r < 0.1)
                return pick([null, 3, {}]);
            return r < 0.3 ? pick(UNKNOWN) : pick(KNOWN_ITEMS);
        });
    }
    return raw;
}

/** A valid layout: the known items shuffled into random containers. */
function validLayout({rand, int}) {
    const layout = {left: [], centre: [], right: []};
    const items = [...KNOWN_ITEMS];
    for (let i = items.length - 1; i > 0; i--) {
        const j = int(i + 1);
        [items[i], items[j]] = [items[j], items[i]];
    }
    for (const id of items)
        layout[CONTAINERS[int(3)]].push(id);
    return layout;
}

function validSides({pick}) {
    const left = pick(SIDES);
    return {left, right: left === 'left' ? 'right' : 'left'};
}

function visibilityMap({rand}) {
    const map = {};
    for (const id of KNOWN_ITEMS)
        map[id] = rand() < 0.5;
    return map;
}

const flat = layout => CONTAINERS.flatMap(name => layout[name]);

// Properties 1 to 4

forAll('P1: every known item lands in exactly one container once', g => {
    const layout = resolveLayout(rawLayout(g));
    assert.deepEqual(Object.keys(layout).sort(), [...CONTAINERS].sort());
    assert.deepEqual([...flat(layout)].sort(), [...KNOWN_ITEMS].sort());
});

forAll('P2: a duplicated item keeps its first occurrence', g => {
    const raw = rawLayout(g);
    const layout = resolveLayout(raw);
    const expected = new Map();
    for (const name of CONTAINERS) {
        if (!Array.isArray(raw[name]))
            continue;
        for (const id of raw[name]) {
            if (KNOWN_ITEMS.includes(id) && !expected.has(id))
                expected.set(id, name);
        }
    }
    for (const [id, name] of expected)
        assert.ok(layout[name].includes(id), `${id} should stay in ${name}`);
    // Order inside each container follows the first occurrences.
    for (const name of CONTAINERS) {
        const want = [];
        for (const id of Array.isArray(raw[name]) ? raw[name] : []) {
            if (expected.get(id) === name && !want.includes(id))
                want.push(id);
        }
        assert.deepEqual(layout[name].slice(0, want.length), want);
    }
});

forAll('P3: an omitted item goes to the end of its default container', g => {
    const raw = rawLayout(g);
    const layout = resolveLayout(raw);
    const placed = new Set();
    for (const name of CONTAINERS) {
        for (const id of Array.isArray(raw[name]) ? raw[name] : [])
            placed.add(id);
    }
    const omitted = KNOWN_ITEMS.filter(id => !placed.has(id));
    for (const name of CONTAINERS) {
        const tail = omitted.filter(id => DEFAULT_LAYOUT[name].includes(id));
        if (tail.length === 0)
            continue;
        assert.deepEqual(layout[name].slice(layout[name].length - tail.length), tail);
    }
});

forAll('P4: unknown ids are dropped and known ids are unaffected', g => {
    const raw = rawLayout(g);
    const layout = resolveLayout(raw);
    for (const id of flat(layout))
        assert.ok(KNOWN_ITEMS.includes(id));
    // Removing the unknown ids first gives the same result.
    const cleaned = {};
    for (const name of CONTAINERS) {
        if (Array.isArray(raw[name]))
            cleaned[name] = raw[name].filter(id => KNOWN_ITEMS.includes(id));
    }
    assert.deepEqual(resolveLayout(cleaned), layout);
});

// Properties 5 and 7

forAll('P5: layout encode/decode round trip', g => {
    const layout = validLayout(g);
    assert.deepEqual(resolveLayout(decodeLayout(encodeLayout(layout))), layout);
});

forAll('P7: sides encode/decode round trip', g => {
    const sides = validSides(g);
    const stored = `left:${sides.left},right:${sides.right}`;
    assert.deepEqual(resolveSides(stored), sides);
    assert.deepEqual(resolveSides(sides), sides);
});

// Property 6

forAll('P6: assignSide is a valid permutation and swaps', g => {
    const sides = validSides(g);
    const container = g.pick(SIDES);
    const side = g.pick(SIDES);
    const other = container === 'left' ? 'right' : 'left';
    const result = assignSide(sides, container, side);
    assert.notEqual(result.left, result.right);
    assert.equal(result[container], side);
    assert.equal(result[other], side === 'left' ? 'right' : 'left');
    if (sides[other] === side && sides[container] !== side)
        assert.equal(result[other], sides[container]);
});

// Properties 8 to 11

forAll('P8: toggling visibility flips only that id', g => {
    const set = new Set(KNOWN_ITEMS.filter(() => g.rand() < 0.5));
    const id = g.pick(KNOWN_ITEMS);
    const toggled = new Set(set);
    if (toggled.has(id))
        toggled.delete(id);
    else
        toggled.add(id);
    assert.equal(toggled.has(id), !set.has(id));
    for (const other of KNOWN_ITEMS) {
        if (other !== id)
            assert.equal(toggled.has(other), set.has(other));
    }
});

forAll('P9: moveWithin swaps one adjacent pair and keeps membership', g => {
    const order = KNOWN_ITEMS.slice(0, 1 + g.int(KNOWN_ITEMS.length));
    const id = g.pick(order);
    const step = g.pick([-1, 1]);
    const from = order.indexOf(id);
    const to = from + step;
    const result = moveWithin(order, id, step);
    assert.notEqual(result, order);
    assert.equal(result.length, order.length);
    assert.deepEqual([...result].sort(), [...order].sort());
    if (to < 0 || to >= order.length) {
        assert.deepEqual(result, order);
        return;
    }
    assert.equal(result[to], id);
    assert.equal(result[from], order[to]);
    for (let i = 0; i < order.length; i++) {
        if (i !== from && i !== to)
            assert.equal(result[i], order[i]);
    }
});

forAll('P10: moveToContainer conserves items and appends to the target', g => {
    const layout = validLayout(g);
    const before = JSON.stringify(layout);
    const id = g.pick(KNOWN_ITEMS);
    const target = g.pick(CONTAINERS);
    const result = moveToContainer(layout, id, target);
    assert.equal(JSON.stringify(layout), before, 'input is not mutated');
    assert.deepEqual([...flat(result)].sort(), [...KNOWN_ITEMS].sort());
    assert.equal(result[target].at(-1), id);
    for (const name of CONTAINERS) {
        if (name !== target)
            assert.ok(!result[name].includes(id));
    }
});

forAll('P11: arrowEnabled matches position', g => {
    const length = 1 + g.int(10);
    const index = g.int(length);
    const {earlier, later} = arrowEnabled(index, length);
    assert.equal(earlier, index !== 0);
    assert.equal(later, index !== length - 1);
});

// Properties 12 to 14

forAll('P12: a container is visible exactly when it has items', g => {
    const items = Array.from({length: g.int(5)}, () => g.pick(KNOWN_ITEMS));
    assert.equal(containerVisible(items), items.length > 0);
});

forAll('P13: a hidden container contributes no width or gap', g => {
    const items = Array.from({length: g.int(3)}, () => g.pick(KNOWN_ITEMS));
    const width = g.int(400);
    const gap = g.int(40);
    const footprint = containerFootprint(items, width, gap);
    assert.deepEqual(footprint, items.length === 0 ? {width: 0, gap: 0} : {width, gap});
});

forAll('P14: the centre state does not depend on its items', g => {
    const layout = validLayout(g);
    const visible = id => visibilityMap(g)[id];
    const shown = visibleItems(layout, {visible});
    for (const expanded of [null, ...CONTAINERS]) {
        assert.equal(containerState('centre', expanded, shown.centre) === 'hidden', false);
        assert.equal(containerState('centre', expanded, []) === 'hidden', false);
    }
});

// Properties 15 to 18

forAll('P15: secondary displays never render vitals', g => {
    const layout = validLayout(g);
    const map = visibilityMap(g);
    const shown = visibleItems(layout, {visible: id => map[id], secondary: true});
    assert.ok(!flat(shown).includes('vitals'));
});

forAll('P16: a secondary container holding only vitals becomes empty', g => {
    const layout = {left: [], centre: [], right: []};
    layout[g.pick(CONTAINERS)] = ['vitals'];
    for (const id of KNOWN_ITEMS.filter(item => item !== 'vitals'))
        layout.centre.push(id);
    const shown = visibleItems(layout, {secondary: true});
    for (const name of CONTAINERS) {
        if (layout[name].length === 1 && layout[name][0] === 'vitals')
            assert.equal(containerVisible(shown[name]), false);
    }
});

forAll('P17: primary visibility is layout membership and the toggle', g => {
    const layout = validLayout(g);
    const map = visibilityMap(g);
    const shown = visibleItems(layout, {visible: id => map[id], secondary: false});
    for (const name of CONTAINERS) {
        for (const id of KNOWN_ITEMS)
            assert.equal(shown[name].includes(id), layout[name].includes(id) && map[id]);
        assert.deepEqual(shown[name], layout[name].filter(id => map[id]));
    }
});

forAll('P18: an item rendered or not does not depend on its container', g => {
    const layout = validLayout(g);
    const map = visibilityMap(g);
    const id = g.pick(KNOWN_ITEMS);
    const moved = moveToContainer(layout, id, g.pick(CONTAINERS));
    for (const secondary of [false, true]) {
        const a = flat(visibleItems(layout, {visible: x => map[x], secondary}));
        const b = flat(visibleItems(moved, {visible: x => map[x], secondary}));
        assert.equal(a.includes(id), b.includes(id));
    }
});

// Properties 19 to 24

const EXPANDED = [null, ...CONTAINERS];

forAll('P19: a click yields the clicked container or null', g => {
    const result = nextExpanded(g.pick(EXPANDED), g.pick(CONTAINERS));
    assert.ok(result === null || CONTAINERS.includes(result));
});

forAll('P20: clicking a closed container switches to it', g => {
    const current = g.pick(EXPANDED);
    const clicked = g.pick(CONTAINERS.filter(name => name !== current));
    assert.equal(nextExpanded(current, clicked), clicked);
});

forAll('P21: clicking the expanded container collapses it', g => {
    const name = g.pick(CONTAINERS);
    assert.equal(nextExpanded(name, name), null);
    assert.equal(nextExpanded(nextExpanded(null, name), name), null);
});

forAll('P22: only the expanded container is expanded, others stay closed', g => {
    const layout = validLayout(g);
    const map = visibilityMap(g);
    const shown = visibleItems(layout, {visible: id => map[id]});
    const expanded = g.pick(CONTAINERS);
    for (const name of CONTAINERS) {
        const state = containerState(name, expanded, shown[name]);
        if (name === expanded)
            assert.equal(state, 'expanded');
        else if (name === 'centre' || shown[name].length > 0)
            assert.equal(state, 'closed');
        else
            assert.equal(state, 'hidden');
    }
});

forAll('P23: with nothing expanded none is expanded, and hover is irrelevant', g => {
    const layout = validLayout(g);
    const map = visibilityMap(g);
    const shown = visibleItems(layout, {visible: id => map[id]});
    for (const name of CONTAINERS) {
        const state = containerState(name, null, shown[name], {hovered: g.rand() < 0.5});
        assert.notEqual(state, 'expanded');
        assert.equal(state, name === 'centre' || shown[name].length > 0 ? 'closed' : 'hidden');
    }
});

forAll('P24: hover is the disjunction over containers', g => {
    const hovered = {};
    for (const name of CONTAINERS)
        hovered[name] = g.rand() < 0.4;
    assert.equal(anyHovered(hovered), CONTAINERS.some(name => hovered[name]));
});

// Properties 25 to 29

/** A monitor anywhere on a multi-monitor stage (x may be negative), with a body and margin that fit on it. */
function fittingGeometry({int, pick}) {
    const monitor = {x: pick([0, 1920, -1280, 3840, int(5000) - 2000]), width: 320 + int(3600)};
    const margin = int(Math.floor(monitor.width / 4));
    const width = int(monitor.width - 2 * margin + 1);
    return {monitor, width, margin};
}

forAll('P25: a corner island is pinned to its edge for any width', g => {
    const {monitor, width, margin} = fittingGeometry(g);
    assert.equal(anchoredX(monitor, width, 'left', margin), monitor.x + margin);
    assert.equal(anchoredX(monitor, width, 'right', margin) + width, monitor.x + monitor.width - margin);
    // The anchored edge is the same for a closed and an open width.
    const other = g.int(monitor.width - 2 * margin + 1);
    assert.equal(anchoredX(monitor, other, 'left', margin), anchoredX(monitor, width, 'left', margin));
    assert.equal(anchoredX(monitor, other, 'right', margin) + other,
        anchoredX(monitor, width, 'right', margin) + width);
});

forAll('P26: a corner island stays on the monitor', g => {
    const monitor = {x: g.int(6000) - 2000, width: 1 + g.int(4000)};
    const width = g.int(monitor.width + 1);
    const margin = g.rand() < 0.3 ? g.int(10 * monitor.width) : g.int(64);
    for (const side of SIDES) {
        const x = anchoredX(monitor, width, side, margin);
        assert.ok(x >= monitor.x, `${side}: left edge ${x} before ${monitor.x}`);
        assert.ok(x + width <= monitor.x + monitor.width, `${side}: right edge ${x + width} past monitor`);
    }
});

forAll('P27: the active item is always valid', g => {
    const items = KNOWN_ITEMS.filter(() => g.rand() < 0.5);
    const active = g.pick([null, undefined, 'ghost', ...KNOWN_ITEMS]);
    const result = resolveActive(items, active);
    if (items.length === 0)
        assert.equal(result, null);
    else if (items.includes(active))
        assert.equal(result, active);
    else
        assert.equal(result, items[0]);
    assert.ok(result === null || items.includes(result));
});

forAll('P28: header icons equal the visible items in order', g => {
    const layout = validLayout(g);
    const map = visibilityMap(g);
    const secondary = g.rand() < 0.3;
    const shown = visibleItems(layout, {visible: id => map[id], secondary});
    for (const side of SIDES) {
        const header = headerItems(shown[side]);
        assert.deepEqual(header, layout[side].filter(id => map[id] && !(secondary && id === 'vitals')));
        assert.equal(new Set(header).size, header.length, 'no duplicates');
        assert.notEqual(header, shown[side], 'a copy, not the same array');
    }
});

const ISLANDS = [null, ...CONTAINERS];

forAll('P29: opening one island closes the other', g => {
    const current = g.pick(ISLANDS);
    const clicked = g.pick(CONTAINERS);
    const {open, close} = openAfterClick(current, clicked);
    assert.ok(open === clicked || open === null);
    assert.equal(open, clicked === current ? null : clicked);
    assert.equal(close, current !== null && current !== open ? current : null);
    // Afterwards at most one island is open: the old one closes unless it is the new one.
    const stillOpen = new Set([current, open].filter(name => name !== null && name !== close));
    assert.ok(stillOpen.size <= 1);
    if (open !== null)
        assert.deepEqual([...stillOpen], [open]);
});

test('corner islands on a 1920 wide monitor', () => {
    const monitor = {x: 0, width: 1920};
    assert.equal(anchoredX(monitor, 200, 'left', 8), 8);
    assert.equal(anchoredX(monitor, 360, 'left', 8), 8);
    assert.equal(anchoredX(monitor, 200, 'right', 8), 1712);
    assert.equal(anchoredX(monitor, 360, 'right', 8), 1552);
    // A second monitor to the right keeps the same offsets from its own edges.
    const second = {x: 1920, width: 1920};
    assert.equal(anchoredX(second, 200, 'left', 8), 1928);
    assert.equal(anchoredX(second, 200, 'right', 8), 3632);
    // Too wide for the room: clamped onto the monitor.
    assert.equal(anchoredX(monitor, 1920, 'right', 8), 0);
    assert.equal(anchoredX(monitor, 1910, 'left', 8), 8);
    assert.equal(anchoredX(monitor, 1910, 'right', 8), 2);
});

test('resolveActive, headerItems and openAfterClick examples', () => {
    assert.equal(resolveActive(['vitals', 'battery'], 'battery'), 'battery');
    assert.equal(resolveActive(['vitals', 'battery'], 'clock'), 'vitals');
    assert.equal(resolveActive([], 'clock'), null);
    assert.deepEqual(headerItems(['vitals', 'battery']), ['vitals', 'battery']);
    assert.deepEqual(openAfterClick(null, 'right'), {open: 'right', close: null});
    assert.deepEqual(openAfterClick('right', 'right'), {open: null, close: 'right'});
    assert.deepEqual(openAfterClick('left', 'right'), {open: 'right', close: 'left'});
    assert.deepEqual(openAfterClick('centre', 'left'), {open: 'left', close: 'centre'});
});

// Examples

test('the default layout puts vitals and the tray in the right container and the rest in the centre', () => {
    assert.deepEqual(DEFAULT_LAYOUT, {
        left: [], centre: ['clock', 'privacy'], right: ['vitals', 'tray'],
    });
    assert.deepEqual(resolveLayout(DEFAULT_LAYOUT), DEFAULT_LAYOUT);
    // Omitted items join their default container in KNOWN_ITEMS order.
    const empty = resolveLayout(undefined);
    assert.deepEqual(empty.right, ['vitals', 'tray']);
    assert.deepEqual(empty.left, []);
    assert.deepEqual([...empty.centre].sort(), [...DEFAULT_LAYOUT.centre].sort());
    assert.deepEqual(DEFAULT_SIDES, {left: 'left', right: 'right'});
});

test('encodeLayout and decodeLayout use "<container>:<id>,<id>" strings', () => {
    assert.deepEqual(encodeLayout(DEFAULT_LAYOUT), ['left:', 'centre:clock,privacy', 'right:vitals,tray']);
    // Ids a saved layout holds that are no longer items (the battery and network moved to Quick Settings) are dropped.
    assert.deepEqual(resolveLayout({centre: ['battery', 'clock', 'network']}).centre, ['clock', 'privacy']);
    assert.deepEqual(decodeLayout(['left:vitals', 'centre:clock,battery', 'bogus', 'left:clock', 5]), {
        left: ['vitals'], centre: ['clock', 'battery'],
    });
    assert.deepEqual(decodeLayout('nope'), {});
});

test('resolveSides falls back to the defaults for bad or clashing values', () => {
    assert.deepEqual(resolveSides('left:right,right:left'), {left: 'right', right: 'left'});
    assert.deepEqual(resolveSides('left:right,right:right'), DEFAULT_SIDES);
    assert.deepEqual(resolveSides('left:up'), DEFAULT_SIDES);
    assert.deepEqual(resolveSides(undefined), DEFAULT_SIDES);
});

test('quickHost holds Quick Settings in the chosen place only while it can be held', () => {
    assert.equal(quickHost('centre', true), 'centre');
    assert.equal(quickHost('left', true), 'left');
    assert.equal(quickHost('right', true), 'right');
    assert.equal(quickHost('right', false), null);
    assert.equal(quickHost('somewhere', true), 'centre');
    assert.equal(quickHost(undefined, true), 'centre');
});

test('withQuick adds the quick item to the corner on the host side only', () => {
    const items = {left: ['clock'], right: ['vitals']};
    assert.deepEqual(withQuick(items, 'left'), {left: ['clock', 'quick'], right: ['vitals']});
    assert.deepEqual(withQuick(items, 'right'), {left: ['clock'], right: ['vitals', 'quick']});
    assert.deepEqual(withQuick({left: [], right: []}, 'right'), {left: [], right: ['quick']});
    assert.deepEqual(withQuick(items, 'centre'), items);
    assert.deepEqual(withQuick(items, null), items);
    assert.deepEqual(withQuick({left: ['quick'], right: []}, 'left'), {left: ['quick'], right: []});
    assert.notEqual(withQuick(items, null).left, items.left);
});

test('rectsOverlap: shared area only; touching edges or a missing rect is no overlap', () => {
    const a = {x: 0, y: 0, width: 100, height: 40};
    assert.equal(rectsOverlap(a, {x: 90, y: 10, width: 50, height: 20}), true);
    assert.equal(rectsOverlap(a, {x: 100, y: 0, width: 50, height: 40}), false);
    assert.equal(rectsOverlap(a, {x: 0, y: 40, width: 100, height: 10}), false);
    assert.equal(rectsOverlap(a, null), false);
});
