// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The Pomodoro timer, the Timer page. See docs/product-spec.md.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {timerColor} from '../compact.js';
import {VERTICAL, iconSize, onUiScale, px} from '../compat.js';
import * as Format from '../format.js';
import {LENGTHS, SWITCHES, canStep, heldNow, stepped, typedMinutes} from '../timerRules.js';
import {Ring, icon, iconButton, label, setEnabled, underGear} from '../widgets.js';
import {PAGE_HEIGHT} from '../expanded.js';
import {Page} from './page.js';

/** The phase's name inside the ring, under the time (Home's card says it too). */
export const PHASES = {
    idle: 'Focus',
    focus: 'Focus',
    short_break: 'Break',
    long_break: 'Long break',
};
const RING_SIZE = 104;

/** The time left in `state`, in ms; counted locally from `ends_at_ms` while running. */
export function remainingMs(state) {
    return state.running ? Math.max(0, state.ends_at_ms - Format.nowMs()) : state.remaining_ms;
}
/** Reset and Start, at the right, in a slot as wide as both with "Resume" (CSS px): Reset appearing moves nothing;
 * the steppers sit midway between the ring and Start as it is before a session (`_centreSteppers`). */
const CONTROLS_WIDTH = 160;
/** Shown until isled reports the timer: a fresh 25-minute focus session. */
export const DEFAULT_STATE = {phase: 'idle', running: false, remaining_ms: 25 * 60000, duration_ms: 25 * 60000, today_sessions: 0};
/** The lengths beside the ring: work and break. "More" shows every one (`LENGTHS`) and the switches. */
const FRONT_LENGTHS = LENGTHS.slice(0, 2);
/** ClutterText's room either side of an editable line (its TEXT_PADDING), in device pixels. */
const CARET_ROOM = 2;
/** A switch's knob travels this far from off to on (CSS px): its 30 px track less the 14 px knob and 2 px each side. */
const KNOB_TRAVEL = 12;
const KNOB_MS = 150;

