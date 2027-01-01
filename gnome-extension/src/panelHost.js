// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';

import {LevelSign} from './barView.js';
import {CalendarShortcut} from './calendarShortcut.js';
import {isWayland} from './compat.js';
import * as Format from './format.js';
import {barPlaces, iconId, iconLabel, stripWidth, trayKey} from './hostRules.js';
import {watchClock} from './wallClock.js';
import {icon} from './widgets.js';

// GNOME's own top bar (`Main.panel`) inside the island: the same actor, only its parent another. Its items, menus
// and shortcuts, and whatever other extensions add to it, go on as they are, as nothing is copied or replaced.
// Everything done to it is undone in reverse by `destroy`, also when a step of it fails half way.

/** Style classes of the bar in the island: white on Isle's looks in GNOME's light style too, and no colour behind. */
const PANEL_CLASSES = ['isle-panel', 'isle-hosted-bar'];
/** On a menu of the bar: it hangs from the island's lower edge rather than from the bar's, which is inside it. */
const HUNG_MENU_CLASS = 'isle-hung-menu';
/** On one opened at a pinned icon, with no bar in the island. */
const PIN_MENU_CLASS = 'isle-pin-menu';
/** GNOME's icon for its system menu on a computer without a battery. */
const POWER_OFF_ICON = 'system-shutdown-symbolic';
/** The role of the clock in the strip's middle, which opens the pages below it. */
const CLOCK_ROLE = 'isle-notch-clock';
/** The parts of GNOME's system menu offered to pin: its own name for each, then Isle's id and label. */
const SYSTEM_PARTS = [
    ['_network', 'network', 'Network'],
    ['_bluetooth', 'bluetooth', 'Bluetooth'],
    ['_volumeOutput', 'volume', 'Volume'],
    ['_powerProfiles', 'power-mode', 'Power mode'],
    ['_system', 'battery', 'System menu and battery'],
];
/** An app names its tray icon as it likes: kept to a line's length. */
const LABEL_MAX = 64;

let hosted = false;

/** Whether GNOME puts `role` in the bar now. It has already hidden what the lock screen leaves out by the time the bar
 * is given back there: what Isle put away must not come back over that. */
function inSessionPanel(role) {
    const {left, center, right} = Main.sessionMode.panel;
    return [...left, ...center, ...right].includes(role);
}

/** Whether the bar is in the island now: the glass then never copies it as something behind the island (it would be
 * copying itself). */
export function barHosted() {
    return hosted;
}

/** Whether the bar is where GNOME puts it, not in another extension's panel. */
export function barInPlace() {
    return Main.panel.get_parent() === Main.layoutManager.panelBox;
}

const tidy = text => `${text ?? ''}`.replace(/\p{C}/gu, '').trim().slice(0, LABEL_MAX);

/** Holds the bar and lays it out as wide as it needs, where GNOME would spread it over the whole display. */
const Strip = GObject.registerClass({
    Signals: {'needs-changed': {}},
}, class Strip extends St.Widget {
    _init(panel) {
        super._init({name: 'isleStrip', clip_to_allocation: true, reactive: true, track_hover: true});
        this._panel = panel;
        this._needs = '';
        this._later = 0;
        this.connect('destroy', () => this._cancel());
        this.add_child(panel);
        // Blur my Shell puts its blur beside the bar wherever the bar is: here it has no place (the island has its own
        // glass), and shown but never laid out it had GNOME lay everything out again each frame.
        this.connect('child-added', (_strip, child) => child !== panel && child.hide());
    }

    /** What the bar's items want, as seen on screen, in stage px. */
    get needs() {
        // Off the stage there is no style to measure by.
        if (!this.get_stage())
            return {left: 0, centre: 0, right: 0};
        const width = box => box.visible ? Math.ceil(box.get_preferred_width(-1)[1]) : 0;
        const {_leftBox: start, _centerBox: centre, _rightBox: end} = this._panel;
        const rtl = this._panel.get_text_direction() === Clutter.TextDirection.RTL;
        return {left: width(rtl ? end : start), centre: width(centre), right: width(rtl ? start : end)};
    }

    vfunc_get_preferred_width(_forHeight) {
        const {left, centre, right} = this.needs;
        return [0, left + centre + right];
    }

    vfunc_get_preferred_height(_forWidth) {
        return this.get_stage() && this._panel.get_parent() === this ? this._panel.get_preferred_height(-1) : [0, 0];
    }

    vfunc_allocate(box) {
        this.set_allocation(box);
        // Another extension took the bar a moment ago (see PanelHost's `lost`).
        if (this._panel.get_parent() !== this)
            return;
        const needs = this.needs;
        const at = barPlaces({...needs, width: box.get_width(), offset: centreOffset()});
        const rtl = this._panel.get_text_direction() === Clutter.TextDirection.RTL;
        const {_leftBox: start, _rightBox: end} = this._panel;
        (rtl ? end : start).translation_x = at.leftShift;
        (rtl ? start : end).translation_x = at.rightShift;
        this._panel.allocate(new Clutter.ActorBox({x1: at.x, y1: 0, x2: at.x + at.width, y2: box.get_height()}));
        // An item came, went or grew: told after the layout, as the island takes another width from it.
        const key = Object.values(needs).join();
        if (key === this._needs)
            return;
        this._needs = key;
        this._later ||= global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._later = 0;
            this.emit('needs-changed');
            return GLib.SOURCE_REMOVE;
        });
    }

    _cancel() {
        if (this._later)
            global.compositor.get_laters().remove(this._later);
        this._later = 0;
    }
});

