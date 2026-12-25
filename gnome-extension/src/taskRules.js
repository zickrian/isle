// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// What the Reminders page, Home's card and the closed island show of this computer's reminders and the online lists.

/** This computer's own reminders, as a list among the online ones. */
export const LOCAL = 'local';
/** What the ids of Super Productivity's lists, its projects, start with. */
const PROJECTS = 'sp:';
export const LAYOUTS = ['list', 'split', 'cards'];
/** The most the closed island counts to, and the most lists it shows a dot for. */
const MOST = 99;
const DOTS = 3;
/** The page draws at most this many tasks once online ones are among them: a list of a thousand, which anyone it is
 * shared with can make, would hold the whole desktop up for a second. */
const MOST_DRAWN = 100;
/** A list without a colour of its own. */
const GREY = '#c8c8cc';
/** How light (0 to 255) a colour is at least, to be seen as a small dot on black. */
const LIGHT = 115;
const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** `color` as "#rrggbb" light enough for black; grey for what is no colour. A server's text: only what is made here
 * goes into a style. */
export function readable(color) {
    const hex = /^#([0-9a-f]{6})(?:[0-9a-f]{2})?$/i.exec(color ?? '')?.[1];
    if (!hex)
        return GREY;
    const rgb = [0, 2, 4].map(at => parseInt(hex.slice(at, at + 2), 16));
    const light = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    // Toward white by just what it lacks.
    const share = light < LIGHT ? (LIGHT - light) / (255 - light) : 0;
    return `#${rgb.map(part => Math.ceil(part + (255 - part) * share).toString(16).padStart(2, '0')).join('')}`;
}

/** Those of isled's `lists` to show: the `accounts`', `superProductivity`'s, each by its own switch. */
export function listsOn(lists, {accounts, superProductivity}) {
    return (lists ?? []).filter(({id}) => (id.startsWith(PROJECTS) ? superProductivity : accounts));
}

/** Whether `id` is Super Productivity's as an app, from Flathub, a package or a snap; or its window's class, all an
 * AppImage without an entry of its own has. */
export function isSuperProductivity(id) {
    return /super[-_ ]?productivity/i.test(id ?? '');
}

/** The task being timed in one of isled's `lists`, with its list's colour; or null. */
export function trackedOf(lists) {
    const list = lists.find(({tracked}) => tracked);
    return list ? {...list.tracked, color: readable(list.tracked.color)} : null;
}

/** How long `tracked` was timed by `now`, and what `share` (0 to 1) of its estimate that is, null without one. */
export function spentNow({spent_ms: spent, estimate_ms: estimate, at_ms: at}, now) {
    const ms = spent + Math.max(0, now - at);
    return {ms, share: estimate > 0 ? Math.min(1, ms / estimate) : null};
}

/** What the closed island shows of the task being timed on each side of its clock, from its start to its end. `leads`:
 * no recording or call comes before it; else it is all on the right. `titled`: with its title, which takes the left,
 * its mark by its time. Without, its mark is there, after the cover of the `music` playing: that balances the time; or,
 * with an agent on the right (`beside`), its mark and its time, as the timer's. */
export function timedParts({leads, titled, music, beside = false}) {
    if (!leads)
        return {left: [], right: ['mark', 'time']};
    if (titled)
        return {left: ['title'], right: ['mark', 'time']};
    if (beside)
        return {left: ['mark', 'time'], right: []};
    return {left: music ? ['cover', 'mark'] : ['mark'], right: ['time']};
}

/** The most the timed task's title takes: as much as the side opposite, `beside`, so neither looks empty; but `least`,
 * under which it could not be read. */
export function titleRoom(beside, least) {
    return Math.max(least, beside);
}

/** Whether `task` is the one being timed. */
export function isTracked(task) {
    return task.group.tracked?.task === task.id;
}

/** Every list with its open tasks: `lists` as isled has them, then this computer's `reminders` when there are any, or
 * nothing else, or new ones go there (`into`). Each task knows its list (`group`) and has a `key` no other has. */
