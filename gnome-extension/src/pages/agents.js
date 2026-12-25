// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Atk from 'gi://Atk';
import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {AgentMark, agentLogo} from '../agentMarks.js';
import {MAX_MESSAGE, TAKES_MESSAGES, agentOf, appName, doing, helpers, keyOf, lasted, limits, markOf, mostUsed, nameOf, opensIn, progress, sent, share, sorted, withWritten} from '../agentRules.js';
import {VERTICAL} from '../compat.js';
import * as Format from '../format.js';
import * as Palette from '../palette.js';
import * as Theme from '../theme.js';
import {label, pressable} from '../widgets.js';
import {Page} from './page.js';
import {Bar} from './usage.js';

/** The lines of what a session does, each this tall, and what is over and under them, in CSS pixels. */
const LINE_HEIGHT = 20;
const AROUND_LINES = 64;
/** The field to write to it, with the space over it; and how long what became of a message shows (ms). */
const FIELD_HEIGHT = 40;
const TOLD_FOR = 6000;
/** Its tasks and its plan's limits, in numbers, at most this many together; coloured as the rings that show them closed. */
const MAX_STATS = 3;
const LEVELS = {normal: Palette.WHITE, warn: Palette.ORANGE, critical: Palette.RED};

/** The last `count` of `list`. */
const lastOf = (list, count) => (count > 0 ? list.slice(-count) : []);

/** The Agents page: the sessions at the left, and at the right what the one picked is doing. There only while an agent has
 * a session open. Signals: `seen`, what is over has been looked at; `open-session`, to go to the session, in its terminal or app;
 * `answer-session`, to answer what it asks. `send(session, text)` sends it a message: {reads} or {error}. */
