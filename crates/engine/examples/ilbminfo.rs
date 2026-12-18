//! Describes IFF ILBM files: `cargo run -p dpaint-engine --example ilbminfo FILE...`

use dpaint_engine::iff;

fn main() {
    for path in std::env::args().skip(1) {
        let data = match std::fs::read(&path) {
            Ok(d) => d,
            Err(e) => {
                println!("{path}: {e}");
                continue;
            }
        };
        match iff::read_ilbm(&data) {
            Ok(i) => {
                let used = i.bitmap.pixels.iter().filter(|&&p| p != 0).count();
                println!(
                    "{path}: {}x{} depth {} masking {} transparent {} colors {} ranges {} camg {:?} nonzero {used}",
                    i.bitmap.w,
                    i.bitmap.h,
                    i.depth,
                    i.masking,
                    i.transparent,
                    i.colors.len(),
                    i.ranges.len(),
                    i.camg
                );
            }
            Err(e) => println!("{path}: ERROR {e}"),
        }
    }
}