// The Timer page: a ring with the time left, the lengths of work and break as steppers, "More", and Start. "More"
// turns its right side over to every length and what starts on its own; ✓ turns it back.
export const TimerPage = GObject.registerClass(
class TimerPage extends Page {
    /** `height` is the expanded island's page height. */
    _init(daemon, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-timer',
            layout_manager: new Clutter.BoxLayout(),
            height,
        });
        this.name = 'focus';

        // A ring that fills clockwise as the phase runs; the time and the phase inside.
        const inside = new St.BoxLayout({...VERTICAL, y_align: Clutter.ActorAlign.CENTER});
        this._time = label('25:00', 'isle-timer-time', {x_align: Clutter.ActorAlign.CENTER});
        this._phase = label('Focus', 'isle-timer-phase', {x_align: Clutter.ActorAlign.CENTER});
        inside.add_child(this._time);
        inside.add_child(this._phase);
        this._ring = new Ring({size: RING_SIZE, lineWidth: 5, trackOpacity: 0.14, child: inside});
        this._ring.y_align = Clutter.ActorAlign.CENTER;
        this.add_child(this._ring);

        // Each length's field ({length, entry}), its − and + ({length, step, button}), the rows of the lengths a
        // session holds still, and the switches by their key: on both sides, the front's two and the other's four.
        this._fields = [];
        this._buttons = [];
        this._heldRows = [];
        this._switches = new Map();
        this._locked = false;
        this._more = false;
        this._front = this._buildFront();
        this.add_child(this._front);
        this._moreSide = this._buildMore();
        this.add_child(this._moreSide);

        this.watch(['pomodoro'], () => this._update());
        this.watch(['pomodoroConfig'], () => this._syncConfig());
        this._update();
        this._syncConfig();
    }

    /** Work and Break, "More" under them, then Reset and Start (Pause, Resume) at the right. */
    _buildFront() {
        const front = new St.BoxLayout({x_expand: true});
        front.add_child(new St.Widget({x_expand: true}));
        const steppers = new St.BoxLayout({...VERTICAL, style_class: 'isle-steppers', y_align: Clutter.ActorAlign.CENTER});
        for (const length of FRONT_LENGTHS)
            steppers.add_child(this._buildStepper(length));
        this._moreButton = this._buildRowButton('More', 'isle-stepper-name', 'isle-timer-more');
        this._moreButton.accessible_name = 'More timer settings';
        const chevron = new St.Icon({gicon: icon('isle-chevron-right-symbolic'), icon_size: iconSize(10), opacity: 178,
            y_align: Clutter.ActorAlign.CENTER});
        this._moreButton.child.add_child(chevron);
        // Bundled icons are white pictures, which take no colour: brighter under the pointer by their opacity.
        this._moreButton.connect('notify::hover', () => (chevron.opacity = this._moreButton.hover ? 255 : 178));
        this._moreButton.connect('clicked', () => this._showMore(true));
        steppers.add_child(this._moreButton);
        front.add_child(steppers);
        this._steppers = steppers;
        front.add_child(new St.Widget({x_expand: true}));

        // Reset only once started; then Start, Pause or Resume.
        const controls = new St.BoxLayout({style_class: 'isle-timer-controls', x_expand: true,
            x_align: Clutter.ActorAlign.END, y_align: Clutter.ActorAlign.CENTER});
        this._reset = iconButton('isle-reset', 'isle-button-round',
            () => this.daemon.call('pomodoro', 'Stop'), {size: 14, accessibleName: 'Reset the timer'});
        this._reset.y_align = Clutter.ActorAlign.CENTER;
        controls.add_child(this._reset);
        const pill = new St.BoxLayout({style_class: 'isle-start-pill-box'});
        this._playIcon = new St.Icon({gicon: icon('isle-play-symbolic'), icon_size: iconSize(13), y_align: Clutter.ActorAlign.CENTER});
        this._playLabel = label('Start', 'isle-start-pill-label');
        pill.add_child(this._playIcon);
        pill.add_child(this._playLabel);
        this._play = new St.Button({style_class: 'isle-start-pill', child: pill, can_focus: true, accessible_name: 'Start or pause'});
        this._play.connect('clicked', () => this._toggle());
        controls.add_child(this._play);
        const slot = new St.Widget({layout_manager: new Clutter.BinLayout()});
        onUiScale(slot, scale => {
            slot.width = CONTROLS_WIDTH * scale;
            if (this.mapped)
                this._centreSteppers();
        });
        slot.add_child(controls);
        front.add_child(slot);
        this._slot = slot;
        return front;
    }

    /** Every length and what starts on its own, in two columns between the ring and ✓ (Done), which hangs under the
     * header's gear as every page's last button does. */
    _buildMore() {
        const side = new St.BoxLayout({x_expand: true, visible: false});
        side.add_child(new St.Widget({x_expand: true}));
        const columns = new St.BoxLayout({style_class: 'isle-timer-columns', y_align: Clutter.ActorAlign.CENTER});
        const lengths = new St.BoxLayout({...VERTICAL, style_class: 'isle-steppers'});
        for (const length of LENGTHS.slice(0, 3))
            lengths.add_child(this._buildStepper(length, {wide: true}));
        const rest = new St.BoxLayout({...VERTICAL, style_class: 'isle-steppers'});
        rest.add_child(this._buildStepper(LENGTHS[3], {wide: true}));
        for (const one of SWITCHES)
            rest.add_child(this._buildSwitch(one));
        columns.add_child(lengths);
        columns.add_child(rest);
        side.add_child(columns);
        side.add_child(new St.Widget({x_expand: true}));
        this._done = iconButton('isle-check-symbolic', 'isle-button-round isle-timer-done', () => this._showMore(false),
            {size: 14, accessibleName: 'Done'});
        underGear(this._done);
        side.add_child(this._done);
        return side;
    }

    /** A row that is a button as a whole, as tall as a stepper, `name` at its left: "More", or a switch. */
    _buildRowButton(name, nameClass, styleClass) {
        const box = new St.BoxLayout({style_class: 'isle-timer-row-box', x_expand: true});
        box.add_child(label(name, nameClass, {x_expand: true}));
        return new St.Button({style_class: `isle-stepper isle-timer-row ${styleClass}`, child: box, can_focus: true,
            x_expand: true});
    }

    /** "Work  25  −  +": a length to type, and buttons one down or up; `wide` with room for "Long break". */
    _buildStepper(length, {wide = false} = {}) {
        const row = new St.BoxLayout({style_class: 'isle-stepper'});
        if (length.held)
            this._heldRows.push(row);
        row.add_child(label(length.label, wide ? 'isle-stepper-name isle-stepper-name-wide' : 'isle-stepper-name'));
        // The number is a field: click it, type a number, Enter or a click away keeps it. The buttons still step
        // one, which stays quicker for a small change.
        const value = new St.Entry({
            style_class: 'isle-stepper-value isle-stepper-entry',
            text: '',
            can_focus: true,
            y_align: Clutter.ActorAlign.CENTER,
            accessible_name: length.field,
        });
        this._fields.push({length, entry: value});
        const text = value.clutter_text;
        text.x_align = Clutter.ActorAlign.END;
        // Editable only while typed in: drawn editable with no input method on it, the caret ClutterText
        // places for one logs Clutter criticals. Shifted as editable lays it out (CARET_ROOM in from the end).
        const setEditable = editable => {
            text.editable = editable;
            text.translation_x = editable ? 0 : CARET_ROOM / text.get_resource_scale() - 2 * CARET_ROOM;
            // Its width changes with it (the room), which ClutterText leaves to the next layout.
            text.queue_relayout();
        };
        setEditable(false);
        text.connect('resource-scale-changed', () => setEditable(text.editable));
        // A click on it, beside the digits too, takes the keyboard (see the controller's `_onFieldPress`).
        // All of it, so typing replaces it: after the click, which puts the cursor where it lands.
        text.connect('key-focus-in', () => {
            setEditable(!this._held(length));
            this.later('select-length', 0, () => {
                if (text.has_key_focus())
                    text.set_selection(0, -1);
            });
        });
        text.connect('activate', () => {
            this._saveValue(length, value);
            this._giveKeyboardBack();
        });
        // Clicking elsewhere keeps the typed number, as renaming a reminder does.
        text.connect('key-focus-out', () => {
            this._saveValue(length, value);
            setEditable(false);
        });
        text.connect('key-press-event', (_text, event) => {
            if (event.get_key_symbol() !== Clutter.KEY_Escape)
                return Clutter.EVENT_PROPAGATE;
            this._showValue(length, value);
            this._giveKeyboardBack();
            return Clutter.EVENT_STOP;
        });
        // Digits only, at most those of the largest length (three): letters never reach isled.
        text.connect('text-changed', () => {
            if (!text.has_key_focus())
                return;
            const digits = text.text.replace(/\D/g, '').slice(0, 3);
            if (digits !== text.text) {
                text.set_text(digits);
                text.set_cursor_position(-1);
            }
        });
        row.add_child(value);
        for (const [glyph, step, accessibleName] of [['isle-minus-symbolic', -1, length.less],
            ['isle-plus-symbolic', 1, length.more]]) {
            const button = iconButton(glyph, 'isle-button-flat isle-stepper-button',
                () => this._step(length, step), {size: 12, accessibleName});
            row.add_child(button);
            this._buttons.push({length, step, button});
        }
        return row;
    }

    /** "Auto-start breaks  ⬤": a switch, its whole row pressed to flip it. */
    _buildSwitch({key, label: name}) {
        const button = this._buildRowButton(name, 'isle-timer-switch-name', 'isle-timer-switch');
        button.set({toggle_mode: true, accessible_name: name});
        const track = new St.Widget({style_class: 'isle-switch', layout_manager: new Clutter.BinLayout(),
            y_align: Clutter.ActorAlign.CENTER});
        // Expanding, so the track lays it at its start (a child that doesn't expand is centred, whatever its align):
        // off, the knob rests at the left end; on, it has travelled to the right one.
        const knob = new St.Widget({style_class: 'isle-switch-knob', x_expand: true, x_align: Clutter.ActorAlign.START,
            y_align: Clutter.ActorAlign.CENTER});
        track.add_child(knob);
        button.child.add_child(track);
        // The knob slides as the track turns green (the row's :checked); straight there while out of sight.
        const place = () => {
            const x = button.checked ? px(KNOB_TRAVEL) : 0;
            if (knob.mapped)
                knob.ease({translation_x: x, duration: KNOB_MS, mode: Clutter.AnimationMode.EASE_IN_OUT_QUAD});
            else
                knob.translation_x = x;
        };
        button.connect('notify::checked', place);
        onUiScale(knob, place);
        // Toggled already as the click arrives.
        button.connect('clicked', () => this._setConfig(key, button.checked));
        this._switches.set(key, button);
        return button;
    }

    /** What isled holds, or the changes it hasn't answered yet. */
    _config() {
        return this._asked ?? this.daemon.state.pomodoroConfig;
    }

    /** Whether `length` holds still now (from Start until Reset). */
    _held(length) {
        return heldNow(length, this._phaseNow);
    }

    /** One − or + click, kept within the length's limits. */
    _step(length, step) {
        const config = this._config();
        if (this._held(length) || !config)
            return;
        this._setNumber(length, stepped(length, config[length.key], step));
    }

    /** Keeps a typed number, within its limits. */
    _saveValue(length, value) {
        const typed = this._held(length) ? null : typedMinutes(value.text, length.min, length.max);
        if (typed === null) {
            this._showValue(length, value);
            return;
        }
        this._setNumber(length, typed);
    }

    /** A number from this page, as isled will hold it; its fields on both sides show it at once. */
    _setNumber(length, number) {
        if (!this._config())
            return;
        for (const {length: other, entry} of this._fields) {
            if (other === length)
                entry.text = String(number);
        }
        this._setConfig(length.key, number);
    }

    /** Asks isled to keep `value` for `key`, counted from what was last asked: changes faster than isled answers each
     * count. Without isled's config yet, nothing is asked and the page shows what it has. */
    _setConfig(key, value) {
        const config = this._config();
        if (!config) {
            this._syncConfig();
            return;
        }
        if (config[key] === value)
            return;
        this._asked = {...config, [key]: value};
        this.daemon.call('pomodoro', 'SetConfig', JSON.stringify(this._asked));
        this._syncSteps();
    }

    /** The number isled holds, or the change it hasn't answered yet. */
    _showValue(length, value) {
        const shown = this._config()?.[length.key];
        value.text = shown !== undefined ? String(shown) : '–';
    }

    /** Ends typing: the keyboard goes back to the island, or to the page's next field. */
    _giveKeyboardBack() {
        global.stage.set_key_focus(null);
        this.emit('request-keyboard', false);
    }

    /** Ends any typing in the fields `which` picks, with isled's number back in the field. */
    _cancelTyping(which = () => true) {
        for (const {length, entry} of this._fields) {
            if (!which(length) || !entry.clutter_text.has_key_focus())
                continue;
            this._showValue(length, entry);
            this._giveKeyboardBack();
        }
    }

    /** Keeps what is being typed, as a click elsewhere does; whether anything was. */
    _settleTyping() {
        let saved = false;
        for (const {length, entry} of this._fields) {
            if (!entry.clutter_text.has_key_focus())
                continue;
            this._saveValue(length, entry);
            this._giveKeyboardBack();
            saved = true;
        }
        return saved;
    }

    /** From Start until Reset a phase's length holds still and takes no clicks, keys or focus: each reads on in grey
     * (`.isle-stepper-locked`, not faded), its − / + dimmed. Only on a change: this runs every tick. */
    _syncLock(locked) {
        if (locked === this._locked)
            return;
        this._locked = locked;
        if (locked)
            this._cancelTyping(length => length.held);
        for (const row of this._heldRows) {
            if (locked)
                row.add_style_class_name('isle-stepper-locked');
            else
                row.remove_style_class_name('isle-stepper-locked');
        }
        // The field's text takes clicks of its own; it is editable only while typed in.
        for (const {length, entry} of this._fields) {
            if (length.held)
                entry.reactive = entry.can_focus = entry.clutter_text.reactive = !locked;
        }
        this._syncSteps();
    }

    /** Each − and + dimmed where it would change nothing (at a limit) or while its length holds still. One that has
     * the keys keeps them: pressed again it does nothing, where handing them to the other would count back. */
    _syncSteps() {
        const config = this._config();
        for (const {length, step, button} of this._buttons) {
            const enabled = !this._held(length) && canStep(length, config?.[length.key], step);
            if (button._isleDisabled !== !enabled)
                setEnabled(button, enabled);
        }
    }

    /** Fields, steppers and switches show isled's config, or the changes it hasn't answered yet. */
    _syncConfig() {
        const config = this.daemon.state.pomodoroConfig;
        // isled has caught up with the changes (or another came): its config holds again.
        if (this._asked && (!config || Object.keys(this._asked).every(key => config[key] === this._asked[key])))
            this._asked = null;
        for (const {length, entry} of this._fields) {
            // Not while a number is being typed: its field is the user's until they leave it.
            if (entry.clutter_text.has_key_focus())
                continue;
            this._showValue(length, entry);
        }
        const shown = this._config();
        for (const [key, button] of this._switches) {
            const on = Boolean(shown?.[key]);
            if (button.checked !== on)
                button.checked = on;
        }
        this._syncSteps();
    }

    /** "More": every length and the switches in the steppers' and Start's place; ✓ puts them back. A number being
     * typed is kept. Turned over from the keyboard, the keys go to the button in the other's place (✓, or "More"),
     * so the same key turns it back. */
    _showMore(more) {
        if (more === this._more)
            return;
        const fromKeys = (more ? this._moreButton : this._done).has_key_focus();
        this._settleTyping();
        this._more = more;
        this._front.visible = !more;
        this._moreSide.visible = more;
        if (fromKeys)
            (more ? this._done : this._moreButton).grab_key_focus();
    }

    /** Only once a session has started. */
    get relevant() {
        const state = this.daemon.state.pomodoro;
        return Boolean(state && state.phase !== 'idle');
    }

    /** Start, Pause or Resume. */
    _toggle() {
        // A length half typed is dropped, not started with.
        this._cancelTyping();
        const state = this.daemon.state.pomodoro;
        this.daemon.call('pomodoro', state?.running ? 'Pause' : 'Start');
    }

    /** Ring, time, phase and buttons from isled's timer state. */
    _update() {
        const state = this.daemon.state.pomodoro ?? DEFAULT_STATE;
        const idle = state.phase === 'idle';
        const remaining = remainingMs(state);

        this._ring.color = timerColor(state.phase);
        this._ring.progress = idle ? 0 : 1 - remaining / state.duration_ms;
        this._time.text = Format.duration(remaining);
        this._phase.text = PHASES[state.phase] ?? 'Focus';
        this._playIcon.gicon = icon(state.running ? 'isle-pause-symbolic' : 'isle-play-symbolic');
        this._playLabel.text = state.running ? 'Pause' : idle ? 'Start' : 'Resume';
        this._reset.visible = !idle;
        this._phaseNow = state.phase;
        this._syncLock(!idle);
        this._scheduleTick(state);
    }

    /** Re-renders just after the displayed second changes. */
    _scheduleTick(state) {
        if (!this.active || !state.running)
            return;
        const remaining = remainingMs(state);
        // At zero, isled's PhaseFinished brings the next state.
        if (remaining <= 0)
            return;
        this.later('tick', (remaining % 1000) + 15, () => this._update());
    }

    /** Settings → Size: the ring as much larger as the page is taller. */
    onPageHeight(height) {
        this._ring.resize(Math.round(RING_SIZE * height / PAGE_HEIGHT / 2) * 2);
    }

    /** The time may be stale after a while off screen. */
    onActivate() {
        this._update();
        this._syncConfig();
        this._centreSteppers();
    }

    /** Midway between the ring and Start, measured as "Start" whatever the button says now: the same shift
     * idle, running or paused, so nothing moves as Reset and Pause take the room on the right. */
    _centreSteppers() {
        const text = this._playLabel.clutter_text;
        const [, button] = this._play.get_preferred_width(-1);
        const [shown] = text.create_pango_layout(text.text).get_pixel_size();
        const [start] = text.create_pango_layout('Start').get_pixel_size();
        const shift = Math.round((this._slot.width - (button - shown + start)) / 2);
        if (this._steppers.translation_x !== shift)
            this._steppers.translation_x = shift;
    }

    /** Forgets unanswered changes, settles a number still being typed, and turns back to the ring and Start: the
     * other side is for one visit. */
    onDeactivate() {
        // A change isled refused, or one from elsewhere meanwhile: what it holds shows next time. A number just typed
        // stays shown until isled answers it.
        if (!this._settleTyping())
            this._asked = null;
        this._syncConfig();
        this._showMore(false);
    }
});
