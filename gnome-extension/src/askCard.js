// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

import Atk from 'gi://Atk';
import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import {agentLogo} from './agentMarks.js';
import {appName} from './agentRules.js';
import * as Rules from './askRules.js';
import {BotIcon} from './botIcon.js';
import {VERTICAL, px} from './compat.js';
import * as Palette from './palette.js';
import * as Theme from './theme.js';
import {codeLabel, label, pillButton, playMotion, pressable, walkByKeys, wrapLines} from './widgets.js';

/** The card's width, wider with something to read; how tall what scrolls in it gets (CSS px). */
const WIDTH = 480;
const WIDE = 540;
const BODY_HEIGHT = 300;
const TITLE_HEIGHT = 110;
/** The bot, as large as on other alerts (peek.js). */
const BOT_SIZE = 46;
/** The choices' column beside a preview, and an item's step in, in CSS pixels. */
const CHOICES_WIDTH = 210;
const INDENT = 14;
/** What approving a plan leaves as it was: Claude asks before each edit. */
const AFTER = 'Edits will still ask';

/** A label over as many lines as it takes: what is answered is all there to read. Always as text, never markup. */
function whole(text, styleClass, props = {}) {
    const words = new St.Label({text, style_class: styleClass, x_expand: true, ...props});
    wrapLines(words);
    return words;
}

/** An agent's question, plan or permission, and the answer to it. `ask` is {question, reply(reply), hide(), show() or null,
 * resized(), keyboard()}; `look`, the bot's, for a permission; `bare`, on a page that says whose it is and has no need to
 * put it away. What is picked and typed is kept on `question`, so a card put away and shown again goes on from there, and
 * those on every display show the same. */
