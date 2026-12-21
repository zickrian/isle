// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {VERTICAL, iconSize, px} from '../compat.js';
import {BATTERY_SIZES, LOW_BATTERY, shownPercent} from '../batteryRules.js';
import * as Palette from '../palette.js';
import * as Theme from '../theme.js';
import {BatteryPill, Ring, deviceIcon, icon, iconButton, label, scrollSideways, underGear} from '../widgets.js';
import {Page} from './page.js';

/** Sizes in CSS pixels (see `px`): the room between cards, and the page's own top padding (`.isle-page`). */
const GAP = 8;
const PAGE_TOP = 6;
/** The title's line: the page is this much taller than its size's height, so the cards keep their room. */
const TITLE_HEIGHT = 32;
/** Side by side (Settings → Pages → Devices): tiles the page shows at once, more scroll sideways; a tile's ring. */
const TILES_SHOWN = 5;
const TILE_RING = 44;
/** Rows of cards the page shows at once; more scroll. */
const ROWS_SHOWN = 3;

/** A card's height (CSS px); three rows to the page take a little less, the same card a touch denser. */
const CARD_HEIGHT = 52;
/** How many cards a row holds for `count`: one each up to three, then two side by side. */
function columnsFor(count) {
    return count <= 3 ? 1 : 2;
}

/** How many cards share the row card `index` of `count` is in: an odd last one has the row to itself. */
function rowmates(index, count) {
    const columns = columnsFor(count);
    const full = Math.floor(count / columns) * columns;
    return index < full ? columns : count - full;
}

// The cards from the page's top, rows as tall as CARD_HEIGHT (three to the page take less; the rest scroll), each
// row's cards sharing its width. On whole pixels, so their edges stay sharp.
const DeviceGrid = GObject.registerClass(
class DeviceGrid extends Clutter.LayoutManager {
    /** `height` is the page's content height, in CSS pixels. */
    _init(height) {
        super._init();
        this._height = height;
    }

    /** The page's content height, in CSS pixels (Settings → Size makes it taller). */
    set height(height) {
        if (height === this._height)
            return;
        this._height = height;
        this.layout_changed();
    }

    _rows(count) {
        return Math.ceil(count / columnsFor(count));
    }

    /** A row's height with `rows` rows: CARD_HEIGHT, or as three share the page's height. */
    _row(rows) {
        if (rows < ROWS_SHOWN)
            return px(CARD_HEIGHT);
        return Math.min(px(CARD_HEIGHT), Math.floor((px(this._height) - px(GAP) * (ROWS_SHOWN - 1)) / ROWS_SHOWN));
    }

    vfunc_get_preferred_width(_container, _forHeight) {
        return [0, 0];
    }

    vfunc_get_preferred_height(container, _forWidth) {
        const rows = this._rows(container.get_n_children());
        const height = rows * this._row(rows) + Math.max(0, rows - 1) * px(GAP);
        return [height, height];
    }

    vfunc_allocate(container, box) {
        const gap = px(GAP);
        const cards = container.get_children();
        const count = cards.length;
        const columns = columnsFor(count);
        const row = this._row(this._rows(count));
        const width = box.get_width();
        cards.forEach((card, index) => {
            const mates = rowmates(index, count);
            const cell = (width - gap * (mates - 1)) / mates;
            const x = box.x1 + (index % columns) * (cell + gap);
            const y = box.y1 + Math.floor(index / columns) * (row + gap);
            card.allocate(Clutter.ActorBox.new(Math.round(x), y, Math.round(x + cell), y + row));
        });
    }
});

// One device: its icon on a tile, its name and "Connected" under it ("Low battery" in red when low), then its battery
// with the level inside, red when low; "No battery info" for a device that reports none.
const DeviceCard = GObject.registerClass(
class DeviceCard extends St.BoxLayout {
    _init() {
        super._init({style_class: 'isle-device-card'});
        this._tile = new St.Bin({style_class: 'isle-device-tile', y_align: Clutter.ActorAlign.CENTER});
        this._icon = new St.Icon({style_class: 'isle-device-icon'});
        this._tile.set_child(this._icon);

        const texts = new St.BoxLayout({...VERTICAL, style_class: 'isle-device-texts', x_expand: true,
            y_align: Clutter.ActorAlign.CENTER});
        this._name = label('', 'isle-device-name');
        this._name.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        const status = new St.BoxLayout({style_class: 'isle-device-status'});
        status.add_child(new St.Widget({style_class: 'isle-device-dot', y_align: Clutter.ActorAlign.CENTER}));
        this._status = label('Connected', 'isle-device-connected');
        status.add_child(this._status);
        texts.add_child(this._name);
        texts.add_child(status);

        const power = new St.BoxLayout({style_class: 'isle-device-power', y_align: Clutter.ActorAlign.CENTER});
        this._battery = new BatteryPill(BATTERY_SIZES.devices);
        this._none = label('No battery info', 'isle-device-none', {y_align: Clutter.ActorAlign.CENTER});
        for (const child of [this._battery, this._none])
            power.add_child(child);

        for (const child of [this._tile, texts, power])
            this.add_child(child);
        /** The level shown: null with none, undefined at first. */
        this._percent = undefined;
    }

    /** Shows `device` ({name, icon, battery}) as it is now; a new level only redraws the battery. */
    update(device) {
        this._icon.gicon = icon(deviceIcon(device.icon));
        this._name.text = device.name;
        const percent = shownPercent(device.battery);
        if (percent === this._percent)
            return;
        this._percent = percent;
        const known = percent !== null;
        this._battery.setLevel(percent);
        this._none.visible = !known;
        const low = known && percent <= LOW_BATTERY;
        this._status.text = low ? 'Low battery' : 'Connected';
        if (low)
            this.add_style_class_name('low');
        else
            this.remove_style_class_name('low');
    }
});

