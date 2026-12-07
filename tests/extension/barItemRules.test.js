// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Which top bar items move into the island, and where they go back to: `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {
    barItemClasses, batteryIconName, crowdedPill, crowdedStatus, decodeItem, drawnByStatus, mirrorShown, mirrorStyleClass, encodeItem, hasTrayExtension, inRow, movesToIsland, orderBarItems, originalIndex, restoreIndex, restoreOrder,
    networkIconName, powerProfileLook, quickPageWanted, quickSettingsAction, showsStatus, statusLook, statusProfileLook,
} from '../../gnome-extension/src/barItemRules.js';

test('other extensions’ items and Quick Settings move; GNOME’s clock never does', () => {
    for (const id of ['quickSettings', 'appindicator-1', 'Vitals', 'weather'])
        assert.equal(movesToIsland(id), true, id);
    assert.equal(movesToIsland('dateMenu'), false);
});

test('Isle’s own items stay in the bar', () => {
    assert.equal(movesToIsland('isle-clock', {own: ['isle-clock']}), false);
    assert.equal(movesToIsland('isle-clock'), true);
});

test('an item in the keep list stays where it is, the others still move', () => {
    assert.equal(movesToIsland('Vitals', {keep: ['Vitals']}), false);
    assert.equal(movesToIsland('weather', {keep: ['Vitals']}), true);
});

test('an item without a role cannot be told apart, so it stays', () => {
    assert.equal(movesToIsland(''), false);
    assert.equal(movesToIsland(undefined), false);
});

test('Quick Settings and Vitals move but have no place in the row', () => {
    assert.equal(inRow('quickSettings'), false);
    assert.equal(inRow('vitalsMenu'), false);
    assert.equal(inRow('appindicator'), true);
});

test('two items moved one after the other are remembered at their own indexes', () => {
    // A box of [a, b, c, d]: a (0) moves, leaving [b, c, d]; b is now at 0 but was at 1.
    assert.equal(originalIndex(0, []), 0);
    assert.equal(originalIndex(0, [0]), 1);
    // c, in [c, d] after a and b went, was at 2; d, in [d] after a, b, c, was at 3.
    assert.equal(originalIndex(0, [0, 1]), 2);
    assert.equal(originalIndex(0, [0, 1, 2]), 3);
});

test('an item moved from between others keeps its place among them', () => {
    // [a, b, c, d]: c moves first (at 2), then b (now at 1, was at 1), then d (now at 1, was at 3).
    assert.equal(originalIndex(2, []), 2);
    assert.equal(originalIndex(1, [2]), 1);
    assert.equal(originalIndex(1, [2, 1]), 3);
});

test('putting everything back, in order, rebuilds the box as it was', () => {
    const original = ['a', 'b', 'c', 'd', 'e'];
    // Items moved in an unlucky order: d, then b, then e.
    const box = [...original];
    const away = [];
    for (const id of ['d', 'b', 'e']) {
        const index = originalIndex(box.indexOf(id), away.map(item => item.index));
        away.push({id, index});
        box.splice(box.indexOf(id), 1);
    }
    assert.deepEqual(box, ['a', 'c']);
    for (const item of restoreOrder(away)) {
        away.splice(away.indexOf(item), 1);
        box.splice(restoreIndex(item.index, away.map(other => other.index), box.length), 0, item.id);
    }
    assert.deepEqual(box, original);
});

test('putting one item back while others are still away leaves them room', () => {
    // [a, b, c, d] with b and c away: d back at 3 lands at the end of [a, d]...
    assert.equal(restoreIndex(3, [1, 2], 2), 1);
    // ...and c back, with only b away, lands after a, as b will land before it.
    assert.equal(restoreIndex(2, [1], 2), 1);
});

test('the index never lies outside the box', () => {
    assert.equal(restoreIndex(9, [], 3), 3);
    assert.equal(restoreIndex(0, [], 0), 0);
});

test('items go back by original index, whatever order they were moved in', () => {
    const records = [{id: 'c', index: 4}, {id: 'a', index: 0}, {id: 'b', index: 2}];
    assert.deepEqual(restoreOrder(records).map(record => record.id), ['a', 'b', 'c']);
    // The caller's list is left as it was.
    assert.equal(records[0].id, 'c');
});

test('an item published to Settings reads back with its name', () => {
    assert.deepEqual(decodeItem(encodeItem('Vitals', 'Vitals')), {id: 'Vitals', name: 'Vitals'});
    assert.deepEqual(decodeItem(encodeItem('appindicator-1', 'Steam')), {id: 'appindicator-1', name: 'Steam'});
    // No name given: the id stands in, and a tab in the name is kept.
    assert.deepEqual(decodeItem(encodeItem('weather', '')), {id: 'weather', name: 'weather'});
    assert.deepEqual(decodeItem(encodeItem('x', 'a\tb')), {id: 'x', name: 'a\tb'});
});

