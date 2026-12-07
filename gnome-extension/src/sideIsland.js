// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// An island pinned to a corner of the main display, holding what a side container holds (Settings → Top bar in the
// island): one `Island` with its anchor at that corner and a closed pill for a view. It is added to the stage as
// the island's copies on other displays are (mirror.js), and sized as the closed island is (the controller's
// `_compactShape`): the controller gives it the pill's gap and body height as `shape`.

import Clutter from 'gi://Clutter';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {cssLength, isWayland, uiScale} from './compat.js';
import {Island} from './island.js';
import {resolveActive} from './barContainerRules.js';
import {SideClosedView, SideOpenView, OPEN_BOTTOM, OPEN_HEADER, OPEN_SPACING} from './sideViews.js';

/** The pill's distance from the screen's edge, in CSS pixels. */
export const CORNER_MARGIN = 12;

/** The open island's width before anything can be measured (the view on the stage measures the real one), and its
 * content's height then, in CSS pixels: a pane's worth. PILL_HEADER_TOP is the room between the pill's top and the
 * header, as the centre has it. */
const OPEN_WIDTH = 340;
const OPEN_WIDTH_LARGE = 400;
const OPEN_CONTENT = 120;
/** The header's tabs sit as far from the island's top as its padding keeps everything from the sides (14 px: 12 here,
 * the tab 2 px down its 32 px header), and its corners are concentric with theirs: the tabs' 10 px radius plus that
 * padding. Narrower than the centre, it takes a smaller radius than the centre's 32. */
const OPEN_HEADER_TOP = 12;
const OPEN_RADIUS = 24;
/** With no header row (one item), the pane starts this far below the island's top; the pages' own 6 px top padding
 * makes it the 14 px the sides have. */
const OPEN_PANE_TOP = 8;

export class SideIsland {
    /** `side` is 'left' or 'right'; `services` are what the closed view watches: `{daemon, settings, privacy, call,
     * audio, vitals}` (a copy gets no `vitals`, so its pill is left out). With `copy` (the options), it is a copy on
     * another display: the closed pill only, never opening, hidden when empty or when the real island is there
     * (`shown`); `onHover(copy)` and `onRelease(copy, event)` run as the pointer comes onto it or a press on it
     * ends (as the island's own copies, see mirror.js). */
    constructor(side, services, {copy = false, monitor = null, onHover = null, onRelease = null} = {}) {
        this.side = side;
        this._copy = copy;
        this.items = [];
        /** Whether a copy shows, the real island being elsewhere; a real island always does. */
        this._shown = !copy;
        /** The pill's room above it and its body's height, in stage pixels, as the controller last said. */
        this._shape = null;
        this.island = new Island();
        this.closedView = new SideClosedView({side, ...services});
        this.island.addView(this.closedView);
        this.openView = copy ? null : new SideOpenView(services);
        /** The real island's tray is the bar's items on the pill itself, opened item by item: no pane of its own. */
        this._trayOnPill = Boolean(services.barItems) && !copy;
        this._open = false;
        /** Whether auto-hide has faded it away (see `setAutoHidden`). */
        this._autoHidden = false;
        /** Told what the user did: `onItemClicked(id)` on the closed pill ('' for the pill itself),
         * `onCloseRequested()` from the open island's header. */
        this.onItemClicked = null;
        this.onCloseRequested = null;
        /** Called each time it takes a new shape (opened, closed, its items or panes changed). */
        this.onMorph = null;
        this.closedView.connect('item-clicked', (_view, id) => this.onItemClicked?.(id));
        // The closed view's own click handler covers its pill, but the island has clickable padding around that view.
        // Pressing that padding should open the same container, just like pressing the pill itself.
        const openFromPadding = (_actor, event) => {
            const type = event.type();
            if (event.get_source() !== this.island ||
                (type !== Clutter.EventType.BUTTON_RELEASE && type !== Clutter.EventType.TOUCH_END))
                return Clutter.EVENT_PROPAGATE;
            if (type === Clutter.EventType.BUTTON_RELEASE && event.get_button() !== Clutter.BUTTON_PRIMARY)
                return Clutter.EVENT_PROPAGATE;
            this.onItemClicked?.('');
            return Clutter.EVENT_STOP;
        };
        this.island.connect('button-release-event', openFromPadding);
        this.island.connect('touch-event', openFromPadding);
        if (this.openView) {
            this.island.addView(this.openView);
            this.openView.connect('close-requested', () => this.onCloseRequested?.());
            // A pane changed what it shows (a reading, the battery's level): the open island sizes itself again.
            this.openView.connect('size-changed', () => this._open && this._render({gentle: true}));
        }
        this.island.anchor = {side, margin: CORNER_MARGIN * uiScale()};
        if (monitor)
            this.island.monitor = monitor;
        // Not drawn until it has its size and something to show.
        this.island.visible = false;
        Main.layoutManager.addChrome(this.island);
        if (copy) {
            // The pill's own parts take a release before it reaches the island, so it is taken on the way down
            // (the capture): whatever was pressed there, the real island comes (see the controller).
            this.island.connect('captured-event', (_actor, event) => {
                const type = event.type();
                if (type !== Clutter.EventType.BUTTON_RELEASE && type !== Clutter.EventType.TOUCH_END)
                    return Clutter.EVENT_PROPAGATE;
                onRelease?.(this, event);
                return Clutter.EVENT_STOP;
            });
            this.island.connect('notify::hovered', () => onHover?.(this));
        }
        this.closedView.connect('content-changed', () => this._render());
        // Measured again once on the stage, where text and icons have their sizes.
        this.closedView.connect('notify::mapped', () => this.closedView.mapped && this._render());
        this.island.connect('destroy', () => {
            this._destroyed = true;
        });
    }