// Side by side: the tiles share the page's width, up to TILES_SHOWN of them; more are as wide and scroll sideways.
// As tall as the page. On whole pixels.
const DeviceRow = GObject.registerClass(
class DeviceRow extends Clutter.LayoutManager {
    /** `width` is the room the page gives the row, in stage pixels (0 until laid out). */
    _init() {
        super._init();
        this._width = 0;
    }

    /** The room the page gives the row, in stage pixels. */
    set width(width) {
        if (width === this._width)
            return;
        this._width = width;
        this.layout_changed();
    }

    /** A tile's width with `count` of them. */
    _cell(count) {
        const shown = Math.max(1, Math.min(count, TILES_SHOWN));
        // No room told yet (its first layout): none, not less.
        return Math.max(0, Math.floor((this._width - px(GAP) * (shown - 1)) / shown));
    }

    vfunc_get_preferred_width(container, _forHeight) {
        const count = container.get_n_children();
        const width = count * this._cell(count) + Math.max(0, count - 1) * px(GAP);
        return [width, width];
    }

    vfunc_get_preferred_height(_container, _forWidth) {
        return [0, 0];
    }

    vfunc_allocate(container, box) {
        const tiles = container.get_children();
        const cell = this._cell(tiles.length);
        tiles.forEach((tile, index) => {
            const x = box.x1 + index * (cell + px(GAP));
            tile.allocate(Clutter.ActorBox.new(x, box.y1, x + cell, box.y2));
        });
    }
});

// One device, side by side with the others: its icon in a ring as long as its battery's level (green, red when low;
// the bare track with no level), its name under it, then the percentage, or "No info".
const DeviceTile = GObject.registerClass(
class DeviceTile extends St.BoxLayout {
    _init() {
        super._init({...VERTICAL, style_class: 'isle-device-card isle-device-tile-card'});
        const middle = new St.BoxLayout({...VERTICAL, style_class: 'isle-device-tile-box', x_expand: true, y_expand: true,
            y_align: Clutter.ActorAlign.CENTER});
        this._icon = new St.Icon({style_class: 'isle-device-icon', icon_size: iconSize(18)});
        this._ring = new Ring({size: TILE_RING, lineWidth: 3, child: this._icon});
        this._ring.x_align = Clutter.ActorAlign.CENTER;
        this._name = label('', 'isle-device-name', {x_align: Clutter.ActorAlign.CENTER});
        this._name.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        this._level = label('', 'isle-device-level', {x_align: Clutter.ActorAlign.CENTER});
        for (const child of [this._ring, this._name, this._level])
            middle.add_child(child);
        this.add_child(middle);
        this._percent = undefined;
    }

    /** The theme changed (the island asks, see its `refreshTheme`): the ring takes that look's green or red. */
    syncTheme() {
        this._paint();
    }

    /** Shows `device` ({name, icon, battery}) as it is now. */
    update(device) {
        this._icon.gicon = icon(deviceIcon(device.icon));
        this._name.text = device.name;
        const percent = shownPercent(device.battery);
        if (percent === this._percent)
            return;
        this._percent = percent;
        this._level.text = percent === null ? 'No info' : `${percent}%`;
        this._paint();
    }

    /** The ring: as long as the level, green over LOW_BATTERY and red from there down; with none, the track alone. */
    _paint() {
        const percent = this._percent ?? null;
        const low = percent !== null && percent <= LOW_BATTERY;
        this._ring.color = percent === null ? Palette.WHITE : Theme.semantic(low ? Palette.RED : Palette.GREEN);
        this._ring.progress = (percent ?? 0) / 100;
        if (low)
            this.add_style_class_name('low');
        else
            this.remove_style_class_name('low');
    }
});