/** How far GNOME moves the bar's centre for a dock at one side of the display (panel.js `vfunc_allocate`). */
function centreOffset() {
    const monitor = Main.layoutManager.findMonitorForActor(Main.panel);
    if (!monitor)
        return 0;
    const area = Main.layoutManager.getWorkAreaForMonitor(monitor.index);
    return 2 * (area.x - monitor.x) + area.width - monitor.width;
}

/** The bar in the island. It stands in for the TopBar (shell.js), as the display has no bar along its top then. Emits
 * `calendar-requested` (page) as the TopBar does, `pages-requested` as the strip's clock is pressed, `needs-changed`,
 * `icons-changed`, `menu-requested` (its item) for a menu opened while the strip is away, `menu-closed` (whether it
 * was at a pinned icon), `focus-changed`
 * (whether the keyboard came to the bar), and `lost` once another extension took the bar. */
export class PanelHost extends Signals.EventEmitter {
    /** Takes the bar at once, or throws with all of it put back. */
    constructor(settings) {
        super();
        this._settings = settings;
        this._undo = [];
        this._idle = 0;
        this._laters = new Set();
        this._shown = false;
        this._focused = false;
        this._watchedMenus = new Map();
        /** The menus hung from the island, and how GNOME or their extension lined them up. */
        this._hung = new Map();
        this._systemImage = null;
        /** The items put at the other side of the clock, in the order they were: each container's `to` box, and the
         * `home` it came from with those that were `after` it there (see `placePinned`). */
        this._placed = new Map();
        /** The item whose menu is open at its pinned icon, the strip away (see `openMenuAt`). */
        this._openAtPin = null;
        try {
            this._take();
        } catch (e) {
            this.destroy();
            throw e;
        }
    }

    _take() {
        const {panel, layoutManager} = Main;
        const {panelBox} = layoutManager;
        if (!barInPlace())
            throw new Error('the top bar is not in its place');
        // A menu open from the bar holds a grab that its item leaving the screen would leave behind.
        panel.menuManager.activeMenu?.close();

        hosted = true;
        this._undo.push(() => (hosted = false));
        this._holdPlace(panel, panelBox);
        this._freeSpace(panelBox);

        PANEL_CLASSES.forEach(name => panel.add_style_class_name(name));
        this._undo.push(() => PANEL_CLASSES.forEach(name => panel.remove_style_class_name(name)));
        // Pressing the strip must not pick up the maximized window below it, as pressing the bar does.
        const drag = panel._clickGesture;
        if (drag?.enabled) {
            drag.enabled = false;
            this._undo.push(() => (drag.enabled = true));
        }
        // What a menu at a pinned icon hangs from, rather than the icon: that may go while the menu is open (Bluetooth
        // turned off in it). First on the stage's layer, so it is laid out before the menus.
        this._anchor = new St.Widget({name: 'isleMenuAnchor', reactive: false});
        Main.layoutManager.uiGroup.insert_child_at_index(this._anchor, 0);
        this._undo.push(() => this._anchor.destroy());
        this._buildClock(panel);

        this._syncWorkspaces(panel);

        const shortcut = new CalendarShortcut(this._settings, page => this.emit('calendar-requested', page));
        this._undo.push(() => shortcut.destroy());

        this._undo.push(() => this.placePinned(new Map()));
        // The system menu's parts come a moment after GNOME starts.
        const system = panel.statusArea.quickSettings?._indicators;
        const boxes = [panel._leftBox, panel._centerBox, panel._rightBox, system].filter(Boolean);
        for (const box of boxes)
            box.connectObject('child-added', () => this._scanLater(), 'child-removed', () => this._scanLater(), this);
        panel.connectObject('parent-set', () => this._onParentSet(), this);
        global.stage.connectObject('notify::key-focus', () => this._onKeyFocus(), this);
        this._undo.push(() => {
            for (const source of [...boxes, panel, global.stage])
                source.disconnectObject(this);
            for (const [indicator, menu] of this._watchedMenus) {
                indicator.disconnectObject(this);
                menu?.disconnectObject(this);
                this._unhangMenu(menu);
            }
            this._watchedMenus.clear();
        });
        this._scan();
    }

