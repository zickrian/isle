// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import GLib from 'gi://GLib';
import GnomeDesktop from 'gi://GnomeDesktop';

import {gnomeShowsSeconds, showsSeconds} from './format.js';

let clock = null;
let clockChanged = 0;
let ticker = 0;
const callbacks = new Set();

/** Calls `callback` whenever the time shown should change; returns how to stop. */
export function watchClock(callback) {
    if (!clock) {
        clock = new GnomeDesktop.WallClock({time_only: true});
        // GNOME's seconds turned on or off: its clock tells, and Isle's timer follows.
        clockChanged = clock.connect('notify::clock', () => syncTicker());
    }
    callbacks.add(callback);
    const id = clock.connect('notify::clock', () => callback());
    syncTicker();
    let stopped = false;
    return () => {
        if (stopped)
            return;
        stopped = true;
        callbacks.delete(callback);
        clock.disconnect(id);
        if (callbacks.size === 0) {
            clock.disconnect(clockChanged);
            clock.run_dispose();
            clock = null;
        }
        syncTicker();
    };
}

/** Shows every clock again now: Isle's own clock settings changed. */
export function refreshClocks() {
    syncTicker();
    [...callbacks].forEach(callback => callback());
}

/** Isle's own each-second timer, only while seconds show and GNOME's clock calls each minute alone. */
function syncTicker() {
    const wanted = callbacks.size > 0 && showsSeconds() && !gnomeShowsSeconds();
    if (wanted === Boolean(ticker))
        return;
    if (wanted) {
        tickAtNextSecond();
    } else {
        GLib.source_remove(ticker);
        ticker = 0;
    }
}

/** At the next whole second, as GNOME's clock ticks: every clock called, then the second after. */
function tickAtNextSecond() {
    const ms = 1000 - Math.floor(GLib.get_real_time() / 1000) % 1000;
    ticker = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
        ticker = 0;
        [...callbacks].forEach(callback => callback());
        syncTicker();
        return GLib.SOURCE_REMOVE;
    });
}