test('AppIndicator and StatusNotifier extensions are tray extensions', () => {
    assert.equal(hasTrayExtension(['appindicatorsupport@rgcjonas.gmail.com']), true);
    assert.equal(hasTrayExtension(['ubuntu-appindicators@ubuntu.com']), true);
    assert.equal(hasTrayExtension(['status-notifier@example.org']), true);
    assert.equal(hasTrayExtension(['Vitals@CoreCoding.com', 'isle@example.org']), false);
    assert.equal(hasTrayExtension([]), false);
});

test('the status icons show only while Quick Settings has left the bar', () => {
    assert.equal(showsStatus(true, []), true);
    assert.equal(showsStatus(true, ['Vitals']), true);
    assert.equal(showsStatus(true, ['quickSettings']), false);
    assert.equal(showsStatus(false, []), false);
});

test('the Quick Settings page needs the switch, Quick Settings out of the bar, and its grid found', () => {
    assert.equal(quickPageWanted(true, [], true), true);
    assert.equal(quickPageWanted(true, ['Vitals'], true), true);
    assert.equal(quickPageWanted(true, ['quickSettings'], true), false);
    assert.equal(quickPageWanted(false, [], true), false);
    // A GNOME where the grid is not where it was: the popup flow stays.
    assert.equal(quickPageWanted(true, [], false), false);
    assert.equal(quickPageWanted(true, [], null), false);
});

test('a click on the status icons opens the page, closes it when shown, and falls back to the popup', () => {
    assert.equal(quickSettingsAction(true, false), 'show');
    assert.equal(quickSettingsAction(true, true), 'close');
    assert.equal(quickSettingsAction(false, false), 'popup');
    assert.equal(quickSettingsAction(false, true), 'popup');
});

test('a laptop shows its battery and the network; a desktop only the network', () => {
    assert.deepEqual(statusLook({battery: {percent: 71.6, plugged: false}, network: {connected: true, connection: 'wifi'}}),
        {percent: 72, low: false, plugged: false, network: 'wifi'});
    assert.deepEqual(statusLook({battery: null, network: {connected: true, connection: 'ethernet'}}),
        {percent: null, low: false, plugged: false, network: 'wired'});
    assert.deepEqual(statusLook({battery: null, network: {connected: false, connection: ''}}),
        {percent: null, low: false, plugged: false, network: 'off'});
    // isled not running: no state at all.
    assert.deepEqual(statusLook(undefined), {percent: null, low: false, plugged: false, network: 'off'});
});

test('the battery is low at the threshold, unless it is on the charger', () => {
    assert.equal(statusLook({battery: {percent: 20, plugged: false}}).low, true);
    assert.equal(statusLook({battery: {percent: 21, plugged: false}}).low, false);
    assert.equal(statusLook({battery: {percent: 10, plugged: true}}).low, false);
});

test('the battery icon is GNOME\'s, by level and charger, caution when low, none on a desktop', () => {
    assert.equal(batteryIconName(null, false, false), null);
    assert.equal(batteryIconName(72, false, false), 'battery-level-70-symbolic');
    assert.equal(batteryIconName(75, true, false), 'battery-level-80-charging-symbolic');
    assert.equal(batteryIconName(100, false, false), 'battery-level-100-symbolic');
    assert.equal(batteryIconName(100, true, false), 'battery-level-100-charged-symbolic');
    assert.equal(batteryIconName(0, false, false), 'battery-level-0-symbolic');
    assert.equal(batteryIconName(15, false, true), 'battery-caution-symbolic');
    // Low is only for one off the charger.
    assert.equal(batteryIconName(15, true, true), 'battery-level-20-charging-symbolic');
});

test('each kind of network has a GNOME icon', () => {
    assert.equal(networkIconName('wifi'), 'network-wireless-signal-good-symbolic');
    assert.equal(networkIconName('wired'), 'network-wired-symbolic');
    assert.equal(networkIconName('off'), 'network-offline-symbolic');
});

test('the power profiles have an icon and a name; an unknown or missing one has none', () => {
    assert.deepEqual(powerProfileLook('power-saver'), {icon: 'power-profile-power-saver-symbolic', label: 'Power Saver'});
    assert.equal(powerProfileLook('balanced').icon, 'power-profile-balanced-symbolic');
    assert.equal(powerProfileLook('performance').icon, 'power-profile-performance-symbolic');
    assert.equal(powerProfileLook('turbo'), null);
    assert.equal(powerProfileLook('toString'), null);
    assert.equal(powerProfileLook(null), null);
});

test('a pill with room keeps the title and the %', () => {
    assert.deepEqual(crowdedPill({room: 300, title: 200, percent: 30, least: 60}), {title: 200, percent: true});
});

test('a crowded pill shortens the title first, keeping the %', () => {
    assert.deepEqual(crowdedPill({room: 180, title: 200, percent: 30, least: 60}), {title: 150, percent: true});
});

test('a more crowded pill drops the % once the title would be shorter than its least', () => {
    assert.deepEqual(crowdedPill({room: 80, title: 200, percent: 30, least: 60}), {title: 80, percent: false});
    // No room at all: the title keeps its least, and the pill grows past its budget rather than lose an icon.
    assert.deepEqual(crowdedPill({room: 20, title: 200, percent: 30, least: 60}), {title: 60, percent: false});
});

