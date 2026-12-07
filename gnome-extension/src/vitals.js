// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The values the Vitals extension shows in the bar (processor, memory, temperature and the rest of the sensors the user
// pinned there), mirrored from its own labels: Isle reads no sensor itself, so Vitals' choice of sensors, units and
// update time is what the island shows too, and nothing is polled beyond Vitals' own updates. Which are over a limit
// and which the closed pill shows is decided in vitalsRules.js.
// Signals: `changed` (what the pill should show changed).

import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';

import {HOLD_MS, compactReading, evaluateLimits, isVitals, parseReading, pillReadings, readingLabel} from './vitalsRules.js';

/** How many values the pill shows at most: all the ones Vitals shows. */
const PILL_COUNT = Infinity;

/** The name Vitals' own menu gives the item, when it set one: read defensively, as a Vitals update may move it. */
function accessibleName(item) {
    try {
        return item.get_accessible?.()?.get_name?.() ?? item.accessible_name ?? '';
    } catch {
        return '';
    }
}

/** St.Label exposes get_text() consistently across GNOME Shell versions; keep the property as a fallback. */
function labelText(label) {
    try {
        return label.get_text?.() ?? label.text ?? '';
    } catch {
        return label.text ?? '';
    }
}

/** Waits this long (ms) for Vitals to finish updating its labels before reading them: it sets each in turn. */
const SETTLE_MS = 80;

/** Opens Vitals' own menu, where its sensors are chosen. With its button gone from the bar, or hidden, opens its
 * settings instead. */
export function openVitalsMenu() {
    try {
        const indicator = Object.entries(Main.panel.statusArea).find(([id, item]) =>
            item && isVitals(id, item.uuid ?? item._extensionObject?.uuid))?.[1];
        if (indicator?.menu && indicator.get_stage() && indicator.visible) {
            indicator.menu.open();
            return;
        }
        const uuid = Main.extensionManager.getUuids().find(id => isVitals('', id)) ?? 'Vitals@CoreCoding.com';
        Main.extensionManager.openExtensionPrefs(uuid, '', {});
    } catch (e) {
        console.warn(`Isle: could not open Vitals' settings: ${e.message}`);
    }
}

export class Vitals extends Signals.EventEmitter {
    /** `barItems` tells when an item joined the bar (Vitals turned on after Isle). */
    constructor(settings, barItems) {
        super();
        this._settings = settings;
        this._barItems = barItems;
        this._source = null;
        /** What is watched on Vitals' actors: [object, handler id]. */
        this._links = [];
        /** What is watched on its labels, apart: they are made again as Vitals redraws. */
        this._labelLinks = [];
        this._memory = {};
        this._timer = 0;
        this._hold = 0;
        this._destroyed = false;
        /** The values the pill shows now: [{key, text, over, iconName, gicon, label}]. */
        this.entries = [];
        /** Every reading Vitals shows, the pill's two apart: [{key, text, over, iconName, gicon, label}], what the
         * open side island's list draws (see VitalsPane). */
        this.allEntries = [];
        this._itemsId = barItems.connect('items-changed', () => this._attach());
        this._settingsIds = ['vitals-in-pill', 'vitals-limit-percent', 'vitals-limit-temp'].map(key =>
            settings.connect(`changed::${key}`, () => this._evaluate()));
        this._attach();
    }

    /** Whether Vitals is in the bar (or the island's Bar tab) now. */
    get present() {
        return this._source !== null;
    }

    /** Finds Vitals' button, and watches its labels afresh: they are made again whenever Vitals redraws its menu. */
    _attach() {
        if (this._destroyed)
            return;
        const found = Object.entries(Main.panel.statusArea).find(([id, indicator]) =>
            indicator && isVitals(id, indicator.uuid ?? indicator._extensionObject?.uuid));
        const source = found?.[1]?._hotLabels && found[1]._menuLayout ? found[1] : null;
        if (source !== this._source) {
            this._unlink();
            this._source = source;
            this._memory = {};
            if (source) {
                const layout = source._menuLayout;
                this._link(source, 'destroy', () => this._attach());
                this._link(layout, 'child-added', () => this._relabel());
                this._link(layout, 'child-removed', () => this._relabel());
            }
        }
        this._relabel();
    }

    _link(object, signal, callback) {
        this._links.push([object, object.connect(signal, callback)]);
    }

