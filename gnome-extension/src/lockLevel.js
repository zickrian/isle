// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import * as Alerts from './alerts.js';
import {px} from './compat.js';
import {PeekView} from './peek.js';
import {OsdHook} from './shell.js';
import * as Theme from './theme.js';

/** From the display's top (CSS px), and how long it takes to come and go. */
const MARGIN = 6;
const COME_MS = 260;
const GO_MS = 200;

/** The volume's and the brightness's level on the lock screen, where there is no island (#150): the island's own alert
 * in a black pill at the top, and nothing else of Isle's. Always black: glass would show the windows behind the lock. */
export class LockLevel {
    /** Takes GNOME's OSDs until destroyed; nothing is built before the first one. */
    constructor(settings) {
        this._settings = settings;
        this._timer = 0;
        this._pill = null;
        this._hook = new OsdHook((icon, label, level, maxLevel, displays) => this._show(icon, label, level, maxLevel, displays));
    }

    /** Shows a level on the main display; GNOME shows its own on the others. False leaves it to GNOME. */
    _show(icon, label, level, maxLevel, displays) {
        const {primaryMonitor: monitor, primaryIndex, monitors} = Main.layoutManager;
        const own = displays ? displays[primaryIndex] : {level, maxLevel};
        if (!this._settings.get_boolean('replace-osd') || !monitor || !own)
            return false;
        const alert = Alerts.osd(icon, label, own.level, own.maxLevel);
        if (!['Volume', 'Brightness'].includes(alert.title) || alert.level === null)
            return false;
        this._pill ?? this._build();
        const coming = !this._pill.visible;
        // On the stage first: its words are measured in their own style.
        this._pill.show();
        this._peek.setAlert(alert, null, {fresh: coming});
        const width = this._peek.preferredWidth, height = this._peek.preferredHeight;
        this._pill.set_size(width, height);
        this._pill.set_position(monitor.x + Math.round((monitor.width - width) / 2), monitor.y + px(MARGIN));
        this._pill.remove_all_transitions();
        if (coming)
            this._pill.set({opacity: 0, translation_y: -height});
        this._pill.ease({opacity: 255, translation_y: 0, duration: COME_MS, mode: Clutter.AnimationMode.EASE_OUT_CUBIC});
        this._cancel();
        this._timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, alert.duration, () => {
            this._timer = 0;
            this._pill.ease({opacity: 0, translation_y: -height, duration: GO_MS, mode: Clutter.AnimationMode.EASE_IN_CUBIC,
                onComplete: () => this._pill.hide()});
            return GLib.SOURCE_REMOVE;
        });
        return monitors.length > 1 ? [primaryIndex] : true;
    }

    _build() {
        // Not once unlocked: the island has its own look by then.
        if (Main.sessionMode.isLocked)
            Theme.setTheme('black');
        this._peek = new PeekView();
        this._pill = new St.Bin({style_class: 'isle-lock-level', reactive: false, visible: false, child: this._peek,
            x_align: Clutter.ActorAlign.FILL, y_align: Clutter.ActorAlign.FILL});
        Main.layoutManager.addTopChrome(this._pill);
    }

    _cancel() {
        if (this._timer)
            GLib.source_remove(this._timer);
        this._timer = 0;
    }

    /** GNOME's OSDs are its own again, and the pill is gone. */
    destroy() {
        this._hook.destroy();
        this._cancel();
        this._pill?.destroy();
        this._pill = this._peek = null;
    }
}
