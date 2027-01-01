// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Gio from 'gi://Gio';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {BOTH_BUTTONS, iconSize, uiScale} from './compat.js';
import {fitIcons, iconSide, notesShown} from './hostRules.js';
import {icon, ownIcon} from './widgets.js';

// The icons pinned to the closed island, at its two sides. Each is a live picture of the bar's own (the bar stays laid
// out out of sight, see panelHost.js), so a battery or a tray icon's news shows as in the bar, with nothing polled.

/** How much of the bar's height a pinned icon shows, in CSS px. */
const PIN_HEIGHT = 20;
/** The room at each side of an icon in its own width, in CSS px. */
const PIN_INSET = 4;
/** A notification's icon with the room round it, in CSS px (`.isle-note`): as wide as a pinned one. */
const NOTE_WIDTH = 24;

/** An app's icon in white, as GNOME's own signs, or in its colours. */
function whiten(actor, white) {
    if (white === Boolean(actor.get_effect('isle-white')))
        return;
    if (!white) {
        actor.remove_effect_by_name('isle-white');
        actor.remove_effect_by_name('isle-bright');
        return;
    }
    actor.add_effect_with_name('isle-white', new Clutter.DesaturateEffect({factor: 1}));
    const bright = new Clutter.BrightnessContrastEffect();
    bright.set_brightness(0.25);
    bright.set_contrast(0.25);
    actor.add_effect_with_name('isle-bright', bright);
}

/** `gicon`'s symbolic drawing first, where the icon theme has one. */
function symbolic(gicon) {
    if (!(gicon instanceof Gio.ThemedIcon))
        return gicon;
    const names = gicon.get_names();
    const own = names.filter(name => !name.endsWith('-symbolic')).map(name => `${name}-symbolic`);
    return Gio.ThemedIcon.new_from_names([...new Set([...own, ...names])]);
}

/** One pinned icon: a press opens its menu under the strip. */
const Pin = GObject.registerClass({
    Signals: {'wanted-changed': {}, 'size-changed': {}},
}, class Pin extends St.Button {
    _init({label, source, indicator}) {
        super._init({
            style_class: 'isle-pin',
            button_mask: BOTH_BUTTONS,
            accessible_name: label,
            y_align: Clutter.ActorAlign.CENTER,
        });
        // As large as its source is laid out: that fills the bar's height, and a picture of it any lower would be squashed.
        // Only its middle shows here, where the icon is.
        const clone = new Clutter.Clone({source, width: 0, height: 0});
        const frame = new St.Widget({layout_manager: new Clutter.FixedLayout()});
        frame.add_child(clone);
        this.child = frame;
        this._clone = clone;
        const fit = () => {
            const {width, height} = source;
            // Just moved into the island, it has no size until the bar is laid out there: its signal tells.
            if (!Number.isFinite(width) || !Number.isFinite(height) || (clone.width === width && clone.height === height))
                return;
            const shown = Math.min(height, Math.round(PIN_HEIGHT * uiScale()));
            clone.set_size(width, height);
            clone.set_position(0, Math.round((shown - height) / 2));
            frame.set_size(width, shown);
            this.emit('size-changed');
        };
        this.indicator = indicator;
        this._fits = true;
        // The wheel over an app's icon is that app's alone; GNOME's own icons leave it to the island (the volume, see
        // controller.js).
        this.connect('scroll-event', (_actor, event) => {
            if (indicator === Main.panel.statusArea.quickSettings)
                return Clutter.EVENT_PROPAGATE;
            indicator.event(event, false);
            return Clutter.EVENT_STOP;
        });
        // The picture has no life of its own: gone with its source, shown as the source is.
        source.connectObject('notify::allocation', fit, this);
        fit();
        const sync = () => {
            const wanted = source.visible && indicator.visible && indicator.container.visible;
            if (wanted === this.wanted)
                return;
            /** Whether its icon shows in the bar now (Bluetooth off shows none). */
            this.wanted = wanted;
            this._syncVisible();
            this.emit('wanted-changed');
        };
        for (const actor of new Set([source, indicator, indicator.container])) {
            actor.connectObject('notify::visible', sync, this);
            actor.connectObject('destroy', () => this.destroy(), this);
        }
        sync();
    }

    /** Lit as the one a press opens. */
    set lit(lit) {
        this[lit ? 'add_style_class_name' : 'remove_style_class_name']('lit');
    }

    /** White rather than in its app's colours. */
    set white(white) {
        whiten(this._clone, white);
    }

    /** Whether its side has room for it. */
    set fits(fits) {
        this._fits = fits;
        this._syncVisible();
    }

    _syncVisible() {
        // Set even when it is so already: an actor hidden before it has a parent would show as it gets one, and take room
        // between the others (the microphone while nothing listens).
        this.visible = this.wanted && this._fits;
    }
});

