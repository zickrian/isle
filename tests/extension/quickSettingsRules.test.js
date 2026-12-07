// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// How the Quick Settings page lays out GNOME's items: `node --test "tests/extension/*.test.js"`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {
    DETAIL_HEIGHT, GAP, HEADER_GAP, HEADER_HEIGHT, GRID_MAX_HEIGHT, PAGE_BOTTOM, LARGE_DETAIL_HEIGHT, LARGE_GRID_MAX_HEIGHT, LARGE_QUICK_WIDTH, PAGE_TOP, QUICK_WIDTH,
    SLIDER_HEIGHT, TILE_COLUMNS, TILE_HEIGHT, batteryText, bodyHeight, classify, closesIsland, detailHeightFor, footerOrder, layoutFor,
    orderTiles, pageHeightFor, quickWidthFor, sliderRows, tileId, tileText,
} from '../../gnome-extension/src/quickSettingsRules.js';

const item = (kind, name, visible = true) => ({kind, name, visible});

test('toggles become tiles, sliders sliders, the system item is kept apart, in GNOME’s order', () => {
    const {tiles, sliders, system} = classify([
        item('system', 'system'), item('slider', 'volume'), item('slider', 'brightness'),
        item('menu-toggle', 'wifi'), item('menu-toggle', 'bluetooth'), item('toggle', 'night'), item('other', 'gap'),
    ]);
    assert.deepEqual(tiles.map(i => i.name), ['wifi', 'bluetooth', 'night']);
    assert.deepEqual(sliders.map(i => i.name), ['volume', 'brightness']);
    assert.equal(system.name, 'system');
});

test('invisible toggles and sliders are dropped, and the placeholder never shows', () => {
    const {tiles, sliders} = classify([
        item('toggle', 'a', false), item('toggle', 'b'), item('slider', 'c', false), item('other', 'd'),
    ]);
    assert.deepEqual(tiles.map(i => i.name), ['b']);
    assert.deepEqual(sliders, []);
});

test('with no system item there is none', () => {
    assert.equal(classify([item('toggle', 'a')]).system, null);
});

test('tiles are two to a row at any width, as GNOME\'s own panel', () => {
    for (const width of [100, 360, 440, 2000])
        assert.equal(layoutFor({width, height: 144, tileCount: 4, sliderCount: 0}).columns, TILE_COLUMNS);
    assert.equal(TILE_COLUMNS, 2);
});

test('tiles share the width exactly, whole pixels', () => {
    const {columns, tileWidth} = layoutFor({width: 360, height: 144, tileCount: 4, sliderCount: 0});
    assert.equal(columns, 2);
    assert.equal(tileWidth, (360 - GAP) / 2);
    assert.ok(columns * tileWidth + GAP * (columns - 1) <= 360);
    assert.equal(layoutFor({width: 361, height: 144, tileCount: 4, sliderCount: 0}).tileWidth, Math.floor((361 - GAP) / 2));
    assert.equal(layoutFor({width: 440, height: 204, tileCount: 4, sliderCount: 0}).tileWidth, (440 - GAP) / 2);
});

test('the island is narrower on this page, and Large is wider than standard', () => {
    assert.equal(quickWidthFor(false), QUICK_WIDTH);
    assert.equal(quickWidthFor(true), LARGE_QUICK_WIDTH);
    assert.ok(QUICK_WIDTH < 600 && LARGE_QUICK_WIDTH < 720);
    assert.ok(LARGE_QUICK_WIDTH > QUICK_WIDTH);
    // Two tiles of at least 170 px each fit the page's width less its padding.
    assert.ok((QUICK_WIDTH - 40 - GAP) / 2 >= 170);
});

test('what fits the page does not scroll, what does not, scrolls', () => {
    const body = bodyHeight(144);
    assert.equal(body, 144 - HEADER_HEIGHT - HEADER_GAP - PAGE_BOTTOM);
    const one = layoutFor({width: 360, height: 144, tileCount: 2, sliderCount: 0});
    assert.equal(one.rows, 1);
    assert.equal(one.content, TILE_HEIGHT);
    assert.equal(one.scrolls, false);
    const lots = layoutFor({width: 360, height: 144, tileCount: 9, sliderCount: 2});
    assert.equal(lots.rows, 5);
    // Each slider has a row of its own, after the tiles.
    assert.equal(lots.content, 5 * TILE_HEIGHT + 4 * GAP + GAP + 2 * SLIDER_HEIGHT + GAP);
    assert.equal(lots.scrolls, true);
});

