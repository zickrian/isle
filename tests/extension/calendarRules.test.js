// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {REMINDER_LATE_MS, agendaMarks, alarmKey, alarmsDone, durationText, hiddenRows, hiddenText, nextEventAlarm,
    nextWholeHour, parseReminderId, spanOf, standsInFor, suggestedTimes, untilText} from '../../gnome-extension/src/calendarRules.js';

const MINUTE = 60 * 1000;
const NOW = new Date(2026, 9, 28, 8, 45).getTime();
const at = (hours, minutes = 0, day = 28) => new Date(2026, 9, day, hours, minutes);
const seconds = date => Math.floor(date.getTime() / 1000);

/** A desktop event as the Calendar page lists it; GNOME's id is "calendar\nevent\nrecurrence". */
const event = (start, {uid = 'standup', rid = '', allDay = false} = {}) =>
    ({id: `work\n${uid}\n${rid}`, title: 'Standup', start, allDay});
/** What standsInFor knows of Isle's alerts: a 5 minute lead, nothing alarmed or shown yet. */
const state = (more = {}) => ({leadMs: 5 * MINUTE, now: NOW, alarmed: new Set(), shown: new Set(), ...more});

test('the span asked for holds every range given', () => {
    assert.equal(spanOf([null, null]), null);
    const grid = [at(0, 0, 1), at(0, 0, 40)];
    const isle = [at(0, 0, 28), at(0, 0, 30)];
    assert.deepEqual(spanOf([grid, null]), grid);
    assert.deepEqual(spanOf([grid, isle]), grid);
    // Isle on next month while GNOME's grid shows this one: both, so neither loses its events.
    const next = [at(0, 0, 32), at(0, 0, 62)];
    assert.deepEqual(spanOf([grid, next]), [grid[0], next[1]]);
    // The same span again for the same ranges, so GNOME's source sees no change.
    assert.equal(spanOf([grid, isle])[0].getTime(), spanOf([grid, isle])[0].getTime());
});

test('Evolution\'s reminder id is read with or without its recurrence', () => {
    assert.deepEqual(parseReminderId(`work\nstandup\n${seconds(at(8, 45))}`),
        {calendar: 'work', uid: 'standup', rid: null, alarmMs: at(8, 45).getTime()});
    assert.deepEqual(parseReminderId(`work\nstandup\n20261029T090000\n${seconds(at(9, 0))}`),
        {calendar: 'work', uid: 'standup', rid: '20261029T090000', alarmMs: at(9, 0).getTime()});
    // No alarm instance: Evolution writes -1.
    assert.equal(parseReminderId('work\nstandup\n-1').alarmMs, null);
    for (const id of [undefined, '', 'work', 'work\nstandup', '\nstandup\n1', 'work\n\n1'])
        assert.equal(parseReminderId(id), null);
});

test('a reminder of an event whose alert is still to come is Isle\'s', () => {
    const reminder = parseReminderId(`work\nstandup\n${seconds(at(8, 45))}`);
    assert.equal(standsInFor(reminder, [event(at(9, 0))], state()), true);
    // Another event, another calendar, an all-day one, or an advance reminder with start-only alerts.
    assert.equal(standsInFor(reminder, [event(at(9, 0), {uid: 'review'})], state()), false);
    assert.equal(standsInFor(parseReminderId(`home\nstandup\n${seconds(at(8, 45))}`), [event(at(9, 0))], state()), false);
    assert.equal(standsInFor(reminder, [event(at(0, 0), {allDay: true})], state()), false);
    assert.equal(standsInFor(reminder, [event(at(9, 0))], state({leadMs: 0})), false);
    assert.equal(standsInFor(null, [event(at(9, 0))], state()), false);
});

test('an earlier heads-up stays the desktop\'s', () => {
    // An hour before, with a 5 minute lead: not about when Isle's alert goes.
    const hour = parseReminderId(`work\nstandup\n${seconds(at(8, 0))}`);
    assert.equal(standsInFor(hour, [event(at(9, 0))], state({now: at(8, 0).getTime()})), false);
    // Seen only later (Isle started after it came): still an hour before by its own time.
    assert.equal(standsInFor(hour, [event(at(9, 0))], state()), false);
});