/** The apps with notifications, newest first, as a phone's status bar has them; emits `pressed`. */
const Notes = GObject.registerClass({
    Signals: {'pressed': {}},
}, class Notes extends St.Button {
    _init() {
        super._init({style_class: 'isle-notes', visible: false, accessible_name: 'Notifications',
            y_align: Clutter.ActorAlign.CENTER});
        this._box = new St.BoxLayout({style_class: 'isle-notes-row'});
        this.child = this._box;
        this._gicons = [];
        this.most = 0;
        this.connect('clicked', () => this.emit('pressed'));
    }

    /** Whether these are other icons than those it has, which it then takes. */
    setIcons(gicons) {
        const same = gicons.length === this._gicons.length &&
            gicons.every((gicon, i) => gicon === this._gicons[i] || (gicon && this._gicons[i] && gicon.equal(this._gicons[i])));
        if (same)
            return false;
        this._gicons = gicons;
        this._build();
        return true;
    }

    _build() {
        this._box.destroy_all_children();
        for (const gicon of this._gicons) {
            const shown = gicon ? ownIcon(gicon) : icon('dialog-information-symbolic');
            const note = new St.Icon({gicon: this._white ? symbolic(shown) : shown,
                icon_size: iconSize(16), style_class: 'isle-note', y_align: Clutter.ActorAlign.CENTER});
            whiten(note, Boolean(this._white));
            this._box.add_child(note);
        }
    }

    /** White rather than in the apps' colours: their symbolic icon where they have one. */
    set white(white) {
        if (white === this._white)
            return;
        this._white = white;
        this._build();
    }

    /** Whether there are any to show. */
    get wanted() {
        return this.most !== 0 && this._gicons.length > 0;
    }

    /** Shows as many as there is room for (see `notesShown`); the width they take, in stage px. */
    fit({taken, balance, room}) {
        const icons = this._box.get_children();
        if (!this.wanted) {
            this.visible = false;
            return 0;
        }
        const spacing = this._box.get_theme_node().get_length('spacing');
        // Known beforehand: one not drawn yet measures nothing.
        const width = Math.ceil(NOTE_WIDTH * uiScale());
        const shown = notesShown({most: this.most, count: icons.length, width, spacing, taken, balance, room});
        icons.forEach((each, i) => (each.visible = i < shown));
        this.visible = shown > 0;
        return shown ? shown * (width + spacing) - spacing : 0;
    }
});

