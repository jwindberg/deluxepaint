//! The menu bar: DeluxePaint's commands (MENU.C) in a conventional desktop
//! menu bar, with File and Edit menus, shortcuts in a right-hand column,
//! separators, check marks and cascading submenus.

use dpaint_engine::Rect;

use crate::screen::{ACCENT, ACCENT_TEXT, BAR, BORDER, DISABLED, HOVER, Screen, TEXT, WHITE};
use crate::text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    // File
    New(usize),
    Load,
    Save,
    SaveAs,
    Dither,
    Quit,
    Depth(u32),
    /// Picture ▸ Mode: false for indexed, true for RGB.
    PicMode(bool),
    /// File ▸ New ▸ Indexed / RGB: the kind of picture New makes.
    NewMode(bool),
    FillType,
    PaintCursor,
    Magnifier,
    ZoomIn,
    ZoomOut,
    ZoomActual,
    ZoomFit,
    PixelGrid,
    // Effect
    StencilMake,
    StencilRemake,
    StencilPaint,
    StencilReverse,
    StencilOn,
    StencilShow,
    StencilFree,
    BgFix,
    BgFree,
    BgLockFg,
    AntiAlias(u8),
    ProcessOn,
    Process(u8),
    PageSetup,
    TranslucencyOn,
    TextureOn,
    /// Effect ▸ Media: None (None) or one of `Media::ALL`.
    Media(Option<usize>),
    TextureLoad,
    TextureInvert,
    TextureFree,
    TranslucencySettings,
    PerspDo,
    PerspFill,
    PerspReset,
    PerspCenter,
    PerspSettings,
    CanvasSize,
    ScalePicture,
    AnimLoad,
    AnimSave,
    Move,
    CameraMove,
    LoadSpare,
    LoadPalette,
    SavePalette,
    FrameCount,
    AddFrames,
    CopyFrames,
    DeleteFrames,
    FrameRate,
    AnimPanel,
    PrevFrame,
    NextFrame,
    GoTo,
    RepeatGoTo,
    Play,
    PlayOnce,
    PingPong,
    PlayRange,
    AnimBrushLoad,
    AnimBrushSave,
    AnimBrushPickup,
    AnimBrushSettings,
    AnimBrushUse,
    AnimBrushFree,
    BrushToSpare,
    FramePalette,
    FramePaletteInfo,
    SwapSpareBrush,
    MorphToSpare,
    LightTableOn,
    LightTableMerge,
    LightTableDim,
    LightTableLayer(u8),
    LightTableSettings,
    PrevRange,
    NextRange,
    // Edit
    Undo,
    Redo,
    Copy,
    Print,
    About,
    OpenRecent(usize),
    ClearRecent,
    Paste,
    Clear,
    // Picture
    SymCenter,
    Palette,
    UseBrushPalette,
    RestorePalette,
    DefaultPalette,
    Cycle,
    SpareSwap,
    PicToSpare,
    MergeFront,
    MergeBack,
    // Brush
    BrushLoad,
    BrushSave,
    Stretch,
    Halve,
    Double,
    DoubleH,
    DoubleV,
    FlipH,
    FlipV,
    Rot90,
    RotAny,
    Shear,
    BgToFg,
    Remap,
    BendH,
    BendV,
    // Mode
    Mode(usize),
    // Font
    ChooseFont,
    FontBold,
    FontItalic,
    FontUnderline,
    FontSmooth,
    AddFontFolder,
    ForgetFontFolders,
    // Prefs
    PrefHandle,
    PrefCoords,
    PrefFastFeedback,
    TogglePanel,
    ToggleStatus,
}

pub struct Item {
    pub label: String,
    pub key: &'static str,
    pub cmd: Option<Cmd>,
    pub sub: Vec<Item>,
    pub checked: bool,
    pub enabled: bool,
    /// A separator line above this item.
    pub sep: bool,
}

fn it(label: &str, key: &'static str, cmd: Cmd) -> Item {
    Item {
        label: label.into(),
        key,
        cmd: Some(cmd),
        sub: Vec::new(),
        checked: false,
        enabled: true,
        sep: false,
    }
}

