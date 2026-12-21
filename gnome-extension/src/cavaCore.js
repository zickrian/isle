// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** How many levels cava gives each frame: the wave's shape across the seekbar. */
export const LEVELS = 16;
/** Frames a second: the wave moves as smoothly as the island animates. */
export const FRAMERATE = 60;

/** Cava's config: `LEVELS` levels a frame, printed as numbers on a line to its standard output, read from
 * `method` ('pipewire' or 'pulse'), from what the computer plays. */
export function buildConfig(method) {
    return `[general]
bars = ${LEVELS}
framerate = ${FRAMERATE}
autosens = 1

[input]
method = ${method === 'pulse' ? 'pulse' : 'pipewire'}
source = auto

[output]
method = raw
raw_target = /dev/stdout
data_format = ascii
ascii_max_range = 100
bar_delimiter = 59
frame_delimiter = 10
channels = mono

[smoothing]
noise_reduction = 77
`;
}

/** One line of cava's output as `LEVELS` levels between 0 and 1, or null if it is not a frame. */
export function parseFrame(line) {
    if (typeof line !== 'string')
        return null;
    const parts = line.trim().split(';').filter(part => part !== '');
    if (!parts.length)
        return null;
    const levels = parts.map(Number);
    if (levels.some(level => !Number.isFinite(level)))
        return null;
    // However many cava gave, as many as the wave uses.
    return Array.from({length: LEVELS}, (_, i) =>
        Math.min(1, Math.max(0, levels[Math.min(i, levels.length - 1)] / 100)));
}

/** How high the seekbar's wave stands at `t` (0..1 along its played part), 0..1: as loud as the music is overall,
 * shaped along the way by its bands. */
export function waveLevel(levels, t, loudest = loudestOf(levels)) {
    if (!levels?.length)
        return 0;
    if (loudest < 0.1)
        return 0;
    return Math.min(1, 0.8 * loudest + 0.35 * Math.sqrt(levelAt(levels, t)));
}

/** The loudest band, by its root (`waveLevel`'s), worked out once for a whole wave rather than at each point. */
export function loudestOf(levels) {
    return levels?.length ? Math.sqrt(Math.max(...levels)) : 0;
}

/** The level at `t` (0..1), between the two nearest of `levels`. */
export function levelAt(levels, t) {
    if (!levels?.length)
        return 0;
    const at = Math.min(1, Math.max(0, t)) * (levels.length - 1);
    const i = Math.floor(at);
    const next = levels[Math.min(i + 1, levels.length - 1)];
    return levels[i] + (next - levels[i]) * (at - i);
}

/** The least a bar of the closed island stands, as a share of the tallest: never gone in a quiet moment. */
const BAR_FLOOR = 0.2;

/** `count` bars' heights (0..1 each) from cava's `levels`: each bar is the root of the mean of its share of
 * the bands, low notes on the left, never below `BAR_FLOOR`. */
export function barLevels(levels, count) {
    if (!levels?.length || count < 1)
        return Array.from({length: Math.max(0, count)}, () => BAR_FLOOR);
    return Array.from({length: count}, (_, bar) => {
        const from = Math.floor(bar * levels.length / count);
        const to = Math.max(from + 1, Math.floor((bar + 1) * levels.length / count));
        let sum = 0;
        for (let i = from; i < to; i++)
            sum += levels[Math.min(i, levels.length - 1)];
        return BAR_FLOOR + (1 - BAR_FLOOR) * Math.min(1, Math.sqrt(Math.max(0, sum / (to - from))));
    });
}

/** Below this, a frame's loudest band is silence: cava hears nothing (the music plays somewhere it does not listen,
 * or is muted). */
const SILENT = 0.02;
/** Silence this long while a song plays is not a rest in the music. */
export const SILENT_MS = 1500;

/** Tells cava's frames from its silence. `heard(levels, now)` gives the levels to show: `levels` once a frame has
 * sound, or null (the bars dance by themselves) until one has, and again once every frame for `SILENT_MS` has been
 * silent. A rest in the music shows as it is; a cava that hears nothing (it listens elsewhere than the player
 * sounds, or has only started) never lays the bars flat. `null` (cava stopped) starts it over. */
export function listener() {
    let hearing = false;
    let since = null;
    return (levels, now) => {
        if (!levels) {
            hearing = false;
            return null;
        }
        if (Math.max(...levels) >= SILENT) {
            hearing = true;
            since = null;
            return levels;
        }
        if (!hearing)
            return null;
        since ??= now;
        if (now - since < SILENT_MS)
            return levels;
        hearing = false;
        return null;
    };
}
