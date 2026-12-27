// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Shell from 'gi://Shell';

import {isSuperProductivity} from './taskRules.js';

/** Turns isled's Super Productivity on and off as Settings say, and has it asked as the app opens, closes, or is left or
 * come back to: its local API tells of nothing by itself. Nothing is listened to while it is off. */
export class SuperProductivity {
    constructor(daemon, settings) {
        this._daemon = daemon;
        this._settings = settings;
        settings.connectObject('changed::super-productivity', () => this.sync(), 'changed::tasks-timer', () => this.sync(), this);
        this.sync();
    }

    /** Tells isled, which forgets it as it restarts. */
    sync() {
        const on = this._settings.get_boolean('super-productivity');
        this._daemon.attemptQuietly('onlineTasks', 'SetSuperProductivity', on, this._settings.get_string('tasks-timer') !== 'off');
        if (on)
            this._listen();
        else
            this._stop();
    }

    _listen() {
        if (this._listening)
            return;
        this._listening = true;
        const look = () => this._daemon.attemptQuietly('onlineTasks', 'Look');
        Shell.AppSystem.get_default().connectObject('app-state-changed', (_system, app) => {
            // Only its id: an app known by its window alone has none left as it stops, and GNOME Shell ends at once when
            // asked for anything read from it, such as its name.
            if (isSuperProductivity(app.id))
                look();
        }, this);
        const tracker = Shell.WindowTracker.get_default();
        // An AppImage without an entry of its own is told by its window.
        const inFront = () => isSuperProductivity(tracker.focus_app?.id) ||
            isSuperProductivity(global.display.focus_window?.get_wm_class());
        let was = inFront();
        tracker.connectObject('notify::focus-app', () => {
            const is = inFront();
            if (is !== was)
                look();
            was = is;
        }, this);
    }

    _stop() {
        this._listening = false;
        Shell.AppSystem.get_default().disconnectObject(this);
        Shell.WindowTracker.get_default().disconnectObject(this);
    }

    /** Isle stops: isled asks for nothing more. */
    destroy() {
        this._stop();
        this._settings.disconnectObject(this);
        this._daemon.attemptQuietly('onlineTasks', 'SetSuperProductivity', false, false);
    }
}