fn sub(label: &str, sub: Vec<Item>) -> Item {
    Item {
        label: label.into(),
        key: "",
        cmd: None,
        sub,
        checked: false,
        enabled: true,
        sep: false,
    }
}

fn sep(mut i: Item) -> Item {
    i.sep = true;
    i
}

pub struct Menu {
    pub title: &'static str,
    pub items: Vec<Item>,
}

/// Picture sizes File > New offers; the last means the window's size.
pub const NEW_SIZES: [(i32, i32); 7] = [
    (320, 200),
    (640, 480),
    (800, 600),
    (1024, 768),
    (1280, 720),
    (1920, 1080),
    (0, 0),
];

pub fn build() -> Vec<Menu> {
    let new_items = NEW_SIZES
        .iter()
        .enumerate()
        .map(|(i, &(w, h))| {
            let label = match (w, h) {
                (0, 0) => "Fit Window".to_string(),
                (320, 200) => "320 × 200 (Amiga)".to_string(),
                _ => format!("{w} × {h}"),
            };
            let mut item = it(&label, "", Cmd::New(i));
            item.sep = w == 0;
            item
        })
        .chain([sep(it("Indexed", "", Cmd::NewMode(false))), it("RGB", "", Cmd::NewMode(true))])
        .collect();
    vec![
        Menu {
            title: "File",
            items: vec![
                sub("New", new_items),
                it("Open…", "Ctrl+O", Cmd::Load),
                sub("Open Recent", recent_items(&[])),
                sep(it("Save", "Ctrl+S", Cmd::Save)),
                it("Save As…", "Ctrl+Shift+S", Cmd::SaveAs),
            ]
            .into_iter()
            // Macs have Page Setup; elsewhere the print dialog sets the page.
            .chain(cfg!(target_os = "macos").then(|| sep(it("Page Setup…", "Ctrl+Shift+P", Cmd::PageSetup))))
            .chain([
                if cfg!(target_os = "macos") {
                    it("Print…", "Ctrl+P", Cmd::Print)
                } else {
                    sep(it("Print…", "Ctrl+P", Cmd::Print))
                },
                sep(it("Dither Full-Color Pictures", "", Cmd::Dither)),
                sep(it("Quit", "Ctrl+Q", Cmd::Quit)),
            ])
            .collect(),
        },
        Menu {
            title: "Edit",
            items: vec![
                it("Undo", "Ctrl+Z", Cmd::Undo),
                it("Redo", "Ctrl+Shift+Z", Cmd::Redo),
                sep(it("Copy", "Ctrl+C", Cmd::Copy)),
                it("Paste as Brush", "Ctrl+V", Cmd::Paste),
                sep(it("Clear Picture", "K", Cmd::Clear)),
            ],
        },
        Menu {
            title: "Picture",
            items: vec![
                it("Canvas Size…", "", Cmd::CanvasSize),
                it("Scale Picture…", "", Cmd::ScalePicture),
                sep(it("Color Mixer", "P", Cmd::Palette)),
                it("Previous Range", "Alt+[", Cmd::PrevRange),
                it("Next Range", "Alt+]", Cmd::NextRange),
                sub(
                    "Colors",
                    (1..=8)
                        .map(|d| it(&format!("{}", 1 << d), "", Cmd::Depth(d)))
                        .collect(),
                ),
                sub(
                    "Mode",
                    vec![
                        it("Indexed", "", Cmd::PicMode(false)),
                        it("RGB", "", Cmd::PicMode(true)),
                    ],
                ),
                sub(
                    "Color Control",
                    vec![
                        it("Open Palette…", "", Cmd::LoadPalette),
                        it("Save Palette…", "", Cmd::SavePalette),
                        sep(it("Use Brush Palette", "", Cmd::UseBrushPalette)),
                        it("Restore Palette", "", Cmd::RestorePalette),
                        it("Default Palette", "", Cmd::DefaultPalette),
                        sep(it("Color Cycling", "Tab", Cmd::Cycle)),
                    ],
                ),
                sub(
                    "Spare Page",
                    vec![
                        it("Swap", "J", Cmd::SpareSwap),
                        it("Copy Picture to Spare", "", Cmd::PicToSpare),
                        it("Open into Spare…", "", Cmd::LoadSpare),
                        sep(it("Merge in Front", "", Cmd::MergeFront)),
                        it("Merge in Back", "", Cmd::MergeBack),
                    ],
                ),
                sep(it("Symmetry Center", "", Cmd::SymCenter)),
            ],
        },
        Menu {
            title: "Brush",
            items: vec![
                it("Open Brush…", "", Cmd::BrushLoad),
                it("Save Brush As…", "", Cmd::BrushSave),
                sep(sub(
                    "Size",
                    vec![
                        it("Stretch", "Shift+Z", Cmd::Stretch),
                        it("Halve", "H", Cmd::Halve),
                        it("Double", "Shift+H", Cmd::Double),
                        it("Double Horizontally", "", Cmd::DoubleH),
                        it("Double Vertically", "", Cmd::DoubleV),
                    ],
                )),
                sub(
                    "Flip",
                    vec![
                        it("Horizontal", "X", Cmd::FlipH),
                        it("Vertical", "Y", Cmd::FlipV),
                    ],
                ),
                sub(
                    "Rotate",
                    vec![
                        it("90°", "Z", Cmd::Rot90),
                        it("Any Angle", "", Cmd::RotAny),
                        it("Shear", "", Cmd::Shear),
                    ],
                ),
                sub(
                    "Bend",
                    vec![
                        it("Horizontal", "", Cmd::BendH),
                        it("Vertical", "", Cmd::BendV),
                    ],
                ),
                sub(
                    "Spare",
                    vec![
                        it("Brush → Spare", "Alt+N", Cmd::BrushToSpare),
                        it("Brush ⇄ Spare", "Alt+B", Cmd::SwapSpareBrush),
                        it("Morph → Spare…", "Alt+M", Cmd::MorphToSpare),
                    ],
                ),
                sub(
                    "Change Color",
                    vec![
                        it("Background → Foreground", "", Cmd::BgToFg),
                        it("Remap to Palette", "", Cmd::Remap),
                    ],
                ),
            ],
        },
        Menu {
            title: "Mode",
            items: vec![
                it("Matte", "F1", Cmd::Mode(0)),
                it("Color", "F2", Cmd::Mode(1)),
                it("Replace", "F3", Cmd::Mode(2)),
                it("Smear", "F4", Cmd::Mode(3)),
                it("Shade", "F5", Cmd::Mode(4)),
                it("Blend", "F6", Cmd::Mode(5)),
                it("Cycle", "F7", Cmd::Mode(6)),
                it("Smooth", "F8", Cmd::Mode(7)),
                it("Mix", "", Cmd::Mode(8)),
                it("Rubthru", "", Cmd::Mode(9)),
                sep(it("Fill Type…", "Shift+F", Cmd::FillType)),
            ],
        },
        Menu {
            title: "Effect",
            items: vec![
                sub(
                    "Stencil",
                    vec![
                        it("Make…", "`", Cmd::StencilMake),
                        it("Remake", "", Cmd::StencilRemake),
                        it("Paint", "", Cmd::StencilPaint),
                        it("Reverse", "", Cmd::StencilReverse),
                        sep(it("On", "'", Cmd::StencilOn)),
                        it("Show", "", Cmd::StencilShow),
                        sep(it("Free", "", Cmd::StencilFree)),
                    ],
                ),
                sub(
                    "Background",
                    vec![
                        it("Fix", "", Cmd::BgFix),
                        it("Free", "", Cmd::BgFree),
                        it("Lock FG", "", Cmd::BgLockFg),
                    ],
                ),
                sub(
                    "Anti-alias",
                    vec![
                        it("None", "", Cmd::AntiAlias(0)),
                        it("Low", "", Cmd::AntiAlias(1)),
                        it("High", "", Cmd::AntiAlias(2)),
                    ],
                ),
                sub(
                    "Process",
                    vec![
                        it("On", "Alt+P", Cmd::ProcessOn),
                        sep(it("Tint", "", Cmd::Process(0))),
                        it("Hue", "", Cmd::Process(1)),
                        it("Value", "", Cmd::Process(2)),
                    ],
                ),
                sub(
                    "Translucency",
                    vec![
                        it("On", "Alt+T", Cmd::TranslucencyOn),
                        it("Settings…", "Ctrl+T", Cmd::TranslucencySettings),
                    ],
                ),
                sub(
                    "Media",
                    vec![
                        it("None", "", Cmd::Media(None)),
                        sep(it("Chalk", "", Cmd::Media(Some(0)))),
                        it("Felt Tip", "", Cmd::Media(Some(1))),
                        it("Oil", "", Cmd::Media(Some(2))),
                        it("Watercolour", "", Cmd::Media(Some(3))),
                    ],
                ),
                sub(
                    "Texture",
                    vec![
                        it("On", "", Cmd::TextureOn),
                        it("Load…", "", Cmd::TextureLoad),
                        it("Invert", "", Cmd::TextureInvert),
                        it("Free", "", Cmd::TextureFree),
                    ],
                ),
                sub(
                    "Perspective",
                    vec![
                        it("Do", "Keypad Enter", Cmd::PerspDo),
                        it("Fill Screen", "Keypad −", Cmd::PerspFill),
                        it("Reset", "Keypad 0", Cmd::PerspReset),
                        it("Center", "Keypad .", Cmd::PerspCenter),
                        sep(it("Settings…", "", Cmd::PerspSettings)),
                    ],
                ),
                sub(
                    "LightTable",
                    vec![
                        it("On", "L", Cmd::LightTableOn),
                        it("Merge", "", Cmd::LightTableMerge),
                        it("Dim", "Alt+L", Cmd::LightTableDim),
                        sep(it("Layer 1", "Ctrl+1", Cmd::LightTableLayer(0))),
                        it("Layer 2", "Ctrl+2", Cmd::LightTableLayer(1)),
                        it("Layer 3", "Ctrl+3", Cmd::LightTableLayer(2)),
                        it("Layer 4", "Ctrl+4", Cmd::LightTableLayer(3)),
                        sep(it("Settings…", "", Cmd::LightTableSettings)),
                    ],
                ),
            ],
        },
        Menu {
            title: "Anim",
            items: vec![
                it("Open…", "", Cmd::AnimLoad),
                it("Save…", "", Cmd::AnimSave),
                sep(it("Move…", "Shift+M", Cmd::Move)),
                it("Camera Move…", "Shift+N", Cmd::CameraMove),
                sep(sub(
                    "Frames",
                    vec![
                        it("Set Count…", "", Cmd::FrameCount),
                        it("Add…", "Alt+=", Cmd::AddFrames),
                        it("Copy…", "", Cmd::CopyFrames),
                        it("Delete…", "", Cmd::DeleteFrames),
                        sep(it("Frame Rate…", "", Cmd::FrameRate)),
                        sep(it("Set Frame Palette…", "", Cmd::FramePalette)),
                        it("Frame Palette Info…", "", Cmd::FramePaletteInfo),
                    ],
                )),
                sub(
                    "Control",
                    vec![
                        it("Panel", "Alt+A", Cmd::AnimPanel),
                        sep(it("Previous", "1", Cmd::PrevFrame)),
                        it("Next", "2", Cmd::NextFrame),
                        it("Go to…", "3", Cmd::GoTo),
                        it("Repeat Go to", "Shift+3", Cmd::RepeatGoTo),
                        sep(it("Play", "4", Cmd::Play)),
                        it("Play Once", "5", Cmd::PlayOnce),
                        it("Ping-Pong", "6", Cmd::PingPong),
                        it("Play Range…", "", Cmd::PlayRange),
                    ],
                ),
                sub(
                    "AnimBrush",
                    vec![
                        it("Open…", "", Cmd::AnimBrushLoad),
                        it("Save…", "", Cmd::AnimBrushSave),
                        sep(it("Pick Up…", "", Cmd::AnimBrushPickup)),
                        it("Settings…", "", Cmd::AnimBrushSettings),
                        it("Use", "", Cmd::AnimBrushUse),
                        it("Free", "", Cmd::AnimBrushFree),
                    ],
                ),
            ],
        },
        Menu {
            title: "Font",
            items: vec![
                it("Choose Font…", "Ctrl+Shift+T", Cmd::ChooseFont),
                sep(it("Bold", "Ctrl+B", Cmd::FontBold)),
                it("Italic", "Ctrl+I", Cmd::FontItalic),
                it("Underline", "Ctrl+U", Cmd::FontUnderline),
                it("Smooth Edges", "", Cmd::FontSmooth),
                sep(it("Add Font Folder…", "", Cmd::AddFontFolder)),
                it("Forget Font Folders", "", Cmd::ForgetFontFolders),
            ],
        },
        Menu {
            title: "View",
            items: vec![
                it("Zoom In", "Ctrl+=", Cmd::ZoomIn),
                it("Zoom Out", "Ctrl+−", Cmd::ZoomOut),
                it("Actual Size", "Ctrl+0", Cmd::ZoomActual),
                it("Fit in Window", "", Cmd::ZoomFit),
                it("Pixel Grid", "", Cmd::PixelGrid),
                sep(it("Magnifier", "M", Cmd::Magnifier)),
                sep(it("Tool Panel", "F10", Cmd::TogglePanel)),
                it("Status Bar", "F9", Cmd::ToggleStatus),
                sep(it("Brush Handle at Center", "", Cmd::PrefHandle)),
                it("Show Coordinates", "", Cmd::PrefCoords),
                it("Fast Feedback", "", Cmd::PrefFastFeedback),
                it("Brush at Pointer", "", Cmd::PaintCursor),
            ],
        },
        Menu {
            title: "Help",
            items: vec![it("About DeluxePaint", "", Cmd::About)],
        },
    ]
}

