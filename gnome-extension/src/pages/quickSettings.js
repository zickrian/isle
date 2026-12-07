// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Quick Settings in the island's own style: a header with the battery (its icon, % and state, none on a desktop, from
// isled's `system` state as the island's status icons show it) and the system buttons (Screenshot, Settings, Lock,
// Power, in the `quick-footer-order` setting's order), then a grid of rounded tiles (a toggle each, lit when it is on)
// and sliders for volume and brightness in one column after the tiles. Every control is GNOME's own toggle or slider, found
// in its Quick Settings menu (compat.js) and left there: the tiles mirror what the toggle says (title, subtitle, icon,
// checked) and click it, the sliders move both ways, so toggles other extensions add show up as tiles too. A tile with
// a menu has a chevron: it opens that menu's own items (Wi-Fi networks, Bluetooth devices, Power Mode) in a detail view
// whose rounded panel fits its menu, and scrolls when it is longer (GNOME's
// toggle menus have no scroll view of their own). The tiles sit two to a row and an opened menu is always GNOME's own
// single-column list. The island is narrower here than on other pages (quickWidthFor), the page grows taller than
// Size's height when its tiles and sliders need it up to a fixed cap, and an open menu has a fixed height of its own
// (detailHeightFor), so the island grows to it and back, however long the list or large the display. For as long as
// the detail is open, the menu's container is hosted in it and goes back to GNOME's overlay when it closes. Where
// GNOME's menu is not as expected, the page is not there and Quick Settings opens as the menu from the pill (see the
// controller's `_openQuickSettings`).

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {batteryIconName, encodeItem, statusLook} from '../barItemRules.js';
import {
    VERTICAL, clickQuickSettingsItem, closeQuickMenu, iconSize, onUiScale, openQuickMenu, px, quickMenuTitle, quickSettingsItems, uiScale,
    reblurMoved,
} from '../compat.js';
import {PAGE_HEIGHT} from '../expanded.js';
import {
    PAGE_TOP, SLIDER_HEIGHT, TILE_HEIGHT, batteryText, classify, closesIsland, detailHeightFor, footerOrder, layoutFor, orderTiles,
    pageHeightFor, quickWidthFor, tileId, tileText,
} from '../quickSettingsRules.js';
import {LOW_BATTERY, Slider, easeTo, icon, iconButton, label} from '../widgets.js';
import {Page} from './page.js';

/** The page's own padding (`.isle-page` in the stylesheet), in CSS px. */
const PAGE_PADDING = 20;
/** How long the grid and the detail view fade into each other, in ms. */
const FADE = 150;

/** An St.Icon showing `actor`'s icon (a gicon, else an icon name), as GNOME's own toggle does. */
function iconFor(actor, size) {
    const widget = new St.Icon({style_class: 'isle-quick-icon', icon_size: iconSize(size)});
    const sync = () => {
        if (actor.gicon)
            widget.gicon = actor.gicon;
        // GNOME's own icon, from the theme: icon() would swap some for Isle's drawings.
        else if (actor.icon_name)
            widget.icon_name = actor.icon_name;
        else
            widget.gicon = null;
    };
    sync();
    return {widget, sync};
}

/** GNOME's menu rows (Wi-Fi networks, Bluetooth devices) leave a row's label at its natural width and at the top: in
 * the detail view each row's first label fills the row and every label is centred down it, so the name sits level
 * with its icon and a check mark ends the row. Only what differs is set, so a second pass changes nothing. */
function tidyRows(actor) {
    for (const child of actor.get_children()) {
        if (child.has_style_class_name?.('popup-menu-item')) {
            const labels = child.get_children().filter(part => part instanceof St.Label);
            if (labels[0] && !labels[0].x_expand)
                labels[0].x_expand = true;
            for (const part of labels) {
                if (part.y_align !== Clutter.ActorAlign.CENTER)
                    part.y_align = Clutter.ActorAlign.CENTER;
            }
        }
        tidyRows(child);
    }
}

