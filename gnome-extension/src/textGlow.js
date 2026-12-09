// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The assistant's answer as it is written: its newest words come in the colours of its glow, each turning white as
// the writing moves on. Pango markup in, Pango markup out, and the arithmetic of how far the white has come;
// voice.js owns the label and the frame clock.

/** This many characters behind the newest still carry colour, less the further back. */
export const GLOW_BAND = 26;
/** One turn through the glow's colours takes this many characters. */
const TURN = 32;
/** Characters share a colour in runs this long, in this many strengths: a few spans, not one per letter. */
const RUN = 2;
const SHADES = 8;
/** The colours are lifted this far towards white, so a dark glow still reads on the island. */
const LIFT = 0.25;
/** How fast the white follows the writing: this share of what is left each second, never slower than
 * `MIN_SPEED` characters a second. */
const FOLLOW = 2;
const MIN_SPEED = 18;

const WHITE = [1, 1, 1];
const mix = (a, b, t) => a.map((value, i) => value + (b[i] - value) * t);
const hex = rgb => `#${rgb.map(value => Math.round(Math.min(1, Math.max(0, value)) * 255).toString(16).padStart(2, '0')).join('')}`;

/** The characters `markup` shows: its tags are none, an entity is one. */
export function visibleLength(markup) {
    let length = 0;
    eachVisible(markup, () => length++);
    return length;
}

/** The colour of character `index` at `strength` (0 white .. 1 the glow's own): `colors` (RGB 0..1) flow along
 * the text, one into the next. */
export function glowColor(colors, index, strength) {
    const at = index / TURN * colors.length;
    const from = Math.floor(at);
    const own = mix(colors[from % colors.length], colors[(from + 1) % colors.length], at - from);
    return hex(mix(WHITE, mix(own, WHITE, LIFT), Math.min(1, Math.max(0, strength))));
}

/** `markup` with the characters from `head` on in the glow's `colors`: full strength GLOW_BAND past `head`, white
 * at it. Its own tags stay as they are; the colour is closed before each and opened again after. */
export function glowMarkup(markup, head, colors) {
    if (!colors?.length)
        return markup;
    let out = '';
    let open = null;
    const close = () => {
        if (open)
            out += '</span>';
        open = null;
    };
    eachVisible(markup, (text, index) => {
        const strength = Math.ceil(Math.min(1, (index + 1 - head) / GLOW_BAND) * SHADES) / SHADES;
        const color = strength > 0 ? glowColor(colors, Math.floor(index / RUN) * RUN, strength) : null;
        if (color !== open) {
            close();
            if (color)
                out += `<span foreground="${color}">`;
            open = color;
        }
        out += text;
    }, tag => {
        close();
        out += tag;
    });
    close();
    return out;
}

// Calls `shown(text, index)` for each character `markup` shows (an entity whole) and `tag(text)` for each tag.
function eachVisible(markup, shown, tag = () => {}) {
    let index = 0;
    let at = 0;
    while (at < markup.length) {
        const char = String.fromCodePoint(markup.codePointAt(at));
        const end = char === '<' ? markup.indexOf('>', at) : char === '&' ? markup.indexOf(';', at) : -1;
        const text = end < 0 ? char : markup.slice(at, end + 1);
        if (char === '<' && end >= 0)
            tag(text);
        else
            shown(text, index++);
        at += text.length;
    }
}

/** How far the white has come in an answer being written: `head` characters are white, those after it glow. */
export class Reveal {
    constructor() {
        this.head = 0;
        this.length = 0;
    }

    /** The answer is now `length` characters; `fresh` for another answer, which starts all in colour. */
    extend(length, fresh = false) {
        if (fresh)
            this.head = 0;
        this.length = length;
        this.head = Math.min(this.head, length);
    }

    /** All white at once: nothing is being written, or animations are off. */
    finish() {
        this.head = this.length;
    }

    /** Whether any of it still glows. */
    get lit() {
        return this.length - this.head > 0;
    }

    /** Advances by `dt` seconds; returns whether it was lit, so the text is to be painted again. */
    step(dt) {
        if (!this.lit)
            return false;
        const left = this.length - this.head;
        this.head = Math.min(this.length, this.head + Math.max(left * (1 - Math.exp(-dt * FOLLOW)), MIN_SPEED * dt));
        return true;
    }
}
