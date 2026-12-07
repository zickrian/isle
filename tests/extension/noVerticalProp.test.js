// GNOME 51 dropped St.BoxLayout's `vertical`; boxes must spread compat.js VERTICAL instead.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readdirSync, readFileSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';

const root = fileURLToPath(new URL('../../gnome-extension/', import.meta.url));
const files = (dir) => readdirSync(dir, {withFileTypes: true}).flatMap(e =>
    e.isDirectory() ? files(join(dir, e.name)) : e.name.endsWith('.js') ? [join(dir, e.name)] : []);

test('no bare `vertical: true` on St widgets', () => {
    const hits = files(root).filter(f => /\bvertical:\s*true\b/.test(readFileSync(f, 'utf8'))
        && !f.endsWith('compat.js') && !f.endsWith('prefs.js'));
    assert.deepEqual(hits.map(f => f.slice(root.length)), []);
});
