#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 zickrian
"""Writes gnome-extension/src/botMascots.js: the assistant's object shapes (a cat, a rocket, a mug…), each the
outline of an open-bot-avatar definition (https://github.com/DominikScholz/open-bot-avatar, MIT) as Isle's bot
draws a shape: SAMPLES points round it, and where its eyes sit.

    scripts/bot-mascots.py PATH_TO_OPEN_BOT_AVATAR

Needs Pillow. A definition is one SVG path in a 100x100 box, of one or more closed parts; the parts are drawn
filled, and the outline traced round them all (a handle's hole is filled in: the bot's body is one piece)."""

import json
import math
import re
import sys
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'gnome-extension/src/botMascots.js'
# As SAMPLES in bot.js.
SAMPLES = 128
# The shapes taken, in the picker's order, and each one's name there.
MASCOTS = {
    'cat': 'Cat', 'bunny': 'Bunny', 'bull': 'Bull', 'star': 'Star', 'shield': 'Shield', 'rocket': 'Rocket',
    'chat': 'Speech bubble', 'lightbulb': 'Light bulb', 'brain': 'Brain', 'book': 'Book', 'mug': 'Mug',
    'magnifier': 'Magnifier', 'controller': 'Controller', 'witch-hat': 'Witch hat', 'paint-brush': 'Paint brush',
    'sprout': 'Sprout', 'watering-can': 'Watering can',
}
# Each shape's own colours (Settings → Assistant → Colour → Natural): `face`, the part the eyes sit on, which the
# whole body is filled with first; then its other parts, painted over it in order and cut to the body's outline.
# A part is drawn in the definition's 100x100 box: ('part', n) the definition's nth closed part; ('rect', left,
# top, right, bottom); ('ellipse', x, y, across, down, turned°); ('ring', x, y, outer, inner); ('poly', points).
NATURAL = {
    'cat': ('#f4a650', [('#e08a35', ('part', 4)), ('#ffc2d1', ('ellipse', 30, 25, 3.2, 6.5, -14)),
                        ('#ffc2d1', ('ellipse', 70, 25, 3.2, 6.5, 14))]),
    'bunny': ('#f7f1ea', [('#ffb7cb', ('ellipse', 33, 28, 3.4, 11.5, -6)), ('#ffb7cb', ('ellipse', 67, 28, 3.4, 11.5, 6))]),
    'bull': ('#b9825a', [('#f4ead5', ('part', 1)), ('#f4ead5', ('part', 2)), ('#9c6843', ('part', 3)),
                         ('#9c6843', ('part', 4)), ('#ecd0b0', ('ellipse', 50, 73, 17, 9, 0))]),
    'star': ('#ffcd3c', []),
    'shield': ('#5b8def', [('#dfe6f2', ('rect', 46, 0, 54, 100)), ('#dfe6f2', ('rect', 0, 30, 100, 37))]),
    'rocket': ('#f1f3f8', [('#f0503c', ('part', 1)), ('#f0503c', ('part', 2)), ('#70778a', ('part', 3)),
                           ('#f0503c', ('rect', 0, 0, 100, 25))]),
    'chat': ('#9b7bff', []),
    'lightbulb': ('#ffd44f', [('#bcc1cc', ('part', 1)), ('#858b9a', ('part', 2))]),
    'brain': ('#f79ab8', []),
    'book': ('#f8f1e2', [('#a8693f', ('poly', [(0, 74), (40, 74), (50, 80), (60, 74), (100, 74), (100, 100), (0, 100)])),
                         ('#a8693f', ('rect', 0, 0, 12.5, 100)), ('#a8693f', ('rect', 87.5, 0, 100, 100)),
                         ('#d9cdb4', ('rect', 49, 0, 51, 100))]),
    'mug': ('#f4f1ea', [('#d9d4c9', ('part', 1)), ('#e2725b', ('rect', 0, 64, 70, 72))]),
    'magnifier': ('#d3ebff', [('#9a6a45', ('poly', [(52, 64), (64, 52), (100, 88), (88, 100)])),
                              ('#69738a', ('ring', 39, 39, 30, 21))]),
    'controller': ('#dfe2e9', [('#4d5262', ('rect', 19.5, 41, 30.5, 45)), ('#4d5262', ('rect', 23, 37.5, 27, 48.5)),
                               ('#f0503c', ('ellipse', 78, 40, 3.2, 3.2, 0)), ('#4f9dff', ('ellipse', 71, 47, 3.2, 3.2, 0))]),
    'witch-hat': ('#9d7dff', [('#8361ee', ('part', 0)), ('#ffcf4a', ('rect', 0, 62, 100, 69.5))]),
    'paint-brush': ('#f3dcae', [('#c98a4b', ('part', 0)), ('#c5c9d3', ('part', 1)), ('#ff6fa5', ('rect', 0, 70, 100, 100))]),
    'sprout': ('#dc8552', [('#2f9e55', ('part', 0)), ('#45c574', ('part', 1)), ('#45c574', ('part', 2)),
                           ('#c66d3d', ('part', 3))]),
    'watering-can': ('#3bbcae', [('#2c9b90', ('part', 1)), ('#2c9b90', ('part', 3)), ('#2c9b90', ('part', 4))]),
}
# A part's edge is kept to this many points at most.
PART_POINTS = 40
# The body's box reaches this far from the middle, in the bot's radii: as large as its other shapes.
REACH = 1.04
# Pixels to a unit of the 100x100 box when the parts are drawn to be traced.
ZOOM = 12
# The bot's eyes at rest sit this far apart (2 sin 16° x EYE_BALL in bot.js), in radii, at size 1.
EYES_APART = 0.636
# Its eyes are drawn a little larger than the definition spaces them, never larger than on its round shapes, and
# small enough to stay on the body wherever it looks (see `eyes_fit`).
EYES_LARGER, EYES_LARGEST, EYES_SMALLEST = 1.12, 1.0, 0.56
# At size 1, in radii: half the distance between the eyes; how far they travel as it looks to a side, and up or
# down (less than the head turns, as the body leans the same way); half an eye's width and height at its largest
# (surprised, and hearing a loud voice).
EYE_APART, EYE_TRAVEL, EYE_HALF = EYES_APART / 2, (0.34, 0.29), (0.2, 0.36)


