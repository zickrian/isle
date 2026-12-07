// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// How the Quick Settings page lays out GNOME's toggles and sliders as a header, tiles and slider rows, needing
// nothing of GNOME so tests run it anywhere (tests/). Sizes are CSS px (see `px` in compat.js).

import {orderedFirst, pageOrder} from './pageOrder.js';

/** The room between tiles, rows and sliders. */
export const GAP = 12;
/** Heights of a row of tiles, a slider row and the header (the battery and the system buttons, above the tiles). */
export const TILE_HEIGHT = 48;
export const SLIDER_HEIGHT = 30;
export const HEADER_HEIGHT = 30;
/** The room between the header and the tiles below it (`.isle-quick-header`'s bottom padding). */
export const HEADER_GAP = 32;
/** The room above the page's header (`.isle-page`'s top padding). */
export const PAGE_TOP = 6;
/** The room under the page's last row or menu panel (`.isle-quick-page`'s bottom padding), so the last row is not flush
 * with the island's rounded edge. It is inside the page's height, so the caps below include it. */
export const PAGE_BOTTOM = 8;
/** Tiles sit two to a row, as in GNOME's own panel, so each has room for its title, subtitle and chevron. */
export const TILE_COLUMNS = 2;
/** The island's width on this page, in CSS px, standard and Large: narrower than the other pages, as two columns of
 * tiles need no more. Each tile gets about 176 px (216 on Large) after the page's padding. */
export const QUICK_WIDTH = 400;
export const LARGE_QUICK_WIDTH = 480;
/** The tallest the grid page grows, and the fixed height of the page while a menu is open in it (header included),
 * standard and Large. They are equal, so opening a menu never shrinks a full grid. Longer lists scroll inside them, whatever the size of the display. */
export const GRID_MAX_HEIGHT = 300;
export const LARGE_GRID_MAX_HEIGHT = 360;
export const DETAIL_HEIGHT = GRID_MAX_HEIGHT;
export const LARGE_DETAIL_HEIGHT = LARGE_GRID_MAX_HEIGHT;
/** What the open menu's header and panel padding take, until the page measures them. */
export const DETAIL_CHROME = 44;
/** Sliders (volume, brightness, and any an extension adds) follow the tiles, one to a row. */
export const SLIDER_COLUMNS = 1;

/** The header's buttons (the `quick-footer-order` setting keeps its old name), in the order shown. Roles are named by
 * `compat.js`. */
export const FOOTER_ROLES = ['screenshot', 'settings', 'lock', 'power'];

/** Whether `item` (a toggle) takes a full row: GNOME's Background Apps item, whose class name says so. */
function isWide(item) {
    return /BackgroundApps/.test(item.actor?.constructor?.name ?? '');
}

/** What a grid item becomes. `items` are descriptors, in the order GNOME lays them out:
 * `{kind: 'toggle' | 'menu-toggle' | 'slider' | 'system' | 'other', visible, ...}`. Hidden ones are dropped (GNOME hides
 * a toggle its service has none of, and shows it again), 'other' ones (the layout's placeholder) are never shown.
 * Returns `{tiles, sliders, wide, system}`: `wide` are the toggles that take a row of their own, `system` is the first system item, or null. */
export function classify(items) {
    const tiles = [];
    const sliders = [];
    const wide = [];
    let system = null;
    for (const item of items) {
        if (item.kind === 'system') {
            system ||= item;
            continue;
        }
        if (!item.visible)
            continue;
        if (item.kind === 'toggle' || item.kind === 'menu-toggle')
            (isWide(item) ? wide : tiles).push(item);
        else if (item.kind === 'slider')
            sliders.push(item);
    }
    return {tiles, sliders, wide, system};
}

/** The island's width on the Quick Settings page. */
export function quickWidthFor(large) {
    return large ? LARGE_QUICK_WIDTH : QUICK_WIDTH;
}

/** The body of the page (below the header) for a page of `height`, which is the room below its top padding and above
 * its bottom padding's end, so `PAGE_BOTTOM` is taken off. */
export function bodyHeight(height) {
    return Math.max(0, height - HEADER_HEIGHT - HEADER_GAP - PAGE_BOTTOM);
}

/** The slider rows for `count` sliders, one to a row (`SLIDER_COLUMNS`): each row is the indices of its sliders. */
export function sliderRows(count) {
    const rows = [];
    for (let start = 0; start < count; start += SLIDER_COLUMNS) {
        const row = [];
        for (let index = start; index < Math.min(count, start + SLIDER_COLUMNS); index++)
            row.push(index);
        rows.push(row);
    }
    return rows;
}

/** The layout for `tileCount` tiles, `sliderCount` sliders and `wideCount` full-width items (Background Apps) in
 * `width` by `height`: `{columns, tileWidth, rows, sliderRows, sliderWidth, content, body, scrolls}`. Tiles sit two to
 * a row; after them each slider and each wide item takes a row of its own, the whole `width` (`sliderWidth`).
 * `content` is what they take, `body` the room for them; when `content` is more, `scrolls` is true and the wheel moves
 * the body, so nothing is clipped. */