    /** The bar into the strip, and an empty actor as tall in its place: GNOME's hot corner and the pointer barrier
     * beside it take the height of the box the bar leaves. */
    _holdPlace(panel, panelBox) {
        const index = panelBox.get_children().indexOf(panel);
        const place = new St.Widget({name: 'islePanelPlace', reactive: false, height: panel.get_preferred_height(-1)[1]});
        this._undo.push(() => place.destroy());
        panelBox.remove_child(panel);
        this._undo.push(() => {
            // Another extension's by now: left where that one has it.
            if (panel.get_parent())
                return;
            panelBox.insert_child_at_index(panel, Math.min(index, panelBox.get_n_children()));
        });
        panelBox.insert_child_at_index(place, index);
        this.strip = new Strip(panel);
        // The stage taking the island along (GNOME Shell shutting down) must not take the bar with it.
        this.strip.connect('destroy', strip => {
            if (panel.get_parent() === strip)
                strip.remove_child(panel);
            this._stripGone = true;
        });
        this.strip.connect('needs-changed', () => this.emit('needs-changed'));
        this.strip.connect('notify::height', () => {
            if (this.strip.height > 0 && place.height !== this.strip.height)
                place.height = this.strip.height;
        });
        this._undo.push(() => {
            if (!this._stripGone) {
                for (const child of this.strip.get_children().filter(actor => actor !== panel)) {
                    this.strip.remove_child(child);
                    panelBox.add_child(child);
                }
                this.strip.destroy();
            }
            panel._leftBox.translation_x = panel._rightBox.translation_x = 0;
        });
        // What another extension keeps in the box behind the bar (a blur) has nothing to be behind.
        const {opacity} = panelBox;
        panelBox.opacity = 0;
        this._undo.push(() => (panelBox.opacity = opacity));
    }

    /** The bar's space to the windows, unless Settings keep it. Given back as it was: another extension may have freed
     * it already (Hide Top Bar), before the bar came here or while it is. */
    _freeSpace(panelBox) {
        const tracked = () => Main.layoutManager._trackedActors?.find(({actor}) => actor === panelBox);
        let ours = null;
        let reserved = true;
        const track = affectsStruts => {
            // Another extension may have taken the box off GNOME's chrome: left so.
            if (!tracked())
                return;
            const params = {affectsStruts, trackFullscreen: true};
            // Empty, it must not keep the pointer from the windows below it on X11.
            if (!isWayland())
                params.affectsInputRegion = !this._taken;
            Main.layoutManager.untrackChrome(panelBox);
            Main.layoutManager.trackChrome(panelBox, params);
            ours = tracked();
        };
        this._taken = true;
        const sync = () => {
            const now = tracked();
            // Not as Isle left it: as GNOME or another extension wants it.
            if (now && now !== ours)
                reserved = now.affectsStruts;
            track(this._settings.get_boolean('bar-keeps-space'));
        };
        const id = this._settings.connect('changed::bar-keeps-space', sync);
        this._undo.push(() => {
            this._settings.disconnect(id);
            this._taken = false;
            // Tracked anew by another extension meanwhile: as that one has it.
            if (tracked() === ours)
                track(reserved);
        });
        sync();
    }

