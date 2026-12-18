//! Pictures in the usual formats: PNG (and animated APNG), GIF (animated
//! too), JPEG, BMP, WebP (animated too), TIFF and PCX, read into palette
//! pictures and written from them. IFF files (ILBM, PC DeluxePaint's PBM,
//! ANIM) are in the engine (`iff.rs`, `anim.rs`).

use std::io::Cursor;
use std::path::Path;

use dpaint_engine::{Bitmap, Pixel};
use dpaint_engine::palette::Rgb;
use dpaint_engine::quantize;

/// A file's type, from its extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Iff,
    /// PC DeluxePaint's IFF PBM (`.lbm`).
    Pbm,
    Png,
    Gif,
    Jpeg,
    Bmp,
    Webp,
    Tiff,
    Pcx,
}

impl Format {
    /// The format an extension names, if it is one this program writes.
    pub fn of(path: &Path) -> Option<Format> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "iff" | "ilbm" | "pic" | "brush" | "anim" | "anbr" => Format::Iff,
            "lbm" => Format::Pbm,
            "png" | "apng" => Format::Png,
            "gif" => Format::Gif,
            "jpg" | "jpeg" => Format::Jpeg,
            "bmp" => Format::Bmp,
            "webp" => Format::Webp,
            "tif" | "tiff" => Format::Tiff,
            "pcx" => Format::Pcx,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Format::Iff => "IFF",
            Format::Pbm => "IFF PBM",
            Format::Png => "PNG",
            Format::Gif => "GIF",
            Format::Jpeg => "JPEG",
            Format::Bmp => "BMP",
            Format::Webp => "WebP",
            Format::Tiff => "TIFF",
            Format::Pcx => "PCX",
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
    /// More than 256 colors: the frames in true color (0xRRGGBB; clear
    /// pixels black), for opening as an RGB picture.
    pub full: Option<Vec<Bitmap>>,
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
        .as_chunks::<3>().0.iter()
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
        png::ColorType::Rgba => buf.as_chunks::<4>().0.iter().map(|c| argb(c[0], c[1], c[2], c[3])).collect(),
        png::ColorType::Rgb => buf.as_chunks::<3>().0.iter().map(|c| argb(c[0], c[1], c[2], 255)).collect(),
        png::ColorType::GrayscaleAlpha => buf.as_chunks::<2>().0.iter().map(|c| argb(c[0], c[0], c[0], c[1])).collect(),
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

/// An animation the `image` crate decodes (APNG, animated WebP): its
/// frames as shown, each with its time.
fn decode_frames<'a>(frames: image::Frames<'a>, source: Option<(Vec<Rgb>, Option<u8>)>) -> Result<Decoded, String> {
    let mut out = Vec::new();
    let mut delays = Vec::new();
    let (mut w, mut h) = (0, 0);
    for f in frames {
        let f = f.map_err(|e| e.to_string())?;
        let (num, den) = f.delay().numer_denom_ms();
        delays.push(num.checked_div(den).unwrap_or(0));
        let buf = f.into_buffer();
        (w, h) = (buf.width() as usize, buf.height() as usize);
        out.push(buf.pixels().map(|p| argb(p[0], p[1], p[2], p[3])).collect());
    }
    if out.is_empty() {
        return Err("no frames".into());
    }
    Ok(Decoded { w, h, frames: out, source, delays })
}

/// A PNG: an APNG's frames, else the one picture.
fn decode_png_any(data: &[u8]) -> Result<Decoded, String> {
    use image::AnimationDecoder;
    let d = image::codecs::png::PngDecoder::new(Cursor::new(data)).map_err(|e| e.to_string())?;
    if d.is_apng().unwrap_or(false) {
        let source = decode_png(data).ok().and_then(|p| p.source);
        let a = d.apng().map_err(|e| e.to_string())?;
        return decode_frames(a.into_frames(), source);
    }
    decode_png(data)
}

fn decode_webp(data: &[u8]) -> Result<Decoded, String> {
    use image::AnimationDecoder;
    let d = image::codecs::webp::WebPDecoder::new(Cursor::new(data)).map_err(|e| e.to_string())?;
    if d.has_animation() {
        return decode_frames(d.into_frames(), None);
    }
    decode_other(data)
}

