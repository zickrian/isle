// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {VERTICAL, iconSize} from '../compat.js';
import * as Format from '../format.js';
import {allows, drawn, dueLabel, holds, isTracked, layoutOf, LOCAL, mayChange, outOfReach,
    shownTasks, spentNow, stateWord, withPending} from '../taskRules.js';
import {Reorder} from '../reorder.js';
import {TaskStore} from '../taskStore.js';
import {Lines, icon, iconButton, label, listDot, pillButton, pressable, scrollSideways, setEnabled, underGear, walkByKeys, wrapLines} from '../widgets.js';
import {Page} from './page.js';
import {DayPicker, ListPicker, dayWords, pickerChip} from './taskPickers.js';

/** How long the dot takes to pop into the ring. */
const TICK_MS = 200;
/** A ticked reminder stays this long, struck through, so a second tap can undo it. */
const LINGER_MS = 900;
/** How long it takes to fade and fold away. */
const LEAVE_MS = 260;
/** The strike drawn across the title, and a new reminder opening its row. */
const STRIKE_MS = 180;
const ARRIVE_MS = 220;
/** A reminder's title holds at most this many characters, one of this computer's or an online list's: isled refuses a
 * longer one (todo.rs and tasks.rs `MAX_TITLE`). */
const MAX_TITLE = {local: 200, online: 500};
/** Why a change was refused, or what a second press would do, stays this long. */
const REFUSED_MS = 6000;

/** A picker comes over the page in this long. */
const PICKER_MS = 120;
/** How much of a button that can't be used now shows (0 to 255). */
const FAINT = 90;

/** A second press of ▶ or ■ sooner than this is a double click's. */
const DOUBLE_CLICK_MS = 500;

/** Calls `callback(hovered)` as the pointer comes onto `actor` or leaves it, as St's `hover` would, but
 * without the :hover restyle of all inside it (for rows with no :hover style). */
export function onHover(actor, callback) {
    let hovered = false;
    const set = value => {
        if (value === hovered)
            return;
        hovered = value;
        callback(value);
    };
    actor.connect('enter-event', () => {
        set(true);
        return Clutter.EVENT_PROPAGATE;
    });
    actor.connect('leave-event', (_actor, event) => {
        const related = event.get_related();
        if (!related || !actor.contains(related))
            set(false);
        return Clutter.EVENT_PROPAGATE;
    });
    actor.connect('notify::mapped', () => {
        if (!actor.mapped)
            set(false);
    });
}

/** A reminder's row, never shorter than it wants: the list's scroll view lays rows out at their minimum
 * height, and a box takes a wrapped title's minimum as one line. */
const ReminderRow = GObject.registerClass(
class ReminderRow extends St.BoxLayout {
    /** Natural height as the minimum too. */
    vfunc_get_preferred_height(forWidth) {
        const [, natural] = super.vfunc_get_preferred_height(forWidth);
        return [natural, natural];
    }

    /** Shorter only while opening or folding: its contents keep their full height, cut below. Squeezed,
     * St would draw the ring at that size and keep it, blurred, once the row is whole. */
    vfunc_allocate(box) {
        const [, natural] = super.vfunc_get_preferred_height(box.get_width());
        if (box.get_height() >= natural) {
            super.vfunc_allocate(box);
            return;
        }
        const full = box.copy();
        full.y2 = box.y1 + natural;
        super.vfunc_allocate(full);
        this.set_allocation(box);
    }
});

/** When a task is due, its time as the clock shows times (see `dueLabel`). */
function dueText(due, today) {
    return dueLabel(due, today, time => Format.timeOfDay(GLib.DateTime.new_local(2000, 1, 1, ...time.split(':').map(Number), 0)));
}

/** Fills `actor`, the row or card of `task`, with its list's colour, faint, while it is the one being timed. */
function markTimed(actor, task) {
    if (!isTracked(task))
        return;
    const [red, green, blue] = [1, 3, 5].map(at => parseInt(task.group.color.slice(at, at + 2), 16));
    actor.add_style_class_name('timed');
    actor.style = `background-color: rgba(${red}, ${green}, ${blue}, 0.32);`;
}

