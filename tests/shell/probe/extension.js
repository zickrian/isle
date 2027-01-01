// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';

// What only a running GNOME Shell can tell of the top bar in the island. Each check logs `ISLE-TEST ok` or `not ok`;
// run.sh reads them.

const ISLE = 'isle@zickrian.github.io';
/** Longer than a level stays in a clock's place (barView.js). */
const LEVEL_OVER_MS = 2000;

const wait = ms => new Promise(resolve => {
    GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
        resolve();
        return GLib.SOURCE_REMOVE;
    });
});

const check = (name, passed) => console.log(`ISLE-TEST ${passed ? 'ok' : 'not ok'} ${name}`);
const isle = () => Main.extensionManager.lookup(ISLE)?.stateObj;

/** Isle's controller once the island is up with the bar in it. */
async function hosted() {
    for (let tries = 0; tries < 40; tries++) {
        const controller = isle()?._controller;
        if (controller?._host && controller._pins)
            return controller;
        await wait(500);
    }
    throw new Error('the bar never came into the island');
}

/** Turns the setting to `mode` and waits for the island to be built anew. */
async function setMode(mode) {
    isle()._settings.set_string('bar-in-island', mode);
    await wait(500);
    if (mode !== 'off')
        await hosted();
    await wait(1500);
}

const bar = () => Main.layoutManager.panelBox;
const reserves = () => Main.layoutManager._trackedActors.find(({actor}) => actor === bar()).affectsStruts;

const CHECKS = {
    async 'a bar whose space another extension freed is given back without it'() {
        // As Hide Top Bar does.
        const free = () => {
            Main.layoutManager.removeChrome(bar());
            Main.layoutManager.addChrome(bar(), {affectsStruts: false, trackFullscreen: true});
        };
        await setMode('off');
        const own = reserves();
        free();
        await setMode('full');
        await setMode('off');
        const before = reserves();
        Main.layoutManager.untrackChrome(bar());
        Main.layoutManager.trackChrome(bar(), {affectsStruts: true, trackFullscreen: true});
        await setMode('full');
        const hostedFree = !reserves();
        // Turned on with the bar already in the island.
        free();
        await setMode('off');
        const during = reserves();
        Main.layoutManager.untrackChrome(bar());
        Main.layoutManager.trackChrome(bar(), {affectsStruts: true, trackFullscreen: true});
        await setMode('full');
        await setMode('off');
        const plain = reserves();
        await setMode('full');
        return own && hostedFree && !before && !during && plain;
    },

    async 'a pinned item is at the same side of the clock in the bar, and back in its place after'() {
        const settings = isle()._settings;
        const {_leftBox: left, _rightBox: right} = Main.panel;
        const item = new PanelMenu.Button(0.5, 'Probe item');
        item.add_child(new St.Label({text: 'probe'}));
        Main.panel.addToStatusArea('isle-probe-item', item, 1, 'right');
        const at = right.get_children().indexOf(item.container);
        await wait(800);
        const unpinned = item.container.get_parent() === right;
        settings.set_strv('pinned-icons', ['panel:isle-probe-item']);
        settings.set_boolean('bar-icons-at-rest', true);
        await wait(1000);
        const start = item.container.get_parent() === left;
        settings.set_value('pinned-sides', new GLib.Variant('a{ss}', {'panel:isle-probe-item': 'end'}));
        await wait(1000);
        const end = item.container.get_parent() === right && right.get_children().indexOf(item.container) === at;
        settings.reset('pinned-sides');
        await wait(1000);
        const again = item.container.get_parent() === left;
        await setMode('off');
        const back = item.container.get_parent() === right && right.get_children().indexOf(item.container) === at;
        settings.reset('pinned-icons');
        settings.reset('bar-icons-at-rest');
        item.destroy();
        await setMode('full');
        return unpinned && start && end && again && back;
    },

    async 'a leave GNOME tells of with the pointer still on the island does not close it'() {
        const controller = isle()._controller;
        const pointer = global.stage.context.get_backend().get_default_seat()
            .create_virtual_device(Clutter.InputDeviceType.POINTER_DEVICE);
        const move = async (x, y) => {
            pointer.notify_absolute_motion(GLib.get_monotonic_time(), x, y);
            await wait(60);
        };
        await move(960, 600);
        await move(960, 12);
        await move(950, 14);
        await wait(1500);
        const open = controller._presentation === 'expanded';
        controller.showBar();
        await wait(1000);
        await move(950, 100);
        // As it does once a tooltip (Astra Monitor's) closes while the pointer crosses it: no enter follows.
        controller._island._setHovered(false);
        await wait(1800);
        const passed = open && controller._presentation === 'expanded' && !controller._barOver;
        await move(960, 900);
        await wait(1500);
        return passed && controller._presentation === 'compact';
    },

    async 'an actor another extension puts behind the bar stays out of the strip'(controller) {
        const {strip} = controller._host;
        const blur = new St.Widget({name: 'foreign-blur', width: 50, height: 10});
        strip.insert_child_at_index(blur, 0);
        await wait(300);
        const passed = !blur.mapped && Main.panel.mapped;
        blur.destroy();
        return passed;
    },

    async 'a timer that ends while a level shows does not come back after it'(controller) {
        const expanded = controller._expanded;
        const ring = expanded._headerRing;
        controller.expand();
        await wait(800);
        ring.visible = true;
        expanded.flashLevel({volume: null, level: 0.5, levelText: '50'}, null);
        await wait(200);
        const away = !ring.mapped;
        ring.visible = false;
        await wait(LEVEL_OVER_MS);
        const passed = away && !ring.mapped && expanded._time.mapped;
        controller.collapse();
        await wait(800);
        return passed;
    },

    async 'the lock screen gets the bar back with nothing of the session on it'() {
        const {activities, dateMenu} = Main.panel.statusArea;
        Main.sessionMode.pushMode('unlock-dialog');
        await wait(1500);
        const back = Main.panel.get_parent() === Main.layoutManager.panelBox;
        const hidden = !activities.container.visible && !dateMenu.container.visible;
        Main.sessionMode.popMode('unlock-dialog');
        await hosted();
        await wait(1500);
        return back && hidden;
    },

    // The last: the bar leaves the island for good.
    async 'a bar another extension takes is left to it'(controller) {
        const other = new St.BoxLayout({name: 'other-panel'});
        Main.layoutManager.uiGroup.add_child(other);
        controller._host.strip.remove_child(Main.panel);
        other.add_child(Main.panel);
        await wait(1500);
        return Main.panel.get_parent() === other && isle().barRefused && !isle()._controller?.hostsBar;
    },
};

export default class Probe {
    enable() {
        this._run().catch(e => check(`${e.message}\n${e.stack}`, false)).finally(() => console.log('ISLE-TEST done'));
    }

    disable() {}

    async _run() {
        await wait(4000);
        Main.overview.hide();
        const controller = await hosted();
        await wait(1500);
        for (const [name, run] of Object.entries(CHECKS))
            check(name, await run(isle()._controller ?? controller));
    }
}
