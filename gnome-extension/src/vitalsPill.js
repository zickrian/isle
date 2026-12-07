// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Vitals' values on a closed island: each an icon and a short number, in the warning colour while over its limit.
// The center pill can show a compact subset; an outer island can show every reading. The watcher (vitals.js) provides
// the values and thresholds; this only draws them.
// Signals: `entries-changed` (what shows changed, so the pill's width did).

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {iconSize} from './compat.js';
import {slotText} from './vitalsRules.js';
import {label} from './widgets.js';

/** The icon size, in CSS pixels. */
const ICON_SIZE = 14;

/** How long a value takes to fade in, as the alerts' own do (ms). */
const FADE_MS = 220;

export const VitalsPill = GObject.registerClass({
    Signals: {'entries-changed': {}},
}, class VitalsPill extends St.Button {
    _init(vitals, showAll = false) {
        super._init({
            style_class: 'isle-vitals',
            accessible_name: 'Vitals',
            y_align: Clutter.ActorAlign.CENTER,
            visible: false,
        });
        this._vitals = vitals;
        this._showAll = showAll;
        /** Whether the pill has room for it: the crowded pill gives it up first (`crowdedStatus`). */
        this._keep = true;
        this._row = new St.BoxLayout({style_class: 'isle-vitals-row', y_align: Clutter.ActorAlign.CENTER});
        this.child = this._row;
        this._signature = '';
        this._changed = vitals.connect('changed', () => this.sync());
        this.connect('destroy', () => {
            // The service may be destroyed first, which drops its handlers: its id may be gone already.
            try {
                vitals.disconnect(this._changed);
            } catch {
                // Already gone with the service's own.
            }
            this._changed = 0;
        });
        this.sync();
    }

    /** Whether a click opens the Bar tab: the island's own does, the copies on other displays only show. */
    set clickable(clickable) {
        this.set({reactive: clickable, can_focus: clickable, track_hover: clickable});
    }

    /** Whether the pill leaves room for the values; false hides them though there are some. */
    set keep(keep) {
        this._keep = keep;
        this.visible = keep && this._entries.length > 0;
    }

    get _entries() {
        return this._showAll ? this._vitals.allEntries : this._vitals.entries;
    }

    /** Whether the watcher has any values to show, whatever the room. */
    get hasValues() {
        return this._entries.length > 0;
    }

    /** The values and their gap, in stage pixels, as they show with room (0 with none). */
    get fullWidth() {
        if (!this.get_stage() || !this._entries.length)
            return 0;
        return Math.ceil(this.get_preferred_width(-1)[1]);
    }

    /** Draws the watcher's values: rebuilt when which show or in what colour changes, the text only updated otherwise. */
    sync() {
        const entries = this._entries;
        const signature = entries.map(entry => `${entry.key}:${entry.over}`).join('|');
        if (signature !== this._signature) {
            const was = this._signature;
            this._signature = signature;
            this._row.destroy_all_children();
            this._texts = entries.map(entry => this._add(entry));
            this._appear(!was && Boolean(signature));
        } else {
            entries.forEach((entry, at) => (this._texts[at].text = entry.text));
        }
        entries.forEach((entry, at) => this._fix(this._texts[at], entry.text));
        this.visible = this._keep && entries.length > 0;
        this.emit('entries-changed');
    }

    /** Holds the label at the width of its widest form (`slotText`: three digits and its unit, or more digits when the
     * value has them) and never narrower than it has been, so the pill keeps its width as the numbers change. */
    _fix(text, value) {
        if (!text.get_stage())
            return;
        // Read intrinsic text widths: after a previous call, set_width() makes the actor report its fixed slot as
        // its preferred width, which would otherwise add the safety margin again on every sensor refresh.
        text.set_width(-1);
        const width = shown => {
            text.text = shown;
            return Math.ceil(text.get_preferred_width(-1)[1]);
        };
        // ClutterText's preferred width can sit just inside the painted edges of degree symbols and some themed
        // fonts. Leave a small guard so neighbouring icons cannot cover the last glyph in a reading.
        const wanted = Math.max(width(slotText(value)), width(value)) + 4;
        const slot = Math.max(wanted, text._isleSlot ?? 0);
        text.text = value;
        if (slot !== text._isleSlot) {
            text._isleSlot = slot;
            // Its width fixed, minimum and natural both: a minimum over the natural width is fatal to GNOME 51's layout.
            text.set_width(slot);
        }
    }

    /** An icon and the number of `entry`; returns the number's label. */
    _add(entry) {
        const box = new St.BoxLayout({style_class: 'isle-vitals-entry', y_align: Clutter.ActorAlign.CENTER});
        const icon = new St.Icon({style_class: 'isle-vitals-icon', icon_size: iconSize(ICON_SIZE), y_align: Clutter.ActorAlign.CENTER});
        if (entry.gicon)
            icon.gicon = entry.gicon;
        else if (entry.iconName)
            icon.icon_name = entry.iconName;
        const text = label(entry.text, 'isle-vitals-text');
        // The number ends at the slot's right edge, by its unit.
        text.clutter_text.line_alignment = Pango.Alignment.RIGHT;
        text.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        // Another font size (Large, Text Size): the slot is measured again.
        text._isleFont = text.clutter_text.font_name;
        text.connect('style-changed', () => {
            // Hover and focus can restyle the parent button too. Keep the measured slot in those cases so its
            // neighbours do not jump; only remeasure when the actual font changes (Size → Large, type size, etc.).
            const font = text.clutter_text.font_name;
            if (font === text._isleFont)
                return;
            text._isleFont = font;
            text._isleSlot = 0;
            text.set_width(-1);
            this._fix(text, text.text);
        });
        if (entry.over) {
            icon.add_style_class_name('isle-compact-warning');
            text.add_style_class_name('isle-compact-warning');
        }
        box.add_child(icon);
        box.add_child(text);
        this._row.add_child(box);
        return text;
    }

    /** A value that comes while there was none fades in, as an alert does; with animations off it just shows. */
    _appear(first) {
        this.remove_all_transitions();
        if (!first || !St.Settings.get().enable_animations) {
            this.opacity = 255;
            return;
        }
        this.opacity = 0;
        this.ease({opacity: 255, duration: FADE_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }
});
