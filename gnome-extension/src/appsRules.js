// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** A bar's white on glass, by the app's place in the list: the most used the brightest. */
const GLASS_SHADES = [1, 0.78, 0.6, 0.45];
/** A bar with no colour to take from its icon (a grey or missing one). */
const PLAIN = [255, 255, 255];

/** The colour an icon is mostly: the mean of its opaque, coloured pixels, each counted by how vivid it is, and
 * lifted to read on black; null for an icon with none (grey, black or white). `pixels` are RGBA rows. */
export function iconColor(pixels, width, height, rowstride) {
    let [red, green, blue, weight] = [0, 0, 0, 0];
    for (let y = 0; y < height; y++) {
        for (let x = 0; x < width; x++) {
            const at = y * rowstride + x * 4;
            const [r, g, b, alpha] = [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]];
            const most = Math.max(r, g, b);
            const vivid = most - Math.min(r, g, b);
            // Near grey, near black or see-through: not the icon's colour.
            if (alpha < 128 || vivid < 40 || most < 60)
                continue;
            red += r * vivid;
            green += g * vivid;
            blue += b * vivid;
            weight += vivid;
        }
    }
    if (!weight)
        return null;
    const color = [red, green, blue].map(sum => sum / weight);
    // As bright as a bar on black needs: its strongest channel at 200 at least, its hue kept.
    const lift = Math.max(1, 200 / Math.max(...color));
    return color.map(channel => Math.min(255, Math.round(channel * lift)));
}

/** A bar's CSS colour: the app's own on black (`color`, or white without one), white on glass, dimmer down the
 * list (`place` from 0). */
export function barColor(color, place, glass) {
    if (glass)
        return `rgba(255, 255, 255, ${GLASS_SHADES[Math.min(place, GLASS_SHADES.length - 1)]})`;
    const [red, green, blue] = color ?? PLAIN;
    return `rgb(${red}, ${green}, ${blue})`;
}
