//! Loading and saving (DPIO.C, DPIFF.C): pictures and brushes as IFF ILBM,
//! through the system's file dialogs, and in the usual formats
//! (`formats.rs`): the extension chooses. A save to a format that loses
//! something warns first, once for each file.

use std::path::{Path, PathBuf};

use dpaint_engine::anim;
use dpaint_engine::Pixel;
use dpaint_engine::cycle;
use dpaint_engine::iff::{self, Ilbm};
use dpaint_engine::palette;
use dpaint_engine::quantize;
use dpaint_engine::{Bitmap, Brush};

use crate::confirm::{After, Choice, ConfirmReq};
use crate::dp::{Dp, Request};
use crate::formats::{self, Format};
use crate::requesters::Requester;

const ILBM_EXT: [&str; 5] = ["iff", "ilbm", "lbm", "pic", "brush"];
const IMAGE_EXT: [&str; 10] = ["png", "apng", "gif", "jpg", "jpeg", "bmp", "webp", "tif", "tiff", "pcx"];
const ALL_PICTURES: [&str; 16] = [
    "iff", "ilbm", "lbm", "pic", "brush", "pat", "png", "apng", "gif", "jpg", "jpeg", "bmp", "webp", "tif", "tiff", "pcx",
];
/// Save As's choices, IFF first.
const SAVE_FORMATS: [(&str, &[&str]); 9] = [
    ("IFF ILBM", &["iff", "ilbm"]),
    ("PNG", &["png"]),
    ("GIF", &["gif"]),
    ("JPEG", &["jpg", "jpeg"]),
    ("BMP", &["bmp"]),
    ("WebP", &["webp"]),
    ("TIFF", &["tif", "tiff"]),
    ("PCX", &["pcx"]),
    ("IFF PBM (PC DeluxePaint)", &["lbm"]),
];
/// Anim ▸ Save's choices.
const ANIM_FORMATS: [(&str, &[&str]); 3] =
    [("IFF ANIM", &["anim", "iff"]), ("GIF", &["gif"]), ("Animated PNG", &["png", "apng"])];
const PAL_EXT: [&str; 3] = ["pal", "set", "iff"];
const ANIM_EXT: [&str; 3] = ["anim", "anbr", "iff"];

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Square pixels, and no Amiga display mode.
fn aspect(_dp: &Dp) -> (u8, u8, Option<u32>) {
    (1, 1, None)
}

fn open_dialog(title: &str, dir: Option<&PathBuf>) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Pictures", &ALL_PICTURES)
        .add_filter("IFF ILBM", &ILBM_EXT)
        .add_filter("PNG, GIF, JPEG, BMP, WebP, TIFF, PCX", &IMAGE_EXT)
        .add_filter("All files", &["*"]);
    if let Some(dir) = dir.and_then(|p| p.parent()) {
        d = d.set_directory(dir);
    }
    d.pick_file()
}

/// A file the program has not used yet: the dialog starts in the
/// library's folder for its kind (`library.rs`).
fn library_file(last: Option<&PathBuf>, kind: &str) -> Option<PathBuf> {
    last.cloned()
        .or_else(|| crate::library::folder(kind).map(|d| d.join("untitled")))
}

/// A save dialog that starts, the first time, in a library folder.
fn save_dialog_in(
    title: &str,
    current: Option<&PathBuf>,
    default: &str,
    ext: &[&str],
    kind: Option<&str>,
) -> Option<PathBuf> {
    save_dialog_with(title, current, default, &[(title, ext)], kind)
}

/// A save dialog offering several types; the extension typed chooses.
fn save_dialog_with(
    title: &str,
    current: Option<&PathBuf>,
    default: &str,
    filters: &[(&str, &[&str])],
    kind: Option<&str>,
) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new().set_title(title);
    for (name, ext) in filters {
        d = d.add_filter(*name, ext);
    }
    match current {
        Some(p) => {
            if let Some(dir) = p.parent() {
                d = d.set_directory(dir);
            }
            d = d.set_file_name(file_name(p));
        }
        None => {
            if let Some(dir) = kind.and_then(crate::library::folder) {
                d = d.set_directory(dir);
            }
            d = d.set_file_name(default);
        }
    }
    d.save_file()
}

/// A picture as opened: the first frame as an ILBM, any more frames (an
/// animated GIF) and the time each is shown, in ms.
pub struct Opened {
    pub ilbm: Ilbm,
    pub more: Vec<Bitmap>,
    pub delay_ms: u32,
    /// A picture of more than 256 colors (true-color, HAM, 24-bit): its
    /// frames in true color. `ilbm` and `more` hold the best 256.
    pub full: Option<Vec<Bitmap>>,
}

/// Reads a picture file: IFF ILBM, PNG, GIF, JPEG or BMP, in its own
/// colors (full-color pictures get the best 256, dithered if asked).
pub fn read_picture(path: &Path, dither: bool) -> Result<Opened, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    if data.starts_with(b"FORM") {
        let (ilbm, full) = iff::read_ilbm_full(&data, dither).map_err(|e| e.to_string())?;
        let full = full.map(|px| {
            vec![Bitmap { w: ilbm.bitmap.w, h: ilbm.bitmap.h, pixels: px }]
        });
        return Ok(Opened { ilbm, more: Vec::new(), delay_ms: 0, full });
    }
    let p = formats::read(&data, dither)?;
    let delay_ms = p.delays.get(1).or(p.delays.first()).copied().unwrap_or(0);
    let full = p.full;
    let mut frames = p.frames.into_iter();
    let first = frames.next().ok_or("no picture")?;
    let ilbm = Ilbm {
        bitmap: first,
        depth: quantize::depth_for(p.colors.len()) as u8,
        colors: p.colors,
        ranges: Vec::new(),
        masking: if p.transparent.is_some() { iff::MSK_HAS_TRANSPARENT_COLOR } else { iff::MSK_NONE },
        transparent: p.transparent.unwrap_or(0) as u16,
        x_aspect: 1,
        y_aspect: 1,
        page_w: p.w as i16,
        page_h: p.h as i16,
        camg: None,
    };
    Ok(Opened { ilbm, more: frames.collect(), delay_ms, full })
}

