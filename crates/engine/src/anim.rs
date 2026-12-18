//! IFF ANIM files (DeluxePaint III and later): a full ILBM for the first
//! frame, then each frame as a delta. Reads delta methods 0 (a whole
//! BODY) and 5 (byte vertical delta, the one DeluxePaint writes) and
//! writes method 5.
//!
//! Playback is double-buffered: frame n's delta changes frame n − 2. Files
//! end with two extra frames that bring the buffers back to frames 1 and 2
//! for looping; reading drops them and writing adds them.

use crate::bitmap::Bitmap;
use crate::iff::{self, IffError, Ilbm, row_bytes};

/// An animation as read: the first frame's ILBM (size, depth, palette,
/// ranges), every frame, and each frame's time in jiffies (1/60 s).
pub struct Anim {
    pub first: Ilbm,
    pub frames: Vec<Bitmap>,
    pub jiffies: Vec<u32>,
    /// Each frame's palette where the file changes it (a CMAP in the
    /// frame, DeluxePaint V's multiple-palette animations); None keeps
    /// the frame before's. The first frame's is `first.colors`.
    pub cmaps: Vec<Option<Vec<crate::palette::Rgb>>>,
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// A bitmap's bitplanes: depth planes of rows of bytes.
pub fn to_planes(bm: &Bitmap, depth: u8) -> Vec<Vec<u8>> {
    let rb = row_bytes(bm.w);
    (0..depth)
        .map(|p| {
            let mut plane = vec![0u8; rb * bm.h as usize];
            let bit = 1u32 << p;
            for y in 0..bm.h {
                for x in 0..bm.w {
                    if bm.pixels[(y * bm.w + x) as usize] & bit != 0 {
                        plane[y as usize * rb + (x / 8) as usize] |= 0x80 >> (x % 8);
                    }
                }
            }
            plane
        })
        .collect()
}

pub fn from_planes(planes: &[Vec<u8>], w: i32, h: i32) -> Bitmap {
    let rb = row_bytes(w);
    let mut bm = Bitmap::new(w, h, 0);
    for (p, plane) in planes.iter().enumerate() {
        let bit = 1u32 << p;
        for y in 0..h {
            for x in 0..w {
                if plane[y as usize * rb + (x / 8) as usize] & (0x80 >> (x % 8)) != 0 {
                    bm.pixels[(y * w + x) as usize] |= bit;
                }
            }
        }
    }
    bm
}

/// The sub-chunks of a FORM: (id, data).
fn chunks(data: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let len = be32(&data[pos + 4..pos + 8]) as usize;
        let start = pos + 8;
        let end = (start + len).min(data.len());
        out.push((id, &data[start..end]));
        pos = start + len + (len & 1);
    }
    out
}

/// Applies a method 5 delta to bitplanes `rb` bytes wide.
fn apply_op5(planes: &mut [Vec<u8>], rb: usize, h: usize, dlta: &[u8], xor: bool) {
    for (p, plane) in planes.iter_mut().enumerate().take(8) {
        let Some(off) = dlta.get(p * 4..p * 4 + 4).map(be32) else {
            return;
        };
        if off == 0 {
            continue;
        }
        let mut pos = off as usize;
        let byte = |pos: &mut usize| {
            let b = dlta.get(*pos).copied();
            *pos += 1;
            b
        };
        for col in 0..rb {
            let Some(nops) = byte(&mut pos) else { return };
            let mut row = 0usize;
            for _ in 0..nops {
                let Some(op) = byte(&mut pos) else { return };
                let mut put = |row: &mut usize, v: u8| {
                    if *row < h {
                        let i = *row * rb + col;
                        plane[i] = if xor { plane[i] ^ v } else { v };
                    }
                    *row += 1;
                };
                if op == 0 {
                    let (Some(n), Some(v)) = (byte(&mut pos), byte(&mut pos)) else {
                        return;
                    };
                    for _ in 0..n {
                        put(&mut row, v);
                    }
                } else if op & 0x80 != 0 {
                    // Literal bytes.
                    for _ in 0..op & 0x7f {
                        let Some(v) = byte(&mut pos) else { return };
                        put(&mut row, v);
                    }
                } else {
                    // Rows left as they are.
                    row += op as usize;
                }
            }
        }
    }
}

