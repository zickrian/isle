// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {closedCount, countTotal, countsOf, drawn, dueChoices, dueLabel, holds, groupsOf, isSuperProductivity, layoutOf, listsOn, mayChange, outOfReach, readable, shownTasks, spentNow, stateWord,
    target, trackedOf, withPending, timedParts, titleRoom,
} from '../../gnome-extension/src/taskRules.js';

const TODAY = '2026-12-24';
const CAN = {add: true, complete: true, rename: true, remove: true};
const local = (...titles) => titles.map((title, at) => ({id: at + 1, title, done: false}));
const task = (id, day = null, more = {}) => ({id, title: id, due: day && {day, time: null}, recurring: false, ...more});
const list = (id, tasks, more = {}) => ({id, name: id, account: `${id}@example.org`, color: '#4285f4', can: CAN, state: 'ready', tasks, ...more});
const titles = tasks => tasks.map(({title}) => title);

test('this computer\'s reminders are a list only while there are any beside online ones', () => {
    assert.deepEqual(groupsOf([], []).map(({id}) => id), ['local']);
    assert.deepEqual(groupsOf(local('Water'), []).map(({id}) => id), ['local']);
    assert.deepEqual(groupsOf([], [list('eds:a', [])]).map(({id}) => id), ['eds:a']);
    assert.deepEqual(groupsOf([{id: 1, title: 'Done', done: true}], [list('eds:a', [])]).map(({id}) => id), ['eds:a']);
    assert.deepEqual(groupsOf(local('Water'), [list('eds:a', [])]).map(({id}) => id), ['eds:a', 'local']);
});

test('lists of one name are told apart by their account, and one that is gone says so', () => {
    const named = (id, name, account) => list(id, [], {name, account});
    const names = groupsOf([], [named('eds:a', 'Tasks', 'ana@example.org'), named('eds:b', 'Tasks', 'bo@example.org'), named('eds:c', 'Work', 'x'),
        named('eds:d', '', '')]).map(({name}) => name);
    assert.deepEqual(names, ['Tasks · ana', 'Tasks · bo', 'Work', 'Removed list']);
});

test('a task\'s key is its own even when two lists use one id', () => {
    const groups = groupsOf(local('x'), [list('eds:a', [task('1')]), list('eds:b', [task('1')])]);
    assert.equal(new Set(groups.flatMap(({tasks}) => tasks.map(({key}) => key))).size, 3);
});

test('today is what is due by now, and this computer\'s reminders, which have no day', () => {
    const groups = groupsOf(local('Water'), [
        list('eds:a', [task('late', '2026-12-20'), task('tomorrow', '2026-12-25'), task('someday')]),
        list('eds:b', [task('now', TODAY)]),
    ]);
    assert.deepEqual(titles(shownTasks(groups, {show: 'today', today: TODAY})), ['late', 'now', 'Water']);
    assert.deepEqual(titles(shownTasks(groups, {show: 'all', today: TODAY})), ['late', 'now', 'tomorrow', 'someday', 'Water']);
});

test('a list looked into shows all it has left, whatever is due', () => {
    const groups = groupsOf([], [list('eds:a', [task('someday')]), list('eds:b', [task('now', TODAY)])]);
    assert.deepEqual(titles(shownTasks(groups, {show: 'today', today: TODAY, picked: 'eds:a'})), ['someday']);
    // Gone since it was looked into: back to all.
    assert.deepEqual(titles(shownTasks(groups, {show: 'today', today: TODAY, picked: 'eds:gone'})), ['now']);
});

test('a huge online list is drawn in part, the soonest, and this computer\'s reminders whole', () => {
    const many = Array.from({length: 1000}, (_, at) => task(`${at}`));
    const online = shownTasks(groupsOf([], [list('eds:a', many)]), {show: 'all', today: TODAY});
    assert.deepEqual([drawn(online).tasks.length, drawn(online).left], [100, 900]);
    assert.equal(drawn(online).tasks[0].id, '0');
    const here = shownTasks(groupsOf(local(...many.map(({title}) => title)), []), {show: 'all', today: TODAY});
    assert.deepEqual([drawn(here).tasks.length, drawn(here).left], [1000, 0]);
});

