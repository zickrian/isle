// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** The numbers the Timer page sets, in the order of its rows (isled's config keys), with their limits. */
export const LENGTHS = [
    {key: 'focus_minutes', label: 'Work', min: 1, max: 180, held: true,
        field: 'Set work minutes', less: 'Shorter work', more: 'Longer work'},
    {key: 'short_break_minutes', label: 'Break', min: 1, max: 60, held: true,
        field: 'Set break minutes', less: 'Shorter break', more: 'Longer break'},
    {key: 'long_break_minutes', label: 'Long break', min: 1, max: 120, held: true,
        field: 'Set long break minutes', less: 'Shorter long break', more: 'Longer long break'},
    {key: 'sessions_before_long_break', label: 'Sessions', min: 1, max: 12, held: false,
        field: 'Set sessions before a long break', less: 'Fewer sessions', more: 'More sessions'},
];

/** What starts on its own once the phase before it ends, as the page's switches say it (`Auto` on Windows). */
export const SWITCHES = [
    {key: 'auto_start_breaks', label: 'Auto-start breaks'},
    {key: 'auto_start_focus', label: 'Auto-start focus'},
];

/** One tap sets work and break together (minutes), as "More" lists them; any other pair is "Custom". */
export const PRESETS = [
    {focus_minutes: 25, short_break_minutes: 5},
    {focus_minutes: 50, short_break_minutes: 10},
    {focus_minutes: 90, short_break_minutes: 15},
];

/** A preset's name: "25 / 5". */
export function presetName(preset) {
    return `${preset.focus_minutes} / ${preset.short_break_minutes}`;
}

/** Which preset `config` holds, by its place in `PRESETS`; -1 for any other pair ("Custom") or none yet. */
export function presetOf(config) {
    return PRESETS.findIndex(preset => Object.keys(preset).every(key => config?.[key] === preset[key]));
}

/** Where the timer is among the work sessions before a long break (isled's State): `total` of them, `done`
 * finished, and `now` the one it is in or just finished, from 1. `working` while that one is still to finish. */
export function roundOf(state) {
    const total = Math.max(1, state?.sessions_before_long_break ?? 4);
    const done = Math.min(total, Math.max(0, state?.completed_sessions ?? 0));
    const working = !state || state.phase === 'idle' || state.phase === 'focus';
    return {total, done, working, now: Math.min(total, working ? done + 1 : Math.max(1, done))};
}

/** The line under the round: before a session, its lengths; in one, what comes and when this ends (`endsAt`, a
 * time of day, while it runs). */
export function roundNote(state, config, endsAt) {
    const idle = !state || state.phase === 'idle';
    if (idle) {
        if (!config)
            return '';
        return `${config.focus_minutes} min focus · ${config.short_break_minutes} min break`;
    }
    const what = state.phase === 'focus'
        ? config ? `${config.short_break_minutes} min break next` : 'Focus'
        : state.phase === 'long_break' ? 'Long break' : 'Break';
    return `${what} · ${state.running && endsAt ? `ends ${endsAt}` : 'paused'}`;
}

/** The minutes typed in `text`, kept to `min`..`max`; null when it holds no number. */
export function typedMinutes(text, min, max) {
    const trimmed = String(text).trim();
    if (!/^\d+$/.test(trimmed))
        return null;
    return Math.min(max, Math.max(min, Number.parseInt(trimmed, 10)));
}

/** `length`'s value one `step` (-1 or 1) from `value`, kept within its limits; from its least when unknown. */
export function stepped(length, value, step) {
    return Math.min(length.max, Math.max(length.min, (value ?? length.min) + step));
}

/** Whether `length` holds still now: a phase's length, while a session is under way (`phase` not idle). */
export function heldNow(length, phase) {
    return length.held && Boolean(phase) && phase !== 'idle';
}

/** The share of the phase still to run at `nowMs`, 0..1, counted from its end while it runs (isled's State). */
export function leftOf(state, nowMs) {
    if (!state || !(state.duration_ms > 0))
        return 0;
    const remaining = state.running ? state.ends_at_ms - nowMs : state.remaining_ms;
    return Math.min(1, Math.max(0, remaining / state.duration_ms));
}

/** Whether a step of `step` from `value` changes it: no − at the least, no + at the most. */
export function canStep(length, value, step) {
    return value === undefined || value === null ? false : stepped(length, value, step) !== value;
}
