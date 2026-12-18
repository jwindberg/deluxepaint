# Roadmap

The goal: a Rust port of Amiga DeluxePaint I, brought as close to
DeluxePaint V as we can (following `reference/DPaintV/manual.txt`), with
the interface of a modern desktop paint program.

## Phases

| # | Phase | Status |
|---|---|---|
| 1 | Painting core | Done |
| 2 | Effect menu | Done |
| 3 | Animation | Done |
| 4 | File formats and display modes | Next |
| 5 | Colour mixer | Planned |
| 6 | Macros | Planned |

### 1. Painting core: done

The DeluxePaint I port and DeluxePaint V's painting features: tools,
pens, brushes and their transforms, paint modes, fill types and gradients,
symmetry, grid, colour cycling, the palette, text, the spare page, IFF
ILBM load and save.

Done alongside it:

- Modern interface: menu bar, shortcuts, system cursors and dialogs,
  square pixels, any picture size, multi-monitor scaling.
- SVG tool and pen icons.

### 2. Effect menu: done

Stencil, Background (fix and free), Anti-alias, Process, Translucency,
Perspective.

### Between 2 and 3: done

- View zoom (View menu, Ctrl+= / Ctrl+− / Ctrl+0, Ctrl+wheel), separate
  from the magnifier, which keeps its own zoom buttons.
- Picture ▸ Canvas Size and Scale Picture.

### 3. Animation: done

- Frames: set count, add, copy, delete, clear; frame rate.
- Playing: play, play once, ping-pong, range; the control strip.
- Animpainting (Alt while painting).
- LightTable (onion skin) with four layers.
- AnimBrushes: pick up, settings, load and save.
- IFF ANIM load and save (delta method 5).
- Move requester: 3D brush moves with key frames, Preview, Draw,
  Trails, Fill, Move files.
- Camera Move over the spare page; Open into Spare for spare pages of
  any size.

Done alongside it:

- Load and Save Palette; the built-in library (generated palettes,
  DeluxePaint V's brushes and two AnimBrushes) unpacked into the user's
  data folder.
- "Are you sure?" dialogs: unsaved changes (Quit, closing the window,
  New, Open), Clear, fewer colours.

### 4. File formats and display modes: next

- Display modes: EHB (extra half-brite), HAM, and 24-bit pictures. The
  CD's angelfish and betta AnimBrushes and its HAM pictures need these.
- Import PNG, GIF and JPEG (and likely BMP), matched to the palette.
  Load currently reads only IFF and PNG.
- Save to PNG, GIF and JPEG through **Save As**, choosing the type in the
  dialog or by the extension. File ▸ Export PNG (Ctrl+E) goes away.
- After a Save As to PNG, GIF or JPEG, Save keeps saving to that file.
  The first time a save would lose something (the colour-cycling ranges,
  the exact palette for JPEG, the other frames of an animation), warn
  once, saying what would be lost and offering IFF instead.
- Animated GIF from the frames.
- Undecided extras: WebP (and animated WebP), APNG, IFF PBM (PC
  DeluxePaint II), PCX.

### 5. Colour mixer: planned

DeluxePaint V's colour mixer.

### 6. Macros: planned

DeluxePaint V's macros were ARexx scripts; this needs its own
equivalent.

## Not scheduled

Not on the plan unless asked for:

- Per-frame palettes (multiple-palette animations).
- Metamorphosis AnimBrushes (morphing one brush into another, with
  Brush ▸ Spare).
- Pattern and texture fills (the CD's patterns and textures).
- The paint media: oil, chalk, felt-tip, watercolour. On the CD these are
  compiled Amiga programs, so they would be rewritten from the manual.
- Colour fonts (the CD's Kara fonts).
- Corral brush pickup.
- Pressure-sensitive tablets.

## Known limits

- Undo takes back only the last frame's stamp of a Move; Camera Move's
  New, Before and After can't be undone (as in DeluxePaint V).
- Camera Move files use this program's own format: DeluxePaint V's isn't
  known.
- Move files keep only what DeluxePaint V's do: not Come To, Record, Fade
  or the key frames.
