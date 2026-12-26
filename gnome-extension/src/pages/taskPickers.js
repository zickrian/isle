// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// What stands over the Reminders page while something is picked there: the list a new reminder goes to, or the day a
// task is due.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {VERTICAL, iconSize, px} from '../compat.js';
import * as Format from '../format.js';
import {MonthGrid, dayKey, startOfDay} from '../monthGrid.js';
import {Reorder} from '../reorder.js';
import {allows, dueChoices, dueLabel} from '../taskRules.js';
import {icon, iconButton, label, listDot, pressable, walkByKeys} from '../widgets.js';

/** The room the month's weeks share is the page's less this (CSS px): its name and the weekdays'. */
const MONTH_HEAD = 40;
/** A week is at most this tall (CSS px); from the second on, its days are the larger ones. */
const ROW_MOST = 30;
const ROW_TALL = 25;

/** "2026-12-24" as a local Date. */
function dateOf(day) {
    const [year, month, date] = day.split('-').map(Number);
    return new Date(year, month - 1, date);
}

function cut(text, styleClass, props = {}) {
    const made = label(text, styleClass, props);
    made.clutter_text.ellipsize = Pango.EllipsizeMode.END;
    return made;
}

/** A panel with ‹ and its title on top; Esc and ‹ go `back`. */
const Picker = GObject.registerClass(
class Picker extends St.BoxLayout {
    _init(title, back, params = {}) {
        super._init({...VERTICAL, style_class: 'isle-task-picker', x_expand: true, y_expand: true, ...params});
        this._head = new St.BoxLayout({style_class: 'isle-task-picker-head'});
        this._head.add_child(iconButton('isle-chevron-left-symbolic', 'isle-button-flat isle-cal-arrow', back,
            {size: 11, accessibleName: 'Back'}));
        this._head.add_child(cut(title, 'isle-task-picker-title', {x_expand: true}));
        this.add_child(this._head);
        walkByKeys(this);
        this.connect('key-press-event', (_panel, event) => {
            if (event.get_key_symbol() !== Clutter.KEY_Escape)
                return Clutter.EVENT_PROPAGATE;
            back();
            return Clutter.EVENT_STOP;
        });
    }

    /** The choice in use, for the keyboard to start from. */
    focusChosen() {
        (this._chosen ?? this._head.get_first_child()).grab_key_focus();
    }
});

/** A choice in a panel: `content`'s actors on a line. */
function choice(content, {name, checked, onPick}) {
    const line = new St.BoxLayout({style_class: 'isle-task-list-content', x_expand: true});
    content.forEach(actor => line.add_child(actor));
    const button = pressable(new St.Button({style_class: 'isle-task-list', child: line, can_focus: true, x_expand: true, checked, accessible_name: name}), {dims: true});
    button.connect('clicked', onPick);
    return button;
}

/** Every list, to send a new reminder to one or drag them into another order. */
export const ListPicker = GObject.registerClass(
class ListPicker extends Picker {
    /** `onPick(id)`; `onMove(id, to)` and `onEnd()`, as `Reorder` tells them; `back()` leaves things as they are. */
    _init({onPick, onMove, onEnd, back}) {
        super._init('Add to', back);
        this._head.add_child(label('Drag to reorder', 'isle-task-from'));
        this._onPick = onPick;
        this._rows = new St.BoxLayout({...VERTICAL, style_class: 'isle-task-lists', x_expand: true});
        const scroll = new St.ScrollView({style_class: 'isle-reminder-scroll', hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.EXTERNAL, x_expand: true, y_expand: true});
        scroll.set_child(this._rows);
        this.add_child(scroll);
        this._reorder = new Reorder(this._rows, scroll, {vertical: true, onMove, onEnd});
    }

    /** Brings the rows in line with `groups`, `chosen` the id of the one in use. */
    fill(groups, chosen) {
        const key = JSON.stringify([chosen, groups.map(({id, name, account, color, state, can}) => [id, name, account, color, state, can.add])]);
        if (key === this._key || this._reorder.busy)
            return;
        this._key = key;
        const focused = this._rows.get_children().find(row => row.has_key_focus())?._list;
        this._rows.destroy_all_children();
        this._chosen = null;
        for (const group of groups) {
            const {id, name, account, color} = group;
            const parts = [listDot(color), cut(name, 'isle-task-list-name', {x_expand: true})];
            if (account && account !== name)
                parts.push(cut(account, 'isle-task-from isle-task-picker-account'));
            if (id === chosen) {
                parts.push(new St.Icon({gicon: icon('isle-check-symbolic'), icon_size: iconSize(11),
                    y_align: Clutter.ActorAlign.CENTER}));
            }
            const takes = allows(group, 'add');
            const row = choice(parts, {name: takes ? `Add to ${name}` : `${name} takes no new reminders now`, checked: id === chosen,
                onPick: () => takes && this._onPick(id)});
            // It can still be moved: only its words are dim.
            if (!takes)
                row.child.opacity = 110;
            row._list = id;
            this._rows.add_child(row);
            if (id === chosen)
                this._chosen = row;
            if (id === focused)
                row.grab_key_focus();
        }
    }
});

