// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Cairo from 'cairo';
import Clutter from 'gi://Clutter';
import GdkPixbuf from 'gi://GdkPixbuf';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Gio from 'gi://Gio';
import Graphene from 'gi://Graphene';
import Pango from 'gi://Pango';
import PangoCairo from 'gi://PangoCairo';
import St from 'gi://St';

import {inline} from './askRules.js';
import {cssLength, displayScale, eventActor, iconSize, onUiScale, px, uiScale} from './compat.js';
import {BATTERY_COLORS, BATTERY_OUTLINE, batteryGeometry, batteryName, batteryState, boltPath, boltWidth, shownPercent}
    from './batteryRules.js';
import {PRESS_DIM, SWAP_SCALE, TOUCH, glides, paced, pressScale} from './motion.js';
import {backgroundScale} from './pictureRules.js';
import * as Theme from './theme.js';
import {barLevels, loudestOf, waveLevel} from './cavaCore.js';

let iconDir = null;
/** Icons by name, made once: a GIcon never changes, and looking for the file is a disk access. */
const icons = new Map();
/** The desktop's icon theme, asked by `isSymbolic` (made when first needed). */
let iconTheme = null;

/** Tells `icon()` where the extension's bundled icons live. */
export function setIconDir(dir) {
    iconDir = dir;
    icons.clear();
}

/** GNOME's icons that Isle draws itself (icons/), in one rounded, even-weight style; a name or the start of one. */
const OWN_ICONS = {
    'audio-volume-muted': 'isle-speaker-off-symbolic',
    'audio-volume-low': 'isle-speaker-1-symbolic',
    'audio-volume-medium': 'isle-speaker-2-symbolic',
    'audio-volume-high': 'isle-speaker-3-symbolic',
    'audio-volume-overamplified': 'isle-speaker-3-symbolic',
    'audio-speakers': 'isle-speaker-device-symbolic',
    'audio-card': 'isle-speaker-2-symbolic',
    'audio-headphones': 'isle-headphones-symbolic',
    'audio-headset': 'isle-headphones-symbolic',
    'display-brightness': 'isle-sun-symbolic',
    'keyboard-brightness': 'isle-sun-min-symbolic',
    'microphone-sensitivity-muted': 'isle-mic-off-symbolic',
    'microphone-disabled': 'isle-mic-off-symbolic',
    'microphone-hardware-disabled': 'isle-mic-off-symbolic',
    'microphone-sensitivity': 'isle-mic-symbolic',
    'audio-input-microphone': 'isle-mic-symbolic',
    'touchpad-disabled': 'isle-touchpad-off-symbolic',
    'input-touchpad': 'isle-touchpad-symbolic',
    'airplane-mode': 'isle-airplane-symbolic',
    'camera-disabled': 'isle-video-off-symbolic',
    'camera-hardware-disabled': 'isle-video-off-symbolic',
    'camera': 'isle-video-symbolic',
    'bluetooth-disabled': 'isle-bluetooth-off-symbolic',
    'bluetooth-hardware-disabled': 'isle-bluetooth-off-symbolic',
    'bluetooth': 'isle-bluetooth-symbolic',
    'network-wireless-disabled': 'isle-wifi-off-symbolic',
    'network-wireless-offline': 'isle-wifi-off-symbolic',
    'network-wireless-hardware-disabled': 'isle-wifi-off-symbolic',
    'network-wireless': 'isle-wifi-symbolic',
    'video-display': 'isle-display-symbolic',
    'input-mouse': 'isle-mouse-symbolic',
    'input-keyboard': 'isle-keyboard-symbolic',
    'phone': 'isle-phone-symbolic',
    'input-gaming': 'isle-gamepad-symbolic',
    'input-tablet': 'isle-tablet-symbolic',
    'computer': 'isle-laptop-symbolic',
    'dialog-warning': 'isle-warning-symbolic',
    'dialog-information': 'isle-info-symbolic',
    'software-update-available': 'isle-update-symbolic',
    'media-record': 'isle-record-symbolic',
};
const OWN_KEYS = Object.keys(OWN_ICONS).sort((a, b) => b.length - a.length);
// A state a key's glyph doesn't show ("bluetooth-disabled" isn't "bluetooth"): left to GNOME unless listed.
const OTHER_STATE = /(^|-)(disabled|muted|off|offline|disconnected|none|no-route|acquiring|error|blocked)(-|$)/;

/** Isle's own icon for GNOME's `name` ("audio-volume-high-symbolic"), or null. */
function ownName(name) {
    const base = name.replace(/-symbolic$/, '');
    const key = OWN_KEYS.find(k => base === k ||
        (base.startsWith(`${k}-`) && !OTHER_STATE.test(base.slice(k.length + 1))));
    return key ? OWN_ICONS[key] : null;
}

/** Whether Isle draws GNOME's icon `name` itself (see `OWN_ICONS`). */
export function hasOwnIcon(name) {
    return ownName(name) !== null;
}

/** A Bluetooth device's icon by its kind (BlueZ's "audio-headphones"): one Isle has no icon of its own for (a
 * printer, a watch) gets Bluetooth's, in Isle's style. */
export function deviceIcon(name) {
    return hasOwnIcon(name) ? name : 'isle-bluetooth-symbolic';
}

/** `gicon` in Isle's own style when Isle draws it (GNOME's OSD and device icons), else as it is. */
export function ownIcon(gicon) {
    const names = gicon instanceof Gio.ThemedIcon ? gicon.get_names() : [];
    const own = names.map(ownName).find(Boolean);
    return own ? icon(own) : gicon;
}

// A `Gio.Icon` for `name`: a bundled one (in `icons/`) if it exists, else a themed icon. A bundled
// `-symbolic` one has fills only: GNOME fills every shape, turning outlines into blobs.
export function icon(name) {
    name = ownName(name) ?? name;
    if (!icons.has(name)) {
        const file = iconDir?.get_child(`${name}.svg`);
        icons.set(name, file?.query_exists(null) ? new Gio.FileIcon({file}) : new Gio.ThemedIcon({name}));
    }
    return icons.get(name);
}

/** A label centred vertically in its row, only read: not for text that is to be selectable. */
export function label(text, styleClass, props = {}) {
    const made = new St.Label({text, style_class: styleClass, y_align: Clutter.ActorAlign.CENTER, ...props});
    // GNOME 50 and later give every text gestures for selecting in it, several KB with the room they keep for events.
    // Cleared at once: read from here, each would stay until the next garbage collection.
    made.clutter_text.clear_actions();
    return made;
}

/** A small dot in a list's `color` (from `readable`, so fit for a style). */
export function listDot(color, size = 8) {
    return new St.Widget({style_class: 'isle-list-dot', y_align: Clutter.ActorAlign.CENTER,
        style: `width: ${size}px; height: ${size}px; background-color: ${color};`});
}

/** Its wrapping, ellipsizing label (aligned FILL) no taller than `lines` lines: given that height, Pango ends the last
 * in "…". */
export const Lines = GObject.registerClass(
class Lines extends St.Bin {
    _init(child, lines, props = {}) {
        super._init({child, x_expand: true, ...props});
        this._lines = lines;
        /** The text as given, and what is shown of it (see `_endAtWord`). */
        this._whole = child.text;
        this._cut = null;
        this._cutSource = null;
        this.connect('destroy', () => {
            if (this._cutSource)
                GLib.source_remove(this._cutSource);
        });
    }

    /** As many of its lines as there are, up to `lines`: counted here, as an ellipsizing label measures one
     * (GNOME 50 and later). Never less: a scrolled list gives its rows their least height. One pixel spare. */
    vfunc_get_preferred_height(forWidth) {
        const [line] = super.vfunc_get_preferred_height(forWidth);
        // Asked with no width (a centring bin on GNOME 51): the label's own.
        const width = forWidth >= 0 ? forWidth : this.child.get_preferred_width(-1)[1];
        const height = Math.ceil(line * Math.min(this._lineCount(this.child.text, width), this._lines)) + 1;
        return [height, height];
    }

    /** How many lines `words` take at `width` stage px, wrapped as the label wraps them. */
    _lineCount(words, width) {
        const text = this.child.clutter_text;
        // A copy of its own layout: its type and attributes at the display's scale, as the label lays it out (one made
        // from the font's name at scale 1 could wrap a line that fits only just).
        const layout = text.get_layout().copy();
        layout.set_text(words, -1);
        layout.set_ellipsize(Pango.EllipsizeMode.NONE);
        layout.set_height(-1);
        layout.set_wrap(Pango.WrapMode.WORD_CHAR);
        layout.set_width(Math.floor(width * text.get_resource_scale() * Pango.SCALE));
        return layout.get_line_count();
    }

    /** The label gets all of it: given that height, it wraps and ellipsizes to fill it. */
    vfunc_allocate(box) {
        this.set_allocation(box);
        const content = this.get_theme_node().get_content_box(box);
        this.child?.allocate(content);
        this._endAtWord(Math.floor(content.get_width()));
    }

    /** Past its lines, the text ends in "…" after a whole word, where Pango would cut one: the words that fit with
     * it found once per width (a few layouts, halving the count each time), never per frame. */
    _endAtWord(width) {
        const label = this.child;
        if (!label || width <= 0)
            return;
        // Set from outside since: the whole text again.
        if (label.text !== this._cut)
            this._whole = label.text;
        if (width === this._cutWidth && label.text === this._cut)
            return;
        this._cutWidth = width;
        const words = this._whole.split(/(?<=\s)(?=\S)/);
        let cut = this._whole;
        if (this._lineCount(this._whole, width) > this._lines) {
            const fits = count => this._lineCount(`${words.slice(0, count).join('').trimEnd()}…`, width) <= this._lines;
            let [low, high] = [0, words.length - 1];
            while (low < high) {
                const mid = Math.ceil((low + high) / 2);
                if (fits(mid))
                    low = mid;
                else
                    high = mid - 1;
            }
            if (low > 0)
                cut = `${words.slice(0, low).join('').trimEnd()}…`;
        }
        this._cut = cut;
        if (cut === label.text)
            return;
        // Not while being laid out: the label takes it before the next frame.
        this._cutSource ??= GLib.idle_add(GLib.PRIORITY_HIGH_IDLE, () => {
            this._cutSource = null;
            if (this.child === label && this._cut !== null)
                label.text = this._cut;
            return GLib.SOURCE_REMOVE;
        });
    }
});

/** Wraps a label over lines, breaking a long word where it must, with no hyphen added ("example.co-m"). */
export function wrapLines(label, ellipsize = Pango.EllipsizeMode.NONE) {
    const text = wrapText(label, ellipsize);
    // St sets the text's attributes again from the style each time it changes; ours goes on top.
    let ours = null;
    const noHyphens = () => {
        const current = text.get_attributes();
        if (ours && current?.equal(ours))
            return;
        ours = current?.copy() ?? new Pango.AttrList();
        ours.insert(Pango.attr_insert_hyphens_new(false));
        text.set_attributes(ours);
    };
    label.connect_after('style-changed', noHyphens);
    noHyphens();
}