export const AgentsPage = GObject.registerClass({
    Signals: {
        'seen': {},
        'open-session': {param_types: [GObject.TYPE_JSOBJECT]},
        'answer-session': {param_types: [GObject.TYPE_JSOBJECT]},
    },
}, class AgentsPage extends Page {
    /** `canOpen` says whether there is a way to a session. */
    _init(daemon, settings, {canOpen, send}, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-agents',
            layout_manager: new Clutter.BinLayout(),
            height,
        });
        this.name = 'agents';
        this._settings = settings;
        this._canOpen = canOpen;
        this._sendTo = send;
        /** What is being written to each session, by its key, and what became of the last message to it. */
        this._drafts = new Map();
        this._told = new Map();
        this._sending = new Set();
        this._sessions = [];
        this._picked = null;
        this._available = false;
        this._answerable = new Set();

        const columns = new St.BoxLayout({style_class: 'isle-agent-columns', x_expand: true, y_expand: true});
        this.add_child(columns);
        this._list = new St.BoxLayout({...VERTICAL, style_class: 'isle-agent-list'});
        this._scroll = new St.ScrollView({
            style_class: 'isle-agent-list-scroll',
            hscrollbar_policy: St.PolicyType.NEVER,
            vscrollbar_policy: St.PolicyType.EXTERNAL,
            y_expand: true,
            // Its rows expand within it; it keeps its own width.
            x_expand: false,
        });
        this._scroll.set_child(this._list);
        columns.add_child(this._scroll);

        this._detail = new St.BoxLayout({...VERTICAL, style_class: 'isle-agent-detail', x_expand: true, y_expand: true});
        columns.add_child(this._detail);
        const head = new St.BoxLayout({style_class: 'isle-agent-head'});
        this._logo = new St.Bin({y_align: Clutter.ActorAlign.CENTER});
        this._title = label('', 'isle-agent-title');
        this._agent = label('', 'isle-agent-note', {x_expand: true});
        this._since = label('', 'isle-agent-time');
        for (const part of [this._logo, this._title, this._agent, this._since])
            head.add_child(part);
        this._detail.add_child(head);
        this._lines = new St.BoxLayout({...VERTICAL, y_expand: true});
        this._detail.add_child(this._lines);
        const foot = new St.BoxLayout({style_class: 'isle-agent-foot'});
        this._stats = new St.BoxLayout({style_class: 'isle-agent-stats', x_expand: true, y_align: Clutter.ActorAlign.END});
        this._stats.layout_manager.homogeneous = true;
        this._open = pressable(new St.Button({style_class: 'isle-pill isle-pill-small', can_focus: true, track_hover: true,
            y_align: Clutter.ActorAlign.CENTER}));
        this._open.connect('clicked', () => this.emit('open-session', this._session));
        this._answer = pressable(new St.Button({style_class: 'isle-pill isle-pill-small isle-pill-white', label: 'Answer', can_focus: true, track_hover: true,
            y_align: Clutter.ActorAlign.CENTER}));
        this._answer.connect('clicked', () => this.emit('answer-session', this._session));
        for (const part of [this._stats, this._open, this._answer])
            foot.add_child(part);
        this._detail.add_child(foot);
        this._detail.add_child(this._buildField());

        this.watch(['agentSessions'], () => this._update());
        this.watch(['usage'], () => this.active && this._session && this._drawStats(this._session));
        for (const key of ['agent-numbers', 'usage-resets'])
            settings.connectObject(`changed::${key}`, () => this.active && this._session && this._drawStats(this._session), this);
        settings.connectObject('changed::agent-messages', () => this.active && this._draw(), this);
        this._update();
    }

    /** A message to the session picked: Enter sends it. */
    _buildField() {
        this._write = new St.BoxLayout({style_class: 'isle-agent-write', visible: false});
        this._entry = new St.Entry({style_class: 'isle-entry isle-agent-field', can_focus: true, x_expand: true});
        this._note = label('', 'isle-agent-note', {visible: false});
        this._write.add_child(this._entry);
        this._write.add_child(this._note);
        const text = this._entry.clutter_text;
        text.max_length = MAX_MESSAGE;
        // Whoever it is written to stays picked, whichever session needs the user meanwhile.
        text.connect('key-focus-in', () => (this._picked = this._writesTo ?? this._picked));
        // One that is over was kept only for what was being typed.
        text.connect('key-focus-out', () => {
            if (this._sessions.some(({over}) => over))
                this.later('written', 0, () => this._update(), {keep: true});
        });
        text.connect('text-changed', () => {
            if (this._entry.text && this._writesTo)
                this._drafts.set(this._writesTo, this._entry.text);
            else
                this._drafts.delete(this._writesTo);
        });
        text.connect('activate', () => this._sendMessage());
        // A click takes the keyboard (see the controller's `_onFieldPress`); Esc gives it back.
        text.connect('key-press-event', (_text, event) => {
            if (event.get_key_symbol() !== Clutter.KEY_Escape)
                return Clutter.EVENT_PROPAGATE;
            this.emit('request-keyboard', false);
            return Clutter.EVENT_STOP;
        });
        return this._write;
    }

    /** Whether `session` can be written to from here. */
    _takes(session) {
        return this._settings.get_boolean('agent-messages') && TAKES_MESSAGES.includes(session.provider);
    }

    /** Whether the session of `key` is here and can be written to. */
    canWrite(key) {
        const session = this._sessions.find(each => keyOf(each) === key);
        return Boolean(session && this._takes(session));
    }

    /** Shows the session of `key`: the page opens on it, or turns to it. */
    pick(key) {
        this._picked = key;
        if (this.active)
            this._draw();
    }

    focusField() {
        if (this._write.visible)
            this._entry.grab_key_focus();
    }

    _drawField(session) {
        const key = keyOf(session);
        const takes = this._takes(session);
        if (takes !== this._write.visible) {
            this._write.visible = takes;
            this.emit('extra-height-changed');
        }
        // What was written to one never goes to another.
        if (this._writesTo !== key) {
            this._writesTo = key;
            this._entry.text = this._drafts.get(key) ?? '';
        }
        this._entry.hint_text = `Message ${appName(session.provider)}`;
        this._entry.accessible_name = `Message ${nameOf(session)}`;
        const told = this._told.get(key);
        this._note.text = told ?? '';
        this._note.visible = Boolean(told);
    }

    async _sendMessage() {
        const session = this._session;
        const key = session && keyOf(session);
        const text = this._entry.text.trim();
        if (!text || key !== this._writesTo || this._sending.has(key) || !this._takes(session))
            return;
        this._sending.add(key);
        const {reads, error} = await this._sendTo(session, text);
        this._sending.delete(key);
        if (this._destroyed)
            return;
        // Not taken, it stays to be sent again; nor does what was typed since go.
        if (!error && this._drafts.get(key)?.trim() === text) {
            this._drafts.delete(key);
            if (this._writesTo === key)
                this._entry.text = '';
        }
        this._told.set(key, error ?? sent(reads));
        this.later(`told:${key}`, TOLD_FOR, () => {
            this._told.delete(key);
            this._redrawField();
        });
        this._redrawField();
    }

    _redrawField() {
        if (this.active && this._session)
            this._drawField(this._session);
    }

    /** The sessions (their keys) with a question or a plan the island can answer. */
    set answerable(sessions) {
        this._answerable = sessions;
        // What it asks takes a press now, or no longer.
        this._linesKey = null;
        if (this.active)
            this._draw();
    }

    /** Only while an agent has a session open. */
    get available() {
        return !this.hidden && this._available;
    }

    /** One that waits for the user is worth opening on. */
    get relevant() {
        return this._sessions.some(({state}) => state === 'waiting');
    }

    /** The session picked, or the first. */
    get _session() {
        return this._sessions.find(session => keyOf(session) === this._picked) ?? this._sessions[0] ?? null;
    }

    onActivate() {
        this._draw();
        this.emit('seen');
    }

    onDeactivate() {
        // Next time it opens on the one that matters most by then.
        this._picked = null;
        this._told.clear();
    }

    /** The field takes no room from what the session does. */
    get extraHeight() {
        return this._write?.visible ? FIELD_HEIGHT : 0;
    }

    onPageHeight() {
        this._linesKey = null;
        if (this.active)
            this._draw();
    }

    warmUp() {
        this._draw();
    }

    _update() {
        const written = this._entry.clutter_text.has_key_focus() ? this._writesTo : null;
        this._sessions = withWritten(sorted(this.daemon.state.agentSessions ?? []), this._sessions, written);
        const here = new Set(this._sessions.map(keyOf));
        for (const key of [...this._drafts.keys()].filter(each => !here.has(each)))
            this._drafts.delete(key);
        if (this._writesTo && !here.has(this._writesTo)) {
            this._writesTo = null;
            this._entry.text = '';
        }
        const available = this._sessions.length > 0;
        if (available !== this._available) {
            this._available = available;
            this.emit('availability-changed');
        }
        if (!this.active)
            return;
        this._draw();
        this.emit('seen');
    }

    _draw() {
        this._drawList();
        const session = this._session;
        this._detail.visible = Boolean(session);
        if (!session)
            return;
        this._drawHead(session);
        this._drawField(session);
        this._drawLines(session);
        this._tick();
    }

    _drawList() {
        const picked = this._session && keyOf(this._session);
        const key = JSON.stringify([picked, this._sessions.map(session =>
            [keyOf(session), session.account, nameOf(session), markOf(session), session.done, session.total, doing(session)])]);
        if (key === this._listKey)
            return;
        this._listKey = key;
        // The rows stay, so the one with the keyboard keeps it and a mark that turns does not start over.
        const rows = new Map(this._list.get_children().map(row => [row._key, row]));
        this._sessions.forEach((session, at) => {
            const id = keyOf(session);
            const row = rows.get(id) ?? this._row(session);
            rows.delete(id);
            if (row.get_parent())
                this._list.set_child_at_index(row, at);
            else
                this._list.insert_child_at_index(row, at);
            row.checked = id === picked;
            row._mark.draw(markOf(session), session.state === 'working' ? share(session) : null);
            row._name.text = nameOf(session);
            row._tasks.text = session.total ? `${session.done}/${session.total}` : '';
            row._tasks.visible = session.total > 0;
            row.accessible_name = [row._name.text, session.title && session.project, this._agentName(session), session.model, doing(session), progress(session)].filter(Boolean).join(', ');
        });
        for (const row of rows.values())
            row.destroy();
    }

    _row(session) {
        const content = new St.BoxLayout({style_class: 'isle-agent-row-content', x_expand: true, x_align: Clutter.ActorAlign.FILL});
        const row = pressable(new St.Button({style_class: 'isle-task-list', child: content, can_focus: true, toggle_mode: true, x_expand: true}), {dims: true});
        row._key = keyOf(session);
        row._mark = new AgentMark();
        row._name = label('', 'isle-task-list-name', {x_expand: true});
        content.add_child(row._mark);
        content.add_child(row._name);
        row._tasks = label('', 'isle-agent-time');
        content.add_child(row._tasks);
        if (session.account)
            content.add_child(label(session.account, 'isle-agent-note'));
        content.add_child(agentLogo(session.provider, 12));
        // Reached with the keys past the edge, it comes on screen.
        row.connect('key-focus-in', () => {
            const {vadjustment} = this._scroll;
            const {y1, y2} = row.get_allocation_box();
            vadjustment.value = Math.max(y2 - vadjustment.page_size, Math.min(vadjustment.value, y1));
        });
        row.connect('clicked', () => {
            this._picked = row._key;
            this._draw();
        });
        return row;
    }

    _agentName({provider, account}) {
        return account ? `${appName(provider)} · ${account}` : appName(provider);
    }

    _drawHead(session) {
        if (this._logo._provider !== session.provider) {
            this._logo._provider = session.provider;
            this._logo.child = agentLogo(session.provider, 16);
        }
        this._title.text = nameOf(session);
        // The logo says which agent it is: its model says more.
        this._agent.text = [session.title && session.project, session.model ? session.account : this._agentName(session), session.model,
            session.helpers.length ? helpers(session.helpers.length) : ''].filter(Boolean).join(' · ');
        this._open.visible = !session.over && this._canOpen(session);
        this._open.label = `Open ${opensIn(session)}`;
        this._answer.visible = this._answerable.has(keyOf(session));
        this._answer.accessible_name = `Answer ${nameOf(session)}`;
        this._open.accessible_name = `Open ${this._title.text} in its ${session.in_app ? 'app' : 'terminal'}`;
        this._drawStats(session);
    }

    /** What its rings show, in numbers: its tasks, and how much of each of its plan's limits is used and until when. */
    _drawStats(session) {
        const shown = this._settings.get_boolean('agent-numbers');
        const tasks = shown ? share(session) : null;
        const marks = {warn: this._settings.get_int('usage-warn'), critical: this._settings.get_int('usage-critical')};
        const plan = !shown ? [] : mostUsed(limits(this.daemon.state.usage, agentOf(session), Date.now(), marks), MAX_STATS - (tasks === null ? 0 : 1));
        const shows = this._settings.get_string('usage-resets');
        const stats = [
            ...tasks === null ? [] : [{name: 'Tasks', value: `${session.done} of ${session.total}`, share: tasks, colour: Palette.GREEN}],
            ...plan.map(limit => ({name: limit.label, value: `${Math.round(limit.share * 100)}%`, share: limit.share, colour: LEVELS[limit.level],
                left: limit.resets ? Format.resets(limit.resets, {short: true, shows}) : ''})),
        ];
        const key = JSON.stringify(stats);
        if (key === this._statsKey)
            return;
        this._statsKey = key;
        this._stats.destroy_all_children();
        for (const {name, value, share: part, colour, left} of stats) {
            const stat = new St.BoxLayout({...VERTICAL, style_class: 'isle-agent-stat', x_expand: true, accessible_role: Atk.Role.LABEL,
                accessible_name: [`${name}: ${value}`, left && `resets ${shows === 'time' ? '' : 'in '}${left}`].filter(Boolean).join(', ')});
            const line = new St.BoxLayout({style_class: 'isle-agent-stat-line'});
            line.add_child(label(name, 'isle-agent-stat-name', {x_expand: true}));
            // Three leave no room for it.
            if (left && stats.length < MAX_STATS)
                line.add_child(label(`resets ${left}`, 'isle-agent-stat-name'));
            line.add_child(label(value, 'isle-agent-stat-value'));
            stat.add_child(line);
            stat.add_child(new Bar(part, 'normal', Theme.semantic(colour)));
            this._stats.add_child(stat);
        }
    }

    /** Its last steps, its subagents and, when no step says it, what it is at; or what it asks in its terminal. */
    _drawLines(session) {
        const room = Math.max(3, Math.floor((this.pageHeight - AROUND_LINES - (this._write.visible ? FIELD_HEIGHT : 0)) / LINE_HEIGHT));
        const working = session.state === 'working';
        const questions = session.questions ?? [];
        const subagents = session.helpers.slice(0, Math.max(1, Math.floor(room / 2)));
        // The step that asks is told by what it asks.
        const asked = session.asking ? session.steps.filter(({ended}) => ended !== null) : session.steps;
        const now = questions.length ? questions.flatMap(({text, choices}) => [{state: 'asking', text}, ...choices.length ? [{text: choices.join('  ·  ')}] : []])
            : working && (subagents.length || session.steps.some(({ended}) => ended === null)) ? [] : [{state: markOf(session), text: doing(session)}];
        const steps = lastOf(asked, Math.max(questions.length ? 0 : 1, room - subagents.length - now.length));
        const lines = [
            ...steps.map(({label: text, started, ended, failed}) =>
                ({state: ended === null ? session.state === 'waiting' ? 'idle' : 'working' : failed ? 'failed' : 'done', text, started, ended})),
            ...subagents.map(({name, doing: text}) => ({state: 'working', text: `${name || 'Subagent'}${text ? `: ${text}` : ''}`})),
            ...now,
        ].slice(0, room);
        const key = JSON.stringify([keyOf(session), lines]);
        if (key === this._linesKey)
            return;
        this._linesKey = key;
        this._lines.destroy_all_children();
        this._running = [];
        // What it asks is a way to answer it, as Answer is.
        let asking = null;
        if (questions.length && this._answerable.has(keyOf(session))) {
            asking = new St.BoxLayout({...VERTICAL, x_expand: true});
            this._question = pressable(new St.Button({style_class: 'isle-agent-question', child: asking, x_expand: true, can_focus: true, track_hover: true,
                accessible_name: `Answer ${nameOf(session)}`}));
            this._question.connect('clicked', () => this.emit('answer-session', this._session));
        }
        for (const {state, text, started, ended} of lines) {
            const over = ended !== null && ended !== undefined;
            const line = new St.BoxLayout({style_class: 'isle-agent-line'});
            const mark = new AgentMark();
            // The choices, under their question.
            mark.draw(state ?? 'idle');
            mark.opacity = !state ? 0 : over ? 140 : 255;
            line.add_child(mark);
            const words = label(text, over || !state ? 'isle-agent-step' : 'isle-agent-step now', {x_expand: true});
            words.clutter_text.ellipsize = Pango.EllipsizeMode.END;
            line.add_child(words);
            if (started !== undefined) {
                const time = label(over ? lasted(ended - started) : '', 'isle-agent-time');
                line.add_child(time);
                if (!over)
                    this._running.push([time, started]);
            }
            if (!asking || !now.some(each => each.text === text && each.state === state)) {
                this._lines.add_child(line);
                continue;
            }
            if (!this._question.get_parent())
                this._lines.add_child(this._question);
            asking.add_child(line);
        }
    }

    /** The times that run, each second while the page is on screen. */
    _tick() {
        const session = this._session;
        if (!session)
            return;
        const now = Date.now();
        this._since.text = lasted(now - session.since);
        for (const [time, started] of this._running ?? [])
            time.text = lasted(now - started);
        // How long until each limit resets.
        this._drawStats(session);
        if (this.active)
            this.later('tick', 1000 - now % 1000 + 10, () => this._tick());
    }
});
