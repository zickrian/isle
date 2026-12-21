// SPDX-License-Identifier: GPL-3.0-or-later

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Shell from 'gi://Shell';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {cursorTracker, displayScale} from './compat.js';
import {atIslandEdge} from './visibilityRules.js';

/** Keep GNOME's menu source mapped, without reserving the top of maximized windows. */
export function hidePanel() {
    const layout = Main.layoutManager;
    const panel = layout.panelBox;
    const chrome = layout._trackedActors.find(item => item.actor === panel);
    const struts = chrome?.affectsStruts;
    // On X11 the hidden bar would still take the pointer over the top of maximized windows.
    const input = chrome?.affectsInputRegion;
    const opacity = panel.opacity;
    Shell.util_set_hidden_from_pick(panel, true);
    panel.opacity = 0;
    if (chrome && (struts || input)) {
        chrome.affectsStruts = false;
        chrome.affectsInputRegion = false;
        layout._queueUpdateRegions();
    }
    return () => {
        Shell.util_set_hidden_from_pick(panel, false);
        panel.opacity = opacity;
        if (chrome && (struts || input)) {
            chrome.affectsStruts = struts;
            chrome.affectsInputRegion = input;
            layout._queueUpdateRegions();
        }
    };
}

const EDGE_DEPTH = 12;
const EDGE_DWELL_MS = 90;
const BUTTONS = Clutter.ModifierType.BUTTON1_MASK | Clutter.ModifierType.BUTTON2_MASK |
    Clutter.ModifierType.BUTTON3_MASK;

export class EdgeReveal {
    constructor(controller) {
        this._controller = controller;
        this._tracker = cursorTracker();
        // Before GNOME 50 it is told only while someone asks the tracker to follow the pointer.
        this._tracker.track_position?.();
        this._watch = this._tracker.connect('position-invalidated', () => this._check());
        this._dwell = 0;
        this._candidate = null;
    }

    _atEdge() {
        const controller = this._controller;
        if (!controller._autoHidden && !controller._mirrors.some(mirror => mirror.autoHidden))
            return null;

        const [x, y, modifiers] = global.get_pointer();
        if (Main.modalCount || modifiers & BUTTONS)
            return null;

        const depth = EDGE_DEPTH * displayScale();
        for (const mirror of [null, ...controller._mirrors]) {
            const monitor = mirror?.monitor ?? controller._monitor;
            const island = mirror?.island ?? controller._island;
            const hidden = mirror ? mirror.autoHidden : controller._autoHidden;
            if (!hidden || !island.mapped || !monitor ||
                (controller._fullscreenOn(monitor) && !controller._revealsOverFullscreen(monitor)))
                continue;

            const width = island._width.target;
            if (atIslandEdge(monitor, width, depth, x, y))
                return {island, mirror};
        }
        return null;
    }

    _check() {
        if (this._controller._destroying)
            return;
        const target = this._atEdge();
        if (this._candidate === (target?.island ?? null))
            return;
        this._cancel();
        if (!target)
            return;

        this._candidate = target.island;
        this._dwell = GLib.timeout_add(GLib.PRIORITY_DEFAULT, EDGE_DWELL_MS, () => {
            this._dwell = 0;
            this._candidate = null;
            if (!this._controller._destroying && this._atEdge()?.island === target.island)
                this._controller._onPushed(target.mirror);
            return GLib.SOURCE_REMOVE;
        });
    }

    _cancel() {
        if (this._dwell)
            GLib.Source.remove(this._dwell);
        this._dwell = 0;
        this._candidate = null;
    }

    destroy() {
        this._cancel();
        this._tracker.disconnect(this._watch);
        this._tracker.untrack_position?.();
    }
}
