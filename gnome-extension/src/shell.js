// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Graphene from 'gi://Graphene';
import Meta from 'gi://Meta';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';

import {BarBackdrop} from './barBackdrop.js';
import {alongTop, blendsWithBar, centreRoom, lightBar} from './barRules.js';
import {clutterBackend, uiScale} from './compat.js';
import * as Format from './format.js';
import {normalized, restyle} from './panelStyle.js';
import {lightStyle, watchStyle} from './shellStyle.js';
import * as Theme from './theme.js';
import {sendSuperV, watchRecorder} from './shortcutRecorder.js';
import {watchClock} from './wallClock.js';

// The bar's colour (glass 0% to black 100%) is a declaration in its inline style, which other extensions write
// too: Isle edits only its own (panelStyle.js) and puts it back if another extension takes it out.
/** More changes of the bar's style than this in a second are a fight with another extension. */
const MAX_RESTYLES_PER_SECOND = 5;
/** Below this opacity (%) the bar is see-through: the wallpaper behind decides its text's colour. */
const SEE_THROUGH_BELOW = 50;
/** Style class keeping the bar's text white in GNOME's light style too. */
/** A light bar (Settings) at this opacity (%) or more takes dark text: under it the wallpaper decides, as on glass. */
const LIGHT_TEXT_FROM = 35;
const BAR_CLASS = 'isle-panel';
/** Style class turning a see-through bar's text and icons dark, over a light wallpaper (Settings). */
const LIGHT_BAR_CLASS = 'isle-light-bar';
/** Style class of the top bar with the closed island inside it (its height stays GNOME's own). */
const NOTCH_BAR_CLASS = 'isle-notch-bar';
/** Style class making that bar taller, round a large closed island (Settings → Size). */
const LARGE_BAR_CLASS = 'isle-large-bar';
/** The space left below the island inside the bar (Settings): the island is this much shorter, the bar
 * keeps its height, so its other buttons stay centred (#14). */
const GAP_PX = 4;
/** The primary (usually left) mouse button, as Clutter numbers it. */
const PRIMARY_BUTTON = 1;
/** Isle's own clock in the bar (Settings → Clock in the top bar): its role among the bar's items, Isle's alone. */
const BAR_CLOCK_ROLE = 'isle-clock';
/** What the bar's clock shows (Settings → Top bar clock shows), before the time: nothing, the day, or the date;
 * 'date-only' is the date with no time after it, the island's own clock having it. */
const BAR_CLOCK_DAY = {time: null, day: '%a', date: '%a %-d %b', 'date-only': '%a %-d %b'};
/** A window whose top is this close below the bar (in px) reaches it: maximized, tiled or moved up there. */
export const REACH_PX = 5;
/** Looked again once a window's animation is over (minimizing, closing), as some signals come as it starts. */
const WINDOW_SETTLE_MS = 400;

