// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import {diskShare} from './systemTileRules.js';

export const MIN_INTERVAL = 1;
export const MAX_INTERVAL = 10;
export const DEFAULT_INTERVAL = 2;

/** A setting's seconds, kept within the schema's range. */
export function clampInterval(value) {
    if (!Number.isFinite(value))
        return DEFAULT_INTERVAL;
    return Math.min(MAX_INTERVAL, Math.max(MIN_INTERVAL, Math.round(value)));
}

/** Aggregate CPU jiffies from /proc/stat's "cpu" line; guest time is already part of user and nice. */
export function parseCpuStat(text) {
    if (typeof text !== 'string')
        return null;
    const line = text.split('\n').find(each => each.startsWith('cpu '));
    if (!line)
        return null;
    const fields = line.trim().split(/\s+/).slice(1, 9).map(Number);
    if (fields.length < 4 || fields.some(value => !Number.isFinite(value)))
        return null;
    const idle = fields[3] + (fields[4] ?? 0);
    const total = fields.reduce((sum, value) => sum + value, 0);
    if (!(total > 0) || idle < 0)
        return null;
    return {idle, total};
}

/** CPU use (0..100) between two samples, or null when the counters went backwards or barely moved. */
export function cpuUsage(previous, current) {
    if (!previous || !current)
        return null;
    const total = current.total - previous.total;
    const idle = current.idle - previous.idle;
    if (!(total > 0) || idle < 0 || idle > total)
        return null;
    return Math.min(100, Math.max(0, (1 - idle / total) * 100));
}

/** MemTotal, MemAvailable and the used share from /proc/meminfo. */
export function parseMeminfo(text) {
    if (typeof text !== 'string')
        return null;
    let total = null;
    let available = null;
    for (const line of text.split('\n')) {
        const match = /^(\w+):\s+(\d+)/.exec(line);
        if (!match)
            continue;
        if (match[1] === 'MemTotal')
            total = Number(match[2]);
        else if (match[1] === 'MemAvailable')
            available = Number(match[2]);
    }
    if (!(total > 0) || available === null || !Number.isFinite(available) || available < 0)
        return null;
    const used = Math.max(0, total - Math.min(total, available));
    return {totalKb: total, availableKb: available, usedKb: used, share: used / total};
}

/** Every interface's byte counters from /proc/net/dev. */
export function parseNetDev(text) {
    const interfaces = new Map();
    if (typeof text !== 'string')
        return interfaces;
    for (const line of text.split('\n')) {
        const colon = line.indexOf(':');
        if (colon < 0)
            continue;
        const name = line.slice(0, colon).trim();
        if (!name)
            continue;
        const fields = line.slice(colon + 1).trim().split(/\s+/);
        // Eight receive fields before the transmit bytes.
        if (fields.length < 9)
            continue;
        const rx = Number(fields[0]);
        const tx = Number(fields[8]);
        if (!Number.isFinite(rx) || !Number.isFinite(tx) || rx < 0 || tx < 0)
            continue;
        interfaces.set(name, {rx, tx});
    }
    return interfaces;
}

/** Loopbacks, bridges and container/VPN links: counting them too would double the traffic of the physical link. */
const VIRTUAL_INTERFACE = /^(lo$|docker|veth|virbr|br[-0-9]|br$|tun|tap|wg|tailscale|zt|podman|cni|flannel|kube|cali|vnet|vmnet|vboxnet|dummy|ifb|bond|macvlan|ipvlan|vxlan|geneve)/i;

export function isVirtualInterface(name) {
    return VIRTUAL_INTERFACE.test(name) || name.includes('.');
}

/** Bytes per second over the interfaces present in both samples, ignoring virtual ones and resets. */
export function networkRate(previous, current, seconds) {
    if (!Number.isFinite(seconds) || seconds <= 0 || !previous || !current)
        return null;
    let rx = 0;
    let tx = 0;
    let shared = 0;
    for (const [name, now] of current) {
        if (isVirtualInterface(name))
            continue;
        const before = previous.get(name);
        // An interface that just appeared has no baseline: its first counters are not traffic rate.
        if (!before)
            continue;
        const deltaRx = now.rx - before.rx;
        const deltaTx = now.tx - before.tx;
        // A counter that went backwards (a reset, or the interface went away and came back) is skipped.
        if (deltaRx < 0 || deltaTx < 0)
            continue;
        shared++;
        rx += deltaRx;
        tx += deltaTx;
    }
    if (shared === 0)
        return null;
    return {rx: rx / seconds, tx: tx / seconds};
}

/** GPU busy percentage from a DRM sysfs file such as AMD's gpu_busy_percent. */
export function parseGpuBusy(text) {
    if (typeof text !== 'string')
        return null;
    const match = /-?\d+(?:\.\d+)?/.exec(text);
    if (!match)
        return null;
    const value = Number(match[0]);
    if (!Number.isFinite(value))
        return null;
    return Math.min(100, Math.max(0, Math.round(value)));
}