    /** GNOME's workspace dots, left out of the strip when Settings say so. */
    _syncWorkspaces(panel) {
        const container = panel.statusArea.activities?.container;
        // Put away by another extension already: that one's.
        if (!container?.visible)
            return;
        const sync = () => {
            container.visible = this._settings.get_boolean('bar-workspaces');
            this._scanLater();
        };
        const id = this._settings.connect('changed::bar-workspaces', sync);
        this._undo.push(() => {
            this._settings.disconnect(id);
            container.visible = inSessionPanel('activities');
        });
        sync();
    }

    /** Isle's clock in the strip's middle for GNOME's: pressed, the island's pages open below the strip, or close.
     * GNOME's own stays if another extension moved it to a side (it is that extension's then). */
    _buildClock(panel) {
        const {container} = panel.statusArea.dateMenu;
        if (container.get_parent() === panel._centerBox && container.visible) {
            container.visible = false;
            this._undo.push(() => (container.visible = inSessionPanel('dateMenu')));
        }
        const button = new PanelMenu.Button(0.5, 'Open the island', true);
        button.add_style_class_name('isle-strip-clock');
        this._clockLabel = new St.Label({style_class: 'isle-bar-clock-label', y_align: Clutter.ActorAlign.CENTER});
        this._chevron = new St.Icon({icon_name: 'pan-down-symbolic', style_class: 'isle-strip-chevron', y_align: Clutter.ActorAlign.CENTER});
        this._chevron.set_pivot_point(0.5, 0.5);
        const row = new St.BoxLayout({style_class: 'isle-strip-clock-row'});
        row.add_child(this._clockLabel);
        row.add_child(this._chevron);
        button.add_child(row);
        this._level = new LevelSign(row);
        const open = () => {
            this.emit('pages-requested');
            return Clutter.EVENT_STOP;
        };
        button.connect('button-press-event', (_actor, event) =>
            event.get_button() === Clutter.BUTTON_PRIMARY ? open() : Clutter.EVENT_PROPAGATE);
        button.connect('touch-event', (_actor, event) =>
            event.type() === Clutter.EventType.TOUCH_BEGIN ? open() : Clutter.EVENT_PROPAGATE);
        button.connect('key-press-event', (_actor, event) =>
            [Clutter.KEY_Return, Clutter.KEY_KP_Enter, Clutter.KEY_space].includes(event.get_key_symbol())
                ? open() : Clutter.EVENT_PROPAGATE);
        this._undo.push(() => button.destroy());
        panel.addToStatusArea(CLOCK_ROLE, button, 0, 'center');
        const tick = () => {
            const now = GLib.DateTime.new_now_local();
            const {time, meridiem} = Format.clockParts(now);
            const text = `${now.format('%a %-d')}  ${time}${meridiem ? ` ${meridiem}` : ''}`;
            if (text !== this._clockLabel.text)
                this._clockLabel.text = text;
            button.accessible_name = `${text}. Open the island`;
        };
        const stop = watchClock(tick);
        this._undo.push(stop);
        tick();
    }

    // What the island asks of a TopBar: there is no bar along the top.

    isOn() {
        return false;
    }

    get height() {
        return 0;
    }

    get offset() {
        return 0;
    }

    get gap() {
        return 0;
    }

    get blendsIn() {
        return false;
    }

    reserveWidth() {}

    // What shell.js's TopBar tells of Isle's clock and colour in the bar: neither is there with the bar in the island.
    get barClockShown() {
        return false;
    }

    get reserved() {
        return 0;
    }

    refreshColors() {}

    set clockShown(_shown) {}

    /** How wide the strip wants to be on a display leaving it `most` px. */
    widthIn(most) {
        return stripWidth({...this.strip.needs, most});
    }

    /** Whether the strip is on show (the controller says). Away, it stays laid out just out of sight: GNOME ignores
     * the menu shortcuts, and tray icons stop drawing their news, in a bar that is not. */
    get shown() {
        return this._shown;
    }

    set shown(shown) {
        this._shown = shown;
    }