/// Reads an ANIM file's bytes, as palette pictures (`iff::read_ilbm`):
/// HAM animations are converted to one best palette of 256 colors.
pub fn read_anim(data: &[u8]) -> Result<Anim, IffError> {
    read_anim_with(data, true)
}

/// `read_anim`, choosing whether HAM frames are dithered.
pub fn read_anim_with(data: &[u8], dither: bool) -> Result<Anim, IffError> {
    read_anim_full(data, dither).map(|(a, _)| a)
}

/// Frames in true color (0xRRGGBB, with `iff::OPAQUE` set on the pixels
/// that aren't clear).
pub type FullFrames = Vec<Vec<u32>>;

/// `read_anim_with`, and for a HAM animation its frames' true colors too.
pub fn read_anim_full(data: &[u8], dither: bool) -> Result<(Anim, Option<FullFrames>), IffError> {
    let mut a = read_anim_raw(data)?;
    let mut full = None;
    if iff::is_ham(&a.first) {
        let keyed: Vec<Vec<u32>> = a.frames.iter().map(|f| iff::ham_keyed(&a.first, f)).collect();
        let (first, frames) = iff::indexed(a.first, &keyed, dither);
        a.first = first;
        a.frames = frames;
        full = Some(keyed);
    } else if iff::is_ehb(&a.first) {
        a.first = iff::finish(a.first, dither);
    }
    Ok((a, full))
}

