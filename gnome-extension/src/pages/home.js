// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {BATTERY_SIZES} from '../batteryRules.js';
import {timerColor} from '../compact.js';
import {VERTICAL, iconSize, px} from '../compat.js';
import {LARGE_PAGE_HEIGHT, PAGE_HEIGHT, TABS} from '../expanded.js';
import * as Format from '../format.js';
import {GAP, PAGE_TOP, cardWidth, cardWidths, homeLayout, placeCards} from '../homeRules.js';
import {MonthGrid, startOfDay} from '../monthGrid.js';
import {showsClosed} from '../playback.js';
import {notificationIcon, plainBody} from '../notifications.js';
import {shownText} from '../notificationRules.js';
import {TILES} from '../systemTileRules.js';
import {mayChange, shownTasks} from '../taskRules.js';
import {TaskStore} from '../taskStore.js';
import {BatteryPill, Lines, Ring, deviceIcon, icon, iconButton, label, listDot, pressable, setButtonIcon,
    wrapLines} from '../widgets.js';
import {notificationBadge} from './notifications.js';
import {Page} from './page.js';
import {DEFAULT_STATE, remainingMs} from './timer.js';
import {Bar, mark} from './usage.js';
import {Meter} from './system.js';
import {SystemTiles} from './systemTiles.js';

/** The timer card's ring (CSS px), on Standard and Large: with its buttons under it, as tall as the card's inside. */
const RING = {standard: 70, large: 106};
/** Rows a card lists at most: reminders, usage plans, devices; notifications and events two. */
const MAX_ROWS = 3;
/** Why a tick was refused shows this long. */
const REFUSED_MS = 6000;
const MAX_NEWS = 2;
/** A ticked reminder waits this long before it is done, so a second tap undoes it (as on the Reminders page). */
const TICK_LINGER_MS = 900;
/** The line drawn through a ticked reminder's words (the Reminders page's). */
const STRIKE_MS = 180;
/** A caption's icon, as bright as its name (0.6). */
const CAPTION_ICON_OPACITY = 153;
/** The stylesheet's room in a card (CSS px): a card's padding, the caption line (Large's taller) and the space under
 * it, below the page's top padding (PAGE_TOP); `_fitRows` leaves rows in by what is left. */
const CARD_PADDING = 10;
const CAPTION = 24;
const CAPTION_LARGE = 27;
const CONTENT_SPACING = 6;
/** The calendar card's month at its widest (CSS px): seven columns of 36, centred in a wider card. */
const MONTH_WIDEST = 7 * 36;

/** A one-line label cut short with "…" when it runs out of room. */
function line(text, styleClass, props = {}) {
    const shown = label(text, styleClass, props);
    shown.clutter_text.ellipsize = Pango.EllipsizeMode.END;
    return shown;
}

/** A card's caption: its page's icon and name, dim, on the line every card's caption sits on; `aside` at its right. */
function caption(name, aside = null) {
    const box = new St.BoxLayout({style_class: 'isle-home-caption'});
    // Bundled icons are white pictures, which take no colour: as dim as the name by their opacity.
    box.add_child(new St.Icon({gicon: icon(TABS[name].icon), icon_size: iconSize(14), style_class: 'isle-home-caption-icon',
        opacity: CAPTION_ICON_OPACITY, y_align: Clutter.ActorAlign.START}));
    box.add_child(label(TABS[name].label, 'isle-home-caption-label', {x_expand: true, y_align: Clutter.ActorAlign.START}));
    if (aside)
        box.add_child(aside);
    return box;
}

/** Empties `box` for new rows when what they show (`shown`, any JSON) changed; false, keeping them, when not: rows
 * built anew would be styled and laid out again in the frame Home opens in. */
function renew(box, shown) {
    const key = JSON.stringify(shown);
    if (box._shown === key)
        return false;
    box._shown = key;
    box.destroy_all_children();
    return true;
}

/** `text` wrapped on up to `lines` lines, the last cut short with "…" only past them. */
function wrapped(text, styleClass, lines) {
    const shown = label(text, styleClass, {y_align: Clutter.ActorAlign.FILL});
    wrapLines(shown, Pango.EllipsizeMode.END);
    return new Lines(shown, lines, {y_align: Clutter.ActorAlign.START});
}

/** A card's side when it has nothing: `gicon` (its page's, or the music player's) over one dim line, centred, as
 * quiet in every card. */
