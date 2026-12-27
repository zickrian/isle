// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The order the task lists stand in, and where one dragged among them goes (see `Reorder`).

/** isled's stand-in for Super Productivity's projects, until they are read. */
const UNREAD = 'sp:not read';
/** How fast (px a tick) the lists scroll with one held right at their edge. */
const FASTEST = 8;

/** `lists` as `order`, a list of ids, has them; those it does not name after them, as they came. */
export function inOrder(lists, order) {
    const at = ({id}) => (order.includes(id) ? order.indexOf(id) : order.length);
    return [...lists].sort((a, b) => at(a) - at(b));
}

/** `order` with list `id` in place `to` of those `shown`. One not shown now (its app closed, say) keeps its place. */
export function moved(order, shown, id, to) {
    const known = shown.filter(each => each !== UNREAD);
    const rest = known.filter(each => each !== id);
    if (rest.length < known.length)
        rest.splice(to, 0, id);
    const next = rest.values();
    return [...order.map(each => (known.includes(each) ? next.next().value : each)), ...next];
}

/** The place the one at `from` of `spans` ({start, size} each, in order) takes, dragged `by` px: that of the last whose
 * middle its edge has passed. */
export function slotFor(spans, from, by) {
    const middle = ({start, size}) => start + size / 2;
    const {start, size} = spans[from];
    let to = from;
    while (to < spans.length - 1 && start + size + by > middle(spans[to + 1]))
        to++;
    while (to > 0 && start + by < middle(spans[to - 1]))
        to--;
    return to;
}

/** How far each of `spans` stands from its place with the one at `from` gone to `to`. */
export function shifts(spans, from, to) {
    const step = Math.sign(to - from);
    const last = spans.length - 1;
    const gap = last > 0 ? spans[1].start - spans[0].start - spans[0].size : 0;
    const passed = spans.map((_, at) => step !== 0 && (at - from) * step > 0 && (to - at) * step >= 0);
    const way = spans.reduce((sum, {size}, at) => sum + (passed[at] ? size + gap : 0), 0);
    return spans.map((_, at) => {
        if (at === from)
            return step * way;
        return passed[at] ? -step * (spans[from].size + gap) : 0;
    });
}

/** How far to scroll (px a tick) with the pointer at `at`, near (within `reach`) an end of what shows from `start` to
 * `end`: faster the nearer; 0 away from both. */
export function edgeStep(at, start, end, reach) {
    const over = Math.max(0, start + reach - at) - Math.max(0, at - (end - reach));
    return over ? -Math.sign(over) * Math.ceil(FASTEST * Math.min(1, Math.abs(over) / reach)) : 0;
}

/** The place `step` on from `at` among `count`, held at the ends. */
export function stepped(at, step, count) {
    return Math.max(0, Math.min(count - 1, at + step));
}
