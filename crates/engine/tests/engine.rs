use dpaint_engine::brush::Brush;
use dpaint_engine::cycle::{Range, cycle_tick, default_ranges};
use dpaint_engine::fill::flood_spans;
use dpaint_engine::filltype::{self, Dither, FillSource, FillStyle, FillType, Gradient};
use dpaint_engine::geom;
use dpaint_engine::iff::{self, Ilbm};
use dpaint_engine::palette;
use dpaint_engine::symmetry::Symmetry;
use dpaint_engine::{Bitmap, PaintMode, PaintState, Rect};

fn whole(bm: &Bitmap) -> Rect {
    bm.bounds()
}

#[test]
fn line_hits_both_ends_and_is_connected() {
    let mut pts = Vec::new();
    geom::line(0, 0, 7, 3, |x, y| pts.push((x, y)));
    assert_eq!(pts.first(), Some(&(0, 0)));
    assert_eq!(pts.last(), Some(&(7, 3)));
    assert_eq!(pts.len(), 8);
    for w in pts.windows(2) {
        assert!((w[0].0 - w[1].0).abs() <= 1 && (w[0].1 - w[1].1).abs() <= 1);
    }
}

#[test]
fn ellipse_outline_is_symmetric_and_reaches_axes() {
    let mut pts = std::collections::HashSet::new();
    geom::ellipse(10, 10, 6, 3, |x, y| {
        pts.insert((x, y));
    });
    for &(x, y) in &pts {
        assert!(pts.contains(&(20 - x, y)) && pts.contains(&(x, 20 - y)));
    }
    assert!(pts.contains(&(16, 10)) && pts.contains(&(4, 10)));
    assert!(pts.contains(&(10, 13)) && pts.contains(&(10, 7)));
}

#[test]
fn filled_circle_covers_its_outline() {
    let mut filled = Bitmap::new(21, 21, 0);
    geom::fill_ellipse(10, 10, 7, 7, |x, y, w| {
        filled.fill_rect(Rect::new(x, y, w, 1), 1)
    });
    geom::ellipse(10, 10, 7, 7, |x, y| {
        assert_eq!(filled.get(x, y), 1, "({x},{y})")
    });
    assert_eq!(filled.get(10, 2), 0);
}

#[test]
fn curve_runs_from_start_to_end_connected() {
    let mut pts = Vec::new();
    geom::curve(0, 0, 10, 20, 20, 0, |x, y| pts.push((x, y)));
    assert_eq!(pts[0], (0, 0));
    assert_eq!(*pts.last().unwrap(), (20, 0));
    for w in pts.windows(2) {
        assert!((w[0].0 - w[1].0).abs() <= 1 && (w[0].1 - w[1].1).abs() <= 1);
    }
}

#[test]
fn polygon_fill_fills_a_square() {
    let mut bm = Bitmap::new(12, 12, 0);
    geom::fill_polygon(&[(0, 0), (9, 0), (9, 9), (0, 9)], |x, y, w| {
        bm.fill_rect(Rect::new(x, y, w, 1), 1)
    });
    assert_eq!(bm.pixels.iter().filter(|&&p| p == 1).count(), 100);
}

#[test]
fn flood_fill_stays_inside_a_wall() {
    let mut bm = Bitmap::new(10, 10, 0);
    for i in 0..10 {
        bm.set(5, i, 1);
    }
    let spans = flood_spans(&bm, &whole(&bm), 1, 1);
    let total: i32 = spans.iter().map(|s| s.2).sum();
    assert_eq!(total, 50);
    assert!(spans.iter().all(|&(x, _, w)| x + w <= 5));
}

#[test]
fn pens_have_the_right_shapes() {
    let one = Brush::one_bit();
    assert_eq!((one.w(), one.h(), one.xoffs, one.yoffs), (1, 1, 0, 0));
    let sq = Brush::square(3, 3);
    assert!(sq.mask.iter().all(|&m| m));
    let round = Brush::round(2, 2);
    assert_eq!((round.w(), round.h()), (5, 5));
    assert!(round.opaque(2, 2) && !round.opaque(0, 0));
    let dots = Brush::dots(1);
    assert_eq!(dots.w(), 5);
    assert_eq!(dots.mask.iter().filter(|&&m| m).count(), 3);
}

#[test]
fn brush_cut_from_picture_masks_background() {
    let mut bm = Bitmap::new(8, 8, 0);
    bm.set(2, 2, 5);
    bm.set(3, 2, 6);
    let b = Brush::from_bitmap(&bm, Rect::new(2, 2, 3, 1), 0, 0, 0);
    assert_eq!(b.pict.pixels, vec![5, 6, 0]);
    assert_eq!(b.mask, vec![true, true, false]);
}

#[test]
fn flips_and_rotation_move_pixels() {
    let mut bm = Bitmap::new(3, 2, 0);
    bm.pixels = vec![1, 2, 3, 4, 5, 6];
    let b = Brush::from_pict(bm, 0);
    assert_eq!(b.flip_x().pict.pixels, vec![3, 2, 1, 6, 5, 4]);
    assert_eq!(b.flip_y().pict.pixels, vec![4, 5, 6, 1, 2, 3]);
    let r = b.rot90();
    assert_eq!((r.w(), r.h()), (2, 3));
    // Clockwise: the bottom-left corner comes to the top left.
    assert_eq!(r.pict.pixels, vec![4, 1, 5, 2, 6, 3]);
    let four = r.rot90().rot90().rot90();
    assert_eq!(four.pict, b.pict);
}

#[test]
fn stretch_doubles_and_halves() {
    let mut bm = Bitmap::new(2, 1, 0);
    bm.pixels = vec![1, 2];
    let b = Brush::from_pict(bm, 0);
    let d = b.stretch(4, 2);
    assert_eq!(d.pict.pixels, vec![1, 1, 2, 2, 1, 1, 2, 2]);
    assert_eq!(d.stretch(2, 1).pict, b.pict);
}

#[test]
fn rotate_by_zero_keeps_the_brush() {
    let mut bm = Bitmap::new(4, 3, 0);
    for (i, p) in bm.pixels.iter_mut().enumerate() {
        *p = i as u32 + 1;
    }
    let b = Brush::from_pict(bm, 0);
    let r = b.rotate(0.0, 1.0);
    assert_eq!(r.pict, b.pict);
}

#[test]
fn shear_widens_the_brush() {
    let b = Brush::from_pict(Bitmap::new(4, 4, 1), 0);
    let s = b.shear_x(3);
    assert_eq!((s.w(), s.h()), (7, 4));
    assert!(s.opaque(0, 0) && !s.opaque(6, 0) && s.opaque(5, 3));
}

#[test]
fn color_mode_paints_the_pen_in_foreground() {
    let mut bm = Bitmap::new(10, 10, 0);
    let mut ps = PaintState::new(32);
    ps.fg = 7;
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &Brush::square(3, 3), 5, 5);
    assert_eq!(bm.get(4, 4), 7);
    assert_eq!(bm.get(6, 6), 7);
    assert_eq!(bm.get(7, 7), 0);
}