    /** Turns the clock's chevron to what a press does: the pages below the strip, or the header back in its place. */
    set overHeader(over) {
        const rotation = over ? 180 : 0;
        if (this._chevron.rotation_angle_z === rotation)
            return;
        if (this._chevron.mapped && this._shown)
            this._chevron.ease({rotation_angle_z: rotation, duration: 200, mode: Clutter.AnimationMode.EASE_OUT_CUBIC});
        else
            this._chevron.rotation_angle_z = rotation;
    }

    /** Shows a level in the clock's place for a moment (see LevelSign). */
    flashLevel(alert, gicon) {
        this._level.flash(alert, gicon);
    }

    /** Whether the wheel over `actor`, in the strip, is an item's own (the workspaces, an app's tray icon, the system
     * menu's volume and microphone) rather than the island's. */
    takesWheel(actor) {
        const {statusArea} = Main.panel;
        return Object.entries(statusArea).some(([role, item]) => role !== CLOCK_ROLE && role !== 'quickSettings' &&
            item?.contains?.(actor)) || [statusArea.quickSettings?._volumeOutput, statusArea.quickSettings?._volumeInput]
            .some(item => item?.contains?.(actor));
    }

    /** Turns the volume by `change` (0..1) as GNOME's own slider does, and has GNOME tell of it (its OSD, which the
     * island shows). Whether there was a volume to turn. */
    changeVolume(change) {
        const output = Main.panel.statusArea.quickSettings?._volumeOutput?._output;
        if (!output?.slider || !output.stream)
            return false;
        const {slider} = output;
        slider.value = Math.min(slider.maximum_value ?? 1, Math.max(0, slider.value + change));
        const manager = Main.osdWindowManager;
        const osd = [new Gio.ThemedIcon({name: output.getIcon()}), null, output.getLevel(), output.getMaxLevel()];
        // Through whichever GNOME has: before GNOME 49, `show` on every display (-1).
        if (typeof manager.showAll === 'function')
            manager.showAll(...osd);
        else
            manager.show(-1, ...osd);
        return true;
    }

    /** Whether a menu of the bar is open: the island stays open under it. */
    get menuOpen() {
        return Boolean(Main.panel.menuManager.activeMenu);
    }

    /** Whether the keyboard is in the bar (Ctrl+Alt+Tab). */
    get focused() {
        return this._focused;
    }

    /** Opens `indicator`'s menu, its first item in focus `byKeyboard`, as GNOME's shortcuts do. */
    openMenu(indicator, {byKeyboard = false} = {}) {
        const menu = indicator.menu;
        if (!menu?.open || !indicator.mapped || menu.isOpen)
            return;
        menu._boxPointer?.remove_style_class_name(PIN_MENU_CLASS);
        menu.open();
        if (byKeyboard && menu.isOpen)
            menu.actor.navigate_focus(null, St.DirectionType.TAB_FORWARD, false);
    }

    /** Has `sign` draw the microphone as GNOME's own icon does: by how loud it is set, or muted. */
    followMicrophone(sign) {
        const own = Main.panel.statusArea.quickSettings?._volumeInput?._indicator;
        if (!own)
            return;
        const sync = () => own.icon_name && (sign.icon_name = own.icon_name);
        own.connectObject('notify::icon-name', sync, sign);
        sync();
    }

    /** Opens `indicator`'s menu with the strip away, centred below `area` ({x, width, bottom} in stage px). Whether it
     * opened: an item may have none, or one GNOME cannot hang elsewhere. */
    openMenuAt(indicator, {x, width, bottom}) {
        const {menu} = indicator;
        if (!menu?.open || !indicator.mapped || menu.isOpen || !this._hung.has(menu))
            return false;
        this._anchor.set_position(Math.round(x), Math.round(bottom) - 1);
        this._anchor.set_size(Math.round(width), 1);
        menu._boxPointer.add_style_class_name(PIN_MENU_CLASS);
        this._openAtPin = indicator;
        menu.open();
        if (!menu.isOpen) {
            this._openAtPin = null;
            return false;
        }
        // Before its first frame: it was opened at its item, out of sight.
        menu._boxPointer.setPosition(this._anchor, menu._arrowAlignment);
        return true;
    }

    /** Whether a menu is open at a pinned icon, with no bar in the island. */
    get menuAtPin() {
        return this._openAtPin !== null;
    }

    /** The strip goes: the menu hanging from it closes, and the keyboard leaves it. */
    letGo() {
        Main.panel.menuManager.activeMenu?.close();
        if (this._focused)
            global.stage.set_key_focus(null);
    }

