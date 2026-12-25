// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';

import {cardWidth} from '../../gnome-extension/src/homeRules.js';
import {TILES, diskLevel, diskShare, shownTiles, tileParts, tilePlaces} from '../../gnome-extension/src/systemTileRules.js';

const read = {share: 0.5, text: '50%', missing: false};
const unread = {share: 0, text: '—', missing: false};
const missing = {share: 0, text: '—', missing: true};

test('the System card is tiles until Settings says bars', () => {
    const schema = readFileSync('gnome-extension/schemas/org.gnome.shell.extensions.isle.gschema.xml', 'utf8');
    const key = schema.match(/<key name="system-card-look"[\s\S]*?<\/key>/)[0];
    assert.deepEqual([...key.matchAll(/<choice value="([^"]+)"\/>/g)].map(m => m[1]), ['bars', 'tiles']);
    assert.match(key, /<default>'tiles'<\/default>/);
});

test('a metric switched off or that nothing tells has no tile; one not read yet keeps its place', () => {
    assert.deepEqual(shownTiles({cpu: read, gpu: read, memory: read, disk: read}), TILES.map(([name]) => name));
    assert.deepEqual(shownTiles({cpu: unread, gpu: unread, memory: read, disk: unread}), ['cpu', 'gpu', 'memory', 'disk']);
    assert.deepEqual(shownTiles({cpu: read, gpu: missing, memory: read, disk: read}), ['cpu', 'memory', 'disk']);
    assert.deepEqual(shownTiles({cpu: null, gpu: null, memory: null, disk: missing}), []);
});

test('tiles fill the card on whole pixels, a gap apart, all as tall', () => {
    for (const [width, height, gap] of [[148, 94, 6], [161, 94, 6], [333, 151, 6], [241.5, 141, 9].map(Math.floor)]) {
        for (let count = 1; count <= 4; count++) {
            const places = tilePlaces(count, {width, height, gap});
            assert.equal(places.length, count);
            for (const place of places) {
                assert.ok(Object.values(place).every(Number.isInteger));
                assert.equal(place.height, Math.floor((height - gap) / 2));
                assert.ok(place.x >= 0 && place.x + place.width <= width && place.y + place.height <= height);
            }
            // Every row reaches both sides, a gap between its two.
            for (const y of new Set(places.map(place => place.y))) {
                const row = places.filter(place => place.y === y);
                assert.equal(row[0].x, 0);
                assert.equal(row.at(-1).x + row.at(-1).width, width);
                if (row.length > 1)
                    assert.ok([gap, gap + 1].includes(row[1].x - row[0].width) && row[0].width === row[1].width);
            }
        }
    }
});

test('four go two by two; three close up, the last across; two take a row each', () => {
    const rows = count => {
        const places = tilePlaces(count, {width: 148, height: 94, gap: 6});
        return [...new Set(places.map(place => place.y))].map(y => places.filter(place => place.y === y).length);
    };
    assert.deepEqual([1, 2, 3, 4].map(rows), [[1], [1, 1], [2, 1], [2, 2]]);
});

test('the ring has its full size where the words leave it room, and gives way to them in a tight tile', () => {
    assert.deepEqual(tileParts(140, false), {x: 8, ring: 28, words: 44, beside: true});
    assert.deepEqual(tileParts(94, false), {x: 8, ring: 28, words: 44, beside: false});
    assert.deepEqual(tileParts(153, true), {x: 10, ring: 36, words: 56, beside: true});
    assert.deepEqual(tileParts(77, false), {x: 5, ring: 24, words: 34, beside: false});
    for (const [large, words] of [[false, 41], [true, 45]]) {
        for (let width = large ? 84 : 71; width < 340; width++) {
            const parts = tileParts(width, large);
            assert.ok(parts.x + parts.ring < parts.words);
            assert.ok(width - parts.words >= words, `${width}: ${width - parts.words} for the words`);
        }
    }
});

test('the narrowest System card still holds its tiles’ words whole', () => {
    for (const [large, words] of [[false, 41], [true, 45]]) {
        // Its content: less the card's padding (10 px) at each side.
        const [{width}] = tilePlaces(4, {width: cardWidth('system', large) - 20, height: 90, gap: 6});
        assert.ok(width - tileParts(width, large).words >= words, `${width} px wide`);
    }
});

test('a disk’s share is of what a user may fill, and nothing when it is not told', () => {
    assert.equal(diskShare(75, 25), 0.75);
    assert.equal(diskShare(0, 10), 0);
    for (const [used, free] of [[null, 10], [10, null], [0, 0], [-1, 10], [undefined, undefined]])
        assert.equal(diskShare(used, free), null);
});

test('an ordinary disk is calm; it warns near full', () => {
    assert.deepEqual([0, 0.71, 0.899, 0.9, 0.949, 0.95, 1].map(diskLevel),
        ['calm', 'calm', 'calm', 'warm', 'warm', 'hot', 'hot']);
});
