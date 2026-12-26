// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {test} from 'node:test';

import * as Agents from '../../gnome-extension/src/agentRules.js';

const session = (id, phase, more = {}) => ({provider: 'claude', account: '', session: id, waiting: false, phase, since: 0, why: '', compacting: false,
    steps: [], helpers: [], done: 0, total: 0, ...more});

test('the one that waits for the user comes first', () => {
    const all = [session('a', 'done'), session('b', 'working'), session('c', 'working', {waiting: true}), session('d', 'working', {since: 9})];
    assert.deepEqual(Agents.sorted(all).map(each => each.session), ['c', 'd', 'b', 'a']);
});

test('says what it is doing', () => {
    const say = more => Agents.doing({...session('a', 'working', more), state: 'working'});
    assert.equal(say({}), 'Thinking');
    assert.equal(say({steps: [{label: 'Running cargo', ended: null}, {label: 'Reading a.rs', ended: 3}]}), 'Running cargo');
    assert.equal(say({helpers: [{}, {}]}), '2 subagents');
    assert.equal(say({compacting: true}), 'Tidying its memory');
    assert.equal(Agents.doing({...session('a', 'failed', {why: 'new_kind'}), state: 'failed'}), 'Stopped by an error');
    assert.equal(Agents.progress({done: 3, total: 7}), '3 of 7 tasks');
    assert.equal(Agents.progress({done: 0, total: 0}), '');
});

test('the session written to stays while its field has the keyboard', () => {
    const [a, b] = [session('a', 'done', {asking: true, steps: [{label: 'Editing a.rs', ended: null}]}), session('b', 'working')];
    const before = Agents.sorted([a, b]);
    // Over, what is typed next would be the other's.
    const held = Agents.withWritten(Agents.sorted([b]), before, 'claude:a');
    assert.deepEqual(held.map(each => [each.session, Boolean(each.over)]), [['b', false], ['a', true]]);
    assert.equal(Agents.doing(held[1]), 'This session is over');
    assert.equal(Agents.markOf(held[1]), 'idle');
    // Still the one written to at the next news, and itself again once back.
    assert.equal(Agents.withWritten(Agents.sorted([]), held, 'claude:a').length, 1);
    assert.equal(Agents.withWritten(before, held, 'claude:a'), before);
    // Nobody writes, or to one never here.
    assert.equal(Agents.withWritten(Agents.sorted([b]), before, null).length, 1);
    assert.equal(Agents.withWritten(Agents.sorted([b]), before, 'claude:x').length, 1);
});

test('says when a message is read', () => {
    assert.equal(Agents.sent('now'), 'Sent');
    assert.match(Agents.sent('later'), /turn ends/);
    assert.match(Agents.sent('next'), /terminal/);
    assert.equal(Agents.sent('a newer word'), 'Sent');
});

test('a message is no longer than isled takes', async () => {
    const rust = await readFile(new URL('../../crates/isle-core/src/agents/message.rs', import.meta.url), 'utf8');
    assert.equal(Agents.MAX_MESSAGE, Number(/MAX_MESSAGE: usize = ([\d_]+)/.exec(rust)[1].replaceAll('_', '')));
});

const codex = (id, phase, more) => ({...session(id, phase, more), provider: 'codex'});

const mark = (state, share = null) => ({state, share});
const none = new Map();

test('the closed island has a mark for each session, by agent', () => {
    assert.deepEqual(Agents.closed([session('a', 'idle')], none, 0), []);
    const all = [codex('x', 'working', {done: 1, total: 4}), session('a', 'done'), session('c', 'working', {waiting: true}), session('b', 'working')];
    assert.deepEqual(Agents.closed(all, none, 10), [
        {provider: 'claude', account: '', count: 3, marks: [mark('waiting'), mark('working'), mark('done')]},
        {provider: 'codex', account: '', count: 1, marks: [mark('working', 0.25)]},
    ]);
});

test('one that is over goes once seen, or in a while', () => {
    const shown = (seen, now) => Agents.closed([session('a', 'done', {since: 100})], new Map(seen), now).length;
    assert.equal(shown([], 200), 1);
    assert.equal(shown([['claude:a', 50]], 200), 1);
    assert.equal(shown([['claude:a', 150]], 200), 0);
    assert.equal(shown([], 100 + Agents.DONE_FOR), 0);
    const next = (phase, seen = []) => Agents.nextGone([session('a', phase, {since: 100})], new Map(seen), 200);
    assert.deepEqual([next('done'), next('working'), next('done', [['claude:a', 150]])], [100 + Agents.DONE_FOR, null, null]);
    assert.equal(Agents.closed([session('a', 'working')], new Map([['claude:a', 9]]), 10).length, 1);
});

