// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** An alert starts following a sideways drag after this far (CSS px). */
export const START_PX = 10;
/** Let go past this share of its width, it slides on out; short of it, it comes back. */
export const OUT_SHARE = 0.4;
/** How much it fades dragged its whole width aside (0..1). */
export const FADE = 0.65;

/** Whether an alert `width` wide let go `x` aside (either way) goes out. */
export function goesOut(x, width) {
    return width > 0 && Math.abs(x) >= width * OUT_SHARE;
}

/** Its opacity (0..255) held `x` aside. */
export function dragOpacity(x, width) {
    const share = width > 0 ? Math.min(1, Math.abs(x) / width) : 0;
    return Math.round(255 * (1 - FADE * share));
}