/** One side's icons; emits `width-changed` as it needs another width. */
export const PinWing = GObject.registerClass({
    Signals: {'width-changed': {}},
}, class PinWing extends St.BoxLayout {
    /** `end` for the side whose last icons matter most (the battery at the end of the bar): those stay when some have
     * no room. `onActivated` hears the bar item pressed and its icon here, or null for none,
     * `onPage` the island's page asked for (see `page`). */
    _init({end, onActivated, onPage}) {
        super._init({
            style_class: `isle-pins ${end ? 'end' : 'start'}`,
            reactive: true,
            track_hover: true,
            visible: false,
            x_expand: false,
            // Up to the display's edge, where a pointer thrown at it ends.
            y_align: Clutter.ActorAlign.FILL,
        });
        this._end = end;
        this._onActivated = onActivated;
        this._onPage = onPage;
        this._key = '';
        this._room = Infinity;
        this._needed = 0;
        this._pins = [];
        this._row = new St.BoxLayout({style_class: 'isle-pins-row', x_expand: true, y_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
            x_align: end ? Clutter.ActorAlign.END : Clutter.ActorAlign.START});
        this.add_child(this._row);
        // Going with the island: its icons, taken down after it, ask for no new width.
        this.connect('destroy', () => (this._pins = []));
        this.connect('button-release-event', (_actor, event) => {
            if (event.get_button() !== Clutter.BUTTON_PRIMARY)
                return Clutter.EVENT_PROPAGATE;
            const {page} = this;
            if (page) {
                this._onPage(page);
                return Clutter.EVENT_STOP;
            }
            const near = this._nearest;
            onActivated(near?.indicator ?? null, near);
            return Clutter.EVENT_STOP;
        });
        // The one a press would open lights up, also from above it at the display's edge or between two.
        this.connect('motion-event', () => {
            this._light();
            return Clutter.EVENT_PROPAGATE;
        });
        this.connect('notify::hover', () => this._light());
    }

    /** The icon nearest to the pointer, left or right. */
    get _nearest() {
        const [x] = global.get_pointer();
        const away = pin => Math.abs(pin.get_transformed_position()[0] + pin.width / 2 - x);
        return this._pins.filter(pin => pin.visible).sort((a, b) => away(a) - away(b))[0] ?? null;
    }

    _light() {
        const near = this.onIcons ? this._nearest : null;
        this._pins.forEach(pin => (pin.lit = pin === near));
    }

    /** Shows `icons` (see PanelHost `icons`) in `room` stage px. */
    setIcons(icons, room) {
        const key = icons.map(({id}) => id).join('\n');
        // The same id may be another actor since: its app started again.
        const same = key === this._key && this._pins.length === icons.length &&
            this._pins.every((pin, i) => pin.indicator === icons[i].indicator);
        this._room = room;
        if (!same) {
            this._key = key;
            this._pins.splice(0).forEach(pin => pin.destroy());
            this._pins = icons.map(icon => {
                const pin = new Pin(icon);
                pin.own = icon.id.startsWith('system:');
                pin.connect('clicked', () => this._onActivated(pin.indicator, pin));
                pin.connect('wanted-changed', () => this.emit('width-changed'));
                pin.connect('size-changed', () => this.emit('width-changed'));
                pin.connect('destroy', () => {
                    const at = this._pins.indexOf(pin);
                    if (at < 0)
                        return;
                    this._pins.splice(at, 1);
                    this.emit('width-changed');
                });
                this._row.add_child(pin);
                return pin;
            });
            this._order();
        }
        this.emit('width-changed');
    }

    /** Takes `signs`, which come and go by themselves, or lets them go (null); they always have room. */
    set signs(signs) {
        if (signs === this._signs)
            return;
        if (this._signs?.get_parent() === this._row)
            this._row.remove_child(this._signs);
        this._signs = signs;
        if (signs)
            this._row.add_child(signs);
        this._order();
    }

    /** The apps with notifications, on this side. */
    get notes() {
        if (!this._notes) {
            this._notes = new Notes();
            this._notes.connect('pressed', () => this._onPage('notifications'));
            this._row.add_child(this._notes);
            this._order();
        }
        return this._notes;
    }

    /** From the island's end to the clock: the first, the icons, the notifications, the signs. */
    _order() {
        if (this._first)
            this._row.set_child_at_index(this._first, 0);
        for (const actor of [this._notes, this._signs]) {
            if (!actor)
                continue;
            if (this._end)
                this._row.set_child_below_sibling(actor, null);
            else
                this._row.set_child_above_sibling(actor, null);
        }
    }

    /** Whether the pointer is on its icons (some lead to a page instead: see `page`). */
    get onIcons() {
        return this.hover && this.hasIcons && !this.page;
    }

    /** The island's page what is under the pointer, or below or above it, leads to: 'call', 'notifications' or null. */
    get page() {
        const [x] = global.get_pointer();
        const at = actor => {
            const from = actor?.visible ? actor.get_transformed_position()[0] : Infinity;
            return x >= from && x < from + actor.width;
        };
        return at(this._first) ? 'call' : at(this._notes) ? 'notifications' : null;
    }

    /** Takes `sign`, the island's own, as the first of all: it comes and goes by itself and leads to the call. */
    set first(sign) {
        this._first = sign;
        sign.get_parent()?.remove_child(sign);
        this._row.add_child(sign);
        this._order();
    }

    /** The room kept between it and the island's own signs, in stage px (its margin in the stylesheet: one set here
     * would go each time its style changes). */
    get gap() {
        return this.get_stage() ? Math.ceil(this.get_theme_node().get_margin(this._end ? St.Side.LEFT : St.Side.RIGHT)) : 0;
    }

    /** Its apps' icons white, or in their colours; GNOME's own keep theirs (a battery charging). */
    set white(white) {
        for (const pin of this._pins)
            pin.white = white && !pin.own;
        if (this._notes)
            this._notes.white = white;
    }

    /** Whether the first (see `first`) is all it shows, as last measured. */
    get alone() {
        return Boolean(this._first?.visible) && !this.hasIcons && !this._notes?.visible && !this._signs?.visible;
    }

    /** Whether what it shows is by the clock rather than at the island's end. */
    set byClock(byClock) {
        const {START, END} = Clutter.ActorAlign;
        this._row.x_align = byClock !== this._end ? END : START;
    }

    /** The room round its last icon, in stage px: its own and the row's. */
    get inset() {
        return this._row.get_theme_node().get_horizontal_padding() / 2 + Math.round(PIN_INSET * uiScale());
    }

    /** The width what it shows takes of its own, as last measured. */
    get needed() {
        return this._needed;
    }

    /** Whether any of its icons show (its signs aside). */
    get hasIcons() {
        return this._pins.some(pin => pin.visible);
    }

    /** The width its icons need, in whole stage px, those with no room for them hidden; 0 for none. `balance` is the other
     * side's. */
    measure(balance = 0) {
        if (!this.get_stage())
            return this._needed;
        const shown = this._pins.filter(pin => pin.wanted);
        // Those that matter most first (see `end`).
        const order = this._end ? [...shown].reverse() : shown;
        const spacing = this._row.get_theme_node().get_length('spacing');
        const widths = order.map(pin => Math.ceil(pin.get_preferred_width(-1)[1]));
        const signs = this._signs?.visible ? Math.ceil(this._signs.get_preferred_width(-1)[1]) : 0;
        const first = this._first?.visible ? Math.ceil(this._first.get_preferred_width(-1)[1]) : 0;
        const fits = fitIcons(widths, spacing, this._room - signs - first);
        order.forEach((pin, i) => (pin.fits = i < fits));
        const parts = [first, ...widths.slice(0, fits), signs].filter(Boolean);
        const sum = () => parts.reduce((all, width) => all + width, 0) + spacing * Math.max(0, parts.length - 1);
        const padding = this._row.get_theme_node().get_horizontal_padding();
        const notes = this._notes?.fit({taken: sum(), balance: balance - padding, room: this._room}) ?? 0;
        if (notes)
            parts.push(notes);
        const used = sum();
        this._needed = used ? Math.ceil(used + padding) : 0;
        return this._needed;
    }
});

