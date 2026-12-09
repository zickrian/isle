// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {alongTop, centreRoom} from '../../gnome-extension/src/barRules.js';
import {DEFAULT_ORDER, pageOrder} from '../../gnome-extension/src/pageOrder.js';
import {textZoom} from '../../gnome-extension/src/textSizeRules.js';

function mulberry32(seed) {
    let a = seed >>> 0;
    return () => {
        a |= 0;
        a = (a + 0x6D2B79F5) | 0;
        let t = Math.imul(a ^ (a >>> 15), 1 | a);
        t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
}

test('property: pageOrder returns every page once, keeping the order the user gave', () => {
    const rand = mulberry32(0x151E0002);
    for (let i = 0; i < 200; i++) {
        const len = Math.floor(rand() * 14);
        const raw = [];
        for (let j = 0; j < len; j++) {
            raw.push(rand() < 0.8
                ? DEFAULT_ORDER[Math.floor(rand() * DEFAULT_ORDER.length)]
                : `unknown-${j}`);
        }
        const result = pageOrder(raw);
        assert.equal(result.length, DEFAULT_ORDER.length);
        assert.equal(new Set(result).size, DEFAULT_ORDER.length);
        for (const id of DEFAULT_ORDER)
            assert.ok(result.includes(id));
        const kept = [...new Set(raw.filter(id => DEFAULT_ORDER.includes(id)))];
        assert.deepEqual(result.filter(id => kept.includes(id)), kept);
    }
});

test('property: alongTop holds for a bar in the top half of the display, and never in the bottom half or overview only', () => {
    const rand = mulberry32(0x151E0003);
    for (let i = 0; i < 200; i++) {
        const monitor = {
            x: Math.floor(rand() * 1920),
            y: Math.floor(rand() * 1080),
            width: 1024 + Math.floor(rand() * 2560),
            height: 600 + Math.floor(rand() * 1600),
        };
        const x = monitor.x + Math.floor(rand() * monitor.width);
        const top = monitor.y - 40 + Math.floor(rand() * (monitor.height / 2 + 40));
        const bottom = monitor.y + Math.ceil(monitor.height / 2) + Math.floor(rand() * (monitor.height / 2));
        assert.equal(alongTop({monitor, x, y: top}), true);
        assert.equal(alongTop({monitor, x, y: bottom}), false);
        assert.equal(alongTop({monitor, x, y: top, overviewOnly: true}), false);
        assert.equal(alongTop({monitor, x: monitor.x + monitor.width, y: top}), false);
    }
});

test('property: centreRoom keeps the island centred: the box is as wide on both sides of the island', () => {
    const rand = mulberry32(0x151E0005);
    for (let i = 0; i < 200; i++) {
        const island = 120 + Math.floor(rand() * 300);
        const before = Math.floor(rand() * 200);
        const after = Math.floor(rand() * 200);
        const room = centreRoom(island, before, after);
        // The extra room goes on the lighter side, so each side of the island is as wide as the heavier one.
        const left = before + (before < after ? room - island : 0);
        const right = after + (after < before ? room - island : 0);
        assert.equal(left, right);
        assert.equal(room, centreRoom(island, after, before));
    }
});

test('property: textZoom is always finite and never exceeds the requested factor', () => {
    const rand = mulberry32(0x151E0004);
    for (let i = 0; i < 200; i++) {
        const factor = 0.75 + rand() * 2.5;
        const w = 800 + Math.floor(rand() * 3000);
        const h = 600 + Math.floor(rand() * 1600);
        const z = textZoom(factor, [[w, h]], {widest: 720, tallest: 218, usual: 600});
        assert.ok(Number.isFinite(z) && z >= 0.5 && z <= Math.max(1, factor) + 0.01, `unexpected zoom: ${z}`);
    }
});