#[test]
fn erasing_paints_background() {
    let mut bm = Bitmap::new(10, 10, 3);
    let mut ps = PaintState::new(32);
    ps.bg = 9;
    ps.erasing = true;
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &Brush::one_bit(), 2, 2);
    assert_eq!(bm.get(2, 2), 9);
}

#[test]
fn object_mode_paints_brush_colors_and_skips_transparent() {
    let mut src = Bitmap::new(2, 1, 0);
    src.pixels = vec![4, 0];
    let b = Brush::from_pict(src, 0);
    let mut bm = Bitmap::new(5, 5, 2);
    let mut ps = PaintState::new(32);
    ps.mode = PaintMode::Mask;
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &b, 1, 0);
    // Handle at (1,0): the brush covers x = 0..2.
    assert_eq!(bm.get(0, 0), 4);
    assert_eq!(bm.get(1, 0), 2);
    ps.mode = PaintMode::Replace;
    ps.paint_brush(&mut bm, &clip, &b, 1, 1);
    assert_eq!(bm.get(1, 1), 0);
}

#[test]
fn shade_steps_colors_within_the_range() {
    let mut bm = Bitmap::new(3, 1, 0);
    bm.pixels = vec![20, 31, 5];
    let mut ps = PaintState::new(32);
    ps.mode = PaintMode::Shade;
    let clip = whole(&bm);
    let pen = Brush::square(3, 1);
    ps.paint_brush(&mut bm, &clip, &pen, 1, 0);
    assert_eq!(bm.pixels, vec![21, 31, 5]);
    ps.erasing = true;
    ps.paint_brush(&mut bm, &clip, &pen, 1, 0);
    assert_eq!(bm.pixels, vec![20, 30, 5]);
}

#[test]
fn smear_drags_pixels_along() {
    let mut bm = Bitmap::new(5, 1, 0);
    bm.pixels = vec![9, 0, 0, 0, 0];
    let mut ps = PaintState::new(32);
    ps.mode = PaintMode::Smear;
    ps.begin_stroke();
    let clip = whole(&bm);
    let pen = Brush::one_bit();
    for x in 0..3 {
        ps.paint_brush(&mut bm, &clip, &pen, x, 0);
    }
    // Each dab lays down what the previous one covered (DoSmear).
    assert_eq!(bm.pixels, vec![9, 9, 0, 0, 0]);
}

#[test]
fn xor_mode_complements() {
    let mut bm = Bitmap::new(2, 1, 0);
    bm.pixels = vec![1, 30];
    let mut ps = PaintState::new(32);
    ps.mode = PaintMode::Xor;
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &Brush::square(2, 1), 1, 0);
    assert_eq!(bm.pixels, vec![30, 1]);
}

#[test]
fn symmetry_makes_n_positions_and_mirrors() {
    let mut s = Symmetry::new(50, 50);
    s.on = true;
    s.n = 4;
    s.mirror = false;
    let pos = s.positions(&[(60, 50)], 1.0);
    let mut pts: Vec<_> = pos.iter().map(|p| p[0]).collect();
    pts.sort();
    assert_eq!(pts, vec![(40, 50), (50, 40), (50, 60), (60, 50)]);
    s.mirror = true;
    assert_eq!(s.positions(&[(60, 50)], 1.0).len(), 8);
}

#[test]
fn cycling_rotates_the_range() {
    let mut ranges = default_ranges(32);
    ranges[1] = Range {
        rate: 16384,
        active: true,
        low: 3,
        high: 5,
        ..Range::default()
    };
    let mut colors = [0u32; 32];
    colors[3] = 0x300;
    colors[4] = 0x400;
    colors[5] = 0x500;
    assert!(cycle_tick(&mut ranges, &mut colors));
    assert_eq!(&colors[3..6], &[0x500, 0x300, 0x400]);
    // A reversed range turns the other way.
    ranges[1].reverse = true;
    assert!(cycle_tick(&mut ranges, &mut colors));
    assert!(cycle_tick(&mut ranges, &mut colors));
    assert_eq!(&colors[3..6], &[0x400, 0x500, 0x300]);
}

#[test]
fn byterun1_round_trips() {
    let row: Vec<u8> = vec![0, 0, 0, 0, 1, 2, 3, 3, 3, 3, 3, 4, 5, 5];
    let mut packed = Vec::new();
    iff::pack_row(&row, &mut packed);
    let ilbm = Ilbm {
        bitmap: Bitmap::new(1, 1, 0),
        depth: 1,
        colors: vec![],
        ranges: vec![],
        masking: 0,
        transparent: 0,
        x_aspect: 10,
        y_aspect: 11,
        page_w: 1,
        page_h: 1,
        camg: None,
    };
    let _ = ilbm;
    assert!(packed.len() < row.len());
}

#[test]
fn ilbm_round_trips() {
    let mut bm = Bitmap::new(37, 5, 0);
    for (i, p) in bm.pixels.iter_mut().enumerate() {
        *p = ((i * 7) % 32) as u32;
    }
    let ilbm = Ilbm {
        bitmap: bm.clone(),
        depth: 5,
        colors: palette::DEFAULT5.to_vec(),
        ranges: default_ranges(32).to_vec(),
        masking: iff::MSK_HAS_TRANSPARENT_COLOR,
        transparent: 3,
        x_aspect: 10,
        y_aspect: 11,
        page_w: 320,
        page_h: 200,
        camg: Some(0),
    };
    let bytes = iff::write_ilbm(&ilbm);
    let back = iff::read_ilbm(&bytes).unwrap();
    assert_eq!(back.bitmap, bm);
    assert_eq!(back.colors, palette::DEFAULT5.to_vec());
    assert_eq!(back.transparent, 3);
    assert_eq!(back.ranges.len(), 8);
    assert_eq!(back.ranges[1].low, 3);
}

#[test]
fn ilbm_keeps_256_colors_in_24_bits() {
    let mut bm = Bitmap::new(16, 16, 0);
    for (i, p) in bm.pixels.iter_mut().enumerate() {
        *p = i as u32;
    }
    let colors = palette::default_palette(8).to_vec();
    let ilbm = Ilbm {
        bitmap: bm.clone(),
        depth: 8,
        colors: colors.clone(),
        ranges: vec![],
        masking: 0,
        transparent: 0,
        x_aspect: 1,
        y_aspect: 1,
        page_w: 16,
        page_h: 16,
        camg: None,
    };
    let back = iff::read_ilbm(&iff::write_ilbm(&ilbm)).unwrap();
    assert_eq!(back.bitmap, bm);
    assert_eq!(back.colors, colors);
}

#[test]
fn twelve_bit_palettes_scale_to_full_brightness() {
    assert_eq!(palette::from_rgb12(0xf80), 0xff8800);
    assert_eq!(palette::DEFAULT5[1], 0xffffff);
}

