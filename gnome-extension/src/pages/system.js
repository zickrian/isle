// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// System: CPU, memory, GPU and network at a glance, read only while the page is open and its switch is
// on. Every read is asynchronous and cancelled when the page leaves or Settings turns it off; the rate
// arithmetic lives in systemMonitor.js.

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

// A horizontal meter: the fill is `level` (0..1) of its width.
const Meter = GObject.registerClass(
class Meter extends St.Widget {
    _init() {
        super._init({style_class: 'isle-system-track', x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        this._fill = new St.Widget({style_class: 'isle-system-fill'});
        this.add_child(this._fill);
        this._level = 0;
    }

    /** 0..1. */
    set level(value) {
        const level = Math.min(1, Math.max(0, value || 0));
        if (Math.abs(level - this._level) < 0.001)
            return;
        this._level = level;
        this.queue_relayout();
    }

    vfunc_allocate(box) {
        this.set_allocation(box);
        const [width, height] = box.get_size();
        // A visible sliver, so a nearly idle gauge still shows its colour.
        const filled = this._level > 0 ? Math.max(height, Math.round(width * this._level)) : 0;
        this._fill.allocate(Clutter.ActorBox.new(0, 0, filled, height));
    }
});

// One metric line: its name, a meter and a value. The network line has no meter: its two rates take the room.
const SystemRow = GObject.registerClass(
class SystemRow extends St.BoxLayout {
    _init(name) {
        super._init({style_class: 'isle-system-row'});
        this._hasMeter = true;
        this.add_child(label(name, 'isle-system-name'));
        this._meter = new Meter();
        this.add_child(this._meter);
        this._value = label('—', 'isle-system-value');
        this._unavailable = false;
        this.add_child(this._value);
    }

    /** The network row: its label takes the meter's room. */
    withoutMeter() {
        this._hasMeter = false;
        this._meter.visible = false;
        this._value.x_expand = true;
        return this;
    }

    /** Shows `share` (0..1) and `text`; `unavailable` dims the text. */
    setLevel(share, text, {unavailable = false} = {}) {
        this._meter.level = share;
        this._setText(text, unavailable);
    }

    /** Shows `text` without a meter (the network line). */
    setText(text, {unavailable = false} = {}) {
        if (this._hasMeter)
            this._meter.level = 0;
        this._setText(text, unavailable);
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
        this._previous = {cpu: null, net: null, mono: null, wall: null};
        /** The AMD busy file found, if any; `probed` stops rescanning once there is no support. */
        this._gpu = {path: null, probed: false};

        this._build();
        this._readSettings();
        this._syncRows();

        this._settingsChanged = this._settings.connect('changed', (_settings, key) => {
            if (!SETTINGS_KEYS.includes(key))
                return;
            this._readSettings();
            this._syncRows();
            this._stopCollection();
            this._syncCollection();
        });
    }

    /** A stable four-line list, with a centred note when nothing is selected (or the switch is off). */
    _build() {
        this._rows = {
            cpu: new SystemRow('CPU'),
            memory: new SystemRow('Memory'),
            gpu: new SystemRow('GPU'),
            network: new SystemRow('Network').withoutMeter(),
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
        this._previous = {cpu: null, net: null, mono: null, wall: null};
        this._gpu.probed = false;
        this._sample(this._session);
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
            ]);
        } catch {
            results = [null, null, null, null];
        }
        if (session !== this._session || !this._running || io.is_cancelled())
            return;
        if (this._io === io)
            this._io = null;

        const [statText, memText, netText, gpu] = results;
        const previous = this._previous;
        const seconds = previous.mono === null ? 0 : (startedMono - previous.mono) / 1e6;
        const wallSeconds = previous.wall === null ? 0 : (startedWall - previous.wall) / 1e6;
        const reliable = previous.mono !== null &&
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
            if (usage === null)
                this._rows.cpu.setLevel(0, cpu ? '—' : 'Unavailable', {unavailable: true});
            else
                this._rows.cpu.setLevel(usage / 100, `${Math.round(usage)}%`);
        }

        if (flags.memory) {
            const memory = Monitor.parseMeminfo(memText);
            if (memory) {
                const used = Monitor.formatBytes(memory.usedKb * 1024);
                const total = Monitor.formatBytes(memory.totalKb * 1024);
                this._rows.memory.setLevel(memory.share, `${used} / ${total}`);
            } else {
                this._rows.memory.setLevel(0, 'Unavailable', {unavailable: true});
            }
        }

        if (flags.gpu) {
            if (gpu?.status === 'ok')
                this._rows.gpu.setLevel(gpu.percent / 100, `${gpu.percent}%`);
            else if (gpu?.status === 'unsupported')
                this._rows.gpu.setLevel(0, 'Not supported', {unavailable: true});
            else
                this._rows.gpu.setLevel(0, 'Unavailable', {unavailable: true});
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
            else
                this._rows.network.setText(interfaces.size > 0 ? '—' : 'Unavailable', {unavailable: true});
        }

        this._previous.mono = startedMono;
        this._previous.wall = startedWall;
        this._scheduleNext(startedMono, session);
    }

    _scheduleNext(startedMono, session) {
        if (session !== this._session || !this._running)
            return;
        const elapsed = (GLib.get_monotonic_time() - startedMono) / 1000;
        // A read that outlasted the interval still leaves the main loop a moment between samples.
        const delay = Math.max(100, this._interval * 1000 - elapsed);
        this.later(SAMPLE, delay, () => this._sample(session));
    }

    /** The AMD GPU's busy file, probed once when there is no cached path; null when unsupported. */
    async _readGpu(io) {
        if (this._gpu.path) {
            const percent = Monitor.parseGpuBusy(await Monitor.readTextAsync(this._gpu.path, io));
            if (io.is_cancelled())
                return null;
            if (percent !== null)
                return {status: 'ok', percent};
            // The card went away: show it at once and look again next time.
            this._gpu = {path: null, probed: false};
            return {status: 'unavailable'};
        }
        if (this._gpu.probed)
            return {status: 'unsupported'};
        const paths = Monitor.gpuBusyPaths();
        const texts = await Promise.all(paths.map(path => Monitor.readTextAsync(path, io)));
        if (io.is_cancelled())
            return null;
        for (let index = 0; index < texts.length; index++) {
            const percent = Monitor.parseGpuBusy(texts[index]);
            if (percent === null)
                continue;
            this._gpu = {path: paths[index], probed: true};
            return {status: 'ok', percent};
        }
        this._gpu = {path: null, probed: true};
        return {status: 'unsupported'};
    }

    _onPageDestroy() {
        this._destroyed = true;
        this._stopCollection();
        this._settings.disconnect(this._settingsChanged);
        super._onPageDestroy();
    }
});
