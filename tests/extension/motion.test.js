// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

import {GENTLE, MOTION_MAX_MS, MOTION_MIN_MS, MOTION_MS, paced, setMotionTime} from '../../gnome-extension/src/motion.js';

const source = readFileSync('gnome-extension/src/spring.js', 'utf8').replace(/^import .*;$/gm, '').replaceAll('export ', '');
const {Spring} = runInNewContext(`${source}\n({Spring})`, {GENTLE, Clutter: {}, GLib: {}});

/** A grow from 0 to `to` in frames of `frame` seconds: when it is within 1%, and the furthest it went. */
function grow(to = 600, frame = 1 / 60) {
    const spring = new Spring(0);
    spring.setTarget(to);
    let time = 0, near = null, furthest = 0, last = 0;
    while (!spring.step(frame)) {
        time += frame;
        assert.ok(spring.value >= last - 1e-9, 'never goes back');
        last = spring.value;
        furthest = Math.max(furthest, spring.value);
        near ??= spring.value >= to * 0.99 ? time * 1000 : null;
        assert.ok(time < 5, 'comes to rest');
    }
    return {near, furthest};
}

test('as Isle comes, the motion is the one it always had', () => {
    setMotionTime(MOTION_MS);
    assert.deepEqual({...GENTLE}, {stiffness: 155, damping: 25, pace: 1});
    assert.equal(paced(320), 320);
});

test('at every speed the island grows straight to its size, in about the time chosen', () => {
    for (let ms = MOTION_MIN_MS; ms <= MOTION_MAX_MS; ms += 50) {
        setMotionTime(ms);
        for (const frame of [1 / 144, 1 / 60, 1 / 30]) {
            const {near, furthest} = grow(600, frame);
            assert.ok(furthest <= 600.25, `${ms} ms at ${frame}: ${furthest}`);
            assert.ok(Math.abs(near - ms) <= ms * 0.06 + frame * 1000, `${ms} ms at ${frame}: ${near}`);
        }
    }
    setMotionTime(MOTION_MS);
});

test('what goes with the growth keeps its share of it, and the screenshot waits for the view to be gone', () => {
    for (const ms of [MOTION_MIN_MS, 400, MOTION_MS, 800, MOTION_MAX_MS]) {
        setMotionTime(ms);
        assert.ok(Math.abs(paced(320) / ms - 320 / MOTION_MS) < 0.01);
        assert.ok(paced(450) >= paced(120) + paced(320));
    }
    setMotionTime(MOTION_MS);
});

test('a speed out of range is the nearest one there is', () => {
    setMotionTime(1);
    const fastest = {...GENTLE};
    setMotionTime(MOTION_MIN_MS);
    assert.deepEqual({...GENTLE}, fastest);
    setMotionTime(1e6);
    const slowest = paced(100);
    setMotionTime(MOTION_MAX_MS);
    assert.equal(paced(100), slowest);
    setMotionTime(MOTION_MS);
});

test('a speed changed on the way is taken from there on, never past the size it goes to', () => {
    for (const [from, to] of [[MOTION_MIN_MS, MOTION_MAX_MS], [MOTION_MAX_MS, MOTION_MIN_MS]]) {
        for (const at of [0.03, 0.08, 0.15, 0.3]) {
            setMotionTime(from);
            const spring = new Spring(0);
            spring.setTarget(600);
            spring.step(at);
            setMotionTime(to);
            let furthest = 0;
            for (let i = 0; i < 600 && !spring.step(1 / 60); i++)
                furthest = Math.max(furthest, spring.value);
            assert.ok(furthest <= 600.25, `${from} to ${to} ms at ${at} s: ${furthest}`);
            assert.equal(spring.value, 600);
        }
    }
    setMotionTime(MOTION_MS);
});
