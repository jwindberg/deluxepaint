//! DeluxePaint's state and its interaction machinery: the current brush,
//! colors and paint mode, the picture with its undo copy and spare, and the
//! mode machine of PAINTW.C that turns mouse events in the painting window
//! into feedback and paint (with MODES.C, CHPROC.C, CURBRUSH.C, MAINMAG.C).

use std::path::PathBuf;

use dpaint_engine::rgbsel::RgbStencil;
use dpaint_engine::brush::{
    Brush, DOT_B, ROUND_B, SQUARE_B, USER_BRUSH, dot_b, pen_size, pen_type, round_b,
};
use dpaint_engine::cycle::{self, MAX_CYCLES, Range};
use dpaint_engine::filltype::{self, FillSource, FillStyle, FillType, Span};
use dpaint_engine::palette::{self, MAX_COLORS, Rgb};
use dpaint_engine::symmetry::Symmetry;
use std::sync::Arc;

use dpaint_engine::paint::{AntiAlias, Effects, Process};
use dpaint_engine::perspective::{self, Persp};
use dpaint_engine::resize;
use dpaint_engine::{Bitmap, PaintMode, PaintState, Pixel, Rect};

use crate::anim::{AnimState, CelOp};
use crate::confirm::After;
use crate::forms::{Aspect, Ctl, FormKind, FormReq};
use crate::draw::{self, Ctx, E, L, M, Op, PE, PS, Pts, S};
use crate::menus::{self, Cmd, Menu, MenuState};
use crate::modes::*;
use crate::requesters::Requester;

/// The picture's color depth, and the mapping DeluxePaint's code uses from
/// its 640x400 "virtual" coordinates to pixels. Pixels are square, so the
/// mapping is one to one (the original's 640x400 interlaced format).
#[derive(Clone, Copy, Debug)]
pub struct Format {
    pub xshft: i32,
    pub yshft: i32,
    pub depth: u32,
}

impl Format {
    pub fn new(depth: u32) -> Self {
        Self {
            xshft: 0,
            yshft: 0,
            depth: depth.clamp(1, 8),
        }
    }
    pub fn px(&self, v: i32) -> i32 {
        v >> self.xshft
    }
    pub fn py(&self, v: i32) -> i32 {
        v >> self.yshft
    }
    pub fn vx(&self, p: i32) -> i32 {
        p << self.xshft
    }
    pub fn vy(&self, p: i32) -> i32 {
        p << self.yshft
    }
    pub fn n_colors(&self) -> usize {
        1 << self.depth
    }
    /// Pixel height over width: square.
    pub fn aspect(&self) -> f64 {
        1.0
    }
}

/// Height of the menu bar and of the status bar.
pub const MBAR_H: i32 = crate::menus::BAR_H;
pub const STATUS_H: i32 = 22;
/// Width of the divider between the painting and magnified views.
pub const DIV_W: i32 = 6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Xform {
    None,
    Stretched,
    Rotated,
    Sheared,
    Bent,
}

/// What a mode's kill procedure must undo when the mode is left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kill {
    None,
    Text,
    ClearXY,
    FixOffs,
    Shear,
    FPoly,
}

/// Which pane a mouse event is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    Main,
    Mag,
}

/// What a pressed button belongs to until it comes up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Capture {
    Pane(Pane),
    /// A scrollbar's thumb, held this far from its start.
    Scroll {
        vertical: bool,
        grab: i32,
    },
    Panel,
    /// The animation strip.
    Strip,
    Menu,
    Requester,
    /// The Color Mixer.
    Mixer,
    /// Dragging the view (`pan.rs`).
    Pan,
    Nothing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    Moved,
    Looped,
    Down,
    Up,
}

/// The text tool's line being typed.
#[derive(Default, Clone)]
pub struct TextState {
    pub x: i32,
    pub y: i32,
    pub x0: i32,
    /// Each character typed on the line: where the pen was, the
    /// character, and the box it painted (Backspace puts that back).
    pub typed: Vec<(i32, i32, char, Option<Rect>)>,
    pub active: bool,
    pub blink: u32,
}

/// A request for the window: file dialogs and quitting run there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Request {
    LoadPicture,
    SavePicture,
    SavePictureAs,
    LoadBrush,
    SaveBrush,
    LoadAnim,
    SaveAnim,
    LoadPalette,
    SavePalette,
    LoadAnimBrush,
    SaveAnimBrush,
    /// Save (the animation, if there are frames), then go on.
    SaveThen(crate::confirm::After),
    LoadMove,
    SaveMove,
    LoadCamera,
    SaveCamera,
    /// Picture ▸ Spare Page ▸ Open into Spare.
    LoadSpare,
    /// Font ▸ Add Font Folder…
    AddFontFolder,
    /// Effect ▸ Texture ▸ Load…
    LoadTexture,
    /// Fill Type ▸ Load Pattern…
    LoadPattern,
    /// Save after the lossy-format warning (`files::PendingSave`).
    SavePending,
    /// Or save it as IFF instead.
    SavePendingAsIff,
    Quit,
}

pub struct Dp {
    pub fmt: Format,
    pub n_colors: usize,
    /// An RGB (true-color) picture: pixels are 0xRRGGBB, and the palette
    /// is only the colors to pick from.
    pub rgb: bool,
    /// Flood fill's and the magic wand's tolerance in an RGB picture
    /// (Fill Type ▸ Tolerance, 0 to `rgbsel::MAX_TOLERANCE`).
    pub fill_tol: u8,
    /// What File ▸ New makes: an RGB picture or an indexed one.
    pub new_settings: crate::newreq::NewSettings,
    pub canvas: Bitmap,
    pub undo: Bitmap,
    /// Animation: the frames, playing, the LightTable and the AnimBrush.
    pub anim: AnimState,
    /// When the undo copy is the picture before a resize: what changed
    /// size with it.
    pub(crate) undo_extra: Option<Box<ResizeUndo>>,
    /// The frame the undo copy is of.
    pub undo_frame: usize,
    /// Undo and redo steps (`history.rs`).
    pub history: crate::history::History,
    pub spare: Option<Bitmap>,
    pub spare_xpc: Pixel,
    new_spare: bool,

    pub colors: [Rgb; MAX_COLORS],
    pub prev_colors: [Rgb; MAX_COLORS],
    pub load_br_colors: [Rgb; MAX_COLORS],
    /// The last palette file opened or saved.
    pub pal_path: Option<PathBuf>,
    /// The Color Mixer (`mixer.rs`): kept while hidden.
    pub mixer: Option<Box<crate::mixer::Mixer>>,
    pub mixer_shown: bool,
    /// Color Set slots past the palette that hold a color (their colors
    /// are in `colors`).
    pub set_used: [bool; MAX_COLORS],
    /// Saved preferences (`prefs.rs`); None in the snapshot tool, which
    /// keeps none.
    pub prefs: Option<crate::prefs::Prefs>,
    /// File ▸ Open Recent, newest first.
    pub recent: Vec<PathBuf>,
    /// The system clipboard, made when first used (`clipboard.rs`).
    pub clip: Option<arboard::Clipboard>,
    /// Full-color pictures are dithered as they open (File menu).
    pub dither: bool,
    /// Files the user was told a save loses something in (`files.rs`).
    pub warned: std::collections::HashSet<PathBuf>,
    /// A save waiting on that warning.
    pub pending_save: Option<crate::files::PendingSave>,
    /// `doc_hash` at the last save, open or New (`confirm.rs`).
    pub saved_hash: u64,
    pub ranges: [Range; MAX_CYCLES],
    /// The range Shade, Cycle and gradient fills use.
    pub cur_range: usize,
    pub cycling: bool,
    pub cyc_colors: [Rgb; MAX_COLORS],

    pub ps: PaintState,
    /// The Mode menu's choice (0..=6).
    pub user_mode: usize,
    cyc_paint: bool,
    cyc_range: Option<(Pixel, Pixel)>,

    /// The tooltip waiting or showing (`tips.rs`), and the ticks counted
    /// since the start, which time it.
    pub tip: Option<crate::tips::Tip>,
    pub ticks: u32,
    /// The pen number, or `USER_BRUSH`.
    pub pen: i32,
    /// The last pen that wasn't a picked-up brush: what Esc goes back to.
    last_pen: i32,
    /// Where the brush was last picked up, and the picture's size then
    /// (Picture ▸ Crop to Brush), and which pixels it took (Edit ▸
    /// Delete, Cut).
    pick_rect: Option<(Rect, (i32, i32))>,
    pick_mask: Vec<bool>,
    /// Panning (`pan.rs`): Space held, the Hand tool, a drag under way.
    pub space_down: bool,
    pub hand_tool: bool,
    pub pan: Option<crate::pan::PanDrag>,
    /// The Eraser tool: freehand with the buttons' colors swapped.
    pub eraser: bool,
    /// The last tool button clicked and when (double-clicks).
    pub last_tool_click: Option<(i32, u32)>,
    /// A trackpad pinch not yet a whole zoom step.
    pub pinch: f64,
    pub pen_brush: Brush,
    pub brush: Option<Brush>,
    pub orig_brush: Option<Brush>,
    xform: Xform,

    // The mode machine.
    pub imode: IMode,
    pub last_perm: IMode,
    pub flags: u16,
    kill: Kill,
    go_to_perm: bool,
    pub pnts: Pts,
    nx: i32,
    ny: i32,
    pub button: u8,
    pub butwas: u8,
    pub down: bool,
    pub inside: bool,
    pub cur_pane: Pane,
    pub was_shift: bool,
    was_ctrl: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    every_time: bool,
    pub grid_on: bool,
    gridded: bool,
    pub grid: (i32, i32),
    pub grid_org: (i32, i32),
    cons_state: u8,
    con_start: (i32, i32),
    pub sym: Symmetry,
    pub ab_radius: i32,
    rng: u32,
    pub poly: Vec<(i32, i32)>,
    pub bp: (i32, i32),
    pub(crate) prevp: (i32, i32),
    pub text: TextState,
    /// The Text tool's font (`fonts.rs`), the fonts found, and the folders
    /// of Amiga fonts the user added.
    pub font: crate::fonts::PaintFont,
    pub font_catalog: crate::fonts::Catalog,
    pub font_dirs: Vec<PathBuf>,
    /// The Pattern fill's pattern (Fill Type ▸ From Brush).
    pub fill_pattern: Option<Brush>,
    /// Effect ▸ Texture: the background texture, and whether it's on.
    pub texture: Option<std::sync::Arc<dpaint_engine::paint::Texture>>,
    pub texture_on: bool,
    /// Effect ▸ Media.
    pub media: Option<dpaint_engine::media::Media>,
    pub texture_path: Option<PathBuf>,
    pub pattern_path: Option<PathBuf>,
    /// A loaded pattern's colours, while the user is asked about them.
    pub pattern_colors: Option<Vec<u32>>,
    /// Brush ▸ Spare: the spare brush.
    pub spare_brush: Option<Brush>,
    pub tgrid: (i32, i32),
    pub grorg: (i32, i32),
    pub siz: i32,
    pn_type: i32,
    sizing_airb: bool,
    sv_pen: i32,
    sv_ab_mode: usize,
    sv_disp_coords: bool,
    sv_paint_mode: PaintMode,
    pub bpl: (i32, i32),
    pub pin: (i32, i32),
    /// The bend's three points (top or left, middle, bottom or right) and
    /// limits.
    pub bend: [(i32, i32); 3],
    bend_lim: (i32, i32),

    // The view.
    pub status_showing: bool,
    pub screen_size: (i32, i32),
    pub cp_showing: bool,
    pub src_pos: (i32, i32),
    sv_src_pos: (i32, i32),
    pub mag_on: bool,
    pub mag_n: i32,
    /// The painting view's zoom: an index into `ZOOMS`.
    pub zoom: usize,
    /// The grid between pixels at 800% and more.
    pub pixel_grid: bool,
    /// Wheel movement toward the next zoom step.
    pub wheel_zoom: f32,
    pub mag_pos: (i32, i32),
    pub disp_coords: bool,
    pub mid_handle: bool,
    pub fast_fb: bool,
    pub paint_curs_on: bool,
    pub coords: Option<(i32, i32)>,

    pub pic_path: Option<PathBuf>,
    pub brush_path: Option<PathBuf>,
    pub requests: Vec<Request>,
    pub requester: Option<Requester>,
    /// What filled shapes and the Fill tool paint (the Fill Type requester).
    pub fill_type: FillType,
    /// A gradient fill waiting for its direction.
    pub pending_fill: Option<PendingFill>,
    pub pickup: Pickup,
    // The Effect menu.
    /// Protected pixels (non-zero); `stencil_on` turns it on and off.
    pub stencil: Option<Arc<Bitmap>>,
    pub stencil_on: bool,
    /// The colors the stencil was made from (Make), for Remake.
    pub stencil_colors: Option<Box<[bool; 256]>>,
    /// An RGB picture's: the colors clicked, with the tolerance.
    pub stencil_rgb: Option<RgbStencil>,
    /// Painting edits the stencil instead of the picture.
    pub stencil_painting: bool,
    pub stencil_show: bool,
    pub fixed_bg: Option<Arc<Bitmap>>,
    pub process_on: bool,
    pub process: Process,
    pub translucent_on: bool,
    /// Percent of the picture showing through new paint.
    pub translucency: u8,
    pub aa: AntiAlias,
    /// Perspective mode: the brush turned in 3D.
    pub persp_on: bool,
    pub persp: Persp,
    /// Degrees Shift turns by (the Angle Step).
    pub persp_step: f32,
    /// The next click in the picture sets the perspective center.
    pub persp_centering: bool,
    // The Spacing requester: 0 continuous, 1 N total, 2 every Nth,
    // 3 airbrush; and each one's number.
    pub spacing_kind: usize,
    pub n_total: i32,
    pub nth: i32,
    pub air_sprays: i32,
    /// The Standard airbrush (tints toward the foreground) instead of the
    /// Old Style one (sprays dots).
    pub air_standard: bool,
    /// How fast the airbrush lays paint down, 1 to 100.
    pub air_flow: i32,
    /// The lasso's points so far.
    pub lasso: Vec<(i32, i32)>,
    pub menus: Vec<Menu>,
    pub menu: MenuState,
    pub capture: Option<Capture>,
    /// The control-panel part pressed: (part, index, button).
    pub cp_down: Option<(crate::panel::Part, i32, u8)>,
    pub cp_lside: bool,
    /// Where the pointer is on the screen.
    pub pointer: (i32, i32),
    pub busy: bool,
}

/// How the Brush Selector picks up a brush (DeluxePaint V: click the tool
/// again, or press b, to go to the next).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pickup {
    Rect,
    /// A polygon of clicks, freehand while dragging.
    Lasso,
    /// The connected area under a click.
    Wand,
}

impl Pickup {
    pub fn name(self) -> &'static str {
        match self {
            Pickup::Rect => "Rectangle",
            Pickup::Lasso => "Lasso",
            Pickup::Wand => "Magic Wand",
        }
    }
    fn next(self) -> Pickup {
        match self {
            Pickup::Rect => Pickup::Lasso,
            Pickup::Lasso => Pickup::Wand,
            Pickup::Wand => Pickup::Rect,
        }
    }
}

/// A filled shape drawn with a directional gradient: DeluxePaint V then
/// shows a line from the shape's middle to the pointer, and the click that
/// follows sets the gradient's direction or center.
pub struct PendingFill {
    /// The shape's spans at each symmetry position.
    pub sets: Vec<Vec<Span>>,
    pub from: (i32, i32),
    pub to: (i32, i32),
}

/// The largest picture side.
pub const MAX_PIC: i32 = 8192;

/// What a resize changed besides the picture, for Undo.
pub struct ResizeUndo {
    pub(crate) frames: Vec<Bitmap>,
    spare: Option<Bitmap>,
    stencil: Option<Arc<Bitmap>>,
    fixed_bg: Option<Arc<Bitmap>>,
    sym: (i32, i32),
}

/// The painting view's zoom steps as (up, down): 12.5% to 3200%.
pub const ZOOMS: [(i32, i32); 15] = [
    (1, 8),
    (1, 6),
    (1, 4),
    (1, 3),
    (1, 2),
    (1, 1),
    (2, 1),
    (3, 1),
    (4, 1),
    (6, 1),
    (8, 1),
    (12, 1),
    (16, 1),
    (24, 1),
    (32, 1),
];
/// 100%.
pub const ZOOM_1: usize = 5;

impl Dp {
    pub fn new(fmt: Format, w: i32, h: i32) -> Self {
        let n = fmt.n_colors();
        let colors = palette::default_palette(fmt.depth);
        let mut dp = Self {
            fmt,
            n_colors: n,
            rgb: false,
            fill_tol: 0,
            new_settings: crate::newreq::NewSettings {
                w,
                h,
                rgb: false,
                depth: fmt.depth,
                bg: crate::newreq::NewBg::Current,
            },
            canvas: Bitmap::new(w, h, 0),
            undo: Bitmap::new(w, h, 0),
            undo_extra: None,
            undo_frame: 0,
            history: Default::default(),
            anim: AnimState::default(),
            spare: None,
            spare_xpc: 0,
            new_spare: true,
            colors,
            prev_colors: colors,
            load_br_colors: colors,
            pal_path: None,
            dither: true,
            clip: None,
            prefs: None,
            recent: Vec::new(),
            mixer: None,
            mixer_shown: false,
            set_used: [false; MAX_COLORS],
            warned: Default::default(),
            pending_save: None,
            saved_hash: 0,
            ranges: cycle::default_ranges(n),
            cur_range: 0,
            cycling: false,
            cyc_colors: colors,
            ps: PaintState::new(n as u16),
            user_mode: 1,
            cyc_paint: false,
            cyc_range: None,
            pen: 0,
            last_pen: 0,
            pick_rect: None,
            pick_mask: Vec::new(),
            space_down: false,
            hand_tool: false,
            pan: None,
            eraser: false,
            last_tool_click: None,
            pinch: 0.0,
            tip: None,
            ticks: 0,
            pen_brush: Brush::one_bit(),
            brush: None,
            orig_brush: None,
            xform: Xform::None,
            imode: IMode::Null,
            last_perm: IMode::Draw,
            flags: 0,
            kill: Kill::None,
            go_to_perm: false,
            pnts: [(0, 0); 6],
            nx: 0,
            ny: 0,
            button: 0,
            butwas: 0,
            down: false,
            inside: false,
            cur_pane: Pane::Main,
            was_shift: false,
            was_ctrl: false,
            shift: false,
            ctrl: false,
            alt: false,
            every_time: false,
            grid_on: false,
            gridded: false,
            grid: (8, 8),
            grid_org: (0, 0),
            cons_state: 0,
            con_start: (0, 0),
            sym: Symmetry::new(w / 2, h / 2),
            ab_radius: 12,
            rng: 0x2545_f491,
            poly: Vec::new(),
            bp: (0, 0),
            prevp: (0, 0),
            text: TextState::default(),
            font: crate::fonts::PaintFont::builtin(),
            font_catalog: crate::fonts::Catalog::default(),
            font_dirs: Vec::new(),
            fill_pattern: None,
            texture: None,
            texture_on: false,
            media: None,
            texture_path: None,
            pattern_path: None,
            pattern_colors: None,
            spare_brush: None,
            tgrid: (8, 8),
            grorg: (0, 0),
            siz: 1,
            pn_type: ROUND_B,
            sizing_airb: false,
            sv_pen: 0,
            sv_ab_mode: 1,
            sv_disp_coords: false,
            sv_paint_mode: PaintMode::Color,
            bpl: (0, 0),
            pin: (0, 0),
            bend: [(0, 0); 3],
            bend_lim: (0, 0),
            status_showing: true,
            screen_size: (w + 60, h + MBAR_H + STATUS_H),
            cp_showing: true,
            src_pos: (0, 0),
            sv_src_pos: (0, 0),
            mag_on: false,
            mag_n: fmt.px(10),
            zoom: ZOOM_1,
            pixel_grid: true,
            wheel_zoom: 0.0,
            mag_pos: (0, 0),
            disp_coords: true,
            mid_handle: true,
            fast_fb: false,
            paint_curs_on: true,
            coords: None,
            pic_path: None,
            brush_path: None,
            requests: Vec::new(),
            requester: None,
            fill_type: FillType::default(),
            pending_fill: None,
            pickup: Pickup::Rect,
            stencil: None,
            stencil_on: false,
            stencil_colors: None,
            stencil_rgb: None,
            stencil_painting: false,
            stencil_show: false,
            fixed_bg: None,
            process_on: false,
            process: Process::Tint,
            translucent_on: false,
            translucency: 50,
            aa: AntiAlias::None,
            persp_on: false,
            persp: Persp::new((0.0, 0.0)),
            persp_step: 90.0,
            persp_centering: false,
            spacing_kind: 0,
            n_total: 20,
            nth: 8,
            air_sprays: 3,
            air_standard: false,
            air_flow: 20,
            lasso: Vec::new(),
            menus: menus::build(),
            menu: MenuState::default(),
            capture: None,
            cp_down: None,
            cp_lside: true,
            pointer: (0, 0),
            busy: false,
        };
        dp.ab_radius = dp.fmt.px(24).max(2);
        dp.sym.n = 6;
        dp.sym.mirror = true;
        dp.cp_chg_col(1);
        dp.cp_chg_bg(0);
        dp.new_imode(IMode::Draw);
        dp.set_mode_menu(1);
        dp.sync_menus();
        dp.fix_mag();
        dp
    }

