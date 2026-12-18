//! The Text tool's fonts: the built-in 8 × 8 font, the system's TrueType
//! and OpenType fonts, and Amiga bitmap fonts (DeluxePaint V's own, and
//! colour fonts such as the Kara fonts) from font folders the user adds
//! (DeluxePaint V's Prefs ▸ Font Dir…).
//!
//! The catalog of fonts is found on a thread of its own at start, so the
//! Choose Font dialog (`fontreq.rs`) opens at once. A chosen font is a
//! `PaintFont`, which makes each character's picture: coverage (0–255) for
//! one-colour fonts, palette indexes for colour fonts. Bold, italic and
//! underline are drawn on when the font has no face of its own for them,
//! as the Amiga's graphics library did (`AskSoftStyle`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dpaint_engine::amigafont::{self, AmigaFont};
use dpaint_engine::palette::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Builtin,
    Vector,
    Amiga,
}

/// One face of a family: a style of a vector font, or a size of an Amiga
/// font.
#[derive(Clone, Debug)]
pub struct Face {
    pub style: String,
    pub bold: bool,
    pub italic: bool,
    pub path: PathBuf,
    pub index: u32,
    /// An Amiga font's size; 0 for the others, which have every size.
    pub size: i32,
    pub color: bool,
}

#[derive(Clone, Debug)]
pub struct Family {
    pub name: String,
    pub kind: Kind,
    pub faces: Vec<Face>,
}

impl Family {
    /// The sizes the dialog offers.
    pub fn sizes(&self) -> Vec<i32> {
        match self.kind {
            Kind::Builtin => vec![8, 16, 24, 32, 48],
            Kind::Vector => vec![8, 10, 12, 14, 16, 18, 20, 24, 28, 32, 36, 48, 64, 72, 96, 128],
            Kind::Amiga => {
                let mut v: Vec<i32> = self.faces.iter().map(|f| f.size).collect();
                v.sort();
                v.dedup();
                v
            }
        }
    }

    /// The vector font's styles, Regular first; one entry for the others.
    pub fn styles(&self) -> Vec<String> {
        if self.kind != Kind::Vector {
            return vec!["Regular".into()];
        }
        let mut v: Vec<&Face> = self.faces.iter().collect();
        v.sort_by_key(|f| (f.bold, f.italic, f.style.len(), f.style.clone()));
        v.into_iter().map(|f| f.style.clone()).collect()
    }
}

/// What the Text tool paints with, as kept between runs.
#[derive(Clone, Debug, PartialEq)]
pub struct FontChoice {
    pub family: String,
    pub kind: Kind,
    /// The face's file (none for the built-in font).
    pub path: PathBuf,
    pub index: u32,
    /// The face's style name (a vector font's), for the dialog.
    pub style: String,
    pub size: i32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// Edges blended into the picture's colours (vector fonts).
    pub smooth: bool,
}

impl Default for FontChoice {
    fn default() -> Self {
        Self {
            family: BUILTIN.into(),
            kind: Kind::Builtin,
            path: PathBuf::new(),
            index: 0,
            style: "Regular".into(),
            size: 16,
            bold: false,
            italic: false,
            underline: false,
            smooth: false,
        }
    }
}

pub const BUILTIN: &str = "DeluxePaint 8 × 8";

impl FontChoice {
    /// A line for the preferences file.
    pub fn to_pref(&self) -> String {
        let kind = match self.kind {
            Kind::Builtin => "builtin",
            Kind::Vector => "vector",
            Kind::Amiga => "amiga",
        };
        format!(
            "{kind}|{}|{}|{}|{}|{}|{}{}{}{}",
            self.family,
            self.path.display(),
            self.index,
            self.style,
            self.size,
            u8::from(self.bold),
            u8::from(self.italic),
            u8::from(self.underline),
            u8::from(self.smooth)
        )
    }

    pub fn from_pref(s: &str) -> Option<FontChoice> {
        let p: Vec<&str> = s.split('|').collect();
        if p.len() != 7 {
            return None;
        }
        let kind = match p[0] {
            "builtin" => Kind::Builtin,
            "vector" => Kind::Vector,
            "amiga" => Kind::Amiga,
            _ => return None,
        };
        let flags: Vec<bool> = p[6].chars().map(|c| c == '1').collect();
        Some(FontChoice {
            family: p[1].into(),
            kind,
            path: PathBuf::from(p[2]),
            index: p[3].parse().ok()?,
            style: p[4].into(),
            size: p[5].parse().ok()?,
            bold: *flags.first()?,
            italic: *flags.get(1)?,
            underline: *flags.get(2)?,
            smooth: *flags.get(3)?,
        })
    }
}