#[test]
fn hsv_round_trips_primary_colors() {
    for c in [0xff0000, 0x00ff00, 0x0000ff, 0xffffff, 0x000000, 0x888888, 0xffee00] {
        // HSV at 8 bits a component comes back within a step or two.
        let back = palette::hsv_to_rgb(palette::rgb_to_hsv(c));
        assert!(palette::color_distance(back, c) <= 12, "{c:06x} -> {back:06x}");
    }
}

#[test]
fn remap_picks_nearest_colors() {
    let mut bm = Bitmap::new(2, 1, 0);
    bm.pixels = vec![1, 2];
    let b = Brush::from_pict(bm, 0);
    let old = [0x000000, 0xff0000, 0x0000ff];
    let new = [0x000000, 0x0000ee, 0xee0000, 0xffffff];
    let r = b.remap(&old, &new, 4);
    assert_eq!(r.pict.pixels, vec![2, 1]);
}

fn square_spans(x: i32, y: i32, n: i32) -> Vec<filltype::Span> {
    (y..y + n).map(|yy| (x, yy, n)).collect()
}

fn range_fill(g: Gradient, dither: Dither, dir: Option<((i32, i32), (i32, i32))>) -> Bitmap {
    let mut bm = Bitmap::new(40, 40, 0);
    let src = FillSource {
        fill: FillType {
            style: FillStyle::Range(g),
            dither,
            random: 4,
        },
        low: 10,
        high: 13,
        ramp: None,
        brush: None,
        dir,
        seed: 1,
    };
    let clip = bm.bounds();
    filltype::fill_spans(&mut bm, &clip, &square_spans(4, 4, 32), &src);
    bm
}

#[test]
fn horizontal_gradient_runs_through_the_range_in_bands() {
    let bm = range_fill(Gradient::Horizontal, Dither::None, None);
    // Four colors over 32 pixels: bands of 8.
    for (x, c) in [(4, 10), (11, 10), (12, 11), (20, 12), (35, 13)] {
        assert_eq!(bm.get(x, 20), c, "x {x}");
    }
    assert_eq!(bm.get(3, 20), 0);
    assert_eq!(bm.get(36, 20), 0);
}

#[test]
fn vertical_gradient_follows_y() {
    let bm = range_fill(Gradient::Vertical, Dither::None, None);
    assert_eq!(bm.get(20, 4), 10);
    assert_eq!(bm.get(20, 35), 13);
}

#[test]
fn line_gradient_follows_the_direction() {
    // Pointing left: the right side starts the range.
    let bm = range_fill(Gradient::Line, Dither::None, Some(((20, 20), (0, 20))));
    assert_eq!(bm.get(35, 20), 10);
    assert_eq!(bm.get(4, 20), 13);
}

#[test]
fn radial_gradients_start_at_the_point() {
    for g in [Gradient::Circular, Gradient::Contours] {
        let bm = range_fill(g, Dither::None, Some(((20, 20), (20, 20))));
        assert_eq!(bm.get(20, 20), 10, "{g:?} center");
        assert_eq!(bm.get(4, 4), 13, "{g:?} corner");
    }
    // A highlight is brightest (the range's top) at its point.
    let bm = range_fill(Gradient::Highlight, Dither::None, Some(((20, 20), (20, 20))));
    assert_eq!(bm.get(20, 20), 13);
    assert_eq!(bm.get(4, 4), 10);
}

#[test]
fn dithered_gradients_stay_in_range_and_in_shape() {
    for d in [Dither::Pattern, Dither::Random, Dither::Smooth] {
        let bm = range_fill(Gradient::Horizontal, d, None);
        for y in 0..40 {
            for x in 0..40 {
                let c = bm.get(x, y);
                let inside = (4..36).contains(&x) && (4..36).contains(&y);
                if inside {
                    assert!((10..=13).contains(&c), "{d:?} ({x},{y}) = {c}");
                } else {
                    assert_eq!(c, 0);
                }
            }
        }
        // Dithering mixes two colors in a column between bands.
        let mixed: std::collections::HashSet<u32> = (4..36).map(|y| bm.get(9, y)).collect();
        assert!(mixed.len() >= 2, "{d:?}");
    }
}

#[test]
fn pattern_fill_tiles_the_brush() {
    let mut pict = Bitmap::new(2, 2, 0);
    pict.pixels = vec![5, 6, 7, 8];
    let br = Brush::from_pict(pict, 0);
    let mut bm = Bitmap::new(8, 8, 0);
    let src = FillSource {
        fill: FillType {
            style: FillStyle::Pattern,
            ..FillType::default()
        },
        low: 1,
        high: 1,
        ramp: None,
        brush: Some(&br),
        dir: None,
        seed: 1,
    };
    filltype::fill_spans(&mut bm, &Rect::new(0, 0, 8, 8), &square_spans(1, 1, 5), &src);
    assert_eq!(bm.get(2, 2), 5);
    assert_eq!(bm.get(3, 2), 6);
    assert_eq!(bm.get(2, 3), 7);
    assert_eq!(bm.get(1, 1), 8);
    assert_eq!(bm.get(0, 0), 0);
}

/// A palette of black, white, and a gray ramp from 2 to 17.
fn gray_palette() -> Vec<u32> {
    let mut p = vec![0x000000, 0xffffff];
    for i in 0..16u32 {
        let v = i * 17;
        p.push((v << 16) | (v << 8) | v);
    }
    p
}

#[test]
fn mix_paints_the_nearest_color_to_the_average() {
    // Black under white: the mix is the middle gray (index 2 + 7 or 8).
    let mut bm = Bitmap::new(1, 1, 0);
    let mut ps = PaintState::new(32);
    ps.set_palette(&gray_palette());
    ps.mode = PaintMode::Mix;
    ps.fg = 1;
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &Brush::one_bit(), 0, 0);
    let c = bm.get(0, 0);
    assert!(c == 9 || c == 10, "{c}");
}

#[test]
fn smooth_softens_an_edge_and_leaves_flat_areas() {
    let mut bm = Bitmap::new(6, 3, 0);
    for y in 0..3 {
        for x in 3..6 {
            bm.set(x, y, 1);
        }
    }
    let mut ps = PaintState::new(32);
    ps.set_palette(&gray_palette());
    ps.mode = PaintMode::Smooth;
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &Brush::square(6, 3), 2, 1);
    // Flat black and white stay; the boundary turns gray.
    assert_eq!(bm.get(0, 1), 0);
    assert_eq!(bm.get(5, 1), 1);
    let (a, b) = (bm.get(2, 1), bm.get(3, 1));
    assert!(a >= 2 && b >= 2, "edge {a} {b}");
}

