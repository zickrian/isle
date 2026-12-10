// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// System: CPU, memory, GPU and network at a glance, each as a bar and its value, read only while the page is open
// and its switch is on. Every read is asynchronous and cancelled when the page leaves or Settings
// turns it off: closed or off, it reads nothing, keeps no timer and draws nothing. The arithmetic lives in
// systemMonitor.js.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';

import {VERTICAL} from '../compat.js';
import {label} from '../widgets.js';
import * as Monitor from '../systemMonitor.js';
import {Page} from './page.js';

const SETTINGS_KEYS = ['system-enabled', 'system-cpu', 'system-gpu', 'system-memory', 'system-network', 'system-interval'];
const SAMPLE = 'system-sample';
/** The first two samples come this close (ms): a rate needs two, and a dash for a whole interval reads as broken. */
const FIRST_GAP_MS = 500;
/** The first sample waits (ms) for the page to slide in: a value arriving in those frames is restyled and laid out
 * in them, and they stutter. */
const SETTLE_MS = 300;

// A horizontal meter: the fill is `level` (0..1) of its width, amber when loaded and red when nearly full.
const Meter = GObject.registerClass(
class Meter extends St.Widget {
    _init() {
        super._init({style_class: 'isle-system-track', x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        this._fill = new St.Widget({style_class: 'isle-system-fill'});
        this.add_child(this._fill);
        this._level = 0;
        this._load = null;
    }

    /** 0..1. */
    set level(value) {
        const level = Math.min(1, Math.max(0, value || 0));
        if (Math.abs(level - this._level) < 0.001)
            return;
        this._level = level;
        this.queue_relayout();
        const load = Monitor.loadLevel(level);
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
        // A visible sliver, so a nearly idle gauge still shows its colour.
        const filled = this._level > 0 ? Math.max(height, Math.round(width * this._level)) : 0;
        this._fill.allocate(Clutter.ActorBox.new(0, 0, filled, height));
    }
});

// One metric line: its name, a meter and a value. The network line has no meter: its value takes the room.
const SystemRow = GObject.registerClass(
class SystemRow extends St.BoxLayout {
    /** `meter`: false for the network line. */
    _init(name, {meter = true} = {}) {
        super._init({style_class: 'isle-system-row'});
        this.add_child(label(name, 'isle-system-name'));
        this._meter = meter ? new Meter() : null;
        if (this._meter)
            this.add_child(this._meter);
        this._value = label('—', 'isle-system-value');
        this._value.x_expand = !meter;
        this._unavailable = false;
        /** Whether it has shown a reading: on the page's next showing it stays until the new one, not a dash. */
        this.live = false;
        this.add_child(this._value);
    }

    /** Shows `share` (0..1) and `text`; `unavailable` dims the text. */
    setLevel(share, text, {unavailable = false} = {}) {
        if (this._meter)
            this._meter.level = share;
        this.live = !unavailable;
        this._setText(text, unavailable);
    }

    /** Shows `text` alone (the network line). */
    setText(text, {unavailable = false} = {}) {
        this.setLevel(0, text, {unavailable});
    }

    _setText(text, unavailable) {
        if (this._value.text !== text)
            this._value.text = text;
        if (unavailable === this._unavailable)
            return;
        this._unavailable = unavailable;
        if (unavailable)
            this._value.add_style_class_name('unavailable');
        else
            this._value.remove_style_class_name('unavailable');
    }
});

export const SystemPage = GObject.registerClass(
class SystemPage extends Page {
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
            network: new SystemRow('Network', {meter: false}),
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

    _readSettings() {
        this._enabled = this._settings.get_boolean('system-enabled');
        this._flags = {
            cpu: this._settings.get_boolean('system-cpu'),
            gpu: this._settings.get_boolean('system-gpu'),
            memory: this._settings.get_boolean('system-memory'),
            network: this._settings.get_boolean('system-network'),
        };
        this._interval = Monitor.clampInterval(this._settings.get_int('system-interval'));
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
        const wanted = this._enabled && this.active && !this.hidden && this._hasMetrics();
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
            const heat = degrees ? ` · ${degrees}°C` : '';
            if (usage !== null)
                this._rows.cpu.setLevel(usage / 100, `${Math.round(usage)}%${heat}`);
            else if (!cpu || !keeps(this._rows.cpu))
                this._rows.cpu.setLevel(0, cpu ? `—${heat}` : 'Unavailable', {unavailable: true});
        }

        if (flags.memory) {
            const memory = Monitor.parseMeminfo(memText);
            if (memory) {
                const amount = Monitor.formatBytesOf(memory.usedKb * 1024, memory.totalKb * 1024);
                this._rows.memory.setLevel(memory.share, `${amount} · ${Math.round(memory.share * 100)}%`);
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
            if (rate)
                this._rows.network.setText(`↓ ${Monitor.formatRate(rate.rx)}   ↑ ${Monitor.formatRate(rate.tx)}`);
            else if (interfaces.size === 0 || !keeps(this._rows.network))
                this._rows.network.setText(interfaces.size > 0 ? '—' : 'Unavailable', {unavailable: true});
        }

        this._previous.mono = startedMono;
        this._previous.wall = startedWall;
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
