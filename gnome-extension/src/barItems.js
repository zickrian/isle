// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Shell from 'gi://Shell';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';
import * as SystemActions from 'resource:///org/gnome/shell/misc/systemActions.js';

import {fitCount, overflowRange} from './barRules.js';
import {iconSize, maximize, unmaximize} from './compat.js';
import {MenuGlass} from './menuGlass.js';
import {lightStyle, watchStyle} from './shellStyle.js';
import {icon} from './widgets.js';

/** Isle's items in the bar, by their role there; each has a switch in Settings (`top-bar-<name>`). */
const ROLE = {
    menu: 'isle-menu', app: 'isle-app', window: 'isle-window', workspaces: 'isle-workspaces',
    more: 'isle-more', separator: 'isle-separator', assistant: 'isle-assistant',
};
/** The left side's, in the order they stand; and in the order they stay where the island leaves them no room (the
 * last gives way first). */
const LEFT = ['menu', 'app', 'window', 'workspaces'];
const LEFT_KEEP = ['menu', 'workspaces', 'app', 'window'];
/** GNOME's own items on the right: never counted among other extensions', nor put behind "+n". */
const GNOME_ROLES = ['quickSettings', 'screenRecording', 'screenSharing', 'keyboard', 'a11y', 'dwellClick', 'dateMenu',
    'activities'];
const KEYS = ['top-bar-items', 'top-bar-menu', 'top-bar-app', 'top-bar-window', 'top-bar-workspaces',
    'top-bar-assistant', 'standalone-island'];
const PRIMARY_BUTTON = 1;

/** A bar button of Isle's: `child` in it, a menu unless `plain`. A plain one acts on release: the bar's items moving
 * under a button still held (a workspace's app name, "+n" pages) would open as menus, GNOME handing the press on. */
function barButton(name, child, {plain = false} = {}) {
    const button = new PanelMenu.Button(0, name, plain);
    button.add_style_class_name('isle-bar-item');
    button.add_child(child);
    return button;
}

// Isle's own items in GNOME's top bar (Settings → Bar and Dock): left of the island its menu, the focused app, that
// app's window and the workspaces; right of it a line between other extensions' items and the system's, and the
// assistant. Each is an item of Isle's added to the bar; no other item is moved or removed: GNOME's workspace button
// is hidden while Isle's shows, and other extensions' items that do not fit beside the island wait behind "+n".
// Gone, with everything as it was, while the bar is hidden, off the top or held by another extension's panel.
export class BarItems extends Signals.EventEmitter {
    /** `topBar` tells where the bar is and what the island keeps of it; `controller` lends the menus its glass. */
    constructor(settings, topBar, controller) {
        super();
        this._settings = settings;
        this._topBar = topBar;
        this._controller = controller;
        this._items = {};
        this._skins = [];
        /** Each menu with a skin, dressed anew if it is open (see `_dress`). */
        this._dressings = [];
        this._watch = [];
        this._unwatchStyle = null;
        this._laters = {};
        /** Other extensions' items Isle keeps behind "+n" now. */
        this._tucked = new Set();
        this._page = 0;
        this._settingsChanged = KEYS.map(key => settings.connect(`changed::${key}`, () => this._sync()));
        this._moved = topBar.connect('moved', () => this._sync());
        this._sync();
    }

    /** Whether the bar is one to put items in: shown, along the top, and GNOME's own (not within another's panel). */
    get _wanted() {
        return this._settings.get_boolean('top-bar-items') && !this._settings.get_boolean('standalone-island') &&
            this._topBar.isOn(Main.layoutManager.primaryMonitor) && Main.panel.get_parent() === Main.layoutManager.panelBox;
    }

    /** Whether Isle's items are in the bar now. */
    get shown() {
        return Boolean(this._built);
    }

    _on(name) {
        return this._settings.get_boolean(`top-bar-${name}`);
    }

