//! Loading and saving (DPIO.C, DPIFF.C): pictures and brushes as IFF ILBM,
//! through the system's file dialogs. Other images load too, fitted to the
//! palette; Export PNG writes the picture as a PNG.

use std::path::{Path, PathBuf};

use dpaint_engine::anim;
use dpaint_engine::iff::{self, Ilbm};
use dpaint_engine::palette::{self, Rgb};
use dpaint_engine::{Bitmap, Brush};

use crate::dp::{Dp, Request};

const ILBM_EXT: [&str; 5] = ["iff", "ilbm", "lbm", "pic", "brush"];
const IMAGE_EXT: [&str; 6] = ["png", "jpg", "jpeg", "gif", "bmp", "tif"];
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
        .add_filter("IFF ILBM", &ILBM_EXT)
        .add_filter("Images", &IMAGE_EXT)
        .add_filter("All files", &["*"]);
    if let Some(dir) = dir.and_then(|p| p.parent()) {
        d = d.set_directory(dir);
    }
    d.pick_file()
}

fn save_dialog(
    title: &str,
    current: Option<&PathBuf>,
    default: &str,
    ext: &[&str],
) -> Option<PathBuf> {
    save_dialog_in(title, current, default, ext, None)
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
    let mut d = rfd::FileDialog::new()
        .set_title(title)
        .add_filter(title, ext);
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

/// Reads a picture file: ILBM, or any image the `image` crate knows,
/// remapped to the first `n` colors of `pal`.
pub fn read_picture(path: &Path, pal: &[Rgb], n: usize) -> Result<Ilbm, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    if data.starts_with(b"FORM") {
        return iff::read_ilbm(&data).map_err(|e| e.to_string());
    }
    let img = image::load_from_memory(&data)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let (w, h) = (img.width() as i32, img.height() as i32);
    let mut bm = Bitmap::new(w, h, 0);
    for (x, y, px) in img.enumerate_pixels() {
        let c = palette::rgb(px[0], px[1], px[2]);
        bm.set(x as i32, y as i32, palette::nearest(pal, n, c));
    }
    Ok(Ilbm {
        bitmap: bm,
        depth: n.trailing_zeros() as u8,
        colors: pal[..n].to_vec(),
        ranges: Vec::new(),
        masking: 0,
        transparent: 0,
        x_aspect: 10,
        y_aspect: 11,
        page_w: w as i16,
        page_h: h as i16,
        camg: None,
    })
}

fn save_picture(dp: &mut Dp, path: &Path) {
    let (xa, ya, camg) = aspect(dp);
    let ilbm = Ilbm {
        bitmap: dp.canvas.clone(),
        depth: dp.fmt.depth as u8,
        colors: dp.colors[..dp.n_colors].to_vec(),
        ranges: dp.ranges.to_vec(),
        masking: iff::MSK_NONE,
        transparent: dp.ps.bg as u16,
        x_aspect: xa,
        y_aspect: ya,
        page_w: dp.canvas.w as i16,
        page_h: dp.canvas.h as i16,
        camg,
    };
    match std::fs::write(path, iff::write_ilbm(&ilbm)) {
        Ok(()) => {
            dp.pic_path = Some(path.to_path_buf());
            // Saving one frame saves only that frame.
            if dp.n_frames() == 1 {
                dp.mark_saved();
            }
        }
        Err(_) => dp.message(" Couldn't Save to file:", &file_name(path)),
    }
}

