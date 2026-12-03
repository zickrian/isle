// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The assistant's object shapes: `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {dirname, resolve} from 'node:path';
import {test} from 'node:test';
import {fileURLToPath} from 'node:url';

import {MASCOTS} from '../../gnome-extension/src/botMascots.js';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../../gnome-extension');
/** As SAMPLES in bot.js. */
const SAMPLES = Number(readFileSync(resolve(root, 'src/bot.js'), 'utf8').match(/^const SAMPLES = (\d+);$/m)[1]);

test('each shape is an outline of as many points as the bot draws, within its drawing', () => {
    for (const [name, {label, outline, eyes}] of Object.entries(MASCOTS)) {
        assert.ok(label, name);
        assert.equal(outline.length, 2 * SAMPLES, name);
        // The drawing is 1.2 radii from the middle to each side (HEAD in bot.js).
        assert.ok(outline.every(value => Number.isFinite(value) && Math.abs(value) <= 1.05), name);
        // It starts on the right, at the middle's height, and goes round clockwise, as the round shapes do.
        assert.ok(outline[0] > 0 && Math.abs(outline[1]) < 0.05, `${name} starts at ${outline[0]}, ${outline[1]}`);
        let area = 0;
        for (let i = 0; i < SAMPLES; i++) {
            const j = (i + 1) % SAMPLES;
            area += outline[2 * i] * outline[2 * j + 1] - outline[2 * j] * outline[2 * i + 1];
        }
        assert.ok(area > 0, `${name} goes round the other way`);
        assert.ok(Math.abs(eyes.x) < 0.6 && Math.abs(eyes.y) < 0.6 && eyes.size >= 0.5 && eyes.size <= 1, name);
    }
});

test('each shape has its own colours: its face\'s, and closed parts within reach of the body', () => {
    const colour = /^#[0-9a-f]{6}$/;
    for (const [name, {natural}] of Object.entries(MASCOTS)) {
        assert.match(natural.face, colour, name);
        // The eyes are dark: the face they sit on is never a dark colour.
        const [r, g, b] = [1, 3, 5].map(i => parseInt(natural.face.slice(i, i + 2), 16) / 255);
        assert.ok(0.2126 * r + 0.7152 * g + 0.0722 * b >= 0.42, `${name}'s face is dark`);
        for (const {color, paths} of natural.parts) {
            assert.match(color, colour, name);
            assert.ok(paths.length > 0 && paths.every(path => path.length >= 6 && path.length % 2 === 0 && path.every(Number.isFinite)), name);
        }
    }
});

test('Settings may store every shape', () => {
    const schema = readFileSync(resolve(root, 'schemas/org.gnome.shell.extensions.isle.gschema.xml'), 'utf8');
    const choices = [...schema.match(/<key name="bot-shape"[\s\S]*?<\/choices>/)[0].matchAll(/<choice value="([^"]+)"/g)].map(m => m[1]);
    for (const name of Object.keys(MASCOTS))
        assert.ok(choices.includes(name), name);
});
