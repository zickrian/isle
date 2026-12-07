// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import test from 'node:test';
import assert from 'node:assert/strict';

import {
    CLEAR_CELSIUS, HOLD_MS, compactReading, evaluateLimits, hasVitals, isVitals, parseReading, pillReadings,
    readingLabel, slotText,
} from '../../gnome-extension/src/vitalsRules.js';

test('a percentage, a temperature and the other units are read with their kind', () => {
    assert.deepEqual(parseReading('45%'), {value: 45, unit: '%', kind: 'percent'});
    assert.deepEqual(parseReading('55.0°C'), {value: 55, unit: '°C', kind: 'temperature'});
    assert.deepEqual(parseReading('131.2°F'), {value: 131.2, unit: '°F', kind: 'temperature'});
    assert.deepEqual(parseReading('3.50 GHz'), {value: 3.5, unit: 'GHz', kind: 'frequency'});
    assert.deepEqual(parseReading('800 MHz'), {value: 800, unit: 'MHz', kind: 'frequency'});
    assert.deepEqual(parseReading('1.2 MB/s'), {value: 1.2, unit: 'MB/s', kind: 'rate'});
    assert.deepEqual(parseReading('2 GB/s'), {value: 2, unit: 'GB/s', kind: 'rate'});
    assert.deepEqual(parseReading('11.9 V'), {value: 11.9, unit: 'V', kind: 'voltage'});
    assert.deepEqual(parseReading('1200 rpm'), {value: 1200, unit: 'rpm', kind: 'rpm'});
    assert.deepEqual(parseReading('4.2 GB'), {value: 4.2, unit: 'GB', kind: 'other'});
});

test('a decimal comma, grouped thousands and non-breaking spaces are read', () => {
    assert.equal(parseReading('1,5 GB').value, 1.5);
    assert.equal(parseReading('55,5\u00a0°C').value, 55.5);
    assert.equal(parseReading('55,5\u202f°C').unit, '°C');
    assert.equal(parseReading('1,200 RPM').value, 1200);
    assert.equal(parseReading('1.234,5 MB/s').value, 1234.5);
    assert.equal(parseReading('1,234.5 MB/s').value, 1234.5);
    assert.equal(parseReading('\u221212°C').value, -12);
});

test('text with no number has no reading', () => {
    for (const text of ['\u2026', 'N/A', '', null, undefined, 'disabled'])
        assert.equal(parseReading(text), null);
});

test('the pill shows a short number: no space, no decimals from ten up', () => {
    assert.equal(compactReading(parseReading('55.0°C')), '55°C');
    assert.equal(compactReading(parseReading('3.50 GHz')), '3.5GHz');
    assert.equal(compactReading(parseReading('7.26 %')), '7.3%');
    assert.equal(compactReading(null), null);
});

const limits = {percent: 90, temp: 85};
const at = (text, key = 'cpu') => [{key, text}];

test('a value reaching its limit is over, under it is not', () => {
    assert.deepEqual(evaluateLimits(at('89%'), {}, limits, 0).over, []);
    assert.deepEqual(evaluateLimits(at('90%'), {}, limits, 0).over, ['cpu']);
    assert.deepEqual(evaluateLimits(at('86°C', 'temp'), {}, limits, 0).over, ['temp']);
    assert.deepEqual(evaluateLimits(at('84.9°C', 'temp'), {}, limits, 0).over, []);
});

test('kinds with no limit are never over', () => {
    for (const text of ['99 GHz', '5000 rpm', '999 MB/s', '20 V'])
        assert.deepEqual(evaluateLimits(at(text), {}, limits, 0).over, []);
});

test('a temperature in Fahrenheit is compared with the limit in Fahrenheit', () => {
    assert.deepEqual(evaluateLimits(at('184°F', 'temp'), {}, limits, 0).over, []);
    assert.deepEqual(evaluateLimits(at('185°F', 'temp'), {}, limits, 0).over, ['temp']);
});

test('a value stays over while in the margin under its limit', () => {
    const first = evaluateLimits(at('95%'), {}, limits, 0);
    // Past the hold, but only 3 points under: still over (the margin is 5).
    assert.deepEqual(evaluateLimits(at('87%'), first.memory, limits, HOLD_MS + 1).over, ['cpu']);
    assert.deepEqual(evaluateLimits(at('85%'), first.memory, limits, HOLD_MS + 1).over, ['cpu']);
    assert.deepEqual(evaluateLimits(at('84%'), first.memory, limits, HOLD_MS + 1).over, []);
});

test('a value well under its limit is held for ten seconds', () => {
    const first = evaluateLimits(at('95%'), {}, limits, 1000);
    const early = evaluateLimits(at('10%'), first.memory, limits, 1000 + HOLD_MS - 1);
    assert.deepEqual(early.over, ['cpu']);
    // It asks to be looked at when the hold runs out.
    assert.equal(early.next, 1000 + HOLD_MS);
    const late = evaluateLimits(at('10%'), early.memory, limits, 1000 + HOLD_MS);
    assert.deepEqual(late.over, []);
    assert.equal(late.next, null);
    assert.deepEqual(late.memory, {});
});