/** The DRM cards to try, from the first to the last, for AMD's busy file. */
export function gpuBusyPaths(count = 10) {
    return Array.from({length: count}, (_, index) => `/sys/class/drm/card${index}/device/gpu_busy_percent`);
}

/** Where Intel's drivers count the time (ms) the GPU slept: i915's newer and older places, then xe's. */
export function gpuIdlePaths(count = 10) {
    return Array.from({length: count}, (_, index) => [
        `/sys/class/drm/card${index}/gt/gt0/rc6_residency_ms`,
        `/sys/class/drm/card${index}/power/rc6_residency_ms`,
        `/sys/class/drm/card${index}/device/tile0/gt0/gtidle/idle_residency_ms`,
    ]).flat();
}

/** Intel's frequency files for each card: what it runs at now, its lowest and its highest (MHz). */
export function gpuFrequencyPaths(count = 10) {
    return Array.from({length: count}, (_, index) => ['gt_act_freq_mhz', 'gt_min_freq_mhz', 'gt_max_freq_mhz']
        .map(name => `/sys/class/drm/card${index}/${name}`));
}

/** A counter file's whole number, or null. */
export function parseCounter(text) {
    if (typeof text !== 'string')
        return null;
    const match = /^\s*(\d+)\s*$/.exec(text);
    return match ? Number(match[1]) : null;
}

/** GPU use (0..100) from two readings of its sleep counter (ms) `milliseconds` apart: the time it did not sleep.
 * Null when the counter went backwards (it wrapped, or the driver was reloaded) or no time passed. */
export function idleBusy(previous, current, milliseconds) {
    if (!Number.isFinite(previous) || !Number.isFinite(current) || !(milliseconds > 0))
        return null;
    const slept = current - previous;
    if (slept < 0)
        return null;
    return Math.min(100, Math.max(0, Math.round((1 - slept / milliseconds) * 100)));
}

/** GPU load (0..100) estimated from its frequency: asleep (0 MHz) is none, its lowest is a little, its highest
 * all. For cards whose driver counts no sleep time. */
export function frequencyBusy(actual, lowest, highest) {
    if (![actual, lowest, highest].every(Number.isFinite) || !(highest > 0))
        return null;
    if (actual <= 0)
        return 0;
    const floor = Math.min(lowest, highest);
    if (highest <= floor)
        return Math.round(Math.min(1, actual / highest) * 100);
    return Math.min(100, Math.max(1, Math.round((actual - floor) / (highest - floor) * 100)));
}

/** nvidia-smi's "utilization.gpu" answer: the first card's number. */
export function parseNvidiaSmi(text) {
    if (typeof text !== 'string')
        return null;
    const match = /^\s*(\d+(?:\.\d+)?)\s*%?\s*$/m.exec(text);
    if (!match)
        return null;
    return Math.min(100, Math.max(0, Math.round(Number(match[1]))));
}

/** A hwmon or thermal zone reading in thousandths of a degree, as whole °C; null for nonsense (a sensor that
 * reads 0 or below, or above what silicon survives, is not telling the truth). */
export function parseTemperature(text) {
    const value = parseCounter(text);
    if (value === null)
        return null;
    const degrees = Math.round(value / 1000);
    return degrees > 0 && degrees < 150 ? degrees : null;
}

/** The sensors that are the processor's own, best first: Intel's, AMD's, ARM boards', then the firmware's. */
const CPU_SENSORS = ['coretemp', 'k10temp', 'zenpower', 'x86_pkg_temp', 'cpu_thermal', 'cpu-thermal', 'soc_thermal',
    'cpuss0-thermal', 'acpitz'];

/** Which of `names` (each sensor's name, null where there is none) is the processor's: its index, or -1. */
export function pickCpuSensor(names) {
    for (const wanted of CPU_SENSORS) {
        const index = names.findIndex(name => typeof name === 'string' && name.trim().toLowerCase() === wanted);
        if (index >= 0)
            return index;
    }
    return -1;
}

/** How loaded a share (0..1) is, for the meter's colour: 'calm', 'warm' from 70 %, 'hot' from 90 %. */
export function loadLevel(share) {
    if (!(share >= 0.7))
        return 'calm';
    return share >= 0.9 ? 'hot' : 'warm';
}

/** How long (ms) a meter glides from one share to another: a nudge is quick, a full swing settles, and neither
 * waits out a long sample interval — the bar arrives, then holds until the next sample. */
export function meterDuration(from, to) {
    const delta = Math.abs((Number.isFinite(to) ? to : 0) - (Number.isFinite(from) ? from : 0));
    return Math.round(120 + 380 * Math.min(1, delta));
}

/** How hot a CPU temperature (°C) is, for its colour: 'calm' below 80, 'warm' from 80, 'hot' from 95 (near where
 * processors throttle). The temperature has no meter of its own, so this is its only warning. */
export function temperatureLevel(degrees) {
    if (!(degrees >= 80))
        return 'calm';
    return degrees >= 95 ? 'hot' : 'warm';
}