test('this computer\'s reminders alone keep the order they were added in', () => {
    const groups = groupsOf([{id: 2, title: 'a', done: false}, {id: 1, title: 'b', done: false}], []);
    assert.deepEqual(titles(shownTasks(groups, {show: 'today', today: TODAY})), ['b', 'a']);
});

test('one account is one list, more are lists beside tasks, and Settings may choose', () => {
    const one = groupsOf([], [list('eds:a', [], {account: 'me'}), list('eds:b', [], {account: 'me'})]);
    const two = groupsOf(local('Water'), [list('eds:a', [])]);
    assert.equal(layoutOf('auto', one), 'list');
    assert.equal(layoutOf('auto', two), 'split');
    assert.equal(layoutOf('cards', one), 'cards');
    assert.equal(layoutOf('nonsense', two), 'split');
    // Nothing online: as Reminders always were, whatever was chosen.
    assert.equal(layoutOf('cards', groupsOf(local('Water'), [])), 'list');
});

test('a new reminder goes to the list looked into, else this computer, else the first that takes it', () => {
    const readOnly = list('eds:ro', [], {can: {...CAN, add: false}});
    const down = list('eds:down', [], {state: 'offline'});
    const groups = groupsOf([], [readOnly, down, list('eds:a', [])]);
    assert.equal(target(groups, null).id, 'eds:a');
    assert.equal(target(groups, 'eds:ro'), null);
    assert.equal(target(groups, 'eds:down'), null);
    assert.equal(target(groupsOf(local('Water'), [list('eds:a', [])]), null).id, 'local');
    assert.equal(target(groupsOf(local('Water'), [list('eds:a', [])]), 'eds:a').id, 'eds:a');
});

test('a new reminder goes to the list chosen in Settings, unless another is looked into or it takes none', () => {
    const groups = groupsOf(local('Water'), [list('eds:a', []), list('eds:b', []), list('eds:down', [], {state: 'offline'})]);
    assert.equal(target(groups, null, 'eds:b').id, 'eds:b');
    assert.equal(target(groups, 'eds:a', 'eds:b').id, 'eds:a');
    assert.equal(target(groups, null, 'eds:down').id, 'local');
    assert.equal(target(groups, null, 'eds:off').id, 'local');
    // This computer, chosen, is there with nothing left on it too.
    const empty = groupsOf([], [list('eds:a', [])], 'local');
    assert.equal(target(empty, null, 'local').id, 'local');
    assert.equal(target(groupsOf([], [list('eds:a', [])], 'eds:a'), null, 'eds:a').id, 'eds:a');
    assert.equal(groupsOf([], [list('eds:a', [])], '').length, 1);
});

test('a task is changed only where its list allows it and answers, and never one that repeats', () => {
    const may = (more, also) => mayChange(groupsOf([], [list('eds:a', [task('1', null, also)], more)])[0].tasks[0], 'complete');
    assert.ok(may({}, {}));
    assert.ok(!may({}, {recurring: true}));
    assert.ok(!may({state: 'offline'}, {}));
    assert.ok(!may({can: {...CAN, complete: false}}, {}));
});

test('when a task is due reads short', () => {
    const at = (day, time = null) => dueLabel({day, time}, TODAY);
    assert.deepEqual(at('2026-12-23'), {text: 'Yesterday', late: true});
    assert.deepEqual(at('2026-12-01'), {text: '1 Dec', late: true});
    assert.deepEqual(at(TODAY), {text: 'Today', late: false});
    assert.deepEqual(at(TODAY, '16:30'), {text: '16:30', late: false});
    assert.deepEqual(at('2026-12-25'), {text: 'Tomorrow', late: false});
    assert.deepEqual(at('2026-12-28'), {text: 'Mon', late: false});
    assert.equal(dueLabel({day: TODAY, time: '16:30'}, TODAY, time => `at ${time}`).text, 'at 16:30');
    // A week on, the weekday would read as this one.
    assert.deepEqual(at('2026-12-31'), {text: '31 Dec', late: false});
    assert.deepEqual(at('2028-01-12'), {text: '12 Jan 2028', late: false});
    assert.deepEqual(dueLabel(null, TODAY), {text: '', late: false});
});

