//! IFF ILBM pictures and brushes (ILBMR.C, ILBMW.C, PACKER.C, UNPACKER.C,
//! DPIFF.C): bitplanes interleaved by row, ByteRun1-compressed, with the
//! color map and DeluxePaint's color-cycling ranges.

use crate::bitmap::{Bitmap, Pixel};
use crate::cycle::Range;
use crate::palette::Rgb;

pub const MSK_NONE: u8 = 0;
pub const MSK_HAS_MASK: u8 = 1;
pub const MSK_HAS_TRANSPARENT_COLOR: u8 = 2;

/// A decoded ILBM.
#[derive(Clone, Debug, PartialEq)]
pub struct Ilbm {
    pub bitmap: Bitmap,
    pub depth: u8,
    pub colors: Vec<Rgb>,
    pub ranges: Vec<Range>,
    pub masking: u8,
    pub transparent: u16,
    pub x_aspect: u8,
    pub y_aspect: u8,
    pub page_w: i16,
    pub page_h: i16,
    pub camg: Option<u32>,
}

#[derive(Debug)]
pub enum IffError {
    NotIlbm,
    Truncated,
    Unsupported(&'static str),
}

impl std::fmt::Display for IffError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            IffError::NotIlbm => write!(f, "not an IFF ILBM picture"),
            IffError::Truncated => write!(f, "the file is truncated"),
            IffError::Unsupported(what) => write!(f, "unsupported: {what}"),
        }
    }
}

impl std::error::Error for IffError {}

fn be16(b: &[u8]) -> u16 {
    u16::from_be_bytes([b[0], b[1]])
}
fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// Bytes in one row of one plane: a whole number of 16-bit words.
pub fn row_bytes(w: i32) -> usize {
    (((w + 15) / 16) * 2) as usize
}

/// ByteRun1 decoding of `n` bytes starting at `src[*pos]`.
fn unpack_row(src: &[u8], pos: &mut usize, out: &mut [u8]) -> Result<(), IffError> {
    let mut o = 0;
    while o < out.len() {
        let n = *src.get(*pos).ok_or(IffError::Truncated)? as i8;
        *pos += 1;
        if n >= 0 {
            let count = n as usize + 1;
            let bytes = src.get(*pos..*pos + count).ok_or(IffError::Truncated)?;
            let take = count.min(out.len() - o);
            out[o..o + take].copy_from_slice(&bytes[..take]);
            o += take;
            *pos += count;
        } else if n != -128 {
            let count = (-(n as i32)) as usize + 1;
            let b = *src.get(*pos).ok_or(IffError::Truncated)?;
            *pos += 1;
            let take = count.min(out.len() - o);
            out[o..o + take].fill(b);
            o += take;
        }
    }
    Ok(())
}

/// ByteRun1 encoding of one row (`PackRow`).
pub fn pack_row(src: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < src.len() {
        // A run of at least three equal bytes is worth replicating.
        let mut run = 1;
        while i + run < src.len() && run < 128 && src[i + run] == src[i] {
            run += 1;
        }
        if run >= 3 {
            out.push((1i32 - run as i32) as i8 as u8);
            out.push(src[i]);
            i += run;
            continue;
        }
        // Otherwise copy literally up to the next run of three.
        let start = i;
        while i < src.len() && i - start < 128 {
            if i + 2 < src.len() && src[i] == src[i + 1] && src[i] == src[i + 2] {
                break;
            }
            i += 1;
        }
        out.push((i - start - 1) as u8);
        out.extend_from_slice(&src[start..i]);
    }
}

/// CAMG display-mode bits: hold-and-modify and extra half-brite.
pub const CAMG_HAM: u32 = 0x800;
pub const CAMG_EHB: u32 = 0x80;

/// Reads an ILBM file's bytes, as a palette picture: extra half-brite
/// pictures get their 32 darker colors, and HAM and 24-bit pictures are
/// converted to the best 256 colors (dithered).
pub fn read_ilbm(data: &[u8]) -> Result<Ilbm, IffError> {
    read_ilbm_with(data, true)
}

/// `read_ilbm`, choosing whether full-color pictures are dithered.
pub fn read_ilbm_with(data: &[u8], dither: bool) -> Result<Ilbm, IffError> {
    read_ilbm_full(data, dither).map(|(i, _)| i)
}

