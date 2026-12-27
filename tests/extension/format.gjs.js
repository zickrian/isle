// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import GLib from 'gi://GLib';

import {answerPlain, clockParts, gnomeShowsSeconds, hoursMinutes, localDateTime, resets, setClockFormat, showsSeconds, shortcutLabel, songTimes, timeOfDay, uses12Hour, weekendDays} from '../../gnome-extension/src/format.js';

let failures = 0;
// Prints a failure and counts it; JSON compares arrays by value.
function check(what, actual, expected) {
    if (JSON.stringify(actual) === JSON.stringify(expected))
        return;
    failures++;
    printerr(`FAIL ${what}: ${JSON.stringify(actual)}, wanted ${JSON.stringify(expected)}`);
}

check('Super+I', shortcutLabel('<Super>i'), 'Super+I');
check('Ctrl+Alt+Space', shortcutLabel('<Primary><Alt>space'), 'Ctrl+Alt+Space');
check('no shortcut', shortcutLabel(''), '');
check('app time in seconds', hoursMinutes(29_999), '<1m');
check('app time at half a minute', hoursMinutes(30_000), '<1m');
check('app time just under a minute', hoursMinutes(59_999), '<1m');
check('app time of a minute', hoursMinutes(60_000), '1m');
check('app time in minutes', hoursMinutes(25 * 60_000), '25m');
check('app time in hours', hoursMinutes(75 * 60_000), '1h 15m');
setClockFormat('24h');
const now = localDateTime(new Date(2026, 11, 25, 10, 0)).to_unix() * 1000;
const inMinutes = (minutes, how) => resets(now + minutes * 60_000, {now, ...how});
check('a limit resets in', inMinutes(80), 'resets in 1h 20m');
check('a limit resets in, short', inMinutes(80, {short: true}), '1h 20m');
check('a limit resets at', inMinutes(80, {shows: 'time'}), 'resets 11:20');
check('a limit resets on another day', inMinutes(2 * 1440 + 60, {shows: 'time', short: true}), 'Sun 11:00');
check('a limit resets, both', inMinutes(2 * 1440 + 60, {shows: 'both'}), 'resets in 2d 1h · Sun 11:00');
check('a limit resets, both, short', inMinutes(12, {shows: 'both', short: true}), '12m');
check('a limit resets now', inMinutes(-3, {shows: 'time'}), 'resets soon');
setClockFormat('system');
check('no app time', hoursMinutes(0), '0m');
check('weekend in Indonesia', weekendDays('id_ID.UTF-8'), [0, 6]);
check('weekend in Saudi Arabia', weekendDays('ar_SA.UTF-8'), [5, 6]);
check('weekend with no region', weekendDays('C.UTF-8'), [0, 6]);
check('bold in an answer', answerPlain('Playing **Late Night Blue** by The Harbor Trio.'), 'Playing Late Night Blue by The Harbor Trio.');
check('code and a list', answerPlain('Run `sudo apt update`:\n- first\n- second'), 'Run sudo apt update: • first • second');
check('plain stays', answerPlain('Two things today.'), 'Two things today.');
check('say json', answerPlain('{"say":"Something."}'), 'Something.');
check('say json fenced', answerPlain('```json\n{"say":"Hi there."}\n```'), 'Hi there.');

