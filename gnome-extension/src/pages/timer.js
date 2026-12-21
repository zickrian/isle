// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {timerColor} from '../compact.js';
import {VERTICAL, iconSize, onUiScale, px} from '../compat.js';
import * as Format from '../format.js';
import {LENGTHS, PRESETS, SWITCHES, canStep, heldNow, presetName, presetOf, roundNote, roundOf, stepped,
    typedMinutes} from '../timerRules.js';
import {Ring, icon, iconButton, label, setEnabled} from '../widgets.js';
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
/** "More" has a row more than the page's height holds: the page is this much taller while it is open (CSS px). */
const MORE_EXTRA = 16;
/** Shown until isled reports the timer: a fresh 25-minute focus session. */
export const DEFAULT_STATE = {phase: 'idle', running: false, remaining_ms: 25 * 60000, duration_ms: 25 * 60000, today_sessions: 0};
/** ClutterText's room either side of an editable line (its TEXT_PADDING), in device pixels. */
const CARET_ROOM = 2;
/** A switch's knob travels this far from off to on (CSS px): its 30 px track less the 14 px knob and 2 px each side. */
const KNOB_TRAVEL = 12;
const KNOB_MS = 150;

// The Timer page: a ring with the time left, and beside it the round, what it holds, and Reset, Start and More in a
// row. "More" takes the whole page: the presets, every length, and what starts on its own; Back or Done turns it back.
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

        // A ring lit for the time left, running down as the phase runs; the time and the phase inside.
        const inside = new St.BoxLayout({...VERTICAL, y_align: Clutter.ActorAlign.CENTER});
        this._time = label('25:00', 'isle-timer-time', {x_align: Clutter.ActorAlign.CENTER});
        this._phase = label('Focus', 'isle-timer-phase', {x_align: Clutter.ActorAlign.CENTER});
        inside.add_child(this._time);
        inside.add_child(this._phase);
        this._ring = new Ring({size: RING_SIZE, lineWidth: 5, trackOpacity: 0.14, child: inside});
        this._ring.y_align = Clutter.ActorAlign.CENTER;
        this.add_child(this._ring);

        // Each length's field ({length, entry}), its − and + ({length, step, button}), the rows of the lengths a
        // session holds still, the presets' buttons, and the switches by their key.
        this._fields = [];
        this._presets = [];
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

    /** The round and its dots, a line on what it holds, then Reset, Start (Pause, Resume) and More, each as wide. */
    _buildFront() {
        const front = new St.BoxLayout({...VERTICAL, style_class: 'isle-timer-front', x_expand: true,
            y_align: Clutter.ActorAlign.CENTER});
        const head = new St.BoxLayout({style_class: 'isle-timer-round-row'});
        this._round = label('', 'isle-timer-round', {y_align: Clutter.ActorAlign.CENTER});
        this._dots = new St.BoxLayout({style_class: 'isle-timer-dots', y_align: Clutter.ActorAlign.CENTER});
        head.add_child(this._round);
        head.add_child(this._dots);
        this._note = label('', 'isle-timer-note');
        front.add_child(head);
        front.add_child(this._note);

        const controls = new St.BoxLayout({style_class: 'isle-timer-controls', x_expand: true});
        controls.layout_manager.homogeneous = true;
        // Reset is there before a session too, dimmed: nothing moves as one starts.
        this._reset = this._buildControl('Reset', 'isle-reset', () => this.daemon.call('pomodoro', 'Stop'));
        this._reset.button.accessible_name = 'Reset the timer';
        this._play = this._buildControl('Start', 'isle-play-symbolic', () => this._toggle(), 'isle-timer-go');
        this._play.button.accessible_name = 'Start or pause';
        this._moreButton = this._buildControl('More', null, () => this._showMore(true)).button;
        this._moreButton.accessible_name = 'More timer settings';
        for (const button of [this._reset.button, this._play.button, this._moreButton])
            controls.add_child(button);
        front.add_child(controls);
        return front;
    }

    /** One of the row's buttons: `caption`, after `iconName`'s sign when it has one; {button, sign, text}. */
    _buildControl(caption, iconName, onClick, styleClass = '') {
        const box = new St.BoxLayout({style_class: 'isle-start-pill-box', x_align: Clutter.ActorAlign.CENTER});
        const sign = iconName
            ? new St.Icon({gicon: icon(iconName), icon_size: iconSize(13), y_align: Clutter.ActorAlign.CENTER})
            : null;
        const text = label(caption, 'isle-start-pill-label', {y_align: Clutter.ActorAlign.CENTER});
        if (sign)
            box.add_child(sign);
        box.add_child(text);
        const button = new St.Button({style_class: `isle-start-pill ${styleClass}`.trim(), child: box, can_focus: true,
            x_expand: true});
        button.connect('clicked', () => onClick());
        return {button, sign, text};
    }

    /** Back, "More" and Done; the presets, one tap each; then every length and what starts on its own, in two
     * columns. Over the whole page: the ring is put away meanwhile. */
    _buildMore() {
        const side = new St.BoxLayout({...VERTICAL, style_class: 'isle-timer-more-side', x_expand: true, visible: false});
        const bar = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true});
        bar.add_child(label('More', 'isle-timer-more-title', {x_expand: true, x_align: Clutter.ActorAlign.CENTER,
            y_align: Clutter.ActorAlign.CENTER}));
        const ends = new St.BoxLayout({x_expand: true});
        this._back = this._buildSmall('Back', () => this._showMore(false));
        this._done = this._buildSmall('Done', () => this._showMore(false));
        ends.add_child(this._back);
        ends.add_child(new St.Widget({x_expand: true}));
        ends.add_child(this._done);
        bar.add_child(ends);
        side.add_child(bar);

        const presets = new St.BoxLayout({style_class: 'isle-timer-presets', x_expand: true});
        presets.layout_manager.homogeneous = true;
        PRESETS.forEach((preset, index) => {
            const button = this._buildSmall(presetName(preset), () => this._setPreset(preset), 'isle-timer-preset');
            button.accessible_name = `${preset.focus_minutes} minutes of work, ${preset.short_break_minutes} of break`;
            this._presets[index] = button;
            presets.add_child(button);
        });
        // Custom: any other pair, typed or stepped below; pressed, it hands the keys to Work's field.
        this._custom = this._buildSmall('Custom', () => this._fields[0].entry.clutter_text.grab_key_focus(), 'isle-timer-preset');
        presets.add_child(this._custom);
        side.add_child(presets);

        const columns = new St.BoxLayout({style_class: 'isle-timer-columns', x_expand: true});
        columns.layout_manager.homogeneous = true;
        const left = new St.BoxLayout({...VERTICAL, style_class: 'isle-steppers', x_expand: true});
        const right = new St.BoxLayout({...VERTICAL, style_class: 'isle-steppers', x_expand: true});
        // Row by row, left then right: Work and Break, Long break and Sessions, the two switches.
        LENGTHS.forEach((length, index) => (index % 2 ? right : left).add_child(this._buildStepper(length)));
        SWITCHES.forEach((one, index) => (index % 2 ? right : left).add_child(this._buildSwitch(one)));
        columns.add_child(left);
        columns.add_child(right);
        side.add_child(columns);
        return side;
    }

    /** A small pill with `caption`: Back, Done, a preset. */
    _buildSmall(caption, onClick, styleClass = '') {
        const button = new St.Button({style_class: `isle-pill isle-pill-small isle-timer-small ${styleClass}`.trim(),
            label: caption, can_focus: true, x_expand: Boolean(styleClass)});
        button.connect('clicked', () => onClick());
        return button;
    }

    /** A row that is a button as a whole, as tall as a stepper, `name` at its left: "More", or a switch. */
    _buildRowButton(name, nameClass, styleClass) {
        const box = new St.BoxLayout({style_class: 'isle-timer-row-box', x_expand: true});
        box.add_child(label(name, nameClass, {x_expand: true}));
        return new St.Button({style_class: `isle-stepper isle-timer-row ${styleClass}`, child: box, can_focus: true,
            x_expand: true});
    }

    /** "Work  25  −  +": a length to type, and buttons one down or up. */
    _buildStepper(length) {
        const row = new St.BoxLayout({style_class: 'isle-stepper', x_expand: true});
        if (length.held)
            this._heldRows.push(row);
        row.add_child(label(length.label, 'isle-stepper-name', {x_expand: true}));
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
        button.connect('clicked', () => this._setConfig({[key]: button.checked}));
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

    /** A number from this page, as isled will hold it; its field shows it at once. */
    _setNumber(length, number) {
        if (!this._config())
            return;
        this._setConfig({[length.key]: number});
    }

    /** A preset's work and break, in one change; not while a session holds them still. */
    _setPreset(preset) {
        if (this._locked)
            return;
        this._cancelTyping();
        this._setConfig(preset);
    }

    /** Asks isled to keep `changes` (values by key), counted from what was last asked: changes faster than isled
     * answers each count. Without isled's config yet, nothing is asked and the page shows what it has. */
    _setConfig(changes) {
        const config = this._config();
        if (config && Object.keys(changes).every(key => config[key] === changes[key]))
            return;
        if (config) {
            this._asked = {...config, ...changes};
            this.daemon.call('pomodoro', 'SetConfig', JSON.stringify(this._asked));
        }
        this._showConfig();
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
        this._syncPresetLock();
        this._syncSteps();
    }

    /** While a session holds the lengths still no preset takes a click: the others dim, the one picked reads on
     * as it is, so what is running shows. */
    _syncPresetLock() {
        for (const button of [...this._presets, this._custom]) {
            const picked = button.has_style_pseudo_class('checked');
            setEnabled(button, !this._locked || picked);
            if (this._locked && picked)
                button.reactive = button.can_focus = false;
        }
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
        this._showConfig();
    }

    /** Shows the config as it is asked for or held: the fields, the switches, the preset picked, the front's line. */
    _showConfig() {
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
        const picked = shown ? presetOf(shown) : null;
        [...this._presets, this._custom].forEach((button, index) => {
            if (picked === (index < PRESETS.length ? index : -1))
                button.add_style_pseudo_class('checked');
            else
                button.remove_style_pseudo_class('checked');
        });
        this._syncPresetLock();
        this._syncSteps();
        this._syncNote();
    }

    /** "More": the presets, every length and the switches over the whole page, which grows a row for them; Back or
     * Done puts the ring and Start back. A number being typed is kept. */
    _showMore(more) {
        if (more === this._more)
            return;
        const leaving = [this._moreButton, this._back, this._done].find(button => button.has_key_focus());
        this._settleTyping();
        this._more = more;
        this._ring.visible = !more;
        this._front.visible = !more;
        this._moreSide.visible = more;
        this.emit('extra-height-changed');
        if (leaving)
            (more ? this._done : this._moreButton).grab_key_focus();
    }

    /** "More" is a row taller than the page. */
    get extraHeight() {
        return this._more ? MORE_EXTRA : 0;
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

    /** The theme changed (the island asks, see its `refreshTheme`): the ring takes that look's colour. */
    syncTheme() {
        this._dotsKey = null;
        this._update();
    }

    /** Ring, time, phase and buttons from isled's timer state. */
    _update() {
        const state = this.daemon.state.pomodoro ?? DEFAULT_STATE;
        const idle = state.phase === 'idle';
        const remaining = remainingMs(state);

        this._ring.color = timerColor(state.phase);
        this._ring.progress = idle ? 0 : remaining / state.duration_ms;
        this._time.text = Format.duration(remaining);
        this._phase.text = PHASES[state.phase] ?? 'Focus';
        this._play.sign.gicon = icon(state.running ? 'isle-pause-symbolic' : 'isle-play-symbolic');
        this._play.text.text = state.running ? 'Pause' : idle ? 'Start' : 'Resume';
        // Start takes the ring's colour: green on a break.
        if (state.phase === 'short_break' || state.phase === 'long_break')
            this._play.button.add_style_class_name('break');
        else
            this._play.button.remove_style_class_name('break');
        if (this._reset.button._isleDisabled !== idle)
            setEnabled(this._reset.button, !idle);
        this._phaseNow = state.phase;
        this._syncLock(!idle);
        this._syncRound(state);
        this._syncNote();
        this._scheduleTick(state);
    }

    /** "Round 2 of 4" and a dot a session: lit for one finished, a ring for the one under way, grey to come. Built
     * again only when they change: this runs every tick. */
    _syncRound(state) {
        const {total, done, working, now} = roundOf(state);
        const key = `${total}:${done}:${working}:${state.phase}`;
        if (key === this._dotsKey)
            return;
        this._dotsKey = key;
        this._round.text = `Round ${now} of ${total}`;
        this._dots.destroy_all_children();
        const [r, g, b] = timerColor(state.phase).map(c => Math.round(c * 255));
        for (let index = 0; index < total; index++) {
            const dot = new St.Widget({style_class: 'isle-timer-dot', y_align: Clutter.ActorAlign.CENTER});
            if (index < done)
                dot.style = `background-color: rgb(${r}, ${g}, ${b});`;
            else if (working && index === done)
                dot.set({style_class: 'isle-timer-dot now', style: `border-color: rgb(${r}, ${g}, ${b});`});
            this._dots.add_child(dot);
        }
    }

    /** The line under the round; the time a running phase ends moves only when it is paused, so it is told once. */
    _syncNote() {
        const state = this.daemon.state.pomodoro ?? DEFAULT_STATE;
        const endsAt = state.running
            ? Format.timeOfDay(Format.localDateTime(new Date(state.ends_at_ms)))
            : null;
        const note = roundNote(state, this._config(), endsAt);
        if (this._note.text !== note)
            this._note.text = note;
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
    }

    /** Forgets unanswered changes, settles a number still being typed, and turns back to the ring and Start: "More"
     * is for one visit. */
    onDeactivate() {
        // A change isled refused, or one from elsewhere meanwhile: what it holds shows next time. A number just typed
        // stays shown until isled answers it.
        if (!this._settleTyping())
            this._asked = null;
        this._syncConfig();
        this._showMore(false);
    }
});
