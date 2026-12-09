// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {GLOW_BAND, Reveal, glowColor, glowMarkup, visibleLength} from '../../gnome-extension/src/textGlow.js';

const COLORS = [[1, 0, 0], [0, 0, 1]];
/** What a reader sees: the markup without its tags. */
const plain = markup => markup.replace(/<[^>]*>/g, '');

test('tags are not counted and an entity is one character', () => {
    assert.equal(visibleLength('a<b>bc</b> &amp; d'), 7);
    assert.equal(visibleLength(''), 0);
});

test('the words stay the same, whatever glows', () => {
    const markup = 'Paris is the <b>capital</b> of France &amp; <span font_family="monospace">more</span>.';
    for (const head of [0, 5, 17, 400])
        assert.equal(plain(glowMarkup(markup, head, COLORS)), plain(markup));
});

test('what the white has passed is left as written', () => {
    const markup = 'one <b>two</b> three';
    assert.equal(glowMarkup(markup, visibleLength(markup), COLORS), markup);
    assert.ok(glowMarkup(markup, 4, COLORS).startsWith('one <b>'));
});

test('the newest words are coloured, in spans that close before each tag', () => {
    const lit = glowMarkup('ab<b>cd</b>', 0, COLORS);
    assert.match(lit, /^<span foreground="#[0-9a-f]{6}">/);
    const depth = [...lit.matchAll(/<(\/?)(span|b)\b[^>]*>/g)].reduce((stack, [, closing, name]) => {
        if (!closing)
            return [...stack, name];
        assert.equal(stack.at(-1), name);
        return stack.slice(0, -1);
    }, []);
    assert.deepEqual(depth, []);
});

test('colour is strongest a band past the white and none at it', () => {
    assert.equal(glowColor(COLORS, 0, 0), '#ffffff');
    assert.notEqual(glowColor(COLORS, 0, 1), '#ffffff');
    const text = 'x'.repeat(GLOW_BAND * 2);
    const spans = [...glowMarkup(text, 0, [[1, 0, 0]]).matchAll(/foreground="(#[0-9a-f]{6})"/g)].map(match => match[1]);
    assert.equal(spans.at(-1), glowColor([[1, 0, 0]], 0, 1));
    assert.ok(spans.length > 2);
});

test('no colours, no glow', () => {
    assert.equal(glowMarkup('abc', 0, []), 'abc');
});

test('the white follows the writing and catches up', () => {
    const reveal = new Reveal();
    reveal.extend(100, true);
    assert.ok(reveal.lit);
    let frames = 0;
    while (reveal.step(1 / 60))
        frames++;
    assert.equal(reveal.head, 100);
    assert.ok(frames > 20 && frames < 240, `${frames} frames`);
    reveal.extend(120);
    assert.equal(reveal.head, 100);
    reveal.extend(50, true);
    assert.equal(reveal.head, 0);
    reveal.finish();
    assert.equal(reveal.lit, false);
    assert.equal(reveal.step(1), false);
});
