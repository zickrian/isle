// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {AS_WIDE, barPlaces, canHost, edgeHold, fitIcons, hostMode, iconId, iconLabel, iconSide, notesShown, openTarget, restBeforeOpening, stripWidth, trayKey} from '../../gnome-extension/src/hostRules.js';

/** Where GNOME's own allocation puts each box of a bar `width` wide, then moved as `barPlaces` says. */
function drawn({left, centre, right, width}) {
    const at = barPlaces({left, centre, right, width});
    const room = (at.width - centre) / 2;
    assert.ok(room >= Math.max(left, right), 'GNOME would cut a side short');
    return {
        left: [at.x + at.leftShift, at.x + at.leftShift + left],
        centre: [at.x + room, at.x + room + centre],
        right: [at.x + at.width - right + at.rightShift, at.x + at.width + at.rightShift],
    };
}

test('off unless Settings name one of the designs', () => {
    assert.equal(hostMode('off'), null);
    assert.equal(hostMode('anything'), null);
    for (const mode of ['strip', 'full'])
        assert.equal(hostMode(mode), mode);
});

test('the bar is only taken from where GNOME puts it, unlocked', () => {
    const fine = {mode: 'strip', inPlace: true, locked: false, refused: false};
    assert.equal(canHost(fine), true);
    assert.equal(canHost({...fine, mode: null}), false);
    assert.equal(canHost({...fine, inPlace: false}), false);
    assert.equal(canHost({...fine, locked: true}), false);
    assert.equal(canHost({...fine, refused: true}), false);
});

test('nothing of the bar is cut or overlaps, however uneven its sides', () => {
    for (const [left, centre, right] of [[60, 90, 380], [380, 90, 60], [0, 90, 400], [200, 0, 200], [150, 90, 150]]) {
        for (const extra of [0, 1, 37, 500]) {
            const width = left + centre + right + extra;
            const at = drawn({left, centre, right, width});
            assert.equal(at.left[0], 0);
            assert.equal(at.right[1], width);
            assert.ok(at.left[1] <= at.centre[0] && at.centre[1] <= at.right[0]);
        }
    }
});

test('with room for it, the bar\'s centre is the strip\'s', () => {
    const at = drawn({left: 60, centre: 90, right: 380, width: 850});
    assert.equal((at.centre[0] + at.centre[1]) / 2, 425);
});

test('too narrow a display leaves the bar to GNOME\'s own layout', () => {
    assert.deepEqual(barPlaces({left: 600, centre: 90, right: 600, width: 800}), {x: 0, width: 800, leftShift: 0, rightShift: 0});
});

test('the strip keeps its centre in the middle, or as near as the display lets it', () => {
    assert.equal(stripWidth({left: 60, centre: 90, right: 380, most: 1900}), 850);
    assert.equal(stripWidth({left: 60, centre: 90, right: 800, most: 1900}), 1690);
    const crowded = {left: 250, centre: 120, right: 530};
    const at = drawn({...crowded, width: stripWidth({...crowded, most: 1870})});
    assert.deepEqual(at.centre, [530, 650]);
    const tight = drawn({...crowded, width: stripWidth({...crowded, most: 1000})});
    assert.deepEqual(tight.centre, [350, 470]);
    assert.equal(stripWidth({left: 900, centre: 90, right: 1200, most: 1900}), 1900);
});

test('with nothing on one side the strip is as wide as the rest, no empty half', () => {
    assert.equal(stripWidth({left: 0, centre: 158, right: 276, most: 1600}), 434);
    assert.equal(stripWidth({left: 276, centre: 158, right: 0, most: 1600}), 434);
    const at = drawn({left: 0, centre: 158, right: 276, width: 434});
    assert.deepEqual(at.centre, [0, 158]);
    assert.deepEqual(at.right, [158, 434]);
    // Wider, above the pages: the clock at the empty end and the icons at theirs.
    const wide = drawn({left: 0, centre: 158, right: 276, width: 710});
    assert.deepEqual([wide.centre, wide.right], [[0, 158], [434, 710]]);
    const mirrored = drawn({left: 276, centre: 158, right: 0, width: 710});
    assert.deepEqual([mirrored.left, mirrored.centre], [[0, 276], [552, 710]]);
});

test('the bar comes as the pointer stays at the top edge, later if it opened the island from there', () => {
    const there = {hold: 500, atEdge: true, shown: false, pressed: false, opened: false};
    assert.equal(edgeHold(there), 500);
    assert.equal(edgeHold({...there, opened: true}), 1000);
    for (const not of [{atEdge: false}, {shown: true}, {pressed: true}])
        assert.equal(edgeHold({...there, ...not}), null);
});