/** The busiest rate in a rolling window of samples (0 when none is usable). */
export function networkPeak(samples) {
    let peak = 0;
    for (const sample of samples) {
        if (Number.isFinite(sample) && sample > peak)
            peak = sample;
    }
    return peak;
}

/** The lowest rate (bytes/s) the network graph scales to: a few hundred B/s of background chatter stays a flat line
 * along the bottom instead of being drawn as full-height spikes. */
export const NETWORK_SCALE_FLOOR = 64 * 1024;

/** The network graph's full height (bytes/s): the window's busiest sample, never under `NETWORK_SCALE_FLOOR`. */
export function networkScale(samples) {
    return Math.max(NETWORK_SCALE_FLOOR, networkPeak(samples));
}

/** A rate as a share of the window's peak (0..1): the network meters are relative to recent traffic, which has
 * no fixed maximum to measure against; the figures beside them stay absolute. */
export function networkLevel(rate, peak) {
    if (!Number.isFinite(rate) || !Number.isFinite(peak) || !(peak > 0) || !(rate > 0))
        return 0;
    return Math.min(1, rate / peak);
}

const BYTE_UNITS = ['B', 'KB', 'MB', 'GB', 'TB'];

/** A byte count as "512 B", "1.5 KB" or "7.4 GB". */
export function formatBytes(bytes) {
    if (!Number.isFinite(bytes) || bytes < 0)
        return '—';
    let value = bytes;
    let unit = 0;
    while (value >= 1024 && unit < BYTE_UNITS.length - 1) {
        value /= 1024;
        unit++;
    }
    const digits = unit === 0 || value >= 100 ? 0 : 1;
    return `${value.toFixed(digits)} ${BYTE_UNITS[unit]}`;
}

/** Used of total in the total's unit, the unit said once: "4.9 / 15.5 GB". */
export function formatBytesOf(used, total) {
    const whole = formatBytes(total);
    if (whole === '—' || !Number.isFinite(used) || used < 0)
        return '—';
    const unit = whole.split(' ')[1];
    const value = used / 1024 ** BYTE_UNITS.indexOf(unit);
    return `${value.toFixed(unit === 'B' || value >= 100 ? 0 : 1)} / ${whole}`;
}

/** A rate as "1.2 MB/s". */
export function formatRate(bytesPerSecond) {
    const size = formatBytes(bytesPerSecond);
    return size === '—' ? size : `${size}/s`;
}

/** Whether two samples are close enough in time to give a meaningful rate. */
export function ratesReliable(monotonicSeconds, wallSeconds, intervalSeconds) {
    if (!Number.isFinite(monotonicSeconds) || monotonicSeconds <= 0)
        return false;
    if (!Number.isFinite(wallSeconds) || wallSeconds <= 0)
        return false;
    // Wall time moved on while the monotonic clock did not: the machine slept.
    if (wallSeconds - monotonicSeconds > 5)
        return false;
    // A late timer after suspend or a long stall: show the next fresh sample instead of an average.
    return monotonicSeconds <= Math.max(intervalSeconds * 4, 20);
}

/** Reads a small file off the main loop; null when it is missing, unreadable or the read is cancelled. */
export function readTextAsync(path, cancellable = null) {
    return new Promise(resolve => {
        Gio.File.new_for_path(path).load_contents_async(cancellable, (file, result) => {
            try {
                const [, contents] = file.load_contents_finish(result);
                resolve(new TextDecoder().decode(contents));
            } catch {
                resolve(null);
            }
        });
    });
}

/** The disk holding `path`: how full it is (`share`, 0..1, see `diskShare`), and its `free` and `total` bytes, of what a
 * user may fill. Read off the main loop; null when it does not tell. */
export function readDiskAsync(path, cancellable = null) {
    return new Promise(resolve => {
        const [used, free] = ['filesystem::used', 'filesystem::free'];
        Gio.File.new_for_path(path).query_filesystem_info_async(`${used},${free}`, GLib.PRIORITY_DEFAULT, cancellable, (file, result) => {
            try {
                const info = file.query_filesystem_info_finish(result);
                const bytes = name => info.has_attribute(name) ? info.get_attribute_uint64(name) : null;
                const [taken, left] = [bytes(used), bytes(free)];
                const share = diskShare(taken, left);
                resolve(share === null ? null : {share, free: left, total: taken + left});
            } catch {
                resolve(null);
            }
        });
    });
}

/** Runs a short program off the main loop and gives what it printed; null when it is missing, fails or is
 * cancelled. */
export function runTextAsync(argv, cancellable = null) {
    return new Promise(resolve => {
        try {
            const process = Gio.Subprocess.new(argv, Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE);
            process.communicate_utf8_async(null, cancellable, (source, result) => {
                try {
                    const [, out] = source.communicate_utf8_finish(result);
                    resolve(source.get_successful() ? out : null);
                } catch {
                    // Cancelled mid-run: it must not outlive the page.
                    source.force_exit();
                    resolve(null);
                }
            });
        } catch {
            resolve(null);
        }
    });
}
