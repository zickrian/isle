// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The power profile (Power Saver, Balanced, Performance) GNOME's Quick Settings switches, read from the power
// profiles daemon. Fedora and others ship it under net.hadess.PowerProfiles, newer systems also under UPower's
// name, so both are tried. With neither (a desktop, or no daemon) there is no profile, and nothing to show.

import Gio from 'gi://Gio';

const SERVICES = [
    {name: 'net.hadess.PowerProfiles', path: '/net/hadess/PowerProfiles'},
    {name: 'org.freedesktop.UPower.PowerProfiles', path: '/org/freedesktop/UPower/PowerProfiles'},
];

export class PowerProfile {
    /** `onChanged` is called when the profile, or the daemon's presence, changes. */
    constructor(onChanged) {
        this._onChanged = onChanged;
        this._proxy = null;
        this._ids = [];
        this._cancellable = new Gio.Cancellable();
        this._connect(0);
    }

    /** The active profile's name ("balanced"), or null while there is no daemon. */
    get active() {
        if (!this._proxy?.g_name_owner)
            return null;
        return this._proxy.get_cached_property('ActiveProfile')?.unpack() ?? null;
    }

    _connect(index) {
        if (index >= SERVICES.length)
            return;
        const {name, path} = SERVICES[index];
        Gio.DBusProxy.new_for_bus(Gio.BusType.SYSTEM, Gio.DBusProxyFlags.NONE, null, name, path, name,
            this._cancellable, (_source, result) => {
                let proxy;
                try {
                    proxy = Gio.DBusProxy.new_for_bus_finish(result);
                } catch (e) {
                    // Cancelled by destroy(), or no such daemon: the next name, if any.
                    if (!e.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.CANCELLED))
                        this._connect(index + 1);
                    return;
                }
                // Not running under this name: try the other one, and use this one only if it is the last.
                if (!proxy.g_name_owner && index + 1 < SERVICES.length) {
                    this._connect(index + 1);
                    return;
                }
                this._proxy = proxy;
                this._ids = [
                    proxy.connect('g-properties-changed', () => this._onChanged()),
                    proxy.connect('notify::g-name-owner', () => this._onChanged()),
                ];
                this._onChanged();
            });
    }

    /** Lets go of the proxy and its signals. */
    destroy() {
        this._cancellable.cancel();
        this._ids.forEach(id => this._proxy.disconnect(id));
        this._ids = [];
        this._proxy = null;
        this._onChanged = () => {};
    }
}
