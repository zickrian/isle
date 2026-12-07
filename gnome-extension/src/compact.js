// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The resting island: the clock, a moon before it in Do Not Disturb, between one sign on each side. Left: the first
// live activity (recording, call, music, the timer's ring). Right: a warning, a call's muted microphone, the next
// activity's sign, or what goes with the first (the song's bars); then the privacy dots. It is as wide as what it
// shows: both sides as wide as the wider, each sign as far in from its end as from the top and bottom.

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {paletteFor} from './bot.js';
import {BotIcon} from './botIcon.js';
import {cssLength, iconSize, onUiScale, px, uiScale} from './compat.js';
import * as Format from './format.js';
import * as Palette from './palette.js';
import * as Playback from './playback.js';
import {SystemStatus} from './systemStatus.js';
import {VitalsPill} from './vitalsPill.js';
import * as Theme from './theme.js';
import {watchClock} from './wallClock.js';
import {crowdedStatus} from './barItemRules.js';
import {CONTAINERS, decodeLayout, resolveLayout, visibleItems} from './barContainerRules.js';
import {leftOf} from './timerRules.js';
import {temperatureUnit} from './weather.js';
import * as WeatherRules from './weatherRules.js';
import {Art, Bars, PrivacyDots, RecordingDot, Ring, icon, restsAt} from './widgets.js';

/** Sizes hanging below the top bar, and inside it with smaller text, in CSS pixels. `clock` is the
 * island with nothing beside the clock, and the least it gets beside an activity. */
const SIZES = {
    hanging: {clock: 152, art: 24, artRadius: 6, ring: 20, bars: 16, moon: 14, call: 15, bot: 19.5},
    // In the bar (34 px with the island in it, see the stylesheet) a sign is 3 px clear of the island above and
    // below: 24 px in a notch (30 px with the space below it), 22 px in a pill (28 px).
    inBar: {clock: 140, art: 24, artRadius: 6, ring: 19, bars: 15, moon: 14, call: 15, bot: 19},
    pillInBar: {clock: 140, art: 22, artRadius: 6, ring: 17, bars: 14, moon: 14, call: 15, bot: 17.5},
};
/** The same with Settings → Size on Large: the bar 2 px taller again (36 px), every sign and the type larger with
 * it, as clear of the island's edge as on Standard. */
const LARGE_SIZES = {
    hanging: {clock: 164, art: 27, artRadius: 7, ring: 22, bars: 18, moon: 15, call: 16, bot: 21.5},
    inBar: {clock: 152, art: 26, artRadius: 7, ring: 21, bars: 17, moon: 15, call: 16, bot: 20.5},
    pillInBar: {clock: 152, art: 24, artRadius: 7, ring: 19, bars: 15, moon: 15, call: 16, bot: 19},
};
/** The island's height below the top bar, or in it, until it is laid out (see `vfunc_allocate`); and its
 * corners' radius (COMPACT_RADIUS and IN_BAR_RADIUS in controller.js). */
const PILL_HEIGHT = {hanging: 32, inBar: 28};
/** The clock alone in a pill (Settings → Shape), which needs not hold the bar's middle as the notch does: narrower. */
const PILL_CLOCK = {hanging: 126, inBar: 116};
const LARGE_PILL_CLOCK = {hanging: 134, inBar: 128};
/** The room each side of the time (and the day before it) at least, in CSS pixels: past the clock's own width, the
 * island grows by what it shows, by this much each side. */
const CLOCK_SIDE = {hanging: 26, inBar: 24};
const LARGE_CLOCK_SIDE = {hanging: 28, inBar: 26};
const CORNER_RADIUS = {hanging: 16, inBar: 10};
/** The song's title and artist in the clock's place (Settings) take this much at most, in CSS pixels; past it they
 * are cut short. */
const SONG_MAX = 200;
/** The gap between a side container and the island, in CSS pixels. */
/** What the pill may take at most (CSS pixels) before the song's title gives way to the battery's % and then the % to
 * the title (see `crowdedStatus`); and the least a title is cut to for the % to stay. */
