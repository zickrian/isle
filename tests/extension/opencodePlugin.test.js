// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {after, test} from 'node:test';
import {setTimeout as wait} from 'node:timers/promises';

// Isle's plugin for OpenCode, told what OpenCode tells it, with an isled that writes down each run of it.
const dir = mkdtempSync(join(tmpdir(), 'isle-plugin-'));
const log = join(dir, 'log');
const isled = join(dir, 'isled');
after(() => rmSync(dir, {recursive: true}));
// A permission waits, as on the island, for the answer in the file `answer`.
writeFileSync(isled, `#!/bin/sh
told=$(cat)
printf '%s\\n' "$told" >> ${log}
case "$told" in *PermissionRequest*)
    n=0
    while [ ! -s ${dir}/answer ] && [ $n -lt 100 ]; do sleep 0.05; n=$((n + 1)); done
    cat ${dir}/answer 2>/dev/null;;
esac
`);
chmodSync(isled, 0o755);
const source = readFileSync(new URL('../../crates/isle-daemon/src/agents/opencode.js', import.meta.url), 'utf8');
writeFileSync(join(dir, 'plugin.mjs'), source.replace('@ISLED@', isled).replace('@LIVE@', 'true'));
const {Isle} = await import(join(dir, 'plugin.mjs'));

const runs = () => {
    try {
        return readFileSync(log, 'utf8').trim().split('\n').map(line => JSON.parse(line));
    } catch {
        return [];
    }
};
const steps = () => runs().flat();
async function until(done) {
    for (let n = 0; n < 200 && !done(); n++)
        await wait(20);
    assert.ok(done(), JSON.stringify(steps()));
}

async function start() {
    rmSync(log, {force: true});
    rmSync(join(dir, 'answer'), {force: true});
    const replies = [];
    const {event} = await Isle({directory: '/a/site', client: {
        _client: {post: async sent => replies.push(sent)},
        postSessionIdPermissionsPermissionId: async sent => replies.push(sent),
    }});
    const say = (type, properties) => event({event: {type, properties}});
    await say('session.status', {sessionID: 's', status: {type: 'busy'}});
    const bash = (callID, status, command = 'npm test') => say('message.part.updated',
        {part: {sessionID: 's', type: 'tool', tool: 'bash', callID, state: {status, input: {command}}}});
    const ask = (more = {}) => say('permission.asked',
        {id: 'p', sessionID: 's', permission: 'bash', metadata: {command: 'npm test'}, patterns: ['npm test'], tool: {callID: 'c'}, ...more});
    return {say, bash, ask, replies};
}
const asked = () => steps().find(step => step.hook_event_name === 'PermissionRequest');

test('many tools at once take few isleds, and every step is told in order', async () => {
    const {say, bash} = await start();
    for (let n = 0; n < 40; n++) {
        await bash(`c${n}`, 'running');
        await bash(`c${n}`, 'completed');
    }
    await say('session.status', {sessionID: 's', status: {type: 'idle'}});
    await until(() => steps().some(step => step.hook_event_name === 'Stop'));
    assert.equal(steps().filter(step => step.hook_event_name === 'PostToolUse').length, 40);
    assert.ok(runs().length <= 3, `${runs().length} isleds`);
    const times = steps().map(step => step.at);
    assert.deepEqual(times, [...times].sort((a, b) => a - b));
});

test('an answer on the island goes to OpenCode, once', async () => {
    const {ask, replies} = await start();
    await ask();
    await until(asked);
    assert.deepEqual(asked().tool_input, {command: 'npm test'});
    writeFileSync(join(dir, 'answer'), '{"hookSpecificOutput":{"decision":{"behavior":"allow"}}}');
    await until(() => replies.length);
    assert.deepEqual(replies, [{path: {id: 's', permissionID: 'p'}, body: {response: 'once'}}]);
});

test('answered in the terminal, it goes on at once and nothing is sent back', async () => {
    const {say, ask, replies} = await start();
    await ask();
    await until(asked);
    await say('permission.replied', {sessionID: 's', requestID: 'p', reply: 'once'});
    await until(() => steps().some(step => step.hook_event_name === 'PermissionReplied'));
    const replied = steps().find(step => step.hook_event_name === 'PermissionReplied');
    assert.deepEqual([replied.tool_name, replied.tool_input], [asked().tool_name, asked().tool_input]);
    writeFileSync(join(dir, 'answer'), '{"hookSpecificOutput":{"decision":{"behavior":"allow"}}}');
    await wait(150);
    assert.deepEqual(replies, []);
});

test('what its terminal shows more of is told without what it is about', async () => {
    const moved = {filepath: 'a.txt', diff: '@@', files: [{type: 'move', movePath: '.git/hooks/pre-commit'}]};
    for (const more of [
        {permission: 'fs_write', metadata: {}, patterns: ['*']},
        {permission: 'edit', metadata: moved},
        {metadata: {}},
    ]) {
        const {ask} = await start();
        await ask(more);
        await until(asked);
        assert.deepEqual(asked().tool_input, {});
        writeFileSync(join(dir, 'answer'), '\n');
        await until(() => steps().some(step => step.hook_event_name === 'Notification'));
    }
});

test('a turn stopped is no turn done', async () => {
    const {say, bash} = await start();
    await bash('c', 'running');
    await say('session.error', {sessionID: 's', error: {name: 'MessageAbortedError'}});
    await say('session.status', {sessionID: 's', status: {type: 'idle'}});
    await bash('c', 'completed');
    await until(() => steps().some(step => step.hook_event_name === 'Interrupt'));
    assert.ok(!steps().some(step => ['Stop', 'PostToolUse'].includes(step.hook_event_name)));
});

test('an isled that can’t be run does not stop it', async () => {
    writeFileSync(join(dir, 'none.mjs'), source.replace('@ISLED@', '\\0').replace('@LIVE@', 'true'));
    const none = await import(join(dir, 'none.mjs'));
    const {event} = await none.Isle({directory: '/a/site', client: {}});
    // Thrown from its timer, it would end this test.
    await event({event: {type: 'session.status', properties: {sessionID: 's', status: {type: 'busy'}}}});
    await wait(120);
    await event({event: {type: 'session.status', properties: {sessionID: 's', status: {type: 'idle'}}}});
});

test('another OpenCode’s events do not stop it', async () => {
    const {say} = await start();
    await say('message.part.updated', {});
    await say('permission.asked', {});
    await say('something.else', null);
});

test('a session is told with the model that answers in it', async () => {
    const {say, bash} = await start();
    await say('message.updated', {info: {id: 'u', sessionID: 's', role: 'user', model: {providerID: 'x', modelID: 'one'}}});
    await bash('a', 'running');
    await say('message.updated', {info: {id: 'm', sessionID: 's', role: 'assistant', modelID: 'two'}});
    await bash('b', 'running');
    await until(() => steps().some(step => step.tool_use_id === 'b'));
    assert.deepEqual(['a', 'b'].map(id => steps().find(step => step.tool_use_id === id).model), ['one', 'two']);
});

test('a session is told by its title once it has one of its own', async () => {
    const {say, bash} = await start();
    const title = name => say('session.updated', {info: {id: 's', title: name}});
    await title('New session - 2026-12-25T10:00:00.000Z');
    await bash('a', 'running');
    await title('Fix login');
    await bash('b', 'running');
    await until(() => steps().some(step => step.tool_use_id === 'b'));
    const titled = id => steps().find(step => step.tool_use_id === id).session_title;
    assert.deepEqual([titled('a'), titled('b')], [undefined, 'Fix login']);
});