    // ------------------------------------------------------------------
    // Geometry of the screen's panes
    // ------------------------------------------------------------------

    /// The window's size in logical pixels.
    pub fn sw(&self) -> i32 {
        self.screen_size.0
    }
    pub fn sh(&self) -> i32 {
        self.screen_size.1
    }
    pub fn set_screen_size(&mut self, w: i32, h: i32) {
        self.screen_size = (w.max(200), h.max(150));
        self.fix_mag();
    }
    pub fn cp_width(&self) -> i32 {
        crate::panel::WIDTH
    }

    /// The area below the title bar and left of the control panel
    /// (`mainBox`).
    pub fn main_box(&self) -> Rect {
        let y = MBAR_H;
        let w = self.sw() - if self.cp_showing { self.cp_width() } else { 0 };
        let bottom = self.sh()
            - if self.status_showing { STATUS_H } else { 0 }
            - if self.anim.panel { crate::anim::STRIP_H } else { 0 };
        Rect::new(0, y, w, bottom - y)
    }

    /// The painting view (`mainP`), a third of the width with the
    /// magnifier on.
    pub fn main_pane(&self) -> Rect {
        let mb = self.main_box();
        if self.mag_on {
            Rect::new(mb.x, mb.y, mb.w / 3, mb.h)
        } else {
            mb
        }
    }

    pub fn mag_pane(&self) -> Rect {
        let mb = self.main_box();
        let x = mb.w / 3 + DIV_W;
        Rect::new(x, mb.y, mb.w - x, mb.h)
    }

    /// The painting view's zoom as (up, down): one picture pixel is up
    /// screen pixels, or down picture pixels make one screen pixel.
    pub fn zoom_ratio(&self) -> (i32, i32) {
        ZOOMS[self.zoom]
    }

    /// A length on screen in the painting view, in picture pixels
    /// (rounded up).
    pub fn view_len(&self, len: i32) -> i32 {
        let (up, down) = self.zoom_ratio();
        (len * down + up - 1) / up
    }

    /// The zoom as a percentage.
    pub fn zoom_percent(&self) -> i32 {
        let (up, down) = self.zoom_ratio();
        100 * up / down
    }

    /// Where the picture shows in the painting view, on screen.
    pub fn pic_screen_rect(&self) -> Option<Rect> {
        let mp = self.main_pane();
        let (up, down) = self.zoom_ratio();
        let ceil = |a: i32, b: i32| -((-a).div_euclid(b));
        let (sx, sy) = self.src_pos;
        let x0 = ceil(-sx * up, down).max(0);
        let y0 = ceil(-sy * up, down).max(0);
        let x1 = ceil((self.canvas.w - sx) * up, down).min(mp.w);
        let y1 = ceil((self.canvas.h - sy) * up, down).min(mp.h);
        (x1 > x0 && y1 > y0).then(|| Rect::new(mp.x + x0, mp.y + y0, x1 - x0, y1 - y0))
    }

    /// What may be painted: the picture as the full painting area shows it.
    pub fn clip(&self) -> Rect {
        let mb = self.main_box();
        Rect::new(
            self.src_pos.0,
            self.src_pos.1,
            self.view_len(mb.w),
            self.view_len(mb.h),
        )
            .intersect(&self.canvas.bounds())
            .unwrap_or_default()
    }

    /// Screen coordinates to picture coordinates for a pane (`MagCoords`).
    pub fn to_canvas(&self, pane: Pane, x: i32, y: i32) -> (i32, i32) {
        match pane {
            Pane::Main => {
                let p = self.main_pane();
                let (up, down) = self.zoom_ratio();
                (
                    self.src_pos.0 + ((x - p.x) * down).div_euclid(up),
                    self.src_pos.1 + ((y - p.y) * down).div_euclid(up),
                )
            }
            Pane::Mag => {
                let p = self.mag_pane();
                (
                    self.mag_pos.0 + (x - p.x).div_euclid(self.mag_n),
                    self.mag_pos.1 + (y - p.y).div_euclid(self.mag_n),
                )
            }
        }
    }

    /// The painting view's scrollbars, where the picture overflows it:
    /// (track, thumb) for the horizontal bar and the vertical one.
    pub fn scrollbars(&self) -> [Option<(Rect, Rect)>; 2] {
        const T: i32 = 10;
        let mp = self.main_pane();
        let (cw, ch) = (self.canvas.w, self.canvas.h);
        let (vw, vh) = (self.view_len(mp.w), self.view_len(mp.h));
        let hbar = cw > vw;
        let vbar = ch > vh;
        let h = hbar.then(|| {
            let track = Rect::new(
                mp.x + 2,
                mp.bottom() - T - 2,
                mp.w - 4 - if vbar { T } else { 0 },
                T,
            );
            let len = (track.w * vw / cw).max(20);
            let pos = (track.w - len) * self.src_pos.0 / (cw - vw).max(1);
            (track, Rect::new(track.x + pos, track.y, len, T))
        });
        let v = vbar.then(|| {
            let track = Rect::new(
                mp.right() - T - 2,
                mp.y + 2,
                T,
                mp.h - 4 - if hbar { T } else { 0 },
            );
            let len = (track.h * vh / ch).max(20);
            let pos = (track.h - len) * self.src_pos.1 / (ch - vh).max(1);
            (track, Rect::new(track.x, track.y + pos, T, len))
        });
        [h, v]
    }

    /// Scrolls so that a scrollbar's thumb starts at `at` along its track.
    pub fn scroll_to(&mut self, vertical: bool, at: i32) {
        let mp = self.main_pane();
        let bars = self.scrollbars();
        let Some((track, thumb)) = bars[vertical as usize] else {
            return;
        };
        if vertical {
            let room = (track.h - thumb.h).max(1);
            self.src_pos.1 = (at - track.y) * (self.canvas.h - self.view_len(mp.h)) / room;
        } else {
            let room = (track.w - thumb.w).max(1);
            self.src_pos.0 = (at - track.x) * (self.canvas.w - self.view_len(mp.w)) / room;
        }
        self.fix_mag();
    }

    /// The pane the screen point is in, if any.
    pub fn pane_at(&self, x: i32, y: i32) -> Option<Pane> {
        if self.main_pane().contains(x, y) {
            Some(Pane::Main)
        } else if self.mag_on && self.mag_pane().contains(x, y) {
            Some(Pane::Mag)
        } else {
            None
        }
    }

    // ------------------------------------------------------------------
    // Colors
    // ------------------------------------------------------------------

    /// The colors the display shows now: the palette, or its cycling copy.
    /// The colors on screen: cycled if cycling, and while the menus are
    /// open, black, white and the two top colors they use (`FixMenCols`).
    pub fn display_colors(&self) -> [Rgb; MAX_COLORS] {
        
        if self.cycling {
            self.cyc_colors
        } else {
            self.colors
        }
    }

    pub fn set_color(&mut self, i: usize, c: Rgb) {
        if i < MAX_COLORS {
            self.colors[i] = c;
            if self.cycling {
                self.cyc_colors[i] = c;
            }
        }
    }

    pub fn load_colors(&mut self, cols: &[Rgb; MAX_COLORS]) {
        self.colors = *cols;
        self.cyc_colors = *cols;
    }

    pub fn tog_col_cyc(&mut self) {
        if self.cycling {
            self.cycling = false;
        } else {
            self.cyc_colors = self.colors;
            self.cycling = true;
        }
    }

    pub fn kill_ccyc(&mut self) {
        self.cycling = false;
    }

    /// One 60 Hz tick of color cycling.
    pub fn cycle_tick(&mut self) {
        if self.cycling && !self.menu.open {
            cycle::cycle_tick(&mut self.ranges, &mut self.cyc_colors);
        }
    }

    pub fn default_palette(&mut self) {
        self.prev_colors = self.colors;
        let d = palette::default_palette(self.fmt.depth);
        self.load_colors(&d);
    }

    /// Picture ▸ Palette ▸ Open: a palette file's colors (and its cycling
    /// ranges, if it has any) for the picture's. Restore Palette undoes it.
    pub fn load_palette(&mut self, colors: &[Rgb], ranges: &[Range]) {
        self.prev_colors = self.colors;
        let mut c = self.colors;
        for (i, &rgb) in colors.iter().take(self.n_colors).enumerate() {
            c[i] = rgb;
        }
        self.load_colors(&c);
        if !ranges.is_empty() {
            self.kill_ccyc();
            self.ranges = [Range::default(); MAX_CYCLES];
            for (i, r) in ranges.iter().take(MAX_CYCLES).enumerate() {
                self.ranges[i] = *r;
            }
            self.set_cyc_paint();
        }
    }

    pub fn restore_palette(&mut self) {
        let p = self.prev_colors;
        self.load_colors(&p);
    }

    pub fn use_br_palette(&mut self) {
        if self.pen == USER_BRUSH {
            self.prev_colors = self.colors;
            let c = self.load_br_colors;
            self.load_colors(&c);
        }
    }

    /// Picks the foreground color (`CPChgCol`): a palette index, or in
    /// an RGB picture a color.
    pub fn cp_chg_col(&mut self, c: Pixel) {
        if self.rgb {
            self.ps.fg = c & 0xffffff;
            return;
        }
        self.ps.fg = c.min((self.n_colors - 1) as Pixel);
        self.set_cyc_paint();
    }

    /// Picks the background color (`CPChgBg`).
    pub fn cp_chg_bg(&mut self, c: Pixel) {
        if self.rgb {
            self.ps.bg = c & 0xffffff;
        } else if (c as usize) < self.n_colors {
            self.ps.bg = c;
        }
    }

    /// What palette slot `i` paints with: the index, or in an RGB
    /// picture the slot's color.
    pub fn slot_pixel(&self, i: usize) -> Pixel {
        if self.rgb {
            self.colors[i.min(MAX_COLORS - 1)]
        } else {
            i as Pixel
        }
    }

    /// The palette slot pixel `p` stands for: in an RGB picture the
    /// first slot of that color, if any.
    pub fn pixel_slot(&self, p: Pixel) -> Option<usize> {
        if self.rgb {
            self.colors[..self.n_colors].iter().position(|&c| c == p)
        } else {
            Some(p as usize)
        }
    }

    /// The color pixel `p` shows.
    pub fn pixel_rgb(&self, p: Pixel) -> Rgb {
        if self.rgb {
            p & 0xffffff
        } else {
            self.display_colors()[(p as usize).min(MAX_COLORS - 1)]
        }
    }

    /// The tolerance flood fill and the magic wand use: in an RGB picture
    /// with one set.
    pub fn fill_tolerance(&self) -> Option<u8> {
        (self.rgb && self.fill_tol > 0).then_some(self.fill_tol)
    }

    /// What XOR feedback complements: every plane, or all 24 bits of an
    /// RGB picture.
    pub fn xor_n(&self) -> usize {
        if self.rgb { 1 << 24 } else { self.n_colors }
    }

    fn inc_fg(&mut self, inc: i32) {
        let n = self.n_colors as i32;
        let cur = self.pixel_slot(self.ps.fg).unwrap_or(0) as i32;
        self.cp_chg_col(self.slot_pixel((cur + inc).rem_euclid(n) as usize));
    }

    fn inc_bg(&mut self, inc: i32) {
        let n = self.n_colors as i32;
        let cur = self.pixel_slot(self.ps.bg).unwrap_or(0) as i32;
        self.cp_chg_bg(self.slot_pixel((cur + inc).rem_euclid(n) as usize));
    }

    /// Follows the foreground color into its range, as DeluxePaint V
    /// does: choosing a color selects the first range holding it. Shade
    /// and Cycle work in the current range.
    pub fn set_cyc_paint(&mut self) {
        if let Some(i) = cycle::find_range(&self.ranges, self.ps.fg) {
            self.cur_range = i;
        }
        self.apply_range();
    }

    /// Steps to the previous or next range that is set (Alt-[ and Alt-]).
    pub fn step_range(&mut self, d: i32) {
        let n = MAX_CYCLES as i32;
        for k in 1..=n {
            let i = (self.cur_range as i32 + d * k).rem_euclid(n) as usize;
            if self.ranges[i].is_set() {
                self.set_cur_range(i);
                return;
            }
        }
    }

    /// Makes range i current.
    pub fn set_cur_range(&mut self, i: usize) {
        self.cur_range = i.min(MAX_CYCLES - 1);
        self.apply_range();
    }

    fn apply_range(&mut self) {
        let r = self.ranges[self.cur_range];
        if r.is_set() {
            self.ps.shade_low = r.low as Pixel;
            self.ps.shade_high = r.high as Pixel;
        } else {
            // No range: shading steps through every color.
            self.ps.shade_low = 0;
            self.ps.shade_high = (self.n_colors - 1) as Pixel;
        }
        // In an RGB picture Cycle runs along the range whatever the color.
        let on = if self.rgb { r.is_set() } else { r.contains(self.ps.fg) };
        self.cyc_range = on.then_some((r.low as Pixel, r.high as Pixel));
    }

    /// Steps the foreground color through its cycle range in Cycle mode
    /// (`CycPaint`).
    fn cyc_paint_step(&mut self) {
        if self.cyc_paint && !self.ps.erasing
            && let Some((lo, hi)) = self.cyc_range {
                if self.rgb {
                    // Eight steps between two of the range's colors: from
                    // the nearest to the color now, on to the next.
                    let (lo, hi) = (lo as usize, hi as usize);
                    let ramp = self.ramp_steps(lo, hi, (hi - lo) * CYCLE_STEPS + 1);
                    let fg = self.ps.fg;
                    let dist = |c: Pixel| {
                        let d = |s: u32| ((c >> s & 255) as i32 - (fg >> s & 255) as i32).pow(2);
                        d(16) + d(8) + d(0)
                    };
                    let at = (0..ramp.len()).rev().min_by_key(|&i| dist(ramp[i])).unwrap_or(0);
                    self.ps.fg = ramp[(at + 1) % ramp.len()];
                    return;
                }
                let mut n = self.ps.fg + 1;
                if n > hi {
                    n = lo;
                }
                self.ps.fg = n;
            }
    }

    // ------------------------------------------------------------------
    // Paint modes and pens
    // ------------------------------------------------------------------

    /// Object and Replace need a brush of colors, so pens can't use them
    /// (`LegalMode`).
    pub fn legal_mode(&self, i: usize) -> bool {
        !(self.pen != USER_BRUSH && (i == 0 || i == 2))
            && !(self.rgb && rgb_unready(Cmd::Mode(i)))
    }

    /// Chooses a paint mode as the menu does (`SetModeMenu`).
    pub fn set_mode_menu(&mut self, i: usize) {
        if !self.legal_mode(i) {
            return;
        }
        let m = PaintMode::from_index(i);
        if m.reworks_picture() {
            self.new_imode(IMode::Shade);
        }
        if m == PaintMode::Cycle {
            self.cyc_paint = true;
            self.ps.mode = PaintMode::Color;
        } else {
            self.cyc_paint = false;
            self.ps.mode = m;
        }
        self.set_cyc_paint();
        self.user_mode = i;
        self.sync_menus();
    }

    /// Keeps the menus' check marks and ghosting up to date.
    pub fn sync_menus(&mut self) {
        let legal: Vec<bool> = (0..PaintMode::MENU.len()).map(|i| self.legal_mode(i)).collect();
        let user_mode = self.user_mode;
        let (texture_on, has_texture) = (self.texture_on, self.texture.is_some());
        let media = self.media;
        let (has_spare, has_brush) = (self.spare_brush.is_some() && self.brush.is_some(), self.brush.is_some());
        let fc = &self.font.choice;
        let font_flags = (fc.bold, fc.italic, fc.underline, fc.smooth, fc.kind == crate::fonts::Kind::Vector);
        let depth = self.fmt.depth;
        let rgb = self.rgb;
        let flags = (
            self.mid_handle,
            self.disp_coords,
            self.fast_fb,
            self.cp_showing,
            self.status_showing,
            self.cycling,
            self.paint_curs_on,
        );
        let fx = (
            self.stencil.is_some(),
            self.stencil_on,
            self.stencil_painting,
            self.stencil_show,
            self.fixed_bg.is_some(),
            self.aa,
            self.process_on,
            self.process,
        );
        let (translucent, colors_made) =
            (self.translucent_on, self.stencil_colors.is_some() || self.stencil_rgb.is_some());
        let persp_on = self.persp_on;
        let can_crop = self.crop_rect().is_some();
        let can_delete = self.can_delete();
        let (mag_on, pixel_grid) = (self.mag_on, self.pixel_grid);
        let anim_panel = self.anim.panel;
        let dither = self.dither;
        let lt = (
            self.anim.lt.on,
            self.anim.lt.dim,
            self.anim.lt.layers.map(|l| l.on),
        );
        let has_anim_brush = self.anim.brush.is_some();
        let multi = self.n_frames() > 1;
        let can_redo = self.history.can_redo();
        let brush = self.brush_defined();
        menus::for_each_item(&mut self.menus, |item| match item.cmd {
            Some(Cmd::Mode(i)) => {
                item.checked = i == user_mode;
                item.enabled = legal[i];
            }
            Some(Cmd::TextureOn) => item.checked = texture_on,
            Some(Cmd::Media(m)) => item.checked = m.map(|i| dpaint_engine::media::Media::ALL[i]) == media,
            Some(Cmd::SwapSpareBrush | Cmd::MorphToSpare) => item.enabled = has_spare,
            Some(Cmd::BrushToSpare) => item.enabled = has_brush,
            Some(Cmd::TextureInvert | Cmd::TextureFree) => item.enabled = has_texture,
            Some(Cmd::FontBold) => item.checked = font_flags.0,
            Some(Cmd::FontItalic) => item.checked = font_flags.1,
            Some(Cmd::FontUnderline) => item.checked = font_flags.2,
            Some(Cmd::FontSmooth) => {
                item.checked = font_flags.3;
                item.enabled = font_flags.4;
            }
            Some(Cmd::Depth(d)) => item.checked = d == depth,
            Some(Cmd::PicMode(m)) => item.checked = m == rgb,
            Some(c) if rgb && rgb_unready(c) => item.enabled = false,
            Some(Cmd::PrefHandle) => item.checked = flags.0,
            Some(Cmd::PrefCoords) => item.checked = flags.1,
            Some(Cmd::PrefFastFeedback) => item.checked = flags.2,
            Some(Cmd::TogglePanel) => item.checked = flags.3,
            Some(Cmd::ToggleStatus) => item.checked = flags.4,
            Some(Cmd::Cycle) => item.checked = flags.5,
            Some(Cmd::PaintCursor) => item.checked = flags.6,
            Some(Cmd::Dither) => item.checked = dither,
            Some(Cmd::Magnifier) => item.checked = mag_on,
            Some(Cmd::PixelGrid) => item.checked = pixel_grid,
            Some(Cmd::AnimPanel) => item.checked = anim_panel,
            Some(Cmd::LightTableOn) => item.checked = lt.0,
            Some(Cmd::LightTableDim) => item.checked = lt.1,
            Some(Cmd::LightTableLayer(i)) => item.checked = lt.2[i as usize],
            Some(Cmd::AnimBrushUse)
            | Some(Cmd::AnimBrushSave)
            | Some(Cmd::AnimBrushSettings)
            | Some(Cmd::AnimBrushFree) => item.enabled = has_anim_brush,
            Some(Cmd::AnimBrushPickup)
            | Some(Cmd::PlayRange)
            | Some(Cmd::Play)
            | Some(Cmd::PlayOnce)
            | Some(Cmd::PingPong) => item.enabled = multi,
            Some(Cmd::Redo) => item.enabled = can_redo,
            Some(Cmd::StencilRemake) => item.enabled = colors_made,
            Some(Cmd::CropToBrush) => item.enabled = can_crop,
            Some(Cmd::Delete | Cmd::Cut) => item.enabled = can_delete,
            Some(Cmd::StencilReverse) | Some(Cmd::StencilFree) => item.enabled = fx.0,
            Some(Cmd::StencilOn) => {
                item.enabled = fx.0;
                item.checked = fx.0 && fx.1;
            }
            Some(Cmd::StencilPaint) => item.checked = fx.2,
            Some(Cmd::StencilShow) => {
                item.enabled = fx.0;
                item.checked = fx.3;
            }
            Some(Cmd::BgFree) | Some(Cmd::BgLockFg) => item.enabled = fx.4,
            Some(Cmd::BgFix) => item.checked = fx.4,
            Some(Cmd::AntiAlias(i)) => {
                item.checked = [AntiAlias::None, AntiAlias::Low, AntiAlias::High][i as usize] == fx.5
            }
            Some(Cmd::ProcessOn) => item.checked = fx.6,
            Some(Cmd::Process(i)) => {
                item.checked = [Process::Tint, Process::Hue, Process::Value][i as usize] == fx.7
            }
            Some(Cmd::TranslucencyOn) => item.checked = translucent,
            Some(Cmd::PerspDo) => item.checked = persp_on,
            Some(Cmd::BrushSave) => item.enabled = brush,
            _ => {}
        });
    }

