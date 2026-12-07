// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The Item_Content of an open corner island (sideViews.js SideOpenView): one pane per Bar_Item, each reading its
// own source and drawn again as it changes, with a short empty-state line when it has nothing to show. Each pane
// is a plain class with `actor` (an St.BoxLayout it fills), `sync()`, `destroy()` and `isEmpty`; `onChanged` tells
// the view its pane changed, so it sizes itself again. The sources are the ones the centre island's own items use:
// the Vitals watcher (vitals.js), isled's system state (what systemStatus.js reads), the wall clock and the privacy
// monitor.

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {VERTICAL, iconSize, onUiScale, uiScale} from './compat.js';
import {LARGE_PAGE_HEIGHT, PAGE_HEIGHT} from './expanded.js';
import {QuickSettingsPage} from './pages/quickSettings.js';
import {quickWidthFor} from './quickSettingsRules.js';
import * as Format from './format.js';
import {watchClock} from './wallClock.js';
import {openVitalsMenu} from './vitals.js';
import {icon, label} from './widgets.js';

/** A row's icon, in CSS pixels. */
const ICON_SIZE = 14;

/** What one pane holds in common: its actor, the services it watches, and telling its view it changed. */
class Pane {
    /** `onChanged` is the view's callback, called after each `sync()` (see SideOpenView). */
    constructor(onChanged = null) {
        this.actor = new St.BoxLayout({style_class: 'isle-pane', ...VERTICAL, x_expand: true});
        this._onChanged = onChanged;
        this._links = [];
    }

    _link(object, signal, callback) {
        this._links.push([object, object.connect(signal, callback)]);
    }

    /** Tells the view the pane changed, so it measures again. */
    _changed() {
        this._onChanged?.();
    }

    /** An empty-state line (Requirement 3.7): a short dim sentence, no blank pane. */
    _emptyLine(text) {
        this.actor.destroy_all_children();
        this.actor.add_child(label(text, 'isle-pane-empty'));
    }

    /** Stops watching its services and drops its actor. */
    destroy() {
        for (const [object, id] of this._links) {
            try {
                object.disconnect(id);
            } catch {
                // Already gone with the service's own destroy.
            }
        }
        this._links = [];
        this.actor.destroy();
    }
}

/** One row of a pane: its icon, its name, and its value on the right. Returns the row's parts, to update in place. */
function paneRow({iconName = null, gicon = null, text = '', value = ''}) {
    const box = new St.BoxLayout({style_class: 'isle-pane-row', y_align: Clutter.ActorAlign.CENTER});
    const iconActor = new St.Icon({style_class: 'isle-pane-icon', icon_size: iconSize(ICON_SIZE),
        y_align: Clutter.ActorAlign.CENTER});
    if (gicon)
        iconActor.gicon = gicon;
    else if (iconName)
        iconActor.icon_name = iconName;
    const name = label(text, 'isle-pane-label', {x_expand: true});
    const valueLabel = label(value, 'isle-pane-value');
    box.add_child(iconActor);
    box.add_child(name);
    box.add_child(valueLabel);
    return {box, icon: iconActor, name, value: valueLabel};
}

/** Sets a row's warning colour on its icon and its value together. */
function warn(row, warning) {
    row.icon.style_class = `isle-pane-icon${warning ? ' isle-compact-warning' : ''}`;
    row.value.style_class = `isle-pane-value${warning ? ' isle-compact-warning' : ''}`;
}

/** Every reading the Vitals extension shows, live: each row its icon, name and value, over a limit in the warning
 * colour (Requirement 3.5). */
export class VitalsPane extends Pane {
    /** `vitals` is the Vitals watcher (null with the extension off: the empty state shows). */
    constructor({vitals, requestClose = null, onChanged}) {
        super(onChanged);
        this._vitals = vitals;
        this._requestClose = requestClose;
        /** The customise row, kept last; null until drawn, and again after the rows are cleared. */
        this._customize = null;
        /** Its rows by reading key, so an update sets a value, not a whole list again. */
        this._rows = new Map();
        /** Whether the empty line shows now. */
        this._empty = false;
        if (vitals)
            this._link(vitals, 'changed', () => this.sync());
        this.sync();
    }

    get isEmpty() {
        return !this._vitals || this._vitals.allEntries.length === 0;
    }

