// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** While the island shrinks, its frame is let go of only once this much (stage pixels, on a side) has come free: each
 * new frame blurs again, and following the island every frame cost a closing a third more work. */
const SHRINK_STEP = 16;
/** How far (stage pixels, each side) a frame may reach past where the island rests and still be kept: what rounding
 * leaves of a motion. */
const REST_SLACK = 1;

/** The box ({x, y, width, height}, whole stage pixels) taking in both `a` and `b`. */
function union(a, b) {
    const x = Math.min(a.x, b.x), y = Math.min(a.y, b.y);
    return {x, y, width: Math.max(a.x + a.width, b.x + b.width) - x, height: Math.max(a.y + a.height, b.y + b.height) - y};
}

/** Whether `outer` takes in `inner` and reaches past it by at most `slack` on any side. */
function hugs(outer, inner, slack) {
    const sides = [inner.x - outer.x, inner.y - outer.y, outer.x + outer.width - (inner.x + inner.width),
        outer.y + outer.height - (inner.y + inner.height)];
    return sides.every(side => side >= 0 && side <= slack);
}

/** Whether every side of `a` is within `slack` of the same side of `b`. */
function near(a, b, slack) {
    return Math.abs(a.x - b.x) <= slack && Math.abs(a.y - b.y) <= slack &&
        Math.abs(a.x + a.width - (b.x + b.width)) <= slack && Math.abs(a.y + a.height - (b.y + b.height)) <= slack;
}

/** The frame the glass is blurred over, in whole stage pixels: where the island will rest (`rest`), where it is now
 * (`now`), and, while it grows, as far as it may overshoot (`reach`); `slow` once its springs are slowing to rest. */
export function backdropFrame({rest, now, kept = null, moving, reach = rest, slow = true}) {
    const needed = union(rest, now);
    if (!moving)
        return kept && hugs(kept, rest, REST_SLACK) ? kept : rest;
    // Within a pixel of where it rests and coming to rest (`slow`; not passing it on the way to its overshoot): one
    // frame for that last pixel, not one for each fraction of it.
    if (near(now, rest, REST_SLACK) && slow)
        return kept && hugs(kept, needed, REST_SLACK) && hugs(kept, rest, REST_SLACK) ? kept : needed;
    const wanted = union(needed, reach);
    const held = kept ? union(wanted, kept) : wanted;
    return hugs(held, wanted, SHRINK_STEP - 1) ? held : wanted;
}

/** How many times smaller than the screen the glass is blurred, by its blur's `radius`: what a blur that wide leaves
 * is the same, for a fraction of the pixels. GNOME's blur halves its own only past 12 px and 256 px on both sides, which
 * the island and the dock mostly are not. */
export function blurShrink(radius) {
    if (radius >= 24)
        return 4;
    return radius >= 12 ? 2 : 1;
}

/** `frame` out to whole steps of `shrink` stage pixels, so what is behind keeps to the same small pixels wherever the
 * frame is, and does not shimmer as it moves. */
export function shrunkFrame({x, y, width, height}, shrink) {
    const left = Math.floor(x / shrink) * shrink, top = Math.floor(y / shrink) * shrink;
    return {x: left, y: top, width: Math.ceil((x + width) / shrink) * shrink - left,
        height: Math.ceil((y + height) / shrink) * shrink - top};
}

/** Whether `a` and `b` ({x, y, width, height}) share any pixel. */
export function overlaps(a, b) {
    return a.x < b.x + b.width && a.x + a.width > b.x && a.y < b.y + b.height && a.y + a.height > b.y;
}
