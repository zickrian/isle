// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {FRAMERATE, LEVELS, SILENT_MS, barLevels, buildConfig, levelAt, listener, parseFrame, waveLevel} from '../../gnome-extension/src/cavaCore.js';

test('the config prints numbers on a line, from PipeWire or PulseAudio', () => {
    const pipewire = buildConfig('pipewire');
    assert.match(pipewire, new RegExp(`^bars = ${LEVELS}$`, 'm'));
    assert.match(pipewire, new RegExp(`^framerate = ${FRAMERATE}$`, 'm'));
    assert.match(pipewire, /^method = pipewire$/m);
    assert.match(pipewire, /^method = raw$/m);
    assert.match(pipewire, /^raw_target = \/dev\/stdout$/m);
    assert.match(pipewire, /^data_format = ascii$/m);
    assert.match(buildConfig('pulse'), /^method = pulse$/m);
    // Anything else is PipeWire: nothing from outside goes into the file.
    assert.match(buildConfig('x\nmethod = file'), /^method = pipewire$/m);
    assert.doesNotMatch(buildConfig('x\nmethod = file'), /method = file/);
});

test('a frame becomes levels 0..1, as many as the wave uses', () => {
    const line = Array.from({length: LEVELS}, (_, i) => i * 5).join(';') + ';';
    const levels = parseFrame(line);
    assert.equal(levels.length, LEVELS);
    assert.equal(levels[0], 0);
    assert.equal(levels[2], 0.1);
    // Fewer than expected: the last repeats; out of range: kept within 0..1.
    assert.deepEqual(parseFrame('50;150').slice(0, 3), [0.5, 1, 1]);
    assert.equal(parseFrame('-20')[0], 0);
});

test('anything else is not a frame', () => {
    assert.equal(parseFrame(''), null);
    assert.equal(parseFrame(';;'), null);
    assert.equal(parseFrame('a;b'), null);
    assert.equal(parseFrame(null), null);
});

test('a level between two is in between, and nothing is silence', () => {
    assert.equal(levelAt([0, 1], 0.5), 0.5);
    assert.equal(levelAt([0.2, 0.4, 0.6], 0), 0.2);
    assert.equal(levelAt([0.2, 0.4, 0.6], 1), 0.6);
    assert.equal(levelAt([0.2, 0.4, 0.6], 2), 0.6);
    assert.equal(levelAt(null, 0.5), 0);
    assert.equal(levelAt([], 0.5), 0);
});

test('the wave stands as high as the music is loud, also where a band is quiet', () => {
    // As cava gives real music: small numbers, the bass bands the smallest.
    const music = [0.04, 0.01, 0.03, 0.03, 0.03, 0.03, 0.24, 0.4, 0.08, 0.06, 0.15, 0.13, 0.14, 0.08, 0.08, 0.07];
    assert.ok(waveLevel(music, 0) > 0.4, `at the start: ${waveLevel(music, 0)}`);
    assert.ok(waveLevel(music, 0.47) > waveLevel(music, 0), 'higher at its loudest band');
    assert.ok(waveLevel(music, 0.47) <= 1);
    // Silence, and all but silence, is the plain line.
    assert.equal(waveLevel(new Array(16).fill(0), 0.5), 0);
    assert.equal(waveLevel(new Array(16).fill(0.005), 0.5), 0);
    assert.equal(waveLevel(null, 0.5), 0);
    assert.equal(waveLevel(new Array(16).fill(1), 0.5), 1);
});

test('the closed island\'s bars stand as high as their share of the bands, never gone', () => {
    // Silence, or no frame yet: every bar at its least.
    assert.deepEqual(barLevels(null, 4), [0.2, 0.2, 0.2, 0.2]);
    assert.deepEqual(barLevels(Array(LEVELS).fill(0), 4), [0.2, 0.2, 0.2, 0.2]);
    assert.deepEqual(barLevels(Array(LEVELS).fill(1), 4), [1, 1, 1, 1]);
    // Low notes on the left: only the first quarter of the bands is loud.
    const bass = barLevels(Array.from({length: LEVELS}, (_, i) => i < 4 ? 1 : 0), 4);
    assert.deepEqual(bass, [1, 0.2, 0.2, 0.2]);
    // More bars than bands: each still has one.
    assert.equal(barLevels([0.25], 3).length, 3);
    assert.ok(barLevels([0.25], 3).every(level => Math.abs(level - 0.6) < 1e-9));
    assert.deepEqual(barLevels([1], 0), []);
});

test('silence from cava while a song plays hands the bars back after a moment, until it hears music', () => {
    const heard = listener();
    const silent = new Array(16).fill(0);
    const music = silent.map((_, i) => (i === 3 ? 0.6 : 0.01));
    assert.equal(heard(music, 0), music);
    assert.equal(heard(silent, 100), silent, 'a rest in the music is shown as it is');
    assert.equal(heard(silent, 100 + SILENT_MS - 1), silent);
    assert.equal(heard(silent, 100 + SILENT_MS), null);
    assert.equal(heard(silent, 100 + SILENT_MS + 500), null);
    assert.equal(heard(music, 100 + SILENT_MS + 600), music);
    assert.equal(heard(silent, 100 + SILENT_MS + 700), silent, 'counted anew after music');
    assert.equal(heard(null, 0), null);
});

test('a cava that hears nothing yet leaves the bars dancing: never flat while a song plays', () => {
    const heard = listener();
    const silent = new Array(16).fill(0);
    const music = silent.map((_, i) => (i === 3 ? 0.6 : 0.01));
    assert.equal(heard(silent, 0), null, 'its first frames, silent');
    assert.equal(heard(silent, SILENT_MS - 1), null);
    assert.equal(heard(music, SILENT_MS), music);
    // Stopped (the song paused) and started again: silent until it hears the music, as at first.
    assert.equal(heard(null, SILENT_MS + 100), null);
    assert.equal(heard(silent, SILENT_MS + 200), null);
});
