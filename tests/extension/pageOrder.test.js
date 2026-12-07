// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The open island's tab order: `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {DEFAULT_ORDER, HEADER_ORDER, PROVIDER_ORDER, moveAmong, movePage, orderedFirst, pageOrder, storedOrder} from '../../gnome-extension/src/pageOrder.js';

test('none set is the order the tabs always had', () => {
    assert.deepEqual(pageOrder([]), DEFAULT_ORDER);
    assert.deepEqual(pageOrder(null), DEFAULT_ORDER);
    assert.deepEqual(DEFAULT_ORDER, ['music', 'notifications', 'focus', 'reminders', 'shelf', 'calendar', 'apps',
        'devices', 'quick', 'usage']);
});

test('a full order is kept as it is', () => {
    const order = ['usage', 'devices', 'quick', 'apps', 'music', 'notifications', 'focus', 'reminders', 'shelf', 'calendar'];
    assert.deepEqual(pageOrder(order), order);
});

test('unknown names and repeats are dropped; the call never moves', () => {
    assert.deepEqual(pageOrder(['calendar', 'call', 'nope', 'calendar', 'music']),
        ['calendar', 'apps', 'devices', 'quick', 'usage', 'music', 'notifications', 'focus', 'reminders', 'shelf']);
});

test('a page left out goes after the one it follows by default, or first', () => {
    const defaults = ['a', 'b', 'c', 'd'];
    assert.deepEqual(pageOrder(['d', 'b'], defaults), ['a', 'd', 'b', 'c']);
    assert.deepEqual(pageOrder(['c', 'a'], defaults), ['c', 'd', 'a', 'b']);
    // A page new in a later version, missing from an order stored before it.
    assert.deepEqual(pageOrder(['b', 'a', 'c'], defaults), ['b', 'a', 'c', 'd']);
});

test('a saved order that still names the removed Bar page loses it', () => {
    assert.deepEqual(pageOrder(['usage', 'bar', 'devices']),
        ['music', 'notifications', 'focus', 'reminders', 'shelf', 'calendar', 'apps', 'usage', 'devices', 'quick']);
});

test('the Quick Settings page, new in this version, goes after Devices in an order stored before it', () => {
    const before = ['usage', 'devices', 'apps', 'music', 'notifications', 'focus', 'reminders', 'shelf', 'calendar'];
    assert.deepEqual(pageOrder(before),
        ['usage', 'devices', 'quick', 'apps', 'music', 'notifications', 'focus', 'reminders', 'shelf', 'calendar']);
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
        ['music', 'notifications', 'focus', 'reminders', 'shelf', 'apps', 'calendar', 'devices', 'quick', 'usage']);
});

test('the AI plans on the Usage page take the same rules, in their own order', () => {
    assert.deepEqual(pageOrder([], PROVIDER_ORDER), ['claude', 'codex', 'grok', 'agy', 'opencode', 'kiro']);
    assert.deepEqual(pageOrder(['codex'], PROVIDER_ORDER), ['claude', 'codex', 'grok', 'agy', 'opencode', 'kiro']);
    // Antigravity, new in 1.8.0, after Grok, which it follows in Isle's own order.
    assert.deepEqual(pageOrder(['grok', 'nope', 'codex'], PROVIDER_ORDER),
        ['claude', 'grok', 'agy', 'opencode', 'kiro', 'codex']);
    const moved = movePage(pageOrder([], PROVIDER_ORDER), 'codex', -1);
    assert.deepEqual(storedOrder(moved, PROVIDER_ORDER), ['codex', 'claude', 'grok', 'agy', 'opencode', 'kiro']);
    assert.deepEqual(storedOrder(movePage(moved, 'codex', 1), PROVIDER_ORDER), []);
});

test('moving a plan listed now keeps the places of the plans not listed now', () => {
    // Antigravity first, signed out now, so not in Settings' list: Codex moved up passes Claude only.
    const order = pageOrder(['agy', 'claude', 'codex'], PROVIDER_ORDER);
    assert.deepEqual(order, ['agy', 'claude', 'codex', 'grok', 'opencode', 'kiro']);
    assert.deepEqual(moveAmong(order, ['claude', 'codex'], 'codex', -1),
        ['agy', 'codex', 'claude', 'grok', 'opencode', 'kiro']);
    // Past a plan not listed, to the next one listed; at the ends of those listed, nothing moves.
    assert.deepEqual(moveAmong(['claude', 'grok', 'codex', 'agy'], ['claude', 'codex', 'agy'], 'claude', 1),
        ['codex', 'grok', 'claude', 'agy']);
    assert.deepEqual(moveAmong(order, ['claude', 'codex'], 'claude', -1), order);
    assert.deepEqual(moveAmong(order, ['claude', 'codex'], 'codex', 1), order);
});

test('the header items keep their own order with none set, and are repaired like the tabs', () => {
    assert.deepEqual(pageOrder([], HEADER_ORDER), ['bars', 'assistant', 'clock', 'settings', 'system']);
    const moved = pageOrder(['clock', 'settings', 'system', 'assistant', 'bars', 'gone', 'clock'], HEADER_ORDER);
    assert.deepEqual(moved, ['clock', 'settings', 'system', 'assistant', 'bars']);
    // An item left out goes after the one it follows by default.
    assert.deepEqual(pageOrder(['system', 'clock'], HEADER_ORDER), ['bars', 'assistant', 'system', 'clock', 'settings']);
    assert.deepEqual(storedOrder(HEADER_ORDER, HEADER_ORDER), []);
    assert.deepEqual(storedOrder(movePage(HEADER_ORDER, 'bars', 1), HEADER_ORDER), ['assistant', 'bars', 'clock', 'settings', 'system']);
});

test('orderedFirst puts the wanted first and the rest after', () => {
    assert.deepEqual(orderedFirst(['a', 'b', 'c'], ['b', 'x', 'b']), ['b', 'a', 'c']);
});