    _unlink() {
        this._unlinkLabels();
        for (const [object, id] of this._links)
            this._release(object, id);
        this._links = [];
    }

    _unlinkLabels() {
        for (const [object, id] of this._labelLinks)
            this._release(object, id);
        this._labelLinks = [];
    }

    _release(object, id) {
        try {
            object.disconnect(id);
        } catch (_e) {
            // Its owner destroyed it already: nothing is left to let go.
        }
    }

    /** Watches each of Vitals' labels, once its items are rebuilt. */
    _relabel() {
        this._unlinkLabels();
        for (const {label} of this._items())
            this._labelLinks.push([label, label.connect('notify::text', () => this._queue())]);
        this._queue();
    }

    /** Vitals' labels, in the order of its bar items, each with its key: [{key, label, icon}]. */
    _items() {
        const source = this._source;
        if (!source)
            return [];
        const found = [];
        for (const [key, item] of Object.entries(source._hotItems ?? {})) {
            const label = source._hotLabels[key];
            if (!label)
                continue;
            const icon = item.get_children().find(child => child instanceof St.Icon) ?? null;
            found.push({key, label, icon, at: source._menuLayout.get_children().indexOf(item)});
        }
        return found.sort((a, b) => a.at - b.at);
    }

    /** Reads once Vitals has set its labels, not after each. */
    _queue() {
        if (this._timer || this._destroyed)
            return;
        this._timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, SETTLE_MS, () => {
            this._timer = 0;
            this._evaluate();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Works out which values are over their limits and which show on the pill, and says so if that changed. */
    _evaluate() {
        if (this._destroyed)
            return;
        const items = this._items();
        const readings = items.map(({key, label}) => ({key, text: labelText(label)}));
        const mode = this._settings.get_string('vitals-in-pill');
        const limits = {percent: this._settings.get_int('vitals-limit-percent'), temp: this._settings.get_int('vitals-limit-temp')};
        const {over, memory, next} = evaluateLimits(readings, this._memory, limits, GLib.get_monotonic_time() / 1000);
        this._memory = memory;
        // Looked at again when the hold of a value that has fallen back runs out, as Vitals may not update by then.
        if (this._hold)
            GLib.source_remove(this._hold);
        this._hold = 0;
        if (next !== null) {
            const wait = Math.max(SETTLE_MS, Math.min(HOLD_MS, next - GLib.get_monotonic_time() / 1000)) + SETTLE_MS;
            this._hold = GLib.timeout_add(GLib.PRIORITY_DEFAULT, wait, () => {
                this._hold = 0;
                this._evaluate();
                return GLib.SOURCE_REMOVE;
            });
        }
        const shown = pillReadings(mode, readings, over, PILL_COUNT);
        const was = this.entries;
        const wasAll = this.allEntries;
        // Every reading, its name from the item's own accessible name where Vitals gave it one (the pill's two
        // are picked from these below, so both carry the same shape).
        const allEntries = readings.map(({key, text}) => {
            const item = items.find(other => other.key === key);
            return {
                key, over: over.includes(key), text,
                iconName: item.icon?.icon_name ?? null, gicon: item.icon?.gicon ?? null,
                label: readingLabel(key, accessibleName(item)),
            };
        });
        const entries = shown.map(({key}) => {
            const entry = allEntries.find(item => item.key === key);
            return {...entry, text: compactReading(parseReading(entry.text)) ?? entry.text};
        });
        const sameList = (list, other) => list.length === other.length &&
            list.every((entry, at) => entry.key === other[at].key && entry.text === other[at].text &&
                entry.over === other[at].over && entry.label === other[at].label);
        this.entries = entries;
        this.allEntries = allEntries;
        if (!sameList(entries, was) || !sameList(allEntries, wasAll))
            this.emit('changed');
    }

    destroy() {
        if (this._destroyed)
            return;
        this._destroyed = true;
        this.disconnectAll();
        this._barItems.disconnect(this._itemsId);
        this._settingsIds.forEach(id => this._settings.disconnect(id));
        if (this._timer)
            GLib.source_remove(this._timer);
        if (this._hold)
            GLib.source_remove(this._hold);
        this._timer = this._hold = 0;
        this._unlink();
        this._source = null;
        this.entries = [];
        this.allEntries = [];
    }
}
