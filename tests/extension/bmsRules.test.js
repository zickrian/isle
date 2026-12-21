// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {followedLook, legacyLook, panelPipeline, sameLook} from '../../gnome-extension/src/bmsRules.js';
import * as Theme from '../../gnome-extension/src/theme.js';

test('the top bar\'s pipeline follows GNOME\'s style only in auto mode', () => {
    const panel = {pipeline: 'mine', 'pipeline-auto-mode': true, 'pipeline-light': 'light', 'pipeline-dark': 'dark'};
    assert.equal(panelPipeline(panel, true), 'dark');
    assert.equal(panelPipeline(panel, false), 'light');
    assert.equal(panelPipeline({...panel, 'pipeline-auto-mode': false}, true), 'mine');
    assert.equal(panelPipeline({}, true), 'pipeline_default');
});

test('a pipeline comes to its first blur and its first colour', () => {
    assert.deepEqual(followedLook([
        {type: 'dual_kawase_blur', params: {unscaled_radius: 20, brightness: 0.8}},
        {type: 'color', params: {color: [1, 0.5, 0, 0.4]}},
        {type: 'color', params: {color: [0, 0, 0, 1]}},
    ]), {radius: 20, brightness: 0.8, color: [1, 0.5, 0, 0.4]});
    assert.deepEqual(followedLook([{type: 'refraction', params: {blur_radius: 12, tint_color: [0, 0, 1, 0.2]}}]),
        {radius: 12, brightness: 0.6, color: [0, 0, 1, 0.2]});
});

test('a missing, empty or malformed pipeline reads as Blur My Shell\'s default, within Isle\'s limits', () => {
    const fallback = {radius: 30, brightness: 0.6, color: null};
    for (const effects of [undefined, null, [], [null], [{}], [{params: {radius: 'x', color: 'red'}}], 'x'])
        assert.deepEqual(followedLook(effects), fallback);
    assert.deepEqual(followedLook([{params: {radius: 900, brightness: 7, color: [2, -1, 0.5, 0]}}]),
        {radius: 48, brightness: 1, color: null});
    assert.deepEqual(followedLook([{params: {radius: NaN, brightness: -3}}]), {radius: 30, brightness: 0, color: null});
});

test('an older Blur My Shell gives its sigma and brightness, the bar\'s own when customised', () => {
    assert.deepEqual(legacyLook({sigma: 30, brightness: 0.6}, {customize: true, sigma: 10, brightness: 0.9}),
        {radius: 10, brightness: 0.9, color: null});
    assert.deepEqual(legacyLook({sigma: 25, brightness: 0.5}, {customize: false, sigma: 10}), {radius: 25, brightness: 0.5, color: null});
});

test('looks compare by value', () => {
    const look = followedLook([{params: {radius: 5, color: [1, 1, 1, 0.5]}}]);
    assert.equal(sameLook(look, followedLook([{params: {radius: 5, color: [1, 1, 1, 0.5]}}])), true);
    assert.equal(sameLook(look, {...look, color: [1, 1, 1, 0.4]}), false);
    assert.equal(sameLook(null, null), true);
    assert.equal(sameLook(look, null), false);
});

test('a followed look replaces the chosen one and gives it back; a light colour stays thin under white text', () => {
    Theme.setTheme('black');
    Theme.setFollowed(followedLook([{params: {radius: 30, brightness: 0.6, color: [0.1, 0.1, 0.1, 0.5]}}]));
    assert.equal(Theme.name(), 'followed');
    assert.equal(Theme.translucent(), true);
    assert.equal(Theme.blur().radius, 30);
    assert.equal(Theme.blur().span, 0.6);
    assert.deepEqual(Theme.fill(), [0.1, 0.1, 0.1, 0.5]);
    Theme.setFollowed(followedLook([{params: {color: [1, 1, 1, 0.5]}}]));
    assert.equal(Theme.fill()[3], 0.18);
    Theme.setFollowed(followedLook([{params: {radius: 0, brightness: 0}}]));
    assert.ok(Theme.blur().radius >= 1 && Theme.blur().span >= 0.2);
    Theme.setFollowed(null);
    assert.equal(Theme.name(), 'black');
    assert.equal(Theme.translucent(), false);
    assert.equal(Theme.followedLight(), 1);
});
