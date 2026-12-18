//! Pictures in the usual formats: PNG, GIF (animated too), JPEG and BMP,
//! read into palette pictures and written from them. IFF files are in the
//! engine (`iff.rs`, `anim.rs`).

use std::io::Cursor;
use std::path::Path;

use dpaint_engine::Bitmap;
use dpaint_engine::palette::Rgb;
use dpaint_engine::quantize;

/// A file's type, from its extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Iff,
    Png,
    Gif,
    Jpeg,
    Bmp,
}

impl Format {
    /// The format an extension names, if it is one this program writes.
    pub fn of(path: &Path) -> Option<Format> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "iff" | "ilbm" | "lbm" | "pic" | "brush" | "anim" | "anbr" => Format::Iff,
            "png" => Format::Png,
            "gif" => Format::Gif,
            "jpg" | "jpeg" => Format::Jpeg,
            "bmp" => Format::Bmp,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Format::Iff => "IFF",
            Format::Png => "PNG",
            Format::Gif => "GIF",
            Format::Jpeg => "JPEG",
            Format::Bmp => "BMP",
        }
    }
}

/// A picture as read: palette, frames of palette indexes, the transparent
/// index (pixels the file left clear), and each frame's time in ms.
pub struct Picture {
    pub w: i32,
    pub h: i32,
    pub colors: Vec<Rgb>,
    pub frames: Vec<Bitmap>,
    pub transparent: Option<u8>,
    pub delays: Vec<u32>,
}

/// Full-color frames as read, before the palette is made.
struct Decoded {
    w: usize,
    h: usize,
    /// ARGB: alpha 0x80 and up is opaque.
    frames: Vec<Vec<u32>>,
    /// The file's palette and transparent index.
    source: Option<(Vec<Rgb>, Option<u8>)>,
    delays: Vec<u32>,
}

fn argb(r: u8, g: u8, b: u8, a: u8) -> u32 {
    (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

fn rgb_list(bytes: &[u8]) -> Vec<Rgb> {
    bytes
        .chunks_exact(3)
        .map(|c| (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32)
        .collect()
}

fn decode_png(data: &[u8]) -> Result<Decoded, String> {
    let mut dec = png::Decoder::new(Cursor::new(data));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = dec.read_info().map_err(|e| e.to_string())?;
    let source = r.info().palette.as_ref().map(|p| {
        let pal = rgb_list(p);
        // The first entry the tRNS chunk makes (mostly) clear.
        let xpc = r
            .info()
            .trns
            .as_ref()
            .and_then(|t| t.iter().position(|&a| a < 128))
            .map(|i| i as u8);
        (pal, xpc)
    });
    let mut buf = vec![0; r.output_buffer_size().ok_or("PNG too large")?];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let buf = &buf[..info.buffer_size()];
    let px: Vec<u32> = match info.color_type {
        png::ColorType::Rgba => buf.chunks_exact(4).map(|c| argb(c[0], c[1], c[2], c[3])).collect(),
        png::ColorType::Rgb => buf.chunks_exact(3).map(|c| argb(c[0], c[1], c[2], 255)).collect(),
        png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).map(|c| argb(c[0], c[0], c[0], c[1])).collect(),
        png::ColorType::Grayscale => buf.iter().map(|&v| argb(v, v, v, 255)).collect(),
        png::ColorType::Indexed => return Err("unexpanded PNG palette".into()),
    };
    Ok(Decoded { w, h, frames: vec![px], source, delays: vec![0] })
}

/// A GIF's frames drawn one over another, as a browser shows them.
fn decode_gif(data: &[u8]) -> Result<Decoded, String> {
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut d = opts.read_info(Cursor::new(data)).map_err(|e| e.to_string())?;
    let (w, h) = (d.width() as usize, d.height() as usize);
    let global = d.global_palette().map(rgb_list);
    let mut canvas = vec![0u32; w * h];
    let mut frames = Vec::new();
    let mut delays = Vec::new();
    let mut xpc = None;
    while let Some(f) = d.read_next_frame().map_err(|e| e.to_string())? {
        if frames.is_empty() {
            xpc = f.transparent;
        }
        let before = canvas.clone();
        let (fx, fy, fw, fh) = (f.left as usize, f.top as usize, f.width as usize, f.height as usize);
        for y in 0..fh {
            for x in 0..fw {
                let (cx, cy) = (fx + x, fy + y);
                if cx >= w || cy >= h {
                    continue;
                }
                let c = &f.buffer[(y * fw + x) * 4..][..4];
                if c[3] >= 128 {
                    canvas[cy * w + cx] = argb(c[0], c[1], c[2], 255);
                }
            }
        }
        frames.push(canvas.clone());
        delays.push(f.delay as u32 * 10);
        match f.dispose {
            gif::DisposalMethod::Background => {
                for y in fy..(fy + fh).min(h) {
                    for x in fx..(fx + fw).min(w) {
                        canvas[y * w + x] = 0;
                    }
                }
            }
            gif::DisposalMethod::Previous => canvas = before,
            _ => {}
        }
    }
    if frames.is_empty() {
        return Err("GIF has no frames".into());
    }
    Ok(Decoded { w, h, frames, source: global.map(|p| (p, xpc)), delays })
}

/// Any other format the `image` crate reads: JPEG, BMP and the rest.
fn decode_other(data: &[u8]) -> Result<Decoded, String> {
    let img = image::load_from_memory(data).map_err(|e| e.to_string())?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let px = img.pixels().map(|p| argb(p[0], p[1], p[2], p[3])).collect();
    Ok(Decoded { w, h, frames: vec![px], source: None, delays: vec![0] })
}

/// Reads a picture in a format other than IFF. A picture of 256 colors or
/// fewer keeps them exactly (and a PNG's or GIF's palette keeps its
/// order); more colors become the best 256, dithered if asked.
pub fn read(data: &[u8], dither: bool) -> Result<Picture, String> {
    let d = if data.starts_with(b"\x89PNG") {
        decode_png(data)?
    } else if data.starts_with(b"GIF8") {
        decode_gif(data)?
    } else {
        decode_other(data)?
    };
    if d.w == 0 || d.h == 0 || d.w > 16384 || d.h > 16384 {
        return Err("unsupported picture size".into());
    }
    let source = d.source.as_ref().map(|(p, x)| (p.as_slice(), *x));
    let (colors, frames, transparent) = quantize::frames_indexed(&d.frames, d.w, d.h, source, dither);
    let (w, h) = (d.w as i32, d.h as i32);
    let frames = frames.into_iter().map(|pixels| Bitmap { w, h, pixels }).collect();
    Ok(Picture { w, h, colors, frames, transparent, delays: d.delays })
}

fn rgb_bytes(colors: &[Rgb]) -> Vec<u8> {
    colors.iter().flat_map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]).collect()
}