/// The picture in a format.
fn encode_picture(dp: &Dp, fmt: Format) -> Result<Vec<u8>, String> {
    let colors = &dp.colors[..dp.n_colors];
    if dp.rgb && fmt != Format::Iff {
        if fmt != Format::Pbm {
            return formats::write_rgb(fmt, &dp.canvas, dp.dither);
        }
    } else if !matches!(fmt, Format::Iff | Format::Pbm) {
        return formats::write(fmt, &dp.canvas, colors, None);
    }
    // An RGB picture: a 24-bit ILBM (DeluxePaint V's), its palette in the
    // CMAP; as PBM, the best 256 colors.
    let (bitmap, colors, depth) = match (dp.rgb, fmt) {
        (true, Format::Iff) => (dp.canvas.clone(), colors.to_vec(), 24),
        (true, _) => {
            let (q, pal) = formats::quantized(&dp.canvas, dp.dither);
            (q, pal, 8)
        }
        _ => (dp.canvas.clone(), colors.to_vec(), dp.fmt.depth as u8),
    };
    let (xa, ya, camg) = aspect(dp);
    let ilbm = Ilbm {
        bitmap,
        depth,
        colors,
        ranges: dp.ranges.to_vec(),
        masking: iff::MSK_NONE,
        transparent: dp.ps.bg as u16,
        x_aspect: xa,
        y_aspect: ya,
        page_w: dp.canvas.w as i16,
        page_h: dp.canvas.h as i16,
        camg,
    };
    Ok(if fmt == Format::Pbm { iff::write_pbm(&ilbm) } else { iff::write_ilbm(&ilbm) })
}

/// The animation in a format: an IFF ANIM or an animated GIF.
fn encode_anim(dp: &Dp, fmt: Format) -> Result<Vec<u8>, String> {
    let frames: Vec<&Bitmap> = (0..dp.n_frames()).map(|i| dp.frame(i)).collect();
    if dp.rgb {
        return encode_rgb_anim(dp, fmt, &frames);
    }
    match fmt {
        Format::Gif => formats::write_gif(&frames, &dp.colors[..dp.n_colors], 1000 / dp.anim.fps.max(1), None),
        Format::Png => formats::write_apng(&frames, &dp.colors[..dp.n_colors], 1000 / dp.anim.fps.max(1)),
        Format::Iff => {
            let (w, h) = (dp.canvas.w, dp.canvas.h);
            let first = anim_header(dp, w, h, iff::MSK_NONE, dp.ps.bg as u16);
            let frames: Vec<Bitmap> = frames.into_iter().cloned().collect();
            let jiffies = (60 / dp.anim.fps.max(1)).max(1);
            let pals = dp.multi_palette().then(|| dp.frame_palettes());
            Ok(anim::write_anim_palettes(&first, &frames, jiffies, pals.as_deref()))
        }
        _ => Err("animations save as IFF ANIM, GIF or APNG".into()),
    }
}

/// An RGB animation: an APNG in full color; a GIF or IFF ANIM in the
/// best 256 colors for all its frames.
fn encode_rgb_anim(dp: &Dp, fmt: Format, frames: &[&Bitmap]) -> Result<Vec<u8>, String> {
    let delay = 1000 / dp.anim.fps.max(1);
    if fmt == Format::Png {
        return formats::write_apng_rgb(frames, delay);
    }
    let (w, h) = (dp.canvas.w, dp.canvas.h);
    let px: Vec<Vec<u32>> = frames
        .iter()
        .map(|f| f.pixels.iter().map(|&p| p | quantize::OPAQUE_BIT).collect())
        .collect();
    let (pal, out, _) = quantize::frames_indexed(&px, w as usize, h as usize, None, dp.dither);
    let q: Vec<Bitmap> = out
        .into_iter()
        .map(|p| Bitmap { w, h, pixels: p.into_iter().map(Pixel::from).collect() })
        .collect();
    match fmt {
        Format::Gif => formats::write_gif(&q.iter().collect::<Vec<_>>(), &pal, delay, None),
        Format::Iff => {
            let mut first = anim_header(dp, w, h, iff::MSK_NONE, 0);
            first.depth = quantize::depth_for(pal.len()) as u8;
            first.colors = pal;
            first.ranges = Vec::new();
            let jiffies = (60 / dp.anim.fps.max(1)).max(1);
            Ok(anim::write_anim_palettes(&first, &q, jiffies, None))
        }
        _ => Err("animations save as IFF ANIM, GIF or APNG".into()),
    }
}

/// A save that waits on the warning that its format loses something.
#[derive(Clone, Debug)]
pub struct PendingSave {
    pub path: PathBuf,
    pub anim: bool,
    pub then: Option<After>,
}

/// What a save in a format other than IFF drops, worth a warning.
fn losses(dp: &Dp, fmt: Format, anim: bool) -> Vec<&'static str> {
    let mut v = Vec::new();
    if dp.rgb {
        if matches!(fmt, Format::Gif | Format::Pcx | Format::Pbm) || (anim && fmt == Format::Iff) {
            v.push("full color: the format holds 256 colors, so it gets the best 256");
        }
        // JPEG compresses a photo slightly each save (at quality 92), as in
        // every photo editor: nothing to warn about.
        return v;
    }
    if matches!(fmt, Format::Iff | Format::Pbm) {
        return v;
    }
    if anim && dp.multi_palette() {
        v.push("each frame's own palette: every frame gets this frame's");
    }
    // Ranges the user set (or a file brought), not the starting ones.
    let key = |r: &cycle::Range| (r.low, r.high, r.rate, r.active, r.reverse);
    let defaults = cycle::default_ranges(dp.n_colors);
    if dp.ranges.iter().zip(&defaults).any(|(a, b)| key(a) != key(b)) && dp.ranges.iter().any(|r| r.is_set()) {
        v.push("the color cycling ranges");
    }
    if fmt == Format::Jpeg {
        v.push("exact colors: JPEG approximates them, and has no palette");
    }
    if matches!(fmt, Format::Webp | Format::Tiff) {
        v.push("the palette's order and unused colors (it keeps full colors)");
    }
    v
}

