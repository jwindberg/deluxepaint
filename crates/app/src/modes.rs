//! The interaction modes (PRISM.H `IM_*`, PAINTW.C `imodes[]`): what each
//! mode does with the mouse, its flags, cursor, control-panel activity and
//! the mode that follows it.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IMode {
    Null,
    Shade,
    Draw,
    Vect,
    Curve1,
    Curve2,
    Rect,
    FRect,
    Circ,
    FCirc,
    Oval,
    FOval,
    SelBrush,
    MagSpec,
    Fill,
    Text1,
    Text2,
    GridSpec,
    SymCent,
    ReadPix,
    StrBrush,
    RotBrush,
    ShrBrush,
    SizePen,
    Poly,
    Poly2,
    FPoly,
    FPoly2,
    AirBrush,
    /// Picking up a fill pattern: stubbed out in DeluxePaint itself.
    #[allow(dead_code)]
    GetFPat,
    HBend,
    VBend,
}

// Mode flags (PRISM.H).
pub const PERM: u16 = 1;
pub const NOGR: u16 = 1 << 1;
pub const NOBR: u16 = 1 << 2;
pub const NOSYM: u16 = 1 << 3;
pub const SYMUP: u16 = 1 << 4;
pub const SYMDN: u16 = 1 << 5;
pub const SLAVE: u16 = 1 << 6;
pub const NOLOCK: u16 = 1 << 7;
pub const EVTIM: u16 = 1 << 8;
pub const PNTWDN: u16 = 1 << 9;
pub const COMPLETE: u16 = 1 << 10;
pub const RIGHTBUT: u16 = 1 << 11;
pub const NOERASE: u16 = 1 << 12;
pub const NOCON: u16 = 1 << 13;
pub const SYMALL: u16 = SYMUP | SYMDN;

/// The pointer a mode shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    /// The arrow, or the crosshair when painting with a pen.
    Default,
    Fill,
    #[allow(dead_code)]
    Cross,
    #[allow(dead_code)]
    Zzz,
    Size,
    Pick,
}

// Control-panel activities (PRISM.H `*Act`).
pub const NULL_ACT: u8 = 0;
pub const SHADE_ACT: u8 = 1;
pub const DRAW_ACT: u8 = 2;
pub const VECT_ACT: u8 = 3;
pub const CURV_ACT: u8 = 4;
pub const FILL_ACT: u8 = 5;
pub const AIRB_ACT: u8 = 6;
pub const RECT_ACT: u8 = 7;
pub const FRECT_ACT: u8 = 8;
pub const CIRC_ACT: u8 = 9;
pub const FCIRC_ACT: u8 = 10;
pub const OVAL_ACT: u8 = 11;
pub const FOVAL_ACT: u8 = 12;
pub const POLY_ACT: u8 = 13;
pub const FPOLY_ACT: u8 = 14;
pub const SELB_ACT: u8 = 15;
pub const TEXT_ACT: u8 = 16;
pub const GRID_ACT: u8 = 17;
pub const SYM_ACT: u8 = 18;
pub const MAG_ACT: u8 = 19;

pub struct Desc {
    pub flags: u16,
    pub cursor: Cursor,
    pub activity: u8,
    /// How many of the points symmetry moves (m, l, s, e, ps, pe).
    pub npts: usize,
    pub next: Option<IMode>,
}

const fn d(flags: u16, cursor: Cursor, activity: u8, npts: usize, next: Option<IMode>) -> Desc {
    Desc {
        flags,
        cursor,
        activity,
        npts,
        next,
    }
}

