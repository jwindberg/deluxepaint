//! ZSoft PCX pictures (PC Paintbrush, and PC DeluxePaint's other format):
//! read in 256 colors (one plane, the palette after the picture), 16
//! colors (four one-bit planes or one four-bit plane) and 24-bit color;
//! written in 256 colors. Rows are run-length coded.

use crate::bitmap::Bitmap;
use crate::palette::Rgb;

/// A PCX picture: palette indexes and palette, or for 24-bit pictures the
/// colors themselves.
pub enum Pcx {
    Indexed { bitmap: Bitmap, colors: Vec<Rgb> },
    Rgb { w: i32, h: i32, px: Vec<Rgb> },
}

fn le16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

/// Reads a PCX file's bytes.
pub fn read_pcx(data: &[u8]) -> Option<Pcx> {
    if data.len() < 128 || data[0] != 0x0a || data[2] != 1 {
        return None;
    }
    let bpp = data[3] as usize;
    let (x0, y0, x1, y1) = (le16(&data[4..]), le16(&data[6..]), le16(&data[8..]), le16(&data[10..]));
    let (w, h) = (x1.checked_sub(x0)? as usize + 1, y1.checked_sub(y0)? as usize + 1);
    let planes = data[65] as usize;
    let bpl = le16(&data[66..]) as usize;
    if w > 16384 || h > 16384 || bpl * 8 < w * bpp || planes == 0 {
        return None;
    }
    // Every row's planes, decoded.
    let line = bpl * planes;
    let mut raw = vec![0u8; line * h];
    let (mut p, mut o) = (128, 0);
    while o < raw.len() && p < data.len() {
        let b = data[p];
        p += 1;
        if b & 0xc0 == 0xc0 {
            let n = (b & 0x3f) as usize;
            let v = *data.get(p)?;
            p += 1;
            for _ in 0..n {
                if o < raw.len() {
                    raw[o] = v;
                    o += 1;
                }
            }
        } else {
            raw[o] = b;
            o += 1;
        }
    }
    let header_pal: Vec<Rgb> = data[16..64]
        .as_chunks::<3>().0.iter()
        .map(|c| (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32)
        .collect();
    let (w32, h32) = (w as i32, h as i32);
    match (bpp, planes) {
        (8, 1) => {
            let mut bm = Bitmap::new(w32, h32, 0);
            for y in 0..h {
                for (d, &s) in bm.pixels[y * w..(y + 1) * w].iter_mut().zip(&raw[y * line..y * line + w]) {
                    *d = s as u32;
                }
            }
            // The 256-color palette follows a 0x0C byte at the end.
            let colors = if data.len() >= 769 && data[data.len() - 769] == 0x0c {
                data[data.len() - 768..]
                    .as_chunks::<3>().0.iter()
                    .map(|c| (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32)
                    .collect()
            } else {
                (0..256u32).map(|i| i * 0x010101).collect()
            };
            Some(Pcx::Indexed { bitmap: bm, colors })
        }
        (8, 3) => {
            let mut px = vec![0u32; w * h];
            for y in 0..h {
                for x in 0..w {
                    let r = raw[y * line + x] as u32;
                    let g = raw[y * line + bpl + x] as u32;
                    let b = raw[y * line + 2 * bpl + x] as u32;
                    px[y * w + x] = r << 16 | g << 8 | b;
                }
            }
            Some(Pcx::Rgb { w: w32, h: h32, px })
        }
        (1, 1..=4) | (4, 1) | (2, 1) => {
            let mut bm = Bitmap::new(w32, h32, 0);
            for y in 0..h {
                for x in 0..w {
                    let mut v = 0u8;
                    if bpp == 1 {
                        for pl in 0..planes {
                            let byte = raw[y * line + pl * bpl + x / 8];
                            if byte & (0x80 >> (x % 8)) != 0 {
                                v |= 1 << pl;
                            }
                        }
                    } else {
                        let per = 8 / bpp;
                        let byte = raw[y * line + x / per];
                        v = (byte >> (8 - bpp * (x % per + 1))) & ((1 << bpp) - 1) as u8;
                    }
                    bm.pixels[y * w + x] = v as u32;
                }
            }
            let n = 1usize << (bpp * planes);
            let colors = if n == 2 { vec![0, 0xffffff] } else { header_pal[..n.min(16)].to_vec() };
            Some(Pcx::Indexed { bitmap: bm, colors })
        }
        _ => None,
    }
}

fn rle_row(row: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < row.len() {
        let v = row[i];
        let mut n = 1;
        while i + n < row.len() && row[i + n] == v && n < 63 {
            n += 1;
        }
        if n > 1 || v & 0xc0 == 0xc0 {
            out.push(0xc0 | n as u8);
        }
        out.push(v);
        i += n;
    }
}

/// Writes a 256-color PCX.
pub fn write_pcx(bm: &Bitmap, colors: &[Rgb]) -> Vec<u8> {
    let (w, h) = (bm.w as usize, bm.h as usize);
    let bpl = (w + 1) & !1;
    let mut out = vec![0u8; 128];
    out[0] = 0x0a;
    out[1] = 5;
    out[2] = 1;
    out[3] = 8;
    out[8..10].copy_from_slice(&((w - 1) as u16).to_le_bytes());
    out[10..12].copy_from_slice(&((h - 1) as u16).to_le_bytes());
    out[12..14].copy_from_slice(&72u16.to_le_bytes());
    out[14..16].copy_from_slice(&72u16.to_le_bytes());
    out[65] = 1;
    out[66..68].copy_from_slice(&(bpl as u16).to_le_bytes());
    out[68] = 1;
    let mut row = vec![0u8; bpl];
    for y in 0..h {
        for (d, &s) in row[..w].iter_mut().zip(&bm.pixels[y * w..(y + 1) * w]) {
            *d = s as u8;
        }
        rle_row(&row, &mut out);
    }
    out.push(0x0c);
    for i in 0..256 {
        let c = colors.get(i).copied().unwrap_or(0);
        out.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    }
    out
}