test('sliders sit one to a row, in one column after the tiles', () => {
    assert.deepEqual(sliderRows(0), []);
    assert.deepEqual(sliderRows(1), [[0]]);
    assert.deepEqual(sliderRows(2), [[0], [1]]);
    assert.deepEqual(sliderRows(3), [[0], [1], [2]]);
});

test('each slider adds a row to the content, and Background Apps a full-width row after them', () => {
    const two = layoutFor({width: 360, height: 144, tileCount: 2, sliderCount: 2});
    assert.equal(two.content, TILE_HEIGHT + GAP + SLIDER_HEIGHT + GAP + SLIDER_HEIGHT);
    assert.deepEqual(two.sliderRows, [[0], [1]]);
    const wide = layoutFor({width: 360, height: 144, tileCount: 2, sliderCount: 2, wideCount: 1});
    assert.equal(wide.content, two.content + GAP + TILE_HEIGHT);
});

test('a slider takes the full width', () => {
    for (const width of [360, 361, 440])
        assert.equal(layoutFor({width, height: 144, tileCount: 0, sliderCount: 2}).sliderWidth, width);
});

test('Large’s taller page and wider rows hold more before scrolling', () => {
    const standard = layoutFor({width: 360, height: 144, tileCount: 4, sliderCount: 1});
    const large = layoutFor({width: 440, height: 224, tileCount: 4, sliderCount: 1});
    assert.equal(standard.scrolls, true);
    assert.equal(large.columns, 2);
    assert.equal(large.rows, 2);
    assert.equal(large.scrolls, false);
});

test('nothing to show takes no room', () => {
    const empty = layoutFor({width: 360, height: 144, tileCount: 0, sliderCount: 0});
    assert.equal(empty.content, 0);
    assert.equal(empty.scrolls, false);
});

test('a subtitle falls back to On or Off, a missing title shows the subtitle', () => {
    assert.deepEqual(tileText({title: 'Dark Style', subtitle: null, checked: true}), {title: 'Dark Style', subtitle: 'On'});
    assert.deepEqual(tileText({title: 'Dark Style', subtitle: '', checked: false}), {title: 'Dark Style', subtitle: 'Off'});
    assert.deepEqual(tileText({title: 'Wi-Fi', subtitle: ' Home ', checked: true}), {title: 'Wi-Fi', subtitle: 'Home'});
    assert.deepEqual(tileText({title: null, subtitle: 'Hidden', checked: true}), {title: 'Hidden', subtitle: ''});
});

test('the header buttons keep their own order and drops hidden or unknown buttons', () => {
    const order = footerOrder([
        {role: 'power', visible: true}, {role: 'lock', visible: false}, {role: 'settings', visible: true},
        {role: 'other', visible: true}, {role: 'screenshot', visible: true},
    ]).map(button => button.role);
    assert.deepEqual(order, ['screenshot', 'settings', 'power']);
});

test('the header buttons follow the wanted order, repaired, and skips hidden buttons', () => {
    const found = ['screenshot', 'settings', 'lock', 'power'].map(role => ({role, visible: role !== 'lock'}));
    const roles = wanted => footerOrder(found, wanted).map(button => button.role);
    assert.deepEqual(roles(['power', 'settings']), ['screenshot', 'power', 'settings']);
    // Unknown names are dropped; a button left out stays after the one it follows by default.
    assert.deepEqual(roles(['power', 'nothing', 'screenshot']), ['power', 'screenshot', 'settings']);
    assert.deepEqual(roles([]), ['screenshot', 'settings', 'power']);
});

test('the header shows the battery’s % and state, and none on a desktop', () => {
    assert.equal(batteryText({percent: null, plugged: false}), null);
    assert.deepEqual(batteryText({percent: 57, plugged: false}), {percent: '57%'});
    assert.deepEqual(batteryText({percent: 100, plugged: true}), {percent: '100%'});
});

test('only the power menu closes the island with it', () => {
    assert.equal(closesIsland('power'), true);
    assert.equal(closesIsland('wifi'), false);
    assert.equal(closesIsland(null), false);
});

test('a tile is known by its class name, and a repeat gets a number', () => {
    class WifiToggle {}
    class Other {}
    const taken = [];
    for (const actor of [new WifiToggle(), new WifiToggle(), new Other(), new WifiToggle()])
        taken.push(tileId({actor}, taken));
    assert.deepEqual(taken, ['WifiToggle', 'WifiToggle#2', 'Other', 'WifiToggle#3']);
    assert.equal(tileId({actor: {}}, []), 'Object');
    assert.equal(tileId({}, []), 'tile');
});