// Restyles the top bar around the island (black or glass) and hides the clock and its calendar menu.
export class TopBar extends Signals.EventEmitter {
    /** Hides the clock at once; Super+V comes to Isle, which opens what Settings say. */
    constructor(settings) {
        super();
        this._settings = settings;
        /** Every declaration Isle has put in the bar's style, normalized: to tell them from another's. */
        this._own = new Set();
        this._toggle = () => this._onToggle();
        this._dateMenu = Main.panel.statusArea.dateMenu;
        this._clockFocus = this._dateMenu.can_focus;
        this._clockShown = false;
        this._closeLater = 0;
        /** The island's width with its shoulders, kept clear in the bar's centre (see `reserveWidth`), in stage px. */
        this._reserved = -1;
        this._spacer = null;
        this._movedAway = this._clockMovedAway();
        this._syncDateMenu();
        // Another extension may move GNOME's clock to the bar's left or right (#62): it is then that extension's,
        // shown where it put it, and the island's room in the centre is kept by a spacer of Isle's instead.
        this._clockParentSet = this._dateMenu.container.connect('parent-set', () => this._onClockMoved());

        this._settingsChanged = [
            ...['top-bar-style', 'top-bar-opacity', 'top-bar-color', 'top-bar-tone', 'island-theme'].map(key => settings.connect(`changed::${key}`, () => {
                this._yielded = false;
                this._syncWindowWatch(false);
                this._applyStyle();
                // Only black all the way changes where the island sits; the shades between just restyle the bar.
                this._syncBlend();
            })),
            settings.connect('changed::top-bar-clock', () => this._syncBarClock({again: true})),
            // The 12/24-hour setting reaches it as every clock of Isle's (`refreshClocks`).
            settings.connect('changed::top-bar-clock-shows', () => this._tickBarClock()),
            settings.connect('changed::top-bar-black-with-windows', () => this._syncWindowWatch()),
            settings.connect('changed::top-bar-dark-text', () => this._syncBackdrop()),
            settings.connect('changed::standalone-island', () => this._applyStyle()),
            settings.connect('changed::island-in-top-bar', () => this._applyStyle()),
            settings.connect('changed::island-shape', () => this._applyStyle()),
            settings.connect('changed::open-size', () => this._applyStyle()),
            // The bar keeps its height: the island is laid out again for its own.
            settings.connect('changed::notch-gap', () => {
                const gap = this._gap;
                this._applyStyle();
                if (this._gap !== gap)
                    this.emit('height-changed');
            }),
        ];
        // Another extension may move the bar off the top (to the bottom of the screen, say): the island then
        // hangs from the main display's top edge, as on any other display, and the bar is left as that one has it.
        ({atTop: this._atTop, offset: this._offset, height: this._barHeight} = this._readBar());
        this._applyStyle();
        this._blended = this.blendsIn;
        this._styleChanged = Main.panel.connect('notify::style', () => this._onPanelStyle());
        // A bar Isle doesn't colour is as black as the theme or another extension makes it (GNOME's own is black, the
        // overview's see-through). Told before the next frame, not within the restyle that told it.
        this._blendLater = 0;
        this._barRestyled = Main.panel.connect('style-changed', () => {
            if (this._blendLater)
                return;
            this._blendLater = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
                this._blendLater = 0;
                this._syncBlend();
                return GLib.SOURCE_REMOVE;
            });
        });
        this._toneOverview = ['showing', 'hidden'].map(signal => Main.overview.connect(signal, () => {
            if (this._settings.get_string('top-bar-tone') === 'dark')
                return;
            this._syncColor();
            this._syncLight();
        }));
        // A bar that follows GNOME turns light or dark with it.
        this._unwatchStyle = watchStyle(() => {
            if (this._settings.get_string('top-bar-tone') !== 'gnome')
                return;
            this._syncColor();
            this._syncLight();
            this._syncBlend();
        });
        this._windowWatch = [];
        this._syncWindowWatch();
        this._syncBackdrop();
        // GNOME 50 and later drag a maximized window from the bar with any button: after a right click on the bar
        // the window followed the pointer (#27). Only the primary button, as up to GNOME 49; given back on disable.
        this._dragGesture = Main.panel._clickGesture ?? null;
        this._dragButtonWas = this._dragGesture?.required_button ?? null;
        if (this._dragButtonWas === 0)
            this._dragGesture.required_button = PRIMARY_BUTTON;

        // Laid out anew: its height is the one laid out now. Told before the next frame, not within this layout:
        // the island takes another size from it, which nothing may while being laid out.
        this._heightChanged = Main.panel.connect('notify::height', () => {
            if (this._heightLater)
                return;
            this._heightLater = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
                this._heightLater = 0;
                this._barHeight = Main.panel.height;
                this.emit('height-changed');
                return GLib.SOURCE_REMOVE;
            });
        });
        // Moved, or put elsewhere: its box to the bottom (Just Perfection) or into the overview alone, or the bar
        // itself into another extension's panel (Dash to Panel), which moves it within (its margins).
        const panelBox = Main.layoutManager.panelBox;
        this._barMoved = [
            ...['notify::x', 'notify::y', 'parent-set'].map(signal => [panelBox, panelBox.connect(signal, () => this._barMovedLater())]),
            [Main.panel, Main.panel.connect('parent-set', () => {
                this._watchHolder();
                this._barMovedLater();
            })],
        ];
        this._holderWatch = null;
        this._watchHolder();
        // Read again once the stage is first laid out: another extension's panel may hold the bar by then.
        this._barMovedLater();
        // Other items in the bar's centre (another extension's) keep clear of the island as they come, go and resize.
        this._centreChanged = Main.panel._centerBox.connect('notify::allocation', () => this._centreLater());

        // GNOME's calendar shortcut (Super+V, Super+M) always opens the island, on the page Settings say (`superV`); it
        // used to fall to GNOME's menu, which never opened for the hidden clock (#50).
        this._takeToggle();
        this._barClock = null;
        this._syncBarClock();
        // While Settings waits for a shortcut, Super+V goes to it (GNOME's grab keeps it from the window itself).
        this._recording = false;
        this._unwatchRecorder = watchRecorder(waiting => (this._recording = waiting));
        // Closed before the next frame, not at once: GNOME 51 tells of the opening before it shows the menu, which
        // a menu closed then still did, for good (#61).
        this._menuChanged = this._dateMenu.menu.connect('open-state-changed', (menu, open) => {
            if (!open || this._dateMenuShown || this._closeLater)
                return;
            this._closeLater = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
                this._closeLater = 0;
                if (!this._dateMenuShown) {
                    menu.close();
                    // Given back to the bar's menus meanwhile (GNOME laying the bar out again): taken again.
                    this._syncClockMenu();
                }
                return GLib.SOURCE_REMOVE;
            });
        });
    }

    /** The hidden clock's menu is not among the bar's: with one of those open, ← → (Ctrl+Alt+arrows too) and the
     * pointer moving along the bar opened the next, the calendar's included (#61). */
    _syncClockMenu() {
        const manager = Main.panel.menuManager;
        const shown = this._dateMenuShown;
        this._dateMenu.can_focus = shown ? this._clockFocus : false;
        if (shown) {
            manager.addMenu(this._dateMenu.menu);
        } else {
            // Closed while still the bar's: GNOME's removeMenu lets an open menu's grab go but keeps it as the bar's
            // open menu, and the next removeMenu then threw, Isle failing to start (the clock opened just after unlocking).
            this._dateMenu.menu.close();
            manager.removeMenu(this._dateMenu.menu);
        }
    }

    /** Whether the bar runs along the top of `monitor`: the main display's, unless another extension moved it. */
    isOn(monitor) {
        return Boolean(monitor) && monitor === Main.layoutManager.primaryMonitor && this._atTop;
    }

    /** The bar as laid out: whether it runs along the top (see barRules.js), how far below the main display's top it
     * starts, and how tall it is, where it is drawn (another extension's panel may hold it). */
    _readBar() {
        const {primaryMonitor: monitor, uiGroup} = Main.layoutManager;
        // Its place in GNOME's UI group, not on the stage: a session that starts on the desktop grows that whole group,
        // the island in it, from 75%, and a bar read meanwhile was taken to be as far down as it was drawn just then.
        let {x, y} = Main.panel.apply_relative_transform_to_point(uiGroup, new Graphene.Point3D());
        let height = Main.panel.get_allocation_box().get_height();
        if (!Number.isFinite(y))
            ({x, y} = Main.layoutManager.panelBox);
        if (!Number.isFinite(height))
            height = Main.panel.height;
        return {
            atTop: alongTop({monitor, x, y, overviewOnly: Main.layoutManager.overviewGroup.contains(Main.panel)}),
            offset: monitor ? Math.max(0, Math.round(y - monitor.y)) : 0,
            height,
        };
    }

    /** Watches what holds the bar (GNOME's box, or another extension's panel) for being laid out anew. */
    _watchHolder() {
        if (this._holderWatch)
            this._holderWatch[0].disconnect(this._holderWatch[1]);
        const holder = Main.panel.get_parent();
        this._holderWatch = holder ? [holder, holder.connect('notify::allocation', () => this._barMovedLater())] : null;
    }

    /** Looked at once the bar is laid out where it went: until then it still reads as where it was. */
    _barMovedLater() {
        if (this._barLater)
            return;
        this._barLater = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._barLater = 0;
            this._onBarMoved();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Tells the island once the bar comes to the top or leaves it (not as it slides), or starts lower or higher. */
    _onBarMoved() {
        const {atTop, offset, height} = this._readBar();
        const resized = offset !== this._offset || height !== this._barHeight;
        this._offset = offset;
        this._barHeight = height;
        if (atTop !== this._atTop) {
            this._atTop = atTop;
            this._applyStyle();
            this.emit('moved');
        } else if (resized) {
            this.emit('height-changed');
        }
    }

    /** How far below the main display's top the bar starts, in stage pixels: another extension's floating bar (Dash
     * to Panel's margins); none slid above it (Hide Top Bar). */
    get offset() {
        return this._offset;
    }

    /** Where the bar ends below the main display's top, in stage pixels: its offset, and its height as laid out. */
    get height() {
        return this._offset + (Main.panel.mapped ? this._barHeight : Main.panel.height);
    }

    /** The space below the closed island inside the bar, in stage pixels: part of `height`. */
    get gap() {
        return this._gap * uiScale();
    }

    /** The island's page Super+V opens: 'clipboard' or 'calendar' (Settings; 'gnome', from before, reads as the
     * calendar), the other one if that page is left out of the island, null with both left out (its usual page). */
    get superV() {
        const setting = this._settings.get_string('super-v');
        if (setting === 'none')
            return 'none';
        const hidden = this._settings.get_strv('hidden-pages');
        const pages = {clipboard: !hidden.includes('shelf'), calendar: !hidden.includes('calendar')};
        const wanted = setting === 'isle' ? 'clipboard' : 'calendar';
        const other = wanted === 'clipboard' ? 'calendar' : 'clipboard';
        return pages[wanted] ? wanted : pages[other] ? other : null;
    }

    /** Takes the calendar shortcut, once: what it opens is looked up as it is pressed (`superV`). */
    _takeToggle() {
        if (Main.panel.toggleCalendar === this._toggle)
            return;
        // Another extension's own, put back when Isle stops (GNOME's is the prototype's).
        this._priorToggle = Object.hasOwn(Main.panel, 'toggleCalendar') ? Main.panel.toggleCalendar : null;
        Main.panel.toggleCalendar = this._toggle;
    }

    /** Super+V: the island, on the page Settings say; nothing with Super+V taken off (Island → Shortcuts). */
    _onToggle() {
        if (this._recording) {
            sendSuperV();
            return;
        }
        const page = this.superV;
        if (page !== 'none')
            this.emit('calendar-requested', page);
    }

    /** Undoes Isle's toggleCalendar, unless another extension has set its own since. */
    _restoreToggle() {
        if (Main.panel.toggleCalendar !== this._toggle)
            return;
        if (this._priorToggle)
            Main.panel.toggleCalendar = this._priorToggle;
        else
            delete Main.panel.toggleCalendar;
    }

    /** The bar's opacity in %: Settings' slider, else as the older Glass (0) or Black (100) choice says. */
    get opacity() {
        if (this._settings.get_user_value('top-bar-opacity'))
            return this._settings.get_int('top-bar-opacity');
        return this._settings.get_string('top-bar-style') === 'black' ? 100 : 0;
    }

    /** The bar's opacity in % as shown: solid while a window reaches it, if Settings say so. */
    get _shownOpacity() {
        return this._windowAtBar ? 100 : this.opacity;
    }

    /** Follows the windows while Settings turn the bar black beside them (a see-through or grey bar), else
     * nothing; then shows the bar as they are, unless `show` is false. */
    _syncWindowWatch(show = true) {
        const wanted = this.colors && this._settings.get_boolean('top-bar-black-with-windows') && this.opacity < 100;
        if (wanted && !this._windowWatch.length) {
            const sync = () => this._onWindowsChanged();
            this._windowWatch = [
                [global.display, ['restacked', 'grab-op-end', 'workareas-changed', 'window-entered-monitor',
                    'window-left-monitor']],
                [global.window_manager, ['size-changed', 'minimize', 'unminimize', 'map', 'destroy']],
                [global.workspace_manager, ['active-workspace-changed']],
                [Main.overview, ['showing', 'hidden']],
            ].flatMap(([source, signals]) => signals.map(signal => [source, source.connect(signal, sync)]));
        } else if (!wanted) {
            this._unwatchWindows();
        }
        this._windowAtBar = wanted && windowReachesBar();
        if (show) {
            this._syncColor();
            this._syncLight();
        }
    }

    /** Lets go of the windows' signals. */
    _unwatchWindows() {
        this._windowWatch.forEach(([source, id]) => source.disconnect(id));
        this._windowWatch = [];
        if (this._settleId)
            GLib.source_remove(this._settleId);
        this._settleId = 0;
    }

    /** A window came, went, moved or changed size: the bar as they are now, and again once it has settled. */
    _onWindowsChanged() {
        this._showWindowAtBar();
        if (this._settleId)
            GLib.source_remove(this._settleId);
        this._settleId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, WINDOW_SETTLE_MS, () => {
            this._settleId = 0;
            this._showWindowAtBar();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Reads the wallpaper's brightness behind the bar only while Settings turn the bar's text dark on a light
     * one; the overview's own dark backdrop is behind the bar while it shows. */
    _syncBackdrop() {
        const wanted = this._settings.get_boolean('top-bar-dark-text');
        if (wanted && !this._backdrop) {
            this._backdrop = new BarBackdrop(() => this._syncLight());
            this._overviewIds = ['showing', 'hidden'].map(signal => Main.overview.connect(signal, () => this._syncLight()));
        } else if (!wanted && this._backdrop) {
            this._backdrop.destroy();
            this._backdrop = null;
            this._overviewIds.forEach(id => Main.overview.disconnect(id));
            this._overviewIds = null;
        }
        this._syncLight();
    }

    /** Dark text and icons on the bar: only a see-through one of Isle's colour over a light wallpaper. */
    _syncLight() {
        const clear = !Main.overview.visible && !Main.overview.animationInProgress;
        const light = this._color !== null && clear && (this._lightTone && this._color >= LIGHT_TEXT_FROM ||
            Boolean(this._backdrop?.light) && this._color < SEE_THROUGH_BELOW);
        setStyleClasses(Main.panel, {[LIGHT_BAR_CLASS]: light || clear && this._atTop && Theme.followedPale()});
    }

    /** Recolours the bar only when a window starts or stops reaching it. */
    _showWindowAtBar() {
        const atBar = windowReachesBar();
        if (atBar === this._windowAtBar)
            return;
        this._windowAtBar = atBar;
        this._syncColor();
        this._syncLight();
    }

    /** Whether Settings make the bar light (white at its opacity) rather than black now (see barRules.js). */
    get _lightTone() {
        return lightBar({tone: this._settings.get_string('top-bar-tone'), lightStyle: lightStyle(),
            windowAtBar: this._windowAtBar, overview: Main.overview.visible});
    }

    /** Whether the menus of Isle's items in the bar are light: only with a bar that follows GNOME, in its light style;
     * else they have the island's look. */
    get lightMenus() {
        return this.colors && this._settings.get_string('top-bar-tone') === 'gnome' && lightStyle();
    }

    /** Whether the bar is as black as the island; otherwise the island hangs from the screen's top edge.
     * A glass island never is. A bar Isle doesn't colour is as its theme or another extension draws it: GNOME's own
     * is black, so the open island's shoulders show below it there too, not hidden in it. */
    get blendsIn() {
        const colors = this.colors;
        return blendsWithBar({theme: Theme.name(), colors, light: colors && this._lightTone, opacity: this.opacity,
            background: colors ? null : Main.panel.peek_theme_node()?.get_background_color()});
    }

    /** Tells the island when the bar starts or stops being as black as it (see `blendsIn`). */
    _syncBlend() {
        const blended = this.blendsIn;
        if (blended === this._blended)
            return;
        this._blended = blended;
        this.emit('style-changed');
    }

    /** The room kept for the island in the bar's centre (see `reserveWidth`), in stage px; negative until told. */
    get reserved() {
        return this._reserved;
    }

    /** Whether Isle's own clock shows in the bar now. */
    get barClockShown() {
        return Boolean(this._barClock?.container.visible);
    }

    /** Keeps the top bar's centre clear for the island, `footprint` px wide with its shoulders: GNOME's clock there
     * takes that room, or Isle's spacer once another extension moved the clock away. */
    reserveWidth(footprint) {
        const span = Math.ceil(footprint);
        if (span === this._reserved)
            return;
        this._reserved = span;
        this._syncReserved();
        this._fitLater();
        this.emit('reserved-changed');
    }

    /** The room kept in the centre: the island's, grown by what the centre's other items (another extension's) put
     * on one side more than the other (see barRules.js). Set only as it changes: setting it lays the bar out again. */
    _syncReserved() {
        if (this._reserved < 0 || this._clockShown)
            return;
        const holder = this._spacer ?? this._dateMenu;
        const box = Main.panel._centerBox;
        const items = box.get_children();
        const at = items.indexOf(this._spacer ?? this._dateMenu.container);
        const spacing = box.layout_manager?.spacing ?? 0;
        const side = list => list.filter(item => item.visible)
            .reduce((sum, item) => sum + item.get_preferred_width(-1)[1] + spacing, 0);
        const width = at < 0 ? this._reserved : centreRoom(this._reserved, side(items.slice(0, at)), side(items.slice(at + 1)));
        if (!holder.natural_width_set || holder.natural_width !== width)
            holder.set_width(width);
    }

    /** The centre's items looked at again before the next frame, not while the bar is being laid out. */
    _centreLater() {
        if (this._centringLater)
            return;
        this._centringLater = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._centringLater = 0;
            this._syncReserved();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Shows GNOME's own clock in the top bar while the island is on another display. */
    set clockShown(shown) {
        this._clockShown = shown;
        this._syncDateMenu();
        // One clock in the bar: GNOME's, while it shows in the island's place.
        this._syncBarClock();
    }

    /** Whether GNOME's clock shows: while the island is on another display, or where another extension moved it. */
    get _dateMenuShown() {
        return this._clockShown || this._movedAway;
    }

    /** Whether another extension moved GNOME's clock from the centre to the bar's left or right box. Anywhere else
     * (a panel extension that remakes the whole bar), it is left hidden, as before. */
    _clockMovedAway() {
        const parent = this._dateMenu.container.get_parent();
        return parent === Main.panel._leftBox || parent === Main.panel._rightBox;
    }

    /** GNOME's clock moved: shown, or hidden again, once the move is over (not while the bar is being changed). */
    _onClockMoved() {
        if (this._movedLater)
            return;
        this._movedLater = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._movedLater = 0;
            const moved = this._clockMovedAway();
            if (moved !== this._movedAway) {
                this._movedAway = moved;
                this._syncDateMenu();
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    /** GNOME's clock shown or hidden as `_dateMenuShown` says; the island's room kept by it in the centre, or by a
     * spacer of Isle's while another extension has the clock elsewhere. */
    _syncDateMenu() {
        const shown = this._dateMenuShown;
        this._dateMenu.opacity = shown ? 255 : 0;
        this._dateMenu.reactive = shown;
        this._syncClockMenu();
        if (this._movedAway && !this._spacer) {
            this._spacer = new St.Widget({name: 'isleCentreSpacer', reactive: false});
            Main.panel._centerBox.insert_child_at_index(this._spacer, 0);
        } else if (!this._movedAway && this._spacer) {
            this._spacer.destroy();
            this._spacer = null;
        }
        // Its own width where another extension has it, or while the island is elsewhere.
        if (shown)
            this._dateMenu.set_width(-1);
        if (this._reserved >= 0 && !this._clockShown)
            this._syncReserved();
        // The island on another display: no room to keep in this bar's centre.
        else if (this._clockShown)
            this._spacer?.set_width(0);
    }

    /** Isle's own clock in the bar where Settings put it (#62), left or right, after what is there already: an item
     * of Isle's own, never another's moved. None while GNOME's own clock shows in the island's place. */
    _syncBarClock({again = false} = {}) {
        const side = this._settings.get_string('top-bar-clock');
        const wanted = side !== 'off' && !this._clockShown;
        if (this._barClock && (!wanted || again)) {
            this._barClock.destroy();
            this._barClock = null;
        }
        if (!wanted || this._barClock) {
            this._tellClock();
            return;
        }
        const button = new PanelMenu.Button(0.5, 'Isle clock', true);
        button.add_style_class_name('isle-bar-clock');
        button.accessible_name = 'Calendar';
        this._barClockLabel = new St.Label({style_class: 'isle-bar-clock-label', y_align: Clutter.ActorAlign.CENTER});
        button.add_child(this._barClockLabel);
        // On the press: with the island open and holding the keyboard, the press goes to it and closes it (see the
        // controller's `_setKeyboard`), so a click here closes it rather than opening it again on the release.
        button.connect('button-press-event', (_actor, event) => {
            if (event.get_button() !== PRIMARY_BUTTON)
                return Clutter.EVENT_PROPAGATE;
            this._openCalendar();
            return Clutter.EVENT_STOP;
        });
        button.connect('touch-event', (_actor, event) => {
            if (event.type() !== Clutter.EventType.TOUCH_BEGIN)
                return Clutter.EVENT_PROPAGATE;
            this._openCalendar();
            return Clutter.EVENT_STOP;
        });
        const stop = watchClock(() => this._tickBarClock());
        // At the end of its side: right of the system menu, or of the left side's items.
        const box = side === 'left' ? Main.panel._leftBox : Main.panel._rightBox;
        // Its side's items laid out anew (one added, gone, wider): whether it still fits is looked at again.
        const fit = () => this._fitLater();
        const watched = [box.connect('notify::allocation', fit), Main.panel.connect('notify::width', fit)];
        button.connect('destroy', () => {
            stop();
            box.disconnect(watched[0]);
            Main.panel.disconnect(watched[1]);
            if (this._barClock === button)
                this._barClock = null;
        });
        this._barClock = button;
        Main.panel.addToStatusArea(BAR_CLOCK_ROLE, button, box.get_n_children(), side);
        this._tickBarClock();
        this._fitLater();
        this._tellClock();
    }

    /** Looks at whether the bar's clock fits once the bar is laid out (not while it is being laid out). On idle,
     * not before the next frame: a hidden clock's new text draws none, and the screen may have nothing else to draw. */
    _fitLater() {
        if (this._fitting)
            return;
        this._fitting = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._fitting = 0;
            this._fitBarClock();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Isle's clock is the extra on its side: it shows only while that side has room for it beside what the other
     * items need, never pushing them (or itself) over the island. */
    _fitBarClock() {
        const clock = this._barClock?.container;
        const box = clock?.get_parent();
        if (!box)
            return;
        const [, centre] = Main.panel._centerBox.get_preferred_width(-1);
        // GNOME's half beside the centre, or what the island leaves beside it, centred on the display, whichever is less.
        const room = Math.max(0, Math.min(Main.panel.width - centre, Main.panel.width - Math.max(0, this._reserved)) / 2);
        const [, all] = box.get_preferred_width(-1);
        const [, own] = clock.get_preferred_width(-1);
        const others = all - (clock.visible ? own : 0);
        const fits = others + own <= room;
        if (clock.visible !== fits)
            clock.visible = fits;
        this._tellClock();
    }

    /** `clock-changed` as Isle's clock in the bar comes or goes: the island's own gives way to it (Settings). */
    _tellClock() {
        if (this.barClockShown === this._clockTold)
            return;
        this._clockTold = this.barClockShown;
        this.emit('clock-changed');
    }

    /** The bar's clock as Settings say: "14:05", "Wed 14:05" or "Wed 18 Nov 14:05", 12-hour as the island's. */
    _tickBarClock() {
        if (!this._barClock)
            return;
        const now = GLib.DateTime.new_now_local();
        const {time, meridiem} = Format.clockParts(now);
        const shows = this._settings.get_string('top-bar-clock-shows');
        const day = BAR_CLOCK_DAY[shows];
        const clock = shows === 'date-only' ? null : time + (meridiem ? ` ${meridiem}` : '');
        const text = [day && now.format(day), clock].filter(Boolean).join('  ');
        if (text === this._barClockLabel.text)
            return;
        this._barClockLabel.text = text;
        // Hidden for want of room, its side isn't laid out again as its text changes: looked at here instead.
        this._fitLater();
    }

    /** The island's Calendar page, as Super+V opens it; its usual page with the Calendar left out. */
    _openCalendar() {
        const hidden = this._settings.get_strv('hidden-pages').includes('calendar');
        this.emit('calendar-requested', hidden ? null : 'calendar');
    }

    /** Colour and style classes from the settings. */
    _applyStyle() {
        this._syncColor();
        const standalone = this._settings.get_boolean('standalone-island');
        const inBar = standalone || this._settings.get_boolean('island-in-top-bar');
        this._gap = inBar && !standalone && this._settings.get_boolean('notch-gap') ? GAP_PX : 0;
        const styled = this._atTop;
        // The bar's height changes with these; `height-changed` re-lays out the island. Its colour left to the theme or
        // another extension (#63): nor its text's white, which goes with Isle's colours.
        const colored = styled && this.colors;
        setStyleClasses(Main.panel, {
            [BAR_CLASS]: colored,
            [NOTCH_BAR_CLASS]: styled && inBar,
            [LARGE_BAR_CLASS]: styled && inBar && this._settings.get_string('open-size') === 'large',
        });
        this._syncLight();
    }

    /** Whether Isle colours the bar (Settings), from glass to black; off, it keeps the colour the theme or another
     * extension gives it. */
    get colors() {
        return this._settings.get_boolean('top-bar-color') && Theme.name() !== 'followed';
    }

    /** The look changed to or from Blur My Shell's (the bar's colour is then its own to give): styled again. */
    refreshColors() {
        const followed = Theme.name() === 'followed';
        if (followed === this._followed) {
            this._syncLight();
            return;
        }
        this._followed = followed;
        this._yielded = false;
        this._syncWindowWatch(false);
        this._applyStyle();
        this._syncBlend();
    }

    /** The bar's opacity in % as Isle colours it; null off the top, or with its colour left to others (`colors`). */
    get _color() {
        return this._atTop && this.colors ? this._shownOpacity : null;
    }

    // Another extension that sets the bar's style too would undo Isle's rule each time Isle set it, in a
    // loop that keeps the shell busy: past a few times a second, Isle gives way until the setting changes.
    _onPanelStyle() {
        // No colour of Isle's now (left to others, or the bar off the top): what another extension writes is its own,
        // even a declaration spelt as one Isle wrote before.
        if (this._color === null)
            return;
        // Isle's own write, or one that kept Isle's colour (however spelt or ordered): no fight.
        if (this._yielded || this._writing || this._wantedStyle() === Main.panel.get_style())
            return;
        const now = GLib.get_monotonic_time();
        this._restyles = (this._restyles ?? []).filter(at => now - at < 1e6);
        this._restyles.push(now);
        if (this._restyles.length > MAX_RESTYLES_PER_SECOND) {
            this._yielded = true;
            console.warn('Isle: another extension keeps changing the top bar\'s style; Isle stops setting its colour');
            return;
        }
        this._syncColor();
    }

    /** Black, or white for a light bar, at `opacity` %, as a declaration; null for none (the theme's colour). */
    _barRule(opacity) {
        if (opacity === null)
            return null;
        if (opacity <= 0)
            return 'background-color: transparent';
        if (this._lightTone)
            return `background-color: rgba(255, 255, 255, ${opacity / 100})`;
        return opacity >= 100 ? 'background-color: #000000' : `background-color: rgba(0, 0, 0, ${opacity / 100})`;
    }

    /** The bar's style with Isle's colour at `opacity`, the rest of it left alone: the current one itself when
     * Isle's colour is already in effect there. */
    _wantedStyle(opacity = this._color) {
        const rule = this._barRule(opacity);
        if (rule)
            this._own.add(normalized(rule));
        return restyle(Main.panel.get_style(), rule ? [rule] : [], text => this._own.has(text));
    }

    /** Sets Isle's colour, leaving the rest of the style alone; writes nothing when it is in effect already. */
    _syncColor(opacity = this._color) {
        const wanted = this._wantedStyle(opacity);
        if (wanted === Main.panel.get_style())
            return;
        // It notifies at once: not counted as another extension's change (see `_onPanelStyle`).
        this._writing = true;
        try {
            Main.panel.set_style(wanted);
        } finally {
            this._writing = false;
        }
    }

    /** Gives the bar, clock and calendar shortcut back as GNOME had them. */
    destroy() {
        // Tell no one about changes made while tearing down.
        this.disconnectAll();
        this._settingsChanged.forEach(id => this._settings.disconnect(id));
        this._unwatchStyle();
        Main.panel.disconnect(this._heightChanged);
        Main.panel.disconnect(this._styleChanged);
        Main.panel.disconnect(this._barRestyled);
        if (this._blendLater)
            global.compositor.get_laters().remove(this._blendLater);
        this._blendLater = 0;
        this._unwatchWindows();
        this._barMoved.forEach(([source, id]) => source.disconnect(id));
        if (this._holderWatch)
            this._holderWatch[0].disconnect(this._holderWatch[1]);
        Main.panel._centerBox.disconnect(this._centreChanged);
        if (this._dragButtonWas === 0 && this._dragGesture.required_button === PRIMARY_BUTTON)
            this._dragGesture.required_button = 0;
        this._dateMenu.menu.disconnect(this._menuChanged);
        this._dateMenu.container.disconnect(this._clockParentSet);
        if (this._closeLater)
            global.compositor.get_laters().remove(this._closeLater);
        this._closeLater = 0;
        if (this._movedLater)
            global.compositor.get_laters().remove(this._movedLater);
        this._movedLater = 0;
        if (this._centringLater)
            global.compositor.get_laters().remove(this._centringLater);
        this._centringLater = 0;
        if (this._heightLater)
            global.compositor.get_laters().remove(this._heightLater);
        this._heightLater = 0;
        if (this._fitting)
            GLib.source_remove(this._fitting);
        this._fitting = 0;
        if (this._barLater)
            GLib.source_remove(this._barLater);
        this._barLater = 0;
        this._barClock?.destroy();
        this._barClock = null;
        this._spacer?.destroy();
        this._spacer = null;
        this._clockShown = true;
        this._syncClockMenu();
        this._restoreToggle();
        this._unwatchRecorder();

        this._backdrop?.destroy();
        this._backdrop = null;
        this._overviewIds?.forEach(id => Main.overview.disconnect(id));
        this._toneOverview.forEach(id => Main.overview.disconnect(id));
        // No colour of Isle's: the theme's again.
        this._syncColor(null);
        setStyleClasses(Main.panel, {
            [BAR_CLASS]: false, [NOTCH_BAR_CLASS]: false, [LARGE_BAR_CLASS]: false,
            [LIGHT_BAR_CLASS]: false,
        });
        this._dateMenu.set_width(-1);
        this._dateMenu.opacity = 255;
        this._dateMenu.reactive = true;
    }
}

/** Whether an app's window on the active workspace reaches the top bar on the main display; not in the overview,
 * nor with the bar hidden (under a fullscreen window). */
function windowReachesBar() {
    if (!Main.panel.mapped)
        return false;
    const bottom = Main.panel.get_transformed_position()[1] + Main.panel.height;
    return windowAtTop(Main.layoutManager.primaryMonitor, bottom + REACH_PX * uiScale());
}

/** Whether an app's window on the active workspace and `monitor` (across `[left, right]` if given) has its top above
 * `reach` (stage px); never in the overview, where the windows are not as they lie. */
export function windowAtTop(monitor, reach, [left, right] = [-Infinity, Infinity]) {
    if (!monitor || Main.overview.visible)
        return false;
    const workspace = global.workspace_manager.get_active_workspace();
    return global.get_window_actors().some(({meta_window: window}) => {
        const rect = window?.get_frame_rect();
        return rect && window.get_window_type() === Meta.WindowType.NORMAL && !window.minimized &&
            !window.is_skip_taskbar() && window.get_monitor() === monitor.index && window.located_on_workspace(workspace) &&
            window.showing_on_its_workspace() && rect.y < reach && rect.x < right && rect.x + rect.width > left;
    });
}

// Adds or removes each of `classes` ({name: on}) in one change: each change restyles the whole bar at once.
function setStyleClasses(actor, classes) {
    const current = (actor.get_style_class_name() ?? '').split(/\s+/).filter(Boolean);
    const kept = current.filter(name => !(name in classes));
    const wanted = [...kept, ...Object.keys(classes).filter(name => classes[name])];
    if (wanted.length !== current.length || wanted.some(name => !current.includes(name)))
        actor.set_style_class_name(wanted.join(' ') || null);
}

// Routes GNOME's volume and brightness OSDs to `handler` (icon, label, level, maxLevel, and for one about some displays
// only, their levels by display index).
export class OsdHook {
    /** Wraps whichever of `show` and `showAll` this GNOME has. */
    constructor(handler) {
        const manager = Main.osdWindowManager;
        this._manager = manager;
        const self = this;
        const perMonitor = typeof manager.showAll === 'function';
        // GNOME's own `show`, for what the handler leaves of an OSD about all displays (on the others only). Not
        // `manager.show`, which is Isle's own once hooked.
        const originalShow = manager.show;
        const monitorCount = () => Main.layoutManager.monitors.length;
        // What GNOME is left to show of a `show(icon, label, levels)` the handler took some displays of.
        const rest = (shown, [icon, label, levels]) => {
            if (!Array.isArray(shown))
                return shown;
            const others = Object.fromEntries(Object.entries(levels).filter(([index, value]) =>
                value && !shown.includes(Number(index))));
            return Object.keys(others).length ? [icon, label, others] : true;
        };
        const adapters = perMonitor
            ? {
                show: (icon, label, levels) => {
                    const {level, maxLevel} = levels?.[Main.layoutManager.primaryIndex] ??
                        Object.values(levels ?? {}).find(Boolean) ?? {};
                    return rest(handler(icon, label, level, maxLevel, levels ?? {}), [icon, label, levels ?? {}]);
                },
                showAll: (icon, label, level, maxLevel) => {
                    const shown = handler(icon, label, level, maxLevel, null);
                    if (!Array.isArray(shown))
                        return shown;
                    // The handler took some displays (the island's): GNOME shows it on the others, never there.
                    const others = {};
                    for (let i = 0; i < monitorCount(); i++) {
                        if (!shown.includes(i))
                            others[i] = {level, maxLevel};
                    }
                    if (Object.keys(others).length)
                        originalShow.call(manager, icon, label, others);
                    return true;
                },
            }
            : {
                show: (monitorIndex, icon, label, level, maxLevel) => {
                    const displays = monitorIndex >= 0 ? {[monitorIndex]: {level, maxLevel}} : null;
                    // One display only: the handler shows it there, or GNOME does.
                    const shown = handler(icon, label, level, maxLevel, displays);
                    if (!Array.isArray(shown))
                        return shown;
                    // All displays (-1), some taken by the handler: GNOME shows it on each of the others.
                    if (monitorIndex < 0) {
                        for (let i = 0; i < monitorCount(); i++) {
                            if (!shown.includes(i))
                                originalShow.call(manager, i, icon, label, level, maxLevel);
                        }
                    }
                    return true;
                },
            };
        this._hooks = Object.entries(adapters).map(([name, handled]) => {
            const original = manager[name];
            // Left in place under another extension's wrapper once Isle stops: then it only passes through.
            const hook = function (...args) {
                // Isle failing must not take GNOME's own OSD with it.
                let shown = false;
                try {
                    shown = !self._destroyed && handled(...args);
                } catch (e) {
                    console.warn(`Isle: could not show the OSD: ${e.message}`);
                }
                if (shown === true)
                    return;
                // All of it, or what the handler left to GNOME (other displays).
                original.apply(this, Array.isArray(shown) ? shown : args);
            };
            // Set when another extension wrapped it before us.
            const ownOriginal = Object.hasOwn(manager, name) ? original : null;
            manager[name] = hook;
            return {name, hook, ownOriginal};
        });
    }

    /** Stops handling; GNOME shows its own OSD again. */
    destroy() {
        this._destroyed = true;
        // Only undo our own overrides; another extension may have wrapped
        // them since. GNOME's methods live on the prototype.
        for (const {name, hook, ownOriginal} of this._hooks) {
            if (this._manager[name] !== hook)
                continue;
            if (ownOriginal)
                this._manager[name] = ownOriginal;
            else
                delete this._manager[name];
        }
    }
}

/** Emits `caps-lock` (on) when Caps Lock is turned on or off. */
export class KeyboardWatcher extends Signals.EventEmitter {
    /** Starts from the current state, so only a change is emitted. */
    constructor() {
        super();
        this._keymap = clutterBackend().get_default_seat().get_keymap();
        this._capsLock = this._keymap.get_caps_lock_state();
        this._keymapChanged = this._keymap.connect('state-changed', () => {
            const capsLock = this._keymap.get_caps_lock_state();
            if (capsLock !== this._capsLock) {
                this._capsLock = capsLock;
                this.emit('caps-lock', capsLock);
            }
        });
    }

    /** Stops watching the keymap. */
    destroy() {
        // Tell no one about changes made while tearing down.
        this.disconnectAll();
        this._keymap.disconnect(this._keymapChanged);
    }
}
