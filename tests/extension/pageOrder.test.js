// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {test} from 'node:test';

import {DEFAULT_ORDER, PROVIDER_ORDER, moveAmong, movePage, pageOrder, storedOrder} from '../../gnome-extension/src/pageOrder.js';

test('none set is the order the tabs always had', () => {
    assert.deepEqual(pageOrder([]), DEFAULT_ORDER);
    assert.deepEqual(pageOrder(null), DEFAULT_ORDER);
    assert.deepEqual(DEFAULT_ORDER, ['home', 'music', 'notifications', 'focus', 'reminders', 'agents', 'shelf', 'calendar', 'apps',
        'devices', 'usage', 'system']);
});

test('a full order is kept as it is', () => {
    const order = ['usage', 'devices', 'apps', 'music', 'notifications', 'focus', 'reminders', 'agents', 'shelf', 'calendar', 'system',
        'home'];
    assert.deepEqual(pageOrder(order), order);
});

test('unknown names and repeats are dropped; the call never moves', () => {
    assert.deepEqual(pageOrder(['calendar', 'call', 'nope', 'calendar', 'music']),
        ['home', 'calendar', 'apps', 'devices', 'usage', 'system', 'music', 'notifications', 'focus', 'reminders', 'agents', 'shelf']);
});

test('Home goes first in an order stored before it was a page', () => {
    assert.deepEqual(pageOrder(['calendar', 'music', 'notifications', 'focus', 'reminders', 'agents', 'shelf', 'apps', 'devices',
        'usage', 'system']), ['home', 'calendar', 'music', 'notifications', 'focus', 'reminders', 'agents', 'shelf', 'apps', 'devices',
        'usage', 'system']);
});

test('a page left out goes after the one it follows by default, or first', () => {
    const defaults = ['a', 'b', 'c', 'd'];
    assert.deepEqual(pageOrder(['d', 'b'], defaults), ['a', 'd', 'b', 'c']);
    assert.deepEqual(pageOrder(['c', 'a'], defaults), ['c', 'd', 'a', 'b']);
    // A page new in a later version, missing from an order stored before it.
    assert.deepEqual(pageOrder(['b', 'a', 'c'], defaults), ['b', 'a', 'c', 'd']);
});

test('moving swaps with the neighbour and stops at the ends', () => {
    const order = ['a', 'b', 'c'];
    assert.deepEqual(movePage(order, 'b', -1), ['b', 'a', 'c']);
    assert.deepEqual(movePage(order, 'b', 1), ['a', 'c', 'b']);
    assert.deepEqual(movePage(order, 'a', -1), order);
    assert.deepEqual(movePage(order, 'c', 1), order);
    assert.deepEqual(movePage(order, 'x', 1), order);
    assert.deepEqual(order, ['a', 'b', 'c'], 'the order given is left alone');
});

test('the default order is stored as none, so it follows Isle', () => {
    assert.deepEqual(storedOrder(DEFAULT_ORDER), []);
    assert.deepEqual(storedOrder(movePage(DEFAULT_ORDER, 'calendar', 1)),
        ['home', 'music', 'notifications', 'focus', 'reminders', 'agents', 'shelf', 'apps', 'calendar', 'devices', 'usage', 'system']);
});

test('the AI plans on the Usage page take the same rules, in their own order', () => {
    assert.deepEqual(pageOrder([], PROVIDER_ORDER), ['claude', 'codex', 'grok', 'agy', 'opencode', 'qwen']);
    assert.deepEqual(pageOrder(['codex'], PROVIDER_ORDER), ['claude', 'codex', 'grok', 'agy', 'opencode', 'qwen']);
    // Antigravity, new in 1.8.0, after Grok, which it follows in Isle's own order; OpenCode and Qwen Code after it.
    assert.deepEqual(pageOrder(['grok', 'nope', 'codex'], PROVIDER_ORDER), ['claude', 'grok', 'agy', 'opencode', 'qwen', 'codex']);
    const moved = movePage(pageOrder([], PROVIDER_ORDER), 'codex', -1);
    assert.deepEqual(storedOrder(moved, PROVIDER_ORDER), ['codex', 'claude', 'grok', 'agy', 'opencode', 'qwen']);
    assert.deepEqual(storedOrder(movePage(moved, 'codex', 1), PROVIDER_ORDER), []);
});

test('moving a plan listed now keeps the places of the plans not listed now', () => {
    // Antigravity first, signed out now, so not in Settings' list: Codex moved up passes Claude only.
    const order = pageOrder(['agy', 'claude', 'codex'], PROVIDER_ORDER);
    // OpenCode and Qwen Code, left out, follow Antigravity, as in Isle's own order.
    assert.deepEqual(order, ['agy', 'opencode', 'qwen', 'claude', 'codex', 'grok']);
    assert.deepEqual(moveAmong(order, ['claude', 'codex'], 'codex', -1),
        ['agy', 'opencode', 'qwen', 'codex', 'claude', 'grok']);
    // Past a plan not listed, to the next one listed; at the ends of those listed, nothing moves.
    assert.deepEqual(moveAmong(['claude', 'grok', 'codex', 'agy'], ['claude', 'codex', 'agy'], 'claude', 1),
        ['codex', 'grok', 'claude', 'agy']);
    assert.deepEqual(moveAmong(order, ['claude', 'codex'], 'claude', -1), order);
    assert.deepEqual(moveAmong(order, ['claude', 'codex'], 'codex', 1), order);
});

test('Settings has a row for every tab: without one it does not open at all', async () => {
    const source = await readFile(new URL('../../gnome-extension/prefs.js', import.meta.url), 'utf8');
    const listed = source.match(/^const PAGES = \[\n([\s\S]*?)^\];/m)[1];
    const switches = source.match(/const byName = new Map\(\[([\s\S]*?)\]\);\n/)[1];
    const rows = [...`${listed}${switches}`.matchAll(/\['(\w+)',/g)].map(([, name]) => name);
    assert.deepEqual(rows.sort(), [...DEFAULT_ORDER].sort());
});