test('many sessions, or numbers, are the first and a count', () => {
    const many = (waits = null) => ['a', 'b', 'c', 'd'].map(id => session(id, 'working', {waiting: id === waits}));
    const first = count => [{provider: 'claude', account: '', count, marks: [mark('waiting')]}];
    assert.deepEqual(Agents.closed(many('c'), none, 0), first(4));
    assert.equal(Agents.closed(many().slice(0, 3), none, 0)[0].marks.length, 3);
    assert.deepEqual(Agents.closed(many('c'), none, 0, true), first(1));
    assert.equal(Agents.closed(many(), none, 0, true)[0].count, 4);
});

test('two agents at most, never leaving out one that waits', () => {
    const names = waiting => Agents.closed([session('a', 'working', {since: 9}), codex('x', 'working', {since: 8}),
        {...session('g', 'working', {waiting}), provider: 'grok'}], none, 10).map(each => each.provider);
    assert.deepEqual(names(false), ['claude', 'codex']);
    assert.deepEqual(names(true), ['claude', 'grok']);
});

test('each account is an agent of its own', () => {
    const all = [session('p', 'working', {account: 'pro', since: 9, done: 1, total: 2}), session('a', 'working')];
    assert.deepEqual(Agents.closed(all, none, 10).map(Agents.agentOf), ['claude', 'claude:pro']);
    assert.equal(Agents.tasksDone(all, 'claude'), null);
    assert.equal(Agents.tasksDone(all, 'claude:pro'), 0.5);
});

test('a screen reader hears it in words', () => {
    const say = (marks, count = marks.length, more = {}) =>
        Agents.said({provider: 'claude', account: '', count, marks: marks.map(state => mark(state)), ...more}, [{of: more.account ? `claude:${more.account}` : 'claude', share: 0.421}]);
    assert.equal(say(['waiting', 'working']), 'Claude Code, 2 sessions, 1 waiting for you, 42% of the plan used');
    assert.equal(say(['done'], 1, {account: 'pro'}), 'Claude Code (pro), 1 session, finished, 42% of the plan used');
    assert.equal(say(['waiting'], 6), 'Claude Code, 6 sessions, the first waiting for you, 42% of the plan used');
});

test('the ring may be the tasks of every session at work', () => {
    const all = [session('a', 'working', {done: 1, total: 2}), session('b', 'working', {done: 2, total: 6}),
        session('c', 'done', {done: 5, total: 5}), codex('x', 'working')];
    assert.equal(Agents.tasksDone(all, 'claude'), 3 / 8);
    assert.equal(Agents.tasksDone(all, 'codex'), null);
});

test('alone, an agent is its logo, or its logo in a ring that says its state', () => {
    const look = (marks, style, more = {}) => Agents.look({count: marks.length, marks: marks.map(state => mark(state))}, style, {done: 0, total: 0, waiting: 0, ...more});
    // At work, the quiet one says nothing more: it only breathes.
    assert.deepEqual(look(['working'], 'quiet', {done: 3, total: 7}), {rings: [], marks: [], figure: '', moves: 'breathes'});
    assert.deepEqual(look(['working'], 'state'), {rings: [{share: Agents.ARC, level: 'working'}], marks: [], figure: '', moves: 'turns'});
    assert.deepEqual(look(['working'], 'state', {done: 3, total: 7}), {rings: [{share: 3 / 7, level: 'working'}], marks: [], figure: '3/7', moves: null});
    assert.equal(look(['working', 'working'], 'state').figure, '×2');
    // What needs the user, or is over, has its sign in both.
    for (const state of ['asking', 'waiting', 'failed', 'done']) {
        assert.deepEqual(look([state], 'quiet'), {rings: [], marks: [mark(state)], figure: '', moves: null});
        assert.deepEqual(look([state], 'state'), {rings: [{share: 1, level: state}], marks: [mark(state)], figure: '', moves: null});
    }
    assert.equal(look(['asking', 'working', 'done'], 'state', {waiting: 1}).figure, '1/3');
    assert.equal(look(['asking', 'working', 'done'], 'quiet', {waiting: 1}).figure, '');
    // With little room, no figure.
    assert.equal(look(['working'], 'state', {done: 3, total: 7, tight: true}).figure, '');
});