test('the closed island\'s count has something on both sides or on neither', () => {
    const many = (id, count) => list(id, Array.from({length: count}, (_, at) => task(`${at}`, TODAY)));
    const count = lists => closedCount(groupsOf([], lists), {show: 'today', today: TODAY});
    assert.equal(count([]), null);
    assert.equal(count([list('eds:a', [task('later', '2027-01-01')])]), null);
    assert.deepEqual(count([many('eds:a', 5)]), {left: {dots: ['#4285f4'], text: ''}, right: {dots: [], text: '5'}});
    assert.deepEqual(count([many('eds:a', 3), many('eds:b', 2)]),
        {left: {dots: ['#4285f4'], text: '3'}, right: {dots: ['#4285f4'], text: '2'}});
    const four = count(['a', 'b', 'c', 'd'].map(id => many(`eds:${id}`, 40)));
    assert.equal(four.left.dots.length, 3);
    assert.equal(four.right.text, '99+');
    for (let lists = 1; lists <= 5; lists++) {
        for (const size of [1, 12, 120]) {
            const {left, right} = count(Array.from({length: lists}, (_, at) => many(`eds:${at}`, size)));
            for (const side of [left, right])
                assert.ok(side.dots.length || side.text, `${lists} lists of ${size}`);
        }
    }
});

test('lists with nothing to show are not counted', () => {
    const groups = groupsOf([], [list('eds:a', [task('1', TODAY)]), list('eds:b', [])]);
    assert.deepEqual(withPending(groups, {show: 'today', today: TODAY}).map(({group, count}) => [group.id, count]), [['eds:a', 1]]);
});

test('each list counts all it has left, whichever is looked into, and the first row what shows of them all', () => {
    const groups = groupsOf(local('Water'), [list('eds:a', [task('1', TODAY), task('2', '2027-01-05'), task('3')]), list('eds:b', [task('4')])]);
    const today = {show: 'today', today: TODAY};
    assert.deepEqual(countsOf(groups, today), {every: 2, lists: [3, 1, 1]});
    assert.deepEqual(countsOf(groups, {...today, picked: 'eds:b'}), {every: 2, lists: [3, 1, 1]});
    assert.deepEqual(countsOf(groups, {...today, show: 'all'}), {every: 5, lists: [3, 1, 1]});
});

test('a task done here is not counted while its account takes it', () => {
    const groups = groupsOf([], [list('eds:a', [task('1', TODAY), task('2')])]);
    assert.deepEqual(countsOf(groups, {show: 'today', today: TODAY}, new Set([groups[0].tasks[0].key])), {every: 0, lists: [1]});
});

test('a list out of reach says so in place of its figure', () => {
    const groups = groupsOf([], [list('eds:a', [task('1', TODAY)], {state: 'offline'}), list('eds:b', [], {state: 'loading'})]);
    assert.deepEqual(countsOf(groups, {show: 'today', today: TODAY}).lists, ['Offline', 0]);
});

test('a list\'s colour can be seen on black, and one that is none is grey', () => {
    assert.equal(readable('#9fe1e7'), '#9fe1e7');
    for (const dark of ['#000000', '#0b1f4d', '#3b0000']) {
        const [r, g, b] = readable(dark).match(/[0-9a-f]{2}/g).map(hex => parseInt(hex, 16));
        assert.ok(0.2126 * r + 0.7152 * g + 0.0722 * b >= 110, dark);
    }
    // Never put into a style as it came.
    for (const bad of ['', 'red; background: url(x)', '#12345', null, undefined])
        assert.equal(readable(bad), '#c8c8cc');
    assert.equal(readable('#4285F4FF'), '#4285f4');
});

const SP = {account: 'Super Productivity', can: {...CAN, track: true}};
const timing = (id, more = {}) => ({task: id, title: id, color: '#4285f4', spent_ms: 1000, estimate_ms: 0, at_ms: 5000, ...more});

test('each source shows only while its own switch is on', () => {
    const lists = [list('eds:a', []), list('sp:p', [], SP)];
    const ids = on => listsOn(lists, on).map(({id}) => id);
    assert.deepEqual(ids({accounts: true, superProductivity: true}), ['eds:a', 'sp:p']);
    assert.deepEqual(ids({accounts: false, superProductivity: true}), ['sp:p']);
    assert.deepEqual(ids({accounts: true, superProductivity: false}), ['eds:a']);
    assert.deepEqual(listsOn(null, {accounts: true, superProductivity: true}), []);
});

