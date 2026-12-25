// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** How long the island takes to grow to a new size as Isle comes (ms, to within 1% of it), and the range Settings →
 * Island → Open and close speed offers. */
export const MOTION_MS = 550;
export const MOTION_MIN_MS = 250, MOTION_MAX_MS = 1000;

const STIFFNESS = 155;
const DAMPING = 25;

/** The island's springs: straight to where they rest, with no overshoot. One object for all of them, so a new speed
 * reaches each at once, one on its way too. */
export const GENTLE = {stiffness: STIFFNESS, damping: DAMPING, pace: 1};

/** Has the island take `ms` to grow or shrink. The motion is the same one played faster or slower: stiffness goes with
 * the square of the pace and damping with the pace, so it never overshoots at any speed. */
export function setMotionTime(ms) {
    const pace = MOTION_MS / Math.min(MOTION_MAX_MS, Math.max(MOTION_MIN_MS, ms));
    Object.assign(GENTLE, {stiffness: STIFFNESS * pace * pace, damping: DAMPING * pace, pace});
}

/** `ms` of something timed to the island's growth (a view's fade, an icon that waits for its room), at the speed
 * chosen. */
export function paced(ms) {
    return Math.round(ms / GENTLE.pace);
}

/** What answers a touch, each with its time (ms) and Clutter's name for its curve: quick to go down, slower to come
 * back, none past its end. Fixed, whatever speed the island opens at: a button is a button at every speed. */
export const TOUCH = {
    press: {ms: 80, curve: 'EASE_OUT_QUAD'},
    release: {ms: 200, curve: 'EASE_OUT_CUBIC'},
    /** An icon giving way to another: the old one goes, then the new one comes. */
    iconOut: {ms: 70, curve: 'EASE_IN_QUAD'},
    iconIn: {ms: 170, curve: 'EASE_OUT_CUBIC'},
    /** Something small coming in, or going: a badge, a new file. */
    appear: {ms: 180, curve: 'EASE_OUT_CUBIC'},
    /** Something going to a new place: the lit ground of a choice, a row making room, a slider's value. */
    move: {ms: 220, curve: 'EASE_OUT_CUBIC'},
};

/** How far a button's contents draw in under a press, from edge to edge (CSS px), and the most of their size it takes:
 * an icon and a long word move by about the same. */
const PRESS_DEPTH = 4;
const PRESS_MOST = 0.16;
/** How small an icon is as it gives way to another, and as the other comes. */
export const SWAP_SCALE = 0.6;
/** How opaque the contents of a pressed row or card are (0..255): never scaled, as its text and pictures would shiver. */
export const PRESS_DIM = 185;

/** The scale of a pressed button's contents, `extent` CSS px on their longer side. */
export function pressScale(extent) {
    return 1 - Math.min(PRESS_MOST, PRESS_DEPTH / Math.max(1, extent));
}

/** Below this many px a slider's new value is a tick of what plays, not a jump to glide over. */
const GLIDE_FROM = 4;
/** A slider this long on screen (ms) has shown its value: one set sooner is where it starts. */
const GLIDE_AFTER_MS = 300;

/** Whether a slider glides over a change of `px`, shown for `ms`. */
export function glides(px, ms) {
    return Math.abs(px) >= GLIDE_FROM && ms >= GLIDE_AFTER_MS;
}

/** The box `t` (0..1) of the way from `from` to `to`, each {x, y, width, height}. */
export function boxBetween(from, to, t) {
    const at = key => from[key] + (to[key] - from[key]) * t;
    return {x: at('x'), y: at('y'), width: at('width'), height: at('height')};
}