fn recent_items(names: &[String]) -> Vec<Item> {
    let mut v: Vec<Item> = names
        .iter()
        .enumerate()
        .map(|(i, n)| it(n, "", Cmd::OpenRecent(i)))
        .collect();
    let mut clear = it("Clear Menu", "", Cmd::ClearRecent);
    clear.sep = !v.is_empty();
    clear.enabled = !v.is_empty();
    if v.is_empty() {
        let mut none = it("No Recent Files", "", Cmd::ClearRecent);
        none.enabled = false;
        v.push(none);
    }
    v.push(clear);
    v
}

/// File ▸ Open Recent lists these names.
pub fn set_recent(menus: &mut [Menu], names: &[String]) {
    for m in menus.iter_mut() {
        for item in m.items.iter_mut() {
            if item.label == "Open Recent" {
                item.sub = recent_items(names);
            }
        }
    }
}

/// Visits every item, submenus included.
pub fn for_each_item(menus: &mut [Menu], mut f: impl FnMut(&mut Item)) {
    for m in menus.iter_mut() {
        for i in m.items.iter_mut() {
            f(i);
            for s in i.sub.iter_mut() {
                f(s);
            }
        }
    }
}

/// Height of the menu bar.
pub const BAR_H: i32 = 24;
const ITEM_H: i32 = 22;
const SEP_H: i32 = 7;
const PAD: i32 = 4;
const CHECK_W: i32 = 24;
const KEY_GAP: i32 = 32;
const ARROW_W: i32 = 18;

