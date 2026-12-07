// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// What a side island shows closed: the items its corner holds (Settings → Top bar in the island), in the order
// the layout gives them, in one row: Vitals' values, the clock, the privacy dots.
// A click on an item emits `item-clicked(id)`; a click on the pill beside them emits it with ''. Opening is the
// controller's to decide.
// Signals: `item-clicked(id)`, `content-changed` (what shows, or how wide, changed).
//
// SideOpenView is what it shows open: a Header_Row with one icon button per item (no close button: a click elsewhere, Escape or the pointer leaving closes it), and below
// it the pane of the Active_Item. The panes are placeholders until the item content lands (task 6).
// Signals: `active-changed(id)`, `close-requested`.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {VERTICAL, iconSize, uiScale} from './compat.js';
import {resolveActive} from './barContainerRules.js';
import * as Format from './format.js';
import {openContentCap, paneFor} from './sidePanes.js';
import {SystemStatus} from './systemStatus.js';
import {VitalsPill} from './vitalsPill.js';
import {watchClock} from './wallClock.js';
import {PrivacyDots, icon} from './widgets.js';

export const SideClosedView = GObject.registerClass({
    Signals: {
        'item-clicked': {param_types: [GObject.TYPE_STRING]},
        'content-changed': {},
    },
}, class SideClosedView extends St.BoxLayout {
    /** `vitals` is the Vitals watcher (none: the item is left out). */
    _init({side, daemon, settings, privacy, call, audio, vitals, barItems = null}) {
        super._init({style_class: 'isle-side-closed'});
        this._side = side;
        this._daemon = daemon;
        this._settings = settings;
        this._privacy = privacy;
        this._call = call;
        this._items = [];
        this._links = [];

        this._vitals = vitals ? new VitalsPill(vitals, true) : null;
        this._status = new SystemStatus(daemon, settings, audio);
        this._status.shown = side === 'right';
        this._clock = new St.Label({style_class: 'isle-compact-clock', y_align: Clutter.ActorAlign.CENTER});
        this._clockButton = new St.Button({style_class: 'isle-side-item', y_align: Clutter.ActorAlign.CENTER, child: this._clock});
        this._dots = new PrivacyDots();
        this._dotsButton = new St.Button({style_class: 'isle-side-item', y_align: Clutter.ActorAlign.CENTER,
            child: this._dots, visible: false});
        // Quick Settings, where the status icons have nothing to show: its own icon.
        this._quickButton = new St.Button({style_class: 'isle-side-item', accessible_name: 'Quick Settings',
            y_align: Clutter.ActorAlign.CENTER, visible: false,
            child: new St.Icon({gicon: icon('isle-quick'), icon_size: iconSize(14)})});
        // The top bar's other items (tray icons, extensions' indicators): one icon, as the items are in the open pane.
        this._trayButton = new St.Button({style_class: 'isle-side-item', accessible_name: 'Tray',
            y_align: Clutter.ActorAlign.CENTER, visible: false,
            child: new St.Icon({gicon: icon('isle-bar'), icon_size: iconSize(14)})});
        // The real island holds the bar's items themselves: a click opens the item's own menu, dropped from it, and
        // the island stays closed. Copies (no `barItems`) keep the one icon.
        this._barItems = barItems;
        // Only the side that owns `tray` in the layout may host the single live row; the other side must not
        // reparent it just by being constructed.
        this._trayRow = barItems ? new St.Bin({y_align: Clutter.ActorAlign.CENTER}) : null;
        this._parts = [this._vitals, this._status, this._clockButton, this._dotsButton, this._quickButton,
            this._trayButton, this._trayRow].filter(Boolean);

        if (this._vitals) {
            this._vitals.clickable = true;
            this._vitals.connect('clicked', () => this.emit('item-clicked', 'vitals'));
            this._vitals.connect('entries-changed', () => this.emit('content-changed'));
        }
        this._status.clickable = true;
        this._status.connect('clicked', () => this.emit('item-clicked', 'quick-launch'));
        this._quickButton.connect('clicked', () => this.emit('item-clicked', 'quick'));
        this._trayButton.connect('clicked', () => this.emit('item-clicked', 'tray'));
        for (const signal of ['profile-changed', 'extras-changed']) {
            this._status.connect(signal, () => {
                this._syncQuick();
                this.emit('content-changed');
            });
        }
        this._clockButton.connect('clicked', () => this.emit('item-clicked', 'clock'));
        this._dotsButton.connect('clicked', () => this.emit('item-clicked', 'privacy'));
        // A click on the pill itself, not on an item.
        this.connect('button-release-event', (_actor, event) => {
            if (event.get_source() !== this)
                return Clutter.EVENT_PROPAGATE;
            this.emit('item-clicked', '');
            return Clutter.EVENT_STOP;
        });

        this._link(daemon, 'changed', (_daemon, key) => {
            if (['system', 'share'].includes(key))
                this._refresh();
        });
        this._link(privacy, 'changed', () => this._refresh());
        if (barItems)
            this._link(barItems, 'items-changed', () => this._refresh());
        this._link(call, 'changed', () => this._refresh());
        for (const key of ['privacy-indicators', 'bar-in-island', 'bar-in-island-keep'])
            this._link(settings, `changed::${key}`, () => this._refresh());
        this._link(settings, 'changed::clock-date', () => this._tickClock());
        this._stopClock = watchClock(() => this._tickClock());
        this._tickClock();
        this.connect('destroy', () => this._onDestroy());
    }

    _link(object, signal, callback) {
        this._links.push([object, object.connect(signal, callback)]);
    }

    /** Shows the items `ids` (a side container's visible items) in this order; an id it has no part for is skipped. */
    setItems(ids) {
        this._items = [...ids];
        if (this._trayRow) {
            const row = this._barItems.row;
            if (ids.includes('tray') && row.get_parent() !== this._trayRow) {
                const parent = row.get_parent();
                if (parent?.set_child)
                    parent.set_child(null);
                else
                    parent?.remove_child(row);
                this._trayRow.set_child(row);
            } else if (!ids.includes('tray') && row.get_parent() === this._trayRow) {
                this._trayRow.set_child(null);
            }
        }
        const part = {vitals: this._vitals, clock: this._clockButton, privacy: this._dotsButton, tray: this._trayRow ?? this._trayButton};
        const wanted = [];
        for (const id of ids) {
            const actor = part[id];
            if (actor && !wanted.includes(actor))
                wanted.push(actor);
        }
        // Quick Settings is the status icons (the sound, the power mode, GNOME's indicators), else its own icon.
        if (this._side === 'right')
            wanted.push(this._status);
        if (ids.includes('quick')) {
            if (!wanted.includes(this._status))
                wanted.push(this._status);
            wanted.push(this._quickButton);
        }
        for (const child of this.get_children()) {
            if (!wanted.includes(child))
                this.remove_child(child);
        }
        wanted.forEach((actor, index) => {
            if (actor.get_parent() !== this) {
                actor.get_parent()?.remove_child(actor);
                this.add_child(actor);
            }
            this.set_child_at_index(actor, index);
        });
        this._refresh();
    }

    /** Whether any item shows something now: an empty pill is not drawn. */
    get hasContent() {
        return this.get_children().some(child => child.visible);
    }

    /** The width the pill needs, in stage pixels. Measured from the children: the island fixes this view's own size
     * (set_size), after which its preferred width only repeats that and would never grow or shrink again. */
    get preferredWidth() {
        const kids = this.get_children().filter(child => child.visible);
        const node = this.get_stage() ? this.get_theme_node() : null;
        const spacing = node?.get_length('spacing') ?? 0;
        // ponytail: a tray item from another app or extension can report NaN; it counts as nothing, not the whole pill.
        const inner = kids.reduce((sum, child) => sum + (Number(child.get_preferred_width(-1)[1]) || 0), 0) +
            spacing * Math.max(0, kids.length - 1);
        return Math.ceil(node ? node.adjust_preferred_width(inner, inner)[1] : inner);
    }

    /** The right island owns the status tray; the center and left keep those icons out of their pills. */
    _refresh() {
        const right = this._side === 'right';
        this._status.shown = right;
        this._status.batteryShown = right;
        this._status.networkShown = right;
        this._status.profileShown = right;
        this._status.soundShown = right;
        this._status.sync();
        this._syncQuick();
        // The same dots as the centre's (compact.js `_refresh`): a muted-by-call microphone and the phone included.
        const privacy = this._settings.get_boolean('privacy-indicators') ? this._privacy : {};
        const onCall = this._call.active;
        this._dots.update({
            camera: privacy.camera,
            microphone: privacy.microphone && (!onCall || this._call.othersRecording),
            screenShare: privacy.screenShare,
            phone: Boolean(this._daemon.state.share?.active),
        });
        this._dotsButton.visible = this._dots.visible;
        this._trayButton.visible = this._items.includes('tray');
        if (this._trayRow)
            this._trayRow.visible = this._items.includes('tray') && this._barItems.shown > 0;
        this.emit('content-changed');
    }

    /** Its own icon shows only where the status icons do not. */
    _syncQuick() {
        this._quickButton.visible = this._items.includes('quick') && !(this._status.visible && this._status.get_parent() === this);
    }

    _tickClock() {
        const before = this._clock.text;
        const {time, meridiem} = Format.clockParts();
        this._clock.text = `${time}${meridiem ? ` ${meridiem}` : ''}`;
        if (this._clock.text.length !== before.length)
            this.emit('content-changed');
    }

    _onDestroy() {
        this._stopClock?.();
        for (const [object, id] of this._links) {
            // A service may be destroyed first, which drops its handlers.
            try {
                object.disconnect(id);
            } catch {
                // Already gone with the service's own.
            }
        }
        this._links = [];
        // The bar's items belong to BarItems, which puts them back in the bar: they never go with the pill.
        if (this._trayRow && !this._barItems.destroyed && this._trayRow.child === this._barItems.row)
            this._trayRow.set_child(null);
        // What is not in the row right now is not destroyed with it.
        for (const part of this._parts) {
            if (!part.get_parent())
                part.destroy();
        }
    }
});

