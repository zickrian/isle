// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {VERTICAL, px} from '../compat.js';
import * as Theme from '../theme.js';
import {label} from '../widgets.js';
import * as Monitor from '../systemMonitor.js';
import {diskLevel} from '../systemTileRules.js';
import {Page} from './page.js';

const SETTINGS_KEYS = ['system-enabled', 'system-cpu', 'system-gpu', 'system-memory', 'system-network', 'system-disk',
    'system-network-graph', 'system-interval', 'system-card-look'];
const SAMPLE = 'system-sample';
/** The first two samples come this close (ms): a rate needs two, and a dash for a whole interval reads as broken. */
const FIRST_GAP_MS = 500;
/** The first sample waits (ms) for the page to slide in: a value arriving in those frames is restyled and laid out
 * in them, and they stutter. */
const SETTLE_MS = 300;
/** What a card's graph spans (µs): the last minute. The network's busiest sample in it sets its scale. */
const GRAPH_SPAN = 60e6;
/** A metric not read yet, as Home's card shows it (see `SystemPage.reading`). */
const UNREAD = {share: 0, text: '—', missing: false};
/** Each card's name and its graph's colour on black. */
const CARDS = {
    cpu: ['CPU', [0.04, 0.52, 1]],
    memory: ['Memory', [0.19, 0.82, 0.35]],
    gpu: ['GPU', [0.75, 0.35, 0.95]],
    network: ['Network', [1, 0.62, 0.04]],
    disk: ['Disk', [0.4, 0.83, 0.81]],
};

// A horizontal meter: the fill is `level` (0..1) of its width, amber when loaded and red when nearly full.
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

// A card's graph: the last minute as a line with the area under it, and a second, dimmer line where there is one
// (the upload over the download), newest at the right edge. In the metric's colour on black, white on glass.
const Graph = GObject.registerClass(
class Graph extends St.DrawingArea {
    /** `color` is the line's on black, as RGB in 0..1. */
    _init(color) {
        super._init({style_class: 'isle-system-graph', x_expand: true, y_expand: true});
        this._color = color;
        /** Each line's points `[x, share]`, both 0..1, oldest first. */
        this._lines = [];
        this._key = '';
        this.connect('repaint', area => this._paint(area));
    }

    /** Plots `lines`; the same picture again repaints nothing. */
    set lines(lines) {
        const key = JSON.stringify(lines);
        if (key === this._key)
            return;
        this._key = key;
        this._lines = lines;
        this.queue_repaint();
    }

    _paint(area) {
        const cr = area.get_context();
        const [width, height] = area.get_surface_size();
        if (width > 0 && height > 0) {
            const [red, green, blue] = Theme.translucent() ? [1, 1, 1] : this._color;
            const rgba = alpha => cr.setSourceRGBA(red, green, blue, alpha);
            const line = px(1.5);
            const base = height - line;
            const head = base - line;
            const pointsOf = points => points.map(([x, share]) =>
                [line + x * (width - 2 * line), base - Math.min(1, Math.max(0, share)) * head]);
            const pathOf = points => {
                cr.moveTo(points[0][0], points[0][1]);
                for (const [x, y] of points.slice(1))
                    cr.lineTo(x, y);
            };
            cr.setLineCap(1); // round
            cr.setLineJoin(1); // round
            cr.setLineWidth(line);
            const [first, second] = this._lines.map(pointsOf);
            if (first?.length > 1) {
                pathOf(first);
                cr.lineTo(first.at(-1)[0], base);
                cr.lineTo(first[0][0], base);
                cr.closePath();
                rgba(0.16);
                cr.fill();
                pathOf(first);
                rgba(0.95);
                cr.stroke();
            } else {
                // No minute to show yet: the zero line, so the card is not half empty.
                rgba(0.25);
                cr.moveTo(line, base);
                cr.lineTo(width - line, base);
                cr.stroke();
            }
            if (second?.length > 1) {
                pathOf(second);
                rgba(0.5);
                cr.stroke();
            }
        }
        cr.$dispose();
    }
});

