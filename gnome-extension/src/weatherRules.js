// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The Calendar page's weather, as far as it needs no GNOME: which unit, which hours and days, what is stale, which
// icon. src/weather.js reads GWeather and hands plain data to these; tests/extension/weatherRules.test.js tests them.

/** Data this old (ms) is asked for again; the service's timer fires this often. */
export const REFRESH_MS = 30 * 60 * 1000;
/** Data older than this (ms) is not shown: a forecast that old says more of the past than of now. */
export const DROP_MS = 3 * 60 * 60 * 1000;
/** Data older than this (ms) is shown with the time it was fetched. */
export const OLD_MS = 60 * 60 * 1000;

export const HOURLY_SLOTS = 4;
export const DAILY_ROWS = 5;
/** The hour of day whose sky stands for a whole day in the daily rows. */
const NOON_HOUR = 14;

/** Regions where weather is given in Fahrenheit. */
const FAHRENHEIT_REGIONS = ['US', 'BS', 'BZ', 'KY', 'LR', 'PW', 'FM', 'MH'];

/** The unit to show: 'metric' or 'imperial'. `preference` is Isle's weather-unit ('auto', 'metric', 'imperial');
 * 'auto' follows GNOME's own setting (`gweatherUnit`, org.gnome.GWeather4 temperature-unit: 'centigrade',
 * 'fahrenheit', 'kelvin' or 'default'), and for 'default' the region of `locale` ("en_US.UTF-8"). */
export function unitFor(preference, gweatherUnit, locale = '') {
    if (preference === 'metric' || preference === 'imperial')
        return preference;
    if (gweatherUnit === 'fahrenheit')
        return 'imperial';
    if (gweatherUnit === 'centigrade' || gweatherUnit === 'kelvin')
        return 'metric';
    const region = /^[a-z]{2,3}_([A-Z]{2})/.exec(locale)?.[1];
    return FAHRENHEIT_REGIONS.includes(region) ? 'imperial' : 'metric';
}

/** `celsius` in `unit`, not rounded. */
export function convert(celsius, unit) {
    return unit === 'imperial' ? celsius * 9 / 5 + 32 : celsius;
}

/** "27°", "−3°", "0°": a whole number in `unit`, never "-0". */
export function formatTemp(celsius, unit) {
    const value = Math.round(convert(celsius, unit));
    return `${value < 0 ? '−' : ''}${Math.abs(value)}°`;
}

/** Isle's own icon for a GNOME theme weather icon name ("weather-showers-scattered-night-symbolic"). */
const ICONS = [
    ['weather-clear-night', 'isle-weather-clear-night'],
    ['weather-clear', 'isle-weather-clear'],
    ['weather-few-clouds-night', 'isle-weather-few-clouds-night'],
    ['weather-few-clouds', 'isle-weather-few-clouds'],
    ['weather-overcast', 'isle-weather-overcast'],
    ['weather-clouds', 'isle-weather-overcast'],
    ['weather-showers-scattered', 'isle-weather-drizzle'],
    ['weather-showers', 'isle-weather-showers'],
    ['weather-freezing-rain', 'isle-weather-showers'],
    ['weather-hail', 'isle-weather-snow'],
    ['weather-snow', 'isle-weather-snow'],
    ['weather-storm', 'isle-weather-storm'],
    ['weather-fog', 'isle-weather-fog'],
    ['weather-windy', 'isle-weather-windy'],
    ['weather-tornado', 'isle-weather-windy'],
];

/** The bundled icon for a theme icon name; an unknown one is a cloud. */
export function iconFor(name) {
    const base = String(name ?? '').replace(/-symbolic$/, '');
    // Only the clear and few-clouds skies have a night icon of their own; the others' night forms are their day's.
    const match = theme => ICONS.find(([name]) => name === theme)?.[1];
    return match(base) ?? match(base.replace(/-night$/, '')) ?? 'isle-weather-overcast';
}

/** The same icon in its daytime form, for a day's row: a day is not named for its night. */
export function dayIconFor(name) {
    return iconFor(String(name ?? '').replace(/-night(-symbolic)?$/, '$1'));
}