fn save_brush(dp: &mut Dp, path: &Path) {
    let Some(b) = dp.brush.clone() else { return };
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

pub fn load_brush(dp: &mut Dp, p: &Path) {
    match read_picture(p, &dp.colors, dp.n_colors) {
        Ok(ilbm) => {
            let xpc = if ilbm.masking == iff::MSK_HAS_TRANSPARENT_COLOR {
                ilbm.transparent as u8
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
            dp.pal_path = Some(path.to_path_buf());
        }
        None => dp.message(" Not a palette:", &file_name(path)),
    }
}

fn save_palette(dp: &mut Dp, path: &Path) {
    let (xa, ya, camg) = aspect(dp);
    let ilbm = Ilbm {
        bitmap: Bitmap::new(0, 0, 0),
        depth: dp.fmt.depth as u8,
        colors: dp.colors[..dp.n_colors].to_vec(),
        ranges: dp.ranges.iter().filter(|r| r.low < r.high).copied().collect(),
        masking: iff::MSK_NONE,
        transparent: 0,
        x_aspect: xa,
        y_aspect: ya,
        page_w: dp.canvas.w as i16,
        page_h: dp.canvas.h as i16,
        camg,
    };
    match std::fs::write(path, iff::write_ilbm(&ilbm)) {
        Ok(()) => dp.pal_path = Some(path.to_path_buf()),
        Err(_) => dp.message(" Couldn't Save to file:", &file_name(path)),
    }
}

fn open_anim_dialog(title: &str, dir: Option<&PathBuf>) -> Option<PathBuf> {
    let mut d = rfd::FileDialog::new()
        .set_title(title)
        .add_filter("IFF ANIM", &ANIM_EXT)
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
    match anim::read_anim(&data) {
        Ok(a) => {
            let f = &a.first;
            dp.set_picture(&a.frames[0], &f.colors, &f.ranges, f.depth as u32);
            let mask = (dp.n_colors - 1) as u8;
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
            // The rate the file gives, in jiffies (1/60 s) a frame.
            if let Some(&j) = a.jiffies.get(1).or(a.jiffies.first()) {
                if j > 0 {
                    dp.anim.fps = (60 / j).clamp(1, 60);
                }
            }
            dp.anim.path = Some(path.to_path_buf());
            dp.mark_saved();
        }
        Err(_) => load_picture(dp, path),
    }
}

fn save_anim(dp: &mut Dp, path: &Path) {
    let (w, h) = (dp.canvas.w, dp.canvas.h);
    let first = anim_header(dp, w, h, iff::MSK_NONE, dp.ps.bg as u16);
    let frames: Vec<Bitmap> = (0..dp.n_frames()).map(|i| dp.frame(i).clone()).collect();
    let jiffies = (60 / dp.anim.fps.max(1)).max(1);
    match std::fs::write(path, anim::write_anim(&first, &frames, jiffies)) {
        Ok(()) => {
            dp.anim.path = Some(path.to_path_buf());
            dp.mark_saved();
        }
        Err(_) => dp.message(" Couldn't Save to file:", &file_name(path)),
    }
}

/// Opens an AnimBrush: its cels, with their transparent color.
pub fn load_anim_brush(dp: &mut Dp, path: &Path) {
    let Ok(data) = std::fs::read(path) else {
        dp.message(" Couldn't Open file:", &file_name(path));
        return;
    };
    let Ok(a) = anim::read_anim(&data) else {
        dp.message(" Not an AnimBrush:", &file_name(path));
        return;
    };
    let xpc = if a.first.masking == iff::MSK_HAS_TRANSPARENT_COLOR {
        a.first.transparent as u8
    } else {
        0
    };
    let mask = (dp.n_colors - 1) as u8;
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
    match read_picture(path, &dp.colors, dp.n_colors) {
        Ok(ilbm) => {
            let mut bm = ilbm.bitmap;
            let pal = &dp.colors[..dp.n_colors];
            // Its own colors, each to the nearest of ours.
            let map: Vec<u8> = (0..256)
                .map(|i| match ilbm.colors.get(i) {
                    Some(&c) => palette::nearest(pal, dp.n_colors, c),
                    None => (i % dp.n_colors) as u8,
                })
                .collect();
            for p in bm.pixels.iter_mut() {
                *p = map[*p as usize];
            }
            dp.set_spare(bm);
        }
        Err(_) => dp.message(" Couldn't Open file:", &file_name(path)),
    }
}

/// Opens a picture: from the command line or the Load dialog.
pub fn load_picture(dp: &mut Dp, path: &Path) {
    match read_picture(path, &dp.colors, dp.n_colors) {
        Ok(ilbm) => {
            dp.set_picture(&ilbm.bitmap, &ilbm.colors, &ilbm.ranges, ilbm.depth as u32);
            dp.pic_path = Some(path.to_path_buf());
            // Into a frame of an animation, it is a change to the animation.
            if dp.n_frames() == 1 {
                dp.mark_saved();
            }
        }
        Err(_) => dp.message(" Couldn't Open file:", &file_name(path)),
    }
}

fn export_png(dp: &mut Dp, path: &Path) {
    let cols = dp.colors;
    let mut img = image::RgbImage::new(dp.canvas.w as u32, dp.canvas.h as u32);
    for (x, y, px) in img.enumerate_pixels_mut() {
        let c = cols[dp.canvas.get(x as i32, y as i32) as usize];
        *px = image::Rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    }
    if img.save(path).is_err() {
        dp.message(" Couldn't Save to file:", &file_name(path));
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
            Some(p) => save_picture(dp, &p),
            None => return handle(dp, Request::SavePictureAs),
        },
        Request::SavePictureAs => {
            if let Some(p) = save_dialog(
                "Save Picture",
                dp.pic_path.as_ref(),
                "picture.iff",
                &ILBM_EXT,
            ) {
                save_picture(dp, &p);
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
                    &ILBM_EXT,
                    Some("brushes"),
                )
            {
                save_brush(dp, &p);
            }
        }
        Request::ExportPng => {
            let def = dp.pic_path.as_ref().map(|p| p.with_extension("png"));
            if let Some(p) = save_dialog("Export PNG", def.as_ref(), "picture.png", &["png"]) {
                export_png(dp, &p);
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
            if let Some(p) = save_dialog(
                "Save Animation",
                dp.anim.path.as_ref(),
                "animation.anim",
                &ANIM_EXT,
            ) {
                save_anim(dp, &p);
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
                    save_dialog("Save Animation", None, "animation.anim", &ANIM_EXT)
                } else {
                    save_dialog("Save Picture", None, "picture.iff", &ILBM_EXT)
                }
            });
            if let Some(p) = path {
                if anim {
                    save_anim(dp, &p);
                } else {
                    save_picture(dp, &p);
                }
                // Go on only if it was saved.
                if !dp.modified() {
                    dp.proceed(after);
                }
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
        Request::Quit => return true,
    }
    false
}