export const AskCard = GObject.registerClass(
class AskCard extends St.BoxLayout {
    _init(ask) {
        super._init({...VERTICAL, style_class: ask.bare ? 'isle-ask-bare' : 'isle-ask', x_expand: true,
            y_align: ask.bare ? Clutter.ActorAlign.FILL : Clutter.ActorAlign.START});
        this.ask = ask;
        this._question = ask.question;
        this._question.cards ??= new Set();
        this._question.cards.add(this);
        this._sources = new Set();
        walkByKeys(this);
        // Pressed beside its buttons, it takes the keyboard: only then do letters answer, and they show.
        this.connect('button-press-event', () => {
            if (!this._question.ask.questions) {
                this.ask.keyboard();
                this.focus();
            }
            return Clutter.EVENT_PROPAGATE;
        });
        global.stage.connectObject('notify::key-focus', () => this._syncKeys(), this);
        this.connect('destroy', () => {
            this._question.cards.delete(this);
            this._sources.forEach(id => GLib.source_remove(id));
            this._sources.clear();
        });
        this._draw();
    }

    get _asked() {
        const {ask, draft} = this._question;
        return ask.questions?.[draft.at];
    }

    /** Its width and height, in stage pixels. */
    fit() {
        const wide = !this._question.ask.questions || this._asked?.choices.some(({preview}) => preview);
        const width = px(wide ? WIDE : WIDTH);
        this.ensure_style();
        return [width, Math.ceil(this.get_preferred_height(width)[1])];
    }

    /** Takes the keyboard's focus: the first choice, what is to read, or what should change. */
    focus() {
        ((this._choices?.length ? this._choices[0] : null) ?? this._scroll ?? this._field.clutter_text).grab_key_focus();
    }

    /** Whether what is pressed is for the card: the keyboard is on it, and not in a field. */
    get _hears() {
        const focus = global.stage.get_key_focus();
        return Boolean(focus) && this.contains(focus) && !(focus instanceof Clutter.Text);
    }

    /** The letters show while they work. */
    _syncKeys() {
        const hears = this._hears;
        this._hints.forEach(hint => (hint.visible = hears));
    }

    /** A digit picks that choice, a letter presses the button that shows it, unless words are being typed; whether it did. */
    key(event) {
        if (!this._hears || event.get_state() & (Clutter.ModifierType.CONTROL_MASK | Clutter.ModifierType.MOD1_MASK | Clutter.ModifierType.SUPER_MASK))
            return false;
        const lettered = this._lettered[Rules.letter(this._question.ask, event.get_key_unicode())];
        if (lettered) {
            // Not before its end was read, as a press.
            if (lettered.button.reactive && this._settled)
                lettered.action();
            return true;
        }
        if (!this._choices)
            return false;
        const digit = Number.parseInt(event.get_key_unicode(), 10);
        if (!(digit >= 1 && digit <= this._choices.length))
            return false;
        this._pick(digit - 1);
        return true;
    }

    /** Draws it anew: another question, or a plan's note in its place. */
    _draw() {
        this.destroy_all_children();
        this._bot = null;
        this._column = this;
        if (this.ask.look && this._question.ask.kind === 'command')
            this._addBot();
        this._hints = [];
        this._lettered = {};
        this._choices = this._scroll = this._field = this._send = this._showRead = null;
        // What just came takes no press meant for what was there.
        this._shownAt = GLib.get_monotonic_time() / 1000;
        ({plan: () => this._drawPlan(), change: () => this._drawChange(), command: () => this._drawCommand()}[this._question.ask.kind] ?? (() => this._drawQuestion()))();
        this._sync();
        this._syncKeys();
    }

    _redraw() {
        this._question.cards.forEach(card => card._draw());
        this.ask.resized();
        this.focus();
    }

    /** The assistant's bot on the left, as on every alert that asks for a yes; the rest beside it. */
    _addBot() {
        const row = new St.BoxLayout({style_class: 'isle-ask-with-bot', x_expand: true});
        this._bot = new BotIcon(BOT_SIZE, this.ask.look, {room: true});
        this._bot.y_align = Clutter.ActorAlign.START;
        this._bot.badge = {color: Theme.semantic(Palette.ORANGE), glyph: '!'};
        this._column = new St.BoxLayout({...VERTICAL, style_class: 'isle-ask-column', x_expand: true});
        row.add_child(this._bot);
        row.add_child(this._column);
        this.add_child(row);
    }

    /** The `answer` given, a moment before the card goes; false when it has no bot to say it. */
    showAnswer(answer) {
        if (!this._bot)
            return false;
        const allowed = answer !== 'deny';
        const color = Theme.semantic(allowed ? Palette.GREEN : Palette.RED);
        this._bot.badge = {color, glyph: allowed ? 'check' : 'cross'};
        this._bot.form = allowed ? 'success' : 'attentive';
        this._bot.play(allowed ? 'hop' : 'shake');
        if (!allowed)
            playMotion(this._column, 'shake');
        // In the buttons' place, and as tall: nothing moves.
        this._lettered = {};
        this._hints = [];
        const height = this._footer.height;
        this._footer.destroy_all_children();
        this._footer.height = height;
        this._footer.add_child(label({always: 'Always allowed here', deny: 'Denied'}[answer] ?? 'Allowed',
            `isle-peek-answered-text ${allowed ? 'isle-peek-allowed' : 'isle-peek-denied'}`));
        return true;
    }

    /** Whose it is, with a `note` at the right, and what it asks (`wants`) under it; on a page, the title beside the note. */
    _head(note = '', wants = '') {
        const {provider, account, project, helper, title} = this._question;
        if (this.ask.bare) {
            const line = new St.BoxLayout({style_class: 'isle-ask-head'});
            const beside = label(note, 'isle-ask-note', {visible: Boolean(note)});
            line.add_child(codeLabel(wants, 'isle-ask-title'));
            line.add_child(beside);
            this._column.add_child(line);
            return beside;
        }
        if (this._bot) {
            const line = new St.BoxLayout({style_class: 'isle-ask-head'});
            const beside = label(note, 'isle-ask-note', {visible: Boolean(note)});
            line.add_child(label(`${project || appName(provider)} needs permission`, 'isle-ask-title', {x_expand: true}));
            line.add_child(beside);
            this._column.add_child(line);
            this._column.add_child(label([title, appName(provider), account, helper && `${helper} (subagent)`].filter(Boolean).join(' · '), 'isle-ask-note'));
            return beside;
        }
        const head = new St.BoxLayout({style_class: 'isle-ask-head'});
        head.add_child(agentLogo(provider, 16));
        head.add_child(label(title || project || appName(provider), 'isle-ask-project'));
        head.add_child(label([title && project, account, helper && `${helper} (subagent)`].filter(Boolean).join(' · '), 'isle-ask-note', {x_expand: true}));
        const right = label(note, 'isle-ask-note', {visible: Boolean(note)});
        head.add_child(right);
        this._column.add_child(head);
        if (wants)
            this._column.add_child(codeLabel(wants, 'isle-ask-title'));
        return right;
    }

    /** `content`, scrolling past BODY_HEIGHT. */
    _scrolled(content, props = {}) {
        const scroll = new St.ScrollView({hscrollbar_policy: St.PolicyType.NEVER, vscrollbar_policy: St.PolicyType.EXTERNAL,
            style_class: 'isle-ask-scroll', x_expand: true, style: `max-height: ${BODY_HEIGHT}px;`, ...props});
        // What scrolls is a box, whatever `content` is.
        const box = new St.BoxLayout({...VERTICAL, x_expand: true});
        box.add_child(content);
        scroll.set_child(box);
        return scroll;
    }

    /** On the left `deny` if any and the way out, then `buttons`: [label, action, white, the answer its letter gives]. */
    _foot(buttons, {back = null, deny = null} = {}) {
        const foot = new St.BoxLayout({style_class: 'isle-ask-foot'});
        const make = ([text, action, white, answer]) => {
            const button = pillButton(text, `isle-pill-small${white ? ' isle-pill-white' : ''}`, () => this._settled && action());
            if (answer) {
                this._hint(button, text, {allow: 'A', approve: 'A', deny: 'D'}[answer], white);
                this._lettered[answer] = {button, action};
            }
            return button;
        };
        if (deny)
            foot.add_child(make(deny));
        const {show, where = 'terminal', hide} = this.ask;
        const out = back ?? (show ? [`In ${where}`, show] : hide && ['Later', hide]);
        if (out) {
            const button = pillButton(out[0], 'isle-pill-small', () => out[1]());
            if (out[1] === hide)
                this._hint(button, out[0], 'Esc');
            foot.add_child(button);
        }
        foot.add_child(new St.Widget({x_expand: true}));
        const made = buttons.map(make);
        made.forEach(button => foot.add_child(button));
        this._column.add_child(foot);
        this._footer = foot;
        return made;
    }

    /** `button` says the `key` that presses it, while it does. */
    _hint(button, text, key, white = false) {
        const content = new St.BoxLayout({style_class: 'isle-ask-keyed'});
        content.add_child(label(text, null));
        const hint = label(key, `isle-ask-key${white ? ' on-white' : ''}`, {visible: false});
        content.add_child(hint);
        button.child = content;
        button.accessible_name = text;
        this._hints.push(hint);
    }

    get _settled() {
        return !this._question.sent && Rules.settled(this._shownAt, GLib.get_monotonic_time() / 1000);
    }

    // Questions

    _drawQuestion() {
        const {ask, draft} = this._question;
        const {text, header, choices, many} = this._asked;
        const count = ask.questions.length;
        // A connector's: who asks and what for, then each thing it wants to know.
        const field = ask.fields?.[draft.at];
        this._head([field && ask.server, many && 'Pick any', count > 1 && `${draft.at + 1} of ${count}`].filter(Boolean).join(' · '));
        this._column.add_child(this._scrolled(whole(field ? ask.text : text, 'isle-ask-title'), {style: `max-height: ${TITLE_HEIGHT}px;`}));
        if (field) {
            for (const [line, styleClass] of [[text, 'isle-ask-text'], [header, 'isle-ask-note'], [Rules.takes(field), 'isle-ask-note']]) {
                if (line)
                    this._column.add_child(whole(line, styleClass));
            }
        }
        const list = new St.BoxLayout({...VERTICAL, style_class: 'isle-ask-body', x_expand: true});
        this._choices = choices.map((choice, index) => this._choice(choice, index));
        this._choices.forEach(choice => list.add_child(choice));
        this._preview = null;
        if (choices.some(({preview}) => preview)) {
            this._preview = new St.Label({style_class: 'isle-ask-code'});
            // Its lines as they are: past its side, it scrolls.
            this._preview.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
            const columns = new St.BoxLayout({style_class: 'isle-ask-columns'});
            columns.add_child(this._scrolled(list, {x_expand: false, style: `max-height: ${BODY_HEIGHT}px; width: ${CHOICES_WIDTH}px;`}));
            columns.add_child(this._scrolled(this._preview, {style_class: 'isle-ask-preview', hscrollbar_policy: St.PolicyType.EXTERNAL}));
            this._column.add_child(columns);
        } else {
            this._column.add_child(this._scrolled(list));
        }
        this._field = this._entry(field ? 'Type your answer' : 'Or type your own answer', draft.answers[draft.at].own ?? '', () => this._next());
        // One picked from what a form offers is no other.
        this._field._view.visible = !field || !choices.length;
        this._column.add_child(this._field._view);
        const last = draft.at === count - 1;
        [this._send] = this._foot([[last ? 'Send' : 'Next', () => this._next(), true]],
            {back: draft.at > 0 ? ['Back', () => this._move(-1)] : null,
                deny: field ? ['Decline', () => this._finish({kind: 'decline'}), false] : null});
        // Picking is all it takes, with nothing to type.
        this._send.visible = !field || !Rules.answersAtOnce(ask);
        this._field.clutter_text.connect('text-changed', () => {
            this._question.draft = Rules.type(ask, this._question.draft, this._field.text);
            this._question.cards.forEach(card => card._sync());
        });
    }

    _choice({label: text, description}, index) {
        const content = new St.BoxLayout({style_class: 'isle-ask-choice-content', x_expand: true, x_align: Clutter.ActorAlign.FILL});
        content.add_child(new St.Label({text: String(index + 1), style_class: 'isle-ask-number', y_align: Clutter.ActorAlign.CENTER}));
        const words = new St.BoxLayout({...VERTICAL, x_expand: true, y_align: Clutter.ActorAlign.CENTER});
        words.add_child(whole(text, 'isle-ask-label'));
        if (description)
            words.add_child(whole(description, 'isle-ask-description'));
        content.add_child(words);
        const button = pressable(new St.Button({style_class: 'isle-ask-choice', child: content, can_focus: true, track_hover: true, x_expand: true,
            accessible_name: [text, description].filter(Boolean).join(', ')}), {dims: true});
        button.connect('clicked', () => this._pick(index));
        return button;
    }

    _entry(hint, text, activate) {
        const field = new St.Entry({style_class: 'isle-entry isle-ask-field', hint_text: hint, text, can_focus: true, x_expand: true});
        const typed = field.clutter_text;
        // Long words wrap; Enter sends.
        typed.set({single_line_mode: false, activatable: true, line_wrap: true, line_wrap_mode: Pango.WrapMode.WORD_CHAR, max_length: Rules.MAX_OWN});
        typed.connect('activate', () => activate());
        let height = 0;
        typed.connect('text-changed', () => this._soon(() => {
            const next = field.height;
            if (next !== height)
                this.ask.resized();
            height = next;
        }));
        // Much of it scrolls, along with the cursor.
        field._view = this._scrolled(field, {style: `max-height: ${TITLE_HEIGHT}px;`});
        typed.connect('cursor-changed', () => this._soon(() => {
            const {vadjustment} = field._view;
            const {origin, size} = typed.get_cursor_rect();
            const y = origin.y + typed.y;
            const page = vadjustment.page_size;
            vadjustment.value = Math.min(Math.max(vadjustment.value, y + size.height * 2 - page), Math.max(0, y - size.height));
        }));
        return field;
    }

    _soon(run) {
        const id = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._sources.delete(id);
            run();
            return GLib.SOURCE_REMOVE;
        });
        this._sources.add(id);
    }

    _pick(index) {
        if (!this._settled)
            return;
        const {ask} = this._question;
        this._question.draft = Rules.pick(ask, this._question.draft, index);
        this._question.cards.forEach(card => card._sync());
        if (Rules.answersAtOnce(ask))
            this._finish(Rules.reply(ask, this._question.draft));
    }

    get _answer() {
        const {draft} = this._question;
        return draft.answers[draft.at];
    }

    _next() {
        const {ask, draft} = this._question;
        if (!this._settled || !Rules.fits(ask, draft, draft.at))
            return;
        if (draft.at < draft.answers.length - 1)
            this._move(1);
        else
            this._finish(Rules.reply(ask, draft));
    }

    _move(step) {
        this._question.draft = Rules.move(this._question.ask, this._question.draft, step);
        this._redraw();
    }

    /** What is picked, and whether it can be sent. */
    _sync() {
        if (!this._choices)
            return;
        const {picked, own} = this._answer;
        // One picked in the place of what was typed, or typed on another display.
        if (this._field.text.trim() !== (own ?? '').trim())
            this._field.text = own ?? '';
        this._choices.forEach((choice, index) => {
            choice.checked = picked.includes(index);
            choice[picked.includes(index) ? 'add_accessible_state' : 'remove_accessible_state'](Atk.StateType.CHECKED);
        });
        const {ask, draft} = this._question;
        this._enable(this._send, Rules.fits(ask, draft, draft.at));
        if (this._preview) {
            const {choices} = this._asked;
            this._preview.text = (choices[picked.at(-1)] ?? choices.find(({preview}) => preview)).preview ?? '';
        }
    }

    _enable(button, on) {
        button.reactive = button.can_focus = on;
        button.opacity = on ? 255 : 110;
    }

    // A plan

    _drawPlan() {
        const {ask} = this._question;
        if (this._question.changing) {
            this._head();
            this._column.add_child(whole('What should change?', 'isle-ask-title'));
            this._field = this._entry('Your words go back to the agent', this._question.note ?? '', () => this._change());
            this._column.add_child(this._field._view);
            [this._send] = this._foot([['Send', () => this._change(), true]], {back: ['Back', () => this._write(false)]});
            const typed = () => {
                this._question.note = this._field.text;
                this._enable(this._send, Boolean(this._field.text.trim()));
            };
            this._field.clutter_text.connect('text-changed', typed);
            typed();
            return;
        }
        const note = this._head('', Rules.wants(ask));
        const text = new St.BoxLayout({...VERTICAL, style_class: 'isle-ask-body', x_expand: true});
        for (const block of Rules.planBlocks(ask.text))
            text.add_child(this._block(block));
        const scroll = this._reader(text);
        const [, approve] = this._foot([['Ask for changes', () => this._write(true), false], ['Approve', () => this._finish({kind: 'approve'}), true, 'approve']]);
        this._onceRead(scroll, approve, note, 'Read to the end to approve', AFTER);
    }

    // A permission

    /** What would run, or what a tool would be given: all of it, and apart from what Always would keep. */
    _drawCommand() {
        const {ask} = this._question;
        const note = this._head('', Rules.wants(ask));
        const line = new St.BoxLayout({style_class: 'isle-ask-command', x_expand: true});
        if (Rules.isShell(ask))
            line.add_child(new St.Label({text: '$', style_class: 'isle-ask-code isle-ask-gutter'}));
        line.add_child(whole(ask.input || ask.tool, 'isle-ask-code'));
        const body = new St.BoxLayout({...VERTICAL, style_class: 'isle-ask-body', x_expand: true});
        body.add_child(line);
        if (Rules.blind(ask))
            body.add_child(whole('Its change can’t be shown here: see the terminal', 'isle-ask-note'));
        if (ask.always)
            body.add_child(codeLabel(Rules.alwaysKeeps(ask.rule), 'isle-ask-note'));
        this._onceRead(this._reader(body), this._permissionFoot(), note, 'Read to the end to allow', '');
    }

    /** Its buttons; those that allow. */
    _permissionFoot() {
        return this._foot([
            ...this._question.ask.always ? [['Always', () => this._finish('always')]] : [],
            ['Allow', () => this._finish('allow'), true, 'allow'],
        ], {deny: ['Deny', () => this._finish('deny'), false, 'deny']});
    }

    _drawChange() {
        const {ask} = this._question;
        const {path, always, rule, change} = ask;
        const note = this._head('', Rules.wants(ask));
        // Which file of that name.
        if (path.includes('/'))
            this._column.add_child(whole(path, 'isle-ask-note'));
        const lines = new St.BoxLayout({...VERTICAL, x_expand: true});
        const width = String((change.from ?? 0) + change.lines.length).length;
        for (const {number, sign, text, kind} of Rules.changeLines(change)) {
            const row = new St.BoxLayout({style_class: `isle-ask-line isle-ask-line-${kind}`, x_expand: true});
            row.add_child(new St.Label({text: `${number === null ? '' : `${String(number).padStart(width)} `}${sign}`, style_class: 'isle-ask-code isle-ask-gutter'}));
            row.add_child(whole(text, 'isle-ask-code'));
            lines.add_child(row);
        }
        const scroll = this._reader(lines);
        if (always)
            this._column.add_child(codeLabel(Rules.alwaysKeeps(rule), 'isle-ask-note'));
        this._onceRead(scroll, this._permissionFoot(), note, 'Read to the end to allow', Rules.changeSize(change));
    }

    /** `content` to read, with the pointer or the keys. */
    _reader(content) {
        const scroll = this._scrolled(content, {can_focus: true, reactive: true});
        scroll.connect('key-press-event', (_scroll, event) => this._turn(scroll.vadjustment, event.get_key_symbol()));
        this._scroll = scroll;
        this._column.add_child(scroll);
        return scroll;
    }

    /** `buttons` take a press once the end of `scroll` has been on screen; `note` says `before`, then `after`. */
    _onceRead(scroll, buttons, note, before, after) {
        const adjustment = scroll.vadjustment;
        this._showRead = () => {
            const {read = false} = this._question;
            note.text = read ? after : before;
            note.visible = Boolean(note.text);
            [buttons].flat().forEach(button => this._enable(button, read));
        };
        const look = () => {
            // Drawn anew since, or read already.
            if (this._scroll !== scroll || this._question.read)
                return;
            const {value, page_size: page, upper} = adjustment;
            if (!scroll.mapped || !Rules.readWhole({value, page, upper}))
                return;
            this._question.read = true;
            // On every display: read on one, it can be answered on any.
            this._question.cards.forEach(card => card._showRead?.());
        };
        this._showRead();
        // Not while it is laid out: what it changes needs laying out again.
        adjustment.connect('changed', () => this._soon(look));
        adjustment.connect('notify::value', look);
    }

    /** What is read turned with the keys. */
    _turn(adjustment, key) {
        const steps = {[Clutter.KEY_Down]: 40, [Clutter.KEY_Up]: -40, [Clutter.KEY_Page_Down]: adjustment.page_size, [Clutter.KEY_Page_Up]: -adjustment.page_size,
            [Clutter.KEY_space]: adjustment.page_size, [Clutter.KEY_End]: adjustment.upper, [Clutter.KEY_Home]: -adjustment.upper};
        if (!(key in steps))
            return Clutter.EVENT_PROPAGATE;
        adjustment.value = Math.max(0, Math.min(adjustment.upper - adjustment.page_size, adjustment.value + steps[key]));
        return Clutter.EVENT_STOP;
    }

    _block({kind, text, mark, depth}) {
        if (kind !== 'item')
            return kind === 'code' ? whole(text, 'isle-ask-code') : codeLabel(text, kind === 'heading' ? 'isle-ask-heading' : 'isle-ask-text');
        const item = new St.BoxLayout({style_class: 'isle-ask-item', style: `padding-left: ${depth * INDENT}px;`});
        item.add_child(new St.Label({text: mark, style_class: 'isle-ask-mark'}));
        item.add_child(codeLabel(text, 'isle-ask-text'));
        return item;
    }

    _write(changing) {
        this._question.changing = changing;
        this._redraw();
    }

    _change() {
        const note = this._field.text.trim();
        if (this._settled && note)
            this._finish({kind: 'change', note});
    }

    _finish(reply) {
        if (this._question.sent || !reply)
            return;
        this._question.sent = true;
        this.ask.reply(reply);
    }
});