    /** Builds, rebuilds or removes the items as Settings and the bar are. */
    _sync() {
        this._clear();
        if (!this._wanted)
            return;
        this._built = true;
        const tracker = Shell.WindowTracker.get_default();
        const workspaces = global.workspace_manager;
        const listen = (source, signal, callback) => this._watch.push([source, source.connect(signal, callback)]);

        const left = LEFT.filter(name => this._on(name));
        if (left.includes('menu'))
            this._add('menu', this._buildMenu(), 'left');
        if (left.includes('app'))
            this._add('app', this._buildApp(), 'left');
        if (left.includes('window'))
            this._add('window', this._buildWindow(), 'left');
        if (left.includes('workspaces')) {
            this._add('workspaces', this._buildWorkspaces(), 'left');
            listen(workspaces, 'notify::n-workspaces', () => this._syncDots());
            listen(workspaces, 'active-workspace-changed', () => this._syncDots());
            // GNOME's own shows the same dots: one set, Isle's. Given back only if it showed (another extension may
            // hide it too).
            const activities = Main.panel.statusArea.activities?.container;
            if (activities?.visible) {
                activities.hide();
                this._activities = activities;
            }
        }
        if (this._items.app || this._items.window) {
            listen(tracker, 'notify::focus-app', () => this._syncApp());
            listen(global.display, 'notify::focus-window', () => this._syncApp());
            this._syncApp();
        }

        // GNOME's Quick Settings beside Isle's items: the island's look behind it too, as behind their menus. Only
        // what is behind changes: the menu, its grid and its sliders are GNOME's. In GNOME's light style those are light
        // with dark text, which the island's look would leave on black: the menu then keeps GNOME's own ground.
        const quick = Main.panel.statusArea.quickSettings?.menu;
        if (quick)
            this._dress(quick, {own: false});
        this._unwatchStyle = watchStyle(() => this._dressings.forEach(dress => dress()));

        this._add('more', this._buildMore(), 'right');
        this._add('separator', barButton('', new St.Widget({style_class: 'isle-bar-line', y_align: Clutter.ActorAlign.CENTER}), {plain: true}), 'right');
        this._items.separator.reactive = this._items.separator.can_focus = false;
        if (this._on('assistant'))
            this._add('assistant', this._buildAssistant(), 'right');

        // Either side laid out anew (an item added, gone, wider), or the island's room changed: fitted again.
        for (const box of [Main.panel._leftBox, Main.panel._rightBox]) {
            listen(box, 'notify::allocation', () => this._fitLater());
            listen(box, 'child-added', () => this._placeLater());
            listen(box, 'child-removed', () => this._placeLater());
        }
        listen(Main.panel, 'notify::width', () => this._fitLater());
        listen(Main.panel, 'destroy', () => this._endLaters());
        this._reserved = this._topBar.connect('reserved-changed', () => this._fitLater());
        this._place();
        this._fitLater();
        this.emit('changed');
    }

    /** Gives `menu` the island's look while it is open, but for one that is light then: GNOME's Quick Settings in GNOME's
     * light style, and Isle's `own` menus with a bar that follows it. Looked at as it opens, and as the style changes
     * under it (the Dark Style switch is in Quick Settings). */
    _dress(menu, {own}) {
        const skin = own ? new MenuGlass(menu, this._controller) : new MenuGlass(menu, this._controller, 'isleBarQuickMenu');
        this._skins.push(skin);
        const dress = () => {
            const light = own ? this._topBar.lightMenus : lightStyle();
            if (own && light)
                menu.actor.add_style_class_name('isle-light-menu');
            else if (own)
                menu.actor.remove_style_class_name('isle-light-menu');
            if (light)
                skin.hide();
            else
                skin.show();
        };
        this._watch.push([menu, menu.connect('open-state-changed', (_menu, open) => open && dress())]);
        this._dressings.push(() => menu.isOpen && dress());
    }

    /** Puts `button` in the bar; a menu of Isle's takes the island's look while open (see `_dress`). */
    _add(name, button, side) {
        this._items[name] = button;
        // One with no menu of its own has GNOME's stand-in for one, which opens as the pointer comes from an open menu.
        if (button.menu instanceof PopupMenu.PopupMenu) {
            button.menu.actor.add_style_class_name('isle-bar-menu');
            this._dress(button.menu, {own: true});
        }
        Main.panel.addToStatusArea(ROLE[name], button, side === 'left' ? LEFT.indexOf(name) : 0, side);
    }

    _item(menu, text, run) {
        const item = new PopupMenu.PopupMenuItem(text);
        item.connect('activate', run);
        menu.addMenuItem(item);
        return item;
    }

    /** Isle's menu: its settings, and GNOME's own lock, suspend, restart and power off (it asks as it always does). */
    _buildMenu() {
        const button = barButton('Isle', new St.Widget({style_class: 'isle-bar-pill', y_align: Clutter.ActorAlign.CENTER}));
        const system = SystemActions.getDefault();
        this._item(button.menu, 'Isle Settings', () => this.emit('settings-requested'));
        button.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        const actions = [
            ['Lock', 'can-lock-screen', () => system.activateLockScreen()],
            ['Suspend', 'can-suspend', () => system.activateSuspend()],
            ['Restart…', 'can-restart', () => system.activateRestart()],
            ['Power Off…', 'can-power-off', () => system.activatePowerOff()],
        ];
        // What this machine or session cannot do (a kiosk, no suspend) is left out, looked at as the menu opens.
        const items = actions.map(([text, can, run]) => [this._item(button.menu, text, run), can]);
        button.menu.connect('open-state-changed', (_menu, open) => {
            if (open)
                items.forEach(([item, can]) => (item.visible = system[can.replace(/-(.)/g, (_all, letter) => letter.toUpperCase())]));
        });
        return button;
    }

