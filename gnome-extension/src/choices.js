// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {TOUCH, boxBetween} from './motion.js';
import {easeTo, moves, restsAt} from './widgets.js';

/** A row of choices over one lit ground, which slides to the button chosen. It costs no layout of its own: the ground
 * moves by its transform, and is laid out with the row whenever that is (a tab's name opening beside it). */
export const Choices = GObject.registerClass(
class Choices extends St.Widget {
    /** `litClass`: the ground's look; `rowClass`: the row's; `groundClass`: each button's own look when it has one,
     * drawn under the lit one. */
    _init({litClass, rowClass, groundClass = null, homogeneous = false, ...props}) {
        super._init({layout_manager: new Clutter.BinLayout(), ...props});
        this._lit = new St.Widget({style_class: litClass, opacity: 0});
        this._lit.set_pivot_point(0, 0);
        /** The buttons, in a row. */
        this.row = new St.BoxLayout({style_class: rowClass, x_expand: true});
        this.row.layout_manager.homogeneous = homogeneous;
        this._groundClass = groundClass;
        this._grounds = new Map();
        this.add_child(this._lit);
        this.add_child(this.row);
        this._chosen = null;
        /** Where the ground is drawn now, and where it set out from while on its way. */
        this._at = null;
        this._from = null;
        this._slide = new Clutter.Timeline({actor: this, duration: TOUCH.move.ms,
            progress_mode: Clutter.AnimationMode[TOUCH.move.curve]});
        this._slide.connect('new-frame', () => this._draw());
        this._slide.connect('completed', () => {
            this._from = null;
            // Laid out where it stopped, in place of drawn there.
            this.queue_relayout();
        });
        this.connect('destroy', () => this._slide.stop());
    }

    /** Adds `button` at the row's end. */
    add(button) {
        this.row.add_child(button);
        if (!this._groundClass)
            return;
        const ground = new St.Widget({style_class: this._groundClass});
        // Dimmed with its button (see `setEnabled`).
        button.bind_property('opacity', ground, 'opacity', GObject.BindingFlags.SYNC_CREATE);
        this.insert_child_below(ground, this._lit);
        this._grounds.set(button, ground);
    }

    /** Lights `button`, or none for null. */
    choose(button) {
        if (button === this._chosen)
            return;
        this._chosen?.remove_style_pseudo_class('checked');
        button?.add_style_pseudo_class('checked');
        this._chosen = button;
        const slides = button && this._at && this._lit.opacity > 0 && moves(this);
        const opacity = button ? 255 : 0;
        if (!restsAt(this._lit, 'opacity', opacity))
            easeTo(this._lit, {opacity}, TOUCH.appear.ms);
        if (!button)
            return;
        this._slide.stop();
        this._from = slides ? this._at : null;
        if (slides)
            this._slide.start();
        else
            this.queue_relayout();
    }

    /** Where the ground belongs now: under the button chosen, or on its way there. */
    _place() {
        const {x1: left, y1: top} = this.row.allocation;
        const {x1, y1, x2, y2} = this._chosen.allocation;
        const there = {x: left + x1, y: top + y1, width: x2 - x1, height: y2 - y1};
        this._at = this._from ? boxBetween(this._from, there, this._slide.get_progress()) : there;
        return this._at;
    }

    /** Moves the ground as it is laid out to its place, by its transform alone. */
    _draw() {
        const {x, width} = this._place();
        const {x1, x2} = this._lit.allocation;
        if (x2 > x1)
            this._lit.set({translation_x: x - x1, scale_x: width / (x2 - x1)});
    }

    vfunc_allocate(box) {
        this.set_allocation(box);
        const content = this.get_theme_node().get_content_box(box);
        this.row.allocate(content);
        for (const [button, ground] of this._grounds) {
            const at = button.allocation.copy();
            at.set_origin(at.x1 + this.row.allocation.x1, at.y1 + this.row.allocation.y1);
            ground.allocate(at);
        }
        if (!this._chosen) {
            this._lit.allocate(new Clutter.ActorBox());
            return;
        }
        const {x, y, width, height} = this._place();
        this._lit.allocate(new Clutter.ActorBox({x1: x, y1: y, x2: x + width, y2: y + height}));
        this._lit.set({translation_x: 0, scale_x: 1});
    }
});
