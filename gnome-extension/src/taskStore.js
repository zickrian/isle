// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import {inOrder, moved} from './reorderRules.js';
import {LOCAL, groupsOf, listsOn, target, trackedOf} from './taskRules.js';

/** Today in local time, "YYYY-MM-DD". */
export function today() {
    const now = new Date();
    return [now.getFullYear(), now.getMonth() + 1, now.getDate()].map(part => String(part).padStart(2, '0')).join('-');
}

/** This computer's reminders and the online tasks as one, each changed where it is kept. A change answers null, or
 * `why` it was not made, to show, and whether that is `unsure`: it may be made yet, so it is not to be sent again. */
export class TaskStore {
    constructor(daemon, settings) {
        this._daemon = daemon;
        this._settings = settings;
    }

    /** Every list with its open tasks (see `groupsOf`), in the order they were put in. */
    groups() {
        return this._groups(this._into);
    }

    /** Every list a new reminder can be sent to: this computer's too, though it holds none. */
    places() {
        return this._groups(LOCAL);
    }

    _groups(into) {
        return inOrder(groupsOf(this._daemon.state.tasks ?? [], this._lists, into), this._order);
    }

    /** The one of `groups` a new reminder goes to with `picked` looked into, or `sent` to a list on the page, as `target`
     * has it. */
    target(groups, picked, sent = null) {
        return target(sent === LOCAL ? this.places() : groups, picked, this._into, sent);
    }

    get _order() {
        return this._settings.get_strv('task-list-order');
    }

    /** Puts list `id` in place `to` of those `shown`, by their ids. */
    move(shown, id, to) {
        this._settings.set_strv('task-list-order', moved(this._order, shown, id, to));
    }

    get _into() {
        return this._settings.get_string('task-list-default');
    }

    /** Whether any list but this computer's is turned on. */
    get online() {
        return this._settings.get_boolean('online-tasks') || this._settings.get_boolean('super-productivity');
    }

    /** The task being timed, as `trackedOf` has it. */
    get tracked() {
        return trackedOf(this._lists);
    }

    get _lists() {
        return listsOn(this._daemon.state.taskLists, {
            accounts: this._settings.get_boolean('online-tasks'),
            superProductivity: this._settings.get_boolean('super-productivity'),
        });
    }

    /** What to show, as `shownTasks` takes it. */
    get view() {
        return {show: this._settings.get_string('tasks-show'), today: today()};
    }

    /** Chooses the online lists worth showing, so one switch is enough: the first time they are on, or `again` as they
     * are turned on with none chosen. One that failed (the accounts still starting) is asked for again later. */
    async suggest(again = false) {
        const wanted = () => this._settings.get_boolean('online-tasks') && !this._settings.get_strv('task-lists').length;
        if (this._suggesting || !wanted() || (!again && this._settings.get_boolean('tasks-offered')))
            return;
        this._suggesting = true;
        const {result} = await this._daemon.attemptQuietly('onlineTasks', 'Suggest');
        this._suggesting = false;
        // Turned off, or lists chosen, while the accounts answered.
        if (!wanted())
            return;
        this._settings.set_boolean('tasks-offered', Boolean(result));
        if (result?.[0].length)
            this._settings.set_strv('task-lists', result[0]);
    }

    setDone(task, done) {
        return this._change(task.group, 'SetDone', task.id, done);
    }

    rename(task, title) {
        return this._change(task.group, 'Rename', task.id, title);
    }

    /** Has `task` due on `day` ("YYYY-MM-DD"), or never with "". */
    setDue(task, day) {
        return this._change(task.group, 'SetDue', task.id, day);
    }

    remove(task) {
        return this._change(task.group, 'Remove', task.id);
    }

    /** Starts timing `task`, in place of any other. */
    track(task) {
        return this._change(task.group, 'StartTracking', task.id);
    }

    /** Stops timing `task`, if it still is being timed. */
    stopTracking(task) {
        return this._change(task.group, 'StopTracking', task.id);
    }

    /** Adds to list `group`, due on `day` where it takes one. */
    add(group, title, day = '') {
        return this._change(group, 'Add', title, ...(group.id === LOCAL ? [] : [day]));
    }

    async _change(group, method, ...args) {
        const {result, error, unsent} = await (group.id === LOCAL ? this._daemon.attemptQuietly('todo', method, ...args)
            : this._daemon.attemptQuietly('onlineTasks', method, group.id, ...args));
        if (error)
            return {why: error[0].toUpperCase() + error.slice(1), unsure: false};
        if (unsent)
            return {why: 'Isle is not ready · try again', unsure: false};
        return result ? null : {why: 'No answer yet · it may still go through', unsure: true};
    }
}
