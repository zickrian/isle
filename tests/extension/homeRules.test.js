// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {CARD_PAGES, EDGE, GAP, ONE_ROW_CARDS, SIDE_ROOM, SIZES, balancedRows, cardWidth, cardWidths, homeLayout, homeLeast, islandRoom,
    placeCards, rowWidth, slotRows, slotsOf}
    from '../../gnome-extension/src/homeRules.js';
import {DEFAULT_ORDER} from '../../gnome-extension/src/pageOrder.js';
import {textZoom} from '../../gnome-extension/src/textSizeRules.js';

const ALL = DEFAULT_ORDER.filter(name => !['home', 'agents', 'shelf'].includes(name));
const DISPLAYS = [[1280, 800], [1366, 768], [1920, 1080], [2560, 1440], [3440, 1440], [3840, 2160]];
const SHOULDER = 22;

test('notifications can appear alone or alongside other cards on Home', () => {
    assert.deepEqual(homeLayout({pages: ['notifications'], monitor: 1280}).cards, ['notifications']);
    assert.deepEqual(homeLayout({pages: ['music', 'notifications', 'focus'], monitor: 1920}).cards,
        ['music', 'notifications', 'focus']);
});

test('Shelf keeps its tab but never has a Home card', () => {
    assert.deepEqual(homeLayout({pages: ['shelf'], monitor: 1920}).cards, []);
    assert.deepEqual(homeLayout({pages: ['focus', 'shelf', 'calendar'], monitor: 1920}).cards, ['focus', 'calendar']);
});

test('eligible Home cards follow tab order; music and the calendar are wider', () => {
    assert.deepEqual(CARD_PAGES, ALL);
    assert.deepEqual(cardWidths('music'), [224, 256]);
    assert.deepEqual(cardWidths('calendar'), [164, 176]);
    assert.deepEqual(cardWidths('system'), [176, 188]);
    assert.deepEqual(cardWidths('focus'), [152, 168]);
    assert.deepEqual(cardWidths('music', true), [248, 288]);
    assert.deepEqual(cardWidths('calendar', true), [180, 196]);
    assert.deepEqual(cardWidths('system', true), [200, 208]);
    assert.deepEqual(cardWidths('devices', true), [168, 188]);
    assert.equal(rowWidth(['music', 'focus', 'calendar']), 20 + 224 + 8 + 152 + 8 + 164 + 20);
});




test('on every display, scale and Text Size it fits, even, with whole cards in order', () => {
    for (const [width, height] of DISPLAYS) {
        for (const scale of [1, 2]) {
            const logical = [width / scale, height / scale];
            for (const text of [1, 1.25, 1.5, 1.75, 2]) {
                for (const large of [false, true]) {
                    const size = large ? SIZES.large : SIZES.standard;
                    const zoom = textZoom(text, [logical], {widest: 720 + (large ? 120 : 0) + 2 * SHOULDER,
                        tallest: size.page + 20 + 48, usual: 600});
                    for (const count of [1, 3, 6, ALL.length]) {
                        const pages = ALL.slice(0, count);
                        const what = `${width}x${height}@${scale} text ${text} ${large ? 'large' : 'standard'} ${count} pages`;
                        // The page down to the middle of the display, below a 48 px header (as the controller's room).
                        const room = logical[1] / zoom / 2 - 48 - 20;
                        const layout = homeLayout({pages, monitor: logical[0], large, zoom, shoulder: SHOULDER, height: room});
                        assert.equal(layout.width % 2, 0, `${what}: even`);
                        // Its outline (shoulders too) and 16 px each side within the display.
                        assert.ok((layout.width + 2 * SHOULDER) * zoom + 2 * SIDE_ROOM <= logical[0] + 1e-9,
                            `${what}: ${layout.width} at ${zoom} passes the display`);
                        assert.deepEqual(layout.cards, pages.slice(0, layout.cards.length), `${what}: in order`);
                        assert.deepEqual(layout.rows.flat(), layout.cards, `${what}: rows in order`);
                        for (const row of layout.rows)
                            assert.ok(rowWidth(row, large) <= layout.width, `${what}: cards within`);
                        assert.ok(layout.height <= Math.max(size.page, room), `${what}: no lower than the middle`);
                        const counts = layout.rows.map(row => row.length);
                        const slots = layout.rows.map(slotsOf);
                        if (layout.rows.length === 2) {
                            assert.ok(slots[0] >= slots[1] - 1 && Math.abs(slots[0] - slots[1]) <= 2, `${what}: balanced slots ${slots}`);
                        } else if (layout.rows.length > 2) {
                            assert.ok(Math.max(...counts) - Math.min(...counts) <= 1 && counts.every((n, at) => !at || n <= counts[at - 1]),
                                `${what}: balanced ${counts}`);
                        }
                        // Left out only when even another row would pass the middle of the display.
                        if (layout.cards.length < pages.length)
                            assert.ok(layout.height + size.page - 6 + 8 > room, `${what}: dropped one with room for a row`);
                        assert.ok(layout.cards.length >= 1, `${what}: at least one card`);
                    }
                }
            }
        }
    }
});