test('the pinned icons wait longer than the middle, and never less than Settings say', () => {
    assert.equal(restBeforeOpening({delay: 120, overIcons: false}), 120);
    assert.equal(restBeforeOpening({delay: 120, overIcons: true}), 700);
    assert.equal(restBeforeOpening({delay: 900, overIcons: true}), 900);
});

test('a pinned icon is at its usual side until moved', () => {
    assert.equal(iconSide('system:volume'), 'end');
    assert.equal(iconSide('system:activities'), 'start');
    assert.equal(iconSide('tray:spotify'), 'start');
    assert.equal(iconSide('tray:spotify', {'tray:spotify': 'end'}), 'end');
    assert.equal(iconSide('system:volume', {'system:volume': 'nowhere'}), 'end');
});

test('notification icons keep the two sides even, or go up to the number set', () => {
    const three = {most: AS_WIDE, count: 9, width: 24, spacing: 6, taken: 0, balance: 84, room: 300};
    assert.equal(notesShown(three), 3);
    assert.equal(notesShown({...three, count: 2}), 2);
    assert.equal(notesShown({...three, taken: 24}), 2);
    assert.equal(notesShown({...three, balance: 0}), 1);
    assert.equal(notesShown({...three, most: 5}), 5);
    assert.equal(notesShown({...three, most: 5, room: 60}), 2);
    assert.equal(notesShown({...three, most: 0}), 0);
    assert.equal(notesShown({...three, room: 10}), 0);
});

test('icons open the bar and the middle what the design says', () => {
    for (const mode of ['strip', 'full'])
        assert.equal(openTarget({mode, zone: 'icons'}), 'bar');
    assert.equal(openTarget({mode: 'strip', zone: 'middle'}), 'bar');
    assert.equal(openTarget({mode: 'full', zone: 'middle'}), 'island');
    assert.equal(openTarget({mode: null, zone: 'middle'}), 'island');
});

test('a click in the middle always opens the whole island', () => {
    for (const mode of ['strip', 'full'])
        assert.equal(openTarget({mode, zone: 'middle', click: true}), 'island');
});

test('icons that do not fit are left out from the end', () => {
    assert.equal(fitIcons([16, 16, 16], 8, 64), 3);
    assert.equal(fitIcons([16, 16, 16], 8, 63), 2);
    assert.equal(fitIcons([16], 8, 10), 0);
    assert.equal(fitIcons([], 8, 10), 0);
});

test('a tray icon keeps its name between sessions', () => {
    assert.equal(trayKey('discord', null), 'discord');
    // Many apps share this one: told apart by the app.
    assert.equal(trayKey('chrome_status_icon_1', 'com.slack.Slack.desktop'), 'com.slack.Slack.desktop');
    assert.equal(trayKey('chrome_status_icon_1', null), 'chrome_status_icon_1');
    assert.equal(trayKey('', null), null);
});

test('an icon is named by what it is, never by a bus name', () => {
    assert.equal(iconId('keyboard'), 'system:keyboard');
    assert.equal(iconId('clipboardIndicator'), 'panel:clipboardIndicator');
    assert.equal(iconId('appindicator-:1.42/StatusNotifierItem', 'discord'), 'tray:discord');
    assert.equal(iconId('appindicator-:1.42/StatusNotifierItem', null), null);
    for (const role of ['dateMenu', 'quickSettings', 'isle-clock', 'screenRecording'])
        assert.equal(iconId(role), null);
});

test('an icon is called as its app says, and never by a bus name, another each time the app starts', () => {
    const role = 'appindicator-:1.168@/StatusNotifierItem';
    assert.equal(iconLabel({role, name: 'Discord', title: 'x', key: 'discord_status_icon_1'}), 'Discord');
    assert.equal(iconLabel({role, name: '', title: 'Spotify', key: 'spotify-client'}), 'Spotify');
    assert.equal(iconLabel({role, name: '', title: '', key: 'Super Productivity_status_icon_1'}), 'Super Productivity');
    assert.equal(iconLabel({role, name: '', title: '', key: 'org.example.App.desktop'}), 'org.example.App');
    assert.equal(iconLabel({role: 'some@extension', name: '', title: '', key: null}), 'some@extension');
    assert.equal(iconLabel({role: 'keyboard', name: 'en', title: '', key: null}), 'Keyboard layout');
});