    /// The brush painting uses now (`curob`).
    pub fn cur_brush(&self) -> &Brush {
        if self.pen == USER_BRUSH {
            self.brush.as_ref().unwrap_or(&self.pen_brush)
        } else {
            &self.pen_brush
        }
    }

    pub fn brush_defined(&self) -> bool {
        self.brush.is_some()
    }

    /// Makes a built-in pen or the brush current (`SelPen`).
    pub fn sel_pen(&mut self, n: i32) {
        let mut n = n;
        if n == USER_BRUSH {
            if !self.brush_defined() {
                return;
            }
        } else {
            if n == 0 {
                self.pen_brush = Brush::one_bit();
            } else {
                let (t, mut size) = (pen_type(n), pen_size(n));
                match t {
                    ROUND_B => {
                        size = size.min(50);
                        let r = self.fmt.vy(size);
                        self.pen_brush = Brush::round(self.fmt.px(r), self.fmt.py(r).max(1));
                    }
                    SQUARE_B => {
                        size = size.min(100);
                        let s = self.fmt.vy(size);
                        self.pen_brush = Brush::square(self.fmt.px(s), self.fmt.py(s));
                    }
                    DOT_B => {
                        size = size.clamp(1, 6);
                        self.pen_brush = Brush::dots(size);
                    }
                    _ => {}
                }
                n = (n & 0xf000) | size;
            }
            if self.pen == USER_BRUSH {
                self.pen = n;
                self.set_mode_menu(1);
            }
        }
        self.pen = n;
        if n != USER_BRUSH {
            self.last_pen = n;
        }
        self.sync_menus();
    }

    /// Picks a pen from the control panel or a key (`CPChgPen`).
    pub fn cp_chg_pen(&mut self, new: i32) {
        if new != USER_BRUSH
            && (self.imode == IMode::Null || self.last_perm.desc().flags & NOBR != 0)
        {
            self.new_imode(IMode::Shade);
        }
        self.sel_pen(new);
    }

    /// Back to the last brush picked up (`UserBr`).
    pub fn user_br(&mut self) {
        if !self.brush_defined() {
            return;
        }
        self.cp_chg_pen(USER_BRUSH);
        self.restore_brush();
        self.set_mode_menu(0);
        self.new_imode(IMode::Shade);
    }

    fn inc_pen(&mut self) {
        let p = if self.pen > 0 {
            self.pen + 1
        } else {
            round_b(1)
        };
        self.cp_chg_pen(p);
    }

    fn dec_pen(&mut self) {
        if self.pen > 0 && pen_size(self.pen) > 1 {
            self.cp_chg_pen(self.pen - 1);
        } else {
            self.cp_chg_pen(0);
        }
    }

    fn half(&mut self) {
        if self.pen == USER_BRUSH {
            self.br_half();
        } else if self.pen > 0 {
            self.cp_chg_pen((self.pen & 0xf000) | (pen_size(self.pen) >> 1));
        }
    }

    fn dubl(&mut self) {
        if self.pen == USER_BRUSH {
            self.br_dubl();
        } else if self.pen > 0 {
            self.cp_chg_pen((self.pen & 0xf000) | (pen_size(self.pen) << 1).max(1));
        }
    }

    pub fn set_air_rad(&mut self, n: i32) {
        self.ab_radius = n.clamp(1, 100);
    }

    // ------------------------------------------------------------------
    // Brush transformations (BRXFORM.C)
    // ------------------------------------------------------------------

    /// Keeps the untransformed brush so repeated transforms start from it
    /// (`SaveBrush`).
    fn save_brush(&mut self, xf: Xform) -> bool {
        if self.brush.is_none() {
            return false;
        }
        if self.xform != xf || self.orig_brush.is_none() {
            self.orig_brush = self.brush.clone();
        }
        self.xform = xf;
        true
    }

    /// Back to the brush before the transform in progress (`RestoreBrush`).
    pub fn restore_brush(&mut self) {
        if self.xform == Xform::None {
            return;
        }
        if let Some(o) = self.orig_brush.take() {
            self.brush = Some(o);
        }
        if self.xform == Xform::Stretched {
            self.cel_unstretch();
        }
        self.xform = Xform::None;
    }

    pub(crate) fn clear_br_xform(&mut self) {
        self.orig_brush = None;
        self.xform = Xform::None;
    }

    fn with_brush(&mut self, f: impl FnOnce(&Brush) -> Brush) {
        if self.pen != USER_BRUSH {
            return;
        }
        if let Some(b) = self.brush.as_ref() {
            let nb = f(b);
            self.brush = Some(nb);
        }
    }

    pub fn br_flip_x(&mut self) {
        self.cel_op(CelOp::FlipX);
        self.with_brush(|b| b.flip_x());
        if let Some(o) = self.orig_brush.as_mut() {
            *o = o.flip_x();
        }
    }

    pub fn br_flip_y(&mut self) {
        self.cel_op(CelOp::FlipY);
        self.with_brush(|b| b.flip_y());
        if let Some(o) = self.orig_brush.as_mut() {
            *o = o.flip_y();
        }
    }

    pub fn br_rot90(&mut self) {
        if self.pen != USER_BRUSH {
            return;
        }
        self.clear_br_xform();
        self.cel_op(CelOp::Rot90);
        self.with_brush(|b| b.rot90());
    }

    /// Stretches the brush to w by h, from its original (`StrBrTo`).
    fn str_br_to(&mut self, w: i32, h: i32) {
        if self.pen != USER_BRUSH {
            return;
        }
        if w < 1 || h < 1 || w * h > self.canvas.w * self.canvas.h / 2 {
            return;
        }
        if !self.save_brush(Xform::Stretched) {
            return;
        }
        if let Some(o) = &self.orig_brush {
            self.brush = Some(o.stretch(w, h));
        }
        self.cel_op(CelOp::Stretch(w, h));
    }

    fn br_dims(&self) -> (i32, i32) {
        self.brush.as_ref().map_or((0, 0), |b| (b.w(), b.h()))
    }

    pub fn br_half(&mut self) {
        let (w, h) = self.br_dims();
        self.str_br_to(w / 2, h / 2);
    }
    pub fn br_dubl(&mut self) {
        let (w, h) = self.br_dims();
        self.str_br_to(w * 2, h * 2);
    }
    pub fn br_dubl_x(&mut self) {
        let (w, h) = self.br_dims();
        self.str_br_to(w * 2, h);
    }
    pub fn br_dubl_y(&mut self) {
        let (w, h) = self.br_dims();
        self.str_br_to(w, h * 2);
    }

    pub fn br_bg_to_fg(&mut self) {
        let (bg, fg) = (self.ps.bg, self.ps.fg);
        self.with_brush(|b| b.map_color(bg, fg));
    }

    pub fn br_remap(&mut self) {
        let (old, new, n) = (self.load_br_colors, self.colors, self.n_colors);
        self.with_brush(|b| b.remap(&old, &new, n));
        self.load_br_colors = self.colors;
    }

    // ------------------------------------------------------------------
    // Undo, clear, spare (MAINMAG.C, SPARE.C)
    // ------------------------------------------------------------------

    /// Makes the last change permanent: what Undo will go back to
    /// (`UndoSave`).
    /// What changed since the last time is recorded as an undo step
    /// (`history.rs`).
    pub fn undo_save(&mut self) {
        self.checkpoint();
        self.undo_reset();
    }

    /// Undoing (or redoing) a resize: the rest changes size back.
    pub(crate) fn swap_resize(&mut self, x: &mut ResizeUndo) {
        std::mem::swap(&mut self.spare, &mut x.spare);
        if x.frames.len() == self.anim.frames.len() {
            std::mem::swap(&mut self.anim.frames, &mut x.frames);
        }
        std::mem::swap(&mut self.stencil, &mut x.stencil);
        std::mem::swap(&mut self.fixed_bg, &mut x.fixed_bg);
        let sym = (self.sym.cx, self.sym.cy);
        (self.sym.cx, self.sym.cy) = x.sym;
        x.sym = sym;
        self.fix_mag();
    }

    pub fn clear_to_bg(&mut self) {
        self.undo_save();
        if let Some(f) = self.fixed_bg.clone().filter(|f| f.w == self.canvas.w && f.h == self.canvas.h) {
            // A fixed background stays (Effect ▸ Background ▸ Fix).
            self.canvas.pixels.copy_from_slice(&f.pixels);
            return;
        }
        let bg = self.ps.bg;
        self.canvas.fill(bg);
    }

    fn alloc_spare(&mut self) {
        if self.spare.is_none() {
            self.spare = Some(Bitmap::new(self.canvas.w, self.canvas.h, 0));
        }
    }

    pub fn swap_spare(&mut self) {
        self.alloc_spare();
        if let Some(sp) = &self.spare
            && (sp.w != self.canvas.w || sp.h != self.canvas.h)
            && self.n_frames() > 1
        {
            let (w, h) = (sp.w, sp.h);
            self.message(
                &format!(" The spare page is {w} × {h}, not the animation's size."),
                "Camera Move can film it; it can't be swapped in.",
            );
            return;
        }
        self.undo_save();
        self.kill_ccyc();
        if let Some(sp) = self.spare.as_mut() {
            std::mem::swap(&mut self.canvas, sp);
        }
        let tmp = self.spare_xpc;
        self.spare_xpc = self.ps.bg;
        if !self.new_spare {
            self.cp_chg_bg(tmp);
        }
        self.new_spare = false;
        self.undo_save();
    }

    pub fn copy_to_spare(&mut self) {
        self.alloc_spare();
        self.undo_save();
        self.spare = Some(self.canvas.clone());
        self.spare_xpc = self.ps.bg;
        self.new_spare = false;
    }

    /// Merges the spare into the picture, in front of it (the spare's
    /// background left out) or behind it (only into the picture's
    /// background) (`MergeSpare`).
    pub fn merge_spare(&mut self, in_front: bool) {
        if self.spare.is_none() {
            return;
        }
        self.undo_save();
        let Some(sp) = self.spare.as_ref() else {
            return;
        };
        let (sxpc, xpc) = (self.spare_xpc, self.ps.bg);
        // Corner to corner, where a larger spare page and the picture meet.
        let (w, h) = (self.canvas.w.min(sp.w), self.canvas.h.min(sp.h));
        for y in 0..h {
            for x in 0..w {
                let s = sp.pixels[(y * sp.w + x) as usize];
                let d = &mut self.canvas.pixels[(y * self.canvas.w + x) as usize];
                let take = if in_front { s != sxpc } else { *d == xpc };
                if take {
                    *d = s;
                }
            }
        }
    }

    /// A picture on the spare page (any size: Camera Move films it).
    pub fn set_spare(&mut self, bm: Bitmap) {
        self.spare = Some(bm);
        self.spare_xpc = self.ps.bg;
        self.new_spare = false;
        self.ps.rub = None;
    }

    // ------------------------------------------------------------------
    // Grid and constraint (PAINTW.C)
    // ------------------------------------------------------------------

    pub fn set_grid_xy(&mut self, gx: i32, gy: i32) {
        self.grid = (gx.max(1), gy.max(1));
    }

    pub fn gridify(&self, x: &mut i32, y: &mut i32) {
        if self.gridded && self.grid_on {
            let (gx, gy) = self.grid;
            let mut rx = *x - self.grid_org.0 + gx / 2;
            if rx < 0 {
                rx -= gx;
            }
            *x = self.grid_org.0 + (rx / gx) * gx;
            let mut ry = *y - self.grid_org.1 + gy / 2;
            if ry < 0 {
                ry -= gy;
            }
            *y = self.grid_org.1 + (ry / gy) * gy;
        }
    }

    fn tog_grid_fixed(&mut self) {
        self.grid_on = !self.grid_on;
        if self.grid_on {
            let (mut tx, mut ty) = self.pnts[M];
            let save = self.gridded;
            self.gridded = true;
            self.gridify(&mut tx, &mut ty);
            self.gridded = save;
            self.grid_org.0 += self.pnts[M].0 - tx;
            self.grid_org.1 += self.pnts[M].1 - ty;
        }
    }