/** The two sides of the closed island, each with the icons `iconSide` gives it. */
export class BarPins {
    /** `onActivated` hears the bar item pressed and its icon here, or null for none; `onPage` the island's page asked for. */
    constructor(compact, onActivated, onPage) {
        this._start = new PinWing({end: false, onActivated, onPage});
        this._end = new PinWing({end: true, onActivated, onPage});
        compact.setWings(this._start, this._end);
    }

    /** Whether the pointer is on the icons of either side. */
    get hovered() {
        return this._start.onIcons || this._end.onIcons;
    }

    /** Has `callback` hear the pointer come to a side or leave it. */
    onHover(callback) {
        for (const wing of [this._start, this._end])
            wing.connect('notify::hover', callback);
    }

    /** Shows the icons of `icons` whose ids are in `pinned`, each side at most `room` CSS px wide;
     * `sides` as `iconSide` takes it; `white` for apps' icons without their colours. */
    sync(icons, {pinned, sides, room, white}) {
        const wanted = icons.filter(({id}) => pinned.includes(id));
        const at = side => wanted.filter(({id}) => iconSide(id, sides) === side);
        const most = room * uiScale();
        this._start.setIcons(at('start'), most);
        this._end.setIcons(at('end'), most);
        this._start.white = this._end.white = white;
        this._start.emit('width-changed');
    }

    /** The apps with notifications beside the clock: their icons, newest first, and how many at `most` (see `notesShown`). */
    setNotes(gicons, most) {
        const {notes} = this._start;
        const changed = notes.setIcons(gicons);
        if (!changed && most === notes.most)
            return;
        notes.most = most;
        this._start.emit('width-changed');
    }

    /** The page what is under the pointer leads to, or null (see the sides' own). */
    get page() {
        return this._start.page;
    }

    /** Whether `actor` is on one of the sides, or among their icons. */
    contains(actor) {
        return Boolean(actor) && (this._start.contains(actor) || this._end.contains(actor));
    }
}