/// Where the menu bar, its boxes and the open items are.
#[derive(Default)]
pub struct MenuState {
    pub open: bool,
    /// Opened by a click rather than a held button: stays open.
    pub sticky: bool,
    /// The press was on the open menu's own title: close when released.
    pub close_on_up: bool,
    pub menu: Option<usize>,
    pub item: Option<usize>,
    pub subitem: Option<usize>,
    /// The title under the pointer while nothing is open.
    pub hover: Option<usize>,
}

pub struct Geometry {
    pub titles: Vec<Rect>,
}

pub fn geometry(menus: &[Menu]) -> Geometry {
    let mut x = 4;
    let titles = menus
        .iter()
        .map(|m| {
            let w = text::width(m.title) + 20;
            let r = Rect::new(x, 0, w, BAR_H);
            x += w;
            r
        })
        .collect();
    Geometry { titles }
}

pub fn title_at(g: &Geometry, x: i32, y: i32) -> Option<usize> {
    g.titles.iter().position(|r| r.contains(x, y))
}

fn box_width(items: &[Item]) -> i32 {
    let label = items
        .iter()
        .map(|i| text::width(&i.label))
        .max()
        .unwrap_or(0);
    let key = items.iter().map(|i| text::width(i.key)).max().unwrap_or(0);
    let gap = if key > 0 { KEY_GAP } else { 0 };
    (CHECK_W + label + gap + key + ARROW_W).max(140)
}

