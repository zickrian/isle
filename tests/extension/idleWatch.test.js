// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {awayMs} from '../../gnome-extension/src/eyeRules.js';
import {IdleWatch} from '../../gnome-extension/src/idleWatch.js';

/** A clock and a user: `run(ms)` lets time go by, `touch()` is a key. */
function desk() {
    let now = 0, touched = 0, timer = null;
    return {
        source: {
            idleTime: () => now - touched,
            after: (ms, then) => (timer = {at: now + ms, then}),
            cancel: wanted => {
                if (timer === wanted)
                    timer = null;
            },
        },
        touch: () => (touched = now),
        get waiting() {
            return timer !== null;
        },
        run(ms) {
            const end = now + ms;
            while (timer && timer.at <= end) {
                const {at, then} = timer;
                now = at;
                timer = null;
                then();
            }
            now = end;
        },
    };
}

test('it tells once nobody touched anything for that long', () => {
    const at = desk();
    let told = 0;
    new IdleWatch(at.source, 60000, () => told++).start();
    at.run(59999);
    assert.equal(told, 0);
    at.run(1);
    assert.equal(told, 1);
    // Once an absence, with nothing left ticking.
    at.run(600000);
    assert.equal(told, 1);
    assert.equal(at.waiting, false);
});

test('a key puts it off by as much', () => {
    const at = desk();
    let told = 0;
    new IdleWatch(at.source, 3000, () => told++).start();
    for (let i = 0; i < 10; i++) {
        at.run(2000);
        at.touch();
    }
    assert.equal(told, 0);
    at.run(3000);
    assert.equal(told, 1);
});

test('started when nobody has been there for longer, it tells at once', () => {
    const at = desk();
    at.run(5000);
    let told = 0;
    new IdleWatch(at.source, 3000, () => told++).start();
    assert.equal(told, 1);
});

test('stopped, or started twice, it leaves nothing behind', () => {
    const at = desk();
    let told = 0;
    const watch = new IdleWatch(at.source, 3000, () => told++);
    watch.start();
    watch.start();
    watch.stop();
    assert.equal(at.waiting, false);
    at.run(10000);
    assert.equal(told, 0);
    at.touch();
    watch.start();
    at.run(3000);
    assert.equal(told, 1);
});

test('stopped as it tells, it stays stopped', () => {
    const at = desk();
    const watch = new IdleWatch(at.source, 3000, () => watch.stop());
    watch.start();
    at.run(3000);
    assert.equal(at.waiting, false);
});

test('given another time, it goes by that; with none, it never tells', () => {
    const at = desk();
    let told = 0;
    const watch = new IdleWatch(at.source, 60000, () => told++);
    watch.start();
    watch.stop();
    watch.ms = 600000;
    watch.start();
    at.run(599999);
    assert.equal(told, 0);
    at.run(1);
    assert.equal(told, 1);
    watch.ms = awayMs(0);
    watch.start();
    assert.equal(at.waiting, false);
    assert.equal(told, 1);
});

test('minutes without input that count as away; 0 is only a locked screen', () => {
    assert.equal(awayMs(1), 60000);
    assert.equal(awayMs(10), 600000);
    assert.equal(awayMs(0), Infinity);
});
