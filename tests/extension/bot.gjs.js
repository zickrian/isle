// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The assistant's shapes and colours, drawn with Cairo: `gjs -m tests/extension/bot.gjs.js`.

import {Bot, NATURAL, SHAPES, paletteFor} from '../../gnome-extension/src/bot.js';

let failures = 0;
function check(what, ok) {
    if (ok)
        return;
    failures++;
    printerr(`FAIL ${what}`);
}

/** Whether (x, y) is within the closed outline `points` ([x0, y0, x1, y1…]). */
function inside(points, x, y) {
    let within = false;
    for (let i = 0, n = points.length / 2; i < n; i++) {
        const ax = points[2 * i], ay = points[2 * i + 1], bx = points[2 * ((i + 1) % n)], by = points[2 * ((i + 1) % n) + 1];
        if ((ay > y) !== (by > y) && x < ax + (bx - ax) * (y - ay) / (by - ay))
            within = !within;
    }
    return within;
}

// In body radii at an eye size of 1, as bot.js places them (and scripts/bot-mascots.py fits them): each eye's
// middle half the distance between them from the face's middle; how far they travel as it looks about; half an
// eye at its largest (surprised, a loud voice).
const APART = 0.318, TRAVEL = [0.34, 0.29], HALF = [0.2, 0.36], DIAGONAL = 0.85;

for (const [name, {outline, eyes: {x, y, size}}] of Object.entries(SHAPES)) {
    const off = [];
    // Round each eye, a rounded shape as tall as HALF: points along its edge, at every look.
    for (const side of [-1, 1]) for (const lookX of [-1, 0, 1]) for (const lookY of [-1, 0, 1]) for (let k = 0; k < 16; k++) {
        const a = k / 16 * 2 * Math.PI;
        // Looking to a corner, the head turns both ways a little less than to a side alone (a turn on a ball).
        const corner = lookX && lookY ? DIAGONAL : 1;
        const px = x + size * (side * APART + corner * lookX * TRAVEL[0] + Math.cos(a) * HALF[0]);
        const py = y + size * (corner * lookY * TRAVEL[1] + Math.sin(a) * HALF[1]);
        if (!inside(outline, px, py))
            off.push([px.toFixed(2), py.toFixed(2)]);
    }
    check(`${name}: its eyes stay on its body wherever it looks (off at ${JSON.stringify(off.slice(0, 2))})`, off.length === 0);
}

// Natural: an object in its own colours, a round shape as Cloud.
for (const [name, {natural}] of Object.entries(SHAPES)) {
    const palette = paletteFor(NATURAL, 'match', name);
    if (natural) {
        check(`${name}: its own colours`, palette.partsOf === name && palette.parts.length === natural.parts.length);
        check(`${name}: dark eyes on its face`, palette.eyes[0] < 0.5);
    } else {
        check(`${name}: Cloud in Natural`, palette.parts === null && palette.base.every(v => v > 0.9));
    }
}
check('a colour of its own paints it whole', paletteFor('#ffffff', 'match', 'sprout').parts === null);
check('white is white', paletteFor('cloud', 'match', 'cat').base.every(v => v > 0.9));

// A new palette: the body's colour moves to it over the morph, never at once; the parts come in once it has its shape.
const bot = new Bot({shape: 'cat', palette: paletteFor('cloud', 'match', 'cat')});
let t = 0;
for (; t < 1; t += 1 / 60)
    bot.step(t, null);
bot.palette = paletteFor(NATURAL, 'match', 'rocket');
bot.setShape('rocket');
bot.step(t += 1 / 60, null);
const early = bot._shown.base[0];
check('the colour does not jump to the new one', Math.abs(early - bot.palette.base[0]) > 0.005 || bot.palette.base[0] > 0.9);
check('the parts wait for the shape', bot._partsIn === 0);
for (; t < 3; t += 1 / 60)
    bot.step(t, null);
check('in the end, the new colour', bot._shown.base.every((v, i) => Math.abs(v - bot.palette.base[i]) < 0.01));
check('in the end, the parts in', bot._partsIn === 1);
// Only the glow changed: the parts stay as they are.
bot.palette = paletteFor(NATURAL, 'classic', 'rocket');
check('another glow keeps the parts', bot._partsIn === 1);

if (failures) {
    printerr(`${failures} failed`);
    imports.system.exit(1);
}
print('bot: all passed');
