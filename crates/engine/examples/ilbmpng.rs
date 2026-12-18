//! Writes an IFF picture (or an ANIM's first frame) as a PPM, through the
//! palette conversion: `cargo run -p dpaint-engine --example ilbmpng IN OUT.ppm [nodither]`

use dpaint_engine::{anim, iff};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[1]).unwrap();
    let dither = a.get(3).is_none_or(|s| s != "nodither");
    let i = match iff::read_ilbm_with(&data, dither) {
        Ok(i) => i,
        Err(_) => {
            let an = anim::read_anim_with(&data, dither).unwrap();
            println!("anim frames {}", an.frames.len());
            let mut f = an.first;
            f.bitmap = an.frames[0].clone();
            f
        }
    };
    println!("{}x{} depth {} colors {} masking {} transparent {}", i.bitmap.w, i.bitmap.h, i.depth, i.colors.len(), i.masking, i.transparent);
    let mut out = format!("P6 {} {} 255\n", i.bitmap.w, i.bitmap.h).into_bytes();
    for &p in &i.bitmap.pixels {
        let c = i.colors.get(p as usize).copied().unwrap_or(0);
        out.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    }
    std::fs::write(&a[2], out).unwrap();
}
