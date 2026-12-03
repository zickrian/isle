// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The island's outline as rows of whole pixels, for the pointer; kept apart so tests run it anywhere (tests/).

/** The views are picked again for each box of the body: its rounded corners are cut this many rows at a time, at the
 * width of the group's top row, so an open island's large corners cost a few boxes, never a box a row. */
const CORNER_ROWS = 4;

/**
 * The island's shape (see `_box` in island.js), `height` tall, as boxes {x1, y1, x2, y2} in its own pixels: `shape`,
 * where it is drawn (a pixel at least half inside), and `body`, the same cut to its body, where its views are. Beside
 * it (beside a hanging notch's body below its shoulders, past its rounded corners) nothing is, so the pointer reaches
 * what is under it there. A pill keeps the room above it and its top corners, which take the pointer at the top.
 */
export function pickBoxes({height, left, right, top, radius, shoulder, pill = false}) {
    const shape = [];
    const body = [];
    const add = (boxes, y, x1, x2) => {
        const last = boxes.at(-1);
        if (last && last.y2 === y && last.x1 === x1 && last.x2 === x2)
            last.y2 = y + 1;
        else if (x2 > x1)
            boxes.push({x1, y1: y, x2, y2: y + 1});
    };
    // Where the row through `at` is drawn, from its left to its right.
    const extent = at => {
        let from = left, to = right;
        if (!pill && at < top) {
            from = left - shoulder;
            to = right + shoulder;
        } else if (!pill && at < top + shoulder) {
            const flare = Math.sqrt(Math.max(0, shoulder ** 2 - (top + shoulder - at) ** 2));
            from = left - shoulder + flare;
            to = right + shoulder - flare;
        }
        if (at > height - radius) {
            const inset = radius - Math.sqrt(Math.max(0, radius ** 2 - (at - (height - radius)) ** 2));
            from = Math.max(from, left + inset);
            to = Math.min(to, right - inset);
        }
        return [from, to];
    };
    const corners = Math.max(0, Math.floor(height - radius));
    for (let y = 0; y < Math.ceil(height); y++) {
        const at = y + 0.5;
        if (at > height)
            break;
        const [from, to] = extent(at);
        add(shape, y, Math.round(from), Math.round(to));
        const [bodyFrom, bodyTo] = y < corners ? [from, to] : extent(y - (y - corners) % CORNER_ROWS + 0.5);
        add(body, y, Math.round(Math.max(bodyFrom, left)), Math.round(Math.min(bodyTo, right)));
    }
    return {shape, body};
}
