//! Amiga bitmap fonts (`diskfont.library`'s files): a `NAME.font` contents
//! file lists the sizes, each a file `NAME/SIZE` holding the font as a
//! loadable hunk: a `DiskFontHeader` and its `TextFont`, or for a colour
//! font (DeluxePaint V's Kara fonts) a `ColorTextFont` with up to eight
//! bitplanes and its own palette.

use crate::palette::Rgb;

/// `TextFont.tf_Style`: a colour font.
const FSF_COLORFONT: u8 = 0x40;
/// `TextFont.tf_Flags`: the characters have their own widths.
const FPF_PROPORTIONAL: u8 = 0x20;

/// One size of a font, from its `.font` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontSize {
    /// The size's file, relative to the `.font` file's folder, as written
    /// there (`ChiselScript/86.8c`).
    pub path: String,
    pub ysize: u16,
    pub style: u8,
    pub flags: u8,
}

/// The sizes a `.font` file lists (`FontContentsHeader`).
pub fn read_contents(data: &[u8]) -> Vec<FontSize> {
    let mut out = Vec::new();
    if data.len() < 4 || !matches!(u16::from_be_bytes([data[0], data[1]]), 0x0f00 | 0x0f02) {
        return out;
    }
    let n = u16::from_be_bytes([data[2], data[3]]) as usize;
    for i in 0..n {
        let at = 4 + i * 260;
        let Some(e) = data.get(at..at + 260) else { break };
        let end = e[..256].iter().position(|&b| b == 0).unwrap_or(256);
        let path = String::from_utf8_lossy(&e[..end]).into_owned();
        out.push(FontSize {
            path,
            ysize: u16::from_be_bytes([e[256], e[257]]),
            style: e[258],
            flags: e[259],
        });
    }
    out
}

/// A character's picture: `w` × the font's height, one byte a pixel: 0 is
/// clear, else the colour (1 for a one-colour font).
#[derive(Clone, Debug, Default)]
pub struct BitmapGlyph {
    pub w: i32,
    /// Where the picture starts from the pen, and how far the pen moves.
    pub kern: i32,
    pub space: i32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct AmigaFont {
    pub name: String,
    pub ysize: i32,
    pub baseline: i32,
    /// The pen's width for a character, for a fixed-width font.
    pub xsize: i32,
    /// Extra pixels the system's bold adds (`tf_BoldSmear`).
    pub bold_smear: i32,
    /// For a colour font, its palette (else empty), and its colours' range.
    pub colors: Vec<Rgb>,
    pub color_range: (u8, u8),
    lo: u8,
    glyphs: Vec<BitmapGlyph>,
}

impl AmigaFont {
    pub fn is_color(&self) -> bool {
        !self.colors.is_empty()
    }

    /// The character's picture; the font's "missing" one for characters it
    /// doesn't have. Characters past 255 have none.
    pub fn glyph(&self, c: char) -> Option<&BitmapGlyph> {
        let code = c as u32;
        let missing = self.glyphs.last();
        if code > 255 || (code as u8) < self.lo {
            return missing;
        }
        let i = (code as u8 - self.lo) as usize;
        if i + 1 >= self.glyphs.len() {
            return missing;
        }
        let g = &self.glyphs[i];
        if g.w == 0 && g.space == 0 { missing } else { Some(g) }
    }
}

fn be16(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?]))
}
fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*d.get(at)?, *d.get(at + 1)?, *d.get(at + 2)?, *d.get(at + 3)?]))
}

/// The code hunk of an AmigaDOS load file: the font's structure, whose
/// pointers are offsets from its start.
fn first_hunk(data: &[u8]) -> Option<&[u8]> {
    if be32(data, 0)? != 0x3f3 {
        return None;
    }
    // HUNK_HEADER: no resident libraries, the table size, first and last
    // hunks, then each hunk's size.
    let mut at = 4;
    while be32(data, at)? != 0 {
        let n = be32(data, at)? as usize;
        at += 4 + n * 4;
    }
    at += 4;
    let first = be32(data, at + 4)?;
    let last = be32(data, at + 8)?;
    at += 12 + (last - first + 1) as usize * 4;
    let kind = be32(data, at)? & 0x3fff_ffff;
    if kind != 0x3e9 && kind != 0x3ea {
        return None;
    }
    let longs = be32(data, at + 4)? as usize & 0x3fff_ffff;
    data.get(at + 8..at + 8 + longs * 4)
}

