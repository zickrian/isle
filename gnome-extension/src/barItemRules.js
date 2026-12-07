// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Which of the top bar's items move into the island's tray, and where each goes back to, needing nothing of
// GNOME so tests run it anywhere (tests/). Items are known by their `statusArea` role, which other extensions
// choose and keep for as long as they are enabled.

import {orderedFirst} from './pageOrder.js';
import {isVitals} from './vitalsRules.js';

/** GNOME's clock is never moved: the island's own clock and Calendar page already take its place (shell.js). */
const NEVER_MOVED = ['dateMenu'];

/** GNOME's Quick Settings indicator: moved with the rest, but not shown in the tray's row. It has its own ways to
 * open (the pill, the header), and its menu is anchored to the island while the item is away. */
export const QUICK_SETTINGS = 'quickSettings';
const NOT_IN_ROW = [QUICK_SETTINGS];

/** Whether the item with role `id` moves into the island: not Isle's own (`own`, the roles it adds to the bar),
 * not GNOME's clock, and not one the user keeps in the bar (`keep`). */
export function movesToIsland(id, {own = [], keep = []} = {}) {
    return Boolean(id) && !NEVER_MOVED.includes(id) && !own.includes(id) && !keep.includes(id);
}

/** Whether the item with role `id` has a place in the tray's row once moved: Vitals has its own corner item, and is
 * kept out of sight, still moved, so its readings go on. */
export function inRow(id) {
    return !NOT_IN_ROW.includes(id) && !isVitals(id);
}

/** The style classes the island adds to the actor of the item with role `id` in the tray, for what the theme's bar
 * styles do not reach: every item gets `isle-bar-item`, and Vitals `isle-bar-vitals` (its readings are labels and
 * icons of its own, sized and coloured there). */
export function barItemClasses(id) {
    return isVitals(id) ? ['isle-bar-item', 'isle-bar-vitals'] : ['isle-bar-item'];
}

/** The index to remember for an item found at `index` in its box, when items already moved from that box had the
 * original indexes `moved`: `index` counts only what is left in the box, so each earlier hole is counted back in. Two
 * items moved one after the other would otherwise both be remembered at 0, and come back in the wrong order. */
export function originalIndex(index, moved) {
    let original = index;
    for (const gone of [...moved].sort((a, b) => a - b)) {
        if (gone <= original)
            original++;
    }
    return original;
}

/** Where to put back an item remembered at `original`, in a box now holding `count` children, while items with the
 * original indexes `stillMoved` are still away: those before it are not in the box to count. */
export function restoreIndex(original, stillMoved, count) {
    const holes = stillMoved.filter(index => index < original).length;
    return Math.max(0, Math.min(count, original - holes));
}

/** `records` ({box, index}, in any order) in the order to put them back: by original index, so each lands where
 * the ones before it have already made room. Stable for items of the same index, and for another box's. */
export function restoreOrder(records) {
    return [...records].sort((a, b) => a.index - b.index);
}

/** The ids of the tray's row in the order of `wanted` (the `bar-item-order` setting): those it names first, the
 * rest after in the order they came. Ids no longer there are ignored. */
export function orderBarItems(ids, wanted = []) {
    return orderedFirst(ids, wanted);
}

/** An item as the extension tells Settings of it (the prefs process cannot see the shell's `statusArea`): one
 * string, as a GSettings key holds them. */
export function encodeItem(id, name) {
    return `${id}\t${name || id}`;
}

/** `{id, name}` from `encodeItem`'s string; the id doubles as the name when none was given. */
export function decodeItem(text) {
    const at = text.indexOf('\t');
    if (at < 0)
        return {id: text, name: text};
    return {id: text.slice(0, at), name: text.slice(at + 1) || text.slice(0, at)};
}

/** Whether one of the extensions in `enabled` (their uuids, from GNOME's `enabled-extensions`) puts app tray icons in
 * the bar: AppIndicator (Ubuntu's too) or a StatusNotifier one. Without it the tray has no icons to hold. */
export function hasTrayExtension(enabled) {
    return enabled.some(uuid => /appindicator|status-?notifier/i.test(uuid));
}

/** Whether the pill and the open island's header show the battery and network icons: they stand in for Quick Settings,
 * so only while it has left the bar (the switch is on and it is not one of the items kept there). */
export function showsStatus(on, keep) {
    return Boolean(on) && !keep.includes(QUICK_SETTINGS);
}

/** Whether the Quick Settings page holds GNOME's own Quick Settings: the same condition as the status icons (the
 * switch is on and it is not kept in the bar), and the page's actors were found in this GNOME (`found`). Without them
 * the popup flow stays. */
export function quickPageWanted(on, keep, found) {
    return showsStatus(on, keep) && Boolean(found);
}

/** What a click on the status icons (or Super+S) does: 'popup' opens GNOME's own menu from the pill (the page is not
 * there), 'close' shuts the island when it is already open on that page, else 'show' opens the island on it. */
export function quickSettingsAction(pageAvailable, onPage) {
    if (!pageAvailable)
        return 'popup';
    return onPage ? 'close' : 'show';
}

/** What the status icons show for isled's `system` state ({battery: {percent, plugged}|null, network: {connected,
 * connection}}): the battery's level (none on a desktop, so no icon), whether it is `low`, and the network's kind:
 * 'wifi', 'wired' (any other connection) or 'off'. isled does not tell Wi-Fi strength, so there is none to show. */
