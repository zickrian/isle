// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// GNOME's Text Size (Settings → Accessibility) for the whole island, as far as the displays hold it (#92): a copy of
// the stylesheet at that zoom in place of Isle's own, and code's sizes at the same zoom (compat.js). At the usual
// size Isle's own stylesheet stays, as GNOME loaded it.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {displayScale, setZoom} from './compat.js';
import {BOTTOM_PADDING, EXPANDED_WIDTH, LARGE_PAGE_HEIGHT, LARGE_WIDTH, PAGE_HEIGHT} from './expanded.js';
import {homeLeast} from './homeRules.js';
import {LYRICS_WIDTH} from './pages/media.js';
import {headerWidth, textZoom, zoomedStylesheet} from './textSizeRules.js';

/** The open island's header and the room above it at most (CSS px): a pill's gap, its tabs, or a tall top bar. */
const HEADER_ROOM = 48;
/** The open island's shoulders each side, outside its body (CSS px; controller.js's EXPANDED_SHOULDER). */
const SHOULDER = 22;
/** The settings that decide what the header holds (its tabs, the capture button, icons alone): a change may change
 * what fits (see extension.js). */
export const TAB_KEYS = ['hidden-pages', 'app-usage', 'devices-page', 'usage-enabled', 'system-enabled', 'capture-button',
    'icon-only-tabs'];

/** How many tabs the header may show with these settings: each page not left out, and the call's. */
function tabCount(settings) {
    const hidden = settings.get_strv('hidden-pages');
    const own = ['home', 'music', 'notifications', 'focus', 'reminders', 'shelf', 'calendar']
        .filter(name => !hidden.includes(name)).length;
    const switched = ['app-usage', 'devices-page', 'usage-enabled', 'system-enabled']
        .filter(key => settings.get_boolean(key)).length;
    return 1 + own + switched;
}

/** The zoom for GNOME's Text Size (`desktop`: org.gnome.desktop.interface) on these displays, at Settings → Size:
 * the open island at its widest (lyrics, Home's least, or the header with every tab these settings give) and tallest,
 * with its shoulders, must fit each display, and at its usual width take no more than half of one (see
 * textSizeRules.js). Home itself leaves out the cards that don't fit, so it never needs more than its least. */
export function wantedZoom(settings, desktop) {
    const scale = displayScale();
    const large = settings.get_string('open-size') === 'large';
    const widest = Math.max(LYRICS_WIDTH + (large ? LARGE_WIDTH - EXPANDED_WIDTH : 0), homeLeast(large),
        headerWidth(tabCount(settings), settings.get_boolean('capture-button'), settings.get_boolean('icon-only-tabs'))) +
        2 * SHOULDER;
    const tallest = (large ? LARGE_PAGE_HEIGHT : PAGE_HEIGHT) + BOTTOM_PADDING + HEADER_ROOM;
    const displays = Main.layoutManager.monitors.map(monitor => [monitor.width / scale, monitor.height / scale]);
    return textZoom(desktop.get_double('text-scaling-factor'), displays, {widest, tallest, usual: EXPANDED_WIDTH});
}

/** Has St draw `extension`'s island at `zoom`: its own stylesheet at 1, else a copy at that size (kept in Isle's
 * cache, the one before it removed). GNOME takes whichever is loaded off when the extension is turned off. */
export function applyZoom(extension, zoom) {
    const record = Main.extensionManager.lookup(extension.uuid);
    const own = extension.dir.get_child('stylesheet.css');
    const dir = Gio.File.new_for_path(GLib.build_filenamev([GLib.get_user_cache_dir(), 'isle']));
    const wanted = zoom === 1 ? own : dir.get_child(`stylesheet-${zoom}.css`);
    if (record.stylesheet?.equal(wanted)) {
        setZoom(zoom);
        return;
    }
    if (zoom !== 1) {
        const [, css] = own.load_contents(null);
        GLib.mkdir_with_parents(dir.get_path(), 0o700);
        wanted.replace_contents(new TextEncoder().encode(zoomedStylesheet(new TextDecoder().decode(css), zoom)),
            null, false, Gio.FileCreateFlags.REPLACE_DESTINATION, null);
    }
    const theme = St.ThemeContext.get_for_stage(global.stage).get_theme();
    const before = record.stylesheet;
    if (before)
        theme.unload_stylesheet(before);
    theme.load_stylesheet(wanted);
    record.stylesheet = wanted;
    setZoom(zoom);
    if (before && !before.equal(own))
        GLib.unlink(before.get_path());
}
