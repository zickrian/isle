// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Lists dragged into another order, in a column or a row: the one held follows the pointer, the others make room, and
// near an end the box scrolls on. Only translations change until it is let go: nothing is laid out again meanwhile.

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import St from 'gi://St';

import {px} from './compat.js';
import {edgeStep, shifts, slotFor, stepped} from './reorderRules.js';

/** A press becomes a drag after this far (CSS px): short of it, it is a click. */
const START_PX = 6;
/** The others make room, and the one let go settles, over this long (ms). */
const ROOM_MS = 140;
/** Within this of an end (CSS px) the box scrolls, a step each tick (ms). */
const EDGE_PX = 22;
const SCROLL_TICK_MS = 16;

export class Reorder {
    /** The buttons of `box` with a `_list` id are put in another order: `onMove(id, to)` once one is let go in, or sent
     * by Ctrl and an arrow to, place `to` among them; `onEnd()` as a drag is over in any way, for what waited on `busy`.
     * `scroll` is the view `box` scrolls in. */
    constructor(box, scroll, {vertical, onMove, onEnd}) {
        this._box = box;
        this._scroll = scroll;
        this._vertical = vertical;
        this._onMove = onMove;
        this._onEnd = onEnd;
        this._drag = null;
        // GNOME 49 and later pan a scroll view by dragging in it: with a finger still, not with what holds a button.
        for (const action of scroll.get_actions()) {
            if (Clutter.PanGesture && action instanceof Clutter.PanGesture)
                action.connect('may-recognize', () => !this._drag);
        }
        // Told of events only so.
        box.reactive = true;
        box.connect('captured-event', (_box, event) => this._onEvent(event));
        box.connect('destroy', () => this.reset());
    }

    /** Whether one is held, or settling: the box is not to be built anew. */
    get busy() {
        return Boolean(this._drag?.active);
    }

    /** The buttons that can be moved. */
    get _items() {
        return this._box.get_children().filter(({_list: id}) => typeof id === 'string');
    }

    get _adjustment() {
        return this._vertical ? this._scroll.vadjustment : this._scroll.hadjustment;
    }

    /** A row in a language read from the right begins there: it is measured leftwards. */
    get _sign() {
        return !this._vertical && this._box.get_text_direction() === Clutter.TextDirection.RTL ? -1 : 1;
    }

    _along(event) {
        return this._sign * event.get_coords()[this._vertical ? 1 : 0];
    }

    _onEvent(event) {
        const T = Clutter.EventType;
        const type = event.type();
        if (type === T.KEY_PRESS)
            return this._onKey(event);
        if (type === T.BUTTON_PRESS) {
            if (this.busy)
                return Clutter.EVENT_STOP;
            this._drag = event.get_button() === Clutter.BUTTON_PRIMARY ? this._press(event) : null;
            return Clutter.EVENT_PROPAGATE;
        }
        const drag = this._drag;
        if (!drag || drag.settling)
            return Clutter.EVENT_PROPAGATE;
        if (type === T.MOTION) {
            // Let go out of sight, or its buttons made anew meanwhile: nothing is held any more.
            if (!drag.active && !this._holds(drag, event)) {
                this._drag = null;
                return Clutter.EVENT_PROPAGATE;
            }
            drag.at = this._along(event);
            if (!drag.active && Math.abs(drag.at - drag.from) < px(START_PX))
                return Clutter.EVENT_PROPAGATE;
            if (!drag.active)
                this._take(drag);
            this._follow(drag);
            return Clutter.EVENT_STOP;
        }
        // Another button's, or the pointer coming and going, which is not to be stopped.
        if (type !== T.BUTTON_RELEASE || event.get_button() !== Clutter.BUTTON_PRIMARY)
            return Clutter.EVENT_PROPAGATE;
        if (!drag.active) {
            this._drag = null;
            return Clutter.EVENT_PROPAGATE;
        }
        this._letGo(drag);
        return Clutter.EVENT_STOP;
    }

