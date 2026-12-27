// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

/** An answer under way: which question shows, and what is picked or typed for each. Nothing here changes in
 * place: each step gives the next one, so the card, the page and the tests see the same. */

/** The longest answer or comment, as isle-core takes it (`MAX_OWN`). */
export const MAX_OWN = 2000;
/** A card that just came takes no press for this long (ms): one meant for what was there before. */
export const SETTLE_MS = 500;
/** Lines of a long plan in one label. */
const ROWS = 100;

export function begin(ask) {
    return {at: 0, answers: (ask.questions ?? []).map(() => ({picked: [], own: null}))};
}

/** Choice `index` pressed: the one picked, or one more of several. */
export function pick(ask, draft, index) {
    const {many, choices} = ask.questions[draft.at];
    if (!Number.isInteger(index) || index < 0 || index >= choices.length)
        return draft;
    const {picked, own} = draft.answers[draft.at];
    if (!many)
        return put(draft, {picked: [index], own: null});
    const next = picked.includes(index) ? picked.filter(each => each !== index) : [...picked, index].sort((a, b) => a - b);
    return put(draft, {picked: next, own});
}

/** The user's own words: instead of a choice, or beside the picked ones where several may be. */
export function type(ask, draft, text) {
    const own = text.trim() ? [...text].slice(0, MAX_OWN).join('') : null;
    const {many} = ask.questions[draft.at];
    const {picked} = draft.answers[draft.at];
    return put(draft, {picked: many || !own ? picked : [], own});
}

function put(draft, answer) {
    return {...draft, answers: draft.answers.map((each, index) => index === draft.at ? answer : each)};
}

export function answered({picked, own}) {
    return picked.length > 0 || own !== null;
}

/** Whether the answer to question `at` can go: there is one, or, in a connector's form, one its field takes (isled checks it
 * anew). */
export function fits(ask, draft, at) {
    const answer = draft.answers[at];
    const field = ask.fields?.[at];
    if (!field || !answered(answer))
        return answered(answer) || Boolean(field?.optional);
    const {kind, least, most} = field;
    const {picked, own} = answer;
    const within = value => value >= (least ?? -Infinity) && value <= (most ?? Infinity);
    if (kind === 'words')
        return own !== null && within([...own].length);
    if (kind === 'number' || kind === 'integer') {
        const number = (kind === 'integer' ? /^-?(0|[1-9]\d*)$/ : /^-?(0|[1-9]\d*)(\.\d+)?$/).test(own?.trim() ?? '') ? Number(own) : NaN;
        return within(number);
    }
    return own === null && (!ask.questions[at].many || within(picked.length));
}

/** What a field takes, in a few words under it: "" for nothing to say. */
export function takes({kind, optional, least, most}) {
    const some = least !== null || most !== null;
    const range = least !== null && most !== null ? `${least} to ${most}` : least !== null ? `at least ${least}` : `up to ${most}`;
    const limits = !some ? '' : kind === 'words' ? `${range} characters` : kind === 'choice' ? `pick ${range}` : range;
    const what = {number: 'a number', integer: 'a whole number'}[kind] ?? '';
    const text = [what, limits, optional && 'optional'].filter(Boolean).join(', ');
    return text && text[0].toUpperCase() + text.slice(1);
}

/** Moves by `step` questions, no further than the first with no answer. */
export function move(ask, draft, step) {
    const open = draft.answers.findIndex((_each, at) => !fits(ask, draft, at));
    const last = open < 0 ? draft.answers.length - 1 : open;
    return {...draft, at: Math.max(0, Math.min(last, draft.at + step))};
}

/** Whether one press answers all: a single question where one is picked, with nothing to look at first, which can't be left
 * out. */
export function answersAtOnce(ask) {
    return ask.questions?.length === 1 && !ask.fields?.[0].optional && ask.questions[0].choices.length > 0 && !ask.questions[0].many && !ask.questions[0].choices.some(choice => choice.preview);
}

/** What `Answer` takes, or null while a question has no answer. */
export function reply(ask, draft) {
    return draft.answers.length && draft.answers.every((_each, at) => fits(ask, draft, at)) ? {kind: 'answers', answers: draft.answers} : null;
}

/** Whether the end of a plan has been on screen: only then can it be approved. */
export function readWhole({value, page, upper}) {
    return upper > 0 && value + page >= upper - 1;
}

export function settled(shownAt, now) {
    return now - shownAt >= SETTLE_MS;
}

/** A plan's lines as what they are, marks taken off headings and lists alone: {kind: heading | item | code | text, text,
 * mark, depth}. Text in a row is one block, so a long plan is few; past `most` blocks, the rest is
 * as written. None is over `ROWS` lines: a label taller than a texture is not drawn. */
