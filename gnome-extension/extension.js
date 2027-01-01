// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

import {Controller} from './src/controller.js';
import {LockLevel} from './src/lockLevel.js';
import {setMotionTime} from './src/motion.js';
import {holdBanners} from './src/notifications.js';
import {hostMode} from './src/hostRules.js';
import {DISPLAY_KEYS, TAB_KEYS, applyZoom, wantedZoom} from './src/textSize.js';
import {releaseIconTheme, setIconDir} from './src/widgets.js';

/** The entry point GNOME Shell loads; everything else hangs off the controller. */
export default class IsleExtension extends Extension {
    /** The song last seen playing (title and artist), kept across the islands built as the screen unlocks or the
     * size changes, so only a new one peeks (see `Controller._onNowPlaying`). */
    lastTrack = null;
    /** GNOME's bar could not be taken into the island, or another extension took it from there: left to it until the
     * setting changes or Isle starts again, so the two never fight over it. */
    barRefused = false;

    /** Icons first: the widgets the controller builds look them up; then the size Text Size gives it. */
    enable() {
        setIconDir(this.dir.get_child('icons'));
        this._settings = this.getSettings();
        this._desktop = new Gio.Settings({schema_id: 'org.gnome.desktop.interface'});
        this._zoom = wantedZoom(this._settings, this._desktop);
        applyZoom(this, this._zoom);
        // Turned on through the lock screen too (metadata.json's `session-modes`), where there is no island: it is
        // taken down as the screen locks and built anew as it unlocks, GNOME's banners kept away meanwhile.
        this._locked = Main.sessionMode.isLocked;
        // Turned off and on again while locked (GNOME does so as it turns off an extension turned on before Isle
        // that stays off on the lock screen): the block `disable` let go is taken again before any banner can show.
        if (this._locked)
            holdBanners(true, !this._settings.get_boolean('gnome-banners'));
        const motion = () => setMotionTime(this._settings.get_int('island-motion-ms'));
        motion();
        this._lockLevel = this._locked ? new LockLevel(this._settings) : null;
        this._controller = this._locked ? null : new Controller(this);
        this._sessionId = Main.sessionMode.connect('updated', () => this._syncLock());
        // Text Size, a display or Settings → Size changed what fits: at a new zoom the island is built anew, as
        // after unlocking. Icons and what code measures take the size they are built with (compat.js).
        const resize = () => {
            this._rebuild ||= GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
                this._rebuild = 0;
                const zoom = wantedZoom(this._settings, this._desktop);
                if (zoom !== this._zoom) {
                    this._zoom = zoom;
                    this._controller?.destroy();
                    applyZoom(this, zoom);
                    this._controller = this._locked ? null : new Controller(this);
                }
                return GLib.SOURCE_REMOVE;
            });
        };
        this.barRefused = false;
        this._resizers = [
            [this._settings, this._settings.connect('changed::island-motion-ms', motion)],
            // GNOME's bar in the island or not: another island altogether; which way it shows there, the same one.
            [this._settings, this._settings.connect('changed::bar-in-island', () => {
                this.barRefused = false;
                const wanted = hostMode(this._settings.get_string('bar-in-island')) !== null;
                if (wanted !== Boolean(this._controller?.hostsBar))
                    this.rebuildIsland();
            })],
            [this._desktop, this._desktop.connect('changed::text-scaling-factor', resize)],
            [Main.layoutManager, Main.layoutManager.connect('monitors-changed', resize)],
            [this._settings, this._settings.connect('changed::open-size', resize)],
            // More tabs make the header wider: at a large Text Size it may then fit only smaller.
            // And another display may now hold the island, or none but the main one.
            ...[...TAB_KEYS, ...DISPLAY_KEYS].map(key => [this._settings, this._settings.connect(`changed::${key}`, resize)]),
        ];
    }

    /** The screen locked or unlocked: no island on the lock screen, and the one built as it unlocks finds GNOME's
     * banners still blocked, so none that waited shows as GNOME's own first (#106). */
    _syncLock() {
        const locked = Main.sessionMode.isLocked;
        if (locked === this._locked)
            return;
        this._locked = locked;
        if (locked) {
            holdBanners(true);
            this._controller?.destroy();
            this._controller = null;
            this._lockLevel ??= new LockLevel(this._settings);
        } else {
            // Its notification centre, built a moment later, takes the block over (notifications.js).
            this._controller ??= new Controller(this);
        }
    }

    /** The island takes GNOME's OSDs from here on (a moment after it starts being built, see the controller): the lock
     * screen's level lets go of them. */
    releaseLockLevel() {
        this._lockLevel?.destroy();
        this._lockLevel = null;
    }

    /** Builds the island anew, as after unlocking, once what is running is over. */
    rebuildIsland() {
        this._anew ||= GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._anew = 0;
            this._controller?.destroy();
            this._controller = this._locked ? null : new Controller(this);
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Takes the island down, and takes the stylesheet off after. On the lock screen it stays on (`unlock-dialog`
     * in metadata.json) to keep GNOME's banners blocked until the island is back, and to show the volume's and the
     * brightness's level (lockLevel.js). */
    disable() {
        Main.sessionMode.disconnect(this._sessionId);
        this._resizers.forEach(([source, id]) => source.disconnect(id));
        if (this._rebuild)
            GLib.Source.remove(this._rebuild);
        if (this._anew)
            GLib.Source.remove(this._anew);
        this._rebuild = this._anew = 0;
        this._controller?.destroy();
        this._controller = null;
        this.releaseLockLevel();
        holdBanners(false);
        // Turned off for good (not by GNOME at the lock screen, #106): on again, a song playing then is new.
        if (!Main.sessionMode.isLocked)
            this.lastTrack = null;
        this._settings = this._desktop = null;
        releaseIconTheme();
    }
}
