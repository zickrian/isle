// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** At or under this percentage a battery is low: its fill turns red unless it is charging. */
export const LOW_BATTERY = 20;

/** The sizes it is drawn at, body [width, height] in CSS px (the cap comes beside it): the Devices page, and Home's
 * Devices card. */
export const BATTERY_SIZES = {
    devices: [30, 14],
    home: [26, 12],
};

/** The fill's colour by state, [r, g, b, a] in 0..1. */
export const BATTERY_COLORS = {
    charging: [0x30 / 255, 0xd1 / 255, 0x58 / 255, 1],
    low: [1, 0x45 / 255, 0x3a / 255, 1],
    normal: [1, 1, 1, 0.92],
};

/** The outline and the cap while not full. */
export const BATTERY_OUTLINE = [1, 1, 1, 0.4];

/** The whole percentage shown for a reported level, 0 to 100; null for none (then nothing is shown). */
export function shownPercent(value) {
    if (value === null || value === undefined || !Number.isFinite(Number(value)))
        return null;
    return Math.min(100, Math.max(0, Math.round(Number(value))));
}

/** Which colour the fill takes: charging, low (and not charging), or normal. */
export function batteryState(percent, charging) {
    if (charging)
        return 'charging';
    return percent <= LOW_BATTERY ? 'low' : 'normal';
}

/** What a screen reader says for it. */
export function batteryName(percent, charging) {
    return `Battery ${percent}%${charging ? ', charging' : ''}`;
}

/** Where everything goes for a body `width` × `height` CSS px holding `percent`: the outline's line, the body's
 * corners, the inside the level fills (`fill` wide), the cap, the number's size and the actor's whole width. */
export function batteryGeometry(width, height, percent) {
    const line = 1.5;
    const radius = 0.3 * height;
    const inner = {x: line, y: line, width: width - 2 * line, height: height - 2 * line, radius: Math.max(0, radius - line)};
    const capWidth = Math.max(1.5, 0.1 * height);
    const capHeight = 0.38 * height;
    const cap = {x: width + 1, y: (height - capHeight) / 2, width: capWidth, height: capHeight};
    return {
        line,
        radius,
        inner,
        fill: inner.width * percent / 100,
        full: percent >= 100,
        cap,
        fontSize: 0.62 * height,
        total: cap.x + cap.width,
    };
}

/** The outer edge of the bundled bolt icon (icons/isle-bolt.svg), its 16 px box: as one solid shape it still reads
 * a few pixels tall. */
const BOLT = 'M6.87 2.43Q7.77 1.43 8.97 2.05Q10.17 2.67 9.87 3.99L9.36 6.5L11.84 6.5Q11.91 6.5 11.98 6.51Q13.02 6.71 ' +
    '13.38 7.41Q13.75 8.12 13.31 9.08Q13.26 9.19 13.17 9.29L9.12 13.56Q8.21 14.53 7.04 13.92Q5.87 13.32 6.12 12.02L6.63 ' +
    '9.5L4.16 9.5Q4.09 9.5 4.03 9.49Q2.97 9.3 2.6 8.59Q2.23 7.88 2.68 6.91Q2.73 6.79 2.82 6.7Z';
const BOLT_BOX = {x: 2.23, y: 1.43, width: 11.52, height: 13.1};

/** The bolt as drawing steps (['M', x, y], ['L', x, y], ['C', x1, y1, x2, y2, x, y], ['Z']), `height` tall with its
 * top-left at `x`, `y`; its width is `boltWidth(height)`. */
export function boltPath(x, y, height) {
    const k = height / BOLT_BOX.height;
    const at = (px, py) => [x + (px - BOLT_BOX.x) * k, y + (py - BOLT_BOX.y) * k];
    const steps = [];
    let last = null;
    for (const [, op, args] of BOLT.matchAll(/([MLQZ])([^MLQZ]*)/g)) {
        const n = args.trim() ? args.trim().split(/[\s,]+/).map(Number) : [];
        if (op === 'Z') {
            steps.push(['Z']);
        } else if (op === 'Q') {
            // Cairo draws cubic curves: the same curve with its control point two thirds of the way along each side.
            const [q, end] = [[n[0], n[1]], [n[2], n[3]]];
            const c1 = [last[0] + 2 / 3 * (q[0] - last[0]), last[1] + 2 / 3 * (q[1] - last[1])];
            const c2 = [end[0] + 2 / 3 * (q[0] - end[0]), end[1] + 2 / 3 * (q[1] - end[1])];
            steps.push(['C', ...at(...c1), ...at(...c2), ...at(...end)]);
            last = end;
        } else {
            steps.push([op, ...at(n[0], n[1])]);
            last = [n[0], n[1]];
        }
    }
    return steps;
}

/** How wide the bolt is when `height` tall. */
export function boltWidth(height) {
    return BOLT_BOX.width * height / BOLT_BOX.height;
}