/** The days most picked beside a month, for when something is due. */
export const DayPicker = GObject.registerClass(
class DayPicker extends Picker {
    /** `day` is the one it is due now ("YYYY-MM-DD", or "" for none); `onPick(day)` tells another in the same way.
     * `height` is the page's, in CSS px. */
    _init(title, {day, today, height, onPick, back}) {
        super._init(title, back, {style_class: 'isle-task-picker isle-task-day-picker'});
        this._onPick = onPick;
        this._day = day ? dateOf(day) : null;
        this._today = dateOf(today);
        this._room = height - MONTH_HEAD;
        this._grid = new MonthGrid({pick: date => onPick(dayKey(date))});

        const columns = new St.BoxLayout({style_class: 'isle-task-columns', x_expand: true, y_expand: true});
        const side = new St.BoxLayout({...VERTICAL, style_class: 'isle-task-lists', x_expand: true});
        this.remove_child(this._head);
        side.add_child(this._head);
        for (const {name, day: at} of dueChoices(today, this._grid.weekStart)) {
            const parts = [label(name, 'isle-task-list-name', {x_expand: true})];
            // Which day that is: said by its name already for the first.
            if (at && at !== today)
                parts.push(label(Format.localDateTime(dateOf(at)).format('%a %-d'), 'isle-task-list-count'));
            const button = choice(parts, {name, checked: at === day, onPick: () => onPick(at)});
            if (at === day)
                this._chosen = button;
            side.add_child(button);
        }
        columns.add_child(side);
        columns.add_child(this._buildMonth());
        this.add_child(columns);
        this._turnTo(this._day ?? this._today);
    }

    _buildMonth() {
        const column = new St.BoxLayout({...VERTICAL, style_class: 'isle-cal-month'});
        const head = new St.BoxLayout({style_class: 'isle-cal-month-header'});
        this._name = label('', 'isle-cal-month-name');
        this._year = label('', 'isle-cal-year', {x_expand: true});
        head.add_child(this._name);
        head.add_child(this._year);
        for (const [glyph, name, step] of [['left', 'Previous month', -1], ['right', 'Next month', 1]]) {
            head.add_child(iconButton(`isle-chevron-${glyph}-symbolic`, 'isle-button-flat isle-cal-arrow',
                () => this._turnTo(new Date(this._month.getFullYear(), this._month.getMonth() + step, 1)), {size: 11, accessibleName: name}));
        }
        column.add_child(head);
        column.add_child(this._grid.weekdays);
        column.add_child(this._grid.grid);
        column.connect('scroll-event', (_column, event) => {
            const step = {[Clutter.ScrollDirection.UP]: -1, [Clutter.ScrollDirection.DOWN]: 1}[event.get_scroll_direction()];
            if (step)
                this._turnTo(new Date(this._month.getFullYear(), this._month.getMonth() + step, 1));
            return Clutter.EVENT_STOP;
        });
        column.reactive = true;
        return column;
    }

    /** Shows the month `date` is in. */
    _turnTo(date) {
        this._month = new Date(date.getFullYear(), date.getMonth(), 1);
        const shown = Format.localDateTime(this._month);
        this._name.text = shown.format('%B').toUpperCase();
        this._year.text = shown.format('%Y');
        const row = Math.min(ROW_MOST, Math.floor(this._room / this._grid.rows(this._month)));
        this._grid.render(this._month, {today: startOfDay(this._today), selected: this._day, busy: new Set(), rowHeight: px(row), tall: row >= ROW_TALL});
    }
});

/** A chip that opens a picker: a list's dot when it has a `color`, words and ⌄; `say` changes them. */
export function pickerChip(onClick) {
    const line = new St.BoxLayout({style_class: 'isle-task-chip-content'});
    const button = pressable(new St.Button({style_class: 'isle-task-chip', child: line, can_focus: true, y_align: Clutter.ActorAlign.CENTER}));
    button.connect('clicked', onClick);
    button.say = (words, name, color = null) => {
        button.accessible_name = name;
        const key = `${words}\n${color}`;
        if (key === button._key)
            return;
        button._key = key;
        line.destroy_all_children();
        if (color)
            line.add_child(listDot(color, 7));
        line.add_child(cut(words, 'isle-task-chip-text'));
        line.add_child(new St.Icon({gicon: icon('isle-chevron-down-symbolic'), icon_size: iconSize(9), style_class: 'isle-cal-target-arrow',
            y_align: Clutter.ActorAlign.CENTER}));
    };
    return button;
}

/** When something due on `day` ("" for never) is due, in words. */
export function dayWords(day, today) {
    return day ? dueLabel({day, time: null}, today).text : 'No date';
}
