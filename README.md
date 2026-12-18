# DeluxePaint (Rust)

A Rust re-creation of **DeluxePaint** for the Amiga (Electronic Arts, 1986, by
Dan Silva), ported from the original C source in `reference/DeluxePaint/src`.

Its painting engine follows the original: the tools, brushes, paint modes,
symmetry, color cycling, magnifier and spare page. The program around it
works like a modern desktop paint program: a resizable window, a menu bar
with the usual shortcuts, the system's own cursors, a status bar, and
pictures of any size with square pixels. Pictures keep DeluxePaint's indexed
palette.

DeluxePaint I is only the starting point: features of later versions are
being added, following the DeluxePaint V manual
(`reference/DPaintV/manual.txt`). So far these are:

- Up to 256 colors with a 24-bit palette (Picture ▸ Colors), and eight color
  ranges that can cycle in reverse.
- The Fill Type requester (Mode ▸ Fill Type…, Shift+F, or right-click the
  Fill tool or a filled shape). It fills solid, with the brush (stretched,
  wrapped line by line, or tiled as a pattern), or with a gradient through a
  range. As in DeluxePaint V, From Brush keeps the current brush as the
  Pattern fill's pattern, shown in the requester, so the brush is free
  again. Load Pattern… opens one from a file (the library's patterns
  folder holds DeluxePaint V's) and offers its colours. Gradients run through a
  range: horizontal, vertical, per line, along a line, circular, contours or
  a highlight. Gradients can be dithered with no dither, random noise, a
  fixed pattern or Floyd-Steinberg (Smooth). Line, Circular, Contours and
  Highlight wait after the shape is drawn: a line follows the pointer from
  the shape's middle, and a click sets the direction or the center. Esc or
  the right button drops the shape.
- DeluxePaint V's paint modes: Matte (Object), Color, Replace, Smear, Shade,
  Blend, Cycle, Smooth, Mix and Rubthru. Blend, Smooth and Mix average real
  colors and paint the nearest palette color; Rubthru copies the spare page
  through the brush.
- Brush pickup by rectangle, lasso (click corners or drag freehand; close it
  at its start or with Space) or magic wand (the connected area that isn't
  background, or with Ctrl only that color). Choose the Brush Selector again,
  or press `b` while it's active, to go to the next pickup shape, or
  right-click it for a menu of the shapes (its icon shows which). The right
  button cuts instead of copying. What you pick up is your brush: click to
  stamp it, Esc to put it down (Shift+B takes it up again), Delete to
  clear where it came from, Ctrl+X to cut it (copy, then clear), or
  Picture ▸ Crop to Brush to crop the picture to where it came from.
  Ctrl+A (Edit ▸ Select All) picks up the whole picture.
- Moving around: drag with the Hand tool, hold Space and drag, or drag
  with the middle button; the wheel scrolls, Ctrl+wheel or a trackpad
  pinch zooms. Space (or Enter) still finishes a polygon or lasso.
- The Eraser paints the background color with the brush (as the right
  button does with the other tools). Double-click a tool to open its
  settings, as the right button does.
- Tooltips: rest the pointer on a tool, pen, color or animation button to
  see its name, shortcut and what the right button does.
- Settings dialogs: Spacing (right-click the line, curve or an outline
  shape: Continuous, N Total, Every Nth, Airbrush), Airbrush Settings
  (right-click the airbrush: Old Style or Standard, radius and flow; the
  Standard airbrush tints toward the foreground color) and Grid (right-click
  the grid tool: spacing in pixels, or Adjust to drag it).
- The Effect menu:
  - **Stencil**: Make… (`` ` ``) protects every pixel in the colors you pick;
    Paint marks the protected area with the brush (choose it again to finish);
    Remake takes in newly painted pixels of the locked colors; Reverse, On
    (`'`), Show (a pink half-tone over protected pixels) and Free. A brush
    picked up under a color stencil leaves the locked colors out.
  - **Background**: Fix keeps the picture as it is underneath, so erasing,
    painting in the background color and Clear bring it back; Lock FG
    protects what was painted since; Free merges it.
  - **Anti-alias** None, Low or High: edges of new paint take in-between
    palette colors.
  - **Process** (Alt+P) Tint, Hue or Value: paint changes only that part of
    the colors it lands on.
  - **Translucency** (Alt+T, Ctrl+T for the percentage): that much of the
    picture shows through new paint. Process and Translucency work on the
    picture as each stroke began, so a stroke doesn't build up over itself.
  - **Texture** (DeluxePaint V): Load… takes any picture as a background
    texture, tiled over the canvas, and turns it on. Paint, fills and shapes
    then go on only as much as the texture lets them at each pixel, so a
    canvas, paper or wood grain shows through. An IFF picture's pixel
    values are the levels (its palette is ignored, as in DeluxePaint V);
    other formats go by brightness. On toggles it (and loads one if there
    is none), Invert swaps where paint goes, Free forgets it. The library's
    textures folder holds DeluxePaint V's 51 textures.
  - **Media** (DeluxePaint V), with a texture on: how paint lands on what
    is there. Chalk builds the colour up through the texture, Felt Tip
    darkens over other colours like a dirty marker, Oil moves the hue,
    saturation and brightness toward the paint like an oil pastel, and
    Watercolour lays a soft tint. Ported from DeluxePaint V's media
    libraries. They show best in 256-colour pictures.
  - **Perspective**: Do (keypad Enter) turns the brush in 3D around its
    handle. Keypad 7/8, 4/5 and 1/2 turn it about X, Y and Z (Shift: the angle
    step, 90° by default), 9, 6 and 3 straighten one axis, 0 resets, `.` sets
    the perspective center, `;` and `'` move the brush plane nearer and
    farther, keypad `/` and `*` the eye's distance, and keypad − fills the picture
    with the brush's plane. Without a keypad, the main digit keys do the
    same while Perspective is on. The panel shows a wire frame; click to
    paint the turned brush.
  - The status bar lists the effects that are on.


## Installing

Each release has a Mac disk image, a Linux `.deb` and AppImage, and a
Windows setup program (see `release-notes/` for each version, and
RELEASING.md for making one). To build and install from source instead:
`tools/install.sh` on Linux or a Mac (then `tools/make_mac_app.sh` for the
Mac app), or `tools\install.ps1` on Windows; each offers to install Rust
first and puts DeluxePaint in the app menu.

## Running

```sh
cargo run --release -p deluxepaint -- [WIDTHxHEIGHT] [depth] [picture.iff]
```

- `WIDTHxHEIGHT`: the size of the new picture (800x600 by default). File ▸
  New… (Ctrl+N) offers 320×200, 640×480, 800×600, 1024×768, 1280×720,
  1920×1080 and the window's size, or any width and height, and chooses
  indexed or RGB, the number of colors and the background (the current
  background color, white or black). It remembers your choices.
- `depth`: bitplanes, 1–8 (2 to 256 colors; 5 by default).

A picture named on the command line is opened at start.

## Files

- **Opening** (File ▸ Open): IFF ILBM and PBM (PC DeluxePaint), PNG and
  APNG, GIF, JPEG, BMP, WebP, TIFF and PCX, at their own
  size and in their own colors. A picture of 256 colors or fewer opens
  exactly as an indexed picture, and a PNG's or GIF's palette keeps its
  order. A picture of more colors (a photo, HAM, 24-bit IFF) opens as an
  RGB picture, every color kept (see RGB pictures below). Animated GIFs,
  APNGs and WebPs open as animations. File ▸ Open Recent lists the last
  ten files opened or saved.
- **Amiga pictures**: extra half-brite pictures open with their 64
  colors, and HAM and 24-bit IFF pictures as RGB pictures. HAM and 24-bit
  brushes and animations (DeluxePaint V's fish AnimBrushes) open in the
  best 256 colors, dithered unless File ▸ Dither Full-Color Pictures is
  off. The Amiga's display modes aren't emulated: these are only read.
- **RGB pictures** (DeluxePaint V's 24-bit backing store): each picture
  is indexed (up to 256 palette colors, as on the Amiga) or RGB (any of
  16.7 million), shown in the status bar; Picture ▸ Mode converts.
  Indexed to RGB loses nothing. RGB to Indexed keeps the palette if it
  holds every color, else makes the best palette of the picture's number
  of colors (Picture ▸ Colors), dithered as the preference says, and
  asks first. In an RGB picture the palette is colors to pick from: any
  color paints as itself, the mixer's spare slots and the eyedropper
  included, and gradients, Smooth, Blend, Smear, Translucency, Process,
  the media and Anti-alias blend freely. Brushes, AnimBrushes and
  patterns loaded into an RGB picture keep their own colors (HAM ones,
  like DeluxePaint V's fish, in full color), and a HAM animation opens as
  an RGB animation. Shade moves colors near the range's colors smoothly
  along them, a little each dab, and Cycle steps through the range's
  gradient. Make Stencil works as DeluxePaint V's 24-bit one: click
  colors in the picture (the right button unlocks), with a Tolerance for
  similar colors, Fine Tune for exact ones and Show to preview. Fill
  Type's Tolerance does the same for flood fill and the magic wand.
  Color cycling, frame palettes and Remap work on palette numbers and
  are unavailable there.
- **Saving**: Save As offers IFF ILBM, PNG, GIF, JPEG, BMP, WebP
  (lossless), TIFF, PCX and IFF PBM (`.lbm`, PC DeluxePaint), and the
  extension chooses. Save then keeps saving to that file in that format.
  When a format loses something (the color-cycling ranges you set, or
  JPEG's exact colors, or WebP's and TIFF's palette order, or an RGB
  picture's colors in GIF, PCX or PBM), the first save to that file says
  what and offers IFF instead. PNG, GIF, BMP, PCX and PBM keep the
  palette and pixels exactly. An RGB picture saves as a 24-bit IFF
  (with its palette), and in full color as PNG, JPEG, BMP, WebP and TIFF.
  Anim ▸ Save writes an IFF ANIM, an animated GIF or an animated PNG (an
  RGB animation: APNG in full color, the others in its best 256 colors).
  Brushes save as IFF, or PNG, GIF or WebP with their transparent color
  (an RGB picture's: 24-bit IFF with a mask, or PNG and WebP with
  alpha).
- **Printing** (File ▸ Print, Ctrl+P): the picture, fitted to the page,
  through the system's print dialog (on Linux, the desktop's print
  service, xdg-desktop-portal), which sets the paper size and
  orientation. On a Mac, File ▸ Page Setup… (Ctrl+Shift+P) does too, and
  until it's used each print turns the page to the picture's shape.
- **Clipboard**: Edit ▸ Copy (Ctrl+C) puts the brush on the system
  clipboard as an image, its transparent color clear (the picture, when
  there is no brush). Edit ▸ Paste as Brush (Ctrl+V) makes the
  clipboard's image the brush, in the nearest palette colors (in an RGB
  picture, in its own).
- **Preferences** are kept between runs: the window's size, the View
  menu's settings, dithering and the recent files, in
  `~/.config/DeluxePaint/settings.txt` on Linux (the system's settings
  folder elsewhere).

## Using it

- **Left button** paints in the foreground color. **Right button** paints in
  the background color, which erases.
- **Text and fonts**: the Text tool (`t`) types in the foreground colour
  where you click; Return starts a new line, Backspace erases, and text
  that reaches the picture's right edge goes on below where typing began.
  Font ▸ Choose Font… (Ctrl+Shift+T, or the right button on the Text
  tool) picks the font: the built-in 8 × 8 font, the system's TrueType
  and OpenType fonts at any size, or Amiga bitmap fonts from folders
  added with Font ▸ Add Font Folder… (DeluxePaint V's Font Dir), such as
  DeluxePaint V's Kara colour fonts. A colour font paints in its own
  colours and offers to put them in the palette. Bold (Ctrl+B), Italic
  (Ctrl+I) and Underline (Ctrl+U) are drawn on any font, as the Amiga
  did; Smooth Edges blends a system font's edges into the picture's
  colours. The font is kept between runs.
- **Menus**: File, Edit, Picture, Brush, Mode, Effect, Anim, Font, View and Help. Shortcuts:
  Ctrl+O open, Ctrl+S save, Ctrl+Shift+S save as, Ctrl+Z
  undo, Ctrl+Shift+Z or Ctrl+Y redo, Ctrl+Q quit.
- **Undo and redo** go back and forward many steps (up to 200, or 256 MB
  of changes), each a stroke, fill or other change. In an animation, each
  step belongs to its frame, and undoing one goes to that frame. Painting
  after undoing ends what Redo could bring back. Opening a picture,
  setting the frames or going down to fewer colors starts the history
  afresh. The undo button redoes with the right button.
- **Scrolling**: the mouse wheel (Shift for sideways), the scrollbars, or
  the arrow keys.
- **Zoom**: View ▸ Zoom In, Zoom Out, Actual Size and Fit in Window, from
  12.5% to 3200%, shown in the status bar. Ctrl+wheel zooms around the
  pointer. Above 100% pixels stay square and sharp, with a grid between
  them from 800% (View ▸ Pixel Grid); below it, the view averages the
  pixels. The magnifier (`m`, View ▸ Magnifier) is separate: DeluxePaint's
  split view with its own zoom: its zoom button in the panel, `<` `>`, or
  Ctrl+wheel over it.
- **Picture size**: Picture ▸ Crop to Brush crops to where the brush was
  just picked up (undo brings the rest back). Picture ▸ Canvas Size… crops the picture or adds room
  around it (new area in the background color), choosing which edges stay
  put; Picture ▸ Scale Picture… stretches or shrinks it, keeping its
  proportions or not, Sharp (no new colors) or Smooth (blended, then the
  nearest palette colors). The spare page, stencil and fixed background
  change with it, and Undo puts the old size back.
- **Animation** (the Anim menu): Frames ▸ Set Count makes frames (copies of
  the current one); Add, Copy, Delete and Frame Rate work on them. The strip
  under the picture (Alt+A) steps and plays them, adds and deletes frames,
  switches the LightTable, and has a slider across the frames; the status
  bar shows the frame. Hold Alt as you press the button to animpaint: each
  stamp goes on the next frame. Right-click CLR to clear the current frame,
  a range or all of them. Anim ▸ Open and Save read and write IFF ANIM
  files (DeluxePaint's delta method 5) and animated GIFs; opening a
  picture with several frames loads it into the current frame.
- **Move** (Anim ▸ Move…, `Shift+M`): moves and turns the brush through 3D
  over the frames, from where it was last stamped. Distance (X, Y up, Z
  away) and Angle, each along the screen's or the brush's own axes; Count,
  Slow out and Slow in; Cyclic for moves that loop; Go from or Come to (the
  move ends at the stamp); Record forward, in place or backward. Start and
  End with Adjust… set key frames by dragging a wire frame (Ctrl+drag for
  depth, the keypad to turn, Return to set), and Fade fades the brush
  between them. Preview shows the move as a wire frame; Draw paints it,
  Trails carries each frame on to the next, Fill paints the brush's whole
  plane. Go Back returns to the last stamp, Zero clears the numbers, and
  Load… and Save… read and write DeluxePaint V's Move files. Undo takes
  the stamps back a frame at a time.
- **Camera Move** (Anim ▸ Camera Move…, `Shift+N`): frames filmed by a
  camera moving over the spare page, which can be larger than the picture
  (Picture ▸ Spare Page ▸ Open into Spare… puts any picture there, its
  colors matched to the palette): scrolling backgrounds and zooms. Distance
  X, Y and Z (positive Z zooms in), Count, Slow out and Slow in, Cyclic,
  Go from or Come to, and Wrap, which repeats the page past its edges.
  Start and End with Adjust… show the whole spare page with the camera's
  box to drag (Ctrl+drag zooms, `.` centers it on the pointer, `0` back to
  full size). New replaces the animation with the camera's frames (asking
  first); Before and After insert them around the current frame. Camera
  moves save in this program's own format (`.cmove`): DeluxePaint V's
  layout isn't known.
- **AnimBrushes**: Anim ▸ AnimBrush ▸ Pick Up takes the same box from
  several frames as the cels of one brush, which steps through them as you
  paint (Settings: forward, backward or ping-pong, the duration, the
  current cel). Flips, rotation by 90° and stretching apply to every cel.
  AnimBrushes open and save as ANIM files too. Brush ▸ Spare keeps a
  second brush (Brush → Spare, Alt+N; swap them with Alt+B), and Morph →
  Spare (Alt+M) makes an AnimBrush that changes the brush into the spare
  one over the cels you ask for (DeluxePaint V's metamorphosis; try
  egg.brush and chicken.brush from the library).
- **Frame palettes** (DeluxePaint V): Anim ▸ Frames ▸ Set Frame Palette
  gives frames a palette of their own (a new one, or another's by number);
  the colours change as you move through the frames and as it plays, and
  ANIM files keep them. Frame Palette Info lists which frames use which
  palette and frees one.
- **LightTable** (Effect ▸ LightTable, `l`): up to four other frames, or the
  spare page, show faded in the picture's background, for drawing
  in-betweens. Settings picks each layer's frame (−1 the previous, 1 the
  next, 0 the spare) and how far it fades toward the background color.
  Merge paints what it shows into the frame.
- **Tool panel**: click a tool. Shape tools are split diagonally: the
  upper-left half draws the outline, the lower-right half the filled shape.
  The button beside the magnifier zooms the magnifier: click to zoom in,
  Shift+click or right-click to zoom out (its icon shows a minus while
  Shift is held).
  Right-clicking a tool opens its options: Spacing for lines, curves and
  outlines, Fill Type for the Fill tool and filled shapes, the airbrush and
  grid settings and the symmetry dialog. In the color
  grid, the left button picks the foreground color and the right button picks
  the background. Right-clicking the color display opens the Color Mixer.
- **Safety**: quitting (or closing the window), New, Open and Anim ▸ Open
  ask first when the picture or animation has unsaved changes: Save…,
  Don't Save or Cancel. Undoing back to the saved state counts as no
  change. Clearing (the trash can, `K`) and going down to fewer colors when
  that changes pixels also ask first.
- **Color Mixer** (Picture ▸ Color Mixer, `p`, or the right button on the
  color display): a panel that stays up while you paint, as in DeluxePaint
  V. `p` hides it and keeps its mixing area; OK or Cancel close it.
  - The **Color Set** has 256 slots: the palette first (edged white), then
    spare colors to try things with (edged blue); empty slots are checked.
    A spare color paints as the palette color nearest it.
  - RGB and HSV sliders (H in degrees, S and V in percent) change the
    current slot, and the picture with it.
  - Copy, Exchange and Spread (through HSV) take the next slot clicked.
    Select, Alt-click and Shift-click choose several slots; Delete empties
    the spare ones. Scale turns old 4-bit colors into full ones. Undo
    takes back the last change and Revert everything since the mixer
    opened.
  - The **mixing area** is wet paint: paint in it with any color and the
    colors blend as you push them. Click a well at either end to drop the
    current color in: two wells blend across the area. Copy then a click
    clears the area to the color, and Pick then a click puts a color from
    the area into the current slot.
  - Range, 1–8, Reverse and Speed set the color-cycling ranges as before.
- **Palettes**: Picture ▸ Color Control ▸ Open Palette… takes the colors of
  a DeluxePaint palette file (`.pal`, `.set`: an ILBM with no picture) or of
  any picture or brush; Restore Palette undoes it. Save Palette… writes one,
  with the mixer's spare colors after the palette (a Color Set).
- **Library**: palettes (grays, hues, pastel, earth, skin, web, PC, Windows,
  Mac, Amiga Workbench, C64, CGA) DeluxePaint V's brushes and two of its
  AnimBrushes (dragon, sweep) come built in. The first time a dialog needs them they are unpacked into the
  per-user data folder: `~/.local/share/DeluxePaint` on Linux,
  `~/Library/Application Support/DeluxePaint` on a Mac,
  `%APPDATA%\DeluxePaint` on Windows. The palette, brush and AnimBrush dialogs
  start there, and your own can be saved beside them. Deleting one keeps it
  deleted; a newer version adds only its new files.
- **Ranges**: the palette has eight ranges. Picking a color selects the first
  range that holds it; Shade, Cycle and gradient fills use the current
  range. With no range set, Shade steps through every color.

### Keys (from CHPROC.C)

| Key | Action | Key | Action |
|---|---|---|---|
| `d` / `D` | freehand / 1-pixel freehand | `s` | dotted freehand |
| `v` | line | `q` | curve |
| `r` / `R` | rectangle / filled | `c` / `C` | circle / filled |
| `e` / `E` | ellipse / filled | `f` | flood fill |
| `a` / `A` | airbrush / Old Style or Standard airbrush | `t` | text |
| `b` / `B` | pick up brush (again: next pickup shape) / back to user brush | `x` `y` `z` | flip brush horizontally, flip vertically, rotate 90° |
| `Z` | stretch brush | `h` / `H` | halve / double brush |
| `,` | pick a color off the picture | `[` `]` `{` `}` | step foreground / background color |
| `.` `-` `=` | 1-pixel pen, smaller pen, larger pen | `/` | symmetry on/off |
| `g` / `G` | grid on/off, fixed grid | `m` / `n` | magnifier, center the view on the pointer |
| Ctrl+= Ctrl+− Ctrl+0, Ctrl+wheel | zoom the view in, out, 100%; around the pointer | arrows | scroll |
| `<` `>` | magnifier zoom | | |
| `u` / `U` | undo / redo | `K` | clear to the background color |
| `j` | swap to the spare page | `p` | Color Mixer |
| `Tab` | color cycling on/off | `F1`–`F8` | paint mode: Matte, Color, Replace, Smear, Shade, Blend, Cycle, Smooth |
| `Alt+[` `Alt+]` | previous / next range | `F9` / `F10` | hide the status bar / the tool panel |
| `1` / `2` | previous / next frame | `3` / `Shift+3` | go to frame / go there again |
| `4` / `5` / `6` | play / play once / ping-pong (Space stops, `r` reverses) | `7` / `8` (Shift: first, last) | AnimBrush cel |
| `l` / `Alt+L` | LightTable on/off, dim | `Ctrl+1`–`Ctrl+4` | LightTable layers |
| `Alt+A` | animation strip | `Alt+=` | add a frame |
| Alt + paint | animpaint: a frame per stamp | `F11` / Help | help |
| `Space` | finish or cancel the current operation | `Esc` | cancel what's half done; else put down a picked-up brush |

## Layout

- `crates/engine` (`dpaint-engine`) holds pure logic with no GUI: bitmaps,
  lines, conics, curves and polygons, flood fill, brushes and their
  transforms (flip, rotate, stretch, shear, bend, remap), the paint modes,
  symmetry, fill types and gradients, color cycling, the palette and HSV,
  picture resizing, Move paths (`movement.rs`), IFF ILBM and ANIM reading and writing (HAM, half-brite and 24-bit included), and color reduction (`quantize.rs`). Unit tests
  are in `crates/engine/tests`; `cargo run -p dpaint-engine --example
  animinfo FILE` describes an ANIM file and `--example ilbminfo FILE...`
  an ILBM.
- `crates/app` (`deluxepaint`) is the program, built on winit and softbuffer.
  - `dp.rs`: the program state and the interaction-mode machine (PAINTW.C,
    MODES.C, PRISM.C, CHPROC.C)
  - `modes.rs`: the interaction-mode table
  - `draw.rs`: painting operations and XOR feedback
  - `panel.rs`: the control panel; `tips.rs` its tooltips; `popup.rs` the
    Brush Selector's menu
  - `pan.rs`: dragging the view (Hand, Space, the middle button)
  - `newreq.rs`: File ▸ New…
  - `movereq.rs`: the Move requester, its Preview and Adjust
  - `camera.rs`: Camera Move
  - `anim.rs`, `strip.rs`: animation frames, playing, the LightTable and
    AnimBrushes; the animation strip
  - `icons.rs`: the panel's pen and tool icons, small SVG drawings rendered
    with resvg at the display's resolution
  - `menus.rs`: the menu bar
  - `requesters.rs`: the Fill Type, symmetry, stencil and message dialogs
  - `mixer.rs`: the Color Mixer
  - `confirm.rs`: the "Are you sure?" dialogs and unsaved-change tracking
  - `forms.rs`: settings dialogs built from controls (Spacing, Airbrush,
    Grid)
  - `render.rs`: composing the window
  - `screen.rs`, `text.rs`: the indexed window buffer, interface colors and text
  - `input.rs`: mouse routing
  - `files.rs`: open and save, the dialogs, the lossy-format warning
  - `formats.rs`: PNG and APNG, GIF, JPEG, BMP, WebP, TIFF, PCX
  - `history.rs`: undo and redo
  - `clipboard.rs`, `prefs.rs`: the clipboard, preferences and recent files
  - `print.rs`: printing; `macos.rs`: files the Finder opens; `icon.rs`: the icon
  - `snapshot.rs`: a headless test harness
- `assets/palettes` is generated by `tools/make_palettes.py`;
  `assets/brushes` and `assets/animbrushes` hold DeluxePaint V's
  brushes and two AnimBrushes. `crates/app/build.rs`
  compiles both into the program (`library.rs`).
- `tools/extract_art.py` regenerates `crates/engine/src/art.rs` (tool icons,
  the pen menu, cursors) from the original C bitmap arrays.

## Differences from the original

- The interface is modern: a conventional menu bar with smooth text (the
  bundled Inter font, under the SIL Open Font License in `assets/fonts`), a
  status bar, scrollbars, system cursors and dialogs in the interface's own
  colors. The Amiga version drew all of these in the picture's palette.
- Pictures can be any size, with square pixels, and the window resizes.
- Feedback is drawn on a fresh copy of the picture each frame. The original
  saved what was under it and erased it again; the result looks the same.
- Curves are quadratic Béziers through the drag points, and Bend is a single
  parabolic bulge. These approximate the original's conic routines.
- The Choose Font dialog is the program's own, not the Amiga's ASL
  requester, and adds the system's fonts and a search field.
- The LightTable fades layers toward the background color; DeluxePaint V
  added black, which is the same on a black background.
- The number keys step and play frames, as in DeluxePaint V; DeluxePaint I
  used them to change the color's red, green and blue.
- Print is gone (save a PNG and print that), and file requesters are the
  system's own dialogs.

## Testing without a window

```sh
target/debug/DeluxePaint --snapshot out.png "click 982 88; drag 200 150 400 300" [1024x720]
```

This plays a script of mouse and key events (see `snapshot.rs` for the
commands) into a fresh DeluxePaint with an 800x600 picture, in a window of
the given size, and writes the window to a PNG. Coordinates are logical
window pixels.
