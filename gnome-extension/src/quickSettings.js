// SPDX-License-Identifier: GPL-3.0-or-later

import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {PopupAnimation} from 'resource:///org/gnome/shell/ui/boxpointer.js';
import {MenuGlass} from './menuGlass.js';

const OPEN_SETTLE_MS = 320;

export class QuickSettingsLink {
    constructor(controller) {
        this._controller = controller;
        this._expanded = controller._expanded;
        this._menu = Main.panel.statusArea.quickSettings.menu;
        this._skin = new MenuGlass(this._menu, controller);
        this._pending = 0;
        this._button = this._expanded.quickSettingsButton;
        this._requested = this._expanded.connect('quick-settings-requested', () => this.toggle());

        this._stockToggle = Main.panel.toggleQuickSettings;
        this._toggle = () => this.toggle();
        Main.panel.toggleQuickSettings = this._toggle;

        this._menuChanged = this._menu.connect('open-state-changed', (_menu, open) => {
            if (!open && this._source)
                this._closed();
        });
        this._buttonMapped = this._button.connect('notify::mapped', () => {
            if (!this._button.mapped && this._source)
                this._menu.close(PopupAnimation.NONE);
        });
        this._viewDestroyed = this._expanded.connect('destroy', () => this.destroy());
    }

    get held() {
        return Boolean(this._pending || this._source);
    }

    toggle() {
        if (this._menu.isOpen) {
            this._menu.close(PopupAnimation.FULL);
            return;
        }
        if (this._pending) {
            this._cancelOpen();
            return;
        }
        if (!this._controller._island.mapped) {
            this._stockToggle?.call(Main.panel);
            return;
        }
        if (this._button.mapped && this._controller._presentation === 'expanded') {
            this._open();
            return;
        }

        this._controller.expand();
        this._pending = GLib.timeout_add(GLib.PRIORITY_DEFAULT, OPEN_SETTLE_MS, () => {
            this._pending = 0;
            if (this._button.mapped && this._controller._presentation === 'expanded')
                this._open();
            return GLib.SOURCE_REMOVE;
        });
    }

    _open() {
        // The button it hangs from is out of sight while the bar is over the header.
        this._controller._hideBarOver();
        // GNOME owns the original grid and its flyouts, sliders and actions.
        // Only the menu's anchor and return focus move to the island.
        this._controller._setKeyboard(false);
        this._source = this._menu.sourceActor;
        this._focus = this._menu.focusActor;
        this._menu.sourceActor = this._menu.focusActor = this._button;
        // A mapped header may precede the first allocation of the bottom of the page.
        // Resolve that pending layout before BoxPointer reads its stage coordinates.
        this._expanded.menuAnchor.get_allocation_box();
        this._skin.show();
        this._menu.open(PopupAnimation.FULL);
        if (!this._menu.isOpen) {
            this._skin.hide();
            this._closed();
            return;
        }

        this._menu._boxPointer.setPosition(this._expanded.menuAnchor, 0.5);
        this._button.add_style_pseudo_class('active');
        this._menu.actor.navigate_focus(null, St.DirectionType.TAB_FORWARD, false);
    }

    _closed() {
        this._menu.sourceActor = this._source;
        this._menu.focusActor = this._focus;
        this._source = this._focus = null;
        this._button.remove_style_pseudo_class('active');
        if (!this._controller._destroying) {
            this._controller._island.syncHover();
            this._controller._onHoverChanged();
        }
    }

    _cancelOpen() {
        if (this._pending)
            GLib.Source.remove(this._pending);
        this._pending = 0;
    }

    destroy() {
        if (!this._controller)
            return;

        this._cancelOpen();
        if (this._source) {
            this._menu.close(PopupAnimation.NONE);
            if (this._source)
                this._closed();
        }
        this._skin.destroy();
        this._menu.disconnect(this._menuChanged);
        this._expanded.disconnect(this._viewDestroyed);
        this._expanded.disconnect(this._requested);
        this._button.disconnect(this._buttonMapped);
        if (Main.panel.toggleQuickSettings === this._toggle)
            Main.panel.toggleQuickSettings = this._stockToggle;
        this._controller = null;
    }
}