def flatten(path):
    """The path's closed parts as lists of points; absolute M L H V C Q A Z, all the definitions use."""
    tokens = re.findall(r'[MLHVCQAZ]|-?\d*\.?\d+(?:e-?\d+)?', path)
    at = 0
    parts, part, here, command = [], None, (0.0, 0.0), None

    def number():
        nonlocal at
        at += 1
        return float(tokens[at - 1])

    while at < len(tokens):
        if tokens[at] in 'MLHVCQAZ':
            command = tokens[at]
            at += 1
        if command == 'M':
            here = (number(), number())
            part = [here]
            parts.append(part)
            command = 'L'
        elif command == 'L':
            here = (number(), number())
            part.append(here)
        elif command == 'H':
            here = (number(), here[1])
            part.append(here)
        elif command == 'V':
            here = (here[0], number())
            part.append(here)
        elif command == 'C':
            a, b, end = (number(), number()), (number(), number()), (number(), number())
            for k in range(1, 33):
                u = k / 32
                part.append(tuple((1 - u) ** 3 * here[j] + 3 * (1 - u) ** 2 * u * a[j] + 3 * (1 - u) * u * u * b[j] +
                                  u ** 3 * end[j] for j in (0, 1)))
            here = end
        elif command == 'Q':
            a, end = (number(), number()), (number(), number())
            for k in range(1, 25):
                u = k / 24
                part.append(tuple((1 - u) ** 2 * here[j] + 2 * (1 - u) * u * a[j] + u * u * end[j] for j in (0, 1)))
            here = end
        elif command == 'A':
            rx, ry, turn, large, sweep = number(), number(), number(), int(number()), int(number())
            end = (number(), number())
            part.extend(arc(here, rx, ry, turn, large, sweep, end))
            here = end
        elif command == 'Z':
            here = part[0]
        else:
            raise ValueError(f'a path command this does not read: {tokens[at]}')
    return parts


def arc(start, rx, ry, turn, large, sweep, end, steps=32):
    """An SVG arc as points (its end included)."""
    (x0, y0), (x1, y1) = start, end
    if rx == 0 or ry == 0:
        return [end]
    turn = math.radians(turn)
    c, s = math.cos(turn), math.sin(turn)
    dx, dy = (x0 - x1) / 2, (y0 - y1) / 2
    xp, yp = c * dx + s * dy, -s * dx + c * dy
    over = xp * xp / (rx * rx) + yp * yp / (ry * ry)
    if over > 1:
        rx, ry = rx * math.sqrt(over), ry * math.sqrt(over)
    above = max(0.0, rx * rx * ry * ry - rx * rx * yp * yp - ry * ry * xp * xp)
    below = rx * rx * yp * yp + ry * ry * xp * xp
    k = (1 if large != sweep else -1) * math.sqrt(above / below) if below else 0
    cxp, cyp = k * rx * yp / ry, -k * ry * xp / rx
    cx, cy = c * cxp - s * cyp + (x0 + x1) / 2, s * cxp + c * cyp + (y0 + y1) / 2
    a0 = math.atan2((yp - cyp) / ry, (xp - cxp) / rx)
    span = math.atan2((-yp - cyp) / ry, (-xp - cxp) / rx) - a0
    if sweep and span < 0:
        span += 2 * math.pi
    if not sweep and span > 0:
        span -= 2 * math.pi
    return [(cx + rx * math.cos(a0 + span * i / steps) * c - ry * math.sin(a0 + span * i / steps) * s,
             cy + rx * math.cos(a0 + span * i / steps) * s + ry * math.sin(a0 + span * i / steps) * c)
            for i in range(1, steps + 1)]


