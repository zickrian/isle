// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Cava (https://github.com/karlstav/cava) listens to what the computer plays and prints how loud each band is;
// Isle runs it only while the seekbar's wave is on show and a song plays, and moves the wave with it. Nothing of
// cava is installed or changed: it must be there already. After @ProMaster420's cava code for Isle (#70).

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import {buildConfig, parseFrame} from './cavaCore.js';

/** After cava gave nothing (no sound server it could use), it is not tried again for this long. */
const FAILED_PAUSE_MS = 60 * 1000;

/** The sound servers cava may listen to, in the order tried: a cava built without PipeWire ends at once on it. */
const METHODS = ['pipewire', 'pulse'];

/** Whether cava is installed (in the shell's PATH). */
export function cavaInstalled() {
    return GLib.find_program_in_path('cava') !== null;
}

/** Runs cava while wanted and tells each frame (levels 0..1, see cavaCore.js) to `onFrame`, and `null` when it
 * stops. It tries PipeWire, then PulseAudio; one that gave nothing is not run again for a minute. */
export class CavaSource {
    constructor(onFrame) {
        this._onFrame = onFrame;
        this._process = null;
        this._cancellable = null;
        /** Counts the starts, so that what a stopped cava still says is let go. */
        this._run = 0;
        /** When it last failed (monotonic µs), so a missing sound server isn't asked again and again. */
        this._failedAt = 0;
        /** The sound server that gave frames last (an index into METHODS): tried first the next time. */
        this._works = 0;
    }

    get running() {
        return this._process !== null;
    }

    /** Starts cava, unless it runs already or failed less than a minute ago. */
    start() {
        if (this._process || this._destroyed)
            return;
        if (this._failedAt && GLib.get_monotonic_time() - this._failedAt < FAILED_PAUSE_MS * 1000)
            return;
        this._launch(this._works);
    }

    /** Stops it, and everything it was going to say. */
    stop() {
        this._run++;
        this._cancellable?.cancel();
        this._cancellable = null;
        const process = this._process;
        this._process = null;
        if (process) {
            try {
                process.force_exit();
            } catch {
                // Gone already.
            }
            this._onFrame(null);
        }
    }

    destroy() {
        this._destroyed = true;
        this.stop();
    }

    /** The config file, private to the user, in their runtime folder (memory, gone at logout). */
    _configPath(method) {
        const dir = GLib.build_filenamev([GLib.get_user_runtime_dir(), 'isle']);
        GLib.mkdir_with_parents(dir, 0o700);
        // Named for its contents, so a newer Isle in the same session writes its own.
        const path = GLib.build_filenamev([dir, `cava-1-${method}.conf`]);
        // Written once a session: the same each time.
        if (!GLib.file_test(path, GLib.FileTest.EXISTS)) {
            Gio.File.new_for_path(path).replace_contents(new TextEncoder().encode(buildConfig(method)), null, false,
                Gio.FileCreateFlags.PRIVATE, null);
        }
        return path;
    }

    /** Starts cava on the `attempt`th sound server. */
    _launch(attempt) {
        const method = METHODS[attempt];
        const program = GLib.find_program_in_path('cava');
        if (!program || !method) {
            this._failedAt = GLib.get_monotonic_time();
            return;
        }
        let process;
        try {
            process = Gio.Subprocess.new([program, '-p', this._configPath(method)],
                Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE);
        } catch (e) {
            console.warn(`Isle: could not start cava: ${e.message}`);
            this._failedAt = GLib.get_monotonic_time();
            return;
        }
        this._process = process;
        const cancellable = new Gio.Cancellable();
        this._cancellable = cancellable;
        const run = ++this._run;
        let gotFrame = false;

        const stream = new Gio.DataInputStream({base_stream: process.get_stdout_pipe(), close_base_stream: true});
        const read = () => {
            stream.read_line_async(GLib.PRIORITY_DEFAULT, cancellable, (_stream, result) => {
                let line;
                try {
                    [line] = stream.read_line_finish_utf8(result);
                } catch {
                    // Stopped, or cava went.
                    return;
                }
                if (run !== this._run || line === null)
                    return;
                const frame = parseFrame(line);
                if (frame) {
                    gotFrame = true;
                    this._failedAt = 0;
                    this._works = attempt;
                    this._onFrame(frame);
                }
                read();
            });
        };
        read();

        // It ended by itself: with no frame ever, the next sound server; with some, it is over until wanted again.
        process.wait_async(null, () => {
            if (run !== this._run)
                return;
            this._process = null;
            cancellable.cancel();
            this._cancellable = null;
            this._onFrame(null);
            // The one that worked before gave nothing now: from the first again, next time.
            if (!gotFrame) {
                this._works = 0;
                this._launch(attempt + 1);
            }
        });
    }
}
