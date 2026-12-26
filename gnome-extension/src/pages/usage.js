// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {VERTICAL, iconSize, px} from '../compat.js';
import * as Format from '../format.js';
import {PROVIDER_ORDER, pageOrder} from '../pageOrder.js';
import * as Palette from '../palette.js';
import {usageCentered} from '../usageRules.js';
import {icon, label, slideBy} from '../widgets.js';
import {Page} from './page.js';

/** A limit warns (an alert) and then turns red at these shares; Settings may move them (see `setMarks`). */
const MARKS = {warn: 80, critical: 95};
/** Each provider's colour, for its bars: its own (see palette.js). */
const ACCENTS = Palette.AI;
/** A provider's own id for its colour and logo: Antigravity's pools ("agy-argon") are Antigravity's. */
const own = id => id.split('-')[0];
const FALLBACK = Palette.BLUE;

/** With every plan on the page, Antigravity's pools as one plan: a limit for each pool, the one most used of its
 * windows, named short enough for a column ("Gemini 5h", "Claude/GPT wk"); one at a time. */
function grouped(providers) {
    const pools = providers.filter(provider => own(provider.id) === 'agy' && provider.windows.length);
    if (pools.length < 2)
        return providers;
    const windows = pools.map(pool => {
        const most = pool.windows.reduce((a, b) => (b.percent > a.percent ? b : a));
        const window = {'5 hours': '5h', 'Week': 'wk', 'Day': 'day'}[most.label] ?? most.label;
        return {...most, label: `${pool.name.replace(' and ', '/')} ${window}`};
    });
    const merged = {...pools[0], name: 'Antigravity', plan: '', windows};
    return providers.filter(provider => !pools.includes(provider) || provider === pools[0])
        .map(provider => (provider === pools[0] ? merged : provider));
}
/** With every provider on the page: its width for a provider's name in a row (px), the most limits each shows, and
 * the page height from which three providers still have room for when each limit resets. */
const NAME_WIDTH = 104;
const MAX_LIMITS = 3;
const ROOMY_HEIGHT = 200;
/** How far a scroll goes before it moves to the next provider. */
const WHEEL_STEP = 1;
const SWIPE_STEP = 1.5;
const GESTURE_GAP_MS = 180;
/** How long the move between providers, and the bars filling, take. */
const SLIDE_MS = 220;
const FILL_MS = 500;

/** RGB 0..1 as a CSS colour. */
const css = ([r, g, b], alpha = 1) => `rgba(${Math.round(r * 255)}, ${Math.round(g * 255)}, ${Math.round(b * 255)}, ${alpha})`;

/** Each provider's logo (icons/), shown by its name. */
const LOGOS = {claude: 'isle-claude', codex: 'isle-openai', grok: 'isle-grok', agy: 'isle-agy',
    opencode: 'isle-opencode', qwen: 'isle-qwen'};

/** The provider's logo, or a dot of its colour for one without (Home's card shows them too). */
export function mark(id, size = 18) {
    if (LOGOS[own(id)])
        return new St.Icon({gicon: icon(LOGOS[own(id)]), icon_size: iconSize(size), style_class: 'isle-usage-logo', y_align: Clutter.ActorAlign.CENTER});
    const dot = new St.Widget({style_class: 'isle-usage-mark', y_align: Clutter.ActorAlign.CENTER});
    dot.style = `background-color: ${css(ACCENTS[own(id)] ?? FALLBACK)};`;
    return dot;
}