function quiet(gicon, text) {
    const box = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-quiet-box', x_expand: true, y_expand: true,
        x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER});
    box.add_child(new St.Icon({gicon, icon_size: iconSize(20), opacity: CAPTION_ICON_OPACITY,
        style_class: 'isle-home-quiet-icon', x_align: Clutter.ActorAlign.CENTER}));
    box.add_child(label(text, 'isle-home-quiet', {x_align: Clutter.ActorAlign.CENTER}));
    return box;
}

/** The calendar card's month: as wide as its card, but no wider than MONTH_WIDEST, centred. Asks for that much,
 * so a narrower card gives it all it has and a wider one centres it. */
const MonthColumn = GObject.registerClass(
class MonthColumn extends St.BoxLayout {
    vfunc_get_preferred_width(forHeight) {
        const [least, natural] = super.vfunc_get_preferred_width(forHeight);
        return [least, Math.max(natural, px(MONTH_WIDEST))];
    }

    /** Puts `title` over the first column: its left edge on the left edge of a two-digit date there (the last
     * week's first day always is one), wherever the card's width leaves the month. Moved, not laid out again. */
    vfunc_allocate(box) {
        super.vfunc_allocate(box);
        const day = this.title && this.get_last_child()?.get_last_child()?.get_first_child()?.get_first_child()?.child
            ?.get_first_child();
        if (!day)
            return;
        const inset = (box.get_width() / 7 - day.width) / 2;
        this.title.translation_x = Math.round(box.x1 - this.title.allocation.x1 + Math.max(0, inset));
    }
});

/** Lays the cards side by side on whole pixels, in one row or more (see `homeLayout`), the rows GAP apart. */
const HomeRow = GObject.registerClass(
class HomeRow extends St.Widget {
    _init() {
        super._init({x_expand: true, y_expand: true});
        /** Each row's cards shown, `[[{actor, widths}]]`, `widths` their least and preferred in CSS px. */
        this.rows = [];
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
        const gap = Math.round(px(GAP));
        const count = this.rows.length;
        const tall = Math.floor((height - gap * (count - 1)) / Math.max(1, count));
        this.rows.forEach((row, line) => {
            // The page's padding is the row's edge: none here.
            const places = placeCards(row.map(card => card.widths.map(w => Math.round(px(w)))),
                {width: Math.floor(width), edge: 0, gap});
            const y = line * (tall + gap);
            row.forEach(({actor}, at) => {
                const {x, width: cardWidth} = places[at];
                actor.allocate(Clutter.ActorBox.new(x, y, x + cardWidth, y + tall));
            });
        });
    }
});

