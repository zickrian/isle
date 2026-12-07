// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Which container (left, centre or right) each item of the closed island sits in, and in what order, needing nothing
// of GNOME so tests run it anywhere (tests/). The layout is stored as strings in GSettings, so what is read back may be
// malformed: it is resolved here into one that always holds every known item exactly once.

/** The three containers, in the order items are searched and drawn. */
export const CONTAINERS = ['left', 'centre', 'right'];

/** The items that can be placed. */
export const KNOWN_ITEMS = ['vitals', 'clock', 'privacy', 'tray'];

/** The container each item is in until the user moves it: the centre keeps what the closed island showed there before
 * containers existed, and Vitals and the tray (the bar's other items) have their own pills on the right. */
export const DEFAULT_LAYOUT = {
    left: [],
    centre: ['clock', 'privacy'],
    right: ['vitals', 'tray'],
};

/** The side each of the two side containers sits on, until the user changes it. */
export const DEFAULT_SIDES = {left: 'left', right: 'right'};

const SIDES = ['left', 'right'];

/** `raw` ({left, centre, right}, each an array of ids, any part possibly missing or of the wrong type) as a layout
 * where every id of `known` is in exactly one container once: an id listed twice keeps its first place (containers in
 * `CONTAINERS` order, then position), one listed nowhere goes to the end of its default container, and one not in
 * `known` is dropped. */
export function resolveLayout(raw, {known = KNOWN_ITEMS, defaults = DEFAULT_LAYOUT} = {}) {
    const layout = {left: [], centre: [], right: []};
    const seen = new Set();
    for (const name of CONTAINERS) {
        const list = Array.isArray(raw?.[name]) ? raw[name] : [];
        for (const id of list) {
            if (typeof id !== 'string' || !known.includes(id) || seen.has(id))
                continue;
            seen.add(id);
            layout[name].push(id);
        }
    }
    for (const id of known) {
        if (seen.has(id))
            continue;
        const home = CONTAINERS.find(name => defaults[name]?.includes(id)) ?? 'centre';
        layout[home].push(id);
    }
    return layout;
}

/** `{left, right}` (the side of each side container, 'left' or 'right') from `raw`, an object or the stored string
 * "left:<side>,right:<side>". A value that is missing or not a side falls back to `defaults`; when both end up on the
 * same side the defaults are used, as two containers cannot share one. */
export function resolveSides(raw, defaults = DEFAULT_SIDES) {
    let parsed = raw;
    if (typeof raw === 'string') {
        parsed = {};
        for (const part of raw.split(',')) {
            const at = part.indexOf(':');
            if (at >= 0)
                parsed[part.slice(0, at).trim()] = part.slice(at + 1).trim();
        }
    }
    const pick = name => (SIDES.includes(parsed?.[name]) ? parsed[name] : defaults[name]);
    const sides = {left: pick('left'), right: pick('right')};
    return sides.left === sides.right ? {...defaults} : sides;
}

/** The ids each container draws, in order: `layout` (from `resolveLayout`) less the items for which `visible(id)` is
 * false, and less Vitals on a `secondary` display, which does not show it. */
export function visibleItems(layout, {visible = () => true, secondary = false} = {}) {
    const result = {};
    for (const name of CONTAINERS) {
        result[name] = (layout[name] ?? []).filter(id => visible(id) && !(secondary && id === 'vitals'));
    }
    return result;
}

/** Whether a side container is shown: it holds at least one visible item. The centre is never hidden for being empty,
 * so it is not asked. */
export function containerVisible(items) {
    return items.length > 0;
}

/** The width and gap a side container adds to the island's layout: none of either while it is hidden. */
export function containerFootprint(items, width, gap) {
    return containerVisible(items) ? {width, gap} : {width: 0, gap: 0};
}

/** `layout` as the strings GSettings stores: one per container, "<container>:<id>,<id>,...". */
export function encodeLayout(layout) {
    return CONTAINERS.map(name => `${name}:${(layout[name] ?? []).join(',')}`);
}

/** The raw layout ({left, centre, right}) from `encodeLayout`'s strings, for `resolveLayout`. Strings that are not
 * "<container>:..." are ignored, and a container named twice keeps its first. */
export function decodeLayout(strings) {
    const raw = {};
    for (const text of Array.isArray(strings) ? strings : []) {
        if (typeof text !== 'string')
            continue;
        const at = text.indexOf(':');
        const name = at < 0 ? '' : text.slice(0, at).trim();
        if (!CONTAINERS.includes(name) || name in raw)
            continue;
        raw[name] = text.slice(at + 1).split(',').map(id => id.trim()).filter(Boolean);
    }
    return raw;
}

/** `sides` ({left, right}, from `resolveSides`) after `container` ('left' or 'right') is moved to `side`: if the other
 * side container already has `side` the two swap, otherwise only `container` changes. Never returns two on one side. */