export function layoutFor({width, height, tileCount, sliderCount, wideCount = 0}) {
    const columns = TILE_COLUMNS;
    const tileWidth = Math.floor((width - GAP * (columns - 1)) / columns);
    const rows = Math.ceil(tileCount / columns);
    const sliderRowCount = Math.ceil(sliderCount / SLIDER_COLUMNS);
    const sliderWidth = width;
    const parts = [];
    if (rows > 0)
        parts.push(rows * TILE_HEIGHT + (rows - 1) * GAP);
    if (sliderRowCount > 0)
        parts.push(sliderRowCount * SLIDER_HEIGHT + (sliderRowCount - 1) * GAP);
    if (wideCount > 0)
        parts.push(wideCount * TILE_HEIGHT + (wideCount - 1) * GAP);
    const content = parts.reduce((sum, part) => sum + part, 0) + GAP * Math.max(0, parts.length - 1);
    const body = bodyHeight(height);
    return {
        columns, tileWidth, rows, sliderRows: sliderRows(sliderCount), sliderWidth, content, body, scrolls: content > body,
    };
}

/** The page's height (CSS px) that holds the header and the whole grid, for a page of `base` height whose display has
 * `room` (null for no limit but `base`). It follows the content, so a short grid leaves no empty block; never over the
 * larger of `base` and `room`, nor over the page's own cap (`large` picks Large's): where either is reached the grid
 * scrolls (see `layoutFor`). With nothing to show it is `base`. */
export function pageHeightFor({base, room, width, tileCount, sliderCount, wideCount = 0, large = false}) {
    const {content} = layoutFor({width, height: base, tileCount, sliderCount, wideCount});
    const need = content > 0 ? PAGE_TOP + HEADER_HEIGHT + HEADER_GAP + content + PAGE_BOTTOM : base;
    const cap = room === null || room === undefined ? Infinity : Math.max(base, room);
    const own = Math.max(base, large ? LARGE_GRID_MAX_HEIGHT : GRID_MAX_HEIGHT);
    return Math.min(cap, own, need);
}

/** The page's height while a menu is open in it: the room above, the header and panel (`chrome`), the menu's natural
 * height (`menuHeight`, 0 when not known yet) and `PAGE_BOTTOM`, so no empty block shows under a short menu. A longer
 * menu stops at the cap (the display's `room`, else the grid's max) and scrolls. */
export function detailHeightFor({base, room, large = false, menuHeight = 0, chrome = DETAIL_CHROME}) {
    const cap = room === null || room === undefined ? Infinity : Math.max(base, room);
    // Until the menu is measured, the grid's own cap; then as tall as the menu, up to the room there is.
    const natural = menuHeight > 0 ? PAGE_TOP + chrome + menuHeight + PAGE_BOTTOM : large ? LARGE_DETAIL_HEIGHT : DETAIL_HEIGHT;
    return Math.max(base, Math.min(cap, natural));
}

/** A stable id for the tile of `item` ({actor}): the name of its toggle's class, which GNOME and the extensions that
 * add toggles keep from one session to the next, unlike the title (a language) or the place (it moves). A second tile
 * of the same class gets '#2', a third '#3', counting those already `taken`. */
export function tileId(item, taken) {
    const base = item.actor?.constructor?.name || 'tile';
    let id = base;
    for (let count = 2; taken.includes(id); count++)
        id = `${base}#${count}`;
    return id;
}

/** `tiles` (each with its `id`) in the order of `wanted` (the `quick-tile-order` setting), whatever order GNOME has
 * them in. Ids it does not name, such as a toggle added later, stay after, in GNOME's order. */
export function orderTiles(tiles, wanted = []) {
    const order = orderedFirst(tiles.map(tile => tile.id), wanted);
    return order.map(id => tiles.find(tile => tile.id === id));
}

/** A tile's two lines: the title, and a subtitle that falls back to "On" or "Off" when the toggle has none, as the
 * toggles that only switch have. A toggle with no title shows its subtitle as the title and no second line. */
export function tileText({title, subtitle, checked}) {
    const name = (title ?? '').trim();
    const detail = (subtitle ?? '').trim();
    if (!name)
        return {title: detail, subtitle: ''};
    return {title: name, subtitle: detail || (checked ? 'On' : 'Off')};
}

/** The header's buttons to show from `found` (`[{role, visible}]`): the known roles, hidden ones dropped, in the order
 * of `wanted` (the `quick-footer-order` setting, made whole by `pageOrder`) whatever order GNOME has them in. */
export function footerOrder(found, wanted = []) {
    const order = pageOrder(wanted, FOOTER_ROLES);
    const shown = found.filter(button => button.visible && FOOTER_ROLES.includes(button.role));
    return shown.sort((a, b) => order.indexOf(a.role) - order.indexOf(b.role));
}

/** The header's battery for `look` (`statusLook` in barItemRules.js): null on a desktop (no battery), else its %
 * and its state, "Charging" on the charger, "Plugged in" once full there, "On battery" off it. */
export function batteryText({percent}) {
    if (percent === null || percent === undefined)
        return null;
    return {percent: `${percent}%`};
}

/** Whether leaving the page's detail should also ask the island to close: the power menu's actions (Suspend, Restart,
 * Power Off, Log Out) leave the session or lock the screen; every other menu only goes back to the tiles. */
export function closesIsland(role) {
    return role === 'power';
}
