//! Prints an ANIM file's size, depth and frame count (a development aid).
fn main() {
    let path = std::env::args().nth(1).expect("an ANIM file");
    let data = std::fs::read(&path).expect("reading");
    match dpaint_engine::anim::read_anim(&data) {
        Ok(a) => {
            let distinct = a.frames.windows(2).filter(|w| w[0].pixels != w[1].pixels).count();
            println!(
                "{}x{} depth {} colors {} frames {} (changes {}) jiffies {:?}",
                a.first.bitmap.w,
                a.first.bitmap.h,
                a.first.depth,
                a.first.colors.len(),
                a.frames.len(),
                distinct,
                &a.jiffies[..a.jiffies.len().min(5)]
            );
            if let Some(out) = std::env::args().nth(2) {
                // A strip of the first frames as a PPM.
                let n = a.frames.len().min(6) as i32;
                let (w, h) = (a.first.bitmap.w, a.first.bitmap.h);
                let mut ppm = format!("P6 {} {} 255\n", w * n, h).into_bytes();
                for y in 0..h {
                    for f in 0..n as usize {
                        for x in 0..w {
                            let c = a.first.colors.get(a.frames[f].get(x, y) as usize).copied().unwrap_or(0);
                            ppm.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
                        }
                    }
                }
                std::fs::write(out, ppm).unwrap();
            }
        }
        Err(e) => println!("error: {e}"),
    }
}
