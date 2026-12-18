#!/usr/bin/env python3
"""Extract DeluxePaint's bitmaps from the original C source into Rust.

Reads the control-panel icons (ACTBMS.C), the pen menu (PENMENU.C), the
dotted pens (DOTBMS.C) and the pointer sprites (CURSBMS.C) from
reference/DeluxePaint/src and writes crates/engine/src/art.rs.

Usage: python3 tools/extract_art.py [reference-src-dir]
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "reference/DeluxePaint/src"
OUT = ROOT / "crates/engine/src/art.rs"

ARRAY = re.compile(r"short\s+(\w+)\s*\[\s*\d+\s*\]\s*=\s*\{(.*?)\}\s*;", re.S)


def arrays(path):
    text = path.read_text(encoding="latin-1")
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    for name, body in ARRAY.findall(text):
        words = [int(w, 16) & 0xFFFF for w in re.findall(r"0x[0-9A-Fa-f]+", body)]
        yield name, words


def rust_name(name):
    # act5H -> ACT5_H, fillCurs -> FILL_CURS
    out = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", name)
    return out.upper()


def main():
    lines = [
        "//! DeluxePaint's bitmaps, extracted from the original source by",
        "//! tools/extract_art.py. Do not edit by hand.",
        "//!",
        "//! Icons are one bit deep, 16 pixels to a word, most significant bit",
        "//! leftmost. Sprites are Amiga hardware sprites: two control words, then",
        "//! a pair of words (plane 0, plane 1) per row, then two end markers.",
        "",
    ]
    for file in ["ACTBMS.C", "PENMENU.C", "DOTBMS.C", "CURSBMS.C"]:
        lines.append(f"// From {file}")
        for name, words in arrays(SRC / file):
            body = ", ".join(f"0x{w:04X}" for w in words)
            lines.append(f"pub const {rust_name(name)}: [u16; {len(words)}] = [{body}];")
        lines.append("")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("\n".join(lines))
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
