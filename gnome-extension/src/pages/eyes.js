// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {Choices} from '../choices.js';
import {VERTICAL, iconSize, onUiScale} from '../compat.js';
import {LONG_BREAKS, PAUSES, RHYTHMS, countText, lengthText, longBreakOf, minutesToMorning, nextPause, pageWords, rhythmOf,
    weekOf} from '../eyeRules.js';
import * as Format from '../format.js';
import * as Palette from '../palette.js';
import * as Theme from '../theme.js';
import {Ring, icon, iconButton, label, pressable, setEnabled} from '../widgets.js';
import {PAGE_HEIGHT} from '../expanded.js';
import {Page} from './page.js';

const RING_SIZE = 104;
/** The length "Not now" opens on. */
const PAUSE_MINUTES = 60;
/** The week's bars (CSS px): the fullest day's height, and the least a day with any shows. */
const BAR_HEIGHT = 68;
const BAR_WIDTH = 16;
const BAR_LEAST = 3;
const SETTINGS = ['eye-break-minutes', 'eye-break-seconds', 'eye-break-dim', 'eye-break-long', 'eye-break-long-every',
    'eye-break-long-minutes'];

/** The Eyes page: a ring with the time to the next break, and four buttons beside it. Not now, Insights and Set up each
 * take the whole page; Set up comes first, once. */
