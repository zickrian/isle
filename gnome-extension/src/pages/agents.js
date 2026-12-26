// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Atk from 'gi://Atk';
import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {AgentMark, agentLogo} from '../agentMarks.js';
import {MAX_MESSAGE, TAKES_MESSAGES, agentOf, appName, backAt, doing, helpers, keyOf, lasted, limits, linksFor, markOf, mostUsed, nameOf, opensIn, progress, sent, share, short, sorted, turn, under,
    withWritten} from '../agentRules.js';
import {Bar} from './usage.js';
import {AskCard} from '../askCard.js';
import {brief} from '../askRules.js';
import {VERTICAL} from '../compat.js';
import * as Format from '../format.js';
import * as Palette from '../palette.js';
import * as Theme from '../theme.js';
import {codeLabel, label, pressable} from '../widgets.js';
import {Page} from './page.js';

/** The lines of what a session does, each this tall, and what is over and under them, in CSS pixels. */
const LINE_HEIGHT = 20;
const AROUND_LINES = 64;
/** The field to write to it, with the space over it; and how long what became of a message shows (ms). */
const FIELD_HEIGHT = 40;
const TOLD_FOR = 6000;
/** Its tasks and its plan's limits, in numbers, at most this many together; coloured only near their end. */
const MAX_STATS = 3;
const LEVELS = {warn: Palette.ORANGE, critical: Palette.RED};

/** The last `count` of `list`. */
const lastOf = (list, count) => (count > 0 ? list.slice(-count) : []);

/** The Agents page: the sessions at the left, and at the right what the one picked is doing. There only while an agent has
 * a session open. Signals: `seen`, what is over has been looked at; `open-session`, to go to the session, in its terminal or app;
 * `answer-session`, to answer what it asks on its card; `reply`, a permission's answer, given here. `send(session, text)` sends it a message: {reads} or {error}. */
