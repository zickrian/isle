// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Gio from 'gi://Gio';

import {
    clampInterval,
    cpuUsage,
    formatBytes,
    formatBytesOf,
    frequencyBusy,
    idleBusy,
    loadLevel,
    meterDuration,
    networkLevel,
    networkPeak,
    networkScale,
    parseCounter,
    parseNvidiaSmi,
    parseTemperature,
    pickCpuSensor,
    temperatureLevel,
    formatRate,
    isVirtualInterface,
    networkRate,
    parseCpuStat,
    parseGpuBusy,
    parseMeminfo,
    parseNetDev,
    ratesReliable,
    readDiskAsync,
    readTextAsync,
} from '../../gnome-extension/src/systemMonitor.js';

let failures = 0;
function check(what, actual, expected) {
    if (JSON.stringify(actual) === JSON.stringify(expected))
        return;
    failures++;
    printerr(`FAIL ${what}: ${JSON.stringify(actual)}, wanted ${JSON.stringify(expected)}`);
}

// CPU jiffies: idle is idle + iowait; guest time is not added twice.
check('cpu line', parseCpuStat('cpu  100 0 50 850 0 0 0 0 900 900\ncpu0 1 2 3 4'), {idle: 850, total: 1000});
check('cpu line with iowait', parseCpuStat('cpu 10 0 10 70 10 0 0 0'), {idle: 80, total: 100});
check('cpu line too short', parseCpuStat('cpu 1 2 3'), null);
check('no cpu line', parseCpuStat('intr 1 2 3'), null);
check('no cpu text', parseCpuStat(null), null);

// CPU share from a delta; counters that restart are not a rate.
check('half the time busy', cpuUsage({idle: 800, total: 1000}, {idle: 850, total: 1200}), 75);
check('all idle', cpuUsage({idle: 100, total: 100}, {idle: 200, total: 200}), 0);
check('counter reset', cpuUsage({idle: 100, total: 200}, {idle: 50, total: 150}), null);
check('idle grew more than the total', cpuUsage({idle: 10, total: 100}, {idle: 22, total: 110}), null);
check('no time passed', cpuUsage({idle: 10, total: 100}, {idle: 10, total: 100}), null);
check('first sample', cpuUsage(null, {idle: 10, total: 100}), null);

// Memory: used is total minus available.
const meminfo = 'MemTotal:       16000000 kB\nMemFree:          100000 kB\nMemAvailable:    4000000 kB\n';
check('memory', parseMeminfo(meminfo), {totalKb: 16000000, availableKb: 4000000, usedKb: 12000000, share: 0.75});
check('available over total', parseMeminfo('MemTotal: 100 kB\nMemAvailable: 200 kB'),
    {totalKb: 100, availableKb: 200, usedKb: 0, share: 0});
check('no MemAvailable', parseMeminfo('MemTotal: 100 kB\nMemFree: 50 kB'), null);
check('no memory text', parseMeminfo(undefined), null);

// /proc/net/dev: receive bytes first, transmit bytes after eight receive fields.
const netdev = [
    'Inter-|   Receive                                                |  Transmit',
    ' face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed',
    '    lo: 1000      10    0    0    0     0          0         0    1000      10    0    0    0     0       0          0',
    '  eth0: 2048      20    0    0    0     0          0         0    1024      20    0    0    0     0       0          0',
    'docker0: 4096    30    0    0    0     0          0         0    2048      30    0    0    0     0       0          0',
].join('\n');
const interfaces = parseNetDev(netdev);
check('interfaces', [...interfaces.keys()], ['lo', 'eth0', 'docker0']);
check('eth0 counters', interfaces.get('eth0'), {rx: 2048, tx: 1024});
check('empty net text', parseNetDev(null).size, 0);

// Virtual links would count the same traffic twice.
check('loopback is virtual', isVirtualInterface('lo'), true);
check('docker is virtual', isVirtualInterface('docker0'), true);
check('veth is virtual', isVirtualInterface('veth1a2b'), true);
check('bridge is virtual', isVirtualInterface('br0'), true);
check('bridge with a dash is virtual', isVirtualInterface('br-1a2b'), true);
check('tunnel is virtual', isVirtualInterface('tun0'), true);
check('vlan is virtual', isVirtualInterface('eth0.100'), true);
check('ethernet is not', isVirtualInterface('eth0'), false);
check('wifi is not', isVirtualInterface('wlan0'), false);
check('predictable name is not', isVirtualInterface('enp3s0'), false);

