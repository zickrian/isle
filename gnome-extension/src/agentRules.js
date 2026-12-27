// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import {brief, inline} from './askRules.js';

/** What the island says of the agents' sessions, as isled's `Sessions` gives them. */

export const PROVIDERS = {claude: 'Claude Code', codex: 'Codex', grok: 'Grok', opencode: 'OpenCode'};
/** An agent's name, also of one only a newer isled knows: GNOME Shell keeps the extension it started with. */
export const appName = provider => PROVIDERS[provider] ?? 'An agent';
/** One that is over stays on the closed island this long (ms) at most. */
export const DONE_FOR = 5 * 60 * 1000;

/** More sessions of one agent than this are a number. */
export const MAX_MARKS = 3;

/** Those that take a message from the island, and the longest, as isle-core has it (`MAX_MESSAGE`). */
export const TAKES_MESSAGES = ['claude', 'codex', 'opencode'];
export const MAX_MESSAGE = 4000;

const ORDER = ['waiting', 'working', 'failed', 'done', 'idle'];
const FAILURES = {
    rate_limit: 'Reached its limit',
    overloaded: 'The service is busy',
    authentication_failed: 'Needs you to sign in',
    billing_error: 'Has a billing problem',
};

export function stateOf(session) {
    return session.waiting ? 'waiting' : session.phase;
}

/** The mark of one in `state`: a question has its own. */
export function markOf({state, asking}) {
    return state === 'waiting' && asking ? 'asking' : state;
}

/** What to call it: its title, else its project. */
export function nameOf({title, project, provider}) {
    return title || project || appName(provider);
}

/** Where a session is opened, as a button says it: its terminal, or its maker's app. */
export function opensIn({provider, in_app: inApp}) {
    return inApp ? {claude: 'Claude', codex: 'Codex'}[provider] ?? appName(provider) : 'terminal';
}

/** Whose sessions they are: an agent on one of the user's accounts ("claude", "claude:pro"), as its plan's id. */
export function agentOf({provider, account}) {
    return account ? `${provider}:${account}` : provider;
}

/** What became of a message, by when isled says the agent reads it. */
export function sent(reads) {
    return {later: 'Sent, for when its turn ends', next: 'It reads it once you write in its terminal'}[reads] ?? 'Sent';
}

/** Those whose account the user did not leave out (`hidden`, by `agentOf`). */
export function visible(sessions, hidden) {
    return hidden.length ? sessions.filter(session => !hidden.includes(agentOf(session))) : sessions;
}

/** The sessions, the one that needs the user first; in each state, the latest to enter it. */
export function sorted(sessions) {
    return sessions.map(session => ({...session, state: stateOf(session)}))
        .sort((a, b) => ORDER.indexOf(a.state) - ORDER.indexOf(b.state) || b.since - a.since);
}

/** `sessions`, with the one of `key`, whose field has the keyboard, kept from those `before` once it is over: in another's
 * place, what is typed next would go to that one. */
export function withWritten(sessions, before, key) {
    const written = before.find(session => keyOf(session) === key);
    if (!written || sessions.some(session => keyOf(session) === key))
        return sessions;
    return [...sessions, {...written, over: true, state: 'idle', asking: false, questions: [], steps: [], helpers: []}];
}

/** What it is doing, in a line. */
export function doing(session) {
    if (session.over)
        return 'This session is over';
    switch (session.state) {
    case 'waiting': return session.asking ? 'Asking you' : session.wants ? `Wants to ${session.wants}` : 'Waiting for you';
    case 'failed': return FAILURES[session.why] ?? 'Stopped by an error';
    case 'done': return 'Finished';
    case 'idle': return 'Ready';
    }
    if (session.compacting)
        return 'Tidying its memory';
    return session.steps.findLast(step => step.ended === null)?.label ??
        (session.helpers.length ? helpers(session.helpers.length) : 'Thinking');
}

/** Of `sessions`, those whose app asks the user by itself for something not `told` yet (what each wants, by `keyOf`), and
 * the keys of those told of that ask no more. */
export function appAsks(sessions, told) {
    const asks = sessions.filter(({wants}) => wants);
    const keys = new Set(asks.map(keyOf));
    return {fresh: asks.filter(session => told.get(keyOf(session)) !== session.wants), gone: [...told.keys()].filter(key => !keys.has(key))};
}