    /** The focused app's name: a new window of it, or quit it. */
    _buildApp() {
        this._appName = new St.Label({style_class: 'isle-bar-app', y_align: Clutter.ActorAlign.CENTER});
        const button = barButton('App', this._appName);
        const fresh = this._item(button.menu, 'New Window', () => this._app?.open_new_window(-1));
        this._item(button.menu, 'Quit', () => this._app?.request_quit());
        button.menu.connect('open-state-changed', (_menu, open) => {
            if (open)
                fresh.visible = Boolean(this._app?.can_open_new_window());
        });
        return button;
    }

    /** "Window": what GNOME does with the focused window. Apps' own File and Edit menus are not GNOME's to show. */
    _buildWindow() {
        const button = barButton('Window', new St.Label({text: 'Window', style_class: 'isle-bar-window', y_align: Clutter.ActorAlign.CENTER}));
        const {menu} = button;
        const act = run => () => this._window && run(this._window);
        const minimize = this._item(menu, 'Minimize', act(window => window.minimize()));
        const larger = this._item(menu, 'Maximize', act(window => (this._maximized(window) ? unmaximize(window) : maximize(window))));
        const tiles = [this._item(menu, 'Tile Left', act(window => this._tile(window, 0))),
            this._item(menu, 'Tile Right', act(window => this._tile(window, 1)))];
        const move = new PopupMenu.PopupSubMenuMenuItem('Move to Workspace');
        menu.addMenuItem(move);
        menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        const close = this._item(menu, 'Close', act(window => window.delete(global.get_current_time())));
        menu.connect('open-state-changed', (_menu, open) => {
            if (!open)
                return;
            const window = this._window;
            minimize.visible = Boolean(window?.can_minimize());
            larger.visible = Boolean(window?.can_maximize());
            larger.label.text = window && this._maximized(window) ? 'Restore' : 'Maximize';
            tiles.forEach(item => (item.visible = Boolean(window?.allows_resize() && window.allows_move())));
            close.visible = Boolean(window?.can_close());
            move.menu.removeAll();
            const count = global.workspace_manager.n_workspaces;
            const here = window?.get_workspace().index();
            for (let index = 0; index < count; index++) {
                const item = this._item(move.menu, `Workspace ${index + 1}`, act(target => target.change_workspace_by_index(index, false)));
                item.setOrnament(index === here ? PopupMenu.Ornament.DOT : PopupMenu.Ornament.NONE);
            }
            move.visible = Boolean(window) && !window.is_on_all_workspaces() && count > 1;
        });
        return button;
    }

    _maximized(window) {
        return window.maximized_horizontally && window.maximized_vertically;
    }

    /** `window` over the left (0) or right (1) half of its display's work area. */
    _tile(window, half) {
        unmaximize(window);
        const area = window.get_work_area_current_monitor();
        const width = Math.floor(area.width / 2);
        window.move_resize_frame(true, area.x + half * width, area.y, width, area.height);
    }

    /** A dot for each workspace, the one shown longer: a click goes to that one (on the one shown, to the overview),
     * scrolling to the next or the one before. */
    _buildWorkspaces() {
        this._dots = new St.BoxLayout({style_class: 'isle-bar-dots', y_align: Clutter.ActorAlign.CENTER});
        const button = barButton('Workspaces', this._dots, {plain: true});
        button.accessible_name = 'Workspaces';
        const manager = global.workspace_manager;
        const go = index => manager.get_workspace_by_index(index)?.activate(global.get_current_time());
        button.connect('button-release-event', (_actor, event) => {
            if (event.get_button() !== PRIMARY_BUTTON)
                return Clutter.EVENT_PROPAGATE;
            const [x] = event.get_coords();
            const dots = this._dots.get_children();
            // The nearest dot: the room between two is either's.
            const centre = dot => dot.get_transformed_position()[0] + dot.get_transformed_size()[0] / 2;
            const at = dots.reduce((best, dot, index) => (Math.abs(centre(dot) - x) < Math.abs(centre(dots[best]) - x) ? index : best), 0);
            if (at === manager.get_active_workspace_index())
                Main.overview.toggle();
            else
                go(at);
            return Clutter.EVENT_STOP;
        });
        let turned = 0;
        button.connect('scroll-event', (_actor, event) => {
            const direction = event.get_scroll_direction();
            let step = direction === Clutter.ScrollDirection.UP ? -1 : direction === Clutter.ScrollDirection.DOWN ? 1 : 0;
            if (direction === Clutter.ScrollDirection.SMOOTH) {
                // A touchpad's small steps add up to one workspace.
                turned += event.get_scroll_delta()[1];
                if (Math.abs(turned) < 1)
                    return Clutter.EVENT_STOP;
                step = Math.sign(turned);
                turned = 0;
            }
            const next = manager.get_active_workspace_index() + step;
            if (step && next >= 0 && next < manager.n_workspaces)
                go(next);
            return Clutter.EVENT_STOP;
        });
        this._syncDots();
        return button;
    }

