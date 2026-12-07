// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The top bar's right and centre items, held by the island while Settings say so (bar-in-island): each item's actor is
// reparented into the tray's row, nothing of it rebuilt, so its menu and its live text go on as the owner makes
// them. Every one is put back at its place in its box when it is let go, and when Isle is turned off. Which items
// move, and where each goes back to, is in barItemRules.js.
// Signals: `items-changed` (an item came, went or changed whether it shows), `menu-changed` (a moved item's menu
// opened or closed).

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';

import {
    QUICK_SETTINGS, barItemClasses, encodeItem, inRow, movesToIsland, orderBarItems, originalIndex, restoreIndex, restoreOrder,
} from './barItemRules.js';
import {BAR_CLOCK_ROLE} from './shell.js';

/** Roles of the bar's items that are Isle's own, never moved. */
const OWN_ROLES = [BAR_CLOCK_ROLE];

export class BarItems extends Signals.EventEmitter {
    constructor(settings) {
        super();
        this._settings = settings;
        /** What is moved: {id, indicator, container, box, index, handlers}, `index` the item's own place in `box`. */
        this._moved = [];
        /** Where the items shown go; the tray pane puts it on show. */
        this.row = new St.BoxLayout({style_class: 'isle-bar-row'});
        /** Where Quick Settings (and Vitals) waits, out of sight: moved too, but has no place in the row. It stays on the
         * stage, shown but with no size and no opacity, not hidden: GNOME's Super+S only opens an indicator that is
         * mapped, and with it hidden the shortcut would do nothing. */
        this._stash = new St.Widget({width: 0, height: 0, opacity: 0, reactive: false, clip_to_allocation: true});
        Main.layoutManager.uiGroup.add_child(this._stash);
        /** What Quick Settings' menu drops from while its item is away: the island's pill (see `anchor`). */
        this._anchor = null;
        this._syncLater = 0;
        this._destroyed = false;

        // Items that join a box later (an app's tray icon, an extension turned on) are taken before the next frame,
        // not inside the signal: the box is still being changed then.
        this._boxes = [Main.panel._rightBox, Main.panel._centerBox];
        this._boxWatch = this._boxes.map(box => [box, box.connect('child-added', () => this._queueSync())]);
        this._settingsChanged = ['bar-in-island', 'bar-in-island-keep', 'bar-item-order'].map(key =>
            this._settings.connect(`changed::${key}`, () => this._sync()));
        this._sync();
    }

    /** How many items the row shows now: moved, in the row, and not hiding themselves. */
    get shown() {
        return this._moved.filter(record => inRow(record.id) && record.container.visible &&
            record.indicator.visible).length;
    }

    /** Whether the items were given back and the row taken down. */
    get destroyed() {
        return this._destroyed;
    }

    /** Whether the menu of a moved item is open. */
    get menuOpen() {
        // Quick Settings is no item of the row: it closes the island instead of holding it open (see `_onBarMenu`).
        return this._moved.some(record => inRow(record.id) && record.menu?.isOpen);
    }

    /** Whether the menu of any moved item is open, Quick Settings' too: auto-hide waits for it. */
    get anyMenuOpen() {
        return this._moved.some(record => record.menu?.isOpen);
    }

    /** The actor Quick Settings' menu drops from while its item is away from the bar (a stashed one has no place on
     * screen to drop from). Given back to the item's own as it returns. */
    set anchor(actor) {
        this._anchor = actor;
        for (const record of this._moved)
            this._anchorMenu(record);
    }

    /** Points Quick Settings' menu at the anchor, remembering the actor it dropped from in the bar. */
    _anchorMenu(record) {
        if (record.id !== QUICK_SETTINGS || !record.menu || !this._anchor)
            return;
        record.source ??= record.menu.sourceActor;
        record.menu.sourceActor = this._anchor;
    }

