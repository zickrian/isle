// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The Calendar page's weather rules, which need no GNOME: `node --test "tests/extension/*.test.js"`.

import assert from 'node:assert/strict';
import {test} from 'node:test';

import {DROP_MS, REFRESH_MS, dailyForecast, dayIconFor, formatTemp, hourLabel, hourlySlots, iconFor, isDropped, isDue,
    unitFor, viewOf} from '../../gnome-extension/src/weatherRules.js';

const HOUR = 60 * 60 * 1000;
const at = (day, hours, minutes = 0) => new Date(2026, 11, day, hours, minutes).getTime();
const entry = (time, temp, icon = 'weather-clear-symbolic') => ({time, temp, icon});

test('the unit follows the preference, then GNOME\'s setting, then the region', () => {
    assert.equal(unitFor('imperial', 'centigrade', 'de_DE.UTF-8'), 'imperial');
    assert.equal(unitFor('metric', 'fahrenheit', 'en_US.UTF-8'), 'metric');
    assert.equal(unitFor('auto', 'fahrenheit', 'de_DE.UTF-8'), 'imperial');
    assert.equal(unitFor('auto', 'centigrade', 'en_US.UTF-8'), 'metric');
    assert.equal(unitFor('auto', 'default', 'en_US.UTF-8'), 'imperial');
    assert.equal(unitFor('auto', 'default', 'en_GB.UTF-8'), 'metric');
    assert.equal(unitFor('auto', 'default', ''), 'metric');
});

test('temperatures are converted and rounded without a "-0"', () => {
    assert.equal(formatTemp(27.4, 'metric'), '27°');
    assert.equal(formatTemp(0, 'imperial'), '32°');
    assert.equal(formatTemp(100, 'imperial'), '212°');
    assert.equal(formatTemp(-0.3, 'metric'), '0°');
    assert.equal(formatTemp(-3.2, 'metric'), '−3°');
    assert.equal(formatTemp(-20, 'imperial'), '−4°');
});

test('theme icons map to Isle\'s own, unknown ones to a cloud', () => {
    assert.equal(iconFor('weather-clear-night-symbolic'), 'isle-weather-clear-night');
    assert.equal(iconFor('weather-clear'), 'isle-weather-clear');
    assert.equal(iconFor('weather-showers-scattered-night-symbolic'), 'isle-weather-drizzle');
    assert.equal(iconFor('weather-storm'), 'isle-weather-storm');
    assert.equal(iconFor('something-else'), 'isle-weather-overcast');
    assert.equal(iconFor(null), 'isle-weather-overcast');
    assert.equal(dayIconFor('weather-few-clouds-night-symbolic'), 'isle-weather-few-clouds');
});

test('an hour is headed "1:00" on a twelve-hour clock and "13:00" on a 24-hour one', () => {
    assert.equal(hourLabel(at(6, 13), true), '1:00');
    assert.equal(hourLabel(at(6, 0), true), '12:00');
    assert.equal(hourLabel(at(6, 13), false), '13:00');
    assert.equal(hourLabel(at(6, 5), false), '05:00');
});

test('the hourly strip holds the next five slots, in order', () => {
    const forecast = [at(6, 16), at(6, 12), at(6, 10), at(6, 11), at(6, 13), at(6, 14), at(6, 15), at(6, 17)]
        .map((time, i) => entry(time, 20 + i));
    const slots = hourlySlots(forecast, at(6, 12, 20));
    // 12:00 began 20 minutes ago: still the current slot; 10:00 and 11:00 are gone.
    assert.deepEqual(slots.map(slot => slot.time), [12, 13, 14, 15, 16].map(hour => at(6, hour)));
    assert.equal(hourlySlots(forecast, at(6, 12, 20), 2).length, 2);
});

