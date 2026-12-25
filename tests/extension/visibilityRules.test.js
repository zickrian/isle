// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {atIslandEdge, autoHide, fullscreenTakes, revealBand} from '../../gnome-extension/src/visibilityRules.js';

test('a full-screen app takes the display from the island, unless a top bar shows over it there (#83, #116)', () => {
    const app = {windowsShown: true, inFullscreen: true, onBar: true, barHidden: true};
    assert.equal(fullscreenTakes(app), true);
    // Another extension brings the top bar back over the app: the island is in it, as on any desktop.
    assert.equal(fullscreenTakes({...app, barHidden: false}), false);
    // A display without the top bar: the app takes it whatever the main bar does.
    assert.equal(fullscreenTakes({...app, onBar: false, barHidden: false}), true);
    // The overview, or no app in full screen there.
    assert.equal(fullscreenTakes({...app, windowsShown: false}), false);
    assert.equal(fullscreenTakes({...app, inFullscreen: false}), false);
});

const closed = {mode: 'always', presentation: 'compact', visible: true, hovered: false, fullscreen: false,
    barHidden: false, windowAtTop: false};

test('only a closed island on screen hides, after the wait, with the pointer away', () => {
    assert.equal(autoHide(closed), 'later');
    assert.equal(autoHide({...closed, mode: 'off'}), false);
    assert.equal(autoHide({...closed, presentation: 'peek'}), false);
    assert.equal(autoHide({...closed, presentation: 'expanded'}), false);
    assert.equal(autoHide({...closed, presentation: 'voice'}), false);
    assert.equal(autoHide({...closed, hovered: true}), false);
    assert.equal(autoHide({...closed, visible: false}), false);
});

test('in the overview it makes way for the search at once, unless pointed at', () => {
    assert.equal(autoHide({...closed, mode: 'off', overview: true}), 'now');
    assert.equal(autoHide({...closed, mode: 'off', overview: true, hovered: true}), false);
    assert.equal(autoHide({...closed, mode: 'off', overview: true, presentation: 'expanded'}), false);
});

test('with the top bar, it hides at once as the bar goes and shows as it comes back', () => {
    assert.equal(autoHide({...closed, mode: 'top-bar', barHidden: true}), 'now');
    assert.equal(autoHide({...closed, mode: 'top-bar', barHidden: true, hovered: true}), 'now');
    assert.equal(autoHide({...closed, mode: 'top-bar', barHidden: false}), false);
    // An alert still shows while the bar is away.
    assert.equal(autoHide({...closed, mode: 'top-bar', barHidden: true, presentation: 'peek'}), false);
});

test('beside windows, it hides only while a window reaches the top', () => {
    assert.equal(autoHide({...closed, mode: 'windows', windowAtTop: false}), false);
    assert.equal(autoHide({...closed, mode: 'windows', windowAtTop: true}), 'later');
    assert.equal(autoHide({...closed, mode: 'windows', windowAtTop: true, hovered: true}), false);
});

test('over a full-screen app it hides at once, whatever the mode, and alerts still show', () => {
    for (const mode of ['off', 'always', 'top-bar', 'windows']) {
        assert.equal(autoHide({...closed, mode, fullscreen: true}), 'now');
        assert.equal(autoHide({...closed, mode, fullscreen: true, hovered: true}), 'now');
        assert.equal(autoHide({...closed, mode, fullscreen: true, presentation: 'peek'}), false);
    }
});

test('in full screen with revealInFullscreen, a push brings it back and it stays shown while hovered', () => {
    for (const mode of ['off', 'always', 'top-bar', 'windows']) {
        assert.equal(autoHide({...closed, mode, fullscreen: true, revealInFullscreen: true}), 'now');
        assert.equal(autoHide({...closed, mode, fullscreen: true, revealInFullscreen: true, hovered: true}), false);
    }
});

test('over a full-screen app the hidden island leaves the whole top edge to the app (#128)', () => {
    for (const mode of ['off', 'always', 'top-bar', 'windows'])
        assert.equal(revealBand({mode, fullscreen: true, barHeight: 32, edge: 2}), 0);
});

test('the hidden island takes the pointer only where it can come back from', () => {
    assert.equal(revealBand({mode: 'always', fullscreen: false, barHeight: 32, edge: 2}), 32);
    assert.equal(revealBand({mode: 'windows', fullscreen: false, barHeight: 0, edge: 2}), 2);
    assert.equal(revealBand({mode: 'always', fullscreen: true, barHeight: 32, edge: 2}), 0);
    assert.equal(revealBand({mode: 'top-bar', fullscreen: false, barHeight: 32, edge: 2}), 0);
});

test('standalone reveal stays within the closed island on its own display', () => {
    const monitor = {x: -1920, y: 200, width: 1920};
    const hit = (x, y) => atIslandEdge(monitor, 140, 12, x, y);
    assert.equal(hit(-960, 200), true);
    assert.equal(hit(-891, 211), true);
    assert.equal(hit(-960, 199), false);
    assert.equal(hit(-960, 212), false);
    assert.equal(hit(-1031, 205), false);
    assert.equal(hit(960, 205), false);
});

test('the hover target follows changed content and scale and is empty before layout', () => {
    const monitor = {x: 0, y: 0, width: 1280};
    assert.equal(atIslandEdge(monitor, 0, 12, 640, 0), false);
    assert.equal(atIslandEdge(monitor, 140, 12, 730, 8), false);
    assert.equal(atIslandEdge(monitor, 240, 12, 730, 8), true);
    assert.equal(atIslandEdge(monitor, 280, 24, 730, 20), true);
});