/** As `wrapLines`, for a label whose text never changes: in markup, the rule outlives restyles with no hook
 * run on each. Setting `text` again would drop it. */
export function wrapFixedLines(label, ellipsize = Pango.EllipsizeMode.NONE) {
    wrapText(label, ellipsize).set_markup(`<span insert_hyphens="false">${GLib.markup_escape_text(label.text, -1)}</span>`);
}

/** A label over as many lines as it takes, what is between two marks in `text` as code. Its words are escaped: they are
 * another program's, and never markup. */
export function codeLabel(text, styleClass, {ellipsize = Pango.EllipsizeMode.NONE, ...props} = {}) {
    const made = new St.Label({text, style_class: styleClass, x_expand: true, ...props});
    const words = inline(text).map(part => {
        const escaped = GLib.markup_escape_text(part.text, -1);
        return part.code ? `<tt>${escaped}</tt>` : escaped;
    });
    wrapText(made, ellipsize).set_markup(`<span insert_hyphens="false">${words.join('')}</span>`);
    return made;
}

/** Wraps by word, breaking inside one too long for a line; returns the label's ClutterText. */
function wrapText(label, ellipsize) {
    const text = label.clutter_text;
    text.line_wrap = true;
    text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
    text.ellipsize = ellipsize;
    return text;
}

/** Fences a bin's or fixed layout's children with two empty ends, so St never restyles a child's subtree as it
 * becomes or stops being the first or last shown. Returns the end to add further children before. */
export function fence(box) {
    box.insert_child_at_index(new Clutter.Actor(), 0);
    const end = new Clutter.Actor();
    box.add_child(end);
    return end;
}

/** A `TOUCH` motion as `ease` takes it. */
export function timed({ms, curve}) {
    return {duration: ms, mode: Clutter.AnimationMode[curve]};
}

/** Whether motion is wanted on `actor` now: it is on screen, and the system's animations are on. */
export function moves(actor) {
    return actor.mapped && St.Settings.get().enable_animations;
}

/** Whether something holds `button` down: the pointer over it, a finger or a key. St's own :active, as its `pressed`
 * leaves out the keys (GNOME 49 and later). */
const held = button => button.has_style_pseudo_class('active');

/** Has `button` answer a press: what it holds draws in a little, or with `dims` (a row, a card) only dims, and comes
 * back as it is let go or left. Its own size, where it is hit, stays. */
export function pressable(button, {dims = false} = {}) {
    let down = false;
    button.connect('notify::pseudo-class', () => {
        if (held(button) === down)
            return;
        down = !down;
        // GNOME 49 and later press a card with the button in it: that one answers alone.
        if (down && !(dims && pressedWithin(button)))
            dip(button, dims);
        else if (!down && !button._isleDip)
            rise(button.child, dims);
    });
    return button;
}

/** Presses `button` for a key that isn't its own (Enter on a card): down and back, unless it is answering one now. */
export function tap(button) {
    if (restsAt(button.child, 'scale_x', 1))
        dip(button, false);
}

/** Whether the press under way is on a button inside `button`. */
function pressedWithin(button) {
    const event = Clutter.get_current_event();
    let actor = event ? eventActor(event) : null;
    while (actor && actor !== button && !(actor instanceof St.Button))
        actor = actor.get_parent();
    return Boolean(actor) && actor !== button;
}

/** What `button` holds goes down, all the way even for the shortest click, then back once nothing holds it. */
function dip(button, dims) {
    const {child} = button;
    if (!child || !moves(child))
        return;
    const scale = pressScale(Math.max(child.width, child.height) / uiScale());
    child.set_pivot_point(0.5, 0.5);
    const now = button._isleDip = {};
    child.ease({
        ...dims ? {opacity: PRESS_DIM} : {scale_x: scale, scale_y: scale},
        ...timed(TOUCH.press),
        // Not finished: another motion took it over, or it is gone.
        onStopped: finished => {
            if (button._isleDip === now)
                button._isleDip = null;
            if (finished && !held(button))
                rise(child, dims);
        },
    });
}

/** Back to its full size or strength from wherever a press left it. */
function rise(child, dims) {
    const [property, full] = dims ? ['opacity', 255] : ['scale_x', 1];
    if (child && !restsAt(child, property, full))
        child.ease({...dims ? {opacity: 255} : {scale_x: 1, scale_y: 1}, ...timed(TOUCH.release)});
}

/** A round icon button. */
export function iconButton(iconName, styleClass, onClick, {size = 16, accessibleName = ''} = {}) {
    const button = new St.Button({
        style_class: `isle-button ${styleClass}`,
        child: new St.Icon({gicon: icon(iconName), icon_size: iconSize(size)}),
        can_focus: true,
        accessible_name: accessibleName,
        y_align: Clutter.ActorAlign.CENTER,
    });
    button.connect('clicked', () => onClick());
    return pressable(button);
}

/** Has Tab and the arrows move the keyboard's focus among what is in `box`; its field keeps those it writes with. */
export function walkByKeys(box) {
    // Told of keys only so.
    box.reactive = true;
    box.connect('key-press-event', (_box, event) => {
        const direction = {
            [Clutter.KEY_Tab]: event.get_state() & Clutter.ModifierType.SHIFT_MASK ? St.DirectionType.TAB_BACKWARD : St.DirectionType.TAB_FORWARD,
            [Clutter.KEY_ISO_Left_Tab]: St.DirectionType.TAB_BACKWARD,
            [Clutter.KEY_Up]: St.DirectionType.UP,
            [Clutter.KEY_Down]: St.DirectionType.DOWN,
            [Clutter.KEY_Left]: St.DirectionType.LEFT,
            [Clutter.KEY_Right]: St.DirectionType.RIGHT,
        }[event.get_key_symbol()];
        // Ctrl+Tab is the island's own.
        if (direction === undefined || event.get_state() & Clutter.ModifierType.CONTROL_MASK)
            return Clutter.EVENT_PROPAGATE;
        const tab = direction === St.DirectionType.TAB_FORWARD || direction === St.DirectionType.TAB_BACKWARD;
        box.navigate_focus(global.stage.get_key_focus(), direction, tab);
        return Clutter.EVENT_STOP;
    });
}

/** The gear's icon in the open island's header, in CSS pixels (expanded.js). */
const GEAR_ICON = 15;

/** Centres `button`, the last on a page's right edge, under the header's gear, whose icon ends on that edge: a
 * button wider than that icon hangs past the edge by half the difference. */
export function underGear(button, when = () => true) {
    const hang = () => {
        // Not measured before it is on the stage (St can't style it there): its first width, laid out, comes later.
        if (!button.get_stage())
            return;
        const x = when() ? Math.max(0, (button.width - px(GEAR_ICON)) / 2) : 0;
        if (button.translation_x !== x)
            button.translation_x = x;
    };
    button.connect('notify::width', hang);
    onUiScale(button, hang);
    return hang;
}

/** A small × over the top-left corner of an alert's icon, shown under the pointer (see `revealClose`), taking
 * no room. `out` (CSS px) sets it further out from the corner, for a round icon whose corner is empty. */
export function cornerClose(onClick, {out = 8} = {}) {
    const button = iconButton('isle-close-symbolic', 'isle-corner-close', onClick, {size: 8, accessibleName: 'Close'});
    // Always there, only faded out and untouchable: showing and hiding it would restyle the icon beside it.
    button.set({x_align: Clutter.ActorAlign.START, y_align: Clutter.ActorAlign.START, opacity: 0, reactive: false,
        can_focus: false});
    onUiScale(button, scale => button.set_translation(-out * scale, -out * scale, 0));
    return button;
}