/// Saves the picture (or with `anim` the animation) in the format its
/// extension names. If that format loses something, it asks first, once
/// for each file. `then` goes on after the save (`confirm.rs`).
fn save_doc(dp: &mut Dp, path: PathBuf, anim: bool, then: Option<After>) {
    let fmt = Format::of(&path).unwrap_or(Format::Iff);
    if anim && !matches!(fmt, Format::Iff | Format::Gif | Format::Png) {
        dp.message(" Animations save as ANIM, GIF or APNG:", &file_name(&path));
        return;
    }
    let lost = losses(dp, fmt, anim);
    if !lost.is_empty() && !dp.warned.contains(&path) {
        let mut lines = vec![format!("Saving {} as {} loses", file_name(&path), fmt.name())];
        lines.extend(lost.iter().map(|l| format!("  •  {l}")));
        lines.push("IFF keeps everything. This is asked once for each file.".into());
        dp.pending_save = Some(PendingSave { path, anim, then });
        dp.requester = Some(Requester::Confirm(ConfirmReq {
            after: After::LossySave,
            title: format!("Save as {}", fmt.name()),
            lines,
            buttons: vec![("Cancel", Choice::Cancel), ("Save as IFF…", Choice::Save), ("Save", Choice::Go)],
            down: None,
        }));
        return;
    }
    write_doc(dp, &path, anim, then);
}

/// Saves to a file as File ▸ Save would (the snapshot tool).
pub fn save_to(dp: &mut Dp, path: &Path, anim: bool) {
    save_doc(dp, path.to_path_buf(), anim, None);
}

fn write_doc(dp: &mut Dp, path: &Path, anim: bool, then: Option<After>) {
    let fmt = Format::of(path).unwrap_or(Format::Iff);
    let data = if anim { encode_anim(dp, fmt) } else { encode_picture(dp, fmt) };
    match data.and_then(|d| std::fs::write(path, d).map_err(|e| e.to_string())) {
        Ok(()) => {
            dp.note_recent(path);
            if anim {
                dp.anim.path = Some(path.to_path_buf());
                dp.mark_saved();
            } else {
                dp.pic_path = Some(path.to_path_buf());
                // Saving one frame saves only that frame.
                if dp.n_frames() == 1 {
                    dp.mark_saved();
                }
            }
            if let Some(a) = then
                && !dp.modified()
            {
                dp.proceed(a);
            }
        }
        Err(_) => dp.message(" Couldn't Save to file:", &file_name(path)),
    }
}

/// Saves the brush as Save Brush As would (the snapshot tool).
pub fn save_brush_to(dp: &mut Dp, path: &Path) {
    save_brush(dp, path);
}

fn save_brush(dp: &mut Dp, path: &Path) {
    let Some(b) = dp.brush.clone() else { return };
    let fmt = Format::of(path).unwrap_or(Format::Iff);
    if dp.rgb {
        return save_rgb_brush(dp, &b, fmt, path);
    }
    if !matches!(fmt, Format::Iff | Format::Pbm) {
        let clear = matches!(fmt, Format::Png | Format::Gif | Format::Webp).then_some(b.xpcolor as u8);
        match formats::write(fmt, &b.pict, &dp.colors[..dp.n_colors], clear)
            .and_then(|d| std::fs::write(path, d).map_err(|e| e.to_string()))
        {
            Ok(()) => dp.brush_path = Some(path.to_path_buf()),
            Err(_) => dp.message(" Couldn't Save to file:", &file_name(path)),
        }
        return;
    }
    let (xa, ya, camg) = aspect(dp);
    let ilbm = Ilbm {
        bitmap: b.pict.clone(),
        depth: dp.fmt.depth as u8,
        colors: dp.colors[..dp.n_colors].to_vec(),
        ranges: Vec::new(),
        masking: iff::MSK_HAS_TRANSPARENT_COLOR,
        transparent: b.xpcolor as u16,
        x_aspect: xa,
        y_aspect: ya,
        page_w: dp.canvas.w as i16,
        page_h: dp.canvas.h as i16,
        camg,
    };
    match std::fs::write(path, iff::write_ilbm(&ilbm)) {
        Ok(()) => dp.brush_path = Some(path.to_path_buf()),
        Err(_) => dp.message(" Couldn't Save to file:", &file_name(path)),
    }
}