// A limit's bar: the fill is `share` (0..1) of the width, times `sweep` as it grows in.
export const Bar = GObject.registerClass({
    Properties: {
        'sweep': GObject.ParamSpec.double('sweep', null, null, GObject.ParamFlags.READWRITE, 0, 1, 1),
    },
}, class Bar extends St.Widget {
    /** `level` is 'normal', 'warn' or 'critical'. */
    _init(share, level, accent) {
        super._init({style_class: 'isle-usage-track', x_expand: true});
        this._share = share;
        this._sweep = 1;
        this._fill = new St.Widget({style_class: `isle-usage-fill ${level}`});
        // In the plan's colour until nearly used up, then red.
        if (level !== 'critical')
            this._fill.style = `background-color: ${css(accent)};`;
        this.add_child(this._fill);
    }

    /** 0..1, eased by `_fill`. */
    get sweep() {
        return this._sweep;
    }

    /** Lays the fill out again on every step. */
    set sweep(value) {
        this._sweep = value;
        this.notify('sweep');
        this.queue_relayout();
    }

    /** Fill width from share and sweep, never less than a round sliver. */
    vfunc_allocate(box) {
        this.set_allocation(box);
        const [width, height] = box.get_size();
        // A sliver shows even at 1%.
        const filled = this._share > 0 ? Math.max(height, width * this._share * this._sweep) : 0;
        const fill = new Clutter.ActorBox();
        fill.set_origin(0, 0);
        fill.set_size(Math.round(filled), height);
        this._fill.allocate(fill);
    }
});