/// `read_ilbm_with`, and for a HAM or 24-bit picture its true colors too
/// (0xRRGGBB, a pixel each), for opening it as an RGB picture.
pub fn read_ilbm_full(data: &[u8], dither: bool) -> Result<(Ilbm, Option<Vec<Rgb>>), IffError> {
    let (ilbm, deep) = decode(data)?;
    let full = match &deep {
        Some(px) => Some(px.iter().map(|&v| v & 0xffffff).collect()),
        None if is_ham(&ilbm) => Some(ham_rgb(&ilbm.bitmap, ilbm.depth, &ilbm.colors)),
        None => None,
    };
    Ok((read_decoded(ilbm, deep, dither), full))
}

fn read_decoded(ilbm: Ilbm, deep: Option<Vec<u32>>, dither: bool) -> Ilbm {
    match deep {
        Some(px) => {
            let rgb: Vec<Rgb> = px.iter().map(|&v| v & 0xffffff).collect();
            let transparent = (ilbm.masking == MSK_HAS_TRANSPARENT_COLOR)
                .then_some(ilbm.transparent as u32);
            let keyed: Vec<u32> = if ilbm.masking == MSK_HAS_MASK {
                px // opaque as the mask plane says
            } else {
                px.iter()
                    .zip(&rgb)
                    .map(|(&v, &c)| if Some(v) == transparent { c } else { c | OPAQUE })
                    .collect()
            };
            indexed(ilbm, &[keyed], dither).0
        }
        None => finish(ilbm, dither),
    }
}

/// An ILBM as stored: plane values, HAM and half-brite not applied (no
/// more than 8 bitplanes).
pub fn read_ilbm_raw(data: &[u8]) -> Result<Ilbm, IffError> {
    match decode(data)? {
        (_, Some(_)) => Err(IffError::Unsupported("more than 8 bitplanes")),
        (i, None) => Ok(i),
    }
}

/// HAM's control bits are in the top two planes.
pub fn is_ham(i: &Ilbm) -> bool {
    i.camg.is_some_and(|c| c & CAMG_HAM != 0) && (i.depth == 6 || i.depth == 8)
}

/// Extra half-brite: 6 planes, the top one halving colors 0–31. Old files
/// without a CAMG are known by their 32-color map.
pub fn is_ehb(i: &Ilbm) -> bool {
    !is_ham(i)
        && i.depth == 6
        && match i.camg {
            Some(c) => c & CAMG_EHB != 0,
            None => i.colors.len() == 32,
        }
}

/// The 64 colors of a half-brite palette: 32 and their halves.
pub fn ehb_colors(cmap: &[Rgb]) -> Vec<Rgb> {
    let mut c: Vec<Rgb> = (0..32).map(|i| cmap.get(i).copied().unwrap_or(0)).collect();
    for i in 0..32 {
        c.push((c[i] >> 1) & 0x7f7f7f);
    }
    c
}

/// A HAM picture's colors: each pixel holds a palette color or changes
/// one gun of the pixel to its left (`depth` 6: 16 colors and 4-bit guns;
/// 8: 64 colors and 6-bit guns). Rows start from color 0.
pub fn ham_rgb(bm: &Bitmap, depth: u8, cmap: &[Rgb]) -> Vec<Rgb> {
    let bits = depth as u32 - 2;
    let mask = (1u32 << bits) - 1;
    let col = |i: u32| cmap.get(i as usize).copied().unwrap_or(0);
    // A gun value of `bits` bits to 8 bits.
    let gun = |v: u32| if bits == 4 { v * 17 } else { (v << 2) | (v >> 4) };
    let mut out = Vec::with_capacity(bm.pixels.len());
    for y in 0..bm.h {
        let mut c = col(0);
        for x in 0..bm.w {
            let v = bm.pixels[(y * bm.w + x) as usize];
            let d = v & mask;
            c = match v >> bits {
                0 => col(d),
                1 => (c & 0xffff00) | gun(d),
                2 => (c & 0x00ffff) | gun(d) << 16,
                _ => (c & 0xff00ff) | gun(d) << 8,
            };
            out.push(c);
        }
    }
    out
}

/// Alpha in a pixel of `indexed`'s input: opaque.
pub const OPAQUE: u32 = crate::quantize::OPAQUE_BIT;

