// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** A desktop reminder Isle's alert stands in for comes at most this long before the alert, or after the start. */
export const REMINDER_EARLY_MS = 30 * 60 * 1000;
export const REMINDER_LATE_MS = 15 * 60 * 1000;
/** Planned again this long after an event started (its events changed, the computer woke), its alert at the start
 * still comes. */
const START_GRACE_MS = 60 * 1000;

/** One [begin, end) holding each of `ranges` ([begin, end) Dates, or null); null when there are none. */
export function spanOf(ranges) {
    const known = ranges.filter(Boolean);
    if (!known.length)
        return null;
    return [new Date(Math.min(...known.map(([begin]) => begin))), new Date(Math.max(...known.map(([, end]) => end)))];
}

/** An event's occurrence as the alarms know it: GNOME's id (or the title) and its start in ms. */
export function occurrenceKey(event) {
    const identity = event.ownId == null ? event.id ?? event.title : `isle:${event.ownId}`;
    return `${identity}@${event.start.getTime()}`;
}

/** One of an occurrence's two alarms: `phase` 'advance' (the lead before its start) or 'start'. */
export function alarmKey(event, phase) {
    return `${phase}:${occurrenceKey(event)}`;
}

/** The next alarm due among `events`, {event, phase, at (ms), key}, or null: 'advance' `leadMs` before an event with
 * a time (none with a lead of 0, or once it has started), 'start' at its start. */
export function nextEventAlarm(events, leadMs, now, alarmed) {
    let next = null;
    for (const event of events) {
        if (event.allDay || event.pending)
            continue;
        const start = event.start.getTime();
        const phases = leadMs > 0 && start > now ? ['advance', 'start'] : ['start'];
        for (const phase of phases) {
            const at = phase === 'advance' ? start - leadMs : start;
            const key = alarmKey(event, phase);
            if (start + START_GRACE_MS <= now || alarmed.has(key))
                continue;
            if (!next || at < next.at)
                next = {event, phase, at, key};
        }
    }
    return next;
}

/** The alert at an event's start ("Standup now") is left out when the alert before it came within this of the start:
 * both would say "now". */
const START_ALERT_GAP_MS = 30 * 1000;

/** The alarms done as `event`'s `phase` alarm goes at `now` (see `alarmKey`): that one, and the one at its start too
 * when the one before came within `START_ALERT_GAP_MS` of it. */
export function alarmsDone(event, phase, now) {
    const done = [alarmKey(event, phase)];
    if (phase === 'advance' && event.start.getTime() - now < START_ALERT_GAP_MS)
        done.push(alarmKey(event, 'start'));
    return done;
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
    if (!reminder || leadMs === null)
        return false;
    return events.some(event => {
        // GNOME's id: the calendar, the event and its recurrence (empty for a single one), a line each.
        const [calendar, uid, rid = ''] = event.id?.split('\n') ?? [];
        if (event.allDay || calendar !== reminder.calendar || uid !== reminder.uid ||
            (reminder.rid !== null && reminder.rid !== rid))
            return false;
        // An earlier heads-up (an hour, a day before) or one long after the start is the desktop's own.
        const ahead = event.start.getTime() - (reminder.alarmMs ?? now);
        if (ahead > (leadMs > 0 ? leadMs + REMINDER_EARLY_MS : 0) || ahead <= -REMINDER_LATE_MS)
            return false;
        // Not alerted (begun before Isle looked, or Do Not Disturb then): the desktop's reminder stays.
        const key = alarmKey(event, ahead > 0 ? 'advance' : 'start');
        return shown.has(key) || (!alarmed.has(key) && event.start.getTime() >= now);
    });
}

/** The end a start `start` minutes past midnight gets: the next whole hour, kept to the same day (23:59 at most), as
 * the form's times are on the picked day; null at 23:59, with no minute after it. */
export function nextWholeHour(start) {
    return start < 23 * 60 + 59 ? Math.min((Math.floor(start / 60) + 1) * 60, 23 * 60 + 59) : null;
}

/** The Time form's first start and end, "HH:MM": now, so a new event never starts in the past, and the next whole
 * hour (see `nextWholeHour`; none at 23:59). */
export function suggestedTimes(now) {
    const field = minutes => [Math.floor(minutes / 60), minutes % 60].map(n => String(n).padStart(2, '0')).join(':');
    const start = now.getHours() * 60 + now.getMinutes();
    const end = nextWholeHour(start);
    return {start: field(start), end: end === null ? '' : field(end)};
}

/** The day's list shows this many events at once; more scroll. */
export const EVENTS_AT_ONCE = 4;

const MINUTE_MS = 60 * 1000;

/** How long an event from `start` to `end` (Dates) lasts, as its row says it: "45 min", "1 h", "1 h 30 min"; ''
 * with no end after its start. */
export function durationText(start, end) {
    const minutes = end ? Math.round((end - start) / MINUTE_MS) : 0;
    if (minutes <= 0)
        return '';
    const hours = Math.floor(minutes / 60), rest = minutes % 60;
    return [hours && `${hours} h`, rest && `${rest} min`].filter(Boolean).join(' ');
}

/** How long until `start` from `now`, as the next event's row says it: "in 40 min", "in 2 h" (whole hours begun). */
export function untilText(start, now) {
    const minutes = Math.max(1, Math.ceil((start - now) / MINUTE_MS));
    return minutes < 60 ? `in ${minutes} min` : `in ${Math.floor(minutes / 60)} h`;
}

/** Today's `events` (all-day ones first, then by start) against `now`: each one's `states` ('over', 'now', 'next'
 * for the first still to start, or '' for the rest and all-day ones), and `line`, how many of them the line at
 * the time it is now comes after (those all day, begun or over); null with no event. */
export function agendaMarks(events, now) {
    let next = false;
    const states = events.map(event => {
        if (event.allDay)
            return '';
        if (event.start > now) {
            const first = !next;
            next = true;
            return first ? 'next' : '';
        }
        return event.end && event.end > now ? 'now' : 'over';
    });
    const line = events.length ? events.filter(event => event.allDay || event.start <= now).length : null;
    return {states, line};
}

/** Of rows `tops` and `bottoms` (px, in order) in a list scrolled to show `from` to `to`: how many lie wholly or
 * partly `above` and `below` what shows. */
export function hiddenRows(tops, bottoms, from, to) {
    return {
        above: tops.filter(top => top < from - 0.5).length,
        below: bottoms.filter(bottom => bottom > to + 0.5).length,
    };
}

/** What the line under a list with rows out of sight says: those below first, at its end those above; '' with none. */
export function hiddenText({above, below}) {
    if (below > 0)
        return `${below} more · scroll`;
    return above > 0 ? `${above} earlier · scroll up` : '';
}