/// Reads one size of a font (`NAME/SIZE`).
pub fn read_font(data: &[u8]) -> Result<AmigaFont, String> {
    let h = first_hunk(data).ok_or("not an Amiga font file")?;
    let bad = || "a damaged font file".to_string();
    // After `MOVEQ #-1,D0; RTS`, the DiskFontHeader: a Node, its file ID
    // (0x0f80), revision, segment and name, then the TextFont.
    if be16(h, 18).ok_or_else(bad)? != 0x0f80 {
        return Err("not an Amiga font file".into());
    }
    let name_end = h[26..58].iter().position(|&b| b == 0).unwrap_or(32);
    let name = String::from_utf8_lossy(&h[26..26 + name_end]).trim().to_string();
    let tf = 58 + 20; // past the TextFont's Message
    let ysize = be16(h, tf).ok_or_else(bad)? as i32;
    let style = *h.get(tf + 2).ok_or_else(bad)?;
    let flags = *h.get(tf + 3).ok_or_else(bad)?;
    let xsize = be16(h, tf + 4).ok_or_else(bad)? as i32;
    let baseline = be16(h, tf + 6).ok_or_else(bad)? as i32;
    let bold_smear = be16(h, tf + 8).ok_or_else(bad)? as i32;
    let lo = *h.get(tf + 12).ok_or_else(bad)?;
    let hi = *h.get(tf + 13).ok_or_else(bad)?;
    let char_data = be32(h, tf + 14).ok_or_else(bad)? as usize;
    let modulo = be16(h, tf + 18).ok_or_else(bad)? as usize;
    let char_loc = be32(h, tf + 20).ok_or_else(bad)? as usize;
    let char_space = be32(h, tf + 24).ok_or_else(bad)? as usize;
    let char_kern = be32(h, tf + 28).ok_or_else(bad)? as usize;
    if hi < lo || ysize <= 0 || ysize > 1024 {
        return Err(bad());
    }

    // A colour font's planes and palette (`ColorTextFont`).
    let mut planes = vec![char_data];
    let mut colors = Vec::new();
    let mut color_range = (0, 1);
    if style & FSF_COLORFONT != 0 {
        let ct = tf + 32;
        let depth = (*h.get(ct + 2).ok_or_else(bad)?).clamp(1, 8) as usize;
        color_range = (*h.get(ct + 4).ok_or_else(bad)?, *h.get(ct + 5).ok_or_else(bad)?);
        let pick = *h.get(ct + 6).ok_or_else(bad)?;
        let on_off = *h.get(ct + 7).ok_or_else(bad)?;
        let cfc = be32(h, ct + 8).ok_or_else(bad)? as usize;
        planes = (0..depth).map(|p| be32(h, ct + 12 + p * 4).map(|v| v as usize)).collect::<Option<_>>().ok_or_else(bad)?;
        // Planes not picked are all on or all off; mark them with MAX.
        for (p, plane) in planes.iter_mut().enumerate() {
            if pick & (1 << p) == 0 {
                *plane = if on_off & (1 << p) != 0 { usize::MAX } else { usize::MAX - 1 };
            }
        }
        if cfc != 0 {
            let count = be16(h, cfc + 2).ok_or_else(bad)? as usize;
            let table = be32(h, cfc + 4).ok_or_else(bad)? as usize;
            for i in 0..count.min(256) {
                let c = be16(h, table + i * 2).ok_or_else(bad)? as u32;
                // 0x0RGB, each four bits.
                let (r, g, b) = ((c >> 8) & 15, (c >> 4) & 15, c & 15);
                colors.push((r * 17) << 16 | (g * 17) << 8 | (b * 17));
            }
        }
        if colors.is_empty() {
            colors = (0..1u32 << depth).map(|i| (i * 255 / ((1 << depth) - 1).max(1)) * 0x010101).collect();
        }
    }

    let n = (hi - lo) as usize + 2; // and the missing character's picture
    let mut glyphs = Vec::with_capacity(n);
    for i in 0..n {
        let off = be16(h, char_loc + i * 4).ok_or_else(bad)? as usize;
        let w = be16(h, char_loc + i * 4 + 2).ok_or_else(bad)? as usize;
        let space = if flags & FPF_PROPORTIONAL != 0 && char_space != 0 {
            be16(h, char_space + i * 2).ok_or_else(bad)? as i16 as i32
        } else {
            xsize
        };
        let kern = if char_kern != 0 { be16(h, char_kern + i * 2).ok_or_else(bad)? as i16 as i32 } else { 0 };
        let mut pixels = vec![0u8; w * ysize as usize];
        for y in 0..ysize as usize {
            for x in 0..w {
                let bit = off + x;
                let mut v = 0u8;
                for (p, &plane) in planes.iter().enumerate() {
                    let on = match plane {
                        usize::MAX => true,
                        m if m == usize::MAX - 1 => false,
                        base => h.get(base + y * modulo + bit / 8).is_some_and(|b| b & (0x80 >> (bit % 8)) != 0),
                    };
                    if on {
                        v |= 1 << p;
                    }
                }
                pixels[y * w + x] = v;
            }
        }
        glyphs.push(BitmapGlyph { w: w as i32, kern, space, pixels });
    }
    Ok(AmigaFont { name, ysize, baseline, xsize, bold_smear, colors, color_range, lo, glyphs })
}
