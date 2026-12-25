// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {onUiScale} from './compat.js';
import {FACE_SIZE, checkStroke, faceShape, lookAt, sweepAt} from './faceRules.js';
import * as Palette from './palette.js';
import * as Theme from './theme.js';
import {playMotion} from './widgets.js';

/** One look round, over and over while the camera looks. */
const LOOK_MS = 2600;
/** Settling into a tick, or into a penguin that did not know the user. */
const SETTLE_MS = 620;
/** Shown anew already verified, the penguin is seen this long first (the island makes room meanwhile). */
const SEEN_MS = 450;
const LINE_WIDTH = 2.2;
/** Half as long as the light that passes over the penguin, a little short of the frame. */
const SWEEP_HALF = 9.5;
/** The penguin's bill, and the line of its mouth. */
const BILL = [1, 0.66, 0.04];
const MOUTH = [0.55, 0.3, 0];

const mix = (a, b, t) => a + (b - a) * t;

/** A penguin in a frame: it looks round while a camera looks for the user, or stays still as a light passes over it,
 * settles into a tick in a circle once verified, and shakes its head once not. Drawn again only while it moves. */
export const FaceGlyph = GObject.registerClass(
class FaceGlyph extends St.DrawingArea {
    _init() {
        super._init({x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER});
        this._phase = 'scanning';
        this._swept = false;
        this._from = this._color = [1, 1, 1];
        /** How far it has gone from looking round to what its phase shows. */
        this._settled = 0;
        this._look = null;
        this._settle = null;
        this.connect('repaint', () => this._repaint());
        this.connect('notify::mapped', () => this._onMapped());
        this.connect('destroy', () => this._stop());
        onUiScale(this, scale => this.set_size(FACE_SIZE * scale, FACE_SIZE * scale));
    }

    /** Shows `phase` (scanning, confirm, verified or failed) in `color` ([r, g, b], each 0..1); `fresh` from the start,
     * for an alert just shown, else on from what it shows. `swept`: a light passes over the penguin, which stays still. */
    setPhase(phase, color, {fresh = false, swept = false} = {}) {
        this._swept = swept;
        if (!fresh && phase === this._phase) {
            this._color = color;
            this.queue_repaint();
            return;
        }
        this._stop();
        this._from = fresh ? [1, 1, 1] : this._color;
        this._phase = phase;
        this._color = color;
        this._settled = 0;
        this._delay = fresh ? SEEN_MS : 0;
        playMotion(this, null);
        // Off screen, a timeline would not run: it starts once shown.
        this._waiting = !this.mapped;
        if (this.mapped)
            this._start();
        this.queue_repaint();
    }

    _onMapped() {
        if (this.mapped) {
            if (this._waiting || this._phase === 'scanning')
                this._start();
            this._waiting = false;
        } else if (!this._waiting) {
            // Put away on its way: there, for when it is seen again.
            this._stop();
            this._settled = this._phase === 'scanning' ? 0 : 1;
        }
    }

    /** Looks round, or settles; there at once with the system's animations off. */
    _start() {
        const scanning = this._phase === 'scanning';
        if (!St.Settings.get().enable_animations) {
            this._settled = scanning ? 0 : 1;
            this.queue_repaint();
            return;
        }
        this._look ??= this._run({duration: LOOK_MS, repeat_count: -1});
        if (scanning || this._settle)
            return;
        this._settle = this._run({duration: SETTLE_MS, delay: this._delay, progress_mode: Clutter.AnimationMode.EASE_IN_OUT_CUBIC});
        this._settle.connect('completed', () => {
            this._stop();
            this._settled = 1;
            this.queue_repaint();
        });
        if (this._phase === 'failed')
            playMotion(this, 'shake', {delay: this._delay + SETTLE_MS / 3});
    }

    /** Starts a timeline that draws each of its frames. */
    _run(params) {
        const timeline = new Clutter.Timeline({actor: this, ...params});
        timeline.connect('new-frame', () => {
            if (timeline === this._settle)
                this._settled = timeline.get_progress();
            this.queue_repaint();
        });
        timeline.start();
        return timeline;
    }

    _stop() {
        const timelines = [this._look, this._settle];
        this._look = this._settle = null;
        for (const timeline of timelines)
            timeline?.stop();
    }

    _repaint() {
        const cr = this.get_context();
        const [width, height] = this.get_surface_size();
        const scale = Math.min(width, height) / FACE_SIZE;
        cr.translate(width / 2, height / 2);
        cr.scale(scale, scale);
        cr.setLineWidth(LINE_WIDTH);
        cr.setLineCap(1); // round
        cr.setLineJoin(1); // round

        const settled = this._settled;
        const [r, g, b] = this._from.map((from, i) => mix(from, this._color[i], settled));
        const shape = faceShape(this._phase === 'verified' ? settled : 0);
        const at = this._look ? this._look.get_elapsed_time() / LOOK_MS : 0;
        const look = lookAt(this._swept ? 0 : at);
        // It comes to look ahead as it settles.
        const calm = 1 - settled;
        this._frame(cr, {...shape, half: shape.half - 0.9 * look.breath * calm}, [r, g, b]);

        if (shape.features > 0) {
            this._penguin(cr, [r, g, b], shape.features, look.turn * calm, mix(1, look.eyes, calm),
                this._phase === 'failed' ? settled : 0);
            cr.setLineWidth(LINE_WIDTH);
        }
        // With the system's animations off there is no light: one standing still would only cross the penguin out.
        if (this._swept && this._look && calm > 0) {
            cr.setSourceRGBA(...Theme.semantic(Palette.BLUE), calm);
            const y = sweepAt(at);
            cr.moveTo(-SWEEP_HALF, y);
            cr.lineTo(SWEEP_HALF, y);
            cr.stroke();
        }
        const [start, ...rest] = checkStroke(shape.check);
        if (start) {
            cr.setSourceRGBA(r, g, b, 1);
            cr.setLineWidth(LINE_WIDTH * 1.15);
            cr.moveTo(...start);
            rest.forEach(point => cr.lineTo(...point));
            cr.stroke();
        }
        cr.$dispose();
    }

    /** The four corners round the penguin, or the circle they close into, faintly filled as an alert's badge is. */
    _frame(cr, {half, radius, leg, check}, [r, g, b]) {
        if (check > 0) {
            cr.setSourceRGBA(r, g, b, 0.18 * check);
            cr.arc(0, 0, half, 0, 2 * Math.PI);
            cr.fill();
        }
        cr.setSourceRGBA(r, g, b, 1);
        for (let corner = 0; corner < 4; corner++) {
            cr.save();
            cr.rotate(corner * Math.PI / 2);
            const edge = half - radius;
            cr.moveTo(-half, -edge + leg);
            cr.lineTo(-half, -edge);
            cr.arc(-edge, -edge, radius, Math.PI, 3 * Math.PI / 2);
            cr.lineTo(-edge + leg, -half);
            cr.restore();
            cr.stroke();
        }
    }

    /** A penguin's head, its face `turn`ed to a side, its `eyes` open by as much; `sad`, its smile turns over and its
     * bill loses its orange. */
    _penguin(cr, [r, g, b], opacity, turn, eyes, sad) {
        // What is nearer moves further: the eyes more than the face round them, the bill the most.
        const x = turn * 1.2, y = 0.5 * sad;
        cr.setSourceRGBA(r, g, b, opacity);
        cr.setLineWidth(1.5);
        cr.moveTo(-8.4, 8);
        cr.curveTo(-9.5, -3, -6, -9, 0, -9);
        cr.curveTo(6, -9, 9.5, -3, 8.4, 8);
        cr.stroke();

        // The face, a heart, with the eyes as holes in it: what is behind the island shows through them.
        cr.setFillRule(1); // even-odd
        cr.moveTo(x, -4.3);
        for (const side of [1, -1]) {
            const at = side > 0 ? [[0.9, -5.3, 1.9, -5.8, 3, -5.8], [5.2, -5.8, 6.8, -4.1, 6.8, -1.7], [6.8, 4.6, 3.4, 7.6, 0, 7.6]]
                : [[3.4, 7.6, 6.8, 4.6, 6.8, -1.7], [6.8, -4.1, 5.2, -5.8, 3, -5.8], [1.9, -5.8, 0.9, -5.3, 0, -4.3]];
            for (const [x1, y1, x2, y2, x3, y3] of at)
                cr.curveTo(x + side * x1, y1, x + side * x2, y2, x + side * x3, y3);
        }
        cr.closePath();
        for (const side of [-1, 1]) {
            cr.save();
            cr.translate(x * 1.4 + side * 2.1, y - 1.9);
            cr.scale(1.25, 1.9 * eyes);
            cr.newSubPath();
            cr.arc(0, 0, 1, 0, 2 * Math.PI);
            cr.restore();
        }
        cr.fill();

        // Red, its bill is a darker shade, so it still shows on the face.
        const bill = BILL.map((c, i) => mix(c, [r, g, b][i] * 0.5, sad));
        const mouth = MOUTH.map((c, i) => mix(c, [r, g, b][i], sad));
        cr.save();
        cr.translate(x * 1.8, y + 2);
        cr.setSourceRGBA(...bill, opacity);
        cr.moveTo(-3.9, 0);
        cr.curveTo(-2.9, -1.7, -1.4, -1.9, 0, -1.9);
        cr.curveTo(1.4, -1.9, 2.9, -1.7, 3.9, 0);
        cr.curveTo(2.7, 1.9, 1.2, 2.1, 0, 2.1);
        cr.curveTo(-1.2, 2.1, -2.7, 1.9, -3.9, 0);
        cr.fill();
        cr.setSourceRGBA(...mouth, opacity);
        cr.setLineWidth(0.6);
        const smile = mix(0.9, -0.5, sad);
        cr.moveTo(-2.8, 0.1);
        cr.curveTo(-1.2, 0.1 + smile, 1.2, 0.1 + smile, 2.8, 0.1);
        cr.stroke();
        cr.restore();
    }
});
