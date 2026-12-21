// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// An alert dragged aside to put it away: the island follows the pointer, fading; let go far enough it slides on
// out, short of that it comes back. Only the island's place and opacity change: nothing is laid out again.

import Clutter from 'gi://Clutter';
import St from 'gi://St';

import {px} from './compat.js';
import {START_PX, dragOpacity, goesOut} from './alertSwipeRules.js';

/** Let go far enough, the alert slides out over this long (ms); short of it, it comes back over this long, a
 * little past its place and back. */
const OUT_MS = 180;
const BACK_MS = 220;

export class AlertSwipe {
    /** `island` is dragged while `canStart()` says an alert that may be put away shows; `onStart` as the drag
     * takes hold, `onBack` once it is let go short, `onOut` once it has slid away. */
    constructor(island, {canStart, onStart, onBack, onOut}) {
        this._island = island;
        this._canStart = canStart;
        this._onStart = onStart;
        this._onBack = onBack;
        this._onOut = onOut;
        this._drag = null;
        /** Told apart from a drag that started after it: an ease stopped by a newer one does nothing more. */
        this._epoch = 0;
        this._sliding = false;
        this._captured = island.connect('captured-event', (_actor, event) => this._onEvent(event));
    }

    /** Whether the island is held aside or still sliding (out or back). */
    get busy() {
        return Boolean(this._drag?.active) || this._sliding;
    }

    _onEvent(event) {
        const T = Clutter.EventType;
        const type = event.type();
        if (type === T.BUTTON_PRESS) {
            if (event.get_button() !== Clutter.BUTTON_PRIMARY || this._drag?.active || this._sliding || !this._canStart())
                return Clutter.EVENT_PROPAGATE;
            // A button of the alert (×, Reply) keeps its ordinary press and click.
            for (let actor = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, ...event.get_coords());
                actor && actor !== this._island; actor = actor.get_parent()) {
                if (actor instanceof St.Button)
                    return Clutter.EVENT_PROPAGATE;
            }
            const [x, y] = event.get_coords();
            this._drag = {startX: x, startY: y, x: 0, active: false, moved: false, grab: null};
            return Clutter.EVENT_PROPAGATE;
        }
        const drag = this._drag;
        if (!drag)
            return Clutter.EVENT_PROPAGATE;
        if (type === T.MOTION) {
            const [x, y] = event.get_coords();
            if (!drag.active && !drag.moved) {
                const dx = x - drag.startX, dy = y - drag.startY;
                if (Math.hypot(dx, dy) < px(START_PX))
                    return Clutter.EVENT_PROPAGATE;
                drag.moved = true;
                // Up and down is not this drag; nor one begun as the alert went.
                if (Math.abs(dx) < Math.abs(dy) || !this._canStart()) {
                    this._drag = null;
                    return Clutter.EVENT_PROPAGATE;
                }
                drag.active = true;
                drag.width = Math.max(1, this._island.width);
                // From where it is now: the pointer does not jump the island to it.
                drag.startX = x;
                drag.grab = global.stage.grab(this._island);
                // Taken by the shell mid-drag (Super, a screenshot, a dialog): the release never comes; the alert goes
                // back in place and is timed again.
                drag.grab.connect('notify::revoked', () => {
                    if (this._drag !== drag)
                        return;
                    this.reset();
                    this._onBack();
                });
                this._onStart();
            }
            if (!drag.active)
                return Clutter.EVENT_PROPAGATE;
            this._place(x - drag.startX);
            return Clutter.EVENT_STOP;
        }
        if (type !== T.BUTTON_RELEASE || event.get_button() !== Clutter.BUTTON_PRIMARY)
            return drag.active ? Clutter.EVENT_STOP : Clutter.EVENT_PROPAGATE;
        this._drag = null;
        if (!drag.active)
            return Clutter.EVENT_PROPAGATE;
        drag.grab?.dismiss();
        this._place(event.get_coords()[0] - drag.startX);
        this._letGo(drag);
        // The release is the drag's end, not a click on the alert.
        return Clutter.EVENT_STOP;
    }

    /** The island `x` stage px aside, fading as it goes. */
    _place(x) {
        const drag = this._drag;
        if (drag)
            drag.x = x;
        this._island.translation_x = x;
        this._island.opacity = dragOpacity(x, this._island.width);
    }

    _letGo(drag) {
        const island = this._island;
        const out = goesOut(drag.x, drag.width);
        const epoch = ++this._epoch;
        const done = () => {
            if (epoch !== this._epoch)
                return;
            this._sliding = false;
            island.translation_x = 0;
            island.opacity = 255;
            if (out)
                this._onOut();
            else
                this._onBack();
        };
        if (!St.Settings.get().enable_animations) {
            done();
            return;
        }
        this._sliding = true;
        island.ease(out
            ? {translation_x: Math.sign(drag.x) * drag.width, opacity: 0, duration: OUT_MS,
                mode: Clutter.AnimationMode.EASE_OUT_QUAD, onStopped: done}
            : {translation_x: 0, opacity: 255, duration: BACK_MS,
                mode: Clutter.AnimationMode.EASE_OUT_BACK, onStopped: done});
    }

    /** Puts the island back at once: the alert went by itself, or Isle stops. */
    reset() {
        const drag = this._drag;
        this._drag = null;
        drag?.grab?.dismiss();
        if (!drag?.active && !this._sliding)
            return;
        this._epoch++;
        this._sliding = false;
        this._island.remove_transition('translation-x');
        this._island.remove_transition('opacity');
        this._island.translation_x = 0;
        this._island.opacity = 255;
    }

    destroy() {
        this.reset();
        this._island.disconnect(this._captured);
    }
}