test('an event Isle never alerted keeps its reminder', () => {
    // Logged in during the meeting: begun before Isle looked, so no alert of Isle's.
    const late = parseReminderId(`work\nstandup\n${seconds(at(8, 45))}`);
    const begun = state({now: at(9, 5).getTime()});
    assert.equal(standsInFor(late, [event(at(9, 0))], begun), false);
    // Alarmed but never on screen (Do Not Disturb then, or cleared at a lock): the desktop's reminder stays.
    const startsSoon = event(at(9, 0));
    const alarmed = new Set([alarmKey(startsSoon, 'advance')]);
    const reminder = parseReminderId(`work\nstandup\n${seconds(at(8, 56))}`);
    assert.equal(standsInFor(reminder, [startsSoon], state({now: at(8, 56).getTime(), alarmed})), false);
    // At the start, use the start alert's visibility, independently of the advance alert.
    const shown = new Set(alarmed);
    const atStart = parseReminderId(`work\nstandup\n${seconds(at(9, 0))}`);
    const begunAt = at(9, 0).getTime();
    alarmed.add(alarmKey(startsSoon, 'start'));
    assert.equal(standsInFor(atStart, [startsSoon], state({now: begunAt, alarmed, shown})), false);
    shown.add(alarmKey(startsSoon, 'start'));
    assert.equal(standsInFor(atStart, [startsSoon], state({now: begunAt, alarmed, shown})), true);
    assert.equal(standsInFor(atStart, [startsSoon], state({now: begunAt, leadMs: 0, alarmed, shown})), true);
    assert.equal(standsInFor(atStart, [startsSoon], state({now: begunAt, leadMs: null, alarmed, shown})), false);
    const after = parseReminderId(`work\nstandup\n${seconds(new Date(at(9, 0).getTime() + REMINDER_LATE_MS))}`);
    assert.equal(standsInFor(after, [startsSoon], state({now: at(9, 15).getTime(), alarmed, shown})), false);
});

test('a timed event can alert before and at the start', () => {
    const meeting = event(at(10));
    for (const lead of [30, 60]) {
        const advance = nextEventAlarm([meeting], lead * MINUTE, NOW, new Set());
        assert.equal(advance.phase, 'advance');
        assert.equal(advance.at, meeting.start.getTime() - lead * MINUTE);
        const start = nextEventAlarm([meeting], lead * MINUTE, advance.at, new Set([advance.key]));
        assert.equal(start.phase, 'start');
        assert.equal(start.at, meeting.start.getTime());
        assert.equal(nextEventAlarm([meeting], lead * MINUTE, start.at, new Set([advance.key, start.key])), null);
    }
});

test('start-only, missed advance reminders, and simultaneous local events', () => {
    const start = at(10);
    const first = {ownId: 1, title: 'Standup', start};
    const second = {...first, ownId: 2};
    const allDay = {...first, allDay: true};
    const pending = {...first, pending: true};
    const firstAlarm = nextEventAlarm([allDay, pending, first, second], 0, NOW, new Set());
    assert.equal(firstAlarm.phase, 'start');
    assert.equal(firstAlarm.at, start.getTime());
    const secondAlarm = nextEventAlarm([first, second], 30 * MINUTE, +start + 100, new Set([firstAlarm.key]));
    assert.equal(secondAlarm.event, second);
    assert.equal(secondAlarm.phase, 'start');
    assert.equal(nextEventAlarm([second], 30 * MINUTE, +start + MINUTE, new Set()), null);
});

