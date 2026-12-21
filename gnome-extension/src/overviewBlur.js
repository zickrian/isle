// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Shell from 'gi://Shell';
import St from 'gi://St';

import * as Background from 'resource:///org/gnome/shell/ui/background.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {displayScale} from './compat.js';

const KEY = 'overview-blur';
const BLUR_MY_SHELL = 'blur-my-shell@aunetx';
const ACTIVE = 1;
/** How far the wallpaper is blurred, in CSS pixels, and how much of its light is kept for the icons over it. */
const RADIUS = 60;
const BRIGHTNESS = 0.6;

/** The wallpaper, blurred, behind the overview in place of its plain grey. Nothing moves under the blur, so it is
 * drawn once and kept until the wallpaper changes; while the overview is closed it is not drawn at all. Left to
 * Blur My Shell while that is on, which blurs the overview itself. */
export class OverviewBlur {
    constructor(settings) {
        this._settings = settings;
        this._layers = [];
        this._changed = settings.connect(`changed::${KEY}`, () => this._sync());
        this._extensions = Main.extensionManager.connect('extension-state-changed', () => this._sync());
        Main.layoutManager.connectObject('monitors-changed', () => this._rebuild(), this);
        St.ThemeContext.get_for_stage(global.stage).connectObject('notify::scale-factor', () => this._rebuild(), this);
        this._sync();
    }

    _wanted() {
        return this._settings.get_boolean(KEY) && Main.extensionManager.lookup(BLUR_MY_SHELL)?.state !== ACTIVE;
    }

    _sync() {
        if (this._wanted() !== Boolean(this._layers.length))
            this._rebuild();
    }

    _rebuild() {
        this._clear();
        if (!this._wanted())
            return;
        const group = Main.layoutManager.overviewGroup;
        for (const monitor of Main.layoutManager.monitors) {
            const actor = new St.Widget({x: monitor.x, y: monitor.y, width: monitor.width, height: monitor.height,
                clip_to_allocation: true});
            actor.add_effect(new Shell.BlurEffect({mode: Shell.BlurMode.ACTOR, radius: RADIUS * displayScale(),
                brightness: BRIGHTNESS}));
            const manager = new Background.BackgroundManager({container: actor, monitorIndex: monitor.index,
                controlPosition: false});
            group.insert_child_at_index(actor, 0);
            this._layers.push({actor, manager});
        }
    }

    _clear() {
        for (const {actor, manager} of this._layers) {
            manager.destroy();
            actor.destroy();
        }
        this._layers = [];
    }

    destroy() {
        this._settings.disconnect(this._changed);
        Main.extensionManager.disconnect(this._extensions);
        Main.layoutManager.disconnectObject(this);
        St.ThemeContext.get_for_stage(global.stage).disconnectObject(this);
        this._clear();
    }
}
