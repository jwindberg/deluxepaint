//! Compiles the library (assets/palettes, assets/brushes) into the
//! program, so that an installed copy can unpack it (`library.rs`).

use std::fmt::Write;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut out = String::from("pub static FILES: &[(&str, &str, &[u8])] = &[\n");
    for kind in ["palettes", "brushes", "animbrushes"] {
        let dir = root.join(kind);
        println!("cargo:rerun-if-changed={}", dir.display());
        let mut names: Vec<_> = std::fs::read_dir(&dir)
            .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect())
            .unwrap_or_default();
        names.sort();
        for p in names {
            let name = p.file_name().unwrap().to_string_lossy();
            let abs = p.canonicalize().unwrap();
            writeln!(out, "    ({kind:?}, {name:?}, include_bytes!({:?})),", abs.display().to_string()).unwrap();
        }
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("library_files.rs");
    std::fs::write(dest, out).unwrap();
}