// ---------------------------------------------------------------------
// Finding the fonts
// ---------------------------------------------------------------------

/// The system's font folders.
fn system_folders() -> Vec<PathBuf> {
    let mut v = Vec::new();
    let home = dirs::home_dir();
    if cfg!(target_os = "macos") {
        v.push(PathBuf::from("/System/Library/Fonts"));
        v.push(PathBuf::from("/Library/Fonts"));
        if let Some(h) = &home {
            v.push(h.join("Library/Fonts"));
        }
    } else if cfg!(windows) {
        let windir = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
        v.push(windir.join("Fonts"));
        if let Some(local) = dirs::data_local_dir() {
            v.push(local.join("Microsoft\\Windows\\Fonts"));
        }
    } else {
        v.push(PathBuf::from("/usr/share/fonts"));
        v.push(PathBuf::from("/usr/local/share/fonts"));
        if let Some(d) = dirs::data_dir() {
            v.push(d.join("fonts"));
        }
        if let Some(h) = &home {
            v.push(h.join(".fonts"));
        }
    }
    v
}

/// The catalog, found in the background.
#[derive(Clone, Default)]
pub struct Catalog {
    found: Arc<Mutex<Option<Vec<Family>>>>,
}

impl Catalog {
    /// Starts finding the fonts in the system's folders and `folders`.
    pub fn find(folders: Vec<PathBuf>, system: bool) -> Catalog {
        let c = Catalog::default();
        let found = c.found.clone();
        std::thread::spawn(move || {
            let mut dirs = folders;
            if system {
                dirs.extend(system_folders());
            }
            let families = scan(&dirs);
            *found.lock().unwrap() = Some(families);
        });
        c
    }

    /// The families, once found (the built-in font first).
    pub fn families(&self) -> Option<Vec<Family>> {
        self.found.lock().unwrap().clone()
    }

    /// Waits for the families (the snapshot tool).
    #[allow(dead_code)]
    pub fn wait(&self) -> Vec<Family> {
        loop {
            if let Some(f) = self.families() {
                return f;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

fn scan(dirs: &[PathBuf]) -> Vec<Family> {
    let mut by_name: HashMap<(String, Kind), Family> = HashMap::new();
    let mut add = |name: String, kind: Kind, face: Face| {
        let fam = by_name.entry((name.to_lowercase(), kind)).or_insert_with(|| Family {
            name: name.clone(),
            kind,
            faces: Vec::new(),
        });
        // The same face twice (one font in two folders): keep the first.
        if !fam.faces.iter().any(|f| f.style == face.style && f.size == face.size) {
            fam.faces.push(face);
        }
    };
    let mut files = Vec::new();
    for d in dirs {
        walk(d, 0, &mut files);
    }
    for path in files {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "ttf" | "otf" | "ttc" | "otc" => {
                for (index, family, style) in vector_names(&path) {
                    if family.starts_with('.') || family.is_empty() {
                        continue;
                    }
                    let s = style.to_lowercase();
                    let face = Face {
                        bold: s.contains("bold") || s.contains("black") || s.contains("heavy"),
                        italic: s.contains("italic") || s.contains("oblique"),
                        style,
                        path: path.clone(),
                        index,
                        size: 0,
                        color: false,
                    };
                    add(family, Kind::Vector, face);
                }
            }
            "font" => {
                let Ok(data) = std::fs::read(&path) else { continue };
                let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let dir = path.parent().unwrap_or(Path::new("."));
                for size in amigafont::read_contents(&data) {
                    let Some(file) = find_nocase(dir, &size.path) else { continue };
                    add(
                        nice_name(&name),
                        Kind::Amiga,
                        Face {
                            style: "Regular".into(),
                            bold: false,
                            italic: false,
                            path: file,
                            index: 0,
                            size: size.ysize as i32,
                            color: size.style & 0x40 != 0,
                        },
                    );
                }
            }
            _ => {}
        }
    }
    let mut v: Vec<Family> = by_name.into_values().collect();
    v.sort_by_key(|f| f.name.to_lowercase());
    v.insert(
        0,
        Family {
            name: BUILTIN.into(),
            kind: Kind::Builtin,
            faces: vec![Face {
                style: "Regular".into(),
                bold: false,
                italic: false,
                path: PathBuf::new(),
                index: 0,
                size: 0,
                color: false,
            }],
        },
    );
    v
}

/// An Amiga font's file name as a name: `CHISELSCRIPT` → `Chiselscript`,
/// `dpaint` → `Dpaint`; names already mixed in case stay.
fn nice_name(s: &str) -> String {
    let mixed = s.chars().any(|c| c.is_lowercase()) && s.chars().any(|c| c.is_uppercase());
    if mixed {
        return s.to_string();
    }
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect())
}

fn walk(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    if depth > 6 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, depth + 1, out);
        } else {
            out.push(p);
        }
    }
}