test('a pill has no shoulders: the same room less them', () => {
    assert.equal(islandRoom({monitor: 1366}), 1334);
    assert.equal(islandRoom({monitor: 1366, shoulder: SHOULDER}), 1290);
    assert.equal(islandRoom({monitor: 1366, zoom: 1.5, shoulder: SHOULDER}), 844);
});

test('beside the top bar’s own items the island keeps 8 px clear of the wider side, never less room than 16', () => {
    // Activities' pill ends at 35: 43 clear each side, so 1366 − 86 less the shoulders.
    assert.equal(islandRoom({monitor: 1366, shoulder: SHOULDER, side: 43}), 1236);
    // Nine cards then take their two rows on 1366, never touching it.
    const layout = homeLayout({pages: ALL, monitor: 1366, shoulder: SHOULDER, side: 43, height: 768 / 2 - 68});
    assert.deepEqual(layout.rows.map(row => row.length), [4, 5]);
    assert.ok(layout.width + 2 * SHOULDER + 2 * 43 <= 1366);
    // Narrower boxes than 8 px short of 16 change nothing.
    assert.equal(islandRoom({monitor: 1366, shoulder: SHOULDER, side: 16}), islandRoom({monitor: 1366, shoulder: SHOULDER}));
});

const margins = (cards, width) => [cards[0].x, width - (cards[cards.length - 1].x + cards[cards.length - 1].width)];

test('one and two cards fill Home on Standard and Large, keeping only the page padding', () => {
    const two = placeCards([[184, 232], [184, 232]], {width: 600});
    assert.deepEqual(two.map(card => card.width), [276, 276]);
    assert.deepEqual(margins(two, 600), [20, 20]);
    const large = cardWidths('focus', true);
    assert.deepEqual(placeCards([large], {width: 720}), [{x: 20, width: 680}]);
    assert.deepEqual(placeCards([large, large], {width: 720}), [{x: 20, width: 336}, {x: 364, width: 336}]);
    // Music and two cards in 604: 604 − 40 − 544 = 20 over, 6 each and the 2 left shared out.
    assert.deepEqual(placeCards([[224, 256], [152, 168], [152, 168]], {width: 604}),
        [{x: 20, width: 231}, {x: 259, width: 159}, {x: 426, width: 158}]);
    const one = placeCards([[184, 232]], {width: 600});
    assert.deepEqual(one, [{x: 20, width: 560}]);
    // Room for them exactly: as they are, 20 in from each side and 8 apart.
    assert.deepEqual(placeCards([[184, 232], [184, 232]], {width: 416}), [{x: 20, width: 184}, {x: 212, width: 184}]);
    assert.equal(GAP, 8);
});