def trace(parts):
    """The outline round all the parts drawn filled: points in the 100x100 box, clockwise on screen."""
    size = 100 * ZOOM + 4
    image = Image.new('1', (size, size), 0)
    draw = ImageDraw.Draw(image)
    for part in parts:
        draw.polygon([(x * ZOOM + 2, y * ZOOM + 2) for x, y in part], fill=1)
    pixels = image.load()

    def filled(x, y):
        return 0 <= x < size and 0 <= y < size and pixels[x, y]

    # From the topmost filled pixel, round the piece it is in (Moore's neighbours, clockwise).
    start = next((x, y) for y in range(size) for x in range(size) if pixels[x, y])
    around = [(-1, 0), (-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1)]
    outline, here, came = [start], start, 0
    while True:
        for turn in range(8):
            way = (came + turn) % 8
            x, y = here[0] + around[way][0], here[1] + around[way][1]
            if filled(x, y):
                here = (x, y)
                # Back to the neighbour before the one found, seen from the new pixel.
                came = (way + 5) % 8
                break
        else:
            raise ValueError('a lone pixel')
        if here == start:
            break
        outline.append(here)
    if len(outline) < 400:
        raise ValueError('the topmost piece is a speck: the parts do not join')
    # The pixels' steps smoothed away, back in the box's units.
    reach = ZOOM // 2
    count = len(outline)
    return [(sum(outline[(i + k) % count][0] for k in range(-reach, reach + 1)) / (2 * reach + 1) / ZOOM - 2 / ZOOM,
             sum(outline[(i + k) % count][1] for k in range(-reach, reach + 1)) / (2 * reach + 1) / ZOOM - 2 / ZOOM)
            for i in range(count)]


def resample(outline, cx, cy):
    """SAMPLES points evenly along the outline, from where it crosses the middle's height on the right, as the
    bot's other shapes start (so one morphs to another without a twist)."""
    first = max((i for i in range(len(outline)) if abs(outline[i][1] - cy) < 0.6 and outline[i][0] > cx),
                key=lambda i: outline[i][0])
    outline = outline[first:] + outline[:first]
    lengths = [0.0]
    for a, b in zip(outline, outline[1:] + outline[:1]):
        lengths.append(lengths[-1] + math.dist(a, b))
    points, at = [], 0
    for k in range(SAMPLES):
        goal = lengths[-1] * k / SAMPLES
        while lengths[at + 1] < goal:
            at += 1
        a, b = outline[at], outline[(at + 1) % len(outline)]
        u = (goal - lengths[at]) / ((lengths[at + 1] - lengths[at]) or 1)
        points.append((a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u))
    return points


def inside(points, x, y):
    """Whether (x, y) is within the closed outline `points`."""
    within = False
    for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
        if (ay > y) != (by > y) and x < ax + (bx - ax) * (y - ay) / (by - ay):
            within = not within
    return within


def eyes_fit(points, x, y, size):
    """Whether both eyes, `size` big about (x, y), stay on the body `points` (in radii) wherever it looks."""
    return all(inside(points, x + side * EYE_APART * size + look_x * EYE_TRAVEL[0] * size + corner_x * EYE_HALF[0] * size,
                      y + look_y * EYE_TRAVEL[1] * size + corner_y * EYE_HALF[1] * size)
               for side in (-1, 1) for look_x in (-1, 0, 1) for look_y in (-1, 0, 1)
               for corner_x in (-1, 1) for corner_y in (-1, 1))


def area(points):
    """The area within `points`, positive when they go clockwise on screen."""
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(points, points[1:] + points[:1])) / 2


