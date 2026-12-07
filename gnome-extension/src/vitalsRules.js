// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// What the island makes of the values the Vitals extension shows in the bar, needing nothing of GNOME so tests run it
// anywhere (tests/). Vitals gives only text ("45%", "55.0°C", "3.50 GHz", "1,2 MB/s"), so the value and its unit are
// read back from it; which of them is over a limit is decided here, with a hold so a value does not flicker.

/** The role Vitals adds its button to the bar's status area under. */
export const VITALS_ROLE = 'vitalsMenu';

/** How long a value stays over its limit after it was last at it, in ms, and how far under the limit it has to fall to
 * clear: percent points, and degrees Celsius. */
export const HOLD_MS = 10000;
export const CLEAR_PERCENT = 5;
export const CLEAR_CELSIUS = 3;

/** Whether the item with status area role `id` (or extension `uuid`, when known) is Vitals. */
export function isVitals(id, uuid = '') {
    return id === VITALS_ROLE || /vitals/i.test(uuid ?? '');
}

/** The number in `text` with its decimal separator made a point, or NaN. A lone comma is the decimal one, except in
 * "1,200" (three digits after it) for a unit that has no fractions, which are thousands. */
function readNumber(text, grouped) {
    let digits = text;
    if (digits.includes('.') && digits.includes(','))
        digits = digits.lastIndexOf('.') > digits.lastIndexOf(',') ? digits.replaceAll(',', '') : digits.replaceAll('.', '').replace(',', '.');
    else if (/^\d{1,3}(,\d{3})+$/.test(digits) && grouped)
        digits = digits.replaceAll(',', '');
    else
        digits = digits.replace(',', '.');
    return Number(digits);
}

/** What kind of reading `unit` is: 'percent', 'temperature', 'frequency', 'rate', 'voltage', 'rpm', 'power' or 'other'. */
function kindOf(unit) {
    if (unit === '%')
        return 'percent';
    if (/^°?\s?[CF]$|^℃$|^℉$/.test(unit))
        return 'temperature';
    if (/^[kKMGT]?Hz$/.test(unit))
        return 'frequency';
    if (/\/s$/i.test(unit))
        return 'rate';
    if (/^m?V$/.test(unit))
        return 'voltage';
    if (/^rpm$/i.test(unit))
        return 'rpm';
    if (/^[mkM]?W$/.test(unit))
        return 'power';
    return 'other';
}

/** `{value, unit, kind}` of a Vitals label's `text`, or null when it holds no number (its "…" before the first
 * reading, "N/A", a sensor that went away). Non-breaking and thin spaces are plain spaces; a minus sign may be the
 * typographic one. `unit` is as shown, a temperature's `°C` or `°F` included. */
export function parseReading(text) {
    const clean = String(text ?? '').replace(/[\u00a0\u202f\u2009]/g, ' ').replace('\u2212', '-').trim();
    const match = /^([-+]?\d[\d.,]*)\s*(.*)$/.exec(clean);
    if (!match)
        return null;
    const unit = match[2].trim();
    const value = readNumber(match[1], /^rpm$/i.test(unit));
    if (!Number.isFinite(value))
        return null;
    return {value, unit, kind: kindOf(unit)};
}

/** A reading as the pill shows it, short: no space before the unit, and no decimals from ten up ("3.50 GHz" is
 * "3.5GHz", "55.0°C" is "55°C"). Null for a reading with no number. */
export function compactReading(reading) {
    if (!reading)
        return null;
    const rounded = Math.abs(reading.value) >= 10 ? Math.round(reading.value) : Math.round(reading.value * 10) / 10;
    return `${rounded}${reading.unit}`;
}

/** The widest form of a reading like `value` ("9.5%", "62°C"): its number as 8s, at least three digits, unit kept. */
export function slotText(value) {
    return value.replace(/\d+(?:\.\d+)?/, number => '8'.repeat(Math.max(3, number.replace('.', '').length)));
}

/** The limit for a `reading` of the kinds that have one, in the unit it is shown in: percent as given, temperature
 * given in Celsius and converted when Vitals shows Fahrenheit. Null for a kind with no limit. */