/// Full-color frames (`OPAQUE` set on the pixels that aren't
/// transparent) into the ILBM's size as one palette: the picture's own
/// colors when there are 256 or fewer, else the best 256. The first frame
/// goes into the ILBM; all are returned. Transparent pixels get a color of
/// their own, made the transparent color.
pub fn indexed(mut ilbm: Ilbm, frames: &[Vec<u32>], dither: bool) -> (Ilbm, Vec<Bitmap>) {
    let (w, h) = (ilbm.bitmap.w, ilbm.bitmap.h);
    let (pal, out, xpc) = crate::quantize::frames_indexed(frames, w as usize, h as usize, None, dither);
    let bms: Vec<Bitmap> = out
        .into_iter()
        .map(|pixels| Bitmap { w, h, pixels: pixels.into_iter().map(Pixel::from).collect() })
        .collect();
    ilbm.bitmap = bms[0].clone();
    ilbm.depth = crate::quantize::depth_for(pal.len()) as u8;
    ilbm.colors = pal;
    ilbm.ranges.clear();
    ilbm.camg = ilbm.camg.map(|c| c & !(CAMG_HAM | CAMG_EHB));
    match xpc {
        Some(t) => {
            ilbm.masking = MSK_HAS_TRANSPARENT_COLOR;
            ilbm.transparent = t as u16;
        }
        None if ilbm.masking == MSK_HAS_TRANSPARENT_COLOR => ilbm.transparent = 0,
        // The mask plane went into the colors; nothing is clear.
        None if ilbm.masking == MSK_HAS_MASK => ilbm.masking = MSK_NONE,
        None => {}
    }
    (ilbm, bms)
}

/// A raw ILBM as a palette picture: half-brite colors added, HAM
/// converted.
pub fn finish(mut ilbm: Ilbm, dither: bool) -> Ilbm {
    if is_ehb(&ilbm) {
        ilbm.colors = ehb_colors(&ilbm.colors);
        ilbm.camg = ilbm.camg.map(|c| c & !CAMG_EHB);
        return ilbm;
    }
    if !is_ham(&ilbm) {
        return ilbm;
    }
    let px = ham_keyed(&ilbm, &ilbm.bitmap);
    indexed(ilbm, &[px], dither).0
}

/// A HAM frame's colors, the transparent color's pixels left transparent.
pub fn ham_keyed(ilbm: &Ilbm, bm: &Bitmap) -> Vec<u32> {
    let rgb = ham_rgb(bm, ilbm.depth, &ilbm.colors);
    let brush = ilbm.masking == MSK_HAS_TRANSPARENT_COLOR;
    let t = ilbm.transparent as u32;
    // DeluxePaint gives a HAM brush's transparent color as a 12-bit color
    // (0xAAA) where it won't fit as a pixel value.
    let (key, key_rgb) = if !brush {
        (None, None)
    } else if t < 1 << ilbm.depth {
        (Some(t as Pixel), None)
    } else {
        let g = |s: u32| ((t >> s) & 15) * 17;
        (None, Some(g(8) << 16 | g(4) << 8 | g(0)))
    };
    rgb.iter()
        .zip(&bm.pixels)
        .map(|(&c, &v)| if Some(v) == key || Some(c) == key_rgb { c } else { c | OPAQUE })
        .collect()
}

