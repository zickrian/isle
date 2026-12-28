// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

/** What GNOME Shell picks its stylesheet by: the desktop's light or dark style, Ubuntu's own for the shell (no other
 * shell has it, and its signal is then never sent), and High Contrast. */
const STYLE_SETTINGS = ['color-scheme', 'shell-color-scheme', 'high-contrast'];

/** Whether GNOME Shell draws its own menus light now. Not the same as the desktop's style: GNOME's usual session keeps
 * the shell dark unless light is asked for, Ubuntu's and Classic are light unless dark is, and High Contrast is dark
 * in both. */
export function lightStyle() {
    return !St.Settings.get().high_contrast && Main.getStyleVariant() === 'light';
}

/** Calls `onChange` when GNOME Shell's style may have changed, until the function it returns is called. */
export function watchStyle(onChange) {
    const settings = St.Settings.get();
    const ids = STYLE_SETTINGS.map(name => settings.connect(`notify::${name}`, () => onChange()));
    return () => ids.splice(0).forEach(id => settings.disconnect(id));
}