// One metric's card: its name, its figure large, a quieter line under it (an amount, a temperature), and its graph.
const SystemCard = GObject.registerClass(
class SystemCard extends St.BoxLayout {
    /** `color` is its graph's on black. */
    _init(name, color) {
        super._init({...VERTICAL, style_class: 'isle-system-card', x_expand: true, y_expand: true});
        this._unavailable = false;
        this._missing = false;
        this._level = 0;
        /** Whether it has shown a reading: on the page's next showing it stays until the new one, not a dash. */
        this.live = false;
        this._detailLevel = null;
        this.add_child(label(name, 'isle-system-name'));
        this._value = label('—', 'isle-system-value');
        this.add_child(this._value);
        this._detail = label('', 'isle-system-detail');
        this.add_child(this._detail);
        this._graph = new Graph(color);
        this.add_child(this._graph);
    }

    /** Shows `share` (0..1) as `text`, with the quieter `detail` under it (in `detailLevel`'s colour when given);
     * `unavailable` dims the card, `missing` with nothing on this computer to read it from. */
    setLevel(share, text, {detail = '', detailLevel = null, missing = false, unavailable = missing} = {}) {
        this._level = share;
        this._missing = missing;
        this.live = !unavailable;
        if (this._value.text !== text)
            this._value.text = text;
        if (this._detail.text !== detail)
            this._detail.text = detail;
        if (detailLevel !== this._detailLevel) {
            if (this._detailLevel)
                this._detail.remove_style_class_name(this._detailLevel);
            this._detailLevel = detailLevel;
            if (detailLevel)
                this._detail.add_style_class_name(detailLevel);
        }
        if (unavailable === this._unavailable)
            return;
        this._unavailable = unavailable;
        if (unavailable)
            this.add_style_class_name('unavailable');
        else
            this.remove_style_class_name('unavailable');
    }

    /** Its graph's lines (see `Graph`), shown only while Settings has the graphs on. */
    plot(lines, shown) {
        this._graph.lines = lines;
        this._graph.visible = shown;
    }

    /** What it shows now, for Home's card (see `SystemPage.reading`). */
    get reading() {
        return {share: this._level, text: this._value.text, missing: this._missing};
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
        /** Each card's samples of the last minute, `[at, ...values]` (µs, monotonic): kept between showings, so a
         * graph reopens as it was and carries on. */
        this._history = {cpu: [], memory: [], gpu: [], network: [], disk: []};
        /** The processor's temperature (°C) when last read, and the disk's reading for Home's tiles: how full it
         * is, where its card here has the space left. */
        this._degrees = null;
        this._disk = UNREAD;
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
            // The graphs' samples are forgotten while they have none.
            if (!this._graphs)
                this._forget();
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

    /** Five cards side by side, a line under them, and a centred note when nothing is selected (or the switch is
     * off). */
    _build() {
        this._rows = Object.fromEntries(Object.entries(CARDS).map(([name, [title, color]]) => [name, new SystemCard(title, color)]));
        this._list = new St.BoxLayout({style_class: 'isle-system-cards', x_expand: true, y_expand: true});
        this._list.layout_manager.homogeneous = true;
        for (const row of Object.values(this._rows))
            this._list.add_child(row);

        const column = new St.BoxLayout({...VERTICAL, x_expand: true, y_expand: true});
        column.add_child(this._list);

        this._emptyTitle = label('', 'isle-system-empty-title');
        this._emptyHint = label('', 'isle-system-empty-hint');
        this._emptyTitle.x_align = this._emptyHint.x_align = Clutter.ActorAlign.CENTER;
        this._empty = new St.BoxLayout({...VERTICAL, style_class: 'isle-system-empty', x_expand: true, y_align: Clutter.ActorAlign.CENTER, visible: false});
        this._empty.add_child(this._emptyTitle);
        this._empty.add_child(this._emptyHint);

        const stack = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true, y_expand: true});
        stack.add_child(column);
        stack.add_child(this._empty);
        this.add_child(stack);
    }

    /** The samples of `names`' graphs dropped: each starts its minute afresh. */
    _forget(names = Object.keys(this._history)) {
        for (const name of names) {
            this._history[name] = [];
            if (this._rows)
                this._plot(name);
        }
    }

    /** Adds `values` (shares, or the network's rates) taken at `at` to `name`'s minute; none, for a sample without a
     * reading, starts it afresh. */
    _record(name, at, values) {
        if (!this._graphs)
            return;
        const history = values ? this._history[name] : (this._history[name] = []);
        if (values) {
            history.push([at, ...values]);
            while (history[0][0] < at - GRAPH_SPAN)
                history.shift();
        }
        this._plot(name);
    }

    /** Draws `name`'s minute: its newest sample at the right edge; the network's two lines to one scale, the busiest
     * sample either way (never under systemMonitor.js's floor). */
    _plot(name) {
        const history = this._history[name];
        const newest = history.at(-1)?.[0] ?? 0;
        const peak = name === 'network' ? Monitor.networkScale(history.flatMap(([, ...rates]) => rates)) : 1;
        const lines = (history[0]?.length ?? 1) - 1;
        this._rows[name].plot(Array.from({length: lines}, (_, line) => history.map(([at, ...values]) =>
            [1 - (newest - at) / GRAPH_SPAN, name === 'network' ? Monitor.networkLevel(values[line], peak) : values[line]])),
        this._graphs);
    }

    _readSettings() {
        this._enabled = this._settings.get_boolean('system-enabled');
        this._graphs = this._settings.get_boolean('system-network-graph');
        this._tiles = this._settings.get_string('system-card-look') === 'tiles';
        this._flags = {
            cpu: this._settings.get_boolean('system-cpu'),
            gpu: this._settings.get_boolean('system-gpu'),
            memory: this._settings.get_boolean('system-memory'),
            network: this._settings.get_boolean('system-network'),
            disk: this._settings.get_boolean('system-disk'),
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

    /** The latest reading of `name` ('cpu', 'memory', 'gpu', 'disk'), `{share, text, missing}`, `missing` when nothing
     * on this computer tells it; null while it is switched off in Settings. The processor's has its temperature too
     * (`degrees`, or null). */
    reading(name) {
        if (!this._flags[name])
            return null;
        if (name === 'disk')
            return this._disk;
        const reading = this._rows?.[name].reading ?? UNREAD;
        return name === 'cpu' ? {...reading, degrees: this._degrees} : reading;
    }

    /** What a sample reads: the page's own metrics; while Home shows its card instead, the GPU (which may take running
     * a program), the temperature and the disk only for its tiles. */
    _reads() {
        const {cpu, memory, gpu, network, disk} = this._flags;
        const tiles = this._tiles && !this.active;
        const all = this.active || tiles;
        return {cpu, memory, network, gpu: gpu && all, temperature: cpu && all, disk: disk && all};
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
        for (const name of Object.keys(this._rows))
            this._plot(name);
        if (!any) {
            this._emptyTitle.text = this._enabled ? 'No metrics selected' : 'System monitor off';
            this._emptyHint.text = this._enabled
                ? 'Turn on CPU, memory, GPU, network or disk in Settings.'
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
        const wanted = this._enabled && (this.active || this._homeShown) && !this.hidden &&
            Object.values(this._reads()).some(Boolean);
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
        // Not sampled for longer than the graph spans, its line is no longer the last minute: start it afresh, before
        // the page shows, rather than show the old line and then cut it to one point.
        const oldest = GLib.get_monotonic_time() - GRAPH_SPAN;
        this._forget(Object.keys(this._history).filter(name => !(this._history[name].at(-1)?.[0] >= oldest)));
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
        const reads = this._reads();

        let results;
        try {
            results = await Promise.all([
                reads.cpu ? Monitor.readTextAsync('/proc/stat', io) : null,
                reads.memory ? Monitor.readTextAsync('/proc/meminfo', io) : null,
                reads.network ? Monitor.readTextAsync('/proc/net/dev', io) : null,
                reads.gpu ? this._readGpu(io) : null,
                reads.temperature ? this._readTemperature(io) : null,
                reads.disk ? Monitor.readDiskAsync(GLib.get_home_dir(), io) : null,
            ]);
        } catch {
            results = [null, null, null, null, null, null];
        }
        if (session !== this._session || !this._running || io.is_cancelled())
            return;
        if (this._io === io)
            this._io = null;

        const [statText, memText, netText, gpu, degrees, disk] = results;
        const previous = this._previous;
        const seconds = previous.mono === null ? 0 : (startedMono - previous.mono) / 1e6;
        const wallSeconds = previous.wall === null ? 0 : (startedWall - previous.wall) / 1e6;
        const first = previous.mono === null;
        // A rate takes two samples: until the second, a row keeps the reading of its last showing, not a dash.
        const keeps = row => first && row.live;
        const reliable = !first &&
            Monitor.ratesReliable(seconds, wallSeconds, this._interval);

        if (reads.temperature)
            this._degrees = degrees;
        if (reads.disk) {
            if (disk) {
                this._disk = {share: disk.share, text: `${Math.round(disk.share * 100)}%`, missing: false};
                this._rows.disk.setLevel(disk.share, Monitor.formatBytes(disk.free),
                    {detail: `free of ${Monitor.formatBytes(disk.total)}`, detailLevel: diskLevel(disk.share)});
                this._record('disk', startedMono, [disk.share]);
            } else {
                this._disk = {...UNREAD, missing: true};
                this._rows.disk.setLevel(0, '—', {detail: 'Not available', missing: true});
                this._record('disk', startedMono, null);
            }
        }

        if (reads.cpu) {
            const cpu = Monitor.parseCpuStat(statText);
            let usage = null;
            if (!cpu) {
                this._previous.cpu = null;
            } else {
                if (previous.cpu && reliable)
                    usage = Monitor.cpuUsage(previous.cpu, cpu);
                this._previous.cpu = cpu;
            }
            const cores = GLib.get_num_processors();
            const heat = `${cores} ${cores === 1 ? 'core' : 'cores'}${this._degrees ? ` · ${this._degrees} °C` : ''}`;
            const heatLevel = this._degrees ? Monitor.temperatureLevel(this._degrees) : null;
            if (usage !== null) {
                this._rows.cpu.setLevel(usage / 100, `${Math.round(usage)}%`, {detail: heat, detailLevel: heatLevel});
                this._record('cpu', startedMono, [usage / 100]);
            } else if (!cpu || !keeps(this._rows.cpu)) {
                this._rows.cpu.setLevel(0, '—', {detail: cpu ? heat : 'Not available', detailLevel: cpu ? heatLevel : null,
                    missing: !cpu, unavailable: true});
                if (!cpu)
                    this._record('cpu', startedMono, null);
            }
        }

        if (reads.memory) {
            const memory = Monitor.parseMeminfo(memText);
            if (memory) {
                const amount = Monitor.formatBytesOf(memory.usedKb * 1024, memory.totalKb * 1024).replace(' / ', ' of ');
                this._rows.memory.setLevel(memory.share, `${Math.round(memory.share * 100)}%`, {detail: amount});
                this._record('memory', startedMono, [memory.share]);
            } else {
                this._rows.memory.setLevel(0, '—', {detail: 'Not available', missing: true});
                this._record('memory', startedMono, null);
            }
        }

        if (reads.gpu) {
            if (gpu?.status === 'ok') {
                this._rows.gpu.setLevel(gpu.percent / 100, `${gpu.percent}%`);
                this._record('gpu', startedMono, [gpu.percent / 100]);
            } else if (gpu?.status !== 'waiting') {
                this._rows.gpu.setLevel(0, '—', {detail: gpu?.status === 'unsupported' ? 'Not supported' : 'Not available', missing: true});
                this._record('gpu', startedMono, null);
            } else if (!keeps(this._rows.gpu)) {
                this._rows.gpu.setLevel(0, '—', {unavailable: true});
            }
        }

        if (reads.network) {
            const interfaces = Monitor.parseNetDev(netText);
            let rate = null;
            if (interfaces.size > 0) {
                if (this._previous.net && reliable)
                    rate = Monitor.networkRate(this._previous.net, interfaces, seconds);
                this._previous.net = interfaces;
            } else {
                this._previous.net = null;
            }
            if (rate) {
                this._rows.network.setLevel(0, `↓ ${Monitor.formatRate(rate.rx)}`, {detail: `↑ ${Monitor.formatRate(rate.tx)}`});
                this._record('network', startedMono, [rate.rx, rate.tx]);
            } else if (interfaces.size === 0 || !keeps(this._rows.network)) {
                this._rows.network.setLevel(0, '—', {detail: interfaces.size > 0 ? '' : 'Not available', unavailable: true});
                this._record('network', startedMono, null);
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