    /// Holding shift while drawing locks to the first direction moved
    /// (`Constrain`).
    fn constrain(&mut self, px: &mut i32, py: &mut i32) {
        if self.flags & NOCON != 0 {
            self.cons_state = 0;
            return;
        }
        match self.cons_state {
            0 => {
                if self.shift {
                    self.con_start = (*px, *py);
                    self.cons_state = 1;
                }
            }
            1 => {
                let (dx, dy) = (*px - self.con_start.0, *py - self.con_start.1);
                if dx != 0 || dy != 0 {
                    self.cons_state = if dx == 0 {
                        3
                    } else if dy == 0 {
                        2
                    } else {
                        0
                    };
                }
            }
            s => {
                if !self.shift {
                    self.cons_state = 0;
                } else if s == 2 {
                    *py = self.con_start.1;
                } else {
                    *px = self.con_start.0;
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Painting through symmetry
    // ------------------------------------------------------------------

    fn ctx_parts(&self, pen0: bool) -> (Rect, bool) {
        (self.clip(), pen0 || self.pen == 0)
    }

    /// Paints `op` into the picture at every symmetry position
    /// (`SymPts`), then steps the cycle color.
    fn sym_pts(&mut self, op: Op) {
        let np = self.imode.desc().npts;
        let sets = if self.flags & NOSYM != 0 {
            vec![self.pnts[..np].to_vec()]
        } else {
            self.sym.positions(&self.pnts[..np], self.fmt.aspect())
        };
        for set in sets {
            let mut p = self.pnts;
            p[..np].copy_from_slice(&set);
            self.paint_op(op, &p);
        }
        if op == Op::Splat {
            self.note_stamp(self.pnts[M]);
        }
        self.cyc_paint_step();
        self.after_stamp();
    }

    /// Gives the paint state what the color-mixing modes and Rubthru
    /// read: the palette and the spare page.
    fn prep_paint(&mut self) {
        self.sync_fx();
        let cols = self.colors;
        self.ps.set_palette(&cols[..self.n_colors]);
        // An RGB picture shades along the range's colors.
        let ramp = self.rgb.then(|| {
            let (a, b) = (self.ps.shade_low as usize, self.ps.shade_high as usize);
            let (lo, hi) = (a.min(b).min(MAX_COLORS - 1), a.max(b).min(MAX_COLORS - 1));
            cols[lo..=hi].to_vec()
        });
        self.ps.set_shade_ramp(ramp);
        if self.ps.mode == PaintMode::Rubthru && self.ps.rub.is_none() {
            // Rubthru shows the spare page where it lines up with the
            // picture.
            let (w, h) = (self.canvas.w, self.canvas.h);
            self.ps.rub = self.spare.as_ref().map(|s| {
                let mut r = Bitmap::new(w, h, self.spare_xpc);
                for y in 0..h.min(s.h) {
                    for x in 0..w.min(s.w) {
                        r.pixels[(y * w + x) as usize] = s.pixels[(y * s.w + x) as usize];
                    }
                }
                std::sync::Arc::new(r)
            });
        }
    }

    /// Paints `op` once into the picture.
    pub(crate) fn paint_op(&mut self, op: Op, p: &Pts) {
        if self.stencil_painting {
            self.paint_stencil_op(op, p);
            return;
        }
        self.prep_paint();
        self.paint_op_inner(op, p);
        if self.ps.fx.aa != AntiAlias::None {
            self.ps.antialias(&mut self.canvas);
        }
    }

    /// Stencil ▸ Paint: the operation marks protected pixels instead.
    fn paint_stencil_op(&mut self, op: Op, p: &Pts) {
        let (w, h) = (self.canvas.w, self.canvas.h);
        let mut arc = self
            .stencil
            .take()
            .unwrap_or_else(|| Arc::new(Bitmap::new(w, h, 0)));
        let mask = Arc::make_mut(&mut arc);
        let mut ps = PaintState::new(2);
        ps.mode = PaintMode::Color;
        ps.fg = 1;
        ps.bg = 0;
        ps.erasing = self.ps.erasing;
        let brush = if self.pen == USER_BRUSH {
            self.brush.clone().unwrap_or_else(|| self.pen_brush.clone())
        } else {
            self.pen_brush.clone()
        };
        let (clip, pen0) = self.ctx_parts(false);
        let c = Ctx {
            clip,
            brush: &brush,
            pen0,
            xshft: self.fmt.xshft,
            yshft: self.fmt.yshft,
            was_shift: self.was_shift,
            fill: None,
            spacing: self.spacing(),
            seed: self.rng | 1,
            tolerance: self.fill_tolerance(),
        };
        draw::apply(mask, &mut ps, &c, op, p);
        self.stencil = Some(arc);
    }

    fn paint_op_inner(&mut self, op: Op, p: &Pts) {
        let (clip, pen0) = self.ctx_parts(false);
        let brush = if self.pen == USER_BRUSH {
            self.brush.clone().unwrap_or_else(|| self.pen_brush.clone())
        } else {
            self.pen_brush.clone()
        };
        // In Perspective, the brush as turned in 3D, placed for where it
        // lands.
        let brush = if self.persp_on && self.pen == USER_BRUSH {
            match perspective::perspective_brush(&brush, &self.persp, p[M]) {
                Some(b) => b,
                None => return,
            }
        } else {
            brush
        };
        // The Pattern fill's own pattern, when From Brush or Load Pattern
        // made one.
        let pattern = self.fill_pattern.clone().filter(|_| self.fill_type.style == FillStyle::Pattern);
        let c = Ctx {
            clip,
            brush: &brush,
            pen0,
            xshft: self.fmt.xshft,
            yshft: self.fmt.yshft,
            was_shift: self.was_shift,
            fill: Some(&self.fill_source(pattern.as_ref().unwrap_or(&brush), None)),
            spacing: self.spacing(),
            seed: self.rng | 1,
            tolerance: self.fill_tolerance(),
        };
        self.ps.painting = true;
        if self.fill_type.needs_direction()
            && !self.ps.erasing
            && let Some(spans) = draw::filled_spans(&self.canvas, &self.ps, &c, op, p)
        {
            // Wait for the direction before filling.
            if !spans.is_empty() {
                let pf = self.pending_fill.get_or_insert_with(|| {
                    let from = filltype::spans_center(&spans);
                    PendingFill {
                        sets: Vec::new(),
                        from,
                        to: from,
                    }
                });
                pf.sets.push(spans);
            }
            return;
        }
        draw::apply(&mut self.canvas, &mut self.ps, &c, op, p);
    }

    /// What a fill paints with now.
    fn fill_source<'a>(&self, brush: &'a Brush, dir: Option<((i32, i32), (i32, i32))>) -> FillSource<'a> {
        FillSource {
            fill: self.fill_type,
            low: self.ps.shade_low,
            high: self.ps.shade_high,
            ramp: self.rgb.then(|| self.gradient_ramp()),
            brush: Some(brush),
            dir,
            seed: self.rng | 1,
        }
    }

    /// An RGB picture's gradient: 256 steps through the colors of the
    /// range's slots, blended between them (DeluxePaint V's 24-bit
    /// gradients need no colors in between in the palette).
    fn gradient_ramp(&self) -> Vec<Pixel> {
        self.ramp_between(self.ps.shade_low as usize, self.ps.shade_high as usize)
    }

    /// `gradient_ramp` for the slots a..=b.
    pub fn ramp_between(&self, a: usize, b: usize) -> Vec<Pixel> {
        self.ramp_steps(a, b, 256)
    }

    /// The colors of slots a..=b blended in `steps` steps, first to last.
    fn ramp_steps(&self, a: usize, b: usize, steps: usize) -> Vec<Pixel> {
        let (lo, hi) = (a.min(b).min(MAX_COLORS - 1), a.max(b).min(MAX_COLORS - 1));
        let cols = &self.colors[lo..=hi];
        if cols.len() == 1 || steps < 2 {
            return vec![cols[0]];
        }
        (0..steps)
            .map(|i| {
                let t = i as f32 / (steps - 1) as f32 * (cols.len() - 1) as f32;
                let j = (t.floor() as usize).min(cols.len() - 2);
                let f = t - j as f32;
                let mix = |s: u32| {
                    let (p, q) = ((cols[j] >> s & 255) as f32, (cols[j + 1] >> s & 255) as f32);
                    ((p + (q - p) * f).round() as u32) << s
                };
                mix(16) | mix(8) | mix(0)
            })
            .collect()
    }

    /// The brush Brush and Pattern fills use: the user's brush, or for
    /// Pattern the pattern made with From Brush (DeluxePaint V).
    fn fill_brush(&self) -> Brush {
        if self.fill_type.style == FillStyle::Pattern
            && let Some(p) = &self.fill_pattern
        {
            return p.clone();
        }
        self.brush.clone().unwrap_or_else(|| self.pen_brush.clone())
    }

    /// Paints the waiting gradient fill into `bm` with its direction
    /// ending at `to`. Each symmetry copy keeps the same direction.
    fn paint_pending(&self, bm: &mut Bitmap, clip: Rect, pf: &PendingFill) {
        let brush = self.fill_brush();
        let d = (pf.to.0 - pf.from.0, pf.to.1 - pf.from.1);
        for set in &pf.sets {
            let from = filltype::spans_center(set);
            let src = self.fill_source(&brush, Some((from, (from.0 + d.0, from.1 + d.1))));
            filltype::fill_spans(bm, &clip, set, &src);
        }
    }

    /// The waiting fill and its directional line, as feedback.
    pub fn show_pending(&self, bm: &mut Bitmap) -> bool {
        let Some(pf) = &self.pending_fill else {
            return false;
        };
        self.paint_pending(bm, self.clip(), pf);
        draw::xor_line(bm, &self.clip(), self.xor_n(), pf.from, pf.to);
        true
    }

    /// Points the waiting fill's direction at window point (x, y).
    pub fn pending_move(&mut self, x: i32, y: i32) {
        let Some(pane) = self.pane_at(x, y) else { return };
        let p = self.to_canvas(pane, x, y);
        if let Some(pf) = self.pending_fill.as_mut() {
            pf.to = p;
        }
    }

    /// The spacing lines and outlines use.
    pub fn spacing(&self) -> draw::Spacing {
        match self.spacing_kind {
            1 => draw::Spacing::NTotal(self.n_total),
            2 => draw::Spacing::EveryNth(self.nth),
            3 => draw::Spacing::Airbrush(self.air_sprays, self.ab_radius),
            _ => draw::Spacing::Continuous,
        }
    }

    pub(crate) fn show_form(&mut self, kind: FormKind, ctls: Vec<Ctl>) {
        self.abort_imode();
        if self.inside {
            self.leave_w();
        }
        self.requester = Some(Requester::Form(FormReq::new(self, kind, ctls)));
    }

    /// The Spacing requester (right-click a line, curve or outline tool).
    pub fn show_spacing(&mut self) {
        let ctls = vec![
            Ctl::Choice {
                label: "Spacing",
                options: &["Continuous", "N Total", "Every Nth", "Airbrush"],
                value: self.spacing_kind,
            },
            Ctl::Number {
                label: "N Total",
                value: self.n_total,
                min: 1,
                max: 999,
                slider: false,
            },
            Ctl::Number {
                label: "Every Nth",
                value: self.nth,
                min: 1,
                max: 100,
                slider: false,
            },
            Ctl::Number {
                label: "Sprays",
                value: self.air_sprays,
                min: 1,
                max: 20,
                slider: false,
            },
        ];
        self.show_form(FormKind::Spacing, ctls);
    }

    /// The Airbrush Settings requester (right-click the airbrush).
    pub fn show_airbrush(&mut self) {
        let ctls = vec![
            Ctl::Choice {
                label: "Type",
                options: &["Old Style", "Standard"],
                value: self.air_standard as usize,
            },
            Ctl::Number {
                label: "Radius",
                value: self.ab_radius,
                min: 1,
                max: 100,
                slider: true,
            },
            Ctl::Number {
                label: "Flow",
                value: self.air_flow,
                min: 1,
                max: 100,
                slider: true,
            },
        ];
        self.show_form(FormKind::Airbrush, ctls);
    }

    /// The Gridding requester (right-click the grid tool).
    pub fn show_grid(&mut self) {
        let ctls = vec![
            Ctl::Number {
                label: "X spacing",
                value: self.grid.0,
                min: 1,
                max: 400,
                slider: false,
            },
            Ctl::Number {
                label: "Y spacing",
                value: self.grid.1,
                min: 1,
                max: 400,
                slider: false,
            },
            Ctl::Action { label: "Adjust…" },
        ];
        self.show_form(FormKind::Grid, ctls);
    }

    /// Takes a settings dialog's values; `action` is the row of an action
    /// button that closed it.
    pub fn apply_form(&mut self, f: &FormReq, action: Option<usize>) {
        if f.kind.is_anim() {
            self.apply_anim_form(f);
            return;
        }
        match f.kind {
            FormKind::Spacing => {
                self.spacing_kind = f.choice(0);
                self.n_total = f.number(1);
                self.nth = f.number(2);
                self.air_sprays = f.number(3);
            }
            FormKind::Airbrush => {
                self.air_standard = f.choice(0) == 1;
                self.set_air_rad(f.number(1));
                self.air_flow = f.number(2);
            }
            FormKind::CanvasSize => {
                let (w, h) = (f.number(0), f.number(1));
                let ox = resize::anchor_offset(self.canvas.w, w, f.choice(2));
                let oy = resize::anchor_offset(self.canvas.h, h, f.choice(3));
                self.resize_all(w, h, |bm, fill, _| resize::canvas_size(bm, w, h, ox, oy, fill));
            }
            FormKind::Scale => {
                let (w, h) = (f.number(0), f.number(1));
                let smooth = f.choice(3) == 1;
                let (pal, n, rgb) = (self.colors, self.n_colors, self.rgb);
                self.resize_all(w, h, |bm, _, mask| {
                    if smooth && !mask {
                        resize::scale_smooth(bm, w, h, (!rgb).then_some(&pal[..n]))
                    } else {
                        resize::scale_sharp(bm, w, h)
                    }
                });
            }
            FormKind::Perspective => {
                self.persp_step = f.number(0) as f32;
                self.persp.dist = f.number(1) as f32;
                self.persp.z = f.number(2) as f32;
            }
            FormKind::Translucency => {
                self.translucency = f.number(0) as u8;
                self.translucent_on = true;
            }
            FormKind::Grid => {
                if action.is_some() {
                    // Adjust: set the grid by dragging on the picture.
                    self.new_imode(IMode::GridSpec);
                } else {
                    self.set_grid_xy(f.number(0), f.number(1));
                }
            }
            _ => {}
        }
    }

    /// Hands the Effect menu's settings to the paint state.
    pub fn sync_fx(&mut self) {
        let base = self.ps.fx.base.take();
        self.ps.fx = Effects {
            stencil: self
                .stencil
                .clone()
                .filter(|s| self.stencil_on && !self.stencil_painting && s.w == self.canvas.w && s.h == self.canvas.h),
            fixed: self
                .fixed_bg
                .clone()
                .filter(|f| f.w == self.canvas.w && f.h == self.canvas.h),
            process: self.process_on.then_some(self.process),
            translucency: if self.translucent_on { self.translucency } else { 0 },
            aa: self.aa,
            texture: self.texture.clone().filter(|_| self.texture_on),
            media: self.media,
            base,
        };
    }

    /// Whether the stencil overlay shows (Show, or while painting it).
    pub fn stencil_visible(&self) -> bool {
        self.stencil.is_some() && (self.stencil_show || self.stencil_painting)
    }

    pub fn show_make_stencil(&mut self) {
        self.abort_imode();
        if self.inside {
            self.leave_w();
        }
        self.requester = Some(Requester::make_stencil(self));
    }

    /// A stencil of every pixel in the locked colors (Make).
    pub fn make_stencil(&mut self, locked: [bool; 256]) {
        let mut mask = Bitmap::new(self.canvas.w, self.canvas.h, 0);
        for (m, &p) in mask.pixels.iter_mut().zip(&self.canvas.pixels) {
            *m = locked.get(p as usize).copied().unwrap_or(false) as Pixel;
        }
        self.stencil = Some(Arc::new(mask));
        self.stencil_colors = Some(Box::new(locked));
        self.stencil_rgb = None;
        self.stencil_on = true;
        self.stencil_painting = false;
    }

    /// An RGB picture's stencil of every pixel in the locked colors
    /// (Make, DeluxePaint V's 24-bit requester).
    pub fn make_stencil_rgb(&mut self, st: RgbStencil) {
        self.stencil = Some(Arc::new(st.mask(&self.canvas)));
        self.stencil_rgb = Some(st);
        self.stencil_colors = None;
        self.stencil_on = true;
        self.stencil_painting = false;
    }

    /// Makes the stencil again from its colors, taking in new paint.
    pub fn remake_stencil(&mut self) {
        if let Some(st) = self.stencil_rgb.clone() {
            self.make_stencil_rgb(st);
        } else if let Some(c) = self.stencil_colors.as_deref().copied() {
            self.make_stencil(c);
        }
    }

    /// The stencil the picture shows: the Make Stencil requester's
    /// preview while Show is on there, else the stencil when shown.
    pub fn shown_stencil(&self) -> Option<&Bitmap> {
        if let Some(Requester::Stencil(q)) = &self.requester
            && let Some(p) = q.preview()
        {
            return Some(p);
        }
        self.stencil.as_deref().filter(|_| self.stencil_visible())
    }

    fn reverse_stencil(&mut self) {
        if let Some(mut st) = self.stencil_rgb.clone() {
            st.invert = !st.invert;
            self.make_stencil_rgb(st);
        } else if let Some(c) = self.stencil_colors.as_deref().copied() {
            self.make_stencil(c.map(|b| !b));
        } else if let Some(s) = self.stencil.as_mut() {
            for p in Arc::make_mut(s).pixels.iter_mut() {
                *p = (*p == 0) as Pixel;
            }
        }
    }

    /// Stencil ▸ Paint: paint the protected area with the brush; choose it
    /// again to use it.
    fn toggle_stencil_paint(&mut self) {
        self.stencil_painting = !self.stencil_painting;
        if self.stencil_painting {
            // A painted stencil is by area, not color.
            self.stencil_colors = None;
            self.stencil_rgb = None;
            let (w, h) = (self.canvas.w, self.canvas.h);
            if self.stencil.as_ref().is_none_or(|s| s.w != w || s.h != h) {
                self.stencil = Some(Arc::new(Bitmap::new(w, h, 0)));
            }
        }
        self.stencil_on = true;
    }

    /// Lock FG: protects what was painted since the background was fixed.
    fn lock_fg(&mut self) {
        let Some(f) = self.fixed_bg.clone() else { return };
        if f.w != self.canvas.w || f.h != self.canvas.h {
            return;
        }
        let mut mask = Bitmap::new(f.w, f.h, 0);
        for ((m, &p), &q) in mask.pixels.iter_mut().zip(&self.canvas.pixels).zip(&f.pixels) {
            *m = (p != q) as Pixel;
        }
        self.stencil = Some(Arc::new(mask));
        self.stencil_colors = None;
        self.stencil_rgb = None;
        self.stencil_on = true;
    }

    /// A newly picked-up brush loses what the effects keep out of it:
    /// colors the stencil locked, and pixels of the fixed background.
    fn mask_picked_brush(&self, b: &mut Brush, origin: (i32, i32)) {
        let locked = self.stencil_colors.as_deref().filter(|_| self.stencil_on);
        let locked_rgb = self.stencil_rgb.as_ref().filter(|_| self.stencil_on);
        let fixed = self.fixed_bg.as_ref();
        if locked.is_none() && locked_rgb.is_none() && fixed.is_none() {
            return;
        }
        let xpc = b.xpcolor;
        for y in 0..b.h() {
            for x in 0..b.w() {
                let c = b.pict.get(x, y);
                let (px, py) = (origin.0 + x, origin.1 + y);
                let gone = locked.is_some_and(|l| l.get(c as usize).copied().unwrap_or(false))
                    || locked_rgb.is_some_and(|l| l.locks(c & 0xffffff))
                    || fixed.is_some_and(|f| f.in_bounds(px, py) && f.get(px, py) == c);
                if gone {
                    b.pict.set(x, y, xpc);
                }
            }
        }
        b.remask();
    }

    pub fn show_translucency(&mut self) {
        let ctls = vec![Ctl::Number {
            label: "Percent",
            value: self.translucency as i32,
            min: 0,
            max: 100,
            slider: true,
        }];
        self.show_form(FormKind::Translucency, ctls);
    }

    // ---- Perspective (Effect ▸ Perspective) ----

    /// Do: Perspective mode on or off. It turns the user brush.
    pub fn toggle_persp(&mut self) {
        self.persp_on = !self.persp_on;
        self.persp_centering = false;
        let (w, h) = (self.canvas.w as f32, self.canvas.h as f32);
        let (cx, cy) = self.persp.center;
        if self.persp_on && (cx <= 0.0 || cy <= 0.0 || cx >= w || cy >= h) {
            self.persp.center = (w / 2.0, h / 2.0);
        }
        if self.persp_on && self.pen != USER_BRUSH && self.brush_defined() {
            self.user_br();
        }
    }

    /// Reset: the brush flat again; `all` also restores the distance (and
    /// the center, as Shift-keypad 0 does).
    pub fn persp_reset(&mut self, all: bool) {
        let p = &mut self.persp;
        (p.rx, p.ry, p.rz, p.z) = (0.0, 0.0, 0.0, 0.0);
        if all {
            p.dist = 800.0;
            p.center = (self.canvas.w as f32 / 2.0, self.canvas.h as f32 / 2.0);
        }
    }

    /// A key in Perspective mode (the keypad's, or the main digits
    /// standing in for it). Returns whether it was one.
    fn persp_key(&mut self, c: char, pad: bool) -> bool {
        // Shifted main-row digits arrive as their symbols.
        let (c, shifted) = match "!@#$%^&*()".find(c) {
            Some(i) => (b"1234567890"[i] as char, true),
            None => (c, self.shift),
        };
        let step = if shifted { self.persp_step } else { 5.0 };
        let p = &mut self.persp;
        let wrap = |a: f32| (a + 180.0).rem_euclid(360.0) - 180.0;
        match c {
            '7' => p.rx = wrap(p.rx - step),
            '8' => p.rx = wrap(p.rx + step),
            '4' => p.ry = wrap(p.ry - step),
            '5' => p.ry = wrap(p.ry + step),
            '1' => p.rz = wrap(p.rz - step),
            '2' => p.rz = wrap(p.rz + step),
            '9' => p.rx = 0.0,
            '6' => p.ry = 0.0,
            '3' => p.rz = 0.0,
            '0' => self.persp_reset(shifted),
            '.' => self.persp_centering = true,
            '-' => self.persp_fill_screen(),
            // Along the brush's depth, and the eye's distance.
            ';' => p.z -= if shifted { 50.0 } else { 10.0 },
            ':' => p.z -= 50.0,
            '\'' => p.z += if shifted { 50.0 } else { 10.0 },
            '"' => p.z += 50.0,
            // The keypad's / and *: the eye nearer and farther.
            '/' if pad => p.dist = (p.dist / 1.25).max(50.0),
            '*' if pad => p.dist = (p.dist * 1.25).min(20000.0),
            _ => return false,
        }
        true
    }

    /// Fill Screen: the brush's plane, tiled with the brush, over the
    /// whole picture.
    pub fn persp_fill_screen(&mut self) {
        if !self.brush_defined() {
            return;
        }
        let brush = self.brush.clone().unwrap();
        let at = self.pnts[M];
        let b = perspective::perspective_fill(&brush, &self.persp, at, self.canvas.w, self.canvas.h);
        self.undo_save();
        self.prep_paint();
        self.ps.painting = true;
        let clip = self.clip();
        let mode = self.ps.mode;
        if self.pen != USER_BRUSH {
            self.ps.mode = PaintMode::Mask;
        }
        self.ps.paint_brush(&mut self.canvas, &clip, &b, 0, 0);
        self.ps.mode = mode;
        self.ps.antialias(&mut self.canvas);
    }

    /// Where the pointer sets the perspective center (Center).
    pub fn set_persp_center(&mut self, p: (i32, i32)) {
        self.persp.center = (p.0 as f32, p.1 as f32);
        self.persp_centering = false;
    }

    pub fn show_persp_settings(&mut self) {
        let ctls = vec![
            Ctl::Number {
                label: "Angle step",
                value: self.persp_step as i32,
                min: 1,
                max: 180,
                slider: false,
            },
            Ctl::Number {
                label: "Distance",
                value: self.persp.dist as i32,
                min: 50,
                max: 20000,
                slider: false,
            },
            Ctl::Number {
                label: "Depth",
                value: self.persp.z as i32,
                min: -5000,
                max: 5000,
                slider: false,
            },
        ];
        self.show_form(FormKind::Perspective, ctls);
    }

    /// Opens the Fill Type requester.
    pub fn show_fill_type(&mut self) {
        self.abort_imode();
        if self.inside {
            self.leave_w();
        }
        self.requester = Some(Requester::fill(self));
    }

    /// Fills the waiting shape with the direction it has.
    pub fn finish_fill(&mut self) {
        if let Some(pf) = self.pending_fill.take() {
            // The clip depends on the canvas: take it before borrowing it.
            let clip = self.clip();
            let mut bm = std::mem::replace(&mut self.canvas, Bitmap::new(1, 1, 0));
            self.paint_pending(&mut bm, clip, &pf);
            self.ps.antialias(&mut bm);
            self.canvas = bm;
            self.rand16();
            self.cyc_paint_step();
        }
    }

    /// Drops the waiting fill: the shape is not painted.
    pub fn cancel_fill(&mut self) {
        self.pending_fill = None;
    }

    /// Paints `op` as feedback into `bm` (a copy of the picture).
    pub fn feedback_op(&self, bm: &mut Bitmap, op: Op, p: &Pts, thin: bool) {
        let pen0 = thin
            || self.pen == 0
            || (self.fast_fb && (self.down || self.flags & (NOBR | SLAVE) != 0));
        let c = Ctx {
            clip: self.clip(),
            brush: self.cur_brush(),
            pen0,
            xshft: self.fmt.xshft,
            yshft: self.fmt.yshft,
            was_shift: self.was_shift,
            fill: None,
            spacing: self.spacing(),
            seed: self.rng | 1,
            tolerance: self.fill_tolerance(),
        };
        let mut ps = self.ps.clone();
        ps.painting = false;
        draw::apply(bm, &mut ps, &c, op, p);
    }

    fn rand16(&mut self) -> i32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as i32 & 0xffff
    }

    fn random(&mut self, n: i32) -> i32 {
        if n <= 0 {
            0
        } else {
            (self.rand16() & 0x7fff) % n
        }
    }

    /// One airbrush dot near the pointer, denser toward the middle
    /// (`AirBDots`).
    /// One tick of the airbrush: more dots the higher the flow. The
    /// Standard airbrush tints what it lands on toward the foreground
    /// color (Mix) instead of covering it.
    fn airb_splat(&mut self) {
        // At the default flow of 20 the Old Style airbrush sprays as
        // DeluxePaint I's did.
        let n = if self.air_standard {
            1 + self.air_flow / 5
        } else {
            (self.air_flow / 20).max(1)
        };
        let standard = self.air_standard && !self.ps.erasing;
        let mode = self.ps.mode;
        if standard {
            self.ps.mode = PaintMode::Mix;
        }
        for _ in 0..n {
            self.airb_dot();
        }
        self.ps.mode = mode;
        self.cyc_paint_step();
        self.after_stamp();
    }

    fn airb_dot(&mut self) {
        let r = self.ab_radius;
        let (r2, rr) = (2 * r, r * r);
        let (dx, dy) = loop {
            let dx = (self.rand16() & 0x7fff) % r2 - r;
            let dy = (self.rand16() & 0x7fff) % r2 - r;
            if (self.random(rr) + self.random(rr)) / 2 > dx * dx + dy * dy {
                break (dx, dy);
            }
        };
        let (mx, my) = self.pnts[M];
        let p = (mx + self.fmt.px(dx), my + self.fmt.py(dy));
        let sets = self.sym.positions(&[p], self.fmt.aspect());
        for set in sets {
            let mut pts = self.pnts;
            pts[M] = set[0];
            self.paint_op(Op::Splat, &pts);
        }
    }

    // ------------------------------------------------------------------
    // The mode machine (PAINTW.C)
    // ------------------------------------------------------------------

    fn run_kill(&mut self) {
        match self.kill {
            Kill::None => {}
            Kill::Text => {
                self.text.active = false;
            }
            Kill::ClearXY => {
                self.disp_coords = self.sv_disp_coords;
                self.coords = None;
            }
            Kill::FixOffs => self.fix_offs(),
            Kill::Shear => {
                self.ps.mode = self.sv_paint_mode;
                self.restore_brush();
            }
            Kill::FPoly => self.poly.clear(),
        }
        self.kill = Kill::None;
    }

    /// Changes mode (`NewIMode`).
    pub fn new_imode(&mut self, im: IMode) {
        self.every_time = false;
        self.hand_tool = false;
        if !matches!(im, IMode::Draw | IMode::Null) {
            self.eraser = false;
        }
        if im != IMode::SelBrush
            && let Some((_, prev)) = self.anim.pick.take()
        {
            // An AnimBrush pick-up given up.
            self.pickup = prev;
        }
        self.run_kill();
        let d = im.desc();
        self.flags = d.flags;
        if self.flags & SLAVE == 0 && (self.flags & PERM != 0 || self.flags & NOLOCK == 0) {
            self.last_perm = im;
        }
        self.flags &= !RIGHTBUT;
        self.gridded = self.flags & NOGR == 0;
        self.imode = im;
        self.start_mode(im);
    }

    pub fn new_but_imode(&mut self, im: IMode, but: u8) {
        self.new_imode(im);
        if but == 2 {
            self.flags |= RIGHTBUT;
        }
    }

    pub fn revert_imode(&mut self) {
        self.new_imode(self.last_perm);
    }

    /// After a button comes up, on to the next mode (`NextIMode`).
    fn next_imode(&mut self) {
        let next = self.imode.desc().next;
        self.kill = Kill::None;
        match next {
            Some(n) if !self.go_to_perm => self.new_imode(n),
            _ => {
                self.go_to_perm = false;
                self.revert_imode();
            }
        }
    }

    /// The space bar: abandons what is going on (`AbortIMode`).
    pub fn abort_imode(&mut self) {
        if !self.down && self.imode == IMode::SelBrush && self.lasso.len() > 2 {
            // The space bar closes the lasso.
            self.finish_lasso();
            self.next_imode();
            return;
        }
        if self.down {
            self.down = false;
            self.ps.erasing = false;
            self.new_imode(IMode::Null);
        } else if self.flags & COMPLETE != 0 {
            self.compl_poly();
            self.next_imode();
        } else {
            self.run_kill();
            self.go_to_perm = true;
            self.next_imode();
        }
    }

    /// Where Crop to Brush would crop: where the brush was picked up,
    /// while the picture is still the size it was then.
    fn crop_rect(&self) -> Option<Rect> {
        self.pick_rect
            .filter(|&(r, size)| size == (self.canvas.w, self.canvas.h) && r.w > 0 && r.h > 0)
            .map(|(r, _)| r)
    }

    /// Picture ▸ Crop to Brush: the picture (every frame, the spare page
    /// and the stencil too) cut down to where the brush was picked up,
    /// which is put down. Undo brings the rest back.
    pub fn crop_to_brush(&mut self) {
        let Some(r) = self.crop_rect() else { return };
        self.resize_all(r.w, r.h, |bm, fill, _| resize::canvas_size(bm, r.w, r.h, -r.x, -r.y, fill));
        self.pick_rect = None;
        self.src_pos = (0, 0);
        self.fix_mag();
        if self.pen == USER_BRUSH {
            self.cp_chg_pen(self.last_pen);
        }
    }

    /// Whether Edit ▸ Delete and Cut have something: a brush in hand,
    /// picked up from this picture at its size.
    fn can_delete(&self) -> bool {
        self.pen == USER_BRUSH && self.crop_rect().is_some()
    }

    /// Edit ▸ Delete (Delete or Backspace): where the brush in hand was
    /// picked up becomes background (what the stencil or a fixed
    /// background protects stays). The brush stays in hand.
    pub fn delete_picked(&mut self) {
        if !self.can_delete() {
            return;
        }
        let Some(r) = self.crop_rect() else { return };
        self.undo_save();
        let bg = self.ps.bg;
        let stencil = self.stencil.clone().filter(|_| self.stencil_on);
        let fixed = self.fixed_bg.clone().filter(|f| f.w == self.canvas.w && f.h == self.canvas.h);
        for y in 0..r.h {
            for x in 0..r.w {
                if !self.pick_mask.get((y * r.w + x) as usize).copied().unwrap_or(false) {
                    continue;
                }
                let (px, py) = (r.x + x, r.y + y);
                if stencil.as_ref().is_some_and(|s| s.in_bounds(px, py) && s.get(px, py) != 0) {
                    continue;
                }
                let c = fixed.as_ref().map_or(bg, |f| f.get(px, py));
                self.canvas.set(px, py, c);
            }
        }
    }

    /// Edit ▸ Select All (Ctrl+A): the whole picture as the brush.
    pub fn select_all(&mut self) {
        self.abort_imode();
        let (w, h) = (self.canvas.w, self.canvas.h);
        let spans: Vec<Span> = (0..h).map(|y| (0, y, w)).collect();
        self.butwas = 1;
        self.pick_up_spans(&spans);
    }

    /// Esc, as modern programs use it: stops playing; else gives up what
    /// is half done (a polygon, curve, lasso or a tool just chosen),
    /// unlike Space, which finishes it; else puts down a picked-up brush
    /// for the pen used before it (Shift+B takes the brush up again).
    fn escape(&mut self) {
        if self.down {
            return;
        }
        if self.playing() {
            self.stop_play();
        } else if self.imode != self.last_perm {
            self.run_kill();
            self.lasso.clear();
            self.go_to_perm = true;
            self.next_imode();
        } else if self.pen == USER_BRUSH {
            self.cp_chg_pen(self.last_pen);
        }
    }

    /// A mode's start procedure.
    fn start_mode(&mut self, im: IMode) {
        self.lasso.clear();
        match im {
            IMode::Vect | IMode::Curve1 | IMode::Rect | IMode::Circ | IMode::Oval => {}
            IMode::Text1 => {
                self.kill = Kill::Text;
            }
            IMode::Text2 => {
                self.kill = Kill::Text;
            }
            IMode::GridSpec => {
                self.tgrid = self.grid;
                self.sv_disp_coords = self.disp_coords;
                self.disp_coords = false;
                self.kill = Kill::ClearXY;
            }
            IMode::StrBrush => {
                if self.pen != USER_BRUSH || !self.save_brush(Xform::Stretched) {
                    self.revert_imode();
                    return;
                }
                let b = self.brush.as_mut().unwrap();
                b.xoffs = b.w() - 1;
                b.yoffs = b.h() - 1;
                self.sv_paint_mode = self.ps.mode;
                self.ps.mode = PaintMode::Mask;
                self.kill = Kill::FixOffs;
            }
            IMode::RotBrush => {
                if self.pen != USER_BRUSH || !self.save_brush(Xform::Rotated) {
                    self.revert_imode();
                    return;
                }
                self.orig_brush = self.brush.clone();
                let b = self.brush.as_mut().unwrap();
                b.xoffs = b.w();
                b.yoffs = b.h();
            }
            IMode::ShrBrush => {
                if self.pen != USER_BRUSH || !self.save_brush(Xform::Sheared) {
                    self.revert_imode();
                    return;
                }
                self.orig_brush = self.brush.clone();
                let b = self.brush.as_mut().unwrap();
                b.xoffs = b.w();
                b.yoffs = b.h();
                self.sv_paint_mode = self.ps.mode;
                self.ps.mode = PaintMode::Mask;
                self.kill = Kill::Shear;
            }
            IMode::HBend | IMode::VBend => {
                if self.pen != USER_BRUSH || !self.save_brush(Xform::Bent) {
                    self.revert_imode();
                    return;
                }
                self.orig_brush = self.brush.clone();
                let b = self.brush.as_mut().unwrap();
                b.xoffs = b.w() - 1;
                b.yoffs = b.h() - 1;
                if im == IMode::HBend {
                    b.yoffs >>= 1;
                } else {
                    b.xoffs >>= 1;
                }
            }
            IMode::FPoly | IMode::FPoly2 => {
                if im == IMode::FPoly {
                    self.poly.clear();
                }
                self.kill = Kill::FPoly;
            }
            _ => {}
        }
    }

    /// The mouse in the painting window (`mainMproc`).
    pub fn pane_mouse(&mut self, pane: Pane, why: Why, but: u8, x: i32, y: i32) {
        // The Eraser paints the background with the left button.
        let but = match but {
            1 | 2 if self.eraser && self.imode == IMode::Draw => 3 - but,
            b => b,
        };
        let (mut nx, mut ny) = self.to_canvas(pane, x, y);
        self.button = but;
        self.cur_pane = pane;
        self.gridify(&mut nx, &mut ny);
        self.constrain(&mut nx, &mut ny);
        self.nx = nx;
        self.ny = ny;
        if self.disp_coords {
            self.coords = Some(if self.down {
                (nx - self.pnts[S].0, ny - self.pnts[S].1)
            } else {
                (nx, ny)
            });
        }
        if !self.inside {
            self.enter_w();
        }
        match why {
            Why::Moved | Why::Looped => {
                if self.down {
                    self.track_down(why == Why::Looped);
                } else {
                    self.nxtpoint();
                    self.up_move();
                }
            }
            Why::Down => self.go_down(),
            Why::Up => {
                if self.down {
                    self.go_up();
                }
            }
        }
    }

    fn nxtpoint(&mut self) {
        self.pnts[L] = self.pnts[M];
        self.pnts[M] = (self.nx, self.ny);
    }

    fn enter_w(&mut self) {
        self.inside = true;
        self.nxtpoint();
        self.nxtpoint();
        self.pnts[S] = self.pnts[M];
    }

    pub fn leave_w(&mut self) {
        self.inside = false;
        if self.disp_coords {
            self.coords = None;
        }
    }

    fn go_down(&mut self) {
        self.down = true;
        self.butwas = self.button;
        self.was_shift = self.shift;
        self.was_ctrl = self.ctrl;
        // Alt with the button: animpainting, a frame per stamp.
        self.anim.animpaint = self.alt && self.n_frames() > 1;
        self.nxtpoint();
        self.pnts[S] = self.pnts[M];
        if self.button == 2 && self.flags & NOERASE == 0 {
            self.ps.erasing = true;
        }
        if self.flags & SLAVE == 0 {
            self.undo_save();
        }
        self.ps.begin_stroke();
        // Rubthru takes a fresh copy of the spare page each stroke.
        self.ps.rub = None;
        // Process and Translucency blend with the picture as the stroke
        // began.
        self.sync_fx();
        self.ps.fx.base = self
            .ps
            .fx
            .blends()
            .then(|| Arc::new(self.canvas.clone()));
        if self.flags & EVTIM != 0 {
            self.every_time = true;
        }
        self.went_down();
    }

    fn track_down(&mut self, looped: bool) {
        let moved = (self.nx, self.ny) != self.pnts[M];
        if !moved && !(looped && self.every_time) {
            return;
        }
        // Holding Ctrl leaves a trail of a shape's feedback (EraseTempChg).
        if moved && self.was_ctrl && self.ctrl_trail_op().is_some() {
            let op = self.ctrl_trail_op().unwrap();
            let p = self.pnts;
            self.paint_op(op, &p);
            self.cyc_paint_step();
        }
        self.nxtpoint();
        self.dn_move();
    }

    fn go_up(&mut self) {
        self.every_time = false;
        self.anim.animpaint = false;
        self.pnts[E] = self.pnts[M];
        self.went_up();
        self.down = false;
        self.ps.erasing = false;
        self.ps.painting = true;
        self.cp_chg_col(self.ps.fg);
        self.pnts[PS] = self.pnts[S];
        self.pnts[PE] = self.pnts[E];
        self.ps.fx.base = None;
        // A lasso being drawn keeps the Brush Selector for the next click.
        if !(self.imode == IMode::SelBrush && !self.lasso.is_empty()) {
            self.next_imode();
        }
    }

    /// The shape a mode's feedback is, for Ctrl's trail.
    fn ctrl_trail_op(&self) -> Option<Op> {
        match self.imode {
            IMode::Vect | IMode::Curve1 | IMode::Poly => Some(Op::Vec),
            IMode::Circ => Some(Op::Cir),
            IMode::FCirc => Some(Op::FCir),
            IMode::Rect => Some(Op::FrBox),
            IMode::FRect => Some(Op::FilBox),
            IMode::Oval => Some(Op::Oval),
            IMode::FOval => Some(Op::FOval),
            _ => None,
        }
    }

    /// A mode's button-down procedure (`WentDn`).
    fn went_down(&mut self) {
        match self.imode {
            IMode::Shade => self.sym_pts(Op::Splat),
            IMode::Draw => self.sym_pts(Op::Incline),
            IMode::AirBrush => self.airb_splat(),
            IMode::Poly => self.bp = self.pnts[M],
            IMode::SelBrush if self.pickup == Pickup::Lasso => {
                let m = self.pnts[M];
                if self.lasso.last() != Some(&m) {
                    self.lasso.push(m);
                }
            }
            IMode::FPoly => {
                self.bp = self.pnts[M];
                self.poly.clear();
                self.poly.push(self.pnts[M]);
            }
            IMode::Text2 => {
                self.text.active = false;
            }
            IMode::GridSpec => self.set_gr_org(),
            IMode::SymCent => {
                self.sym.cx = self.pnts[M].0;
                self.sym.cy = self.pnts[M].1;
            }
            IMode::ReadPix => {
                let (x, y) = self.pnts[M];
                let c = self.canvas.get(x, y);
                if self.butwas == 2 {
                    self.cp_chg_bg(c);
                } else {
                    self.cp_chg_col(c);
                }
            }
            IMode::StrBrush | IMode::ShrBrush => {
                if let Some(b) = &self.brush {
                    self.bpl = (self.pnts[M].0 - b.xoffs, self.pnts[M].1 - b.yoffs);
                }
            }
            IMode::RotBrush => {
                if let Some(b) = &self.brush {
                    self.pin = (self.pnts[M].0 - b.xoffs, self.pnts[M].1);
                }
            }
            IMode::HBend => {
                if let Some(o) = &self.orig_brush {
                    let b = self.brush.as_ref().unwrap();
                    let (mx, my) = self.pnts[M];
                    let p0 = (mx, my - b.yoffs);
                    self.bend = [p0, (mx, my), (mx, p0.1 + o.h() - 1)];
                    self.bend_lim = (p0.1, p0.1 + o.h() - 1);
                }
            }
            IMode::VBend => {
                if let Some(o) = &self.orig_brush {
                    let b = self.brush.as_ref().unwrap();
                    let (mx, my) = self.pnts[M];
                    let p0 = (mx - b.xoffs, my);
                    self.bend = [p0, (mx, my), (p0.0 + o.w() - 1, my)];
                    self.bend_lim = (p0.0, p0.0 + o.w() - 1);
                }
            }
            _ => {}
        }
    }

    /// A mode's motion procedure with the button down (`dnMove`).
    fn dn_move(&mut self) {
        match self.imode {
            IMode::Shade => self.sym_pts(Op::Splat),
            IMode::Draw => self.sym_pts(Op::Incline),
            IMode::AirBrush => self.airb_splat(),
            IMode::GridSpec => self.str_grid(),
            IMode::StrBrush => self.do_stretch(),
            IMode::ShrBrush => self.do_shear(),
            IMode::SizePen => {
                let (mx, my) = self.pnts[M];
                self.siz = (mx - self.bp.0).abs().max((my - self.bp.1).abs());
                self.coords = Some((self.siz, self.siz));
            }
            // Dragging draws the lasso freehand.
            IMode::SelBrush if self.pickup == Pickup::Lasso => {
                let m = self.pnts[M];
                if self.lasso.last() != Some(&m) {
                    self.lasso.push(m);
                }
            }
            _ => {}
        }
    }

    /// Motion with the button up, for modes that track it.
    pub fn up_move(&mut self) {
        match self.imode {
            IMode::GridSpec => self.set_gr_org(),
            IMode::SizePen => {
                let (mx, my) = self.pnts[M];
                self.bp = (mx - self.siz, my - self.siz);
                self.coords = Some((self.siz, self.siz));
            }
            _ => {}
        }
    }

    /// A mode's button-up procedure (`WentUp`).
    fn went_up(&mut self) {
        match self.imode {
            IMode::Vect => self.sym_pts(Op::Vec),
            IMode::Curve2 => self.sym_pts(Op::Crv),
            IMode::Rect => self.sym_pts(Op::FrBox),
            IMode::FRect => self.sym_pts(Op::FilBox),
            IMode::Circ => self.sym_pts(Op::Cir),
            IMode::FCirc => self.sym_pts(Op::FCir),
            IMode::Oval => self.sym_pts(Op::Oval),
            IMode::FOval => self.sym_pts(Op::FOval),
            IMode::Fill => self.sym_pts(Op::Fill),
            IMode::SelBrush => match self.pickup {
                Pickup::Rect => self.do_sel_br(),
                Pickup::Wand => self.do_wand_br(),
                Pickup::Lasso => self.lasso_up(),
            },
            IMode::MagSpec => {
                let (mx, my) = self.pnts[M];
                self.show_mag(mx, my);
            }
            IMode::Text1 | IMode::Text2 => self.start_text(),
            IMode::GridSpec => {
                self.set_grid_xy(self.tgrid.0, self.tgrid.1);
                self.grid_org = self.grorg;
                self.disp_coords = self.sv_disp_coords;
                self.coords = None;
            }
            IMode::StrBrush => self.fix_offs(),
            IMode::RotBrush => self.end_rot(),
            IMode::ShrBrush => {
                self.ps.mode = self.sv_paint_mode;
                if let (Some(b), Some(o)) = (self.brush.as_mut(), self.orig_brush.as_ref()) {
                    b.yoffs = o.yoffs;
                    b.xoffs = b.w() / 2;
                }
            }
            IMode::SizePen => self.sz_set(),
            IMode::Poly => self.sym_pts(Op::Vec),
            IMode::Poly2 => self.poly_bup(),
            IMode::FPoly | IMode::FPoly2 => self.fpoly_bup(),
            IMode::HBend | IMode::VBend => self.end_bend(),
            _ => {}
        }
    }

    // ---- Brush selection (MODES.C DoSelBr) ----

    /// The Brush Selector: chosen again while it's active, it goes on to
    /// the next pickup shape.
    pub fn choose_sel_brush(&mut self) {
        if self.imode == IMode::SelBrush {
            self.pickup = self.pickup.next();
        }
        self.new_imode(IMode::SelBrush);
    }

    /// The button came up drawing a lasso: a corner, or the end when it
    /// came back to where it started.
    fn lasso_up(&mut self) {
        let m = self.pnts[M];
        if self.lasso.last() != Some(&m) {
            self.lasso.push(m);
        }
        let first = self.lasso[0];
        let near = (m.0 - first.0).abs() <= 3 && (m.1 - first.1).abs() <= 3;
        if self.lasso.len() > 3 && near {
            self.finish_lasso();
        }
    }

    /// Picks up the inside of the lasso.
    fn finish_lasso(&mut self) {
        let pts = std::mem::take(&mut self.lasso);
        let spans = draw::polygon_spans(&pts);
        self.pick_up_spans(&spans);
    }

    /// Picks up the connected area under the pointer: everything that isn't
    /// background, or with Ctrl (or on the background) only its color.
    fn do_wand_br(&mut self) {
        let (x, y) = self.pnts[M];
        if !self.canvas.in_bounds(x, y) {
            return;
        }
        let (seed, bg) = (self.canvas.get(x, y), self.ps.bg);
        let bounds = self.canvas.bounds();
        // In an RGB picture, colors within the tolerance count as one.
        let tol = self.fill_tolerance();
        let same = |a: Pixel, b: Pixel| match tol {
            Some(t) => dpaint_engine::rgbsel::similar(a & 0xffffff, b & 0xffffff, t),
            None => a == b,
        };
        let spans = if (self.was_ctrl || same(seed, bg)) && tol.is_none() {
            dpaint_engine::fill::flood_spans(&self.canvas, &bounds, x, y)
        } else if self.was_ctrl || same(seed, bg) {
            dpaint_engine::fill::region_spans(&self.canvas, &bounds, x, y, |c| same(c, seed))
        } else {
            dpaint_engine::fill::region_spans(&self.canvas, &bounds, x, y, |c| !same(c, bg))
        };
        self.pick_up_spans(&spans);
    }

    /// Makes the pixels under the spans the brush; with the right button
    /// they are cut out, leaving background.
    fn pick_up_spans(&mut self, spans: &[Span]) {
        let Some(mut b) = Brush::from_spans(&self.canvas, spans, self.ps.bg) else {
            return;
        };
        if let Some(r) = filltype::spans_bounds(spans).and_then(|r| r.intersect(&self.canvas.bounds())) {
            self.mask_picked_brush(&mut b, (r.x, r.y));
            self.pick_rect = Some((r, (self.canvas.w, self.canvas.h)));
            let mut m = vec![false; (r.w * r.h) as usize];
            for &(x, y, w) in spans {
                for xx in x.max(r.x)..(x + w).min(r.right()) {
                    if y >= r.y && y < r.bottom() {
                        m[((y - r.y) * r.w + xx - r.x) as usize] = true;
                    }
                }
            }
            self.pick_mask = m;
        }
        if self.butwas == 2 {
            let bg = self.ps.bg;
            let clip = self.clip();
            for &(x, y, w) in spans {
                if let Some(r) = Rect::new(x, y, w, 1).intersect(&clip) {
                    self.canvas.fill_rect(r, bg);
                }
            }
        }
        self.brush = Some(b);
        self.anim.brush_on = false;
        self.clear_br_xform();
        self.pen = USER_BRUSH;
        self.load_br_colors = self.colors;
        self.user_br();
    }

    pub fn sel_box(&self) -> Rect {
        let (s, m) = (self.pnts[S], self.pnts[M]);
        Rect::from_points(s.0, s.1, m.0, m.1)
    }

    fn do_sel_br(&mut self) {
        let bx = self.sel_box();
        let (xoff, yoff) = if self.mid_handle {
            let (mut midx, mut midy) = (bx.x + bx.w / 2, bx.y + bx.h / 2);
            self.gridify(&mut midx, &mut midy);
            (midx - bx.x, midy - bx.y)
        } else {
            let (s, m) = (self.pnts[S], self.pnts[M]);
            ((m.0 - s.0).max(0), (m.1 - s.1).max(0))
        };
        if self.anim.pick.is_some()
            && let Some(r) = bx.intersect(&self.canvas.bounds())
        {
            // AnimBrush ▸ Pick Up: a cel from each frame.
            self.anim_pickup(r, xoff, yoff);
            return;
        }
        let Some(bx) = bx.intersect(&self.canvas.bounds()) else {
            self.sel_pen(0);
            self.last_perm = IMode::Draw;
            return;
        };
        let mut b = Brush::from_bitmap(&self.canvas, bx, self.ps.bg, 0, 0);
        self.mask_picked_brush(&mut b, (bx.x, bx.y));
        self.pick_rect = Some((bx, (self.canvas.w, self.canvas.h)));
        self.pick_mask = vec![true; (bx.w * bx.h) as usize];
        if self.butwas == 2 {
            // Picking up with the right button leaves background behind.
            let clip = self.clip();
            self.ps.erasing = true;
            self.ps.paint_brush(&mut self.canvas, &clip, &b, bx.x, bx.y);
            self.ps.erasing = false;
        }
        b.xoffs = xoff;
        b.yoffs = yoff;
        self.brush = Some(b);
        self.anim.brush_on = false;
        self.clear_br_xform();
        self.pen = USER_BRUSH;
        self.load_br_colors = self.colors;
        self.user_br();
    }

    // ---- Grid (MODES.C) ----

    fn set_gr_org(&mut self) {
        let (mx, my) = self.pnts[M];
        self.grorg = (mx - 4 * self.tgrid.0, my - 4 * self.tgrid.1);
        self.coords = Some(self.grorg);
    }

    fn str_grid(&mut self) {
        let (mx, my) = self.pnts[M];
        self.tgrid = (
            ((mx - self.grorg.0) / 4).max(1),
            ((my - self.grorg.1) / 4).max(1),
        );
        self.coords = Some(self.tgrid);
    }

    // ---- Pen sizing (MODES.C) ----

    pub fn size_pen(&mut self, pn: i32) {
        self.cp_chg_pen(pn);
        self.sizing_airb = false;
        self.pn_type = if pn == 0 || pn == USER_BRUSH {
            ROUND_B
        } else {
            pen_type(pn)
        };
        self.siz = pen_size(pn.max(0)).max(1);
        self.size_air_or_pen();
    }

    fn size_air_or_pen(&mut self) {
        self.new_imode(IMode::SizePen);
        self.sv_disp_coords = self.disp_coords;
        self.disp_coords = false;
        self.kill = Kill::ClearXY;
        self.undo_save();
    }

    /// The pen being sized, for feedback (`pnDraw`).
    pub fn size_preview(&self) -> (Brush, (i32, i32)) {
        let mut x = self.bp;
        let siz = self.siz.max(1);
        let pen = match self.pn_type {
            SQUARE_B => {
                x = (self.bp.0 + siz / 2, self.bp.1 + siz / 2);
                let s = self.fmt.vy(siz.min(100));
                Brush::square(self.fmt.px(s), self.fmt.py(s))
            }
            DOT_B => Brush::dots((siz / 2).clamp(1, 6)),
            _ => {
                let r = self.fmt.vy(siz.min(50));
                Brush::round(self.fmt.px(r), self.fmt.py(r).max(1))
            }
        };
        (pen, x)
    }

    fn sz_set(&mut self) {
        if self.sizing_airb {
            let r = self.fmt.vy(self.siz);
            self.set_air_rad(r);
            self.cp_chg_pen(self.sv_pen);
            self.set_mode_menu(self.sv_ab_mode);
        } else {
            let p = if self.pn_type == DOT_B {
                dot_b(self.siz / 2)
            } else {
                (self.pn_type << 12) | self.siz
            };
            self.cp_chg_pen(p);
        }
        self.disp_coords = self.sv_disp_coords;
        self.coords = None;
    }

    // ---- Stretch, rotate, shear, bend (STRETCH.C, ROTATE.C, SHEAR.C, BEND.C) ----

    fn do_stretch(&mut self) {
        let (mx, my) = self.pnts[M];
        let (mut w, mut h) = (mx - self.bpl.0 + 1, my - self.bpl.1 + 1);
        if w <= 0 || h <= 0 {
            return;
        }
        let Some(o) = self.orig_brush.as_ref() else {
            return;
        };
        if self.was_shift {
            if h as i64 * o.w() as i64 > w as i64 * o.h() as i64 {
                w = o.w() * h / o.h();
            } else {
                h = o.h() * w / o.w();
            }
        }
        if w * h > 4 * self.canvas.w * self.canvas.h {
            return;
        }
        let mut nb = o.stretch(w, h);
        nb.xoffs = mx - self.bpl.0;
        nb.yoffs = my - self.bpl.1;
        self.brush = Some(nb);
    }

    fn fix_offs(&mut self) {
        self.ps.mode = self.sv_paint_mode;
        if let (Some(b), Some(o)) = (self.brush.as_mut(), self.orig_brush.as_ref()) {
            b.xoffs = o.xoffs * b.w() / o.w().max(1);
            b.yoffs = o.yoffs * b.h() / o.h().max(1);
        }
    }

    /// The rotation's angle from the pin to the pointer, as sine and cosine.
    pub fn rot_sincos(&self, x: i32, y: i32) -> (f64, f64) {
        let (dx, dy) = ((x - self.pin.0) as f64, (y - self.pin.1) as f64);
        let hyp = dx.hypot(dy);
        if hyp == 0.0 {
            (0.0, 1.0)
        } else {
            (dy / hyp, dx / hyp)
        }
    }

    fn end_rot(&mut self) {
        let (mx, my) = self.pnts[M];
        let (s, c) = self.rot_sincos(mx, my);
        if let Some(o) = &self.orig_brush {
            self.brush = Some(o.rotate(s, c));
        }
    }

    fn do_shear(&mut self) {
        let Some(o) = self.orig_brush.as_ref() else {
            return;
        };
        let (mx, my) = self.pnts[M];
        let dx = mx - self.bpl.0 - o.w();
        let mut nb = o.shear_x(dx);
        nb.xoffs = o.w() + dx.max(0);
        nb.yoffs = my - self.bpl.1;
        self.brush = Some(nb);
    }

    /// The bend's points with the pointer at (x, y) (`invHbend`).
    pub fn bend_points(&self, x: i32, y: i32) -> [(i32, i32); 3] {
        let mut q = self.bend;
        if self.imode == IMode::HBend {
            if y < self.bend_lim.0 {
                q[0].0 = x;
            } else if y > self.bend_lim.1 {
                q[2].0 = x;
            } else {
                q[1] = (x, y);
            }
        } else if x < self.bend_lim.0 {
            q[0].1 = y;
        } else if x > self.bend_lim.1 {
            q[2].1 = y;
        } else {
            q[1] = (x, y);
        }
        q
    }

    fn end_bend(&mut self) {
        let (mx, my) = self.pnts[M];
        let q = self.bend_points(mx, my);
        let Some(o) = self.orig_brush.clone() else {
            return;
        };
        // The middle point's offset from the line between the ends.
        let nb = if self.imode == IMode::HBend {
            let mid = (q[0].0 + q[2].0) / 2;
            let mut b = o.bend_h(q[1].0 - mid);
            b.yoffs = o.yoffs;
            b
        } else {
            let mid = (q[0].1 + q[2].1) / 2;
            let mut b = o.bend_v(q[1].1 - mid);
            b.xoffs = o.xoffs;
            b
        };
        self.brush = Some(nb);
    }

    // ---- Polygons (POLYH.C, POLYF.C) ----

    fn poly_bup(&mut self) {
        let (mx, my) = self.pnts[M];
        if draw_distance(mx - self.bp.0, my - self.bp.1) < 3 {
            self.go_to_perm = true;
            self.pnts[M] = self.bp;
        }
        self.sym_pts(Op::ChVec);
        self.prevp = self.pnts[PE];
    }

    fn fpoly_bup(&mut self) {
        let (mx, my) = self.pnts[M];
        if self.poly.len() > 1 && draw_distance(mx - self.bp.0, my - self.bp.1) < 3 {
            self.go_to_perm = true;
            self.pnts[M] = self.bp;
            self.poly.push(self.bp);
            self.draw_poly();
            self.poly.clear();
        } else if self.imode == IMode::FPoly2 {
            self.poly.push(self.pnts[M]);
        }
    }

    fn compl_poly(&mut self) {
        self.pnts[M] = self.bp;
        let (mx, my) = self.pnts[M];
        if self.poly.len() > 1 {
            let _ = (mx, my);
            self.go_to_perm = true;
            self.poly.push(self.bp);
            self.draw_poly();
            self.poly.clear();
        }
    }

    fn draw_poly(&mut self) {
        self.prep_paint();
        let clip = self.clip();
        let sets = self.sym.positions(&self.poly, self.fmt.aspect());
        self.ps.painting = true;
        let brush = self.fill_brush();
        let src = self.fill_source(&brush, None);
        let typed = !self.fill_type.is_solid() && !self.ps.erasing && self.ps.mode != PaintMode::Xor;
        for set in sets {
            if !typed {
                draw::fill_polygon(&mut self.canvas, &mut self.ps, &clip, &set);
                continue;
            }
            let spans = draw::polygon_spans(&set);
            if self.fill_type.needs_direction() {
                let pf = self.pending_fill.get_or_insert_with(|| {
                    let from = filltype::spans_center(&spans);
                    PendingFill {
                        sets: Vec::new(),
                        from,
                        to: from,
                    }
                });
                pf.sets.push(spans);
            } else {
                filltype::fill_spans(&mut self.canvas, &clip, &spans, &src);
            }
        }
        if self.pending_fill.is_none() {
            self.ps.antialias(&mut self.canvas);
            self.cyc_paint_step();
        }
    }

    // ---- Text (TEXT.C) ----

    /// The text cursor's box: a character cell, and how far it reaches
    /// above the baseline (`cw`, `ch`, `cyoffs`).
    pub fn char_size(&self) -> (i32, i32) {
        (self.font.cell_width(), self.font.line_height())
    }

    pub fn char_ascent(&self) -> i32 {
        self.font.ascent()
    }

    fn start_text(&mut self) {
        let (mx, my) = self.pnts[M];
        self.text = TextState {
            x: mx,
            y: my,
            x0: mx,
            typed: Vec::new(),
            active: true,
            blink: 0,
        };
    }

    /// Typing in text mode (`DoTextChar`); false if the key isn't text.
    fn text_key(&mut self, k: &Key) -> bool {
        let (cw, ch) = self.char_size();
        match k {
            Key::Esc => {
                self.text.active = false;
                let back = if self.last_perm == IMode::Text1 {
                    IMode::Draw
                } else {
                    self.last_perm
                };
                self.new_imode(back);
            }
            Key::Backspace => {
                if let Some((x, y, _, r)) = self.text.typed.pop() {
                    if let Some(r) = r {
                        self.canvas.copy_rect_from(&self.undo, r);
                        // Put back what neighbours painted over it.
                        let rest: Vec<_> = self.text.typed.iter().filter(|t| t.3.is_some_and(|q| q.intersect(&r).is_some())).copied().collect();
                        for (px, py, c, _) in rest {
                            self.draw_char(c, px, py);
                        }
                    }
                    self.text.x = x;
                    self.text.y = y;
                }
            }
            Key::Return => {
                self.text.x = self.text.x0;
                self.text.y += ch;
                self.text.typed.clear();
            }
            Key::Left => self.text.x -= cw,
            Key::Right => self.text.x += cw,
            Key::Up => self.text.y -= ch,
            Key::Down => self.text.y += ch,
            Key::Char(c) if !c.is_control() => {
                let prev = self.text.typed.last().filter(|t| t.1 == self.text.y).map(|t| t.2);
                if let Some(p) = prev {
                    self.text.x += self.font.kern(p, *c);
                }
                let g = self.font.glyph(*c);
                // Past the picture's right edge: on to the next line,
                // below where typing began (DeluxePaint V).
                if self.text.x + g.advance > self.clip().right() && self.text.x > self.text.x0 {
                    self.text.x = self.text.x0;
                    self.text.y += ch;
                }
                let (x, y) = (self.text.x, self.text.y);
                let r = self.draw_char(*c, x, y);
                self.text.typed.push((x, y, *c, r));
                self.text.x += g.advance;
            }
            _ => return false,
        }
        self.text.x0 = self.text.x0.min(self.text.x);
        true
    }

    /// A character into the picture, the pen at x on the baseline y
    /// (`mDispChar`): in the foreground colour, or a colour font's own
    /// colours. Returns the box it painted.
    fn draw_char(&mut self, c: char, x: i32, y: i32) -> Option<Rect> {
        let g = self.font.glyph(c);
        let box_ = Rect::new(x + g.left, y + g.top, g.w, g.h).intersect(&self.clip())?;
        let fg = self.ps.solid_color();
        let ink = self.font.ink();
        let smooth = self.font.choice.smooth;
        let n = self.n_colors;
        let colors = self.colors;
        let rgb = self.rgb;
        let shown = |p: Pixel| if rgb { p & 0xffffff } else { colors[(p as usize).min(MAX_COLORS - 1)] };
        for py in box_.y..box_.bottom() {
            for px in box_.x..box_.right() {
                let v = g.px[((py - y - g.top) * g.w + px - x - g.left) as usize];
                if v == 0 {
                    continue;
                }
                let i = (py * self.canvas.w + px) as usize;
                let p = &mut self.canvas.pixels[i];
                *p = match ink {
                    crate::fonts::Ink::Index => {
                        let i = (v as Pixel).min((n - 1) as Pixel);
                        if rgb { colors[i as usize] } else { i }
                    }
                    crate::fonts::Ink::Coverage if !smooth => {
                        if v < 128 {
                            continue;
                        }
                        fg
                    }
                    crate::fonts::Ink::Coverage => {
                        if v > 247 {
                            fg
                        } else {
                            let (a, b) = (shown(*p), shown(fg));
                            let mix = |sh: u32| {
                                let (ca, cb) = ((a >> sh) & 255, (b >> sh) & 255);
                                ((ca * (255 - v as u32) + cb * v as u32 + 127) / 255) << sh
                            };
                            let c = mix(16) | mix(8) | mix(0);
                            if rgb { c } else { dpaint_engine::palette::nearest(&colors, n, c) as Pixel }
                        }
                    }
                };
            }
        }
        Some(box_)
    }

    // ------------------------------------------------------------------
    // Magnifier and view (MAINMAG.C)
    // ------------------------------------------------------------------

    fn un_mag(&self, z: i32) -> i32 {
        (z + self.mag_n - 1) / self.mag_n
    }

    /// Keeps the views inside the picture and the magnified part visible
    /// in the painting view (`FixMag`).
    pub fn fix_mag(&mut self) {
        let (cw, ch) = (self.canvas.w, self.canvas.h);
        let mp = self.main_pane();
        let mp = Rect::new(mp.x, mp.y, self.view_len(mp.w), self.view_len(mp.h));
        // A picture smaller than its view sits in the middle of it.
        let fit = |pos: i32, view: i32, size: i32| {
            if size <= view {
                -(view - size) / 2
            } else {
                pos.clamp(0, size - view)
            }
        };
        self.src_pos.0 = fit(self.src_pos.0, mp.w, cw);
        self.src_pos.1 = fit(self.src_pos.1, mp.h, ch);
        if self.mag_on {
            let gp = self.mag_pane();
            let (mw, mh) = (self.un_mag(gp.w), self.un_mag(gp.h));
            self.mag_pos.0 = fit(self.mag_pos.0, mw, cw);
            self.mag_pos.1 = fit(self.mag_pos.1, mh, ch);
            if cw > mp.w {
                if self.mag_pos.0 < self.src_pos.0 {
                    self.src_pos.0 = self.mag_pos.0;
                }
                let out = (self.mag_pos.0 + mw.min(cw)) - (self.src_pos.0 + mp.w);
                if out > 0 {
                    self.src_pos.0 += out;
                }
                self.src_pos.0 = fit(self.src_pos.0, mp.w, cw);
            }
            if ch > mp.h {
                if self.mag_pos.1 < self.src_pos.1 {
                    self.src_pos.1 = self.mag_pos.1;
                }
                let out = (self.mag_pos.1 + mh.min(ch)) - (self.src_pos.1 + mp.h);
                if out > 0 {
                    self.src_pos.1 += out;
                }
                self.src_pos.1 = fit(self.src_pos.1, mp.h, ch);
            }
        }
    }

    /// Centers the magnified view, and the painting view, at (x, y)
    /// (`CenterPoint`).
    pub fn center_point(&mut self, x: i32, y: i32) {
        let gp = self.mag_pane();
        self.mag_pos = (x - self.un_mag(gp.w) / 2, y - self.un_mag(gp.h) / 2);
        let mp = self.main_pane();
        self.src_pos = (x - self.view_len(mp.w) / 2, y - self.view_len(mp.h) / 2);
        self.fix_mag();
    }

    pub fn show_mag(&mut self, x: i32, y: i32) {
        if !self.mag_on {
            self.sv_src_pos = self.src_pos;
            self.mag_on = true;
        }
        self.center_point(x, y);
    }

    pub fn remove_mag(&mut self) {
        if !self.mag_on {
            return;
        }
        self.mag_on = false;
        self.src_pos = self.sv_src_pos;
        self.fix_mag();
    }

    pub fn toggle_mag(&mut self) {
        if self.mag_on {
            self.remove_mag();
        } else {
            let (mx, my) = self.pnts[M];
            self.show_mag(mx, my);
        }
    }

    /// Sets the painting view's zoom, keeping the picture point under the
    /// screen point `at` (the view's center if none) where it is.
    pub fn set_zoom(&mut self, z: usize, at: Option<(i32, i32)>) {
        let z = z.min(ZOOMS.len() - 1);
        let mp = self.main_pane();
        let (sx, sy) = at.unwrap_or((mp.x + mp.w / 2, mp.y + mp.h / 2));
        let c = self.to_canvas(Pane::Main, sx, sy);
        self.zoom = z;
        let (up, down) = self.zoom_ratio();
        self.src_pos = (
            c.0 - ((sx - mp.x) * down).div_euclid(up),
            c.1 - ((sy - mp.y) * down).div_euclid(up),
        );
        self.fix_mag();
    }

    /// View ▸ Zoom In / Zoom Out: one step.
    pub fn zoom_step(&mut self, d: i32, at: Option<(i32, i32)>) {
        let z = (self.zoom as i32 + d).clamp(0, ZOOMS.len() as i32 - 1) as usize;
        if z != self.zoom {
            self.set_zoom(z, at);
        }
    }

    /// View ▸ Fit in Window: the largest zoom that shows the whole
    /// picture.
    pub fn zoom_fit(&mut self) {
        let mp = self.main_pane();
        let z = (0..ZOOMS.len())
            .rev()
            .find(|&i| {
                let (up, down) = ZOOMS[i];
                self.canvas.w * up / down <= mp.w && self.canvas.h * up / down <= mp.h
            })
            .unwrap_or(0);
        self.zoom = z;
        self.fix_mag();
    }

    /// The magnifier button: off, or choose where to magnify (`ToglMagw`).
    pub fn togl_magw(&mut self) {
        if self.mag_on {
            self.remove_mag();
        } else {
            self.new_imode(IMode::MagSpec);
        }
    }

    /// The box the magnifier will show, for feedback (`xmagbox`).
    pub fn mag_spec_box(&self) -> Rect {
        let mb = self.main_box();
        let (w, h) = (self.un_mag(2 * mb.w / 3), self.un_mag(mb.h));
        let (mx, my) = self.pnts[M];
        Rect::new(mx - w / 2, my - h / 2, w, h)
    }

    /// Zooms the magnifier in or out (`MWZoom`).
    pub fn mw_zoom(&mut self, d: i32) {
        let new = (self.mag_n + d).max(2);
        if new > 24 {
            return;
        }
        let gp = self.mag_pane();
        let (x, y) = (
            self.mag_pos.0 + self.un_mag(gp.w) / 2,
            self.mag_pos.1 + self.un_mag(gp.h) / 2,
        );
        self.mag_n = new;
        self.mag_pos = (x - self.un_mag(gp.w) / 2, y - self.un_mag(gp.h) / 2);
        self.fix_mag();
    }

    /// Zooms the magnifier a step, keeping the picture point under the
    /// screen point `at` where it is.
    pub fn mag_zoom_at(&mut self, d: i32, at: (i32, i32)) {
        let new = (self.mag_n + d).clamp(2, 24);
        if new == self.mag_n {
            return;
        }
        let c = self.to_canvas(Pane::Mag, at.0, at.1);
        let gp = self.mag_pane();
        self.mag_n = new;
        self.mag_pos = (
            c.0 - (at.0 - gp.x) / new,
            c.1 - (at.1 - gp.y) / new,
        );
        self.fix_mag();
    }

    /// Scrolls the pane under the pointer (`MWScroll`): the contents slide
    /// right and down by dx, dy.
    pub fn mw_scroll(&mut self, dx: i32, dy: i32) {
        let (px, py) = self.pointer;
        if let Some(crate::requesters::Requester::Font(f)) = &mut self.requester {
            crate::fontreq::wheel(f, px, py, dy);
            return;
        }
        if self.mag_on && self.mag_pane().contains(px, py) {
            self.mag_pos.0 -= dx;
            self.mag_pos.1 -= dy;
            self.fix_mag();
        } else {
            // Screen pixels to picture pixels, at least one.
            let (up, down) = self.zoom_ratio();
            let conv = |d: i32| {
                let v = d * down / up;
                if v == 0 { d.signum() } else { v }
            };
            self.src_pos.0 -= conv(dx);
            self.src_pos.1 -= conv(dy);
            self.fix_mag();
        }
    }

    /// F9: the status bar.
    pub fn tog_title(&mut self) {
        self.status_showing = !self.status_showing;
        self.fix_mag();
    }

    /// F10: the tool panel (`TogBoth`).
    pub fn tog_both(&mut self) {
        self.cp_showing = !self.cp_showing;
        self.fix_mag();
    }

    /// The Help key: back to a known state (`HelpMe`).
    fn help_me(&mut self) {
        self.cp_chg_pen(0);
        self.new_imode(IMode::Draw);
        self.set_mode_menu(1);
        self.sym.on = false;
        self.grid_on = false;
        self.set_grid_xy(8, 8);
        self.grid_org = (0, 0);
        if !self.cp_showing {
            self.tog_both();
        }
        if !self.status_showing {
            self.tog_title();
        }
        self.remove_mag();
        self.kill_ccyc();
    }

    // ------------------------------------------------------------------
    // The keyboard (CHPROC.C)
    // ------------------------------------------------------------------

    pub fn key(&mut self, k: Key) {
        if self.move_showing() {
            self.move_key(k);
            return;
        }
        if self.pending_fill.is_some() && k == Key::Esc {
            self.cancel_fill();
            return;
        }
        // The keypad: Perspective's keys; otherwise like the main keys.
        let k = match k {
            Key::Pad('\n') if self.requester.is_none() && !self.menu.open => {
                self.toggle_persp();
                return;
            }
            Key::Pad(c)
                if self.persp_on
                    && self.requester.is_none()
                    && !self.menu.open
                    && self.persp_key(c, true) =>
            {
                return;
            }
            Key::Pad('\n') => Key::Return,
            Key::Pad(c) => Key::Char(c),
            k => k,
        };
        if self.persp_on
            && self.requester.is_none()
            && !self.menu.open
            && !self.ctrl
            && let Key::Char(c) = k
            && self.persp_key(c, false)
        {
            return;
        }
        if self.requester.is_some() {
            crate::requesters::key(self, &k);
            return;
        }
        if self.menu.open {
            if k == Key::Esc {
                self.menu.close();
            }
            return;
        }
        // Standard shortcuts.
        if self.ctrl {
            if let Key::Char(c) = k {
                match c.to_ascii_lowercase() {
                    'z' if self.shift => self.command(Cmd::Redo),
                    'z' => self.command(Cmd::Undo),
                    'y' => self.command(Cmd::Redo),
                    'c' => self.command(Cmd::Copy),
                    'x' => self.command(Cmd::Cut),
                    'a' => self.command(Cmd::SelectAll),
                    'v' => self.command(Cmd::Paste),
                    'p' if self.shift && cfg!(target_os = "macos") => self.command(Cmd::PageSetup),
                    'p' => self.command(Cmd::Print),
                    'o' => self.command(Cmd::Load),
                    'n' => self.command(Cmd::NewPicture),
                    's' if self.shift => self.command(Cmd::SaveAs),
                    's' => self.command(Cmd::Save),
                    't' if self.shift => self.command(Cmd::ChooseFont),
                    't' => self.command(Cmd::TranslucencySettings),
                    'b' => self.command(Cmd::FontBold),
                    'i' => self.command(Cmd::FontItalic),
                    'u' => self.command(Cmd::FontUnderline),
                    'q' => self.command(Cmd::Quit),
                    c @ '1'..='4' => self.command(Cmd::LightTableLayer(c as u8 - b'1')),
                    '=' | '+' => self.command(Cmd::ZoomIn),
                    '-' | '_' => self.command(Cmd::ZoomOut),
                    '0' => self.command(Cmd::ZoomActual),
                    _ => {}
                }
            }
            return;
        }
        if self.imode == IMode::Text2 && self.text.active && self.text_key(&k) {
            return;
        }
        let (mx, my) = self.pnts[M];
        match k {
            Key::Char(c) => match c {
                // The animation keys (DeluxePaint V's top row).
                '1' => self.prev_frame(),
                '2' => self.next_frame(),
                '3' => self.command(Cmd::GoTo),
                '#' => self.go_frame(self.anim.goto),
                '4' => self.play(1, false, false),
                '5' => self.play(1, true, false),
                '6' => self.play(1, false, true),
                '7' => self.step_cel(-1),
                '8' => self.step_cel(1),
                '&' => self.step_cel(i32::MIN),
                '*' => self.step_cel(i32::MAX),
                'r' if self.playing() => self.reverse_play(),
                'a' if self.alt => self.command(Cmd::AnimPanel),
                '=' if self.alt => self.add_frames(1),
                'l' if self.alt => self.command(Cmd::LightTableDim),
                'l' => self.command(Cmd::LightTableOn),
                '.' => self.cp_chg_pen(0),
                '-' => {
                    if self.imode == IMode::AirBrush {
                        self.set_air_rad(self.ab_radius - 1)
                    } else {
                        self.dec_pen()
                    }
                }
                '=' | '+' => {
                    if self.imode == IMode::AirBrush {
                        self.set_air_rad(self.ab_radius + 1)
                    } else {
                        self.inc_pen()
                    }
                }
                'p' if self.alt => self.command(Cmd::ProcessOn),
                't' if self.alt => self.command(Cmd::TranslucencyOn),
                '`' | '~' => self.command(Cmd::StencilMake),
                '\'' => self.command(Cmd::StencilOn),
                '[' if self.alt => self.step_range(-1),
                ']' if self.alt => self.step_range(1),
                '[' => self.inc_fg(-1),
                ']' => self.inc_fg(1),
                '{' => self.inc_bg(-1),
                '}' => self.inc_bg(1),
                '/' => self.sym.on = !self.sym.on,
                ' ' if self.playing() => self.stop_play(),
                ' ' => self.space_pressed(),
                ',' => self.new_imode(IMode::ReadPix),
                'j' => self.swap_spare(),
                'a' => self.new_imode(IMode::AirBrush),
                // Switches between the Old Style and Standard airbrush.
                'A' => self.air_standard = !self.air_standard,
                'b' if self.alt => self.command(Cmd::SwapSpareBrush),
                'n' if self.alt => self.command(Cmd::BrushToSpare),
                'm' if self.alt => self.command(Cmd::MorphToSpare),
                'b' => self.choose_sel_brush(),
                'B' => self.user_br(),
                'c' => self.new_imode(IMode::Circ),
                'C' => self.new_imode(IMode::FCirc),
                'd' => {
                    self.eraser = false;
                    self.new_imode(IMode::Draw);
                }
                'D' => {
                    self.eraser = false;
                    self.cp_chg_pen(0);
                    self.new_imode(IMode::Draw);
                }
                'e' => self.new_imode(IMode::Oval),
                'E' => self.new_imode(IMode::FOval),
                'f' => self.new_imode(IMode::Fill),
                'F' => self.show_fill_type(),
                'g' => self.grid_on = !self.grid_on,
                'G' => self.tog_grid_fixed(),
                'h' => self.half(),
                'H' => self.dubl(),
                'K' => self.guarded(After::Clear),
                'm' => self.toggle_mag(),
                'M' => self.show_move(),
                'N' => self.show_camera(),
                'n' => self.center_point(mx, my),
                'p' => self.toggle_mixer(),
                'q' => self.new_imode(IMode::Curve1),
                'r' => self.new_imode(IMode::Rect),
                'R' => self.new_imode(IMode::FRect),
                's' => self.new_imode(IMode::Shade),
                't' => self.new_imode(IMode::Text1),
                'u' => self.undo(),
                'U' => self.redo(),
                'v' => self.new_imode(IMode::Vect),
                'x' => self.br_flip_x(),
                'y' => self.br_flip_y(),
                'z' => self.br_rot90(),
                'Z' => self.new_imode(IMode::StrBrush),
                '>' => self.mw_zoom(1),
                '<' => self.mw_zoom(-1),
                _ => {}
            },
            Key::Tab => self.command(Cmd::Cycle),
            Key::F(n) if (1..=8).contains(&n) => self.set_mode_menu(n as usize - 1),
            Key::F(9) => self.tog_title(),
            Key::F(10) => self.tog_both(),
            Key::Help => self.help_me(),
            Key::Left => self.mw_scroll(self.fmt.px(8), 0),
            Key::Right => self.mw_scroll(-self.fmt.px(8), 0),
            Key::Up => self.mw_scroll(0, self.fmt.py(8)),
            Key::Down => self.mw_scroll(0, -self.fmt.py(8)),
            Key::Esc => self.escape(),
            // Enter finishes a polygon or lasso, as Space does.
            Key::Return if self.half_done() => self.abort_imode(),
            Key::Delete | Key::Backspace => self.command(Cmd::Delete),
            _ => {}
        }
        self.sync_menus();
    }

    /// One 60 Hz tick: color cycling, the airbrush while held, the text
    /// cursor's blink.
    pub fn tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        self.font_req_poll();
        self.cycle_tick();
        self.play_tick();
        self.move_tick();
        if self.down && self.every_time && self.capture == Some(Capture::Pane(self.cur_pane)) {
            // The airbrush sprays while held still (`LOOPED` events).
            for _ in 0..3 {
                self.airb_splat();
            }
        }
        self.text.blink = self.text.blink.wrapping_add(1);
        self.mixer_follow();
    }

