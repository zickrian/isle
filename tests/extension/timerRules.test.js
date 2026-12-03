// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// What the Timer page sets and how, and how much of a phase is left: `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {LENGTHS, SWITCHES, canStep, heldNow, leftOf, stepped, typedMinutes} from '../../gnome-extension/src/timerRules.js';

const length = key => LENGTHS.find(one => one.key === key);

test('a typed length is kept within its stepper', () => {
    assert.equal(typedMinutes('45', 1, 180), 45);
    assert.equal(typedMinutes(' 7 ', 1, 60), 7);
    assert.equal(typedMinutes('0', 1, 180), 1);
    assert.equal(typedMinutes('240', 1, 180), 180);
});

test('anything but digits is no length', () => {
    assert.equal(typedMinutes('', 1, 180), null);
    assert.equal(typedMinutes('4m', 1, 180), null);
    assert.equal(typedMinutes('+5', 1, 180), null);
    assert.equal(typedMinutes('–', 1, 180), null);
});

test('the page sets what isled keeps, in the rows, words and limits Windows has', () => {
    // isled's config (docs/dbus-api.md), but for the two switches.
    assert.deepEqual(LENGTHS.map(one => one.key),
        ['focus_minutes', 'short_break_minutes', 'long_break_minutes', 'sessions_before_long_break']);
    assert.deepEqual(SWITCHES.map(one => one.key), ['auto_start_breaks', 'auto_start_focus']);
    // crates/isle-windows/src/timer.rs: Length::name and limits, Auto::name.
    assert.deepEqual(LENGTHS.map(one => [one.label, one.min, one.max]),
        [['Work', 1, 180], ['Break', 1, 60], ['Long break', 1, 120], ['Sessions', 1, 12]]);
    assert.deepEqual(SWITCHES.map(one => one.label), ['Auto-start breaks', 'Auto-start focus']);
    for (const one of LENGTHS)
        assert.ok(one.field && one.less && one.more, `${one.label} has words for a screen reader`);
});

test('a step stays within its limits', () => {
    const work = length('focus_minutes');
    assert.equal(stepped(work, 25, 1), 26);
    assert.equal(stepped(work, 1, -1), 1);
    assert.equal(stepped(work, 180, 1), 180);
    assert.equal(stepped(length('sessions_before_long_break'), 12, 1), 12);
    assert.equal(stepped(work, undefined, 1), 2);
});

test('− and + only where they change something', () => {
    const sessions = length('sessions_before_long_break');
    assert.equal(canStep(sessions, 4, -1), true);
    assert.equal(canStep(sessions, 1, -1), false);
    assert.equal(canStep(sessions, 12, 1), false);
    assert.equal(canStep(sessions, 11, 1), true);
    // Before isled says what it holds.
    assert.equal(canStep(sessions, undefined, 1), false);
});

test('a session holds the phases’ lengths still, not how many sessions make a round', () => {
    for (const phase of ['focus', 'short_break', 'long_break']) {
        assert.equal(heldNow(length('focus_minutes'), phase), true);
        assert.equal(heldNow(length('long_break_minutes'), phase), true);
        assert.equal(heldNow(length('sessions_before_long_break'), phase), false);
    }
    assert.equal(heldNow(length('focus_minutes'), 'idle'), false);
    assert.equal(heldNow(length('focus_minutes'), undefined), false);
});

const close = (actual, expected, what) => assert.ok(Math.abs(actual - expected) < 1e-9, `${what}: ${actual} is not ${expected}`);

test('the share left, from isled\u2019s state', () => {
    const running = {phase: 'focus', running: true, ends_at_ms: 70_000, duration_ms: 100_000, remaining_ms: 100_000};
    close(leftOf(running, 10_000), 0.6, 'running, from its end');
    assert.equal(leftOf(running, 200_000), 0);
    const paused = {phase: 'short_break', running: false, ends_at_ms: null, duration_ms: 300_000, remaining_ms: 30_000};
    close(leftOf(paused, 999_999), 0.1, 'paused, what it kept');
    assert.equal(leftOf({running: false, remaining_ms: 5, duration_ms: 0}, 0), 0);
    assert.equal(leftOf(null, 0), 0);
});