    /** The items taken up again before the next frame, once, whatever came in. */
    _queueSync() {
        if (this._syncLater || this._destroyed)
            return;
        this._syncLater = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._syncLater = 0;
            this._sync();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Moves what Settings say should move and gives back what should not: both keys act at once. */
    _sync() {
        if (this._destroyed)
            return;
        const on = this._settings.get_boolean('bar-in-island');
        const keep = this._settings.get_strv('bar-in-island-keep');
        this._putBack(this._moved.filter(record => !on || !movesToIsland(record.id, {own: OWN_ROLES, keep})));
        if (on) {
            for (const [id, indicator] of Object.entries(Main.panel.statusArea)) {
                const container = indicator?.container;
                if (!container || this._moved.some(record => record.container === container))
                    continue;
                const box = container.get_parent();
                if (this._boxes.includes(box) && movesToIsland(id, {own: OWN_ROLES, keep}))
                    this._take(id, indicator, container, box);
            }
        }
        this._arrange();
        this._publish();
        this.emit('items-changed');
    }

    /** Puts the row's items in the order of `bar-item-order`: the ones it names first, the rest after as they came. */
    _arrange() {
        const inside = this._moved.filter(record => inRow(record.id));
        const order = orderBarItems(inside.map(record => record.id), this._settings.get_strv('bar-item-order'));
        order.forEach((id, at) => this.row.set_child_at_index(inside.find(record => record.id === id).container, at));
    }

    /** Moves the item into the island, remembering its place in its box. */
    _take(id, indicator, container, box) {
        const index = originalIndex(box.get_children().indexOf(container),
            this._moved.filter(record => record.box === box).map(record => record.index));
        box.remove_child(container);
        const classes = barItemClasses(id);
        classes.forEach(name => container.add_style_class_name(name));
        (inRow(id) ? this.row : this._stash).add_child(container);
        const record = {id, indicator, container, box, index, menu: indicator.menu ?? null, classes, handlers: []};
        // Dropped with the owner's actor: nothing of it is held after it is gone.
        record.handlers.push([container, container.connect('destroy', () => this._onGone(record))]);
        for (const actor of [container, indicator])
            record.handlers.push([actor, actor.connect('notify::visible', () => this.emit('items-changed'))]);
        if (record.menu)
            record.handlers.push([record.menu, record.menu.connect('open-state-changed', (_menu, open) => {
                this._watchOutside(record, open);
                if (open)
                    this._closeOtherMenus(record.menu);
                this.emit('menu-changed');
            })]);
        this._moved.push(record);
        this._anchorMenu(record);
    }

    /** A tray popup owns the panel while it is open. Keep its submenu chain, and dismiss unrelated menus. */
    _closeOtherMenus(openMenu) {
        const root = menu => menu?._getTopMenu?.() ?? menu?._parentMenu?._getTopMenu?.() ?? menu?._parentMenu ?? menu;
        const owner = root(openMenu);
        for (const record of this._moved) {
            const menu = record.menu;
            if (menu?.isOpen && root(menu) !== owner)
                menu.close();
        }
        const active = Main.panel.menuManager.activeMenu;
        if (active?.isOpen && root(active) !== owner)
            active.close();
    }

    /** While the item's menu is open, a press outside it and its button closes it. GNOME's menu manager does this
     * under its grab, but that grab can be lost (another grab over it, the manager upset by menus moved in and out of
     * the bar), and the menu then stayed open. ponytail: a backstop beside GNOME's own, not a fix of its manager. */
    _watchOutside(record, open) {
        global.stage.disconnectObject(record);
        record.menu?.actor.disconnectObject(record);
        if (!open || !record.menu)
            return;
        const onPress = (_actor, event) => {
            const type = event.type();
            if (type !== Clutter.EventType.BUTTON_PRESS && type !== Clutter.EventType.TOUCH_BEGIN)
                return Clutter.EVENT_PROPAGATE;
            const target = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, ...event.get_coords());
            const {menu} = record;
            if (menu.isOpen && !(target && (menu.actor.contains(target) || menu.sourceActor?.contains(target))))
                menu.close();
            return Clutter.EVENT_PROPAGATE;
        };
        // The stage sees the press with no grab held; under the menu's own grab only its actor does.
        global.stage.connectObject('captured-event', onPress, record);
        record.menu.actor.connectObject('captured-event', onPress, record);
    }

    /** The owner took its item away (turned off, an app's tray icon closing). */
    _onGone(record) {
        const had = this._moved.length;
        this._moved = this._moved.filter(other => other !== record);
        // The actor is going: its handlers go with it, and the menu it opened is closed by its owner.
        record.handlers = [];
        this._watchOutside(record, false);
        if (this._moved.length !== had && !this._destroyed) {
            this._publish();
            this.emit('items-changed');
            this.emit('menu-changed');
        }
    }

    /** Puts `records` back in their boxes, each at its own place: by original index, so the ones before it have made
     * room. One that can't go back (its box or its actor already gone) is let go, never leaving the rest stranded. */
    _putBack(records) {
        for (const record of restoreOrder(records)) {
            this._moved = this._moved.filter(other => other !== record);
            try {
                for (const [actor, id] of record.handlers)
                    actor.disconnect(id);
                record.handlers = [];
                this._watchOutside(record, false);
                // Closed before it moves: an open menu follows its item, and would hang in the island's place.
                record.menu?.close(false);
                if (record.source)
                    record.menu.sourceActor = record.source;
                record.classes.forEach(name => record.container.remove_style_class_name(name));
                record.container.get_parent()?.remove_child(record.container);
                const others = this._moved.filter(other => other.box === record.box).map(other => other.index);
                record.box.insert_child_at_index(record.container,
                    restoreIndex(record.index, others, record.box.get_n_children()));
            } catch (e) {
                console.warn(`Isle: could not put ${record.id} back in the top bar: ${e.message}`);
            }
        }
        if (records.length)
            this.emit('menu-changed');
    }

    /** Tells Settings (a separate process) which items the bar has, to list them with a switch each. */
    _publish() {
        const items = [];
        for (const [id, indicator] of Object.entries(Main.panel.statusArea)) {
            const container = indicator?.container;
            const held = this._moved.some(record => record.container === container);
            if (!container || !movesToIsland(id, {own: OWN_ROLES}) || !(held || this._boxes.includes(container.get_parent())))
                continue;
            items.push(encodeItem(id, indicator.accessible_name));
        }
        if (items.join('\n') !== this._settings.get_strv('bar-in-island-items').join('\n'))
            this._settings.set_strv('bar-in-island-items', items);
    }

    /** Gives every item back to the bar, whatever the island is doing: nothing here waits for its animations. */
    destroy() {
        this._destroyed = true;
        this.disconnectAll();
        this._settingsChanged.forEach(id => this._settings.disconnect(id));
        this._boxWatch.forEach(([box, id]) => box.disconnect(id));
        if (this._syncLater)
            global.compositor.get_laters().remove(this._syncLater);
        this._syncLater = 0;
        this._putBack([...this._moved]);
        // No list for Settings once the items are the bar's again.
        this._settings.set_strv('bar-in-island-items', []);
        this.row.destroy();
        this._stash.destroy();
    }
}