    pub fn do_sym_req(&mut self) {
        self.requester = Some(Requester::symmetry(self));
    }

    pub fn message(&mut self, a: &str, b: &str) {
        self.requester = Some(Requester::message(a, b));
    }

    // ------------------------------------------------------------------
    // Menu commands (MENU.C)
    // ------------------------------------------------------------------

    pub fn command(&mut self, c: Cmd) {
        if self.rgb && rgb_unready(c) {
            // Only a shortcut gets here: the menu greys these out.
            let why = match c {
                Cmd::Cycle => "Color cycling turns the palette, which an RGB picture doesn't use.",
                Cmd::Remap => "Remap moves pixels between palette colors, which an RGB picture doesn't use.",
                _ => "Frame palettes are for indexed animations.",
            };
            self.message(why, "Choose Picture > Mode > Indexed to make it indexed.");
            return;
        }
        match c {
            Cmd::PicMode(true) => self.make_rgb(),
            Cmd::PicMode(false) => self.guarded(After::Indexed),
            Cmd::NewPicture => self.show_new(),
            Cmd::New(i) => self.guarded(After::New(i)),
            Cmd::Undo => self.undo(),
            Cmd::Redo => self.redo(),
            Cmd::Copy => self.copy_to_clipboard(),
            Cmd::Print => self.print(),
            Cmd::PageSetup => self.page_setup(),
            Cmd::About => self.message(
                &format!(" DeluxePaint {}", env!("CARGO_PKG_VERSION")),
                "After Dan Silva's 1986 original for the Amiga",
            ),
            Cmd::OpenRecent(i) => self.guarded(crate::confirm::After::OpenRecent(i)),
            Cmd::ClearRecent => self.clear_recent(),
            Cmd::Paste => self.paste_from_clipboard(),
            Cmd::Depth(d) => self.guarded(After::Depth(d)),
            Cmd::FillType => self.show_fill_type(),
            Cmd::PaintCursor => self.paint_curs_on = !self.paint_curs_on,
            Cmd::Magnifier => self.toggle_mag(),
            Cmd::ZoomIn => self.zoom_step(1, None),
            Cmd::ZoomOut => self.zoom_step(-1, None),
            Cmd::ZoomActual => self.set_zoom(ZOOM_1, None),
            Cmd::ZoomFit => self.zoom_fit(),
            Cmd::PixelGrid => self.pixel_grid = !self.pixel_grid,
            Cmd::StencilMake => self.show_make_stencil(),
            Cmd::StencilRemake => self.remake_stencil(),
            Cmd::StencilPaint => self.toggle_stencil_paint(),
            Cmd::StencilReverse => self.reverse_stencil(),
            Cmd::StencilOn => {
                if self.stencil.is_some() {
                    self.stencil_on = !self.stencil_on;
                }
            }
            Cmd::StencilShow => self.stencil_show = !self.stencil_show,
            Cmd::StencilFree => {
                self.stencil = None;
                self.stencil_colors = None;
                self.stencil_rgb = None;
                self.stencil_on = false;
                self.stencil_painting = false;
                self.stencil_show = false;
            }
            Cmd::BgFix => self.fixed_bg = Some(Arc::new(self.canvas.clone())),
            Cmd::BgFree => self.fixed_bg = None,
            Cmd::BgLockFg => self.lock_fg(),
            Cmd::AntiAlias(i) => {
                self.aa = [AntiAlias::None, AntiAlias::Low, AntiAlias::High][i as usize % 3]
            }
            Cmd::ProcessOn => self.process_on = !self.process_on,
            Cmd::Process(i) => {
                self.process = [Process::Tint, Process::Hue, Process::Value][i as usize % 3];
                self.process_on = true;
            }
            Cmd::TranslucencyOn => self.translucent_on = !self.translucent_on,
            // With no texture, On/Off loads one first (DeluxePaint V).
            Cmd::TextureOn if self.texture.is_none() => self.requests.push(Request::LoadTexture),
            Cmd::TextureOn => self.texture_on = !self.texture_on,
            Cmd::Media(m) => {
                self.media = m.map(|i| dpaint_engine::media::Media::ALL[i]);
                // Media work with a texture (DeluxePaint V): with none on,
                // choose one.
                if self.media.is_some() && !(self.texture_on && self.texture.is_some()) {
                    if self.texture.is_some() {
                        self.texture_on = true;
                    } else {
                        self.requests.push(Request::LoadTexture);
                    }
                }
            }
            Cmd::TextureLoad => self.requests.push(Request::LoadTexture),
            Cmd::TextureInvert => {
                if let Some(t) = &mut self.texture {
                    std::sync::Arc::make_mut(t).invert();
                }
            }
            Cmd::TextureFree => {
                self.texture = None;
                self.texture_on = false;
            }
            Cmd::TranslucencySettings => self.show_translucency(),
            Cmd::PerspDo => self.toggle_persp(),
            Cmd::PerspFill => self.persp_fill_screen(),
            Cmd::PerspReset => self.persp_reset(true),
            Cmd::PerspCenter => {
                self.persp_on = true;
                self.persp_centering = true;
            }
            Cmd::PerspSettings => self.show_persp_settings(),
            Cmd::CanvasSize => self.show_canvas_size(),
            Cmd::CropToBrush => self.crop_to_brush(),
            Cmd::Delete => self.delete_picked(),
            Cmd::Cut => {
                if self.can_delete() {
                    self.copy_to_clipboard();
                    self.delete_picked();
                }
            }
            Cmd::SelectAll => self.select_all(),
            Cmd::AnimLoad => self.guarded(After::OpenAnim),
            Cmd::Move => self.show_move(),
            Cmd::CameraMove => self.show_camera(),
            Cmd::LoadSpare => self.requests.push(Request::LoadSpare),
            Cmd::AnimSave => self.requests.push(Request::SaveAnim),
            Cmd::FrameCount => self.show_anim_form(FormKind::FrameCount),
            Cmd::AddFrames => self.show_anim_form(FormKind::AddFrames),
            Cmd::CopyFrames => self.show_anim_form(FormKind::CopyFrames),
            Cmd::DeleteFrames => self.show_anim_form(FormKind::DeleteFrames),
            Cmd::FrameRate => self.show_anim_form(FormKind::FrameRate),
            Cmd::AnimPanel => {
                self.anim.panel = !self.anim.panel;
                self.fix_mag();
            }
            Cmd::PrevFrame => self.prev_frame(),
            Cmd::NextFrame => self.next_frame(),
            Cmd::GoTo => self.show_anim_form(FormKind::GoTo),
            Cmd::RepeatGoTo => self.go_frame(self.anim.goto),
            Cmd::Play => self.play(1, false, false),
            Cmd::PlayOnce => self.play(1, true, false),
            Cmd::PingPong => self.play(1, false, true),
            Cmd::PlayRange => self.show_anim_form(FormKind::PlayRange),
            Cmd::AnimBrushLoad => self.requests.push(Request::LoadAnimBrush),
            Cmd::AnimBrushSave => self.requests.push(Request::SaveAnimBrush),
            Cmd::AnimBrushPickup => self.show_anim_form(FormKind::AnimBrushPickup),
            Cmd::AnimBrushSettings => self.show_anim_form(FormKind::AnimBrushSettings),
            Cmd::AnimBrushUse => self.use_anim_brush(),
            Cmd::AnimBrushFree => self.free_anim_brush(),
            Cmd::BrushToSpare => self.brush_to_spare(),
            Cmd::FramePalette => self.show_anim_form(crate::forms::FormKind::FramePalette),
            Cmd::FramePaletteInfo => self.show_frame_palette_info(),
            Cmd::SwapSpareBrush => self.swap_spare_brush(),
            Cmd::MorphToSpare => self.show_morph(),
            Cmd::LightTableOn => self.anim.lt.on = !self.anim.lt.on,
            Cmd::LightTableMerge => self.merge_lighttable(),
            Cmd::LightTableDim => self.anim.lt.dim = !self.anim.lt.dim,
            Cmd::LightTableLayer(i) => {
                let l = &mut self.anim.lt.layers[i as usize];
                l.on = !l.on;
                self.anim.lt.on = true;
            }
            Cmd::LightTableSettings => self.show_anim_form(FormKind::LightTable),
            Cmd::ScalePicture => self.show_scale(),
            Cmd::PrevRange => self.step_range(-1),
            Cmd::NextRange => self.step_range(1),
            Cmd::Clear => self.guarded(After::Clear),
            Cmd::TogglePanel => self.tog_both(),
            Cmd::ToggleStatus => self.tog_title(),
            Cmd::Load => self.guarded(After::OpenPicture),
            Cmd::Save => self.requests.push(Request::SavePicture),
            Cmd::SaveAs => self.requests.push(Request::SavePictureAs),
            Cmd::SymCenter => self.new_imode(IMode::SymCent),
            Cmd::Palette => self.toggle_mixer(),
            Cmd::UseBrushPalette => self.use_br_palette(),
            Cmd::RestorePalette => self.restore_palette(),
            Cmd::DefaultPalette => self.default_palette(),
            Cmd::LoadPalette => self.requests.push(Request::LoadPalette),
            Cmd::SavePalette => self.requests.push(Request::SavePalette),
            Cmd::Cycle => self.tog_col_cyc(),
            Cmd::SpareSwap => self.swap_spare(),
            Cmd::PicToSpare => self.copy_to_spare(),
            Cmd::MergeFront => self.merge_spare(true),
            Cmd::MergeBack => self.merge_spare(false),
            Cmd::Dither => self.dither = !self.dither,
            Cmd::Quit => self.guarded(After::Quit),
            Cmd::BrushLoad => self.requests.push(Request::LoadBrush),
            Cmd::BrushSave => {
                if self.brush_defined() {
                    self.requests.push(Request::SaveBrush)
                }
            }
            Cmd::Stretch => self.new_imode(IMode::StrBrush),
            Cmd::Halve => self.br_half(),
            Cmd::Double => self.br_dubl(),
            Cmd::DoubleH => self.br_dubl_x(),
            Cmd::DoubleV => self.br_dubl_y(),
            Cmd::FlipH => self.br_flip_x(),
            Cmd::FlipV => self.br_flip_y(),
            Cmd::Rot90 => self.br_rot90(),
            Cmd::RotAny => self.new_imode(IMode::RotBrush),
            Cmd::Shear => self.new_imode(IMode::ShrBrush),
            Cmd::BgToFg => self.br_bg_to_fg(),
            Cmd::Remap => self.br_remap(),
            Cmd::BendH => self.new_imode(IMode::HBend),
            Cmd::BendV => self.new_imode(IMode::VBend),
            Cmd::Mode(i) => self.set_mode_menu(i),
            Cmd::ChooseFont => self.show_font_chooser(),
            Cmd::FontBold => self.toggle_font_style(|c| c.bold = !c.bold),
            Cmd::FontItalic => self.toggle_font_style(|c| c.italic = !c.italic),
            Cmd::FontUnderline => self.toggle_font_style(|c| c.underline = !c.underline),
            Cmd::FontSmooth => self.toggle_font_style(|c| c.smooth = !c.smooth),
            Cmd::AddFontFolder => self.requests.push(Request::AddFontFolder),
            Cmd::ForgetFontFolders => {
                self.font_dirs.clear();
                self.find_fonts();
                self.save_prefs(None);
            }
            Cmd::PrefHandle => self.mid_handle = !self.mid_handle,
            Cmd::PrefCoords => {
                self.disp_coords = !self.disp_coords;
                if !self.disp_coords {
                    self.coords = None;
                }
            }
            Cmd::PrefFastFeedback => self.fast_fb = !self.fast_fb,
        }
        self.sync_menus();
    }