// Network rate between two samples, per interface and skipping virtual ones.
const before = new Map([
    ['eth0', {rx: 1000, tx: 500}],
    ['docker0', {rx: 999, tx: 999}],
]);
const after = new Map([
    ['eth0', {rx: 3048, tx: 1524}],
    ['docker0', {rx: 1999, tx: 1999}],
]);
check('two seconds', networkRate(before, after, 2), {rx: 1024, tx: 512});
const withNew = new Map([...after, ['eth1', {rx: 999999, tx: 999999}]]);
check('an interface that just appeared has no baseline', networkRate(before, withNew, 2), {rx: 1024, tx: 512});
check('an interface that went away is ignored',
    networkRate(new Map([['eth0', {rx: 1, tx: 1}], ['eth1', {rx: 1, tx: 1}]]), new Map([['eth0', {rx: 3, tx: 5}]]), 1),
    {rx: 2, tx: 4});
check('a reset counter is skipped',
    networkRate(new Map([['eth0', {rx: 1000, tx: 500}]]), new Map([['eth0', {rx: 500, tx: 200}]]), 1),
    null);
check('no shared interface', networkRate(new Map([['eth0', {rx: 1, tx: 1}]]), new Map([['eth1', {rx: 2, tx: 2}]]), 1), null);
check('no time between samples', networkRate(before, after, 0), null);

// GPU busy files are whole percentages; the page treats null as unsupported.
check('gpu busy', parseGpuBusy('42\n'), 42);
check('gpu busy rounds', parseGpuBusy('7.6'), 8);
check('gpu busy clamps high', parseGpuBusy('101'), 100);
check('gpu busy clamps low', parseGpuBusy('-4'), 0);
check('gpu busy nonsense', parseGpuBusy('n/a'), null);
check('gpu busy missing', parseGpuBusy(null), null);

// Sizes and rates.
check('no bytes', formatBytes(0), '0 B');
check('bytes', formatBytes(512), '512 B');
check('kibibyte', formatBytes(1024), '1.0 KB');
check('one and a half', formatBytes(1536), '1.5 KB');
check('mebibyte', formatBytes(1024 * 1024), '1.0 MB');
check('gibibyte', formatBytes(1024 ** 3), '1.0 GB');
check('fifteen and a half', formatBytes(15.5 * 1024 ** 3), '15.5 GB');
check('negative bytes', formatBytes(-1), '—');
check('not a number', formatBytes(NaN), '—');
check('a rate', formatRate(1024), '1.0 KB/s');
check('an unknown rate', formatRate(-1), '—');

// The interval stays in the schema's 1..10 seconds.
check('default interval', clampInterval(undefined), 2);
check('short interval', clampInterval(0), 1);
check('long interval', clampInterval(11), 10);
check('interval as is', clampInterval(5), 5);
check('interval rounded', clampInterval(2.4), 2);

// Rates are meaningful only when the clocks agree and the sample is not stale.
check('a normal interval', ratesReliable(2, 2, 2), true);
check('no time at all', ratesReliable(0, 0, 2), false);
check('a backwards clock', ratesReliable(-1, 2, 2), false);
check('the machine slept', ratesReliable(2, 30, 2), false);
check('just inside the gap', ratesReliable(19, 19, 2), true);
check('past the gap', ratesReliable(21, 21, 2), false);
check('a slow interval allows more', ratesReliable(30, 30, 10), true);
check('a nonsense clock', ratesReliable(NaN, 1, 2), false);

// Intel's GPU: the time it did not sleep between two readings of its counter.
check('a counter', parseCounter('4968263\n'), 4968263);
check('not a counter', parseCounter('on'), null);
check('gpu asleep throughout', idleBusy(1000, 3000, 2000), 0);
check('gpu awake a quarter', idleBusy(1000, 2500, 2000), 25);
check('gpu awake throughout', idleBusy(1000, 1000, 2000), 100);
check('gpu counter ahead of the clock', idleBusy(1000, 3100, 2000), 0);
check('gpu counter started over', idleBusy(5000, 10, 2000), null);
check('gpu no time passed', idleBusy(1000, 1000, 0), null);
check('gpu frequency asleep', frequencyBusy(0, 350, 1150), 0);
check('gpu frequency lowest', frequencyBusy(350, 350, 1150), 1);
check('gpu frequency halfway', frequencyBusy(750, 350, 1150), 50);
check('gpu frequency highest', frequencyBusy(1150, 350, 1150), 100);
check('gpu frequency missing', frequencyBusy(null, 350, 1150), null);
check('nvidia-smi', parseNvidiaSmi('37\n'), 37);
check('nvidia-smi, two cards', parseNvidiaSmi('12\n80\n'), 12);
check('nvidia-smi failed', parseNvidiaSmi('NVIDIA-SMI has failed because it could not communicate'), null);

