// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import PangoCairo from 'gi://PangoCairo';
import St from 'gi://St';

import {paletteFor} from './bot.js';
import {BotIcon} from './botIcon.js';
import {cssLength, displayScale, iconSize, onUiScale, px, uiScale} from './compat.js';
import {fitSigns} from './barRules.js';
import * as Format from './format.js';
import * as Palette from './palette.js';
import * as Cava from './cava.js';
import {listener} from './cavaCore.js';
import * as Playback from './playback.js';
import * as Theme from './theme.js';
import {PLAIN, agentOf, closed, foremost, look, nextGone, planUsed, ringPlans, said, tally, tasksDone} from './agentRules.js';
import {AgentSide} from './agentMarks.js';
import {closedCount, countTotal, spentNow, timedParts, titleRoom} from './taskRules.js';
import {TaskStore, today} from './taskStore.js';
import {watchClock} from './wallClock.js';
import {leftOf} from './timerRules.js';
import {Art, Bars, PrivacyDots, RecordingDot, Ring, icon, listDot, restsAt} from './widgets.js';

/** Sizes hanging below the top bar, and inside it with smaller text, in CSS pixels. `clock` is the island with
 * nothing beside the clock. Every sign is the height of the line of the time beside it (17 px type), on its centre
 * line: the ring and the cover `art`, the bars as wide; an icon's ink (the bell, a call's phone) fills less of its
 * box, as a symbol's does. */
const SIZES = {
    hanging: {clock: 124, art: 18, artRadius: 5, moon: 14, call: 16, bot: 15.5},
    inBar: {clock: 116, art: 18, artRadius: 5, moon: 14, call: 16, bot: 15.5},
    pillInBar: {clock: 116, art: 18, artRadius: 5, moon: 14, call: 16, bot: 15.5},
};
/** The same with Settings → Size on Large: the bar 2 px taller (34 px, the island 30), every sign and the type larger
 * with it. */
const LARGE_SIZES = {
    hanging: {clock: 136, art: 20, artRadius: 5, moon: 16, call: 16, bot: 17},
    inBar: {clock: 128, art: 20, artRadius: 5, moon: 16, call: 16, bot: 17},
    pillInBar: {clock: 128, art: 20, artRadius: 5, moon: 16, call: 16, bot: 17},
};
/** How far in from its end of the closed island every sign, and a text's ink, is (CSS px): the same at both ends. */
const EDGE_INK = 8;
/** Both sides are as wide as the wider needs, this far from the time (CSS px), so the time is in the island's middle.
 * The bell of Do Not Disturb goes in the left gap, BELL_GAP at least from the sign and the time. */
const SIDE_GAP = 14;
const BELL_GAP = 6;
/** The island's height below the top bar, or in it, until it is laid out (see `vfunc_allocate`). */
const PILL_HEIGHT = {hanging: 32, inBar: 28};
/** The clock alone in a pill (Settings → Shape), which needs not hold the bar's middle as the notch does: narrower. */
const PILL_CLOCK = {hanging: 92, inBar: 88};
const LARGE_PILL_CLOCK = {hanging: 100, inBar: 96};
/** The room each side of the time (and the day before it) at least, in CSS pixels: past the clock's own width, the
 * island grows by what it shows, by this much each side. */
const CLOCK_SIDE = {hanging: 26, inBar: 24};
const LARGE_CLOCK_SIDE = {hanging: 28, inBar: 26};
/** The song's title and artist in the clock's place (Settings) take this much at most, in CSS pixels; past it they
 * are cut short. */
const SONG_MAX = 200;
/** The title of the task being timed is cut short to the width of the side opposite, but never to less than this, in
 * CSS pixels (see `titleRoom`). */
const TITLE_LEAST = 64;
/** With only its time on the closed island, a task's title shows this long as its timing starts (ms). */
const INTRODUCTION_MS = 4000;
/** Its dot's size, as in the stylesheet. */
const TRACK_DOT = 10;
/** Room each side of the figure in the tile of the tasks left, at least, in CSS pixels. */
const TILE_SIDE = 2;
/** Under that figure, a dot for each list: their size, the room between them and over them, in CSS pixels; and the
 * smallest tile that holds them, under which there is only the figure. */
const TILE_DOT = 4;
const TILE_DOT_GAP = 1;
const TILE_GAP = 2;
const TILE_WITH_DOTS = 16;
/** A new song: the cover and title fade out, the island takes its new width, and they fade back in (ms). */
const SONG_OUT_MS = 160;
const SONG_IN_DELAY_MS = 200;
const SONG_IN_MS = 320;
/** What rests is this opaque: the music bars while the song is paused, the timer's ring while it is. */
const PAUSED_OPACITY = 110;
/** How often the timer's ring is redrawn where the time left is not beside it; it moves too slowly to need more. */
const RING_REFRESH_S = 5;
/** The focus timer's colour: while focusing orange on black and white on glass, where orange sits badly on what
 * shows through; green on a break. */
export function timerColor(phase) {
    if (phase !== 'focus' && phase !== 'idle')
        return Palette.GREEN;
    return Theme.translucent() ? Palette.WHITE : Palette.ORANGE;
}

/** Text is measured laid out this many times as large: its type's hinting then rounds nothing that shows. */
const MEASURE_SCALE = 8;
let measureContext = null;

/** How wide `label`'s text is in its stylesheet's px (Text Size's zoom already in them), as St draws it (its font,
 * figures and letter spacing), but the same at every display scale: at 2. */
function textWidth(label) {
    measureContext ??= PangoCairo.FontMap.get_default().create_context();
    const node = label.get_theme_node();
    const font = node.get_font().copy();
    if (font.get_size_is_absolute())
        font.set_absolute_size(font.get_size() * MEASURE_SCALE);
    else
        font.set_size(font.get_size() * MEASURE_SCALE);
    const layout = Pango.Layout.new(measureContext);
    layout.set_font_description(font);
    const attributes = new Pango.AttrList();
    const features = node.get_font_features();
    if (features)
        attributes.insert(Pango.attr_font_features_new(features));
    attributes.insert(Pango.attr_letter_spacing_new(Math.round(node.get_letter_spacing() * MEASURE_SCALE * Pango.SCALE)));
    layout.set_attributes(attributes);
    layout.set_text(label.text, -1);
    return layout.get_extents()[1].width / Pango.SCALE / MEASURE_SCALE;
}

/** `width` stage px as the next even width in whole CSS px, in stage px: centred to the pixel, and as wide at every
 * scale. */
function evenWidth(width) {
    return px(2 * Math.ceil(width / uiScale() / 2));
}

/** `art` at `size` with corners of `radius` (CSS px), resized only when either differs: a resize loads its cover
 * again. A cover moving between the right end (square) and a capsule (round) may keep its size, not its corners. */
function reshape(art, size, radius) {
    if (art._size !== size || art._radius !== radius)
        art.resize(size, radius);
}

/** Lays each child at its own size, centred, even past its box: a time fading out as a narrower one fades in
 * (the clock giving way to a recording's length) keeps its place, centred, rather than being pushed aside. */
const CentreLayout = GObject.registerClass(
class CentreLayout extends Clutter.LayoutManager {
    vfunc_get_preferred_width(container, _forHeight) {
        // No least width: given less (a wider time still fading out), it lets its child run past its edges.
        const widths = container.get_children().filter(child => child.visible).map(child => child.get_preferred_width(-1));
        return [0, Math.max(0, ...widths.map(([, natural]) => natural))];
    }

    vfunc_get_preferred_height(container, _forWidth) {
        const heights = container.get_children().filter(child => child.visible).map(child => child.get_preferred_height(-1));
        return [Math.max(0, ...heights.map(([min]) => min)), Math.max(0, ...heights.map(([, natural]) => natural))];
    }

    vfunc_allocate(container, box) {
        for (const child of container.get_children().filter(each => each.visible)) {
            const [, width] = child.get_preferred_width(-1);
            const [, height] = child.get_preferred_height(width);
            const x = Math.round(box.x1 + (box.get_width() - width) / 2), y = Math.round(box.y1 + (box.get_height() - height) / 2);
            child.allocate(new Clutter.ActorBox({x1: x, y1: y, x2: x + width, y2: y + height}));
        }
    }
});

/** Lays its label at its own size at the box's end, its last stroke (its ink, not its advance) on the end: the
 * minutes left end as far in from the island's end as the ring opposite begins from its start. */
const InkEndLayout = GObject.registerClass(
class InkEndLayout extends CentreLayout {
    vfunc_allocate(container, box) {
        const label = container.get_first_child();
        const [, width] = label.get_preferred_width(-1);
        const [, height] = label.get_preferred_height(width);
        // Pango's extents in the layout's units: the room after the ink, at the label's size.
        const [ink, logical] = label.clutter_text.get_layout().get_pixel_extents();
        const after = logical.width ? (logical.x + logical.width - ink.x - ink.width) * width / logical.width : 0;
        const x = Math.round(box.x2 - width + after), y = Math.round(box.y1 + (box.get_height() - height) / 2);
        label.allocate(new Clutter.ActorBox({x1: x, y1: y, x2: x + width, y2: y + height}));
    }
});

/** Lays a figure over a row (its dots), centred together by what is seen: the figure's ink, not its line, which has
 * room above and below that would push the two apart and off the middle. */