export const HomePage = GObject.registerClass({
    Signals: {
        // A card's body was clicked: show that page.
        'open-page': {param_types: [GObject.TYPE_STRING]},
    },
}, class HomePage extends Page {
    /** `center` keeps the notifications, `settings` are Isle's. The other pages come with `fit`. */
    _init(daemon, center, settings, {height}) {
        super._init(daemon, {style_class: 'isle-page isle-home', layout_manager: new Clutter.BinLayout(), height});
        this.name = 'home';
        this._center = center;
        this._settings = settings;
        this._taskStore = new TaskStore(daemon, settings);
        /** Each card built, by its page's name: `{name, page, actor, update, start?, stop?}`. */
        this._cards = new Map();
        /** The names of the cards shown, in order. */
        this._shown = [];
        this._width = null;
        /** CSS px the page is taller than its size's for rows past the first (see `homeLayout`). */
        this._extraHeight = 0;
        this._large = false;
        this._sharing = false;
        /** Signal handlers held only while Home shows: `[object, id]`. */
        this._live = [];

        this._row = new HomeRow();
        this.add_child(this._row);
        // With no card to show: where to pick some, quietly.
        this._empty = label('Pick cards for Home in Settings → Pages → Home', 'isle-empty-hint', {visible: false,
            x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER});
        this.add_child(this._empty);
        this.connect('destroy', () => this._letGo());
    }

    /** The island's width for Home (stage px, even); see `fit`. */
    get preferredWidth() {
        return this._width;
    }

    /** Lays the cards picked in Settings → Pages → Home out for `pages` (the pages with a tab now, in order;
     * ExpandedView's), on the display and beside the header `fit`'s other arguments describe (see `homeLayout`). */
    fit({pages, ...display}) {
        const byName = new Map(pages.map(page => [page.name, page]));
        const picked = this._settings.get_strv('home-cards');
        const music = showsClosed(this.daemon.state.nowPlaying);
        const {cards, rows, width, height} = homeLayout({pages: [...byName.keys()]
            .filter(name => picked.includes(name) && (music || name !== 'music')), ...display});
        this._width = Math.ceil(px(width) / 2) * 2;
        const resized = display.large !== this._large;
        this._large = display.large;
        const lines = rows.map(row => row.length).join();
        const extra = height - (this._large ? LARGE_PAGE_HEIGHT : PAGE_HEIGHT);
        if (extra !== this._extraHeight) {
            this._extraHeight = extra;
            this.emit('extra-height-changed');
        }
        if (!resized && this._empty.visible === !cards.length && cards.join() === this._shown.join() && lines === this._lines)
            return;
        this._lines = lines;
        for (const name of cards) {
            if (!this._cards.has(name))
                this._cards.set(name, this._build(name, byName.get(name)));
        }
        for (const [name, card] of this._cards)
            card.actor.visible = cards.includes(name);
        // In order, so the keyboard goes through them as they show.
        cards.forEach((name, at) => this._row.set_child_at_index(this._cards.get(name).actor, at));
        const was = this._shown;
        this._shown = cards;
        this._row.rows = rows.map(row => row.map(name => ({actor: this._cards.get(name).actor, widths: cardWidths(name, this._large)})));
        this._row.queue_relayout();
        this._empty.visible = cards.length === 0;
        if (this.active) {
            for (const name of was.filter(each => !cards.includes(each)))
                this._cards.get(name).stop?.();
            for (const name of cards) {
                if (!was.includes(name))
                    this._startCard(this._cards.get(name));
                else if (resized)
                    this._cards.get(name).update();
            }
        }
        this.markCold();
    }

    get extraHeight() {
        return this._extraHeight;
    }

    /** A row's height (CSS px): the page's as Settings → Size has it, whatever further rows add. */
    get _rowPageHeight() {
        return this.pageHeight - this._extraHeight;
    }

    /** Settings → Size: the timer's ring as a row is tall. */
    onPageHeight() {
        this._cards.get('focus')?.resize?.(this._rowPageHeight > PAGE_HEIGHT);
    }

    /** While the screen is shared or recorded, the cards leave out what notifications say and what was copied, as
     * their pages do. */
    set sharing(sharing) {
        if (sharing === this._sharing)
            return;
        this._sharing = sharing;
        if (this.active) {
            this._cards.get('notifications')?.update();
        } else {
            this.markCold();
        }
    }

    /** Out of sight, the cards as they are now, laid out ahead (see `Expanded.warmPage`). */
    warmUp() {
        for (const name of this._shown)
            this._cards.get(name).update();
    }

    onActivate() {
        // It tells of nothing by itself.
        if (this._settings.get_boolean('super-productivity') && this._shown.includes('reminders'))
            this.daemon.attemptQuietly('onlineTasks', 'Look');
        const watched = {
            pomodoro: 'focus', tasks: 'reminders', taskLists: 'reminders', events: 'calendar',
            usage: 'usage', system: 'devices',
        };
        this._hold(this.daemon, this.daemon.connect('changed', (_daemon, key) => {
            if (watched[key] && this._shown.includes(watched[key]))
                this._cards.get(watched[key]).update();
        }));
        for (const signal of ['changed', 'seen-changed'])
            this._hold(this._center, this._center.connect(signal, () => this._cards.get('notifications')?.update()));
        for (const name of this._shown)
            this._startCard(this._cards.get(name));
    }

    onDeactivate() {
        for (const name of this._shown)
            this._cards.get(name).stop?.();
        this._letGo();
    }

    _startCard(card) {
        card.start?.();
        card.update();
    }

    _hold(object, id) {
        this._live.push([object, id]);
    }

    _letGo() {
        for (const [object, id] of this._live)
            object.disconnect(id);
        this._live = [];
    }

    // Cards

    /** A card for `page`: its caption over what its `_<name>Card` makes (the music card is the Music page's own,
     * cover and all), its body opening the page. */
    _build(name, page) {
        const parts = name === 'music' ? {body: page.homeCard(), caption: false, update: () => {}} : this[`_${name}Card`](page);
        const card = {name, page, ...parts};
        let child = parts.body;
        if (parts.caption !== false) {
            child = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-content', x_expand: true, y_expand: true});
            child.add_child(parts.caption ?? caption(name, parts.aside));
            parts.body.y_expand = true;
            child.add_child(parts.body);
        }
        card.actor = pressable(new St.Button({style_class: `isle-home-card isle-home-card-${name}`, child, can_focus: true,
            accessible_name: TABS[name].label, x_expand: false, y_expand: true}), {dims: true});
        card.actor.connect('clicked', () => this.emit('open-page', name));
        // Its page changed out of sight: Home is laid out ahead again too, before it next shows.
        const cold = page.connect('cold', () => this.markCold());
        card.actor.connect('destroy', () => page.disconnect(cold));
        if (name === 'music') {
            card.start = () => (page.homeShown = true);
            card.stop = () => (page.homeShown = false);
        }
        this._row.add_child(card.actor);
        return card;
    }

    /** A card's quiet side when it has nothing: see `quiet`. */
    _quiet(name, text = '') {
        const box = quiet(icon(TABS[name].icon), text);
        box.visible = false;
        return box;
    }

    /** Leaves in `rows` (its children, one per item of `total`) as many as its card has room for, from the first;
     * returns how many. Rows may wrap, so they are measured, at the card's inside width. */
    _fitRows(name, rows, total, more = null) {
        const children = rows.get_children();
        if (!rows.get_stage() || !children.length)
            return children.length;
        // Rows built a moment ago, out of sight, have no style yet: measured in the default font they come out far
        // taller. Each must be styled itself (an unmapped child is only marked to be).
        const styled = actor => {
            if (!(actor instanceof St.Widget))
                return;
            actor.ensure_style();
            actor.get_children().forEach(styled);
        };
        styled(rows);
        if (more)
            styled(more);
        const inside = px(cardWidth(name, this._large) - 2 * CARD_PADDING);
        const caption = this._large ? CAPTION_LARGE : CAPTION;
        const room = px(this._rowPageHeight - PAGE_TOP - 2 * CARD_PADDING - caption - CONTENT_SPACING);
        if (more && !more.text)
            more.text = '+1 more';
        const moreHeight = more ? more.get_preferred_height(inside)[1] : 0;
        // Row by row: the box, never laid out yet, keeps the height it first measured as rows go.
        const heights = children.map(child => child.get_preferred_height(inside)[1]);
        const spacing = rows.layout_manager.spacing;
        const height = count => heights.slice(0, count).reduce((sum, each) => sum + each, 0) + spacing * (count - 1);
        let shown = children.length;
        // A wrapped line's measure keeps a pixel spare (see `Lines`): two of them may still fit.
        while (shown > 1 && height(shown) + (shown < total ? moreHeight : 0) > room + px(2))
            shown--;
        children.slice(shown).forEach(child => child.destroy());
        return shown;
    }

    // The ring with the time alone in its middle (its colour says the phase), its buttons under it with their names; no
    // caption, the whole card is the timer.
    _focusCard() {
        const time = label('25:00', 'isle-home-timer-time', {x_align: Clutter.ActorAlign.CENTER, y_align: Clutter.ActorAlign.CENTER});
        const ring = new Ring({size: RING.standard, lineWidth: 4, trackOpacity: 0.14, child: time});
        ring.x_align = Clutter.ActorAlign.CENTER;
        const control = (iconName, name, onClick) => {
            const button = iconButton(iconName, 'isle-button-round isle-home-timer-button', onClick, {size: 14});
            button.x_align = Clutter.ActorAlign.CENTER;
            const box = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-timer-control'});
            box.add_child(button);
            box.add_child(label(name, 'isle-home-timer-label', {x_align: Clutter.ActorAlign.CENTER}));
            return {box, button, name: box.get_last_child()};
        };
        const toggle = control('isle-play-symbolic', 'Start', () => {
            const state = this.daemon.state.pomodoro;
            this.daemon.call('pomodoro', state?.running ? 'Pause' : 'Start');
        });
        const end = control('isle-stop-symbolic', 'Stop', () => this.daemon.call('pomodoro', 'Stop'));
        end.button.accessible_name = 'Stop the timer';
        const controls = new St.BoxLayout({style_class: 'isle-home-timer-controls', x_align: Clutter.ActorAlign.CENTER});
        controls.add_child(toggle.box);
        controls.add_child(end.box);
        const body = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-timer', x_expand: true,
            y_align: Clutter.ActorAlign.CENTER});
        body.add_child(ring);
        body.add_child(controls);
        const update = () => {
            const state = this.daemon.state.pomodoro ?? DEFAULT_STATE;
            const idle = state.phase === 'idle';
            const remaining = remainingMs(state);
            ring.color = timerColor(state.phase);
            ring.progress = idle ? 0 : remaining / state.duration_ms;
            time.text = Format.duration(remaining);
            const verb = state.running ? 'Pause' : idle ? 'Start' : 'Resume';
            setButtonIcon(toggle.button, state.running ? 'isle-pause-symbolic' : 'isle-play-symbolic');
            toggle.name.text = verb;
            toggle.button.accessible_name = `${verb} the timer`;
            end.box.visible = !idle;
            // Just after the shown second changes, while it runs; at zero isled brings the next phase.
            if (this.active && state.running && remaining > 0)
                this.later('focus', (remaining % 1000) + 15, update);
        };
        const resize = large => ring.resize(large ? RING.large : RING.standard);
        resize(this._large);
        // The ring's colour is the look's (see Island `refreshTheme`).
        body.syncTheme = update;
        return {body, caption: false, update, resize, stop: () => this.cancel('focus')};
    }

    _calendarCard(page) {
        const monthGrid = new MonthGrid({fill: true});
        // "DECEMBER 2026" as the Calendar page titles its month, on the line the other cards' captions sit on.
        const monthName = label('', 'isle-cal-month-name', {y_align: Clutter.ActorAlign.START});
        const year = label('', 'isle-cal-year', {y_align: Clutter.ActorAlign.START});
        const title = new St.BoxLayout({style_class: 'isle-home-caption isle-home-month-title'});
        title.add_child(monthName);
        title.add_child(year);
        const body = new MonthColumn({...VERTICAL, x_expand: true, x_align: Clutter.ActorAlign.CENTER,
            y_align: Clutter.ActorAlign.CENTER});
        body.title = title;
        body.add_child(monthGrid.weekdays);
        body.add_child(monthGrid.grid);
        let shown;
        const update = () => {
            const today = startOfDay(new Date());
            const month = new Date(today.getFullYear(), today.getMonth(), 1);
            const busy = page.busyDays(month);
            const key = JSON.stringify([today, ...busy, this._large, px(1)]);
            if (shown === key)
                return;
            shown = key;
            const now = Format.localDateTime(today);
            monthName.text = now.format('%OB').toUpperCase();
            year.text = now.format('%Y');
            const rows = monthGrid.rows(month);
            const room = this._large ? 138 : 92;
            const rowHeight = Math.floor(px(Math.min(this._large ? 27 : 18, room / rows)));
            monthGrid.render(month, {today, busy, rowHeight, tall: this._large});
        };
        let source, changed;
        const start = () => {
            source = Main.panel.statusArea.dateMenu?._eventSource;
            changed = source?.connect('changed', update);
        };
        const stop = () => {
            if (changed)
                source.disconnect(changed);
            source = changed = null;
        };
        return {body, caption: title, update, start, stop};
    }

    _remindersCard() {
        const count = label('', 'isle-home-count isle-home-count-reminders', {y_align: Clutter.ActorAlign.START});
        const rows = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-rows'});
        const more = label('', 'isle-home-more');
        const none = this._quiet('reminders');
        const body = new St.BoxLayout({...VERTICAL});
        for (const child of [rows, more, none])
            body.add_child(child);
        /** Ticked a moment ago, waiting to be done: its key → the task. */
        const ticked = new Map();
        let refusal = '';
        /** Done here, not yet where they are kept (an account may take seconds). */
        const gone = new Set();
        /** Those of `gone` that got no answer. */
        const unsure = new Set();
        const done = async task => {
            ticked.delete(task.key);
            gone.add(task.key);
            update();
            const kept = await this._taskStore.setDone(task, true);
            if (!kept)
                return;
            // Refused: back among the rest, and why for a moment, in the line for what doesn't fit. Unsure, it is back
            // only after those words: it may be done yet.
            if (kept.unsure)
                unsure.add(task.key);
            else
                gone.delete(task.key);
            if (this._destroyed)
                return;
            refusal = kept.why;
            update();
            this.later('refusal', REFUSED_MS, () => {
                refusal = '';
                unsure.forEach(key => gone.delete(key));
                unsure.clear();
                update();
            }, {keep: true});
        };
        // Each line of the title struck in turn, as wide as its own words (the Reminders page strikes its one line).
        const strike = (title, strikes) => {
            // Its lines as drawn: the label's own layout, wrapped and cut as shown, at the display's scale (a fresh
            // layout breaks a long title elsewhere on a 200% display). An iterator: GNOME 46's GJS throws on a line.
            const text = title.child.clutter_text;
            const scale = text.get_resource_scale();
            // What it was given: its `width` is what it would like, while a new style waits to be laid out.
            const room = Math.floor(title.child.get_allocation_box().get_width());
            const lines = [];
            const each = text.get_layout().get_iter();
            do {
                const [, {y, width, height}] = each.get_line_extents();
                if (width > 0)
                    lines.push({width: Math.min(room, width / Pango.SCALE / scale), middle: (y + height / 2) / Pango.SCALE / scale});
            } while (lines.length < 2 && each.next_line());
            const widths = lines.map(line => line.width);
            const count = lines.length;
            const whole = widths.reduce((sum, width) => sum + width, 0) || 1;
            let delay = 0;
            strikes.destroy_all_children();
            widths.forEach((width, i) => {
                const line = new St.Widget({style_class: 'isle-reminder-strike', scale_x: 0, width,
                    x: 0, y: Math.round(lines[i].middle - 0.75)});
                line.set_pivot_point(0, 0.5);
                strikes.add_child(line);
                const duration = Math.round(STRIKE_MS * width / whole);
                line.ease({scale_x: 1, delay, duration, mode: count > 1 ? Clutter.AnimationMode.LINEAR : Clutter.AnimationMode.EASE_OUT_QUAD});
                delay += duration;
            });
        };
        const tick = (task, check, title, strikes) => {
            if (ticked.has(task.key)) {
                ticked.delete(task.key);
                this.cancel(`tick-${task.key}`);
                check.remove_style_pseudo_class('checked');
                check.accessible_name = `Mark “${task.title}” as done`;
                check.child.scale_x = check.child.scale_y = 0;
                title.child.remove_style_class_name('done');
                for (const line of strikes.get_children()) {
                    line.remove_transition('scale-x');
                    line.ease({scale_x: 0, duration: STRIKE_MS, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
                }
                return;
            }
            ticked.set(task.key, task);
            check.add_style_pseudo_class('checked');
            check.accessible_name = `“${task.title}” is done: undo`;
            check.child.ease({scale_x: 1, scale_y: 1, duration: 200, mode: Clutter.AnimationMode.EASE_OUT_BACK});
            title.child.add_style_class_name('done');
            strike(title, strikes);
            this.later(`tick-${task.key}`, TICK_LINGER_MS, () => done(task));
        };
        const update = () => {
            if (ticked.size)
                return;
            const groups = this._taskStore.groups();
            const view = this._taskStore.view;
            const due = shownTasks(groups, view);
            const keys = new Set(due.map(({key}) => key));
            for (const key of [...gone].filter(each => !keys.has(each)))
                gone.delete(key);
            const open = due.filter(({key}) => !gone.has(key));
            const several = groups.length > 1;
            count.text = open.length ? String(open.length) : '';
            const shown = open.slice(0, MAX_ROWS);
            // The count too: more reminders than rows fitted takes the "+N more" line's room (see `_fitRows`).
            if (renew(rows, [shown.map(({key, title, group, recurring}) => [key, title, group.state, group.can.complete, recurring, several && group.color]), open.length, this._large])) {
                for (const task of shown) {
                    const dot = new St.Widget({style_class: 'isle-reminder-dot', scale_x: 0, scale_y: 0, x_expand: true, y_expand: true});
                    dot.set_pivot_point(0.5, 0.5);
                    const check = new St.Button({style_class: 'isle-reminder-check', child: dot,
                        accessible_name: `Mark “${task.title}” as done`, can_focus: true, y_align: Clutter.ActorAlign.START});
                    // Level with the first line of its title, without a taller row: the card has no pixel over.
                    check.translation_y = px(-2);
                    const row = new St.BoxLayout({style_class: 'isle-home-reminder'});
                    row.add_child(check);
                    // On up to two lines, as many reminders as the card holds whole; the strike lies over them.
                    const title = wrapped(task.title, 'isle-home-row-title', 2);
                    // Over the whole title, and no part of how wide the row asks to be.
                    const strikes = new Clutter.Actor({layout_manager: new Clutter.FixedLayout(), x_expand: true,
                        y_expand: true, min_width: 0, natural_width: 0, min_height: 0, natural_height: 0});
                    const titleBox = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true,
                        y_align: Clutter.ActorAlign.START});
                    titleBox.add_child(title);
                    titleBox.add_child(strikes);
                    row.add_child(titleBox);
                    if (several)
                        row.add_child(listDot(task.group.color, 6));
                    if (mayChange(task, 'complete')) {
                        check.connect('clicked', () => tick(task, check, title, strikes));
                    } else {
                        check.reactive = check.can_focus = false;
                        check.add_style_class_name('faint');
                    }
                    rows.add_child(row);
                }
                rows._fitted = this._fitRows('reminders', rows, open.length, more);
            }
            const left = open.length - (rows._fitted ?? shown.length);
            more.text = refusal || (left > 0 ? `+${left} more` : '');
            more.visible = Boolean(more.text);
            none.get_last_child().text = groups.some(({state}) => state === 'loading') ? 'Loading…'
                : groups.some(({state}) => state !== 'ready') ? 'Some lists are out of reach'
                : several || groups[0].account || this.daemon.state.tasks?.length ? 'All done' : 'No reminders';
            none.visible = open.length === 0;
            rows.visible = open.length > 0;
        };
        // Closing settles the ticked ones: done now, so the list never stays frozen.
        const stop = () => {
            for (const task of [...ticked.values()]) {
                this.cancel(`tick-${task.key}`);
                done(task);
            }
        };
        return {body, aside: count, update, stop};
    }

    _notificationsCard() {
        const count = label('', 'isle-home-count isle-home-count-news', {y_align: Clutter.ActorAlign.START});
        const rows = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-rows isle-home-news-rows'});
        const none = this._quiet('notifications', 'No notifications');
        const body = new St.BoxLayout({...VERTICAL});
        body.add_child(rows);
        body.add_child(none);
        const update = () => {
            const unseen = this._center.unseenCount;
            count.text = unseen ? String(unseen) : '';
            count.visible = unseen > 0;
            // Who, and what (not while the screen is shared: only who wrote, as the Notifications page).
            const latest = this._center.notifications.slice(0, MAX_NEWS).map(notification => ({notification,
                title: shownText((notification.title || notification.source?.title || '').replace(/\s+/g, ' ').trim()),
                text: this._sharing ? '' : shownText(plainBody(notification).replace(/\s+/g, ' ').trim())}));
            const shown = latest.map(({notification, title, text}) => [title, text, String(notificationIcon(notification))]);
            if (renew(rows, [shown, this._large])) {
                for (const {notification, title, text} of latest) {
                    const row = new St.BoxLayout({style_class: 'isle-home-news'});
                    const badge = notificationBadge(notificationIcon(notification));
                    badge.y_align = Clutter.ActorAlign.START;
                    row.add_child(badge);
                    const texts = new St.BoxLayout({...VERTICAL, x_expand: true});
                    texts.add_child(line(title, 'isle-home-row-title'));
                    if (text)
                        texts.add_child(wrapped(text, 'isle-home-row-detail', 2));
                    row.add_child(texts);
                    rows.add_child(row);
                }
                this._fitRows('notifications', rows, latest.length);
            }
            none.visible = latest.length === 0;
            rows.visible = latest.length > 0;
        };
        return {body, aside: count, update};
    }

    _usageCard(page) {
        const body = new St.BoxLayout({...VERTICAL});
        const none = this._quiet('usage', 'No usage yet');
        const rows = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-rows isle-home-usage'});
        body.add_child(rows);
        body.add_child(none);
        const update = () => {
            const plans = page.summary().slice(0, MAX_ROWS);
            rows.visible = plans.length > 0;
            none.visible = !rows.visible;
            for (const plan of renew(rows, plans) ? plans : []) {
                const head = new St.BoxLayout({style_class: 'isle-home-usage-line'});
                head.add_child(mark(plan.id, 14));
                head.add_child(line(plan.name, 'isle-home-row-title', {x_expand: true}));
                head.add_child(label(`${plan.percent}%`, `isle-home-row-figure ${plan.level}`));
                const limit = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-usage-limit'});
                limit.add_child(head);
                limit.add_child(new Bar(plan.share, plan.level, plan.accent));
                rows.add_child(limit);
            }
        };
        // Fresh numbers when looked at, as the Usage page asks (isled asks Claude at most every two minutes).
        const start = () => this.daemon.call('usage', 'Refresh');
        return {body, update, start};
    }

    _systemCard(page) {
        const body = new St.BoxLayout({...VERTICAL});
        const meters = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-rows isle-home-system'});
        const parts = ['cpu', 'memory'].map(name => {
            const head = new St.BoxLayout({style_class: 'isle-home-system-line'});
            head.add_child(label(name === 'cpu' ? 'CPU' : 'Memory', 'isle-home-row-title', {x_expand: true}));
            const value = label('—', 'isle-home-row-figure');
            head.add_child(value);
            const meter = new Meter();
            const box = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-system-meter'});
            box.add_child(head);
            box.add_child(meter);
            meters.add_child(box);
            return {name, box, value, meter};
        });
        // Settings' other look, built once asked for.
        let tiles = null;
        const none = this._quiet('system', 'CPU and memory are off');
        body.add_child(meters);
        body.add_child(none);
        const update = () => {
            const tiled = this._settings.get_string('system-card-look') === 'tiles';
            if (tiled && !tiles) {
                tiles = new SystemTiles();
                body.add_child(tiles);
            }
            if (tiles)
                tiles.visible = tiled && tiles.update(Object.fromEntries(TILES.map(([name]) => [name, page.reading(name)])), this._large);
            if (tiled) {
                none.visible = !tiles.visible;
                meters.visible = false;
                return;
            }
            for (const {name, box, value, meter} of parts) {
                const reading = page.reading(name);
                box.visible = reading !== null;
                if (!reading)
                    continue;
                meter.level = reading.share;
                value.text = reading.text;
            }
            none.visible = parts.every(({box}) => !box.visible);
            meters.visible = !none.visible;
        };
        // The System page's own samples, read for Home while it shows (see `SystemPage.homeShown`).
        const start = () => {
            this._hold(page, page.connect('sampled', update));
            this._hold(this._settings, this._settings.connect('changed::system-card-look', update));
            page.homeShown = true;
        };
        return {body, update, start, stop: () => (page.homeShown = false)};
    }

    _appsCard(page) {
        const total = line('—', 'isle-home-figure');
        const when = label('today', 'isle-home-row-detail');
        const top = new St.BoxLayout({style_class: 'isle-home-app'});
        const appIcon = new St.Icon({icon_size: iconSize(20), y_align: Clutter.ActorAlign.CENTER});
        const names = new St.BoxLayout({...VERTICAL, x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        const name = line('', 'isle-home-row-title');
        const time = label('', 'isle-home-row-detail');
        names.add_child(name);
        names.add_child(time);
        top.add_child(appIcon);
        top.add_child(names);
        const filled = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-apps', y_expand: true});
        for (const child of [total, when, new St.Widget({y_expand: true}), top])
            filled.add_child(child);
        const none = this._quiet('apps', 'Nothing timed today');
        const body = new St.BoxLayout({...VERTICAL});
        body.add_child(filled);
        body.add_child(none);
        const update = () => {
            const today = page.today();
            // Before isled answers: a dash, the card as it will be.
            total.text = today ? Format.hoursMinutes(today.total) : '—';
            top.opacity = today?.top ? 255 : 0;
            if (today?.top) {
                appIcon.gicon = today.top.gicon;
                name.text = today.top.name;
                time.text = Format.hoursMinutes(today.top.ms);
            }
            const empty = Boolean(today) && !today.top;
            none.visible = empty;
            filled.visible = !empty;
        };
        const start = () => {
            this._hold(page, page.connect('stats-changed', update));
            page.homeShown = true;
        };
        return {body, update, start, stop: () => (page.homeShown = false)};
    }

    _devicesCard() {
        const rows = new St.BoxLayout({...VERTICAL, style_class: 'isle-home-rows'});
        const none = this._quiet('devices', 'No devices connected');
        const body = new St.BoxLayout({...VERTICAL});
        body.add_child(rows);
        body.add_child(none);
        const update = () => {
            const devices = this.daemon.state.system?.bluetooth ?? [];
            const shown = devices.slice(0, MAX_ROWS);
            for (const device of renew(rows, shown.map(({name, icon: kind, battery}) => [name, kind, battery])) ? shown : []) {
                const row = new St.BoxLayout({style_class: 'isle-home-device'});
                row.add_child(new St.Icon({gicon: icon(deviceIcon(device.icon)), icon_size: iconSize(14),
                    style_class: 'isle-home-device-icon', y_align: Clutter.ActorAlign.CENTER}));
                row.add_child(line(device.name, 'isle-home-row-title', {x_expand: true, y_align: Clutter.ActorAlign.CENTER}));
                // As on the Devices page: the level inside a small battery, red when low; none for a device that
                // reports no battery.
                const battery = new BatteryPill(BATTERY_SIZES.home);
                battery.setLevel(device.battery ?? null);
                row.add_child(battery);
                rows.add_child(row);
            }
            none.visible = devices.length === 0;
            rows.visible = devices.length > 0;
        };
        return {body, update};
    }
});