    /** Draws the watcher's every reading, in Vitals' own order. */
    sync() {
        const entries = this._vitals?.allEntries ?? [];
        if (!entries.length) {
            this._rows.clear();
            this._empty = true;
            this._customize = null;
            this._emptyLine('No Vitals readings');
            this._keepCustomize();
            this._changed();
            return;
        }
        if (this._empty) {
            this._empty = false;
            this._customize = null;
            this.actor.destroy_all_children();
        }
        const wanted = new Set(entries.map(entry => entry.key));
        for (const [key, row] of this._rows) {
            if (!wanted.has(key)) {
                row.box.destroy();
                this._rows.delete(key);
            }
        }
        entries.forEach((entry, at) => {
            let row = this._rows.get(entry.key);
            if (!row) {
                row = paneRow({iconName: entry.iconName, gicon: entry.gicon, text: entry.label});
                this._rows.set(entry.key, row);
                this.actor.add_child(row.box);
            }
            if (row.name.text !== entry.label)
                row.name.text = entry.label;
            row.value.text = entry.text;
            if (entry.gicon)
                row.icon.gicon = entry.gicon;
            else if (entry.iconName)
                row.icon.icon_name = entry.iconName;
            warn(row, entry.over);
            this.actor.set_child_at_index(row.box, at);
        });
        this._keepCustomize();
        this._changed();
    }

    /** The last row: a gear that closes the island and opens Vitals' own menu, where its sensors are chosen. */
    _keepCustomize() {
        if (!this._vitals)
            return;
        if (!this._customize) {
            const activate = () => {
                this._requestClose?.();
                openVitalsMenu();
            };
            const row = new St.BoxLayout({style_class: 'isle-pane-row', x_expand: true, y_align: Clutter.ActorAlign.CENTER});
            row.add_child(new St.Icon({gicon: icon('isle-settings'), style_class: 'isle-pane-icon',
                icon_size: iconSize(ICON_SIZE), y_align: Clutter.ActorAlign.CENTER}));
            row.add_child(label('Customize Vitals', 'isle-pane-label', {x_expand: true}));
            const button = new St.Button({style_class: 'isle-pane-action', child: row, x_expand: true,
                can_focus: true, accessible_name: 'Customize Vitals'});
            button.connect('clicked', activate);
            this._customize = button;
            this.actor.add_child(button);
        }
        this.actor.set_child_at_index(this._customize, -1);
    }
}

/** The time and the date, as the wall clock keeps them (Requirement 3.6). */
export class ClockPane extends Pane {
    constructor({onChanged}) {
        super(onChanged);
        this._time = label('', 'isle-pane-clock-time');
        this._date = label('', 'isle-pane-clock-date');
        this.actor.add_child(this._time);
        this.actor.add_child(this._date);
        /** What the labels measured last, so a tick that changes no width tells no one. */
        this._width = -1;
        this._stopClock = watchClock(() => this.sync());
        this.sync();
    }

    get isEmpty() {
        return false;
    }

    sync() {
        const now = GLib.DateTime.new_now_local();
        const {time, meridiem} = Format.clockParts(now);
        this._time.text = `${time}${meridiem ? ` ${meridiem}` : ''}`;
        // The whole date, the closed pill's short one apart ("Tue 20 Oct" is "Tuesday, 20 October 2026").
        this._date.text = now.format('%A %-d %B %Y');
        const width = Math.ceil(this._time.get_preferred_width(-1)[1] + this._date.get_preferred_width(-1)[1]);
        if (width !== this._width) {
            this._width = width;
            this._changed();
        }
    }

    destroy() {
        this._stopClock?.();
        super.destroy();
    }
}

/** What of the camera, the microphone, the screen and the phone is in use (Requirement 3.6): the same states the
 * closed pill's privacy dots draw (privacy.js), each "In use" in the warning colour. */
export class PrivacyPane extends Pane {
    /** The rows: what each source is named and drawn by. */
    static get SOURCES() {
        return [
            {id: 'camera', icon: 'camera', name: 'Camera'},
            {id: 'microphone', icon: 'audio-input-microphone', name: 'Microphone'},
            {id: 'screenShare', icon: 'screen-shared-symbolic', name: 'Screen sharing'},
            {id: 'recording', icon: 'media-record', name: 'Screen recording'},
            {id: 'phone', icon: 'phone', name: 'Phone'},
        ];
    }

    constructor({daemon, privacy, onChanged}) {
        super(onChanged);
        this._daemon = daemon;
        this._privacy = privacy;
        this._link(privacy, 'changed', () => this.sync());
        this._link(daemon, 'changed', (_daemon, key) => {
            if (key === 'share')
                this.sync();
        });
        this._rows = new Map();
        for (const source of PrivacyPane.SOURCES) {
            const row = paneRow({gicon: icon(source.icon), text: source.name});
            this._rows.set(source.id, row);
            this.actor.add_child(row.box);
        }
        this.sync();
    }