export const AgentsPage = GObject.registerClass({
    Signals: {
        'seen': {},
        'open-session': {param_types: [GObject.TYPE_JSOBJECT]},
        'answer-session': {param_types: [GObject.TYPE_JSOBJECT]},
        'open-link': {param_types: [GObject.TYPE_JSOBJECT, GObject.TYPE_STRING]},
        'reply': {param_types: [GObject.TYPE_JSOBJECT, GObject.TYPE_STRING]},
    },
}, class AgentsPage extends Page {
    /** `canOpen` says whether there is a way to a session; `links`, what else Claude's app opens. */
    _init(daemon, settings, {canOpen, send, links}, {height}) {
        super._init(daemon, {
            style_class: 'isle-page isle-agents',
            layout_manager: new Clutter.BinLayout(),
            height,
        });
        this.name = 'agents';
        this._settings = settings;
        this._canOpen = canOpen;
        this._sendTo = send;
        this._linksOf = links;
        /** What is being written to each session, by its key, and what became of the last message to it. */
        this._drafts = new Map();
        this._told = new Map();
        this._sending = new Set();
        this._sessions = [];
        this._picked = null;
        this._available = false;
        this._answerable = new Map();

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
        // Under the list, what Claude's app opens (see `_drawLinks`).
        this._side = new St.BoxLayout({...VERTICAL, style_class: 'isle-agent-side', x_expand: false});
        this._side.add_child(this._scroll);
        columns.add_child(this._side);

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
        /** What it asks, as a button, while it can be answered from here. */
        this._question = null;
        this._detail.add_child(this._lines);
        const foot = this._foot = new St.BoxLayout({style_class: 'isle-agent-foot'});
        this._stats = new St.BoxLayout({style_class: 'isle-agent-stats', x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        this._open = pressable(new St.Button({style_class: 'isle-pill isle-pill-small', can_focus: true, track_hover: true,
            y_align: Clutter.ActorAlign.CENTER}));
        this._open.connect('clicked', () => this.emit('open-session', this._session));
        this._answer = pressable(new St.Button({style_class: 'isle-pill isle-pill-small isle-pill-white', label: 'Answer', can_focus: true, track_hover: true,
            y_align: Clutter.ActorAlign.CENTER}));
        this._answer.connect('clicked', () => this.emit('answer-session', this._session));
        this._links = new St.BoxLayout({style_class: 'isle-agent-links', y_align: Clutter.ActorAlign.CENTER});
        for (const part of [this._stats, this._links, this._open, this._answer])
            foot.add_child(part);
        this._detail.add_child(foot);
        this._detail.add_child(this._buildField());

        this.watch(['agentSessions'], () => this._update());
        // When a limit comes back shows in the list and under what stopped, too.
        this.watch(['usage'], () => this.active && this._draw());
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
        const asks = this._command(session) !== null;
        // What was written to one never goes to another.
        if (this._writesTo !== key) {
            this._writesTo = key;
            this._entry.text = this._drafts.get(key) ?? '';
        }
        // A permission has the field's room, to show whole; never from under what is being written.
        this._write.visible = takes && (!asks || Boolean(this._entry.text) || this._entry.clutter_text.has_key_focus());
        if (this._roomier !== (takes || asks)) {
            this._roomier = takes || asks;
            this.emit('extra-height-changed');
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

    /** What `session` asks that the island can answer; null for nothing. */
    asks(session) {
        return this._answerable.get(keyOf(session)) ?? null;
    }

    /** A letter answers the permission on the page, while the keyboard is on it; whether it did. */
    key(event) {
        return this._card?.key(event) ?? false;
    }

    /** By session (its key), the question, plan or permission the island can answer. */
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
        this._appLinks = this._linksOf();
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
        return this._roomier ? FIELD_HEIGHT : 0;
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
        this._drawCard(session);
        if (!this._card)
            this._drawLines(session);
        this._tick();
    }

    /** What `session` asks if the page itself can answer it; else null. */
    _command(session) {
        const asked = this.asks(session);
        return asked?.ask.kind === 'command' ? asked : null;
    }

    /** A command that waits for a permission is answered here: it shows whole. What takes more room has its card. */
    _drawCard(session) {
        const question = this._command(session);
        if (this._card?.ask.question !== question) {
            this._card?.destroy();
            this._card = question && new AskCard({
                question,
                bare: true,
                reply: reply => this.emit('reply', question, reply),
                hide: null,
                show: this._canOpen(session) ? () => this.emit('open-session', session) : null,
                where: opensIn(session),
                resized: () => {},
                keyboard: () => this.emit('request-keyboard', true),
            });
            if (this._card)
                this._detail.insert_child_above(this._card, this._foot);
        }
        this._lines.visible = this._foot.visible = !this._card;
    }

    /** When what stopped `session` is over (ms), if its plan says; else 0. */
    _backAt(session) {
        return session.state === 'failed' ? backAt(session, this.daemon.state.usage, Date.now()) : 0;
    }

    /** What `session` is at, under its title. */
    _under(session) {
        const back = this._backAt(session);
        return back ? `Its limit resets ${Format.dayAndTime(back)}` : under(session, this.asks(session)?.ask);
    }

    _drawList() {
        const picked = this._session && keyOf(this._session);
        // One alone needs no list: what it does has the page's width.
        this._side.visible = this._sessions.length > 1;
        const key = JSON.stringify([picked, this._sessions.map(session =>
            [keyOf(session), session.account, nameOf(session), markOf(session), session.done, session.total, this._under(session)])]);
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
            row._under.text = this._under(session);
            if (session.state === 'waiting')
                row._under.add_style_class_name('needs-you');
            else
                row._under.remove_style_class_name('needs-you');
            row.accessible_name = [row._name.text, session.title && session.project, this._agentName(session), session.model, row._under.text, progress(session)].filter(Boolean).join(', ');
        });
        for (const row of rows.values())
            row.destroy();
    }

    _row(session) {
        const content = new St.BoxLayout({style_class: 'isle-agent-row-content', x_expand: true, x_align: Clutter.ActorAlign.FILL});
        const row = pressable(new St.Button({style_class: 'isle-task-list isle-agent-row', child: content, can_focus: true, toggle_mode: true, x_expand: true}), {dims: true});
        row._key = keyOf(session);
        row._mark = new AgentMark();
        const words = new St.BoxLayout({...VERTICAL, x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        row._name = label('', 'isle-task-list-name', {x_expand: true});
        row._under = label('', 'isle-agent-under', {x_expand: true});
        words.add_child(row._name);
        words.add_child(row._under);
        content.add_child(row._mark);
        content.add_child(words);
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
        const asked = this.asks(session);
        this._answer.visible = Boolean(asked);
        this._answer.label = asked?.ask.kind === 'change' ? 'Review' : 'Answer';
        this._answer.accessible_name = `${this._answer.label} ${nameOf(session)}`;
        this._open.accessible_name = `Open ${this._title.text} in its ${session.in_app ? 'app' : 'terminal'}`;
        this._drawLinks(session);
        this._drawStats(session);
    }

    /** What else its app opens: another session, the last one, those that wait. */
    _drawLinks(session) {
        const links = linksFor(session, this._sessions, this._appLinks ?? []);
        // The foot has room for them beside its numbers only with the page's whole width.
        const [place, under] = this._sessions.length > 1 ? [this._side, this._scroll] : [this._foot, this._stats];
        if (this._links.get_parent() !== place) {
            this._links.get_parent()?.remove_child(this._links);
            place.insert_child_above(this._links, under);
        }
        const key = links.map(({name}) => name).join();
        if (key === this._linksKey)
            return;
        this._linksKey = key;
        this._links.destroy_all_children();
        for (const {name, text, link} of links) {
            const button = pressable(new St.Button({style_class: 'isle-pill isle-pill-small', label: text, can_focus: true, track_hover: true,
                accessible_name: {NeedsInput: 'Sessions waiting for you, in Claude', ContinueLast: 'Continue the last session, in Claude', NewCode: 'New session, in Claude'}[name]}));
            button.connect('clicked', () => this.emit('open-link', this._session, link));
            this._links.add_child(button);
        }
        this._links.visible = links.length > 0;
    }

    /** What its rings show, in numbers: its tasks, and how much of each of its plan's limits is used and until when. */
    _drawStats(session) {
        const shown = this._settings.get_boolean('agent-numbers');
        const tasks = shown ? share(session) : null;
        const marks = {warn: this._settings.get_int('usage-warn'), critical: this._settings.get_int('usage-critical')};
        const plan = !shown ? [] : mostUsed(limits(this.daemon.state.usage, agentOf(session), Date.now(), marks), MAX_STATS - (tasks === null ? 0 : 1));
        const shows = this._settings.get_string('usage-resets');
        const stats = [
            ...tasks === null ? [] : [{name: 'Tasks', value: `${session.done} of ${session.total}`, share: tasks, left: ''}],
            ...short(plan).map(limit => ({...limit, left: limit.resets ? Format.resets(limit.resets, {short: true, shows}) : ''})),
        ];
        const key = JSON.stringify(stats);
        if (key === this._statsKey)
            return;
        this._statsKey = key;
        this._stats.destroy_all_children();
        for (const {name, value, share: part, level, left} of stats) {
            const stat = new St.BoxLayout({...VERTICAL, style_class: 'isle-agent-stat', x_expand: true, accessible_role: Atk.Role.LABEL,
                accessible_name: [`${name}${level ? ' limit' : ''}: ${value}`, left && `resets ${shows === 'time' ? '' : 'in '}${left}`].filter(Boolean).join(', ')});
            const near = LEVELS[level] && Theme.semantic(LEVELS[level]);
            const style = near ? `color: rgb(${near.map(c => Math.round(c * 255)).join(', ')});` : null;
            const line = new St.BoxLayout({style_class: 'isle-agent-stat-line'});
            line.add_child(label(name, 'isle-agent-stat-name', {x_expand: true}));
            if (left)
                line.add_child(label(`resets ${left}`, 'isle-agent-stat-name', {style}));
            line.add_child(label(value, 'isle-agent-stat-value', {style}));
            stat.add_child(line);
            stat.add_child(new Bar(part, 'normal', near ?? Theme.semantic(level ? Palette.WHITE : Palette.GREEN)));
            this._stats.add_child(stat);
        }
    }

    /** Its last steps, its subagents and, when no step says it, what it is at; or what it asks in its terminal. */
    _drawLines(session) {
        const room = Math.max(3, Math.floor((this.pageHeight - AROUND_LINES - (this._write.visible ? FIELD_HEIGHT : 0)) / LINE_HEIGHT));
        const working = session.state === 'working';
        const questions = session.questions ?? [];
        const asked = this.asks(session)?.ask;
        const back = this._backAt(session);
        const note = back ? `Its limit ${Format.resets(back, {shows: 'both'})}.${this._takes(session) ? ' Write to it then and it goes on.' : ''}` : '';
        if (session.state === 'done' && session.said) {
            this._drawSaid(session, room);
            return;
        }
        const subagents = session.helpers.slice(0, Math.max(1, Math.floor(room / 2)));
        // The step that asks is told by what it asks.
        const told = session.asking ? session.steps.filter(({ended}) => ended !== null) : session.steps;
        const now = questions.length ? questions.flatMap(({text, choices}) => [{state: 'asking', text}, ...choices.length ? [{text: choices.join('  ·  ')}] : []])
            : working && (subagents.length || session.steps.some(({ended}) => ended === null)) ? [] : [{state: markOf(session), text: asked ? brief(asked) : doing(session)}];
        const steps = lastOf(told, Math.max(questions.length ? 0 : 1, room - subagents.length - now.length - (note ? 2 : 0)));
        const lines = [
            ...steps.map(({label: text, started, ended, failed}) =>
                ({state: ended === null ? session.state === 'waiting' ? 'idle' : 'working' : failed ? 'failed' : 'done', text, started, ended})),
            ...subagents.map(({name, doing: text}) => ({state: 'working', text: `${name || 'Subagent'}${text ? `: ${text}` : ''}`})),
            ...now,
        ].slice(0, room);
        const key = JSON.stringify([keyOf(session), lines, note]);
        if (key === this._linesKey)
            return;
        this._linesKey = key;
        const focused = this._question?.has_key_focus();
        this._clearLines();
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
        // Drawn anew under the keyboard, it keeps it.
        if (focused)
            this._question?.grab_key_focus();
        if (note)
            this._lines.add_child(codeLabel(note, 'isle-agent-note'));
    }

    _clearLines() {
        this._question = null;
        this._lines.destroy_all_children();
        this._running = [];
    }

    /** What it said last, its turn over: as many lines as there is `room` for, and how long it took. */
    _drawSaid(session, room) {
        const took = turn(session);
        const key = JSON.stringify([keyOf(session), session.said, took, room]);
        if (key === this._linesKey)
            return;
        this._linesKey = key;
        this._clearLines();
        this._lines.add_child(codeLabel(session.said.replace(/\*\*([^*]+)\*\*/g, '$1'), 'isle-agent-said',
            {ellipsize: Pango.EllipsizeMode.END, style: `max-height: ${(room - 1) * LINE_HEIGHT}px;`}));
        if (took)
            this._lines.add_child(label(took, 'isle-agent-note', {x_align: Clutter.ActorAlign.START}));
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