const FigureLayout = GObject.registerClass(
class FigureLayout extends CentreLayout {
    vfunc_allocate(container, box) {
        const [label, row] = container.get_children();
        const [, width] = label.get_preferred_width(-1);
        const [, height] = label.get_preferred_height(width);
        // As in `InkEndLayout`: Pango's extents, at the label's size.
        const [ink, logical] = label.clutter_text.get_layout().get_pixel_extents();
        const scale = logical.height ? height / logical.height : 1;
        const [, rowWidth] = row.get_preferred_width(-1);
        const [, rowHeight] = row.get_preferred_height(rowWidth);
        const below = row.visible ? Math.round(px(TILE_GAP)) + rowHeight : 0;
        const top = Math.round(box.y1 + (box.get_height() - ink.height * scale - below) / 2);
        const x = Math.round(box.x1 + (box.get_width() - ink.width * scale) / 2 - ink.x * scale);
        const y = Math.round(top - ink.y * scale);
        label.allocate(new Clutter.ActorBox({x1: x, y1: y, x2: x + width, y2: y + height}));
        const rowX = Math.round(box.x1 + (box.get_width() - rowWidth) / 2);
        const rowY = Math.round(top + ink.height * scale + below - rowHeight);
        row.allocate(new Clutter.ActorBox({x1: rowX, y1: rowY, x2: rowX + rowWidth, y2: rowY + rowHeight}));
    }
});