fn box_height(items: &[Item]) -> i32 {
    items
        .iter()
        .map(|i| ITEM_H + if i.sep { SEP_H } else { 0 })
        .sum::<i32>()
        + 2 * PAD
}

/// The top of each item in a box at y.
fn item_tops(items: &[Item], y: i32) -> Vec<i32> {
    let mut t = y + PAD;
    items
        .iter()
        .map(|i| {
            if i.sep {
                t += SEP_H;
            }
            let top = t;
            t += ITEM_H;
            top
        })
        .collect()
}

fn item_at(items: &[Item], r: Rect, y: i32) -> Option<usize> {
    item_tops(items, r.y)
        .iter()
        .position(|&t| y >= t && y < t + ITEM_H)
}

pub fn item_box(menus: &[Menu], g: &Geometry, m: usize, screen_w: i32) -> Rect {
    let items = &menus[m].items;
    let w = box_width(items);
    let x = g.titles[m].x.min(screen_w - w - 2).max(0);
    Rect::new(x, BAR_H - 1, w, box_height(items))
}

pub fn sub_box(menus: &[Menu], g: &Geometry, m: usize, i: usize, screen_w: i32) -> Option<Rect> {
    let item = &menus[m].items[i];
    if item.sub.is_empty() {
        return None;
    }
    let parent = item_box(menus, g, m, screen_w);
    let w = box_width(&item.sub);
    let mut x = parent.right() - 2;
    if x + w > screen_w {
        x = parent.x - w + 2;
    }
    let y = item_tops(&menus[m].items, parent.y)[i] - PAD;
    Some(Rect::new(x.max(0), y, w, box_height(&item.sub)))
}

