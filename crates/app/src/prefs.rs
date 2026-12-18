//! Preferences kept between runs, and File ▸ Open Recent: a plain
//! `key = value` file in the per-user settings folder
//! (`~/.config/DeluxePaint/settings.txt` on Linux, `~/Library/Application
//! Support/DeluxePaint` on a Mac, `%APPDATA%\DeluxePaint` on Windows).

use std::path::{Path, PathBuf};

use crate::dp::Dp;

/// Files File ▸ Open Recent lists.
pub const MAX_RECENT: usize = 10;

#[derive(Clone, Debug, Default)]
pub struct Prefs {
    pub recent: Vec<PathBuf>,
    pub font: Option<String>,
    pub font_dirs: Vec<PathBuf>,
    /// The window's size in logical pixels.
    pub window: Option<(f64, f64)>,
    pub maximized: bool,
    /// File ▸ New…'s last choices (`NewSettings::to_pref`).
    pub new_picture: Option<String>,
    flags: Vec<(String, bool)>,
}

fn file() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("DeluxePaint").join("settings.txt"))
}

impl Prefs {
    pub fn load() -> Prefs {
        let mut p = Prefs::default();
        let Some(text) = file().and_then(|f| std::fs::read_to_string(f).ok()) else {
            return p;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "recent" => p.recent.push(PathBuf::from(v)),
                "font" => p.font = Some(v.to_string()),
                "font_folder" => p.font_dirs.push(PathBuf::from(v)),
                "window" => {
                    if let Some((w, h)) = v.split_once('x')
                        && let (Ok(w), Ok(h)) = (w.trim().parse(), h.trim().parse())
                    {
                        p.window = Some((w, h));
                    }
                }
                "maximized" => p.maximized = v == "true",
                "new_picture" => p.new_picture = Some(v.to_string()),
                _ => p.flags.push((k.to_string(), v == "true")),
            }
        }
        p.recent.truncate(MAX_RECENT);
        p
    }

    fn flag(&self, k: &str) -> Option<bool> {
        self.flags.iter().find(|(n, _)| n == k).map(|(_, v)| *v)
    }

    pub fn save(&self) {
        let Some(f) = file() else { return };
        let mut out = String::from("# DeluxePaint settings\n");
        if let Some((w, h)) = self.window {
            out += &format!("window = {}x{}\n", w.round(), h.round());
        }
        out += &format!("maximized = {}\n", self.maximized);
        if let Some(n) = &self.new_picture {
            out += &format!("new_picture = {n}\n");
        }
        for (k, v) in &self.flags {
            out += &format!("{k} = {v}\n");
        }
        if let Some(f) = &self.font {
            out += &format!("font = {f}\n");
        }
        for d in &self.font_dirs {
            out += &format!("font_folder = {}\n", d.display());
        }
        for r in &self.recent {
            out += &format!("recent = {}\n", r.display());
        }
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(f, out);
    }
}

impl Dp {
    /// The View and File menus' settings, as saved.
    fn pref_flags(&self) -> Vec<(String, bool)> {
        [
            ("dither", self.dither),
            ("handle_at_center", self.mid_handle),
            ("coordinates", self.disp_coords),
            ("fast_feedback", self.fast_fb),
            ("tool_panel", self.cp_showing),
            ("status_bar", self.status_showing),
            ("brush_at_pointer", self.paint_curs_on),
            ("pixel_grid", self.pixel_grid),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }

    /// Takes on saved preferences (at start).
    pub fn apply_prefs(&mut self, p: &Prefs) {
        self.prefs = Some(p.clone());
        let f = |k: &str, d: bool| p.flag(k).unwrap_or(d);
        self.dither = f("dither", self.dither);
        self.mid_handle = f("handle_at_center", self.mid_handle);
        self.disp_coords = f("coordinates", self.disp_coords);
        self.fast_fb = f("fast_feedback", self.fast_fb);
        self.paint_curs_on = f("brush_at_pointer", self.paint_curs_on);
        self.pixel_grid = f("pixel_grid", self.pixel_grid);
        if let Some(s) = p.new_picture.as_deref().and_then(crate::newreq::NewSettings::from_pref) {
            self.new_settings = s;
        }
        if f("tool_panel", self.cp_showing) != self.cp_showing {
            self.tog_both();
        }
        if f("status_bar", self.status_showing) != self.status_showing {
            self.tog_title();
        }
        self.recent = p.recent.clone();
        self.sync_recent();
        self.font_dirs = p.font_dirs.clone();
        if let Some(c) = p.font.as_deref().and_then(crate::fonts::FontChoice::from_pref)
            && let Ok(f) = crate::fonts::PaintFont::open(&c)
        {
            self.font = f;
        }
        self.sync_menus();
    }

    /// Writes the preferences (when the program keeps them: not in the
    /// snapshot tool). `window`: the window's size now, if known.
    pub fn save_prefs(&mut self, window: Option<((f64, f64), bool)>) {
        let flags = self.pref_flags();
        let recent = self.recent.clone();
        let font = Some(self.font.choice.to_pref());
        let font_dirs = self.font_dirs.clone();
        let new_picture = self.new_settings.to_pref();
        let Some(p) = self.prefs.as_mut() else { return };
        p.new_picture = Some(new_picture);
        if let Some((size, max)) = window {
            p.maximized = max;
            if !max {
                p.window = Some(size);
            }
        }
        p.flags = flags;
        p.recent = recent;
        p.font = font;
        p.font_dirs = font_dirs;
        p.save();
    }

    /// A file opened or saved goes to the top of File ▸ Open Recent.
    pub fn note_recent(&mut self, path: &Path) {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.recent.retain(|p| *p != path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
        self.sync_recent();
        self.save_prefs(None);
    }

    /// File ▸ Open Recent ▸ Clear Menu.
    pub fn clear_recent(&mut self) {
        self.recent.clear();
        self.sync_recent();
        self.save_prefs(None);
    }

    fn sync_recent(&mut self) {
        let names: Vec<String> = self
            .recent
            .iter()
            .map(|p| p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()))
            .collect();
        crate::menus::set_recent(&mut self.menus, &names);
    }

    /// Opens a file from File ▸ Open Recent (after asking about unsaved
    /// changes).
    pub fn open_recent(&mut self, i: usize) {
        let Some(p) = self.recent.get(i).cloned() else { return };
        if !p.exists() {
            self.recent.remove(i);
            self.sync_recent();
            self.save_prefs(None);
            self.message(" That file is gone:", &p.display().to_string());
            return;
        }
        self.open_path(&p);
    }

    /// Opens a picture or an animation, by its extension.
    pub fn open_path(&mut self, p: &Path) {
        let anim = p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "anim" | "anbr"));
        if anim {
            crate::files::load_anim(self, p);
        } else {
            crate::files::load_picture(self, p);
        }
    }

    /// A file another program asked to open (a Mac's Finder): it goes to
    /// the top of the recent files and opens from there, after asking
    /// about unsaved changes.
    #[allow(dead_code)]
    pub fn open_from_system(&mut self, p: &Path) {
        let path = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        self.recent.retain(|r| *r != path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
        self.sync_recent();
        self.guarded(crate::confirm::After::OpenRecent(0));
    }
}
