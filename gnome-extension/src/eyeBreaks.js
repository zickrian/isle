// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {awayMs, holdReason} from './eyeRules.js';
import {focusSession} from './focusRules.js';
import {IdleWatch} from './idleWatch.js';

/** Hands off the keyboard and pointer for this long start a break that is due. */
const PAUSE_MS = 3000;
const VEIL_OPACITY = 150;
const VEIL_IN_MS = 900;
const VEIL_OUT_MS = 350;
/** What isled needs of the settings. */
const CONFIG_KEYS = ['eye-breaks', 'eye-break-minutes', 'eye-break-seconds', 'eye-break-wait', 'eye-break-long',
    'eye-break-long-every', 'eye-break-long-minutes', 'eye-break-quiet', 'eye-break-quiet-from', 'eye-break-quiet-to'];

/** Tells isled what only the shell knows (the settings, whether someone is there, what holds a break back) and dims
 * the displays during one. Emits `changed` as `reason` does. */
export class EyeBreaks extends Signals.EventEmitter {
    /** `placeVeil(veil)` puts a display's veil under the island. */
    constructor(daemon, settings, {privacy, call, notifications, placeVeil}) {
        super();
        this._daemon = daemon;
        this._settings = settings;
        this._privacy = privacy;
        this._call = call;
        this._notifications = notifications;
        this._placeVeil = placeVeil;
        this._monitor = global.backend.get_core_idle_monitor();
        const idle = {
            idleTime: () => this._monitor.get_idletime(),
            after: (ms, then) => GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
                then();
                return GLib.SOURCE_REMOVE;
            }),
            cancel: timer => GLib.source_remove(timer),
        };
        this._awayWatch = new IdleWatch(idle, this._awayMs, () => this._onAway());
        this._pauseWatch = new IdleWatch(idle, PAUSE_MS, () => this._daemon.call('eyeBreak', 'InputPaused'));
        /** Mutter's watch for the user's return, while away. */
        this._activeWatch = 0;
        this._watching = this._pauseWanted = false;
        this._open = this._hidden = this._alert = false;
        this._held = false;
        this._veils = [];
        /** Why no break may come up now (see `holdReason`), or null. */
        this.reason = null;

        this._ids = [
            [daemon, daemon.connect('changed', (_daemon, key) => (key === 'eyeBreak' || key === 'pomodoro') && this._sync())],
            // Not as isled runs: a call before its proxy is there goes nowhere.
            [daemon, daemon.connect('appeared', (_daemon, name) => name === 'eyeBreak' && this._sendAll())],
            [privacy, privacy.connect('changed', () => this._sync())],
            [call, call.connect('changed', () => this._sync())],
            [notifications, notifications.connect('dnd-changed', () => this._sync())],
            ...CONFIG_KEYS.map(key => [settings, settings.connect(`changed::${key}`, () => this._sendConfig())]),
            [settings, settings.connect('changed::eye-break-away', () => this._sendAway())],
            ...['eye-break-in-focus', 'focus-dnd-owned', 'eye-break-dim'].map(key =>
                [settings, settings.connect(`changed::${key}`, () => this._sync())]),
            [Main.layoutManager, Main.layoutManager.connect('monitors-changed', () => this._dropVeils())],
        ];
        this._sendAll();
    }

    /** Whether the island is open, out of sight under a full-screen window, or shows another alert: a break would not
     * show. */
    setIsland({open, hidden, alert}) {
        if (open === this._open && hidden === this._hidden && alert === this._alert)
            return;
        this._open = open;
        this._hidden = hidden;
        this._alert = alert;
        this._sync();
    }

    /** Everything isled needs, as it starts or the island is built: isled keeps none of it. */
    _sendAll() {
        this._sendConfig();
        this._sendAway();
        this._held = null;
        this._sync();
    }

    /** No key or pointer for this long: nobody is there, and the time to the next break starts over. */
    get _awayMs() {
        return awayMs(this._settings.get_int('eye-break-away'));
    }

    /** Whether somebody is there now; off, nothing tells of a return. */
    _sendAway() {
        this._awayWatch.stop();
        this._awayWatch.ms = this._awayMs;
        if (!this._watching || this._monitor.get_idletime() < this._awayWatch.ms)
            this._daemon.call('eyeBreak', 'SetAway', -1);
        if (this._watching)
            this._awayWatch.start();
    }

    _sendConfig() {
        const on = this._settings.get_boolean('eye-breaks');
        this._daemon.call('eyeBreak', 'SetConfig', JSON.stringify({
            enabled: on,
            every_minutes: this._settings.get_int('eye-break-minutes'),
            rest_seconds: this._settings.get_int('eye-break-seconds'),
            wait_for_pause: this._settings.get_boolean('eye-break-wait'),
            long_breaks: this._settings.get_boolean('eye-break-long'),
            long_every_minutes: this._settings.get_int('eye-break-long-every'),
            long_rest_minutes: this._settings.get_int('eye-break-long-minutes'),
            quiet: this._settings.get_boolean('eye-break-quiet') ? {
                from: this._settings.get_int('eye-break-quiet-from'),
                to: this._settings.get_int('eye-break-quiet-to'),
            } : null,
        }));
        // Off, nothing is watched.
        if (on && !this._watching) {
            this._watching = true;
            this._sendAway();
        } else if (!on) {
            this._dropWatches();
        }
    }

    _onAway() {
        this._daemon.call('eyeBreak', 'SetAway', this._monitor.get_idletime());
        this._activeWatch ||= this._monitor.add_user_active_watch(() => {
            this._activeWatch = 0;
            this._sendAway();
        });
    }

    _sync() {
        const state = this._daemon.state.eyeBreak;
        // isled gone, perhaps in the middle of a break: nothing is left dark.
        if (!state) {
            this._watchPause(false);
            this._syncVeils(false);
            return;
        }
        const phase = state.phase;
        const reason = holdReason({
            call: this._call.active,
            sharing: this._privacy.screenShare || this._privacy.recording,
            hidden: this._hidden,
            dnd: this._notifications.dnd,
            focusDnd: this._settings.get_boolean('focus-dnd-owned'),
            focusing: focusSession(this._daemon.state.pomodoro) !== null,
            inFocus: this._settings.get_boolean('eye-break-in-focus'),
            open: this._open,
            alert: this._alert,
            phase,
        });
        const held = reason !== null;
        if (held !== this._held) {
            this._held = held;
            this._daemon.call('eyeBreak', 'SetHeld', held);
        }
        if (reason !== this.reason) {
            this.reason = reason;
            this.emit('changed');
        }
        this._watchPause(phase === 'due' && !held);
        this._syncVeils(phase === 'resting' && this._settings.get_boolean('eye-break-dim'));
    }

    /** While a break is due, letting go of the keyboard and pointer starts it. */
    _watchPause(wanted) {
        if (wanted === this._pauseWanted)
            return;
        this._pauseWanted = wanted;
        if (wanted)
            this._pauseWatch.start();
        else
            this._pauseWatch.stop();
    }

    /** A dark veil over each display, under the island. It takes no clicks: work goes on through it if it must. */
    _syncVeils(shown) {
        if (shown === this._veils.length > 0)
            return;
        if (!shown) {
            for (const veil of this._veils) {
                veil.ease({opacity: 0, duration: VEIL_OUT_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD,
                    onStopped: () => veil.destroy()});
            }
            this._veils = [];
            return;
        }
        this._veils = Main.layoutManager.monitors.map(({x, y, width, height}) => {
            const veil = new St.Widget({style_class: 'isle-eye-veil', reactive: false, opacity: 0, x, y, width, height});
            // Not chrome: nothing in it takes the pointer, on X11 either.
            Main.layoutManager.uiGroup.add_child(veil);
            this._placeVeil(veil);
            veil.ease({opacity: VEIL_OPACITY, duration: VEIL_IN_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
            return veil;
        });
    }

    _dropVeils() {
        this._veils.forEach(veil => veil.destroy());
        this._veils = [];
    }

    _dropWatches() {
        this._watching = false;
        this._awayWatch.stop();
        this._watchPause(false);
        if (this._activeWatch)
            this._monitor.remove_watch(this._activeWatch);
        this._activeWatch = 0;
    }

    /** The screen locks, or Isle is turned off: nobody is there to rest their eyes. */
    destroy() {
        this._ids.forEach(([source, id]) => source.disconnect(id));
        this._dropWatches();
        this._dropVeils();
        if (this._daemon.running)
            this._daemon.call('eyeBreak', 'SetAway', this._monitor.get_idletime());
        this.disconnectAll();
    }
}