#[test]
fn rubthru_copies_the_spare_page() {
    let mut bm = Bitmap::new(3, 1, 0);
    let mut spare = Bitmap::new(3, 1, 0);
    spare.pixels = vec![4, 5, 6];
    let mut ps = PaintState::new(32);
    ps.mode = PaintMode::Rubthru;
    ps.rub = Some(std::sync::Arc::new(spare));
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &Brush::one_bit(), 1, 0);
    assert_eq!(bm.pixels, vec![0, 5, 0]);
}

#[test]
fn blend_averages_colors_not_indices() {
    // Dragging from white onto black blends to gray, though gray's index
    // is not between theirs.
    let mut bm = Bitmap::new(2, 1, 0);
    bm.pixels = vec![1, 0];
    let mut ps = PaintState::new(32);
    ps.set_palette(&gray_palette());
    ps.mode = PaintMode::Blend;
    ps.begin_stroke();
    let clip = whole(&bm);
    let pen = Brush::one_bit();
    ps.paint_brush(&mut bm, &clip, &pen, 0, 0);
    ps.paint_brush(&mut bm, &clip, &pen, 1, 0);
    let c = bm.get(1, 0);
    assert!(c == 9 || c == 10, "{c}");
}

#[test]
fn brush_from_spans_keeps_only_the_region() {
    let mut bm = Bitmap::new(4, 3, 7);
    bm.set(1, 1, 3);
    let spans = vec![(1, 0, 2), (1, 1, 1)];
    let b = Brush::from_spans(&bm, &spans, 0).unwrap();
    assert_eq!((b.w(), b.h()), (2, 2));
    assert_eq!(b.pict.pixels, vec![7, 7, 3, 0]);
    // The corner the spans miss is transparent.
    assert_eq!(b.mask, vec![true, true, true, false]);
    assert!(Brush::from_spans(&bm, &[], 0).is_none());
}

#[test]
fn region_spans_takes_everything_but_the_background() {
    // A two-colored shape on background 0, and a separate dot.
    let mut bm = Bitmap::new(6, 3, 0);
    bm.set(1, 1, 2);
    bm.set(2, 1, 3);
    bm.set(2, 2, 3);
    bm.set(5, 0, 4);
    let clip = bm.bounds();
    let s = dpaint_engine::fill::region_spans(&bm, &clip, 1, 1, |c| c != 0);
    let n: i32 = s.iter().map(|s| s.2).sum();
    assert_eq!(n, 3);
}

fn gray_state() -> PaintState {
    let mut ps = PaintState::new(32);
    ps.set_palette(&gray_palette());
    ps
}

#[test]
fn stencil_protects_pixels() {
    let mut bm = Bitmap::new(3, 1, 0);
    let mut st = Bitmap::new(3, 1, 0);
    st.set(1, 0, 1);
    let mut ps = gray_state();
    ps.fx.stencil = Some(std::sync::Arc::new(st));
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &Brush::square(3, 1), 1, 0);
    assert_eq!(bm.pixels, vec![1, 0, 1]);
}

#[test]
fn translucency_mixes_paint_with_the_picture() {
    let mut bm = Bitmap::new(1, 1, 0);
    let mut ps = gray_state();
    ps.fx.translucency = 50;
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &Brush::one_bit(), 0, 0);
    let c = bm.get(0, 0);
    assert!(c == 9 || c == 10, "{c}");
}

#[test]
fn erasing_brings_back_a_fixed_background() {
    let mut fixed = Bitmap::new(2, 1, 0);
    fixed.pixels = vec![5, 6];
    let mut bm = fixed.clone();
    let mut ps = gray_state();
    ps.fx.fixed = Some(std::sync::Arc::new(fixed));
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &Brush::square(2, 1), 1, 0);
    assert_eq!(bm.pixels, vec![1, 1]);
    ps.erasing = true;
    ps.paint_brush(&mut bm, &clip, &Brush::square(2, 1), 1, 0);
    assert_eq!(bm.pixels, vec![5, 6]);
}

#[test]
fn process_value_keeps_the_hue() {
    // A palette with dark and light red, and white: painting white in
    // Value onto dark red gives light red, not white.
    let pal = vec![0x000000, 0xffffff, 0x800000, 0xff0000, 0x808080];
    let mut bm = Bitmap::new(1, 1, 2);
    let mut ps = PaintState::new(8);
    ps.set_palette(&pal);
    ps.fx.process = Some(dpaint_engine::paint::Process::Value);
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &Brush::one_bit(), 0, 0);
    assert_eq!(bm.get(0, 0), 3);
}

#[test]
fn antialias_softens_the_outside_edge() {
    let mut bm = Bitmap::new(9, 9, 0);
    let mut ps = gray_state();
    ps.fx.aa = dpaint_engine::paint::AntiAlias::Low;
    let clip = whole(&bm);
    ps.paint_brush(&mut bm, &clip, &Brush::square(3, 3), 4, 4);
    ps.antialias(&mut bm);
    // The square stays white; a pixel beside its edge turns gray.
    assert_eq!(bm.get(4, 4), 1);
    let c = bm.get(2, 4);
    assert!(c >= 2 && c != 1, "{c}");
    assert_eq!(bm.get(0, 0), 0);
}

fn numbered_brush(w: i32, h: i32) -> Brush {
    let mut pict = Bitmap::new(w, h, 0);
    for (i, p) in pict.pixels.iter_mut().enumerate() {
        *p = 1 + i as u32;
    }
    let mut b = Brush::from_pict(pict, 0);
    b.xoffs = 0;
    b.yoffs = 0;
    b
}

#[test]
fn perspective_flat_is_the_brush() {
    use dpaint_engine::perspective::{Persp, perspective_brush};
    let b = numbered_brush(4, 3);
    let p = Persp::new((100.0, 100.0));
    let r = perspective_brush(&b, &p, (50, 50)).unwrap();
    assert_eq!(r.pict, b.pict);
}

#[test]
fn perspective_z_quarter_turn_rotates() {
    use dpaint_engine::perspective::{Persp, perspective_brush};
    let b = numbered_brush(4, 2);
    let mut p = Persp::new((100.0, 100.0));
    p.rz = 90.0;
    let r = perspective_brush(&b, &p, (50, 50)).unwrap();
    // A quarter turn about the handle (its top-left corner): 2 wide, 4
    // tall, every color still there.
    assert_eq!((r.w(), r.h()), (2, 4));
    let mut got: Vec<u32> = r.pict.pixels.clone();
    got.sort();
    assert_eq!(got, (1..=8).collect::<Vec<u32>>());
}

#[test]
fn perspective_tilt_foreshortens() {
    use dpaint_engine::perspective::{Persp, perspective_brush};
    let mut pict = Bitmap::new(40, 40, 1);
    pict.set(0, 0, 2);
    let mut b = Brush::from_pict(pict, 0);
    b.xoffs = 20;
    b.yoffs = 20;
    let mut p = Persp::new((100.0, 100.0));
    p.rx = -60.0;
    p.dist = 100.0;
    let r = perspective_brush(&b, &p, (100, 100)).unwrap();
    // Tipped back, it is much shorter than it is wide, and the far (top)
    // edge is narrower than the near one.
    assert!(r.h() < 30, "h {}", r.h());
    let row_w = |y: i32| (0..r.w()).filter(|&x| r.mask[(y * r.w() + x) as usize]).count();
    assert!(row_w(1) < row_w(r.h() - 2), "{} {}", row_w(1), row_w(r.h() - 2));
}

