// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The Calendar page's rules that need nothing of GNOME, kept apart so tests run them anywhere (tests/).

/** A desktop reminder Isle's alert stands in for comes at most this long before the alert, or after the start. */
export const REMINDER_EARLY_MS = 30 * 60 * 1000;
export const REMINDER_LATE_MS = 15 * 60 * 1000;

/** One [begin, end) holding each of `ranges` ([begin, end) Dates, or null); null when there are none. */
export function spanOf(ranges) {
    const known = ranges.filter(Boolean);
    if (!known.length)
        return null;
    return [new Date(Math.min(...known.map(([begin]) => begin))), new Date(Math.max(...known.map(([, end]) => end)))];
}

/** An event's occurrence as the alarms know it: GNOME's id (or the title) and its start in ms. */
export function occurrenceKey(event) {
    return `${event.id ?? event.title}@${event.start.getTime()}`;
}

/** A calendar reminder's id ("calendar\nevent\n[recurrence\n]alarm time": Evolution's, or since GNOME 51 the shell's)
 * as {calendar, uid, rid, alarmMs}; `rid` is null for a reminder of the whole event, `alarmMs` null when unknown. */
export function parseReminderId(id) {
    const lines = String(id ?? '').split('\n');
    const [calendar, uid] = lines;
    if (lines.length < 3 || !calendar || !uid)
        return null;
    const seconds = Number(lines.at(-1));
    return {calendar, uid, rid: lines.length > 3 ? lines[2] : null, alarmMs: seconds > 0 ? seconds * 1000 : null};
}

/** Whether Isle's own alert stands in for `reminder` (see `parseReminderId`), among the `events` of today and
 * tomorrow: the same occurrence, a reminder about when its alert goes, and that alert still to come or shown. */
export function standsInFor(reminder, events, {leadMs, now, alarmed, shown}) {
    if (!reminder || !leadMs)
        return false;
    return events.some(event => {
        // GNOME's id: the calendar, the event and its recurrence (empty for a single one), a line each.
        const [calendar, uid, rid = ''] = event.id?.split('\n') ?? [];
        if (event.allDay || calendar !== reminder.calendar || uid !== reminder.uid ||
            (reminder.rid !== null && reminder.rid !== rid))
            return false;
        // An earlier heads-up (an hour, a day before) or one long after the start is the desktop's own.
        const ahead = event.start.getTime() - (reminder.alarmMs ?? now);
        if (ahead > leadMs + REMINDER_EARLY_MS || ahead <= -REMINDER_LATE_MS)
            return false;
        // Not alerted (begun before Isle looked, or Do Not Disturb then): the desktop's reminder stays.
        const key = occurrenceKey(event);
        return shown.has(key) || (!alarmed.has(key) && event.start.getTime() > now);
    });
}

/** The right column's height: its sections' `heights` stacked with `spacing` between them. */
export function agendaHeight(heights, spacing) {
    return heights.reduce((sum, height) => sum + height, 0) + spacing * Math.max(0, heights.length - 1);
}

/** The page's height in CSS pixels: what its column needs (`content`), never less than `base` (Size's) and, when
 * the display has `room` (null: no limit), no more than that, unless `base` is already more. */
export function pageHeightFor({base, room, content}) {
    return Math.max(base, Math.min(Math.ceil(content), room ?? Infinity));
}

/** Where the agenda scrolls for a row at [top, bottom) (content coordinates): the row at the top, as far as the
 * list goes. */
export function rowScrollTarget(top, {pageSize, upper}) {
    return Math.max(0, Math.min(top, upper - pageSize));
}

/** The event dot to light for `rows` ([top, bottom) in content coordinates) at scroll `value`: the first row still
 * showing, or at the end of the list the lowest row in view (rows near the end can't reach the top). -1 before layout. */
export function activeRowIndex(rows, {value, pageSize, upper}) {
    if (!rows.length || rows.every(([top, bottom]) => bottom <= top))
        return -1;
    if (value >= upper - pageSize - 1) {
        const lowest = rows.findLastIndex(([top]) => top < value + pageSize - 1);
        return Math.max(0, lowest);
    }
    const first = rows.findIndex(([, bottom]) => bottom > value + 1);
    return first < 0 ? rows.length - 1 : first;
}

/** GNOME Calendar's `--uuid` for an event id from GNOME Shell's event source: "source\nuid\nrid" (rid empty unless the
 * event recurs) becomes "source:uid" or "source:uid:rid". */
export function calendarUuid(id) {
    return String(id ?? '').split('\n').filter(Boolean).join(':');
}