/** A notification of Claude Desktop's this new (ms) is of what it has just asked. */
const JUST_TOLD = 10_000;

/** Whether Claude Desktop has just sent a notification of its own (`{app, at}`: whose, by its id, and when, in ms): it
 * says what is asked, often with a button to allow it, so an alert of Isle's would only say it again. */
export function toldByApp(notifications, now) {
    return notifications.some(({app, at}) => /^com\.anthropic\.Claude(-|$)/.test(app ?? '') && now - at < JUST_TOLD);
}

/** What Claude Desktop's launcher can do that is of use beside a session, by the name of its action, and the link behind it. */
const APP_LINKS = [
    ['NeedsInput', 'Waiting', 'claude://code/needs-input'],
    ['ContinueLast', 'Last', 'claude://code/continue?session=last'],
    ['NewCode', 'New', 'claude://code/new'],
];

/** Those of its launcher's `actions`: {name, text, link}. */
export function appLinks(actions) {
    return APP_LINKS.filter(([name]) => actions.includes(name)).map(([name, text, link]) => ({name, text, link}));
}

/** Of `links`, those to show beside `session`: only in Claude's app, and the ones that wait only with another there that does
 * (each account has an app of its own). */
export function linksFor(session, sessions, links) {
    if (session.provider !== 'claude' || !session.in_app || session.over)
        return [];
    const waits = sessions.some(each => each !== session && agentOf(each) === agentOf(session) && each.in_app && each.state === 'waiting');
    return links.filter(({name}) => name !== 'NeedsInput' || waits);
}

/** `text` without the marks of its code and its bold. */
export function plain(text) {
    return inline(text.replace(/\*\*([^*]+)\*\*/g, '$1')).map(part => part.text).join('');
}

/** What it is at, under its title in the list; `ask`, what it asks if the island can answer it. */
export function under(session, ask = null) {
    if (session.state === 'waiting' && (ask || session.questions?.length))
        return ask ? brief(ask) : `Asks: ${session.questions[0].text}`;
    if (session.state === 'done' && session.said)
        return plain(session.said);
    const part = session.state === 'working' && session.total > 0 ? `${session.done} of ${session.total}` : '';
    return [doing(session), part].filter(Boolean).join(' · ');
}

/** As many steps as isled keeps (`MAX_STEPS`): with these, there were more. */
const STEPS_KEPT = 12;

/** A turn that is over: "2 steps · 40s"; nothing when its first steps are not known. */
export function turn({steps}) {
    if (!steps.length || steps.length >= STEPS_KEPT)
        return '';
    const last = Math.max(...steps.map(({started, ended}) => ended ?? started));
    return `${steps.length} ${steps.length === 1 ? 'step' : 'steps'} · ${lasted(last - steps[0].started)}`;
}

export function helpers(count) {
    return count === 1 ? '1 subagent' : `${count} subagents`;
}

/** "3 of 7 tasks", or nothing with no list. */
export function progress({done, total}) {
    return total > 0 ? `${done} of ${total} tasks` : '';
}

/** Whether the closed island still tells of it: one that is over, until the user has seen it (`seen`: when each session
 * was last looked at, by `keyOf`), or `DONE_FOR`. */
function told(session, seen, now) {
    if (['waiting', 'working'].includes(session.state))
        return true;
    return ['failed', 'done'].includes(session.state) && now - session.since < DONE_FOR &&
        !(seen.get(keyOf(session)) >= session.since);
}

export function keyOf({provider, session}) {
    return `${provider}:${session}`;
}

/** The part of its list of tasks that is done, 0 to 1; null with no list. */
export function share({done, total}) {
    return total > 0 ? Math.min(1, done / total) : null;
}

/** The closed island: for each agent (on each account) with something going on, a mark per session, the one that needs the user first
 * (`{state, share}`; one at work with no list has no share, and turns). More than `MAX_MARKS` are `count` and the first.
 * `count` in `numbers` is of the sessions in the first's state. Two agents at most, in Isle's own order so they do not
 * swap places; one that waits for the user is never the one left out. */
