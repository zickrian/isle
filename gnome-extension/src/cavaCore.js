// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The parts of cava (https://github.com/karlstav/cava) that are only sums: the config Isle runs it with, and
// one line of its output as levels. After @ProMaster420's cava code for Isle (#70).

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
 * shaped along the way by its bands. Cava's levels for music are small (mostly under 40 of 100) and uneven across
 * the bands, so they are taken by their root, and the loudest band counts everywhere; silence is flat. */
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