test('any number of cards in any room: whole pixels, within their sizes, equal margins, never narrower', () => {
    const kinds = [[224, 256], [164, 176], [152, 168]];
    for (let count = 1; count <= 10; count++) {
        const cards = Array.from({length: count}, (_, at) => kinds[at % 3]);
        const natural = 40 + cards.reduce((sum, [ideal]) => sum + ideal, 0) + 8 * (count - 1);
        for (let width = natural; width <= natural + 900; width++) {
            const placed = placeCards(cards, {width});
            const [left, right] = margins(placed, width);
            assert.ok(left === EDGE && right === EDGE, `${count} cards in ${width}: margins ${left} / ${right}`);
            placed.forEach(({x, width: size}, at) => {
                assert.ok(Number.isInteger(x) && Number.isInteger(size), `${count} in ${width}: whole pixels`);
                assert.ok(size >= cards[at][0], `${count} in ${width}: card ${at} ${size}`);
                if (at)
                    assert.equal(x - (placed[at - 1].x + placed[at - 1].width), GAP);
            });
        }
    }
});

test('Home needs no more room than the lyrics do, so it never makes Text Size smaller', () => {
    assert.equal(homeLeast(), 600);
    assert.equal(homeLeast(true), 720);
});

test('up to three cards one row, from four two, balanced by width (music counts two), the top the larger half', () => {
    assert.equal(ONE_ROW_CARDS, 3);
    const rows = pages => homeLayout({pages, monitor: 3840}).rows;
    const withMusic = ALL;
    const without = ALL.filter(name => name !== 'music');
    assert.deepEqual([1, 2, 3, 4, 5, 6, 7, 8, 9].map(n => rows(withMusic.slice(0, n)).map(row => row.length)),
        [[1], [2], [3], [2, 2], [2, 3], [3, 3], [3, 4], [4, 4], [4, 5]]);
    assert.deepEqual([1, 2, 3, 4, 5, 6, 7, 8].map(n => rows(without.slice(0, n)).map(row => row.length)),
        [[1], [2], [3], [2, 2], [3, 2], [3, 3], [4, 3], [4, 4]]);
    for (const pages of [withMusic, without, [...without.slice(0, 3), 'music'], [...without.slice(0, 5), 'music']]) {
        for (let n = 1; n <= pages.length; n++) {
            const cards = pages.slice(0, n);
            const split = slotRows(cards);
            const slots = split.map(slotsOf);
            assert.equal(split.length, n <= 3 ? 1 : 2, `${cards}`);
            assert.deepEqual(split.flat(), cards);
            if (split.length === 2) {
                assert.ok(slots[0] >= slots[1] - 1 && Math.abs(slots[0] - slots[1]) <= 2, `${cards}: ${slots}`);
                // Never the music card alone in its row, stretched into a banner.
                assert.ok(split.every(row => row.length > 1 || row[0] !== 'music'), `${cards}: ${JSON.stringify(split)}`);
            }
        }
    }
    // Music and two cards: one row. Music last of four: with the card before it, not alone.
    assert.deepEqual(slotRows(['music', 'focus', 'calendar']), [['music', 'focus', 'calendar']]);
    assert.deepEqual(slotRows(['focus', 'calendar', 'reminders', 'music']), [['focus', 'calendar'], ['reminders', 'music']]);
});

test('the island is as wide as its row at the cards’ preferred widths, not the display', () => {
    // All nine on a 3840 display, as wide as the wider row: the calendar 176, three of 168, System 188, four gaps.
    assert.equal(homeLayout({pages: ALL, monitor: 3840}).width, 40 + 176 + 3 * 168 + 188 + 4 * 8);
    // Never past the display: a row too wide for its room at preferred widths takes the room, the cards between their
    // least and preferred widths.
    const narrow = homeLayout({pages: ALL, monitor: 900, shoulder: SHOULDER});
    assert.ok(narrow.width <= islandRoom({monitor: 900, shoulder: SHOULDER}));
    for (const row of narrow.rows)
        assert.ok(rowWidth(row) <= narrow.width);
});

