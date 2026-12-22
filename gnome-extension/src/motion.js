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