/// An RGB picture's brush: a 24-bit ILBM with a mask plane, or a PNG or
/// WebP with alpha; other formats get the best 256 colors.
fn save_rgb_brush(dp: &mut Dp, b: &Brush, fmt: Format, path: &Path) {
    // Opaque pixels marked in the top byte, as the IFF writer wants.
    let mut marked = b.pict.clone();
    for (p, &m) in marked.pixels.iter_mut().zip(&b.mask) {
        *p = (*p & 0xffffff) | if m { quantize::OPAQUE_BIT } else { 0 };
    }
    let data = match fmt {
        Format::Iff => {
            let (xa, ya, camg) = aspect(dp);
            Ok(iff::write_ilbm(&Ilbm {
                bitmap: marked,
                depth: 24,
                colors: dp.colors[..dp.n_colors].to_vec(),
                ranges: Vec::new(),
                masking: iff::MSK_HAS_MASK,
                transparent: 0,
                x_aspect: xa,
                y_aspect: ya,
                page_w: dp.canvas.w as i16,
                page_h: dp.canvas.h as i16,
                camg,
            }))
        }
        Format::Png | Format::Webp => formats::write_rgba(fmt, &marked),
        _ => {
            let px: Vec<u32> = marked.pixels.clone();
            let (pal, out, clear) =
                quantize::frames_indexed(&[px], b.w() as usize, b.h() as usize, None, dp.dither);
            let pixels = out.into_iter().next().unwrap_or_default().into_iter().map(Pixel::from).collect();
            let q = Bitmap { w: b.w(), h: b.h(), pixels };
            if fmt == Format::Pbm {
                let (xa, ya, camg) = aspect(dp);
                Ok(iff::write_pbm(&Ilbm {
                    bitmap: q,
                    depth: 8,
                    colors: pal,
                    ranges: Vec::new(),
                    masking: if clear.is_some() { iff::MSK_HAS_TRANSPARENT_COLOR } else { iff::MSK_NONE },
                    transparent: clear.unwrap_or(0) as u16,
                    x_aspect: xa,
                    y_aspect: ya,
                    page_w: dp.canvas.w as i16,
                    page_h: dp.canvas.h as i16,
                    camg,
                }))
            } else {
                formats::write(fmt, &q, &pal, clear.filter(|_| fmt == Format::Gif))
            }
        }
    };
    match data.and_then(|d| std::fs::write(path, d).map_err(|e| e.to_string())) {
        Ok(()) => dp.brush_path = Some(path.to_path_buf()),
        Err(_) => dp.message(" Couldn't Save to file:", &file_name(path)),
    }
}

/// A brush of colors (0xRRGGBB) for an RGB picture: clear where `mask`
/// is false, those pixels holding the background color as a brush picked
/// up does.
fn rgb_brush(mut pict: Bitmap, mask: Vec<bool>, bg: Pixel) -> Brush {
    for (p, &m) in pict.pixels.iter_mut().zip(&mask) {
        *p = if m { *p & 0xffffff } else { bg };
    }
    let mut b = Brush::from_pict(pict, bg);
    b.mask = mask;
    b
}

pub fn load_brush(dp: &mut Dp, p: &Path) {
    match read_picture(p, dp.dither) {
        Ok(Opened { ilbm, full: Some(full), .. }) if dp.rgb => {
            // A full-color brush into an RGB picture: its own colors, clear
            // where the palette version has its transparent color.
            // Clear pixels hold the background color, as a brush picked
            // up does.
            let Some(pict) = full.into_iter().next() else { return };
            let clear = (ilbm.masking == iff::MSK_HAS_TRANSPARENT_COLOR).then_some(ilbm.transparent as Pixel);
            let mask: Vec<bool> = ilbm.bitmap.pixels.iter().map(|&p| Some(p) != clear).collect();
            let b = rgb_brush(pict, mask, dp.ps.bg);
            let colors = dp.colors;
            dp.set_brush_pixels(b, &colors);
            dp.brush_path = Some(p.to_path_buf());
        }
        Ok(Opened { ilbm, .. }) => {
            let xpc = if ilbm.masking == iff::MSK_HAS_TRANSPARENT_COLOR {
                ilbm.transparent as Pixel
            } else {
                dp.ps.bg
            };
            let b = Brush::from_pict(ilbm.bitmap, xpc);
            dp.set_brush(b, &ilbm.colors);
            dp.brush_path = Some(p.to_path_buf());
        }
        Err(_) => dp.message(" Couldn't Open file:", &file_name(p)),
    }
}

/// A palette file's `SETU` chunk: which Color Set slots hold a color.
fn set_used_chunk(data: &[u8]) -> Option<[u8; 32]> {
    let mut pos = 12;
    while pos + 8 <= data.len() {
        let len = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().ok()?) as usize;
        if &data[pos..pos + 4] == b"SETU" && len == 32 {
            return data.get(pos + 8..pos + 40)?.try_into().ok();
        }
        pos += 8 + len + (len & 1);
    }
    None
}

/// Opens a palette: a DeluxePaint palette file (an ILBM with no picture),
/// or any picture or brush, whose colors are taken.
pub fn load_palette(dp: &mut Dp, path: &Path) {
    let ilbm = std::fs::read(path)
        .ok()
        .and_then(|d| iff::read_ilbm(&d).ok())
        .filter(|i| !i.colors.is_empty());
    match ilbm {
        Some(i) => {
            dp.load_palette(&i.colors, &i.ranges);
            // A Color Set: the colors past the palette fill the mixer's
            // spare slots, those its SETU chunk marks (all without one).
            let used = std::fs::read(path).ok().and_then(|d| set_used_chunk(&d));
            for (k, &c) in i.colors.iter().enumerate().skip(dp.n_colors) {
                if used.is_none_or(|u| u[k / 8] & (0x80 >> (k % 8)) != 0) {
                    dp.set_color(k, c);
                    dp.set_used[k] = true;
                }
            }
            dp.pal_path = Some(path.to_path_buf());
        }
        None => dp.message(" Not a palette:", &file_name(path)),
    }
}

pub fn save_palette(dp: &mut Dp, path: &Path) {
    let (xa, ya, camg) = aspect(dp);
    // The palette, and the mixer's spare colors after it (a Color Set).
    let n = (0..256).rev().find(|&i| dp.slot_used(i)).map_or(dp.n_colors, |i| i + 1);
    let ilbm = Ilbm {
        bitmap: Bitmap::new(0, 0, 0),
        depth: (dp.fmt.depth as u8).max(quantize::depth_for(n) as u8),
        colors: dp.colors[..n].to_vec(),
        ranges: dp.ranges.iter().filter(|r| r.low < r.high).copied().collect(),
        masking: iff::MSK_NONE,
        transparent: 0,
        x_aspect: xa,
        y_aspect: ya,
        page_w: dp.canvas.w as i16,
        page_h: dp.canvas.h as i16,
        camg,
    };
    // Which spare slots hold a color, in a chunk of this program's own
    // (`SETU`: a bit a slot); other programs skip it.
    let mut data = iff::write_ilbm(&ilbm);
    let mut bits = [0u8; 32];
    for k in 0..n {
        if dp.slot_used(k) {
            bits[k / 8] |= 0x80 >> (k % 8);
        }
    }
    data.extend_from_slice(b"SETU");
    data.extend_from_slice(&32u32.to_be_bytes());
    data.extend_from_slice(&bits);
    let len = (data.len() - 8) as u32;
    data[4..8].copy_from_slice(&len.to_be_bytes());
    match std::fs::write(path, data) {
        Ok(()) => dp.pal_path = Some(path.to_path_buf()),
        Err(_) => dp.message(" Couldn't Save to file:", &file_name(path)),
    }
}