    get isEmpty() {
        return false;
    }

    sync() {
        const phone = Boolean(this._daemon.state.share?.active);
        const states = {
            camera: this._privacy.camera,
            microphone: this._privacy.microphone,
            screenShare: this._privacy.screenShare,
            recording: this._privacy.recording,
            phone,
        };
        for (const [id, row] of this._rows) {
            const on = Boolean(states[id]);
            row.value.text = on ? 'In use' : 'Off';
            warn(row, on);
        }
        this._changed();
    }
}

/** The most a corner island's content grows to (CSS px) before it scrolls: most of the display's height, so a long
 * list (Wi-Fi's networks) shows whole; never less than 400. ponytail: the main display's, not the one it is on. */
export function openContentCap() {
    const height = Main.layoutManager.primaryMonitor?.height ?? 0;
    return Math.max(400, Math.floor(height / uiScale() * 0.7));
}

/** Quick Settings as GNOME's own panel on the right has it: the Quick Settings page (pages/quickSettings.js), the
 * same as the centre island's tab but here, holding GNOME's menu while this pane exists (the controller makes the
 * item only where Quick Settings is placed, so the tab and this are never both holding it). Its tiles and sliders are
 * as wide as the tab's, its height what they need, and a toggle's menu opens in it in place of the tiles. */
export class QuickPane extends Pane {
    constructor({daemon, settings, requestClose, onChanged}) {
        super(onChanged);
        this._large = false;
        this.page = new QuickSettingsPage(daemon, settings, {height: PAGE_HEIGHT});
        this.page.add_style_class_name('isle-side-quick');
        this.actor.add_child(this.page);
        onUiScale(this.page, scale => (this.page.width = this._innerWidth * scale));
        this.page.connect('height-wanted', () => this._syncHeight());
        this.page.connect('width-changed', () => {
            this.page.width = this._innerWidth * uiScale();
            this._changed();
        });
        this.page.connect('request-close', () => requestClose());
        this.page.connect('availability-changed', () => this._changed());
        this.page.hold(true);
        this._syncHeight();
    }

    /** The page's width between the pane's edges, in CSS pixels: the tab's less its own padding, which the island's
     * has here. */
    get _innerWidth() {
        return quickWidthFor(this._large) - 40;
    }

    /** Its width is fixed: the island is its own width and the island's padding wide (see `SideOpenView.naturalSize`). */
    get fixedWidth() {
        return true;
    }

    get isEmpty() {
        return !this.page.held;
    }

    contentHeight(preferred) {
        return this.page.menuOpen ? this.page.pageHeight * uiScale() : preferred;
    }

    setLarge(large) {
        if (large === this._large)
            return;
        this._large = large;
        if (large)
            this.page.add_style_class_name('isle-large');
        else
            this.page.remove_style_class_name('isle-large');
        this._syncHeight();
        this.page.width = this._innerWidth * uiScale();
    }

    /** On screen only while the island is open on it: opened, it builds its tiles again; closed, a toggle's menu
     * left open goes back to GNOME. */
    setShown(shown) {
        this.page.setActive(shown);
    }

    /** The page as tall as its tiles need (within its own cap), as the island's page area does for the tab. */
    _syncHeight() {
        this.page.pageHeight = this.page.heightFor(this._large ? LARGE_PAGE_HEIGHT : PAGE_HEIGHT, openContentCap());
        this._changed();
    }

    sync() {
        this._changed();
    }

    destroy() {
        // Lets go of GNOME's menu with the page, a toggle's menu in the detail view back where it was.
        this.page.release();
        super.destroy();
    }
}

/** The pane an item's content is: its class by the item's id (SideOpenView asks, giving the services the closed
 * view has and the callback a change calls). Null for an id no pane is. */
export function paneFor(id, services, onChanged) {
    switch (id) {
    case 'vitals':
        return new VitalsPane({vitals: services.vitals, requestClose: services.requestClose, onChanged});
    case 'clock':
        return new ClockPane({onChanged});
    case 'privacy':
        return new PrivacyPane({daemon: services.daemon, privacy: services.privacy, onChanged});
    case 'quick':
        return new QuickPane({daemon: services.daemon, settings: services.settings, requestClose: services.requestClose,
            onChanged});
    default:
        return null;
    }
}
