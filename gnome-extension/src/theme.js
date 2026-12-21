// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import {AI} from './palette.js';

// What is behind is blurred and toned in one pass (glass.js): its lightness mapped to lo + span × l^gamma, its
// colour kept × saturation (`small` on a closed island or an alert, `large` open), a sheen and a glow added.
const LOOKS = {
    black: {fill: [0, 0, 0, 1], solid: [0, 0, 0], edge: null, blur: null},
    // Clear glass, thick at its edge: what is behind it lightly blurred, its shapes and colours still there, a little
    // darkened; a light backdrop held deeper from a fifth of the way up.
    glass: {fill: [0.03, 0.04, 0.05, 0.22], solid: [0.12, 0.13, 0.15],
        edge: {color: [1, 1, 1], top: 0.16, bottom: 0.1},
        blur: {radius: 14, brightness: 1, small: 0.95, large: 1.15, lo: 0.03, span: 0.64, gamma: 1, deep: 0.52,
            knee: 0.22, sheen: 0.03, glow: 0.05, lens: 26, band: 24, spread: 0.7, rim: 0.5, rimWidth: 1.1}},
    // Clear Glass (#81): the same blur and edge under a much thinner smoke, more of what is behind let through, its
    // colours as they are; a light backdrop still held deeper from a quarter of the way up, less than Glass holds it.
    clear: {fill: [0.02, 0.025, 0.035, 0.07], solid: [0.12, 0.13, 0.15],
        edge: {color: [1, 1, 1], top: 0.16, bottom: 0.1},
        blur: {radius: 14, brightness: 1, small: 1.0, large: 1.15, lo: 0.02, span: 0.88, gamma: 1, deep: 0.58,
            knee: 0.26, sheen: 0.02, glow: 0.05, lens: 24, band: 26, spread: 0.8, rim: 0.55, rimWidth: 1.1}},
    // Crystal (#155): flowing clear glass with no smoke, as Blur my Shell's Vapor Glass draws a pill. What is behind
    // keeps its light and colour, blurred less than Glass (text in a window behind must not read through), and flows
    // in waves that grow from the middle out (`frost`, `ripple`),
    // its red and blue a little apart, under a fine grain; at the edge it is bent far in as a round bezel (`lens` px
    // thick, `band` deep at most), the colour behind gathered there under a line of light along the top and bottom.
    // Dark and middling colours come through as they are; the lighter one is, the deeper it is held, so white text
    // still reads over a white page.
    crystal: {fill: [0, 0, 0, 0], solid: [0.2, 0.21, 0.23],
        edge: {color: [1, 1, 1], top: 0.16, bottom: 0.1},
        blur: {radius: 12, brightness: 1, small: 1, large: 1, lo: 0, span: 1, gamma: 1, deep: 0.6, knee: 0.3,
            sheen: 0, glow: 0, lens: 22, band: 54, spread: 0.117, rim: 0, rimWidth: 1, frost: 0.1, ripple: 0.5, grain: 0.1}},
};

// Glass at its darkest (Settings' tint at 100): dark smoked glass, as GNOME's blurred menus look: what is behind
// blurred, its light dimmed to about two fifths and its colour kept, under a thin dark smoke; a faint rim.
const DARK_GLASS = {fill: [0.02, 0.025, 0.03, 0.3], solid: [0.06, 0.07, 0.07],
    edge: {top: 0.07, bottom: 0.04},
    blur: {radius: 40, small: 0.7, large: 0.85, lo: 0, span: 0.48, gamma: 1, deep: 0.25, knee: 0.55, sheen: 0, glow: 0,
        lens: 0, band: 20, spread: 0, rim: 0, rimWidth: 1.1}};

const mix = (a, b, t) => a + (b - a) * t;

let current = 'black';
/** The look taken from Blur My Shell while Isle follows it (see `setFollowed`), or null. */
let followed = null;
/** Glass with Settings' tint applied (see `setTheme`). */
let tinted = LOOKS.glass;

/** Glass at `tint`, 0 (clear) to 100 (dark). */
function glassAt(tint) {
    const t = Math.min(1, Math.max(0, tint / 100));
    // Not one blend: the smoke's grey comes early and the sheen goes early, the backdrop's tone late, so along the
    // slider the glass only ever greys and settles (a plain blend dipped darker than both ends halfway).
    const early = Math.sqrt(t), late = t * t;
    const ease = {sheen: early, glow: early};
    const clear = LOOKS.glass, dark = DARK_GLASS;
    return {
        fill: clear.fill.map((v, i) => mix(v, dark.fill[i], i < 3 ? early : t)),
        solid: clear.solid.map((v, i) => mix(v, dark.solid[i], early)),
        edge: {...clear.edge, top: mix(clear.edge.top, dark.edge.top, t), bottom: mix(clear.edge.bottom, dark.edge.bottom, t)},
        blur: {...clear.blur, ...Object.fromEntries(Object.entries(dark.blur).map(([k, v]) => [k, mix(clear.blur[k], v, ease[k] ?? late)]))},
    };
}