test('alone, its plan shows only near its end', () => {
    const rings = (style, level, state = 'working') => Agents.look({count: 1, marks: [mark(state)]}, style,
        {done: 0, total: 0, waiting: 1, plan: {of: 'claude', share: 0.9, level}}).rings.map(ring => ring.level);
    assert.deepEqual([rings('quiet', 'normal'), rings('quiet', 'warn')], [[], ['warn']]);
    assert.deepEqual([rings('state', 'normal'), rings('state', 'critical')], [['working'], ['working', 'critical']]);
    assert.deepEqual([rings('quiet', 'warn', 'waiting'), rings('state', 'warn', 'waiting')], [['warn'], ['waiting']]);
});

test('it breathes between faint and full, slowly and with no jump', () => {
    const at = Array.from({length: 200}, (_each, i) => Agents.breath(i * 110));
    assert.ok(Math.min(...at) < 0.45 && Math.min(...at) >= 0.35 && Math.max(...at) > 0.95 && Math.max(...at) <= 1);
    assert.ok(at.every((level, i) => !i || Math.abs(level - at[i - 1]) < 0.09));
    assert.equal(Agents.breath(0).toFixed(6), Agents.breath(Agents.BREATH_MS).toFixed(6));
});

test('a tally is of all of an agent’s sessions', () => {
    const all = [session('a', 'working', {done: 1, total: 2, waiting: true}), session('b', 'working', {done: 2, total: 6}), session('c', 'done', {done: 5, total: 5}), codex('x', 'working')];
    assert.deepEqual(Agents.tally(all, 'claude'), {done: 3, total: 8, waiting: 1});
    assert.deepEqual(Agents.tally(all, 'codex'), {done: 0, total: 0, waiting: 0});
});

test('the ring is the plan limit nearest to running out', () => {
    const usage = windows => ({providers: [{id: 'claude', windows}]});
    const used = (windows, now = 5) => Agents.planUsed(usage(windows), 'claude', now, {warn: 80, critical: 95});
    assert.deepEqual(used([{percent: 42, resets_at_ms: 9}, {percent: 86, resets_at_ms: 9}]), {label: undefined, share: 0.86, level: 'warn', resets: 9});
    assert.deepEqual(used([{percent: 97, resets_at_ms: 9}]), {label: undefined, share: 0.97, level: 'critical', resets: 9});
    assert.equal(used([{percent: 97, resets_at_ms: 5}]), null);
    assert.equal(used([]), null);
    assert.equal(Agents.planUsed(null, 'claude', 5, {warn: 80, critical: 95}), null);
    assert.equal(Agents.planUsed(usage([{percent: 5}]), 'codex', 5, {warn: 80, critical: 95}), null);
});

test('the limits in numbers are the most used, in their own order', () => {
    const windows = [['5 hours', 10], ['Week', 82], ['Weekly Opus', 40]].map(([label, percent]) => ({label, percent, resets_at_ms: 9}));
    const all = Agents.limits({providers: [{id: 'claude', windows}]}, 'claude', 5, {warn: 80, critical: 95});
    assert.deepEqual(all.map(({label, level}) => [label, level]), [['5-hour limit', 'normal'], ['Weekly limit', 'warn'], ['Weekly Opus', 'normal']]);
    assert.deepEqual(Agents.mostUsed(all, 2).map(({share}) => share), [0.82, 0.4]);
});

test('a question has a mark of its own, and a session its title', () => {
    const asks = session('a', 'working', {waiting: true, asking: true, project: 'site'});
    const [shown] = Agents.closed([asks], none, 0);
    assert.deepEqual(shown.marks, [mark('asking')]);
    assert.equal(Agents.said(shown), 'Claude Code, 1 session, asking you');
    assert.equal(Agents.doing({...asks, state: 'waiting'}), 'Asking you');
    assert.deepEqual([asks, {...asks, title: 'Fix login'}, {provider: 'codex'}].map(Agents.nameOf), ['site', 'Fix login', 'Codex']);
});

test('time is short', () => {
    assert.deepEqual([-5, 42000, 125000, 7300000].map(Agents.lasted), ['0s', '42s', '2m', '2h']);
});