export function assignSide(sides, container, side) {
    if (!SIDES.includes(container) || !SIDES.includes(side))
        return {...sides};
    const other = container === 'left' ? 'right' : 'left';
    const result = {...sides, [container]: side};
    if (sides[other] === side)
        result[other] = sides[container];
    return result;
}

/** `order` (an array of ids in one container) with `id` moved one place earlier (`step` -1) or later (`step` 1); a step
 * past either end, or an `id` not in `order`, leaves it unchanged. Returns a new array. */
export function moveWithin(order, id, step) {
    const result = [...order];
    const from = result.indexOf(id);
    const to = from + step;
    if (from < 0 || (step !== -1 && step !== 1) || to < 0 || to >= result.length)
        return result;
    [result[from], result[to]] = [result[to], result[from]];
    return result;
}

/** Whether the move-earlier and move-later controls at `index` of a container with `length` items are enabled. */
export function arrowEnabled(index, length) {
    return {earlier: index > 0, later: index < length - 1};
}

/** `layout` with `id` removed from the container holding it and appended to the end of `target`'s list. Returns a new
 * layout; an unknown `target` leaves it unchanged. */
export function moveToContainer(layout, id, target) {
    const result = {};
    for (const name of CONTAINERS)
        result[name] = [...(layout[name] ?? [])];
    if (!CONTAINERS.includes(target))
        return result;
    for (const name of CONTAINERS)
        result[name] = result[name].filter(item => item !== id);
    result[target].push(id);
    return result;
}

/** The expanded container after `clicked` is clicked while `current` ('left', 'centre', 'right' or null) is expanded:
 * a different container takes over, the expanded one collapses (null). At most one container is ever returned. */
export function nextExpanded(current, clicked) {
    return clicked === current ? null : clicked;
}

/** The state a container renders in: 'expanded' if it is `expanded`, else 'closed' when it has visible `items` or is
 * the centre, else 'hidden' (an empty side container). Hover plays no part: drawing the closed containers up into the
 * top edge is the shared auto-hide state, not a per-container one. */
export function containerState(name, expanded, items) {
    if (name === expanded)
        return 'expanded';
    return name === 'centre' || containerVisible(items) ? 'closed' : 'hidden';
}

/** True when the pointer is on any container (`hoveredByContainer` is {left, centre, right} booleans). This is the
 * `hovered` input of `autoHide()`, so the pointer on one container counts as hovered for all of them. */
export function anyHovered(hoveredByContainer) {
    return CONTAINERS.some(name => hoveredByContainer?.[name] === true);
}

/** Left edge (stage px) of a side island `width` wide on `monitor` {x, width}: `margin` from the left edge for side
 * 'left', `margin` from the right edge for 'right'. Always inside the monitor (clamped when width > room). */
export function anchoredX(monitor, width, side, margin) {
    const left = monitor.x;
    const right = monitor.x + monitor.width - width;
    const wanted = side === 'right' ? monitor.x + monitor.width - margin - width : monitor.x + margin;
    return Math.max(left, Math.min(right, wanted));
}

/** Whether rects `a` and `b` ({x, y, width, height}, either possibly null) share any area. */
export function rectsOverlap(a, b) {
    return Boolean(a && b) && a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
}

/** The Active_Item for a Side_Island: `active` if it is in `items`, else the first of `items`, else null. */
export function resolveActive(items, active) {
    return items.includes(active) ? active : items[0] ?? null;
}

/** Header_Row icon ids for a Side_Island: its visible items, in order. */
export function headerItems(items) {
    return [...items];
}

/** The Open_Island after a click on `container` (see `nextExpanded`) plus what must close: `{open, close}`, where
 * `close` is the island that was open and is not the one now (so the controller closes it first). */
export function openAfterClick(current, clicked) {
    const open = nextExpanded(current, clicked);
    return {open, close: current !== null && current !== open ? current : null};
}

/** Where Quick Settings can live: a tab of the centre island, or an item of the corner island on the screen's left or
 * right (the `quick-settings-placement` setting). It is no item of the layout, which is of the closed island. */
export const QUICK_PLACEMENTS = ['centre', 'left', 'right'];

/** Where Quick Settings is held: `placement` (anything else is 'centre') while it can be (`wanted`, see
 * `quickPageWanted`), else null, held nowhere. It is held in one place only. */
export function quickHost(placement, wanted) {
    if (!wanted)
        return null;
    return QUICK_PLACEMENTS.includes(placement) ? placement : 'centre';
}

/** `items` ({left, right}, the ids each corner island on that side of the screen draws) with 'quick' at the end of the
 * one on the side `host` names; the same for a host that is the centre or none. Returns new arrays. */
export function withQuick(items, host) {
    const result = {left: [...items.left], right: [...items.right]};
    if (host === 'left' || host === 'right')
        result[host] = [...result[host].filter(id => id !== 'quick'), 'quick'];
    return result;
}