test('the hourly strip skips entries with no time or temperature', () => {
    const slots = hourlySlots([entry(0, 20), entry(at(6, 13), NaN), entry(at(6, 14), 21), null], at(6, 12));
    assert.deepEqual(slots.map(slot => slot.temp), [21]);
    assert.deepEqual(hourlySlots(null, at(6, 12)), []);
});

test('days group by local date, with the lowest and highest temperature of each', () => {
    const forecast = [
        entry(at(6, 15), 28, 'weather-few-clouds-symbolic'), entry(at(6, 20), 24, 'weather-clear-night-symbolic'),
        entry(at(7, 3), 22, 'weather-clear-night-symbolic'), entry(at(7, 14), 31, 'weather-showers-symbolic'),
        entry(at(7, 23), 25), entry(at(8, 9), 26),
    ];
    const days = dailyForecast(forecast, entry(at(6, 12, 30), 30), at(6, 12, 30));
    assert.equal(days.length, 3);
    assert.deepEqual(days.map(day => [day.date.getDate(), day.min, day.max]), [[6, 24, 30], [7, 22, 31], [8, 26, 26]]);
    // The sky nearest to 14:00, in its daytime form.
    assert.equal(days[0].icon, 'isle-weather-few-clouds');
    assert.equal(days[1].icon, 'isle-weather-showers');
});

test('at most five days are given, from today', () => {
    const forecast = [...Array(9).keys()].map(i => entry(at(6 + i, 14), 20 + i));
    const days = dailyForecast(forecast, entry(at(6, 9), 19), at(6, 9));
    assert.deepEqual(days.map(day => day.date.getDate()), [6, 7, 8, 9, 10]);
    // Yesterday's entries are not today's.
    assert.equal(dailyForecast([entry(at(5, 14), 40)], null, at(6, 9)).length, 0);
});

test('the current reading stands for today when the forecast has nothing left of it', () => {
    const days = dailyForecast([entry(at(7, 14), 20)], entry(at(6, 23), 15, 'weather-clear-night-symbolic'), at(6, 23));
    assert.deepEqual(days.map(day => [day.date.getDate(), day.min, day.max, day.icon]),
        [[6, 15, 15, 'isle-weather-clear'], [7, 20, 20, 'isle-weather-clear']]);
});

test('data is due after 30 minutes and dropped after three hours', () => {
    const data = {fetchedAt: 1000000};
    assert.equal(isDue(null, 5), true);
    assert.equal(isDue(data, data.fetchedAt + REFRESH_MS - 1), false);
    assert.equal(isDue(data, data.fetchedAt + REFRESH_MS), true);
    assert.equal(isDropped(data, data.fetchedAt + DROP_MS - 1), false);
    assert.equal(isDropped(data, data.fetchedAt + DROP_MS), true);
});

test('the view says why there is no weather', () => {
    const now = at(6, 12);
    const data = {name: 'Davao', fetchedAt: now - HOUR / 2, current: {temp: 27, apparent: 30, icon: 'weather-clear', summary: 'Clear'},
        forecast: [entry(at(6, 13), 28)]};
    assert.equal(viewOf({enabled: false, hasLocation: true, data}, now).status, 'off');
    assert.equal(viewOf({enabled: true, hasLocation: false, data}, now).status, 'no-location');
    assert.equal(viewOf({enabled: true, hasLocation: true, data: null}, now).status, 'loading');
    assert.equal(viewOf({enabled: true, hasLocation: true, data: {...data, fetchedAt: now - DROP_MS}}, now).status, 'loading');
    const view = viewOf({enabled: true, hasLocation: true, data}, now);
    assert.equal(view.status, 'ready');
    assert.equal(view.name, 'Davao');
    assert.equal(view.hourly.length, 1);
    assert.equal(view.daily.length, 1);
    assert.equal(view.old, null);
    // An hour old: still shown, with when it was fetched.
    assert.equal(viewOf({enabled: true, hasLocation: true, data: {...data, fetchedAt: now - 2 * HOUR}}, now).old, now - 2 * HOUR);
});
