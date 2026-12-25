// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {MAX_MARKS} from './agentRules.js';
import {iconSize, onUiScale, px} from './compat.js';
import * as Palette from './palette.js';
import * as Theme from './theme.js';
import {Ring, icon} from './widgets.js';

/** A session's mark, and the dot in its place (Settings), in CSS pixels. */
const MARK = 12;
const DOT = 7;
/** One turn of the mark of a session at work with no list of tasks (ms). */
const TURN_MS = 1100;
const LINE = 2;

const LOGOS = {claude: 'isle-claude', codex: 'isle-openai', grok: 'isle-grok', agy: 'isle-agy', opencode: 'isle-opencode',
    qwen: 'isle-qwen'};
const COLOURS = {waiting: Palette.ORANGE, working: Palette.GREEN, done: Palette.GREEN, failed: Palette.RED};
const LEVELS = {normal: Palette.WHITE, warn: Palette.ORANGE, critical: Palette.RED};

/** An agent's logo, `size` CSS px. */
export function agentLogo(provider, size) {
    return new St.Icon({gicon: icon(LOGOS[provider] ?? 'isle-agents'), icon_size: iconSize(size),
        y_align: Clutter.ActorAlign.CENTER, x_align: Clutter.ActorAlign.CENTER});
}

/** A session's state by its shape, not only its colour: a ring that fills with its tasks, or turns with no list; a tick;
 * a cross; an exclamation mark. As a dot, its colour alone. */
export const AgentMark = GObject.registerClass(
class AgentMark extends St.DrawingArea {
    _init() {
        super._init({y_align: Clutter.ActorAlign.CENTER, x_align: Clutter.ActorAlign.CENTER, x_expand: false});
        this.set_pivot_point(0.5, 0.5);
        this._state = 'idle';
        this._share = null;
        this._dot = false;
        this._still = false;
        onUiScale(this, () => this._resize());
        this.connect('notify::mapped', () => this._sync());
        // What draws it is let go of with it.
        this.connect('destroy', () => this.remove_all_transitions());
    }

    /** `share` (0 to 1) of its tasks, or null with no list; `dot`, drawn as one. */
    draw(state, share = null, dot = false) {
        this.show();
        if (state === this._state && share === this._share && dot === this._dot)
            return;
        this._state = state;
        this._share = share;
        const resized = dot !== this._dot;
        this._dot = dot;
        if (resized)
            this._resize();
        this.queue_repaint();
        this._sync();
    }

    /** Nobody is watching: it stops turning. */
    set still(still) {
        this._still = still;
        this._sync();
    }

    _resize() {
        const size = px(this._dot ? DOT : MARK);
        this.set_size(size, size);
    }

    /** Turns only on screen, with animations on. */
    _sync() {
        const turns = this.mapped && !this._still && !this._dot && this._state === 'working' && this._share === null &&
            St.Settings.get().enable_animations;
        if (turns === Boolean(this.get_transition('rotation-angle-z')))
            return;
        this.remove_transition('rotation-angle-z');
        this.rotation_angle_z = 0;
        if (turns)
            this.ease({rotation_angle_z: 360, duration: TURN_MS, mode: Clutter.AnimationMode.LINEAR, repeatCount: -1});
    }

    vfunc_repaint() {
        const cr = this.get_context();
        const [width] = this.get_surface_size();
        const colour = Theme.semantic(COLOURS[this._state] ?? Palette.WHITE);
        const paint = (alpha = 1) => cr.setSourceRGBA(...colour, alpha);
        // Drawn in a box of 12.
        cr.scale(width / MARK, width / MARK);
        cr.setLineWidth(LINE);
        cr.setLineCap(1); // round
        cr.setLineJoin(1);
        paint(this._state === 'idle' ? 0.45 : 1);
        if (this._dot || this._state === 'idle') {
            cr.arc(6, 6, this._dot ? 6 : 2.5, 0, 2 * Math.PI);
            cr.fill();
        } else if (this._state === 'working') {
            const from = -Math.PI / 2;
            paint(0.3);
            cr.arc(6, 6, 4.6, 0, 2 * Math.PI);
            cr.stroke();
            paint();
            if (this._share !== 0) {
                cr.arc(6, 6, 4.6, from, from + 2 * Math.PI * (this._share ?? 0.28));
                cr.stroke();
            }
        } else if (this._state === 'waiting') {
            cr.arc(6, 6, 5.6, 0, 2 * Math.PI);
            cr.fill();
            cr.setSourceRGBA(0, 0, 0, 1);
            cr.setLineWidth(1.6);
            cr.moveTo(6, 3);
            cr.lineTo(6, 6.4);
            cr.moveTo(6, 8.75);
            cr.lineTo(6, 8.85);
            cr.stroke();
        } else {
            const lines = this._state === 'done' ? [[[2, 6.5], [4.7, 9.2], [10, 3.4]]] : [[[3, 3], [9, 9]], [[9, 3], [3, 9]]];
            for (const [[x, y], ...rest] of lines) {
                cr.moveTo(x, y);
                rest.forEach(point => cr.lineTo(...point));
            }
            cr.stroke();
        }
        cr.$dispose();
    }
});

