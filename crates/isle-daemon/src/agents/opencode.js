// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian
// Written by Isle, which replaces or deletes this whole file: turn OpenCode off in Isle's Settings to take it out.

import {spawn} from 'node:child_process';

const ISLED = '@ISLED@';
const LIVE = '@LIVE@' === 'true';

/** OpenCode's tools by the names isled knows, and what of their input it may hear: never contents. */
const TOOLS = {
    bash: 'Bash', edit: 'Edit', write: 'Write', read: 'Read', grep: 'Grep', glob: 'Glob', webfetch: 'WebFetch',
    websearch: 'WebSearch', task: 'Task', apply_patch: 'apply_patch', question: 'AskUserQuestion', plan_exit: 'ExitPlanMode',
};
/** How long steps wait for others, to go to one isled (ms). */
const TOGETHER = 50;
const heard = ({command, filePath, url} = {}) => ({command, file_path: filePath, url});

/** Tells isled each step of OpenCode's sessions, and hands OpenCode what the user answers on the island. OpenCode
 * asks in its terminal all along, and whichever is answered first counts. Nothing here may stop OpenCode. */
export const Isle = async ({client, directory}) => {
    const parents = new Map(); // a subagent's session: the one that started it
    const titles = new Map(); // a session: its title, once it has one of its own
    const models = new Map(); // a session: the model that answers in it
    const busy = new Set();
    const over = new Set(); // sessions whose turn was stopped or failed: going idle is no "done"
    const calls = new Map(); // a tool call under way: its session, and what isled was told of it
    const asking = new Map(); // a request: the isled that waits for its answer
    const saying = new Map(); // a session: its last message, and what it says
    const listening = new Set(); // sessions with an isled that waits for what the user writes on the island
    const asked = new Map(); // a session: the agent and the model the user last wrote to
    let last = 0; // when the last step was: each comes after it, however long its isled takes to start

    const from = id => {
        let session = id;
        while (parents.has(session))
            session = parents.get(session);
        return {session_id: session, cwd: directory, ...session === id ? {session_title: titles.get(id), model: models.get(id)} : {agent_id: id}};
    };

    /** Runs isled with what it is told; `answered` gets what it prints. */
    const run = (told, answered = null, before = []) => {
        const child = spawn(ISLED, [...before, '--agent-hook', 'opencode'], {stdio: ['pipe', answered ? 'pipe' : 'ignore', 'ignore']});
        let said = '';
        child.stdout?.on('data', data => (said += data));
        child.on('error', () => {});
        child.on('close', () => answered?.(said));
        child.stdin.on('error', () => {});
        child.stdin.end(JSON.stringify(told));
        return child;
    };
    const told = (id, name, payload = {}) => {
        last = Math.max(last + 1, Date.now());
        return {hook_event_name: name, at: last, ...from(id), ...payload};
    };

    // Many tools at once are many steps, and an isled each would hold OpenCode up: those that come close together share one.
    let waiting = [];
    let timer = null;
    const flush = () => {
        clearTimeout(timer);
        timer = null;
        const steps = waiting;
        waiting = [];
        try {
            if (steps.length)
                run(steps);
        } catch {
            // Too many files or programs open: Isle misses these, OpenCode goes on.
        }
    };
    const step = (...args) => {
        if (!LIVE)
            return;
        waiting.push(told(...args));
        timer ??= setTimeout(flush, TOGETHER);
    };
    /** Tells at once, as what the user should hear of must be told before OpenCode ends. */
    const tell = (...args) => {
        waiting.push(told(...args));
        flush();
    };

    const begin = (id, call, tool_name, tool_input) => {
        if (!call || calls.has(call))
            return;
        calls.set(call, {id, tool_name, tool_input});
        step(id, 'PreToolUse', {tool_use_id: call, tool_name, tool_input});
    };

    /** Asks on the island; `reply` hands OpenCode the answer, if one comes before its terminal's. */
    const ask = (request, tool_name, tool_input, reply) => {
        const {id, sessionID, tool} = request;
        begin(sessionID, tool?.callID, tool_name, tool_input);
        // The call ends as the one that was asked about.
        if (calls.has(tool?.callID))
            Object.assign(calls.get(tool.callID), {tool_name, tool_input});
        flush();
        const child = run(told(sessionID, 'PermissionRequest', {tool_name, tool_input}), said => {
            if (!asking.delete(id))
                return;
            let decision = null;
            try {
                decision = JSON.parse(said).hookSpecificOutput.decision;
            } catch {
                // No answer: the terminal goes on asking.
            }
            if (decision)
                Promise.resolve(reply(decision)).catch(() => {});
            else
                tell(sessionID, 'Notification', {notification_type: 'permission_prompt', message: 'OpenCode needs you'});
        });
        asking.set(id, {child, tool_name, tool_input});
    };
    /** Says `text` to session `id` as the user would: to the same agent, so one that only plans still does. OpenCode puts
     * it after its turn if it is at work. One it does not take is left in its terminal's own field, not lost. */
    const say = async (id, text) => {
        const parts = [{type: 'text', text}];
        const {error} = await client.session.promptAsync({path: {id}, body: {...asked.get(id), parts}}).catch(error => ({error}));
        if (error)
            await client.tui?.appendPrompt?.({body: {text}}).catch(() => {});
    };
    /** Waits for what the user writes on the island to session `id`. */
    const listen = id => {
        if (!LIVE || !client.session.promptAsync || parents.has(id) || listening.has(id))
            return;
        listening.add(id);
        run(from(id), said => {
            listening.delete(id);
            // Isle is not there, or messages are off: looked at again at its next turn.
            if (!said)
                return;
            say(id, said);
            listen(id);
        }, ['--listen']);
    };
    const settled = ({sessionID, requestID}, stopped) => {
        const request = asking.get(requestID);
        asking.delete(requestID);
        request?.child.kill();
        if (stopped)
            over.add(sessionID);
        // In the terminal: what it allowed may take long to be done.
        else if (request)
            step(sessionID, 'PermissionReplied', {tool_name: request.tool_name, tool_input: request.tool_input});
    };

    const permission = request => {
        const {id, sessionID, permission: kind, metadata = {}} = request;
        // Of any other, OpenCode tells its plugins less than its terminal shows: isled leaves it to that.
        let name = kind, input = {};
        if (kind === 'bash')
            [name, input] = ['Bash', {command: metadata.command}];
        // A patch may move a file elsewhere, which its diff does not say.
        else if (kind === 'edit' && !metadata.files?.some(({type, movePath}) => type === 'move' || movePath))
            [name, input] = ['Edit', {file_path: metadata.filepath, diff: metadata.diff}];
        else if (kind === 'webfetch')
            [name, input] = ['WebFetch', {url: metadata.url}];
        if (Object.values(input).some(value => typeof value !== 'string' || !value))
            input = {};
        ask(request, name, input, ({behavior}) => client.postSessionIdPermissionsPermissionId({
            path: {id: sessionID, permissionID: id}, body: {response: behavior === 'allow' ? 'once' : 'reject'},
        }));
    };

    const question = request => {
        // An answer of one's own can't be told apart from a choice on the island: not where it is not taken.
        if (!client._client || request.questions.some(({custom}) => custom === false))
            return;
        const questions = request.questions.map(({multiple, ...rest}) => ({...rest, multiSelect: Boolean(multiple)}));
        ask(request, 'AskUserQuestion', {questions}, ({behavior, updatedInput}) => behavior === 'allow' && client._client.post({
            url: '/question/{requestID}/reply', path: {requestID: request.id}, headers: {'Content-Type': 'application/json'},
            body: {answers: questions.map(each => [updatedInput.answers[each.question]].flat())},
        }));
    };

    const part = ({sessionID, messageID, type, tool, callID, text, state}) => {
        if (type === 'text' && saying.get(sessionID)?.message === messageID)
            saying.get(sessionID).text = text.slice(0, 2000);
        // One stopped still tells how its call ended, after its turn is over.
        if (type !== 'tool' || tool === 'todowrite' || state.status === 'pending' || !busy.has(sessionID))
            return;
        begin(sessionID, callID, TOOLS[tool] ?? tool, heard(state.input));
        if (!['completed', 'error'].includes(state.status) || !calls.has(callID))
            return;
        const {tool_name, tool_input} = calls.get(callID);
        calls.delete(callID);
        step(sessionID, state.status === 'error' ? 'PostToolUseFailure' : 'PostToolUse', {tool_use_id: callID, tool_name, tool_input});
    };

    const ended = id => {
        busy.delete(id);
        for (const [call, {id: by}] of calls) {
            if (by === id)
                calls.delete(call);
        }
        if (parents.has(id))
            step(id, 'SubagentStop');
        else if (!over.has(id))
            tell(id, 'Stop', {last_assistant_message: saying.get(id)?.text ?? ''});
        else if (over.delete(id))
            step(id, 'Interrupt');
        saying.delete(id);
    };

    const events = {
        'session.created': ({info}) => {
            if (!info.parentID) {
                step(info.id, 'SessionStart');
                return listen(info.id);
            }
            parents.set(info.id, info.parentID);
            step(info.id, 'SubagentStart', {agent_type: info.agent ?? ''});
        },
        'session.updated': ({info}) => {
            if (info.parentID)
                parents.set(info.id, info.parentID);
            // Until it has one, OpenCode names it by the time it began.
            else if (info.title && !info.title.startsWith('New session - '))
                titles.set(info.id, info.title);
        },
        'session.deleted': ({info}) => {
            titles.delete(info.id);
            models.delete(info.id);
            asked.delete(info.id);
            if (!parents.delete(info.id))
                step(info.id, 'SessionEnd');
        },
        'session.status': ({sessionID, status}) => {
            if (status.type === 'idle')
                return busy.has(sessionID) && ended(sessionID);
            if (status.type !== 'busy' || busy.has(sessionID))
                return;
            busy.add(sessionID);
            over.delete(sessionID);
            if (!parents.has(sessionID)) {
                step(sessionID, 'UserPromptSubmit');
                listen(sessionID);
            }
        },
        'session.error': ({sessionID, error}) => {
            if (!busy.has(sessionID))
                return;
            const stopped = error?.name === 'MessageAbortedError';
            if (stopped || parents.has(sessionID))
                return over.add(sessionID);
            busy.delete(sessionID);
            step(sessionID, 'StopFailure', {error: error?.name ?? ''});
        },
        'session.compacted': ({sessionID}) => step(sessionID, 'PostCompact'),
        'message.updated': ({info}) => {
            const model = info.modelID ?? info.model?.modelID;
            if (model)
                models.set(info.sessionID, model);
            if (info.role === 'user' && info.agent)
                asked.set(info.sessionID, {agent: info.agent, ...info.model && {model: {providerID: info.model.providerID, modelID: info.model.modelID}}});
            if (info.role === 'assistant' && saying.get(info.sessionID)?.message !== info.id)
                saying.set(info.sessionID, {message: info.id, text: ''});
        },
        'message.part.updated': event => part(event.part),
        'todo.updated': ({sessionID, todos}) => step(sessionID, 'PreToolUse',
            {tool_name: 'update_plan', tool_input: {plan: todos.filter(({status}) => status !== 'cancelled').map(({status}) => ({status}))}}),
        'permission.asked': permission,
        'permission.replied': event => settled(event, event.reply === 'reject'),
        'question.asked': question,
        'question.replied': event => settled(event, false),
        'question.rejected': event => settled(event, true),
    };
    return {
        event: async ({event}) => {
            try {
                events[event.type]?.(event.properties);
            } catch {
                // Another OpenCode's events may be shaped otherwise: Isle misses one, OpenCode goes on.
            }
        },
    };
};