def part_paths(shape, parts):
    """A NATURAL part as closed paths in the 100x100 box, clockwise (a ring's inner edge the other way, so it is
    left open)."""
    kind = shape[0]
    if kind == 'part':
        points = parts[shape[1]]
        step = max(1, len(points) // PART_POINTS)
        points = points[::step]
        return [points if area(points) > 0 else points[::-1]]
    if kind == 'rect':
        _, left, top, right, bottom = shape
        return [[(left, top), (right, top), (right, bottom), (left, bottom)]]
    if kind == 'poly':
        return [shape[1] if area(shape[1]) > 0 else shape[1][::-1]]
    if kind == 'ellipse':
        _, x, y, across, down, turned = shape
        c, s = math.cos(math.radians(turned)), math.sin(math.radians(turned))
        return [[(x + across * math.cos(a) * c - down * math.sin(a) * s, y + across * math.cos(a) * s + down * math.sin(a) * c)
                 for a in (2 * math.pi * k / 24 for k in range(24))]]
    if kind == 'ring':
        _, x, y, outer, inner = shape
        round_ = [2 * math.pi * k / 32 for k in range(32)]
        return [[(x + outer * math.cos(a), y + outer * math.sin(a)) for a in round_],
                [(x + inner * math.cos(a), y + inner * math.sin(a)) for a in reversed(round_)]]
    raise ValueError(f'a part this does not draw: {kind}')


def definitions(source):
    """Every definition by id: the gallery's files, and the starters in the renderer's examples."""
    found = {}
    for file in sorted((source / 'gallery').glob('*.json')):
        definition = json.loads(file.read_text())
        if 'body' in definition:
            found[definition['id']] = definition
    examples = (source / 'packages/core/src/examples.ts').read_text()
    pattern = (r"id: '([^']+)',\s*name: '[^']+',\s*body: \{\s*path:\s*((?:'[^']*'\s*\+?\s*)+),\s*\},"
               r"\s*eyes: \{ x: ([\d.]+), y: ([\d.]+), spacing: ([\d.]+), scale: ([\d.]+)")
    for match in re.finditer(pattern, examples):
        found[match[1]] = {'body': {'path': ''.join(re.findall(r"'([^']*)'", match[2]))},
                           'eyes': {'x': float(match[3]), 'y': float(match[4]), 'spacing': float(match[5])}}
    return found


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    found = definitions(Path(sys.argv[1]))
    entries = []
    for name, label in MASCOTS.items():
        definition = found[name]
        parts = flatten(definition['body']['path'])
        outline = trace(parts)
        xs, ys = [x for x, _ in outline], [y for _, y in outline]
        cx, cy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2
        unit = max(max(xs) - min(xs), max(ys) - min(ys)) / 2 / REACH
        points = resample(outline, cx, cy)
        eyes = definition['eyes']
        body = [((x - cx) / unit, (y - cy) / unit) for x, y in points]
        eye_x, eye_y = (eyes['x'] - cx) / unit, (eyes['y'] - cy) / unit
        size = min(EYES_LARGEST, eyes['spacing'] / unit / EYES_APART * EYES_LARGER)
        while size > EYES_SMALLEST and not eyes_fit(body, eye_x, eye_y, size):
            size -= 0.02
        numbers = ', '.join(f'{x:.3f}, {y:.3f}' for x, y in body)
        face, others = NATURAL[name]
        natural = ''.join(
            f"\n            {{color: '{color}', paths: [" +
            ', '.join('[' + ', '.join(f'{(x - cx) / unit:.2f}, {(y - cy) / unit:.2f}' for x, y in path) + ']'
                      for path in part_paths(shape, parts)) + ']},'
            for color, shape in others)
        key = name if re.fullmatch(r'[a-z]+', name) else f"'{name}'"
        entries.append(f"    {key}: {{\n        label: '{label}',\n"
                       f"        eyes: {{x: {eye_x:.3f}, y: {eye_y:.3f}, size: {size:.2f}}},\n"
                       f"        natural: {{face: '{face}', parts: [{natural}{chr(10) + '        ' if natural else ''}]}},\n"
                       f"        outline: [{numbers}],\n    }},")
    OUT.write_text(f"""// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

// The assistant's object shapes: written by scripts/bot-mascots.py, not by hand. Their outlines are those of
// open-bot-avatar's definitions (MIT, © 2026 Dominik Scholz, github.com/DominikScholz/open-bot-avatar; see
// NOTICE-open-bot-avatar.txt), drawn as Isle's bot draws any shape: {SAMPLES} points round the body (x, y in its
// radii, from its right, clockwise), where the eyes sit on it, and its own colours (`natural`: the face's, which
// fills the body, then each other part's, as closed paths in the same radii, painted over it within the body).

export const MASCOTS = {{
{chr(10).join(entries)}
}};
""")
    print(f'{OUT.relative_to(ROOT)}: {len(entries)} shapes')


if __name__ == '__main__':
    main()
