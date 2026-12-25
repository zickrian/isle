// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// Signing in with the face (Gaze, https://gaze.gundulabs.com), as GNOME's own "Authentication Required" dialog hears
// of it: what its messages mean, and the shapes the face on the island goes through. Nothing here decides anything.

const LOOK = {phase: 'scanning'};
const MATCHED = {phase: 'matched'};
const CONFIRM = {phase: 'confirm'};
const failed = reason => ({phase: 'failed', reason});

/** What pam_gaze says, each message whole: its tokens for GNOME (GAZE_…), and the words it uses with its own extension
 * off. What the island shows is Isle's words, never a message's. */
const MESSAGES = new Map([
    ['GAZE_MSG_LOOK_CAMERA', LOOK],
    ['GAZE_MSG_LOOK_OR_PASSWORD', LOOK],
    ['Please look at the camera', LOOK],
    ['Please look at the camera or enter password', LOOK],
    ['Password incorrect. Please look at the camera', LOOK],
    ['GAZE_MSG_FACE_VERIFIED', MATCHED],
    ['Face Verified.', MATCHED],
    ['GAZE_REQUIRE_CONFIRMATION', CONFIRM],
    ['Face Verified. Press Enter to confirm.', CONFIRM],
    ['GAZE_MSG_FACE_NOT_RECOGNIZED', failed('Face not recognized')],
    ['Face not recognized. Enter your password.', failed('Face not recognized')],
    ['GAZE_MSG_FACE_NOT_DETECTED', failed('No face in view')],
    ['Face not detected. Enter your password.', failed('No face in view')],
    ['GAZE_MSG_FACE_TOO_DARK', failed('Too dark to see your face')],
    ['Too dark for face authentication. Enter your password.', failed('Too dark to see your face')],
    ['GAZE_MSG_FACE_TIMED_OUT', failed('Face check timed out')],
    ['Face authentication timed out. Enter your password.', failed('Face check timed out')],
    ['GAZE_MSG_FACE_UNAVAILABLE', failed('Face check unavailable')],
    ['Face authentication unavailable. Enter your password.', failed('Face check unavailable')],
    ['GAZE_MSG_PASSWORD_REQUIRED', failed('Password needed for this')],
    ["Changing Gaze's settings or faces needs your password.", failed('Password needed for this')],
]);

/** Where a face check stands ({phase, reason}; null for none) after the dialog hears `text`: only one that started by
 * looking can match, wait for a confirmation or fail. */
export function afterMessage(state, text) {
    const said = MESSAGES.get(text?.trim());
    if (!said || (said !== LOOK && !state))
        return state;
    return said;
}

/** Where it stands as the dialog ends: verified only once GNOME authorized it after the face matched. A password typed
 * meanwhile, or Cancel, is no face's doing, and a failure asks for a password no dialog waits for any more. */
export function afterDone(state, dismissed) {
    return !dismissed && (state?.phase === 'matched' || state?.phase === 'confirm') ? {phase: 'verified'} : null;
}

/** Where it stands as the user answers in the dialog: a password takes the place of the look, which Gaze ends without
 * a word; a match is what is being confirmed. */
export function afterAnswer(state) {
    return state?.phase === 'matched' || state?.phase === 'confirm' ? state : null;
}

/** Where it stands as GNOME refuses the attempt, the dialog asking again: nothing but a failure to be read. */
export function afterRefused(state) {
    return state?.phase === 'failed' ? state : null;
}

/** Where it stands as GNOME asks for a password: after a match with no confirmation asked, the face alone won't
 * authorize, so nothing more is said of it. */
export function afterRequest(state) {
    return state?.phase === 'matched' ? null : state;
}

const clamp = t => Math.min(1, Math.max(0, t));
const mix = (a, b, t) => a + (b - a) * t;

/** The face's drawing is made in a box this wide, centred on 0, 0 (CSS px). */
export const FACE_SIZE = 32;
/** How far the face has gone, and the tick starts, as it settles. */
const TICK_AT = 0.4;

/** The frame round the face as it settles from looking (0) to verified (1): half its width, its corners' radius, the
 * straight `leg` at each corner's ends (four corners apart, closing into a circle), how much of the face is left and
 * how much of the tick is drawn. */
export function faceShape(settled) {
    const t = clamp(settled);
    // A little bigger on its way, as if taking a breath.
    const half = mix(12.5, 13, t) + 1.2 * Math.sin(Math.PI * t);
    const closing = clamp(t / 0.6);
    return {
        half,
        radius: mix(7, half, closing),
        leg: mix(2.4, 0, closing),
        features: 1 - clamp(t / TICK_AT),
        check: clamp((t - TICK_AT) / (1 - TICK_AT)),
    };
}

/** When in the look it blinks, and how long that takes, as shares of it. */
const BLINK_AT = 0.5;
const BLINK_SPAN = 0.1;

/** The face `t` (0..1) into its look round, which starts and ends looking ahead: how far it is `turn`ed (-1 left, 1
 * right), how open its `eyes` are, and the frame's `breath` (0 out, 1 in). */
export function lookAt(t) {
    const blink = Math.abs(t - BLINK_AT) < BLINK_SPAN / 2 ? Math.cos(Math.PI * (t - BLINK_AT) / BLINK_SPAN) : 0;
    return {
        turn: Math.sin(2 * Math.PI * t),
        eyes: 1 - 0.85 * blink,
        breath: (1 - Math.cos(4 * Math.PI * t)) / 2,
    };
}

/** How far the light that passes over the face goes from its middle (CSS px), short of the frame. */
const SWEEP = 9;

/** Where that light is (down from the middle), `t` (0..1) into its way down and up again. */
export function sweepAt(t) {
    return -SWEEP * Math.cos(2 * Math.PI * t);
}

const TICK = [[-5.2, 0.4], [-1.6, 4], [5.4, -3.8]];

/** The tick's points with `part` (0..1) of its length drawn. */
export function checkStroke(part) {
    if (part <= 0)
        return [];
    const lengths = TICK.slice(1).map(([x, y], i) => Math.hypot(x - TICK[i][0], y - TICK[i][1]));
    let left = clamp(part) * (lengths[0] + lengths[1]);
    const points = [TICK[0]];
    for (const [i, length] of lengths.entries()) {
        if (left <= 0)
            break;
        const share = Math.min(1, left / length);
        points.push([mix(TICK[i][0], TICK[i + 1][0], share), mix(TICK[i][1], TICK[i + 1][1], share)]);
        left -= length;
    }
    return points;
}