export const DevicesPage = GObject.registerClass(
class DevicesPage extends Page {
    /** `height` is the expanded island's page height; `settings` says how the devices are laid out. */
    _init(daemon, settings, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-devices-page',
            layout_manager: new Clutter.BoxLayout({orientation: Clutter.Orientation.VERTICAL}),
            height,
        });
        this.name = 'devices';
        this._settings = settings;
        /** Cards (or tiles, side by side) by the device's BlueZ path, in the order isled lists them. */
        this._cards = new Map();
        this._dense = false;
        this.add_child(this._buildTitle());

        // Scrolls with the wheel or touchpad; no scrollbar over the cards.
        this._scroll = new St.ScrollView({
            style_class: 'isle-devices-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.EXTERNAL,
            x_expand: true,
            y_expand: true,
        });
        this._scroll.connect('scroll-event', (_actor, event) =>
            this._sideBySide ? scrollSideways(this._scroll, event) : Clutter.EVENT_PROPAGATE);
        // Told while the island is being laid out, where a row resized is left without a layout for the frame's paint
        // (as the Notifications list was, #158): after it.
        this._scroll.connect('notify::allocation', () => this._sideBySide &&
            this.later('fit-tiles', 0, () => this._fitTiles(), {keep: true}));
        this.add_child(this._scroll);
        this._buildGrid();

        this._layoutChanged = settings.connect('changed::devices-layout', () => this._buildGrid());
        this.connect('destroy', () => settings.disconnect(this._layoutChanged));
        this.watch(['system'], () => this._update());
        this._update();
    }

    /** "Devices", and opposite it Bluetooth's sign, which opens GNOME's Bluetooth settings. */
    _buildTitle() {
        const bar = new St.BoxLayout({style_class: 'isle-devices-bar'});
        bar.add_child(label('Devices', 'isle-devices-heading', {x_expand: true, y_align: Clutter.ActorAlign.CENTER}));
        const bluetooth = iconButton('isle-bluetooth-symbolic', 'isle-button-round isle-button-small isle-devices-bluetooth', () => {
            Shell.AppSystem.get_default().lookup_app('gnome-bluetooth-panel.desktop')?.activate();
            this.emit('request-close');
        }, {size: 13, accessibleName: 'Bluetooth settings'});
        bluetooth.y_align = Clutter.ActorAlign.CENTER;
        underGear(bluetooth);
        bar.add_child(bluetooth);
        return bar;
    }

    /** The cards' holder for the layout picked in Settings: rows, or tiles side by side. Built anew on a change. */
    _buildGrid() {
        this._sideBySide = this._settings.get_string('devices-layout') === 'tiles';
        this._cards.clear();
        this._grid?.destroy();
        this._layout = this._sideBySide ? new DeviceRow() : new DeviceGrid(this.pageHeight - PAGE_TOP - TITLE_HEIGHT);
        this._grid = new St.Viewport({
            style_class: this._sideBySide ? 'isle-devices isle-devices-tiles' : 'isle-devices',
            layout_manager: this._layout,
            y_expand: this._sideBySide,
        });
        this._dense = false;
        this._scroll.hscrollbar_policy = this._sideBySide ? St.PolicyType.EXTERNAL : St.PolicyType.NEVER;
        this._scroll.vscrollbar_policy = this._sideBySide ? St.PolicyType.NEVER : St.PolicyType.EXTERNAL;
        if (this._sideBySide) {
            this._scroll.add_style_class_name('isle-devices-scroll-tiles');
            this._fitTiles();
        } else {
            this._scroll.remove_style_class_name('isle-devices-scroll-tiles');
        }
        this._scroll.set_child(this._grid);
        if (this.daemon.state.system)
            this._update();
    }

    /** Side by side, gives the row the width the page last laid the scroll out at (its `width` is another, the one
     * it asks for, while it waits to be laid out again). */
    _fitTiles() {
        if (this._sideBySide)
            this._layout.width = this._scroll.allocation.get_width();
    }

    /** The title's line is over the cards' room, not taken from it. */
    get extraHeight() {
        return TITLE_HEIGHT;
    }

    /** Settings → Size: the rows share the taller page. */
    onPageHeight(height) {
        if (!this._sideBySide)
            this._layout.height = height - PAGE_TOP - TITLE_HEIGHT;
    }

    /** Only while a device is connected, and once turned on in Settings. */
    get available() {
        return !this.hidden && this._cards.size > 0;
    }

    /** A card per connected device, kept and updated in place as their batteries change; laid out anew only when
     * how many there are changes. */
    _update() {
        const devices = this.daemon.state.system?.bluetooth ?? [];
        const had = this._cards.size > 0;
        const paths = new Set(devices.map(device => device.path));
        for (const [path, card] of this._cards) {
            if (!paths.has(path)) {
                card.destroy();
                this._cards.delete(path);
            }
        }
        devices.forEach((device, index) => {
            let card = this._cards.get(device.path);
            if (!card) {
                card = this._sideBySide ? new DeviceTile() : new DeviceCard();
                this._cards.set(device.path, card);
                this._grid.insert_child_at_index(card, index);
            } else if (this._grid.get_child_at_index(index) !== card) {
                this._grid.set_child_at_index(card, index);
            }
            card.update(device);
        });
        // Three rows to the page: the same cards, a touch denser.
        const dense = !this._sideBySide && Math.ceil(devices.length / columnsFor(devices.length)) >= ROWS_SHOWN;
        if (dense !== this._dense) {
            this._dense = dense;
            if (dense)
                this._grid.add_style_class_name('isle-devices-dense');
            else
                this._grid.remove_style_class_name('isle-devices-dense');
        }
        this._layout.layout_changed();
        if ((this._cards.size > 0) !== had)
            this.emit('availability-changed');
    }
});