/** Fades a `cornerClose` × in or out. */
export function revealClose(button, shown) {
    if (shown === Boolean(button._shown))
        return;
    button._shown = shown;
    button.reactive = button.can_focus = shown;
    button.remove_transition('opacity');
    button.ease({opacity: shown ? 255 : 0, duration: shown ? 140 : 100, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
}

/** The music bars move about this often (ms), whatever the display. A timer, not a timeline: a running
 * timeline has the shell draw every frame of the display (144 a second on some), six times the CPU. */
const BARS_STEP_MS = 1000 / 60;
/** Every set of bars bouncing now (the header's and the lyrics' show together), moved by one timer between them: two
 * timers of their own ticked apart, each asking for its own redraw. */
const bouncingBars = new Set();
let barsTimer = 0;

/** Moves every set of bars that bounces, once a tick; the timer runs only while one does. */
function syncBarsTimer() {
    if (bouncingBars.size && !barsTimer) {
        barsTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, Math.round(BARS_STEP_MS), () => {
            const now = GLib.get_monotonic_time();
            for (const bars of bouncingBars)
                bars._step(now);
            return GLib.SOURCE_CONTINUE;
        });
    } else if (!bouncingBars.size && barsTimer) {
        GLib.source_remove(barsTimer);
        barsTimer = 0;
    }
}
/** The recording dot's fade steps this often (ms), on a timer for the same reason. */
const DOT_STEP_MS = 1000 / 30;
/** Its fade: from full to this opacity and back, each way this long (ms). */
const DOT_LOW = 110;
const DOT_FADE_MS = 900;

/** A pill-shaped text button. */
export function pillButton(text, styleClass, onClick) {
    const button = new St.Button({
        style_class: `isle-pill ${styleClass}`,
        label: text,
        can_focus: true,
        y_align: Clutter.ActorAlign.CENTER,
    });
    button.connect('clicked', () => onClick());
    return pressable(button);
}

/** Lays its children out in a row at their natural sizes, going on to a line below where the next would not
 * fit, so none is ever cut. Sized from the width it is given each time, nothing kept between. */
export const WrapLayout = GObject.registerClass(
class WrapLayout extends Clutter.LayoutManager {
    /** `spacing`: between children and between lines, in stage pixels. */
    _init(spacing = 0) {
        super._init();
        this._spacing = spacing;
    }

    set spacing(spacing) {
        this._spacing = spacing;
        this.layout_changed();
    }

    /** The lines `width` makes of the shown children: each [child, width, height], and the line's height. */
    _lines(container, width) {
        const lines = [];
        let line = null, used = 0;
        for (const child of container.get_children().filter(each => each.visible)) {
            const [, childWidth] = child.get_preferred_width(-1);
            const [, childHeight] = child.get_preferred_height(childWidth);
            if (!line || used + this._spacing + childWidth > width) {
                line = {children: [], height: 0};
                lines.push(line);
                used = -this._spacing;
            }
            line.children.push([child, childWidth, childHeight]);
            line.height = Math.max(line.height, childHeight);
            used += this._spacing + childWidth;
        }
        return lines;
    }

    vfunc_get_preferred_width(container, _forHeight) {
        const widths = container.get_children().filter(child => child.visible).map(child => child.get_preferred_width(-1));
        const natural = widths.reduce((sum, [, width]) => sum + width, 0) + this._spacing * Math.max(0, widths.length - 1);
        return [Math.max(0, ...widths.map(([min]) => min)), natural];
    }

    vfunc_get_preferred_height(container, forWidth) {
        const lines = this._lines(container, forWidth < 0 ? Infinity : forWidth);
        const height = lines.reduce((sum, line) => sum + line.height, 0) + this._spacing * Math.max(0, lines.length - 1);
        return [height, height];
    }

    vfunc_allocate(container, box) {
        const width = box.get_width();
        let y = box.y1;
        for (const line of this._lines(container, width)) {
            let x = box.x1;
            for (const [child, childWidth, childHeight] of line.children) {
                child.allocate(new Clutter.ActorBox({x1: x, y1: y, x2: x + Math.min(childWidth, width), y2: y + childHeight}));
                x += childWidth + this._spacing;
            }
            y += line.height + this._spacing;
        }
    }
});

/** Opacity of disabled controls: still visible, clearly not available; a step more on the lighter glass. */
const DISABLED_OPACITY = 90, DISABLED_OPACITY_SEE_THROUGH = 105;

// Enables or disables a button; disabled ones stay in place, dimmed, so the layout never jumps.
// Dimmed by opacity, not CSS colour: the bundled icons are white images that take no colour.
export function setEnabled(button, enabled) {
    // Kept, so a change of look dims it as that look does (see Island `refreshTheme`).
    button._isleDisabled = !enabled;
    button.reactive = enabled;
    button.can_focus = enabled;
    const opacity = enabled ? 255 : Theme.translucent() ? DISABLED_OPACITY_SEE_THROUGH : DISABLED_OPACITY;
    if (!restsAt(button, 'opacity', opacity))
        button.ease({opacity, duration: 150});
}

/** Whether `actor`'s `property` is `value`, with no ease under way: Clutter would still run one to it. */
export function restsAt(actor, property, value) {
    return actor[property] === value && !actor.get_transition(property.replaceAll('_', '-'));
}

/** Sets an icon button's icon, as `swapIcon` does. */
export function setButtonIcon(button, iconName, options) {
    swapIcon(button.child, icon(iconName), options);
}

/** Has `sign` (an St.Icon at full strength) show `gicon`: on screen the old one draws in and fades, then the new one
 * comes the same way. One icon throughout, so however fast it is changed it never shows two, and ends on the last.
 * `still` for one that only fills in or empties a little: changed in place. */
export function swapIcon(sign, gicon, {still = false} = {}) {
    const same = (one, other) => one === other || Boolean(one && other?.equal(one));
    if (same(sign._isleNext ?? sign.gicon, gicon))
        return;
    if (!moves(sign)) {
        sign._isleNext = null;
        sign.remove_all_transitions();
        sign.set({gicon, opacity: 255, scale_x: 1, scale_y: 1});
        return;
    }
    if (sign._isleNext) {
        // Going already, it takes whichever is newest once it is gone.
        sign._isleNext = gicon;
        return;
    }
    if (still) {
        sign.gicon = gicon;
        return;
    }
    sign._isleNext = gicon;
    sign.set_pivot_point(0.5, 0.5);
    sign.ease({
        // The opacity first: its end is the one waited for, as a press may take the scale over.
        opacity: 0,
        scale_x: SWAP_SCALE,
        scale_y: SWAP_SCALE,
        ...timed(TOUCH.iconOut),
        onStopped: () => {
            const next = sign._isleNext;
            sign._isleNext = null;
            // Put straight to its icon above, or going with the page.
            if (!next || !sign.get_stage())
                return;
            const picture = sign.get_first_child();
            const back = same(sign.gicon, next);
            sign.gicon = next;
            if (back || sign.get_first_child() !== picture) {
                popIn(sign);
                return;
            }
            // Read from its file the first time: St keeps the old picture until then.
            const read = sign.connect('child-added', () => {
                sign.disconnect(read);
                if (!sign._isleNext)
                    popIn(sign);
            });
        },
    });
}

/** Brings `actor` in, small and faint at first. */
export function popIn(actor, scale = SWAP_SCALE) {
    actor.set_pivot_point(0.5, 0.5);
    actor.set({opacity: 0, scale_x: scale, scale_y: scale});
    actor.ease({opacity: 255, scale_x: 1, scale_y: 1, ...timed(TOUCH.iconIn)});
}

/** Any wheel or touchpad direction moves `scroll`'s row sideways while it overflows; for its 'scroll-event'. */
export function scrollSideways(scroll, event) {
    const adjustment = scroll.hadjustment;
    if (adjustment.upper <= adjustment.page_size)
        return Clutter.EVENT_PROPAGATE;
    let delta = 0;
    switch (event.get_scroll_direction()) {
    case Clutter.ScrollDirection.UP:
    case Clutter.ScrollDirection.LEFT:
        delta = -1;
        break;
    case Clutter.ScrollDirection.DOWN:
    case Clutter.ScrollDirection.RIGHT:
        delta = 1;
        break;
    case Clutter.ScrollDirection.SMOOTH: {
        const [dx, dy] = event.get_scroll_delta();
        delta = Math.abs(dx) > Math.abs(dy) ? dx : dy;
        break;
    }
    }
    adjustment.value += delta * adjustment.step_increment * 1.5;
    return Clutter.EVENT_STOP;
}

/** A circular progress ring, optionally with a child centred inside; `progress` can be eased. */
export const Ring = GObject.registerClass({
    Properties: {
        'progress': GObject.ParamSpec.double('progress', null, null,
            GObject.ParamFlags.READWRITE, 0, 1, 0),
    },
}, class Ring extends St.Widget {
    /** `size` in CSS pixels; `child` sits in the middle; with `hand`, a hand from
     * the middle points at the end of what is drawn, as a timer's dial, and the rest of the ring keeps its colour. */
    _init({size, lineWidth = 2.5, color = [1, 1, 1], trackOpacity = 0.18, child = null, hand = false}) {
        super._init({
            layout_manager: new Clutter.BinLayout(),
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._size = size;
        this._progress = 0;
        this._lineWidth = lineWidth;
        this._color = color;
        this._trackOpacity = trackOpacity;
        this._hand = hand;

        this._area = new St.DrawingArea({x_expand: true, y_expand: true});
        this._area.connect('repaint', area => this._repaint(area));
        this.add_child(this._area);
        if (child) {
            child.x_align = child.y_align = Clutter.ActorAlign.CENTER;
            this.add_child(child);
        }
        onUiScale(this, scale => this.set_size(this._size * scale, this._size * scale));
    }

    /** Makes the ring `size` CSS pixels wide. */
    resize(size) {
        this._size = size;
        this.set_size(px(size), px(size));
    }

    /** How much of the ring is drawn, 0..1. */
    get progress() {
        return this._progress;
    }

    /** Clamped; repaints only for a change that shows. */
    set progress(value) {
        const clamped = Math.min(1, Math.max(0, value));
        if (Math.abs(clamped - this._progress) < 0.001)
            return;
        this._progress = clamped;
        this.notify('progress');
        this._area.queue_repaint();
    }

    /** Whether it has a hand (see `_init`). */
    set hand(hand) {
        if (hand === this._hand)
            return;
        this._hand = hand;
        this._area.queue_repaint();
    }

    /** [r, g, b], each 0..1. */
    set color(rgb) {
        const color = this._color;
        if (rgb[0] === color[0] && rgb[1] === color[1] && rgb[2] === color[2])
            return;
        this._color = rgb;
        this._area.queue_repaint();
    }

    /** The faint track, then the arc of progress from 12 o'clock. */
    _repaint(area) {
        const cr = area.get_context();
        const [width, height] = area.get_surface_size();
        const lineWidth = px(this._lineWidth);
        const radius = Math.min(width, height) / 2 - lineWidth / 2;
        const [r, g, b] = this._color;
        cr.setLineWidth(lineWidth);
        cr.setLineCap(1); // round

        // A track half as bright again on glass, which is lighter than black.
        cr.setSourceRGBA(r, g, b, this._hand ? 0.34 : this._trackOpacity * (Theme.translucent() ? 1.5 : 1));
        cr.arc(width / 2, height / 2, radius, 0, 2 * Math.PI);
        cr.stroke();

        if (this._progress > 0) {
            const start = -Math.PI / 2;
            cr.setSourceRGBA(r, g, b, 1);
            cr.arc(width / 2, height / 2, radius, start, start + this._progress * 2 * Math.PI);
            cr.stroke();
        }
        if (this._hand) {
            // From just off the middle to short of the ring, so neither end touches.
            const angle = -Math.PI / 2 + this._progress * 2 * Math.PI;
            const inner = radius - lineWidth;
            cr.setSourceRGBA(r, g, b, 1);
            cr.setLineWidth(lineWidth * 0.85);
            cr.moveTo(width / 2 + Math.cos(angle) * inner * 0.12, height / 2 + Math.sin(angle) * inner * 0.12);
            cr.lineTo(width / 2 + Math.cos(angle) * inner * 0.72, height / 2 + Math.sin(angle) * inner * 0.72);
            cr.stroke();
        }
        cr.$dispose();
    }
});

/** A rounded rectangle's outline as the current path. */
function roundedRect(cr, x, y, width, height, radius) {
    const r = Math.min(radius, width / 2, height / 2);
    cr.newSubPath();
    cr.arc(x + width - r, y + r, r, -Math.PI / 2, 0);
    cr.arc(x + width - r, y + height - r, r, 0, Math.PI / 2);
    cr.arc(x + r, y + height - r, r, Math.PI / 2, Math.PI);
    cr.arc(x + r, y + r, r, Math.PI, 3 * Math.PI / 2);
    cr.closePath();
}

/** A battery on its side with its percentage inside, the level filling it from the left (batteryRules.js); a bolt
 * beside the number while charging. Drawn again only when what it shows or its size changes. */
export const BatteryPill = GObject.registerClass(
class BatteryPill extends St.DrawingArea {
    /** `size`: the body's [width, height] in CSS px (BATTERY_SIZES). */
    _init([width, height]) {
        super._init({y_align: Clutter.ActorAlign.CENTER});
        this._width = width;
        this._height = height;
        this._percent = null;
        this._charging = false;
        onUiScale(this, scale => this.set_size(Math.ceil(batteryGeometry(width, height, 0).total * scale), height * scale));
    }

    /** Shows `value` (a reported level, rounded), charging or not; null hides it. */
    setLevel(value, charging = false) {
        const percent = shownPercent(value);
        this.visible = percent !== null;
        if (percent === this._percent && charging === this._charging)
            return;
        this._percent = percent;
        this._charging = charging;
        this.accessible_name = percent === null ? '' : batteryName(percent, charging);
        this.queue_repaint();
    }

    vfunc_repaint() {
        const cr = this.get_context();
        // Off the stage it has no font yet; St draws it again once it is styled there.
        if (this._percent !== null && this.get_stage())
            this.drawOn(cr, this.get_surface_size()[1]);
        cr.$dispose();
    }

    /** Draws it on `cr`, `surfaceHeight` px tall (on its own surface, or one a test reads back). */
    drawOn(cr, surfaceHeight) {
        // Drawn in CSS px, whatever the display's scale and Text Size.
        cr.scale(surfaceHeight / this._height, surfaceHeight / this._height);
        const g = batteryGeometry(this._width, this._height, this._percent);
        const color = BATTERY_COLORS[batteryState(this._percent, this._charging)];

        if (g.full) {
            cr.setSourceRGBA(...color);
            roundedRect(cr, 0, 0, this._width, this._height, g.radius);
            cr.fill();
        } else {
            cr.setSourceRGBA(...BATTERY_OUTLINE);
            cr.setLineWidth(g.line);
            roundedRect(cr, g.line / 2, g.line / 2, this._width - g.line, this._height - g.line, g.radius - g.line / 2);
            cr.stroke();
            if (g.fill > 0) {
                cr.save();
                roundedRect(cr, g.inner.x, g.inner.y, g.inner.width, g.inner.height, g.inner.radius);
                cr.clip();
                cr.setSourceRGBA(...color);
                cr.rectangle(g.inner.x, g.inner.y, g.fill, g.inner.height);
                cr.fill();
                cr.restore();
            }
        }
        // The cap, square against the body and round at its end.
        const {cap} = g;
        const round = Math.min(cap.width, cap.height / 2);
        cr.setSourceRGBA(...(g.full ? color : BATTERY_OUTLINE));
        cr.moveTo(cap.x, cap.y);
        cr.arc(cap.x + cap.width - round, cap.y + round, round, -Math.PI / 2, 0);
        cr.arc(cap.x + cap.width - round, cap.y + cap.height - round, round, 0, Math.PI / 2);
        cr.lineTo(cap.x, cap.y + cap.height);
        cr.closePath();
        cr.fill();

        const glyphs = this._glyphs(cr, g);
        // The number and bolt in white over the empty part, in the island's own dark over the fill, so they read
        // at any level and in any colour.
        const edge = g.full ? this._width : g.inner.x + g.fill;
        cr.save();
        cr.rectangle(edge, 0, this._width - edge, this._height);
        cr.clip();
        glyphs();
        cr.setSourceRGBA(1, 1, 1, 1);
        cr.fill();
        cr.restore();
        cr.save();
        cr.rectangle(0, 0, edge, this._height);
        cr.clip();
        glyphs();
        cr.setSourceRGBA(...Theme.solid(), 1);
        cr.fill();
        cr.restore();
    }

    /** Lays out the number (and bolt) centred in the body, smaller if it would not fit; returns what adds them to
     * the path. */
    _glyphs(cr, g) {
        const layout = PangoCairo.create_layout(cr);
        const font = this.get_theme_node().get_font().copy();
        font.set_weight(Pango.Weight.BOLD);
        const attributes = new Pango.AttrList();
        attributes.insert(Pango.attr_font_features_new('tnum'));
        layout.set_attributes(attributes);
        layout.set_text(String(this._percent), -1);
        const measure = size => {
            font.set_absolute_size(size * Pango.SCALE);
            layout.set_font_description(font);
            const [ink] = layout.get_extents();
            const scale = Pango.SCALE;
            const text = {x: ink.x / scale, y: ink.y / scale, width: ink.width / scale, height: ink.height / scale};
            const gap = this._charging ? 0.08 * this._height : 0;
            const bolt = this._charging ? boltWidth(text.height * 1.05) : 0;
            return {text, gap, bolt, width: text.width + gap + bolt};
        };
        let fit = measure(g.fontSize);
        const room = g.inner.width - 2;
        if (fit.width > room)
            fit = measure(g.fontSize * room / fit.width);
        const {text, gap, bolt} = fit;
        const left = (this._width - fit.width) / 2;
        const top = (this._height - text.height) / 2;
        return () => {
            cr.moveTo(left - text.x, top - text.y);
            PangoCairo.layout_path(cr, layout);
            if (!bolt)
                return;
            const height = text.height * 1.05;
            for (const [op, ...args] of boltPath(left + text.width + gap, (this._height - height) / 2, height)) {
                if (op === 'M')
                    cr.moveTo(...args);
                else if (op === 'L')
                    cr.lineTo(...args);
                else if (op === 'C')
                    cr.curveTo(...args);
                else
                    cr.closePath();
            }
        };
    }
});

/** One equaliser bar. It tells Clutter it draws across its whole row, so the bars' redraws make one rectangle a
 * frame: four small ones apart cost the shell half as much again to paint. */
const Bar = GObject.registerClass(
class Bar extends St.Widget {
    vfunc_get_paint_volume(volume) {
        const row = this.get_parent();
        if (!row)
            return super.vfunc_get_paint_volume(volume);
        volume.set_origin(new Graphene.Point3D({x: -this.x, y: 0, z: 0}));
        volume.set_width(row.width);
        volume.set_height(this.height);
        return true;
    }
});

/** One bar's width, as the stylesheet's `.isle-bar` has it (CSS px). */
const BAR_WIDTH = 3;
/** How much of the way to the music's newest levels the bars go each frame. */
const BARS_EASE = 0.4;

/** Equaliser bars that dance while music plays. */
export const Bars = GObject.registerClass(
class Bars extends St.BoxLayout {
    /** `height` is the tallest bar, in CSS pixels. */
    _init({height = 14, count = 4} = {}) {
        super._init({style_class: 'isle-bars', y_align: Clutter.ActorAlign.CENTER});
        this._maxHeight = height;
        this._playing = false;
        this._following = false;
        this._bars = [];
        /** Each bar's bounce: its scale goes `from` → `to` over `duration` ms from `start` (-1: the next frame). */
        this._bounces = [];
        for (let i = 0; i < count; i++) {
            // Full height, scaled about its middle: a scale moves below a pixel and lays nothing out again.
            const bar = new Bar({style_class: 'isle-bar', y_align: Clutter.ActorAlign.CENTER});
            bar.set_pivot_point(0.5, 0.5);
            bar.scale_y = this._rest(i);
            // A bar's bounce pauses off screen. Each bar is watched itself: the box maps a moment before them.
            bar.connect('notify::mapped', () => this._bounce(i));
            this._bars.push(bar);
            this._bounces.push({on: false, from: 0, to: 0, start: -1, duration: 0});
            this.add_child(bar);
        }
        // One clock moves every bar (an ease per bounce made garbage many times a second), shared with every other set
        // of bars on show (see `bouncingBars`).
        this._now = 0;
        this._last = 0;
        this.connect('destroy', () => this._onDestroy());
        onUiScale(this, () => (this.maxHeight = this._maxHeight));
    }

    /** The tallest a bar gets, in CSS pixels. */
    set maxHeight(height) {
        this._maxHeight = height;
        const stageHeight = px(height);
        this.height = stageHeight;
        this._bars.forEach(bar => (bar.height = stageHeight));
    }

    /** Spreads the bars over `width` CSS px, the outer ones at its ends, each bar and gap whole pixels at Text Size's
     * zoom (0: the stylesheet's widths and spacing). The closed island's are as wide as its cover. */
    set span(width) {
        if (width === this._span)
            return;
        this._span = width;
        const zoom = uiScale() / displayScale();
        const bar = Math.round(BAR_WIDTH * zoom);
        const last = this._bars.length - 1;
        const at = index => Math.round(index * (width * zoom - bar) / last);
        this.style = width ? 'spacing: 0;' : null;
        this._bars.forEach((each, index) => (each.style = width
            ? `width: ${bar}px; margin-left: ${index ? at(index) - at(index - 1) - bar : 0}px;` : null));
    }

    /** Bar `index`'s height at rest, as a share of the tallest. */
    _rest(index) {
        // A fixed "|ılı" silhouette when not animating.
        return [0.45, 1, 0.7, 0.35, 0.8][index % 5];
    }

    /** The music's levels (0..1 each, from cava) for the bars to stand as high as, or null to dance by themselves.
     * Each call is a frame: the bars go part of the way there. */
    set levels(levels) {
        const following = Boolean(levels);
        if (following !== this._following) {
            this._following = following;
            if (following)
                this._stop();
            else if (this._playing)
                this._bars.forEach((_bar, index) => this._bounce(index));
        }
        if (!following || !this._playing || !this.mapped)
            return;
        const heights = barLevels(levels, this._bars.length);
        this._bars.forEach((bar, index) => (bar.scale_y += (heights[index] - bar.scale_y) * BARS_EASE));
    }

    /** Animates the bars. Costs a redraw per frame, so only use when visible. */
    set playing(playing) {
        if (playing === this._playing)
            return;
        this._playing = playing;
        if (!playing)
            this._stop();
        this._bars.forEach((bar, index) => {
            bar.remove_all_transitions();
            if (playing)
                this._bounce(index);
            else if (this.mapped)
                bar.ease({scale_y: this._rest(index), duration: 200});
            else
                bar.scale_y = this._rest(index);
        });
    }

    /** Starts bar `index` on a new bounce from where it is, or stops it. */
    _bounce(index) {
        const bounce = this._bounces[index];
        const bar = this._bars[index];
        const settings = St.Settings.get();
        // With animations off the bars rest where they are; following the music, they are moved by its frames.
        bounce.on = this._playing && !this._following && bar.mapped && settings.enable_animations;
        if (bounce.on) {
            bounce.from = bar.scale_y;
            bounce.to = 0.25 + Math.random() * 0.75;
            bounce.start = -1;
            // Slowed down as ease() is.
            bounce.duration = (180 + Math.random() * 220) * settings.slow_down_factor;
            if (!bouncingBars.has(this)) {
                this._now = 0;
                this._last = GLib.get_monotonic_time();
                bouncingBars.add(this);
                syncBarsTimer();
            }
        } else if (!this._bounces.some(other => other.on)) {
            this._stopClock();
        }
    }

    /** One tick of the shared clock (at `now`, µs): each bouncing bar moves along its curve. */
    _step(now = GLib.get_monotonic_time()) {
        this._now += (now - this._last) / 1000;
        this._last = now;
        for (let i = 0; i < this._bounces.length; i++) {
            const bounce = this._bounces[i];
            if (!bounce.on)
                continue;
            // As an ease, it starts the frame after it is made.
            if (bounce.start < 0)
                bounce.start = this._now;
            const t = (this._now - bounce.start) / bounce.duration;
            if (t >= 1) {
                this._bars[i].scale_y = bounce.to;
                this._bounce(i);
            } else {
                // EASE_IN_OUT_SINE, as Clutter has it.
                this._bars[i].scale_y = bounce.from + (bounce.to - bounce.from) * -(Math.cos(Math.PI * t) - 1) / 2;
            }
        }
    }

    /** Stops every bounce and the clock. */
    _stop() {
        for (const bounce of this._bounces)
            bounce.on = false;
        this._stopClock();
    }

    _stopClock() {
        if (bouncingBars.delete(this))
            syncBarsTimer();
    }

    /** Leaves no clock running. */
    _onDestroy() {
        this._playing = false;
        this._stop();
    }
});

/** Lets go of the icon theme `isSymbolic` asks, once Isle is turned off. */
export function releaseIconTheme() {
    iconTheme = null;
}

/** Whether `gicon` is a one-colour (symbolic) icon rather than an app's. */
export function isSymbolic(gicon) {
    // The name asked for: GLib adds a "-symbolic" variant to every app's icon (com.mitchellh.ghostty too),
    // so that one counts only when the theme has nothing else (Adwaita's dialog-information).
    if (gicon instanceof Gio.ThemedIcon) {
        const [name] = gicon.get_names();
        if (!name || name.endsWith('-symbolic'))
            return Boolean(name);
        iconTheme ??= new St.IconTheme();
        return !iconTheme.has_icon(name) && iconTheme.has_icon(`${name}-symbolic`);
    }
    if (gicon instanceof Gio.FileIcon)
        return Boolean(gicon.get_file().get_basename()?.includes('-symbolic'));
    return false;
}

/** A key for `path`'s current contents: a player may write new art under the same name. */
function fileKey(path) {
    try {
        const info = Gio.File.new_for_path(path).query_info('time::modified,time::modified-usec', Gio.FileQueryInfoFlags.NONE, null);
        return `${path}\u001f${info.get_attribute_uint64('time::modified')}:${info.get_attribute_uint32('time::modified-usec')}`;
    } catch {
        return null;
    }
}

/** What a cover at `path` shows, as `fileKey` tells it (the path while unreadable); '' for none. */
export function coverKey(path) {
    return path ? fileKey(path) ?? path : '';
}

/** Remembers the last few results of `compute(path)`, by `fileKey`, so a cover is decoded once. */
export function memoByFile(compute, size = 20) {
    const cache = new Map();
    return path => {
        const key = path ? fileKey(path) : null;
        if (key === null)
            return compute(path);
        if (!cache.has(key)) {
            if (cache.size >= size)
                cache.delete(cache.keys().next().value);
            cache.set(key, compute(path));
        }
        return cache.get(key);
    };
}

// Whether the image at `path` is an icon (a logo with transparent corners) rather than a cover.
const isIcon = memoByFile(path => {
    try {
        const pixbuf = GdkPixbuf.Pixbuf.new_from_file_at_size(path, 32, 32);
        if (!pixbuf.has_alpha)
            return false;
        const pixels = pixbuf.get_pixels();
        const {width, height, rowstride} = pixbuf;
        const alphaAt = (x, y) => pixels[y * rowstride + x * 4 + 3];
        return alphaAt(0, 0) === 0 && alphaAt(width - 1, height - 1) === 0;
    } catch {
        return false;
    }
});

/** Longest side of the copies covers are shown from: the biggest art, 104 px, at up to 2.5× scale. */
const COVER_SIZE = 256;
/** Copies kept; none on screen is that many songs old (see `memoByFile`). */
const COVERS_KEPT = 30;
/** A cover with more pixels than this shows none: decoding it takes four bytes a pixel at once, and a small
 * file can say it is huge. */
const MAX_COVER_PIXELS = 40e6;
const coversMade = [];
let oldCoversCleared = false;

/** Copies an earlier GNOME Shell left (this list starts empty with it) go on first use: they live in RAM. */
function clearOldCovers(dir) {
    if (oldCoversCleared)
        return;
    oldCoversCleared = true;
    // The listing may land after this shell's first copies are written: those stay.
    forEachChild(dir, child => {
        if (!coversMade.includes(child.get_path()))
            child.delete_async(GLib.PRIORITY_LOW, null, null);
    });
}

/** Calls `callback` with each file in the folder at `path`, read off the main loop's way; none if it is not there. */
export function forEachChild(path, callback, cancellable = null) {
    Gio.File.new_for_path(path).enumerate_children_async('standard::name', Gio.FileQueryInfoFlags.NONE,
        GLib.PRIORITY_LOW, cancellable, (folder, result) => {
            let children;
            try {
                children = folder.enumerate_children_finish(result);
            } catch {
                return; // not there
            }
            const next = () => children.next_files_async(32, GLib.PRIORITY_LOW, cancellable, (_children, batch) => {
                let infos = [];
                try {
                    infos = children.next_files_finish(batch);
                } catch {
                    // Cancelled, or unreadable: the rest is left.
                }
                if (infos.length === 0) {
                    children.close_async(GLib.PRIORITY_LOW, null, null);
                    return;
                }
                infos.forEach(info => callback(children.get_child(info), info));
                next();
            });
            next();
        });
}

/** What to show of the cover at `path`: a small copy, decoded and saved off the main thread (St decodes a background
 * image whole in the frame that first paints it, tens of milliseconds for a big cover). */
export const smallCover = memoByFile(async path => {
    if (!path)
        return null;
    try {
        const [format, width, height] = await new Promise((resolve, reject) => {
            GdkPixbuf.Pixbuf.get_file_info_async(path, null, (_source, result) => {
                try {
                    resolve(GdkPixbuf.Pixbuf.get_file_info_finish(result));
                } catch (e) {
                    reject(e);
                }
            });
        });
        if (!format || !(width * height <= MAX_COVER_PIXELS))
            return null;
    } catch {
        return null;
    }
    let copy = null;
    try {
        const stream = await new Promise((resolve, reject) => {
            Gio.File.new_for_path(path).read_async(GLib.PRIORITY_LOW, null, (file, result) => {
                try {
                    resolve(file.read_finish(result));
                } catch (e) {
                    reject(e);
                }
            });
        });
        const pixbuf = await new Promise((resolve, reject) => {
            GdkPixbuf.Pixbuf.new_from_stream_at_scale_async(stream, COVER_SIZE, COVER_SIZE, true, null, (_source, result) => {
                stream.close(null);
                try {
                    resolve(GdkPixbuf.Pixbuf.new_from_stream_finish(result));
                } catch (e) {
                    reject(e);
                }
            });
        });
        const dir = GLib.build_filenamev([GLib.get_user_runtime_dir(), 'isle-covers']);
        GLib.mkdir_with_parents(dir, 0o700);
        copy = GLib.build_filenamev([dir, `${GLib.uuid_string_random()}.png`]);
        coversMade.push(copy);
        clearOldCovers(dir);
        const out = await new Promise((resolve, reject) => {
            Gio.File.new_for_path(copy).replace_async(null, false, Gio.FileCreateFlags.PRIVATE, GLib.PRIORITY_LOW, null,
                (file, result) => {
                    try {
                        resolve(file.replace_finish(result));
                    } catch (e) {
                        reject(e);
                    }
                });
        });
        await new Promise((resolve, reject) => {
            pixbuf.save_to_streamv_async(out, 'png', [], [], null, (_source, result) => {
                out.close(null);
                try {
                    resolve(GdkPixbuf.Pixbuf.save_to_stream_finish(result));
                } catch (e) {
                    reject(e);
                }
            });
        });
        if (coversMade.length > COVERS_KEPT)
            GLib.unlink(coversMade.shift());
        return copy;
    } catch {
        // Nothing half written is left behind.
        if (copy) {
            const made = coversMade.indexOf(copy);
            if (made >= 0)
                coversMade.splice(made, 1);
            GLib.unlink(copy);
        }
        return path;
    }
});

/** A PNG file drawn over its `frame` as St draws a `background-image` there: sized by `size` ('cover', 'contain',
 * '<w>px' or 'auto <h>px', in CSS px), centred, filling the frame's rounded box. */
export const Picture = GObject.registerClass(
class Picture extends St.DrawingArea {
    _init(frame) {
        // Not expanding: the frame's layout stays as it was with a background image.
        super._init();
        this._frame = frame;
        this._surface = null;
        this._size = 'cover';
        this._styleChanged = frame.connect('style-changed', () => this.queue_repaint());
        this.connect('destroy', () => {
            frame.disconnect(this._styleChanged);
            this._drop();
        });
    }

    /** Shows the PNG at `path`; false (showing nothing) when it can't be read as one. */
    load(path) {
        this._drop();
        try {
            this._surface = Cairo.ImageSurface.createFromPNG(path);
        } catch {
            return false;
        }
        this.queue_repaint();
        return true;
    }

    /** How the picture is sized in the frame, as a CSS `background-size`. */
    set size(size) {
        if (size === this._size)
            return;
        this._size = size;
        this.queue_repaint();
    }

    _drop() {
        this._surface?.finish();
        this._surface = null;
    }

    /** The frame's whole box, wherever its layout would put a child, as a background fills it. */
    vfunc_allocate(_box) {
        const frame = this._frame.get_allocation_box();
        super.vfunc_allocate(Clutter.ActorBox.new(0, 0, frame.get_width(), frame.get_height()));
    }

    /** As St's `st_theme_node_prerender_background`: the picture as a pattern scaled and centred, filling the
     * frame's outline with its corners' radii. */
    vfunc_repaint() {
        const cr = this.get_context();
        const [width, height] = this.get_surface_size();
        const surface = this._surface;
        if (surface && width > 0 && height > 0 && this._frame.get_stage()) {
            const node = this._frame.get_theme_node();
            const [scaleX, scaleY] = backgroundScale(this._size, width, height, surface.getWidth(), surface.getHeight(), uiScale());
            const x = (width - surface.getWidth() * scaleX) / 2;
            const y = (height - surface.getHeight() * scaleY) / 2;
            const radii = [St.Corner.TOPLEFT, St.Corner.TOPRIGHT, St.Corner.BOTTOMRIGHT, St.Corner.BOTTOMLEFT]
                .map(corner => node.get_border_radius(corner));
            roundedBox(cr, width, height, radii);
            cr.translate(x, y);
            cr.scale(scaleX, scaleY);
            cr.setSourceSurface(surface, 0, 0);
            // Square corners: St draws the picture as a texture, sampled linearly to its edges, not through cairo.
            if (radii.every(radius => radius <= 0)) {
                cr.getSource().setFilter(Cairo.Filter.BILINEAR);
                cr.getSource().setExtend(Cairo.Extend.PAD);
            }
            cr.fill();
        }
        cr.$dispose();
    }
});

/** The outline of a `width`×`height` box with the corner `radii` (top left, top right, bottom right, bottom left),
 * as St's rounded backgrounds are drawn. */
function roundedBox(cr, width, height, [topLeft, topRight, bottomRight, bottomLeft]) {
    cr.newPath();
    if (topLeft > 0)
        cr.arc(topLeft, topLeft, topLeft, Math.PI, 3 * Math.PI / 2);
    else
        cr.moveTo(0, 0);
    if (topRight > 0)
        cr.arc(width - topRight, topRight, topRight, 3 * Math.PI / 2, 2 * Math.PI);
    else
        cr.lineTo(width, 0);
    if (bottomRight > 0)
        cr.arc(width - bottomRight, height - bottomRight, bottomRight, 0, Math.PI / 2);
    else
        cr.lineTo(width, height);
    if (bottomLeft > 0)
        cr.arc(bottomLeft, height - bottomLeft, bottomLeft, Math.PI / 2, Math.PI);
    else
        cr.lineTo(0, height);
    cr.closePath();
}

/** Whether songs' covers are shown (Settings → Alerts → Music, #140), and the art alive to tell of a change. */
let coversShown = true;
const arts = new Set();

/** Whether songs' covers are shown now. */
export function coversAreShown() {
    return coversShown;
}

/** Shows songs' covers, or the music note in their place, on every art there is and any made later. */
export function setCoversShown(shown) {
    if (coversShown === shown)
        return;
    coversShown = shown;
    for (const art of arts)
        art.setPath(art._wanted);
}

/** How many times an unreadable cover is looked at again, a second apart (see `Art._recheck`). */
const COVER_RECHECKS = 10;

/** Square cover art with rounded corners and a placeholder. */
export const Art = GObject.registerClass({
    // The image changed; `showsIcon` may have too.
    Signals: {'shown': {}},
}, class Art extends St.Bin {
    /** `size` and `radius` in CSS pixels. */
    _init({size, radius}) {
        super._init({
            style_class: 'isle-art',
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._size = size;
        this._radius = radius;
        this._path = null;
        /** The cover asked for, shown or not (see `setCoversShown`). */
        this._wanted = '';
        /** `coverKey` of the cover shown: a player may write the next song's under the same name. */
        this._key = null;
        /** Looks at an unreadable cover again (see `_recheck`), and how often it has for this path. */
        this._recheckId = 0;
        this._rechecks = 0;
        this._showsIcon = false;
        this._placeholder = new St.Icon({
            gicon: icon('isle-music'),
            icon_size: iconSize(Math.round(size * 0.42)),
            style_class: 'isle-art-placeholder',
        });
        this.setPath('');
        onUiScale(this, scale => this.set_size(this._size * scale, this._size * scale));
        /** The cover, drawn here rather than as St's `background-image` (see `Picture`). */
        this._picture = new Picture(this);
        arts.add(this);
        this.connect('destroy', () => {
            this._destroyed = true;
            if (this._recheckId)
                GLib.source_remove(this._recheckId);
            arts.delete(this);
            // Only one of them is a child at a time.
            for (const part of [this._placeholder, this._picture]) {
                if (!part.get_parent())
                    part.destroy();
            }
        });
    }

    /** Resizes the art to `size` CSS pixels; `radius` is its new corner radius. */
    resize(size, radius) {
        this._size = size;
        this.set_size(px(size), px(size));
        this._placeholder.icon_size = iconSize(Math.round(size * 0.42));
        this._radius = radius;
        this._key = null;
        this.setPath(this._wanted);
    }

    setPath(path, keepPrevious = true) {
        this._wanted = path;
        if (!coversShown)
            path = '';
        const key = coverKey(path);
        if (key === this._key)
            return;
        if (path !== this._path)
            this._rechecks = 0;
        this._path = path;
        this._key = key;
        if (!path) {
            this._show(null);
            return;
        }
        if (!keepPrevious)
            this._show(null);
        smallCover(path).then(cover => {
            if (key === this._key && !this._destroyed) {
                this._show(cover, {unreadable: !cover});
                if (!cover)
                    this._recheck(key);
            }
        });
    }

    /** A player may name its cover's file before it has written it all: looked at again each second for a while,
     * as nothing else says when it is done. A file written since has another `coverKey`. */
    _recheck(key) {
        if (this._recheckId || this._rechecks >= COVER_RECHECKS)
            return;
        this._rechecks++;
        this._recheckId = GLib.timeout_add(GLib.PRIORITY_LOW, 1000, () => {
            this._recheckId = 0;
            if (this._key !== key)
                return GLib.SOURCE_REMOVE;
            if (coverKey(this._path) === key)
                this._recheck(key);
            else
                this.setPath(this._wanted);
            return GLib.SOURCE_REMOVE;
        });
    }

    /** The image at `path` as the background, or the placeholder for none; an `unreadable` cover shows the bare
     * tile, as St showed one it could not load. Then emits `shown`. */
    _show(path, {unreadable = false} = {}) {
        const base = `border-radius: ${cssLength(this._radius)};`;
        if (path) {
            const uri = GLib.filename_to_uri(path, null).replace(/"/g, '%22');
            // An app's logo instead of a cover (Chrome sends its own when the
            // page has none) is shown whole, without the tile behind it.
            this._showsIcon = isIcon(path);
            const fit = this._showsIcon
                ? 'background-size: contain; background-color: transparent;'
                : 'background-size: cover;';
            this._picture.size = this._showsIcon ? 'contain' : 'cover';
            // The cover's small copy is a PNG; the cover itself, shown only when no copy could be made, may not be.
            if (this._picture.load(path)) {
                this.style = `${base} ${fit}`;
                this.child = this._picture;
                // The same picture at another radius (resized) is drawn again with the new corners.
                this._picture.queue_repaint();
            } else {
                this.style = `${base} background-image: url("${uri}"); ${fit}`;
                this.child = null;
            }
        } else {
            this._showsIcon = false;
            this.style = base;
            this.child = unreadable ? null : this._placeholder;
        }
        this.emit('shown');
    }

    /** Whether the image is an app's logo rather than a cover. */
    get showsIcon() {
        return this._showsIcon;
    }

    /** Whether it shows a cover: not the placeholder, nor an app's logo. */
    get showsCover() {
        return !this._showsIcon && this.child !== this._placeholder && Boolean(this.style?.includes('cover'));
    }
});

// Places `actor` inside its parent at the given rectangle. For `vfunc_allocate`, where setting
// position and size properties would queue another layout mid-layout.
function allocateAt(actor, x, y, width, height) {
    actor.allocate(Clutter.ActorBox.new(x, y, x + width, y + height));
}

/** Motions an alert's icon makes once as it appears: steps of [values, ms, easing].
 * Transforms only, so nothing is laid out or restyled again. */
const MOTIONS = {
    // A small hop: notifications, an answer, a new version.
    bounce: [[{scale_x: 1.18, scale_y: 1.18}, 140, 'EASE_OUT_QUAD'], [{scale_x: 1, scale_y: 1}, 260, 'EASE_OUT_BACK']],
    // Once bigger and back: the charging bolt, recording.
    pulse: [[{scale_x: 1.24, scale_y: 1.24}, 170, 'EASE_OUT_SINE'], [{scale_x: 1, scale_y: 1}, 230, 'EASE_IN_OUT_SINE']],
    // A bell ringing: a sway, a little bigger at first. Side to side rather than turned, which costs the GPU a
    // slow first frame.
    ring: [[{translation_x: -1.6, scale_x: 1.08, scale_y: 1.08}, 90, 'EASE_OUT_SINE'],
        [{translation_x: 1.6}, 110, 'EASE_IN_OUT_SINE'], [{translation_x: -1.1}, 100, 'EASE_IN_OUT_SINE'],
        [{translation_x: 0.6}, 90, 'EASE_IN_OUT_SINE'], [{translation_x: 0, scale_x: 1, scale_y: 1}, 100, 'EASE_OUT_SINE']],
    // Coming up from below as it fades in, with the alert: Caps Lock turned on.
    rise: [[{translation_y: 0, opacity: 255}, 380, 'EASE_OUT_CUBIC']],
    // Side to side, as for a wrong password: something stopped.
    shake: [[{translation_x: -3}, 60, 'EASE_OUT_SINE'], [{translation_x: 3}, 80, 'EASE_IN_OUT_SINE'],
        [{translation_x: -2}, 70, 'EASE_IN_OUT_SINE'], [{translation_x: 0}, 60, 'EASE_OUT_SINE']],
};
const REST = {scale_x: 1, scale_y: 1, translation_x: 0, translation_y: 0, opacity: 255};
/** A rise starts as the alert fades in (see FADE_IN_DELAY in island.js): later, its badge showed empty first. */
const RISE_DELAY = 120;
/** Motions waiting for their actor to be on screen (GNOME skips eases on actors that are not). */
const pendingMotions = new WeakMap();

/** Eases `props` of `actor` with Clutter's own implicit animation: `ease` without its callbacks and bookkeeping,
 * which cost a page switch a millisecond per tab. A later change to the same property takes over. */
export function easeTo(actor, props, duration, mode = Clutter.AnimationMode.EASE_OUT_QUAD) {
    actor.save_easing_state();
    actor.set_easing_duration(duration);
    actor.set_easing_mode(mode);
    actor.set(props);
    actor.restore_easing_state();
}

/** Shows or hides `actor` (a badge, a dot) softly, where it is. */
export function reveal(actor, shown) {
    if (shown === Boolean(actor._isleRevealed))
        return;
    actor._isleRevealed = shown;
    if (shown) {
        const hidden = !actor.visible;
        actor.show();
        if (hidden)
            actor.opacity = 0;
    }
    actor.ease({opacity: shown ? 255 : 0, ...timed(TOUCH.appear), onComplete: () => (actor.visible = shown)});
}

/** Runs `change` on `box`'s children, then has each that was there slide over from where it stood and each new one
 * fade in. One layout, whenever `change` would have had it; the rest moves by transform. `keyOf` tells a child made
 * again for the same thing, which stays put or fades in. */
export function reflow(box, change, keyOf = child => child) {
    const shown = () => box.get_children().filter(child => child.visible);
    if (!moves(box)) {
        change();
        return;
    }
    const before = new Map(shown().map(child => [keyOf(child), {child, x: child.allocation.x1}]));
    change();
    for (const child of shown()) {
        const was = before.get(keyOf(child));
        // Asked for its box, it is laid out now.
        const {x1} = child.get_allocation_box();
        if (was?.child === child) {
            if (was.x !== x1)
                slideBy(child, 'x', Math.round(was.x + child.translation_x - x1), 0, {duration: TOUCH.move.ms});
        } else if (was?.x !== x1) {
            child.opacity = 0;
            child.ease({opacity: 255, ...timed(TOUCH.appear)});
        }
    }
}

/** Slides `actor` along `axis` ('x' or 'y') from `from` to `to` px, in whole pixels: between two pixels a picture
 * or text is resampled and shivers. `onDone` runs on arrival; a later slide on the same axis takes over. */
export function slideBy(actor, axis, from, to, {delay = 0, duration = 0, onDone = null} = {}) {
    const key = `_isleSlide${axis}`;
    const property = `translation_${axis}`;
    actor[key]?.stop();
    actor[key] = null;
    actor[property] = from;
    if (!duration || from === to || !actor.mapped || !St.Settings.get().enable_animations) {
        actor[property] = to;
        onDone?.();
        return;
    }
    if (!actor._isleSlideWatched) {
        actor._isleSlideWatched = true;
        actor.connect('destroy', () => ['x', 'y'].forEach(each => actor[`_isleSlide${each}`]?.stop()));
    }
    const timeline = new Clutter.Timeline({actor, duration, delay, progress_mode: Clutter.AnimationMode.EASE_OUT_CUBIC});
    // Only when the whole pixel changes: each write re-places the actor's whole subtree and re-picks the pointer.
    let last = from;
    timeline.connect('new-frame', () => {
        const value = Math.round(from + (to - from) * timeline.get_progress());
        if (value !== last)
            actor[property] = last = value;
    });
    timeline.connect('completed', () => {
        actor[property] = to;
        onDone?.();
    });
    timeline.connect('stopped', () => {
        if (actor[key] === timeline)
            actor[key] = null;
    });
    actor[key] = timeline;
    timeline.start();
}

/** Plays `motion` (see `MOTIONS`) on `actor` once, `delay` ms after it is on screen; none with animations off. */
export function playMotion(actor, motion, {delay = 0} = {}) {
    const steps = MOTIONS[motion];
    actor.remove_all_transitions();
    actor.set(REST);
    const pending = pendingMotions.get(actor);
    if (pending)
        pending.run = null;
    if (!steps || !St.Settings.get().enable_animations)
        return;
    actor.set_pivot_point(0.5, 0.5);
    if (motion === 'rise') {
        actor.set({translation_y: px(5), opacity: 0});
        delay = Math.min(delay, paced(RISE_DELAY));
    }
    const run = () => {
        const scale = uiScale();
        const next = i => {
            if (i >= steps.length)
                return;
            const [values, duration, mode] = steps[i];
            // Distances are in CSS pixels.
            const scaled = Object.fromEntries(Object.entries(values).map(([key, value]) =>
                [key, key.startsWith('translation_') ? value * scale : value]));
            actor.ease({...scaled, duration, delay: i === 0 ? delay : 0, mode: Clutter.AnimationMode[mode],
                onComplete: () => next(i + 1)});
        };
        next(0);
    };
    if (actor.mapped) {
        run();
        return;
    }
    // Once, when it shows; a newer motion replaces this one.
    if (!pending) {
        const waiting = {run};
        pendingMotions.set(actor, waiting);
        actor.connect('notify::mapped', () => {
            if (actor.mapped && waiting.run) {
                const later = waiting.run;
                waiting.run = null;
                later();
            }
        });
    } else {
        pending.run = run;
    }
}

/** How long a speaker's wave takes to come or go, and the gap between waves coming in turn. */
const WAVE_MS = 180;
const WAVE_STAGGER_MS = 70;

/** A speaker whose waves come one by one as the volume rises and go as it falls. */
export const VolumeGlyph = GObject.registerClass(
class VolumeGlyph extends St.Widget {
    /** The speaker, its slashed form and three waves, stacked; `size` in CSS pixels. */
    _init({size = 16} = {}) {
        super._init({layout_manager: new Clutter.BinLayout(), x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER});
        const part = name => new St.Icon({gicon: icon(name), icon_size: iconSize(size)});
        this._body = part('isle-speaker-0-symbolic');
        this._off = part('isle-speaker-off-symbolic');
        this._off.opacity = 0;
        // Each wave grows out from the speaker's cone.
        this._waves = [1, 2, 3].map(n => {
            const wave = part(`isle-speaker-wave-${n}-symbolic`);
            wave.opacity = 0;
            wave.set_pivot_point(0.45, 0.5);
            wave.set_scale(0.6, 0.6);
            wave.on = false;
            return wave;
        });
        for (const actor of [this._body, ...this._waves, this._off])
            this.add_child(actor);
        this._count = 0;
        this._muted = false;
        // Waves to bring in once on screen: ease() skips to the end before then. The last child is mapped last.
        this._pending = false;
        this._off.connect('notify::mapped', () => {
            if (this._off.mapped && this._pending) {
                this._pending = false;
                this._sync(true);
            }
        });
    }

    /** A wave per third of `level` (0..1), none at 0, the speaker slashed when `muted`; `fresh` brings
     * the waves in one after another, for an alert just shown. */
    setLevel(level, muted, {fresh = false} = {}) {
        this._count = Math.ceil(Math.min(1, Math.max(0, level)) * 3);
        this._muted = muted;
        if (fresh) {
            for (const wave of this._waves) {
                wave.remove_all_transitions();
                wave.opacity = 0;
                wave.set_scale(0.6, 0.6);
                wave.on = false;
            }
            this._body.remove_all_transitions();
            this._off.remove_all_transitions();
            this._body.opacity = muted ? 0 : 255;
            this._off.opacity = muted ? 255 : 0;
            this._pending = !this._off.mapped;
        }
        if (!this._pending)
            this._sync(fresh);
    }

    /** Eases the waves and speaker to the level and mute state; `stagger` brings waves in one by one. */
    _sync(stagger) {
        const shown = this._muted ? 0 : this._count;
        this._waves.forEach((wave, index) => {
            const on = index < shown;
            if (on === wave.on)
                return;
            wave.on = on;
            wave.ease({
                opacity: on ? 255 : 0,
                scale_x: on ? 1 : 0.6,
                scale_y: on ? 1 : 0.6,
                delay: on && stagger ? index * WAVE_STAGGER_MS : 0,
                duration: WAVE_MS,
                mode: on ? Clutter.AnimationMode.EASE_OUT_CUBIC : Clutter.AnimationMode.EASE_IN_QUAD,
            });
        });
        const [body, off] = this._muted ? [0, 255] : [255, 0];
        if (!restsAt(this._body, 'opacity', body))
            this._body.ease({opacity: body, duration: WAVE_MS});
        if (!restsAt(this._off, 'opacity', off))
            this._off.ease({opacity: off, duration: WAVE_MS});
    }
});

/** A thin horizontal level meter. */
export const LevelBar = GObject.registerClass(
class LevelBar extends St.Widget {
    /** As wide as `width` CSS pixels at any scale. */
    _init({width, styleClass = ''}) {
        super._init({
            style_class: `isle-level ${styleClass}`,
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._fill = new St.Widget({style_class: 'isle-level-fill', width: 0});
        this.add_child(this._fill);
        /** Its width in stage pixels, from `width` in CSS pixels. */
        this._width = 0;
        this._level = 0;
        /** The delay of a grow waiting for the bar to be on screen; see `growTo`. */
        this._pendingGrow = null;
        // The fill is mapped after the bar, and ease() skips it until then.
        this._fill.connect('notify::mapped', () => {
            if (this._fill.mapped && this._pendingGrow !== null)
                this._grow();
        });
        onUiScale(this, scale => {
            this._width = width * scale;
            this.width = this._width;
            if (this._pendingGrow === null) {
                this._fill.remove_transition('width');
                this._fill.width = Math.round(this._width * this._level);
            }
        });
    }

    // Sized by its `width`; the fill inside never widens it.
    vfunc_get_preferred_width(_forHeight) {
        return [this._width, this._width];
    }

    /** Sets the level; on screen, the fill glides to it. */
    set level(value) {
        this._level = Math.min(1, Math.max(0, value));
        if (this._pendingGrow !== null)
            return;
        const fill = Math.round(this._width * this._level);
        if (restsAt(this._fill, 'width', fill))
            return;
        this._fill.remove_transition('width');
        if (this.mapped)
            this._fill.ease({width: fill, duration: 160, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
        else
            this._fill.width = fill;
    }

    /** 0..1. */
    get level() {
        return this._level;
    }

    /** Grows from empty to `value`, for an alert just shown; off screen, once shown. */
    growTo(value, {delay = 0} = {}) {
        this._fill.remove_transition('width');
        this._fill.width = 0;
        this._pendingGrow = delay;
        this.level = value;
        if (this._fill.mapped)
            this._grow();
    }

    /** Eases the fill out from empty after the waiting delay. */
    _grow() {
        const delay = this._pendingGrow;
        this._pendingGrow = null;
        this._fill.ease({
            width: Math.round(this._width * this._level),
            delay,
            duration: 500,
            mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
        });
    }

    /** CSS colour of the filled part. */
    set fillColor(color) {
        this._fill.style = `background-color: ${color};`;
    }

    /** The fill from the left edge, at its current width. */
    vfunc_allocate(box) {
        this.set_allocation(box);
        // The fill's width is the (possibly easing) value set in `level`.
        allocateAt(this._fill, 0, 0, this._fill.width, box.get_height());
    }
});

/** A horizontal slider. Emits `value-changed` while it moves and `released` with the final value. */
/** The seekbar's wave: the length of one swell, and how far from each end it sinks to nothing, in CSS pixels. */
const WAVELENGTH = 96;
const WAVE_ENDS = 28;
/** How much of the way to cava's newest levels the wave goes each frame. */
const WAVE_EASE = 0.25;
/** How far the swells drift along with each frame of the music, in radians (60 a second: a swell's length in
 * about three seconds). */
const WAVE_STEP = 0.035;

export const Slider = GObject.registerClass({
    Signals: {
        'value-changed': {param_types: [GObject.TYPE_DOUBLE]},
        'released': {param_types: [GObject.TYPE_DOUBLE]},
    },
}, class Slider extends St.Widget {
    /** `scrollStep` is how far one scroll moves it; 0 leaves scrolling to the parent. */
    _init({scrollStep = 0} = {}) {
        super._init({
            style_class: 'isle-slider',
            reactive: true,
            track_hover: true,
            x_expand: true,
            y_align: Clutter.ActorAlign.CENTER,
        });
        this._scrollStep = scrollStep;
        this._track = new St.Widget({style_class: 'isle-slider-track'});
        this._fill = new St.Widget({style_class: 'isle-slider-fill'});
        // The played part as a wave moving with the music (see `levels`), made only when first wanted.
        this._wave = null;
        this._levels = null;
        this._phase = 0;
        this._knob = new St.Widget({style_class: 'isle-slider-knob', opacity: 0});
        this.add_child(this._track);
        this.add_child(this._fill);
        this.add_child(this._knob);
        this._value = 0;
        /** The value drawn: on its way to `_value` while it glides there. */
        this._drawn = 0;
        this._glide = null;
        this._shownAt = 0;
        this.connect('notify::mapped', () => (this._shownAt = GLib.get_monotonic_time()));
        /** The fill's width last laid out, in whole pixels, and the width it was out of. */
        this._filled = null;
        this._width = 0;
        this._grab = null;
        this.connect('notify::hover', () => this._syncKnob());
        // Gone mid-drag (the screen locked): the pointer is let go.
        this.connect('destroy', () => {
            this._grab?.dismiss();
            this._grab = null;
            this._glide?.stop();
        });
    }

    /** Where it is, 0..1. */
    get value() {
        return this._value;
    }

    // The track is sized from this allocation, so the slider only takes the space its parent gives it.
    vfunc_get_preferred_width(_forHeight) {
        return [0, 0];
    }

    /** Sets the value from outside, gliding there when it is a jump; ignored while the user is dragging. */
    set value(value) {
        if (this._grab)
            return;
        this._value = Math.min(1, Math.max(0, value || 0));
        const shownFor = (GLib.get_monotonic_time() - this._shownAt) / 1000;
        if (moves(this) && glides(this._width * (this._value - this._drawn), shownFor))
            this._glideThere();
        else if (!this._glide)
            this._draw(this._value);
    }

    /** Glides to the value from where it is drawn: a layout a frame of the slider alone, as a drag's. */
    _glideThere() {
        this._glide?.stop();
        const from = this._drawn;
        const glide = this._glide = new Clutter.Timeline({actor: this, duration: TOUCH.move.ms,
            progress_mode: Clutter.AnimationMode[TOUCH.move.curve]});
        glide.connect('new-frame', () => this._draw(from + (this._value - from) * glide.get_progress()));
        glide.connect('stopped', () => (this._glide = null));
        glide.start();
    }

    /** Draws `value`: laid out again only when the fill moves a pixel, not on each tick of a playing song. */
    _draw(value) {
        this._drawn = value;
        if (Math.round(this._width * value) !== this._filled)
            this.queue_relayout();
    }

    /** Goes to `value` at once: the user's own hand. */
    _put(value) {
        this._glide?.stop();
        this._value = this._drawn = Math.min(1, Math.max(0, value));
        this.queue_relayout();
    }

    /** The music's levels (0..1 each, from cava) to draw the played part as a wave with, or null for the plain
     * line. Each new set moves the wave on a step. */
    set levels(levels) {
        if (!levels && !this._levels)
            return;
        // Eased towards each new frame, so the swells glide rather than jump.
        this._levels = levels && this._levels?.length === levels.length
            ? levels.map((level, i) => this._levels[i] + (level - this._levels[i]) * WAVE_EASE)
            : levels;
        if (levels && !this._wave) {
            this._wave = new St.DrawingArea({style_class: 'isle-slider-wave'});
            this._wave.connect('repaint', area => this._drawWave(area));
            this.insert_child_above(this._wave, this._fill);
            this.queue_relayout();
        }
        this._fill.visible = !levels;
        if (!this._wave)
            return;
        this._wave.visible = Boolean(levels);
        if (this._waving !== Boolean(levels)) {
            this._waving = Boolean(levels);
            this._syncKnob();
        }
        if (levels) {
            this._phase = (this._phase + WAVE_STEP) % (2 * Math.PI);
            this._wave.queue_repaint();
        }
    }

    /** The played part, from the left to the knob: the plain line, its lower edge still, its upper edge rising in
     * soft swells as loud as the music is, which drift along and sink to nothing at both ends. */
    _drawWave(area) {
        const cr = area.get_context();
        const [width, height] = area.get_surface_size();
        const played = Math.round(width * this._drawn);
        const line = px(4);
        if (played > 0 && this._levels) {
            const color = area.get_theme_node().get_foreground_color();
            cr.setSourceRGBA(color.red / 255, color.green / 255, color.blue / 255, color.alpha / 255);
            const middle = height / 2;
            // The line itself, as the plain fill draws it.
            cr.setLineWidth(line);
            cr.setLineCap(1); // round
            cr.moveTo(Math.min(line / 2, played / 2), middle);
            cr.lineTo(Math.max(played - line / 2, played / 2), middle);
            cr.stroke();
            // The swells on top of it, up to the slider's own top.
            const top = middle - line / 2;
            const most = Math.max(0, top - px(1));
            const wavelength = px(WAVELENGTH);
            const ends = px(WAVE_ENDS);
            const step = Math.max(1, px(1));
            // Between the line's round ends, which stay as they are.
            const from = line / 2, span = Math.max(0, played - line);
            const loudest = loudestOf(this._levels);
            cr.moveTo(from, top + 1);
            for (let x = 0; ; x = Math.min(span, x + step)) {
                // Eased to nothing at the ends, not cut.
                const near = Math.min(1, x / ends, (span - x) / ends);
                const taper = near * near * near * (near * (near * 6 - 15) + 10);
                const swell = 0.55 + 0.45 * Math.sin((2 * Math.PI * x) / wavelength - this._phase);
                cr.lineTo(from + x, top - most * taper * swell * waveLevel(this._levels, span > 0 ? x / span : 0, loudest));
                if (x >= span)
                    break;
            }
            cr.lineTo(from + span, top + 1);
            cr.closePath();
            cr.fill();
        }
        cr.$dispose();
    }

    /** The knob shows while hovered or dragged. */
    _syncKnob() {
        // Also while the wave moves: it ends at the knob.
        this._knob.ease({opacity: this.hover || this._grab || this._waving ? 255 : 0, duration: 120});
    }

    /** Track, fill and knob laid out by hand, the knob centred on the value. */
    vfunc_allocate(box) {
        this.set_allocation(box);
        const [width, height] = [box.get_width(), box.get_height()];
        const trackHeight = px(4);
        const y = Math.round((height - trackHeight) / 2);
        this._width = width;
        this._filled = Math.round(width * this._drawn);
        allocateAt(this._track, 0, y, width, trackHeight);
        allocateAt(this._fill, 0, y, this._filled, trackHeight);
        if (this._wave) {
            allocateAt(this._wave, 0, 0, width, height);
            this._wave.queue_repaint();
        }
        const knob = px(12);
        allocateAt(this._knob, Math.round(width * this._drawn - knob / 2), Math.round((height - knob) / 2), knob, knob);
    }

    /** Sets the value under the pointer and emits `value-changed`. */
    _moveTo(event) {
        const [x] = event.get_coords();
        const [ok, localX] = this.transform_stage_point(x, 0);
        this._put(ok ? localX / this.width : this._value);
        this.emit('value-changed', this._value);
    }

    /** Grabs the pointer, so a drag carries on outside the slider. */
    vfunc_button_press_event(event) {
        // A second button pressed mid-drag keeps the one grab.
        this._grab ??= global.stage.grab(this);
        this._moveTo(event);
        return Clutter.EVENT_STOP;
    }

    /** Follows the pointer while dragging. */
    vfunc_motion_event(event) {
        if (!this._grab)
            return Clutter.EVENT_PROPAGATE;
        this._moveTo(event);
        return Clutter.EVENT_STOP;
    }

    /** Lets go and emits `released` with the final value. */
    vfunc_button_release_event(event) {
        if (!this._grab)
            return Clutter.EVENT_PROPAGATE;
        this._grab.dismiss();
        this._grab = null;
        this._moveTo(event);
        this._syncKnob();
        this.emit('released', this._value);
        return Clutter.EVENT_STOP;
    }

    /** Moves by `scrollStep` and emits both signals, as a scroll has no release. */
    vfunc_scroll_event(event) {
        if (!this._scrollStep)
            return Clutter.EVENT_PROPAGATE;
        const direction = event.get_scroll_direction();
        let delta = 0;
        if (direction === Clutter.ScrollDirection.UP || direction === Clutter.ScrollDirection.RIGHT)
            delta = this._scrollStep;
        else if (direction === Clutter.ScrollDirection.DOWN || direction === Clutter.ScrollDirection.LEFT)
            delta = -this._scrollStep;
        else if (direction === Clutter.ScrollDirection.SMOOTH)
            delta = -event.get_scroll_delta()[1] * this._scrollStep;
        if (!delta)
            return Clutter.EVENT_STOP;
        this._put(this._value + delta);
        this.emit('value-changed', this._value);
        this.emit('released', this._value);
        return Clutter.EVENT_STOP;
    }
});

/** Coloured dots for what is in use: green camera, orange microphone, blue screen sharing. */
export const PrivacyDots = GObject.registerClass(
class PrivacyDots extends St.BoxLayout {
    /** A hidden dot per kind, always in the same order. */
    _init() {
        super._init({style_class: 'isle-privacy-dots', y_align: Clutter.ActorAlign.CENTER, visible: false});
        this._dots = {};
        // `phone`: the Shelf shared with a phone, a port open on the network.
        for (const kind of ['camera', 'microphone', 'screenShare', 'phone']) {
            const dot = new St.Widget({style_class: `isle-privacy-dot ${kind}`, visible: false, y_align: Clutter.ActorAlign.CENTER});
            dot.set_pivot_point(0.5, 0.5);
            this._dots[kind] = dot;
            this.add_child(dot);
        }
    }

    /** Shows a dot for each of `privacy`'s camera, microphone, screenShare and phone. */
    update(privacy) {
        for (const [kind, dot] of Object.entries(this._dots)) {
            const on = Boolean(privacy[kind]);
            if (on === dot.visible)
                continue;
            if (on) {
                dot.set_scale(0.4, 0.4);
                dot.opacity = 0;
                dot.show();
                dot.ease({scale_x: 1, scale_y: 1, opacity: 255, duration: 250, mode: Clutter.AnimationMode.EASE_OUT_BACK});
            } else {
                dot.hide();
            }
        }
        this.visible = Object.values(this._dots).some(dot => dot.visible);
    }
});

/** A red dot that breathes slowly while a screen recording runs. */
export const RecordingDot = GObject.registerClass(
class RecordingDot extends St.Widget {
    /** Breathes again each time it is shown. */
    _init() {
        super._init({style_class: 'isle-recording-dot', y_align: Clutter.ActorAlign.CENTER});
        this._timer = 0;
        this.connect('notify::mapped', () => this._breathe());
        this.connect('destroy', () => this._timer && GLib.source_remove(this._timer));
    }

    /** Starts the slow fade in and out; off screen it rests fully lit. */
    _breathe() {
        if (this._timer)
            GLib.source_remove(this._timer);
        this._timer = 0;
        this.opacity = 255;
        if (!this.mapped || !St.Settings.get().enable_animations)
            return;
        const start = GLib.get_monotonic_time();
        this._timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, Math.round(DOT_STEP_MS), () => {
            // Down and up again, eased in and out (as a sine).
            const phase = ((GLib.get_monotonic_time() - start) / 1000 / DOT_FADE_MS) % 2;
            const t = (1 - Math.cos(Math.PI * phase)) / 2;
            this.opacity = Math.round(255 - (255 - DOT_LOW) * t);
            return GLib.SOURCE_CONTINUE;
        });
    }
});