    /** Whether it is a copy on another display. */
    get copy() {
        return this._copy;
    }

    /** The display it sits on: `{x, y, width, height}`. */
    get atMonitor() {
        return this.island._monitor;
    }

    /** Whether it shows its open island. */
    get open() {
        return this._open;
    }

    /** Whether a copy shows (the real island elsewhere); a real island is told nothing by it. */
    set shown(shown) {
        if (shown === this._shown)
            return;
        this._shown = shown;
        this._render();
    }

    /** Opens it on the item `id` (the first one if it is '' or not here), growing from the pill as the centre does. */
    openFor(id) {
        const items = this._openItems;
        if (this._copy || this._destroyed || !this._shape || !items.length)
            return;
        this._open = true;
        this.openView.setItems(items);
        this.openView.setActive(resolveActive(items, id));
        this.openView.setShown(true);
        this._render();
    }

    /** The items the open island has a pane for: all but the tray, when that is on the pill. */
    get _openItems() {
        return this._trayOnPill ? this.items.filter(id => id !== 'tray') : this.items;
    }

    /** Whether it has anything to open on: a pill of nothing but the tray opens item by item instead. */
    get canOpen() {
        return !this._copy && this._openItems.length > 0;
    }

    /** Closes it back to the pill. */
    close() {
        if (!this._open)
            return;
        this._open = false;
        this.openView.setShown(false);
        this._render();
    }

    /** The display it sits on: `{x, y, width, height}`. */
    set monitor(monitor) {
        this.island.monitor = monitor;
    }

    /** The items it shows, in order (see `SideClosedView.setItems`), sized by `shape`: `{gap, body, inBar, large}`;
     * `gap` and `body` in stage pixels. */
    setItems(items, shape) {
        this.items = [...items];
        this._shape = shape;
        this.island.anchor = {side: this.side, margin: CORNER_MARGIN * uiScale()};
        this.island.pillGap = shape.gap;
        this.island.topInset = 0;
        this._style(shape);
        this.closedView.setItems(items);
        if (this.openView) {
            this.openView.large = shape.large;
            this.openView.setItems(this._openItems);
        }
        if (!this._openItems.length) {
            this._open = false;
            this.openView?.setShown(false);
        }
        this._render();
    }

    /** Whether the pointer is on it (or on the top band where it rests hidden, see Island.setAutoHidden). */
    get hovered() {
        return this.island.hovered;
    }

    /** Fades it out or back with the centre island's auto-hide (the controller's `_setAutoHidden`); `onBar`, in the
     * top bar of its display. */
    setAutoHidden(hidden, band, onBar) {
        this.island.setAutoHidden(hidden, band);
        if (hidden === this._autoHidden)
            return;
        this._autoHidden = hidden;
        // On X11, out of the input region in the bar, as the island's copies (see mirror.js).
        if (!isWayland()) {
            Main.layoutManager.untrackChrome(this.island);
            Main.layoutManager.trackChrome(this.island, {affectsInputRegion: !hidden || !onBar});
        }
    }

    /** The closed pill's size, as `_compactShape` gives a pill's. */
    size() {
        const {gap, body} = this._shape;
        // An even width: as much to either side of the centre it is measured from.
        const width = 2 * Math.round(this.closedView.preferredWidth / 2);
        return {width, height: gap + body, radius: body / 2, shoulder: 0, gap};
    }

    /** The open island's size: its own radius (OPEN_RADIUS), the centre's gap (the controller's `shape.openGap`),
     * width and content from the view's panes where they can be measured (see `SideOpenView.naturalSize`). */
    openSize() {
        const scale = uiScale();
        const {openGap, large} = this._shape;
        const natural = this.openView.naturalSize();
        const width = natural?.width ?? (large ? OPEN_WIDTH_LARGE : OPEN_WIDTH) * scale;
        const content = natural?.contentHeight ?? OPEN_CONTENT * scale;
        const header = this.openView.headerShown;
        const inset = openGap + (header ? OPEN_HEADER_TOP : OPEN_PANE_TOP) * scale;
        return {width: 2 * Math.round(width / 2),
            height: inset + ((header ? OPEN_HEADER + OPEN_SPACING : 0) + content + OPEN_BOTTOM) * scale,
            radius: OPEN_RADIUS * scale, shoulder: 0, gap: openGap, inset};
    }

    /** Its type follows the bar's size (in it) or the larger one (hanging below), and Large (Settings → Size). */
    _style(shape) {
        const scale = uiScale();
        const view = this.closedView;
        for (const [name, on] of [['isle-compact-in-bar', shape.inBar], ['isle-compact-large', shape.large]]) {
            if (on)
                view.add_style_class_name(name);
            else
                view.remove_style_class_name(name);
        }
        view.style = `padding-top: ${cssLength(shape.gap / scale)};`;
    }

    _render({gentle = false} = {}) {
        if (this._destroyed || !this._shape)
            return;
        if (this._open) {
            const size = this.openSize();
            this.openView.style = `padding-top: ${cssLength(size.inset / uiScale())};`;
            this.openView.set_size(size.width, size.height);
            this.island.morph(size, this.openView, {gentle});
            this._showIsland();
            this.onMorph?.();
            return;
        }
        const view = this.closedView;
        if (!view.hasContent || !this._shown) {
            this.island.visible = false;
            return;
        }
        const size = this.size();
        view.set_size(size.width, size.height);
        this.island.morph(size, view);
        this._showIsland();
        this.onMorph?.();
    }

    _showIsland() {
        if (!this.island.visible) {
            this.island.visible = true;
            // Shown now, it takes its shape at once rather than growing from nothing.
            this.island.settle({views: true});
        }
    }

    destroy() {
        // Its view watches the services, and goes with it.
        if (!this._destroyed)
            this.island.destroy();
    }
}
