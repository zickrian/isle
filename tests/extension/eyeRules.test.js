// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {LONG_BREAKS, RHYTHMS, countText, glides, holdReason, lengthText, longBreakOf, minutesToMorning, nextPause, pageWords, rhythmOf,
    stepAt, weekOf} from '../../gnome-extension/src/eyeRules.js';

test('a break looks far away first, then blinks', () => {
    assert.equal(stepAt(20000, 20000).form, 'far');
    assert.equal(stepAt(8100, 20000).form, 'far');
    assert.equal(stepAt(7900, 20000).form, 'blink');
    assert.equal(stepAt(0, 20000).form, 'blink');
    // A clock a little off never leaves it without a step.
    assert.equal(stepAt(20500, 20000).form, 'far');
    assert.equal(stepAt(-500, 20000).form, 'blink');
});

test('without the guide it says one thing throughout', () => {
    assert.equal(stepAt(100, 20000, {guided: false}).form, 'far');
});

test('a long break says to step away, and ends with half a minute of blinking', () => {
    assert.equal(stepAt(300000, 300000, {long: true}).title, 'Step away for a while');
    assert.equal(stepAt(31000, 300000, {long: true}).form, 'far');
    assert.equal(stepAt(30000, 300000, {long: true}).form, 'blink');
});

test('a call comes before anything else that holds a break', () => {
    assert.equal(holdReason({call: true, sharing: true, dnd: true}), 'call');
    assert.equal(holdReason({sharing: true, hidden: true}), 'sharing');
    assert.equal(holdReason({hidden: true}), 'fullscreen');
    assert.equal(holdReason({}), null);
});

test('Do Not Disturb holds breaks, unless a focus session turned it on', () => {
    assert.equal(holdReason({dnd: true}), 'dnd');
    assert.equal(holdReason({dnd: true, focusDnd: true, focusing: true, inFocus: true}), null);
    assert.equal(holdReason({dnd: true, focusDnd: true, focusing: true, inFocus: false}), 'focus');
});

test('opening the island holds a break to come, not one under way', () => {
    assert.equal(holdReason({open: true, phase: 'due'}), 'open');
    assert.equal(holdReason({open: true, phase: 'resting'}), null);
});

test('turned off, there is no break to hold', () => {
    assert.equal(holdReason({call: true, open: true, phase: 'off'}), null);
});

test('the ring glides only where a second moves it by more than a pixel', () => {
    assert.ok(glides(1000, 20000, 32));
    assert.ok(!glides(1000, 300000, 32));
});

test('another alert on the island goes before a break to come', () => {
    assert.equal(holdReason({alert: true, phase: 'due'}), 'alert');
    assert.equal(holdReason({alert: true, phase: 'resting'}), null);
    assert.equal(pageWords({phase: 'due'}, 'alert', {every: 20, rest: 20, at: ''})[1], 'Waits for the alert on the island');
});

test('the page says when, or what it waits for', () => {
    const rhythm = {every: 20, rest: 20, at: '10:42'};
    assert.deepEqual(pageWords({phase: 'working', today_done: 3}, null, rhythm),
        ['Next break at 10:42', '20 s every 20 min · 3 today']);
    assert.deepEqual(pageWords({phase: 'due'}, 'call', rhythm), ['Time for a break', 'Waits for your call to end']);
    assert.deepEqual(pageWords({phase: 'due'}, null, rhythm), ['Time for a break', 'Starts as you let go of the keyboard']);
    assert.equal(pageWords({phase: 'working', long: true}, null, rhythm)[0], 'Longer break at 10:42');
    assert.deepEqual(pageWords({phase: 'paused', quiet: true}, null, rhythm), ['Quiet hours', 'Until 10:42']);
    assert.deepEqual(pageWords(null, null, rhythm), ['Eye breaks', '20 s every 20 min']);
});

test('a rhythm is known by both its numbers', () => {
    RHYTHMS.forEach((rhythm, index) => assert.equal(rhythmOf(rhythm.every, rhythm.rest), index));
    assert.equal(rhythmOf(20, 30), -1);
});

test('what is left reads in whole seconds, never early', () => {
    assert.deepEqual([20000, 19999, 1, 0, -5, 65000].map(countText), ['20s', '20s', '1s', '0s', '0s', '1:05']);
});

test('a longer break is known by its numbers, or by being off', () => {
    assert.equal(longBreakOf(true, 60, 5), 0);
    assert.equal(longBreakOf(true, 60, 7), -1);
    assert.equal(LONG_BREAKS[longBreakOf(false, 60, 5)].every, 0);
});

test('"Not now" goes through sensible lengths and stops at both ends', () => {
    assert.deepEqual([nextPause(60, 1), nextPause(60, -1), nextPause(427, 1), nextPause(5, -1), nextPause(1440, 1)],
        [90, 45, 480, 5, 1440]);
    assert.deepEqual([5, 60, 90].map(lengthText), ['5 min', '1 h', '1 h 30 min']);
});

test('tomorrow is the next morning, after midnight the same day', () => {
    assert.equal(minutesToMorning(new Date(2026, 11, 25, 23, 0)), 6 * 60);
    assert.equal(minutesToMorning(new Date(2026, 11, 26, 1, 0)), 4 * 60);
    assert.equal(minutesToMorning(new Date(2026, 11, 26, 5, 0)), 24 * 60);
});

test('the week adds up, and its bars share the fullest day', () => {
    const day = figures => ({date: '2026-12-25', done: 0, skipped: 0, put_off: 0, away: 0, screen_ms: 0, longest_ms: 0, ...figures});
    assert.equal(weekOf([day({}), day({})]), null);
    const week = weekOf([day({}), day({done: 6, away: 2, skipped: 2, screen_ms: 100, longest_ms: 9}),
        day({done: 4, skipped: 1, put_off: 3, screen_ms: 300, longest_ms: 5})]);
    assert.deepEqual([week.done, week.offered, week.away, week.putOff], [10, 13, 2, 3]);
    // A day the computer was off lowers no average.
    assert.equal(week.screenMs, 200);
    assert.equal(week.longestMs, 9);
    assert.deepEqual(week.bars.map(bar => bar.restShare), [0, 0.8, 0.4]);
});
