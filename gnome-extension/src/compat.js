// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import St from 'gi://St';

import {PACKAGE_VERSION} from 'resource:///org/gnome/shell/misc/config.js';

const SHELL_MAJOR = parseInt(PACKAGE_VERSION, 10);

/** GNOME 47 and later have an accent colour, which St's stylesheets read as -st-accent-color. */
export const HAS_ACCENT = SHELL_MAJOR >= 47;

/** Vertical box params: GNOME 48 added `orientation`, GNOME 51 dropped `vertical`. */
export const VERTICAL = SHELL_MAJOR >= 48
    ? {orientation: Clutter.Orientation.VERTICAL}
    : {vertical: true};

/** GNOME 47 moved the pointer tracker from the display to the backend. */
export function cursorTracker() {
    return global.backend.get_cursor_tracker?.() ?? Meta.CursorTracker.get_for_display(global.display);
}

/** Clutter's backend; GNOME 51 only reaches it through the stage's context. */
export function clutterBackend() {
    return Clutter.get_default_backend
        ? Clutter.get_default_backend()
        : global.stage.context.get_backend();
}

/** How soon a second click makes a double click, in ms, as GNOME's mouse settings say: what Clutter's settings read,
 * which GNOME 51 no longer offers to extensions. */
export function doubleClickTime() {
    return new Gio.Settings({schema_id: 'org.gnome.desktop.peripherals.mouse'}).get_int('double-click');
}

/** Whether `grab` (from `Main.pushModal`) holds the keyboard; GNOME 50 dropped `get_seat_state`. */
export function grabsKeyboard(grab) {
    if (grab.get_seat_state)
        return Boolean(grab.get_seat_state() & Clutter.GrabState.KEYBOARD);
    return !grab.is_revoked();
}

/** Maximizes `window`; GNOME 49 dropped the flags (its `Meta.MaximizeFlags` is still there, so test the version). */
export function maximize(window) {
    return SHELL_MAJOR >= 49 ? window.maximize() : window.maximize(Meta.MaximizeFlags.BOTH);
}

/** Unmaximizes `window`; see `maximize`. */
export function unmaximize(window) {
    return SHELL_MAJOR >= 49 ? window.unmaximize() : window.unmaximize(Meta.MaximizeFlags.BOTH);
}

/** Stops a window that covers a whole display going straight to the screen (scanout or X11 unredirection)
 * past what is drawn over it; `false` allows it again. Counted, so keep calls paired; GNOME 48 moved it. */
export function inhibitScanout(inhibit) {
    if (SHELL_MAJOR >= 48) {
        if (inhibit)
            global.compositor.disable_unredirect();
        else
            global.compositor.enable_unredirect();
    } else if (inhibit) {
        Meta.disable_unredirect_for_display(global.display);
    } else {
        Meta.enable_unredirect_for_display(global.display);
    }
}

/** The actor `event` is for: the stage says where it can, as `Clutter.Event.get_source` is going from Clutter. */
export function eventActor(event) {
    return global.stage.get_event_actor?.(event) ?? event.get_source?.() ?? null;
}

/** Whether the shell runs on Wayland; GNOME 50 dropped X11 and the check. */
export function isWayland() {
    return Meta.is_wayland_compositor?.() ?? true;
}

/** Whether `event` is a press, of a button or a finger. */
export function isPress(event) {
    return [Clutter.EventType.BUTTON_PRESS, Clutter.EventType.TOUCH_BEGIN].includes(event?.type());
}

/** Whether a window's `user-time` changes now for a press on it, not a key. On X11 (up to GNOME 49) the window in front
 * takes its presses itself and only tells their time: a button still held says it was one. */
export function windowPressed() {
    const event = Clutter.get_current_event();
    if (event || isWayland())
        return isPress(event);
    return Boolean(global.get_pointer()[2] & (Clutter.ModifierType.BUTTON1_MASK | Clutter.ModifierType.BUTTON2_MASK |
        Clutter.ModifierType.BUTTON3_MASK));
}

/** The stage's theme context, looked up once: the stage is the shell's for its whole life, and finding the context
 * costs ten times reading its scale, which the island does several times a frame as it moves. */
let stageTheme = null;
const themeContext = () => (stageTheme ??= St.ThemeContext.get_for_stage(global.stage));

/** GNOME's Text Size as the island takes it (textSize.js): 1 at the usual size. */
let zoom = 1;

/** Sets the zoom textSize.js found, before anything is built at it. */
export function setZoom(value) {
    zoom = value;
}

/** Stage pixels per logical pixel of the display, as windows and GTK count them: 2 on a 200% display GNOME 46 to 49
 * lay out in physical pixels, else 1. Text Size has no part in it. */
export function displayScale() {
    return themeContext().scale_factor;
}

/** Stage pixels per CSS pixel: the display's scale, times Text Size's zoom. St scales what CSS sizes (Isle's
 * stylesheet, or its copy at the zoom), never what code sets: that takes `px`, and an icon's `icon_size` `iconSize`. */
export function uiScale() {
    return displayScale() * zoom;
}

/** `n` CSS pixels in stage pixels, for a size, place or distance set from code (never an icon's `icon_size`). */
export function px(n) {
    return n * uiScale();
}

/** An icon `n` CSS pixels big as `icon_size`, which St itself multiplies by the display's scale. */
export function iconSize(n) {
    return Math.round(n * zoom);
}

/** `n` CSS pixels as a length for a style set from code, at the zoom as the stylesheet is. */
export function cssLength(n) {
    return `${n * zoom}px`;
}

/** Calls `apply(uiScale())` now (unless `now` is false) and whenever the display's scale changes, while `actor`
 * lives: before the next frame, once St restyled for the new scale, so what is measured then is right. */
export function onUiScale(actor, apply, {now = true} = {}) {
    const context = themeContext();
    if (now)
        apply(uiScale());
    const laters = global.compositor.get_laters();
    let later = 0;
    const id = context.connect('notify::scale-factor', () => {
        later ||= laters.add(Meta.LaterType.BEFORE_REDRAW, () => {
            later = 0;
            apply(uiScale());
            return false;
        });
    });
    actor.connect('destroy', () => {
        context.disconnect(id);
        if (later)
            laters.remove(later);
    });
}