export function closed(sessions, seen, now, numbers = false) {
    const shown = sorted(sessions).filter(session => told(session, seen, now));
    const names = Object.keys(PROVIDERS);
    const place = ({provider}) => names.indexOf(provider);
    return shown.filter((session, at) => shown.findIndex(other => agentOf(other) === agentOf(session)) === at).slice(0, 2)
        .sort((a, b) => place(a) - place(b) || (a.account < b.account ? -1 : 1))
        .map(({provider, account}) => {
            const own = shown.filter(session => session.provider === provider && session.account === account);
            const marks = own.map(session => ({state: markOf(session), share: session.state === 'working' ? share(session) : null}));
            const alike = own.filter(({state}) => state === own[0].state).length;
            const few = !numbers && own.length <= MAX_MARKS;
            return {provider, account, count: numbers ? alike : own.length, marks: few ? marks : marks.slice(0, 1)};
        });
}

/** Of `closed`'s agents, the one to show where there is room for one: the one that needs the user, else the first at work. */
export function foremost(agents) {
    const place = ({marks: [{state}]}) => ORDER.indexOf(state === 'asking' ? 'waiting' : state);
    return agents.reduce((most, agent) => (most && place(most) <= place(agent) ? most : agent), null);
}

/** When `closed` may next say less with no news (ms): one that is over goes by itself; null if none will. */
export function nextGone(sessions, seen, now) {
    const over = sorted(sessions).filter(session => ['failed', 'done'].includes(session.state) && told(session, seen, now));
    return over.length ? Math.min(...over.map(({since}) => since + DONE_FOR)) : null;
}

/** The closed island's signs in words, for a screen reader; `plans`, what its rings show of whose (see `ringPlans`). */
export function said({provider, account, count, marks}, plans = []) {
    const {state} = marks[0];
    const alike = marks.length === count ? marks.filter(mark => mark.state === state).length : null;
    const does = {asking: 'asking you', waiting: 'waiting for you', working: 'working', failed: 'stopped by an error', done: 'finished'}[state];
    return [`${appName(provider)}${account ? ` (${account})` : ''}`, count === 1 ? '1 session' : `${count} sessions`,
        alike === null || alike < count ? `${alike ?? 'the first'} ${does}` : does,
        ...plans.map(plan => `${Math.round(plan.share * 100)}% of ${plan.of === agentOf({provider, account}) ? 'the' : `the ${
            plan.of.split(':')[1] ?? 'usual'} account’s`} plan used`)].filter(Boolean).join(', ');
}

/** Of all of `agent`'s (see `agentOf`) sessions at work together, the tasks `done` of the `total`, and how many are
 * `waiting` for the user. */
export function tally(sessions, agent) {
    const own = sessions.filter(session => agentOf(session) === agent && session.phase === 'working');
    const sum = field => own.reduce((all, session) => all + session[field], 0);
    return {done: sum('done'), total: sum('total'), waiting: own.filter(session => session.waiting).length};
}

/** The part of those tasks that is done, 0 to 1; null with no list. */
export function tasksDone(sessions, agent) {
    return share(tally(sessions, agent));
}

/** The closed island's styles where an agent is its logo alone (Settings): `quiet`, which breathes at work, and `state`, in
 * a ring that says what it is at. */
export const PLAIN = ['quiet', 'state'];
/** What is drawn of a ring that turns, at work with no list of tasks. */
export const ARC = 0.28;

/** One of `closed`'s agents in a style of `PLAIN`: its `rings` ({share, level}), `marks` and `figure` beside them, and
 * how it `moves`. Of its `plan` (see `planUsed`) only one near its end; `tight`, no figure. */
export function look({count, marks}, style, {done, total, waiting, plan = null, tight = false}) {
    const {state} = marks[0];
    const working = state === 'working';
    const ringed = style === 'state';
    const part = share({done, total});
    const rings = [
        ringed && {share: working ? part ?? ARC : 1, level: state},
        // Within the state's ring at work alone: what asks for the user has nothing to vie with.
        plan && plan.level !== 'normal' && (working || !ringed) && plan,
    ].filter(Boolean);
    let figure = '';
    if (ringed && !tight) {
        if (working)
            figure = part === null ? count > 1 ? `×${count}` : '' : `${done}/${total}`;
        else if (waiting && count > 1)
            figure = `${waiting}/${count}`;
    }
    return {rings, marks: working ? [] : [{state, share: null}], figure, moves: !working ? null : !ringed ? 'breathes' : part === null ? 'turns' : null};
}