export const EyesPage = GObject.registerClass(
class EyesPage extends Page {
    /** `eyes` is the EyeBreaks that knows what holds a break. */
    _init(daemon, eyes, settings, {height}) {
        super._init(daemon, {style_class: 'isle-page isle-timer', layout_manager: new Clutter.BoxLayout(), height});
        this.name = 'eyes';
        this._eyes = eyes;
        this._settings = settings;
        this._step = 0;

        const inside = new St.BoxLayout({...VERTICAL, y_align: Clutter.ActorAlign.CENTER});
        this._time = label('', 'isle-timer-time', {x_align: Clutter.ActorAlign.CENTER});
        this._under = label('', 'isle-timer-phase', {x_align: Clutter.ActorAlign.CENTER});
        inside.add_child(this._time);
        inside.add_child(this._under);
        this._ring = new Ring({size: RING_SIZE, lineWidth: 5, trackOpacity: 0.14, child: inside});
        this.add_child(this._ring);
        this._front = this._buildFront();
        this.add_child(this._front);
        this._guide = this._buildGuide();
        this._later = this._buildLater();
        this._week = this._buildWeek();
        for (const view of [this._guide, this._later, this._week])
            this.add_child(view);

        this.watch(['eyeBreak'], () => this._update());
        this._eyesId = eyes.connect('changed', () => this._update());
        this._settingsIds = SETTINGS.map(key => settings.connect(`changed::${key}`, () => this._syncSettings()));
        this.connect('destroy', () => {
            this._gone = true;
            eyes.disconnect(this._eyesId);
            this._settingsIds.forEach(id => settings.disconnect(id));
        });
        this._syncSettings();
    }

    _buildFront() {
        const front = new St.BoxLayout({...VERTICAL, style_class: 'isle-timer-front', x_expand: true,
            y_align: Clutter.ActorAlign.CENTER});
        this._title = label('', 'isle-timer-round');
        this._note = label('', 'isle-timer-note');
        front.add_child(this._title);
        front.add_child(this._note);
        const controls = new St.BoxLayout({style_class: 'isle-timer-controls', x_expand: true});
        controls.layout_manager.homogeneous = true;
        this._pause = this._control('Not now', null, () => {
            if (this.daemon.state.eyeBreak?.phase === 'paused')
                this.daemon.call('eyeBreak', 'Pause', 0);
            else
                this._show(this._later);
        });
        this._rest = this._control('Rest now', 'isle-eye-symbolic', () => (this.daemon.state.eyeBreak?.phase === 'resting'
            ? this.daemon.call('eyeBreak', 'Skip') : this._restNow()), 'isle-timer-go break');
        const insights = this._control('Insights', null, () => this._show(this._week));
        const setUp = this._control('Set up', null, () => this._show(this._guide));
        for (const {button} of [this._rest, this._pause, insights, setUp])
            controls.add_child(button);
        front.add_child(controls);
        return front;
    }

    /** One of the row's buttons: {button, sign, text}, as the Timer page's. */
    _control(caption, iconName, onClick, styleClass = '') {
        const box = new St.BoxLayout({style_class: 'isle-start-pill-box', x_align: Clutter.ActorAlign.CENTER});
        const sign = iconName
            ? new St.Icon({gicon: icon(iconName), icon_size: iconSize(13), y_align: Clutter.ActorAlign.CENTER}) : null;
        const text = label(caption, 'isle-start-pill-label', {y_align: Clutter.ActorAlign.CENTER});
        if (sign)
            box.add_child(sign);
        box.add_child(text);
        const button = pressable(new St.Button({style_class: `isle-start-pill ${styleClass}`.trim(), child: box,
            can_focus: true, x_expand: true, accessible_name: caption}));
        button.connect('clicked', () => onClick());
        return {button, sign, text};
    }

    /** Four questions, one at a time: how often, a longer one, how it looks, and a try. */
    _buildGuide() {
        const guide = new St.BoxLayout({...VERTICAL, style_class: 'isle-eye-guide', x_expand: true,
            y_align: Clutter.ActorAlign.CENTER, visible: false});
        const head = new St.BoxLayout({x_expand: true});
        this._question = label('', 'isle-timer-round', {x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        this._dots = new St.BoxLayout({style_class: 'isle-timer-dots', y_align: Clutter.ActorAlign.CENTER});
        head.add_child(this._question);
        head.add_child(this._dots);
        guide.add_child(head);
        this._hint = label('', 'isle-timer-note');
        guide.add_child(this._hint);

        this._rhythms = this._choices(RHYTHMS.map(({name, note, every, rest}) => [`${name} · ${note}`, () => {
            this._settings.set_int('eye-break-minutes', every);
            this._settings.set_int('eye-break-seconds', rest);
        }]));
        this._longs = this._choices(LONG_BREAKS.map(({name, every, rest}) => [name, () => {
            this._settings.set_boolean('eye-break-long', every > 0);
            if (!every)
                return;
            this._settings.set_int('eye-break-long-every', every);
            this._settings.set_int('eye-break-long-minutes', rest);
        }]));
        this._looks = this._choices([
            ['On the island', () => this._settings.set_boolean('eye-break-dim', false)],
            ['Dim the screen too', () => this._settings.set_boolean('eye-break-dim', true)],
        ]);
        this._try = this._control('Try a break', 'isle-eye-symbolic', () => {
            this._settings.set_boolean('eye-breaks-set-up', true);
            this._restNow();
        }, 'isle-timer-go break').button;
        this._steps = [
            ['How often?', '20 seconds every 20 minutes is what optometrists suggest. Settings take any other.', this._rhythms],
            ['A longer one too?', 'Time to stand up. In field studies, 5 minutes every hour meant less eyestrain.', this._longs],
            ['How should a break look?', 'Nothing is locked either way: you can always work on.', this._looks],
            ['See how it feels', 'Look away until the ring runs out.', this._try],
        ];
        for (const [, , body] of this._steps)
            guide.add_child(body);

        const foot = new St.BoxLayout({style_class: 'isle-eye-guide-foot', x_expand: true});
        this._back = this._small('Back', () => this._goTo(this._step - 1));
        this._next = this._small('Next', () => this._step === this._steps.length - 1
            ? this._finishGuide() : this._goTo(this._step + 1));
        foot.add_child(this._back);
        foot.add_child(new St.Widget({x_expand: true}));
        foot.add_child(this._next);
        guide.add_child(foot);
        return guide;
    }

    /** A row of picks, each [caption, onPick]; its buttons are in `picks`. */
    _choices(items) {
        const choices = new Choices({litClass: 'isle-timer-preset-lit', rowClass: 'isle-timer-presets',
            groundClass: 'isle-pill isle-pill-small', homogeneous: true, x_expand: true});
        choices.picks = items.map(([caption, onPick]) => {
            const button = this._small(caption, onPick, 'isle-timer-preset');
            choices.add(button);
            return button;
        });
        return choices;
    }

    _small(caption, onClick, styleClass = '') {
        const button = pressable(new St.Button({style_class: `isle-pill isle-pill-small isle-timer-small ${styleClass}`.trim(),
            label: caption, can_focus: true, x_expand: Boolean(styleClass)}));
        button.connect('clicked', () => onClick());
        return button;
    }

    /** The break shows on the closed island. */
    _restNow() {
        this.daemon.call('eyeBreak', 'RestNow');
        this.emit('request-close');
    }

    /** How long without breaks: a length at a tap, or any with − and +, and when that ends. */
    _buildLater() {
        const view = this._view('Not now');
        view.add_child(label('No breaks for this long. Hours for every day are in Settings, as Quiet hours.', 'isle-timer-note'));
        this._lengths = this._choices(PAUSES.map(([length, name]) => [name, () =>
            this._setLength(length === 'morning' ? minutesToMorning(new Date()) : length, length)]));
        view.add_child(this._lengths);
        const foot = new St.BoxLayout({style_class: 'isle-eye-guide-foot', x_expand: true});
        const stepper = new St.BoxLayout({style_class: 'isle-stepper isle-eye-length'});
        this._length = label('', 'isle-eye-length-value', {x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        stepper.add_child(this._length);
        for (const [glyph, step, accessibleName] of [['isle-minus-symbolic', -1, 'Shorter'], ['isle-plus-symbolic', 1, 'Longer']]) {
            stepper.add_child(iconButton(glyph, 'isle-button-flat isle-stepper-button',
                () => this._setLength(nextPause(this._minutes, step)), {size: 12, accessibleName}));
        }
        foot.add_child(stepper);
        foot.add_child(new St.Widget({x_expand: true}));
        this._start = this._small('', () => {
            this.daemon.call('eyeBreak', 'Pause', this._minutes);
            this._show(null);
        });
        foot.add_child(this._start);
        view.add_child(foot);
        return view;
    }

    /** `pick`: the length of `PAUSES` it was chosen by, if one. */
    _setLength(minutes, pick = minutes) {
        this._minutes = minutes;
        this._lengths.choose(this._lengths.picks[PAUSES.findIndex(([length]) => length === pick)] ?? null);
        this._length.text = lengthText(minutes);
        const until = Format.timeOfDay(Format.localDateTime(new Date(Format.nowMs() + minutes * 60000)));
        this._start.label = `No breaks until ${until}`;
    }

    /** The last seven days: a bar a day, and the totals beside them. */
    _buildWeek() {
        const view = this._view('Last 7 days');
        this._weekBody = new St.BoxLayout({style_class: 'isle-eye-week', x_expand: true});
        view.add_child(this._weekBody);
        return view;
    }

    async _loadWeek() {
        const result = await this.daemon.call('eyeBreak', 'History');
        // The page may be gone, or turned, by now.
        if (!result || this._gone || !this._week.visible)
            return;
        this._weekBody.destroy_all_children();
        const week = weekOf(JSON.parse(result[0]));
        if (!week) {
            this._weekBody.add_child(label('Nothing yet. It fills in as you work.', 'isle-timer-note'));
            return;
        }
        const bars = new St.BoxLayout({style_class: 'isle-eye-bars'});
        for (const bar of week.bars)
            bars.add_child(this._buildDay(bar));
        this._weekBody.add_child(bars);
        const figures = new St.BoxLayout({...VERTICAL, style_class: 'isle-eye-figures', x_expand: true});
        for (const [name, value] of [
            ['Breaks taken', `${week.done} of ${week.offered}`],
            ['Breaks away from the computer', `${week.away}`],
            ['Put off', `${week.putOff}`],
            ['At the screen, a day', Format.hoursMinutes(week.screenMs)],
            ['Longest without a rest', Format.hoursMinutes(week.longestMs)],
        ]) {
            const row = new St.BoxLayout({x_expand: true});
            row.add_child(label(name, 'isle-eye-figure-name', {x_expand: true}));
            row.add_child(label(value, 'isle-eye-figure'));
            figures.add_child(row);
        }
        this._weekBody.add_child(figures);
    }

    _buildDay({date, rests, skipped, restShare, skippedShare}) {
        const day = GLib.DateTime.new_from_iso8601(`${date}T12:00:00`, GLib.TimeZone.new_local());
        const column = new St.BoxLayout({...VERTICAL, style_class: 'isle-eye-day',
            accessible_name: `${day.format('%A')}: ${rests} rests, ${skipped} skipped`});
        const track = new St.BoxLayout({...VERTICAL, x_align: Clutter.ActorAlign.CENTER, style_class: 'isle-eye-track'});
        track.add_child(new St.Widget({y_expand: true}));
        for (const [styleClass, share] of [['isle-eye-skipped', skippedShare], ['isle-eye-rested', restShare]]) {
            if (!share)
                continue;
            const part = new St.Widget({style_class: styleClass});
            onUiScale(part, scale => part.set_size(BAR_WIDTH * scale, Math.max(BAR_LEAST, Math.round(BAR_HEIGHT * share)) * scale));
            track.add_child(part);
        }
        onUiScale(track, scale => track.set_size(BAR_WIDTH * scale, (BAR_HEIGHT + 2) * scale));
        column.add_child(track);
        column.add_child(label(day.format('%a').slice(0, 2), 'isle-eye-weekday', {x_align: Clutter.ActorAlign.CENTER}));
        return column;
    }

    /** A view over the whole page, titled, with a way back. */
    _view(title) {
        const view = new St.BoxLayout({...VERTICAL, style_class: 'isle-eye-guide', x_expand: true,
            y_align: Clutter.ActorAlign.CENTER, visible: false});
        const head = new St.BoxLayout({x_expand: true});
        head.add_child(label(title, 'isle-timer-round', {x_expand: true, y_align: Clutter.ActorAlign.CENTER}));
        head.add_child(this._small('Back', () => this._show(null)));
        view.add_child(head);
        return view;
    }

    /** Turns the page to `view`, or to its front for null. */
    _show(view) {
        this._ring.visible = this._front.visible = !view;
        for (const other of [this._guide, this._later, this._week])
            other.visible = other === view;
        this._update();
        if (view === this._guide)
            this._goTo(0);
        else if (view === this._later)
            this._setLength(PAUSE_MINUTES);
        else if (view === this._week)
            this._loadWeek();
    }

    _finishGuide() {
        this._settings.set_boolean('eye-breaks-set-up', true);
        this._show(null);
    }

    _goTo(step) {
        this._step = step;
        const last = this._steps.length - 1;
        const [question, hint] = this._steps[step];
        this._question.text = question;
        this._hint.text = hint;
        this._steps.forEach(([, , body], index) => (body.visible = index === step));
        this._next.label = step === last ? 'Done' : 'Next';
        setEnabled(this._back, step > 0);
        this._dots.destroy_all_children();
        this._dots.accessible_name = `Step ${step + 1} of ${last + 1}`;
        for (let index = 0; index <= last; index++) {
            const dot = new St.Widget({style_class: 'isle-timer-dot', y_align: Clutter.ActorAlign.CENTER});
            if (index === step)
                dot.style = 'background-color: #ffffff;';
            this._dots.add_child(dot);
        }
    }

    _syncSettings() {
        const picked = rhythmOf(this._settings.get_int('eye-break-minutes'), this._settings.get_int('eye-break-seconds'));
        this._rhythms.choose(this._rhythms.picks[picked] ?? null);
        const long = longBreakOf(this._settings.get_boolean('eye-break-long'), this._settings.get_int('eye-break-long-every'),
            this._settings.get_int('eye-break-long-minutes'));
        this._longs.choose(this._longs.picks[long] ?? null);
        this._looks.choose(this._looks.picks[this._settings.get_boolean('eye-break-dim') ? 1 : 0]);
        this._update();
    }

    _update() {
        const state = this.daemon.state.eyeBreak;
        const phase = state?.phase ?? 'off';
        const left = state?.ends_at_ms ? Math.max(0, state.ends_at_ms - Format.nowMs()) : 0;
        const counts = phase === 'working' || phase === 'resting';
        const at = state?.ends_at_ms ? Format.timeOfDay(Format.localDateTime(new Date(state.ends_at_ms))) : '';
        const [title, note] = pageWords(state, this._eyes.reason, {
            every: this._settings.get_int('eye-break-minutes'),
            rest: this._settings.get_int('eye-break-seconds'),
            at,
        });
        this._title.text = title;
        this._note.text = note;
        this._ring.color = Theme.semantic(Palette.GREEN);
        this._ring.progress = counts && state.duration_ms ? left / state.duration_ms : 0;
        this._time.text = phase === 'working' ? Format.duration(left) : phase === 'resting' ? countText(left) : '–';
        this._under.text = {resting: 'Resting', due: 'Break due', paused: 'Paused'}[phase] ?? 'To next';
        this._pause.text.text = this._pause.button.accessible_name = phase === 'paused' ? 'Resume' : 'Not now';
        this._rest.text.text = this._rest.button.accessible_name = phase === 'resting' ? 'Skip' : 'Rest now';
        // Only while the clock is what shows.
        if (this.active && this._front.visible && counts && left > 0)
            this.later('tick', left % 1000 + 15, () => this._update());
        else
            this.cancel('tick');
    }

    onPageHeight(height) {
        this._ring.resize(Math.round(RING_SIZE * height / PAGE_HEIGHT / 2) * 2);
    }

    /** Set up first, once. */
    onActivate() {
        this._show(this._settings.get_boolean('eye-breaks-set-up') ? null : this._guide);
    }
});
