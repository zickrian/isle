// SPDX-License-Identifier: GPL-3.0-or-later

import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';

const source = readFileSync(new URL('../../gnome-extension/src/pages/notifications.js', import.meta.url), 'utf8');

test('the Notifications list is never resized from inside a layout (#158)', () => {
    // `notify::height`, `::width`, `::allocation` and `::mapped` are told while the island is laid out or painted: a
    // list resized there, its fade put on or taken off, is what GNOME Shell 51 dies on.
    const handlers = [...source.matchAll(/\.connect\('notify::(height|width|allocation|mapped)',\s*\(\)\s*=>\s*([^\n]+)\);/g)];
    assert.ok(handlers.some(([, property]) => property === 'height'));
    for (const [, property, body] of handlers) {
        assert.doesNotMatch(body, /_snapToRows\(|_update\(|_fillRoom\(|_setExtra\(/, `notify::${property} acts at once`);
        assert.match(body, /_snapWhenLaidOut\(\)|_buildMoreIfNear\(\)|_keepAtEnd\(\)/, `notify::${property}`);
    }
});
