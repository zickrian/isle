// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Weather for the Calendar page, from GWeather (the library GNOME Weather uses) for the place GNOME Weather lists
// first. GWeather asks the public weather services itself (Met.no, METAR), so this is the one place Isle
// reaches the network for weather: nothing is created, and nothing asked, until `enabled` is set.

import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import GWeather from 'gi://GWeather?version=4.0';

import {REFRESH_MS, isDue, unitFor, viewOf} from './weatherRules.js';

/** GNOME Weather's places, then the shell's weather indicator's (which GNOME Weather keeps in step). */
const LOCATION_SCHEMAS = ['org.gnome.Weather', 'org.gnome.shell.weather'];
const GWEATHER_SCHEMA = 'org.gnome.GWeather4';
/** The services ask who is asking: Met.no requires an application id and a contact. */
const APPLICATION_ID = 'io.github.oreocapybara.isle';
const CONTACT_INFO = 'https://github.com/oreocapybara/isle-oreo';

/** A Gio.Settings for `schema`, or null where it is not installed. */
function settingsFor(schema) {
    const source = Gio.SettingsSchemaSource.get_default();
    return source?.lookup(schema, true) ? new Gio.Settings({schema_id: schema}) : null;
}

/** The temperature unit to show, 'metric' or 'imperial', for Isle's `preference` (see `unitFor`). */
export function temperatureUnit(preference) {
    const gnome = settingsFor(GWEATHER_SCHEMA)?.get_string('temperature-unit') ?? 'default';
    const locale = GLib.getenv('LC_ALL') || GLib.getenv('LC_MEASUREMENT') || GLib.getenv('LANG') || '';
    return unitFor(preference, gnome, locale);
}

/** The sky as words ("Clear sky", "Overcast"); GWeather gives "-" when it has none. */
function skyText(info) {
    const sky = info.get_sky();
    return sky && sky !== '-' ? sky : '';
}

/** The first of GNOME Weather's places (then the shell's) that GWeather can read, or null. */
function firstLocation() {
    const world = GWeather.Location.get_world();
    for (const schema of LOCATION_SCHEMAS) {
        const settings = settingsFor(schema);
        if (!settings?.settings_schema.has_key('locations'))
            continue;
        for (const serialized of settings.get_value('locations').deepUnpack()) {
            const location = world?.deserialize(serialized);
            if (location)
                return location;
        }
    }
    return null;
}

/** Signals: `changed`, once the weather shown (or whether there is any) is not what it was. */
export const WeatherService = GObject.registerClass({
    Signals: {'changed': {}},
}, class WeatherService extends GObject.Object {
    _init() {
        super._init();
        this._enabled = false;
        this._info = null;
        this._updated = 0;
        this._timer = 0;
        /** The settings that list places, watched while enabled. */
        this._watched = [];
        /** `{name, fetchedAt, current, forecast}` of the last answer, or null. */
        this._data = null;
        this._hasLocation = false;
    }

    /** Whether the weather is asked for: only then is anything made, or sent. */
    get enabled() {
        return this._enabled;
    }

    set enabled(enabled) {
        if (enabled === this._enabled)
            return;
        this._enabled = enabled;
        if (enabled)
            this._start();
        else
            this._stop();
        this.emit('changed');
    }

    /** What the page draws now (see `viewOf`). */
    get view() {
        return viewOf({enabled: this._enabled, hasLocation: this._hasLocation, data: this._data}, Date.now());
    }

    /** Asks again if the data is older than the refresh interval (the page opening calls it). */
    refreshIfDue() {
        if (this._enabled && this._info && isDue(this._data, Date.now()))
            this._refresh();
    }

    /** Lets go of every timer, signal and request. */
    destroy() {
        this._enabled = false;
        this._stop();
    }

    _start() {
        for (const schema of LOCATION_SCHEMAS) {
            const settings = settingsFor(schema);
            if (settings?.settings_schema.has_key('locations'))
                this._watched.push([settings, settings.connect('changed::locations', () => this._locate())]);
        }
        this._timer = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, REFRESH_MS / 1000, () => {
            this._refresh();
            return GLib.SOURCE_CONTINUE;
        });
        this._locate();
    }

    _stop() {
        if (this._timer)
            GLib.source_remove(this._timer);
        this._timer = 0;
        for (const [settings, id] of this._watched)
            settings.disconnect(id);
        this._watched = [];
        this._dropInfo();
        this._data = null;
        this._hasLocation = false;
    }

    _dropInfo() {
        if (this._info && this._updated)
            this._info.disconnect(this._updated);
        this._info = null;
        this._updated = 0;
    }

    /** Takes the place GNOME Weather lists first; another one (or none) drops what was known. */
    _locate() {
        const location = firstLocation();
        const same = location && this._info?.get_location().equal(location);
        if (same)
            return;
        this._dropInfo();
        this._data = null;
        this._hasLocation = Boolean(location);
        if (location) {
            const info = this._info = new GWeather.Info({
                location,
                application_id: APPLICATION_ID,
                contact_info: CONTACT_INFO,
                // As GNOME Shell asks: met.no forecasts everywhere. NWS (weather.gov) answers 404 outside the US, and
                // its failure leaves the forecast list empty, so the hourly card never showed there.
                enabled_providers: GWeather.Provider.METAR | GWeather.Provider.MET_NO,
            });
            this._updated = info.connect('updated', () => this._read(info));
            this._refresh();
        }
        this.emit('changed');
    }

    _refresh() {
        try {
            this._info?.update();
        } catch (e) {
            console.warn(`Isle: could not ask for the weather: ${e.message}`);
        }
    }

    /** Keeps `info`'s answer as plain data. An answer with no temperature (offline) leaves what was kept. */
    _read(info) {
        if (info !== this._info)
            return;
        const celsius = GWeather.TemperatureUnit.CENTIGRADE;
        const [hasTemp, temp] = info.get_value_temp(celsius);
        if (!hasTemp)
            return;
        const [hasApparent, apparent] = info.get_value_apparent(celsius);
        const forecast = [];
        for (const entry of info.get_forecast_list()) {
            const [hasTime, time] = entry.get_value_update();
            const [hasEntryTemp, entryTemp] = entry.get_value_temp(celsius);
            if (hasTime && hasEntryTemp)
                forecast.push({time: time * 1000, temp: entryTemp, icon: entry.get_symbolic_icon_name()});
        }
        const location = info.get_location();
        this._data = {
            name: location.get_city_name() || location.get_name(),
            fetchedAt: Date.now(),
            current: {temp, apparent: hasApparent ? apparent : null, icon: info.get_symbolic_icon_name(),
                summary: info.get_conditions() !== '-' ? info.get_conditions() : skyText(info)},
            forecast,
        };
        this.emit('changed');
    }
});