test('a recurring event\'s reminder is matched to its own occurrence', () => {
    const today = event(at(9, 0), {rid: '20261028T090000'});
    const tomorrow = event(at(9, 0, 29), {rid: '20261029T090000'});
    // "A day before" tomorrow's, coming as today's starts: not today's to take.
    const dayBefore = parseReminderId(`work\nstandup\n20261029T090000\n${seconds(at(9, 0))}`);
    const now = state({now: at(9, 0).getTime() - MINUTE});
    assert.equal(standsInFor(dayBefore, [today, tomorrow], now), false);
    // Today's own: Isle's.
    const own = parseReminderId(`work\nstandup\n20261028T090000\n${seconds(at(8, 45))}`);
    assert.equal(standsInFor(own, [today, tomorrow], state()), true);
    // Without a recurrence line, the event as a whole.
    const whole = parseReminderId(`work\nstandup\n${seconds(at(8, 45))}`);
    assert.equal(standsInFor(whole, [today, tomorrow], state()), true);
});

test('an event alerts before it and again as it starts', () => {
    const standup = event(at(9, 0));
    const lead = 5 * MINUTE;
    const first = nextEventAlarm([standup, event(at(10, 0), {uid: 'review'})], lead, at(8, 0).getTime(), new Set());
    assert.deepEqual([first.event, first.at, first.phase], [standup, at(8, 55).getTime(), 'advance']);
    // Once alerted before: at its start, before the next event's.
    const alarmed = new Set([first.key]);
    const second = nextEventAlarm([standup, event(at(10, 0), {uid: 'review'})], lead, at(8, 55).getTime(), alarmed);
    assert.deepEqual([second.event, second.at, second.phase], [standup, at(9, 0).getTime(), 'start']);
    // Both done: nothing more; all-day and pending events never alert.
    alarmed.add(second.key);
    assert.equal(nextEventAlarm([standup], lead, at(9, 0).getTime(), alarmed), null);
    assert.equal(nextEventAlarm([event(at(0, 0), {allDay: true}), {...event(at(9, 0)), pending: true}], lead,
        at(8, 0).getTime(), new Set()), null);
    // Planned again a moment after the start (the events changed then): the start's alert still comes, not later.
    const before = new Set([first.key]);
    assert.equal(nextEventAlarm([standup], lead, at(9, 0).getTime() + 5000, before).phase, 'start');
    assert.equal(nextEventAlarm([standup], lead, at(9, 0).getTime() + MINUTE, before), null);
});

test('the alert at the start is left out when the one before came as it started', () => {
    const standup = event(at(9, 0));
    // A minute's lead: a minute apart, both come.
    assert.deepEqual(alarmsDone(standup, 'advance', at(8, 59).getTime()), [alarmKey(standup, 'advance')]);
    // Late (the computer slept, or Isle started then): it already said "now".
    assert.deepEqual(alarmsDone(standup, 'advance', at(9, 0).getTime() - 1000),
        [alarmKey(standup, 'advance'), alarmKey(standup, 'start')]);
    assert.deepEqual(alarmsDone(standup, 'start', at(9, 0).getTime()), [alarmKey(standup, 'start')]);
});

test('Isle\'s alert stands in for the reminder written into the events it adds', () => {
    // isled writes TRIGGER:-PT5M with a 5 minute lead: the desktop reminds as Isle's alert goes.
    const standup = event(at(9, 0));
    const valarm = parseReminderId(`work\nstandup\n${seconds(at(8, 55))}`);
    // Before Isle's alert, and once it was on screen: Isle's.
    assert.equal(standsInFor(valarm, [standup], state({now: at(8, 55).getTime() - 500})), true);
    const shown = new Set([alarmKey(standup, 'advance')]);
    assert.equal(standsInFor(valarm, [standup], state({now: at(8, 55).getTime() + 500, alarmed: shown, shown})), true);
    // In the moment between Isle's alarm and its alert on screen, the reminder stays until the alert shows (then
    // the Notifications drop it: see `NotificationCenter.dropReminders`).
    assert.equal(standsInFor(valarm, [standup], state({now: at(8, 55).getTime() + 10, alarmed: shown})), false);
});

