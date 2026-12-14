// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** The horizontal and vertical scale of a `picWidth`×`picHeight` picture in a `width`×`height` frame, as St reads
 * `size`, a CSS `background-size` ('cover', 'contain', '<w>px', 'auto <h>px'). */
export function backgroundScale(size, width, height, picWidth, picHeight, cssScale) {
    if (size === 'contain') {
        const scale = Math.min(width / picWidth, height / picHeight);
        return [scale, scale];
    }
    const [w, h] = size.split(' ').map(part => part.endsWith('px') ? parseFloat(part) * cssScale : null);
    if (w !== undefined && (w !== null || h)) {
        const scale = w !== null ? w / picWidth : h / picHeight;
        return [scale, w !== null && h ? h / picHeight : scale];
    }
    const scale = size === 'cover' ? Math.max(width / picWidth, height / picHeight) : 1;
    return [scale, scale];
}
