// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {BMS_UUID, followedLook, legacyLook, panelPipeline, sameLook} from './bmsRules.js';

const ROOT = 'org.gnome.shell.extensions.blur-my-shell';
/** An extension's state, as GNOME numbers it: enabled and running. */
const ACTIVE = 1;
const INITIALIZED = 6;
const ACTIVATING = 8;

// Follows Blur My Shell (Settings → Island → Follow Blur My Shell): while the setting is on and Blur My Shell runs,
// `look` is the blur and colour of the pipeline it gives the top bar, read from its settings and kept current;
// null otherwise, and Isle's own look applies. Blur My Shell turned off or removed while followed turns the setting
// off, so there is no state in between; one only not started yet (at login, Isle first) is waited for.
export class BmsFollow {
    /** `onChange` is called when `look` changes: at most once for however many of its settings changed together. */
    constructor(settings, onChange) {
        this._settings = settings;
        this._onChange = onChange;
        this.look = null;
        this._watch = [];
        this._interface = new Gio.Settings({schema_id: 'org.gnome.desktop.interface'});
        this._ids = [
            [settings, settings.connect('changed::follow-blur-my-shell', () => this._sync())],
            [Main.extensionManager, Main.extensionManager.connect('extension-state-changed',
                (_manager, extension) => extension.uuid === BMS_UUID && this._sync())],
            [this._interface, this._interface.connect('changed::color-scheme', () => this._readLater())],
        ];
        this._sync();
    }

    get _extension() {
        return Main.extensionManager.lookup(BMS_UUID) ?? null;
    }

    /** Whether Blur My Shell is to start in this session still: enabled, and not yet run (at login it may come
     * after Isle, not even looked up yet) nor failed. */
    get _starting() {
        if (this._ran)
            return false;
        const extension = this._extension;
        if (extension)
            return Boolean(extension.enabled) && [INITIALIZED, ACTIVATING].includes(extension.state);
        return global.settings.get_strv('enabled-extensions').includes(BMS_UUID);
    }

    _sync() {
        const wanted = this._settings.get_boolean('follow-blur-my-shell');
        const running = this._extension?.state === ACTIVE;
        if (wanted && running) {
            this._ran = true;
            this._open();
            this._read();
            return;
        }
        this._close();
        // Gone while followed: the setting goes off with it, and the look chosen last is back.
        if (wanted && !running && !this._starting)
            this._settings.set_boolean('follow-blur-my-shell', false);
        this._set(null);
    }

    /** Blur My Shell's settings, from its own folder, or the system's where a distribution's package put them. */
    _open() {
        if (this._root)
            return;
        try {
            const folder = this._extension.dir.get_child('schemas');
            const system = Gio.SettingsSchemaSource.get_default();
            const source = folder.query_exists(null)
                ? Gio.SettingsSchemaSource.new_from_directory(folder.get_path(), system, false) : system;
            const open = id => {
                const schema = source.lookup(id, true);
                return schema ? new Gio.Settings({settings_schema: schema}) : null;
            };
            this._root = open(ROOT);
            this._panel = open(`${ROOT}.panel`);
        } catch (error) {
            console.warn(`Isle: Blur My Shell's settings could not be read: ${error.message}`);
        }
        for (const source of [this._root, this._panel]) {
            if (source)
                this._watch.push([source, source.connect('changed', () => this._readLater())]);
        }
    }

    _close() {
        this._watch.splice(0).forEach(([source, id]) => source.disconnect(id));
        this._root = this._panel = null;
        if (this._later)
            GLib.source_remove(this._later);
        this._later = 0;
    }

    // Blur My Shell writes several keys for one change (a colour, a pipeline): read once, after them all.
    _readLater() {
        if (this._later || !this._root)
            return;
        this._later = GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
            this._later = 0;
            this._read();
            return GLib.SOURCE_REMOVE;
        });
    }

    _read() {
        const plain = settings => Object.fromEntries(settings.settings_schema.list_keys()
            .map(key => [key, settings.get_value(key).recursiveUnpack()]));
        let look;
        try {
            const root = this._root ? plain(this._root) : {};
            const panel = this._panel ? plain(this._panel) : {};
            if (root.pipelines) {
                const dark = this._interface.get_string('color-scheme') === 'prefer-dark';
                const pipeline = root.pipelines[panelPipeline(panel, dark)] ?? root.pipelines.pipeline_default;
                look = followedLook(pipeline?.effects);
            } else {
                look = legacyLook(root, panel);
            }
        } catch (error) {
            console.warn(`Isle: Blur My Shell's look could not be read: ${error.message}`);
            look = followedLook([]);
        }
        this._set(look);
    }

    _set(look) {
        if (sameLook(look, this.look))
            return;
        this.look = look;
        this._onChange();
    }

    destroy() {
        this._close();
        this._ids.splice(0).forEach(([source, id]) => source.disconnect(id));
        this._interface = null;
    }
}
