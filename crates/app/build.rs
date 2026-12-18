//! Compiles the library (assets/palettes, brushes, animbrushes, patterns,
//! textures) into the
//! program, so that an installed copy can unpack it (`library.rs`), and
//! gives the Windows executable its icon and version: the icon
//! (`src/icon.rs`, the one the window shows) as a .ico with several sizes,
//! embedded as a resource. Embedding needs Windows' resource compiler, so
//! it happens when building on Windows, as releases are; a Windows check
//! from another system skips it.

use std::fmt::Write;
use std::path::Path;

#[path = "src/icon.rs"]
#[allow(dead_code)]
mod icon;
#[path = "../../tools/icon_files.rs"]
#[allow(dead_code)]
mod icon_files;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut out = String::from("pub static FILES: &[(&str, &str, &[u8])] = &[\n");
    for kind in ["palettes", "brushes", "animbrushes", "patterns", "textures"] {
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
    windows_icon();
}

fn windows_icon() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=../../tools/icon_files.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || !cfg!(windows) {
        return;
    }
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("deluxepaint.ico");
    let images: Vec<(u32, Vec<u8>)> =
        [16u32, 32, 48, 64, 128, 256].iter().map(|&s| (s, icon_files::png(s, &icon::rgba(s as usize)))).collect();
    std::fs::write(&out, icon_files::ico(&images)).expect("writing the icon");
    let mut res = winresource::WindowsResource::new();
    res.set_icon(out.to_str().expect("a UTF-8 path"));
    res.set("ProductName", "DeluxePaint");
    res.set("FileDescription", "DeluxePaint");
    res.compile().expect("embedding the icon");
}
