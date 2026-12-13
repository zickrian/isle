// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// System: CPU, memory, GPU and network at a glance, each as a bar and its value, read only while the page (or Home,
// whose card shows CPU and memory from these same samples) is open and its switch is on. Every read is asynchronous and cancelled when the page leaves or Settings
// turns it off: closed or off, it reads nothing, keeps no timer and draws nothing. The arithmetic lives in
// systemMonitor.js.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {VERTICAL, px} from '../compat.js';
import {label} from '../widgets.js';
import * as Monitor from '../systemMonitor.js';
import {Page} from './page.js';

const SETTINGS_KEYS = ['system-enabled', 'system-cpu', 'system-gpu', 'system-memory', 'system-network', 'system-network-graph',
    'system-interval'];
const SAMPLE = 'system-sample';
/** The first two samples come this close (ms): a rate needs two, and a dash for a whole interval reads as broken. */
const FIRST_GAP_MS = 500;
/** The first sample waits (ms) for the page to slide in: a value arriving in those frames is restyled and laid out
 * in them, and they stutter. */
const SETTLE_MS = 300;
/** Samples in the network graph's window (about a minute at the usual interval); its busiest sets the scale. */
const NET_WINDOW = 30;

// A horizontal meter: the fill is `level` (0..1) of its width, amber when loaded and red when nearly full.
// A new sample glides the fill to it (widgets.js LevelBar's pattern) instead of teleporting: the width is eased
// while on screen, set at once off screen or with animations off.
export const Meter = GObject.registerClass(
class Meter extends St.Widget {
    _init() {
        super._init({style_class: 'isle-system-track', x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        this._fill = new St.Widget({style_class: 'isle-system-fill', width: 0});
        this.add_child(this._fill);
        this._level = 0;
        this._load = null;
        /** The track's last allocated size (stage px, from `vfunc_allocate`). */
        this._trackWidth = 0;
        this._trackHeight = 0;
        // The colour follows the bar as it glides across the thresholds, not the target it is heading for.
        this._fill.connect('notify::width', () => this._syncLoad());
    }

    /** 0..1: glides there from wherever the fill is now. */
    set level(value) {
        const level = Math.min(1, Math.max(0, value || 0));
        if (Math.abs(level - this._level) < 0.001)
            return;
        const from = this._displayed();
        this._level = level;
        const target = this._filledFor(level);
        this._fill.remove_transition('width');
        // A move of a pixel or two is not worth a glide's frames: CPU and memory wobble that much on most samples.
        if (!this._trackWidth || !this.mapped || !St.Settings.get().enable_animations || Math.abs(target - this._fill.width) < 3) {
            this._fill.width = target;
            this._syncLoad();
            return;
        }
        this._fill.ease({width: target, duration: Monitor.meterDuration(from, level), mode: Clutter.AnimationMode.EASE_OUT_QUAD});
        this._syncLoad();
    }

    /** The fill's width for `level` at the track's current size, with a visible sliver so a nearly idle gauge
     * still shows its colour. */
    _filledFor(level) {
        if (!(level > 0) || !this._trackWidth)
            return 0;
        return Math.max(this._trackHeight, Math.round(this._trackWidth * level));
    }

    /** The share on screen now: the easing fill over the track. */
    _displayed() {
        return this._trackWidth > 0 ? this._fill.width / this._trackWidth : this._level;
    }

    _syncLoad() {
        const load = Monitor.loadLevel(this._displayed());
        if (load === this._load)
            return;
        if (this._load)
            this._fill.remove_style_class_name(this._load);
        this._load = load;
        this._fill.add_style_class_name(load);
    }

    vfunc_allocate(box) {
        this.set_allocation(box);
        const [width, height] = box.get_size();
        const previous = this._trackWidth;
        this._trackWidth = width;
        this._trackHeight = height;
        let filled;
        if (this._fill.get_transition('width')) {
            // Mid-glide the fill's width is the easing value; rescale it if the track changed size under it.
            filled = previous > 0 && width !== previous ? Math.round(this._fill.width * width / previous) : this._fill.width;
            if (this._level > 0 && filled > 0)
                filled = Math.max(height, filled);
        } else {
            filled = this._filledFor(this._level);
        }
        this._fill.allocate(Clutter.ActorBox.new(0, 0, filled, height));
        this._syncLoad();
    }
});

// The network line's graph: download as a filled area and upload as a dimmer line over it, both scaled to the
// window's busiest sample either way (never under systemMonitor.js's floor), newest at the right edge. Each new
// sample steps the line one point left in a single repaint, its scale with it: a slide would repaint the page for
// most of every interval (about 7 frames/s at 2 s) to say what one step says, and an idle line does not move at
// all. Painted with Cairo on repaint, as the seekbar's wave is (widgets.js). It takes the meters' old place: the
// same column, 24 px tall centred in the 30 px row.
const NetGraph = GObject.registerClass(
class NetGraph extends St.DrawingArea {
    _init() {
        super._init({style_class: 'isle-system-graph', x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        /** Plotted shares (0..1), oldest first; the page scales both series to one shared peak. */
        this._down = [];
        this._up = [];
        this.connect('repaint', area => this._paint(area));
    }

    /** Plots new `down`/`up` shares; the same picture again repaints nothing. */
    setSeries(down, up) {
        const same = (a, b) => a.length === b.length && a.every((share, index) => share === b[index]);
        if (same(down, this._down) && same(up, this._up))
            return;
        this._down = down;
        this._up = up;
        this.queue_repaint();
    }

    /** Nothing to plot (no reading): the baseline alone. */
    clear() {
        this.setSeries([], []);
    }

    _paint(area) {
        const cr = area.get_context();
        const [width, height] = area.get_surface_size();
        if (width > 0 && height > 0) {
            const color = area.get_theme_node().get_foreground_color();
            const rgba = alpha => cr.setSourceRGBA(color.red / 255, color.green / 255, color.blue / 255, alpha);
            const base = height - px(1);
            // The zero line, so idle traffic reads as a flat line along the bottom, not an empty graph.
            rgba(0.12);
            cr.setLineWidth(px(1));
            cr.moveTo(0, base - px(0.5));
            cr.lineTo(width, base - px(0.5));
            cr.stroke();
            const step = width / (NET_WINDOW - 1);
            const padX = px(2);
            const head = height - px(3);
            const pointsOf = samples => samples.map((share, index) => {
                const x = width - padX - (samples.length - 1 - index) * step;
                return [x, base - Math.min(1, Math.max(0, share)) * head];
            });
            const pathOf = points => {
                cr.moveTo(points[0][0], points[0][1]);
                for (const [x, y] of points.slice(1))
                    cr.lineTo(x, y);
            };
            const line = px(1.5);
            cr.setLineCap(1); // round
            cr.setLineJoin(1); // round
            cr.setLineWidth(line);
            // Download: the area under its line, then the line itself.
            const down = pointsOf(this._down);
            if (down.length > 1) {
                pathOf(down);
                cr.lineTo(down.at(-1)[0], base);
                cr.lineTo(down[0][0], base);
                cr.closePath();
                rgba(0.18);
                cr.fill();
                pathOf(down);
                rgba(0.85);
                cr.stroke();
            }
            // Upload: a dimmer line only, so the two stay told apart where they overlap.
            const up = pointsOf(this._up);
            if (up.length > 1) {
                pathOf(up);
                rgba(0.5);
                cr.stroke();
            }
            // A dot on each series' newest point: where it is now.
            for (const [points, alpha] of [[down, 0.85], [up, 0.5]]) {
                if (!points.length)
                    continue;
                rgba(alpha);
                cr.arc(points.at(-1)[0], points.at(-1)[1], px(1.8), 0, Math.PI * 2);
                cr.fill();
            }
        }
        cr.$dispose();
    }
});

// One metric line: its name, a meter and a value — the figure itself, with any quieter detail (an amount, a
// temperature) dimmer beside it. The network line instead has the two rates as its value: as words alone
// ("↓ 1.2 MB/s   ↑ 40 KB/s"), or with Settings → Network graph after the graph, arrows dimmed.
const SystemRow = GObject.registerClass(
class SystemRow extends St.BoxLayout {
    /** `network`: the network line, `graph` with its graph. */
    _init(name, {network = false, graph = false} = {}) {
        super._init({style_class: 'isle-system-row'});
        this.add_child(label(name, 'isle-system-name'));
        this._unavailable = false;
        /** Whether it has shown a reading: on the page's next showing it stays until the new one, not a dash. */
        this.live = false;
        this._meter = null;
        this._graph = null;
        this._detail = null;
        this._detailLevel = null;
        if (network && !graph) {
            this._value = label('—', 'isle-system-value', {x_expand: true});
            this.add_child(this._value);
            return;
        }
        if (network) {
            this._graph = new NetGraph();
            this.add_child(this._graph);
            this._value = null;
            this._downArrow = label('↓', 'isle-system-arrow');
            this._downRate = label('—', 'isle-system-rate');
            this._upArrow = label('↑', 'isle-system-arrow');
            this._upRate = label('', 'isle-system-rate');
            // Each arrow beside its own figure, the figure left-aligned in a fixed width: the upload pair stays put
            // as the download's digits come and go.
            const values = new St.BoxLayout({style_class: 'isle-system-net-value', y_align: Clutter.ActorAlign.CENTER});
            for (const [arrow, rate] of [[this._downArrow, this._downRate], [this._upArrow, this._upRate]]) {
                const pair = new St.BoxLayout({style_class: 'isle-system-net-pair'});
                pair.add_child(arrow);
                pair.add_child(rate);
                values.add_child(pair);
            }
            this.add_child(values);
            return;
        }
        this._meter = new Meter();
        this.add_child(this._meter);
        this._value = label('—', 'isle-system-value', {x_expand: true});
        this._detail = label('', 'isle-system-detail');
        this._detail.visible = false;
        const values = new St.BoxLayout({style_class: 'isle-system-values'});
        values.add_child(this._value);
        values.add_child(this._detail);
        this.add_child(values);
    }

    /** Shows `share` (0..1), `text` and any quieter `detail` (in `detailLevel`'s colour when given);
     * `unavailable` dims the figure. */
    setLevel(share, text, {detail = '', detailLevel = null, unavailable = false} = {}) {
        this._meter.level = share;
        this.live = !unavailable;
        if (this._value.text !== text)
            this._value.text = text;
        this._setDetail(detail, detailLevel);
        this._dim([this._value], unavailable);
    }

    /** The network line: the graph's series and the rates; `unavailable` dims the rates and hides the arrows. */
    setNetwork(down, up, downText, upText, {unavailable = false} = {}) {
        if (unavailable)
            this._graph.clear();
        else
            this._graph.setSeries(down, up);
        this.live = !unavailable;
        if (this._downRate.text !== downText)
            this._downRate.text = downText;
        if (this._upRate.text !== upText)
            this._upRate.text = upText;
        this._downArrow.visible = this._upArrow.visible = !unavailable && downText !== '';
        this._dim([this._downRate, this._upRate], unavailable);
    }

    /** The network line as words alone: `text`; `unavailable` dims it. */
    setText(text, {unavailable = false} = {}) {
        this.live = !unavailable;
        if (this._value.text !== text)
            this._value.text = text;
        this._dim([this._value], unavailable);
    }

    /** Empties the network graph, if it has one, and leaves the rates as they are (they stay until the next
     * reading). */
    clearGraph() {
        this._graph?.clear();
    }

    /** What it shows now, for Home's card: `{share, text, unavailable}`. */
    get reading() {
        return {share: this._meter?._level ?? 0, text: this._value?.text ?? '—', unavailable: this._unavailable};
    }

    _setDetail(text, level) {
        if (this._detail.text !== text)
            this._detail.text = text;
        this._detail.visible = text !== '';
        if (level === this._detailLevel)
            return;
        if (this._detailLevel)
            this._detail.remove_style_class_name(this._detailLevel);
        this._detailLevel = level;
        if (level)
            this._detail.add_style_class_name(level);
    }

    _dim(actors, unavailable) {
        if (unavailable === this._unavailable)
            return;
        this._unavailable = unavailable;
        for (const actor of actors) {
            if (unavailable)
                actor.add_style_class_name('unavailable');
            else
                actor.remove_style_class_name('unavailable');
        }
    }
});

export const SystemPage = GObject.registerClass({
    Signals: {
        // A sample arrived (see `reading`).
        'sampled': {},
    },
}, class SystemPage extends Page {
    /** `height` is the expanded island's page height. */
    _init(daemon, settings, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-system',
            layout_manager: new Clutter.BoxLayout({orientation: Clutter.Orientation.VERTICAL}),
            height,
        });
        this.name = 'system';
        this._settings = settings;
        this._session = 0;
        this._io = null;
        this._running = false;
        /** Last successful CPU and network samples, and the clocks they were taken at. */
        this._previous = {cpu: null, net: null, gpuIdle: null, mono: null, wall: null};
        /** Recent network rates, plotted in the network graph (see `NET_WINDOW`), and when the last came (µs,
         * monotonic): kept between showings, so the graph reopens as it was and carries on. */
        this._netHistory = {down: [], up: [], at: 0};
        /** How the GPU's use is read, once found (see `_probeGpu`); `probed` stops rescanning once nothing is. */
        this._gpu = {source: null, probed: false};
        /** The processor's temperature file, once found; `probed` likewise. */
        this._thermal = {path: null, probed: false};
        this._rows = null;

        this._readSettings();

        this._settingsChanged = this._settings.connect('changed', (_settings, key) => {
            if (!SETTINGS_KEYS.includes(key))
                return;
            this._readSettings();
            // The network line made anew in the other look, its graph's samples forgotten while it has none.
            if (this._rows && Boolean(this._rows.network._graph) !== this._networkGraph) {
                const old = this._rows.network;
                this._rows.network = this._networkRow();
                this._list.replace_child(old, this._rows.network);
                old.destroy();
                this._netHistory = {down: [], up: [], at: 0};
            }
            if (this._rows)
                this._syncRows();
            this._stopCollection();
            this._syncCollection();
        });
    }

    _ensureBuilt() {
        if (this._rows)
            return;
        this._build();
    }

    /** A stable four-line list, with a centred note when nothing is selected (or the switch is off). */
    _build() {
        this._rows = {
            cpu: new SystemRow('CPU'),
            memory: new SystemRow('Memory'),
            gpu: new SystemRow('GPU'),
            network: this._networkRow(),
        };
        this._list = new St.BoxLayout({...VERTICAL, style_class: 'isle-system-list', x_expand: true});
        for (const row of Object.values(this._rows))
            this._list.add_child(row);

        const scroll = new St.ScrollView({
            style_class: 'isle-system-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.EXTERNAL,
            x_expand: true,
            y_expand: true,
        });
        scroll.set_child(this._list);

        this._emptyTitle = label('', 'isle-system-empty-title');
        this._emptyHint = label('', 'isle-system-empty-hint');
        this._emptyTitle.x_align = this._emptyHint.x_align = Clutter.ActorAlign.CENTER;
        this._empty = new St.BoxLayout({...VERTICAL, style_class: 'isle-system-empty', x_expand: true, y_align: Clutter.ActorAlign.CENTER, visible: false});
        this._empty.add_child(this._emptyTitle);
        this._empty.add_child(this._emptyHint);

        const stack = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true, y_expand: true});
        stack.add_child(scroll);
        stack.add_child(this._empty);
        this.add_child(stack);
    }

    /** The network line as Settings → Network graph has it. */
    _networkRow() {
        return new SystemRow('Network', {network: true, graph: this._networkGraph});
    }

    _readSettings() {
        this._enabled = this._settings.get_boolean('system-enabled');
        this._networkGraph = this._settings.get_boolean('system-network-graph');
        this._flags = {
            cpu: this._settings.get_boolean('system-cpu'),
            gpu: this._settings.get_boolean('system-gpu'),
            memory: this._settings.get_boolean('system-memory'),
            network: this._settings.get_boolean('system-network'),
        };
        this._interval = Monitor.clampInterval(this._settings.get_int('system-interval'));
    }

    /** Whether Home shows its card: it samples meanwhile as it does while open (never both, one page shows). */
    set homeShown(shown) {
        if (shown === Boolean(this._homeShown))
            return;
        this._homeShown = shown;
        if (shown) {
            this._ensureBuilt();
            this._readSettings();
        }
        this._syncCollection();
    }

    /** The latest reading of `name` ('cpu', 'memory'), or null while it is switched off in Settings. */
    reading(name) {
        return this._flags[name] && this._rows ? this._rows[name].reading : null;
    }

    _hasMetrics() {
        return Object.values(this._flags).some(Boolean);
    }

    /** Shows the rows its settings ask for. */
    _syncRows() {
        if (!this._rows)
            return;
        for (const [name, row] of Object.entries(this._rows))
            row.visible = this._flags[name];
        const any = this._hasMetrics();
        this._list.visible = any;
        this._empty.visible = !any;
        if (!any) {
            this._emptyTitle.text = this._enabled ? 'No metrics selected' : 'System monitor off';
            this._emptyHint.text = this._enabled
                ? 'Turn on CPU, memory, GPU or network in Settings.'
                : 'Turn it on in Settings.';
        }
        this.markCold();
    }

    get hidden() {
        return super.hidden;
    }

    set hidden(hidden) {
        super.hidden = hidden;
        if (!this._destroyed)
            this._syncCollection();
    }

    onActivate() {
        this._ensureBuilt();
        this._readSettings();
        this._syncRows();
        this._syncCollection();
    }

    onDeactivate() {
        this._stopCollection();
    }

    /** Starts or stops as the switches, the page's visibility and the metrics require. */
    _syncCollection() {
        if (this._destroyed)
            return;
        const wanted = this._enabled && (this.active || this._homeShown) && !this.hidden && this._hasMetrics();
        if (!wanted) {
            this._stopCollection();
            return;
        }
        if (!this._running)
            this._startCollection();
    }

    _startCollection() {
        this.cancel(SAMPLE);
        this._session++;
        this._running = true;
        this._previous = {cpu: null, net: null, gpuIdle: null, mono: null, wall: null};
        // Away longer than the graph spans, its line is no longer the last minute: start it afresh, before the page
        // shows, rather than show the old line and then cut it to one point.
        if (GLib.get_monotonic_time() - this._netHistory.at > NET_WINDOW * this._interval * 1e6) {
            this._netHistory = {down: [], up: [], at: 0};
            this._rows?.network.clearGraph();
        }
        // What was not found last time may be there now (a driver loaded, a card plugged in).
        if (!this._gpu.source)
            this._gpu.probed = false;
        if (!this._thermal.path)
            this._thermal.probed = false;
        const session = this._session;
        this.later(SAMPLE, SETTLE_MS, () => this._sample(session));
    }

    /** A collection that failed outright (not just a missing file) is skipped, never thrown at the shell. */
    _sample(session) {
        this._collect(session).catch(() => {
            if (session !== this._session || !this._running)
                return;
            this._scheduleNext(GLib.get_monotonic_time(), session);
        });
    }

    _stopCollection() {
        this._running = false;
        this._session++;
        this.cancel(SAMPLE);
        if (this._io) {
            this._io.cancel();
            this._io = null;
        }
    }

    /** Reads only the selected files, then shows what arrived if this is still the sample the page wants. */
    async _collect(session) {
        if (session !== this._session || !this._running)
            return;
        const startedMono = GLib.get_monotonic_time();
        const startedWall = GLib.get_real_time();
        const io = new Gio.Cancellable();
        this._io = io;
        // Settings may change while the reads are in flight: this sample keeps the switches it started with.
        const flags = {...this._flags};

        let results;
        try {
            results = await Promise.all([
                flags.cpu ? Monitor.readTextAsync('/proc/stat', io) : null,
                flags.memory ? Monitor.readTextAsync('/proc/meminfo', io) : null,
                flags.network ? Monitor.readTextAsync('/proc/net/dev', io) : null,
                flags.gpu ? this._readGpu(io) : null,
                flags.cpu ? this._readTemperature(io) : null,
            ]);
        } catch {
            results = [null, null, null, null, null];
        }
        if (session !== this._session || !this._running || io.is_cancelled())
            return;
        if (this._io === io)
            this._io = null;

        const [statText, memText, netText, gpu, degrees] = results;
        const previous = this._previous;
        const seconds = previous.mono === null ? 0 : (startedMono - previous.mono) / 1e6;
        const wallSeconds = previous.wall === null ? 0 : (startedWall - previous.wall) / 1e6;
        const first = previous.mono === null;
        // A rate takes two samples: until the second, a row keeps the reading of its last showing, not a dash.
        const keeps = row => first && row.live;
        const reliable = !first &&
            Monitor.ratesReliable(seconds, wallSeconds, this._interval);

        if (flags.cpu) {
            const cpu = Monitor.parseCpuStat(statText);
            let usage = null;
            if (!cpu) {
                this._previous.cpu = null;
            } else {
                if (previous.cpu && reliable)
                    usage = Monitor.cpuUsage(previous.cpu, cpu);
                this._previous.cpu = cpu;
            }
            const heat = degrees ? `${degrees}°C` : '';
            const heatLevel = degrees ? Monitor.temperatureLevel(degrees) : null;
            if (usage !== null)
                this._rows.cpu.setLevel(usage / 100, `${Math.round(usage)}%`, {detail: heat, detailLevel: heatLevel});
            else if (!cpu || !keeps(this._rows.cpu))
                this._rows.cpu.setLevel(0, cpu ? '—' : 'Unavailable', {detail: cpu ? heat : '', detailLevel: cpu ? heatLevel : null, unavailable: true});
        }

        if (flags.memory) {
            const memory = Monitor.parseMeminfo(memText);
            if (memory) {
                const amount = Monitor.formatBytesOf(memory.usedKb * 1024, memory.totalKb * 1024);
                this._rows.memory.setLevel(memory.share, `${Math.round(memory.share * 100)}%`, {detail: amount});
            } else {
                this._rows.memory.setLevel(0, 'Unavailable', {unavailable: true});
            }
        }

        if (flags.gpu) {
            if (gpu?.status === 'ok')
                this._rows.gpu.setLevel(gpu.percent / 100, `${gpu.percent}%`);
            else if (gpu?.status !== 'waiting')
                this._rows.gpu.setLevel(0, gpu?.status === 'unsupported' ? 'Not supported' : 'Unavailable', {unavailable: true});
            else if (!keeps(this._rows.gpu))
                this._rows.gpu.setLevel(0, '—', {unavailable: true});
        }

        if (flags.network) {
            const interfaces = Monitor.parseNetDev(netText);
            let rate = null;
            if (interfaces.size > 0) {
                if (this._previous.net && reliable)
                    rate = Monitor.networkRate(this._previous.net, interfaces, seconds);
                this._previous.net = interfaces;
            } else {
                this._previous.net = null;
            }
            if (rate && !this._networkGraph) {
                this._rows.network.setText(`↓ ${Monitor.formatRate(rate.rx)}   ↑ ${Monitor.formatRate(rate.tx)}`);
            } else if (rate) {
                const history = this._netHistory;
                history.down.push(rate.rx);
                history.up.push(rate.tx);
                history.at = startedMono;
                while (history.down.length > NET_WINDOW)
                    history.down.shift();
                while (history.up.length > NET_WINDOW)
                    history.up.shift();
                // One scale for both directions: the busiest sample in the window, either way, at least the floor.
                const peak = Monitor.networkScale([...history.down, ...history.up]);
                this._rows.network.setNetwork(
                    history.down.map(sample => Monitor.networkLevel(sample, peak)),
                    history.up.map(sample => Monitor.networkLevel(sample, peak)),
                    Monitor.formatRate(rate.rx), Monitor.formatRate(rate.tx));
            } else if (interfaces.size === 0 || !keeps(this._rows.network)) {
                this._netHistory = {down: [], up: [], at: 0};
                if (this._networkGraph)
                    this._rows.network.setNetwork([], [], interfaces.size > 0 ? '—' : 'Unavailable', '', {unavailable: true});
                else
                    this._rows.network.setText(interfaces.size > 0 ? '—' : 'Unavailable', {unavailable: true});
            }
        }

        this._previous.mono = startedMono;
        this._previous.wall = startedWall;
        this.emit('sampled');
        this._scheduleNext(startedMono, session, first ? FIRST_GAP_MS : this._interval * 1000);
    }

    /** The next sample, `gap` ms after this one started. */
    _scheduleNext(startedMono, session, gap = this._interval * 1000) {
        if (session !== this._session || !this._running)
            return;
        const elapsed = (GLib.get_monotonic_time() - startedMono) / 1000;
        // A read that outlasted the interval still leaves the main loop a moment between samples.
        const delay = Math.max(100, gap - elapsed);
        this.later(SAMPLE, delay, () => this._sample(session));
    }

    /** The GPU's use by whichever way this machine reports it, found once (see `_probeGpu`). */
    async _readGpu(io) {
        if (!this._gpu.source) {
            if (this._gpu.probed)
                return {status: 'unsupported'};
            const found = await this._probeGpu(io);
            if (io.is_cancelled())
                return null;
            this._gpu = {source: found, probed: true};
            if (!found)
                return {status: 'unsupported'};
        }
        const source = this._gpu.source;
        let percent = null;
        if (source.kind === 'busy') {
            percent = Monitor.parseGpuBusy(await Monitor.readTextAsync(source.path, io));
        } else if (source.kind === 'idle') {
            // Its time asleep between two readings, by the clock they were read at.
            const slept = Monitor.parseCounter(await Monitor.readTextAsync(source.path, io));
            const at = GLib.get_monotonic_time() / 1000;
            const before = this._previous.gpuIdle;
            if (slept !== null && !io.is_cancelled()) {
                this._previous.gpuIdle = {slept, at};
                percent = before ? Monitor.idleBusy(before.slept, slept, at - before.at) : null;
                // The first reading, or a counter that started over: the next one tells.
                if (percent === null)
                    return {status: 'waiting'};
            }
        } else if (source.kind === 'frequency') {
            const texts = await Promise.all(source.paths.map(path => Monitor.readTextAsync(path, io)));
            percent = Monitor.frequencyBusy(...texts.map(Monitor.parseCounter));
        } else {
            percent = Monitor.parseNvidiaSmi(await Monitor.runTextAsync(
                [source.program, '--query-gpu=utilization.gpu', '--format=csv,noheader,nounits'], io));
        }
        if (io.is_cancelled())
            return null;
        if (percent !== null)
            return {status: 'ok', percent};
        // The card went away: show it at once and look again next time.
        this._gpu = {source: null, probed: false};
        this._previous.gpuIdle = null;
        return {status: 'unavailable'};
    }

    /** How this machine's GPU tells its use: AMD's busy file, Intel's sleep counter, NVIDIA's own tool (asked only
     * where its driver is loaded), else Intel's frequency, an estimate. Null when none does. */
    async _probeGpu(io) {
        const firstReadable = async (paths, parse) => {
            const texts = await Promise.all(paths.map(path => Monitor.readTextAsync(path, io)));
            return paths.find((_path, index) => parse(texts[index]) !== null) ?? null;
        };
        const busy = await firstReadable(Monitor.gpuBusyPaths(), Monitor.parseGpuBusy);
        if (busy || io.is_cancelled())
            return busy ? {kind: 'busy', path: busy} : null;
        const idle = await firstReadable(Monitor.gpuIdlePaths(), Monitor.parseCounter);
        if (idle || io.is_cancelled())
            return idle ? {kind: 'idle', path: idle} : null;
        const program = await Monitor.readTextAsync('/proc/driver/nvidia/version', io) === null
            ? null : GLib.find_program_in_path('nvidia-smi');
        if (program || io.is_cancelled())
            return program ? {kind: 'nvidia', program} : null;
        const cards = Monitor.gpuFrequencyPaths();
        const texts = await Promise.all(cards.flat().map(path => Monitor.readTextAsync(path, io)));
        const card = cards.find((_paths, index) =>
            Monitor.frequencyBusy(...texts.slice(index * 3, index * 3 + 3).map(Monitor.parseCounter)) !== null);
        return card ? {kind: 'frequency', paths: card} : null;
    }

    /** The processor's temperature (°C), from its sensor found once; null where there is none. */
    async _readTemperature(io) {
        if (!this._thermal.path) {
            if (this._thermal.probed)
                return null;
            const path = await this._probeTemperature(io);
            if (io.is_cancelled())
                return null;
            this._thermal = {path, probed: true};
            if (!path)
                return null;
        }
        const degrees = Monitor.parseTemperature(await Monitor.readTextAsync(this._thermal.path, io));
        if (degrees === null && !io.is_cancelled())
            this._thermal = {path: null, probed: false};
        return degrees;
    }

    /** The processor's own sensor among hwmon's, else among the thermal zones. */
    async _probeTemperature(io) {
        const indexes = Array.from({length: 16}, (_, index) => index);
        const named = async (nameOf, readingOf) => {
            const names = await Promise.all(indexes.map(index => Monitor.readTextAsync(nameOf(index), io)));
            const index = Monitor.pickCpuSensor(names);
            return index < 0 ? null : readingOf(index);
        };
        return await named(index => `/sys/class/hwmon/hwmon${index}/name`, index => `/sys/class/hwmon/hwmon${index}/temp1_input`) ??
            await named(index => `/sys/class/thermal/thermal_zone${index}/type`, index => `/sys/class/thermal/thermal_zone${index}/temp`);
    }

    _onPageDestroy() {
        this._destroyed = true;
        this._stopCollection();
        this._settings.disconnect(this._settingsChanged);
        super._onPageDestroy();
    }
});