/** The closed island's contents; emits `width-changed` when it needs another width. */
export const CompactView = GObject.registerClass({
    Signals: {'width-changed': {}},
}, class CompactView extends St.Widget {
    /** `privacy` and `call` are the shell's recording and call watchers. */
    _init(daemon, settings, privacy, call) {
        super._init({
            style_class: 'isle-compact',
            layout_manager: new Clutter.BinLayout(),
        });
        this._daemon = daemon;
        this._settings = settings;
        this._privacy = privacy;
        this._call = call;
        this._idle = false;
        this._inBar = false;
        /** In a pill (Settings → Shape): its ends as round as half its height (see `_fit`). */
        this._pill = false;
        this._timeouts = {};

        const row = new St.BoxLayout({style_class: 'isle-compact-row', x_expand: true, y_expand: true});
        this._row = row;
        this.add_child(row);

        // Each side's padding is its gap to the centre; `_fit` makes both as wide as the wider side. A sign sits
        // centred in a square as big as the cover at the island's end, so a round one is concentric with it.
        this._left = new St.Bin({style_class: 'isle-compact-slot isle-compact-start', x_expand: false, y_align: Clutter.ActorAlign.CENTER});
        this._lead = new St.Bin({x_expand: false, y_align: Clutter.ActorAlign.CENTER});
        // Next to the clock: the first activity, with an agent outside it; or what goes with it (a song's bars, the timer's
        // time) while an agent has the right side.
        this._beside = new St.Bin({x_expand: false, y_align: Clutter.ActorAlign.CENTER, visible: false});
        this._start = new St.BoxLayout({style_class: 'isle-compact-trail', x_expand: true, x_align: Clutter.ActorAlign.START,
            y_align: Clutter.ActorAlign.CENTER});
        this._start.add_child(this._lead);
        this._start.add_child(this._beside);
        this._left.child = this._start;
        // The timer: a ring running down with its phase, the time left opposite it, or the privacy dots.
        this._ring = new Ring({size: 20, lineWidth: 2.5, hand: true});
        this._art = new Art({size: 24, radius: 6});
        this._dot = new St.Widget({style_class: 'isle-unseen-dot', y_align: Clutter.ActorAlign.CENTER});
        this._recordingDot = new RecordingDot();
        // A call: a green phone, and on the right a red microphone while it is muted.
        this._phone = new St.Icon({gicon: icon('isle-phone-symbolic'), icon_size: iconSize(15), style_class: 'isle-call-icon', y_align: Clutter.ActorAlign.CENTER});
        this._micOff = new St.Icon({gicon: icon('isle-mic-off-symbolic'), icon_size: iconSize(15), style_class: 'isle-call-muted', y_align: Clutter.ActorAlign.CENTER});
        // How long the call has lasted ("4:12"), counted while it shows (see `_tickCall`): after its phone, or with
        // nothing else on the right there, as the timer's time left, so the island is no wider than both need.
        this._callTime = new St.Label({style_class: 'isle-compact-countdown isle-call-icon', y_align: Clutter.ActorAlign.CENTER});
        this._callTime.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        this._callSign = new St.BoxLayout({style_class: 'isle-compact-call', y_align: Clutter.ActorAlign.CENTER});
        this._callSign.add_child(this._phone);
        this._callSign.add_child(this._callTime);
        // isled is not running: what needs it cannot work (see the controller's service watch).
        this._serviceDown = new St.Icon({gicon: icon('dialog-warning-symbolic'), icon_size: iconSize(15), style_class: 'isle-compact-warning', y_align: Clutter.ActorAlign.CENTER});
        // The assistant at work with the island closed: still, but for a blink and a glance every few seconds.
        // In a slot as big as the cover's, as far in from the edge; a little smaller, as a solid shape looks bigger.
        this._assistant = new BotIcon(SIZES.hanging.art, this._botLook(), {body: SIZES.hanging.bot});
        this._assistant.y_align = Clutter.ActorAlign.CENTER;
        this._botLookChanged = ['bot-shape', 'bot-color', 'bot-glow'].map(key =>
            settings.connect(`changed::${key}`, () => (this._assistant.look = this._botLook())));

        const center = new St.Widget({layout_manager: new CentreLayout(), x_expand: true});
        this._center = center;
        const times = new St.Widget({layout_manager: new CentreLayout(), y_align: Clutter.ActorAlign.CENTER});
        // The day before the time (Settings), quieter; the time and, with a 12-hour clock, a smaller AM or PM: each
        // its own label, so each keeps its own size. The day goes beside an activity, where the room is the sides'.
        this._clockDate = new St.Label({style_class: 'isle-compact-date', y_align: Clutter.ActorAlign.END, visible: false});
        this._clockTime = new St.Label({style_class: 'isle-compact-clock', y_align: Clutter.ActorAlign.END});
        this._meridiem = new St.Label({style_class: 'isle-compact-meridiem', y_align: Clutter.ActorAlign.END, visible: false});
        this._clock = new St.BoxLayout({style_class: 'isle-compact-clock-row', x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER});
        this._clock.add_child(this._clockDate);
        this._clock.add_child(this._clockTime);
        this._clock.add_child(this._meridiem);
        // How long the screen has been recording, in place of the clock. A call keeps the clock.
        this._elapsed = new St.Label({style_class: 'isle-compact-clock', x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER, visible: false});
        // Never "1:0…": the one fading out may be wider than the room left for the one fading in.
        for (const time of [this._clockDate, this._clockTime, this._meridiem, this._elapsed])
            time.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        // The playing song's title and artist, in place of the clock (Settings): one label, so it is cut as one.
        this._song = new St.Label({style_class: 'isle-compact-song', x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER, visible: false});
        this._song.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        /** The song shown ("title\nartist"), and the one a fade is making way for (see `_refresh`). */
        this._track = '';
        this._nextTrack = null;
        /** The clock alone with its sides (see CLOCK_SIDE), in stage pixels; 0 beside an activity. See `_fit`. */
        this._clockWidth = 0;
        times.add_child(this._clock);
        times.add_child(this._elapsed);
        times.add_child(this._song);
        // Do Not Disturb: a crossed-out bell (`_moon`, as it was one) before the time (or what takes its place), whatever the sides hold.
        this._moon = new St.Icon({gicon: icon('isle-bell-off'), icon_size: iconSize(14), style_class: 'isle-dnd-moon', y_align: Clutter.ActorAlign.CENTER, visible: false});
        // As wide as the moon after the time, so the time itself is centred and the moon hangs before it.
        this._moonBalance = new St.Widget({visible: false});
        this._centerRow = new St.BoxLayout({style_class: 'isle-compact-clock-box', x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER});
        this._centerRow.add_child(this._moon);
        this._centerRow.add_child(times);
        this._centerRow.add_child(this._moonBalance);
        center.add_child(this._centerRow);

        // The right side: its sign in a square as the left's (or the timer's time), then the privacy dots, at the
        // island's end; its x_expand only aligns it in the side, which is told not to expand.
        this._rightSide = new St.Bin({style_class: 'isle-compact-slot isle-compact-end', x_expand: false, y_align: Clutter.ActorAlign.CENTER});
        this._trail = new St.BoxLayout({style_class: 'isle-compact-trail', x_expand: true, x_align: Clutter.ActorAlign.END,
            y_align: Clutter.ActorAlign.CENTER});
        this._rightSide.child = this._trail;
        // Up to three signs, the last at the island's end: `_right` the first, shown whenever any is.
        this._rightSlots = [0, 1, 2].map(() => new St.Bin({x_expand: false, y_align: Clutter.ActorAlign.CENTER, visible: false}));
        [this._right] = this._rightSlots;
        for (const slot of this._rightSlots)
            this._trail.add_child(slot);
        this._privacyDots = new PrivacyDots();
        this._trail.add_child(this._privacyDots);
        this._bars = new Bars({height: 14});
        // The agents' sessions: one agent's logo and marks a side each, or two agents a side each (see `_syncAgents`).
        this._agentsLeft = new AgentSide();
        this._agentsRight = new AgentSide({end: true});
        this._agents = [];
        this._agentsSeen = new Map();
        /** The tasks left, a side each (see `closedCount`). */
        this._tasks = new TaskStore(daemon, settings);
        this._countLeft = new St.BoxLayout({style_class: 'isle-compact-counts', y_align: Clutter.ActorAlign.CENTER});
        this._countRight = new St.BoxLayout({style_class: 'isle-compact-counts', y_align: Clutter.ActorAlign.CENTER,
            x_align: Clutter.ActorAlign.END});
        this._counted = null;
        // While a song leads and nothing else shows, in place of its bars: how many in all over their lists' colours, in
        // a tile as the cover's.
        this._countTile = new St.Widget({style_class: 'isle-art', layout_manager: new FigureLayout(), y_align: Clutter.ActorAlign.CENTER});
        this._countTotal = new St.Label({style_class: 'isle-compact-count-total'});
        this._countTotal.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        this._countDots = new St.BoxLayout({style: `spacing: ${TILE_DOT_GAP}px;`});
        this._countTile.add_child(this._countTotal);
        this._countTile.add_child(this._countDots);
        // The task being timed: its mark (its list's colour, a ring filling toward its estimate if it has one), its title
        // and its time. `_trackStart` holds what is left of the clock, `_trackFinish` what is right of it: see `timedParts`.
        this._tracked = null;
        this._trackRing = new Ring({size: 20, lineWidth: 2.5});
        this._trackDot = new St.Widget({style_class: 'isle-list-dot isle-compact-track-dot', y_align: Clutter.ActorAlign.CENTER});
        this._trackMarks = new St.Widget({layout_manager: new Clutter.BinLayout(), y_align: Clutter.ActorAlign.CENTER});
        this._trackTitle = new St.Label({style_class: 'isle-compact-song', y_align: Clutter.ActorAlign.CENTER});
        this._trackTitle.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        this._trackStart = new St.BoxLayout({style_class: 'isle-compact-track', y_align: Clutter.ActorAlign.CENTER});
        this._trackMarks.add_child(this._trackRing);
        this._trackMarks.add_child(this._trackDot);
        this._trackTime = new St.Label({style_class: 'isle-compact-countdown', y_align: Clutter.ActorAlign.CENTER});
        this._trackTime.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        this._trackEnd = new St.Widget({layout_manager: new InkEndLayout(), y_align: Clutter.ActorAlign.CENTER});
        this._trackEnd.add_child(this._trackTime);
        this._trackFinish = new St.BoxLayout({style_class: 'isle-compact-track', y_align: Clutter.ActorAlign.CENTER});
        /** The task whose title was shown as its timing started, or is being (`_introducing`): see `_introduce`. */
        this._introduced = null;
        this._introducing = false;
        // The timer alone: the time left on the right ("17:32"), in its colour, as the ring on the left runs down.
        this._countdown = new St.Label({style_class: 'isle-compact-countdown', y_align: Clutter.ActorAlign.CENTER});
        this._countdown.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        // At the island's end, its ink as far in as the ring's opposite (see `InkEndLayout`).
        this._minutes = new St.Widget({layout_manager: new InkEndLayout(), y_align: Clutter.ActorAlign.CENTER});
        this._minutes.add_child(this._countdown);
        // The next activity's sign: the timer's ring, a song's cover, a call's green phone (its length is on the open
        // island's pages).
        this._secondRing = new Ring({size: 20, lineWidth: 2.5, hand: true});
        this._secondArt = new Art({size: 24, radius: 6});
        this._secondPhone = new St.Icon({gicon: icon('isle-phone-symbolic'), icon_size: iconSize(15), style_class: 'isle-call-icon', y_align: Clutter.ActorAlign.CENTER});
        // With Split pills, a third activity's sign in a capsule of its own: the music or the timer (a call comes
        // before both, a recording before all).
        this._thirdRing = new Ring({size: 20, lineWidth: 2.5, hand: true});
        this._thirdArt = new Art({size: 24, radius: 6});
        /** The width the island needs for both sides around the centre, in stage pixels (0: no activity). */
        this._contentWidth = 0;
        /** The island's height where the signs sit, in stage pixels, once laid out; and the inset it gives. */
        this._pillHeight = 0;
        this._inset = -1;
        // The sides are told not to expand, or their children's x_expand (which the alignment needs) would widen them.
        for (const actor of [this._ring, this._art, this._dot, this._recordingDot, this._callSign, this._bars, this._micOff,
            this._serviceDown, this._assistant, this._secondRing, this._secondArt, this._secondPhone, this._thirdRing, this._thirdArt,
            this._minutes, this._countTile, this._trackStart, this._trackFinish, this._trackEnd, this._trackRing, this._trackDot])
            actor.set({x_align: Clutter.ActorAlign.CENTER, x_expand: true});

        row.add_child(this._left);
        row.add_child(center);
        row.add_child(this._rightSide);
        // Split pills' capsules after the row's end: each sign placed by hand at its round capsule's middle (see `_fit`).
        this._secondary = new St.Widget({visible: false, x_expand: false, y_align: Clutter.ActorAlign.CENTER});
        row.add_child(this._secondary);
        this._tertiary = new St.Widget({visible: false, x_expand: false, y_align: Clutter.ActorAlign.CENTER});
        row.add_child(this._tertiary);

        this._daemonChanged = daemon.connect('changed', (_daemon, key) => {
            if (['nowPlaying', 'pomodoro', 'share'].includes(key) ||
                (['tasks', 'taskLists'].includes(key) && this._settings.get_boolean('tasks-count')) ||
                (key === 'taskLists' && this._settings.get_boolean('super-productivity')))
                this._refresh();
            else if (['agentSessions', 'usage'].includes(key) && this._syncAgents())
                this._refresh();
        });
        for (const key of ['tasks-timer', 'tasks-count', 'tasks-show', 'task-list-order', 'online-tasks', 'super-productivity'])
            settings.connectObject(`changed::${key}`, () => this._refresh(), this);
        for (const key of ['agent-sessions', 'agent-marks', 'agent-ring', 'agent-ring-account', 'usage-warn', 'usage-critical'])
            settings.connectObject(`changed::${key}`, () => this._syncAgents() && this._refresh(), this);
        settings.connectObject('changed::standalone-island', () => this._refresh(), this);
        this._settingsChanged = settings.connect('changed::privacy-indicators', () => this._refresh());
        this._songChanged = settings.connect('changed::compact-song-title', () => this._refresh());
        this._followsMusic = false;
        // Cava hearing nothing while the song plays (it listens elsewhere than the player sounds): the bars dance by
        // themselves rather than lie flat, until it hears the music.
        const heard = listener();
        this._onLevels = levels => {
            if (!this._gone)
                this._bars.levels = heard(levels, GLib.get_monotonic_time() / 1000);
        };
        this._barsChanged = settings.connect('changed::bars-follow-music', () => this._syncBars());
        this._bars.connect('notify::mapped', () => this._syncBars());
        this._dateChanged = settings.connect('changed::clock-date', () => {
            this._tickClock();
            this._refit();
        });
        this._pagesChanged = settings.connect('changed::hidden-pages', () => this._refresh());
        this._privacyChanged = privacy.connect('changed', () => this._refresh());
        this._callChanged = call.connect('changed', () => this._refresh());
        // Music bars only dance, and the recording's time and the timer's ring only move, while this view is on screen.
        this.connect('notify::mapped', () => {
            this._syncBars();
            this._tickRecording();
            this._tickCall();
            this._refreshRing();
            this._tickTracked();
            this._tickIntroduction();
            // Measure what could not be off the stage: the sides and the centre.
            if (this.mapped)
                this._refit();
        });
        this._tickClock();
        this._stopClock = watchClock(() => this._tickClock());
        this._refresh();
        // Another scale: the signs sized for it first (their own updates may come after this one), then measured.
        onUiScale(this, () => {
            this._sizeSigns();
            this._refresh();
        }, {now: false});
        this.connect('destroy', () => this._onDestroy());
    }

    /** The theme changed (the island asks, see its `refreshTheme`): the timer's colours follow it. */
    syncTheme() {
        this._agentsKey = this._agentsDrawn = null;
        this._syncAgents();
        this._refresh();
    }

    /** The time (and day) kept clear, its room kept, with Settings' Clock in the island off (#62): the island as wide
     * as ever, with nothing in it but what comes and goes. */
    set clockAway(away) {
        if (away === Boolean(this._clockAway))
            return;
        this._clockAway = away;
        this._syncMoon();
        this._fit();
        const opacity = away ? 0 : 255;
        const animate = this.mapped && St.Settings.get().enable_animations;
        for (const time of [this._clockDate, this._clockTime, this._meridiem]) {
            time.remove_transition('opacity');
            if (animate)
                time.ease({opacity, duration: 200, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
            else
                time.opacity = opacity;
        }
    }

    set split(enabled) {
        if (enabled === this._split)
            return;
        this._split = enabled;
        this._refresh();
    }

    /** The page of the sign at stage point (`x`, `y`): the timer's ring or countdown, the song's cover or bars, the
     * call, the bell or the unseen dot. Null over the clock or between signs: the island then opens as it sees fit. */
    pageUnder(x, y) {
        const signs = [
            ['reminders', [this._trackTitle, this._trackEnd, this._trackMarks, this._countTile]],
            ['focus', [this._ring, this._secondRing, this._thirdRing, this._countdown, this._minutes]],
            ['music', [this._art, this._secondArt, this._thirdArt, this._bars]],
            ['agents', [this._agentsLeft, this._agentsRight]],
            ['call', [this._phone, this._secondPhone, this._callSign, this._callTime, this._micOff]],
            ['notifications', [this._moon, this._dot]],
        ];
        // Small signs: a few px around each still count as on it.
        const reach = 5;
        for (const [page, actors] of signs) {
            for (const actor of actors) {
                if (!actor?.mapped || actor.get_paint_opacity() === 0)
                    continue;
                const [left, top] = actor.get_transformed_position();
                const [width, height] = actor.get_transformed_size();
                if (width > 0 && x >= left - reach && x <= left + width + reach && y >= top - reach && y <= top + height + reach)
                    return page;
            }
        }
        return null;
    }

    /** Its clock stays where it is as the island widens or narrows (see island.js `_onViewWidth`). */
    get keepsMiddle() {
        return true;
    }

    /** The width the island should have to fit what is shown. */
    get preferredWidth() {
        const extra = this.splitWidth ? this.splitWidth + px(4) : 0;
        if (!this._center.visible)
            return this._contentWidth + extra;
        const size = this._sizes;
        // The clock alone (the island widens for the moon and the day only past the room it has), and no narrower
        // beside an activity.
        const place = this._inBar ? 'inBar' : 'hanging';
        const clock = this._pill ? (this._large ? LARGE_PILL_CLOCK : PILL_CLOCK)[place] : size.clock;
        return Math.max(px(clock), this._clockWidth, this._contentWidth) + extra;
    }

    /** Sizes both sides as wide as the wider (its sign, and its gap to the centre), and finds the width
     * that holds them around the centre. The privacy dots count in the right side. */
    _fit() {
        // Measured only on the stage; off it, the next refresh or showing does it.
        const stage = Boolean(this.get_stage());
        const widthOf = actor => (!actor || !stage ? 0 : actor.partsWidth ?? Math.ceil(actor.get_preferred_width(-1)[1]));
        const size = this._sizes;
        // Set only when it changes: each refresh (a song's every update) would lay the row out again.
        const setWidth = (actor, width) => {
            if (!actor.natural_width_set || actor.natural_width !== width)
                actor.width = width;
        };
        // The island another height: its signs may fit it at another size.
        if (size !== this._signsFor)
            this._sizeSigns();
        // Every sign in a square of the cover's size, EDGE_INK in from its end, in whole stage pixels.
        const place = this._inBar ? 'inBar' : 'hanging';
        const pill = this._pillHeight / uiScale() || PILL_HEIGHT[place];
        const square = Math.round(px(size.art));
        const inset = Math.round(px(EDGE_INK));
        if (inset !== this._inset) {
            this._inset = inset;
            this._row.style = `padding: 0 ${cssLength(inset / uiScale())};`;
        }
        // Nothing is ever cut: the minutes left take their whole width (wider than the ring's square by an even number
        // of pixels, so both sides stay alike), and the island grows round them.
        const words = this._countdown.get_stage() ? Math.ceil(this._countdown.get_preferred_width(-1)[1]) : 0;
        const atEnd = width => square + 2 * Math.max(0, Math.ceil((width - square) / 2));
        setWidth(this._minutes, atEnd(words));
        const figure = this._countTile.get_stage() ? Math.ceil(this._countTotal.get_preferred_width(-1)[1]) : 0;
        setWidth(this._countTile, atEnd(figure + 2 * Math.round(px(TILE_SIDE))));
        // Each part measured itself, never a box round one just resized: Clutter may still hand back the box's
        // size from before.
        const dots = this._privacyDots.visible ? widthOf(this._privacyDots) : 0;
        // The right side's signs: the last in a square at the island's end, as the left one at its start (a wider one,
        // such as the minutes left, takes its room toward the middle); those before it as wide as they are.
        const between = stage ? this._trail.get_theme_node().get_length('spacing') : 0;
        const signs = this._rightSlots.filter(slot => slot.visible);
        const last = signs.at(-1);
        const partWidths = new Map();
        if (this._tracked && stage) {
            // The same of the timed task's time, where it is the last; its mark in a square only at the island's start.
            const time = Math.ceil(this._trackTime.get_preferred_width(-1)[1]);
            partWidths.set(this._trackEnd, last?.child === this._trackFinish ? atEnd(time) : time);
            partWidths.set(this._trackMarks, this._lead.child === this._trackStart && this._trackStart.get_first_child() === this._trackMarks
                ? square : Math.round(px(this._trackRing.visible ? size.ring : TRACK_DOT)));
            for (const [part, width] of partWidths)
                setWidth(part, width);
            partWidths.set(this._secondArt, square);
        }
        // From its parts, for the same reason.
        const widthOfParts = box => {
            const parts = box.get_children();
            return Math.ceil(parts.reduce((sum, part) => sum + partWidths.get(part), 0) +
                box.get_theme_node().get_length('spacing') * (parts.length - 1));
        };
        let right = 0;
        for (const slot of signs) {
            const own = slot.child === this._trackFinish && stage ? widthOfParts(slot.child) : widthOf(slot.child);
            const width = slot === last ? Math.max(square, own) : own;
            setWidth(slot, width);
            right += width + (slot === last ? 0 : between);
            // In the island (a capsule's is round): the cover square again.
            if (slot.child instanceof Art)
                reshape(slot.child, size.art, size.artRadius);
        }
        // The left sign in the square at the island's start; a call's, with its length, as wide as that is, and so a
        // timed task's title, cut short to the right side, or its mark with the song's cover.
        const spacing = right && dots ? between : 0;
        const rightSide = Math.max(right + spacing + dots, dots && square);
        let start = this._lead.visible ? widthOf(this._lead.child) : 0;
        if (this._lead.child === this._trackStart && stage) {
            if (this._trackTitle.get_parent() === this._trackStart)
                partWidths.set(this._trackTitle, this._fitWords(this._trackTitle, titleRoom(rightSide, px(TITLE_LEAST))));
            if (this._secondArt.get_parent() === this._trackStart)
                reshape(this._secondArt, size.art, size.artRadius);
            start = widthOfParts(this._trackStart);
        }
        const lead = Math.max(square, start);
        setWidth(this._lead, lead);
        // The dots alone sit in the end's square, as a sign would.
        this._trail.x_align = right ? Clutter.ActorAlign.END : Clutter.ActorAlign.CENTER;
        let leftSide = this._lead.visible ? lead : 0;
        if (this._beside.visible) {
            const {child} = this._beside;
            const width = [this._trackStart, this._trackFinish].includes(child) && stage ? widthOfParts(child) : widthOf(child);
            if (this._beside.child instanceof Art)
                reshape(this._beside.child, size.art, size.artRadius);
            setWidth(this._beside, width);
            leftSide += between + width;
        }
        // Both sides as wide as the wider, so the time is in the island's middle.
        const side = Math.max(leftSide, rightSide);
        // Only the second and third activities cross the gap, each into a round capsule as wide as the pill is tall,
        // its sign in the middle; both ends of the primary stay in one capsule.
        const round = Math.round(px(pill));
        const capsules = [this._secondary, this._tertiary].filter(capsule => capsule.visible);
        this.splitWidth = capsules.length ? capsules.length * round + (capsules.length - 1) * px(4) : 0;
        // A capsule's actor ends `inset` before its circle (the row's padding), so its sign sits that far further in.
        for (const capsule of capsules) {
            setWidth(capsule, round + px(4));
            if (capsule.height !== square)
                capsule.height = square;
            const sign = capsule.get_first_child();
            // A cover in a round capsule is round too, the ring's size, with room round it.
            if (sign instanceof Art)
                reshape(sign, size.art, size.art / 2);
            if (sign) {
                const [, signWidth] = stage ? sign.get_preferred_width(-1) : [0, square];
                const [, signHeight] = stage ? sign.get_preferred_height(-1) : [0, square];
                sign.set_position(Math.round((round - signWidth) / 2 + inset + px(4)), Math.round((square - signHeight) / 2));
            }
        }
        this._center.visible = !(this._pill && this._split && this._clockAway && this._lead.visible && right &&
            !this._showsSong && !this._privacy.recording && !this._moon.visible);
        if (!this._center.visible) {
            const half = Math.round(px(4));
            this._left.style = 'padding-right: 0;';
            this._rightSide.style = 'padding-left: 0;';
            for (const slot of [this._left, this._rightSide])
                setWidth(slot, side + half);
            this._contentWidth = 2 * (inset + side + half);
            return;
        }
        // The gap to the time, wide enough for the bell of Do Not Disturb while it shows; the same on both sides.
        const belled = Boolean(side) && this._moon.visible;
        const sideGap = belled ? Math.max(SIDE_GAP, this._sizes.moon + 2 * BELL_GAP) : SIDE_GAP;
        const styles = side ? [`padding-right: ${sideGap}px;`, `padding-left: ${sideGap}px;`] : [null, null];
        if (this._left.style !== styles[0]) {
            this._left.style = styles[0];
            this._rightSide.style = styles[1];
        }
        // Off the stage (Isle starting mid-song) there is no style to read: St complains and returns a blank one.
        const gap = side && stage ? this._left.get_theme_node().get_padding(St.Side.RIGHT) : 0;
        for (const slot of [this._left, this._rightSide])
            setWidth(slot, side && side + gap);
        const moon = this._moon.visible ? widthOf(this._moon) : 0;
        setWidth(this._moonBalance, moon);
        // Beside an activity, and in the bar, the time itself is centred; alone without the bar, the group with
        // the moon is.
        this._moonBalance.visible = this._moon.visible && (belled || !this._settings.get_boolean('standalone-island'));
        // Beside an activity the moon sits in the middle of the gap between the left sign and the time, as far from
        // each.
        const moonSpacing = side && moon ? (gap - moon) / 2 : null;
        if (moonSpacing !== this._moonSpacing) {
            this._moonSpacing = moonSpacing;
            this._centerRow.style = moonSpacing === null ? null : `spacing: ${cssLength(moonSpacing / uiScale())};`;
        }
        // The day before the time, the two centred together, beside an activity too (music, a call, the timer): the
        // island widens for it, as Show the date asks. Not while a recording's length or a song's title stands in
        // the time's place.
        const date = this._settings.get_boolean('clock-date') && !this._privacy.recording && !this._showsSong;
        this._clockDate.visible = date;
        // The time (and the day), each label measured itself, not the row round them, which may still give its size
        // from before; the moon's room on both sides of it.
        let time = 0, moonRoom = 0;
        if (stage) {
            const labels = [this._clockDate, this._clockTime, this._meridiem].filter(label => label.visible);
            const dayGap = date ? Math.ceil(this._clockDate.get_theme_node().get_margin(St.Side.RIGHT)) : 0;
            // The time as wide at every scale (see `textWidth`), so the island is too.
            time = this._privacy.recording ? textWidth(this._elapsed) * displayScale()
                : this._showsSong ? this._fitWords(this._song, px(SONG_MAX))
                : labels.reduce((sum, label) => sum + textWidth(label), 0) * displayScale() +
                  this._clock.get_theme_node().get_length('spacing') * (labels.length - 1) + dayGap;
            moonRoom = moon && !side ? (this._moonBalance.visible ? 2 : 1) * (moon + this._centerRow.get_theme_node().get_length('spacing')) : 0;
        }
        // The clock alone with its sides: the island no wider than that needs, nor than the clock alone.
        const clockWidth = !side && time ? time + moonRoom + 2 * px((this._large ? LARGE_CLOCK_SIDE : CLOCK_SIDE)[place]) : 0;
        this._clockWidth = evenWidth(clockWidth);
        if (!side) {
            this._contentWidth = 0;
            return;
        }
        this._contentWidth = evenWidth(2 * inset + 2 * (side + gap) + time + moonRoom);
    }

    /** `label` (the song's or the timed task's) as wide as its words, `most` at most (cut short past it); that
     * width, all in stage pixels. */
    _fitWords(label, most) {
        const text = label.clutter_text;
        // Measured only for new words or another size of type, and on a copy laid out with no width: the label's
        // own, once cut short, would answer with the width it was cut to.
        const key = `${text.text}\n${text.font_name}\n${most}`;
        if (key !== label._fittedFor) {
            label._fittedFor = key;
            const layout = text.get_layout().copy();
            layout.set_width(-1);
            // The layout is made at the display's own scale (a 200% display Mutter scales, St at 1): in stage px.
            label._wordsWidth = Math.min(Math.ceil(layout.get_pixel_size()[0] / text.get_resource_scale()), Math.round(most));
        }
        if (!label.natural_width_set || label.natural_width !== label._wordsWidth)
            label.width = label._wordsWidth;
        return label._wordsWidth;
    }

    /** The island's height sets how far in the signs sit: measured again when it changes. */
    vfunc_allocate(box) {
        super.vfunc_allocate(box);
        const height = box.get_height() - this.get_theme_node().get_padding(St.Side.TOP);
        if (height > 0 && Math.abs(height - this._pillHeight) >= 0.5) {
            this._pillHeight = height;
            // Not while being laid out: the island takes another width from it.
            this._later('inset', 0, () => this._refit());
        }
    }

    /** Measures again after a time changed its length, asking for another width if it needs one. */
    _refit() {
        const widthBefore = this.preferredWidth;
        this._fit();
        if (this.preferredWidth !== widthBefore)
            this.emit('width-changed');
    }

    /** Privacy dots are on in Settings and something is using the camera, microphone or screen. */
    _showingPrivacy() {
        return this._settings.get_boolean('privacy-indicators') && this._privacy.any;
    }

    /** Shows a dot for unseen notifications when nothing else is on the left. */
    set unseenNotifications(unseen) {
        if (unseen === this._unseen)
            return;
        this._unseen = unseen;
        this._refresh();
    }

    /** Shows a moon before the time while Do Not Disturb is on. */
    set doNotDisturb(on) {
        this._dnd = on;
        this._syncMoon();
    }

    /** The bell shows beside the time: with the clock away (turned off, or in the bar) it has nothing to stand by. */
    _syncMoon() {
        const on = Boolean(this._dnd) && !this._clockAway;
        if (on === this._moon.visible)
            return;
        // Measured before it shows: the clock alone makes room for it (see `preferredWidth`).
        const widthBefore = this.preferredWidth;
        this._moon.visible = on;
        this._fit();
        if (this.preferredWidth !== widthBefore)
            this.emit('width-changed');
    }

    /** Shows that isled is not running, on the right before anything else. */
    get serviceDown() {
        return Boolean(this._isServiceDown);
    }

    /** Set by the controller's service watch. */
    set serviceDown(down) {
        if (down === Boolean(this._isServiceDown))
            return;
        this._isServiceDown = down;
        this._refresh();
    }

    /** Shows that the assistant works on a request, on the right, first of all. */
    set assistantBusy(busy) {
        if (busy === Boolean(this._assistantBusy))
            return;
        this._assistantBusy = busy;
        this._refresh();
    }

    /** In a pill (Settings → Shape): its ends round as half its height, and its clock alone narrower. */
    set pill(pill) {
        if (pill === this._pill)
            return;
        this._pill = pill;
        this._sizeSigns();
        // Measured afresh, not told: the island reads the width as it shapes itself (see `bodyHeight`).
        this._refresh();
    }

    /** Settings → Size on Large: every sign and the type a step larger, the island sized round them by the
     * controller. */
    set large(large) {
        if (large === Boolean(this._large))
            return;
        this._large = large;
        if (large)
            this.add_style_class_name('isle-compact-large');
        else
            this.remove_style_class_name('isle-compact-large');
        this._sizeSigns();
        this._refresh();
    }

    /** The signs' sizes where the island is: below the bar, or in it as a notch or a pill. */
    get _sizes() {
        const sizes = (this._large ? LARGE_SIZES : SIZES)[!this._inBar ? 'hanging' : this._pill ? 'pillInBar' : 'inBar'];
        // Fitted to the body they sit in: centred to the pixel, and in a bar shorter than Isle's own clear of the
        // island's edge. One object per fit, kept.
        const scale = uiScale();
        const body = Math.round(this._pillHeight) || Math.round(PILL_HEIGHT[this._inBar ? 'inBar' : 'hanging'] * scale);
        if (this._fitted?.from !== sizes || this._fitted.body !== body || this._fitted.scale !== scale)
            this._fitted = {from: sizes, body, scale, sizes: fitSigns(sizes, body, scale)};
        return this._fitted.sizes;
    }

    /** The island's height where the signs sit, in stage pixels, as the controller shapes it: known before it is laid
     * out, so its first frame has the width its next one would (see `vfunc_allocate`, which measures it after). */
    set bodyHeight(height) {
        if (Math.abs(height - this._pillHeight) < 0.5)
            return;
        this._pillHeight = height;
        this._fit();
    }

    /** Fits the view inside the top bar, like a notch, or below it. */
    set inBar(inBar) {
        if (inBar === this._inBar)
            return;
        this._inBar = inBar;
        // Its height there is known once laid out; till then, the usual one.
        this._pillHeight = 0;
        this._sizeSigns();
        if (inBar)
            this.add_style_class_name('isle-compact-in-bar');
        else
            this.remove_style_class_name('isle-compact-in-bar');
        this._refresh();
    }

    /** Every sign at the size its place, the island's height and the scale ask for. */
    _sizeSigns() {
        const size = this._sizes;
        this._signsFor = size;
        this._art.resize(size.art, size.artRadius);
        this._secondArt.resize(size.art, size.artRadius);
        this._thirdArt.resize(size.art, size.artRadius);
        this._assistant.resize(size.art, size.bot);
        this._agentsLeft.resize(size.art);
        this._agentsRight.resize(size.art);
        this._countTile.height = Math.round(px(size.art));
        this._countDots.visible = size.art >= TILE_WITH_DOTS;
        this._countTile.style = `border-radius: ${cssLength(size.artRadius)};`;
        this._ring.resize(size.ring);
        this._trackRing.resize(size.ring);
        this._secondRing.resize(size.ring);
        this._thirdRing.resize(size.ring);
        this._bars.maxHeight = size.bars;
        this._bars.span = size.art;
        this._moon.icon_size = iconSize(size.moon);
        this._phone.icon_size = this._micOff.icon_size = this._secondPhone.icon_size = iconSize(size.call);
    }

    /** Whether the user is away (no input for a while); the bars rest meanwhile, nobody is watching. */
    get idle() {
        return this._idle;
    }

    /** Starts or rests the bars. */
    set idle(idle) {
        this._idle = idle;
        this._agentsLeft.still = this._agentsRight.still = idle;
        this._syncBars();
    }

    /** Picks what each side shows, and emits `width-changed` when the island needs another width. */
    _refresh() {
        const {nowPlaying, pomodoro} = this._daemon.state;
        const playing = Playback.isPlaying(nowPlaying);
        // A paused song stays until its player closes, a browser's until it is over; none with the Music page left out.
        const hasTrack = Playback.showsClosed(nowPlaying) && !this._settings.get_strv('hidden-pages').includes('music');
        const timerActive = pomodoro && pomodoro.phase !== 'idle';
        const recording = this._privacy.recording;
        const onCall = this._call.active;
        const widthBefore = this.preferredWidth;

        // The first activity that applies takes the left: recording, a call, the task being timed, the music, the timer.
        // The next two, if any, show their signs on the right (or each in a capsule, with Split pills). Without isled
        // nobody knows whether the task still is timed.
        const timerShows = this._settings.get_string('tasks-timer');
        this._tracked = !this._isServiceDown && timerShows !== 'off' ? this._tasks.tracked : null;
        this._introduce(timerShows === 'time' ? this._tracked?.task : null);
        const activities = [recording && 'recording', onCall && 'call', this._tracked && 'task', hasTrack && 'music',
            timerActive && 'timer'].filter(Boolean);
        const [primary, second, third] = activities;
        // On a call the green phone already says the microphone is on, unless another app records too.
        const privacy = this._showingPrivacy() ? this._privacy : {};
        const microphone = privacy.microphone && (!onCall || this._call.othersRecording);
        // Sharing with a phone: a dot of its own, whatever Settings says of the others, so it's never forgotten.
        const phone = Boolean(this._daemon.state.share?.active);
        const dots = {camera: privacy.camera, microphone, screenShare: privacy.screenShare, phone};
        // Left: the activity's sign, else the agents', else the unread dot.
        let left = {recording: this._recordingDot, call: this._callSign, task: this._trackStart, music: this._art, timer: this._ring}[primary] ?? null;
        const agents = !activities.length && this._agents.length > 0;
        // Beside an activity, one agent: the right side's last sign, at the island's end.
        const beside = activities.length && !this._assistantBusy && !this._isServiceDown ? foremost(this._agents) : null;
        if (agents)
            left = this._agentsLeft;
        if (!left && this._unseen)
            left = this._dot;
        // Right: isled down, or the assistant at work, alone; else a call's muted microphone, then the next two
        // activities' signs (the song's bars before the timer's, beside its cover), or with none what goes with the
        // first (the song's bars, the timer's minutes left). The timed task's time is always there.
        const next = {music: this._secondArt, timer: this._secondRing, call: this._secondPhone, task: this._trackFinish}[second] ?? null;
        const after = {music: this._thirdArt, timer: this._thirdRing, task: this._trackFinish}[third] ?? null;
        const rest = [next, after].filter(Boolean);
        // The timed task's time is too wide for a round capsule: it stays in the island.
        const [secondary = null, tertiary = null] = this._pill && this._split ? rest.filter(sign => sign !== this._trackFinish) : [];
        const inside = rest.filter(sign => sign !== secondary && sign !== tertiary);
        const titled = timerShows === 'title' || this._introducing;
        const muted = onCall && this._call.muted;
        // With room for them, the agents stand at the island's ends, and the activity and what goes with it between them and
        // the clock: one's logo and its marks a side each, or two a side each. Two leave what goes with it out for a second activity. One
        // stays whole beside a recording, which has nothing to balance it, or a muted microphone.
        const crew = this._agents.length;
        const spread = Boolean(beside) && inside.length + (muted ? 1 : 0) < crew && !(primary === 'task' && titled) &&
            (crew > 1 ? !(recording && second === 'task') : !recording);
        const timed = this._tracked ? timedParts({
            leads: primary === 'task',
            titled,
            music: inside.includes(this._secondArt),
            beside: Boolean(beside) && !(spread && !inside.length),
        }) : {left: [], right: []};
        const others = timed.left.includes('cover') ? inside.filter(sign => sign !== this._secondArt) : inside;
        const songSign = (primary === 'music' && !others.length ? this._countBesideSong() : null) ?? this._bars;
        const own = {task: timed.right.length ? this._trackFinish : null, music: songSign, timer: this._minutes}[primary] ?? null;
        let right = primary === 'task' ? [own, ...others].filter(Boolean) : others.length ? (primary === 'music' && others.length === 1 ? [own, ...others] : others) : own ? [own] : [];
        // One that is its logo alone, with nothing to say beside it, has one side; an activity's sign then takes the other.
        const lone = crew === 1 && this._agents[0].look && !this._agents[0].look.marks.length;
        if (agents)
            right = lone && !this._agents[0].look.figure ? [] : [this._agentsRight];
        if (muted)
            right = [this._micOff, ...right.filter(sign => sign !== own)];
        if (primary === 'call' && !right.length)
            right = [this._callTime];
        // What goes with the activity moves to its side, so both hold as much; the timed task's time stays by its title's
        // other end. A recording's dot is all it has: the next activity goes beside it.
        let paired = null;
        if (primary === 'recording' && others.length + (beside ? 1 : 0) > 1) {
            // The timed task's time is the widest.
            paired = others.find(sign => sign === this._trackFinish) ?? others[0];
            right = right.filter(sign => sign !== paired);
        } else if (primary === 'recording' && others[0] === this._trackFinish) {
            // Alone with the timed task: its mark beside the dot, its time opposite.
            paired = this._trackMarks;
            timed.right = ['time'];
        }
        if (spread) {
            paired = left;
            left = this._agentsLeft;
            const end = muted ? this._micOff : others[0] ?? own ?? (primary === 'call' ? this._callTime : null);
            if (lone) {
                // The cover rather than its bars; the tile with the tasks left stays by the cover.
                const cover = end === this._bars;
                right = [cover ? paired : end];
                if (end !== songSign || cover)
                    paired = null;
            } else {
                right = [end, this._agentsRight].filter(Boolean);
            }
        } else if (beside) {
            if (own && primary !== 'task') {
                paired = own;
                right = right.filter(sign => sign !== own);
            }
            right = [...right.filter(sign => sign !== this._callTime).slice(0, this._rightSlots.length - 1), this._agentsRight];
        }
        this._drawAgents(spread ? null : beside, spread ? this._agents.length > 1 || Boolean(this._agents[0].look) : right.length > 1 || (primary === 'recording' && !paired));
        if (this._assistantBusy)
            right = [this._assistant];
        this._assistant.alive = right[0] === this._assistant;
        if (this._isServiceDown)
            right = [this._serviceDown];
        if (this._assistantBusy || this._isServiceDown)
            paired = null;
        // The tasks left beside the clock, alone: whatever else shows a sign comes before them.
        const alone = !left && !right.length && !activities.length && !Object.values(dots).some(Boolean);
        if (alone && this._settings.get_boolean('tasks-count'))
            this._countTasks();
        else
            this._counted = null;
        if (this._counted) {
            left = this._countLeft;
            right = [this._countRight];
        }
        // Before the signs take their places: a cover the timed task no longer holds is free to go to another.
        const parts = {cover: this._secondArt, mark: this._trackMarks, title: this._trackTitle, time: this._trackEnd};
        this._hold(this._trackStart, timed.left.map(part => parts[part]));
        this._hold(this._trackFinish, timed.right.map(part => parts[part]));
        // Out of the slots they leave first: a sign may move from one to the next.
        if (this._beside.child && this._beside.child !== paired)
            this._beside.child = null;
        if (this._lead.child !== left)
            this._swap(this._lead, left);
        this._lead.visible = Boolean(left);
        this._privacyDots.update(dots);
        this._putIn(this._secondary, secondary);
        this._putIn(this._tertiary, tertiary);
        this._rightSlots.forEach((slot, at) => {
            if (slot.child && slot.child !== right[at])
                slot.child = null;
        });
        const timeAfterPhone = !right.includes(this._callTime);
        if (timeAfterPhone !== (this._callTime.get_parent() === this._callSign)) {
            this._callTime.get_parent()?.remove_child(this._callTime);
            if (timeAfterPhone)
                this._callSign.add_child(this._callTime);
        }
        this._rightSlots.forEach((slot, at) => {
            const sign = right[at] ?? null;
            if (slot.child !== sign)
                this._swap(slot, sign);
            // Hidden when empty: then it is not measured (see `_fit`).
            slot.visible = Boolean(sign);
        });
        if (this._beside.child !== paired)
            this._swap(this._beside, paired);
        this._beside.visible = Boolean(paired);
        this._tickCall();
        // Paused: the bars rest, dimmed, and the timer's ring, all of it. Eased only to a change: each refresh ran two
        // 200 ms eases to nothing.
        for (const [actor, on, paused] of [[this._bars, playing, PAUSED_OPACITY], [this._ring, pomodoro?.running, PAUSED_OPACITY],
            [this._secondRing, pomodoro?.running, PAUSED_OPACITY], [this._thirdRing, pomodoro?.running, PAUSED_OPACITY],
            [this._minutes, pomodoro?.running, PAUSED_OPACITY]]) {
            const opacity = on ? 255 : paused;
            if (!restsAt(actor, 'opacity', opacity))
                actor.ease({opacity, duration: 200});
        }
        this._syncBars();

        if (timerActive) {
            const color = Theme.semantic(timerColor(pomodoro.phase));
            this._ring.color = this._secondRing.color = this._thirdRing.color = color;
            // Set only when it changes: a style set again restyles the label.
            const style = `color: rgb(${color.map(c => Math.round(c * 255)).join(', ')});`;
            if (this._countdown.style !== style)
                this._countdown.style = style;
            this._refreshRing();
        } else {
            this._cancel('ring');
        }
        const art = primary === 'music' ? this._art : third === 'music' ? this._thirdArt : this._secondArt;
        const track = hasTrack ? `${nowPlaying.title}\n${nowPlaying.artist ?? ''}` : '';
        // The title in the clock's place: only while the song plays and leads, so a pause gives the time back.
        this._showsSong = playing && primary === 'music' && !recording && this._settings.get_boolean('compact-song-title');
        this._syncTracked();
        // Another song while one shows: the old cover and title fade out first, and what follows waits for that.
        if (track && this._track && track !== this._track && this.mapped && St.Settings.get().enable_animations) {
            if (this._nextTrack === null) {
                for (const actor of [art, this._song])
                    actor.ease({opacity: 0, duration: SONG_OUT_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
                this._later('song', SONG_OUT_MS, () => this._showNextTrack());
            }
            this._nextTrack = track;
            return;
        }
        if (this._nextTrack !== null) {
            // The song it was making way for is gone again: the cover comes back as it was.
            this._cancel('song');
            this._nextTrack = null;
            art.ease({opacity: 255, duration: SONG_OUT_MS});
        }
        this._track = track;
        if (hasTrack) {
            art.setPath(nowPlaying.art_path);
            const artist = nowPlaying.artist ? `<span weight="400" alpha="70%">  ${GLib.markup_escape_text(`${nowPlaying.artist}`, -1)}</span>` : '';
            const markup = `${GLib.markup_escape_text(`${nowPlaying.title}`, -1)}${artist}`;
            if (this._songMarkup !== markup) {
                this._songMarkup = markup;
                this._song.clutter_text.set_markup(markup);
            }
        }

        if (recording) {
            this._crossfade(this._elapsed);
            this._tickRecording();
        } else {
            this._cancel('recording');
            this._crossfade(this._showsSong ? this._song : this._clock);
        }

        this._fit();
        if (this.preferredWidth !== widthBefore)
            this.emit('width-changed');
    }

    /** The song that waited for the last one to fade out: shown, the island given its width, then faded in. */
    _showNextTrack() {
        this._track = this._nextTrack ?? '';
        this._nextTrack = null;
        this._refresh();
        const fade = {opacity: 255, delay: SONG_IN_DELAY_MS, duration: SONG_IN_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD};
        for (const actor of [this._art, this._secondArt, this._thirdArt])
            actor.ease(fade);
        if (this._showsSong)
            this._song.ease(fade);
    }

    /** A split capsule holding `sign` (or nothing, hidden), faded in as `_swap` does; placed in `_fit`. */
    _putIn(capsule, sign) {
        capsule.visible = Boolean(sign);
        if (capsule.get_first_child() === sign)
            return;
        // Out of a capsule, a sign is laid out again by its slot, not where the capsule placed it.
        for (const old of capsule.get_children()) {
            capsule.remove_child(old);
            old.fixed_position_set = false;
        }
        if (!sign)
            return;
        sign.get_parent()?.remove_child(sign);
        capsule.add_child(sign);
        this._fadeIn(sign);
    }

    /** Has `box` hold `signs` alone, in that order, out of wherever they were; those new to it fade in if it shows. */
    _hold(box, signs) {
        const held = box.get_children();
        if (held.length === signs.length && held.every((sign, at) => sign === signs[at]))
            return;
        box.remove_all_children();
        for (const sign of signs) {
            sign.get_parent()?.remove_child(sign);
            // Out of a capsule, laid out by `box`, not where the capsule placed it.
            sign.fixed_position_set = false;
            box.add_child(sign);
            // Whole, whatever fade its move cut short.
            sign.remove_transition('opacity');
            sign.opacity = 255;
            if (box.mapped && !held.includes(sign))
                this._fadeIn(sign);
        }
    }

    /** Puts `sign` in `side`, fading in once on screen: one sign giving way to another reads as a change. */
    _swap(side, sign) {
        side.child = sign;
        if (sign)
            this._fadeIn(sign);
    }

    /** Fades `sign` in, once this view is on screen. */
    _fadeIn(sign) {
        if (!this.mapped || !St.Settings.get().enable_animations)
            return;
        // To full: a paused song's bars or timer's ring are dimmed after (see `_refresh`).
        sign.remove_transition('opacity');
        sign.opacity = 0;
        sign.ease({opacity: 255, duration: 200, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
    }

    /** Fades `actor` in and the other centre actors out. */
    _crossfade(actor) {
        for (const other of [this._clock, this._elapsed, this._song]) {
            if (other === actor) {
                if (!other.visible) {
                    other.opacity = 0;
                    other.show();
                }
                if (!restsAt(other, 'opacity', 255))
                    other.ease({opacity: 255, duration: 200});
            } else if (other.visible) {
                other.ease({opacity: 0, duration: 150, onComplete: () => other.hide()});
            }
        }
    }

    /** Whether `sign` is the first activity's, or `time`, what goes with it, stands for it: at the island's start or, with an
     * agent there, next to the clock. */
    _leads(sign, time) {
        return [this._lead, this._beside].some(slot => slot.child === sign) || this._rightSlots.some(slot => slot.child === time);
    }

    /** The timer's ring, redrawn every few seconds while it shows; its words (for a screen reader) the time left. */
    _refreshRing() {
        const {pomodoro} = this._daemon.state;
        // Only while one shows: on the left, or the timer second (on the right or in its capsule), or third.
        const ring = this._leads(this._ring, this._minutes) ? this._ring : this._secondRing.get_parent() ? this._secondRing
            : this._thirdRing.get_parent() ? this._thirdRing : null;
        if (!pomodoro || pomodoro.phase === 'idle' || !this.mapped || !ring) {
            this._cancel('ring');
            return;
        }
        const now = Format.nowMs();
        // Lit with the time left, from 12 o'clock clockwise, its hand at the end: it runs down as a kitchen timer.
        ring.progress = leftOf(pomodoro, now);
        const remaining = pomodoro.running ? Math.max(0, pomodoro.ends_at_ms - now) : pomodoro.remaining_ms;
        ring.accessible_name = `${Format.phaseName(pomodoro.phase)}, ${Format.duration(remaining)} left${pomodoro.running ? '' : ', paused'}`;
        // To the second, rounded up: "0:01" in the last one. Its figures are all as wide, so only another length
        // (10:00 to 9:59) is measured again.
        const shown = [this._right, this._beside].some(slot => slot.child === this._minutes);
        const left = Format.duration(Math.ceil(remaining / 1000) * 1000);
        if (this._countdown.text !== left) {
            const length = this._countdown.text.length;
            this._countdown.text = left;
            if (left.length !== length && shown)
                this._refit();
        }
        // The time left turns each second while it shows; the ring alone (the timer second or third) moves too
        // slowly to need more than every few.
        if (pomodoro.running)
            this._later('ring', shown ? remaining % 1000 + 20 : RING_REFRESH_S * 1000, () => this._refreshRing());
    }

    /** With only its time shown, `task`'s title shows too for a moment as its timing starts; null where it needs none. */
    _introduce(task) {
        const next = task ?? null;
        if (next !== this._introduced) {
            this._introduced = next;
            this._introducing = next !== null;
            this._cancel('introduction');
        }
        this._tickIntroduction();
    }

    /** Counted from when it is seen: a task started on the open island is introduced as that closes. */
    _tickIntroduction() {
        if (!this._introducing || !this.mapped || this._timeouts.introduction)
            return;
        this._later('introduction', INTRODUCTION_MS, () => {
            this._introducing = false;
            this._refresh();
        });
    }

    /** The task being timed, if it shows: its list's colour, its title and its time. */
    _syncTracked() {
        if (!this._tracked) {
            this._cancel('tracked');
            return;
        }
        const {title, color, estimate_ms: estimate} = this._tracked;
        // Without its title it looks as the timer: a dial with its hand, and the time in the same colour.
        const dial = this._settings.get_string('tasks-timer') === 'time' && !this._introducing;
        this._trackRing.visible = dial || Boolean(estimate);
        this._trackDot.visible = !this._trackRing.visible;
        this._trackRing.hand = dial;
        const words = dial ? `color: ${color};` : null;
        if (this._trackTime.style !== words)
            this._trackTime.style = words;
        this._trackRing.color = [1, 3, 5].map(at => parseInt(color.slice(at, at + 2), 16) / 255);
        const style = `background-color: ${color};`;
        if (this._trackDot.style !== style)
            this._trackDot.style = style;
        if (this._trackTitle.text !== title)
            this._trackTitle.text = title;
        this._tickTracked();
    }

    /** Its time, each second while it is on screen. */
    _tickTracked() {
        if (!this._tracked || !this.mapped) {
            this._cancel('tracked');
            return;
        }
        const {ms, share} = spentNow(this._tracked, Format.nowMs());
        // Toward its estimate, or with none round once an hour.
        this._trackRing.progress = share ?? ms % 3600000 / 3600000;
        const estimate = this._tracked.estimate_ms;
        this._trackRing.accessible_name = this._trackDot.accessible_name =
            `Timing ${this._tracked.title}${estimate ? `, ${Math.round(share * 100)}% of ${Format.duration(estimate)}` : ''}`;
        const length = this._trackTime.text.length;
        this._trackTime.text = Format.duration(Math.floor(ms / 1000) * 1000);
        // Longer (9:59 to 10:00): its side is measured again.
        if (this._trackTime.text.length !== length)
            this._refit();
        this._later('tracked', 1000 - ms % 1000 + 10, () => this._tickTracked());
    }

    /** Bars dance only when on screen, the user is here and the song plays. */
    _syncBars() {
        const playing = this.mapped && !this._idle && Playback.isPlaying(this._daemon.state.nowPlaying);
        this._bars.playing = playing;
        // With Settings' "Bars move with the music", cava runs only while the bars dance on screen.
        const follows = playing && this._bars.mapped && this._settings.get_boolean('bars-follow-music');
        if (follows === this._followsMusic)
            return;
        this._followsMusic = follows;
        if (follows)
            Cava.listen(this._onLevels);
        else
            Cava.unlisten(this._onLevels);
    }

    /** A call's length after its phone, each second while it leads and is on screen. */
    _tickCall() {
        if (!this._leads(this._callSign, this._callTime) || !this.mapped) {
            this._cancel('call');
            return;
        }
        const elapsedMs = (GLib.get_monotonic_time() - this._call.since) / 1000;
        const length = this._callTime.text.length;
        this._callTime.text = Format.duration(elapsedMs);
        // Longer (9:59 to 10:00): its side is measured again.
        if (this._callTime.text.length !== length)
            this._refit();
        this._later('call', 1000 - (elapsedMs % 1000) + 10, () => this._tickCall());
    }

    /** Shows how long the screen has been recording, once a second while on screen. */
    _tickRecording() {
        if (!this._privacy.recording || !this.mapped) {
            this._cancel('recording');
            return;
        }
        const elapsedMs = (GLib.get_monotonic_time() - this._privacy.recordingSince) / 1000;
        const length = this._elapsed.text.length;
        this._elapsed.text = Format.duration(elapsedMs);
        // Longer (9:59 to 10:00): the centre is measured again.
        if (this._elapsed.text.length !== length)
            this._refit();
        this._later('recording', 1000 - (elapsedMs % 1000) + 10, () => this._tickRecording());
    }

    /** When each session of an agent that is over was seen by the user, by its key (see agentRules.js `keyOf`). */
    set agentsSeen(seen) {
        this._agentsSeen = seen;
        if (this._syncAgents())
            this._refresh();
    }

    /** Readies the agents' sides for what their sessions do now; whether that changed what shows. */
    _syncAgents() {
        const {agentSessions, usage} = this._daemon.state;
        const style = this._settings.get_string('agent-marks');
        const sessions = this._settings.get_boolean('agent-sessions') && style !== 'none' ? agentSessions ?? [] : [];
        const now = Date.now();
        const gone = nextGone(sessions, this._agentsSeen, now);
        if (gone === null)
            this._cancel('agents');
        else
            this._later('agents', gone - now + 10, () => this._syncAgents() && this._refresh());
        const fills = this._settings.get_string('agent-ring');
        const marks = {warn: this._settings.get_int('usage-warn'), critical: this._settings.get_int('usage-critical')};
        const whose = this._settings.get_string('agent-ring-account');
        const ringsOf = (agent, alone) => {
            if (fills === 'usage') {
                return ringPlans(agent, whose, usage, alone)
                    .map(of => ({of, ...planUsed(usage, of, now, marks)})).filter(({share}) => share !== undefined);
            }
            const share = fills === 'tasks' ? tasksDone(sessions, agentOf(agent)) : null;
            return share === null ? [] : [{share, level: 'tasks'}];
        };
        const agents = closed(sessions, this._agentsSeen, now, style === 'numbers').map((agent, _at, all) => {
            if (PLAIN.includes(style)) {
                const of = agentOf(agent);
                const used = planUsed(usage, of, now, marks);
                const told = {...tally(sessions, of), plan: used && {of, share: used.share, level: used.level}};
                return {...agent, look: look(agent, style, told), tight: look(agent, style, {...told, tight: true})};
            }
            return {...agent, rings: ringsOf(agent, all.every(other => other === agent || other.provider !== agent.provider))};
        });
        const key = JSON.stringify([style, agents]);
        if (key === this._agentsKey)
            return false;
        this._agentsKey = key;
        this._agents = agents;
        return true;
    }

    /** Draws the agents' sides: two agents a side each, or one's logo and its marks; or, on the right beside an activity,
     * `beside` alone; `tight` with only the first mark of each. */
    _drawAgents(beside, tight) {
        const key = JSON.stringify([this._agentsKey, beside, tight]);
        if (key === this._agentsDrawn)
            return;
        this._agentsDrawn = key;
        const style = this._settings.get_string('agent-marks');
        const usage = this._settings.get_string('agent-ring') === 'usage';
        const words = agent => said(agent, agent.look ? agent.look.rings.filter(ring => ring.of) : usage ? agent.rings : []);
        const [first, second] = this._agents;
        if (first?.look) {
            // Its logo and what it says together, or, alone, at both ends.
            const whole = ({tight: {marks, ...rest}, provider, account}) => ({...rest, logo: {provider, account}, sessions: {marks, count: marks.length}, style});
            if (beside) {
                this._agentsRight.update(whole(beside));
                this._agentsRight.accessible_name = words(beside);
                return;
            }
            const {marks, figure} = tight ? first.tight : first.look;
            this._agentsLeft.update(second ? whole(first) : {...whole(first), sessions: null});
            this._agentsRight.update(second ? whole(second) : {sessions: {marks, count: marks.length}, figure, style});
            this._agentsLeft.accessible_name = words(first);
            this._agentsRight.accessible_name = second ? words(second) : '';
            return;
        }
        const marksOf = agent => (tight && style !== 'numbers' ? {marks: agent.marks.slice(0, 1), count: 1} : agent);
        if (beside) {
            this._agentsRight.update({logo: beside, rings: beside.rings, sessions: marksOf(beside), style});
            this._agentsRight.accessible_name = words(beside);
        } else if (first) {
            this._agentsLeft.update({logo: first, rings: first.rings, sessions: second ? marksOf(first) : null, style});
            this._agentsRight.update({logo: second, rings: second?.rings, sessions: marksOf(second ?? first), style});
            this._agentsLeft.accessible_name = words(first);
            this._agentsRight.accessible_name = second ? words(second) : '';
        }
    }

    /** The tile with how many tasks are left, to go in place of the song's bars; null with the count off
     * or nothing left to do. */
    _countBesideSong() {
        const total = this._settings.get_boolean('tasks-count') ? countTotal(this._tasks.groups(), this._tasks.view) : null;
        if (!total)
            return null;
        const {dots, text} = total;
        if (this._countTotal.text !== text) {
            this._countTotal.text = text;
            this._countTile.accessible_name = `Tasks left: ${text}`;
        }
        const colors = dots.join();
        if (this._countColors !== colors) {
            this._countColors = colors;
            this._countDots.destroy_all_children();
            for (const color of dots)
                this._countDots.add_child(listDot(color, TILE_DOT));
        }
        return this._countTile;
    }

    /** Fills the count's two sides, `_counted` null with nothing left to do. */
    _countTasks() {
        const counted = closedCount(this._tasks.groups(), this._tasks.view);
        const key = JSON.stringify(counted);
        if (counted && key !== this._countShown) {
            this._countShown = key;
            for (const [box, {dots, text}, end] of [[this._countLeft, counted.left, false], [this._countRight, counted.right, true]]) {
                box.destroy_all_children();
                const parts = dots.map(color => listDot(color, dots.length > 1 ? 6 : 8));
                if (text)
                    parts.push(new St.Label({text, style_class: 'isle-compact-count', y_align: Clutter.ActorAlign.CENTER}));
                // Mirrored on the right: its dot at the island's end, as the left one is at its start.
                for (const part of end ? parts.reverse() : parts)
                    box.add_child(part);
            }
        }
        this._counted = counted;
    }

    /** Sets the clock's text; `watchClock` calls it again as the minute changes. */
    _tickClock() {
        const before = `${this._clockTime.text}${this._meridiem.text}`;
        const dateBefore = this._clockDate.text;
        // Past midnight other tasks are due today.
        const day = today();
        if (this._day && day !== this._day && this._settings.get_boolean('tasks-count'))
            this._refresh();
        this._day = day;
        const {time, meridiem} = Format.clockParts();
        this._clockTime.text = time;
        this._meridiem.text = meridiem;
        this._meridiem.visible = Boolean(meridiem);
        this._clockDate.text = this._settings.get_boolean('clock-date') ? Format.shortDate() : '';
        // Longer or shorter (12:59 to 1:00, or the format changed): the centre is measured again; not while being built.
        // A new day is measured as it comes: "Thu 30" and "Fri 31" are as long, not as wide.
        if (`${time}${meridiem}`.length !== before.length || this._clockDate.text !== dateBefore)
            this._refit();
    }

    /** Runs `callback` once after `ms`, replacing any timeout of the same name. */
    _later(name, ms, callback) {
        this._cancel(name);
        this._timeouts[name] = GLib.timeout_add(GLib.PRIORITY_DEFAULT, Math.max(0, Math.round(ms)), () => {
            delete this._timeouts[name];
            callback();
            return GLib.SOURCE_REMOVE;
        });
    }

    /** Drops the timeout of that name, if any. */
    _cancel(name) {
        if (this._timeouts[name]) {
            GLib.source_remove(this._timeouts[name]);
            delete this._timeouts[name];
        }
    }

    /** The assistant's shape and colours, from Settings (see bot.js). */
    _botLook() {
        const shape = this._settings.get_string('bot-shape');
        return {shape, palette: paletteFor(this._settings.get_string('bot-color'), this._settings.get_string('bot-glow'), shape)};
    }

    /** Stops timers and signals, and destroys the signs not in a slot right now. */
    _onDestroy() {
        this._stopClock();
        for (const name of Object.keys(this._timeouts))
            this._cancel(name);
        this._daemon.disconnect(this._daemonChanged);
        this._settings.disconnect(this._settingsChanged);
        this._settings.disconnect(this._songChanged);
        this._settings.disconnect(this._barsChanged);
        this._gone = true;
        Cava.unlisten(this._onLevels);
        this._settings.disconnect(this._dateChanged);
        this._settings.disconnect(this._pagesChanged);
        for (const id of this._botLookChanged)
            this._settings.disconnect(id);
        this._privacy.disconnect(this._privacyChanged);
        this._call.disconnect(this._callChanged);
        // Slots may hold actors that are not currently children. (The call's length before its sign, which may hold it;
        // so the timed task's parts before its two sides.)
        for (const actor of [this._ring, this._art, this._dot, this._recordingDot, this._bars, this._callTime, this._callSign, this._micOff, this._assistant, this._serviceDown,
            this._secondRing, this._secondArt, this._secondPhone, this._thirdRing, this._thirdArt, this._minutes, this._countLeft, this._countRight, this._countTile,
            this._agentsLeft, this._agentsRight,
            this._trackEnd, this._trackMarks, this._trackTitle, this._trackStart, this._trackFinish]) {
            if (!actor.get_parent())
                actor.destroy();
        }
    }
});