test('every agent isled tells of has a name, and one it does not know yet too', async () => {
    const source = await readFile(new URL('../../crates/isle-core/src/agents/mod.rs', import.meta.url), 'utf8');
    const known = JSON.parse(source.match(/pub const PROVIDERS: \[&str; \d+\] = (\[[^\]]+\]);/)[1]);
    assert.deepEqual(known, Object.keys(Agents.PROVIDERS));
    assert.ok(known.every(provider => Agents.appName(provider) !== Agents.appName('newer')));
    assert.equal(Agents.appName('newer'), 'An agent');
});

test('an account left out has no sessions', () => {
    const all = [{provider: 'claude', account: ''}, {provider: 'claude', account: 'pro'}, {provider: 'codex', account: ''}];
    assert.deepEqual(Agents.visible(all, []), all);
    assert.deepEqual(Agents.visible(all, ['claude:pro']), [all[0], all[2]]);
    assert.deepEqual(Agents.visible(all, ['claude']), all.slice(1));
});

test('the ring is of the account picked, or one for each', () => {
    const usage = {providers: ['claude', 'claude:pro', 'claude:old', 'codex'].map(id => ({id}))};
    const plans = (account, shows, alone = true) => Agents.ringPlans({provider: 'claude', account}, shows, usage, alone);
    assert.deepEqual(plans('', 'own'), ['claude']);
    assert.deepEqual(plans('pro', 'own'), ['claude:pro']);
    assert.deepEqual(plans('', 'claude:pro'), ['claude:pro']);
    assert.deepEqual(plans('pro', 'all'), ['claude:pro', 'claude']);
    // Each account's logo has its own already.
    assert.deepEqual(plans('pro', 'all', false), ['claude:pro']);
    // An account that is gone, or another agent's.
    assert.deepEqual(plans('', 'claude:gone'), ['claude']);
    assert.deepEqual(Agents.ringPlans({provider: 'codex', account: ''}, 'claude:pro', usage, true), ['codex']);
    assert.deepEqual(Agents.ringPlans({provider: 'claude', account: ''}, 'all', null, true), ['claude']);
    const said = Agents.said({provider: 'claude', account: 'pro', count: 1, marks: [{state: 'working'}]},
        [{of: 'claude:pro', share: 0.4}, {of: 'claude', share: 0.9}]);
    assert.equal(said, 'Claude Code (pro), 1 session, working, 40% of the plan used, 90% of the usual account’s plan used');
});

test('beside an activity goes the agent that needs the user, else the first at work', () => {
    const agent = (provider, state) => ({provider, marks: [{state}]});
    const first = (...states) => Agents.foremost(states.map((state, at) => agent(at ? 'codex' : 'claude', state)))?.provider;
    assert.equal(first('working', 'asking'), 'codex');
    assert.equal(first('working', 'waiting'), 'codex');
    assert.equal(first('done', 'working'), 'codex');
    assert.equal(first('working', 'working'), 'claude');
    assert.equal(first('asking', 'waiting'), 'claude');
    assert.equal(Agents.foremost([]), null);
});

test('a button says where a session opens', () => {
    const opensIn = (provider, inApp) => Agents.opensIn({provider, in_app: inApp});
    assert.deepEqual([opensIn('claude', true), opensIn('codex', true), opensIn('claude', false), opensIn('opencode', undefined)],
        ['Claude', 'Codex', 'terminal', 'terminal']);
});

test('a row says what its session is at', () => {
    const under = (phase, more = {}, ask = null) => Agents.under(Agents.sorted([session('a', phase, more)])[0], ask);
    assert.equal(under('working', {done: 3, total: 7, steps: [{label: 'Running cargo', ended: null}]}), 'Running cargo · 3 of 7');
    assert.equal(under('working'), 'Thinking');
    assert.equal(under('done', {said: 'Added `x` to **all**.'}), 'Added x to all.');
    assert.equal(under('done'), 'Finished');
    assert.equal(under('working', {waiting: true}, {kind: 'command', tool: 'Bash', input: 'rm x'}), 'Wants to run rm');
    assert.equal(under('working', {waiting: true, asking: true, questions: [{text: 'Which?', choices: []}]}), 'Asks: Which?');
    assert.equal(under('working', {waiting: true}), 'Waiting for you');
    assert.equal(under('working', {waiting: true, wants: 'click in the browser'}), 'Wants to click in the browser');
    assert.equal(under('working', {waiting: true, asking: true, wants: 'click in the browser'}), 'Asking you');
    assert.equal(under('failed', {why: 'rate_limit'}), 'Reached its limit');
});

