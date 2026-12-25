// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import GObject from 'gi://GObject';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as Signals from 'resource:///org/gnome/shell/misc/signals.js';

import {afterAnswer, afterDone, afterMessage, afterRefused, afterRequest} from './faceRules.js';

/** Whether `dialog` is GNOME's "Authentication Required" (polkitAgent.js, which doesn't export its class). */
const asksToAuthenticate = dialog => 'actionId' in dialog && '_passwordEntry' in dialog;

/** Follows the face checks in GNOME's "Authentication Required" dialogs. It only listens to the signals the dialog and
 * its polkit session send anyway: it answers, changes and delays nothing, replaces no method, and passes on no more
 * than how the check goes, never what is asked for or by whom. A GNOME that changed under it shows no face, no more.
 *
 * Signals: `changed` with how the check stands ({phase, reason}; see faceRules.js), or null once there is none. */
export class FacePrompts extends Signals.EventEmitter {
    constructor() {
        super();
        this._state = null;
        this._dialog = null;
        this._session = null;
        this._user = null;
        this._entry = null;
        Main.layoutManager.modalDialogGroup.connectObject('child-added', (_group, dialog) => this._meet(dialog), this);
    }

    /** A dialog adds itself before it is made: looked at once it is, ahead of anything its session says. Its answer is
     * listened for from now, though: GNOME, which does so once it is made, closes it as it hears, and with the system's
     * animations off it is gone by the time those after hear. */
    _meet(dialog) {
        if (!GObject.signal_lookup('done', dialog.constructor.$gtype))
            return;
        dialog.connectObject('done', (_dialog, dismissed) => {
            if (dialog === this._dialog)
                this._end(dismissed);
        }, this);
        Promise.resolve().then(() => this._follow(dialog)).catch(logError);
    }

    /** Follows `dialog` if it asks to authenticate, until it is answered or goes. */
    _follow(dialog) {
        if (this._destroyed || !asksToAuthenticate(dialog)) {
            dialog.disconnectObject(this);
            return;
        }
        this._leave();
        this._dialog = dialog;
        dialog.connectObject(
            'notify::state', () => this._listen(),
            'destroy', () => this._end(true),
            this);
        // Its session only starts once it knows the user, often after it is made: heard of as the dialog is, right
        // after it, so ahead of the session's first words.
        this._user = dialog._user ?? null;
        this._user?.connectObject(
            'notify::is-loaded', () => this._listen(),
            'changed', () => this._listen(),
            this);
        // Closed for typing as it is answered, but by Gaze's extension also as it asks to confirm a match: told apart
        // once that message, which may still be on its way here, was heard.
        this._entry = dialog._passwordEntry;
        this._entry.connectObject('notify::reactive', entry => Promise.resolve().then(() => {
            if (entry === this._entry && !entry.reactive)
                this._set(afterAnswer(this._state));
        }).catch(logError), this);
        this._listen();
    }

    /** Listens to the session the dialog has now. */
    _listen() {
        const session = this._dialog?._session ?? null;
        if (session === this._session)
            return;
        this._session?.disconnectObject(this);
        this._session = session;
        session?.connectObject(
            'request', () => this._set(afterRequest(this._state)),
            'show-info', (_session, text) => this._set(afterMessage(this._state, text)),
            'show-error', (_session, text) => this._set(afterMessage(this._state, text)),
            // Heard after the dialog: authorized, it is done and left by now; refused, it has its next session.
            'completed', () => {
                this._set(afterRefused(this._state));
                this._listen();
            },
            this);
    }

    /** The dialog was answered, or dismissed. */
    _end(dismissed) {
        this._leave();
        this._set(afterDone(this._state, dismissed));
        // Told: the next dialog starts afresh.
        this._state = null;
    }

    _leave() {
        for (const source of [this._session, this._user, this._entry, this._dialog])
            source?.disconnectObject(this);
        this._session = this._user = this._entry = this._dialog = null;
    }

    /** Tells of a change; a match waits for what GNOME makes of it. */
    _set(state) {
        if (state === this._state)
            return;
        this._state = state;
        if (state?.phase !== 'matched')
            this.emit('changed', state);
    }

    destroy() {
        this._destroyed = true;
        Main.layoutManager.modalDialogGroup.disconnectObject(this);
        this._leave();
    }
}