/// An indexed PNG; `transparent` makes one color clear (brushes).
pub fn write_png(bm: &Bitmap, colors: &[Rgb], transparent: Option<u8>) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, bm.w as u32, bm.h as u32);
        e.set_color(png::ColorType::Indexed);
        e.set_depth(png::BitDepth::Eight);
        e.set_palette(rgb_bytes(colors));
        if let Some(t) = transparent {
            let mut trns = vec![255u8; t as usize + 1];
            trns[t as usize] = 0;
            e.set_trns(trns);
        }
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&bm.pixels).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// A GIF: one frame, or an animation that loops, each frame shown for
/// `delay_ms`. `transparent` makes one color clear (brushes).
pub fn write_gif(frames: &[&Bitmap], colors: &[Rgb], delay_ms: u32, transparent: Option<u8>) -> Result<Vec<u8>, String> {
    let (w, h) = (frames[0].w as u16, frames[0].h as u16);
    // The palette, padded to a power of two of at least 2.
    let mut pal = colors.to_vec();
    let size = pal.len().max(2).next_power_of_two();
    pal.resize(size, 0);
    let mut out = Vec::new();
    {
        let mut e = gif::Encoder::new(&mut out, w, h, &rgb_bytes(&pal)).map_err(|e| e.to_string())?;
        if frames.len() > 1 {
            e.set_repeat(gif::Repeat::Infinite).map_err(|e| e.to_string())?;
        }
        for bm in frames {
            let f = gif::Frame {
                width: w,
                height: h,
                buffer: std::borrow::Cow::Borrowed(&bm.pixels),
                delay: (delay_ms / 10).max(1) as u16,
                dispose: gif::DisposalMethod::Keep,
                transparent,
                ..Default::default()
            };
            e.write_frame(&f).map_err(|e| e.to_string())?;
        }
    }
    Ok(out)
}

fn rgb_image(bm: &Bitmap, colors: &[Rgb]) -> Vec<u8> {
    bm.pixels
        .iter()
        .flat_map(|&p| {
            let c = colors.get(p as usize).copied().unwrap_or(0);
            [(c >> 16) as u8, (c >> 8) as u8, c as u8]
        })
        .collect()
}

/// A JPEG at high quality.
pub fn write_jpeg(bm: &Bitmap, colors: &[Rgb]) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92)
        .write_image(&rgb_image(bm, colors), bm.w as u32, bm.h as u32, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// An 8-bit BMP with the palette.
pub fn write_bmp(bm: &Bitmap, colors: &[Rgb]) -> Result<Vec<u8>, String> {
    let mut pal: Vec<[u8; 3]> = colors.iter().map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]).collect();
    pal.resize(256, [0; 3]);
    let mut out = Vec::new();
    image::codecs::bmp::BmpEncoder::new(&mut out)
        .encode_with_palette(&bm.pixels, bm.w as u32, bm.h as u32, image::ExtendedColorType::L8, Some(&pal))
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Writes one picture in a format other than IFF.
pub fn write(fmt: Format, bm: &Bitmap, colors: &[Rgb], transparent: Option<u8>) -> Result<Vec<u8>, String> {
    match fmt {
        Format::Png => write_png(bm, colors, transparent),
        Format::Gif => write_gif(&[bm], colors, 100, transparent),
        Format::Jpeg => write_jpeg(bm, colors),
        Format::Bmp => write_bmp(bm, colors),
        Format::Iff => Err("IFF is written by iff.rs".into()),
    }
}