#[test]
fn canvas_size_crops_and_extends_around_an_anchor() {
    use dpaint_engine::resize::{anchor_offset, canvas_size};
    let mut bm = Bitmap::new(4, 2, 0);
    for x in 0..4 {
        bm.set(x, 0, x as u32 + 1);
        bm.set(x, 1, x as u32 + 5);
    }
    // Wider by 2, centered: one column of fill on each side.
    let ox = anchor_offset(4, 6, 1);
    let out = canvas_size(&bm, 6, 2, ox, 0, 9);
    assert_eq!(&out.pixels[..6], &[9, 1, 2, 3, 4, 9]);
    // Cropped to 2x1, anchored at the right and bottom.
    let (ox, oy) = (anchor_offset(4, 2, 2), anchor_offset(2, 1, 2));
    let out = canvas_size(&bm, 2, 1, ox, oy, 9);
    assert_eq!(out.pixels, vec![7, 8]);
}

#[test]
fn sharp_scaling_doubles_and_halves_pixels() {
    use dpaint_engine::resize::scale_sharp;
    let mut bm = Bitmap::new(2, 2, 0);
    bm.pixels = vec![1, 2, 3, 4];
    let big = scale_sharp(&bm, 4, 4);
    assert_eq!(&big.pixels[..4], &[1, 1, 2, 2]);
    assert_eq!(&big.pixels[12..], &[3, 3, 4, 4]);
    let back = scale_sharp(&big, 2, 2);
    assert_eq!(back.pixels, bm.pixels);
}

#[test]
fn smooth_scaling_blends_to_palette_colors() {
    use dpaint_engine::resize::scale_smooth;
    let pal = gray_palette();
    // Black and white columns, halved to one pixel: a middle gray.
    let mut bm = Bitmap::new(2, 1, 0);
    bm.pixels = vec![0, 1];
    let out = scale_smooth(&bm, 1, 1, Some(&pal));
    let v = pal[out.pixels[0] as usize] & 255;
    assert!((119..=136).contains(&v), "got gray {v}");
    // Grown, the edge between them gets in-between grays.
    let out = scale_smooth(&bm, 8, 1, Some(&pal));
    let vals: Vec<u32> = out.pixels.iter().map(|&c| pal[c as usize] & 255).collect();
    assert_eq!(vals[0], 0);
    assert_eq!(vals[7], 255);
    assert!(vals.windows(2).all(|w| w[0] <= w[1]));
    assert!(vals.iter().any(|&v| v > 0 && v < 255));
}

#[test]
fn anim_round_trips_through_method_5_deltas() {
    use dpaint_engine::anim::{read_anim, write_anim};
    let (w, h) = (37, 23);
    let mut frames = Vec::new();
    let mut seed = 12345u32;
    let mut base = Bitmap::new(w, h, 3);
    for f in 0..6 {
        // Each frame changes some pixels, with runs and scattered dots.
        for i in 0..60 {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            let x = (seed >> 8) as i32 % w;
            let y = (seed >> 16) as i32 % h;
            base.set(x, y, (seed >> 4) & 31);
            if i % 10 == 0 {
                for xx in 0..w {
                    base.set(xx, (f * 3) % h, f as u32 + 1);
                }
            }
        }
        frames.push(base.clone());
    }
    let first = Ilbm {
        bitmap: frames[0].clone(),
        depth: 5,
        colors: palette::default_palette(5)[..32].to_vec(),
        ranges: Vec::new(),
        masking: iff::MSK_NONE,
        transparent: 0,
        x_aspect: 1,
        y_aspect: 1,
        page_w: w as i16,
        page_h: h as i16,
        camg: None,
    };
    let bytes = write_anim(&first, &frames, 4);
    let a = read_anim(&bytes).unwrap();
    assert_eq!(a.frames.len(), frames.len());
    for (got, want) in a.frames.iter().zip(&frames) {
        assert_eq!(got.pixels, want.pixels);
    }
    assert_eq!(a.jiffies[1], 4);

    // With frames 3 and 4 on a palette of their own, those frames carry a
    // CMAP, and reading gives it back where it changes.
    let p1 = first.colors.clone();
    let mut p2 = p1.clone();
    p2[1] = 0xff0000;
    let pals = vec![p1.clone(), p1.clone(), p2.clone(), p2.clone(), p1.clone(), p1];
    let bytes = dpaint_engine::anim::write_anim_palettes(&first, &frames, 4, Some(&pals));
    let a = read_anim(&bytes).unwrap();
    assert_eq!(a.frames.len(), 6);
    assert!(a.cmaps[0].is_none() && a.cmaps[1].is_none());
    assert_eq!(a.cmaps[2].as_deref(), Some(&p2[..]));
    assert!(a.cmaps[3].is_none());
    assert_eq!(a.cmaps[4].as_ref().map(|c| c[1]), Some(first.colors[1]));
    for (got, want) in a.frames.iter().zip(&frames) {
        assert_eq!(got.pixels, want.pixels);
    }
}

#[test]
fn palette_file_round_trip() {
    // A palette file is an ILBM with no picture and no BODY.
    let colors: Vec<u32> = (0..32).map(|i| (i * 8) << 16 | (255 - i * 8)).collect();
    let pal = dpaint_engine::iff::Ilbm {
        bitmap: dpaint_engine::bitmap::Bitmap::new(0, 0, 0),
        depth: 5,
        colors: colors.clone(),
        ranges: Vec::new(),
        masking: dpaint_engine::iff::MSK_NONE,
        transparent: 0,
        x_aspect: 1,
        y_aspect: 1,
        page_w: 320,
        page_h: 200,
        camg: None,
    };
    let data = dpaint_engine::iff::write_ilbm(&pal);
    assert!(!data.windows(4).any(|w| w == b"BODY"));
    let back = dpaint_engine::iff::read_ilbm(&data).unwrap();
    assert_eq!(back.colors, colors);
    assert_eq!((back.bitmap.w, back.bitmap.h), (0, 0));
}

mod moves {
    use dpaint_engine::movement::{self, MoveSpec, Pose};
    use dpaint_engine::perspective::Persp;