export function statusLook(system, low = 20) {
    const battery = system?.battery;
    const percent = battery && Number.isFinite(battery.percent) ? Math.round(battery.percent) : null;
    const network = system?.network;
    return {
        percent,
        low: percent !== null && !battery.plugged && percent <= low,
        plugged: percent !== null && Boolean(battery.plugged),
        network: !network?.connected ? 'off' : network.connection === 'wifi' ? 'wifi' : 'wired',
    };
}

/** GNOME's own battery icon for `percent` (null for none): its level in steps of ten, as the shell's Quick Settings
 * picks it, with the charging variant on the charger. A low one on battery is the caution sign. */
export function batteryIconName(percent, plugged, low) {
    if (percent === null)
        return null;
    if (low && !plugged)
        return 'battery-caution-symbolic';
    const level = Math.max(0, Math.min(10, Math.round(percent / 10))) * 10;
    if (level === 100)
        return plugged ? 'battery-level-100-charged-symbolic' : 'battery-level-100-symbolic';
    return plugged ? `battery-level-${level}-charging-symbolic` : `battery-level-${level}-symbolic`;
}

/** GNOME's own icon for a network of `kind` (see `statusLook`). isled gives no signal strength, so a Wi-Fi one is
 * shown as a good signal. */
export function networkIconName(kind) {
    if (kind === 'wifi')
        return 'network-wireless-signal-good-symbolic';
    if (kind === 'wired')
        return 'network-wired-symbolic';
    return 'network-offline-symbolic';
}

/** The power profiles GNOME offers, with their icon and name; any other value (a daemon newer than this) has none. */
const POWER_PROFILES = {
    'power-saver': {icon: 'power-profile-power-saver-symbolic', label: 'Power Saver'},
    'balanced': {icon: 'power-profile-balanced-symbolic', label: 'Balanced'},
    'performance': {icon: 'power-profile-performance-symbolic', label: 'Performance'},
};

/** `{icon, label}` of the power profile `name`, or null when it is not one this knows (or there is none). */
export function powerProfileLook(name) {
    return Object.hasOwn(POWER_PROFILES, name) ? POWER_PROFILES[name] : null;
}

/** `powerProfileLook` for what the bar shows: Balanced is the usual state, so it has no icon and only the other two do. */
export function statusProfileLook(name) {
    return name === 'balanced' ? null : powerProfileLook(name);
}

/** The Quick Settings indicators SystemStatus draws itself, by the property GNOME's `quickSettings` keeps each under:
 * the network, the sound output, the battery (`_system`) and the power profile. The rest are mirrored as they are. */
export const SELF_DRAWN_INDICATORS = ['_network', '_volumeOutput', '_system', '_powerProfiles'];

/** Whether the indicator kept under `name` is one SystemStatus draws itself. */
export function drawnByStatus(name) {
    return SELF_DRAWN_INDICATORS.includes(name);
}

/** Whether a mirrored indicator icon shows: its own `visible` and that of every actor above it up to GNOME's
 * indicators box (`ancestors`, each a boolean), as GNOME would draw it. */
export function mirrorShown(visible, ancestors) {
    return Boolean(visible) && ancestors.every(Boolean);
}

/** The style classes a mirror takes from its source's (`classes`, a space separated string): GNOME's own
 * `system-status-icon` is left out, its size and padding are for the top bar. Others (the red of screen recording) stay. */
export function mirrorStyleClass(classes) {
    const kept = (classes ?? '').split(/\s+/).filter(name => name && name !== 'system-status-icon');
    return ['isle-status-icon', ...kept].join(' ');
}

/** What gives way on a crowded pill, in order: the title (the song's, or other text) is shortened first, then the
 * battery's % is dropped, and the icons never. `room` is the width left for both after everything else, `title` the
 * title's own width (0 for none), `percent` the width the % costs, `least` the shortest title still worth showing.
 * Returns the title's width and whether the % stays. */
export function crowdedPill({room, title, percent, least}) {
    if (title + percent <= room)
        return {title, percent: true};
    // A shorter title makes room for the %, down to the least that still reads.
    const shortened = room - percent;
    if (shortened >= Math.min(title, least))
        return {title: shortened, percent: true};
    // The title at its least still does not fit with it: the % goes, and the title takes what is left.
    return {title: Math.min(title, Math.max(room, least)), percent: false};
}

/** The order a crowded status group gives its optional parts up in: Vitals' values (the pill's own, beside the group),
 * then the battery's %, then the performance mode, then the sound. The network and battery icons are not in it: they
 * never go. */
export const STATUS_DROP_ORDER = ['vitals', 'percent', 'profile', 'sound'];

/** `crowdedPill` for the whole group. `parts` holds the width each optional part costs (0 or missing for one not shown);
 * `title` may be 0 (a pill with no song). The title is cut first, then the parts go in `STATUS_DROP_ORDER`, each time
 * the title is given what is left. Returns the title's width and the parts that stay. */
export function crowdedStatus({room, title, parts, least}) {
    const kept = STATUS_DROP_ORDER.filter(name => parts[name] > 0);
    for (;;) {
        const cost = kept.reduce((sum, name) => sum + parts[name], 0);
        const fit = crowdedPill({room, title, percent: cost, least});
        if (fit.percent || !kept.length) {
            return {title: fit.title, keep: Object.fromEntries(STATUS_DROP_ORDER.map(name => [name, kept.includes(name)]))};
        }
        // Dropped in the order of the list: the first of the kept goes.
        kept.shift();
    }
}