// The Usage page, a card per provider.
export const UsagePage = GObject.registerClass(
class UsagePage extends Page {
    /** `height` is the expanded island's page height. */
    _init(daemon, settings, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-usage',
            layout_manager: new Clutter.BinLayout(),
            height,
            reactive: true,
        });
        this.name = 'usage';
        this._settings = settings;
        this._marks = {...MARKS};
        this._order = PROVIDER_ORDER;
        this._layout = 'single';
        this._pageHeight = height;
        /** The provider shown, by id, so a refresh keeps it. */
        this._shown = null;
        this._bars = [];
        this._gesture = {dy: 0, at: 0, moved: false};

        const row = new St.BoxLayout({x_expand: true, y_expand: true});
        this._card = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true, y_expand: true, clip_to_allocation: true});
        row.add_child(this._card);
        // A dot per provider on the right, the shown one lit; only with more than one.
        this._dots = new St.BoxLayout({...VERTICAL, style_class: 'isle-usage-dots', y_align: Clutter.ActorAlign.CENTER});
        row.add_child(this._dots);
        this.add_child(row);

        this.connect('scroll-event', (_actor, event) => this._onScroll(event));
        this.watch(['usage'], () => this._update());
        this._update();
    }

    /** As isled last read them, in the order Settings gives (one it does not know goes last). */
    _providers() {
        if (!this._settings.get_boolean('usage-enabled'))
            return [];
        // Antigravity's pools ("agy-argon") go with it, in the order isled gives them. OpenCode and Qwen Code go as
        // soon as their switch is off, before isled reads again.
        const place = id => (this._order.indexOf(own(id)) + 1) || this._order.length + 1;
        return (this.daemon.state.usage?.providers ?? [])
            .filter(({id}) => (id !== 'opencode' && id !== 'qwen') || this._settings.get_boolean(`usage-${id}`))
            .sort((a, b) => place(a.id) - place(b.id));
    }

    /** For Home's card, each plan in this page's order with its most used limit: `{id, name, share, level, accent}`,
     * coloured as this page colours it. */
    summary() {
        return grouped(this._providers()).filter(provider => provider.windows.length).map(provider => {
            const most = provider.windows.reduce((a, b) => (b.percent > a.percent ? b : a));
            const shown = Math.round(Math.max(0, Math.min(100, most.percent)));
            return {id: provider.id, name: provider.name, share: shown / 100, percent: shown,
                level: this._level(shown), accent: ACCENTS[own(provider.id)] ?? FALLBACK};
        });
    }

    /** A limit's colour by the share shown: 'normal', 'warn' past Settings' warning, 'critical' near its end. */
    _level(shown) {
        return shown >= this._marks.critical ? 'critical' : shown >= this._marks.warn ? 'warn' : 'normal';
    }

    /** Whether every provider is on the page at once: asked for in Settings, and with more than one to show. */
    get _together() {
        return this._layout !== 'single' && this._providers().length > 1;
    }

    /** Only with a provider found (Claude Code or Codex signed in) and usage turned on. */
    get available() {
        return this._providers().length > 0;
    }

    /** The shares at which a bar warns, from Settings. */
    setMarks(warn, critical) {
        this._marks = {warn, critical};
        this._update();
    }

    /** The providers' order (ids; any left out follow in Isle's own) and how they show: 'single' (one at a time),
     * 'rows' (one a line, its limits side by side) or 'columns' (side by side, each one's limits below it). */
    setLook(order, layout) {
        this._order = pageOrder(order, PROVIDER_ORDER);
        this._layout = ['rows', 'columns'].includes(layout) ? layout : 'single';
        this._update();
    }

    /** Asks for fresh numbers and grows the bars in. */
    onActivate() {
        // Fresh numbers when looked at; isled asks Claude at most every two minutes.
        this.daemon.call('usage', 'Refresh');
        this._update();
        this._fill();
    }

    /** Where the shown provider sits now; the first if it is gone. */
    _index() {
        const index = this._providers().findIndex(provider => provider.id === this._shown);
        return Math.max(0, index);
    }

    /** Isle's 12/24-hour setting changed: "Updated 20:40" as it says now, while on show. */
    clockChanged() {
        if (this.active)
            this._update();
    }

    /** Large is taller: the block follows the new height. */
    onPageHeight() {
        this._key = null;
        this._update();
        this._syncBlock();
    }

    /** Default keeps the block under the header. Large sits it in the vertical centre. */
    _blockAlign() {
        const center = usageCentered(this.pageHeight);
        return {
            x_expand: true,
            y_expand: !center,
            y_align: center ? Clutter.ActorAlign.CENTER : Clutter.ActorAlign.START,
        };
    }

    /** After a height change, the card already on screen takes the new alignment. */
    _syncBlock() {
        const block = this._card.get_first_child();
        if (block)
            block.set(this._blockAlign());
    }

    /** Rebuilds the card if its content changed, else just its times. */
    _update() {
        const available = this.available;
        if (available !== this._wasAvailable) {
            this._wasAvailable = available;
            this.emit('availability-changed');
        }
        const providers = this._providers();
        const index = this._index();
        this._shown = providers[index]?.id ?? null;
        // Built anew only when what it shows changed; else its times move on in place.
        const together = this._together;
        const key = JSON.stringify([providers.map(({updated_ms: _at, ...rest}) => rest), this._marks,
            together ? this._layout : index]);
        if (key !== this._key) {
            this._key = key;
            this._card.destroy_all_children();
            this._bars = [];
            this._resetLabels = [];
            this._stamp = null;
            if (together)
                this._card.add_child(this._layout === 'rows' ? this._rows(grouped(providers)) : this._columns(grouped(providers)));
            else if (providers[index])
                this._card.add_child(this._content(providers[index]));
            this._updateDots(together ? 0 : providers.length, index);
        } else if (providers[index]) {
            this._retime(providers[index]);
        }
        // Fresh numbers arriving as the bars grow in: the new bars carry on growing, never jump to full.
        const filled = this._filled();
        if (filled < 1)
            this._fill(filled);
        // "resets in 12m" counts down while it is on screen.
        if (this.active)
            this.later('minute', 60000, () => this._update());
    }

    /** Each dot jumps to its provider. */
    _updateDots(count, index) {
        this._dots.visible = count > 1;
        // The same ones: the lit one fades to its neighbour.
        if (count > 1 && this._dots.get_n_children() === count) {
            this._dots.get_children().forEach((dot, i) => {
                dot.style_class = `isle-usage-dot${i === index ? ' shown' : ''}`;
                dot.accessible_name = this._providers()[i].name;
            });
            return;
        }
        this._dots.destroy_all_children();
        if (count < 2)
            return;
        for (let i = 0; i < count; i++) {
            const dot = new St.Button({style_class: `isle-usage-dot${i === index ? ' shown' : ''}`, can_focus: true,
                accessible_name: this._providers()[i].name});
            dot.connect('clicked', () => this._show(i));
            this._dots.add_child(dot);
        }
    }

    /** Moves to provider `index`, sliding in from the side it comes from. */
    _show(index) {
        const providers = this._providers();
        const from = this._index();
        if (index === from || !providers[index])
            return;
        this._shown = providers[index].id;
        this._update();
        const content = this._card.get_first_child();
        if (!content)
            return;
        const direction = index > from ? 1 : -1;
        content.opacity = 0;
        slideBy(content, 'y', direction * px(24), 0, {duration: SLIDE_MS});
        content.ease({opacity: 255, duration: SLIDE_MS, mode: Clutter.AnimationMode.EASE_OUT_CUBIC});
        this._fill();
    }

    // Up and down move between providers, one a swipe or a wheel click.
    _onScroll(event) {
        const count = this._providers().length;
        if (count < 2 || this._together)
            return Clutter.EVENT_PROPAGATE;
        const now = GLib.get_monotonic_time() / 1000;
        const gesture = this._gesture;
        if (now - gesture.at > GESTURE_GAP_MS)
            Object.assign(gesture, {dy: 0, moved: false});
        gesture.at = now;
        let step = 0;
        switch (event.get_scroll_direction()) {
        case Clutter.ScrollDirection.UP:
            step = -1;
            break;
        case Clutter.ScrollDirection.DOWN:
            step = 1;
            break;
        case Clutter.ScrollDirection.SMOOTH: {
            const [, dy] = event.get_scroll_delta();
            gesture.dy += dy;
            const wheel = event.get_scroll_source() === Clutter.ScrollSource.WHEEL;
            if (!gesture.moved && Math.abs(gesture.dy) >= (wheel ? WHEEL_STEP : SWIPE_STEP)) {
                step = Math.sign(gesture.dy);
                // A wheel counts afresh; a swipe moves once, however far it goes.
                if (wheel)
                    gesture.dy = 0;
                else
                    gesture.moved = true;
            }
            if (event.get_scroll_finish_flags() !== Clutter.ScrollFinishFlags.NONE)
                gesture.at = 0;
            break;
        }
        default:
            // Sideways moves nothing here.
            return Clutter.EVENT_PROPAGATE;
        }
        if (step)
            this._show(Math.max(0, Math.min(count - 1, this._index() + step)));
        return Clutter.EVENT_STOP;
    }

    /** The bars grow in from `from` (0..1 of the way) over what is left of the fill. */
    _fill(from = 0) {
        this._fillStart = GLib.get_monotonic_time() - from * FILL_MS * 1000;
        for (const bar of this._bars) {
            bar.sweep = from;
            bar.ease_property('sweep', 1, {duration: FILL_MS * (1 - from), mode: Clutter.AnimationMode.EASE_OUT_CUBIC});
        }
    }

    /** How far the fill in progress has come (0..1), or 1 with none. */
    _filled() {
        const elapsed = (GLib.get_monotonic_time() - (this._fillStart ?? 0)) / 1000;
        return Math.min(1, elapsed / FILL_MS);
    }

    /** Brings "Updated 14:32" and "resets in 12m" up to date. */
    _retime(provider) {
        const fromCodex = provider.note?.startsWith('As of');
        if (this._stamp && (!provider.note || fromCodex))
            this._stamp.text = updated(provider.updated_ms, fromCodex);
        this._resetLabels.forEach(([reset, ms, short]) => (reset.text = resets(ms, short)));
    }

    /** One provider's card: logo, name, plan and freshness, then up to three limits. */
    _content(provider) {
        const accent = ACCENTS[own(provider.id)] ?? FALLBACK;
        // Default: at the top under the header, as every page's content. Large: in the middle of the taller page.
        const content = new St.BoxLayout({...VERTICAL, style_class: 'isle-usage-content', ...this._blockAlign()});

        // The provider, its plan, and how fresh the numbers are (or what is wrong).
        const head = new St.BoxLayout({style_class: 'isle-usage-head'});
        head.add_child(mark(provider.id));
        head.add_child(label(provider.name, 'isle-usage-name'));
        if (provider.plan)
            head.add_child(label(provider.plan, 'isle-usage-plan'));
        const fromCodex = provider.note?.startsWith('As of');
        const warning = provider.note && !fromCodex;
        const stamp = label(warning ? provider.note : updated(provider.updated_ms, fromCodex),
            `isle-usage-stamp${warning ? ' warning' : ''}`, {x_expand: true, x_align: Clutter.ActorAlign.END});
        stamp.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        this._stamp = stamp;
        head.add_child(stamp);
        content.add_child(head);

        const limits = new St.BoxLayout({...VERTICAL, style_class: 'isle-usage-limits'});
        for (const window of provider.windows.slice(0, 3))
            limits.add_child(this._limit(window, accent));
        if (provider.windows.length === 0) {
            const empty = label(provider.empty || 'No limits reported yet', 'isle-usage-empty');
            empty.clutter_text.line_wrap = true;
            empty.clutter_text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
            limits.add_child(empty);
        }
        content.add_child(limits);
        return content;
    }

    /** Whether a limit has room for when it resets, with `count` providers on the page at once. */
    _roomy(count) {
        return count <= 2 || this._pageHeight >= ROOMY_HEIGHT;
    }

    /** A provider's limits to show with the others, or what it says with none. */
    _limitsOf(provider, where, accent) {
        const windows = provider.windows.slice(0, MAX_LIMITS);
        if (!windows.length) {
            // Nothing read and a reason why ("Could not read the OpenCode quota"): the reason, as one card's stamp says.
            const warning = !provider.empty && provider.note && !provider.note.startsWith('As of');
            const empty = label(provider.empty || (warning ? provider.note : 'No limits reported yet'),
                `isle-usage-empty${warning ? ' warning' : ''}`, {x_expand: true, y_align: Clutter.ActorAlign.CENTER});
            empty.clutter_text.ellipsize = Pango.EllipsizeMode.END;
            return [empty];
        }
        return windows.map(window => this._limit(window, accent, where));
    }

    /** Every provider a line: its logo and name, then its limits side by side, sharing the line's width. */
    _rows(providers) {
        const roomy = this._roomy(providers.length);
        const rows = new St.BoxLayout({...VERTICAL, style_class: `isle-usage-rows${roomy ? ' roomy' : ''}`,
            ...this._blockAlign()});
        for (const provider of providers) {
            const row = new St.BoxLayout({style_class: 'isle-usage-row', x_expand: true});
            const who = new St.BoxLayout({style_class: 'isle-usage-who', width: px(NAME_WIDTH), y_align: Clutter.ActorAlign.CENTER});
            who.add_child(mark(provider.id, 16));
            const names = new St.BoxLayout({...VERTICAL, y_align: Clutter.ActorAlign.CENTER});
            names.add_child(label(provider.name, 'isle-usage-name small'));
            if (roomy && provider.plan)
                names.add_child(label(provider.plan, 'isle-usage-plan-plain'));
            who.add_child(names);
            row.add_child(who);
            const limits = new St.BoxLayout({style_class: 'isle-usage-meters', x_expand: true, y_align: Clutter.ActorAlign.CENTER});
            limits.layout_manager.homogeneous = true;
            this._limitsOf(provider, roomy ? 'row-roomy' : 'row', ACCENTS[own(provider.id)] ?? FALLBACK)
                .forEach(limit => limits.add_child(limit));
            row.add_child(limits);
            rows.add_child(row);
        }
        return rows;
    }

    /** Every provider a column, as wide as the others: its logo, name and plan, its limits below. */
    _columns(providers) {
        const roomy = this._roomy(providers.length);
        const columns = new St.BoxLayout({style_class: 'isle-usage-columns', ...this._blockAlign()});
        columns.layout_manager.homogeneous = true;
        for (const provider of providers) {
            const column = new St.BoxLayout({...VERTICAL, style_class: 'isle-usage-column', x_expand: true});
            const head = new St.BoxLayout({style_class: 'isle-usage-head'});
            head.add_child(mark(provider.id, 16));
            head.add_child(label(provider.name, 'isle-usage-name small'));
            if (provider.plan)
                head.add_child(label(provider.plan, 'isle-usage-plan-plain', {y_align: Clutter.ActorAlign.CENTER}));
            column.add_child(head);
            const limits = new St.BoxLayout({...VERTICAL, style_class: 'isle-usage-limits compact'});
            this._limitsOf(provider, roomy ? 'column-roomy' : 'column', ACCENTS[own(provider.id)] ?? FALLBACK)
                .forEach(limit => limits.add_child(limit));
            column.add_child(limits);
            columns.add_child(column);
        }
        return columns;
    }

    // A limit: its name, then when it resets and its share; the bar below.
    _limit({label: name, percent, resets_at_ms: resetsAt}, accent, where = 'single') {
        const used = Math.max(0, Math.min(100, percent));
        // Its colour from the number shown: "80%" is never left white for a 79.6.
        const shown = Math.round(used);
        const level = this._level(shown);
        const single = where === 'single';
        const limit = new St.BoxLayout({...VERTICAL, style_class: 'isle-usage-limit', x_expand: true});
        const line = new St.BoxLayout({style_class: 'isle-usage-line'});
        const title = label(name, `isle-usage-window${single ? '' : ' small'}`, {x_expand: true});
        title.clutter_text.ellipsize = Pango.EllipsizeMode.END;
        line.add_child(title);
        const reset = resetsAt > 0 && where !== 'row' && where !== 'column'
            ? label(resets(resetsAt, !single), 'isle-usage-reset') : null;
        if (reset)
            this._resetLabels.push([reset, resetsAt, !single]);
        if (reset && where !== 'row-roomy')
            line.add_child(reset);
        line.add_child(label(`${shown}%`, `isle-usage-percent ${level}${single ? '' : ' small'}`));
        limit.add_child(line);

        const bar = new Bar(used / 100, level, accent);
        this._bars.push(bar);
        limit.add_child(bar);
        if (reset && where === 'row-roomy')
            limit.add_child(reset);
        return limit;
    }
});

