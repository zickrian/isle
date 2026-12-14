// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {BATTERY_SIZES, LOW_BATTERY, batteryGeometry, batteryName, batteryState, boltPath, boltWidth, shownPercent}
    from '../../gnome-extension/src/batteryRules.js';

test('the number is the level rounded, kept within 0 to 100; no level shows nothing', () => {
    assert.equal(shownPercent(0), 0);
    assert.equal(shownPercent(5), 5);
    assert.equal(shownPercent(49.5), 50);
    assert.equal(shownPercent(99.4), 99);
    assert.equal(shownPercent(100), 100);
    assert.equal(shownPercent(104), 100);
    assert.equal(shownPercent(-3), 0);
    assert.equal(shownPercent(null), null);
    assert.equal(shownPercent(undefined), null);
    assert.equal(shownPercent(NaN), null);
});

test('green while charging, red at 20 and under, white otherwise', () => {
    assert.equal(LOW_BATTERY, 20);
    for (const percent of [0, 5, 20, 21, 50, 99, 100])
        assert.equal(batteryState(percent, true), 'charging');
    assert.equal(batteryState(0, false), 'low');
    assert.equal(batteryState(20, false), 'low');
    assert.equal(batteryState(21, false), 'normal');
    assert.equal(batteryState(100, false), 'normal');
});

test('a screen reader hears the level, and that it charges', () => {
    assert.equal(batteryName(80, false), 'Battery 80%');
    assert.equal(batteryName(80, true), 'Battery 80%, charging');
});

test('the level fills the inside in proportion, all of the body at 100', () => {
    for (const [width, height] of Object.values(BATTERY_SIZES)) {
        const empty = batteryGeometry(width, height, 0);
        assert.equal(empty.fill, 0);
        assert.equal(empty.full, false);
        for (const percent of [5, 20, 21, 50, 99]) {
            const g = batteryGeometry(width, height, percent);
            assert.ok(Math.abs(g.fill - g.inner.width * percent / 100) < 1e-9);
            assert.equal(g.full, false);
        }
        assert.equal(batteryGeometry(width, height, 100).full, true);
    }
});

test('the body is about 2.2 times as wide as tall, its cap beside it, the number 0.62 of its height', () => {
    for (const [width, height] of Object.values(BATTERY_SIZES)) {
        const g = batteryGeometry(width, height, 50);
        assert.ok(Math.abs(width / height - 2.2) < 0.1, `${width} × ${height}`);
        assert.ok(Math.abs(g.radius - 0.3 * height) < 1e-9);
        assert.equal(g.cap.x, width + 1);
        assert.ok(Math.abs(g.cap.height - 0.38 * height) < 1e-9);
        assert.ok(Math.abs(g.cap.y + g.cap.height / 2 - height / 2) < 1e-9);
        assert.equal(g.total, g.cap.x + g.cap.width);
        assert.ok(Math.abs(g.fontSize - 0.62 * height) < 1e-9);
        assert.equal(g.inner.x, g.line);
        assert.equal(g.inner.width, width - 2 * g.line);
    }
});

test('the bolt is one closed shape in the box it was asked for', () => {
    const steps = boltPath(10, 4, 8);
    assert.equal(steps[0][0], 'M');
    assert.equal(steps.at(-1)[0], 'Z');
    const points = steps.flatMap(([op, ...args]) => op === 'Z' ? [] : [args.slice(-2)]);
    const xs = points.map(p => p[0]), ys = points.map(p => p[1]);
    // The curves' ends lie within its box; its edge touches the box's sides.
    assert.ok(Math.min(...xs) >= 10 - 0.5 && Math.max(...xs) <= 10 + boltWidth(8) + 0.5);
    assert.ok(Math.min(...ys) >= 4 - 0.5 && Math.max(...ys) <= 12 + 0.5);
    assert.ok(Math.abs(boltWidth(8) - 8 * 11.52 / 13.1) < 1e-9);
});