// This computer's reminders and, once turned on, the online lists' tasks.
export const TasksPage = GObject.registerClass(
class TasksPage extends Page {
    /** `height` is the expanded island's page height. */
    _init(daemon, settings, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-reminders',
            layout_manager: new Clutter.BinLayout(),
            height,
        });
        this.name = 'reminders';
        this._settings = settings;
        this._store = new TaskStore(daemon, settings);
        this._groups = this._store.groups();
        /** The list looked into, by id; null for what is due, or all. */
        this._picked = null;
        /** 'list', 'split' (lists beside tasks) or 'cards'; held while the page is open once its lists are in. */
        this._layout = 'list';
        this._settled = false;
        /** Whether the accounts' lists are being offered. */
        this._offering = false;
        /** Why the last change was refused, for a moment. */
        this._refusal = '';
        /** The × pressed once, and its name before: only one at a time. */
        this._armed = null;
        /** The reminder being renamed, if any; the list holds still meanwhile. */
        this._renaming = null;
        /** Tasks on their way out, by key, each with whether it was `deleted` or ticked; the list holds still meanwhile. */
        this._leaving = new Map();
        /** Gone from the list, until isled reports them done or deleted. */
        this._gone = new Set();
        /** Each shown reminder's row by its key, kept while the reminder is unchanged. */
        this._rows = new Map();
        /** The list a new reminder was sent to on this page, by id, and the day it is due; null until picked. */
        this._sent = null;
        this._newDay = null;
        /** What is picked over the page (a list, a day), if anything, and the task whose day it is. */
        this._picker = null;
        this._pickedFor = null;
        /** The time so far of the task being timed, in its row and its card. */
        this._times = new Set();

        const column = new St.BoxLayout({...VERTICAL, x_expand: true, y_expand: true});
        this._header = this._buildHeader();
        column.add_child(this._header);
        this._list = new St.BoxLayout({...VERTICAL, style_class: 'isle-reminder-list'});
        this._scroll = new St.ScrollView({
            style_class: 'isle-reminder-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            // Scrolls with the wheel or touchpad; no scrollbar over the list.
            vscrollbar_policy: St.PolicyType.EXTERNAL,
            x_expand: true,
            y_expand: true,
        });
        this._scroll.set_child(this._list);
        this._newRow = this._buildNewRow();
        // Under the new row when there are none.
        this._empty = label('', 'isle-reminders-empty', {x_align: Clutter.ActorAlign.CENTER, y_expand: true});
        const middle = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true, y_expand: true});
        middle.add_child(this._scroll);
        middle.add_child(this._empty);
        this._middle = middle;
        column.add_child(middle);
        this._cards = new St.BoxLayout({style_class: 'isle-task-cards'});
        this._cardScroll = new St.ScrollView({style_class: 'isle-task-card-scroll', hscrollbar_policy: St.PolicyType.EXTERNAL,
            vscrollbar_policy: St.PolicyType.NEVER, x_expand: true, y_expand: true, visible: false});
        this._cardScroll.set_child(this._cards);
        this._cardScroll.connect('scroll-event', (_scroll, event) => scrollSideways(this._cardScroll, event));
        column.add_child(this._cardScroll);
        this._note = this._buildNote();
        column.add_child(this._note);
        this._offer = this._buildOffer();
        column.add_child(this._offer);

        // The lists, beside the tasks or in a row above the cards; empty in one list.
        this._side = new St.BoxLayout({...VERTICAL, style_class: 'isle-task-lists'});
        this._sideScroll = new St.ScrollView({style_class: 'isle-task-lists-scroll', hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.EXTERNAL, x_expand: false, visible: false});
        this._sideScroll.set_child(this._side);
        const onMove = (id, to) => this._moveList(this._groups, id, to);
        const onEnd = () => this._update();
        this._reorders = [
            new Reorder(this._side, this._sideScroll, {vertical: true, onMove, onEnd}),
            new Reorder(this._chips, this._chipScroll, {vertical: false, onMove, onEnd}),
        ];
        const row = new St.BoxLayout({style_class: 'isle-task-columns', x_expand: true, y_expand: true});
        row.add_child(this._sideScroll);
        row.add_child(column);
        this.add_child(row);
        this._content = row;
        walkByKeys(row);

        settings.connectObject(
            'changed::online-tasks', () => this._resettle(),
            'changed::super-productivity', () => {
                this.watchProjects();
                this._resettle();
            },
            'changed::tasks-layout', () => this._resettle(),
            'changed::tasks-show', () => this._update(),
            'changed::task-list-order', () => this._update(),
            'changed::task-list-default', () => this._update(), this);
        this.watch(['tasks', 'taskLists'], () => this._update());
        this._update();
    }

    /** Lays the page out afresh, also while it is open: what it shows was changed on purpose. */
    _resettle() {
        this._settled = false;
        this._update();
    }

    // Building

    /** "Reminders", the count of open ones, and +. */
    _buildHeader() {
        const header = new St.BoxLayout({style_class: 'isle-reminders-header'});
        this._title = label('Reminders', 'isle-reminders-title');
        header.add_child(this._title);
        // Above cards, a chip a list instead of the title.
        this._chips = new St.BoxLayout({style_class: 'isle-task-chips'});
        this._chipScroll = new St.ScrollView({hscrollbar_policy: St.PolicyType.EXTERNAL, vscrollbar_policy: St.PolicyType.NEVER,
            x_expand: true, visible: false});
        this._chipScroll.set_child(this._chips);
        this._chipScroll.connect('scroll-event', (_scroll, event) => scrollSideways(this._chipScroll, event));
        header.add_child(this._chipScroll);
        this._space = new St.Widget({x_expand: true});
        header.add_child(this._space);
        // In one list, of one account with several: each click goes on to the next.
        this._filter = pressable(new St.Button({style_class: 'isle-task-filter', can_focus: true, y_align: Clutter.ActorAlign.CENTER, visible: false}));
        this._filter.connect('clicked', () => {
            const ids = [null, ...this._groups.map(({id}) => id)];
            this._pick(ids[(ids.indexOf(this._picked) + 1) % ids.length]);
        });
        header.add_child(this._filter);
        this._count = label('', 'isle-reminders-count');
        header.add_child(this._count);
        // A small round button, as the other pages' actions, on the page's right edge.
        const add = iconButton('isle-plus-symbolic', 'isle-button-round isle-button-small isle-reminders-add',
            () => this._focusNew(), {size: 13, accessibleName: 'New reminder'});
        add.y_align = Clutter.ActorAlign.CENTER;
        underGear(add);
        header.add_child(add);
        this._addButton = add;
        return header;
    }

    /** Under the tasks: a list out of reach, or why a change was refused. */
    _buildNote() {
        const note = new St.BoxLayout({style_class: 'isle-task-note', visible: false});
        this._noteText = label('', 'isle-task-note-text', {x_expand: true});
        note.add_child(this._noteText);
        this._retry = pillButton('Retry', 'isle-task-pill', () => this.daemon.attemptQuietly('onlineTasks', 'Refresh'));
        note.add_child(this._retry);
        return note;
    }

    /** Offers the accounts' tasks, until answered: once for all. */
    _buildOffer() {
        const offer = new St.BoxLayout({style_class: 'isle-task-offer', visible: false});
        offer.add_child(new St.Icon({gicon: icon('isle-tasks-fill'), style_class: 'isle-task-offer-icon', y_align: Clutter.ActorAlign.CENTER}));
        const text = new St.BoxLayout({...VERTICAL, x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        text.add_child(label('Your online accounts have task lists', 'isle-task-offer-title'));
        text.add_child(label('Isle reads them only after you choose to show them', 'isle-task-note-text'));
        offer.add_child(text);
        const answer = yes => {
            this._offering = false;
            // Turned on, it counts as offered once its lists are chosen (see `TaskStore.suggest`).
            this._settings.set_boolean(yes ? 'online-tasks' : 'tasks-offered', true);
            this._update();
        };
        offer.add_child(pillButton('Not now', 'isle-task-pill', () => answer(false)));
        offer.add_child(pillButton('Show tasks', 'isle-task-pill isle-task-pill-main', () => answer(true)));
        return offer;
    }

    /** Whether an account has a task list to offer; only their names are read. */
    async _askToOffer() {
        if (this._settings.get_boolean('tasks-offered') || this._settings.get_boolean('online-tasks'))
            return;
        const {result} = await this.daemon.attemptQuietly('onlineTasks', 'Sources');
        if (!result || this._destroyed)
            return;
        this._offering = JSON.parse(result[0]).some(({local}) => !local);
        this._update();
    }

    // The last row: a faint ring and a field, where typing a title and Enter adds it.
    _buildNewRow() {
        // Never y_expand: its column fills the row, and that would pass up (see `_row`).
        const row = new St.BoxLayout({style_class: 'isle-reminder isle-reminder-new', y_expand: false});
        row.add_child(new St.Widget({style_class: 'isle-reminder-check faint', y_align: Clutter.ActorAlign.CENTER}));
        const column = new St.BoxLayout({...VERTICAL, x_expand: true, y_expand: true});
        this._entry = new St.Entry({style_class: 'isle-reminder-field', hint_text: 'New reminder', can_focus: true, x_expand: true});
        const content = new St.BoxLayout({style_class: 'isle-reminder-content', y_expand: true});
        content.add_child(this._entry);
        // Where it goes and when it is due, once there is more than this computer to choose.
        this._listChip = pickerChip(() => this._pickList());
        this._dayChip = pickerChip(() => this._pickNewDay());
        content.add_child(this._listChip);
        content.add_child(this._dayChip);
        column.add_child(content);
        // Over the limit, the field says so under it, and Enter keeps what was typed.
        this._limit = label('', 'isle-reminder-limit', {visible: false});
        column.add_child(this._limit);
        row.add_child(column);

        const text = this._entry.clutter_text;
        text.connect('text-changed', () => this._syncLimit());
        // Enter adds it and leaves the field ready for the next.
        text.connect('activate', () => this._add());
        // Typed in the last row: whole, not half under the list's fade.
        text.connect('key-focus-in', () => this._revealNew());
        // A click takes the keyboard (see the controller's `_onFieldPress`); Esc or a click outside gives it back.
        text.connect('key-press-event', (_text, event) => {
            if (event.get_key_symbol() !== Clutter.KEY_Escape)
                return Clutter.EVENT_PROPAGATE;
            this._stopAdding();
            return Clutter.EVENT_STOP;
        });
        return row;
    }

    /** The + button: into the new row's field, scrolled into view. */
    _focusNew() {
        // Cards have no field: the list it is in, until the page closes.
        if (this._layout === 'cards') {
            this._layout = 'list';
            this._update();
        }
        this.emit('request-keyboard', true);
        this._entry.grab_key_focus();
        this._revealNew();
    }

    /** Scrolls to the bottom once the list has laid out. */
    _revealNew() {
        this.later('reveal-new', 40, () => {
            const adjustment = this._scroll.vadjustment;
            adjustment.ease(adjustment.upper - adjustment.page_size, {duration: 200, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
        });
    }

    /** Sends the typed title to isled. */
    async _add() {
        const text = this._entry.text.trim();
        const group = this._target;
        if (!text || !group || this._syncLimit())
            return;
        this._entry.text = '';
        const view = {...this._store.view, picked: this._picked};
        const day = group.id === LOCAL ? '' : this._dayOfNew;
        const refusal = await this._store.add(group, text, day);
        if (this._destroyed)
            return;
        if (!refusal) {
            // Not among those on show: said, or it would seem lost.
            if (holds(view, group, day))
                this._revealNew();
            else
                this._say(`Added to ${group.name}${day ? ` · ${dayWords(day, view.today)}` : ''}`);
            return;
        }
        // Refused (the list full, say): the title back in the field, and why under it. Not one that may be added yet, or
        // Enter would add it twice; and with the next one typed meanwhile, the words say which it was.
        const back = !refusal.unsure && !this._entry.text;
        if (back)
            this._entry.text = text;
        this._say(back ? refusal.why : `“${text.length > 40 ? `${text.slice(0, 40)}…` : text}”: ${refusal.why}`);
    }

    /** Whether the typed title is past `MAX_TITLE`; says so under the field while it is. */
    _syncLimit() {
        const most = this._target?.id === LOCAL ? MAX_TITLE.local : MAX_TITLE.online;
        const over = [...this._entry.text.trim()].length - most;
        this._limit.visible = over > 0;
        if (over > 0)
            this._limit.text = `At most ${most} characters: ${over} too many`;
        return over > 0;
    }

    /** Clears the field and gives the keyboard back if it had it. */
    _stopAdding() {
        this._entry.text = '';
        if (this._entry.clutter_text.has_key_focus())
            this.emit('request-keyboard', false);
    }

    // Picking

    /** The list a new reminder goes to. */
    get _target() {
        return this._store.target(this._groups, this._picked, this._sent);
    }

    /** The day a new reminder is due, "" for never. Among those due today it is due today too: without a day it would
     * vanish as it was added. */
    get _dayOfNew() {
        const {show, today} = this._store.view;
        return this._newDay ?? (show === 'today' && this._picked === null ? today : '');
    }

    _moveList(groups, id, to) {
        this._store.move(groups.map(({id: each}) => each), id, to);
    }

    /** Has the list new reminders go to picked over the page; the lists can be dragged there into another order too. */
    _pickList() {
        const picker = new ListPicker({
            onPick: id => {
                this._sent = id;
                this._closePicker();
                this._focusNew();
            },
            onMove: (id, to) => this._moveList(this._store.places(), id, to),
            onEnd: () => this._update(),
            back: () => this._closePicker(),
        });
        picker.fill(this._store.places(), this._target?.id);
        this._openPicker(picker);
    }

    _pickNewDay() {
        this._pickDay(this._entry.text.trim() || 'New reminder', this._dayOfNew, day => {
            this._newDay = day;
            this._focusNew();
        });
    }

    /** Has the day `task` is due picked over the page. */
    _pickDayOf(task) {
        const due = task.due?.day ?? '';
        this._pickDay(task.title, due, day => {
            if (day !== due)
                this._report(this._store.setDue(task, day));
        }, task);
    }

    _pickDay(title, day, onPick, task = null) {
        this._openPicker(new DayPicker(title, {
            day,
            today: this._store.view.today,
            height: this.pageHeight,
            onPick: picked => {
                this._closePicker();
                onPick(picked);
                this._update();
            },
            back: () => this._closePicker(),
        }), task);
    }

    /** Whether the island holds the keyboard for this page: a click on a button leaves it with the island itself. */
    get _hasKeyboard() {
        const focus = global.stage.get_key_focus();
        return Boolean(focus) && (this.contains(focus) || focus.contains(this));
    }

    /** Puts `picker` over the page, for a new reminder or the day of `task`. */
    _openPicker(picker, task = null) {
        this._closePicker();
        this._picker = picker;
        this._pickedFor = task;
        this.add_child(picker);
        // The keyboard goes along, before what has it is hidden.
        if (this._hasKeyboard)
            picker.focusChosen();
        this._content.hide();
        picker.opacity = 0;
        picker.ease({opacity: 255, duration: PICKER_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }

    /** Takes what is over the page away; the keyboard, if it is here, goes back to where it was opened from. */
    _closePicker() {
        const picker = this._picker;
        if (!picker)
            return;
        const task = this._pickedFor;
        this._picker = this._pickedFor = null;
        this._content.show();
        if (this._hasKeyboard && this.active)
            (task ? this._addButton : this._entry).grab_key_focus();
        // After this event: it may be a click on one of its own buttons.
        picker.hide();
        this.later('picker-gone', 0, () => picker.destroy(), {keep: true});
        this._update();
    }

    // Showing

    /** Brings the rows in line with isled's list, unless a rename or a tick is under way. */
    _update() {
        if (this._renaming !== null || this._leaving.size > 0 || this._reorders.some(({busy}) => busy))
            return;
        const groups = this._groups = this._store.groups();
        const online = groups.some(({id}) => id !== LOCAL);
        if (!groups.some(({id}) => id === this._picked))
            this._picked = null;
        if (!this._settled) {
            this._layout = layoutOf(this._settings.get_string('tasks-layout'), groups);
            // Held from here, so nothing moves under the pointer, but not before the lists say what they hold.
            this._settled = this.active && groups.every(({state}) => state !== 'loading') &&
                (online || !this._store.online);
        }
        const view = this._store.view;
        const open = shownTasks(groups, {...view, picked: this._picked});
        // Forgotten once isled has them done, or gone for another reason.
        const left = new Set(groups.flatMap(({tasks}) => tasks.map(({key}) => key)));
        this._gone = new Set([...this._gone].filter(key => left.has(key)));
        const all = open.filter(task => !this._gone.has(task.key));
        const {tasks: shown, left: more} = drawn(all);
        this._count.text = String(all.length);
        // Its task done or gone meanwhile: there is no day left to pick.
        if (this._pickedFor && !left.has(this._pickedFor.key))
            this._closePicker();
        this._picker?.fill?.(this._store.places(), this._target?.id);
        this._syncAround(groups, online, view, more);
        if (this._layout === 'cards')
            this._syncCards(shown, view.today);

        // The field stays in place, with what is typed in it and its focus, while the rows above it are
        // rebuilt: taking it off the stage, even for a moment, would drop the keyboard focus.
        if (!this._newRow.get_parent())
            this._list.add_child(this._newRow);
        // The rows of unchanged reminders stay; those of changed or gone ones go.
        const aside = this._picked === null && groups.length > 1;
        const keys = new Map(shown.map(task => [task.key, JSON.stringify([task.title, dueText(task.due, view.today),
            task.recurring, task.group.can, task.group.state, isTracked(task) && task.group.color, aside && [task.group.color, task.group.name, this._layout]])]));
        const going = [...this._rows].filter(([id, row]) => keys.get(id) !== row._key);
        // A row's field losing its focus as it is destroyed upsets the input method: let go of it first.
        const focus = global.stage.get_key_focus();
        if (focus && going.some(([, row]) => row.contains(focus)))
            global.stage.set_key_focus(null);
        for (const [id, row] of going) {
            row.destroy();
            this._rows.delete(id);
        }
        // One added while the list is on screen opens its row; on first showing, all are there.
        const known = this.mapped ? this._known : null;
        let previous = null;
        for (const task of shown) {
            let row = this._rows.get(task.key);
            if (!row) {
                row = this._row(task, dueText(task.due, view.today), aside);
                row._key = keys.get(task.key);
                this._rows.set(task.key, row);
                if (previous)
                    this._list.insert_child_above(row, previous);
                else
                    this._list.insert_child_at_index(row, 0);
                if (known && !known.has(task.key))
                    this._arrive(row);
            } else if (row.get_previous_sibling() !== previous) {
                if (previous)
                    this._list.set_child_above_sibling(row, previous);
                else
                    this._list.set_child_below_sibling(row, null);
            }
            previous = row;
        }
        this._known = new Set(shown.map(task => task.key));
        this._tickTracked();
        this._empty.visible = shown.length === 0;
        if (!online)
            this._empty.text = (this.daemon.state.tasks ?? []).length > shown.length ? 'All done' : 'No reminders · add one with +';
        else if (groups.some(({state}) => state === 'loading'))
            this._empty.text = 'Loading…';
        // The note under them says why.
        else if (groups.every(({state}) => state !== 'ready'))
            this._empty.text = '';
        else
            this._empty.text = this._picked === null && view.show === 'today' ? 'Nothing left for today' : 'All done';
    }

    // Lists

    /** Shows only list `id`'s tasks, or with null what is due, or all. */
    _pick(id) {
        if (id === this._picked)
            return;
        this._picked = id;
        // Looked into, it is where new ones go again.
        this._sent = this._newDay = null;
        // Another list whole, not its rows opening one by one.
        this._known = null;
        this._scroll.vadjustment.value = 0;
        this._update();
    }

    /** What stands around the tasks: the title, the lists, where a new one goes, and what is wrong. */
    _syncAround(groups, online, view, more) {
        const {_layout: layout, _picked: picked} = this;
        const every = view.show === 'today' ? 'Today' : 'All';
        const group = groups.find(({id}) => id === picked);
        const cards = layout === 'cards';
        this._title.text = layout === 'split' ? group?.name ?? every : 'Reminders';
        this._title.visible = this._space.visible = !cards;
        this._chipScroll.visible = this._cardScroll.visible = cards;
        this._middle.visible = !cards;
        this._count.visible = !cards;
        this._sideScroll.visible = layout === 'split';
        this._filter.visible = layout === 'list' && groups.length > 1;
        this._filter.label = group?.name ?? 'All lists';
        this._filter.accessible_name = `Showing ${group?.name ?? 'all lists'}: show the next`;

        const pending = new Map(withPending(groups, view).map(({group: {id}, count}) => [id, count]));
        const total = [...pending.values()].reduce((sum, count) => sum + count, 0);
        const entries = [{id: null, name: every, count: total}, ...groups.map(({id, name, color, state, tasks}) =>
            ({id, name, color, count: ['ready', 'loading'].includes(state) ? (id === picked ? tasks.length : pending.get(id) ?? 0)
                : stateWord({id, state})}))];
        const box = layout === 'split' ? this._side : cards ? this._chips : null;
        const key = JSON.stringify([layout, picked, entries]);
        if (box && key !== this._entriesKey) {
            this._entriesKey = key;
            this._fillLists(box, entries);
        }

        const to = this._target;
        this._newRow.visible = Boolean(to);
        setEnabled(this._addButton, Boolean(to));
        this._listChip.visible = online && Boolean(to);
        this._dayChip.visible = this._listChip.visible && to.id !== LOCAL;
        if (to) {
            const day = dayWords(this._dayOfNew, view.today);
            this._listChip.say(to.name, `Goes to ${to.name}: choose another list`, to.color);
            this._dayChip.say(day, `Due: ${day}. Choose another day`);
        }

        const why = outOfReach(groups);
        this._noteText.text = this._refusal || why || (more ? `+${more} more` : '');
        this._note.visible = Boolean(this._noteText.text);
        this._retry.visible = !this._refusal && Boolean(why);
        this._offer.visible = this._offering && !this._note.visible && !this._store.online;
    }

    /** Fills `box` with a button for each of the lists: beside the tasks, or as chips. */
    _fillLists(box, entries) {
        // The one with the keyboard's focus keeps it, built anew.
        const focused = box.get_children().find(child => child.has_key_focus())?._list;
        box.destroy_all_children();
        for (const {id, name, color, count} of entries) {
            const content = new St.BoxLayout({style_class: 'isle-task-list-content', x_expand: box === this._side});
            if (color)
                content.add_child(listDot(color));
            else if (box === this._side)
                content.add_child(new St.Icon({gicon: icon(name === 'All' ? 'isle-tasks-fill' : 'isle-calendar'), style_class: 'isle-task-list-icon',
                    y_align: Clutter.ActorAlign.CENTER}));
            content.add_child(label(name, 'isle-task-list-name', {x_expand: box === this._side}));
            content.add_child(label(String(count), 'isle-task-list-count'));
            const button = pressable(new St.Button({style_class: 'isle-task-list', child: content, can_focus: true, toggle_mode: true,
                checked: id === this._picked, x_expand: box === this._side, accessible_name: `${name}, ${count}`}), {dims: true});
            button._list = id;
            button.connect('clicked', () => {
                button.checked = true;
                // From here Ctrl and an arrow move it.
                if (this._hasKeyboard)
                    button.grab_key_focus();
                this._pick(id);
            });
            box.add_child(button);
            if (focused === id && focused !== undefined)
                button.grab_key_focus();
        }
    }

    /** The tasks as cards, with their list, when they are due and Done. */
    _syncCards(shown, today) {
        const key = JSON.stringify(shown.map(task => {
            const {key: id, title, due, group, recurring} = task;
            return [id, title, dueText(due, today), group.name, group.color, group.state, group.can, recurring, isTracked(task)];
        }));
        if (key === this._cardsKey)
            return;
        this._cardsKey = key;
        this._cards.destroy_all_children();
        for (const task of shown) {
            const card = new St.BoxLayout({...VERTICAL, style_class: 'isle-task-card'});
            markTimed(card, task);
            const from = new St.BoxLayout({style_class: 'isle-task-list-content'});
            from.add_child(listDot(task.group.color));
            from.add_child(label(task.group.name, 'isle-task-note-text', {x_expand: true}));
            card.add_child(from);
            const title = label(task.title, 'isle-task-card-title', {y_align: Clutter.ActorAlign.FILL});
            wrapLines(title, Pango.EllipsizeMode.END);
            card.add_child(new Lines(title, 2, {x_expand: true, y_expand: true, y_align: Clutter.ActorAlign.START}));
            const foot = new St.BoxLayout();
            const timer = task.group.can.track ? this._timerButton(task) : null;
            // Its time in the day's place: a card is narrow.
            if (timer?.time)
                timer.time.x_expand = true;
            if (timer?.time) {
                foot.add_child(timer.time);
            } else {
                const day = this._due(task, dueText(task.due, today), {x_expand: true, x_align: Clutter.ActorAlign.START});
                foot.add_child(day.actor);
                card.reactive = true;
                onHover(card, day.hover);
            }
            if (timer)
                foot.add_child(timer.button);
            const done = pillButton(task.recurring ? 'Repeats' : 'Done', 'isle-task-pill', () => this._finish(task));
            done.accessible_name = task.recurring ? `“${task.title}” repeats: complete it in its own app` : `Mark “${task.title}” as done`;
            setEnabled(done, mayChange(task, 'complete'));
            foot.add_child(done);
            card.add_child(foot);
            this._cards.add_child(card);
        }
        if (!shown.length)
            this._cards.add_child(label('Nothing left', 'isle-reminders-empty', {x_expand: true, x_align: Clutter.ActorAlign.CENTER}));
    }

    /** Has `task` done, out of sight at once; back, with why, if it is refused. */
    async _finish(task) {
        this._gone.add(task.key);
        this._update();
        await this._report(this._store.setDone(task, true), () => {
            this._gone.delete(task.key);
            // Its row may be there still, folded to nothing: built anew.
            const row = this._rows.get(task.key);
            if (row)
                row._key = null;
        });
    }

    /** The × pressed once (see `_row`), if any, asks again before it deletes. */
    _disarm() {
        if (!this._armed)
            return;
        const {remove, name} = this._armed;
        this._armed = null;
        this.cancel('unsure');
        remove.remove_style_class_name('sure');
        remove.accessible_name = name;
    }

    /** Waits for a change; refused, undoes it with `undo` and says why for a moment. */
    async _report(change, undo = () => {}) {
        const refusal = await change;
        if (!refusal || this._destroyed)
            return;
        // It may be made yet: left as asked while that is said, by when the list tells.
        if (!refusal.unsure)
            undo();
        this._say(refusal.why, refusal.unsure ? undo : () => {});
    }

    /** Shows `words` under the tasks for a moment, `then` does what waits for its end. */
    _say(words, then = () => {}) {
        // What waited for the last words' end waits no more.
        this._afterWords?.();
        this._afterWords = then;
        this._refusal = words;
        this._update();
        this.later('refusal', REFUSED_MS, () => {
            this._refusal = '';
            this._afterWords();
            this._afterWords = null;
            this._update();
        }, {keep: true});
    }

    /** Opens `row` from nothing to its height, fading in, while the rows below make room. */
    _arrive(row) {
        // At the list's width: a title that wraps is taller.
        const [, height] = row.get_preferred_height(this._list.width || -1);
        row.clip_to_allocation = true;
        row.height = 0;
        row.opacity = 0;
        // Rebuilt by the next update before it ended, it is stopped while torn down: leave it be then.
        let gone = false;
        row.connect('destroy', () => (gone = true));
        row.ease({
            height,
            opacity: 255,
            duration: ARRIVE_MS,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            onStopped: () => {
                if (gone)
                    return;
                row.height = -1;
                row.clip_to_allocation = false;
            },
        });
    }

    /** One reminder: tick ring, title (click to rename), its list with `aside`, when it is `due`, hover × and
     * hairline. */
    _row(task, due, aside) {
        // Never y_expand: its column fills it, and once a child changes (a rename) the row would ask to
        // expand too and take all the list's room.
        const row = new ReminderRow({style_class: 'isle-reminder', reactive: true, y_expand: false});
        markTimed(row, task);

        // The tick box: a ring, and a dot that pops into it when ticked.
        const dot = new St.Widget({style_class: 'isle-reminder-dot', scale_x: 0, scale_y: 0, x_expand: true, y_expand: true});
        dot.set_pivot_point(0.5, 0.5);
        // By the first line of a title that wraps.
        const check = new St.Button({
            style_class: 'isle-reminder-check',
            child: dot,
            accessible_name: 'Mark as done',
            y_align: Clutter.ActorAlign.START,
        });
        if (!mayChange(task, 'complete')) {
            check.reactive = false;
            check.add_style_class_name('faint');
            check.accessible_name = task.recurring ? 'Repeats: complete it in its own app' : 'Can’t be changed now';
        }
        row.add_child(check);

        // The title over a hairline that runs from the text to the edge.
        const column = new St.BoxLayout({...VERTICAL, x_expand: true, y_expand: true});
        const content = new St.BoxLayout({style_class: 'isle-reminder-content', y_expand: true});
        const titleBox = new St.Widget({style_class: 'isle-reminder-title-box', layout_manager: new Clutter.BinLayout(),
            x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        const title = label(task.title, 'isle-reminder-title', {reactive: true, x_expand: true});
        // A long one wraps, to be read whole.
        wrapLines(title);
        // Click the title to rename it in place.
        title.connect('button-release-event', () => {
            // One rename at a time: starting another would rebuild the list mid focus change.
            if (this._renaming === null && !this._leaving.has(task.key) && mayChange(task, 'rename'))
                this._startRenaming(titleBox, title, task);
            return Clutter.EVENT_STOP;
        });
        // As wide as the box, scaled from the left to the text's width when ticked.
        const strike = new St.Widget({style_class: 'isle-reminder-strike', scale_x: 0, x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        strike.set_pivot_point(0, 0.5);
        titleBox.add_child(title);
        titleBox.add_child(strike);
        content.add_child(titleBox);
        const timer = task.group.can.track ? this._timerButton(task) : null;
        // Before the dot and the day, which stay in line with the other rows'.
        if (timer?.time)
            content.add_child(timer.time);
        if (aside) {
            content.add_child(listDot(task.group.color));
            // Beside the lists their colour says enough; alone, the name too.
            if (this._layout === 'list')
                content.add_child(label(task.group.name, 'isle-task-from'));
        }
        // Empty too beside a list's dot, so the dots line up.
        const day = due.text || aside || mayChange(task, 'due') ? this._due(task, due) : null;
        if (day)
            content.add_child(day.actor);

        if (timer)
            content.add_child(timer.button);

        // × appears while the pointer is on the row.
        const remove = iconButton('isle-close-symbolic', 'isle-button-flat isle-reminder-remove', () => {
            if (task.group.id !== LOCAL && this._armed?.remove !== remove) {
                this._disarm();
                this._armed = {remove, name: remove.accessible_name};
                remove.add_style_class_name('sure');
                remove.accessible_name = `Delete from ${task.group.name}: press again`;
                // Unsure again once that is no longer said.
                this.later('unsure', REFUSED_MS, () => this._disarm());
                this._say(`Press × again to delete it from ${task.group.name}`);
                return;
            }
            this._disarm();
            this._remove(task, row);
        }, {size: 9, accessibleName: 'Delete reminder'});
        // Its row gone (done elsewhere, say): nothing left to ask about.
        remove.connect('destroy', () => {
            if (this._armed?.remove === remove) {
                this._armed = null;
                this.cancel('unsure');
            }
        });
        // Kept in place unseen, so every row's day lines up.
        const removable = mayChange(task, 'remove');
        remove.reactive = remove.can_focus = removable;
        remove.opacity = 0;
        onHover(row, hovered => {
            remove.ease({opacity: hovered && removable ? 255 : 0, duration: 120});
            day?.hover(hovered);
        });
        remove.connect('notify::has-key-focus', () => (remove.opacity = remove.has_key_focus() ? 255 : 0));
        content.add_child(remove);
        column.add_child(content);
        column.add_child(new St.Widget({style_class: 'isle-reminder-line'}));
        row.add_child(column);

        check.connect('clicked', () => this._tick(task, {row, check, dot, title, strike}));
        return row;
    }

    /** When `task` is due, a press on which picks another day; without one, a calendar seen while the pointer is on its row
     * (`hover`). Only words where it can't be changed. */
    _due(task, {text, late}, props = {}) {
        const style = `isle-task-due${late ? ' late' : ''}`;
        if (!mayChange(task, 'due'))
            return {actor: label(text, style, props), hover: () => {}};
        const face = text ? label(text, '', {x_expand: true, x_align: Clutter.ActorAlign.END})
            : new St.Icon({gicon: icon('isle-calendar'), icon_size: iconSize(12), x_expand: true, x_align: Clutter.ActorAlign.END});
        const actor = pressable(new St.Button({style_class: `${style} isle-task-due-button`, child: face, can_focus: true,
            y_align: Clutter.ActorAlign.CENTER, accessible_name: text ? `Due ${text}: choose another day` : 'Choose a day', ...props}));
        actor.connect('clicked', () => this._pickDayOf(task));
        const show = shown => face.ease({opacity: shown ? 255 : 0, duration: 120});
        if (!text) {
            face.opacity = 0;
            actor.connect('notify::has-key-focus', () => show(actor.has_key_focus()));
        }
        return {actor, hover: hovered => text || show(hovered)};
    }

    /** The button that starts timing `task` or, while it is timed, the one that stops it, and its `time` so far. */
    _timerButton(task) {
        const timed = isTracked(task);
        const button = iconButton(timed ? 'isle-stop-symbolic' : 'isle-play-symbolic', 'isle-button-flat isle-reminder-remove', () => {
            // Once: the second press of a double click comes on the other button, there by then, and would undo it.
            const now = GLib.get_monotonic_time() / 1000;
            if (now - (this._timerPressed ?? -Infinity) < DOUBLE_CLICK_MS)
                return;
            this._timerPressed = now;
            this._refusal = '';
            this._report(timed ? this._store.stopTracking(task) : this._store.track(task));
        }, {size: 13, accessibleName: timed ? 'Stop timing' : 'Start timing'});
        const usable = allows(task.group, 'track');
        button.reactive = button.can_focus = usable;
        button.opacity = usable ? 255 : FAINT;
        const time = timed ? label('', 'isle-task-due isle-task-time') : null;
        if (time) {
            this._times.add(time);
            time.connect('destroy', () => this._times.delete(time));
        }
        return {button, time};
    }

    /** The time of the task being timed, each second while its row is on screen: "12:40", of its estimate if any. */
    _tickTracked() {
        this.cancel('tracked');
        const tracked = this._times.size && this.active ? this._store.tracked : null;
        if (!tracked)
            return;
        const {ms} = spentNow(tracked, Format.nowMs());
        const words = Format.duration(Math.floor(ms / 1000) * 1000) +
            (tracked.estimate_ms ? ` / ${Format.duration(tracked.estimate_ms)}` : '');
        for (const time of this._times)
            time.text = words;
        this.later('tracked', 1000 - ms % 1000 + 10, () => this._tickTracked());
    }

    /** Super Productivity tells of nothing by itself: isled asks it every few seconds while the page is open. */
    watchProjects(watching = this.active) {
        if (this._settings.get_boolean('super-productivity'))
            this.daemon.attemptQuietly('onlineTasks', 'SetWatching', watching);
    }

    // Ticks a reminder: the ring turns orange with a dot in it, the title is struck through, it lingers
    // a moment (a second tap undoes it), then fades and folds away.
    _tick(task, {row, check, dot, title, strike}) {
        // Folding away already: too late to undo. A flag, not `reactive`: that restyles the box (:insensitive).
        if (row._folding)
            return;
        const name = `leave-${task.key}`;
        const pop = shown => {
            dot.remove_all_transitions();
            dot.ease({
                scale_x: shown ? 1 : 0,
                scale_y: shown ? 1 : 0,
                duration: TICK_MS,
                mode: shown ? Clutter.AnimationMode.EASE_OUT_BACK : Clutter.AnimationMode.EASE_OUT_QUAD,
            });
        };
        if (this._leaving.has(task.key)) {
            this.cancel(name);
            this._leaving.delete(task.key);
            check.remove_style_pseudo_class('checked');
            check.accessible_name = 'Mark as done';
            title.remove_style_class_name('done');
            pop(false);
            strike.remove_transition('scale-x');
            strike.ease({scale_x: 0, duration: STRIKE_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
            return;
        }
        // The text's own width, as laid out (cut short with … when long); measured before restyling.
        // The strike's box, not the title's: the title is off it while being renamed.
        const box = strike.get_parent()?.width ?? 0;
        // Its layout at the display's own scale (a 200% display Mutter scales, St at 1): in stage px.
        const textWidth = title.clutter_text.get_layout().get_pixel_size()[0] / title.clutter_text.get_resource_scale();
        this._leaving.set(task.key, {task, deleted: false});
        check.add_style_pseudo_class('checked');
        check.accessible_name = 'Not done';
        // On the title alone: on the row it restyled every widget in it, in the click's frame.
        title.add_style_class_name('done');
        pop(true);
        // Struck through from the left, as the dot pops in.
        strike.remove_transition('scale-x');
        strike.ease({
            scale_x: box > 0 ? Math.min(1, textWidth / box) : 1,
            duration: STRIKE_MS,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
        });
        // Too late to undo once it folds.
        this.later(name, LINGER_MS, () => this._fold(task, row, () => this._finish(task)));
    }

    /** Deletes a task at once; its row folds away. */
    _remove(task, row) {
        // Once: a double click would ask to delete what is already gone.
        if (row._folding)
            return;
        // Ticked a moment ago: deleted all the same.
        this.cancel(`leave-${task.key}`);
        this._leaving.set(task.key, {task, deleted: true});
        this._refusal = '';
        this._fold(task, row, () => {
            this._gone.add(task.key);
            this._update();
        });
        this._report(this._store.remove(task), () => {
            // Still there: its row is made again, folded away by now or not.
            this._leaving.delete(task.key);
            this._gone.delete(task.key);
            row._key = null;
            this._update();
        });
    }

    /** Folds `row` away, the rows below sliding up into its place, then calls `gone`. */
    _fold(task, row, gone) {
        row._folding = true;
        row.clip_to_allocation = true;
        row.ease({
            opacity: 0,
            height: 0,
            duration: LEAVE_MS,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            onStopped: () => {
                // Already settled by `onDeactivate`, whose rebuild is what stopped this; or Isle stopped.
                if (this._destroyed || !this._leaving.delete(task.key))
                    return;
                gone();
            },
        });
    }

    // Renaming

    /** Swaps the title for a field; Enter or a click away saves, Esc cancels. */
    _startRenaming(titleBox, title, task) {
        const entry = new St.Entry({style_class: 'isle-reminder-field', text: task.title, x_expand: true, can_focus: true});
        titleBox.replace_child(title, entry);
        this._renaming = task.key;
        // Built anew once renamed, with its title back in place of the field.
        this._rows.get(task.key)._key = null;
        this.emit('request-keyboard', true);
        entry.grab_key_focus();
        entry.clutter_text.set_selection(0, -1);

        let finished = false;
        const finish = save => {
            if (finished)
                return;
            finished = true;
            const text = entry.text.trim();
            if (this._renaming === task.key)
                this._renaming = null;
            if (save && text && text !== task.title)
                this._report(this._store.rename(task, text));
            // After this event: it may come as focus moves, and the entry must outlive the move. Kept as the page
            // goes (a click outside closes it): its title must come back in place of the field.
            this.later('renamed', 0, () => {
                this._update();
                this._releaseKeyboard();
            }, {keep: true});
        };
        entry.clutter_text.connect('activate', () => finish(true));
        // Clicking elsewhere keeps the new name, as in Files.
        entry.clutter_text.connect('key-focus-out', () => finish(true));
        entry.clutter_text.connect('key-press-event', (_text, event) => {
            if (event.get_key_symbol() !== Clutter.KEY_Escape)
                return Clutter.EVENT_PROPAGATE;
            finish(false);
            return Clutter.EVENT_STOP;
        });
    }

    /** Gives the keyboard back, unless a field here still has it (focus moved from one to another). */
    _releaseKeyboard() {
        const focus = global.stage.get_key_focus();
        if (!focus || !this.contains(focus))
            this.emit('request-keyboard', false);
    }

    /** Laid out for the lists there are now, and their servers asked for news. */
    onActivate() {
        this._picked = this._sent = this._newDay = null;
        this._settled = false;
        this._update();
        this.watchProjects(true);
        if (this._settings.get_boolean('online-tasks')) {
            this.daemon.attemptQuietly('onlineTasks', 'Refresh');
            this._store.suggest();
        } else {
            this._askToOffer();
        }
    }

    /** Ends whatever was under way, so the list is settled next time. */
    onDeactivate() {
        this.watchProjects(false);
        this.cancel('tracked');
        this._reorders.forEach(reorder => reorder.reset());
        this._closePicker();
        this._disarm();
        this._stopAdding();
        // Nothing in the middle of anything: the list stays as it is, with no rebuild as the page goes.
        if (this._renaming === null && this._leaving.size === 0)
            return;
        const renaming = this._renaming !== null;
        this._renaming = null;
        // Closing cancels the linger: ticked ones are done now, so the list never stays frozen.
        const leaving = [...this._leaving.values()];
        this._leaving.clear();
        for (const {task, deleted} of leaving) {
            if (deleted)
                this._gone.add(task.key);
            else
                this._finish(task);
        }
        this._update();
        // The rename ends with the rebuild, but its own release is cancelled as the page goes.
        if (renaming)
            this.emit('request-keyboard', false);
    }
});