fn decode_pcx(data: &[u8]) -> Result<Decoded, String> {
    use dpaint_engine::pcx::{self, Pcx};
    match pcx::read_pcx(data).ok_or("not a PCX picture")? {
        Pcx::Indexed { bitmap, colors } => {
            let px = bitmap
                .pixels
                .iter()
                .map(|&p| colors.get(p as usize).copied().unwrap_or(0) | 0xff00_0000)
                .collect();
            Ok(Decoded {
                w: bitmap.w as usize,
                h: bitmap.h as usize,
                frames: vec![px],
                source: Some((colors, None)),
                delays: vec![0],
            })
        }
        Pcx::Rgb { w, h, px } => Ok(Decoded {
            w: w as usize,
            h: h as usize,
            frames: vec![px.iter().map(|c| c | 0xff00_0000).collect()],
            source: None,
            delays: vec![0],
        }),
    }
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
        decode_png_any(data)?
    } else if data.starts_with(b"GIF8") {
        decode_gif(data)?
    } else if data.len() > 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        decode_webp(data)?
    } else if data.first() == Some(&0x0a) && data.get(2) == Some(&1) {
        decode_pcx(data)?
    } else {
        decode_other(data)?
    };
    if d.w == 0 || d.h == 0 || d.w > 16384 || d.h > 16384 {
        return Err("unsupported picture size".into());
    }
    let source = d.source.as_ref().map(|(p, x)| (p.as_slice(), *x));
    let (colors, frames, transparent) = quantize::frames_indexed(&d.frames, d.w, d.h, source, dither);
    let (w, h) = (d.w as i32, d.h as i32);
    let opaque = |v: u32| v >> 24 >= 0x80;
    let many = {
        let mut seen = std::collections::HashSet::new();
        d.frames.iter().flatten().filter(|&&v| opaque(v)).any(|&v| seen.insert(v & 0xffffff) && seen.len() > 256)
    };
    let full = many.then(|| {
        d.frames
            .iter()
            .map(|f| Bitmap { w, h, pixels: f.iter().map(|&v| if opaque(v) { v & 0xffffff } else { 0 }).collect() })
            .collect()
    });
    let frames = frames
        .into_iter()
        .map(|pixels| Bitmap { w, h, pixels: pixels.into_iter().map(Pixel::from).collect() })
        .collect();
    Ok(Picture { w, h, colors, frames, transparent, delays: d.delays, full })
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
        w.write_image_data(&index_bytes(bm)).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// An indexed picture's pixels as bytes, for the writers.
fn index_bytes(bm: &Bitmap) -> Vec<u8> {
    bm.pixels.iter().map(|&p| p as u8).collect()
}

/// An animated PNG (APNG) that loops, each frame shown for `delay_ms`.
pub fn write_apng(frames: &[&Bitmap], colors: &[Rgb], delay_ms: u32) -> Result<Vec<u8>, String> {
    let bm = frames[0];
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, bm.w as u32, bm.h as u32);
        e.set_color(png::ColorType::Indexed);
        e.set_depth(png::BitDepth::Eight);
        e.set_palette(rgb_bytes(colors));
        e.set_animated(frames.len() as u32, 0).map_err(|e| e.to_string())?;
        e.set_frame_delay(delay_ms.min(65535) as u16, 1000).map_err(|e| e.to_string())?;
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        for f in frames {
            w.write_image_data(&index_bytes(f)).map_err(|e| e.to_string())?;
        }
        w.finish().map_err(|e| e.to_string())?;
    }
    Ok(out)
}

fn rgba_image(bm: &Bitmap, colors: &[Rgb], transparent: Option<u8>) -> Vec<u8> {
    bm.pixels
        .iter()
        .flat_map(|&p| {
            let c = colors.get(p as usize).copied().unwrap_or(0);
            let a = if Some(p as u8) == transparent && p < 256 { 0 } else { 255 };
            [(c >> 16) as u8, (c >> 8) as u8, c as u8, a]
        })
        .collect()
}