    // ------------------------------------------------------------------
    // Loading
    // ------------------------------------------------------------------

    /// Changes how many colors the picture has: 2 to the `depth`. Gaining
    /// colors keeps the palette and fills the new entries from the default
    /// palette; losing them folds the picture's pixels into what is left.
    pub fn set_depth(&mut self, depth: u32) {
        let depth = depth.clamp(1, 8);
        if depth == self.fmt.depth {
            return;
        }
        self.abort_imode();
        self.kill_ccyc();
        let old_n = self.n_colors;
        self.fmt.depth = depth;
        let n = self.fmt.n_colors();
        self.n_colors = n;
        self.ps.n_colors = n as u16;
        if n > old_n {
            let d = palette::default_palette(depth);
            let mut cols = self.colors;
            cols[old_n..n].copy_from_slice(&d[old_n..n]);
            self.load_colors(&cols);
        } else if !self.rgb {
            // (An RGB picture's pixels are colors: only the palette shrinks.)
            let mask = (n - 1) as Pixel;
            let frames = self.anim.frames.iter_mut().flat_map(|f| f.pixels.iter_mut());
            for p in self.canvas.pixels.iter_mut().chain(self.undo.pixels.iter_mut()).chain(frames) {
                *p &= mask;
            }
            // Steps would bring back colors the picture no longer has.
            self.history_clear();
            if let Some(sp) = self.spare.as_mut() {
                for p in sp.pixels.iter_mut() {
                    *p &= mask;
                }
            }
            for r in self.ranges.iter_mut() {
                r.low = r.low.min(mask as u8);
                r.high = r.high.min(mask as u8);
            }
        }
        self.prev_colors = self.colors;
        let (fg, bg) = (self.ps.fg, self.ps.bg);
        self.cp_chg_col(fg);
        self.cp_chg_bg(bg.min((n - 1) as Pixel));
        self.set_cyc_paint();
    }