export function planBlocks(text, most = 120) {
    const blocks = [];
    let rows = 0; // of the last block
    const add = (kind, line, more = {}) => {
        const last = blocks.at(-1);
        rows = last?.kind === kind && ['code', 'text'].includes(kind) && rows < ROWS ? rows + 1 : 1;
        if (rows > 1)
            last.text += `\n${line}`;
        else
            blocks.push({kind, text: line, ...more});
    };
    const lines = text.trimEnd().split('\n');
    let code = null; // the marks that end it
    for (const [at, raw] of lines.entries()) {
        const line = raw.trimEnd();
        if (blocks.length >= most) {
            for (let row = at; row < lines.length; row += ROWS)
                blocks.push({kind: 'code', text: lines.slice(row, row + ROWS).join('\n')});
            break;
        }
        const [, marks, after] = /^\s*(`{3,}|~{3,})(.*)$/.exec(line) ?? [];
        // What ends code has nothing after it, and a line with marks on both sides is text.
        if (marks && (code ? !after && marks.startsWith(code) : !after.includes('`'))) {
            code = code ? null : marks;
            // Between two pieces of code, or after one: the next text starts anew.
            blocks.push({kind: 'end'});
            // A word there is the code's language; more is for the reader to see.
            if (!/^\s*[\w+#.-]*$/.test(after))
                add('code', line);
            continue;
        }
        const heading = !code && /^#{1,6}\s+(\S.*)/.exec(line);
        const item = !code && /^(\s*)([-*+]|\d{1,4}[.)])\s+(\S.*)/.exec(line);
        if (code)
            add('code', raw);
        else if (heading)
            add('heading', heading[1]);
        else if (item)
            add('item', item[3], {mark: /\d/.test(item[2]) ? item[2] : '•', depth: Math.min(4, Math.floor(item[1].replaceAll('\t', '    ').length / 2))});
        else if (line.trim())
            add('text', line.trim());
        else
            blocks.push({kind: 'end'});
    }
    return blocks.filter(({kind}) => kind !== 'end');
}

/** An edit's lines as they show: {kind, sign, number, text}, numbered as in the file before (what stays or goes) and
 * after (what comes); `number` is null when the place is not known. */
export function changeLines({from, lines}) {
    let [before, after] = [from, from];
    return lines.map(({kind, text}) => {
        const number = from === null ? null : kind === 'added' ? after : before;
        if (from !== null) {
            before += kind === 'added' ? 0 : 1;
            after += kind === 'removed' ? 0 : 1;
        }
        return {kind, number, sign: {added: '+', removed: '−'}[kind] ?? ' ', text};
    });
}

/** What Always would keep: in words for a rule that is one command or how it starts, with the command as `code`; any other
 * as the agent words it, as what it allows must never sound like less. */
export function alwaysKeeps(rule) {
    const [, command, starts, where] = /^Bash\(([^`()*]*[^`()*:\s])(:\*| \*)?\), (for this session|in this project|in every project)$/.exec(rule) ?? [];
    if (!command)
        return `Always keeps: ${rule}`;
    return `Always allows ${starts ? 'commands that start with ' : ''}\`${command}\`, ${where}`;
}

/** `text` in parts, {text, code}: what is between two single marks is code, and any other mark is one of its characters. */
export function inline(text) {
    return text.split(/(?<!`)`([^`\n]+)`(?!`)/).map((part, at) => ({text: part, code: at % 2 === 1})).filter(part => part.text);
}

const EDITS = /^(Edit|MultiEdit|Write|NotebookEdit)$/;
const SHELLS = /^(bash|shell|exec_command|local_shell)$/i;

/** Whether a permission is for a file whose change could not be shown whole: Allow would be blind to it. */
export function blind({kind, tool}) {
    return kind === 'command' && EDITS.test(tool);
}

export function isShell({tool}) {
    return SHELLS.test(tool);
}

/** What `ask` asks for, as its card's title; a file's name as `code`. */
export function wants(ask) {
    if (ask.kind === 'plan')
        return 'Has a plan';
    if (ask.kind === 'change')
        return `Wants to ${ask.change.removed || ask.change.from !== 1 ? 'edit' : 'write'} \`${fileName(ask.path)}\``;
    return isShell(ask) ? 'Wants to run a command' : blind(ask) ? 'Wants to edit a file' : `Wants to use ${ask.tool}`;
}

const fileName = path => path.split('/').at(-1);

/** The same in a line of the sessions' list: a command by its program alone, as its steps say it, for what it is given may be secret. */
export function brief(ask) {
    if (ask.kind === 'questions')
        return `Asks: ${ask.questions[0].text}`;
    if (ask.kind === 'form')
        return `Asks: ${ask.text.trim().split('\n')[0]}`;
    if (ask.kind === 'command' && isShell(ask)) {
        const program = ask.input.trim().split(/\s+/).find(word => !word.includes('='))?.split('/').at(-1) ?? '';
        return /^[\w.+-]{1,32}$/.test(program) ? `Wants to run ${program}` : wants(ask);
    }
    return wants(ask).replaceAll('`', '');
}

/** What the letter `key` answers to `ask`; null for none. Always has no letter: it is for more than this once. */
export function letter({kind}, key) {
    const letters = {command: {a: 'allow', d: 'deny'}, change: {a: 'allow', d: 'deny'}, plan: {a: 'approve'}}[kind];
    return letters?.[key.toLowerCase()] ?? null;
}

/** How much an edit changes, in a few words. */
export function changeSize({added, removed, every}) {
    const size = [added && `+${added}`, removed && `−${removed}`].filter(Boolean).join(' ');
    return every ? `Every match · ${size}` : size;
}

/** `path` as seen from the agent's folder; whole when it is elsewhere. */
export function pathIn(folder, path) {
    const inside = folder && path.startsWith(`${folder.replace(/\/+$/, '')}/`) && !path.split('/').includes('..');
    return inside ? path.slice(folder.replace(/\/+$/, '').length + 1) : path;
}

/** Whether what the user answered got to its agent, by what `Daemon.attempt` says of it: `Resolve` tells whether anyone
 * waited; isled gone tells nothing. */
export function wasTaken({result, error}) {
    return !error && Boolean(result) && result[0] !== false;
}