/// `rel` under `dir`, matching each part's case loosely (Amiga names
/// aren't case-sensitive: `ChiselScript/86.8c` is `CHISELSCRIPT/86.8C`).
pub fn find_nocase(dir: &Path, rel: &str) -> Option<PathBuf> {
    let mut at = dir.to_path_buf();
    for part in rel.split('/').filter(|p| !p.is_empty()) {
        let exact = at.join(part);
        if exact.exists() {
            at = exact;
            continue;
        }
        let found = std::fs::read_dir(&at)
            .ok()?
            .flatten()
            .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))?;
        at = found.path();
    }
    at.is_file().then_some(at)
}

fn read_at(f: &mut File, at: u64, n: usize) -> Option<Vec<u8>> {
    let mut b = vec![0u8; n];
    f.seek(SeekFrom::Start(at)).ok()?;
    f.read_exact(&mut b).ok()?;
    Some(b)
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([b[i], b[i + 1]])
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// Each font in a TrueType/OpenType file (several in a collection): its
/// index, family and style names, read from the `name` table alone.
fn vector_names(path: &Path) -> Vec<(u32, String, String)> {
    let Ok(mut f) = File::open(path) else { return Vec::new() };
    let Some(head) = read_at(&mut f, 0, 12) else { return Vec::new() };
    let offsets: Vec<u32> = if &head[0..4] == b"ttcf" {
        let n = u32_at(&head, 8).min(64) as usize;
        let Some(o) = read_at(&mut f, 12, n * 4) else { return Vec::new() };
        (0..n).map(|i| u32_at(&o, i * 4)).collect()
    } else {
        vec![0]
    };
    offsets
        .iter()
        .enumerate()
        .filter_map(|(i, &off)| {
            let (fam, style) = names_at(&mut f, off as u64)?;
            Some((i as u32, fam, style))
        })
        .collect()
}

fn names_at(f: &mut File, off: u64) -> Option<(String, String)> {
    let head = read_at(f, off, 12)?;
    let n = u16_at(&head, 4) as usize;
    let dir = read_at(f, off + 12, n * 16)?;
    let (mut name_at, mut name_len) = (None, 0);
    for i in 0..n {
        if &dir[i * 16..i * 16 + 4] == b"name" {
            name_at = Some(u32_at(&dir, i * 16 + 8) as u64);
            name_len = u32_at(&dir, i * 16 + 12) as usize;
        }
    }
    let t = read_at(f, name_at?, name_len.min(1 << 20))?;
    if t.len() < 6 {
        return None;
    }
    let count = u16_at(&t, 2) as usize;
    let strings = u16_at(&t, 4) as usize;
    // The best string for each name ID: Windows English first.
    let mut best: HashMap<u16, (u8, String)> = HashMap::new();
    for i in 0..count {
        let r = 6 + i * 12;
        if r + 12 > t.len() {
            break;
        }
        let (platform, encoding, lang, id) = (u16_at(&t, r), u16_at(&t, r + 2), u16_at(&t, r + 4), u16_at(&t, r + 6));
        if !matches!(id, 1 | 2 | 16 | 17) {
            continue;
        }
        let (len, at) = (u16_at(&t, r + 8) as usize, strings + u16_at(&t, r + 10) as usize);
        let Some(bytes) = t.get(at..at + len) else { continue };
        let (rank, s) = match (platform, encoding) {
            (3, 1 | 10) | (0, _) => {
                let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                (if lang == 0x409 || platform == 0 { 3 } else { 2 }, String::from_utf16_lossy(&units))
            }
            (1, 0) => (1, bytes.iter().map(|&b| b as char).collect()),
            _ => continue,
        };
        if best.get(&id).is_none_or(|(r, _)| rank > *r) {
            best.insert(id, (rank, s));
        }
    }
    let get = |a: u16, b: u16| best.get(&a).or_else(|| best.get(&b)).map(|(_, s)| s.trim().to_string());
    Some((get(16, 1)?, get(17, 2).unwrap_or_else(|| "Regular".into())))
}

// ---------------------------------------------------------------------
// A chosen font
// ---------------------------------------------------------------------

enum Source {
    Builtin,
    Vector(Box<fontdue::Font>),
    Bitmap(Box<AmigaFont>),
}

/// How a glyph's bytes paint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// Coverage, 0–255, in the foreground colour.
    Coverage,
    /// Palette indexes (0 clear): a colour font.
    Index,
}