    _syncDots() {
        if (!this._dots)
            return;
        const manager = global.workspace_manager;
        const dots = this._dots.get_children();
        for (let index = dots.length; index < manager.n_workspaces; index++)
            this._dots.add_child(new St.Widget({style_class: 'isle-bar-dot', y_align: Clutter.ActorAlign.CENTER}));
        dots.slice(manager.n_workspaces).forEach(dot => dot.destroy());
        const active = manager.get_active_workspace_index();
        this._dots.get_children().forEach((dot, index) => {
            if (index === active)
                dot.add_style_class_name('active');
            else
                dot.remove_style_class_name('active');
        });
    }

    /** "+n": other extensions' items that found no room beside the island; a click shows those instead. */
    _buildMore() {
        this._moreLabel = new St.Label({style_class: 'isle-bar-more', y_align: Clutter.ActorAlign.CENTER});
        const button = barButton('More', this._moreLabel, {plain: true});
        button.accessible_name = 'More items';
        button.hide();
        button.connect('button-release-event', (_actor, event) => {
            if (event.get_button() !== PRIMARY_BUTTON)
                return Clutter.EVENT_PROPAGATE;
            this._page++;
            this._fit();
            return Clutter.EVENT_STOP;
        });
        return button;
    }

    /** The sparkle: Isle's assistant, opened from the island as its shortcut does. */
    _buildAssistant() {
        const button = barButton('Assistant', new St.Icon({gicon: icon('isle-sparkle-symbolic'), icon_size: iconSize(13),
            style_class: 'isle-bar-icon', y_align: Clutter.ActorAlign.CENTER}), {plain: true});
        button.accessible_name = 'Assistant';
        button.connect('button-release-event', (_actor, event) => {
            if (event.get_button() !== PRIMARY_BUTTON)
                return Clutter.EVENT_PROPAGATE;
            this.emit('assistant-requested');
            return Clutter.EVENT_STOP;
        });
        return button;
    }

    /** The focused app and its window; kept while the keyboard is the shell's (a menu of the bar's open), gone once
     * no app has it. */
    _syncApp() {
        const app = Shell.WindowTracker.get_default().focus_app;
        const focused = global.display.focus_window;
        if (!app && global.stage.key_focus)
            return;
        this._app = app;
        const window = focused && !focused.skip_taskbar ? focused : null;
        if (window !== this._window) {
            if (this._window)
                this._window.disconnect(this._windowGone);
            this._window = window;
            this._windowGone = window?.connect('unmanaged', () => {
                this._window = null;
                this._syncApp();
            });
        }
        const name = app?.get_name() ?? '';
        if (this._appName && this._appName.text !== name)
            this._appName.text = name;
        this._has = {app: Boolean(app), window: Boolean(app && this._window)};
        this._fitLater();
    }

