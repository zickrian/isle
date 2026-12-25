// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** What the island says of the agents' sessions, as isled's `Sessions` gives them. */

export const PROVIDERS = {claude: 'Claude Code', codex: 'Codex', grok: 'Grok', opencode: 'OpenCode'};
/** An agent's name, also of one only a newer isled knows: GNOME Shell keeps the extension it started with. */
export const appName = provider => PROVIDERS[provider] ?? 'An agent';
/** One that is over stays on the closed island this long (ms) at most. */
export const DONE_FOR = 5 * 60 * 1000;

/** More sessions of one agent than this are a number. */
export const MAX_MARKS = 3;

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

/** Whose sessions they are: an agent on one of the user's accounts ("claude", "claude:pro"), as its plan's id. */
export function agentOf({provider, account}) {
    return account ? `${provider}:${account}` : provider;
}

/** The sessions, the one that needs the user first; in each state, the latest to enter it. */
export function sorted(sessions) {
    return sessions.map(session => ({...session, state: stateOf(session)}))
        .sort((a, b) => ORDER.indexOf(a.state) - ORDER.indexOf(b.state) || b.since - a.since);
}

/** What it is doing, in a line. */
export function doing(session) {
    switch (session.state) {
    case 'waiting': return 'Waiting for you';
    case 'failed': return FAILURES[session.why] ?? 'Stopped by an error';
    case 'done': return 'Finished';
    case 'idle': return 'Ready';
    }
    if (session.compacting)
        return 'Tidying its memory';
    return session.steps.findLast(step => step.ended === null)?.label ??
        (session.helpers.length ? helpers(session.helpers.length) : 'Thinking');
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
            const marks = own.map(session => ({state: session.state, share: session.state === 'working' ? share(session) : null}));
            const alike = own.filter(({state}) => state === own[0].state).length;
            const few = !numbers && own.length <= MAX_MARKS;
            return {provider, account, count: numbers ? alike : own.length, marks: few ? marks : marks.slice(0, 1)};
        });
}

/** When `closed` may next say less with no news (ms): one that is over goes by itself; null if none will. */
export function nextGone(sessions, seen, now) {
    const over = sorted(sessions).filter(session => ['failed', 'done'].includes(session.state) && told(session, seen, now));
    return over.length ? Math.min(...over.map(({since}) => since + DONE_FOR)) : null;
}

/** The closed island's signs in words, for a screen reader. */
export function said({provider, account, count, marks}, plan = null) {
    const {state} = marks[0];
    const alike = marks.length === count ? marks.filter(mark => mark.state === state).length : null;
    const does = {waiting: 'waiting for you', working: 'working', failed: 'stopped by an error', done: 'finished'}[state];
    return [`${appName(provider)}${account ? ` (${account})` : ''}`, count === 1 ? '1 session' : `${count} sessions`,
        alike === null || alike < count ? `${alike ?? 'the first'} ${does}` : does,
        plan && `${Math.round(plan.share * 100)}% of the plan used`].filter(Boolean).join(', ');
}

/** The tasks done of all of `agent`'s (see `agentOf`) sessions at work together, 0 to 1; null with no list. */
export function tasksDone(sessions, agent) {
    const own = sessions.filter(session => agentOf(session) === agent && session.phase === 'working');
    const sum = field => own.reduce((all, session) => all + session[field], 0);
    return share({done: sum('done'), total: sum('total')});
}

/** How much of `agent`'s (see `agentOf`) plan is used, from its limit nearest to running out: `{share, level}`; null with none known
 * (no plan, its usage turned off). A limit whose time passed started afresh: it is not told as it was. */
export function planUsed(usage, agent, now, {warn, critical}) {
    const percents = (usage?.providers?.find(({id}) => id === agent)?.windows ?? [])
        .filter(({percent, resets_at_ms: resets}) => Number.isFinite(percent) && !(resets && resets <= now))
        .map(({percent}) => Math.max(0, Math.min(100, percent)));
    if (!percents.length)
        return null;
    const most = Math.max(...percents);
    return {share: most / 100, level: most >= critical ? 'critical' : most >= warn ? 'warn' : 'normal'};
}

/** 42 → "42s", 125 → "2m", 7300 → "2h". */
export function lasted(ms) {
    const seconds = Math.max(0, Math.floor(ms / 1000));
    if (seconds < 60)
        return `${seconds}s`;
    return seconds < 3600 ? `${Math.floor(seconds / 60)}m` : `${Math.floor(seconds / 3600)}h`;
}