export function groupsOf(reminders, lists, into = '') {
    const named = lists.map(({name}) => name);
    const groups = lists.map(({tasks, color, name, account, ...list}) => {
        // Google calls everyone's first list the same: two accounts' are told apart by whose they are.
        const shared = named.filter(each => each === name).length > 1 && account;
        // Without a name its account is gone from the desktop: Settings can turn it off.
        const shown = !name ? 'Removed list' : shared ? `${name} · ${account.split('@')[0]}` : name;
        return {...list, name: shown, account, color: readable(color), gone: !name && list.state === 'unavailable', tasks};
    });
    const open = reminders.filter(({done}) => !done).sort((a, b) => a.id - b.id);
    if (open.length || !groups.length || into === LOCAL) {
        groups.push({
            id: LOCAL, name: 'On this computer', account: '', color: GREY, state: 'ready',
            can: {add: true, complete: true, rename: true, remove: true},
            tasks: open.map(({id, title}) => ({id, title, due: null, recurring: false})),
        });
    }
    return groups.map(group => {
        const whole = {...group};
        whole.tasks = group.tasks.map(task => ({...task, key: `${group.id}\n${task.id}`, group: whole}));
        return whole;
    });
}

/** Whether `task` is one for `today` ("YYYY-MM-DD"): due by then, or this computer's, which have no day. */
function isForToday(task, today) {
    return task.due ? task.due.day <= today : task.group.id === LOCAL;
}

/** Soonest due first, those without a day last; alike ones as their lists have them. */
function byDue(a, b) {
    const when = ({due}) => (due ? `${due.day} ${due.time ?? ''}` : '~');
    const [first, second] = [when(a), when(b)];
    return first < second ? -1 : first > second ? 1 : 0;
}

/** The tasks to show: all the `picked` list has left, or of every list what `show` says ("today" or "all"). */
export function shownTasks(groups, {show, today, picked = null}) {
    const group = groups.find(({id}) => id === picked);
    if (group)
        return [...group.tasks];
    return groups.flatMap(({tasks}) => tasks).filter(task => show === 'all' || isForToday(task, today) || isTracked(task)).sort(byDue);
}

/** Those of `tasks` to draw, and how many are `left` out. */
export function drawn(tasks) {
    const most = tasks.some(({group}) => group.id !== LOCAL) ? MOST_DRAWN : tasks.length;
    return {tasks: tasks.slice(0, most), left: Math.max(0, tasks.length - most)};
}

/** The lists with something to show, each with how much. */
export function withPending(groups, {show, today}) {
    return groups.map(group => ({group, count: shownTasks([group], {show, today}).length})).filter(({count}) => count);
}

/** How the page is laid out: as chosen in Settings, else one list for one account, or lists beside the tasks for more
 * accounts, or Super Productivity's projects. */
export function layoutOf(chosen, groups) {
    if (groups.every(({id}) => id === LOCAL))
        return 'list';
    if (LAYOUTS.includes(chosen))
        return chosen;
    if (groups.filter(({id}) => id.startsWith(PROJECTS)).length > 1)
        return 'split';
    return new Set(groups.map(({id, account}) => (id === LOCAL ? LOCAL : `at ${account}`))).size > 1 ? 'split' : 'list';
}

/** Whether `group` failed: not merely still loading. */
function isOut({state}) {
    return state !== 'ready' && state !== 'loading';
}

/** Why a list that is out shows no count, in a word or two. */
export function stateWord({id, state}) {
    if (id.startsWith(PROJECTS))
        return {'signed-out': 'No token', locked: 'Locked', offline: 'Closed'}[state] ?? 'Offline';
    return state === 'signed-out' ? 'Sign in' : 'Offline';
}

/** The figures beside the lists: `every`, how many `view` shows of them all; `lists`, for each, all it has left, as
 * looking into it shows, or why it is out. `gone` holds the keys of those done here and not yet in their account. */
export function countsOf(groups, {show, today}, gone = new Set()) {
    const left = tasks => tasks.filter(({key}) => !gone.has(key)).length;
    return {
        every: left(shownTasks(groups, {show, today})),
        lists: groups.map(group => (isOut(group) ? stateWord(group) : left(group.tasks))),
    };
}

/** What to say of the lists that are out of reach; empty with none. */
export function outOfReach(groups) {
    const out = groups.filter(isOut);
    const [first] = out;
    if (!first)
        return '';
    // They fail together: one thing to say, not one a project.
    if (out.every(({id}) => id.startsWith(PROJECTS))) {
        return {
            'signed-out': 'Paste Super Productivity’s access token in Isle’s Settings',
            locked: 'Unlock your keyring, which holds Super Productivity’s access token',
            offline: 'Super Productivity isn’t open, or its local REST API is off',
        }[first.state] ?? 'Super Productivity isn’t answering';
    }
    if (first.gone)
        return 'A list’s account was removed · turn it off in Settings';
    if (first.state === 'signed-out' && !first.id.startsWith(PROJECTS))
        return `Sign in to ${first.account} again in Online Accounts`;
    return out.length > 1 ? `${out.length} lists are out of reach` : `${first.name} is out of reach`;
}