test('tiles follow the wanted order, the rest after in GNOME\'s order', () => {
    const tiles = ['a', 'b', 'c', 'd'].map(id => ({id}));
    assert.deepEqual(orderTiles(tiles, ['c', 'a']).map(tile => tile.id), ['c', 'a', 'b', 'd']);
    assert.deepEqual(orderTiles(tiles, []).map(tile => tile.id), ['a', 'b', 'c', 'd']);
    assert.deepEqual(orderTiles(tiles, ['gone', 'b', 'b']).map(tile => tile.id), ['b', 'a', 'c', 'd']);
});

test('the page follows its content, so a short grid leaves no empty block under it', () => {
    const some = {width: 360, tileCount: 4, sliderCount: 2};
    const content = 2 * TILE_HEIGHT + GAP + GAP + 2 * SLIDER_HEIGHT + GAP;
    const height = pageHeightFor({base: 150, room: null, ...some});
    assert.equal(height, PAGE_TOP + HEADER_HEIGHT + HEADER_GAP + content + PAGE_BOTTOM);
    assert.equal(layoutFor({...some, height: height - PAGE_TOP}).scrolls, false);
    // Fewer items, a shorter page, even under the base.
    const short = pageHeightFor({base: 150, room: null, width: 360, tileCount: 2, sliderCount: 0});
    assert.equal(short, PAGE_TOP + HEADER_HEIGHT + HEADER_GAP + TILE_HEIGHT + PAGE_BOTTOM);
    assert.ok(short < 150);
    // Nothing to show: the base.
    assert.equal(pageHeightFor({base: 150, room: null, width: 360, tileCount: 0, sliderCount: 0}), 150);
});

test('the page never grows past its fixed cap, however many tiles, and the grid then scrolls', () => {
    const many = {width: 360, tileCount: 16, sliderCount: 2};
    const height = pageHeightFor({base: 150, room: null, ...many});
    assert.equal(height, GRID_MAX_HEIGHT);
    assert.equal(layoutFor({...many, height: height - 6}).scrolls, true);
    assert.equal(pageHeightFor({base: 150, room: 2000, ...many}), GRID_MAX_HEIGHT);
    assert.equal(pageHeightFor({base: 210, room: null, width: 440, tileCount: 16, sliderCount: 2, large: true}), LARGE_GRID_MAX_HEIGHT);
});

test('the page stops growing at the room of the display, and the grid then scrolls', () => {
    const full = {width: 360, tileCount: 8, sliderCount: 2};
    const height = pageHeightFor({base: 150, room: 170, ...full});
    assert.equal(height, 170);
    assert.equal(layoutFor({...full, height: height - 6}).scrolls, true);
    assert.equal(pageHeightFor({base: 150, room: 100, ...full}), 150);
});

test('the detail has one fixed height, per size, whatever the display holds', () => {
    assert.equal(detailHeightFor({base: 150, room: null}), DETAIL_HEIGHT);
    assert.equal(detailHeightFor({base: 150, room: 2000}), DETAIL_HEIGHT);
    assert.equal(detailHeightFor({base: 150, room: 900}), DETAIL_HEIGHT);
    assert.equal(detailHeightFor({base: 210, room: null, large: true}), LARGE_DETAIL_HEIGHT);
    assert.ok(LARGE_DETAIL_HEIGHT > DETAIL_HEIGHT);
    // Opening a menu never shrinks a full grid.
    assert.ok(DETAIL_HEIGHT >= GRID_MAX_HEIGHT);
    assert.ok(LARGE_DETAIL_HEIGHT >= LARGE_GRID_MAX_HEIGHT);
});

test('the page keeps a gap under its last row inside the capped heights', () => {
    const many = {width: 360, tileCount: 16, sliderCount: 2};
    const {body} = layoutFor({...many, height: GRID_MAX_HEIGHT - 6});
    assert.equal(body, GRID_MAX_HEIGHT - 6 - HEADER_HEIGHT - HEADER_GAP - PAGE_BOTTOM);
});

test('the detail gives way to a small display, never under the base', () => {
    assert.equal(detailHeightFor({base: 150, room: 200}), 200);
    assert.equal(detailHeightFor({base: 150, room: 100}), 150);
});
