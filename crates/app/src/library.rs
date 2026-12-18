//! The library: palettes and brushes that come with the program. They are
//! compiled in (see `build.rs`) and unpacked on first use into the user's
//! data folder, `DeluxePaint/` under it, where the user's own go too. File
//! dialogs start in the matching folder.

use std::path::PathBuf;

include!(concat!(env!("OUT_DIR"), "/library_files.rs"));

/// The library folder: ~/.local/share/DeluxePaint on Linux,
/// ~/Library/Application Support/DeluxePaint on a Mac, and
/// %APPDATA%\DeluxePaint on Windows.
pub fn root() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("DeluxePaint"))
}

/// The folder for one kind ("palettes", "brushes"), made if need be and
/// given the files that come with the program. A list in the folder,
/// `.installed`, remembers which were given, so that a newer version adds
/// its new files but one the user deleted or changed is left alone.
pub fn folder(kind: &str) -> Option<PathBuf> {
    let dir = root()?.join(kind);
    std::fs::create_dir_all(&dir).ok()?;
    let list = dir.join(".installed");
    let mut done: Vec<String> = std::fs::read_to_string(&list)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    let before = done.len();
    for (k, name, data) in FILES {
        if *k == kind && !done.iter().any(|d| d == name) {
            let path = dir.join(name);
            if !path.exists() {
                let _ = std::fs::write(path, data);
            }
            done.push(name.to_string());
        }
    }
    if done.len() != before {
        let _ = std::fs::write(&list, done.join("\n") + "\n");
    }
    Some(dir)
}