test('Super Productivity\'s projects stand beside their tasks, once there are two', () => {
    const projects = groupsOf([], [list('sp:a', [], SP), list('sp:b', [], SP)]);
    assert.equal(layoutOf('auto', projects), 'split');
    assert.equal(layoutOf('auto', projects.slice(1)), 'list');
    assert.equal(layoutOf('list', projects), 'list');
});

test('the task being timed shows whatever its day', () => {
    const groups = groupsOf([], [list('sp:a', [task('later', '2027-01-09'), task('timed')], {...SP, tracked: timing('timed')})]);
    assert.deepEqual(titles(shownTasks(groups, {show: 'today', today: TODAY})), ['timed']);
});

test('the task being timed is told with its list\'s colour, and its time goes on', () => {
    assert.equal(trackedOf([list('sp:a', [])]), null);
    const tracked = trackedOf([list('eds:a', []), list('sp:a', [], {...SP, tracked: timing('t', {estimate_ms: 4000})})]);
    assert.deepEqual([tracked.title, tracked.color], ['t', '#4285f4']);
    assert.deepEqual(spentNow(tracked, 6000), {ms: 2000, share: 0.5});
    // Past what was estimated the ring stays full; a clock put back takes no time off.
    assert.deepEqual(spentNow(tracked, 60000), {ms: 56000, share: 1});
    assert.deepEqual(spentNow(tracked, 1000), {ms: 1000, share: 0.25});
    assert.equal(spentNow({...tracked, estimate_ms: 0}, 6000).share, null);
});

test('lists out of reach say why, Super Productivity\'s all as one', () => {
    const why = (...lists) => outOfReach(groupsOf([], lists));
    const down = (id, state, more = {}) => list(id, [], {state, ...more});
    assert.equal(why(list('eds:a', []), down('eds:b', 'loading')), '');
    assert.equal(why(down('eds:a', 'offline')), 'eds:a is out of reach');
    assert.equal(why(down('eds:a', 'offline'), down('eds:b', 'offline')), '2 lists are out of reach');
    assert.equal(why(down('eds:a', 'signed-out')), 'Sign in to eds:a@example.org again in Online Accounts');
    assert.equal(why(down('eds:a', 'unavailable', {name: ''})), 'A list’s account was removed · turn it off in Settings');
    assert.equal(why(down('sp:a', 'offline', SP), down('sp:b', 'offline', SP)), 'Super Productivity isn’t open, or its local REST API is off');
    assert.equal(why(down('sp:a', 'signed-out', SP)), 'Paste Super Productivity’s access token in Isle’s Settings');
    assert.equal(why(down('sp:a', 'locked', SP)), 'Unlock your keyring, which holds Super Productivity’s access token');
    assert.equal(why(down('sp:a', 'unavailable', SP)), 'Super Productivity isn’t answering');
    assert.equal(why(down('sp:a', 'offline', SP), down('eds:b', 'offline')), '2 lists are out of reach');
    const [closed, signedOut, away] = groupsOf([], [down('sp:a', 'offline', SP), down('sp:b', 'signed-out', SP), down('eds:a', 'offline')]);
    assert.deepEqual([closed, signedOut, away].map(stateWord), ['Closed', 'No token', 'Offline']);
});

test('Super Productivity is known by its app\'s id, however it was installed', () => {
    for (const id of ['com.super_productivity.SuperProductivity.desktop', 'superproductivity.desktop', 'super-productivity_super-productivity.desktop', 'Super Productivity'])
        assert.ok(isSuperProductivity(id), id);
    for (const id of ['org.gnome.Nautilus.desktop', '', null, undefined])
        assert.ok(!isSuperProductivity(id));
});

test('a timed task with its title has it left of the clock, its mark by its time, and the song on the right', () => {
    assert.deepEqual(timedParts({leads: true, titled: true, music: false}), {left: ['title'], right: ['mark', 'time']});
    assert.deepEqual(timedParts({leads: true, titled: true, music: true}), {left: ['title'], right: ['mark', 'time']});
});

