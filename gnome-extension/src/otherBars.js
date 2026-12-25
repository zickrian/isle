// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import GLib from 'gi://GLib';
import Meta from 'gi://Meta';

import {DateMenuButton} from 'resource:///org/gnome/shell/ui/dateMenu.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {centreRoom, clockUnderIsland, isTopBar} from './barRules.js';

/** The top bars other extensions put on the displays without GNOME's: their clock, GNOME's own class, sits where the
 * island hangs, and showed through it (#168). It is away while an island is there, as GNOME's clock is in its bar. */
export class OtherBars {
    constructor() {
        /** The displays an island is on, each with the width it takes there: {monitor, width}. */
        this._places = [];
        /** Each clock away, with how its extension had it. */
        this._away = new Map();
        this._watched = new Map();
        this._later = 0;
        Main.layoutManager.uiGroup.connectObject('child-added', () => this._syncLater(), this);
    }

    set places(places) {
        const same = places.length === this._places.length &&
            places.every(({monitor, width}, i) => monitor === this._places[i].monitor && width === this._places[i].width);
        if (same)
            return;
        this._places = places;
        this._sync();
    }

    /** Before the next frame: a bar is told apart by its place, and has none yet as it is added. */
    _syncLater() {
        if (this._later || !this._places.length)
            return;
        this._later = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._later = 0;
            this._sync();
            return GLib.SOURCE_REMOVE;
        });
    }

    _sync() {
        const found = new Map();
        for (const {monitor, width} of this._places) {
            for (const bar of Main.layoutManager.uiGroup.get_children()) {
                if (bar === Main.layoutManager.panelBox || !isTopBar(bar, monitor))
                    continue;
                this._watch(bar, 'notify::allocation');
                for (const clock of clocksIn(bar)) {
                    this._watch(clock.container, 'parent-set');
                    this._watch(clock.container.get_parent(), 'child-added');
                    // Lays out what waits for it: a clock just moved to the bar's side still has its old place.
                    clock.get_allocation_box();
                    const [x] = clock.get_transformed_position();
                    if (clockUnderIsland({centre: x + clock.width / 2, monitor, island: width}))
                        found.set(clock, width);
                }
            }
        }
        for (const clock of [...this._away.keys()].filter(clock => !found.has(clock)))
            this._bringBack(clock);
        found.forEach((width, clock) => this._takeAway(clock, width));
    }

    _watch(actor, signal) {
        if (this._watched.has(actor))
            return;
        this._watched.set(actor, signal);
        actor.connectObject(signal, () => this._syncLater(), 'destroy', () => {
            this._watched.delete(actor);
            this._syncLater();
        }, this);
    }

    _takeAway(clock, island) {
        if (!this._away.has(clock)) {
            this._away.set(clock, {opacity: clock.opacity, reactive: clock.reactive, can_focus: clock.can_focus});
            clock.connectObject('destroy', () => this._away.delete(clock), this._away);
            clock.menu?.close();
        }
        clock.set({opacity: 0, reactive: false, can_focus: false});
        // Its place is the island's: what else its extension has in the centre keeps clear of it.
        const box = clock.container.get_parent(), items = box.get_children(), at = items.indexOf(clock.container);
        const side = list => list.filter(item => item.visible)
            .reduce((sum, item) => sum + item.get_preferred_width(-1)[1] + (box.layout_manager?.spacing ?? 0), 0);
        const width = centreRoom(island, side(items.slice(0, at)), side(items.slice(at + 1)));
        if (!clock.natural_width_set || clock.natural_width !== width)
            clock.set_width(width);
    }

    _bringBack(clock) {
        clock.disconnectObject(this._away);
        clock.set(this._away.get(clock));
        clock.set_width(-1);
        this._away.delete(clock);
    }

    destroy() {
        if (this._later)
            global.compositor.get_laters().remove(this._later);
        this._later = 0;
        Main.layoutManager.uiGroup.disconnectObject(this);
        this._watched.forEach((_signal, actor) => actor.disconnectObject(this));
        this._watched.clear();
        [...this._away.keys()].forEach(clock => this._bringBack(clock));
    }
}

/** The clocks in `actor`, but GNOME's own: that is the TopBar's to show. */
function clocksIn(actor) {
    if (actor instanceof DateMenuButton)
        return actor === Main.panel.statusArea.dateMenu ? [] : [actor];
    return actor.get_children().flatMap(clocksIn);
}
