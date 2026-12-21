// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// How bright the wallpaper is behind the top bar, for a see-through bar's text to turn dark on a light one.

/** Brighter than this (0..1) the wallpaper behind the bar is light; once light, it stays so down to `DARK_BELOW`. */
export const LIGHT_ABOVE = 0.62;
export const DARK_BELOW = 0.54;

/** The part of an image (`image.width` × `image.height`) behind a bar `barHeight` tall at the top of a display
 * (`monitor.width` × `monitor.height`), as GNOME lays the wallpaper out by `mode` (its picture-options):
 * {x, y, width, height} in the image's pixels, or null where the image doesn't reach (or the mode tiles it). */
export function barStrip(image, monitor, barHeight, mode) {
    if (!(image?.width > 0 && image.height > 0 && monitor?.width > 0 && monitor.height > 0 && barHeight > 0))
        return null;
    const fit = {
        zoom: Math.max(monitor.width / image.width, monitor.height / image.height),
        spanned: Math.max(monitor.width / image.width, monitor.height / image.height),
        scaled: Math.min(monitor.width / image.width, monitor.height / image.height),
        centered: 1,
    };
    let left, right, top, bottom;
    if (mode === 'stretched') {
        [left, right, top, bottom] = [0, image.width, 0, barHeight * image.height / monitor.height];
    } else if (mode in fit) {
        // The image at `scale`, its centre on the display's: the bar's corners back in the image's pixels.
        const scale = fit[mode];
        const x0 = (image.width - monitor.width / scale) / 2;
        const y0 = (image.height - monitor.height / scale) / 2;
        [left, right, top, bottom] = [x0, x0 + monitor.width / scale, y0, y0 + barHeight / scale];
    } else {
        return null;
    }
    left = Math.max(0, left);
    top = Math.max(0, top);
    right = Math.min(image.width, right);
    bottom = Math.min(image.height, bottom);
    return right - left > 0 && bottom - top > 0 ? {x: left, y: top, width: right - left, height: bottom - top} : null;
}

/** The mean brightness (0..1) of `strip` (as `barStrip` gives it) in `pixels`: rows of `rowstride` bytes, each
 * pixel `channels` bytes (red, green, blue first). At least one pixel is read, whole ones only. */
export function meanLuminance(pixels, {width, height, rowstride, channels}, strip) {
    const x0 = Math.min(width - 1, Math.floor(strip.x));
    const y0 = Math.min(height - 1, Math.floor(strip.y));
    const x1 = Math.max(x0 + 1, Math.min(width, Math.ceil(strip.x + strip.width)));
    const y1 = Math.max(y0 + 1, Math.min(height, Math.ceil(strip.y + strip.height)));
    let sum = 0;
    for (let y = y0; y < y1; y++) {
        for (let x = x0; x < x1; x++) {
            const at = y * rowstride + x * channels;
            sum += 0.2126 * pixels[at] + 0.7152 * pixels[at + 1] + 0.0722 * pixels[at + 2];
        }
    }
    return sum / ((x1 - x0) * (y1 - y0) * 255);
}

/** Whether a wallpaper of that brightness is light, given whether it was (`was`): it doesn't flicker at the edge. */
export function isLight(luminance, was = false) {
    return luminance > (was ? DARK_BELOW : LIGHT_ABOVE);
}