    /** The bar's items that can be pinned to the closed island, in the bar's order: {id, label, source, indicator},
     * `source` the actor its picture is of. */
    get icons() {
        const {statusArea, _leftBox, _centerBox, _rightBox} = Main.panel;
        const at = new Map([_leftBox, _centerBox, _rightBox].flatMap(box => box.get_children()).map((child, i) => [child, i]));
        const items = Object.entries(statusArea).filter(([, indicator]) => at.has(indicator?.container))
            .sort(([, a], [, b]) => at.get(a.container) - at.get(b.container));
        const icons = [];
        for (const [role, indicator] of items) {
            if (role === 'activities' && !this._settings.get_boolean('bar-workspaces'))
                continue;
            if (role === 'quickSettings') {
                for (const [name, id, label] of SYSTEM_PARTS) {
                    if (indicator[name] instanceof Clutter.Actor)
                        icons.push({id: `system:${id}`, label, source: indicator[name], indicator});
                }
                continue;
            }
            const tray = indicator._indicator;
            const key = trayKey(tidy(tray?.id ?? indicator._icon?.wm_class), tidy(tray?._appInfo?.get_id?.()));
            const id = iconId(role, key);
            if (!id)
                continue;
            const label = tidy(iconLabel({role, name: tidy(indicator.accessible_name), title: tidy(tray?.title), key}));
            // Its contents rather than the button, whose padding and highlight are the bar's.
            const source = indicator.get_n_children() === 1 ? indicator.get_first_child() : indicator;
            icons.push({id, label, source, indicator});
        }
        return icons;
    }

    /** Puts the items of `sides` (indicator to 'start' or 'end') at that side of the clock, as their pinned icons are on
     * the closed island, so none changes sides as the bar opens; those no longer in it go back to their place. */
    placePinned(sides) {
        const {_leftBox: start, _rightBox: end} = Main.panel;
        const wanted = new Map([...sides].map(([indicator, side]) => [indicator.container, side === 'start' ? start : end]));
        // The last moved first, so each finds those it was beside.
        for (const [container, {home, to, after}] of [...this._placed].reverse()) {
            if (wanted.get(container) === to)
                continue;
            this._placed.delete(container);
            container.disconnectObject(this);
            // Moved again by its extension or GNOME: left there.
            if (container.get_parent() !== to)
                continue;
            to.remove_child(container);
            const there = home.get_children();
            const next = there.findIndex(other => after.includes(other));
            home.insert_child_at_index(container, next < 0 ? there.length : next);
        }
        const moves = [...wanted].filter(([container, to]) =>
            [start, end].includes(container.get_parent()) && container.get_parent() !== to && !this._placed.has(container));
        // By the clock, in the order they had: after those at its left, before those at its right.
        for (const [container, to] of [...moves.filter(([, to]) => to === start), ...moves.filter(([, to]) => to === end).reverse()]) {
            const home = container.get_parent();
            const beside = home.get_children();
            this._placed.set(container, {home, to, after: beside.slice(beside.indexOf(container) + 1)});
            container.connectObject('destroy', () => this._placed.delete(container), this);
            home.remove_child(container);
            to.insert_child_at_index(container, to === start ? to.get_n_children() : 0);
        }
    }