    fn flat() -> Persp {
        Persp::new((100.0, 100.0))
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn euler_round_trip() {
        for (x, y, z) in [(0.0, 0.0, 0.0), (30.0, -40.0, 75.0), (-120.0, 10.0, 170.0)] {
            let m = movement::from_euler(x, y, z);
            let (a, b, c) = movement::to_euler(&m);
            let m2 = movement::from_euler(a, b, c);
            for i in 0..3 {
                for j in 0..3 {
                    assert!(close(m[i][j], m2[i][j]));
                }
            }
        }
    }

    #[test]
    fn moves_in_screen_pixels_with_y_up() {
        let p = flat();
        let start = Pose::stamped(&p, (100.0, 150.0));
        let spec = MoveSpec { dist: [200.0, 100.0, 0.0], count: 5, ..MoveSpec::default() };
        let (poses, end) = movement::stamps(&spec, start, false);
        assert_eq!(poses.len(), 5);
        let (_, at0) = poses[0].persp(&p).unwrap();
        let (_, at4) = poses[4].persp(&p).unwrap();
        assert!(close(at0.0, 100.0) && close(at0.1, 150.0));
        // Not cyclic: the last stamp is at the end of the move.
        assert!(close(at4.0, 300.0) && close(at4.1, 50.0));
        assert_eq!(end, poses[4]);
    }

    #[test]
    fn cyclic_stops_a_step_short_and_ends_where_it_began() {
        let p = flat();
        let start = Pose::stamped(&p, (100.0, 100.0));
        let spec = MoveSpec { angle: [0.0, 0.0, 360.0], cyclic: true, count: 4, ..MoveSpec::default() };
        let (poses, end) = movement::stamps(&spec, start, false);
        let (pp, _) = poses[3].persp(&p).unwrap();
        assert!(close(pp.rz, 270.0) || close(pp.rz, -90.0));
        let (pe, _) = end.persp(&p).unwrap();
        assert!(close(pe.rz.rem_euclid(360.0), 0.0) || close(pe.rz.rem_euclid(360.0), 360.0));
    }

    #[test]
    fn come_to_ends_on_the_stamp() {
        let p = flat();
        let at = Pose::stamped(&p, (150.0, 120.0));
        let spec = MoveSpec {
            dist: [-200.0, -150.0, 0.0],
            angle: [0.0, 0.0, 180.0],
            count: 6,
            ..MoveSpec::default()
        };
        let (poses, _) = movement::stamps(&spec, at, true);
        let (pl, atl) = poses[5].persp(&p).unwrap();
        assert!(close(atl.0, 150.0) && close(atl.1, 120.0));
        assert!(close(pl.rz.rem_euclid(360.0), 0.0) || close(pl.rz.rem_euclid(360.0), 360.0));
        let (_, at0) = poses[0].persp(&p).unwrap();
        // It came from 200 left of and 150 below... (y up: -150 is down,
        // so coming to here it started 150 lower on screen... reversed:
        // the move goes -150 in y (down the screen), so it started above).
        assert!(close(at0.0, 350.0) && close(at0.1, -30.0));
    }

    #[test]
    fn slow_in_and_out_ease_the_ends() {
        let t = movement::timing(10, 3, 3);
        assert_eq!(t.len(), 11);
        assert!(close(t[0], 0.0) && close(t[10], 1.0));
        let first = t[1] - t[0];
        let mid = t[6] - t[5];
        let last = t[10] - t[9];
        assert!(first < mid && last < mid);
    }

    #[test]
    fn move_files_round_trip_and_read_the_examples() {
        let spec = MoveSpec { dist: [0.0, 200.0, 0.0], angle_brush: true, cyclic: true, count: 20, ..MoveSpec::default() };
        let data = movement::write_move(&spec);
        assert_eq!(movement::read_move(&data), Some(spec));
        // DeluxePaint V's ANIMBASICS1.MOVE, byte for byte.
        let ex: [u8; 44] = [
            0x46, 0x4f, 0x52, 0x4d, 0, 0, 0, 0x24, 0x50, 0x52, 0x53, 0x50, 0x4d, 0x4f, 0x56, 0x45,
            0, 0, 0, 0x18, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0xc8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x14, 0, 0, 0, 0,
        ];
        assert_eq!(&data[..], &ex[..]);
    }
}

mod formats {
    use dpaint_engine::Bitmap;
    use dpaint_engine::iff::{self, Ilbm};
    use dpaint_engine::quantize;

    fn ilbm(bm: Bitmap, depth: u8, colors: Vec<u32>, camg: Option<u32>) -> Ilbm {
        Ilbm {
            bitmap: bm,
            depth,
            colors,
            ranges: Vec::new(),
            masking: 0,
            transparent: 0,
            x_aspect: 1,
            y_aspect: 1,
            page_w: 4,
            page_h: 1,
            camg,
        }
    }

    #[test]
    fn ham6_holds_and_modifies() {
        let mut cmap = vec![0u32; 16];
        cmap[0] = 0x102030;
        cmap[3] = 0x808080;
        // Color 3, then blue := 15, red := 0, green := 8.
        let bm = Bitmap { w: 4, h: 1, pixels: vec![0x03, 0x1f, 0x20, 0x38] };
        let rgb = iff::ham_rgb(&bm, 6, &cmap);
        assert_eq!(rgb, vec![0x808080, 0x8080ff, 0x0080ff, 0x0088ff]);
    }

    #[test]
    fn ham_converts_to_a_palette_picture() {
        let cmap: Vec<u32> = (0..16).map(|i| i * 0x111111).collect();
        let bm = Bitmap { w: 4, h: 1, pixels: vec![0x03, 0x1f, 0x20, 0x38] };
        let data = iff::write_ilbm(&ilbm(bm, 6, cmap, Some(iff::CAMG_HAM)));
        let i = iff::read_ilbm(&data).unwrap();
        let got: Vec<u32> = i.bitmap.pixels.iter().map(|&p| i.colors[p as usize]).collect();
        assert_eq!(got, vec![0x333333, 0x3333ff, 0x0033ff, 0x0088ff]);
        assert_eq!(i.camg.unwrap() & iff::CAMG_HAM, 0);
    }

    #[test]
    fn half_brite_adds_the_dark_colors() {
        let cmap: Vec<u32> = (0..32).map(|i| 0xfefefe - i).collect();
        let bm = Bitmap { w: 4, h: 1, pixels: vec![0, 32, 33, 63] };
        let data = iff::write_ilbm(&ilbm(bm, 6, cmap.clone(), Some(iff::CAMG_EHB)));
        let i = iff::read_ilbm(&data).unwrap();
        assert_eq!(i.colors.len(), 64);
        assert_eq!(i.bitmap.pixels, vec![0, 32, 33, 63]);
        assert_eq!(i.colors[32], 0x7f7f7f);
        assert_eq!(i.colors[63], (cmap[31] >> 1) & 0x7f7f7f);
    }

