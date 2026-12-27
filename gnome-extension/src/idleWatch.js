// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** Calls `onIdle` each time it was started and nobody has touched the keyboard or pointer for `ms`. Mutter's own idle
 * watches stand still while any app keeps the screen on (a video in the background, an AI at work), whoever is there:
 * this one asks for the idle time itself, no more often than it can have run out.
 *
 * `ms` may change while it is stopped; at `Infinity` it never calls.
 * `source`: `idleTime()` in ms, `after(ms, then)` returning a timer, and `cancel(timer)`. */
export class IdleWatch {
    constructor(source, ms, onIdle) {
        this._source = source;
        this.ms = ms;
        this._onIdle = onIdle;
        this._timer = null;
    }

    start() {
        if (this._timer === null && this.ms < Infinity)
            this._check();
    }

    stop() {
        if (this._timer !== null)
            this._source.cancel(this._timer);
        this._timer = null;
    }

    _check() {
        this._timer = null;
        const left = this.ms - this._source.idleTime();
        if (left > 0)
            this._timer = this._source.after(left, () => this._check());
        else
            this._onIdle();
    }
}