    _scanLater() {
        this._idle ||= GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._idle = 0;
            this._scan();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Follows the menus of the bar's items as they come and go. */
    _scan() {
        const indicators = new Set(Object.values(Main.panel.statusArea).filter(Boolean));
        for (const indicator of indicators) {
            const menu = typeof indicator.menu?.connectObject === 'function' ? indicator.menu : null;
            if (this._watchedMenus.has(indicator) && this._watchedMenus.get(indicator) === menu)
                continue;
            this._watchedMenus.get(indicator)?.disconnectObject(this);
            this._unhangMenu(this._watchedMenus.get(indicator));
            indicator.disconnectObject(this);
            indicator.connectObject('menu-set', () => this._scanLater(),
                'notify::accessible-name', () => this._scanLater(),
                'destroy', () => this._watchedMenus.delete(indicator), this);
            menu?.connectObject('open-state-changed', (_menu, open) => this._onMenu(indicator, menu, open), this);
            this._watchedMenus.set(indicator, menu);
            this._hangMenu(menu);
        }
        this._dressSystem();
        this.emit('icons-changed');
    }

    /** Centres `menu` under its item. GNOME lines some up with one side of it, the system menu above all, for an item in
     * the display's corner; the display's edges still keep it on screen. */
    _hangMenu(menu) {
        if (!Number.isFinite(menu?._arrowAlignment) || !menu._boxPointer || this._hung.has(menu))
            return;
        this._hung.set(menu, menu._arrowAlignment);
        menu._arrowAlignment = 0.5;
        menu._boxPointer.add_style_class_name(HUNG_MENU_CLASS);
        // One destroyed while the bar is here has nothing left to put back.
        menu.connectObject('destroy', () => this._hung.delete(menu), this);
    }

    _unhangMenu(menu) {
        if (!this._hung.has(menu))
            return;
        menu._arrowAlignment = this._hung.get(menu);
        menu._boxPointer.remove_style_class_name(HUNG_MENU_CLASS);
        menu._boxPointer.remove_style_class_name(PIN_MENU_CLASS);
        this._hung.delete(menu);
    }

    /** The system menu's icon where GNOME shows a power button: in the island it reads as one that turns the computer
     * off, while it opens the settings. A battery, where there is one, stays. */
    _dressSystem() {
        const image = Main.panel.statusArea.quickSettings?._system?._indicator;
        if (!image || this._systemImage === image)
            return;
        this._systemImage = image;
        const controls = icon('isle-controls-symbolic');
        const dress = () => {
            if (image.icon_name === POWER_OFF_ICON)
                image.gicon = controls;
        };
        image.connectObject('notify::gicon', dress, 'destroy', () => (this._systemImage = null), this);
        this._undo.push(() => {
            if (this._systemImage !== image)
                return;
            image.disconnectObject(this);
            if (image.gicon === controls)
                image.icon_name = POWER_OFF_ICON;
        });
        dress();
    }

    _onMenu(indicator, menu, open) {
        const atPin = this._openAtPin === indicator;
        if (!open) {
            if (atPin)
                this._openAtPin = null;
            this.emit('menu-closed', atPin);
            return;
        }
        // Borrowed by the island's Quick Settings button (quickSettings.js), it hangs from that.
        if (this._shown || atPin || menu.sourceActor !== indicator)
            return;
        // Opened by a shortcut or its app with the strip away, where it would hang from nothing: once the strip is
        // there. Before the next frame, as GNOME tells of the opening before it shows the menu.
        const laters = global.compositor.get_laters();
        const later = laters.add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._laters.delete(later);
            if (menu.isOpen && !this._shown) {
                // At once: one fading out would take the menu opened again a moment later with it. GNOME 50 and earlier
                // read anything but their own flags as no animation.
                menu.close({animate: false});
                this.emit('menu-requested', indicator);
            }
            return GLib.SOURCE_REMOVE;
        });
        this._laters.add(later);
    }

    _onKeyFocus() {
        const focus = global.stage.get_key_focus();
        const focused = Boolean(focus) && Main.panel.contains(focus);
        if (focused === this._focused)
            return;
        this._focused = focused;
        this.emit('focus-changed', focused);
    }

    /** Another extension put the bar in a panel of its own: it is that one's, and the island goes back to what it is
     * beside a bar, once the move is over. */
    _onParentSet() {
        const parent = Main.panel.get_parent();
        if (parent === this.strip || this._lost)
            return;
        this._lost = GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
            this._lost = 0;
            if (Main.panel.get_parent() !== this.strip) {
                console.warn('Isle: another extension took the top bar; it stays there until the setting changes or Isle starts again');
                this.emit('lost');
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Gives the bar back as GNOME had it: every step undone, the last first, one failing never keeping the others. */
    destroy() {
        this.disconnectAll();
        for (const name of ['_idle', '_lost']) {
            if (this[name])
                GLib.source_remove(this[name]);
            this[name] = 0;
        }
        this._laters.forEach(later => global.compositor.get_laters().remove(later));
        this._laters.clear();
        if (this._undo.length)
            this.letGo();
        while (this._undo.length) {
            try {
                this._undo.pop()();
            } catch (e) {
                console.warn(`Isle: could not put part of the top bar back: ${e.message}\n${e.stack}`);
            }
        }
    }
}