/** "2026-12-6" for a local Date's day. */
function dayKey(date) {
    return `${date.getFullYear()}-${date.getMonth() + 1}-${date.getDate()}`;
}

/** Local midnight of `ms`'s day. */
function startOfDay(ms) {
    const date = new Date(ms);
    return new Date(date.getFullYear(), date.getMonth(), date.getDate());
}

/** The next hours: up to `count` of `forecast` ({time (ms), temp (°C), icon}) from the slot `now` is in, by time.
 * Entries with no time or temperature are left out. */
export function hourlySlots(forecast, now, count = HOURLY_SLOTS) {
    return (forecast ?? [])
        .filter(entry => Number.isFinite(entry?.time) && entry.time > 0 && Number.isFinite(entry.temp))
        // A slot begun half an hour ago is still the current one.
        .filter(entry => entry.time >= now - 30 * 60 * 1000)
        .sort((a, b) => a.time - b.time)
        .slice(0, count);
}

/** The hour a slot begins, as a column heading: "1:00" (twelve-hour clock, no AM/PM: the row is the next hours) or
 * "13:00". `ms` is local time. */
export function hourLabel(ms, twelveHour) {
    const hour = new Date(ms).getHours();
    return twelveHour ? `${hour % 12 || 12}:00` : `${String(hour).padStart(2, '0')}:00`;
}

/** The next `count` days from today, `{date, min, max, icon}` (°C; `date` is local midnight), from `forecast` and
 * the temperature `now` (so today's range holds it). A day's icon is the sky nearest to 14:00, in its daytime form. */
export function dailyForecast(forecast, current, now, count = DAILY_ROWS) {
    const today = startOfDay(now);
    const days = new Map();
    const add = (time, temp, icon) => {
        const key = dayKey(new Date(time));
        const day = days.get(key) ?? {date: startOfDay(time), min: Infinity, max: -Infinity, icon: null, away: Infinity};
        day.min = Math.min(day.min, temp);
        day.max = Math.max(day.max, temp);
        const away = Math.abs(new Date(time).getHours() - NOON_HOUR);
        if (icon && away < day.away) {
            day.away = away;
            day.icon = icon;
        }
        days.set(key, day);
    };
    for (const entry of forecast ?? []) {
        if (Number.isFinite(entry?.time) && entry.time > 0 && Number.isFinite(entry.temp) && entry.time >= today.getTime())
            add(entry.time, entry.temp, entry.icon);
    }
    if (current && Number.isFinite(current.temp))
        add(now, current.temp, days.has(dayKey(today)) ? null : current.icon);
    return [...days.values()]
        .sort((a, b) => a.date - b.date)
        .slice(0, count)
        .map(({date, min, max, icon}) => ({date, min, max, icon: dayIconFor(icon)}));
}

/** How old `data` ({fetchedAt}) is at `now`, in ms; Infinity with none. */
export function ageOf(data, now) {
    return data && Number.isFinite(data.fetchedAt) ? Math.max(0, now - data.fetchedAt) : Infinity;
}

/** Whether `data` is due to be fetched again. */
export function isDue(data, now) {
    return ageOf(data, now) >= REFRESH_MS;
}

/** Whether `data` is too old to show. */
export function isDropped(data, now) {
    return ageOf(data, now) >= DROP_MS;
}

/** What the page draws. `enabled`: Isle's switch; `hasLocation`: GNOME Weather lists a place; `data`:
 * `{name, fetchedAt, current: {temp, apparent, icon, summary}, forecast}` as the service keeps it, or null.
 * `status` is 'off', 'no-location', 'loading' (nothing to show yet, or too old to) or 'ready'. */
export function viewOf({enabled, hasLocation, data}, now) {
    if (!enabled)
        return {status: 'off'};
    if (!hasLocation)
        return {status: 'no-location'};
    if (!data?.current || isDropped(data, now))
        return {status: 'loading'};
    return {
        status: 'ready',
        name: data.name,
        current: data.current,
        hourly: hourlySlots(data.forecast, now),
        daily: dailyForecast(data.forecast, data.current, now),
        // Old but not yet dropped: the page says when it was fetched.
        old: ageOf(data, now) >= OLD_MS ? data.fetchedAt : null,
    };
}
