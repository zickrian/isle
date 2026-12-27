// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';

import * as Palette from '../../gnome-extension/src/palette.js';
import * as Theme from '../../gnome-extension/src/theme.js';

const hex = rgb => `#${rgb.map(c => Math.round(c * 255).toString(16).padStart(2, '0')).join('')}`.toUpperCase();
const firstFill = name => /fill="(#[0-9A-Fa-f]{6})"/.exec(readFileSync(new URL(`../../gnome-extension/icons/${name}.svg`, import.meta.url), 'utf8'))[1].toUpperCase();

test('each AI is shown in the colour of its own mark', () => {
    assert.equal(hex(Palette.AI.claude), firstFill('isle-claude'));
    assert.equal(hex(Palette.AI.agy), firstFill('isle-agy'));
    assert.equal(hex(Palette.AI.codex), '#10A37F');
});

test('an AI colour stays itself on glass, where Isle\'s own signal colours are lifted', () => {
    const colors = {neutral: Palette.WHITE, good: Palette.GREEN, ...Palette.AI};
    Theme.setTheme('glass');
    try {
        assert.deepEqual(Theme.toneColor('claude', colors), Palette.AI.claude);
        assert.deepEqual(Theme.toneColor('codex', colors), Palette.AI.codex);
        assert.notDeepEqual(Theme.toneColor('good', colors), Palette.GREEN);
        assert.deepEqual(Theme.toneColor(undefined, colors), Palette.WHITE);
        assert.deepEqual(Theme.toneColor('toString', colors), Palette.WHITE);
    } finally {
        Theme.setTheme('black');
    }
    assert.deepEqual(Theme.toneColor('good', colors), Palette.GREEN);
});

test('black words have a light ground in their own rule', () => {
    const css = readFileSync(new URL('../../gnome-extension/stylesheet.css', import.meta.url), 'utf8').replace(/\/\*[^]*?\*\//g, '');
    const bare = [...css.matchAll(/([^{}]+)\{([^}]*)\}/g)]
        .filter(([, , body]) => /(^|[;\s])color: #000000/.test(body) && !/background-color: #/.test(body))
        .flatMap(([, selectors]) => selectors.split(',').map(selector => selector.trim()));
    // A chosen timer preset's ground is a widget of its own, which slides under it (choices.js); a chosen list's is the
    // chip its words are in.
    assert.match(css, /\n\.isle-task-chips \.isle-task-list:checked \{ background-color: #ffffff; \}/);
    const grounded = ['.isle-timer-preset:checked', '.isle-task-chips .isle-task-list:checked .'];
    assert.deepEqual(bare.filter(selector => !grounded.some(part => selector.includes(part))), []);
});