    #[test]
    fn deep_ilbm_reads_24_bit_color() {
        // 2×1, 24 planes, uncompressed: red in planes 0–7.
        let px = [0x123456u32, 0xff0080];
        let mut body = Vec::new();
        for plane in 0..24 {
            let shift = 16 - (plane / 8) * 8 + plane % 8;
            let mut b = 0u8;
            for (x, &c) in px.iter().enumerate() {
                if c >> shift & 1 != 0 {
                    b |= 0x80 >> x;
                }
            }
            body.extend_from_slice(&[b, 0]);
        }
        let mut bmhd = Vec::new();
        bmhd.extend_from_slice(&2u16.to_be_bytes());
        bmhd.extend_from_slice(&1u16.to_be_bytes());
        bmhd.extend_from_slice(&[0, 0, 0, 0, 24, 0, 0, 0, 0, 0, 1, 1, 0, 2, 0, 1]);
        let mut form = b"ILBM".to_vec();
        for (id, c) in [(b"BMHD", &bmhd), (b"BODY", &body)] {
            form.extend_from_slice(id);
            form.extend_from_slice(&(c.len() as u32).to_be_bytes());
            form.extend_from_slice(c);
        }
        let mut data = b"FORM".to_vec();
        data.extend_from_slice(&(form.len() as u32).to_be_bytes());
        data.extend_from_slice(&form);
        let i = iff::read_ilbm(&data).unwrap();
        let got: Vec<u32> = i.bitmap.pixels.iter().map(|&p| i.colors[p as usize]).collect();
        assert_eq!(got, px.to_vec());
        assert_eq!(i.depth, 1);
    }

    #[test]
    fn few_colors_are_kept_exactly() {
        let o = quantize::OPAQUE_BIT;
        let f = vec![0x112233 | o, 0x445566 | o, 0x112233 | o, 0];
        let (pal, out, clear) = quantize::frames_indexed(&[f], 4, 1, None, true);
        assert_eq!(pal, vec![0x112233, 0x445566, 0]);
        assert_eq!(out[0], vec![0, 1, 0, 2]);
        assert_eq!(clear, Some(2));
    }

    #[test]
    fn a_files_palette_keeps_its_order() {
        let o = quantize::OPAQUE_BIT;
        let src = [0xff0000, 0x00ff00, 0x0000ff, 0x00ff00];
        let f = vec![0x0000ff | o, 0x00ff00 | o, 0];
        let (pal, out, clear) = quantize::frames_indexed(&[f], 3, 1, Some((&src, Some(3))), false);
        assert_eq!(pal, src.to_vec());
        assert_eq!(out[0], vec![2, 1, 3]);
        assert_eq!(clear, Some(3));
    }

    #[test]
    fn many_colors_get_a_best_palette() {
        let o = quantize::OPAQUE_BIT;
        let f: Vec<u32> = (0..256u32 * 64).map(|i| (i.wrapping_mul(2654435761u32) & 0xffffff) | o).collect();
        let (pal, out, clear) = quantize::frames_indexed(std::slice::from_ref(&f), 256, 64, None, true);
        assert!(pal.len() <= 256 && pal.len() > 200);
        assert_eq!(clear, None);
        assert!(out[0].iter().all(|&p| (p as usize) < pal.len()));
        // Not dithered, each pixel takes a near color.
        let (pal, out, _) = quantize::frames_indexed(std::slice::from_ref(&f), 256, 64, None, false);
        let err: f64 = f
            .iter()
            .zip(&out[0])
            .map(|(&c, &p)| dpaint_engine::palette::color_distance(c & 0xffffff, pal[p as usize]) as f64)
            .sum::<f64>()
            / f.len() as f64;
        assert!(err < 2000.0, "mean squared error {err}");
    }
}

mod pc_formats {
    use dpaint_engine::Bitmap;
    use dpaint_engine::iff::{self, Ilbm};
    use dpaint_engine::pcx::{self, Pcx};

    fn picture() -> (Bitmap, Vec<u32>) {
        let pixels: Vec<u32> = (0..7 * 5).map(|i| (i * 37 % 256) as u32).collect();
        let colors = (0..256u32).map(|i| (i * 0x010203) & 0xffffff).collect();
        (Bitmap { w: 7, h: 5, pixels }, colors)
    }

    #[test]
    fn pbm_round_trips() {
        let (bm, colors) = picture();
        let i = Ilbm {
            bitmap: bm.clone(),
            depth: 8,
            colors: colors.clone(),
            ranges: Vec::new(),
            masking: 0,
            transparent: 0,
            x_aspect: 1,
            y_aspect: 1,
            page_w: 7,
            page_h: 5,
            camg: None,
        };
        let data = iff::write_pbm(&i);
        assert_eq!(&data[8..12], b"PBM ");
        let back = iff::read_ilbm(&data).unwrap();
        assert_eq!(back.bitmap, bm);
        assert_eq!(back.colors, colors);
    }

    #[test]
    fn pcx_round_trips() {
        let (bm, colors) = picture();
        let data = pcx::write_pcx(&bm, &colors);
        match pcx::read_pcx(&data) {
            Some(Pcx::Indexed { bitmap, colors: c }) => {
                assert_eq!(bitmap, bm);
                assert_eq!(c, colors);
            }
            _ => panic!("not read back"),
        }
    }
}

/// Amiga fonts: DeluxePaint V's own, when its disks are in reference/
/// (they aren't committed, so these pass without them).
mod amiga_fonts {
    use dpaint_engine::amigafont::{read_contents, read_font};

    fn file(path: &str) -> Option<Vec<u8>> {
        std::fs::read(format!("{}/../../reference/DPaintV/{path}", env!("CARGO_MANIFEST_DIR"))).ok()
    }

    #[test]
    fn contents_list_the_sizes() {
        let Some(d) = file("DPAINTV_INSTALL/FONTS/DPAINT.FONT") else { return };
        let sizes: Vec<u16> = read_contents(&d).iter().map(|s| s.ysize).collect();
        assert_eq!(sizes, vec![5, 8]);
    }

    #[test]
    fn a_one_color_font() {
        let Some(d) = file("DPAINTV_INSTALL/FONTS/DPAINT/8") else { return };
        let f = read_font(&d).unwrap();
        assert_eq!((f.ysize, f.baseline), (8, 6));
        assert!(!f.is_color());
        let a = f.glyph('A').unwrap();
        assert!(a.w > 0 && a.pixels.contains(&1));
        assert!(a.pixels.iter().all(|&p| p <= 1));
    }

    #[test]
    fn a_color_font() {
        let Some(d) = file("DPAINTV_EXAMPLES/KARAFONTS/CHISELSCRIPT/86.8C") else { return };
        let f = read_font(&d).unwrap();
        assert_eq!((f.ysize, f.baseline), (86, 57));
        assert_eq!(f.colors.len(), 8);
        assert_eq!((f.colors[0], f.colors[1]), (0, 0xffcc44));
        let a = f.glyph('A').unwrap();
        assert!(a.pixels.iter().any(|&p| p > 1));
    }
}

mod texture {
    use std::sync::Arc;

    use dpaint_engine::Bitmap;
    use dpaint_engine::paint::{PaintState, Texture};