impl IMode {
    /// The master mode table (`imodes[]`).
    pub fn desc(self) -> Desc {
        use Cursor::{Default, Pick, Size};
        use IMode::*;
        match self {
            Null => d(NOLOCK | NOSYM | NOBR, Default, NULL_ACT, 1, None),
            Shade => d(PERM | SYMUP | PNTWDN, Default, SHADE_ACT, 1, None),
            Draw => d(PERM | NOGR | SYMUP | PNTWDN, Default, DRAW_ACT, 2, None),
            Vect => d(PERM | SYMALL, Default, VECT_ACT, 3, None),
            Curve1 => d(PERM | SYMALL, Default, CURV_ACT, 3, Some(Curve2)),
            Curve2 => d(SLAVE, Default, CURV_ACT, 6, None),
            Rect => d(NOCON | SYMALL, Default, RECT_ACT, 3, None),
            FRect => d(NOCON | NOBR | SYMALL, Default, FRECT_ACT, 3, None),
            Circ => d(SYMALL, Default, CIRC_ACT, 3, None),
            FCirc => d(NOBR | SYMALL, Default, FCIRC_ACT, 3, None),
            Oval => d(SYMALL, Default, OVAL_ACT, 3, None),
            FOval => d(NOBR | SYMALL, Default, FOVAL_ACT, 3, None),
            SelBrush => d(NOSYM | NOLOCK, Default, SELB_ACT, 1, None),
            MagSpec => d(NOBR | NOGR | NOSYM | NOLOCK, Default, NULL_ACT, 1, None),
            Fill => d(NOBR | NOGR | SYMALL, Cursor::Fill, FILL_ACT, 1, None),
            Text1 => d(NOLOCK | NOBR | NOSYM, Default, TEXT_ACT, 1, Some(Text2)),
            Text2 => d(NOBR | NOSYM | SLAVE, Default, TEXT_ACT, 1, Some(Text2)),
            GridSpec => d(NOBR | NOGR | NOSYM | NOLOCK, Default, NULL_ACT, 1, None),
            SymCent => d(NOBR | NOSYM | NOLOCK, Default, NULL_ACT, 1, None),
            ReadPix => d(NOBR | NOGR | NOSYM | NOLOCK, Pick, NULL_ACT, 1, None),
            StrBrush => d(NOCON | NOSYM | NOLOCK, Size, NULL_ACT, 1, None),
            RotBrush => d(NOGR | NOSYM | NOLOCK, Default, NULL_ACT, 1, None),
            ShrBrush => d(NOSYM | NOLOCK, Default, NULL_ACT, 1, None),
            SizePen => d(NOERASE | NOSYM | NOGR | NOLOCK, Size, NULL_ACT, 1, None),
            Poly => d(SYMALL, Default, POLY_ACT, 6, Some(Poly2)),
            Poly2 => d(SYMALL | SLAVE, Default, POLY_ACT, 6, Some(Poly2)),
            FPoly => d(NOBR | SYMALL, Default, FPOLY_ACT, 6, Some(FPoly2)),
            FPoly2 => d(
                COMPLETE | NOBR | SYMALL | SLAVE,
                Default,
                FPOLY_ACT,
                6,
                Some(FPoly2),
            ),
            AirBrush => d(
                PERM | SYMUP | NOGR | PNTWDN | EVTIM,
                Default,
                AIRB_ACT,
                1,
                None,
            ),
            GetFPat => d(NOSYM | NOBR, Default, NULL_ACT, 1, None),
            HBend => d(NOGR | NOSYM | NOLOCK, Default, NULL_ACT, 1, None),
            VBend => d(NOGR | NOSYM | NOLOCK, Default, NULL_ACT, 1, None),
        }
    }
}

/// The control-panel button an activity lights (`butForAct`): bit 5 marks
/// a left-side (hollow) shape, bit 6 a right-side (filled) one.
pub const NO_ACT_BUT: u8 = 128;
pub const LBACT: u8 = 32;
pub const RBACT: u8 = 64;
pub const BUT_FOR_ACT: [u8; 23] = [
    NO_ACT_BUT,
    0,
    1,
    2,
    3,
    4,
    5,
    32 + 6,
    64 + 6,
    32 + 7,
    64 + 7,
    32 + 8,
    64 + 8,
    32 + 9,
    64 + 9,
    10,
    11,
    12,
    13,
    14,
    15,
    16,
    17,
];
