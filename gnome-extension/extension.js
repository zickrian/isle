// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Isle: a notch-style island for the GNOME top bar. The extension only draws;
// isled (the Rust daemon) tracks media, timers and system state over D-Bus.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

import {Controller} from './src/controller.js';
import {applyZoom, wantedZoom} from './src/textSize.js';
import {releaseIconTheme, setIconDir} from './src/widgets.js';

/** The entry point GNOME Shell loads; everything else hangs off the controller. */
export default class IsleExtension extends Extension {
    /** Icons first: the widgets the controller builds look them up; then the size Text Size gives it. */
    enable() {
        setIconDir(this.dir.get_child('icons'));
        this._settings = this.getSettings();
        this._desktop = new Gio.Settings({schema_id: 'org.gnome.desktop.interface'});
        this._zoom = wantedZoom(this._settings, this._desktop);
        applyZoom(this, this._zoom);
        this._controller = new Controller(this);
        // Text Size, a display or Settings → Size changed what fits: at a new zoom the island is built anew, as
        // after unlocking. Icons and what code measures take the size they are built with (compat.js).
        const resize = () => {
            this._rebuild ||= GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
                this._rebuild = 0;
                const zoom = wantedZoom(this._settings, this._desktop);
                if (zoom !== this._zoom) {
                    this._zoom = zoom;
                    this._controller.destroy();
                    applyZoom(this, zoom);
                    this._controller = new Controller(this);
                }
                return GLib.SOURCE_REMOVE;
            });
        };
        this._resizers = [
            [this._desktop, this._desktop.connect('changed::text-scaling-factor', resize)],
            [Main.layoutManager, Main.layoutManager.connect('monitors-changed', resize)],
            [this._settings, this._settings.connect('changed::open-size', resize)],
        ];
    }

    /** Takes the island down; GNOME also calls this when the screen locks, and takes the stylesheet off after. */
    disable() {
        this._resizers.forEach(([source, id]) => source.disconnect(id));
        if (this._rebuild)
            GLib.Source.remove(this._rebuild);
        this._rebuild = 0;
        this._controller?.destroy();
        this._controller = null;
        this._settings = this._desktop = null;
        releaseIconTheme();
    }
}