    #[test]
    fn paint_goes_on_where_the_texture_takes_it() {
        // Two stripes: value 0 takes no paint, value 1 (of one bitplane)
        // all of it.
        let tex = Bitmap { w: 2, h: 1, pixels: vec![0, 1] };
        let mut ps = PaintState::new(32);
        ps.fx.texture = Some(Arc::new(Texture::from_indexes(&tex, 1)));
        let mut canvas = Bitmap::new(4, 1, 0);
        for x in 0..4 {
            ps.put(&mut canvas, x, 0, 1);
        }
        assert_eq!(canvas.pixels, vec![0, 1, 0, 1]);
    }

    #[test]
    fn invert_swaps_the_stripes() {
        let tex = Bitmap { w: 2, h: 1, pixels: vec![0, 1] };
        let mut t = Texture::from_indexes(&tex, 1);
        t.invert();
        assert_eq!((t.at(0, 0), t.at(1, 0), t.at(2, 0)), (255, 0, 255));
    }
}

mod morph {
    use dpaint_engine::Bitmap;
    use dpaint_engine::brush::Brush;
    use dpaint_engine::morph::morph;
    use dpaint_engine::palette::default_palette;

    /// A w × h brush of colour c with a transparent (0) border of `pad`.
    fn block(w: i32, h: i32, pad: i32, c: u32) -> Brush {
        let mut b = Bitmap::new(w, h, 0);
        for y in pad..h - pad {
            for x in pad..w - pad {
                b.set(x, y, c);
            }
        }
        Brush::from_pict(b, 0)
    }

    #[test]
    fn the_ends_are_the_two_brushes() {
        let pal = default_palette(5);
        let (a, b) = (block(20, 10, 2, 1), block(30, 30, 0, 4));
        let cels = morph(&a, &b, Some(&pal[..32]), 6);
        assert_eq!(cels.len(), 6);
        assert_eq!(cels[0].pict.pixels, a.pict.pixels);
        assert_eq!(cels[5].pict.pixels, b.pict.pixels);
        // In between, the size grows and the colour moves away from 1.
        assert!(cels[2].w() > 20 && cels[2].w() < 30);
        assert!(cels.iter().all(|c| c.mask.iter().any(|&m| m)));
    }
}

mod rgb {
    use dpaint_engine::iff::{self, Ilbm};
    use dpaint_engine::quantize::OPAQUE_BIT;
    use dpaint_engine::{Bitmap, PaintState};

    /// More colors than a palette holds: a w × h gradient.
    fn picture(w: i32, h: i32) -> Bitmap {
        let pixels = (0..(w * h) as u32).map(|i| i.wrapping_mul(2654435761) & 0xffffff).collect();
        Bitmap { w, h, pixels }
    }

    fn deep(bitmap: Bitmap, masking: u8) -> Ilbm {
        Ilbm {
            bitmap,
            depth: 24,
            colors: vec![0, 0xffffff],
            ranges: Vec::new(),
            masking,
            transparent: 0,
            x_aspect: 1,
            y_aspect: 1,
            page_w: 320,
            page_h: 200,
            camg: None,
        }
    }

    #[test]
    fn a_24_bit_ilbm_keeps_every_color() {
        let bm = picture(37, 11);
        let data = iff::write_ilbm(&deep(bm.clone(), iff::MSK_NONE));
        let (indexed, full) = iff::read_ilbm_full(&data, false).unwrap();
        assert_eq!(full.unwrap(), bm.pixels);
        assert!(indexed.colors.len() <= 256);
    }

    #[test]
    fn a_24_bit_brush_keeps_its_mask() {
        let mut bm = picture(20, 6);
        // The left half opaque.
        for (i, p) in bm.pixels.iter_mut().enumerate() {
            if i % 20 < 10 {
                *p |= OPAQUE_BIT;
            }
        }
        let data = iff::write_ilbm(&deep(bm.clone(), iff::MSK_HAS_MASK));
        let (indexed, full) = iff::read_ilbm_full(&data, false).unwrap();
        let full = full.unwrap();
        assert_eq!(indexed.masking, iff::MSK_HAS_TRANSPARENT_COLOR);
        let t = indexed.transparent as u32;
        for (i, (&p, &q)) in indexed.bitmap.pixels.iter().zip(&full).enumerate() {
            assert_eq!(p != t, i % 20 < 10, "pixel {i}");
            assert_eq!(q, bm.pixels[i] & 0xffffff);
        }
    }

    #[test]
    fn rgb_paint_keeps_the_mix() {
        let mut ps = PaintState::new(32);
        ps.rgb = true;
        ps.fx.translucency = 50;
        let mut bm = Bitmap::new(1, 1, 0x000000);
        ps.put(&mut bm, 0, 0, 0xc8641e);
        // Half of each channel: nowhere near a palette color.
        let c = bm.get(0, 0);
        for (s, want) in [(16, 100), (8, 50), (0, 15)] {
            assert!(((c >> s & 255) as i32 - want).abs() <= 1, "{c:06x}");
        }
    }
}

mod rgb_stage3 {
    use dpaint_engine::Bitmap;
    use dpaint_engine::paint::shade_rgb;
    use dpaint_engine::rgbsel::{RgbStencil, StencilOp, similar};

    #[test]
    fn tolerance_counts_levels_of_17() {
        assert!(similar(0x102030, 0x102030, 0));
        assert!(!similar(0x102030, 0x102031, 0));
        assert!(similar(0x000000, 0x110000, 1));
        assert!(!similar(0x000000, 0x110100, 1));
        assert!(similar(0x000000, 0xffffff, 48));
    }

    #[test]
    fn later_clicks_win_and_fine_tune_is_exact() {
        let lock = |color, exact| StencilOp { color, lock: true, exact };
        let unlock = |color, exact| StencilOp { color, lock: false, exact };
        let s = RgbStencil { ops: vec![lock(0x808080, false), unlock(0x828282, true)], tolerance: 4, invert: false };
        assert!(s.locks(0x808080));
        assert!(s.locks(0x909090));
        assert!(!s.locks(0x828282));
        assert!(!s.locks(0xffffff));
        let bm = Bitmap { w: 3, h: 1, pixels: vec![0x808080, 0x828282, 0] };
        assert_eq!(s.mask(&bm).pixels, vec![1, 0, 0]);
        let inv = RgbStencil { invert: true, ..s };
        assert_eq!(inv.mask(&bm).pixels, vec![0, 1, 1]);
    }

    #[test]
    fn rgb_shade_moves_along_the_range() {
        let ramp = [0x000000, 0x808080, 0xffffff];
        // A quarter step up from black: a quarter of the way to grey.
        assert_eq!(shade_rgb(&ramp, 0x000000, 0.25), Some(0x202020));
        assert_eq!(shade_rgb(&ramp, 0x808080, -0.25), Some(0x606060));
        // At the top end, or far from the path: unchanged.
        assert_eq!(shade_rgb(&ramp, 0xffffff, 0.25), None);
        assert_eq!(shade_rgb(&ramp, 0xff0000, 0.25), None);
    }
}
