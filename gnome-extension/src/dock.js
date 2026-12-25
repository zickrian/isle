// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import Mtk from 'gi://Mtk';
import Graphene from 'gi://Graphene';
import Shell from 'gi://Shell';
import St from 'gi://St';

import * as AppFavorites from 'resource:///org/gnome/shell/ui/appFavorites.js';
import {barHosted} from './panelHost.js';
import {Dash, DashItemContainer} from 'resource:///org/gnome/shell/ui/dash.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as ModalDialog from 'resource:///org/gnome/shell/ui/modalDialog.js';
import * as Config from 'resource:///org/gnome/shell/misc/config.js';
import * as Dialog from 'resource:///org/gnome/shell/ui/dialog.js';
import * as IconGrid from 'resource:///org/gnome/shell/ui/iconGrid.js';

import {cursorTracker, uiScale} from './compat.js';
import {colouredLook, LIFT_SCALE, LIFT_UP, lifted, OTHER_DOCKS, DOCK_SHOWN, dockStep, gapBetween} from './dockRules.js';
import {GlassBackdrop} from './glass.js';
import {Spring, SpringDriver} from './spring.js';
import * as Theme from './theme.js';

/** An icon at rest, in CSS pixels: one of the sizes GNOME's dash draws its icons at. */
const ICON = 40;
/** From the dock to the screen's bottom edge, its corners' radius, and the room round its icons. */
const MARGIN = 6;
// The running dot under an icon, px across.
const DOT = 4;
const RADIUS = 20;
/** Growing under the pointer comes and goes in this long. */
const GROW_MS = 140;
/** Away, how much of the screen's bottom edge under it the pointer rests on to bring it back (CSS px); more with a
 * display below, where the pointer does not stop at the edge. */
const EDGE = 2, OPEN_EDGE = 12;
const BUTTONS = Clutter.ModifierType.BUTTON1_MASK | Clutter.ModifierType.BUTTON2_MASK | Clutter.ModifierType.BUTTON3_MASK;
/** The windows that can be over the dock: an app's own, not menus, notifications or the desktop's icons. */
const WINDOW_TYPES = [Meta.WindowType.NORMAL, Meta.WindowType.DIALOG, Meta.WindowType.MODAL_DIALOG, Meta.WindowType.UTILITY];
const ACTIVE = 1;
/** Whether GNOME keeps a region of the stage that takes the pointer (X11's; gone with X11 in GNOME 50). */
const HAS_INPUT_REGION = Number(Config.PACKAGE_VERSION.split('.')[0]) < 50;
const KEYS = ['dock', 'dock-look', 'dock-color', 'dock-opacity', 'dock-magnify', 'dock-tint', 'dock-trash', 'dock-auto-hide', 'standalone-island'];

const rgba = ([r, g, b], a) => `rgba(${Math.round(r * 255)}, ${Math.round(g * 255)}, ${Math.round(b * 255)}, ${a})`;

/** The Trash, as Ubuntu's dock has it and GNOME's dash does not: a click opens it in Files, and its icon tells whether
 * anything is in it. Built as GNOME's Show Apps item is, so the dock treats it as any icon. */
const TrashItem = GObject.registerClass(class TrashItem extends DashItemContainer {
    _init() {
        super._init();
        this._full = false;
        this._button = new St.Button({style_class: 'show-apps isle-dock-trash', track_hover: true, can_focus: true,
            accessible_name: 'Trash'});
        this.icon = new IconGrid.BaseIcon('Trash', {setSizeManually: true, showLabel: false,
            createIcon: size => new St.Icon({icon_name: this._full ? 'user-trash-full' : 'user-trash', icon_size: size})});
        this.icon.y_align = Clutter.ActorAlign.CENTER;
        this._button.child = this.icon;
        this._button._delegate = this;
        this._button.connect('clicked', () => {
            try {
                Gio.AppInfo.launch_default_for_uri('trash:///', global.create_app_launch_context(0, -1));
            } catch (error) {
                console.warn(`Isle: could not open the Trash: ${error.message}`);
            }
        });
        this.setChild(this._button);
        this.setLabelText('Trash');

        this._folder = Gio.File.new_for_uri('trash:///');
        this._cancel = new Gio.Cancellable();
        try {
            this._monitor = this._folder.monitor_directory(Gio.FileMonitorFlags.NONE, this._cancel);
            this._monitor.connect('changed', () => this._look());
        } catch {
            // No trash here (no gvfs): the icon stays the empty one.
            this._monitor = null;
        }
        this._look();
        this.connect('destroy', () => {
            this._cancel.cancel();
            this._monitor?.cancel();
            this._monitor = null;
        });
    }

    /** Looks whether anything is in the Trash, and shows it. */
    _look() {
        this._folder.query_info_async('trash::item-count', Gio.FileQueryInfoFlags.NONE, GLib.PRIORITY_DEFAULT, this._cancel,
            (folder, result) => {
                let full;
                try {
                    full = folder.query_info_finish(result).get_attribute_uint32('trash::item-count') > 0;
                } catch {
                    return;
                }
                if (full === this._full)
                    return;
                this._full = full;
                this.icon.update();
            });
    }
});

/** GNOME's dash, as the overview builds it, a second time: its favourites, running apps, their menus and the Show Apps
 * button are GNOME's own code. It only tells what Isle's dock has to know, and lets go of what GNOME's never does (the
 * overview's dash lives as long as the shell). */