fn open_anim_dialog(title: &str, dir: Option<&PathBuf>) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Animations", &["anim", "anbr", "iff", "gif", "png", "apng", "webp"])
        .add_filter("IFF ANIM", &ANIM_EXT)
        .add_filter("GIF, APNG, WebP", &["gif", "png", "apng", "webp"])
        .add_filter("All files", &["*"]);
    if let Some(dir) = dir.and_then(|p| p.parent()) {
        d = d.set_directory(dir);
    }
    d.pick_file()
}

/// The picture's header for an ANIM: size, depth, palette, ranges.
fn anim_header(dp: &Dp, w: i32, h: i32, masking: u8, transparent: u16) -> Ilbm {
    let (xa, ya, camg) = aspect(dp);
    Ilbm {
        bitmap: Bitmap::new(0, 0, 0),
        depth: dp.fmt.depth as u8,
        colors: dp.colors[..dp.n_colors].to_vec(),
        ranges: dp.ranges.to_vec(),
        masking,
        transparent,
        x_aspect: xa,
        y_aspect: ya,
        page_w: w as i16,
        page_h: h as i16,
        camg,
    }
}

/// Opens an animation (Anim ▸ Open): its frames replace the picture's.
/// A plain picture opens as one frame.
pub fn load_anim(dp: &mut Dp, path: &Path) {
    let Ok(data) = std::fs::read(path) else {
        dp.message(" Couldn't Open file:", &file_name(path));
        return;
    };
    match anim::read_anim_full(&data, dp.dither) {
        Ok((a, full)) => {
            let f = &a.first;
            dp.set_picture(&a.frames[0], &f.colors, &f.ranges, f.depth as u32);
            let mask = (dp.n_colors - 1) as Pixel;
            let frames: Vec<Bitmap> = a
                .frames
                .into_iter()
                .map(|mut b| {
                    for p in b.pixels.iter_mut() {
                        *p &= mask;
                    }
                    b
                })
                .collect();
            dp.set_frames(frames);
            match full {
                // A HAM animation: an RGB animation, every color kept.
                Some(full) => {
                    let bms = full
                        .into_iter()
                        .map(|px| Bitmap {
                            w: dp.canvas.w,
                            h: dp.canvas.h,
                            pixels: px.into_iter().map(|v| v & 0xffffff).collect(),
                        })
                        .collect();
                    dp.take_full_color(bms);
                }
                None => {
                    dp.take_indexed();
                    dp.set_frame_palettes(&a.cmaps);
                }
            }
            // The rate the file gives, in jiffies (1/60 s) a frame.
            if let Some(&j) = a.jiffies.get(1).or(a.jiffies.first())
                && j > 0 {
                    dp.anim.fps = (60 / j).clamp(1, 60);
                }
            dp.anim.path = Some(path.to_path_buf());
            dp.mark_saved();
            dp.note_recent(path);
        }
        Err(_) => load_picture(dp, path),
    }
}

/// Opens an AnimBrush: its cels, with their transparent color.
pub fn load_anim_brush(dp: &mut Dp, path: &Path) {
    let Ok(data) = std::fs::read(path) else {
        dp.message(" Couldn't Open file:", &file_name(path));
        return;
    };
    // Full-color cels (HAM, or a picture of many colors), clear where
    // their top byte isn't set.
    let mut full: Option<Vec<Vec<u32>>> = None;
    let a = match anim::read_anim_full(&data, dp.dither) {
        Ok((a, f)) => {
            full = f;
            a
        }
        // An animated GIF (or any picture): its frames are the cels.
        Err(_) => match read_picture(path, dp.dither) {
            Ok(o) => {
                let mut frames = vec![o.ilbm.bitmap.clone()];
                frames.extend(o.more);
                if let Some(f) = o.full {
                    let clear = (o.ilbm.masking == iff::MSK_HAS_TRANSPARENT_COLOR).then_some(o.ilbm.transparent as Pixel);
                    full = Some(
                        f.iter()
                            .zip(&frames)
                            .map(|(c, i)| {
                                c.pixels
                                    .iter()
                                    .zip(&i.pixels)
                                    .map(|(&c, &p)| if Some(p) == clear { c } else { c | quantize::OPAQUE_BIT })
                                    .collect()
                            })
                            .collect(),
                    );
                }
                anim::Anim { jiffies: vec![1; frames.len()], cmaps: vec![None; frames.len()], first: o.ilbm, frames }
            }
            Err(_) => {
                dp.message(" Not an AnimBrush:", &file_name(path));
                return;
            }
        },
    };
    let xpc = if a.first.masking == iff::MSK_HAS_TRANSPARENT_COLOR {
        a.first.transparent as Pixel
    } else {
        0
    };
    if dp.rgb {
        // Into an RGB picture: the cels in their colors (each frame's
        // own palette, where the file changes it).
        let bg = dp.ps.bg;
        let cels: Vec<Brush> = match full {
            Some(full) => full
                .into_iter()
                .zip(&a.frames)
                .map(|(px, f)| {
                    let mask = px.iter().map(|&v| v & quantize::OPAQUE_BIT != 0).collect();
                    rgb_brush(Bitmap { w: f.w, h: f.h, pixels: px }, mask, bg)
                })
                .collect(),
            None => {
                let mut pal = a.first.colors.clone();
                a.frames
                    .iter()
                    .zip(&a.cmaps)
                    .map(|(f, cm)| {
                        if let Some(c) = cm {
                            pal = c.clone();
                        }
                        let mask = f.pixels.iter().map(|&p| p != xpc).collect();
                        let pixels = f.pixels.iter().map(|&p| pal.get(p as usize).copied().unwrap_or(0)).collect();
                        rgb_brush(Bitmap { w: f.w, h: f.h, pixels }, mask, bg)
                    })
                    .collect()
            }
        };
        dp.set_anim_brush(cels);
        dp.anim.brush_path = Some(path.to_path_buf());
        return;
    }
    let mask = (dp.n_colors - 1) as Pixel;
    let cels = a
        .frames
        .into_iter()
        .map(|mut bm| {
            for p in bm.pixels.iter_mut() {
                *p &= mask;
            }
            Brush::from_pict(bm, xpc & mask)
        })
        .collect();
    let mut cols = dp.colors;
    for (i, &c) in a.first.colors.iter().take(cols.len()).enumerate() {
        cols[i] = c;
    }
    dp.set_anim_brush(cels);
    dp.load_br_colors = cols;
    dp.anim.brush_path = Some(path.to_path_buf());
}