/// Reads an ANIM file's bytes: plane values, HAM not applied.
pub fn read_anim_raw(data: &[u8]) -> Result<Anim, IffError> {
    if data.len() < 12 || &data[0..4] != b"FORM" || &data[8..12] != b"ANIM" {
        return Err(IffError::NotIlbm);
    }
    let end = (8 + be32(&data[4..8]) as usize).min(data.len());
    let forms: Vec<&[u8]> = chunks(&data[12..end])
        .into_iter()
        .filter(|(id, body)| *id == b"FORM" && body.len() >= 4 && &body[0..4] == b"ILBM")
        .map(|(_, body)| body)
        .collect();
    let Some(first_form) = forms.first() else {
        return Err(IffError::Truncated);
    };
    // The first frame is a whole ILBM.
    let mut whole = Vec::with_capacity(first_form.len() + 8);
    whole.extend_from_slice(b"FORM");
    whole.extend_from_slice(&(first_form.len() as u32).to_be_bytes());
    whole.extend_from_slice(first_form);
    let first = iff::read_ilbm_raw(&whole)?;
    let (w, h) = (first.bitmap.w, first.bitmap.h);
    let depth = first.depth.max(1);
    let rb = row_bytes(w);
    let start = to_planes(&first.bitmap, depth);
    let mut bufs = [start.clone(), start];
    let mut frames = vec![first.bitmap.clone()];
    let mut jiffies = vec![first_reltime(first_form)];
    let mut cmaps = vec![None];
    for (n, form) in forms.iter().enumerate().skip(1) {
        let mut anhd: Option<&[u8]> = None;
        let mut dlta: Option<&[u8]> = None;
        let mut body: Option<&[u8]> = None;
        let mut cmap = None;
        for (id, c) in chunks(&form[4..]) {
            match id {
                b"CMAP" => {
                    cmap = Some(
                        c.as_chunks::<3>().0.iter()
                            .map(|p| (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32)
                            .collect(),
                    )
                }
                b"ANHD" => anhd = Some(c),
                b"DLTA" => dlta = Some(c),
                b"BODY" => body = Some(c),
                _ => {}
            }
        }
        let Some(a) = anhd.filter(|a| a.len() >= 24) else {
            return Err(IffError::Truncated);
        };
        let op = a[0];
        let reltime = be32(&a[14..18]);
        let interleave = a[18];
        // The delta changes the frame two back, or with interleave 1 the
        // last one.
        let target = n % 2;
        if interleave == 1 {
            bufs[target] = bufs[(n + 1) % 2].clone();
        }
        match op {
            5 => {
                let bits = be32(&a[20..24]);
                if let Some(d) = dlta {
                    apply_op5(&mut bufs[target], rb, h as usize, d, bits & 2 != 0);
                }
            }
            0 if body.is_some() => {
                // A whole picture, read with the first frame's header.
                if let Ok(i) = iff::read_ilbm_raw(&with_bmhd(form, first_form)) {
                    bufs[target] = to_planes(&i.bitmap, depth);
                }
            }
            0 => {}
            _ => return Err(IffError::Unsupported("ANIM delta method")),
        }
        frames.push(from_planes(&bufs[target], w, h));
        jiffies.push(reltime);
        cmaps.push(cmap);
    }
    // DeluxePaint's DPAN chunk gives the frame count: the looping frames
    // after it go. Without one, two final frames repeating the first two
    // are taken for them.
    let n = frames.len();
    let dpan = chunks(&first_form[4..])
        .into_iter()
        .find(|(id, c)| *id == b"DPAN" && c.len() >= 4)
        .map(|(_, c)| u16::from_be_bytes([c[2], c[3]]) as usize);
    if let Some(count) = dpan.filter(|&c| c >= 1 && c < n) {
        frames.truncate(count);
        jiffies.truncate(count);
        cmaps.truncate(count);
    } else if n >= 4 && frames[n - 2].pixels == frames[0].pixels && frames[n - 1].pixels == frames[1].pixels {
        frames.truncate(n - 2);
        jiffies.truncate(n - 2);
        cmaps.truncate(n - 2);
    }
    Ok(Anim {
        first,
        frames,
        jiffies,
        cmaps,
    })
}

fn first_reltime(form: &[u8]) -> u32 {
    chunks(&form[4..])
        .into_iter()
        .find(|(id, c)| *id == b"ANHD" && c.len() >= 18)
        .map_or(0, |(_, c)| be32(&c[14..18]))
}

/// A frame's ILBM FORM with the first frame's BMHD added when it lacks one.
fn with_bmhd(form: &[u8], first: &[u8]) -> Vec<u8> {
    let has = chunks(&form[4..]).iter().any(|(id, _)| *id == b"BMHD");
    let mut inner = b"ILBM".to_vec();
    if !has
        && let Some((_, bmhd)) = chunks(&first[4..]).into_iter().find(|(id, _)| *id == b"BMHD") {
            push_chunk(&mut inner, b"BMHD", bmhd);
        }
    inner.extend_from_slice(&form[4..]);
    let mut out = b"FORM".to_vec();
    out.extend_from_slice(&(inner.len() as u32).to_be_bytes());
    out.extend_from_slice(&inner);
    out
}

fn push_chunk(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(data);
    if data.len() & 1 == 1 {
        out.push(0);
    }
}

/// The method 5 ops for one column: old to new.
fn encode_column(old: &[u8], new: &[u8], out: &mut Vec<u8>) {
    let h = new.len();
    let mut ops: Vec<u8> = Vec::new();
    let mut count = 0usize;
    let mut i = 0;
    while i < h {
        if old[i] == new[i] {
            // Skip unchanged rows.
            let mut n = 0;
            while i < h && old[i] == new[i] && n < 127 {
                i += 1;
                n += 1;
            }
            // A skip at the very end is not needed.
            if i < h {
                ops.push(n as u8);
                count += 1;
            }
            continue;
        }
        // Changed rows: a run of one value, or literal bytes.
        let v = new[i];
        let mut run = 1;
        while i + run < h && new[i + run] == v && run < 255 {
            run += 1;
        }
        if run >= 3 {
            ops.extend_from_slice(&[0, run as u8, v]);
            count += 1;
            i += run;
            continue;
        }
        let s = i;
        while i < h && i - s < 127 && old[i] != new[i] {
            // Stop before a run worth its own op.
            if i > s && i + 2 < h && new[i] == new[i + 1] && new[i] == new[i + 2] {
                break;
            }
            i += 1;
        }
        ops.push(0x80 | (i - s) as u8);
        ops.extend_from_slice(&new[s..i]);
        count += 1;
    }
    if count > 255 {
        // Too many ops: the whole column as literal runs.
        ops.clear();
        count = 0;
        for c in new.chunks(127) {
            ops.push(0x80 | c.len() as u8);
            ops.extend_from_slice(c);
            count += 1;
        }
    }
    out.push(count as u8);
    out.extend_from_slice(&ops);
}

/// A method 5 DLTA chunk: old planes to new.
fn encode_op5(old: &[Vec<u8>], new: &[Vec<u8>], rb: usize, h: usize) -> Vec<u8> {
    let mut data = vec![0u8; 64];
    let mut col_old = vec![0u8; h];
    let mut col_new = vec![0u8; h];
    for p in 0..new.len().min(8) {
        if old[p] == new[p] {
            continue;
        }
        let off = data.len() as u32;
        data[p * 4..p * 4 + 4].copy_from_slice(&off.to_be_bytes());
        for col in 0..rb {
            for y in 0..h {
                col_old[y] = old[p][y * rb + col];
                col_new[y] = new[p][y * rb + col];
            }
            encode_column(&col_old, &col_new, &mut data);
        }
    }
    data
}

fn anhd(op: u8, w: i32, h: i32, reltime: u32) -> Vec<u8> {
    let mut a = vec![op, 0];
    a.extend_from_slice(&(w as u16).to_be_bytes());
    a.extend_from_slice(&(h as u16).to_be_bytes());
    a.extend_from_slice(&0u16.to_be_bytes());
    a.extend_from_slice(&0u16.to_be_bytes());
    a.extend_from_slice(&0u32.to_be_bytes()); // abstime
    a.extend_from_slice(&reltime.to_be_bytes());
    a.push(0); // interleave: two frames back
    a.push(0);
    a.extend_from_slice(&0u32.to_be_bytes()); // bits
    a.extend_from_slice(&[0u8; 16]);
    a
}

/// Writes an ANIM: `first` gives size, depth, palette and ranges (its
/// bitmap is ignored); `frames` are the pictures, each shown for
/// `jiffies` (1/60 s).
pub fn write_anim(first: &Ilbm, frames: &[Bitmap], jiffies: u32) -> Vec<u8> {
    write_anim_palettes(first, frames, jiffies, None)
}

/// `write_anim` with each frame's own palette (`pals`, one per frame;
/// the first frame's goes in its ILBM): a frame whose palette differs
/// from the one before gets a CMAP.
pub fn write_anim_palettes(
    first: &Ilbm,
    frames: &[Bitmap],
    jiffies: u32,
    pals: Option<&[Vec<crate::palette::Rgb>]>,
) -> Vec<u8> {
    let depth = first.depth.max(1);
    let mut f0 = Ilbm {
        bitmap: frames[0].clone(),
        ..first.clone()
    };
    if let Some(p) = pals.and_then(|p| p.first()) {
        f0.colors = p.clone();
    }
    let mut form = b"ANIM".to_vec();
    // The first frame: an ILBM, with an ANHD giving its time.
    let ilbm = iff::write_ilbm(&f0);
    let mut inner = ilbm[8..].to_vec();
    // DPAN: version, frame count, flags.
    let mut dpan = vec![0, 4];
    dpan.extend_from_slice(&(frames.len() as u16).to_be_bytes());
    dpan.extend_from_slice(&0u32.to_be_bytes());
    push_chunk(&mut inner, b"DPAN", &dpan);
    push_chunk(&mut inner, b"ANHD", &anhd(0, f0.bitmap.w, f0.bitmap.h, jiffies));
    push_chunk(&mut form, b"FORM", &inner);
    let n = frames.len();
    if n > 1 {
        let (w, h) = (frames[0].w, frames[0].h);
        let rb = row_bytes(w);
        let p0 = to_planes(&frames[0], depth);
        let mut bufs = [p0.clone(), p0];
        // Frames 1 to n − 1, then the first two again for looping.
        for i in 1..n + 2 {
            let target = to_planes(&frames[i % n], depth);
            let b = i % 2;
            let dlta = encode_op5(&bufs[b], &target, rb, h as usize);
            let mut inner = b"ILBM".to_vec();
            push_chunk(&mut inner, b"ANHD", &anhd(5, w, h, jiffies));
            if let Some(p) = pals
                && p.len() == n
                && p[i % n] != p[(i - 1) % n]
            {
                let cmap: Vec<u8> = p[i % n]
                    .iter()
                    .take(1 << depth)
                    .flat_map(|&c| [(c >> 16) as u8, (c >> 8) as u8, c as u8])
                    .collect();
                push_chunk(&mut inner, b"CMAP", &cmap);
            }
            push_chunk(&mut inner, b"DLTA", &dlta);
            push_chunk(&mut form, b"FORM", &inner);
            bufs[b] = target;
        }
    }
    let mut out = b"FORM".to_vec();
    out.extend_from_slice(&(form.len() as u32).to_be_bytes());
    out.extend_from_slice(&form);
    out
}