test('the island is as wide as its widest row wants, at least as the usual open island and the header', () => {
    // Three cards at their preferred widths, one row: 40 + 256 + 168 + 176 + 16.
    assert.deepEqual(homeLayout({pages: ['music', 'focus', 'calendar'], monitor: 1920}),
        {cards: ['music', 'focus', 'calendar'], rows: [['music', 'focus', 'calendar']], width: 656, height: 150});
    // Home's own four (Notifications, Timer, Reminders, Calendar): two and two, the usual width (720 on Large).
    const own = ['notifications', 'focus', 'reminders', 'calendar'];
    assert.deepEqual(homeLayout({pages: own, monitor: 1920}).rows, [['notifications', 'focus'], ['reminders', 'calendar']]);
    assert.equal(homeLayout({pages: own, monitor: 1920}).width, 600);
    assert.equal(homeLayout({pages: own, monitor: 1920, large: true}).width, 720);
    // Three without music: one row, 40 + 3 × 168 + 16.
    assert.equal(homeLayout({pages: ['notifications', 'focus', 'reminders'], monitor: 1920}).width, 600);
    // Two (472 at their preferred widths) and one: the usual 600 (720 on Large), or a wider header (676, made even).
    assert.equal(homeLayout({pages: ['music', 'focus'], monitor: 1920}).width, 600);
    assert.equal(homeLayout({pages: ['focus'], monitor: 1920}).width, 600);
    assert.equal(homeLayout({pages: ['focus'], monitor: 1920, large: true}).width, 720);
    assert.equal(homeLayout({pages: ['focus'], monitor: 1920, header: 675}).width, 676);
});

test('a third row only when the display is too narrow for two: as few as fit, balanced, the earlier taking one more', () => {
    // Nine: two rows (four and five, five slots each) on 1024 and wider, three on 800.
    const rows = (monitor, pages = ALL) => homeLayout({pages, monitor, shoulder: SHOULDER, height: 1080 / 2 - 68}).rows
        .map(row => row.length);
    assert.deepEqual(rows(2560), [4, 5]);
    assert.deepEqual(rows(1920), [4, 5]);
    assert.deepEqual(rows(1366), [4, 5]);
    assert.deepEqual(rows(1024), [4, 5]);
    assert.deepEqual(rows(800), [3, 3, 3]);
    assert.deepEqual(rows(1366, ALL.slice(0, 4)), [2, 2]);
    // A further row: the page's 150 less its 6 px top, and the 8 px gap (210 and 204 on Large).
    assert.equal(homeLayout({pages: ALL, monitor: 800, shoulder: SHOULDER}).height, 150 + 2 * (144 + 8));
    assert.equal(homeLayout({pages: ALL, monitor: 800, shoulder: SHOULDER, large: true}).height, 210 + 2 * (204 + 8));
    assert.deepEqual(balancedRows(['a', 'b', 'c', 'd', 'e', 'f', 'g'], 3), [['a', 'b', 'c'], ['d', 'e'], ['f', 'g']]);
});

test('cards are left out, whole and from the end, only when the rows would pass the height', () => {
    // Room for one row on 1366: the seven that fit it at their least widths (1236 of 1290).
    assert.deepEqual(homeLayout({pages: ALL, monitor: 1366, shoulder: SHOULDER, height: 150}).rows.map(row => row.length), [7]);
    // 800 with room for two rows: seven (three and four, five slots each); for three: all nine.
    assert.deepEqual(homeLayout({pages: ALL, monitor: 800, shoulder: SHOULDER, height: 302}).rows.map(row => row.length), [3, 4]);
    assert.equal(homeLayout({pages: ALL, monitor: 800, shoulder: SHOULDER, height: 454}).cards.length, 9);
    // 800 × 600 leaves room for one row: three. 1024 × 768 and 1280 × 800 hold all nine in two.
    assert.equal(homeLayout({pages: ALL, monitor: 800, shoulder: SHOULDER, height: 600 / 2 - 68}).cards.length, 3);
    assert.equal(homeLayout({pages: ALL, monitor: 1024, shoulder: SHOULDER, height: 768 / 2 - 68}).cards.length, 9);
    assert.equal(homeLayout({pages: ALL, monitor: 1280, shoulder: SHOULDER, height: 800 / 2 - 68}).cards.length, 9);
});