test('a title shorter than its least is never padded out, and no title leaves the % alone', () => {
    assert.deepEqual(crowdedPill({room: 40, title: 50, percent: 30, least: 60}), {title: 50, percent: false});
    assert.deepEqual(crowdedPill({room: 100, title: 0, percent: 30, least: 60}), {title: 0, percent: true});
    // A desktop has no % to give up.
    assert.deepEqual(crowdedPill({room: 150, title: 200, percent: 0, least: 60}), {title: 150, percent: true});
});

const parts = {vitals: 0, percent: 30, profile: 20, sound: 20};
const all = {vitals: false, percent: true, profile: true, sound: true};

test('a status group that fits keeps every part', () => {
    assert.deepEqual(crowdedStatus({room: 200, title: 0, parts, least: 0}), {title: 0, keep: all});
});

test('a crowded group drops the % first', () => {
    assert.deepEqual(crowdedStatus({room: 45, title: 0, parts, least: 0}).keep, {vitals: false, percent: false, profile: true, sound: true});
});

test('then the performance mode, then the sound', () => {
    assert.deepEqual(crowdedStatus({room: 25, title: 0, parts, least: 0}).keep, {vitals: false, percent: false, profile: false, sound: true});
    assert.deepEqual(crowdedStatus({room: 10, title: 0, parts, least: 0}).keep, {vitals: false, percent: false, profile: false, sound: false});
});

test('the title is cut before any part goes', () => {
    assert.deepEqual(crowdedStatus({room: 150, title: 200, parts, least: 60}), {title: 80, keep: all});
});

test('parts that are not shown cost nothing and stay out', () => {
    const fit = crowdedStatus({room: 100, title: 0, parts: {percent: 0, profile: 0, sound: 20}, least: 0});
    assert.deepEqual(fit.keep, {vitals: false, percent: false, profile: false, sound: true});
});

test('less room than the minimum drops every optional part and gives the title its least', () => {
    assert.deepEqual(crowdedStatus({room: -50, title: 200, parts, least: 60}), {
        title: 60, keep: {vitals: false, percent: false, profile: false, sound: false},
    });
});

test('the Vitals values are the first to go, before the %', () => {
    const withVitals = {vitals: 40, percent: 30, profile: 0, sound: 0};
    assert.deepEqual(crowdedStatus({room: 100, title: 0, parts: withVitals, least: 0}).keep,
        {vitals: true, percent: true, profile: false, sound: false});
    assert.deepEqual(crowdedStatus({room: 50, title: 0, parts: withVitals, least: 0}).keep,
        {vitals: false, percent: true, profile: false, sound: false});
});

test('the bar shows the power profile except Balanced', () => {
    assert.equal(statusProfileLook('balanced'), null);
    assert.deepEqual(statusProfileLook('power-saver'), {icon: 'power-profile-power-saver-symbolic', label: 'Power Saver'});
    assert.deepEqual(statusProfileLook('performance'), {icon: 'power-profile-performance-symbolic', label: 'Performance'});
    assert.equal(statusProfileLook('turbo'), null);
    assert.equal(statusProfileLook('toString'), null);
    assert.equal(statusProfileLook(null), null);
});

test('the indicators SystemStatus draws itself are not mirrored', () => {
    for (const name of ['_network', '_volumeOutput', '_system', '_powerProfiles'])
        assert.equal(drawnByStatus(name), true, name);
    for (const name of ['_bluetooth', '_remoteAccess', '_nightLight', '_rfkill', 'toString'])
        assert.equal(drawnByStatus(name), false, name);
});

test('a mirror shows only while its icon and the indicator holding it do', () => {
    assert.equal(mirrorShown(true, [true]), true);
    assert.equal(mirrorShown(true, [false]), false);
    assert.equal(mirrorShown(false, [true]), false);
    assert.equal(mirrorShown(undefined, []), false);
});

test('a mirror keeps its source’s style classes except the bar’s icon size', () => {
    assert.equal(mirrorStyleClass('system-status-icon screencast-indicator'), 'isle-status-icon screencast-indicator');
    assert.equal(mirrorStyleClass('system-status-icon'), 'isle-status-icon');
    assert.equal(mirrorStyleClass(null), 'isle-status-icon');
});

test('bar items follow the wanted order, unknown ids ignored and new items after', () => {
    assert.deepEqual(orderBarItems(['a', 'b', 'c'], ['c', 'gone', 'a']), ['c', 'a', 'b']);
    assert.deepEqual(orderBarItems(['a', 'b', 'c'], []), ['a', 'b', 'c']);
    assert.deepEqual(orderBarItems(['a', 'b'], undefined), ['a', 'b']);
});

test('every item in the row gets the island\'s class, and Vitals its own', () => {
    assert.deepEqual(barItemClasses('weather'), ['isle-bar-item']);
    assert.deepEqual(barItemClasses('vitalsMenu'), ['isle-bar-item', 'isle-bar-vitals']);
});