export const QuickSettingsPage = GObject.registerClass(
class QuickSettingsPage extends Page {
    /** `height` is the expanded island's page height. */
    _init(daemon, settings, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-quick-page',
            layout_manager: new Clutter.BoxLayout({orientation: Clutter.Orientation.VERTICAL}),
            height,
        });
        this.name = 'quick';
        this._settings = settings;
        /** The height Size gives every page, and the room of the display: what `heightFor` works from. */
        this._base = height;
        this._room = null;
        /** How many tiles and sliders the page was built with: what its height follows. */
        this._counts = {tiles: 0, sliders: 0};
        /** The GNOME menu read from ({menu, grid}) while bound, else null. */
        this._held = null;
        this._released = false;
        /** Connections on GNOME's actors that live as long as the page is bound, and those that live until the next
         * rebuild (one per tile and slider): [actor, id]. */
        this._links = [];
        this._itemLinks = [];
        /** The open detail view's record, or null (see `_openDetail`). */
        this._detail = null;
        /** Set while a slider's value is written to GNOME's slider, so the echo is not written back. */
        this._pushing = false;

        this._gridView = new St.BoxLayout({...VERTICAL, style_class: 'isle-quick-grid', x_expand: true, y_expand: true});
        this._scroll = new St.ScrollView({
            style_class: 'isle-quick-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.EXTERNAL,
            x_expand: true,
            y_expand: true,
        });
        this._content = new St.BoxLayout({...VERTICAL, style_class: 'isle-quick-content'});
        this._scroll.set_child(this._content);
        // The header: the battery at the start (kept from one rebuild to the next), the system buttons at the end.
        const top = new St.BoxLayout({style_class: 'isle-quick-header', x_expand: true});
        this._battery = new St.BoxLayout({style_class: 'isle-quick-battery', y_align: Clutter.ActorAlign.CENTER, visible: false});
        this._batteryIcon = new St.Icon({style_class: 'isle-quick-battery-icon', icon_size: iconSize(16), y_align: Clutter.ActorAlign.CENTER});
        this._batteryPercent = label('', 'isle-quick-battery-percent');
        for (const part of [this._batteryIcon, this._batteryPercent])
            this._battery.add_child(part);
        this._buttons = new St.BoxLayout({style_class: 'isle-quick-header-buttons', x_expand: true, x_align: Clutter.ActorAlign.END});
        top.add_child(this._battery);
        top.add_child(this._buttons);
        this._gridView.add_child(top);
        this._gridView.add_child(this._scroll);
        this.add_child(this._gridView);
        // Shown from the start, so it is there as soon as the page opens, and kept up with isled.
        this._syncBattery();
        this.watch(['system'], () => this._syncBattery());

        // The detail view: a header with the way back, and the menu's items below it in a scroll view on a panel. It wraps the scroll view rather than
        // being it, because the scroll view's edge fade would also fade a background of its own.
        this._detailView = new St.BoxLayout({...VERTICAL, style_class: 'isle-quick-detail', x_expand: true, y_expand: true, visible: false});
        const header = new St.BoxLayout({style_class: 'isle-quick-detail-header'});
        header.add_child(iconButton('go-previous-symbolic', 'isle-button-flat isle-quick-back', () => this._leaveDetail(),
            {size: 16, accessibleName: 'Back'}));
        this._detailTitle = label('', 'isle-quick-detail-title', {x_expand: true});
        this._detailTitle.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        header.add_child(this._detailTitle);
        this._detailScroll = new St.ScrollView({
            style_class: 'isle-quick-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.EXTERNAL,
            x_expand: true,
            y_expand: true,
        });
        // Keep the menu's working rows, but give them Isle's surface and row styles instead of GNOME's popup theme.
        this._detailBody = new St.BoxLayout({...VERTICAL, style_class: 'isle-quick-detail-body'});
        this._detailScroll.set_child(this._detailBody);
        this._detailPanel = new St.Bin({style_class: 'isle-quick-detail-panel', x_expand: true, y_expand: true, child: this._detailScroll});
        this._detailView.add_child(header);
        this._detailView.add_child(this._detailPanel);
        this.add_child(this._detailView);
        // GNOME's toggle menus take no grab here, so Escape is the page's to handle.
        this._detailView.connect('key-press-event', (_actor, event) => {
            if (event.get_key_symbol() !== Clutter.KEY_Escape)
                return Clutter.EVENT_PROPAGATE;
            this._leaveDetail();
            return Clutter.EVENT_STOP;
        });

        // A new display scale changes the sizes the tiles are made at.
        onUiScale(this, () => this._queueRebuild(), {now: false});
        // The header's buttons are put in another order from Settings.
        const footerChanged = settings.connect('changed::quick-footer-order', () => this._queueRebuild());
        const tilesChanged = settings.connect('changed::quick-tile-order', () => this._queueRebuild());
        this.connect('destroy', () => {
            settings.disconnect(footerChanged);
            settings.disconnect(tilesChanged);
            this._publishTiles([]);
            this._released = true;
            this.release();
        });
    }

    /** Whether the page reads GNOME's menu now: it has a tab only then. */
    get held() {
        return Boolean(this._held);
    }

    /** Whether GNOME's menu has what the page needs (it does not on a GNOME that builds it otherwise). */
    get canHold() {
        return this.held || quickSettingsItems(Main.panel.statusArea.quickSettings?.menu) !== null;
    }

    get available() {
        return !this.hidden && this.held;
    }

    /** Whether a menu is open in the detail view now: the island is in use, not left. */
    get menuOpen() {
        return Boolean(this._detail);
    }

    /** Binds to GNOME's toggles, or lets them go. Returns whether the page is bound. */
    hold(wanted) {
        if (wanted)
            this._take();
        else
            this.release();
        return this.held;
    }

    /** Leaves the detail view and closes GNOME's own popup, if either is open, with `params` (see `PopupAnimation`). */
    closeMenu(params) {
        this._leaveDetail();
        const menu = this._held?.menu ?? Main.panel.statusArea.quickSettings?.menu;
        if (menu?.isOpen)
            menu.close(params);
    }

    get _large() {
        return this._base > PAGE_HEIGHT;
    }

    /** The page's width in CSS px between its padding. */
    get _innerWidth() {
        return Math.max(quickWidthFor(this._large), this._islandWidth ?? 0) - 2 * PAGE_PADDING;
    }

    /** The island's real width in CSS px, which the header can make wider than `preferredWidth`: the tiles and sliders
     * are sized to it so they reach the page's right edge. */
    onIslandWidth(width) {
        // Down, not to the nearest: a tile row a fraction wider than the page would push the rows past its right edge.
        const rounded = Math.floor(width);
        if (rounded === this._islandWidth)
            return;
        this._islandWidth = rounded;
        this._queueRebuild();
    }

    /** The island's width on this page: narrower than on the others, as two columns of tiles need no more. */
    get preferredWidth() {
        return px(quickWidthFor(this._large));
    }

    /** The heights the page takes, in CSS px: `grid` holds the header and all its tiles and sliders, and `detail` is the
     * fixed one of an open menu. Both stay within the room of the display (see `pageHeightFor`, `detailHeightFor`). */
    _heights() {
        const base = this._base;
        const room = this._room;
        const large = this._large;
        return {
            grid: pageHeightFor({
                base, room, large, width: this._innerWidth, tileCount: this._counts.tiles, sliderCount: this._counts.sliders,
            }),
            detail: detailHeightFor({base, room, large, menuHeight: this._detailMenuHeight()}),
        };
    }

    _detailMenuHeight() {
        if (!this._detail)
            return 0;
        return this._detail.host.get_preferred_height(-1)[1] / uiScale() + 8;
    }

    get detailContentHeight() {
        return this._detail ? Math.ceil(this._detailMenuHeight() + 32) : this.pageHeight;
    }

    /** The grid's height, or while a menu is open the fixed height of that; `base` is the height Size gives a page. */
    heightFor(base, room) {
        const large = base > PAGE_HEIGHT;
        const widthBefore = this._large;
        this._base = base;
        this._room = room;
        if (large !== widthBefore)
            this.emit('width-changed');
        const {grid, detail} = this._heights();
        return this._detail ? detail : grid;
    }

    onPageHeight(_height) {
        this._queueRebuild();
    }

    onActivate() {
        this._syncBattery();
        this._rebuild();
    }

    /** The header's battery as isled says it is now; hidden with none (a desktop). */
    _syncBattery() {
        const look = statusLook(this.daemon.state?.system, LOW_BATTERY);
        const text = batteryText(look);
        this._battery.visible = Boolean(text);
        if (!text)
            return;
        this._batteryIcon.icon_name = batteryIconName(look.percent, look.plugged, look.low);
        this._batteryPercent.text = text.percent;
        // Red when low, as the island's status icon is.
        for (const part of [this._batteryIcon, this._batteryPercent]) {
            if (look.low)
                part.add_style_class_name('isle-compact-warning');
            else
                part.remove_style_class_name('isle-compact-warning');
        }
    }

    onDeactivate() {
        // A menu left open would be open again at the next visit.
        this._leaveDetail({animate: false});
    }

    _take() {
        if (this._held || this._released)
            return;
        const menu = Main.panel.statusArea.quickSettings?.menu;
        const data = quickSettingsItems(menu);
        if (!data)
            return;
        this._held = {menu, grid: menu._grid};
        // Toggles come and go (a service starts or stops, an extension adds one).
        for (const signal of ['child-added', 'child-removed'])
            this._links.push([menu._grid, menu._grid.connect(signal, () => this._queueRebuild())]);
        this._links.push([menu._grid, menu._grid.connect('destroy', () => this._forget())]);
        this._rebuild();
        this.emit('availability-changed');
    }

    /** Lets go of GNOME's menu: nothing of it was moved, so there is nothing to put back but an open detail view's
     * menu. Safe to call twice, and once the menu is gone. */
    release() {
        this._leaveDetail({animate: false});
        if (!this._held)
            return;
        this._forget();
    }

    /** Nothing bound any more (let go, or gone with its owner): the tab goes. */
    _forget() {
        if (!this._held)
            return;
        this._leaveDetail({animate: false});
        this._held = null;
        this._publishTiles([]);
        this.cancel('rebuild');
        this._unlink(this._links);
        this._unlink(this._itemLinks);
        if (!this._released) {
            this._content.destroy_all_children();
            this._buttons.destroy_all_children();
            this.emit('availability-changed');
        }
    }

    _unlink(links) {
        for (const [actor, id] of links.splice(0)) {
            try {
                actor.disconnect(id);
            } catch (e) {
                // The actor is gone with its handlers.
            }
        }
    }

    /** Calls `callback` when one of `actor`'s `signals` is emitted, until the next rebuild. */
    _watch(actor, signals, callback) {
        for (const signal of signals)
            this._itemLinks.push([actor, actor.connect(signal, callback)]);
    }

    _queueRebuild() {
        if (this._held)
            this.later('rebuild', 30, () => this._rebuild(), {keep: true});
    }

    /** Builds the tiles, sliders and header buttons again from GNOME's items as they are now. */
    _rebuild() {
        if (!this._held)
            return;
        this.cancel('rebuild');
        const data = quickSettingsItems(this._held.menu);
        if (!data) {
            this._forget();
            return;
        }
        this._unlink(this._itemLinks);
        this._content.destroy_all_children();
        this._buttons.destroy_all_children();

        const {tiles: found, sliders} = classify(data.items);
        const taken = [];
        for (const tile of found) {
            tile.id = tileId(tile, taken);
            taken.push(tile.id);
        }
        // Settings lists them in GNOME's order and sets the order itself, so the list is made before the order is.
        this._publishTiles(found.map(tile => encodeItem(tile.id, quickMenuTitle(tile.actor) || tile.id)));
        const tiles = orderTiles(found, this._settings.get_strv('quick-tile-order'));
        this._counts = {tiles: tiles.length, sliders: sliders.length};
        // Another number of tiles or sliders is another height: the island is told, and laid out at what it will be.
        const heights = this._heights();
        if ((this._detail ? heights.detail : heights.grid) !== this.pageHeight)
            this.emit('height-wanted');
        const layout = layoutFor({
            width: this._innerWidth, height: heights.grid - PAGE_TOP, tileCount: tiles.length, sliderCount: sliders.length,
        });
        this._scroll.vscrollbar_policy = layout.scrolls ? St.PolicyType.EXTERNAL : St.PolicyType.NEVER;

        for (let start = 0; start < tiles.length; start += layout.columns) {
            const row = new St.BoxLayout({style_class: 'isle-quick-row'});
            for (const tile of tiles.slice(start, start + layout.columns))
                row.add_child(this._tile(tile, layout.tileWidth));
            this._content.add_child(row);
        }
        // Two sliders to a row, each half the width; a lone last one spans the row.
        for (const indices of layout.sliderRows) {
            const row = new St.BoxLayout({style_class: 'isle-quick-slider-row', x_expand: true});
            for (const index of indices) {
                const slider = this._slider(sliders[index]);
                if (indices.length > 1)
                    slider.width = px(layout.sliderWidth);
                else
                    slider.x_expand = true;
                row.add_child(slider);
            }
            this._content.add_child(row);
        }
        this._buildButtons(footerOrder(data.buttons, this._settings.get_strv('quick-footer-order')));

        // Items that show or hide, or gain a menu, change what is built.
        for (const item of data.items) {
            if (item.kind !== 'other')
                this._watch(item.actor, ['notify::visible', 'notify::menu-enabled'], () => this._queueRebuild());
        }
        for (const button of data.buttons)
            this._watch(button.actor, ['notify::visible'], () => this._queueRebuild());

        // Its menu's toggle is gone or hidden: nothing to show the menu of.
        if (this._detail && !data.items.some(item => item.actor === this._detail.actor && item.visible) &&
            !data.buttons.some(button => button.actor === this._detail.actor && button.visible))
            this._leaveDetail();
        this.markCold();
    }

    /** Tells Settings (a separate process) which tiles there are, to list them with arrows; only when it changed. */
    _publishTiles(tiles) {
        if (tiles.join('\n') !== this._settings.get_strv('quick-tiles').join('\n'))
            this._settings.set_strv('quick-tiles', tiles);
    }

    /** A tile mirroring `item.actor`, a QuickToggle or QuickMenuToggle. */
    _tile(item, width) {
        const toggle = item.actor;
        // Its width is only what it would like: in a page a little narrower than reckoned, the row shrinks its tiles
        // rather than growing past the scroll view's edge, which would push every row (the sliders' ends too) under its clip.
        // A natural width with no minimum of its own: content wanting more than it would make the minimum exceed the
        // natural width, which GNOME 51's layout aborts the shell over.
        const tile = new St.BoxLayout({style_class: 'isle-quick-tile', min_width: 0, natural_width: px(width), height: px(TILE_HEIGHT)});
        const main = new St.Button({
            style_class: 'isle-quick-tile-main',
            can_focus: true,
            x_expand: true,
            y_expand: true,
            x_align: Clutter.ActorAlign.FILL,
        });
        // Filling the button, so the icon starts at the tile's padding whatever the length of its text.
        const body = new St.BoxLayout({style_class: 'isle-quick-tile-body', x_expand: true, x_align: Clutter.ActorAlign.FILL});
        // Every tile's icon is the same size, so each starts at the tile's padding and is centred down it.
        const {widget: symbol, sync: syncIcon} = iconFor(toggle, 18);
        symbol.y_align = Clutter.ActorAlign.CENTER;
        const texts = new St.BoxLayout({...VERTICAL, style_class: 'isle-quick-tile-texts', x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        const title = label('', 'isle-quick-tile-title');
        const subtitle = label('', 'isle-quick-tile-subtitle');
        for (const text of [title, subtitle])
            text.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        texts.add_child(title);
        texts.add_child(subtitle);
        body.add_child(symbol);
        body.add_child(texts);
        main.set_child(body);
        tile.add_child(main);

        const sync = () => {
            const text = tileText({title: toggle.title, subtitle: toggle.subtitle, checked: toggle.checked});
            title.text = text.title;
            subtitle.text = text.subtitle;
            subtitle.visible = Boolean(text.subtitle);
            if (toggle.checked)
                tile.add_style_pseudo_class('checked');
            else
                tile.remove_style_pseudo_class('checked');
            main.accessible_name = text.title;
            main.reactive = toggle.reactive;
        };
        sync();
        this._watch(toggle, ['notify::title', 'notify::subtitle', 'notify::checked', 'notify::reactive'], sync);
        this._watch(toggle, ['notify::icon-name', 'notify::gicon'], syncIcon);
        main.connect('clicked', () => clickQuickSettingsItem(toggle));

        if (item.kind === 'menu-toggle' && toggle.menu) {
            const chevron = new St.Button({
                style_class: 'isle-quick-tile-chevron',
                can_focus: true,
                y_expand: true,
                child: new St.Icon({gicon: icon('go-next-symbolic'), icon_size: iconSize(14)}),
                accessible_name: toggle.menu_button_accessible_name ?? '',
            });
            const syncMenu = () => {
                chevron.visible = Boolean(toggle.menu_enabled && toggle.menu?.actor?.get_parent());
            };
            syncMenu();
            this._watch(toggle, ['notify::menu-enabled'], syncMenu);
            chevron.connect('clicked', () => this._openDetail(toggle, 'menu'));
            tile.add_child(chevron);
        }
        return tile;
    }

    /** A row mirroring `item.actor`, a QuickSlider: its icon (a button), the slider, and a chevron to its menu. */
    _slider(item) {
        const source = item.actor;
        const gnome = source.slider;
        const row = new St.BoxLayout({style_class: 'isle-quick-slider', height: px(SLIDER_HEIGHT)});
        const {widget: symbol, sync: syncIcon} = iconFor(source, 16);
        const button = new St.Button({
            style_class: 'isle-quick-slider-icon',
            can_focus: true,
            y_align: Clutter.ActorAlign.CENTER,
            child: symbol,
            accessible_name: source.icon_label ?? '',
        });
        const syncButton = () => {
            button.reactive = Boolean(source.icon_reactive);
        };
        syncButton();
        this._watch(source, ['notify::icon-reactive'], syncButton);
        this._watch(source, ['notify::icon-name', 'notify::gicon'], syncIcon);
        button.connect('clicked', () => source.emit('icon-clicked'));
        row.add_child(button);

        const slider = new Slider({scrollStep: 0.05});
        slider.value = gnome?.value ?? 0;
        if (gnome) {
            // GNOME's slider plays its feedback sound unless it is told a drag is going on (drag-begin to drag-end).
            let dragging = false;
            const endDrag = () => {
                if (!dragging)
                    return;
                dragging = false;
                try {
                    gnome.emit('drag-end');
                } catch (e) {
                    // GNOME's slider is gone.
                }
            };
            slider.connect('released', endDrag);
            slider.connect('destroy', endDrag);
            this._watch(gnome, ['notify::value'], () => {
                if (!this._pushing)
                    slider.value = gnome.value;
            });
            slider.connect('value-changed', (_slider, value) => {
                // Past full (volume boosted in Settings) the slider stays full: its end leaves the boost be.
                if (value >= 1 && gnome.value > 1)
                    return;
                if (!dragging) {
                    dragging = true;
                    gnome.emit('drag-begin');
                }
                this._pushing = true;
                try {
                    gnome.value = value;
                } finally {
                    this._pushing = false;
                }
            });
        }
        row.add_child(slider);

        if (source.menu) {
            const chevron = new St.Button({
                style_class: 'isle-quick-tile-chevron',
                can_focus: true,
                child: new St.Icon({gicon: icon('go-next-symbolic'), icon_size: iconSize(14)}),
            });
            const syncMenu = () => {
                chevron.visible = Boolean(source.menu_enabled && source.menu?.actor?.get_parent());
            };
            syncMenu();
            this._watch(source, ['notify::menu-enabled'], syncMenu);
            chevron.connect('clicked', () => this._openDetail(source, 'menu'));
            row.add_child(chevron);
        }
        return row;
    }

    /** The header's buttons: Settings, Lock and the rest of the system row's buttons, forwarded to GNOME's own. Those
     * without a menu close the island once clicked, as they close GNOME's menu; Power opens its menu in the detail view. */
    _buildButtons(buttons) {
        for (const {actor, role, hasMenu} of buttons) {
            const {widget: symbol, sync} = iconFor(actor.child instanceof St.Icon ? actor.child : actor, 16);
            // The Settings button shows the app's icon through its child: mirrored from there.
            if (actor.child instanceof St.Icon) {
                const child = actor.child;
                const mirror = () => {
                    symbol.gicon = child.gicon ?? null;
                };
                mirror();
                this._watch(child, ['notify::gicon'], mirror);
            } else {
                this._watch(actor, ['notify::icon-name', 'notify::gicon'], sync);
            }
            const button = new St.Button({
                style_class: `isle-quick-header-button isle-quick-header-${role}`,
                can_focus: true,
                child: symbol,
                y_align: Clutter.ActorAlign.CENTER,
                accessible_name: actor.accessible_name ?? '',
            });
            button.connect('clicked', () => {
                if (hasMenu) {
                    this._openDetail(actor, role);
                    return;
                }
                clickQuickSettingsItem(actor);
                this.emit('request-close');
            });
            this._buttons.add_child(button);
        }
    }

    /** Shows `actor`'s menu in the detail view: GNOME's menu container moves into the page's scroll view while open,
     * opened as GNOME opens it (its owner fills it then: Wi-Fi scans, Bluetooth lists), and goes back to the overlay
     * it came from when the detail closes. */
    _openDetail(actor, role) {
        const menu = actor.menu;
        const host = menu?.actor;
        const parent = host?.get_parent();
        if (this._detail || !menu || !parent || menu.isOpen) {
            if (!this._detail)
                console.warn('Isle: a Quick Settings menu cannot be shown here (it is open elsewhere or has no container)');
            return;
        }
        const header = menu._header;
        const record = {
            actor, menu, host, parent, role, header,
            index: parent.get_children().indexOf(host),
            // The container is placed against its toggle in the overlay: held still while it is here.
            constraints: host.get_constraints().filter(constraint => constraint.enabled),
            headerShown: Boolean(header?.visible),
            ids: [],
        };
        for (const signal of ['child-added', 'child-removed'])
            record.ids.push([host, host.connect(signal, () => this.emit('height-wanted'))]);
        record.constraints.forEach(constraint => (constraint.enabled = false));
        parent.remove_child(host);
        this._detailBody.add_child(host);
        reblurMoved(host);
        // Rows come later too (a Wi-Fi scan): each change in the menu lays it out again, and they are tidied then.
        tidyRows(host);
        if (GObject.signal_lookup('queue-relayout', Clutter.Actor)) {
            // A list growing inside it (Wi-Fi's All Networks opened) takes the page taller, up to its cap, then scrolls.
            record.ids.push([host, host.connect('queue-relayout', () => this.later('tidy', 0, () => {
                if (!this._detail)
                    return;
                tidyRows(this._detail.host);
                const height = Math.round(this._detailMenuHeight());
                if (height !== this._detail.menuHeight) {
                    this._detail.menuHeight = height;
                    this.emit('height-wanted');
                }
            }))]);
        }
        // The page's own header names the menu.
        header?.hide();
        this._detailTitle.text = quickMenuTitle(actor);
        this._detail = record;
        // Closed from inside (an item chosen, Escape, a click elsewhere): back to the tiles.
        record.ids.push([menu, menu.connect('open-state-changed', (_menu, open) => {
            if (!open)
                this._leaveDetail({close: false});
        })]);
        // The power menu's actions leave the session or lock the screen.
        record.ids.push([menu, menu.connect('activate', () => {
            if (closesIsland(role))
                this.emit('request-close');
        })]);
        try {
            openQuickMenu(menu);
        } catch (e) {
            console.warn(`Isle: could not open a Quick Settings menu: ${e.message}`);
        }
        // Opened with no animation, it still sets the container's height and its items' opacity on the way: here they are
        // made whole at once.
        host.height = -1;
        menu.box.opacity = 255;
        host.show();
        // Keep the menu panel at its natural height; the scroll view can then size its viewport to the page,
        // instead of stretching the inner container and clipping GNOME's menu rows inside it.
        this._detailPanel.y_expand = false;
        this._detailScroll.vadjustment.value = 0;
        this._gridView.hide();
        this._detailView.opacity = 0;
        this._detailView.show();
        this._detailView.grab_key_focus();
        easeTo(this._detailView, {opacity: 255}, FADE);
        this.emit('height-wanted');
    }

    /** Back from the detail view to the tiles, the menu closed (unless `close` is false: it closed itself) and its
     * container where it was. */
    _leaveDetail({close = true, animate = true} = {}) {
        const detail = this._detail;
        if (!detail)
            return;
        this._detail = null;
        this._unlink(detail.ids);
        try {
            if (close && detail.menu.isOpen)
                closeQuickMenu(detail.menu);
        } catch (e) {
            console.warn(`Isle: could not close a Quick Settings menu: ${e.message}`);
        }
        try {
            detail.header?.[detail.headerShown ? 'show' : 'hide']();
            detail.host.get_parent()?.remove_child(detail.host);
            detail.constraints.forEach(constraint => (constraint.enabled = true));
            detail.parent.insert_child_at_index(detail.host, Math.min(detail.index, detail.parent.get_n_children()));
            reblurMoved(detail.host);
            if (!detail.menu.isOpen)
                detail.host.hide();
        } catch (e) {
            console.warn(`Isle: could not put a Quick Settings menu back: ${e.message}`);
        }
        this._detailView.hide();
        this._detailPanel.y_expand = true;
        this._gridView.show();
        // Back to the height of the grid.
        if (!this._released)
            this.emit('height-wanted');
        if (animate && !this._released) {
            this._gridView.opacity = 0;
            easeTo(this._gridView, {opacity: 255}, FADE);
        } else {
            this._gridView.opacity = 255;
        }
        this._queueRebuild();
    }
});