    /** What a press on one of them starts, if it goes on as a drag. */
    _press(event) {
        const items = this._items;
        const pressed = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, ...event.get_coords());
        const index = items.findIndex(item => item.contains(pressed));
        if (index < 0 || items.length < 2)
            return null;
        const at = this._along(event);
        return {items, index, from: at, at, scrolled: this._adjustment.value, to: index, active: false};
    }

    _holds(drag, event) {
        const items = this._items;
        return Boolean(event.get_state() & Clutter.ModifierType.BUTTON1_MASK) &&
            items.length === drag.items.length && items.every((item, at) => item === drag.items[at]);
    }

    /** Takes hold: the pointer is this drag's until it is let go. */
    _take(drag) {
        drag.active = true;
        // From here, so it does not jump the way to `START_PX`.
        drag.from = drag.at;
        drag.spans = drag.items.map(({allocation: {x1, y1, x2, y2}}) =>
            (this._vertical ? {start: y1, size: y2 - y1} : {start: this._sign > 0 ? x1 : -x2, size: x2 - x1}));
        const held = drag.items[drag.index];
        // Let up: this press is no click.
        held.fake_release();
        held.add_style_class_name('held');
        drag.grab = global.stage.grab(this._box);
        // Taken by the shell mid-drag (Super, a dialog): the release never comes.
        drag.grab.connect('notify::revoked', () => {
            if (this._drag === drag && !drag.settling) {
                this.reset();
                this._onEnd();
            }
        });
    }

    _follow(drag) {
        const [x, y] = this._scroll.get_transformed_position();
        const {width, height} = this._scroll;
        const [start, size] = this._vertical ? [y, height] : [this._sign > 0 ? x : -x - width, width];
        const step = edgeStep(drag.at, start, start + size, px(EDGE_PX));
        if (step && !this._scrolling) {
            this._scrolling = GLib.timeout_add(GLib.PRIORITY_DEFAULT, SCROLL_TICK_MS, () => {
                this._adjustment.value += this._step;
                this._place(drag);
                return GLib.SOURCE_CONTINUE;
            });
        } else if (!step) {
            this._stopScrolling();
        }
        this._step = step;
        this._place(drag);
    }

    /** The one held under the pointer, the others out of its way. */
    _place(drag) {
        const {spans, index, items} = drag;
        const last = spans.at(-1);
        const wanted = drag.at - drag.from + this._adjustment.value - drag.scrolled;
        // Kept among them: past the ends there is no place.
        const by = Math.max(spans[0].start - spans[index].start,
            Math.min(last.start + last.size - spans[index].start - spans[index].size, wanted));
        this._move(items[index], by);
        const to = slotFor(spans, index, by);
        if (to === drag.to)
            return;
        drag.to = to;
        shifts(spans, index, to).forEach((shift, at) => at !== index && this._move(items[at], shift, ROOM_MS));
    }

    _move(item, by, duration = 0, onStopped = null) {
        const property = this._vertical ? 'translation_y' : 'translation_x';
        const to = this._sign * Math.round(by);
        item.remove_transition(property.replace('_', '-'));
        if (duration) {
            item.ease({[property]: to, duration, mode: Clutter.AnimationMode.EASE_OUT_QUAD, onStopped});
        } else {
            item[property] = to;
            onStopped?.();
        }
    }

    /** Into its place, which is then told. */
    _letGo(drag) {
        drag.settling = true;
        this._stopScrolling();
        drag.grab.dismiss();
        const {items, index, to, spans} = drag;
        const id = items[index]._list;
        this._move(items[index], shifts(spans, index, to)[index], St.Settings.get().enable_animations ? ROOM_MS : 0, () => {
            if (this._drag !== drag)
                return;
            this.reset();
            this._onMove(id, to);
            this._onEnd();
        });
    }

    /** Ctrl and an arrow move the one with the keyboard's focus. */
    _onKey(event) {
        if (!(event.get_state() & Clutter.ModifierType.CONTROL_MASK) || this.busy)
            return Clutter.EVENT_PROPAGATE;
        const right = this._sign;
        const step = {[Clutter.KEY_Up]: -1, [Clutter.KEY_Left]: -right, [Clutter.KEY_Down]: 1, [Clutter.KEY_Right]: right}[event.get_key_symbol()];
        const items = this._items;
        const at = items.findIndex(item => item.has_key_focus());
        if (!step || at < 0)
            return Clutter.EVENT_PROPAGATE;
        const to = stepped(at, step, items.length);
        if (to !== at)
            this._onMove(items[at]._list, to);
        return Clutter.EVENT_STOP;
    }

    _stopScrolling() {
        if (this._scrolling)
            GLib.source_remove(this._scrolling);
        this._scrolling = 0;
    }

    /** Everything back in its place at once: let go, or the page went. */
    reset() {
        const drag = this._drag;
        this._drag = null;
        this._stopScrolling();
        if (!drag?.active)
            return;
        if (!drag.settling)
            drag.grab.dismiss();
        for (const item of drag.items) {
            this._move(item, 0);
            item.remove_style_class_name('held');
        }
    }
}
