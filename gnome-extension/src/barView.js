// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {LevelBar, VolumeGlyph, ownIcon} from './widgets.js';

/** The handle's height under the strip, in CSS px. */
export const HANDLE_HEIGHT = 14;

/** How long a level changed with the island open stays in the clock's place, as long as the closed island's alert. */
const LEVEL_MS = 1500;
const LEVEL_IN_MS = 140;
const LEVEL_WIDTH = 64;

/** The volume (or another level) in a clock's place for a moment: `holder` keeps its width meanwhile, so nothing beside
 * it moves. Its other children must come and go by nobody else's hand: they are put back as they were. `short`, it is
 * its sign and number alone, for a clock with no room for the bar. */
export const LevelSign = GObject.registerClass(
class LevelSign extends St.BoxLayout {
    _init(holder, {short = false} = {}) {
        super._init({style_class: 'isle-level-sign', x_expand: true, x_align: Clutter.ActorAlign.CENTER,
            y_align: Clutter.ActorAlign.CENTER, visible: false});
        this._holder = holder;
        this._short = short;
        this._away = [];
        this._timer = 0;
        this._volume = new VolumeGlyph({size: 14});
        this._icon = new St.Icon({style_class: 'isle-level-sign-icon', y_align: Clutter.ActorAlign.CENTER});
        this._level = new LevelBar({width: LEVEL_WIDTH});
        this._level.visible = !short;
        this._text = new St.Label({style_class: 'isle-level-sign-text', y_align: Clutter.ActorAlign.CENTER});
        for (const part of [this._volume, this._icon, this._level, this._text])
            this.add_child(part);
        holder.add_child(this);
        this.connect('destroy', () => this._stop());
    }

    /** Shows `alert` (see `osd` in alerts.js), one with a level, its GNOME icon `gicon`. */
    flash(alert, gicon) {
        this._volume.visible = Boolean(alert.volume);
        this._icon.visible = !alert.volume;
        if (alert.volume)
            this._volume.setLevel(alert.volume.level, alert.volume.muted);
        else
            this._icon.gicon = ownIcon(gicon);
        this._level.level = alert.level;
        this._text.text = alert.levelText;
        if (!this.visible) {
            const {width} = this._holder;
            this._away = this._holder.get_children().filter(child => child !== this && child.visible);
            this._away.forEach(child => child.hide());
            this.opacity = 0;
            this.show();
            this.ease({opacity: 255, duration: LEVEL_IN_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
            if (!this._short)
                this._holder.width = Math.max(width, this._holder.get_preferred_width(-1)[1]);
        }
        this._stop();
        this._timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, LEVEL_MS, () => {
            this._timer = 0;
            this.hide();
            this._away.splice(0).forEach(child => child.show());
            if (!this._short)
                this._holder.width = -1;
            return GLib.SOURCE_REMOVE;
        });
    }

    _stop() {
        if (this._timer)
            GLib.source_remove(this._timer);
        this._timer = 0;
    }
});

/** What is under GNOME's bar while the island shows it alone (see panelHost.js): a handle that says there is more below.
 * Pressed, it emits `pages-requested`; `handle-hovered` as the pointer comes to it or goes. */
export const BarView = GObject.registerClass({
    Signals: {'pages-requested': {}, 'handle-hovered': {param_types: [GObject.TYPE_BOOLEAN]}},
}, class BarView extends St.Widget {
    _init() {
        super._init({style_class: 'isle-bar-view', layout_manager: new Clutter.BinLayout()});
        const handle = new St.Button({
            style_class: 'isle-bar-handle',
            accessible_name: 'Open the island',
            track_hover: true,
            x_expand: true,
            y_expand: true,
            x_align: Clutter.ActorAlign.CENTER,
            y_align: Clutter.ActorAlign.END,
            child: new St.Widget({style_class: 'isle-bar-handle-line', x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER}),
        });
        handle.connect('clicked', () => this.emit('pages-requested'));
        handle.connect('notify::hover', () => this.emit('handle-hovered', handle.hover));
        this.add_child(handle);
    }
});
