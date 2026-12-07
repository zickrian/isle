#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 zickrian
# Writes the Large size's type into gnome-extension/stylesheet.css: every font size of the open island's pages,
# 12% larger (to the half pixel), under `.isle-page.isle-large`, between the two "Large type" marks there.
# Run it after changing a page's font size: scripts/large-type.py (tests/extension/largeType.test.js checks it ran).
import pathlib
import re
import sys

SCALE = 1.12
CSS = pathlib.Path(__file__).resolve().parent.parent / 'gnome-extension' / 'stylesheet.css'
BEGIN = '/* Large type: begin (written by scripts/large-type.py, not by hand) */'
END = '/* Large type: end */'
# The pages' own sections, and the parts they share that hold text.
FIRST, LAST = '/* ── Music ', '/* ── Glass theme '
SHARED = ['.isle-entry', '.isle-pill', '.isle-pill-small', '.isle-empty-title', '.isle-empty-hint', '.isle-segment']


def scaled(px):
    return f'{round(float(px) * SCALE * 2) / 2:g}'


def rules(text):
    """Each rule's selector and font size, comments left out."""
    text = re.sub(r'/\*.*?\*/', '', text, flags=re.S)
    for selector, body in re.findall(r'([^{}]+)\{([^{}]*)\}', text):
        size = re.search(r'font-size:\s*([0-9.]+)px', body)
        if size:
            yield ' '.join(selector.split()), size.group(1)


def large(selector):
    """`selector` on a Large page: the page's class goes before its first part, after an id that leads it. A corner
    island's pane (sidePanes.js) has no page: it grows with its own open view's Large class (sideViews.js)."""
    parts = []
    for one in selector.split(','):
        one = one.strip()
        if one.split(' ')[0].startswith('.isle-pane'):
            parts.append(f'.isle-side-open.isle-large {one}')
            continue
        lead = re.match(r'(#isleIsland\S*)\s+(.*)', one)
        parts.append(f'{lead.group(1)} .isle-page.isle-large {lead.group(2)}' if lead else f'.isle-page.isle-large {one}')
    return ', '.join(parts)


def block(css):
    pages = css[css.index(FIRST):css.index(LAST)]
    if BEGIN in pages:
        pages = pages[:pages.index(BEGIN)] + pages[pages.index(END) + len(END):]
    shared = css[:css.index('/* ── Top bar ')]
    lines = [BEGIN]
    for selector, size in rules(shared):
        if any(part.strip().split(':')[0].split(' ')[-1] in SHARED for part in selector.split(',')):
            lines.append(f'{large(selector)} {{ font-size: {scaled(size)}px; }}')
    for selector, size in rules(pages):
        lines.append(f'{large(selector)} {{ font-size: {scaled(size)}px; }}')
    lines.append(END)
    return '\n'.join(lines)


def main():
    css = CSS.read_text()
    new = block(css)
    if BEGIN in css:
        updated = css[:css.index(BEGIN)] + new + css[css.index(END) + len(END):]
    else:
        at = css.index(LAST)
        updated = css[:at] + new + '\n\n' + css[at:]
    if '--check' in sys.argv:
        sys.exit(0 if updated == css else 'stylesheet.css: the Large type is out of date; run scripts/large-type.py')
    CSS.write_text(updated)


if __name__ == '__main__':
    main()
