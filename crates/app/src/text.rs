//! Smooth interface text: Inter, anti-aliased at the window's full
//! resolution. (The text tool still paints with the 8x8 font.)

use std::cell::RefCell;
use std::collections::HashMap;

static INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");

/// The interface font's size and ascent in logical pixels.
pub const SIZE: f32 = 13.0;
pub const ASCENT: i32 = 10;

struct Glyph {
    left: i32,
    top: i32,
    width: usize,
    height: usize,
    coverage: Vec<u8>,
}

pub struct TextFont {
    font: fontdue::Font,
    glyphs: RefCell<HashMap<(char, u32), Glyph>>,
}

thread_local! {
    static FONT: TextFont = TextFont::new();
}

/// Runs f with the interface font.
pub fn with_font<R>(f: impl FnOnce(&TextFont) -> R) -> R {
    FONT.with(f)
}

/// The width of text in logical pixels.
pub fn width(text: &str) -> i32 {
    with_font(|f| f.width(text))
}

impl TextFont {
    fn new() -> Self {
        let font = fontdue::Font::from_bytes(INTER, fontdue::FontSettings::default())
            .expect("the bundled font");
        Self {
            font,
            glyphs: RefCell::new(HashMap::new()),
        }
    }

    fn advance(&self, c: char, scale: u32) -> f32 {
        self.font.metrics(c, SIZE * scale as f32).advance_width
    }

    pub fn width(&self, text: &str) -> i32 {
        text.chars().map(|c| self.advance(c, 1)).sum::<f32>().ceil() as i32
    }

    /// Draws text into 0RGB physical pixels (`scale` to a logical pixel),
    /// its baseline starting at logical (x, baseline). `visible` says
    /// whether a logical pixel may be drawn on.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        buffer: &mut [u32],
        width: usize,
        height: usize,
        scale: u32,
        x: i32,
        baseline: i32,
        text: &str,
        color: u32,
        visible: &dyn Fn(i32, i32) -> bool,
    ) {
        let s = scale as i32;
        let mut pen = (x * s) as f32;
        let baseline = baseline * s;
        let mut glyphs = self.glyphs.borrow_mut();
        for c in text.chars() {
            let g = glyphs.entry((c, scale)).or_insert_with(|| {
                let (m, coverage) = self.font.rasterize(c, SIZE * scale as f32);
                Glyph {
                    left: m.xmin,
                    top: m.ymin + m.height as i32,
                    width: m.width,
                    height: m.height,
                    coverage,
                }
            });
            let left = pen.round() as i32 + g.left;
            let top = baseline - g.top;
            for gy in 0..g.height {
                let y = top + gy as i32;
                if y < 0 || y as usize >= height {
                    continue;
                }
                for gx in 0..g.width {
                    let x = left + gx as i32;
                    let a = g.coverage[gy * g.width + gx];
                    if a == 0 || x < 0 || x as usize >= width || !visible(x / s, y / s) {
                        continue;
                    }
                    let p = &mut buffer[y as usize * width + x as usize];
                    *p = blend(*p, color, a);
                }
            }
            pen += self.advance(c, scale);
        }
    }
}

fn blend(bg: u32, c: u32, a: u8) -> u32 {
    let a = a as u32;
    let ch = |sh: u32| {
        let b = (bg >> sh) & 0xff;
        let f = (c >> sh) & 0xff;
        ((f * a + b * (255 - a) + 127) / 255) << sh
    };
    ch(16) | ch(8) | ch(0)
}
