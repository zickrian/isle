// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import GdkPixbuf from 'gi://GdkPixbuf';
import Gio from 'gi://Gio';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {barStrip, isLight, meanLuminance} from './backdropRules.js';

/** The wallpaper is read this wide (px): enough to tell light from dark behind the bar. */
const READ_WIDTH = 256;

/** Whether the wallpaper behind the top bar is light (`light`), read from its picture file (never the screen) when
 * it, GNOME's light or dark style or the displays change; `onChange` is called when the answer changes. A wallpaper
 * that can't be read (a slideshow, a missing file, a plain colour) counts as dark. */
export class BarBackdrop {
    constructor(onChange) {
        this.light = false;
        this._onChange = onChange;
        this._cancellable = null;
        this._background = new Gio.Settings({schema_id: 'org.gnome.desktop.background'});
        this._interface = new Gio.Settings({schema_id: 'org.gnome.desktop.interface'});
        const read = () => this._read();
        this._ids = [
            [this._background, this._background.connect('changed', read)],
            [this._interface, this._interface.connect('changed::color-scheme', read)],
            [Main.layoutManager, Main.layoutManager.connect('monitors-changed', read)],
        ];
        this._read();
    }

    _read() {
        this._cancellable?.cancel();
        const cancellable = this._cancellable = new Gio.Cancellable();
        const dark = this._interface.get_string('color-scheme') === 'prefer-dark';
        const uri = this._background.get_string(dark ? 'picture-uri-dark' : 'picture-uri');
        const mode = this._background.get_string('picture-options');
        if (!uri || mode === 'none') {
            this._set(false);
            return;
        }
        Gio.File.new_for_uri(uri).read_async(0, cancellable, (file, result) => {
            let stream;
            try {
                stream = file.read_finish(result);
            } catch (_error) {
                if (!cancellable.is_cancelled())
                    this._set(false);
                return;
            }
            GdkPixbuf.Pixbuf.new_from_stream_at_scale_async(stream, READ_WIDTH, -1, true, cancellable, (_source, loaded) => {
                stream.close(null);
                let pixbuf = null;
                try {
                    pixbuf = GdkPixbuf.Pixbuf.new_from_stream_finish(loaded);
                } catch (_error) {
                    // Not a picture GdkPixbuf reads (a slideshow's XML): dark, below.
                }
                if (!cancellable.is_cancelled())
                    this._set(pixbuf ? this._lightIn(pixbuf, mode) : false);
            });
        });
    }

    _lightIn(pixbuf, mode) {
        const monitor = Main.layoutManager.primaryMonitor;
        const image = {width: pixbuf.get_width(), height: pixbuf.get_height(),
            rowstride: pixbuf.get_rowstride(), channels: pixbuf.get_n_channels()};
        const strip = monitor && barStrip(image, monitor, Main.panel.height, mode);
        return strip ? isLight(meanLuminance(pixbuf.get_pixels(), image, strip), this.light) : false;
    }

    _set(light) {
        if (light === this.light)
            return;
        this.light = light;
        this._onChange();
    }

    destroy() {
        this._cancellable?.cancel();
        this._ids.forEach(([source, id]) => source.disconnect(id));
        this._ids = [];
    }
}
