// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Cava's config and output for the seekbar's wave: `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {FRAMERATE, LEVELS, buildConfig, levelAt, parseFrame, waveLevel} from '../../gnome-extension/src/cavaCore.js';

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