    _later(name, run) {
        if (this._ended || this._laters[name])
            return;
        // On idle, not while the bar is being laid out.
        this._laters[name] = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            delete this._laters[name];
            run();
            return GLib.SOURCE_REMOVE;
        });
    }

    _dropLaters() {
        Object.values(this._laters).forEach(id => GLib.source_remove(id));
        this._laters = {};
    }

    /** GNOME 51 takes its bar down as the session ends, before Isle: nothing in it is to be placed any more. */
    _endLaters() {
        this._ended = true;
        this._dropLaters();
    }

    _fitLater() {
        this._later('fit', () => this._fit());
    }

    _placeLater() {
        this._later('place', () => {
            this._place();
            this._fit();
        });
    }

    /** Other extensions' items on the right, left to right: neither Isle's nor GNOME's. */
    _others() {
        const own = new Set([...Object.keys(Main.panel.statusArea).filter(role => role.startsWith('isle-') || GNOME_ROLES.includes(role))
            .map(role => Main.panel.statusArea[role]?.container)]);
        return Main.panel._rightBox.get_children().filter(item => !own.has(item));
    }

    /** Isle's right-hand items where they belong among the others as these come and go: "+n" first, the line just
     * before GNOME's system items, the assistant after them and before Isle's clock. */
    _place() {
        const box = Main.panel._rightBox;
        const put = (item, index) => {
            if (item && box.get_child_at_index(index) !== item)
                box.set_child_at_index(item, index);
        };
        put(this._items.more?.container, 0);
        const others = this._others();
        const last = others.at(-1);
        const line = this._items.separator?.container;
        if (line) {
            const children = box.get_children().filter(item => item !== line);
            put(line, last ? children.indexOf(last) + 1 : 1);
        }
        const assistant = this._items.assistant?.container;
        const clock = Main.panel.statusArea['isle-clock']?.container;
        if (assistant) {
            const children = box.get_children().filter(item => item !== assistant);
            put(assistant, clock && children.includes(clock) ? children.indexOf(clock) : children.length);
        }
    }

    /** Shows what fits beside the island: on the left Isle's own items, the last giving way first; on the right as
     * many of other extensions' as fit, the rest behind "+n". Nothing is pushed over the island. */
    _fit() {
        if (!this._built)
            return;
        const width = item => (item ? item.get_preferred_width(-1)[1] : 0);
        const room = Math.max(0, (Main.panel.width - Math.max(0, this._topBar.reserved)) / 2);

        const has = this._has ?? {app: false, window: false};
        const mine = LEFT_KEEP.filter(name => this._items[name] && (has[name] ?? true));
        const containers = new Set(LEFT.map(name => this._items[name]?.container));
        const foreign = Main.panel._leftBox.get_children().filter(item => item.visible && !containers.has(item))
            .reduce((sum, item) => sum + width(item), 0);
        const kept = fitCount(mine.map(name => width(this._items[name].container)), room - foreign);
        for (const name of LEFT) {
            const item = this._items[name]?.container;
            const shown = mine.indexOf(name) >= 0 && mine.indexOf(name) < kept;
            if (item && item.visible !== shown)
                item.visible = shown;
        }

        // An item its own extension hides stays hidden: only those it shows are counted, or tucked away.
        const others = this._others().filter(item => item.get_first_child()?.visible ?? item.visible);
        const more = this._items.more.container;
        const line = this._items.separator.container;
        const fixed = Main.panel._rightBox.get_children()
            .filter(item => item !== more && item !== line && !others.includes(item) && (item.visible || item === Main.panel.statusArea['isle-clock']?.container))
            .reduce((sum, item) => sum + width(item), 0);
        const lineWidth = others.length ? width(line) || 9 : 0;
        if (this._moreLabel.text === '')
            this._moreLabel.text = '+9';
        const range = overflowRange(others.map(width), room - fixed - lineWidth, width(more), this._page);
        this._page = range.hidden ? this._page % range.pages : 0;
        this._tucked.clear();
        others.forEach((item, index) => {
            const shown = index >= range.from && index < range.to;
            if (!shown)
                this._tucked.add(item);
            if (item.visible !== shown)
                item.visible = shown;
        });
        const text = `+${range.hidden}`;
        if (this._moreLabel.text !== text)
            this._moreLabel.text = text;
        if (this._items.more.visible !== range.hidden > 0)
            this._items.more.visible = range.hidden > 0;
        const lined = others.length > 0;
        if (this._items.separator.visible !== lined)
            this._items.separator.visible = lined;
    }

    /** Takes Isle's items out and gives back what it hid. */
    _clear() {
        if (!this._built)
            return;
        this._built = false;
        this._dropLaters();
        this._watch.splice(0).forEach(([source, id]) => source.disconnect(id));
        this._unwatchStyle?.();
        this._unwatchStyle = null;
        this._dressings = [];
        this._topBar.disconnect(this._reserved);
        if (this._window)
            this._window.disconnect(this._windowGone);
        this._window = this._app = null;
        this._skins.splice(0).forEach(skin => skin.destroy());
        Object.values(this._items).forEach(item => item.destroy());
        this._items = {};
        this._dots = this._appName = this._moreLabel = null;
        // Shown again as their own extensions have them.
        for (const item of this._tucked) {
            if (item.get_parent())
                item.visible = item.get_first_child()?.visible ?? true;
        }
        this._tucked.clear();
        this._page = 0;
        this._activities?.show();
        this._activities = null;
        this.emit('changed');
    }

    destroy() {
        this.disconnectAll();
        this._settingsChanged.forEach(id => this._settings.disconnect(id));
        this._topBar.disconnect(this._moved);
        this._clear();
    }
}