function limitFor(reading, limits) {
    if (reading.kind === 'percent')
        return {limit: limits.percent, clear: CLEAR_PERCENT};
    if (reading.kind === 'temperature') {
        const fahrenheit = /F|℉/.test(reading.unit);
        return fahrenheit ?
            {limit: limits.temp * 9 / 5 + 32, clear: CLEAR_CELSIUS * 9 / 5} :
            {limit: limits.temp, clear: CLEAR_CELSIUS};
    }
    return null;
}

/** Which readings are over their limits now, and what to remember for next time. `readings` is `[{key, text}]`,
 * `memory` what this returned before (`{key: holdUntil}`, empty at first), `limits` `{percent, temp}` (the
 * temperature in Celsius), `now` in ms. A value at or over its limit is over, and stays over until it is under the
 * limit by the clearing margin and the hold since it was last at the limit has run out. Returns `{over, memory,
 * next}`: the keys over, the memory to pass in next time, and when to look again (ms, or null when nothing waits on
 * the hold). */
export function evaluateLimits(readings, memory, limits, now) {
    const over = [];
    const kept = {};
    let next = null;
    for (const {key, text} of readings) {
        const reading = parseReading(text);
        const rule = reading ? limitFor(reading, limits) : null;
        if (!rule)
            continue;
        if (reading.value >= rule.limit) {
            kept[key] = now + HOLD_MS;
        } else if (key in memory && (reading.value >= rule.limit - rule.clear || now < memory[key])) {
            kept[key] = memory[key];
            if (reading.value < rule.limit - rule.clear)
                next = next === null ? memory[key] : Math.min(next, memory[key]);
        } else {
            continue;
        }
        over.push(key);
    }
    return {over, memory: kept, next};
}

/** The values the pill shows, as `[{key, text}]` from `readings` (the same, in Vitals' order). 'always' shows the first
 * `count` that have a number; 'limit' the first `count` over a limit (`over`, their keys); anything else none. */
export function pillReadings(mode, readings, over, count = 2) {
    const numbered = readings.filter(({text}) => parseReading(text));
    if (mode === 'always')
        return numbered.slice(0, count);
    if (mode === 'limit')
        return numbered.filter(({key}) => over.includes(key)).slice(0, count);
    return [];
}

/** Whether Vitals is installed and on, as Settings can tell without the shell: its item is among the bar's items
 * (`ids`, their roles, as the extension lists them) or its uuid is among the enabled extensions (`enabled`). */
export function hasVitals(ids, enabled = []) {
    return ids.some(id => isVitals(id)) || enabled.some(uuid => isVitals('', uuid));
}

/** Vitals' own names for its sensor keys (a key may hold a sub-sensor after a separator, "temperature-2"). */
const KEY_LABELS = {
    cpu: 'Processor',
    memory: 'Memory',
    swap: 'Swap',
    temperature: 'Temperature',
    thermal: 'Temperature',
    battery: 'Battery',
    network: 'Network',
    storage: 'Storage',
    disk: 'Storage',
    gpu: 'GPU',
    system: 'System',
    fan: 'Fan',
    voltage: 'Voltage',
    power: 'Power',
    'power-profile': 'Power mode',
    'network-rx': 'Download',
    'network-tx': 'Upload',
    processor: 'Processor',
};

/** The name a Vitals reading shows in a list: `accessibleName` (the name its menu item gives, when Vitals set one),
 * else its sensor key's own name, without the underscores Vitals wraps keys in ("cpu-usage" is "Processor",
 * "__network-rx_max__" is "Download", "gpu" is "GPU", "fan-2" is "Fan"). */
export function readingLabel(key, accessibleName = '') {
    const given = String(accessibleName ?? '').trim();
    // Vitals names its items by their keys ("__temperature_avg__"): not a name to show.
    if (given && !given.startsWith('_') && given !== key)
        return given;
    // Vitals' keys are wrapped in underscores ("__temperature_avg__"), and may end in a statistic (_avg, _max).
    const name = String(key ?? '').replace(/^_+|_+$/g, '');
    if (Object.hasOwn(KEY_LABELS, name))
        return KEY_LABELS[name];
    const base = name.split(/[-_]/)[0];
    if (!base)
        return name;
    const twoParts = name.split(/[-_]/).slice(0, 2).join('-');
    if (Object.hasOwn(KEY_LABELS, twoParts))
        return KEY_LABELS[twoParts];
    if (Object.hasOwn(KEY_LABELS, base))
        return KEY_LABELS[base];
    return base[0].toUpperCase() + base.slice(1);
}