fn save_anim_brush(dp: &mut Dp, path: &Path) {
    let Some(a) = dp.anim.brush.as_ref() else { return };
    let cels: Vec<Brush> = (0..a.cels.len()).map(|i| a.cel(i)).collect();
    let (w, h) = (cels[0].w(), cels[0].h());
    let xpc = cels[0].xpcolor;
    // Every cel at the first one's size.
    let frames: Vec<Bitmap> = cels
        .iter()
        .map(|c| {
            let mut f = Bitmap::new(w, h, xpc);
            for y in 0..h.min(c.h()) {
                for x in 0..w.min(c.w()) {
                    f.set(x, y, c.pict.get(x, y));
                }
            }
            f
        })
        .collect();
    let first = anim_header(dp, w, h, iff::MSK_HAS_TRANSPARENT_COLOR, xpc as u16);
    match std::fs::write(path, anim::write_anim(&first, &frames, 1)) {
        Ok(()) => dp.anim.brush_path = Some(path.to_path_buf()),
        Err(_) => dp.message(" Couldn't Save to file:", &file_name(path)),
    }
}

/// Picture ▸ Spare Page ▸ Open into Spare: a picture of any size on the
/// spare page (for Camera Move), its colors matched to the palette.
pub fn load_spare(dp: &mut Dp, path: &Path) {
    match read_picture(path, dp.dither) {
        Ok(Opened { ilbm, full, .. }) => {
            if dp.rgb {
                // In true color: as it is, or its pixels' colors.
                let bm = full.and_then(|f| f.into_iter().next()).unwrap_or_else(|| {
                    let mut bm = ilbm.bitmap;
                    for p in bm.pixels.iter_mut() {
                        *p = ilbm.colors.get(*p as usize).copied().unwrap_or(0);
                    }
                    bm
                });
                dp.set_spare(bm);
                return;
            }
            let mut bm = ilbm.bitmap;
            let pal = &dp.colors[..dp.n_colors];
            // Its own colors, each to the nearest of ours.
            let map: Vec<Pixel> = (0..256)
                .map(|i| match ilbm.colors.get(i) {
                    Some(&c) => palette::nearest(pal, dp.n_colors, c) as Pixel,
                    None => (i % dp.n_colors) as Pixel,
                })
                .collect();
            for p in bm.pixels.iter_mut() {
                *p = map.get(*p as usize).copied().unwrap_or(0);
            }
            dp.set_spare(bm);
        }
        Err(_) => dp.message(" Couldn't Open file:", &file_name(path)),
    }
}

/// Opens a picture: from the command line or the Load dialog.
pub fn load_picture(dp: &mut Dp, path: &Path) {
    match read_picture(path, dp.dither) {
        Ok(Opened { ilbm, more, delay_ms, full }) => {
            let into_frame = dp.n_frames() > 1 && more.is_empty();
            dp.set_picture(&ilbm.bitmap, &ilbm.colors, &ilbm.ranges, ilbm.depth as u32);
            dp.note_recent(path);
            // The picture's own kind: RGB if it has more than 256 colors.
            // Into a frame, it takes the animation's.
            if more.is_empty() {
                match full {
                    Some(f) => dp.take_full_color(f),
                    None if into_frame && dp.rgb => dp.frame_to_rgb(),
                    None => dp.take_indexed(),
                }
                dp.pic_path = Some(path.to_path_buf());
                // Into a frame of an animation, it is a change to the animation.
                if dp.n_frames() == 1 {
                    dp.mark_saved();
                }
                return;
            }
            // An animated GIF: its frames replace the animation's.
            let mut frames = vec![ilbm.bitmap];
            frames.extend(more);
            dp.set_frames(frames);
            match full {
                Some(f) => dp.take_full_color(f),
                None => dp.take_indexed(),
            }
            if let Some(fps) = 1000u32.checked_div(delay_ms) {
                dp.anim.fps = fps.clamp(1, 60);
            }
            dp.anim.path = Some(path.to_path_buf());
            dp.pic_path = None;
            dp.mark_saved();
        }
        Err(_) => dp.message(" Couldn't Open file:", &file_name(path)),
    }
}

