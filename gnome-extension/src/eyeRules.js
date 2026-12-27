// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** The rhythms the guide offers: minutes between breaks, seconds of rest. Settings take any other pair. The first is
 * the 20-20-20 rule. */
export const RHYTHMS = [
    {every: 20, rest: 20, name: '20 min', note: '20 s of rest'},
    {every: 30, rest: 30, name: '30 min', note: '30 s of rest'},
    {every: 45, rest: 60, name: '45 min', note: '1 min of rest'},
];

/** The longer breaks the guide offers: minutes at the screen, minutes of rest; `every` 0 is none. */
export const LONG_BREAKS = [
    {every: 60, rest: 5, name: '5 min every hour'},
    {every: 90, rest: 10, name: '10 min every 90'},
    {every: 0, rest: 0, name: 'Short ones only'},
];

/** How long "Not now" offers at a tap, in minutes; 'morning' is until the next one. */
export const PAUSES = [[15, '15 min'], [30, '30 min'], [60, '1 h'], [120, '2 h'], [240, '4 h'], ['morning', 'Tomorrow']];
/** What its − and + go through. */
const PAUSE_STOPS = [5, 10, 15, 20, 30, 45, 60, 90, 120, 180, 240, 360, 480, 720, 1440];
const MORNING_HOUR = 5;

/** The `minutes` without a key or pointer after which nobody is there, in ms; 0 is never, short of a locked screen. */
export function awayMs(minutes) {
    return minutes > 0 ? minutes * 60000 : Infinity;
}

/** What to do during a break; `form` is how the eye is drawn. */
const FAR = {form: 'far', title: 'Look far away', subtitle: '20 feet (6 m) or more'};
const WALK = {form: 'far', title: 'Step away for a while', subtitle: 'Stand up, stretch, look into the distance'};
const BLINK = {form: 'blink', title: 'Blink fully', subtitle: 'Close, squeeze gently, open'};
/** The last part of a short break is for blinking; of a long one, time for fifteen blinks. */
const BLINK_SHARE = 0.4;
const LONG_BLINK_MS = 30000;

/** Which rhythm `every` and `rest` are, by its place in `RHYTHMS`; -1 for any other pair. */
export function rhythmOf(every, rest) {
    return RHYTHMS.findIndex(rhythm => rhythm.every === every && rhythm.rest === rest);
}

/** Which of `LONG_BREAKS` the settings are; -1 for any other pair. */
export function longBreakOf(on, every, rest) {
    return LONG_BREAKS.findIndex(long => on ? long.every === every && long.rest === rest : !long.every);
}

/** The step of a break `leftMs` from the end of its `durationMs`; without `guided`, the first throughout. */
export function stepAt(leftMs, durationMs, {guided = true, long = false} = {}) {
    const blinkMs = long ? LONG_BLINK_MS : durationMs * BLINK_SHARE;
    if (guided && durationMs > 0 && leftMs <= blinkMs)
        return BLINK;
    return long ? WALK : FAR;
}

/** Minutes from `now` (a Date) to the next morning. */
export function minutesToMorning(now) {
    const morning = new Date(now);
    morning.setHours(MORNING_HOUR, 0, 0, 0);
    if (morning <= now)
        morning.setDate(morning.getDate() + 1);
    return Math.ceil((morning - now) / 60000);
}

/** The next length up (`step` 1) or down (-1) from `minutes`; the last stays. */
export function nextPause(minutes, step) {
    const further = step > 0 ? PAUSE_STOPS.find(stop => stop > minutes) : PAUSE_STOPS.findLast(stop => stop < minutes);
    return further ?? PAUSE_STOPS.at(step > 0 ? -1 : 0);
}

/** "45 min", "1 h 30 min". */
export function lengthText(minutes) {
    const hours = Math.floor(minutes / 60);
    return [hours && `${hours} h`, (minutes % 60 || !hours) && `${minutes % 60} min`].filter(Boolean).join(' ');
}

/** Why no break may come up now, or null. `focusDnd`: Do Not Disturb is on because a focus session turned it on. */
export function holdReason({call, sharing, hidden, dnd, focusDnd, focusing, inFocus, open, alert, phase}) {
    // Turned off, there is none to hold, and isled is told nothing.
    if (phase === 'off')
        return null;
    if (call)
        return 'call';
    if (sharing)
        return 'sharing';
    if (hidden)
        return 'fullscreen';
    if (dnd && !focusDnd)
        return 'dnd';
    if (focusing && !inFocus)
        return 'focus';
    // The open island and another alert on it go first too, but never take a break under way off the screen for good.
    if (phase === 'resting')
        return null;
    return open ? 'open' : alert ? 'alert' : null;
}

const WAITS = {
    call: 'Waits for your call to end',
    sharing: 'Waits until you stop sharing',
    fullscreen: 'Waits until you leave full screen',
    dnd: 'Waits for Do Not Disturb to end',
    focus: 'Waits for your focus session to end',
    open: 'Starts once the island closes',
    alert: 'Waits for the alert on the island',
};

/** The page's heading and note. `at` is a time of day for when the phase ends. */
export function pageWords(state, reason, {every, rest, at}) {
    const today = state?.today_done ? ` · ${state.today_done} today` : '';
    const rhythm = `${rest} s every ${every} min${today}`;
    switch (state?.phase) {
    case 'resting':
        return ['Rest your eyes', rhythm];
    case 'due':
        return [state.long ? 'Time for a longer break' : 'Time for a break', WAITS[reason] ?? 'Starts as you let go of the keyboard'];
    case 'paused':
        return [state.quiet ? 'Quiet hours' : 'Paused', `Until ${at}`];
    case 'working':
        return [`${state.long ? 'Longer break' : 'Next break'} at ${at}`, rhythm];
    default:
        return ['Eye breaks', rhythm];
    }
}

/** Whether a ring `size` CSS px wide glides through `ms` of a break of `durationMs`. Where that moves it by less than
 * a pixel it steps: gliding, the shell would draw every frame of a long break for nothing to be seen. */
export function glides(ms, durationMs, size) {
    return ms / durationMs * Math.PI * size > 1;
}

/** "20s", "1:05": what is left of a break, up to the whole second. */
export function countText(leftMs) {
    const seconds = Math.max(0, Math.ceil(leftMs / 1000));
    return seconds < 60 ? `${seconds}s` : `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

/** The week's figures for the page: a bar a day (its rests and the breaks skipped, each a share of the fullest day)
 * and the totals; null while there are none. `days` is isled's, today last. */
export function weekOf(days) {
    const sum = key => days.reduce((total, day) => total + day[key], 0);
    const rests = day => day.done + day.away;
    const fullest = Math.max(...days.map(day => rests(day) + day.skipped), 1);
    const used = days.filter(day => day.screen_ms > 0).length;
    if (!used)
        return null;
    return {
        bars: days.map(day => ({date: day.date, rests: rests(day), skipped: day.skipped,
            restShare: rests(day) / fullest, skippedShare: day.skipped / fullest})),
        done: sum('done'),
        offered: sum('done') + sum('skipped'),
        away: sum('away'),
        putOff: sum('put_off'),
        screenMs: sum('screen_ms') / used,
        longestMs: Math.max(...days.map(day => day.longest_ms)),
    };
}
