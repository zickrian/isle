// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The Large size's type in the stylesheet is what scripts/large-type.py writes from the pages' own font sizes:
// `node --experimental-default-type=module --test tests/extension/*.test.js`.

import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {test} from 'node:test';

test('the Large type is up to date with the pages’ font sizes', () => {
    const run = spawnSync('python3', ['scripts/large-type.py', '--check'], {encoding: 'utf8'});
    assert.equal(run.status, 0, `${run.stderr}${run.stdout}`.trim() || 'scripts/large-type.py --check failed');
});
