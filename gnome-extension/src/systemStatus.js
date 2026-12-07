// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// GNOME's Quick Settings status tray: its indicator icons, the power profile, sound, network and battery. The right
// corner island owns the visible tray; center copies stay hidden. Clicking it opens Quick Settings, wherever that panel
// is hosted. The network is what isled says: it has no Wi-Fi strength, so a connection is one icon.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {iconSize, quickSettingsIndicators} from './compat.js';
import {
    batteryIconName, mirrorShown, mirrorStyleClass, networkIconName, showsStatus, statusLook, statusProfileLook,
} from './barItemRules.js';
import {PowerProfile} from './powerProfile.js';
import {LOW_BATTERY, label} from './widgets.js';

/** The icon size, in CSS pixels. */
const ICON_SIZE = 14;

export const SystemStatus = GObject.registerClass({
    Signals: {'profile-changed': {}, 'extras-changed': {}},
}, class SystemStatus extends St.Button {
    /** `audio` is the sound output to show (none on the copies on other displays, which have no mixer to follow). */
    _init(daemon, settings, audio = null) {
        super._init({
            style_class: 'isle-status',
            accessible_name: 'Quick Settings',
            y_align: Clutter.ActorAlign.CENTER,
            visible: false,
        });
        this._daemon = daemon;
        this._settings = settings;
        this._audio = audio;
        this._hasProfile = false;
        this._hasSound = false;
        this._profile = this._statusIcon();
        this._sound = this._statusIcon();
        this._battery = this._statusIcon();
        this._percent = label('', 'isle-status-percent');
        this._network = this._statusIcon();
        this._row = new St.BoxLayout({style_class: 'isle-status-row', y_align: Clutter.ActorAlign.CENTER});
        // GNOME's own indicator icons, each a copy of one of its (see `_mirrorIndicators`, made again whenever GNOME's indicators gain or lose one).
        this._extras = new St.BoxLayout({style_class: 'isle-status-row', y_align: Clutter.ActorAlign.CENTER, visible: false});
        this._mirrors = [];
        this._links = [];
        for (const part of [this._extras, this._profile, this._sound, this._network, this._battery, this._percent])
            this._row.add_child(part);
        this.child = this._row;
        this._mirrorIndicators();
        this._audioId = audio?.connect('changed', () => this.sync());
        // Hidden until the daemon answers, and for good without one.
        this._power = new PowerProfile(() => this.sync());
        this.sync();
        this.connect('destroy', () => {
            if (this._audioId)
                this._audio.disconnect(this._audioId);
            this._power.destroy();
            this._unlink();
        });
    }

    _link(object, signal, callback) {
        this._links.push([object, object.connect(signal, callback)]);
    }

    _unlink() {
        for (const [object, id] of this._links)
            object.disconnect(id);
        this._links = [];
    }

    /** Makes a copy of each of GNOME's indicator icons in `_extras`, and keeps it in step with its source: the icon,
     * its style (the red of a recording) and whether it shows. GNOME's actors stay where they are. */
    _mirrorIndicators() {
        this._unlink();
        for (const mirror of this._mirrors)
            mirror.destroy();
        this._mirrors = [];
        const box = Main.panel.statusArea.quickSettings?._indicators;
        if (box) {
            const again = () => this._mirrorIndicators();
            this._link(box, 'child-added', again);
            this._link(box, 'child-removed', again);
            for (const indicator of box.get_children()) {
                this._link(indicator, 'child-added', again);
                this._link(indicator, 'child-removed', again);
            }
        }
        for (const {source, indicator} of quickSettingsIndicators(Main.panel.statusArea.quickSettings)) {
            const mirror = this._statusIcon();
            this._extras.add_child(mirror);
            this._mirrors.push(mirror);
            const update = () => this._updateMirror(mirror, source, indicator);
            for (const signal of ['notify::icon-name', 'notify::gicon', 'notify::style-class', 'notify::visible'])
                this._link(source, signal, update);
            this._link(indicator, 'notify::visible', update);
            update();
        }
        this._syncExtras();
    }

    _updateMirror(mirror, source, indicator) {
        if (source.icon_name)
            mirror.icon_name = source.icon_name;
        else
            mirror.gicon = source.gicon;
        mirror.style_class = mirrorStyleClass(source.style_class);
        mirror.visible = mirrorShown(source.visible, [indicator.visible]);
        this._syncExtras();
    }

    /** Hides the row when no copy shows, and tells the layout when that changes (copies come and go with services). */
    _syncExtras() {
        const count = this._mirrors.filter(mirror => mirror.visible).length;
        this._extras.visible = count > 0;
        if (count !== this._extraCount) {
            this._extraCount = count;
            this.emit('extras-changed');
        }
    }

    _statusIcon() {
        return new St.Icon({style_class: 'isle-status-icon', icon_size: iconSize(ICON_SIZE), y_align: Clutter.ActorAlign.CENTER});
    }

    /** Whether a click opens Quick Settings: the island's own does, the copies on other displays only show. */
    set clickable(clickable) {
        this.set({reactive: clickable, can_focus: clickable, track_hover: clickable});
    }

    /** Whether this copy belongs in the current island; center copies can hide the tray while the right island owns it. */
    set shown(shown) {
        if (this._shown === shown)
            return;
        this._shown = shown;
        this.sync();
    }

    /** Whether the battery's % shows; the pill gives it up when it is crowded (see `crowdedStatus`). */
    set percentShown(shown) {
        this._percentShown = shown;
        this._percent.visible = shown && this._battery.visible;
    }

    /** Whether the battery (its icon and %) shows, when there is one; the closed island's Settings switch. */
    set batteryShown(shown) {
        if (this._batteryOn === shown)
            return;
        this._batteryOn = shown;
        this.sync();
    }

    /** Whether the network's icon shows; the closed island's Settings switch. */
    set networkShown(shown) {
        if (this._networkOn === shown)
            return;
        this._networkOn = shown;
        this.sync();
    }

    /** Whether the performance mode's icon shows, when there is a profile to show. */
    set profileShown(shown) {
        this._profileShown = shown;
        this._profile.visible = shown && this._hasProfile;
    }

    /** Whether the sound's icon shows, when there is an output to show. */
    set soundShown(shown) {
        this._soundShown = shown;
        this._sound.visible = shown && this._hasSound;
    }

    /** The % and the gap before it, in stage pixels: what dropping it gives back. 0 with no battery. */
    get percentWidth() {
        return this._battery.visible ? this._partWidth(this._percent) : 0;
    }

    /** The performance mode's icon and its gap, in stage pixels; 0 with no profile. */
    get profileWidth() {
        return this._hasProfile ? this._partWidth(this._profile) : 0;
    }

    /** The sound's icon and its gap, in stage pixels; 0 with no output. */
    get soundWidth() {
        return this._hasSound ? this._partWidth(this._sound) : 0;
    }

    _partWidth(part) {
        if (!this.get_stage())
            return 0;
        return Math.ceil(part.get_preferred_width(-1)[1] + this._row.get_theme_node().get_length('spacing'));
    }

    /** Shows what isled and Settings say now; the owner calls it as either changes. */
    sync() {
        const on = showsStatus(this._settings.get_boolean('bar-in-island'), this._settings.get_strv('bar-in-island-keep'));
        const look = statusLook(this._daemon.state.system, LOW_BATTERY);
        this.visible = on && this._shown !== false;
        // None on a desktop: only the network.
        const hasBattery = look.percent !== null && this._batteryOn !== false;
        this._battery.visible = hasBattery;
        this._battery.icon_name = batteryIconName(look.percent, look.plugged, look.low);
        // Red when low, as the low-battery alert is.
        if (look.low)
            this._battery.add_style_class_name('isle-compact-warning');
        else
            this._battery.remove_style_class_name('isle-compact-warning');
        this._percent.text = look.percent === null ? '' : `${look.percent}%`;
        this._percent.visible = this._percentShown !== false && hasBattery;
        this._network.visible = this._networkOn !== false;
        this._network.icon_name = networkIconName(look.network);
        // GNOME's icons, not Isle's own: icon() would swap some (Wi-Fi, the speaker) for Isle's drawings.
        const profile = statusProfileLook(this._power?.active);
        const hadProfile = this._hasProfile;
        this._hasProfile = profile !== null;
        this._profile.visible = this._hasProfile && this._profileShown !== false;
        if (profile)
            this._profile.icon_name = profile.icon;
        this._hasSound = Boolean(this._audio?.hasOutput);
        this._sound.visible = this._hasSound && this._soundShown !== false;
        if (this._audio)
            this._sound.icon_name = this._audio.iconName;
        // The profile comes and goes with the daemon's own signal, so whoever lays this out has to be told its width changed.
        if (hadProfile !== this._hasProfile)
            this.emit('profile-changed');
    }
});
