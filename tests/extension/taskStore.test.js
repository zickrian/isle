// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {TaskStore} from '../../gnome-extension/src/taskStore.js';

const CAN = {add: true, complete: true, rename: true, remove: true};
const LIST = {id: 'eds:a', name: 'Work', account: 'me', color: '', can: CAN, state: 'ready', tasks: [{id: 'u1', title: 'Pay', due: null, recurring: false}]};

/** A daemon that keeps what it was asked, and answers `answer`. */
function store({online = true, answer = {result: [], error: null}} = {}) {
    const calls = [];
    const daemon = {
        state: {tasks: [{id: 7, title: 'Water', done: false}], taskLists: [LIST]},
        attemptQuietly: async (...call) => (calls.push(call), answer),
    };
    const order = [];
    const settings = {get_boolean: key => key === 'online-tasks' && online, get_string: () => 'today',
        get_strv: () => order, set_strv: (_key, value) => order.splice(0, order.length, ...value)};
    return {calls, tasks: new TaskStore(daemon, settings)};
}

test('each task is changed where it is kept', async () => {
    const {tasks, calls} = store();
    const [work, here] = tasks.groups();
    await tasks.setDone(work.tasks[0], true);
    await tasks.setDone(here.tasks[0], true);
    await tasks.rename(work.tasks[0], 'Pay rent');
    await tasks.setDue(work.tasks[0], '2026-12-31');
    await tasks.setDue(work.tasks[0], '');
    await tasks.remove(here.tasks[0]);
    await tasks.add(work, 'New');
    await tasks.add(here, 'Here');
    assert.deepEqual(calls, [
        ['onlineTasks', 'SetDone', 'eds:a', 'u1', true],
        ['todo', 'SetDone', 7, true],
        ['onlineTasks', 'Rename', 'eds:a', 'u1', 'Pay rent'],
        ['onlineTasks', 'SetDue', 'eds:a', 'u1', '2026-12-31'],
        ['onlineTasks', 'SetDue', 'eds:a', 'u1', ''],
        ['todo', 'Remove', 7],
        ['onlineTasks', 'Add', 'eds:a', 'New', ''],
        ['todo', 'Add', 'Here'],
    ]);
});

test('one added while looking at today is due today, or it would vanish as it is added', async () => {
    const {tasks, calls} = store();
    await tasks.add(tasks.groups()[0], 'New', '2026-12-24');
    assert.deepEqual(calls[0], ['onlineTasks', 'Add', 'eds:a', 'New', '2026-12-24']);
});

test('a list put in another place stays there', () => {
    const {tasks} = store();
    const ids = () => tasks.groups().map(({id}) => id);
    assert.deepEqual(ids(), ['eds:a', 'local']);
    tasks.move(ids(), 'local', 0);
    assert.deepEqual(ids(), ['local', 'eds:a']);
});

test('a new one can be sent to this computer though it holds none', () => {
    const {tasks} = store();
    tasks._daemon.state.tasks = [];
    assert.deepEqual(tasks.groups().map(({id}) => id), ['eds:a']);
    assert.deepEqual(tasks.places().map(({id}) => id), ['eds:a', 'local']);
    assert.equal(tasks.target(tasks.groups(), null, 'local').id, 'local');
    assert.equal(tasks.target(tasks.groups(), null).id, 'eds:a');
});

test('turned off, no online list shows even if isled still has some', () => {
    assert.deepEqual(store({online: false}).tasks.groups().map(({id}) => id), ['local']);
});

test('a refusal is told in isled\'s words, and silence is no success', async () => {
    const refused = store({answer: {result: null, error: 'this list is read only'}});
    assert.deepEqual(await refused.tasks.setDone(refused.tasks.groups()[0].tasks[0], true), {why: 'This list is read only', unsure: false});
    const silent = store({answer: {result: null, error: null}});
    // It may be made yet: not to be sent again.
    assert.deepEqual(await silent.tasks.setDone(silent.tasks.groups()[0].tasks[0], true),
        {why: 'No answer yet · it may still go through', unsure: true});
    // Never sent (isled still starting): what was typed is not lost.
    const early = store({answer: {result: null, error: null, unsent: true}});
    assert.deepEqual(await early.tasks.add(early.tasks.groups()[0], 'New'), {why: 'Isle is not ready · try again', unsure: false});
    const fine = store();
    assert.equal(await fine.tasks.setDone(fine.tasks.groups()[0].tasks[0], true), null);
});

/** Settings that hold what is set, and a daemon whose `Suggest` gives `answers` in turn. */
function first(...answers) {
    const held = {'online-tasks': true, 'tasks-offered': false, 'task-lists': []};
    const get = key => held[key];
    const set = (key, value) => (held[key] = value);
    let asked = 0;
    const daemon = {state: {}, attemptQuietly: async () => (asked++, answers.shift())};
    return {held, asked: () => asked,
        tasks: new TaskStore(daemon, {get_boolean: get, get_strv: get, set_boolean: set, set_strv: set})};
}

test('the lists worth it are chosen once, and asked for again only when that failed', async () => {
    const {tasks, held, asked} = first({result: null, error: 'the list didn\'t answer'}, {result: [['eds:a']], error: null});
    await tasks.suggest();
    assert.deepEqual([held['task-lists'], held['tasks-offered']], [[], false]);
    await tasks.suggest();
    assert.deepEqual([held['task-lists'], held['tasks-offered']], [['eds:a'], true]);
    // All turned off since: that is the user's choice.
    held['task-lists'] = [];
    await tasks.suggest();
    assert.equal(asked(), 2);
    assert.deepEqual(held['task-lists'], []);
});

test('turned off while the accounts answered, no list is chosen', async () => {
    const {tasks, held} = first({result: [['eds:a']], error: null});
    const asking = tasks.suggest();
    held['online-tasks'] = false;
    await asking;
    assert.deepEqual(held['task-lists'], []);
});

test('a task is timed where it is kept', async () => {
    const {tasks, calls} = store();
    const [work] = tasks.groups();
    await tasks.track(work.tasks[0]);
    await tasks.stopTracking(work.tasks[0]);
    assert.deepEqual(calls, [
        ['onlineTasks', 'StartTracking', 'eds:a', 'u1'],
        ['onlineTasks', 'StopTracking', 'eds:a', 'u1'],
    ]);
});