test('says when a limit reached comes back only when its plan does', () => {
    const windows = (...all) => ({providers: [{id: 'claude', windows: all.map(([label, percent, resets_at_ms]) => ({label, percent, resets_at_ms}))}]});
    const failed = session('a', 'failed', {why: 'rate_limit'});
    const back = (usage, of = failed) => Agents.backAt(of, usage, 1000);
    assert.equal(back(windows(['5 hours', 100, 5000], ['Week', 40, 9000])), 5000);
    // Both are spent: the later one keeps it stopped.
    assert.equal(back(windows(['5 hours', 100, 5000], ['Week', 99.5, 9000])), 9000);
    assert.equal(back(windows(['5 hours', 90, 5000])), 0);
    assert.equal(back(windows(['5 hours', 100, 500])), 0);
    assert.equal(back(windows(['5 hours', 100, 0], ['Week', 100, 9000])), 0);
    assert.equal(back(null), 0);
    assert.equal(back(windows(['5 hours', 100, 5000]), session('a', 'failed', {why: 'overloaded'})), 0);
});

test('a turn over is told by its steps', () => {
    const steps = (...all) => all.map(([started, ended]) => ({label: '', started, ended, failed: false}));
    assert.equal(Agents.turn({steps: steps([0, 10000], [20000, 40000])}), '2 steps · 40s');
    assert.equal(Agents.turn({steps: steps([0, 1000])}), '1 step · 1s');
    assert.equal(Agents.turn({steps: []}), '');
    // The first of many are not kept: neither how many nor how long is known.
    assert.equal(Agents.turn({steps: steps(...Array.from({length: 12}, (_, at) => [at, at + 1]))}), '');
});

test('a plan is told short, and when it resets only near its end', () => {
    const limit = (label, share, level) => ({label, share, level, resets: 5});
    assert.deepEqual(Agents.short([limit('5-hour limit', 0.42, 'normal'), limit('Weekly limit', 0.86, 'warn'), limit('Opus', 0.97, 'critical')]),
        [{name: '5-hour', value: '42%', share: 0.42, level: 'normal', resets: 0}, {name: 'Weekly', value: '86%', share: 0.86, level: 'warn', resets: 0}, {name: 'Opus', value: '97%', share: 0.97, level: 'critical', resets: 5}]);
});

test('what the app tells of in a notification of its own is not told twice', () => {
    const now = 100_000;
    const told = (app, at) => Agents.toldByApp([{app: 'org.gnome.Ptyxis', at: now}, {app, at}], now);
    assert.equal(told('com.anthropic.Claude', now - 1500), true);
    assert.equal(told('com.anthropic.Claude-pro', now - 1500), true);
    assert.equal(told('com.anthropic.Claude', now - 60_000), false);
    assert.equal(told('com.example.Claude', now), false);
    assert.equal(told(undefined, now), false);
});

test('what an app asks by itself is told once, and taken back once answered', () => {
    const wants = (id, what) => session(id, 'working', {waiting: Boolean(what), wants: what});
    const news = (sessions, told) => {
        const {fresh, gone} = Agents.appAsks(sessions, new Map(told));
        return [fresh.map(({session: id}) => id), gone];
    };
    assert.deepEqual(news([wants('a', 'type'), wants('b', ''), session('c', 'working')], []), [['a'], []]);
    assert.deepEqual(news([wants('a', 'type')], [['claude:a', 'type']]), [[], []]);
    assert.deepEqual(news([wants('a', 'click')], [['claude:a', 'type']]), [['a'], []]);
    assert.deepEqual(news([wants('a', '')], [['claude:a', 'type'], ['claude:z', 'click']]), [[], ['claude:a', 'claude:z']]);
});

test('what else Claude\'s app opens shows beside its own sessions alone', () => {
    const links = Agents.appLinks(['NewChat', 'NewCode', 'NeedsInput']);
    assert.deepEqual(links.map(({name}) => name), ['NeedsInput', 'NewCode']);
    const app = session('a', 'working', {in_app: true});
    const names = (from, all) => Agents.linksFor(from, all, links).map(({name}) => name);
    assert.deepEqual(names(app, [app]), ['NewCode']);
    assert.deepEqual(names(app, [app, session('b', 'working', {in_app: true, state: 'waiting'})]), ['NeedsInput', 'NewCode']);
    assert.deepEqual(names(app, [app, session('b', 'working', {in_app: true, state: 'waiting', account: 'pro'})]), ['NewCode']);
    assert.deepEqual(names(session('c', 'working'), [app]), []);
});