/// A character's picture, placed relative to the pen on the baseline.
#[derive(Clone, Debug, Default)]
pub struct Glyph {
    pub left: i32,
    /// Its top row, from the baseline (negative above it).
    pub top: i32,
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
    pub advance: i32,
}

pub struct PaintFont {
    pub choice: FontChoice,
    source: Source,
    /// Drawn on: the face has no bold or italic of its own.
    soft_bold: bool,
    soft_italic: bool,
    cache: RefCell<HashMap<char, Glyph>>,
}

impl PaintFont {
    pub fn builtin() -> PaintFont {
        PaintFont::open(&FontChoice::default()).unwrap()
    }

    /// Opens the face a choice names. `soft_bold` and `soft_italic` come
    /// from the choice: the dialog picks a real face for them where the
    /// family has one, and turns them off then.
    pub fn open(c: &FontChoice) -> Result<PaintFont, String> {
        let source = match c.kind {
            Kind::Builtin => Source::Builtin,
            Kind::Vector => {
                let data = std::fs::read(&c.path).map_err(|e| e.to_string())?;
                let settings = fontdue::FontSettings {
                    collection_index: c.index,
                    scale: (c.size as f32).max(12.0),
                    ..Default::default()
                };
                Source::Vector(Box::new(fontdue::Font::from_bytes(data, settings).map_err(|e| e.to_string())?))
            }
            Kind::Amiga => {
                let data = std::fs::read(&c.path).map_err(|e| e.to_string())?;
                Source::Bitmap(Box::new(amigafont::read_font(&data)?))
            }
        };
        Ok(PaintFont {
            choice: c.clone(),
            source,
            soft_bold: c.bold,
            soft_italic: c.italic,
            cache: RefCell::new(HashMap::new()),
        })
    }

    fn px(&self) -> f32 {
        self.choice.size.max(1) as f32
    }

    fn scale(&self) -> i32 {
        (self.choice.size / 8).max(1)
    }

    pub fn ink(&self) -> Ink {
        match &self.source {
            Source::Bitmap(f) if f.is_color() => Ink::Index,
            _ => Ink::Coverage,
        }
    }

    /// A colour font's palette.
    pub fn colors(&self) -> Option<&[Rgb]> {
        match &self.source {
            Source::Bitmap(f) if f.is_color() => Some(&f.colors),
            _ => None,
        }
    }

    /// Above the baseline.
    pub fn ascent(&self) -> i32 {
        match &self.source {
            Source::Builtin => 6 * self.scale(),
            Source::Vector(f) => f.horizontal_line_metrics(self.px()).map_or(self.choice.size, |m| m.ascent.ceil() as i32),
            Source::Bitmap(f) => f.baseline,
        }
    }

    /// From one line to the next.
    pub fn line_height(&self) -> i32 {
        match &self.source {
            Source::Builtin => 8 * self.scale(),
            Source::Vector(f) => f
                .horizontal_line_metrics(self.px())
                .map_or(self.choice.size * 5 / 4, |m| m.new_line_size.ceil() as i32),
            Source::Bitmap(f) => f.ysize,
        }
    }

    /// A character cell's width: the text cursor's, and the arrow keys'
    /// step (`TxWidth`).
    pub fn cell_width(&self) -> i32 {
        match &self.source {
            Source::Builtin => 8 * self.scale(),
            Source::Vector(f) => f.metrics('n', self.px()).advance_width.round().max(1.0) as i32,
            Source::Bitmap(f) => f.xsize.max(1),
        }
    }

    pub fn kern(&self, a: char, b: char) -> i32 {
        match &self.source {
            Source::Vector(f) => f.horizontal_kern(a, b, self.px()).unwrap_or(0.0).round() as i32,
            _ => 0,
        }
    }