    /// Starts a new picture of w by h in the background color.
    pub fn new_picture(&mut self, w: i32, h: i32) {
        self.abort_imode();
        let bg = self.ps.bg;
        self.resize_picture(w, h, bg);
        self.pic_path = None;
        self.anim.path = None;
        self.mark_saved();
    }

    /// A new picture of a preset size (0 by 0: the window's), for the
    /// snapshot tool's scripts; File ▸ New… is `newreq.rs`.
    pub fn new_sized(&mut self, i: usize) {
        let (w, h) = match menus::NEW_SIZES[i] {
            (0, 0) => {
                let mb = self.main_box();
                (mb.w, mb.h)
            }
            size => size,
        };
        self.new_picture(w, h);
    }

    /// Picture ▸ Canvas Size: crop the picture or add room around it.
    pub fn show_canvas_size(&mut self) {
        let ctls = vec![
            Ctl::Number {
                label: "Width",
                value: self.canvas.w,
                min: 1,
                max: MAX_PIC,
                slider: false,
            },
            Ctl::Number {
                label: "Height",
                value: self.canvas.h,
                min: 1,
                max: MAX_PIC,
                slider: false,
            },
            Ctl::Choice {
                label: "Horizontal",
                options: &["Left", "Center", "Right"],
                value: 1,
            },
            Ctl::Choice {
                label: "Vertical",
                options: &["Top", "Middle", "Bottom"],
                value: 1,
            },
        ];
        self.show_form(FormKind::CanvasSize, ctls);
    }