/** One breath, and how faint its logo gets. */
export const BREATH_MS = 3200;
const FAINT = 0.4;

/** How strong the logo of an agent at work is at `ms`, `FAINT` to 1. */
export function breath(ms) {
    return FAINT + (1 - FAINT) * (1 - Math.cos(2 * Math.PI * ms / BREATH_MS)) / 2;
}

const LIMITS = {'5 hours': '5-hour limit', 'Day': 'Daily limit', 'Week': 'Weekly limit', 'Month': 'Monthly limit'};

/** The limits of `agent`'s (see `agentOf`) plan: `{label, share, level, resets}` (ms; 0 when not known). None known (no
 * plan, its usage turned off), none. A limit whose time passed started afresh: it is not told as it was. */
export function limits(usage, agent, now, {warn, critical}) {
    return (usage?.providers?.find(({id}) => id === agent)?.windows ?? [])
        .filter(({percent, resets_at_ms: resets}) => Number.isFinite(percent) && !(resets && resets <= now))
        .map(({label, percent, resets_at_ms: resets}) => ({
            label: LIMITS[label] ?? label,
            share: Math.max(0, Math.min(100, percent)) / 100,
            level: percent >= critical ? 'critical' : percent >= warn ? 'warn' : 'normal',
            resets: resets || 0,
        }));
}

/** A limit is spent from this share on: its service rounds what it tells. */
const SPENT = 0.99;

/** When `session`, stopped by its plan's limit, can go on (ms); 0 when that is not known. With several spent, the last. */
export function backAt(session, usage, now) {
    if (session.why !== 'rate_limit')
        return 0;
    const spent = limits(usage, agentOf(session), now, {warn: 101, critical: 101}).filter(limit => limit.share >= SPENT);
    return spent.length && spent.every(({resets}) => resets) ? Math.max(...spent.map(({resets}) => resets)) : 0;
}

/** `plan` (see `limits`) in a line: `{name, value, share, level, resets}`, `resets` for the fullest alone, once near its end. */
export function short(plan) {
    const most = plan.reduce((a, b) => (a && a.share >= b.share ? a : b), null);
    return plan.map(limit => ({name: limit.label.replace(/ limit$/, ''), value: `${Math.round(limit.share * 100)}%`, share: limit.share, level: limit.level,
        resets: limit === most && limit.level !== 'normal' ? limit.resets : 0}));
}

/** The limit nearest to running out (see `limits`), which the ring shows; null with none. */
export function planUsed(...plan) {
    return limits(...plan).reduce((most, limit) => (most && most.share >= limit.share ? most : limit), null);
}

/** Whose plans (their ids) the rings round the logo of an agent on `account` show, as Settings have it (`shows`: own, all
 * or an id): two at most, its own first. One not in `usage`, or another agent's, is no choice. `alone`: no other
 * account of the agent's has a logo beside it, which has a ring of its own. */
export function ringPlans({provider, account}, shows, usage, alone) {
    const own = agentOf({provider, account});
    const others = (usage?.providers ?? []).map(({id}) => id)
        .filter(id => id !== own && (id === provider || id.startsWith(`${provider}:`)));
    if (shows === 'all')
        return alone ? [own, ...others].slice(0, 2) : [own];
    return [others.includes(shows) ? shows : own];
}

/** The `count` limits most used, in their own order. */
export function mostUsed(all, count) {
    const first = [...all].sort((a, b) => b.share - a.share).slice(0, count);
    return all.filter(limit => first.includes(limit));
}

/** 42 → "42s", 125 → "2m", 7300 → "2h". */
export function lasted(ms) {
    const seconds = Math.max(0, Math.floor(ms / 1000));
    if (seconds < 60)
        return `${seconds}s`;
    return seconds < 3600 ? `${Math.floor(seconds / 60)}m` : `${Math.floor(seconds / 3600)}h`;
}
