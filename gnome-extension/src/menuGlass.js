// SPDX-License-Identifier: GPL-3.0-or-later

import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {GlassBackdrop} from './glass.js';
import * as Theme from './theme.js';

// The native menu keeps its grid, navigation, overlay and source actor. Draw
// Isle's own GlassBackdrop under it only for the lifetime of the popup.
export class MenuGlass {
    /** `name`: what the menu is named while skinned, for the stylesheet. */
    constructor(menu, controller, name = 'isleQuickMenu') {
        this._menu = menu;
        this._name = name;
        this._controller = controller;
        this._pointer = menu._boxPointer;
        this._closed = menu.connect('menu-closed', () => this.hide());
        this._signals = [];
    }

    show() {
        if (this._active)
            return;
        this._active = true;
        const {actor, box} = this._menu;
        this._previousName = actor.name;
        actor.name = this._name;
        const signal = (obj, key, callback) => this._signals.push([obj, obj.connect(key, callback)]);
        const queue = () => {
            this._queued ||= GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
                this._queued = 0;
                this._place();
                return GLib.SOURCE_REMOVE;
            });
        };
        for (const node of [this._pointer, this._pointer.bin, box])
            for (const change of ['allocation', 'x', 'y', 'mapped'])
                signal(node, 'notify::' + change, queue);
        for (const key of ['glass-tint', 'island-theme'])
            signal(this._controller._settings, 'changed::' + key, queue);
        queue();
    }

    _place() {
        const {actor, box} = this._menu;
        const pointer = this._pointer;
        const tone = Theme.blur();
        if (!tone) {
            this._clear();
            return;
        }
        if (!box.mapped || box.width < 1 || box.height < 1)
            return;
        const p = pointer.get_allocation_box();
        const b = pointer.bin.get_allocation_box();
        const content = box.get_allocation_box();
        const x = p.x1 + b.x1 + content.x1;
        const y = p.y1 + b.y1 + content.y1;
        const [width, height] = content.get_size();
        if (width <= 0 || height <= 0)
            return;
        if (!this._glass) {
            this._glass = new GlassBackdrop();
            // Under the menu's box: within the menu's own actor where that holds the box (Quick Settings), else
            // beside it in what holds the menu (a bar item's menu is its box).
            this._host = pointer === actor ? actor.get_parent() : actor;
            this._host.insert_child_below(this._glass, pointer);
            this._bindings = ['opacity', 'translation-y', 'translation-x', 'scale-x', 'scale-y', 'pivot-point']
                .map(name => pointer.bind_property(name, this._glass, name, GObject.BindingFlags.SYNC_CREATE));
            box.add_style_class_name('isle-menu-glass');
        }
        if (this._glass._tone !== tone)
            this._glass.look = tone;
        const [ax, ay] = this._host.get_transformed_position();
        const scale = St.ThemeContext.get_for_stage(global.stage).scale_factor;
        const radius = box.get_theme_node().get_border_radius(St.Corner.TOPLEFT);
        this._glass.set_position(x, y);
        this._glass.place({stageX: ax + x, stageY: ay + y, width, height, left: 0,
            right: width, radius, crown: radius, reach: 4 * scale, open: 1});
    }

    _clear() {
        if (!this._glass)
            return;
        this._menu.box.remove_style_class_name('isle-menu-glass');
        this._bindings.forEach(binding => binding.unbind());
        this._glass.look = null;
        this._glass.destroy();
        this._glass = null;
    }

    hide() {
        if (!this._active)
            return;
        this._active = false;
        this._signals.splice(0).forEach(([obj, id]) => obj.disconnect(id));
        if (this._queued)
            GLib.Source.remove(this._queued);
        this._queued = 0;
        this._clear();
        if (this._menu.actor.name === this._name)
            this._menu.actor.name = this._previousName;
    }

    destroy() {
        this.hide();
        this._menu.disconnect(this._closed);
    }
}
