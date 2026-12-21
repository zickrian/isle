// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// What Isle takes from Blur My Shell while it follows it (Settings → Island → Follow Blur My Shell): the blur and
// the colour of the pipeline Blur My Shell gives the top bar. No GNOME imports: runs under node for the tests.

export const BMS_UUID = 'blur-my-shell@aunetx';
const DEFAULT_PIPELINE = 'pipeline_default';
/** Blur My Shell's own defaults, for a pipeline with no blur in it or a version without pipelines. */
const RADIUS = 30;
const BRIGHTNESS = 0.6;
const MAX_RADIUS = 48;
const clamp = (value, low, high) => Math.min(high, Math.max(low, value));

/** The pipeline Blur My Shell uses for the top bar: `panel` its panel settings as plain values, `dark` whether
 * GNOME's style is dark. One it follows the style with has a pipeline for each. */
export function panelPipeline(panel, dark) {
    const auto = panel['pipeline-auto-mode'] && (dark ? panel['pipeline-dark'] : panel['pipeline-light']);
    return auto || panel.pipeline || DEFAULT_PIPELINE;
}

const number = value => (typeof value === 'number' && Number.isFinite(value) ? value : null);
const rgba = value => (Array.isArray(value) && value.length >= 3 && value.slice(0, 4).every(part => number(part) !== null)
    ? [...value.slice(0, 3).map(part => clamp(part, 0, 1)), clamp(value[3] ?? 1, 0, 1)] : null);

/** What `effects` (a pipeline's, as Blur My Shell stores them: `{type, params}` each) come to: the first blur's
 * radius and brightness and the first colour laid over it (`color` as RGBA in 0..1, or null). Anything missing or
 * malformed reads as Blur My Shell's default. */
export function followedLook(effects) {
    let radius = null, brightness = null, color = null;
    for (const effect of Array.isArray(effects) ? effects : []) {
        const params = effect?.params ?? {};
        radius ??= number(params.unscaled_radius) ?? number(params.radius) ?? number(params.blur_radius);
        brightness ??= number(params.brightness);
        color ??= rgba(params.color) ?? rgba(params.tint_color);
    }
    return {
        radius: clamp(radius ?? RADIUS, 0, MAX_RADIUS),
        brightness: clamp(brightness ?? BRIGHTNESS, 0, 1),
        color: color && color[3] > 0 ? color : null,
    };
}

/** The look for a Blur My Shell older than pipelines: its own sigma and brightness (the top bar's when it has its
 * own, `customize`). */
export function legacyLook(root, panel) {
    const from = panel.customize ? panel : root;
    return followedLook([{params: {radius: from.sigma, brightness: from.brightness}}]);
}

/** Whether two looks are the same, so nothing is drawn again for a setting of Blur My Shell's that changed nothing. */
export function sameLook(a, b) {
    if (!a || !b)
        return a === b;
    return a.radius === b.radius && a.brightness === b.brightness && String(a.color) === String(b.color);
}