/// Carries out a request that needs a dialog. Returns true to quit.
pub fn handle(dp: &mut Dp, req: Request) -> bool {
    match req {
        Request::LoadPicture => {
            if let Some(p) = open_dialog("Load Picture", dp.pic_path.as_ref()) {
                load_picture(dp, &p);
            }
        }
        Request::SavePicture => match dp.pic_path.clone() {
            Some(p) => save_doc(dp, p, false, None),
            None => return handle(dp, Request::SavePictureAs),
        },
        Request::SavePictureAs => {
            if let Some(p) =
                save_dialog_with("Save Picture", dp.pic_path.as_ref(), "picture.iff", &SAVE_FORMATS, None)
            {
                save_doc(dp, p, false, None);
            }
        }
        Request::SavePending => {
            if let Some(ps) = dp.pending_save.take() {
                dp.warned.insert(ps.path.clone());
                write_doc(dp, &ps.path, ps.anim, ps.then);
            }
        }
        Request::SavePendingAsIff => {
            if let Some(ps) = dp.pending_save.take() {
                let def = ps.path.with_extension(if ps.anim { "anim" } else { "iff" });
                let ext: &[&str] = if ps.anim { &ANIM_EXT } else { &ILBM_EXT };
                if let Some(p) = save_dialog_in("Save as IFF", Some(&def), "picture.iff", ext, None) {
                    save_doc(dp, p, ps.anim, ps.then);
                }
            }
        }
        Request::LoadBrush => {
            let start = library_file(dp.brush_path.as_ref(), "brushes");
            if let Some(p) = open_dialog("Load Brush", start.as_ref()) {
                load_brush(dp, &p);
            }
        }
        Request::SaveBrush => {
            if let Some(p) =
                save_dialog_in(
                    "Save Brush",
                    dp.brush_path.as_ref(),
                    "brush.brush",
                    &["brush", "iff", "png", "gif"],
                    Some("brushes"),
                )
            {
                save_brush(dp, &p);
            }
        }
        Request::LoadPalette => {
            let mut d = rfd::FileDialog::new()
                .set_title("Open Palette")
                .add_filter("Palettes", &PAL_EXT)
                .add_filter("Pictures and brushes", &ILBM_EXT)
                .add_filter("All files", &["*"]);
            let start = library_file(dp.pal_path.as_ref(), "palettes");
            if let Some(dir) = start.as_ref().and_then(|p| p.parent()) {
                d = d.set_directory(dir);
            }
            if let Some(p) = d.pick_file() {
                load_palette(dp, &p);
            }
        }
        Request::SavePalette => {
            if let Some(p) =
                save_dialog_in(
                    "Save Palette",
                    dp.pal_path.as_ref(),
                    "colors.pal",
                    &PAL_EXT,
                    Some("palettes"),
                )
            {
                save_palette(dp, &p);
            }
        }
        Request::LoadAnim => {
            if let Some(p) = open_anim_dialog("Open Animation", dp.anim.path.as_ref()) {
                load_anim(dp, &p);
            }
        }
        Request::SaveAnim => {
            if let Some(p) = save_dialog_with(
                "Save Animation",
                dp.anim.path.as_ref(),
                "animation.anim",
                &ANIM_FORMATS,
                None,
            ) {
                save_doc(dp, p, true, None);
            }
        }
        Request::LoadAnimBrush => {
            let start = library_file(dp.anim.brush_path.as_ref(), "animbrushes");
            if let Some(p) = open_anim_dialog("Open AnimBrush", start.as_ref()) {
                load_anim_brush(dp, &p);
            }
        }
        Request::SaveAnimBrush => {
            if let Some(p) = save_dialog_in(
                "Save AnimBrush",
                dp.anim.brush_path.as_ref(),
                "brush.anbr",
                &ANIM_EXT,
                Some("animbrushes"),
            ) {
                save_anim_brush(dp, &p);
            }
        }
        Request::SaveThen(after) => {
            let anim = dp.n_frames() > 1;
            let path = if anim { dp.anim.path.clone() } else { dp.pic_path.clone() };
            let path = path.or_else(|| {
                if anim {
                    save_dialog_with(
                        "Save Animation",
                        None,
                        "animation.anim",
                        &ANIM_FORMATS,
                        None,
                    )
                } else {
                    save_dialog_with("Save Picture", None, "picture.iff", &SAVE_FORMATS, None)
                }
            });
            // It goes on once saved.
            if let Some(p) = path {
                save_doc(dp, p, anim, Some(after));
            }
        }
        Request::LoadMove => {
            let start = library_file(None, "moves");
            let mut d = rfd::FileDialog::new()
                .set_title("Load Move")
                .add_filter("Moves", &["move", "mov"])
                .add_filter("All files", &["*"]);
            if let Some(dir) = start.as_ref().and_then(|p| p.parent()) {
                d = d.set_directory(dir);
            }
            if let Some(p) = d.pick_file() {
                let spec = std::fs::read(&p).ok().and_then(|d| dpaint_engine::movement::read_move(&d));
                match spec {
                    Some(spec) => dp.load_move(spec),
                    None => dp.message(" Not a Move file:", &file_name(&p)),
                }
            }
        }
        Request::SaveMove => {
            if let Some(p) =
                save_dialog_in("Save Move", None, "untitled.move", &["move"], Some("moves"))
            {
                let data = dpaint_engine::movement::write_move(&dp.anim.mv.settings.spec);
                if std::fs::write(&p, data).is_err() {
                    dp.message(" Couldn't Save to file:", &file_name(&p));
                }
            }
        }
        Request::LoadCamera | Request::SaveCamera => {
            let start = library_file(None, "moves");
            if req == Request::LoadCamera {
                let mut d = rfd::FileDialog::new()
                    .set_title("Load Camera Move")
                    .add_filter("Camera moves", &["cmove"])
                    .add_filter("All files", &["*"]);
                if let Some(dir) = start.as_ref().and_then(|p| p.parent()) {
                    d = d.set_directory(dir);
                }
                if let Some(p) = d.pick_file() {
                    match std::fs::read(&p).ok().and_then(|d| crate::camera::read_camera(&d)) {
                        Some(s) => dp.load_camera(s),
                        None => dp.message(" Not a camera move file:", &file_name(&p)),
                    }
                }
            } else if let Some(p) =
                save_dialog_in("Save Camera Move", None, "untitled.cmove", &["cmove"], Some("moves"))
            {
                let data = crate::camera::write_camera(&dp.anim.cam.settings);
                if std::fs::write(&p, data).is_err() {
                    dp.message(" Couldn't Save to file:", &file_name(&p));
                }
            }
        }
        Request::LoadSpare => {
            if let Some(p) = open_dialog("Open into Spare", dp.pic_path.as_ref()) {
                load_spare(dp, &p);
            }
        }
        Request::LoadTexture => {
            let start = library_file(dp.texture_path.as_ref(), "textures");
            if let Some(p) = open_dialog("Load Texture", start.as_ref()) {
                load_texture(dp, &p);
            }
        }
        Request::LoadPattern => {
            let start = library_file(dp.pattern_path.as_ref(), "patterns");
            if let Some(p) = open_dialog("Load Pattern", start.as_ref()) {
                load_pattern(dp, &p);
            }
        }
        Request::AddFontFolder => {
            let mut d = rfd::FileDialog::new().set_title("Add Font Folder");
            if let Some(last) = dp.font_dirs.last() {
                d = d.set_directory(last);
            }
            if let Some(p) = d.pick_folder()
                && !dp.font_dirs.contains(&p)
            {
                dp.font_dirs.push(p);
                dp.find_fonts();
                dp.save_prefs(None);
            }
        }
        Request::Quit => return true,
    }
    false
}

