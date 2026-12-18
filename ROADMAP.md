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
| 6 | Modern essentials and more formats | Done |
| 7 | Fonts | Done |
| 8 | Pattern and texture fills | Done |
| 9 | RGB (true-colour) pictures | Built; in testing |
| 10 | Macros | Planned |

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
  display modes are not emulated, and phase 10 would open these in full
  colour.
- Save As offers IFF, PNG, GIF, JPEG and BMP; the extension chooses.
  File ▸ Export PNG (Ctrl+E) is gone.
- After a Save As to another format, Save keeps saving to that file. The
  first save to a file in a format that loses something (colour-cycling
  ranges the user set, or JPEG's exact colours) says what and offers
  Save as IFF instead.
- Anim ▸ Save writes animated GIFs; brushes save as PNG or GIF with their
  transparent colour.
- More formats moved to phase 6.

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

### 6. Modern essentials and more formats: done

What a modern paint program is expected to have, and the rest of the
file formats.

- Done: multi-level undo and redo (Ctrl+Z, Ctrl+Shift+Z / Ctrl+Y, `u` /
  `U`), up to 200 steps or 256 MB, each step the changed rectangle.
  DeluxePaint kept one step.
- Done: the system clipboard: Edit ▸ Copy puts the brush (or the
  picture) on it as an image; Edit ▸ Paste as Brush makes its image the
  brush, its colours matched to the palette.
- Done: File ▸ Open Recent (ten files).
- Done: preferences kept between runs in the per-user settings folder:
  View menu settings, dither, window size, recent files. (The window's
  place isn't kept: Wayland doesn't allow it, and monitors change.)
- Done: File ▸ Print (Ctrl+P), through each system's own dialog: the
  desktop's print portal on Linux (it prints a PDF made here),
  NSPrintOperation on a Mac, the common Print dialog on Windows. The
  picture fits the page, its pixels square and sharp. Mac and Windows
  printing compile here but are tested on those machines.
- Done: more formats, opening and saving through Save As: WebP (animated
  ones open; saving writes one lossless frame), APNG (opens and saves
  animations), TIFF, PCX, IFF PBM (PC DeluxePaint II, `.lbm`).
- Done: releases and installers, set up like RandomCard's (RELEASING.md):
  one version in Cargo.toml, shown in Help ▸ About; a version tag builds
  a draft pre-release with a Mac disk image (Apple silicon and Intel), a
  .deb and an AppImage for x86_64 and arm64 Linux (built on glibc 2.17),
  and a Windows setup program (Inno Setup) and zip. Each installer adds
  the icon and opens IFF pictures and animations with DeluxePaint, and
  offers it under Open With for the other formats. A Mac's Finder opens
  files through `macos.rs`. CI runs clippy and the tests on all three.
  The tools/ install scripts build from source, as in RandomCard and
  Tempest. Not signed or notarized yet.

### 7. Fonts: done

- Done: the Choose Font dialog (Font ▸ Choose Font…, or the right
  button on the Text tool): families with a search field, styles, sizes,
  Bold, Italic, Underline, Smooth Edges and a preview (`fontreq.rs`).
- Done: the system's TrueType and OpenType fonts at any size, found in
  the background at start (`fonts.rs`), drawn with fontdue; Smooth Edges
  blends their edges into the nearest palette colours.
- Done: Amiga bitmap fonts from folders the user adds (Font ▸ Add Font
  Folder…, DeluxePaint V's Font Dir), colour fonts included
  (`amigafont.rs` in the engine): the Kara fonts paint in their own
  colours and offer their palette, as in DeluxePaint V.
- Done: proportional text, kerning, wrapping at the right edge to below
  where typing began, and Backspace that erases exactly each character.
- Not shipped: the Kara fonts and DeluxePaint V's own font stay on the
  CD; the user adds their folder.

### 8. Pattern and texture fills: done

- Done: Fill Type ▸ From Brush keeps the brush as the Pattern fill's
  pattern, with a sample in the requester (DeluxePaint V). The CD's
  `.PAT` files are ordinary IFF brushes.
- Done: Effect ▸ Texture ▸ On, Load…, Invert, Free. The texture is tiled
  over the canvas, and its levels thin every pixel painted, through the
  same path as Translucency (`Texture` in the engine's `paint.rs`).
- Done: Page Setup on the Mac, and paper size and orientation in its
  print panel (the user's request; Linux's and Windows' dialogs have
  them).
- Later done: DeluxePaint V's Media libraries, ported from their 68000
  code (see Not scheduled).
- Done: the CD's 12 patterns and 51 textures ship in the library
  (`assets/patterns`, `assets/textures`, the user's choice), and
  Fill Type ▸ Load Pattern… and Texture ▸ Load… start there.

### 9. RGB (true-colour) pictures: built, in testing

Moved ahead of macros by the user (2026-12-18), as worth more to a
modern paint program.

Each picture is either indexed (up to 256 palette colours, as now) or
RGB (any of 16.7 million colours), chosen per picture, as in GIMP's and
Aseprite's colour modes, with conversion both ways.

- Indexed pictures keep everything classic: colour cycling, ranges,
  Shade and Blend along the palette, stencils by colour, exact pixel art.
- RGB pictures open photos and full-colour files without loss and allow
  smooth blending, soft and anti-aliased edges. The palette becomes a set
  of swatches; features built on palette numbers (cycling, ranges,
  stencils by colour) get RGB meanings or are unavailable.
- This is DeluxePaint V's 24-bit backing store, done the modern way.

In stages, each usable on its own:

1. RGB pictures: open full-colour files without dithering, show, save
   and convert both ways (Picture ▸ Mode ▸ Indexed / RGB); painting with
   solid colour, the shapes and undo.
2. Brushes picked up and painted in full colour; fills and gradients;
   the blending effects (Translucency, Process, textures and media,
   Anti-alias) and Smooth, Blend and Smear blending freely.
3. Everything else given an RGB meaning or greyed with a reason: colour
   cycling, Shade and Range, stencils by colour (DeluxePaint V's
   tolerance and Fine Tune for 24-bit), frame palettes, and a colour
   tolerance for flood fill and the magic wand (exact matching picks out
   single pixels in a photo).

Stage 1 done (2026-12-18):

- Pixels are 32-bit everywhere (`bitmap::Pixel`): a palette index, or in
  an RGB picture 0xRRGGBB. Indexed pictures behave exactly as before
  (old and new builds' snapshots compared pixel for pixel).
- `PaintState::rgb`: `nearest` and `rgb_of` are the identity, so every
  mode that mixes colours keeps the mix; Xor complements 24 bits.
- `Dp::rgb`, `rgbmode.rs`: Picture ▸ Mode ▸ Indexed / RGB (Indexed asks
  when colours would be lost: best palette of the current size, dithered
  as the preference says); every frame, the spare page, the brushes,
  the AnimBrush, the fixed background and the colours in use convert.
  `fg`/`bg` are colours in an RGB picture; palette cells, the mixer and
  the eyedropper set them (`slot_pixel`, `pixel_slot`).
- Opening: more than 256 colours opens as RGB (`Opened::full`, from
  `formats::read` and `iff::read_ilbm_full`, HAM and 24-bit included);
  an indexed picture opened over an RGB one is indexed again; into a
  frame of an RGB animation it is converted.
- Saving: 24-bit ILBM (red planes first, palette in the CMAP);
  PNG/JPEG/BMP/WebP/TIFF in full colour; GIF, PCX, PBM, ANIM and animated
  GIF in the best 256 with a warning; APNG in full colour. Brushes:
  24-bit ILBM with a mask plane (read back too), PNG and WebP with alpha.
- Shown through the true-colour layer (`Screen::picture`, and
  `magnify_rgb` for the magnifier); the current-colours box too.
- Already in from stage 2: gradients run smoothly through the range's
  colours (`FillSource::ramp`); brushes, Smooth, Blend, Smear,
  Translucency, Process, texture, media and Anti-alias all work in full
  colour; Scale Picture's smooth scaling and Morph keep full colour.
- Greyed in RGB until stage 3 (`dp::rgb_unready`): Shade and Cycle
  modes, colour cycling, Make/Remake Stencil, frame palettes, Remap.

Stage 2 done (2026-12-18):

- AnimBrushes into an RGB picture: in their colours, each frame through
  its own palette; HAM ones (the CD's fish) in full colour
  (`anim::read_anim_full`). Anim ▸ Open opens a HAM animation as an RGB
  animation.
- Fill Type ▸ Load Pattern in an RGB picture: the pattern in its own
  colours, without asking about the palette; the Fill Type dialog's
  range strip shows the smooth ramp.
- Checked with RGB pixels: brush flips, rotations, stretching,
  perspective, AnimBrush pickup, textures, media, Process, Anti-alias.
- The clipboard and printing want a look on Mac and Windows.

Stage 3 done (2026-12-18); a long testing phase follows (the user):

- Shade in an RGB picture (`PaintState::set_shade_ramp`,
  `paint::shade_rgb`): the range's colours make a path through the colour
  cube; a colour within 24 of it moves a quarter of a palette step along
  it per dab (left button up, right down), so strokes build up
  smoothly. Colours far from the path are left alone, as colours
  outside the range are in an indexed picture.
- Cycle mode in an RGB picture: each dab steps the colour an eighth of a
  palette step along the range's gradient, wrapping at the end; it runs
  whatever the starting colour.
- Make Stencil in an RGB picture is DeluxePaint V's 24-bit requester
  (`rgbsel.rs`): click colours in the picture (right button unlocks),
  Tolerance 0 to 48 (starts at 4), Fine Tune for one exact colour, Show
  to preview, Clear, Invert. It opens beside the picture, wherever it
  covers least of it. Remake, Reverse and brush pickup use the
  clicks; changing mode drops a stencil by colour.
- Fill Type ▸ Tolerance (RGB pictures only, 0 to 48, starts at 0): how
  alike colours must be for flood fill and the magic wand.
- Still greyed in RGB (`dp::rgb_unready`), now with a reason when a
  shortcut asks (Tab for cycling): colour cycling, frame palettes and
  Remap, which only mean something for palette numbers.
- File ▸ New… (Ctrl+N, `newreq.rs`; the user, 2026-12-18, replacing a
  submenu of sizes): size presets or any width and height, Swap,
  Indexed or RGB, the number of colours, and a Current, White or Black
  background. The choices are remembered (`new_picture` in the
  settings file), and the blank picture at start is RGB when the last
  New was. No frame count: the Anim menu's Set Count does that.
- Things to judge in testing: whether a quarter step suits Shade,
  whether the eighth step suits Cycle, the tolerance scale (one step is
  17 of 255 summed over red, green and blue, as DeluxePaint V's 16 levels
  a gun).

### 10. Macros: planned

After RGB (the user, 2026-12-18). DeluxePaint V's macros were ARexx
scripts, and there is no ARexx, nor one scripting language on every
platform. The plan: a recorder, not a language. Record Macro writes the
menu choices, keys and mouse actions in the command format the snapshot
scripts already use (plain text, editable); macros are assigned to
function keys, saved, loaded and played, as in DeluxePaint V. An
embedded language could be added on top later if wanted.

## Modern conventions review

Started 2026-12-18 (the user: find where the program works the Amiga or
DeluxePaint way and consider the common way; the user hadn't thought to
press `.` to put a brush down). Done so far:

- File ▸ New… dialog (size, kind, colours, background) instead of a
  submenu of sizes.
- Esc cancels what is half done, else puts down a picked-up brush for
  the pen used before (`Dp::escape`); it used to do nothing.
- Tooltips on the tool panel, pens, colours and the animation strip
  (`tips.rs`): name, shortcut, the right button's use, and per
  triangle for the hollow/filled shape buttons.
- Picture ▸ Crop to Brush: crop to where the brush was picked up.
- Edit ▸ Clear Picture showed `K`; its key is Shift+K.

The user took every recommendation (2026-12-18); all done:

1. Panning (`pan.rs`): a Hand tool (the panel grew a row, with the
   Eraser), Space held and dragged, or the middle button, as in GIMP,
   Krita and Photoshop. Space still finishes a polygon or lasso when one
   is half done, and Enter does too.
2. Selection keys on a picked-up brush: Delete clears where it came from
   to the background, Ctrl+X cuts it (copy, then clear), Ctrl+A picks
   up the whole picture. The brush stays a brush (DeluxePaint's core).
3. Double-click a tool for its settings, besides the right button.
4. An Eraser tool (paints the background colour); DeluxePaint erases
   with the right button.
5. The Brush Selector's shape (Rectangle, Lasso, Magic Wand) shown on
   its icon, and chosen from a small menu on right-click instead of
   clicking the tool again (which still works).
6. Pinch to zoom on trackpads (winit's `PinchGesture`, sent on Macs).
7. Kept: DeluxePaint's letter keys (`[` `]` colours, `-` `=` brush size,
   `x` flip, `,` eyedropper) rather than Photoshop's (`[` `]` size, `x`
   swap colours, Alt+click eyedropper): they collide, and the tooltips
   and menus now show them.

## Not scheduled

Not on the plan unless asked for: nothing at present. Done from this
list (2026-12-18, at the user's request):

- Multiple-palette animations: Anim ▸ Frames ▸ Set Frame Palette… and
  Frame Palette Info… (with Free); each frame's palette number, switched
  as frames change (also in playback); ANIM files carry a CMAP in each
  frame whose palette changes, read and written (`cmaps` in the engine's
  `anim.rs`). GIF and APNG saves warn that they keep one palette.
- Metamorphosis: Brush ▸ Spare ▸ Brush → Spare (Alt+N), Brush ⇄ Spare
  (Alt+B) and Morph → Spare… (Alt+M), which makes an AnimBrush from the
  brush to the spare brush (`morph.rs`: blended signed distance fields
  for the shape, RGB for the colours; DeluxePaint V's method isn't
  known).
- The paint media: Effect ▸ Media ▸ Chalk, Felt Tip, Oil, Watercolour
  (`media.rs`). Ported from the CD's media libraries' 68000 code, which
  is small: each is one function of the old colour, the paint colour and
  the texture level. They act only with a texture on, as in DeluxePaint V.

Decided against (2026-12-18): pressure-sensitive tablets. Corral pickup
was already done as the Brush Selector's Lasso, with the magic wand.

## Known limits

- Camera Move's New, Before and After can't be undone (as in DeluxePaint
  V), nor can adding or deleting frames: the undo history starts afresh.
- Camera Move files use this program's own format: DeluxePaint V's isn't
  known.
- Move files keep only what DeluxePaint V's do: not Come To, Record, Fade
  or the key frames.