    pub fn glyph(&self, c: char) -> Glyph {
        if let Some(g) = self.cache.borrow().get(&c) {
            return g.clone();
        }
        let g = self.styled(self.plain(c));
        self.cache.borrow_mut().insert(c, g.clone());
        g
    }

    fn plain(&self, c: char) -> Glyph {
        match &self.source {
            Source::Builtin => {
                let s = self.scale();
                let bits = crate::screen::glyph(c);
                let (w, h) = (8 * s, 8 * s);
                let mut px = vec![0u8; (w * h) as usize];
                for (row, b) in bits.iter().enumerate() {
                    for col in 0..8 {
                        if b & (1 << col) != 0 {
                            for dy in 0..s {
                                for dx in 0..s {
                                    px[((row as i32 * s + dy) * w + col * s + dx) as usize] = 255;
                                }
                            }
                        }
                    }
                }
                Glyph { left: 0, top: -6 * s, w, h, px, advance: w }
            }
            Source::Vector(f) => {
                let (m, cov) = f.rasterize(c, self.px());
                Glyph {
                    left: m.xmin,
                    top: -(m.ymin + m.height as i32),
                    w: m.width as i32,
                    h: m.height as i32,
                    px: cov,
                    advance: m.advance_width.round() as i32,
                }
            }
            Source::Bitmap(f) => match f.glyph(c) {
                Some(g) => Glyph {
                    left: g.kern,
                    top: -f.baseline,
                    w: g.w,
                    h: f.ysize,
                    px: if f.is_color() {
                        g.pixels.clone()
                    } else {
                        g.pixels.iter().map(|&p| if p != 0 { 255 } else { 0 }).collect()
                    },
                    advance: g.kern + g.space,
                },
                None => Glyph { advance: f.xsize, ..Glyph::default() },
            },
        }
    }

    /// Bold, italic and underline drawn on.
    fn styled(&self, mut g: Glyph) -> Glyph {
        let vector = matches!(self.source, Source::Vector(_));
        if self.soft_bold && g.w > 0 {
            let smear = match &self.source {
                Source::Bitmap(f) => f.bold_smear.max(1),
                Source::Builtin => self.scale(),
                Source::Vector(_) => (self.choice.size / 14).max(1),
            };
            let w = g.w + smear;
            let mut px = vec![0u8; (w * g.h) as usize];
            for y in 0..g.h {
                for x in 0..g.w {
                    let v = g.px[(y * g.w + x) as usize];
                    for d in 0..=smear {
                        let p = &mut px[(y * w + x + d) as usize];
                        *p = (*p).max(v);
                    }
                }
            }
            g = Glyph { w, px, advance: g.advance + smear, ..g };
        }
        if self.soft_italic && g.w > 0 {
            // Rows above the baseline lean right: one pixel in two for the
            // pixel fonts (as the Amiga leaned them), a 12° slant for the
            // others.
            let shift = |row: i32| {
                let up = -(g.top + row);
                if vector { (up as f32 * 0.21).round() as i32 } else { up.div_euclid(2) }
            };
            let (lo, hi) = (shift(g.h - 1), shift(0));
            let w = g.w + hi - lo;
            let mut px = vec![0u8; (w * g.h) as usize];
            for y in 0..g.h {
                let d = shift(y) - lo;
                for x in 0..g.w {
                    px[(y * w + x + d) as usize] = g.px[(y * g.w + x) as usize];
                }
            }
            g = Glyph { left: g.left + lo, w, px, ..g };
        }
        if self.choice.underline && g.advance > 0 {
            let thick = (self.choice.size / 16).max(1);
            let ink = if self.ink() == Ink::Index { g.px.iter().copied().max().unwrap_or(1).max(1) } else { 255 };
            // The underline runs the advance's width, a pixel under the
            // baseline: grow the picture to hold it.
            let (x0, y0) = (g.left.min(0), g.top.min(1));
            let x1 = (g.left + g.w).max(g.advance);
            let y1 = (g.top + g.h).max(1 + thick);
            let (w, h) = (x1 - x0, y1 - y0);
            let mut px = vec![0u8; (w * h) as usize];
            for y in 0..g.h {
                for x in 0..g.w {
                    px[((y + g.top - y0) * w + x + g.left - x0) as usize] = g.px[(y * g.w + x) as usize];
                }
            }
            for y in 1..1 + thick {
                for x in 0..g.advance {
                    px[((y - y0) * w + x - x0) as usize] = ink;
                }
            }
            g = Glyph { left: x0, top: y0, w, h, px, advance: g.advance };
        }
        g
    }
}