/// Effect ▸ Texture ▸ Load: any picture as the background texture. An IFF
/// picture's pixel values are its levels, its palette ignored (DeluxePaint
/// V); the other formats, which have no such order, go by brightness.
pub fn load_texture(dp: &mut Dp, path: &Path) {
    use dpaint_engine::paint::Texture;
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) => return dp.message(" Couldn't open the texture:", &e.to_string()),
    };
    let tex = if data.starts_with(b"FORM") {
        iff::read_ilbm(&data).map(|i| Texture::from_indexes(&i.bitmap, i.depth)).map_err(|e| format!("{e:?}"))
    } else {
        formats::read(&data, true).map(|p| {
            let level = p.frames[0]
                .pixels
                .iter()
                .map(|&px| {
                    let c = p.colors.get(px as usize).copied().unwrap_or(0);
                    let (r, g, b) = ((c >> 16) & 255, (c >> 8) & 255, c & 255);
                    ((r * 77 + g * 150 + b * 29) >> 8) as u8
                })
                .collect();
            Texture { w: p.w.max(1), h: p.h.max(1), level }
        })
    };
    match tex {
        Ok(t) => {
            dp.texture_path = Some(path.to_path_buf());
            dp.texture = Some(std::sync::Arc::new(t));
            dp.texture_on = true;
            dp.sync_menus();
        }
        Err(e) => dp.message(" Couldn't open the texture:", &e),
    }
}

/// Fill Type ▸ Load Pattern: a brush file as the Pattern fill's pattern,
/// the brush itself left alone.
/// Its colours, when they differ from the picture's, are offered as with
/// a colour font.
pub fn load_pattern(dp: &mut Dp, path: &Path) {
    use crate::confirm::{After, Choice, ConfirmReq};
    let Ok(Opened { ilbm, full, .. }) = read_picture(path, dp.dither) else {
        return dp.message(" Couldn't Open file:", &file_name(path));
    };
    let xpc = if ilbm.masking == iff::MSK_HAS_TRANSPARENT_COLOR { ilbm.transparent as Pixel } else { dp.ps.bg };
    if dp.rgb {
        // Into an RGB picture: in its own colors, nothing to ask.
        if let Some(crate::requesters::Requester::Fill(f)) = &mut dp.requester {
            f.set_style(dpaint_engine::filltype::FillStyle::Pattern);
        }
        crate::requesters::apply_open_fill(dp);
        dp.fill_type.style = dpaint_engine::filltype::FillStyle::Pattern;
        let clear = (ilbm.masking == iff::MSK_HAS_TRANSPARENT_COLOR).then_some(xpc);
        let mask: Vec<bool> = ilbm.bitmap.pixels.iter().map(|&p| Some(p) != clear).collect();
        let pict = match full.and_then(|f| f.into_iter().next()) {
            Some(f) => f,
            None => {
                let mut bm = ilbm.bitmap;
                for p in bm.pixels.iter_mut() {
                    *p = ilbm.colors.get(*p as usize).copied().unwrap_or(0);
                }
                bm
            }
        };
        dp.fill_pattern = Some(rgb_brush(pict, mask, dp.ps.bg));
        dp.pattern_path = Some(path.to_path_buf());
        return;
    }
    // The Fill Type dialog's choices so far stand, with Pattern chosen.
    if let Some(crate::requesters::Requester::Fill(f)) = &mut dp.requester {
        f.set_style(dpaint_engine::filltype::FillStyle::Pattern);
    }
    crate::requesters::apply_open_fill(dp);
    dp.fill_type.style = dpaint_engine::filltype::FillStyle::Pattern;
    // Like a loaded brush, its colours limited to the picture's.
    let mask = (dp.n_colors - 1) as Pixel;
    let mut b = Brush::from_pict(ilbm.bitmap, xpc);
    for p in b.pict.pixels.iter_mut() {
        *p &= mask;
    }
    b.xpcolor &= mask;
    b.remask();
    dp.fill_pattern = Some(b);
    dp.pattern_path = Some(path.to_path_buf());
    let n = ilbm.colors.len().min(dp.n_colors);
    if n > 0 && ilbm.colors[..n] != dp.colors[..n] {
        dp.pattern_colors = Some(ilbm.colors[..n].to_vec());
        dp.requester = Some(crate::requesters::Requester::Confirm(ConfirmReq {
            after: After::PatternColors,
            title: "Pattern".into(),
            lines: vec![
                format!("{} has its own colours.", file_name(path)),
                format!("Use them for the picture's first {n} colours?"),
            ],
            buttons: vec![("Keep Colours", Choice::Cancel), ("Use Its Colours", Choice::Go)],
            down: None,
        }));
    }
}
