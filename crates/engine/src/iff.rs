//! IFF ILBM pictures and brushes (ILBMR.C, ILBMW.C, PACKER.C, UNPACKER.C,
//! DPIFF.C): bitplanes interleaved by row, ByteRun1-compressed, with the
//! color map and DeluxePaint's color-cycling ranges.

use crate::bitmap::Bitmap;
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

/// Reads an ILBM file's bytes.
pub fn read_ilbm(data: &[u8]) -> Result<Ilbm, IffError> {
    if data.len() < 12 || &data[0..4] != b"FORM" || &data[8..12] != b"ILBM" {
        return Err(IffError::NotIlbm);
    }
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
                    .chunks_exact(3)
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
    if depth > 8 {
        return Err(IffError::Unsupported("more than 8 bitplanes"));
    }
    if compression > 1 {
        return Err(IffError::Unsupported("compression method"));
    }
    let mut bitmap = Bitmap::new(w, ht, 0);
    if let Some(body) = body {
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
                    continue; // the mask plane
                }
                let bit = 1u8 << plane;
                for x in 0..w {
                    if row[(x / 8) as usize] & (0x80 >> (x % 8)) != 0 {
                        let i = (y * w + x) as usize;
                        bitmap.pixels[i] |= bit;
                    }
                }
            }
        }
    }
    Ok(Ilbm {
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
    })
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
    for &c in ilbm.colors.iter().take(1 << depth) {
        cmap.push((c >> 16) as u8);
        cmap.push((c >> 8) as u8);
        cmap.push(c as u8);
    }

    let rb = row_bytes(bm.w);
    let mut body = Vec::new();
    let mut row = vec![0u8; rb];
    for y in 0..bm.h {
        for plane in 0..depth {
            row.fill(0);
            let bit = 1u8 << plane;
            for x in 0..bm.w {
                if bm.pixels[(y * bm.w + x) as usize] & bit != 0 {
                    row[(x / 8) as usize] |= 0x80 >> (x % 8);
                }
            }
            pack_row(&row, &mut body);
        }
    }

    let mut form = Vec::new();
    form.extend_from_slice(b"ILBM");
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
