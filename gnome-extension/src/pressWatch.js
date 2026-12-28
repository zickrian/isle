// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';

import {isPress, windowPressed} from './compat.js';

/** Runs `onPress` with each press, on the shell (what is under it) or on a window (null), until the function it
 * returns is called. It only looks on: the press goes where it was going, and no key is taken from anyone. */
export function watchPresses(onPress) {
    const filter = Clutter.event_add_filter(null, event => {
        if (isPress(event))
            onPress(global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, ...event.get_coords()));
        return Clutter.EVENT_PROPAGATE;
    });
    // A press on a window goes past the shell, but GNOME notes the time on that window, as it does for a key.
    const windows = new Map();
    const watch = window => windows.set(window, window.connect('notify::user-time', () => windowPressed() && onPress(null)));
    global.display.list_all_windows().forEach(watch);
    const created = global.display.connect('window-created', (_display, window) => watch(window));
    return () => {
        Clutter.event_remove_filter(filter);
        global.display.disconnect(created);
        windows.forEach((id, window) => window.disconnect(id));
    };
}
