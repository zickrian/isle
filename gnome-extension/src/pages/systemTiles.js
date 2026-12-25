// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {iconSize, px} from '../compat.js';
import * as Palette from '../palette.js';
import {loadLevel, meterDuration, temperatureLevel} from '../systemMonitor.js';
import {TILES, diskLevel, shownTiles, tileParts, tilePlaces} from '../systemTileRules.js';
import * as Theme from '../theme.js';
import {Ring, icon, label} from '../widgets.js';

/** Between two tiles (CSS px), as between any card's rows. */
const TILE_GAP = 6;
/** The icon in a tile's ring (CSS px), on Standard and Large. */
const ICON = {standard: 13, large: 16};
/** Between the name and the temperature on one line, and from there to the tile's side, at least (CSS px). */
const LEAST_GAP = 2;
/** How far down a line of text its baseline is (the font's own share), to line up two sizes. */
const BASELINE = 0.8;
/** The ring's colour by its level (systemMonitor.js `loadLevel`), the meters' amber and red. */
const COLORS = {calm: Palette.WHITE, warm: Palette.YELLOW, hot: Palette.RED};
/** A smaller step of the ring (share) is not worth a glide's frames: about two pixels of its line. */
const LEAST_GLIDE = 0.03;

// One metric's tile: its icon in a ring as long as its share, and beside it the name over the figure, the processor's
// with its temperature at the right (see `tileParts`).
const Tile = GObject.registerClass(
class Tile extends St.Widget {
    _init(name, title) {
        super._init({style_class: 'isle-home-tile', accessible_name: title});
        this._title = title;
        this._levelOf = name === 'disk' ? diskLevel : loadLevel;
        this._share = 0;
        this._large = false;
        this._icon = new St.Icon({gicon: icon(`isle-${name}`), icon_size: iconSize(ICON.standard)});
        this._ring = new Ring({size: 0, lineWidth: 2.5, child: this._icon});
        // As large as the tile lays it out, not a size of its own.
        this._ring.y_align = Clutter.ActorAlign.FILL;
        // The colour follows the ring as it glides across a threshold, not the share it is heading for.
        this._ring.connect('notify::progress', () => this.syncTheme());
        this._name = label(title, 'isle-home-tile-name');
        this._name.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        this._figure = label('—', 'isle-home-tile-figure');
        this._heat = label('', 'isle-home-tile-name');
        this._heatLevel = null;
        for (const child of [this._ring, this._name, this._figure, this._heat])
            this.add_child(child);
    }

    /** The theme changed (the island asks, see its `refreshTheme`): the ring takes that look's amber or red. */
    syncTheme() {
        this._ring.color = Theme.semantic(COLORS[this._levelOf(this._ring.progress)]);
    }

    resize(large) {
        if (large === this._large)
            return;
        this._large = large;
        this._icon.icon_size = iconSize(large ? ICON.large : ICON.standard);
        this.queue_relayout();
    }

    /** Shows `share` (0..1) as `text`, and the temperature (`degrees`, °C) where there is one. */
    update({share, text, degrees = null}) {
        this._glide(share);
        this._figure.text = text;
        this._heat.text = degrees === null ? '' : `${degrees}°`;
        const level = degrees === null ? null : temperatureLevel(degrees);
        if (level !== this._heatLevel) {
            if (this._heatLevel)
                this._heat.remove_style_class_name(this._heatLevel);
            this._heatLevel = level;
            if (level)
                this._heat.add_style_class_name(level);
        }
        this.accessible_name = `${this._title} ${text}${degrees === null ? '' : `, ${degrees} °C`}`;
    }

    vfunc_allocate(box) {
        this.set_allocation(box);
        const [width, height] = box.get_size();
        const parts = tileParts(width / px(1), this._large);
        const place = (child, x, y, childWidth, childHeight) =>
            child.allocate(Clutter.ActorBox.new(x, y, x + childWidth, y + childHeight));
        const inset = Math.round(px(parts.x));
        const ring = Math.round(px(parts.ring));
        place(this._ring, inset, Math.round((height - ring) / 2), ring, ring);

        const [[nameWidth, nameHeight], [figureWidth, figureHeight], [heatWidth, heatHeight]] =
            [this._name, this._figure, this._heat].map(text => text.get_preferred_size().slice(2));
        const x = Math.round(px(parts.words));
        const top = Math.round((height - nameHeight - figureHeight) / 2);
        const line = top + nameHeight;
        place(this._name, x, top, Math.min(nameWidth, width - x), nameHeight);
        place(this._figure, x, line, figureWidth, figureHeight);
        // As far from the right side as the ring is from the left one, less where the name needs it.
        const right = width - inset - heatWidth;
        const after = x + nameWidth + px(LEAST_GAP);
        // Three digits in the tightest tile leave the name no room: the icon says whose they are.
        const yields = !parts.beside && this._heat.text !== '' && after + heatWidth > width - px(LEAST_GAP);
        this._name.opacity = yields ? 0 : 255;
        if (parts.beside)
            place(this._heat, right, line + Math.round((figureHeight - heatHeight) * BASELINE), heatWidth, heatHeight);
        else
            place(this._heat, yields ? x : Math.round(Math.max(right, after)), top, heatWidth, heatHeight);
    }

    _glide(share) {
        if (share === this._share)
            return;
        this._share = share;
        const from = this._ring.progress;
        this._ring.remove_transition('progress');
        if (this.mapped && Math.abs(share - from) >= LEAST_GLIDE)
            this._ring.ease_property('progress', share, {duration: meterDuration(from, share), mode: Clutter.AnimationMode.EASE_OUT_QUAD});
        else
            this._ring.progress = share;
    }
});

/** Home's System card as tiles, two by two: a metric this computer has no reading of has none, the others closing up
 * (see `tilePlaces`). */
export const SystemTiles = GObject.registerClass(
class SystemTiles extends St.Widget {
    _init() {
        super._init({x_expand: true, y_expand: true});
        this._tiles = new Map(TILES.map(([name, title]) => [name, new Tile(name, title)]));
        for (const tile of this._tiles.values())
            this.add_child(tile);
        this._shown = [];
    }

    /** Shows `readings` (each metric's as `SystemPage.reading` gives it) at the island's size; returns whether there is
     * a tile to show. */
    update(readings, large) {
        const shown = shownTiles(readings);
        for (const [name, tile] of this._tiles) {
            tile.visible = shown.includes(name);
            tile.resize(large);
            if (tile.visible)
                tile.update(readings[name]);
        }
        if (shown.join() !== this._shown.join()) {
            this._shown = shown;
            this.queue_relayout();
        }
        return shown.length > 0;
    }

    vfunc_get_preferred_width(_forHeight) {
        return [0, 0];
    }

    vfunc_get_preferred_height(_forWidth) {
        return [0, 0];
    }

    vfunc_allocate(box) {
        this.set_allocation(box);
        const [width, height] = box.get_size();
        const places = tilePlaces(this._shown.length, {width: Math.floor(width), height: Math.floor(height), gap: Math.round(px(TILE_GAP))});
        this._shown.forEach((name, at) => {
            const place = places[at];
            this._tiles.get(name).allocate(Clutter.ActorBox.new(place.x, place.y, place.x + place.width, place.y + place.height));
        });
    }
});
