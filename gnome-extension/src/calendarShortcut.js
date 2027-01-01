// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {sendSuperV, watchRecorder} from './shortcutRecorder.js';

/** GNOME's calendar shortcut (Super+V, Super+M) taken for the island, on the page Settings say: it used to fall to
 * GNOME's menu, which never opened for the hidden clock (#50). Given back by `destroy`. */
export class CalendarShortcut {
    /** `onPressed` hears the page to open ('clipboard', 'calendar', or null for the island's usual one). */
    constructor(settings, onPressed) {
        this._settings = settings;
        this._onPressed = onPressed;
        // While Settings waits for a shortcut, Super+V goes to it (GNOME's grab keeps it from the window itself).
        this._recording = false;
        this._unwatchRecorder = watchRecorder(waiting => (this._recording = waiting));
        this._toggle = () => this._onToggle();
        // Another extension's own, put back when Isle stops (GNOME's is the prototype's).
        this._prior = Object.hasOwn(Main.panel, 'toggleCalendar') ? Main.panel.toggleCalendar : null;
        Main.panel.toggleCalendar = this._toggle;
    }

    /** The page it opens: 'clipboard' or 'calendar' (Settings; 'gnome', from before, reads as the calendar), the
     * other one if that page is left out of the island, null with both left out (its usual page), 'none' for off. */
    get page() {
        const setting = this._settings.get_string('super-v');
        if (setting === 'none')
            return 'none';
        const hidden = this._settings.get_strv('hidden-pages');
        const pages = {clipboard: !hidden.includes('shelf'), calendar: !hidden.includes('calendar')};
        const wanted = setting === 'isle' ? 'clipboard' : 'calendar';
        const other = wanted === 'clipboard' ? 'calendar' : 'clipboard';
        return pages[wanted] ? wanted : pages[other] ? other : null;
    }

    _onToggle() {
        if (this._recording) {
            sendSuperV();
            return;
        }
        const {page} = this;
        if (page !== 'none')
            this._onPressed(page);
    }

    /** Undoes Isle's toggleCalendar, unless another extension has set its own since. */
    destroy() {
        this._unwatchRecorder();
        if (Main.panel.toggleCalendar !== this._toggle)
            return;
        if (this._prior)
            Main.panel.toggleCalendar = this._prior;
        else
            delete Main.panel.toggleCalendar;
    }
}