// The clock: AM or PM, smaller, only with a 12-hour clock (#25).
GLib.setenv('LC_TIME', 'C', true);
const afternoon = GLib.DateTime.new_local(2026, 10, 31, 15, 4, 0);
const morning = GLib.DateTime.new_local(2026, 10, 31, 9, 30, 0);
check('24-hour clock', clockParts(afternoon, false, false), {time: '15:04', meridiem: ''});
check('12-hour clock, afternoon', clockParts(afternoon, true, false), {time: '3:04', meridiem: 'PM'});
check('12-hour clock, morning', clockParts(morning, true, false), {time: '9:30', meridiem: 'AM'});
// Isle's Clock setting wins over GNOME's; 'system' asks GNOME again.
setClockFormat('12h');
check('Clock set to 12-hour', uses12Hour(), true);
setClockFormat('24h');
check('Clock set to 24-hour', uses12Hour(), false);
// Show AM/PM off (#101): the clocks drop it, lists keep it; a 24-hour clock is as it was.
setClockFormat('12h', false);
check('12-hour clock without AM/PM', clockParts(afternoon, undefined, false), {time: '3:04', meridiem: ''});
check('A time in a list keeps AM/PM', timeOfDay(afternoon), '3:04 PM');
setClockFormat('24h', false);
check('24-hour clock, Show AM/PM off', clockParts(afternoon, undefined, false), {time: '15:04', meridiem: ''});
setClockFormat('12h', true);
check('12-hour clock with AM/PM again', clockParts(afternoon, undefined, false), {time: '3:04', meridiem: 'PM'});
setClockFormat('system');
// GNOME's "seconds" on (#114): seconds on the clocks, AM/PM still apart; never in a list's time.
const withSeconds = GLib.DateTime.new_local(2026, 10, 31, 15, 4, 9);
check('24-hour clock with seconds', clockParts(withSeconds, false, true), {time: '15:04:09', meridiem: ''});
check('12-hour clock with seconds', clockParts(withSeconds, true, true), {time: '3:04:09', meridiem: 'PM'});
setClockFormat('24h');
check('A time in a list has no seconds', timeOfDay(withSeconds), '15:04');
setClockFormat('system');
// Unasked, as GNOME's setting says (only read here).
check('Seconds as GNOME says', clockParts(withSeconds, false).time, showsSeconds() ? '15:04:09' : '15:04');
// Settings → Clock → Seconds: Show and Hide whatever GNOME says; As system, GNOME's own.
setClockFormat('24h', true, 'show');
check('Seconds shown by Isle', [showsSeconds(), clockParts(withSeconds).time], [true, '15:04:09']);
setClockFormat('24h', true, 'hide');
check('Seconds hidden by Isle', [showsSeconds(), clockParts(withSeconds).time], [false, '15:04']);
setClockFormat('24h', true, 'system');
check('Seconds as GNOME again', showsSeconds(), gnomeShowsSeconds());
setClockFormat('system');

// A Date named as JS has it, also while GLib's zone has already moved (#113: the Calendar's header said the 7th
// under a grid on the 8th after a time-zone change).
GLib.setenv('TZ', 'Asia/Jakarta', true);
imports.system.clearDateCaches();
const lateEvening = new Date(2026, 11, 8, 1, 30, 15);
GLib.setenv('TZ', 'Europe/London', true);
check('JS still in the old zone', lateEvening.getDate(), 8);
check('GLib in the new zone', GLib.DateTime.new_now_local().get_utc_offset(), 0);
check('the day named is the Date\'s', localDateTime(lateEvening).format('%A %-d %B'), 'Tuesday 8 December');
check('the time named is the Date\'s', localDateTime(lateEvening).format('%H:%M:%S'), '01:30:15');
imports.system.clearDateCaches();
check('both zones moved', localDateTime(new Date(Date.UTC(2026, 11, 7, 18, 30))).format('%-d %H:%M'), '7 18:30');
GLib.unsetenv('TZ');
imports.system.clearDateCaches();

// A song's times as its player shows them: whole seconds gone, and whole seconds left ("−0:00" only at the end).
check('song start', songTimes(0, 354_000), ['0:00', '\u22125:54']);
check('song half a second in', songTimes(500, 354_000), ['0:00', '\u22125:54']);
check('song just before a second', songTimes(59_999, 354_000), ['0:59', '\u22124:55']);
check('song on a second', songTimes(60_000, 354_000), ['1:00', '\u22124:54']);
check('song in its last second', songTimes(353_999, 354_000), ['5:53', '\u22120:01']);
check('song at its end', songTimes(354_000, 354_000), ['5:54', '\u22120:00']);
check('song of 5:54.6 near its end', songTimes(354_200, 354_600), ['5:54', '\u22120:01']);
check('song of 5:54.6 at its end', songTimes(354_600, 354_600), ['5:54', '\u22120:00']);
check('song of an hour', songTimes(3_599_500, 3_600_000), ['59:59', '\u22120:01']);
check('stream with no length', songTimes(61_500, 0), ['1:01', '']);

if (failures)
    imports.system.exit(1);
print('format: all passed');
