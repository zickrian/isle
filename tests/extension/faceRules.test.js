// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {afterAnswer, afterDone, afterRequest, afterMessage, afterRefused, checkStroke, faceShape, lookAt, sweepAt} from '../../gnome-extension/src/faceRules.js';

const close = (a, b, message) => assert.ok(Math.abs(a - b) < 1e-6, `${message ?? ''} ${a} ≈ ${b}`);

test('what the face check says is read, for GNOME or in words, spaces aside', () => {
    for (const text of ['GAZE_MSG_LOOK_CAMERA', 'GAZE_MSG_LOOK_OR_PASSWORD', ' GAZE_MSG_LOOK_CAMERA\n',
        'Please look at the camera', 'Please look at the camera or enter password',
        'Password incorrect. Please look at the camera'])
        assert.deepEqual(afterMessage(null, text), {phase: 'scanning'}, text);
    for (const text of ['GAZE_MSG_FACE_VERIFIED', 'Face Verified.'])
        assert.deepEqual(afterMessage({phase: 'scanning'}, text), {phase: 'matched'}, text);
    assert.deepEqual(afterMessage({phase: 'scanning'}, 'GAZE_REQUIRE_CONFIRMATION'), {phase: 'confirm'});
    assert.deepEqual(afterMessage({phase: 'scanning'}, 'GAZE_MSG_FACE_NOT_RECOGNIZED'),
        {phase: 'failed', reason: 'Face not recognized'});
    assert.deepEqual(afterMessage({phase: 'scanning'}, 'GAZE_MSG_FACE_TOO_DARK'),
        {phase: 'failed', reason: 'Too dark to see your face'});
});

test('anything else says nothing about a face, and is never repeated', () => {
    const scanning = {phase: 'scanning'};
    for (const text of ['Password:', '', null, undefined, 'GAZE_MSG_SOMETHING_NEW', 'constructor', '__proto__',
        'Place your finger on the reader', 'Face Verified. Run rm -rf?']) {
        assert.equal(afterMessage(scanning, text), scanning, String(text));
        assert.equal(afterMessage(null, text), null, String(text));
    }
});

test('a match or a failure without a face check under way is not one', () => {
    for (const text of ['GAZE_MSG_FACE_VERIFIED', 'GAZE_REQUIRE_CONFIRMATION', 'GAZE_MSG_FACE_NOT_RECOGNIZED'])
        assert.equal(afterMessage(null, text), null, text);
});

test('a match to confirm is told by Gaze with its extension on or off', () => {
    for (const text of ['GAZE_REQUIRE_CONFIRMATION', 'Face Verified. Press Enter to confirm.'])
        assert.deepEqual(afterMessage({phase: 'scanning'}, text), {phase: 'confirm'}, text);
});

test('verified only once GNOME has authorized it, and only by the face', () => {
    assert.deepEqual(afterDone({phase: 'matched'}, false), {phase: 'verified'});
    assert.deepEqual(afterDone({phase: 'confirm'}, false), {phase: 'verified'});
    // Cancelled after the match.
    assert.equal(afterDone({phase: 'matched'}, true), null);
    assert.equal(afterDone({phase: 'confirm'}, true), null);
    // The password typed while the camera still looked, or after it gave up.
    assert.equal(afterDone({phase: 'scanning'}, false), null);
    // "Use your password" has no dialog left to use it in.
    const failed = {phase: 'failed', reason: 'Face not recognized'};
    assert.equal(afterDone(failed, false), null);
    assert.equal(afterDone(failed, true), null);
    assert.equal(afterDone(null, false), null);
});

test('an answer typed in the dialog ends the look, not a match it confirms', () => {
    assert.equal(afterAnswer({phase: 'scanning'}), null);
    assert.equal(afterAnswer({phase: 'failed', reason: 'Face not recognized'}), null);
    assert.equal(afterAnswer(null), null);
    for (const phase of ['matched', 'confirm']) {
        const state = {phase};
        assert.equal(afterAnswer(state), state);
    }
});

test('refused in spite of a match, nothing is left of the match', () => {
    assert.equal(afterRefused({phase: 'matched'}), null);
    assert.equal(afterRefused({phase: 'confirm'}), null);
    assert.equal(afterRefused({phase: 'scanning'}), null);
    const failed = {phase: 'failed', reason: 'Face not recognized'};
    assert.equal(afterRefused(failed), failed);
});

test('the frame is four corners apart while looking and one closed circle once settled', () => {
    const looking = faceShape(0);
    assert.ok(looking.leg > 0);
    assert.ok(looking.half - looking.radius - looking.leg > 1, 'a gap between the corners');
    assert.equal(looking.features, 1);
    assert.equal(looking.check, 0);
    const settled = faceShape(1);
    close(settled.radius, settled.half);
    close(settled.leg, 0);
    assert.equal(settled.features, 0);
    assert.equal(settled.check, 1);
});

test('it stays inside its 32 px, and the face is gone before the tick is drawn', () => {
    for (let i = 0; i <= 100; i++) {
        const shape = faceShape(i / 100);
        assert.ok(shape.half + 1.2 <= 16, `${i}`);
        assert.ok(shape.radius + shape.leg <= shape.half + 1e-9, `${i}`);
        assert.ok(shape.features === 0 || shape.check === 0, `${i}`);
    }
    assert.deepEqual(faceShape(-1), faceShape(0));
    assert.deepEqual(faceShape(2), faceShape(1));
});

test('the look goes round without a jump, blinking once', () => {
    close(lookAt(0).turn, 0);
    close(lookAt(1).turn, lookAt(0).turn);
    close(lookAt(1).eyes, lookAt(0).eyes);
    let blinks = 0, shut = false;
    for (let i = 0; i <= 1000; i++) {
        const {turn, eyes, breath} = lookAt(i / 1000);
        assert.ok(Math.abs(turn) <= 1 && eyes > 0 && eyes <= 1 && breath >= 0 && breath <= 1);
        if (eyes < 0.5 && !shut)
            blinks++;
        shut = eyes < 0.5;
    }
    assert.equal(blinks, 1);
});

test('the tick is drawn along its length', () => {
    assert.equal(checkStroke(0).length, 0);
    const whole = checkStroke(1);
    assert.equal(whole.length, 3);
    const [start, corner, end] = whole;
    const length = (a, b) => Math.hypot(b[0] - a[0], b[1] - a[1]);
    const total = length(start, corner) + length(corner, end);
    for (const part of [0.1, 0.4, 0.8]) {
        const points = checkStroke(part);
        const drawn = points.slice(1).reduce((sum, point, i) => sum + length(points[i], point), 0);
        close(drawn, total * part);
    }
});

test('the light passes down and up over the face without a jump, inside its frame', () => {
    const inside = faceShape(0).half;
    close(sweepAt(1), sweepAt(0));
    assert.ok(sweepAt(0) < 0 && sweepAt(0.5) > 0, 'from the top down');
    let before = sweepAt(0);
    for (let i = 0; i <= 1000; i++) {
        const y = sweepAt(i / 1000);
        assert.ok(Math.abs(y) + 1.1 < inside, `${i}`);
        assert.ok(Math.abs(y - before) < 0.1, `${i}`);
        before = y;
    }
});

test('a password asked for after a match drops it, a confirmation does not', () => {
    assert.equal(afterRequest({phase: 'matched'}), null);
    assert.equal(afterRequest({phase: 'confirm'}).phase, 'confirm');
});