const IsleDash = GObject.registerClass({
    Signals: {'menu-changed': {param_types: [GObject.TYPE_BOOLEAN]}, 'drag-changed': {param_types: [GObject.TYPE_BOOLEAN]},
        'trash-added': {param_types: [Clutter.Actor.$gtype]}},
}, class IsleDash extends Dash {
    _init() {
        // What GNOME's dash connects for good while it is built, kept to disconnect with this one.
        const held = [];
        const sources = [Main.overview, Shell.AppSystem.get_default(), AppFavorites.getAppFavorites()];
        for (const source of sources) {
            const connect = source.connect;
            source.connect = (...args) => {
                const id = connect.apply(source, args);
                held.push([source, id]);
                return id;
            };
        }
        try {
            super._init();
        } finally {
            sources.forEach(source => delete source.connect);
        }
        this.connect('destroy', () => held.splice(0).forEach(([source, id]) => source.disconnect(id)));
    }

    /** The Trash after a line, between the apps and Show Apps (Settings → Bar and Dock → Trash). */
    set trash(on) {
        if (on === Boolean(this._trash))
            return;
        if (on) {
            this._trashLine = new St.Widget({style_class: 'dash-separator', y_align: Clutter.ActorAlign.CENTER,
                height: this.iconSize});
            this._trash = new TrashItem();
            this._trash.icon.setIconSize(this.iconSize);
            this._hookUpLabel(this._trash);
            const at = this._dashContainer.get_children().indexOf(this._showAppsIcon);
            this._dashContainer.insert_child_at_index(this._trashLine, at);
            this._dashContainer.insert_child_at_index(this._trash, at + 1);
            this._trash.show(false);
            this.emit('trash-added', this._trash);
        } else {
            this._trash.destroy();
            this._trashLine.destroy();
            this._trash = this._trashLine = null;
        }
    }

    /** Its icons are `size` big (CSS px), or the next smaller of GNOME's sizes with which they all fit in `room`
     * (px across): GNOME's dash picks the largest that fills the overview's foot, Isle's dock is as high as a dock. */
    fit(size, room) {
        this._size = size;
        this._across = room;
        this._adjustIconSize();
    }

    _adjustIconSize() {
        const items = [...this._box.get_children(), this._trash, this._showAppsIcon]
            .filter(item => item?.child?._delegate?.icon && !item.animatingOut);
        // Each icon's room besides the icon itself, and the dock's ends: as the stylesheet sets them.
        const scale = uiScale();
        const fits = across => !(this._across > 0) || (items.length * (across + 10) + 40) * scale <= this._across;
        const size = this._size ? [this._size, 32, 24, 22].find(fits) ?? 16 : this.iconSize;
        const changed = size !== this.iconSize;
        this.iconSize = size;
        for (const item of items) {
            const {icon} = item.child._delegate;
            if (icon.iconSize !== size)
                icon.setIconSize(size);
        }
        this._separator?.set_height(size);
        this._trashLine?.set_height(size);
        if (changed)
            this.emit('icon-size-changed');
    }

    _itemMenuStateChanged(item, opened) {
        super._itemMenuStateChanged(item, opened);
        this.emit('menu-changed', opened);
    }

    _onItemDragBegin() {
        this.emit('drag-changed', true);
        super._onItemDragBegin();
    }

    _endItemDrag() {
        super._endItemDrag();
        this.emit('drag-changed', false);
    }

    /** Its items in the order they stand: the apps, the line between favourites and the rest, the Trash after its
     * line, and Show Apps. */
    get items() {
        return [...this._box.get_children(), ...this._trash ? [this._trashLine, this._trash] : [], this._showAppsIcon];
    }
});

/** The dock's box: hears what the pointer does on what it holds, and is itself never what the pointer is over, so
 * the room round the dock stays the windows'. */
const DockBox = GObject.registerClass(class DockBox extends St.Widget {
    vfunc_pick(context) {
        for (const child of this.get_children())
            child.pick(context);
    }
});

// Isle's dock (Settings → Bar and Dock, off by default): GNOME's own dash, shown on the desktop at the bottom of the
// main display inside a rounded shape of Isle's (black, glass or crystal), its icons growing under the pointer. Not
// with another dock: one of another extension's (dockRules.js `OTHER_DOCKS`) is turned off only once the user agrees,
// and back on when Isle's goes; nor while another extension's panel holds the top bar. GNOME's own dash still shows
// in the overview only while Isle's is off: Isle's stands in for it there too.
export class Dock {
    /** `uuid`: Isle's, to tell it removed from turned off and on (see `destroy`). */
    constructor(settings, uuid) {
        this._settings = settings;
        this._uuid = uuid;
        this._changed = KEYS.map(key => settings.connect(`changed::${key}`, () => this._sync()));
        this._extensions = Main.extensionManager.connect('extension-state-changed', () => this._syncLater());
        this._parented = Main.panel.connect('parent-set', () => this._syncLater());
        this._sync();
    }

