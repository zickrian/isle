// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The few places GNOME Shell 46 to 51 differ for Isle, so the rest of the
// code reads the same on all of them.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import St from 'gi://St';

import {PACKAGE_VERSION} from 'resource:///org/gnome/shell/misc/config.js';

import {PopupAnimation} from 'resource:///org/gnome/shell/ui/boxpointer.js';
import {QuickMenuToggle, QuickSettingsItem, QuickSlider, QuickToggle} from 'resource:///org/gnome/shell/ui/quickSettings.js';

import {drawnByStatus} from './barItemRules.js';

const SHELL_MAJOR = parseInt(PACKAGE_VERSION, 10);

/** GNOME 47 and later have an accent colour, which St's stylesheets read as -st-accent-color. */
export const HAS_ACCENT = SHELL_MAJOR >= 47;

/** Vertical box params: GNOME 48 added `orientation`, GNOME 51 dropped `vertical`. */
export const VERTICAL = SHELL_MAJOR >= 48
    ? {orientation: Clutter.Orientation.VERTICAL}
    : {vertical: true};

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
 * lives: before the next frame, once St restyled for the new scale, so what is measured then is right. A new Text
 * Size builds the island anew instead (extension.js). */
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

/** What GNOME's Quick Settings menu holds, as `{items, buttons}`, or null where it is not found (a GNOME that built
 * the menu otherwise, or Quick Settings turned off). `items` are the children of the menu's grid in GNOME's order, each
 * `{actor, kind, visible, hasMenu}` with `kind` 'toggle', 'menu-toggle', 'slider', 'system' (the row of battery and
 * buttons) or 'other' (the layout's placeholder, which is no item). `buttons` are the system row's own buttons,
 * `{actor, role, visible, hasMenu}`, `role` being 'screenshot', 'settings', 'lock', 'power' or 'other'.
 * GNOME 46 to 51 build `menu._grid`, an St.Widget in `menu.box` holding every toggle and slider (private); the items
 * are told apart by the public classes of ui/quickSettings.js, so toggles other extensions add are found too. */
export function quickSettingsItems(menu) {
    const grid = menu?._grid;
    if (!(grid instanceof St.Widget) || !menu.box || grid.get_parent() !== menu.box)
        return null;
    const items = grid.get_children().map(actor => {
        let kind = 'other';
        if (actor instanceof QuickSlider)
            kind = 'slider';
        else if (actor instanceof QuickMenuToggle)
            kind = 'menu-toggle';
        else if (actor instanceof QuickToggle)
            kind = 'toggle';
        else if (actor instanceof QuickSettingsItem && actor.child instanceof St.BoxLayout)
            kind = 'system';
        return {actor, kind, visible: actor.visible, hasMenu: Boolean(actor.menu)};
    });
    const system = items.find(item => item.kind === 'system');
    const buttons = [];
    for (const actor of system?.actor.child.get_children() ?? []) {
        if (!(actor instanceof QuickSettingsItem) || actor instanceof QuickToggle)
            continue;
        buttons.push({actor, role: footerRole(actor), visible: actor.visible, hasMenu: Boolean(actor.menu)});
    }
    return {items, buttons};
}

/** Clicks one of GNOME's quick-settings buttons as a pointer click does: St.Button flips `checked` of a toggle button
 * itself before it emits 'clicked', and the owners of toggles count on one or the other. */
export function clickQuickSettingsItem(actor) {
    if (actor.toggle_mode)
        actor.checked = !actor.checked;
    actor.emit('clicked', 1);
}

/** Opens a toggle's QuickToggleMenu at once, with no easing of its height. GNOME 51 takes `{animate}` (a bare 0 would
 * be read as no params, and animate); GNOME 46 to 50 take a PopupAnimation. */
export function openQuickMenu(menu) {
    return SHELL_MAJOR >= 51 ? menu.open({animate: false}) : menu.open(PopupAnimation.NONE);
}

/** Closes a toggle's QuickToggleMenu at once; see `openQuickMenu`. */
export function closeQuickMenu(menu) {
    return SHELL_MAJOR >= 51 ? menu.close({animate: false}) : menu.close(PopupAnimation.NONE);
}

/** The name GNOME's own menu shows for the item's menu: the toggle's title, else the header its owner gave the menu
 * (`QuickToggleMenu.setHeader`, whose label is private). */
export function quickMenuTitle(actor) {
    return actor.title || actor.menu?._headerTitle?.text || actor.accessible_name || '';
}

/** Which of the system row's buttons `button` is, by what it shows: GNOME names the screenshot, lock and power icons,
 * and the settings button shows the Settings app's own icon. */
function footerRole(button) {
    switch (button.icon_name) {
    case 'screenshooter-symbolic':
        return 'screenshot';
    case 'system-lock-screen-symbolic':
        return 'lock';
    case 'system-shutdown-symbolic':
        return 'power';
    default:
        return button.child instanceof St.Icon && button.child.gicon ? 'settings' : 'other';
    }
}

/** The status icons of GNOME's Quick Settings indicator, in the order the bar shows them, as `{source, indicator}`
 * (an St.Icon and the SystemIndicator actor holding it): Bluetooth, screen recording, night light, airplane mode and the
 * rest. Those SystemStatus draws itself (`drawnByStatus`) are left out; `[]` where `_indicators` is not found. GNOME 46
 * to 51 keep every SystemIndicator's actor as a child of the private `quickSettings._indicators`. */
export function quickSettingsIndicators(quickSettings) {
    const box = quickSettings?._indicators;
    if (!(box instanceof St.BoxLayout))
        return [];
    const own = Object.entries(quickSettings).filter(([name]) => drawnByStatus(name)).map(([, actor]) => actor);
    const found = [];
    for (const indicator of box.get_children()) {
        if (own.includes(indicator))
            continue;
        for (const source of indicator.get_children()) {
            if (source instanceof St.Icon)
                found.push({source, indicator});
        }
    }
    return found;
}

/** Blur my Shell keeps a blur surface per popup surface, stacked once where the popup first was. A Quick Settings menu
 * moved into the island (or back) would keep it stacked above the island and blur its own items: dropping the surfaces
 * under `actor` and rescanning it lets Blur my Shell build them where it is now. Its internals (version 78), looked up
 * defensively: nothing happens without it or where they differ. */
export function reblurMoved(actor) {
    const popup = globalThis.global?.blur_my_shell?._popup;
    if (!popup?.enabled || !(popup.surfaces instanceof Map) ||
        typeof popup.destroy_blur !== 'function' || typeof popup.queue_try_blur !== 'function')
        return;
    try {
        for (const target of [...popup.surfaces.keys()]) {
            if (target === actor || actor.contains(target))
                popup.destroy_blur(target);
        }
        popup.queue_try_blur(actor);
    } catch (e) {
        console.warn(`Isle: could not move Blur my Shell's blur with a menu: ${e.message}`);
    }
}
