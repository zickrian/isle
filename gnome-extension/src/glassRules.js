// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Where the glass is blurred, kept apart so tests run it anywhere (tests/).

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

/**
 * The frame the glass is blurred over, in whole stage pixels: where the island will rest (`rest`), where it is now
 * (`now`), and, while it grows, as far as it may overshoot (`reach`); `slow` once its springs are slowing to rest. While it moves, the frame it had (`kept`) is held
 * while that reaches past those by less than `SHRINK_STEP`, so an opening blurs once at the size it opens to with room
 * for the overshoot, and a closing blurs again only every so often; it is let go of once the island is within a pixel
 * of where it rests. So the frame does not change as the springs settle: Shell's blur would be made again, at another
 * resolution past 256 px (`MIN_DOWNSCALE_SIZE`) and with other edges, and the whole glass would change once after the
 * island stopped.
 */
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