    /** Another extension changed state, perhaps in the middle of GNOME turning several off and on: looked at once
     * that is over. */
    _syncLater() {
        this._idle ||= GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
            this._idle = 0;
            this._sync();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** The other docks running now, by uuid. */
    get _others() {
        return Object.keys(OTHER_DOCKS).filter(uuid => Main.extensionManager.lookup(uuid)?.state === ACTIVE);
    }

    /** Why the dock cannot show though it is on: '' when it can. Kept for Settings to say (`dock-blocked`). */
    get _blocked() {
        // Isle's own island holding the bar is no other extension's panel.
        if (this._settings.get_boolean('standalone-island') || barHosted())
            return '';
        return Main.panel.get_parent() === Main.layoutManager.panelBox ? '' : 'panel';
    }

    _sync() {
        const on = this._settings.get_boolean('dock');
        const blocked = this._blocked;
        if (this._settings.get_string('dock-blocked') !== blocked)
            this._settings.set_string('dock-blocked', blocked);
        if (!on) {
            this._ask?.close();
            this._take();
            this._restoreOthers(true);
            return;
        }
        if (blocked) {
            this._take();
            return;
        }
        // Never two docks: another one goes first, and only once the user said so.
        const others = this._others;
        if (others.length) {
            this._take();
            const agreed = this._settings.get_strv('dock-hidden-docks');
            const unasked = others.filter(uuid => !agreed.includes(uuid));
            if (unasked.length)
                this._askAbout(unasked);
            else
                this._disableLater(others);
            return;
        }
        if (!this._actor)
            this._build();
        this._style();
        if (!this._settings.get_boolean('dock-magnify'))
            this._rest();
        this._syncStrut();
        this._followWindows();
        this._followPointer();
        this._decide();
    }

    /** Turns the other docks off once GNOME is done with what it is doing: this may run while it turns Isle on, and
     * turning another extension off there changes the list GNOME is going through. */
    _disableLater(uuids) {
        this._disabling ||= GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
            this._disabling = 0;
            if (!this._gone && this._settings.get_boolean('dock'))
                uuids.forEach(uuid => Main.extensionManager.disableExtension(uuid));
            return GLib.SOURCE_REMOVE;
        });
    }

    /** "Hide Dash to Dock while Isle's dock is on?": Hide turns it off (and back on when Isle's goes); Cancel turns
     * Isle's off. */
    _askAbout(uuids) {
        if (this._ask)
            return;
        const names = uuids.map(uuid => OTHER_DOCKS[uuid]).join(' and ');
        const dialog = new ModalDialog.ModalDialog({destroyOnClose: true});
        dialog.contentLayout.add_child(new Dialog.MessageDialogContent({
            title: `Hide ${names} while Isle’s dock is on?`,
            description: `Only one dock shows at a time. ${names} comes back when Isle’s dock is turned off.`,
        }));
        let answer = false;
        dialog.setButtons([
            {label: 'Cancel', key: Clutter.KEY_Escape, action: () => dialog.close()},
            {label: 'Hide', default: true, action: () => {
                answer = true;
                dialog.close();
            }},
        ]);
        dialog.connect('closed', () => {
            this._ask = null;
            if (this._gone)
                return;
            if (answer) {
                const agreed = this._settings.get_strv('dock-hidden-docks');
                this._settings.set_strv('dock-hidden-docks', [...new Set([...agreed, ...uuids])]);
            } else if (this._settings.get_boolean('dock')) {
                this._settings.set_boolean('dock', false);
                return;
            }
            this._sync();
        });
        this._ask = dialog;
        if (!dialog.open()) {
            // Something else holds the screen (a menu, the lock): asked again when anything changes.
            this._ask = null;
            dialog.destroy();
        }
    }

    /** Turns the docks Isle turned off back on; `forget` also what the user agreed to (Isle's dock was turned off). */
    _restoreOthers(forget) {
        const agreed = this._settings.get_strv('dock-hidden-docks');
        if (!agreed.length)
            return;
        if (forget)
            this._settings.set_strv('dock-hidden-docks', []);
        for (const uuid of agreed) {
            if (Main.extensionManager.lookup(uuid))
                Main.extensionManager.enableExtension(uuid);
        }
    }

    _build() {
        this._signals = [];
        this._dots = new WeakSet();
        // Holds everything, over the whole of what the grown icons may reach, and takes no pointer itself (`DockBox`): only
        // `_hit` (and the dash on it) takes it from windows, and only `_strut` keeps them off the dock. It stays where it is:
        // hidden, the dock slides within `_view`, cut at the screen's edge so nothing shows on a display below.
        this._actor = new DockBox({name: 'isleDock', style_class: 'isle-dock', layout_manager: new Clutter.FixedLayout(),
            reactive: true});
        this._glass = new GlassBackdrop();
        this._labelGlass = new GlassBackdrop();
        this._back = new St.Widget({style_class: 'isle-dock-back'});
        this._hit = new Clutter.Actor({reactive: true});
        this._view = new Clutter.Actor({layout_manager: new Clutter.FixedLayout(), clip_to_allocation: true});
        this._strut = new Clutter.Actor({opacity: 0});
        this._dash = new IsleDash();
        // Its icons grow past it: nothing of GNOME's dash is cut to its box here.
        this._dash.offscreen_redirect = Clutter.OffscreenRedirect.AUTOMATIC_FOR_OPACITY;
        this._dash._box.clip_to_allocation = false;
        for (const child of [this._glass, this._back, this._dash])
            this._view.add_child(child);
        for (const child of [this._hit, this._view, this._labelGlass])
            this._actor.add_child(child);
        // GNOME 50 has no input region to keep out of (Wayland only: the pointer goes to what it is over).
        const out = HAS_INPUT_REGION ? {affectsInputRegion: false} : {};
        Main.layoutManager.addChrome(this._actor, {...out, trackFullscreen: true});
        // The one part that takes the pointer from windows: on X11 (before GNOME 50) only in the input region.
        Main.layoutManager.trackChrome(this._hit, HAS_INPUT_REGION ? {affectsInputRegion: true} : {});
        Main.layoutManager.addChrome(this._strut, {...out, affectsStruts: true, trackFullscreen: true});
        this._over = false;
        // Auto-hide: what it knows (dockRules.js `dockStep`), where across the pointer is on it, the nearest window,
        // and how far down it is (px), on the island's own spring.
        this._mind = DOCK_SHOWN;
        this._at = null;
        this._gap = Infinity;
        this._down = new Spring(0);
        this._slide = new SpringDriver(this._actor, [this._down], () => this._slid());
        this._amount = 0;
        this._pointer = 0;

        const on = (source, name, callback) => this._signals.push([source, source.connect(name, callback)]);
        // Told while the dash is laid out: moved and resized after that layout, not within it.
        on(this._dash, 'notify::width', () => this._placeLater());
        on(this._dash, 'notify::height', () => this._placeLater());
        on(this._dash._box, 'notify::allocation', () => this._applyLater());
        on(this._dash, 'menu-changed', (_dash, open) => this._hold('menu', open));
        on(this._dash, 'drag-changed', (_dash, dragging) => this._hold('drag', dragging));
        on(this._dash._box, 'child-added', (_box, item) => this._adopt(item));
        // Show Apps is the overview's own: Isle's button and GNOME's (hidden, see `_overview`) say the same.
        const theirs = Main.overview.dash.showAppsButton;
        on(this._dash.showAppsButton, 'notify::checked', button => {
            if (Main.overview.visible)
                theirs.checked = button.checked;
            else if (button.checked)
                Main.overview.showApps();
        });
        on(theirs, 'notify::checked', () => {
            this._dash.showAppsButton.checked = theirs.checked;
        });
        on(this._actor, 'captured-event', (_actor, event) => {
            const type = event.type();
            if (type === Clutter.EventType.MOTION || type === Clutter.EventType.ENTER) {
                this._pointer = event.get_coords()[0];
                this._point(true);
            } else if (type === Clutter.EventType.LEAVE) {
                // To something of the dock's own (an icon to the one beside it) is not leaving it.
                const to = event.get_related();
                this._point(Boolean(to) && this._actor.contains(to));
            } else if (type === Clutter.EventType.BUTTON_RELEASE && event.get_button() === Clutter.BUTTON_PRIMARY) {
                this._decide(true);
            }
            return Clutter.EVENT_PROPAGATE;
        });
        // Gone from under the pointer (a window went full screen): nothing tells that the pointer left.
        on(this._actor, 'notify::mapped', () => {
            if (!this._actor.mapped)
                this._point(false);
        });
        // Up as the overview comes, and away again with it, not once it is gone.
        on(Main.overview, 'showing', () => this._decide());
        on(Main.overview, 'hiding', () => this._decide());
        on(global.display, 'in-fullscreen-changed', () => this._decide());
        on(global.stage, 'notify::key-focus', () => this._decide());
        on(Main.overview, 'hidden', () => {
            this._dash.showAppsButton.checked = false;
        });
        on(Main.layoutManager, 'monitors-changed', () => this._fit());
        on(St.ThemeContext.get_for_stage(global.stage), 'notify::scale-factor', () => this._fit());
        this._adopt(this._dash._showAppsIcon);
        on(this._dash, 'trash-added', (_dash, item) => this._adopt(item));
        // A window opened by an app already in the dock changes nothing there: its place is told it all the same.
        on(global.display, 'window-created', () => this._applyLater());
        this._followWindows();
        this._followPointer();
        this._fit();
        this._overview(true);
    }

    _point(over) {
        this._over = over;
        this._grow();
    }

    /** An item of the dash: its label goes above the icon as it is drawn, grown or not. */
    _adopt(item) {
        if (!(item instanceof DashItemContainer) || !item.label)
            return;
        item.showLabel = () => {
            DashItemContainer.prototype.showLabel.call(item);
            this._labelled = item;
            item.label.set_style(this._skin);
            this._placeLabel(item);
        };
        const fade = () => this._actor && this._labelled === item && this._fadeLabelGlass(item.label);
        item.label.connectObject('notify::visible', fade, 'notify::opacity', fade, this._actor);
    }

    /** The glass under an item's name goes as the name does. */
    _fadeLabelGlass(label) {
        if (label.visible) {
            this._labelGlass.opacity = label.opacity;
            return;
        }
        this._labelled = null;
        this._labelGlass.look = null;
    }

    _placeLabel(item) {
        const {label, child} = item;
        if (!label?.visible || !child)
            return;
        const extents = child.get_transformed_extents();
        const x = extents.get_x() + (extents.get_width() - label.width) / 2;
        const offset = label.get_theme_node().get_length('-y-offset');
        const lx = Math.round(Math.min(Math.max(0, x), global.stage.width - label.width));
        const ly = Math.round(extents.get_y() - label.height - offset);
        label.set_position(lx, ly);
        // The name wears the dock's look: over glass, the same glass under it.
        const blur = item === this._labelled ? this._look?.blur : null;
        if (!blur)
            return;
        const {width, height} = label;
        const radius = Math.min(label.get_theme_node().get_border_radius(St.Corner.TOPLEFT), height / 2);
        this._labelGlass.look = blur;
        this._labelGlass.opacity = label.opacity;
        this._labelGlass.set_position(lx - this._actor.x, ly - this._actor.y);
        this._labelGlass.place({stageX: lx, stageY: ly, width, height, left: 0, right: width, radius, crown: radius,
            reach: 0, open: 1});
    }

    /** Gives the dash the room for icons `ICON` big, on the main display. */
    _fit() {
        const monitor = Main.layoutManager.primaryMonitor;
        if (!monitor || !this._actor)
            return;
        this._dash.fit(ICON, monitor.width - 4 * MARGIN * uiScale());
        this._place();
    }

    /** The dock in the middle of the main display's bottom edge, with the room its grown icons take round it. */
    _place() {
        const monitor = Main.layoutManager.primaryMonitor;
        if (!monitor || !this._actor)
            return;
        const [, , width, height] = this._dash.get_preferred_size();
        if (width < 1 || height < 1)
            return;
        const margin = Math.round(MARGIN * uiScale());
        // Above and beside it, as far as the icons can grow.
        const up = Math.ceil(height * 0.6), aside = Math.ceil(height * 1.5);
        this._room = {up, aside, width, height, margin};
        this._overview(true);
        this._actor.set_size(width + 2 * aside, height + up + margin);
        this._actor.set_position(monitor.x + Math.round((monitor.width - width) / 2) - aside,
            monitor.y + monitor.height - height - up - margin);
        this._dash.set_position(aside, up);
        this._view.set_size(this._actor.width, this._actor.height);
        this._rect = {x: monitor.x + Math.round((monitor.width - width) / 2), y: monitor.y + monitor.height - height - margin,
            width, height: height + margin};
        this._syncStrut();
        if (!this._mind.shown) {
            this._down.setTarget(this._rect.height);
            if (!this._slide.running)
                this._down.reset(this._rect.height);
        }
        this._apply();
        this._slid();
        this._findGap();
    }

    /** Windows keep clear of the dock, unless it hides: its room is then theirs. */
    _syncStrut() {
        const rect = this._rect;
        if (!rect)
            return;
        const kept = this._settings.get_string('dock-auto-hide') === 'off';
        this._strut.set_position(rect.x, rect.y);
        this._strut.set_size(kept ? rect.width : 0, kept ? rect.height : 0);
    }

    /** While it hides only under windows, it follows them all: one moved, resized, opened or closed, in front or not. */
    _followWindows() {
        const on = this._settings.get_string('dock-auto-hide') === 'overlap';
        if (on === Boolean(this._windows))
            return;
        const later = () => this._lookLater();
        const follow = window => {
            this._windows.add(window);
            window.connectObject('position-changed', later, 'size-changed', later, 'notify::minimized', later,
                'workspace-changed', later, 'notify::on-all-workspaces', later, 'unmanaged', () => {
                    this._windows.delete(window);
                    window.disconnectObject(this._actor);
                    later();
                }, this._actor);
        };
        if (on) {
            this._windows = new Set();
            global.display.list_all_windows().forEach(follow);
            global.display.connectObject('window-created', (_display, window) => {
                follow(window);
                later();
            }, this._actor);
            global.workspace_manager.connectObject('active-workspace-changed', later, 'showing-desktop-changed', later, this._actor);
        } else {
            for (const source of [global.display, global.workspace_manager, ...this._windows])
                source.disconnectObject(this._actor);
            this._windows = null;
        }
        this._findGap();
    }

    /** Looks again before the next frame, however many windows changed. */
    _lookLater() {
        this._looking ||= global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._looking = 0;
            this._findGap();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** How far the nearest window that shows is from the dock's place. Those kept off every window list are not an app's
     * (the desktop's icons, a helper's), but for dialogs. */
    _findGap() {
        const windows = this._windows && this._rect ? global.workspace_manager.get_active_workspace().list_windows() : [];
        this._gap = Math.min(Infinity, ...windows.filter(window =>
            WINDOW_TYPES.includes(window.get_window_type()) && !window.customJS_ding &&
            (!window.skip_taskbar || window.get_transient_for()) && window.showing_on_its_workspace())
            .map(window => gapBetween(window.get_frame_rect(), this._rect))) / uiScale();
        this._decide();
    }

    /** While it hides, it follows the pointer, which nothing of Isle's takes at the edge: what is under it has every
     * click there. */
    _followPointer(on = this._settings.get_string('dock-auto-hide') !== 'off') {
        if (on === Boolean(this._tracker))
            return;
        const dnd = global.backend.get_dnd();
        if (on) {
            this._tracker = cursorTracker();
            // Before GNOME 50, told only while followed (see `EdgeReveal`).
            this._tracker.track_position?.();
            this._tracker.connectObject('position-invalidated', () => {
                const was = this._at;
                this._at = this._across();
                // Moving about on the dock, or away from it and its edge, changes nothing.
                if ((was === null) !== (this._at === null) || (this._at !== null && !this._mind.shown))
                    this._decide();
            }, this);
            dnd.connectObject('dnd-enter', () => (this._dragging = true), 'dnd-leave', () => (this._dragging = false), this);
        } else {
            this._tracker.disconnectObject(this);
            this._tracker.untrack_position?.();
            dnd.disconnectObject(this);
            this._tracker = this._at = null;
            this._dragging = false;
        }
    }

    /** Where across the screen the pointer is on the dock, with its grown icons and the name over one, or, away, on the
     * screen's edge under it (or what still shows of the dock); else null. */
    _across() {
        const [x, y] = global.get_pointer(), rect = this._rect;
        if (!rect)
            return null;
        const within = box => x >= box.x && x < box.x + box.width && y >= box.y && y < box.y + box.height;
        let on;
        if (this._mind.shown) {
            const {x: ax, y: ay} = this._actor, hit = this._hit;
            on = within({x: ax + hit.x, y: ay + hit.y, width: hit.width, height: hit.height}) ||
                (this._labelled && within(this._labelled.label));
        } else {
            const bottom = rect.y + rect.height;
            const open = Main.layoutManager.monitors.some(({x: left, y: top, width}) =>
                top === bottom && left < rect.x + rect.width && left + width > rect.x);
            const top = Math.min(bottom - Math.round((open ? OPEN_EDGE : EDGE) * uiScale()), rect.y + this._down.value);
            on = within({...rect, y: top, height: bottom - top});
        }
        return on ? x / uiScale() : null;
    }

    /** Comes, goes or waits, as `dockStep` says; `used` as it is clicked. */
    _decide(used = false) {
        if (!this._rect)
            return;
        const was = this._mind.shown, focus = global.stage.key_focus;
        this._mind = dockStep(this._mind, GLib.get_monotonic_time() / 1000, {
            mode: this._settings.get_string('dock-auto-hide'),
            overview: Main.overview.visibleTarget,
            held: Boolean(this._holds?.size || (focus && this._dash.contains(focus))),
            fullscreen: Boolean(Main.layoutManager.primaryMonitor?.inFullscreen),
            busy: Main.modalCount > 0,
            pressed: Boolean(global.get_pointer()[2] & BUTTONS),
            dragging: this._dragging,
            at: this._at,
            used,
            gap: this._gap,
        });
        this._lookAt(this._mind.next);
        if (this._mind.shown !== was)
            this._slideAway(was);
    }

    /** Decides again at `time` (ms), or, for null, once something changes. */
    _lookAt(time) {
        if (this._timer)
            GLib.source_remove(this._timer);
        this._timer = time === null ? 0 : GLib.timeout_add(GLib.PRIORITY_DEFAULT,
            Math.max(1, Math.ceil(time - GLib.get_monotonic_time() / 1000)), () => {
                this._timer = 0;
                this._decide();
                return GLib.SOURCE_REMOVE;
            });
    }

    /** Off the screen's edge, or back, from where it is and as fast as it goes there. */
    _slideAway(away) {
        this._syncHit(this._amount > 0 || this._wanted > 0);
        this._at = this._across();
        this._grow();
        const down = away ? this._rect.height : 0;
        if (this._actor.mapped && St.Settings.get().enable_animations) {
            this._down.setTarget(down);
            this._slide.start();
        } else {
            this._down.reset(down);
            this._slid();
        }
    }

    /** The dock as far down as it is now, and the name over an icon with it. Its glass goes along as it is, not blurred
     * anew on the way. */
    _slid() {
        for (const part of this._view.get_children())
            part.translation_y = this._down.value;
        this._syncGlass();
        if (this._labelled)
            this._placeLabel(this._labelled);
    }

    /** The dash's items where they stand at rest, in the dock's own pixels. */
    _slots() {
        const origin = this._dash.x;
        const slots = [];
        for (const item of this._dash.items) {
            if (!item.visible || item.animatingOut)
                continue;
            const point = item.apply_relative_transform_to_point(this._dash, new Graphene.Point3D());
            const icon = item instanceof DashItemContainer && item.child && !item.child.has_style_class_name?.('placeholder');
            slots.push({item, target: item instanceof DashItemContainer ? item.child : null,
                x: origin + point.x, width: item.width, fixed: !icon});
        }
        return slots;
    }

    /** Something holds the dock as it is (an item's menu is open) or flat (an icon is dragged: GNOME's dash places it
     * by where the icons stand at rest). */
    _hold(what, on) {
        this._holds ??= new Set();
        if (on)
            this._holds.add(what);
        else
            this._holds.delete(what);
        this._grow();
        this._decide();
    }

    /** Grows towards the pointer while it is over the dock, back when it leaves. */
    _grow() {
        if (!this._actor)
            return;
        const holds = this._holds ?? new Set();
        const wanted = this._settings.get_boolean('dock-magnify') && this._mind.shown && !holds.has('drag') &&
            (this._over || holds.has('menu')) ? 1 : 0;
        if (wanted === this._wanted) {
            if (this._amount > 0 && !holds.has('menu'))
                this._apply();
            return;
        }
        this._wanted = wanted;
        this._timeline?.stop();
        const from = this._amount;
        if (from === wanted)
            return;
        // Room for the grown icons taken from windows before they grow, given back once they are back.
        this._syncHit(true);
        const duration = this._actor.mapped && St.Settings.get().enable_animations ? Math.round(GROW_MS * Math.abs(wanted - from)) : 0;
        const done = () => {
            this._timeline = null;
            this._amount = wanted;
            this._apply();
            this._syncHit(wanted > 0);
        };
        if (duration < 1) {
            done();
            return;
        }
        const timeline = new Clutter.Timeline({actor: this._actor, duration});
        timeline.connect('new-frame', () => {
            const t = timeline.get_progress();
            this._amount = from + (wanted - from) * (1 - (1 - t) * (1 - t));
            this._apply();
        });
        timeline.connect('stopped', (_timeline, finished) => finished && done());
        this._timeline = timeline;
        timeline.start();
    }

    /** At rest at once: growing was turned off. */
    _rest() {
        this._timeline?.stop();
        this._timeline = null;
        this._wanted = 0;
        this._amount = 0;
        this._apply();
        this._syncHit(false);
    }

    /** What takes the pointer: the dock's shape, and while its icons are grown all the room they may reach;
     * nothing while it is away. */
    _syncHit(grown) {
        const room = this._room;
        if (!room)
            return;
        if (!this._mind.shown) {
            this._hit.set_size(0, 0);
        } else if (grown) {
            this._hit.set_position(0, 0);
            this._hit.set_size(room.width + 2 * room.aside, room.height + room.up + room.margin);
        } else {
            this._hit.set_position(room.aside, room.up);
            this._hit.set_size(room.width, room.height + room.margin);
        }
    }

    _placeLater() {
        if (this._placing)
            return;
        this._placing = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._placing = 0;
            this._place();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** The dash laid its items out anew (one came or went): placed for the pointer before the next frame, not within
     * that layout. */
    _applyLater() {
        if (this._later)
            return;
        this._later = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._later = 0;
            this._apply();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Every icon at its size and place for the pointer, and the dock's shape round them. */
    _apply() {
        const room = this._room;
        if (!room)
            return;
        const slots = this._slots();
        // Not laid out yet: placed once it is.
        if (slots.some(({x, width}) => !Number.isFinite(x) || !Number.isFinite(width)))
            return;
        const pitch = slots.find(slot => !slot.fixed)?.width ?? 0;
        const result = lifted(slots, this._pointer - this._actor.x, pitch, this._amount);
        const rise = LIFT_UP * uiScale();
        slots.forEach(({item, target}, i) => {
            const {scale, up} = result[i];
            if (target) {
                target.set_pivot_point(0.5, 1);
                target.set_scale(scale, scale);
                const lift = Math.round(rise * up);
                target.translation_y = -lift;
                // The running dot: under its icon, midway between the icon's foot and the dock's, whatever the
                // shell's theme would make of its place; and it stays there as the icon over it rises and grows.
                const dot = target._dot, picture = target.icon?.icon;
                if (dot && picture) {
                    this._watchDot(dot);
                    if (!dot.style)
                        dot.style = `margin: 0; width: ${DOT}px; height: ${DOT}px; border-radius: ${DOT}px;`;
                    const within = (actor, y) => actor.apply_relative_transform_to_point(target,
                        new Graphene.Point3D({x: 0, y})).y;
                    const foot = room.height - item.apply_relative_transform_to_point(this._dash,
                        new Graphene.Point3D()).y - target.allocation.y1;
                    const centre = Math.round((within(picture, picture.height) + foot) / 2);
                    const own = within(dot, dot.height / 2) - dot.translation_y;
                    const down = (lift + (target.height - centre) * (scale - 1)) / scale;
                    dot.set_pivot_point(0.5, 0.5);
                    dot.set_scale(1 / scale, 1 / scale);
                    // Not laid out yet (no place to measure from): left as it is.
                    if (Number.isFinite(own) && Number.isFinite(down))
                        dot.translation_y = centre - own + down;
                }
                this._sharpen(target, this._amount > 0);
            }
            if (item.label?.visible)
                this._placeLabel(item);
        });
        // The dock's own shape never moves: only its icons do, upwards.
        this._shape = {x: room.aside, y: room.up, width: room.width, height: room.height};
        this._back.set_position(room.aside, room.up);
        this._back.set_size(room.width, room.height);
        this._roundBack();
        this._placeGlass();
        this._syncHit(this._amount > 0 || this._wanted > 0);
        if (this._amount === 0)
            this._syncIconGeometry(slots);
    }

    /** GNOME puts a running dot back where the shell's theme has it each time its style is worked out again (its icon
     * pointed at, pressed or focused, its app in front), over the icon's foot here; one of an app just started has no
     * place until it is laid out. Placed again after either. */
    _watchDot(dot) {
        if (this._dots.has(dot))
            return;
        this._dots.add(dot);
        const again = () => this._actor && this._applyLater();
        for (const signal of ['style-changed', 'notify::allocation', 'notify::visible'])
            dot.connect(signal, again);
    }

    /** Tells each app's windows where its icon stands at rest, so they minimize into it and come back out of it, as
     * from GNOME's own docks: with no place told, GNOME shrinks them into the display's top left corner. */
    _syncIconGeometry(slots) {
        for (const {item, target} of slots) {
            const windows = target?.app?.get_windows() ?? [];
            if (!windows.length)
                continue;
            // From where the dock was just put, not from its last layout (`_place` may have moved it since).
            const {x, y} = item.apply_relative_transform_to_point(this._dash, new Graphene.Point3D());
            const rect = new Mtk.Rectangle({x: Math.round(this._actor.x + this._dash.x + x),
                y: Math.round(this._actor.y + this._dash.y + y), width: Math.round(item.width), height: Math.round(item.height)});
            windows.forEach(window => window.set_icon_geometry(rect));
        }
    }

    /** An item's icon drawn from a picture as large as it grows to (`sharp`), in the room it has at rest: grown, it is
     * as crisp as at rest. Back to its own once the dock is at rest. GNOME's dash makes its icons anew at times: each
     * is looked at whenever it is placed. */
    _sharpen(target, sharp) {
        const picture = target.icon?.icon;
        if (!(picture instanceof St.Icon))
            return;
        const size = this._dash.iconSize;
        const large = Math.ceil(size * LIFT_SCALE);
        if (sharp && picture.icon_size !== large) {
            const scale = St.ThemeContext.get_for_stage(global.stage).scale_factor;
            picture.set_size(size * scale, size * scale);
            picture.icon_size = large;
        } else if (!sharp && picture.icon_size === large) {
            picture.icon_size = size;
            picture.set_size(-1, -1);
        }
    }

    /** The glass in the dock's look; out of sight it lets go of the windows behind it. */
    _syncGlass() {
        this._glass.look = this._rect && this._down.value >= this._rect.height ? null : this._look?.blur ?? null;
        this._placeGlass();
    }

    _placeGlass() {
        const shape = this._shape;
        if (!shape || !this._look?.blur)
            return;
        const {x: ax, y: ay} = this._actor;
        const radius = RADIUS * uiScale();
        this._glass.set_position(shape.x, shape.y);
        this._glass.place({stageX: ax + shape.x, stageY: ay + shape.y, width: shape.width, height: shape.height, left: 0,
            right: shape.width, radius, crown: radius, reach: 4 * uiScale(), open: 1});
    }

    /** Its corners no rounder than it is tall and wide: GNOME 46 keeps those it first drew, while the dock was still
     * empty, unless their radius changes with its size, and stretches them into squares. */
    _roundBack() {
        const half = Math.min(this._back.width, this._back.height) / 2 / uiScale();
        this._back.set_style(`${this._backSkin} border-radius: ${Math.min(RADIUS, Math.floor(half))}px;`);
    }

    /** The dock's look (Settings' own, or Blur My Shell's while that is followed). */
    _style() {
        this._dash.trash = this._settings.get_boolean('dock-trash');
        const name = this._settings.get_string('dock-look');
        const own = name === 'color';
        let look = Theme.lookOf(own ? 'glass' : name, own ? 0 : this._settings.get_int('dock-tint'));
        if (own && look.name !== 'followed')
            look = colouredLook(look, this._settings.get_string('dock-color'), this._settings.get_int('dock-opacity'));
        this._look = look;
        const edge = look.edge ?? {color: [1, 1, 1], top: 0.08};
        const fill = look.blur || look.name === 'color' ? rgba(look.fill, look.fill[3]) : '#000000';
        const skin = `background-color: ${fill}; border: 1px solid ${rgba(edge.color ?? [1, 1, 1], edge.top)};`;
        this._backSkin = skin;
        this._roundBack();
        // A pale one (Blur My Shell's, followed, or a light colour of the user's): its signs dark.
        const pale = look.name === 'color' ? look.pale : Theme.followedPale();
        if (pale)
            this._actor.add_style_class_name('isle-dock-pale');
        else
            this._actor.remove_style_class_name('isle-dock-pale');
        // An item's name over it, in the same look.
        this._skin = `${skin} color: ${pale ? '#1c1c1e' : '#ffffff'}; box-shadow: none;`;
        if (!look.blur)
            this._labelGlass.look = null;
        this._syncGlass();
    }

    /** The look changed elsewhere (Blur My Shell's, while followed). */
    refresh() {
        if (this._actor)
            this._style();
    }

    /** In the overview the dock stays as it is on the desktop, in place of GNOME's own dash there (larger, and a
     * second dock): that one is hidden and keeps only the dock's room at the overview's foot. `on` false gives
     * GNOME's back. */
    _overview(on) {
        const theirs = Main.overview.dash;
        if (on) {
            // As it was before, to give back only what Isle changed: another extension (Dash to Panel) may hide it too.
            this._theirs ??= {visible: theirs.visible, height: theirs.natural_height_set ? theirs.height : -1};
            theirs.hide();
            if (this._room)
                theirs.set_height(this._room.height + 2 * this._room.margin);
        } else if (this._theirs) {
            theirs.set_height(this._theirs.height);
            theirs.visible = this._theirs.visible;
            this._theirs = null;
        }
    }

    /** Takes the dock down, leaving nothing of it. */
    _take() {
        if (!this._actor)
            return;
        for (const later of [this._later, this._placing, this._looking].filter(Boolean))
            global.compositor.get_laters().remove(later);
        this._later = this._placing = this._looking = 0;
        this._followPointer(false);
        this._lookAt(null);
        this._slide.destroy();
        this._timeline?.stop();
        this._timeline = null;
        this._signals.splice(0).forEach(([source, id]) => source.disconnect(id));
        // Back to what GNOME does without a dock (or another dock's own, which sets them anew).
        global.display.list_all_windows().forEach(window => window.set_icon_geometry(null));
        this._overview(false);
        Main.layoutManager.untrackChrome(this._hit);
        Main.layoutManager.removeChrome(this._strut);
        Main.layoutManager.removeChrome(this._actor);
        this._glass.look = null;
        this._labelGlass.look = null;
        this._strut.destroy();
        this._actor.destroy();
        this._actor = this._dash = this._glass = this._labelGlass = this._labelled = this._back = this._view = this._hit = this._strut = null;
        this._room = this._rect = this._shape = this._look = null;
        this._holds = this._windows = null;
        this._wanted = 0;
    }

    /** Isle goes. `leaving`: for good (turned off or removed), not for a moment while GNOME reorders its extensions:
     * the docks Isle turned off come back. */
    destroy(leaving) {
        this._gone = true;
        this._ask?.close();
        this._changed.forEach(id => this._settings.disconnect(id));
        Main.extensionManager.disconnect(this._extensions);
        Main.panel.disconnect(this._parented);
        for (const id of [this._idle, this._disabling].filter(Boolean))
            GLib.Source.remove(id);
        this._idle = this._disabling = 0;
        this._take();
        if (leaving) {
            this._restoreOthers(false);
            return;
        }
        // Removed is not told apart from turned off and on: GNOME takes it off its list only after this, and an
        // update loads it again at once. Gone a moment later, it was removed: the docks it turned off come back.
        GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 2, () => {
            if (!Main.extensionManager.lookup(this._uuid))
                this._restoreOthers(false);
            return GLib.SOURCE_REMOVE;
        });
    }
}