const CROWD_MAX = 380;
const TITLE_LEAST = 64;
/** A new song: the cover and title fade out, the island takes its new width, and they fade back in (ms). */
const SONG_OUT_MS = 160;
const SONG_IN_DELAY_MS = 200;
const SONG_IN_MS = 320;
/** What rests is this opaque: the music bars while the song is paused, the timer's ring while it is. */
const PAUSED_OPACITY = 110;
/** How often the timer's ring is redrawn; it moves too slowly to need more. */
const RING_REFRESH_S = 5;
/** The focus timer's colour: white while focusing, green on a break. */
export function timerColor(phase) {
    return phase === 'focus' || phase === 'idle' ? Palette.WHITE : Palette.GREEN;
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

/** The closed island's contents; emits `width-changed` when it needs another width. */
export const CompactView = GObject.registerClass({
    Signals: {
        'width-changed': {}, 'status-clicked': {},
        // A bar item (its id, then the container it is in) or a container's own surface (its name) was clicked.
    },
}, class CompactView extends St.Widget {
    /** `privacy` and `call` are the shell's recording and call watchers; `audio` the sound output the status shows.
     * `secondary`: a copy on another display, which shows no Vitals and hides its empty side containers. */
    _init(daemon, settings, privacy, call, audio = null, vitals = null, secondary = vitals === null, barItems = null, weather = null) {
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
        this._secondary = secondary;
        this._barItems = barItems;
        this._weather = weather;
        /** Which of the pieces sit in the centre (see `_syncContainers`). */
        this._inCentre = {vitals: false, privacy: true, status: true};

        const row = new St.BoxLayout({style_class: 'isle-compact-row', x_expand: true, y_expand: true});
        this._row = row;
        this.add_child(row);

        // Each side's padding is its gap to the centre; `_fit` makes both as wide as the wider side. A sign sits
        // centred in a square as big as the cover at the island's end, so a round one is concentric with it.
        this._left = new St.Bin({style_class: 'isle-compact-slot isle-compact-start', x_expand: false, y_align: Clutter.ActorAlign.CENTER});
        this._lead = new St.Bin({x_expand: true, x_align: Clutter.ActorAlign.START, y_align: Clutter.ActorAlign.CENTER});
        this._left.child = this._lead;
        // The timer: a ring filling as its phase runs, alone (nothing on the right) or beside the privacy dots.
        this._ring = new Ring({size: 20, lineWidth: 3});
        this._art = new Art({size: 24, radius: 6});
        this._dot = new St.Widget({style_class: 'isle-unseen-dot', y_align: Clutter.ActorAlign.CENTER});
        this._recordingDot = new RecordingDot();
        // A call: a green phone, and on the right a red microphone while it is muted.
        this._phone = new St.Icon({gicon: icon('isle-phone-symbolic'), icon_size: iconSize(15), style_class: 'isle-call-icon', y_align: Clutter.ActorAlign.CENTER});
        this._micOff = new St.Icon({gicon: icon('isle-mic-off-symbolic'), icon_size: iconSize(15), style_class: 'isle-call-muted', y_align: Clutter.ActorAlign.CENTER});
        // isled is not running: what needs it cannot work (see the controller's service watch).
        this._serviceDown = new St.Icon({gicon: icon('dialog-warning-symbolic'), icon_size: iconSize(15), style_class: 'isle-compact-warning', y_align: Clutter.ActorAlign.CENTER});
        // The assistant at work with the island closed: still, but for a blink and a glance every few seconds.
        // In a slot as big as the cover's, as far in from the edge; a little smaller, as a solid shape looks bigger.
        this._assistant = new BotIcon(SIZES.hanging.art, this._botLook(), {body: SIZES.hanging.bot});
        this._assistant.y_align = Clutter.ActorAlign.CENTER;
        this._botLookChanged = ['bot-shape', 'bot-color', 'bot-glow'].map(key =>
            settings.connect(`changed::${key}`, () => (this._assistant.look = this._botLook())));

        const center = new St.Widget({layout_manager: new CentreLayout(), x_expand: true});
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
        // Current conditions beside the clock when the calendar weather setting is enabled.
        this._weatherIcon = new St.Icon({icon_size: iconSize(14), style_class: 'isle-compact-weather-icon',
            y_align: Clutter.ActorAlign.CENTER});
        this._weatherTemp = new St.Label({style_class: 'isle-compact-weather-temp', y_align: Clutter.ActorAlign.CENTER});
        this._weatherBox = new St.BoxLayout({style_class: 'isle-compact-weather', y_align: Clutter.ActorAlign.CENTER,
            accessible_name: 'Current weather', visible: false});
        this._weatherBox.add_child(this._weatherIcon);
        this._weatherBox.add_child(this._weatherTemp);
        if (weather) {
            this._weatherChanged = weather.connect('changed', () => this._syncWeather());
            this._weatherSettingChanged = settings.connect('changed::weather-unit', () => this._syncWeather());
            this.connect('destroy', () => {
                weather.disconnect(this._weatherChanged);
                settings.disconnect(this._weatherSettingChanged);
            });
        }
        this._syncWeather();
        // Do Not Disturb: a moon before the time (or what takes its place), whatever the sides hold.
        this._moon = new St.Icon({gicon: icon('isle-moon'), icon_size: iconSize(14), style_class: 'isle-dnd-moon', y_align: Clutter.ActorAlign.CENTER, visible: false});
        // As wide as the moon after the time, so the time itself is centred and the moon hangs before it.
        this._moonBalance = new St.Widget({visible: false});
        this._centerRow = new St.BoxLayout({style_class: 'isle-compact-clock-box', x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER});
        this._centerRow.add_child(this._weatherBox);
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
        this._right = new St.Bin({x_expand: false, y_align: Clutter.ActorAlign.CENTER});
        this._trail.add_child(this._right);
        this._privacyDots = new PrivacyDots();
        this._trail.add_child(this._privacyDots);
        // The single live tray row follows its selected container; it can sit in the centre or either corner.
        this._trayHost = barItems ? new St.Bin({style_class: 'isle-compact-tray', y_align: Clutter.ActorAlign.CENTER}) : null;
        // Vitals' values (Settings: always, or over a limit), before the battery and network; none on the copies on
        // other displays. A crowded pill gives them up first.
        this._vitals = vitals ? new VitalsPill(vitals) : null;
        if (this._vitals)
            this._vitals.connect('entries-changed', () => this._refresh());
        // The battery and the network, at the island's very end where Quick Settings' icons were in the bar.
        this._status = new SystemStatus(daemon, settings, audio);
        this._status.shown = false;
        this._status.connect('clicked', () => {
            this.emit('status-clicked');
        });
        // The profile icon comes and goes (not shown while Balanced), which changes the pill's width.
        this._status.connect('profile-changed', () => this._refresh());
        this._status.connect('extras-changed', () => this._refresh());
        // The clock's copy for a side container; the island's own clock stays in the centre.
        this._sideClock = new St.Label({style_class: 'isle-compact-clock', y_align: Clutter.ActorAlign.CENTER, visible: false});
        this._sideClock.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        this._bars = new Bars({height: 16});
        // The next activity's sign: the timer's ring, a song's cover, a call's green phone (its length is on the open
        // island's pages).
        this._secondRing = new Ring({size: 20, lineWidth: 3});
        this._secondArt = new Art({size: 24, radius: 6});
        this._secondPhone = new St.Icon({gicon: icon('isle-phone-symbolic'), icon_size: iconSize(15), style_class: 'isle-call-icon', y_align: Clutter.ActorAlign.CENTER});
        /** The width the island needs for both sides around the centre, in stage pixels (0: no activity). */
        this._contentWidth = 0;
        /** The island's height where the signs sit, in stage pixels, once laid out; and the inset it gives. */
        this._pillHeight = 0;
        this._inset = -1;
        // The sides are told not to expand, or their children's x_expand (which the alignment needs) would widen them.
        for (const actor of [this._ring, this._art, this._dot, this._recordingDot, this._phone, this._bars, this._micOff,
            this._serviceDown, this._assistant, this._secondRing, this._secondArt, this._secondPhone])
            actor.set({x_align: Clutter.ActorAlign.CENTER, x_expand: true});

        row.add_child(this._left);
        row.add_child(center);
        row.add_child(this._rightSide);

        this._containerChanged = ['container-item-layout', 'vitals-in-pill', 'battery-in-island', 'network-in-island']
            .map(key => settings.connect(`changed::${key}`, () => this._refresh()));
        this._barItemsChanged = barItems?.connect('items-changed', () => this._refresh()) ?? 0;

        this._daemonChanged = daemon.connect('changed', (_daemon, key) => {
            if (['nowPlaying', 'pomodoro', 'share', 'system'].includes(key))
                this._refresh();
        });
        this._settingsChanged = settings.connect('changed::privacy-indicators', () => this._refresh());
        this._songChanged = settings.connect('changed::compact-song-title', () => this._refresh());
        this._dateChanged = settings.connect('changed::clock-date', () => {
            this._tickClock();
            this._refit();
        });
        this._pagesChanged = settings.connect('changed::hidden-pages', () => this._refresh());
        this._barChanged = ['bar-in-island', 'bar-in-island-keep'].map(key => settings.connect(`changed::${key}`, () => this._refresh()));
        this._privacyChanged = privacy.connect('changed', () => this._refresh());
        this._callChanged = call.connect('changed', () => this._refresh());
        // Music bars only dance, and the recording's time and the timer's ring only move, while this view is on screen.
        this.connect('notify::mapped', () => {
            this._syncBars();
            this._tickRecording();
            this._refreshRing();
            // Measure what could not be off the stage: the sides and the centre.
            if (this.mapped)
                this._refit();
        });
        this._tickClock();
        this._syncContainers();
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
        this._refresh();
    }

    /** The time (and day) kept clear, its room kept, with Settings' Clock in the island off (#62): the island as wide
     * as ever, with nothing in it but what comes and goes. */
    set clockAway(away) {
        if (away === Boolean(this._clockAway))
            return;
        this._clockAway = away;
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

    /** Its clock stays where it is as the island widens or narrows (see island.js `_onViewWidth`). */
    get keepsMiddle() {
        return true;
    }

    /** The width the island should have to fit what is shown. */
    get preferredWidth() {
        const size = this._sizes;
        // The clock alone (the island widens for the moon and the day only past the room it has), and no narrower
        // beside an activity.
        const place = this._inBar ? 'inBar' : 'hanging';
        const clock = this._pill ? (this._large ? LARGE_PILL_CLOCK : PILL_CLOCK)[place] : size.clock;
        return Math.max(px(clock), this._clockWidth, this._contentWidth);
    }

    /** Current temperature and sky icon: shared with Calendar, no second weather request. */
    _syncWeather() {
        const view = this._weather?.view;
        const ready = this._settings.get_boolean('weather-in-calendar') && view?.status === 'ready';
        const before = this._centerRow ? this.preferredWidth : 0;
        this._weatherBox.visible = Boolean(ready);
        if (ready) {
            this._weatherIcon.gicon = icon(WeatherRules.iconFor(view.current.icon));
            this._weatherTemp.text = WeatherRules.formatTemp(view.current.temp,
                temperatureUnit(this._settings.get_string('weather-unit')));
        }
        if (this._centerRow)
            this._fit();
        if (this._centerRow && this.preferredWidth !== before)
            this.emit('width-changed');
    }

    /** Sizes both sides as wide as the wider (its sign, and its gap to the centre), and finds the width
     * that holds them around the centre. The privacy dots count in the right side. */
    _fit() {
        // Measured only on the stage; off it, the next refresh or showing does it.
        const stage = Boolean(this.get_stage());
        const widthOf = actor => (actor && stage ? Math.ceil(actor.get_preferred_width(-1)[1]) : 0);
        const size = this._sizes;
        // Set only when it changes: each refresh (a song's every update) would lay the row out again.
        const setWidth = (actor, width) => {
            if (!actor.natural_width_set || actor.natural_width !== width)
                actor.width = width;
        };
        // Each end's square as far in as it is from the top and bottom, and the cover's corner no nearer the
        // island's than that (a hanging island's are wider), in CSS pixels (St scales the style).
        const place = this._inBar ? 'inBar' : 'hanging';
        const pill = this._pillHeight / uiScale() || PILL_HEIGHT[place];
        // In a pill the ends are half its height round: a cover at an end keeps concentric with them.
        const corner = this._pill ? pill / 2 : CORNER_RADIUS[place];
        const inset = Math.max(0, Math.round((pill - size.art) / 2), Math.round(corner - size.artRadius));
        if (inset !== this._inset) {
            this._inset = inset;
            this._row.style = `padding: 0 ${cssLength(inset)};`;
        }
        const square = Math.round(px(size.art));
        setWidth(this._lead, square);
        // Each part measured itself, never a box round one just resized: Clutter may still hand back the box's
        // size from before.
        const dots = this._privacyDots.visible && this._inCentre.privacy ? widthOf(this._privacyDots) : 0;
        const right = this._right.visible ? Math.max(square, widthOf(this._right.child)) : 0;
        setWidth(this._right, right || square);
        // The battery and the network at the very end, with the battery's % measured as shown: what it takes is
        // `crowdedStatus`'s to give back below.
        this._status.percentShown = true;
        this._status.profileShown = true;
        this._status.soundShown = true;
        const spacing = stage ? this._trail.get_theme_node().get_length('spacing') : 0;
        const statusWidth = this._status.visible && this._inCentre.status ? widthOf(this._status) : 0;
        const trayWidth = this._trayHost?.get_parent() === this._trail ? widthOf(this._trayHost) : 0;
        const statusAlone = statusWidth + trayWidth + (statusWidth && trayWidth ? spacing : 0);
        // Vitals' values with the gap that sets them from the icons after them; measured with room, as the %'s is.
        const vitalsHere = this._vitals && this._inCentre.vitals;
        if (this._vitals)
            this._vitals.keep = true;
        const vitalsWidth = vitalsHere ? this._vitals.fullWidth : 0;
        const vitalsCost = vitalsWidth ? vitalsWidth + (statusAlone ? spacing : 0) : 0;
        const status = statusAlone + vitalsCost;
        const parts = {vitals: vitalsCost, percent: this._status.percentWidth, profile: this._status.profileWidth, sound: this._status.soundWidth};
        const optional = parts.vitals + parts.percent + parts.profile + parts.sound;
        // The side as wide as the wider of the sign and what is on the trail; the dots alone sit in the end's square, as a
        // sign would.
        const sideWith = shown => {
            const parts = [right, dots, shown].filter(Boolean);
            const trail = parts.reduce((sum, part) => sum + part, 0) + spacing * Math.max(0, parts.length - 1);
            return Math.max(this._lead.visible ? square : 0, trail, dots && square);
        };
        this._trail.x_align = right || status ? Clutter.ActorAlign.END : Clutter.ActorAlign.CENTER;
        // Off the stage (Isle starting mid-song) there is no style to read: St complains and returns a blank one.
        const gapOf = side => (side && stage ? this._left.get_theme_node().get_padding(St.Side.RIGHT) : 0);
        const weather = this._weatherBox.visible ? widthOf(this._weatherBox) : 0;
        const moon = this._moon.visible ? widthOf(this._moon) : 0;
        setWidth(this._moonBalance, moon);
        this._moonBalance.visible = this._moon.visible;
        // The day before the time, the two centred together; not beside an activity (music, a call, the timer, a
        // recording, the assistant at work), whose sides take its room. The unseen dot alone leaves it.
        const activity = (this._lead.visible && this._lead.child !== this._dot) || this._right.visible;
        const date = this._settings.get_boolean('clock-date') && !activity && !this._privacy.recording;
        this._clockDate.visible = date;
        // The time (and the day), each label measured itself, not the row round them, which may still give its size
        // from before; the moon's room on both sides of it.
        let time = 0, moonRoom = 0, weatherRoom = 0, bare = status - optional;
        let keep = {vitals: true, percent: true, profile: true, sound: true};
        if (stage) {
            const labels = [this._clockDate, this._clockTime, this._meridiem].filter(label => label.visible);
            const dayGap = date ? Math.ceil(this._clockDate.get_theme_node().get_margin(St.Side.RIGHT)) : 0;
            const centreGap = this._centerRow.get_theme_node().get_length('spacing');
            weatherRoom = weather ? weather + centreGap : 0;
            moonRoom = moon ? 2 * (moon + centreGap) : 0;
            // A crowded pill: the title is cut first, then the % goes, then the performance mode, then the sound; the
            // network and the battery stay. The room is what the budget leaves after the rest of the island with the
            // optional parts gone; each costs its width on both sides, which are kept as wide as each other.
            const song = this._showsSong && !this._privacy.recording;
            const natural = song ? this._songNatural() : 0;
            const fixed = this._privacy.recording ? widthOf(this._elapsed) : song ? 0 :
                labels.reduce((sum, label) => sum + widthOf(label), 0) +
                this._clock.get_theme_node().get_length('spacing') * (labels.length - 1) + dayGap;
            const base = 2 * px(inset) + 2 * (sideWith(bare) + gapOf(sideWith(bare))) + moonRoom + weatherRoom + fixed;
            const cost = Object.fromEntries(Object.entries(parts).map(([name, width]) => [name, 2 * width]));
            const fit = crowdedStatus({room: px(CROWD_MAX) - base, title: natural, parts: cost, least: song ? px(TITLE_LEAST) : 0});
            keep = fit.keep;
            time = song ? this._fitSong(fit.title) : fixed;
        }
        const shown = status - (keep.vitals ? 0 : parts.vitals) - (keep.percent ? 0 : parts.percent) - (keep.profile ? 0 : parts.profile) - (keep.sound ? 0 : parts.sound);
        if (this._vitals)
            this._vitals.keep = vitalsHere ? keep.vitals : true;
        this._status.percentShown = keep.percent;
        this._status.profileShown = keep.profile;
        this._status.soundShown = keep.sound;
        const side = sideWith(shown);
        const gap = gapOf(side);
        for (const slot of [this._left, this._rightSide])
            setWidth(slot, side && side + gap);
        // The clock alone with its sides: the island no wider than that needs, nor than the clock alone.
        const clockWidth = !side && time ? time + moonRoom + weatherRoom + 2 * px((this._large ? LARGE_CLOCK_SIDE : CLOCK_SIDE)[place]) : 0;
        this._clockWidth = 2 * Math.ceil(clockWidth / 2);
        if (!side) {
            this._contentWidth = 0;
            return;
        }
        const width = 2 * px(inset) + 2 * (side + gap) + time + moonRoom + weatherRoom;
        // Even, so the centre sits on whole pixels.
        this._contentWidth = 2 * Math.ceil(width / 2);
    }

    /** The song's words as wide as they are, SONG_MAX at most, in stage pixels. */
    _songNatural() {
        const text = this._song.clutter_text;
        // Measured only for new words or another size of type, and on a copy laid out with no width: the label's
        // own, once cut short, would answer with the width it was cut to.
        const key = `${this._songMarkup}\n${text.font_name}`;
        if (key !== this._songKey) {
            this._songKey = key;
            const layout = text.get_layout().copy();
            layout.set_width(-1);
            this._songWidth = Math.min(layout.get_pixel_size()[0], Math.round(px(SONG_MAX)));
        }
        return this._songWidth;
    }

    /** The song's label as wide as its words, or `limit` (cut short past it); that width, in stage pixels. */
    _fitSong(limit) {
        const width = Math.max(0, Math.min(this._songNatural(), Math.round(limit)));
        if (!this._song.natural_width_set || this._song.natural_width !== width)
            this._song.width = width;
        return width;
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

    /** Whether the item `id` has something to show: what `visibleItems` is given. */
    _itemVisible(id) {
        if (id === 'vitals')
            return Boolean(this._vitals) && this._settings.get_string('vitals-in-pill') !== 'off' && this._vitals.hasValues;
        if (id === 'tray')
            return Boolean(this._barItems) && this._settings.get_boolean('bar-in-island') && this._barItems.shown > 0;
        if (id === 'privacy')
            return this._showingPrivacy();
        return true;
    }

    /** Puts each item the layout puts in the centre into the trail, and takes the rest out of it (the side islands
     * show those). The trail keeps its own order (the sign, the dots, Vitals, then the icons). */
    _syncContainers() {
        const layout = resolveLayout(decodeLayout(this._settings.get_strv('container-item-layout')));
        const shown = visibleItems(layout, {visible: id => this._itemVisible(id), secondary: this._secondary});
        const home = id => CONTAINERS.find(name => shown[name].includes(id));
        // Each part hides on its own; with both off the actor stays (in the centre) for the profile, sound and GNOME's icons.
        this._status.batteryShown = this._settings.get_boolean('battery-in-island');
        this._status.networkShown = this._settings.get_boolean('network-in-island');
        this._status.shown = false;
        const pieces = {
            vitals: [this._vitals, home('vitals')],
            privacy: [this._privacyDots, home('privacy') ?? 'centre'],
            status: [this._status, null],
            tray: [this._trayHost, home('tray')],
        };
        if (this._trayHost) {
            const wantsTray = pieces.tray[1] === 'centre';
            const row = this._barItems.row;
            if (wantsTray && row.get_parent() !== this._trayHost) {
                const parent = row.get_parent();
                if (parent?.set_child)
                    parent.set_child(null);
                else
                    parent?.remove_child(row);
                this._trayHost.set_child(row);
            } else if (!wantsTray && row.get_parent() === this._trayHost) {
                this._trayHost.set_child(null);
            }
        }
        this._inCentre = {vitals: pieces.vitals[1] === 'centre', privacy: pieces.privacy[1] === 'centre', status: pieces.status[1] === 'centre'};
        for (const [, [actor, name]] of Object.entries(pieces)) {
            if (!actor)
                continue;
            if (name !== 'centre') {
                actor.get_parent()?.remove_child(actor);
                continue;
            }
            if (actor.get_parent() !== this._trail) {
                actor.get_parent()?.remove_child(actor);
                this._trail.add_child(actor);
            }
        }
        const trail = [this._right, this._privacyDots, this._vitals, this._status, this._trayHost]
            .filter(actor => actor && actor.get_parent() === this._trail);
        trail.forEach((actor, index) => this._trail.set_child_at_index(actor, index));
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
        if (on === this._moon.visible)
            return;
        // Measured before it shows: the clock alone makes room for it (see `preferredWidth`).
        const widthBefore = this.preferredWidth;
        this._moon.visible = on;
        this._fit();
        if (this.preferredWidth !== widthBefore)
            this.emit('width-changed');
    }

    /** Whether a click on the battery and network icons opens Quick Settings: only the island's own copy does. */
    set statusClickable(clickable) {
        this._status.clickable = clickable;
        if (this._vitals)
            this._vitals.clickable = clickable;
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
        this._applySizes();
        // Measured afresh, not told: the island reads the width as it shapes itself (see `bodyHeight`).
        this._fit();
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
        this._applySizes();
        this._refresh();
    }

    /** The signs' sizes where the island is: below the bar, or in it as a notch or a pill. */
    get _sizes() {
        return (this._large ? LARGE_SIZES : SIZES)[!this._inBar ? 'hanging' : this._pill ? 'pillInBar' : 'inBar'];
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
        this._applySizes();
        if (inBar)
            this.add_style_class_name('isle-compact-in-bar');
        else
            this.remove_style_class_name('isle-compact-in-bar');
        this._refresh();
    }

    /** Every sign at the size its place asks for. */
    _applySizes() {
        const size = this._sizes;
        this._sizeSigns();
        this._bars.maxHeight = size.bars;
        this._moon.icon_size = iconSize(size.moon);
        this._phone.icon_size = this._micOff.icon_size = this._secondPhone.icon_size = iconSize(size.call);
    }

    /** Sizes the signs set in stage pixels (cover, assistant, the timer's ring) for the place and the scale. */
    _sizeSigns() {
        const size = this._sizes;
        this._art.resize(size.art, size.artRadius);
        this._secondArt.resize(size.art, size.artRadius);
        this._assistant.resize(size.art, size.bot);
        this._ring.resize(size.ring);
        this._secondRing.resize(size.ring);
    }

    /** Whether the user is away (no input for a while); the bars rest meanwhile, nobody is watching. */
    get idle() {
        return this._idle;
    }

    /** Starts or rests the bars. */
    set idle(idle) {
        this._idle = idle;
        this._syncBars();
    }

    /** Picks what each side shows, and emits `width-changed` when the island needs another width. */
    _refresh() {
        const {nowPlaying, pomodoro} = this._daemon.state;
        this._status.sync();
        this._syncContainers();
        const playing = Playback.isPlaying(nowPlaying);
        // A paused song stays until its player closes, a browser's until it is over; none with the Music page left out.
        const hasTrack = Playback.showsClosed(nowPlaying) && !this._settings.get_strv('hidden-pages').includes('music');
        const timerActive = pomodoro && pomodoro.phase !== 'idle';
        const recording = this._privacy.recording;
        const onCall = this._call.active;
        const widthBefore = this.preferredWidth;

        // The first activity that applies takes the left: recording, a call, the music, the timer. The next, if any,
        // shows its sign on the right; the rest only on the open island.
        const activities = [recording && 'recording', onCall && 'call', hasTrack && 'music', timerActive && 'timer']
            .filter(Boolean);
        const [primary, second] = activities;
        // On a call the green phone already says the microphone is on, unless another app records too.
        const privacy = this._showingPrivacy() ? this._privacy : {};
        const microphone = privacy.microphone && (!onCall || this._call.othersRecording);
        // Sharing with a phone: a dot of its own, whatever Settings says of the others, so it's never forgotten.
        const phone = Boolean(this._daemon.state.share?.active);
        const dots = {camera: privacy.camera, microphone, screenShare: privacy.screenShare, phone};
        // Left: the activity's sign, else the unread dot.
        let left = {recording: this._recordingDot, call: this._phone, music: this._art, timer: this._ring}[primary] ?? null;
        if (!left && this._unseen)
            left = this._dot;
        if (this._lead.child !== left)
            this._swap(this._lead, left);
        this._lead.visible = Boolean(left);
        // Right, the first that applies: isled down, the assistant at work, a call's muted microphone, the next
        // activity's sign, what goes with the first (the song's bars; the timer's ring says it all on the left).
        let right = second ? {music: this._secondArt, timer: this._secondRing, call: this._secondPhone}[second]
            : primary === 'music' ? this._bars : null;
        if (onCall && this._call.muted)
            right = this._micOff;
        if (this._assistantBusy)
            right = this._assistant;
        this._assistant.alive = right === this._assistant;
        if (this._isServiceDown)
            right = this._serviceDown;
        this._privacyDots.update(dots);
        if (this._right.child !== right)
            this._swap(this._right, right);
        // Hidden when empty: then nothing on the right is measured (see `_fit`).
        this._right.visible = Boolean(right);
        // Paused: the bars rest, dimmed, and the timer's ring, all of it. Eased only to a change: each refresh ran two
        // 200 ms eases to nothing.
        for (const [actor, on, paused] of [[this._bars, playing, PAUSED_OPACITY], [this._ring, pomodoro?.running, PAUSED_OPACITY],
            [this._secondRing, pomodoro?.running, PAUSED_OPACITY]]) {
            const opacity = on ? 255 : paused;
            if (!restsAt(actor, 'opacity', opacity))
                actor.ease({opacity, duration: 200});
        }
        this._syncBars();

        if (timerActive) {
            this._ring.color = this._secondRing.color = Theme.semantic(timerColor(pomodoro.phase));
            this._refreshRing();
        } else {
            this._cancel('ring');
        }
        const art = primary === 'music' ? this._art : this._secondArt;
        const track = hasTrack ? `${nowPlaying.title}\n${nowPlaying.artist ?? ''}` : '';
        // The title in the clock's place: only while the song plays and leads, so a pause gives the time back.
        this._showsSong = playing && primary === 'music' && !recording && this._settings.get_boolean('compact-song-title');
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
        for (const actor of [this._art, this._secondArt])
            actor.ease(fade);
        if (this._showsSong)
            this._song.ease(fade);
    }

    /** Puts `sign` in `side`, fading in once on screen: one sign giving way to another reads as a change. */
    _swap(side, sign) {
        side.child = sign;
        if (!sign || !this.mapped || !St.Settings.get().enable_animations)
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

    /** The timer's ring, redrawn every few seconds while it shows; its words (for a screen reader) the time left. */
    _refreshRing() {
        const {pomodoro} = this._daemon.state;
        // Only while one shows: on the left, or the timer second, on the right.
        const ring = this._lead.child === this._ring ? this._ring : this._right.child === this._secondRing ? this._secondRing : null;
        if (!pomodoro || pomodoro.phase === 'idle' || !this.mapped || !ring) {
            this._cancel('ring');
            return;
        }
        const now = Format.nowMs();
        // Lit with the time gone, from 12 o'clock clockwise (Ring).
        ring.progress = 1 - leftOf(pomodoro, now);
        const remaining = pomodoro.running ? Math.max(0, pomodoro.ends_at_ms - now) : pomodoro.remaining_ms;
        ring.accessible_name = `${Format.phaseName(pomodoro.phase)}, ${Format.duration(remaining)} left${pomodoro.running ? '' : ', paused'}`;
        if (pomodoro.running)
            this._later('ring', RING_REFRESH_S * 1000, () => this._refreshRing());
    }

    /** Bars dance only when on screen, the user is here and the song plays. */
    _syncBars() {
        const playing = this.mapped && !this._idle && Playback.isPlaying(this._daemon.state.nowPlaying);
        this._bars.playing = playing;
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

    /** Sets the clock's text; `watchClock` calls it again as the minute changes. */
    _tickClock() {
        const before = `${this._clockTime.text}${this._meridiem.text}`;
        const dateBefore = this._clockDate.text;
        const {time, meridiem} = Format.clockParts();
        this._clockTime.text = time;
        this._meridiem.text = meridiem;
        this._meridiem.visible = Boolean(meridiem);
        this._clockDate.text = this._settings.get_boolean('clock-date') ? Format.shortDate() : '';
        this._sideClock.text = `${time}${meridiem ? ` ${meridiem}` : ''}`;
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
        if (this._trayHost?.child === this._barItems?.row)
            this._trayHost.set_child(null);
        this._daemon.disconnect(this._daemonChanged);
        this._settings.disconnect(this._settingsChanged);
        this._settings.disconnect(this._songChanged);
        this._settings.disconnect(this._dateChanged);
        this._settings.disconnect(this._pagesChanged);
        for (const id of [...this._barChanged, ...this._containerChanged])
            this._settings.disconnect(id);
        if (this._barItemsChanged)
            this._barItems.disconnect(this._barItemsChanged);
        for (const id of this._botLookChanged)
            this._settings.disconnect(id);
        this._privacy.disconnect(this._privacyChanged);
        this._call.disconnect(this._callChanged);
        // Slots may hold actors that are not currently children.
        for (const actor of [this._ring, this._art, this._dot, this._recordingDot, this._bars, this._phone, this._micOff, this._assistant, this._serviceDown,
            this._secondRing, this._secondArt, this._secondPhone]) {
            if (!actor.get_parent())
                actor.destroy();
        }
    }
});