/// An ILBM's chunks: plane values in the bitmap, or past 8 planes
/// (24-bit pictures) in the vector as RGB.
fn decode(data: &[u8]) -> Result<(Ilbm, Option<Vec<u32>>), IffError> {
    if data.len() < 12 || &data[0..4] != b"FORM" || !matches!(&data[8..12], b"ILBM" | b"PBM ") {
        return Err(IffError::NotIlbm);
    }
    // PC DeluxePaint's PBM: one byte a pixel, rows padded to even.
    let pbm = &data[8..12] == b"PBM ";
    let form_end = (8 + be32(&data[4..8]) as usize).min(data.len());
    let mut pos = 12;
    let mut bmhd: Option<&[u8]> = None;
    let mut cmap: Vec<Rgb> = Vec::new();
    let mut ranges = Vec::new();
    let mut camg = None;
    let mut body: Option<&[u8]> = None;
    while pos + 8 <= form_end {
        let id = &data[pos..pos + 4];
        let len = be32(&data[pos + 4..pos + 8]) as usize;
        let start = pos + 8;
        let end = (start + len).min(form_end);
        let chunk = &data[start..end];
        match id {
            b"BMHD" => bmhd = Some(chunk),
            b"CMAP" => {
                cmap = chunk
                    .as_chunks::<3>().0.iter()
                    .map(|c| crate::palette::rgb(c[0], c[1], c[2]))
                    .collect();
                // Old 12-bit palettes leave the low nibbles clear: scale
                // them up so that 0xF0 is full brightness.
                if cmap.iter().all(|&c| c & 0x0f0f0f == 0) {
                    for c in cmap.iter_mut() {
                        *c |= *c >> 4;
                    }
                }
            }
            b"CRNG" if chunk.len() >= 8 => {
                let flags = be16(&chunk[4..6]);
                ranges.push(Range {
                    count: 0,
                    rate: be16(&chunk[2..4]) as i16 as i32,
                    active: flags & 1 != 0,
                    low: chunk[6],
                    high: chunk[7],
                    reverse: flags & 2 != 0,
                })
            }
            b"CAMG" if chunk.len() >= 4 => camg = Some(be32(chunk)),
            b"BODY" => body = Some(chunk),
            _ => {}
        }
        pos = start + len + (len & 1);
    }
    let h = bmhd.ok_or(IffError::NotIlbm)?;
    if h.len() < 20 {
        return Err(IffError::Truncated);
    }
    let w = be16(&h[0..2]) as i32;
    let ht = be16(&h[2..4]) as i32;
    let depth = h[8];
    let masking = h[9];
    let compression = h[10];
    let transparent = be16(&h[12..14]);
    if depth > 8 && depth != 24 && depth != 32 {
        return Err(IffError::Unsupported("bitplane count"));
    }
    if compression > 1 {
        return Err(IffError::Unsupported("compression method"));
    }
    let mut bitmap = Bitmap::new(w, ht, 0);
    let mut deep = (depth > 8).then(|| vec![0u32; (w * ht).max(0) as usize]);
    if let (Some(body), true) = (body, pbm) {
        let rb = (w as usize + 1) & !1;
        let mut row = vec![0u8; rb];
        let mut p = 0;
        for y in 0..ht {
            if compression == 1 {
                if unpack_row(body, &mut p, &mut row).is_err() {
                    break;
                }
            } else {
                let Some(bytes) = body.get(p..p + rb) else { break };
                row.copy_from_slice(bytes);
                p += rb;
            }
            let i = (y * w) as usize;
            for (d, &s) in bitmap.pixels[i..i + w as usize].iter_mut().zip(&row[..w as usize]) {
                *d = s as Pixel;
            }
        }
    } else if let Some(body) = body {
        let rb = row_bytes(w);
        let planes = depth as usize + usize::from(masking == MSK_HAS_MASK);
        let mut row = vec![0u8; rb];
        let mut p = 0;
        'rows: for y in 0..ht {
            for plane in 0..planes {
                if compression == 1 {
                    if unpack_row(body, &mut p, &mut row).is_err() {
                        break 'rows;
                    }
                } else {
                    let Some(bytes) = body.get(p..p + rb) else {
                        break 'rows;
                    };
                    row.copy_from_slice(bytes);
                    p += rb;
                }
                if plane >= depth as usize {
                    // The mask plane: a 24-bit brush's opaque pixels.
                    if let Some(deep) = deep.as_mut() {
                        for x in 0..w {
                            if row[(x / 8) as usize] & (0x80 >> (x % 8)) != 0 {
                                deep[(y * w + x) as usize] |= OPAQUE;
                            }
                        }
                    }
                    continue;
                }
                if let Some(deep) = deep.as_mut() {
                    // 24-bit: red in planes 0–7, green 8–15, blue 16–23
                    // (a 32-bit picture's alpha planes are left out).
                    if plane >= 24 {
                        continue;
                    }
                    let bit = 1u32 << (16 - (plane / 8) * 8 + plane % 8);
                    for x in 0..w {
                        if row[(x / 8) as usize] & (0x80 >> (x % 8)) != 0 {
                            deep[(y * w + x) as usize] |= bit;
                        }
                    }
                    continue;
                }
                let bit = 1u32 << plane;
                for x in 0..w {
                    if row[(x / 8) as usize] & (0x80 >> (x % 8)) != 0 {
                        let i = (y * w + x) as usize;
                        bitmap.pixels[i] |= bit;
                    }
                }
            }
        }
    }
    let ilbm = Ilbm {
        bitmap,
        depth,
        colors: cmap,
        ranges,
        masking,
        transparent,
        x_aspect: h[14],
        y_aspect: h[15],
        page_w: be16(&h[16..18]) as i16,
        page_h: be16(&h[18..20]) as i16,
        camg,
    };
    Ok((ilbm, deep))
}

fn chunk(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(data);
    if data.len() & 1 == 1 {
        out.push(0);
    }
}