impl MenuState {
    /// Updates which title, item and subitem are under (x, y).
    pub fn track(&mut self, menus: &[Menu], g: &Geometry, x: i32, y: i32, screen_w: i32) {
        if y < BAR_H {
            if let Some(m) = title_at(g, x, y) {
                if self.menu != Some(m) {
                    self.close_on_up = false;
                }
                self.menu = Some(m);
                self.item = None;
                self.subitem = None;
            }
            return;
        }
        let Some(m) = self.menu else { return };
        if let Some(i) = self.item
            && let Some(sb) = sub_box(menus, g, m, i, screen_w)
            && sb.contains(x, y)
        {
            self.subitem = item_at(&menus[m].items[i].sub, sb, y);
            return;
        }
        let ib = item_box(menus, g, m, screen_w);
        if ib.contains(x, y) {
            self.item = item_at(&menus[m].items, ib, y);
            self.subitem = None;
        } else {
            let keep = self.item.is_some_and(|i| !menus[m].items[i].sub.is_empty());
            if !keep {
                self.item = None;
            }
            self.subitem = None;
        }
    }

    /// The command under the pointer, if it is an enabled leaf.
    pub fn chosen(&self, menus: &[Menu]) -> Option<Cmd> {
        let item = &menus[self.menu?].items[self.item?];
        let leaf = match self.subitem {
            Some(s) => &item.sub[s],
            None if item.sub.is_empty() => item,
            None => return None,
        };
        if leaf.enabled { leaf.cmd } else { None }
    }

