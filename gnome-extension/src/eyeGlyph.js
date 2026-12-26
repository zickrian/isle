// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {onUiScale} from './compat.js';
import {Ring} from './widgets.js';

/** Its size, in CSS pixels. */
export const SIZE = 32;
/** The eye inside its ring (CSS px), and how far its lids open at most. */
const EYE_WIDTH = 18;
const EYE_OPEN = 7;
/** A blink: the lids close, rest a moment, and open. */
const CLOSE_MS = 260;
const OPEN_MS = 420;
const BLINK_EVERY_MS = 1900;
const LID_LINE = 1.7;
const PUPIL = 2.6;

/** An eye in a ring that runs down with the break: it looks ahead, or blinks as the user is asked to. */
export const EyeGlyph = GObject.registerClass({
    Properties: {
        'lid': GObject.ParamSpec.double('lid', null, null, GObject.ParamFlags.READWRITE, 0, 1, 1),
    },
}, class EyeGlyph extends St.Widget {
    _init() {
        super._init({layout_manager: new Clutter.BinLayout(), y_align: Clutter.ActorAlign.CENTER});
        this._lid = 1;
        this._color = [1, 1, 1];
        this._form = 'far';
        this._blink = 0;
        this._eye = new St.DrawingArea();
        this._eye.connect('repaint', area => this._repaint(area));
        onUiScale(this._eye, scale => this._eye.set_size(SIZE * scale, SIZE * scale));
        this._ring = new Ring({size: SIZE, lineWidth: 2.5, child: this._eye});
        this.add_child(this._ring);
        // Blinks only on screen.
        this.connect('notify::mapped', () => this._syncBlink());
        this.connect('destroy', () => this._stopBlink());
    }

    /** How far the lids are open, 0..1. */
    get lid() {
        return this._lid;
    }

    set lid(value) {
        if (value === this._lid)
            return;
        this._lid = value;
        this.notify('lid');
        this._eye.queue_repaint();
    }

    /** [r, g, b], each 0..1. */
    set color(rgb) {
        this._color = rgb;
        this._ring.color = rgb;
        this._eye.queue_repaint();
    }

    /** `form` as eyeRules.js names it: 'far' or 'blink'. */
    set form(form) {
        if (form === this._form)
            return;
        this._form = form;
        this._syncBlink();
    }

    /** The ring at `progress` (0..1), gliding there over `ms`; at once without. */
    runTo(progress, ms = 0) {
        this._ring.remove_transition('progress');
        if (ms && this.mapped)
            this._ring.ease_property('progress', progress, {duration: ms, mode: Clutter.AnimationMode.LINEAR});
        else
            this._ring.progress = progress;
    }

    _syncBlink() {
        const blinks = this.mapped && this._form === 'blink' && St.Settings.get().enable_animations;
        if (!blinks) {
            this._stopBlink();
            return;
        }
        if (this._blink)
            return;
        this._blinkOnce();
        this._blink = GLib.timeout_add(GLib.PRIORITY_DEFAULT, BLINK_EVERY_MS, () => {
            this._blinkOnce();
            return GLib.SOURCE_CONTINUE;
        });
    }

    _blinkOnce() {
        this.ease_property('lid', 0, {duration: CLOSE_MS, mode: Clutter.AnimationMode.EASE_IN_OUT_QUAD,
            onStopped: finished => finished &&
                this.ease_property('lid', 1, {duration: OPEN_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD})});
    }

    _stopBlink() {
        if (this._blink)
            GLib.source_remove(this._blink);
        this._blink = 0;
        this.remove_transition('lid');
        this.lid = 1;
    }

    /** Two lids, and the iris between them while they are open far enough to show it. */
    _repaint(area) {
        const cr = area.get_context();
        const [width, height] = area.get_surface_size();
        const unit = width / SIZE;
        const [r, g, b] = this._color;
        const half = EYE_WIDTH / 2 * unit;
        const open = EYE_OPEN * this._lid * unit;
        cr.translate(width / 2, height / 2);
        cr.setSourceRGBA(r, g, b, 1);
        cr.setLineWidth(LID_LINE * unit);
        cr.setLineCap(1); // round
        cr.setLineJoin(1); // round
        const lids = () => {
            cr.moveTo(-half, 0);
            cr.curveTo(-half / 2, -open, half / 2, -open, half, 0);
            cr.curveTo(half / 2, open, -half / 2, open, -half, 0);
            cr.closePath();
        };
        lids();
        cr.stroke();
        lids();
        cr.clip();
        cr.arc(0, 0, PUPIL * unit, 0, 2 * Math.PI);
        cr.fill();
        cr.$dispose();
    }
});
