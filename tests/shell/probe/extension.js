// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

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

const CHECKS = {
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