/** Whether `group`'s tasks can be changed now, as far as `can` (add, complete, rename, remove, due, track) goes. */
export function allows(group, can) {
    return group.state === 'ready' && group.can[can];
}

/** Whether Isle may do `can` to `task` now; a repeating one only its own app completes, as it makes the next. */
export function mayChange(task, can) {
    return allows(task.group, can) && !task.recurring;
}

/** The list a new reminder goes to: the one it is `sent` to on the page while it takes one, else the `picked` one, else
 * the one chosen in Settings (`into`) while it takes one, else this computer's, else the first that takes one; null when
 * none does. */
export function target(groups, picked, into = '', sent = null) {
    const chosen = groups.find(({id}) => id === sent);
    if (chosen && allows(chosen, 'add'))
        return chosen;
    const group = groups.find(({id}) => id === picked);
    if (group)
        return allows(group, 'add') ? group : null;
    return groups.find(each => each.id === into && allows(each, 'add')) ?? groups.find(({id}) => id === LOCAL) ??
        groups.find(each => allows(each, 'add')) ?? null;
}

/** Whether one added to `group`, due on `day` ("" for never), is among what is on show. */
export function holds({show, today, picked}, group, day) {
    if (picked !== null)
        return group.id === picked;
    return show === 'all' || isForToday({due: day ? {day} : null, group}, today);
}

/** The day `days` after `day`. Counted at noon in UTC, which no change of clocks moves. */
function dayAfter(day, days) {
    return new Date(Date.parse(`${day}T12:00Z`) + days * 86400000).toISOString().slice(0, 10);
}

/** The days most often picked, "" for none. Next week is its first day (`weekStart`, 0 for Sunday), or the one after
 * where that is tomorrow. */
export function dueChoices(today, weekStart) {
    const ahead = (weekStart - new Date(`${today}T12:00Z`).getUTCDay() + 7) % 7;
    return [
        {name: 'Today', day: today},
        {name: 'Tomorrow', day: dayAfter(today, 1)},
        {name: 'Next week', day: dayAfter(today, ahead < 2 ? ahead + 7 : ahead)},
        {name: 'No date', day: ''},
    ];
}

/** Days from `today` to `day`. Counted at noon in UTC, which no change of clocks moves. */
function daysTo(day, today) {
    return Math.round((Date.parse(`${day}T12:00Z`) - Date.parse(`${today}T12:00Z`)) / 86400000);
}

/** When a task is due, in a word or two, and whether that day has passed; `clock` writes a time ("16:30") as the
 * user's clock does. */
export function dueLabel(due, today, clock = time => time) {
    if (!due)
        return {text: '', late: false};
    const away = daysTo(due.day, today);
    const [year, month, day] = due.day.split('-').map(Number);
    let text = `${day} ${MONTHS[month - 1]}`;
    if (away === 0)
        text = due.time ? clock(due.time) : 'Today';
    else if (Math.abs(away) === 1)
        text = away > 0 ? 'Tomorrow' : 'Yesterday';
    else if (away > 1 && away < 7)
        text = DAYS[new Date(`${due.day}T12:00Z`).getUTCDay()];
    else if (Math.abs(away) > 300)
        text += ` ${year}`;
    return {text, late: away < 0};
}

/** `count` as the closed island writes it. */
function figure(count) {
    return count > MOST ? `${MOST}+` : String(count);
}

/** How many tasks are left in all, as one figure, and the colours (a few at most) of the lists they are in; or null with
 * nothing left to do. */
export function countTotal(groups, view) {
    const pending = withPending(groups, view);
    if (!pending.length)
        return null;
    return {
        dots: pending.slice(0, DOTS).map(({group}) => group.color),
        text: figure(pending.reduce((sum, {count}) => sum + count, 0)),
    };
}

/** What the closed island shows beside the clock: dots and a figure each side, or null with nothing left to do. Both
 * sides always hold something, so the time stays in the middle of what is seen. */
export function closedCount(groups, {show, today}) {
    const pending = withPending(groups, {show, today});
    if (!pending.length)
        return null;
    if (pending.length === 2) {
        const [left, right] = pending.map(({group, count}) => ({dots: [group.color], text: figure(count)}));
        return {left, right};
    }
    const {dots, text} = countTotal(groups, {show, today});
    return {left: {dots, text: ''}, right: {dots: [], text}};
}