/// Writes an ILBM: a picture (masking `MSK_NONE`) or a brush
/// (`MSK_HAS_TRANSPARENT_COLOR`, with the transparent color).
pub fn write_ilbm(ilbm: &Ilbm) -> Vec<u8> {
    write_form(ilbm, false)
}

/// Writes PC DeluxePaint's IFF PBM: an ILBM's chunks, but the BODY one
/// byte a pixel.
pub fn write_pbm(ilbm: &Ilbm) -> Vec<u8> {
    write_form(ilbm, true)
}

fn write_form(ilbm: &Ilbm, pbm: bool) -> Vec<u8> {
    let bm = &ilbm.bitmap;
    let depth = ilbm.depth.max(1);
    let mut bmhd = Vec::with_capacity(20);
    bmhd.extend_from_slice(&(bm.w as u16).to_be_bytes());
    bmhd.extend_from_slice(&(bm.h as u16).to_be_bytes());
    bmhd.extend_from_slice(&0i16.to_be_bytes());
    bmhd.extend_from_slice(&0i16.to_be_bytes());
    bmhd.push(depth);
    bmhd.push(ilbm.masking);
    bmhd.push(1); // ByteRun1
    bmhd.push(0);
    bmhd.extend_from_slice(&ilbm.transparent.to_be_bytes());
    bmhd.push(ilbm.x_aspect);
    bmhd.push(ilbm.y_aspect);
    bmhd.extend_from_slice(&ilbm.page_w.to_be_bytes());
    bmhd.extend_from_slice(&ilbm.page_h.to_be_bytes());

    let mut cmap = Vec::new();
    for &c in ilbm.colors.iter().take(1usize << depth.min(8)) {
        cmap.push((c >> 16) as u8);
        cmap.push((c >> 8) as u8);
        cmap.push(c as u8);
    }

    let rb = row_bytes(bm.w);
    let mut body = Vec::new();
    let mut row = vec![0u8; rb];
    let mut chunky = vec![0u8; (bm.w.max(0) as usize + 1) & !1];
    for y in 0..bm.h {
        if pbm {
            let i = (y * bm.w) as usize;
            for (d, &s) in chunky[..bm.w as usize].iter_mut().zip(&bm.pixels[i..i + bm.w as usize]) {
                *d = s as u8;
            }
            pack_row(&chunky, &mut body);
            continue;
        }
        for plane in 0..depth {
            row.fill(0);
            // A 24-bit picture (pixels 0xRRGGBB): red's planes first.
            let bit = if depth > 8 {
                1u32 << (16 - (plane as u32 / 8) * 8 + plane as u32 % 8)
            } else {
                1u32 << plane
            };
            for x in 0..bm.w {
                if bm.pixels[(y * bm.w + x) as usize] & bit != 0 {
                    row[(x / 8) as usize] |= 0x80 >> (x % 8);
                }
            }
            pack_row(&row, &mut body);
        }
        if depth > 8 && ilbm.masking == MSK_HAS_MASK {
            // A 24-bit brush's mask plane: the pixels with `OPAQUE` set.
            row.fill(0);
            for x in 0..bm.w {
                if bm.pixels[(y * bm.w + x) as usize] & OPAQUE != 0 {
                    row[(x / 8) as usize] |= 0x80 >> (x % 8);
                }
            }
            pack_row(&row, &mut body);
        }
    }

    let mut form = Vec::new();
    form.extend_from_slice(if pbm { b"PBM " } else { b"ILBM" });
    chunk(&mut form, b"BMHD", &bmhd);
    chunk(&mut form, b"CMAP", &cmap);
    if let Some(camg) = ilbm.camg {
        chunk(&mut form, b"CAMG", &camg.to_be_bytes());
    }
    for r in &ilbm.ranges {
        let mut c = Vec::with_capacity(8);
        c.extend_from_slice(&0u16.to_be_bytes());
        c.extend_from_slice(&(r.rate as u16).to_be_bytes());
        let flags = r.active as u16 | ((r.reverse as u16) << 1);
        c.extend_from_slice(&flags.to_be_bytes());
        c.push(r.low);
        c.push(r.high);
        chunk(&mut form, b"CRNG", &c);
    }
    // A palette file (`.pal`, `.set`) is a picture of no size, without a BODY.
    if bm.w > 0 && bm.h > 0 {
        chunk(&mut form, b"BODY", &body);
    }

    let mut out = Vec::with_capacity(form.len() + 8);
    out.extend_from_slice(b"FORM");
    out.extend_from_slice(&(form.len() as u32).to_be_bytes());
    out.extend_from_slice(&form);
    out
}