/** Sets the look by its Settings name (anything unknown is black), glass `tint` 0 (clear) to 100 (dark). */
export function setTheme(name, tint = 0) {
    current = name in LOOKS ? name : 'black';
    tinted = glassAt(tint);
}

/** The look `name` ({fill, solid, edge, blur}; glass at `tint`) for a shape beside the island with a look of its own
 * (the dock); Blur My Shell's instead while that is followed. */
export function lookOf(name, tint = 0) {
    return followed ?? (name === 'glass' ? glassAt(tint) : LOOKS[name] ?? LOOKS.black);
}

/** The look in use, glass with its tint (clear glass has none). */
const look = () => followed ?? (current === 'glass' ? tinted : LOOKS[current]);

/** A light colour is laid on no thicker than this: all on the island is white, and must read on it. */
const LIGHT_TINT_MOST = 0.18;

/** Follows Blur My Shell (bmsRules.js `followedLook`: its blur's `radius` and `brightness`, its `color` or null), or
 * with null goes back to the look set by name. Flat glass, as Blur My Shell draws: what is behind blurred by its
 * radius and dimmed to its brightness under its colour, with no lens, sheen or glow; a light backdrop is still held
 * down so the island's white text reads, and a faint rim sets it apart. */
export function setFollowed(from) {
    if (!from) {
        followed = null;
        return;
    }
    const [r, g, b, a] = from.color ?? [0, 0, 0, 0];
    const light = 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.5;
    const span = Math.max(0.2, from.brightness);
    followed = {
        name: 'followed',
        fill: [r, g, b, light ? Math.min(a, LIGHT_TINT_MOST) : a],
        solid: [0.1, 0.11, 0.12].map(v => mix(v * span, light ? v : (r + g + b) / 3, a / 2)),
        edge: {color: [1, 1, 1], top: 0.09, bottom: 0.05},
        blur: {radius: Math.max(1, from.radius), brightness: 1, small: 1, large: 1, lo: 0, span, gamma: 1,
            deep: Math.min(0.5, span), knee: 0.3, sheen: 0, glow: 0, lens: 0, band: 20, spread: 0, rim: 0, rimWidth: 1.1},
        dark: span * (1 - (light ? 0 : a)),
        pale: light && a >= 0.35 && from.brightness >= 0.8,
    };
}

/** The look's name: Settings' ('black', 'glass', 'clear', 'crystal'), or 'followed' while Blur My Shell's is used. */
export function name() {
    return followed ? 'followed' : current;
}

/** Whether the followed look is a pale one (a light colour laid on thick, undimmed): Blur My Shell's bar then
 * takes dark text. */
export function followedPale() {
    return Boolean(followed?.pale);
}

/** How much of the light behind a followed look comes through, 0..1 (its brightness under its colour): what its
 * controls are shaded for. 1 for a look of Isle's own. */
export function followedLight() {
    return followed ? followed.dark : 1;
}

/** Whether the island shows what is behind it (every look but black), with all on it made to match. */
export function translucent() {
    return look().blur !== null;
}

/** The island's colour as RGBA in 0..1; glass lets the blur behind show through. */
export function fill() {
    return look().fill;
}

/** An opaque colour as dark as the island looks, as RGB: for rings and corners painted over it. */
export function solid() {
    return look().solid;
}

/** The rim of light round the island ({color, top, bottom}: its alpha at the top and the bottom), or null. */
export function edge() {
    return look().edge;
}

/** A signal colour (green, red, orange…) as RGB for the island: on black as it is, lifted a quarter towards white on
 * glass, whose lighter grey would dull it (an icon, a ring, a badge). */
export function semantic(rgb) {
    return !translucent() ? rgb : rgb.map(c => c + (1 - c) * 0.25);
}

/** An alert's colour from its tone's name in `colors`: an AI's own colour (palette.js `AI`) as it is on every look,
 * any other through `semantic`; `colors.neutral` for a tone not known. */
export function toneColor(tone, colors) {
    if (Object.hasOwn(AI, tone ?? ''))
        return AI[tone];
    return semantic(Object.hasOwn(colors, tone ?? '') ? colors[tone] : colors.neutral);
}

/** How what is behind the island is blurred and toned (see above and glass.js), or null for not at all. */
export function blur() {
    return look().blur;
}
