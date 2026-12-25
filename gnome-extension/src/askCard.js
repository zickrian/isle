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
import {VERTICAL, px} from './compat.js';
import {label, pillButton, pressable, walkByKeys, wrapLines} from './widgets.js';

/** The card's width, wider with something to read; how tall what scrolls in it gets (CSS px). */
const WIDTH = 480;
const WIDE = 540;
const BODY_HEIGHT = 300;
const TITLE_HEIGHT = 110;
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

/** An agent's question, plan or edit, and the answer to it. `ask` is {question, reply(reply), hide(), show() or null,
 * resized()}; what is picked and typed is kept on `question`, so a card put away and shown again goes on from there, and
 * those on every display show the same. */
export const AskCard = GObject.registerClass(
class AskCard extends St.BoxLayout {
    _init(ask) {
        super._init({...VERTICAL, style_class: 'isle-ask', x_expand: true, y_align: Clutter.ActorAlign.START});
        this.ask = ask;
        this._question = ask.question;
        this._question.cards ??= new Set();
        this._question.cards.add(this);
        this._sources = new Set();
        walkByKeys(this);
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
        const wide = this._question.ask.kind !== 'questions' || this._asked?.choices.some(({preview}) => preview);
        const width = px(wide ? WIDE : WIDTH);
        this.ensure_style();
        return [width, Math.ceil(this.get_preferred_height(width)[1])];
    }

    /** Takes the keyboard's focus: the first choice, what is to read, or what should change. */
    focus() {
        (this._choices?.[0] ?? this._scroll ?? this._field.clutter_text).grab_key_focus();
    }

    /** A digit picks that choice, unless words are being typed; whether it did. */
    key(event) {
        const focus = global.stage.get_key_focus();
        if (!this._choices || focus instanceof Clutter.Text || event.get_state() & (Clutter.ModifierType.CONTROL_MASK | Clutter.ModifierType.MOD1_MASK))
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
        this._choices = this._scroll = this._field = this._send = this._showRead = null;
        // What just came takes no press meant for what was there.
        this._shownAt = GLib.get_monotonic_time() / 1000;
        ({plan: () => this._drawPlan(), change: () => this._drawChange()}[this._question.ask.kind] ?? (() => this._drawQuestion()))();
        this._sync();
    }

    _redraw() {
        this._question.cards.forEach(card => card._draw());
        this.ask.resized();
        this.focus();
    }

    _head(does, note = '') {
        const {provider, account, project, helper} = this._question;
        const head = new St.BoxLayout({style_class: 'isle-ask-head'});
        head.add_child(agentLogo(provider, 16));
        head.add_child(label(project || appName(provider), 'isle-ask-project'));
        head.add_child(label([helper && `${helper} (subagent)`, does, account && `· ${account}`].filter(Boolean).join(' '), 'isle-ask-note', {x_expand: true}));
        const right = label(note, 'isle-ask-note', {visible: Boolean(note)});
        head.add_child(right);
        this.add_child(head);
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

    /** The way out on the left, then `buttons`: [label, action, white]. */
    _foot(buttons, back = null) {
        const foot = new St.BoxLayout({style_class: 'isle-ask-foot'});
        const out = back ?? (this.ask.show ? [`In ${this.ask.where ?? 'terminal'}`, this.ask.show] : ['Later', this.ask.hide]);
        foot.add_child(pillButton(out[0], 'isle-pill-small', () => out[1]()));
        foot.add_child(new St.Widget({x_expand: true}));
        const made = buttons.map(([text, action, white]) =>
            pillButton(text, `isle-pill-small${white ? ' isle-pill-white' : ''}`, () => this._settled && action()));
        made.forEach(button => foot.add_child(button));
        this.add_child(foot);
        return made;
    }

    get _settled() {
        return !this._question.sent && Rules.settled(this._shownAt, GLib.get_monotonic_time() / 1000);
    }

    // Questions

    _drawQuestion() {
        const {ask, draft} = this._question;
        const {text, choices, many} = this._asked;
        const count = ask.questions.length;
        this._head(many ? 'asks · pick any' : 'asks', count > 1 ? `${draft.at + 1} of ${count}` : '');
        this.add_child(this._scrolled(whole(text, 'isle-ask-title'), {style: `max-height: ${TITLE_HEIGHT}px;`}));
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
            this.add_child(columns);
        } else {
            this.add_child(this._scrolled(list));
        }
        this._field = this._entry('Or type your own answer', draft.answers[draft.at].own ?? '', () => this._next());
        this.add_child(this._field._view);
        const last = draft.at === count - 1;
        [this._send] = this._foot([[last ? 'Send' : 'Next', () => this._next(), true]],
            draft.at > 0 ? ['Back', () => this._move(-1)] : null);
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
            this._finish(Rules.reply(this._question.draft));
    }

    get _answer() {
        const {draft} = this._question;
        return draft.answers[draft.at];
    }

    _next() {
        const {draft} = this._question;
        if (!this._settled || !Rules.answered(this._answer))
            return;
        if (draft.at < draft.answers.length - 1)
            this._move(1);
        else
            this._finish(Rules.reply(draft));
    }

    _move(step) {
        this._question.draft = Rules.move(this._question.draft, step);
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
        this._enable(this._send, Rules.answered(this._answer));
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
            this._head('has a plan');
            this.add_child(whole('What should change?', 'isle-ask-title'));
            this._field = this._entry('Your words go back to the agent', this._question.note ?? '', () => this._change());
            this.add_child(this._field._view);
            [this._send] = this._foot([['Send', () => this._change(), true]], ['Back', () => this._write(false)]);
            const typed = () => {
                this._question.note = this._field.text;
                this._enable(this._send, Boolean(this._field.text.trim()));
            };
            this._field.clutter_text.connect('text-changed', typed);
            typed();
            return;
        }
        const note = this._head('has a plan');
        const text = new St.BoxLayout({...VERTICAL, style_class: 'isle-ask-body', x_expand: true});
        for (const block of Rules.planBlocks(ask.text))
            text.add_child(this._block(block));
        const scroll = this._reader(text);
        const [, approve] = this._foot([['Ask for changes', () => this._write(true), false], ['Approve', () => this._finish({kind: 'approve'}), true]]);
        this._onceRead(scroll, approve, note, 'Read to the end to approve', AFTER);
    }

    // An edit

    _drawChange() {
        const {ask} = this._question;
        const {path, always, rule, change} = ask;
        const note = this._head(change.removed || change.from !== 1 ? 'wants to edit' : 'wants to write');
        this.add_child(whole(path, 'isle-ask-heading'));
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
            this.add_child(whole(Rules.alwaysKeeps(rule), 'isle-ask-note'));
        const [...buttons] = this._foot([
            ...always ? [['Always', () => this._finish('always'), false]] : [],
            ['Allow', () => this._finish('allow'), true],
        ], ['Deny', () => this._settled && this._finish('deny')]);
        this._onceRead(scroll, buttons, note, 'Read to the end to allow', Rules.changeSize(change));
    }

    /** `content` to read, with the pointer or the keys. */
    _reader(content) {
        const scroll = this._scrolled(content, {can_focus: true, reactive: true});
        scroll.connect('key-press-event', (_scroll, event) => this._turn(scroll.vadjustment, event.get_key_symbol()));
        this._scroll = scroll;
        this.add_child(scroll);
        return scroll;
    }

    /** `buttons` take a press once the end of `scroll` has been on screen; `note` says `before`, then `after`. */
    _onceRead(scroll, buttons, note, before, after) {
        const adjustment = scroll.vadjustment;
        this._showRead = () => {
            const {read = false} = this._question;
            note.text = read ? after : before;
            note.show();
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
            return whole(text, {heading: 'isle-ask-heading', code: 'isle-ask-code', text: 'isle-ask-text'}[kind]);
        const item = new St.BoxLayout({style_class: 'isle-ask-item', style: `padding-left: ${depth * INDENT}px;`});
        item.add_child(new St.Label({text: mark, style_class: 'isle-ask-mark'}));
        item.add_child(whole(text, 'isle-ask-text'));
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