    /// Picture ▸ Scale Picture: the picture stretched or shrunk.
    pub fn show_scale(&mut self) {
        let ctls = vec![
            Ctl::Number {
                label: "Width",
                value: self.canvas.w,
                min: 1,
                max: MAX_PIC,
                slider: false,
            },
            Ctl::Number {
                label: "Height",
                value: self.canvas.h,
                min: 1,
                max: MAX_PIC,
                slider: false,
            },
            Ctl::Choice {
                label: "Proportions",
                options: &["Keep", "Free"],
                value: 0,
            },
            Ctl::Choice {
                label: "Method",
                options: &["Sharp", "Smooth"],
                value: 0,
            },
        ];
        self.show_form(FormKind::Scale, ctls);
        if let Some(Requester::Form(f)) = self.requester.as_mut() {
            f.aspect = Some(Aspect {
                w_row: 0,
                h_row: 1,
                choice_row: 2,
                ratio: self.canvas.w as f64 / self.canvas.h.max(1) as f64,
            });
        }
    }

    /// Resizes the picture by `f` (given a bitmap, the color for new area,
    /// and whether it is a mask), and with it the spare page, stencil and
    /// fixed background. Undo puts it all back.
    /// Picture ▸ Canvas Size with the picture at the top left (the
    /// snapshot tool).
    pub fn canvas_size_to(&mut self, w: i32, h: i32) {
        self.resize_all(w, h, |bm, fill, _| resize::canvas_size(bm, w, h, 0, 0, fill));
    }

    fn resize_all(&mut self, w: i32, h: i32, f: impl Fn(&Bitmap, Pixel, bool) -> Bitmap) {
        self.abort_imode();
        self.checkpoint();
        let bg = self.ps.bg;
        let old = std::mem::replace(&mut self.canvas, Bitmap::new(0, 0, 0));
        self.canvas = f(&old, bg, false);
        let spare = self.spare.as_ref().map(|s| f(s, self.spare_xpc, false));
        let stencil = self.stencil.as_ref().map(|s| Arc::new(f(s, 0, true)));
        let fixed = self.fixed_bg.as_ref().map(|s| Arc::new(f(s, bg, false)));
        let cur = self.anim.cur;
        let frames: Vec<Bitmap> = self
            .anim
            .frames
            .iter()
            .enumerate()
            .map(|(i, fr)| if i == cur { Bitmap::new(0, 0, 0) } else { f(fr, bg, false) })
            .collect();
        let extra = ResizeUndo {
            frames: std::mem::replace(&mut self.anim.frames, frames),
            spare: std::mem::replace(&mut self.spare, spare),
            stencil: std::mem::replace(&mut self.stencil, stencil),
            fixed_bg: std::mem::replace(&mut self.fixed_bg, fixed),
            sym: (self.sym.cx, self.sym.cy),
        };
        self.undo = old;
        self.undo_frame = self.anim.cur;
        self.undo_extra = Some(Box::new(extra));
        self.sym.cx = w / 2;
        self.sym.cy = h / 2;
        self.fix_mag();
    }

    /// Makes the picture w by h, filled with c: the undo copy and spare
    /// page go, the symmetry center moves to the middle and the view
    /// re-centers.
    pub(crate) fn resize_picture(&mut self, w: i32, h: i32, c: Pixel) {
        let (w, h) = (w.clamp(1, MAX_PIC), h.clamp(1, MAX_PIC));
        self.canvas = Bitmap::new(w, h, c);
        self.undo = Bitmap::new(w, h, c);
        self.undo_extra = None;
        self.reset_frames();
        self.history_clear();
        self.spare = None;
        self.new_spare = true;
        self.sym.cx = w / 2;
        self.sym.cy = h / 2;
        self.src_pos = (0, 0);
        self.zoom = ZOOM_1;
        self.mag_pos = (0, 0);
        self.remove_mag();
        self.fix_mag();
    }

    /// Puts a loaded picture in place, at its own size, with its palette
    /// and ranges.
    pub fn set_picture(&mut self, bm: &Bitmap, colors: &[Rgb], ranges: &[Range], depth: u32) {
        self.abort_imode();
        self.kill_ccyc();
        // Take on the picture's number of colors.
        if (1..=8).contains(&depth) {
            self.set_depth(depth);
        }
        self.prev_colors = self.colors;
        let mask = (self.n_colors - 1) as Pixel;
        if self.n_frames() > 1 && bm.w == self.canvas.w && bm.h == self.canvas.h {
            // Into the current frame of the animation.
            self.undo_save();
        } else {
            self.resize_picture(bm.w, bm.h, 0);
        }
        for (d, s) in self.canvas.pixels.iter_mut().zip(bm.pixels.iter()) {
            *d = s & mask;
        }
        self.undo = self.canvas.clone();
        self.history_clear();
        for (i, &c) in colors.iter().take(self.n_colors).enumerate() {
            self.colors[i] = c;
        }
        self.cyc_colors = self.colors;
        if !ranges.is_empty() {
            self.ranges = [Range::default(); MAX_CYCLES];
        }
        for (i, r) in ranges.iter().take(MAX_CYCLES).enumerate() {
            self.ranges[i] = *r;
        }
        self.set_cyc_paint();
    }

    /// Makes a loaded brush current.
    pub fn set_brush(&mut self, b: Brush, colors: &[Rgb]) {
        let mut b = b;
        if self.rgb {
            // In an RGB picture, its pixels become its colors.
            let col = |p: Pixel| colors.get(p as usize).copied().unwrap_or(0);
            let mask = b.mask.clone();
            for p in b.pict.pixels.iter_mut() {
                *p = col(*p);
            }
            b.xpcolor = col(b.xpcolor);
            b.mask = mask;
        } else {
            let mask = (self.n_colors - 1) as Pixel;
            for p in b.pict.pixels.iter_mut() {
                *p &= mask;
            }
            b.xpcolor &= mask;
            b.remask();
        }
        self.set_brush_pixels(b, colors);
    }

    /// Makes a brush current whose pixels are already the picture's kind.
    pub fn set_brush_pixels(&mut self, b: Brush, colors: &[Rgb]) {
        self.brush = Some(b);
        self.anim.brush_on = false;
        self.clear_br_xform();
        let mut cols = self.colors;
        for (i, &c) in colors.iter().take(MAX_COLORS).enumerate() {
            cols[i] = c;
        }
        self.load_br_colors = cols;
        self.pen = USER_BRUSH;
        self.user_br();
    }
}

/// Cycle paint mode's steps between two of a range's colors, in an RGB
/// picture.
const CYCLE_STEPS: usize = 8;

/// What has no meaning in an RGB picture: the commands that work on
/// palette indexes.
pub fn rgb_unready(c: Cmd) -> bool {
    matches!(
        c,
        Cmd::Cycle
            | Cmd::FramePalette
            | Cmd::FramePaletteInfo
            | Cmd::Remap
    )
}

fn draw_distance(dx: i32, dy: i32) -> i32 {
    dpaint_engine::geom::distance(dx, dy)
}

/// A key, as DeluxePaint's keyboard handler sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    /// A numeric-keypad key ('\n' for its Enter).
    Pad(char),
    F(u8),
    Help,
    Tab,
    Esc,
    Return,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
}