/** "resets in 1h 20m", "resets in 2d 5h", "resets in 12m"; `short`, the time alone ("1h 20m", "soon"). */
function resets(ms, short = false) {
    const minutes = Math.max(0, Math.round((ms - Date.now()) / 60000));
    const days = Math.floor(minutes / 1440);
    const hours = Math.floor((minutes % 1440) / 60);
    const left = minutes < 1 ? 'soon'
        : days > 0 ? hours ? `${days}d ${hours}h` : `${days}d`
            : hours > 0 ? minutes % 60 ? `${hours}h ${minutes % 60}m` : `${hours}h`
                : `${minutes}m`;
    return short || minutes < 1 ? `${short ? '' : 'resets '}${left}` : `resets in ${left}`;
}

/** "Updated 14:32", or "From Codex, 14:32" for numbers as of Codex's last use; on another day, with its name. */
function updated(ms, fromCodex) {
    if (!ms)
        return '';
    const at = GLib.DateTime.new_from_unix_local(Math.floor(ms / 1000));
    const today = GLib.DateTime.new_now_local().format('%F') === at.format('%F');
    const when = today ? Format.timeOfDay(at) : `${at.format('%a')} ${Format.timeOfDay(at)}`;
    return fromCodex ? `From Codex, ${when}` : `Updated ${when}`;
}