const ITEM_ICONS = {
    vitals: 'power-profile-performance-symbolic',
    clock: 'isle-timer',
    privacy: 'isle-lock-symbolic',
    quick: 'isle-quick',
    tray: 'isle-bar',
};
const ITEM_NAMES = {vitals: 'Vitals', clock: 'Clock', privacy: 'Privacy', quick: 'Quick Settings', tray: 'Tray'};

/** The open island's sizing, in CSS pixels (Requirement 3.8): its width no less than the minimum (wider when Large)
 * and no more than the maximum, whatever its panes need; the content no shorter than a line and no taller than this,
 * a taller list scrolling. The header and the bottom are what stylesheet.css gives the open view. */
export const OPEN_MIN_WIDTH = 300;
export const OPEN_MIN_WIDTH_LARGE = 360;
export const OPEN_MAX_WIDTH = 480;
export const OPEN_MIN_CONTENT = 64;
export const OPEN_HEADER = 32;
export const OPEN_SPACING = 8;
export const OPEN_BOTTOM = 14;
/** The open view's padding to either side (`.isle-side-open` in the stylesheet). */
export const OPEN_SIDE_PADDING = 14;

export const SideOpenView = GObject.registerClass({
    Signals: {
        'active-changed': {param_types: [GObject.TYPE_STRING]},
        'close-requested': {},
        'size-changed': {},
    },
}, class SideOpenView extends St.BoxLayout {
    /** `services` are what the panes read: `{daemon, settings, privacy, call, audio, vitals, barItems}` (as the closed
     * view has, and the bar's items for the tray; see sidePanes.js). */
    _init(services) {
        super._init({style_class: 'isle-side-open', ...VERTICAL});
        this._services = {...services, requestClose: () => this.emit('close-requested')};
        this._items = [];
        this._active = null;
        /** Whether the island is open: only then is the Active_Item's pane on screen (see `setShown`). */
        this._shown = false;
        this._buttons = new Map();
        /** A pane per item, all made at once: the island's size fits the tallest of them (Requirement 3.8). */
        this._panes = new Map();
        /** Whether the Large size applies (the controller's shape says), widening the least it sizes to. */
        this._large = false;
        this._row = new St.BoxLayout({style_class: 'isle-side-open-header', x_expand: true});
        this._tabs = new St.BoxLayout({style_class: 'isle-side-open-tabs', x_expand: true});
        this._row.add_child(this._tabs);
        // The pane scrolls here when taller than the open island's maximum (Requirement 3.8).
        this._scroll = new St.ScrollView({style_class: 'isle-side-open-scroll', hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.EXTERNAL, x_expand: true, y_expand: true});
        this._bin = new St.Bin({style_class: 'isle-side-open-content', x_expand: true, y_expand: true,
            child: this._scroll});
        this.add_child(this._row);
        this.add_child(this._bin);
        // Its panes watch services (Vitals, the clock) that outlive it: they go with it, while their actors are still
        // its children, so the tray's row is handed back to BarItems rather than destroyed with it.
        this.connect('destroy', () => {
            for (const pane of this._panes.values())
                pane.destroy();
            this._panes.clear();
        });
    }

    /** Whether the header row of item icons shows: only with more than one item. */
    get headerShown() {
        return this._row.visible;
    }

    /** The Active_Item's id, or null with no items. */
    get active() {
        return this._active;
    }

    /** The Large size, as the controller's shape says it: the panes' type grows with it (see scripts/large-type.py). */
    set large(large) {
        if (large === this._large)
            return;
        this._large = large;
        if (large)
            this.add_style_class_name('isle-large');
        else
            this.remove_style_class_name('isle-large');
        for (const pane of this._panes.values())
            pane.setLarge?.(large);
        this.emit('size-changed');
    }

    /** Shows the header icons for `ids`, a pane for each; the Active_Item stays if still there, else the first
     * (see `resolveActive`). With none left, the island closes (Requirement 3.4). */
    setItems(ids) {
        this._items = [...ids];
        // One item has nothing to switch to: no header row, its pane alone (Quick Settings shows its own header).
        this._row.visible = ids.length > 1;
        for (const [id, button] of this._buttons) {
            if (!ids.includes(id)) {
                button.destroy();
                this._buttons.delete(id);
            }
        }
        for (const [id, pane] of this._panes) {
            if (!ids.includes(id)) {
                pane.destroy();
                this._panes.delete(id);
            }
        }
        ids.forEach((id, index) => {
            if (!this._buttons.has(id)) {
                const button = new St.Button({style_class: 'isle-side-open-tab', can_focus: true,
                    accessible_name: ITEM_NAMES[id] ?? id, y_align: Clutter.ActorAlign.CENTER,
                    child: new St.Icon({gicon: icon(ITEM_ICONS[id] ?? 'isle-info-symbolic'), icon_size: iconSize(16)})});
                button.connect('clicked', () => this.setActive(id));
                this._buttons.set(id, button);
                this._tabs.add_child(button);
            }
            this._tabs.set_child_at_index(this._buttons.get(id), index);
            if (!this._panes.has(id)) {
                const pane = paneFor(id, this._services, () => this.emit('size-changed'));
                if (pane) {
                    this._panes.set(id, pane);
                    pane.setLarge?.(this._large);
                }
            }
        });
        if (!ids.length) {
            this._active = null;
            this._scroll.set_child(null);
            this.emit('close-requested');
            return;
        }
        this.setActive(this._active, {quiet: true});
    }

    /** Makes `id` (or the first item, if it is not one) the Active_Item and shows its pane. */
    setActive(id, {quiet = false} = {}) {
        const active = resolveActive(this._items, id);
        const changed = active !== this._active;
        this._active = active;
        for (const [name, button] of this._buttons) {
            if (name === active)
                button.add_style_pseudo_class('checked');
            else
                button.remove_style_pseudo_class('checked');
        }
        const pane = active === null ? null : this._panes.get(active);
        if (pane && this._scroll.child !== pane.actor)
            this._scroll.set_child(pane.actor);
        this._syncShown();
        if (changed || pane)
            this.emit('size-changed');
        if (changed && !quiet)
            this.emit('active-changed', active ?? '');
    }

    /** Tells the panes whether the island is open, so one that holds something of GNOME's (Quick Settings) is on
     * screen only then, and only while it is the Active_Item. */
    setShown(shown) {
        this._shown = shown;
        this._syncShown();
    }

    _syncShown() {
        for (const [id, pane] of this._panes)
            pane.setShown?.(this._shown && id === this._active);
    }

    /** The Quick Settings page this view holds while Quick Settings is one of its items, else null. */
    get quickPage() {
        return this._panes.get('quick')?.page ?? null;
    }

    /** The size the open island takes for what it shows (stage pixels), or null before it can be measured: the
     * width the widest of its panes needs between a minimum and a maximum, the content height the tallest needs,
     * clamped to scroll (Requirement 3.8). */
    naturalSize() {
        if (!this.get_stage() || !this._panes.size)
            return null;
        const scale = uiScale();
        let width = 0, content = 0;
        for (const pane of this._panes.values()) {
            // A pane of a fixed width (Quick Settings) is that wide between the island's padding.
            const [, natural] = pane.actor.get_preferred_width(-1);
            width = Math.max(width, natural + (pane.fixedWidth ? 2 * OPEN_SIDE_PADDING * scale : 0));
            const [, preferred] = pane.actor.get_preferred_height(natural);
            content = Math.max(content, pane.contentHeight?.(preferred) ?? preferred);
        }
        const least = (this._large ? OPEN_MIN_WIDTH_LARGE : OPEN_MIN_WIDTH) * scale;
        width = Math.min(Math.max(width, least), OPEN_MAX_WIDTH * scale);
        content = Math.min(Math.max(content, OPEN_MIN_CONTENT * scale), openContentCap() * scale);
        return {width: 2 * Math.round(width / 2), contentHeight: Math.ceil(content)};
    }
});