test('a timed task without its title has its mark left of the clock, after the cover of a song', () => {
    assert.deepEqual(timedParts({leads: true, titled: false, music: false}), {left: ['mark'], right: ['time']});
    assert.deepEqual(timedParts({leads: true, titled: false, music: true}), {left: ['cover', 'mark'], right: ['time']});
});

test('without its title, beside an agent, a timed task is as the timer: its mark and its time on the left', () => {
    for (const music of [true, false])
        assert.deepEqual(timedParts({leads: true, titled: false, music, beside: true}), {left: ['mark', 'time'], right: []});
    assert.deepEqual(timedParts({leads: true, titled: true, music: false, beside: true}), {left: ['title'], right: ['mark', 'time']});
});

test('a timed task after a recording or a call is all on the right, without its title', () => {
    for (const titled of [true, false]) {
        for (const music of [true, false])
            assert.deepEqual(timedParts({leads: false, titled, music}), {left: [], right: ['mark', 'time']});
    }
});

test('a timed task\'s title takes as much as the other side, and never too little to be read', () => {
    assert.equal(titleRoom(45, 64), 64);
    assert.equal(titleRoom(80, 64), 80);
    assert.equal(titleRoom(117, 64), 117);
});

test('beside a song the closed island has one figure for every list, with the colours of those with something left', () => {
    const colors = ['#ff5252', '#29a1aa', '#f5b62e', '#8f7cff'];
    const total = counts => countTotal(groupsOf([], counts.map((count, at) =>
        list(`eds:${at}`, Array.from({length: count}, (_, each) => task(`${each}`, TODAY)), {color: colors[at]}))), {show: 'today', today: TODAY});
    assert.deepEqual(total([3]), {dots: ['#ff5252'], text: '3'});
    assert.deepEqual(total([3, 0, 9]), {dots: ['#ff5252', '#f5b62e'], text: '12'});
    assert.deepEqual(total([60, 40, 1, 1]), {dots: colors.slice(0, 3), text: '99+'});
    assert.equal(total([0, 0]), null);
});

test('the days most picked are a press away: today, tomorrow, the start of next week, never', () => {
    const days = (today, weekStart) => dueChoices(today, weekStart).map(({day}) => day);
    // A Thursday, in a week from Monday and in one from Sunday.
    assert.deepEqual(days(TODAY, 1), ['2026-12-24', '2026-12-25', '2026-12-28', '']);
    assert.deepEqual(days(TODAY, 0), ['2026-12-24', '2026-12-25', '2026-12-27', '']);
    // On the week's first day, the next is a week away; on its last, tomorrow is that day, and is said once.
    assert.deepEqual(days('2026-12-28', 1), ['2026-12-28', '2026-12-29', '2027-01-04', '']);
    assert.deepEqual(days('2026-12-27', 1), ['2026-12-27', '2026-12-28', '2027-01-04', '']);
    assert.deepEqual(dueChoices(TODAY, 1).map(({name}) => name), ['Today', 'Tomorrow', 'Next week', 'No date']);
});

test('one added elsewhere than on show is told apart, to say where it went', () => {
    const [work, here] = groupsOf(local('Water'), [list('eds:a', [])]);
    const today = {show: 'today', today: TODAY, picked: null};
    assert.equal(holds(today, work, TODAY), true);
    assert.equal(holds(today, work, '2026-12-25'), false);
    assert.equal(holds(today, work, ''), false);
    assert.equal(holds(today, here, ''), true);
    assert.equal(holds({...today, show: 'all'}, work, ''), true);
    assert.equal(holds({...today, picked: 'eds:a'}, work, ''), true);
    assert.equal(holds({...today, picked: 'local'}, work, TODAY), false);
});

test('a new reminder goes where it was sent on the page, before anywhere else, while that takes one', () => {
    const groups = groupsOf(local('Water'), [list('eds:a', []), list('eds:down', [], {state: 'offline'})]);
    assert.equal(target(groups, 'local', '', 'eds:a').id, 'eds:a');
    assert.equal(target(groups, null, 'eds:a', 'local').id, 'local');
    assert.equal(target(groups, 'eds:a', '', 'eds:down').id, 'eds:a');
    assert.equal(target(groups, 'eds:a', '', 'eds:gone').id, 'eds:a');
});