/** One side of the closed island: an agent's logo in its ring, its sessions' marks, or both; at the `end`, the logo
 * outside as at the start. */
export const AgentSide = GObject.registerClass(
class AgentSide extends St.BoxLayout {
    _init({end = false} = {}) {
        super._init({style_class: 'isle-compact-agents', y_align: Clutter.ActorAlign.CENTER,
            x_align: end ? Clutter.ActorAlign.END : Clutter.ActorAlign.START});
        this._ring = new Ring({size: 22, lineWidth: 2});
        this._ring.x_align = Clutter.ActorAlign.CENTER;
        this._logo = agentLogo('claude', 12);
        this._badge = new St.Widget({layout_manager: new Clutter.BinLayout(), y_align: Clutter.ActorAlign.CENTER});
        this._badge.add_child(this._ring);
        this._badge.add_child(this._logo);
        // Which of the user's accounts, by its first letter.
        this._account = new St.Label({style_class: 'isle-compact-agent-account', y_align: Clutter.ActorAlign.CENTER});
        this._account.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        this._marks = Array.from({length: MAX_MARKS}, () => new AgentMark());
        this._count = new St.Label({style_class: 'isle-compact-count', y_align: Clutter.ActorAlign.CENTER});
        this._count.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        const parts = [this._badge, this._account, ...this._marks, this._count];
        // The count stays after its mark on either side.
        for (const part of end ? [...this._marks, this._count, this._account, this._badge] : parts)
            this.add_child(part);
        this._size = 18;
    }

    /** The island's signs' size, in CSS pixels: the ring a little past them, as a round one looks smaller. */
    resize(size) {
        this._size = size;
        this._ring.resize(size + 4);
        this._sizeLogo();
    }

    _sizeLogo() {
        this._logo.icon_size = iconSize(this._ring.visible ? this._size - 6 : this._size - 2);
    }

    /** Shows the logo of `logo` ({provider, account}) if any, in a ring filled to `ring` ({share, level}) if any, and
     * the `marks` of `sessions` (see agentRules.js `closed`) if any, in Settings' `style`. */
    update({logo = null, ring = null, sessions = null, style = 'marks'}) {
        this._badge.visible = Boolean(logo);
        this._account.visible = Boolean(logo?.account);
        if (logo) {
            this._logo.gicon = icon(LOGOS[logo.provider] ?? 'isle-agents');
            this._account.text = logo.account.slice(0, 1).toUpperCase();
            this._ring.visible = Boolean(ring);
            this._sizeLogo();
            if (ring) {
                this._ring.color = Theme.semantic(ring.level === 'tasks' ? Palette.GREEN : LEVELS[ring.level]);
                this._ring.progress = ring.share;
            }
        }
        const {marks = [], count = 0} = sessions ?? {};
        const state = marks[0]?.state;
        // Over, the tick or the cross says more than how many.
        const numbered = style === 'numbers' && ['waiting', 'working'].includes(state);
        this._marks.forEach((mark, at) => {
            if (marks[at] && !numbered)
                mark.draw(marks[at].state, marks[at].share, style === 'dots');
            else
                mark.hide();
        });
        this._count.visible = numbered || (style !== 'numbers' && count > marks.length);
        this._count.text = String(count);
        const colour = numbered && state === 'waiting' ? Theme.semantic(Palette.ORANGE) : null;
        this._count.style = colour && `color: rgb(${colour.map(c => Math.round(c * 255)).join(', ')});`;
    }

    set still(still) {
        for (const mark of this._marks)
            mark.still = still;
    }

    /** Its width in stage pixels from its parts, each measured itself (see compact.js `_fit`). */
    get partsWidth() {
        const parts = this.get_children().filter(part => part.visible);
        const spacing = this.get_theme_node().get_length('spacing');
        return Math.ceil(parts.reduce((sum, part) => sum + part.get_preferred_width(-1)[1], 0) + spacing * (parts.length - 1));
    }
});