test('staying at the limit renews the hold', () => {
    const first = evaluateLimits(at('95%'), {}, limits, 0);
    const again = evaluateLimits(at('92%'), first.memory, limits, 8000);
    assert.equal(again.memory.cpu, 8000 + HOLD_MS);
});

test('a temperature clears three degrees under its limit', () => {
    const first = evaluateLimits(at('90°C', 'temp'), {}, limits, 0);
    assert.deepEqual(evaluateLimits(at('83°C', 'temp'), first.memory, limits, HOLD_MS + 1).over, ['temp']);
    assert.deepEqual(evaluateLimits(at(`${85 - CLEAR_CELSIUS - 1}°C`, 'temp'), first.memory, limits, HOLD_MS + 1).over, []);
});

test('a sensor that went away is forgotten', () => {
    const first = evaluateLimits(at('95%'), {}, limits, 0);
    assert.deepEqual(evaluateLimits([], first.memory, limits, 1).memory, {});
    assert.deepEqual(evaluateLimits(at('\u2026'), first.memory, limits, 1).over, []);
});

test('the pill shows by the mode', () => {
    const readings = [{key: 'a', text: '10%'}, {key: 'b', text: '\u2026'}, {key: 'c', text: '95%'}, {key: 'd', text: '70°C'}];
    assert.deepEqual(pillReadings('always', readings, []).map(r => r.key), ['a', 'c']);
    assert.deepEqual(pillReadings('always', readings, [], 3).map(r => r.key), ['a', 'c', 'd']);
    assert.deepEqual(pillReadings('limit', readings, []).map(r => r.key), []);
    assert.deepEqual(pillReadings('limit', readings, ['c', 'd']).map(r => r.key), ['c', 'd']);
    assert.deepEqual(pillReadings('off', readings, ['c']), []);
    assert.deepEqual(pillReadings('nonsense', readings, ['c']), []);
});

test('Vitals is known by its role or its uuid', () => {
    assert.equal(isVitals('vitalsMenu'), true);
    assert.equal(isVitals('x', 'Vitals@CoreCoding.com'), true);
    assert.equal(isVitals('quickSettings'), false);
    assert.equal(hasVitals(['a', 'vitalsMenu']), true);
    assert.equal(hasVitals(['a'], ['Vitals@CoreCoding.com']), true);
    assert.equal(hasVitals(['a'], ['isle@example.org']), false);
});

test('a reading is named by Vitals first, else by its sensor key', () => {
    assert.equal(readingLabel('cpu-usage', 'CPU load'), 'CPU load');
    assert.equal(readingLabel('cpu-usage', '  '), 'Processor');
    assert.equal(readingLabel('cpu-usage'), 'Processor');
    // Vitals gives its items their keys as names: the key's own label shows instead.
    assert.equal(readingLabel('__temperature_avg__', '__temperature_avg__'), readingLabel('__temperature_avg__'));
    assert.notEqual(readingLabel('_memory_usage_', '_memory_usage_'), '_memory_usage_');
    assert.equal(readingLabel('gpu'), 'GPU');
    // A whole key with a label of its own wins over its first part.
    assert.equal(readingLabel('power-profile'), 'Power mode');
    assert.equal(readingLabel('power-draw'), 'Power');
    assert.equal(readingLabel('fan-2'), 'Fan');
    assert.equal(readingLabel('thermal_zone0'), 'Temperature');
    assert.equal(readingLabel('widget-1'), 'Widget');
    assert.equal(readingLabel('__temperature_avg__'), 'Temperature');
    assert.equal(readingLabel('_memory_usage_'), 'Memory');
    assert.equal(readingLabel('_processor_usage_'), 'Processor');
    assert.equal(readingLabel('__network-rx_max__'), 'Download');
    assert.equal(readingLabel('__network-tx_max__'), 'Upload');
    assert.equal(readingLabel('_storage_free_'), 'Storage');
    assert.equal(readingLabel('_battery_'), 'Battery');
    assert.equal(readingLabel('_fan_'), 'Fan');
    assert.equal(readingLabel('_voltage_vdd_'), 'Voltage');
    assert.equal(readingLabel('', null), '');
    assert.equal(readingLabel(undefined), '');
    // A key that is also an Object.prototype name is not looked up on the prototype.
    assert.equal(readingLabel('constructor'), 'Constructor');
});

test('slotText: the widest form of a reading, at least three digits, its unit kept', () => {
    assert.equal(slotText('9.5%'), '888%');
    assert.equal(slotText('62°C'), '888°C');
    assert.equal(slotText('100%'), '888%');
    assert.equal(slotText('1200RPM'), '8888RPM');
    assert.equal(slotText('n/a'), 'n/a');
});
