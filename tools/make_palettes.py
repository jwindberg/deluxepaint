#!/usr/bin/env python3
"""Writes the palette library, assets/palettes, as DeluxePaint palette
files: IFF ILBMs with a CMAP (and CRNG ranges) and no picture.

    python3 tools/make_palettes.py

The palettes are made here, not copied from DeluxePaint V's disks."""

import colorsys
import os
import struct

OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "palettes")


def hexes(s):
    return [int(h, 16) for h in s.split()]


def gray(n):
    return [(v << 16) | (v << 8) | v for v in (round(k * 255 / (n - 1)) for k in range(n))]


def hsv(h, s, v):
    r, g, b = colorsys.hsv_to_rgb(h % 1.0, s, v)
    return (round(r * 255) << 16) | (round(g * 255) << 8) | round(b * 255)


def cube(levels):
    return [(r << 16) | (g << 8) | b for r in levels for g in levels for b in levels]


def chunk(cid, data):
    out = cid + struct.pack(">I", len(data)) + data
    return out + b"\0" if len(data) & 1 else out


def write(name, colors, ranges=()):
    """ranges: (low, high) pairs, written as inactive CRNG cycle ranges."""
    assert 1 < len(colors) <= 256, name
    depth = max(1, (len(colors) - 1).bit_length())
    bmhd = struct.pack(">HHhhBBBBHBBhh", 0, 0, 0, 0, depth, 0, 0, 0, 0, 1, 1, 320, 200)
    cmap = b"".join(struct.pack(">BBB", c >> 16 & 255, c >> 8 & 255, c & 255) for c in colors)
    body = chunk(b"BMHD", bmhd) + chunk(b"CMAP", cmap)
    for low, high in ranges:
        # Rate 2730: ten steps a second (16384 is 60).
        body += chunk(b"CRNG", struct.pack(">hhhBB", 0, 2730, 0, low, high))
    with open(os.path.join(OUT, name), "wb") as f:
        f.write(chunk(b"FORM", b"ILBM" + body))


def ramps(colors, size):
    """The cycle ranges of consecutive ramps of size colors."""
    return [(i, i + size - 1) for i in range(0, len(colors), size)][:8]


def main():
    os.makedirs(OUT, exist_ok=True)

    for n in (16, 32, 256):
        write(f"grays-{n}.pal", gray(n), [(0, n - 1)])

    # Black, white and a 30-step color wheel.
    rainbow = [0x000000, 0xFFFFFF] + [hsv(k / 30, 1, 1) for k in range(30)]
    write("rainbow-32.pal", rainbow, [(2, 31)])

    # Sixteen hues, each a ramp from dark to light: good for Shade and Blend.
    hues = []
    for h in range(16):
        for k in range(16):
            v = 0.15 + 0.85 * min(k, 11) / 11
            s = 1.0 if k < 11 else 1.0 - (k - 10) * 0.16
            hues.append(hsv(h / 16, s, v))
    write("hues-256.pal", hues, ramps(hues, 16))

    # Soft colors: eight hues, four tints each.
    pastel = [hsv(h / 8, s, 1.0) for h in range(8) for s in (0.55, 0.4, 0.27, 0.15)]
    write("pastel-32.pal", pastel, ramps(pastel, 4))

    # Earth: soil, sand, foliage, stone, water; a ramp of six or seven each.
    earth = []
    for h, s in ((0.07, 0.65), (0.11, 0.45), (0.25, 0.55), (0.08, 0.12), (0.55, 0.45)):
        earth += [hsv(h, s, 0.18 + 0.8 * k / 5) for k in range(6)]
    earth += [0x000000, 0xFFFFFF]
    write("earth-32.pal", earth, [(i * 6, i * 6 + 5) for i in range(5)])

    # Skin tones, light to deep.
    skin = [hsv(0.07 - k * 0.004, 0.18 + k * 0.045, 0.98 - k * 0.055) for k in range(16)]
    write("skin-16.pal", skin, [(0, 15)])

    # The 6x6x6 color cube shared by web browsers and many old systems.
    write("web-216.pal", cube([0, 51, 102, 153, 204, 255]))

    # The IBM PC's 16 colors (CGA, EGA, VGA, the Windows console).
    vga = hexes(
        "000000 0000AA 00AA00 00AAAA AA0000 AA00AA AA5500 AAAAAA "
        "555555 5555FF 55FF55 55FFFF FF5555 FF55FF FFFF55 FFFFFF"
    )
    write("pc-16.pal", vga)
    # Windows' 256: the 16, the color cube, and a gray ramp.
    win = vga + cube([0, 51, 102, 153, 204, 255]) + gray(26)[1:-1]
    write("windows-256.pal", win)

    # The Macintosh's 16 and 256 color system palettes.
    write(
        "mac-16.pal",
        hexes(
            "FFFFFF FCF305 FF6403 DD0907 F20884 4700A5 0000D3 02ABEA "
            "1FB714 006412 562C05 90713A C0C0C0 808080 404040 000000"
        ),
    )
    lv = [255, 204, 153, 102, 51, 0]
    mac = cube(lv)[:-1]
    ramp = [0xEE, 0xDD, 0xBB, 0xAA, 0x88, 0x77, 0x55, 0x44, 0x22, 0x11]
    mac += [v << 16 for v in ramp] + [v << 8 for v in ramp] + ramp
    mac += [(v << 16) | (v << 8) | v for v in ramp] + [0x000000]
    write("mac-256.pal", mac)

    # The Amiga Workbench's four colors: 1.3, then 2.0 and later.
    write("amiga-wb13-4.pal", hexes("0055AA FFFFFF 000022 FF8800"))
    write("amiga-wb20-4.pal", hexes("AAAAAA 000000 FFFFFF 6688BB"))

    # The Commodore 64's sixteen (as measured by Philip Timmermann).
    write(
        "c64-16.pal",
        hexes(
            "000000 FFFFFF 68372B 70A4B2 6F3D86 588D43 352879 B8C76F "
            "6F4F25 433900 9A6759 444444 6C6C6C 9AD284 6C5EB5 959595"
        ),
    )
    # CGA's best-known four: black, cyan, magenta, white.
    write("cga-4.pal", hexes("000000 55FFFF FF55FF FFFFFF"))


if __name__ == "__main__":
    main()