test('the Time form starts at now and ends at the next whole hour, within the day', () => {
    assert.deepEqual(suggestedTimes(new Date(2026, 11, 14, 0, 26)), {start: '00:26', end: '01:00'});
    assert.deepEqual(suggestedTimes(new Date(2026, 11, 14, 13, 0)), {start: '13:00', end: '14:00'});
    assert.deepEqual(suggestedTimes(new Date(2026, 11, 14, 21, 37)), {start: '21:37', end: '22:00'});
    assert.deepEqual(suggestedTimes(new Date(2026, 11, 14, 23, 0)), {start: '23:00', end: '23:59'});
    assert.deepEqual(suggestedTimes(new Date(2026, 11, 14, 23, 30)), {start: '23:30', end: '23:59'});
    // No minute after 23:59 in the day: no end.
    assert.deepEqual(suggestedTimes(new Date(2026, 11, 14, 23, 59)), {start: '23:59', end: ''});
});

test('a start gets the next whole hour as its end', () => {
    assert.equal(nextWholeHour(0), 60);
    assert.equal(nextWholeHour(9 * 60 + 15), 10 * 60);
    assert.equal(nextWholeHour(10 * 60), 11 * 60);
    assert.equal(nextWholeHour(23 * 60 + 58), 23 * 60 + 59);
    assert.equal(nextWholeHour(23 * 60 + 59), null);
});

test('an event row says how long it lasts, and the next one how soon it starts', () => {
    assert.equal(durationText(at(9), at(9, 15)), '15 min');
    assert.equal(durationText(at(9), at(10)), '1 h');
    assert.equal(durationText(at(10), at(11, 30)), '1 h 30 min');
    assert.equal(durationText(at(10), null), '');
    assert.equal(durationText(at(10), at(10)), '');
    assert.equal(untilText(at(14), at(13, 20)), 'in 40 min');
    assert.equal(untilText(at(14), at(13, 59, 30)), 'in 1 min');
    assert.equal(untilText(at(14), at(13)), 'in 1 h');
    assert.equal(untilText(at(18, 30), at(13, 20)), 'in 5 h');
});

test('the line at the time it is now comes after what began; the first event still to start is the next', () => {
    const day = [
        {allDay: true, start: at(0)},
        {start: at(9), end: at(9, 15)},
        {start: at(12), end: at(13, 30)},
        {start: at(13)},
        {start: at(15, 30), end: at(16)},
        {start: at(18)},
    ];
    assert.deepEqual(agendaMarks(day, at(13, 20)), {states: ['', 'over', 'now', 'over', 'next', ''], line: 4});
    assert.deepEqual(agendaMarks(day, at(8)), {states: ['', 'next', '', '', '', ''], line: 1});
    assert.deepEqual(agendaMarks(day, at(23)), {states: ['', 'over', 'over', 'over', 'over', 'over'], line: 6});
    // Starting this minute, it has begun.
    assert.deepEqual(agendaMarks([{start: at(9), end: at(10)}], at(9)), {states: ['now'], line: 1});
    assert.deepEqual(agendaMarks([], at(9)), {states: [], line: null});
});

test('rows out of sight are counted under the list: those below, at its end those above', () => {
    const tops = [0, 30, 60, 90, 120, 150], bottoms = [27, 57, 87, 117, 147, 177];
    assert.deepEqual(hiddenRows(tops, bottoms, 0, 117), {above: 0, below: 2});
    assert.deepEqual(hiddenRows(tops, bottoms, 30, 147), {above: 1, below: 1});
    assert.deepEqual(hiddenRows(tops, bottoms, 60, 177), {above: 2, below: 0});
    // Cut through a row, it counts as out of sight.
    assert.deepEqual(hiddenRows(tops, bottoms, 10, 100), {above: 1, below: 3});
    assert.equal(hiddenText({above: 0, below: 2}), '2 more · scroll');
    assert.equal(hiddenText({above: 1, below: 1}), '1 more · scroll');
    assert.equal(hiddenText({above: 2, below: 0}), '2 earlier · scroll up');
    assert.equal(hiddenText({above: 0, below: 0}), '');
});
