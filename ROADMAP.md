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
| 4 | File formats | Done |
| 5 | Colour mixer | Done |
| 6 | Macros | Planned |
| 7 | RGB (true-colour) pictures | Planned, low priority |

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

### 4. File formats: done

- Open PNG, GIF, JPEG and BMP in their own colours. 256 colours or fewer
  open exactly (a PNG's or GIF's palette keeps its order); full-colour
  pictures get the best 256 (median cut), dithered unless File ▸ Dither
  Full-Color Pictures is off. Animated GIFs open as animations, and as
  AnimBrushes.
- Amiga files: extra half-brite opens with its 64 colours; HAM and 24-bit
  IFF pictures, brushes and animations open converted to 256 colours (the
  CD's fish AnimBrushes and HAM pictures). Only reading: the Amiga's
  display modes are not emulated, and phase 7 would open these in full
  colour.
- Save As offers IFF, PNG, GIF, JPEG and BMP; the extension chooses.
  File ▸ Export PNG (Ctrl+E) is gone.
- After a Save As to another format, Save keeps saving to that file. The
  first save to a file in a format that loses something (colour-cycling
  ranges the user set, or JPEG's exact colours) says what and offers
  Save as IFF instead.
- Anim ▸ Save writes animated GIFs; brushes save as PNG or GIF with their
  transparent colour.
- Not done, undecided: WebP (and animated WebP), APNG, IFF PBM (PC
  DeluxePaint II), PCX, TIFF.

### 5. Colour mixer: done

DeluxePaint V's Colour Mixer replaces the old palette dialog: a panel
that stays up while you paint (`p`, Picture ▸ Color Mixer, the right
button on the colour indicator).

- The 256-slot Colour Set: the palette, then spare colours (a spare
  colour paints as the nearest palette colour). Palette files keep the
  spare colours.
- RGB and HSV sliders; Copy, Exchange, Spread, Select (and Alt- and
  Shift-click), Delete, Pick, Scale, Undo, Revert.
- The mixing area: wet-paint blending, wells at either end, Copy to clear
  it, Pick to take a colour from it.
- The ranges' colours, speed and direction, as in the old dialog.
- Left out: the Arrange requester (the mixer shows all 256 slots at
  once) and the Grid switch (the palette's slots are always edged).

### 6. Macros: planned

DeluxePaint V's macros were ARexx scripts; this needs its own
equivalent.

### 7. RGB (true-colour) pictures: planned, low priority

Deprioritized by the user (2026-12-17): after the colour mixer and macros,
if at all.


Each picture is either indexed (up to 256 palette colours, as now) or
RGB (any of 16.7 million colours), chosen per picture, as in GIMP's and
Aseprite's colour modes, with conversion both ways.

- Indexed pictures keep everything classic: colour cycling, ranges,
  Shade and Blend along the palette, stencils by colour, exact pixel art.
- RGB pictures open photos and full-colour files without loss and allow
  smooth blending, soft and anti-aliased edges. The palette becomes a set
  of swatches; features built on palette numbers (cycling, ranges,
  stencils by colour) get RGB meanings or are unavailable.
- Every painting operation (fills, smear, blend, anti-alias, brushes,
  translucency, undo, the file formats) gets an RGB version. This is
  DeluxePaint V's 24-bit backing store, done the modern way.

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