/// A lossless WebP.
pub fn write_webp(bm: &Bitmap, colors: &[Rgb], transparent: Option<u8>) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut out)
        .write_image(&rgba_image(bm, colors, transparent), bm.w as u32, bm.h as u32, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// A TIFF, in full color.
pub fn write_tiff(bm: &Bitmap, colors: &[Rgb]) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let mut out = Cursor::new(Vec::new());
    image::codecs::tiff::TiffEncoder::new(&mut out)
        .write_image(&rgb_image(bm, colors), bm.w as u32, bm.h as u32, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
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
                buffer: std::borrow::Cow::Owned(index_bytes(bm)),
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
        .encode_with_palette(&index_bytes(bm), bm.w as u32, bm.h as u32, image::ExtendedColorType::L8, Some(&pal))
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// An RGB picture's pixels (0xRRGGBB) as the best 256 colors and their
/// palette, for the formats that hold no more.
pub fn quantized(bm: &Bitmap, dither: bool) -> (Bitmap, Vec<Rgb>) {
    let px: Vec<u32> = bm.pixels.iter().map(|&p| p | quantize::OPAQUE_BIT).collect();
    let (pal, out, _) = quantize::frames_indexed(&[px], bm.w as usize, bm.h as usize, None, dither);
    let pixels = out.into_iter().next().unwrap_or_default().into_iter().map(Pixel::from).collect();
    (Bitmap { w: bm.w, h: bm.h, pixels }, pal)
}

/// Writes an RGB picture (pixels 0xRRGGBB) in a format other than IFF:
/// in full color where the format allows, else the best 256 colors.
pub fn write_rgb(fmt: Format, bm: &Bitmap, dither: bool) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let rgb: Vec<u8> = bm.pixels.iter().flat_map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]).collect();
    let (w, h) = (bm.w as u32, bm.h as u32);
    let t = image::ExtendedColorType::Rgb8;
    let mut out = Cursor::new(Vec::new());
    let r = match fmt {
        Format::Png => image::codecs::png::PngEncoder::new(&mut out).write_image(&rgb, w, h, t),
        Format::Jpeg => image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92).write_image(&rgb, w, h, t),
        Format::Bmp => image::codecs::bmp::BmpEncoder::new(&mut out).write_image(&rgb, w, h, t),
        Format::Tiff => image::codecs::tiff::TiffEncoder::new(&mut out).write_image(&rgb, w, h, t),
        Format::Webp => image::codecs::webp::WebPEncoder::new_lossless(&mut out).write_image(&rgb, w, h, t),
        _ => {
            let (q, pal) = quantized(bm, dither);
            return write(fmt, &q, &pal, None);
        }
    };
    r.map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// A PNG or lossless WebP with alpha from RGB pixels whose top byte is
/// set where they are opaque.
pub fn write_rgba(fmt: Format, bm: &Bitmap) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let rgba: Vec<u8> = bm
        .pixels
        .iter()
        .flat_map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8, if c >> 24 != 0 { 255 } else { 0 }])
        .collect();
    let (w, h) = (bm.w as u32, bm.h as u32);
    let t = image::ExtendedColorType::Rgba8;
    let mut out = Cursor::new(Vec::new());
    match fmt {
        Format::Webp => image::codecs::webp::WebPEncoder::new_lossless(&mut out).write_image(&rgba, w, h, t),
        _ => image::codecs::png::PngEncoder::new(&mut out).write_image(&rgba, w, h, t),
    }
    .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// An animated PNG in full color (frames of 0xRRGGBB pixels).
pub fn write_apng_rgb(frames: &[&Bitmap], delay_ms: u32) -> Result<Vec<u8>, String> {
    let bm = frames[0];
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, bm.w as u32, bm.h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.set_animated(frames.len() as u32, 0).map_err(|e| e.to_string())?;
        e.set_frame_delay(delay_ms.min(65535) as u16, 1000).map_err(|e| e.to_string())?;
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        for f in frames {
            let rgb: Vec<u8> = f.pixels.iter().flat_map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]).collect();
            w.write_image_data(&rgb).map_err(|e| e.to_string())?;
        }
        w.finish().map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// Writes one picture in a format other than IFF.
pub fn write(fmt: Format, bm: &Bitmap, colors: &[Rgb], transparent: Option<u8>) -> Result<Vec<u8>, String> {
    match fmt {
        Format::Png => write_png(bm, colors, transparent),
        Format::Gif => write_gif(&[bm], colors, 100, transparent),
        Format::Jpeg => write_jpeg(bm, colors),
        Format::Bmp => write_bmp(bm, colors),
        Format::Webp => write_webp(bm, colors, transparent),
        Format::Tiff => write_tiff(bm, colors),
        Format::Pcx => Ok(dpaint_engine::pcx::write_pcx(bm, colors)),
        Format::Iff | Format::Pbm => Err("IFF is written by iff.rs".into()),
    }
}