    /// Whether (x, y) is on the bar or an open box.
    pub fn covers(&self, menus: &[Menu], g: &Geometry, x: i32, y: i32, screen_w: i32) -> bool {
        if y < BAR_H {
            return true;
        }
        let Some(m) = self.menu else { return false };
        if item_box(menus, g, m, screen_w).contains(x, y) {
            return true;
        }
        self.item
            .and_then(|i| sub_box(menus, g, m, i, screen_w))
            .is_some_and(|r| r.contains(x, y))
    }

    pub fn close(&mut self) {
        let hover = self.hover;
        *self = MenuState::default();
        self.hover = hover;
    }
}

pub(crate) fn check_mark(s: &mut Screen, x: i32, y: i32, c: u16) {
    // A tick: down-right three, then up-right five, two pixels thick.
    let pts = [
        (0, 3),
        (1, 4),
        (2, 5),
        (3, 4),
        (4, 3),
        (5, 2),
        (6, 1),
        (7, 0),
    ];
    for (dx, dy) in pts {
        s.fill_rect(Rect::new(x + dx, y + dy, 1, 2), c);
    }
}

fn arrow(s: &mut Screen, x: i32, y: i32, c: u16) {
    for i in 0..4 {
        s.fill_rect(Rect::new(x + i, y + i, 1, 7 - 2 * i), c);
    }
}

fn draw_items(s: &mut Screen, items: &[Item], r: Rect, hi: Option<usize>) {
    s.begin_layer(Rect::new(r.x, r.y, r.w + 2, r.h + 2));
    s.popup(r, WHITE);
    let tops = item_tops(items, r.y);
    for (n, item) in items.iter().enumerate() {
        let y = tops[n];
        if item.sep {
            s.fill_rect(Rect::new(r.x + 8, y - SEP_H / 2 - 1, r.w - 16, 1), BORDER);
        }
        let lit = hi == Some(n) && item.enabled;
        let fg = if !item.enabled {
            DISABLED
        } else if lit {
            ACCENT_TEXT
        } else {
            TEXT
        };
        if lit {
            s.fill_rect(Rect::new(r.x + 3, y, r.w - 6, ITEM_H), ACCENT);
        }
        let base = y + (ITEM_H + text::ASCENT) / 2 - 1;
        if item.checked {
            check_mark(s, r.x + 9, y + 7, fg);
        }
        s.text(&item.label, r.x + CHECK_W, base, fg);
        if !item.key.is_empty() {
            let kw = text::width(item.key);
            let kc = if lit { ACCENT_TEXT } else { DISABLED };
            s.text(item.key, r.right() - ARROW_W + 6 - kw - 8, base, kc);
        }
        if !item.sub.is_empty() {
            arrow(s, r.right() - 14, y + 8, fg);
        }
    }
}

/// Draws the menu bar and whatever is open.
pub fn draw(s: &mut Screen, menus: &[Menu], g: &Geometry, st: &MenuState) {
    let w = s.w();
    s.fill_rect(Rect::new(0, 0, w, BAR_H), BAR);
    s.fill_rect(Rect::new(0, BAR_H - 1, w, 1), BORDER);
    for (m, menu) in menus.iter().enumerate() {
        let r = g.titles[m];
        let open = st.open && st.menu == Some(m);
        if open {
            s.fill_rect(Rect::new(r.x, r.y + 2, r.w, r.h - 3), ACCENT);
        } else if !st.open && st.hover == Some(m) {
            s.fill_rect(Rect::new(r.x, r.y + 2, r.w, r.h - 3), HOVER);
        }
        s.text_in(menu.title, r, if open { ACCENT_TEXT } else { TEXT });
    }
    if !st.open {
        return;
    }
    let Some(m) = st.menu else { return };
    let ib = item_box(menus, g, m, w);
    draw_items(s, &menus[m].items, ib, st.item);
    if let Some(i) = st.item
        && let Some(sb) = sub_box(menus, g, m, i, w)
    {
        draw_items(s, &menus[m].items[i].sub, sb, st.subitem);
    }
}
