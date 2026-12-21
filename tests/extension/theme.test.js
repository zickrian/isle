// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {dirname, resolve} from 'node:path';
import {test} from 'node:test';
import {fileURLToPath} from 'node:url';

import * as Theme from '../../gnome-extension/src/theme.js';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../../gnome-extension');

test('the schema offers Black, Glass, Clear Glass and Crystal, Black by default', () => {
    const schema = readFileSync(resolve(root, 'schemas/org.gnome.shell.extensions.isle.gschema.xml'), 'utf8');
    const key = schema.match(/<key name="island-theme"[\s\S]*?<\/key>/)[0];
    assert.deepEqual([...key.matchAll(/<choice value="([^"]+)"\/>/g)].map(m => m[1]), ['black', 'glass', 'clear', 'crystal']);
    assert.match(key, /<default>'black'<\/default>/);
});

test('glass, clear and crystal show what is behind them; black, and any name it doesn\'t know, is solid black', () => {
    for (const name of ['glass', 'clear', 'crystal']) {
        Theme.setTheme(name);
        assert.equal(Theme.translucent(), true);
        assert.ok(Theme.blur());
    }
    for (const name of ['black', 'gnome', '']) {
        Theme.setTheme(name);
        assert.equal(Theme.translucent(), false);
        assert.equal(Theme.blur(), null);
        assert.deepEqual(Theme.fill(), [0, 0, 0, 1]);
    }
});

test('clear glass keeps Isle\'s blur while letting more of the backdrop through than glass', () => {
    const tone = () => {
        const b = Theme.blur(), [r, , , a] = Theme.fill();
        const toned = b.lo + b.span * 0.3 ** b.gamma;
        return toned * (1 - a) + r * a;
    };
    Theme.setTheme('glass', 0);
    const glassRadius = Theme.blur().radius;
    const glassTone = tone();
    Theme.setTheme('clear', 100);
    assert.equal(Theme.blur().radius, glassRadius);
    assert.ok(tone() > glassTone);
    assert.ok(Theme.fill()[3] < 0.1);
});

test('white text stays readable on glass, clear glass and crystal over a white page', () => {
    // A backdrop as light as `l` (0..1) after the tone and the smoke, as glass.js draws it.
    const toned = l => {
        const b = Theme.blur(), [r, , , a] = Theme.fill();
        const hold = Math.min(1, Math.max(0, (l - b.knee) / (1 - b.knee)));
        const light = b.lo + b.span * l ** b.gamma * (1 - b.deep * hold * hold * (3 - 2 * hold));
        return light * (1 - a) + r * a;
    };
    const luminance = v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
    const contrast = l => 1.05 / (luminance(toned(l)) + 0.05);
    for (const [name, least] of [['glass', 7], ['clear', 4.5], ['crystal', 4.5]]) {
        Theme.setTheme(name, 0);
        // All the way from a black backdrop to a white one.
        for (let l = 0; l <= 1; l += 0.05)
            assert.ok(contrast(l) >= least, `${name} over a backdrop ${l.toFixed(2)} light: ${contrast(l).toFixed(1)}:1`);
    }
});

test('crystal has no smoke: what is behind keeps its colour, blurred less than Glass, in ripples, bent at the edge', () => {
    Theme.setTheme('glass', 0);
    const glass = Theme.blur();
    // The tint is Glass's alone.
    for (const tint of [0, 100]) {
        Theme.setTheme('crystal', tint);
        const b = Theme.blur();
        assert.equal(Theme.fill()[3], 0);
        // What is dark or middling comes through as it is, no hue moved; only what is light is held deeper.
        assert.deepEqual([b.lo, b.span, b.gamma, b.small, b.large, b.brightness], [0, 1, 1, 1, 1, 1]);
        assert.ok(b.knee >= 0.25 && b.deep > 0.5);
        // Enough that text in a window behind does not read through the island's own.
        assert.ok(b.radius >= 10 && b.radius < glass.radius);
        assert.ok(b.frost > 0 && b.ripple > b.frost);
        // A round bezel, its colours parted, under a line of light.
        assert.ok(b.lens > 0 && b.band >= b.lens && b.spread > 0);
        assert.ok(Theme.edge().top > Theme.edge().bottom);
    }
});

test('glass and clear glass have no ripples', () => {
    for (const [name, tint] of [['glass', 0], ['glass', 100], ['clear', 0]]) {
        Theme.setTheme(name, tint);
        assert.equal(Theme.blur().frost ?? 0, 0);
    }
});

test('the glass tint runs from clear glass to dark smoked glass, still blurred', () => {
    // How light a mid-grey backdrop ends up, after the tone and the smoke (as glass.js draws it).
    const tone = () => {
        const b = Theme.blur(), [r, , , a] = Theme.fill();
        const toned = b.lo + b.span * 0.3 ** b.gamma;
        return toned * (1 - a) + r * a;
    };
    Theme.setTheme('glass', 0);
    const clear = [...Theme.fill()], light = tone();
    assert.ok(Theme.blur());
    Theme.setTheme('glass', 100);
    assert.ok(Theme.blur() && tone() < light * 0.7);
    Theme.setTheme('glass', 50);
    const mid = tone();
    Theme.setTheme('glass', 100);
    assert.ok(mid < light && mid > tone());
    Theme.setTheme('black', 100);
    assert.deepEqual(Theme.fill(), [0, 0, 0, 1]);
    Theme.setTheme('glass', 0);
    assert.deepEqual(Theme.fill(), clear);
});