// The processor's temperature and its sensor.
check('temperature', parseTemperature('54000\n'), 54);
check('temperature rounds', parseTemperature('54600'), 55);
check('temperature of a dead sensor', parseTemperature('0'), null);
check('temperature beyond belief', parseTemperature('200000'), null);
check('intel sensor first', pickCpuSensor(['acpitz\n', 'nvme\n', 'coretemp\n']), 2);
check('amd sensor', pickCpuSensor([null, 'k10temp']), 1);
check('firmware sensor last', pickCpuSensor(['acpitz', 'iwlwifi_1']), 0);
check('no processor sensor', pickCpuSensor(['nvme', null]), -1);

// The meter's colour.
check('calm', loadLevel(0.69), 'calm');
check('warm', loadLevel(0.7), 'warm');
check('hot', loadLevel(0.9), 'hot');
check('no level', loadLevel(NaN), 'calm');

// The meter's glide: quick for a nudge, settled for a swing, capped however far it travels.
check('no move', meterDuration(0.4, 0.4), 120);
check('a nudge', meterDuration(0.5, 0.6), 158);
check('a swing down', meterDuration(0.9, 0.1), 424);
check('a full swing', meterDuration(0, 1), 500);
check('past full', meterDuration(0, 2), 500);
check('a nonsense share', meterDuration(NaN, 1), 500);

// The temperature's colour.
check('cool cpu', temperatureLevel(56), 'calm');
check('warm cpu', temperatureLevel(80), 'warm');
check('hot cpu', temperatureLevel(95), 'hot');
check('no temperature', temperatureLevel(NaN), 'calm');

// The network meters scale to the busiest recent sample.
check('no samples', networkPeak([]), 0);
check('the busiest', networkPeak([5, 20, 3]), 20);
check('nonsense samples', networkPeak([NaN, 4, -1]), 4);
check('half the peak', networkLevel(50, 100), 0.5);
check('at the peak', networkLevel(100, 100), 1);
check('past the peak', networkLevel(150, 100), 1);
check('idle', networkLevel(0, 100), 0);
check('no peak yet', networkLevel(10, 0), 0);
check('an unknown rate', networkLevel(NaN, 100), 0);
// The graph's scale never drops under 64 KiB/s: idle chatter stays a flat line, not full-height spikes.
check('idle chatter keeps the floor', networkScale([303, 115, 0]), 64 * 1024);
check('a quiet window keeps the floor', networkScale([]), 64 * 1024);
check('real traffic sets the scale', networkScale([2 * 1024 ** 2, 10]), 2 * 1024 ** 2);
check('idle chatter sits on the floor', networkLevel(303, networkScale([303, 115])) < 0.01, true);
check('used of total', formatBytesOf(4.9 * 1024 ** 3, 15.5 * 1024 ** 3), '4.9 / 15.5 GB');
check('used of total, small', formatBytesOf(512 * 1024 ** 2, 2 * 1024 ** 3), '0.5 / 2.0 GB');
check('used of nonsense', formatBytesOf(1, NaN), '—');

const testFile = Gio.File.new_for_uri(import.meta.url).get_path();
check('asynchronous file read', (await readTextAsync(testFile))?.includes('SPDX-License-Identifier'), true);
check('missing file', await readTextAsync(testFile + '.missing'), null);
const cancelled = new Gio.Cancellable();
cancelled.cancel();
check('cancelled file read', await readTextAsync(testFile, cancelled), null);
const disk = await readDiskAsync('/');
check('how full a disk is', disk.share > 0 && disk.share <= 1, true);
check('the space on a disk', disk.free >= 0 && disk.free < disk.total, true);
check('a disk\'s share is of its total', Math.abs(1 - disk.free / disk.total - disk.share) < 1e-9, true);
check('disk of a missing path', await readDiskAsync(testFile + '.missing'), null);
check('cancelled disk read', await readDiskAsync('/', cancelled), null);

if (failures)
    imports.system.exit(1);
print('systemMonitor: all passed');
