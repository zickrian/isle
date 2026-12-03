#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 zickrian
"""Isle's logo (isle.svg, the site's icon.svg) as Windows wants it: isle.ico, the program's icon at every size
Explorer, the taskbar and Settings ask for (each drawn at its own size, not scaled down from one), and the
identity package's pictures (identity/Assets), and the setup's (wizard/); and the picture at the top of the
GNOME extension's About page (gnome-extension/isle-logo.png). Run again when the logo changes: python3 icons.py

Needs GdkPixbuf with its SVG loader (librsvg) through PyGObject; on GNOME they are there already."""

import pathlib
import struct

import gi

gi.require_version('GdkPixbuf', '2.0')
from gi.repository import GdkPixbuf, GLib  # noqa: E402

HERE = pathlib.Path(__file__).resolve().parent
# The sizes Windows draws a program's icon at, 100% to 400% (16 to 64), and the large one (256).
ICON_SIZES = [16, 20, 24, 32, 40, 48, 64, 256]
# The identity package's: its logo (StoreLogo), and the tile and list pictures its manifest names.
ASSETS = {'StoreLogo.png': 50, 'Square150x150Logo.png': 150, 'Square44x44Logo.png': 44}
# The GNOME extension's About page shows it 56 px square: drawn larger, sharp at a 200% scale.
GNOME_LOGO = (HERE.parent.parent / 'gnome-extension' / 'isle-logo.png', 128)
# The setup's (isle.iss), at each scale its wizard is drawn at, 100% to 250% (Inno Setup's own sizes): the small
# picture at the top of each page, square, and the large one beside its last page, 164:314 (the logo in its middle,
# on nothing: the wizard's own light or dark shows around it).
WIZARD_SMALL = [58, 77, 97, 116, 124, 143, 159]
WIZARD_LARGE = [(202, 386), (269, 515), (336, 643), (403, 772), (430, 824), (498, 953), (534, 1022)]


def render(size):
    """The logo drawn `size` pixels square (RGBA, straight alpha)."""
    return GdkPixbuf.Pixbuf.new_from_file_at_size(str(HERE / 'isle.svg'), size, size)


def png(pixbuf):
    ok, data = pixbuf.save_to_bufferv('png', [], [])
    if not ok:
        raise RuntimeError('PNG not written')
    return bytes(data)


def bitmap(pixbuf):
    """A 32-bit DIB as an icon holds it: BGRA rows from the bottom up, then a 1-bit AND mask (all clear: the
    alpha says it all)."""
    size = pixbuf.get_width()
    stride = pixbuf.get_rowstride()
    data = pixbuf.get_pixels()
    rows = []
    for y in reversed(range(size)):
        row = bytearray()
        for x in range(size):
            r, g, b, a = data[y * stride + 4 * x:y * stride + 4 * x + 4]
            row += bytes((b, g, r, a))
        rows.append(bytes(row))
    mask_stride = ((size + 31) // 32) * 4
    header = struct.pack('<IiiHHIIiiII', 40, size, size * 2, 1, 32, 0, size * size * 4 + mask_stride * size,
                         0, 0, 0, 0)
    return header + b''.join(rows) + bytes(mask_stride * size)


def ico(path):
    """isle.ico: each size as a bitmap, the 256 one as a PNG (as Windows' own icons are)."""
    images = [(size, png(render(size)) if size >= 256 else bitmap(render(size))) for size in ICON_SIZES]
    offset = 6 + 16 * len(images)
    directory = struct.pack('<HHH', 0, 1, len(images))
    blobs = b''
    for size, blob in images:
        side = 0 if size >= 256 else size
        directory += struct.pack('<BBBBHHII', side, side, 0, 0, 1, 32, len(blob), offset + len(blobs))
        blobs += blob
    path.write_bytes(directory + blobs)


def main():
    ico(HERE / 'isle.ico')
    path, size = GNOME_LOGO
    path.write_bytes(png(render(size)))
    assets = HERE / 'identity' / 'Assets'
    assets.mkdir(parents=True, exist_ok=True)
    for name, size in ASSETS.items():
        (assets / name).write_bytes(png(render(size)))
    wizard = HERE / 'wizard'
    wizard.mkdir(exist_ok=True)
    for size in WIZARD_SMALL:
        (wizard / f'small-{size}.png').write_bytes(png(ringed(size)))
    for width, height in WIZARD_LARGE:
        (wizard / f'large-{width}.png').write_bytes(png(centred(width, height)))


def ringed(side):
    """The logo `side` pixels square inside a thin grey ring, so its light face shows on the wizard's white too."""
    ring = max(1, side // 48)
    outer = render(side)
    stride = outer.get_rowstride()
    data = bytearray(outer.get_pixels())
    for y in range(side):
        for x in range(side):
            at = y * stride + 4 * x
            data[at:at + 3] = b'\xc8\xc8\xcc'
    canvas = GdkPixbuf.Pixbuf.new_from_bytes(GLib.Bytes.new(bytes(data)), GdkPixbuf.Colorspace.RGB, True, 8,
                                             side, side, stride)
    inner = side - 2 * ring
    render(inner).composite(canvas, ring, ring, inner, inner, ring, ring, 1, 1, GdkPixbuf.InterpType.BILINEAR, 255)
    return canvas


def centred(width, height):
    """The logo, half as wide as the picture, in the middle of a clear `width` by `height` picture."""
    canvas = GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB, True, 8, width, height)
    canvas.fill(0)
    side = width // 2
    ringed(side).copy_area(0, 0, side, side, canvas, (width - side) // 2, (height - side) // 2)
    return canvas


if __name__ == '__main__':
    main()
