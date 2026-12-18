//! Color ranges and color cycling (CCYCLE.C), with DeluxePaint V's eight
//! ranges, each of which can cycle forward or in reverse.

use crate::palette::Rgb;

pub const MAX_CYCLES: usize = 8;
/// A range's rate is how much its count grows each tick (1/60 s); it steps
/// when the count reaches this.
pub const ONE_PER_TICK: i32 = 16384;
pub const ONE_PER_SEC: i32 = ONE_PER_TICK / 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Range {
    pub count: i32,
    pub rate: i32,
    pub active: bool,
    pub low: u8,
    pub high: u8,
    /// Cycles downward.
    pub reverse: bool,
}

impl Range {
    /// Whether the range spans more than one color.
    pub fn is_set(&self) -> bool {
        self.high > self.low
    }
    pub fn contains(&self, c: crate::bitmap::Pixel) -> bool {
        self.is_set() && c >= self.low as crate::bitmap::Pixel && c <= self.high as crate::bitmap::Pixel
    }
}

/// The initial ranges: the first is the grays DeluxePaint I shaded with,
/// not cycling; the second cycles colors 3 to 7; the rest are empty.
pub fn default_ranges(n_colors: usize) -> [Range; MAX_CYCLES] {
    let top = (n_colors.max(1) - 1) as u8;
    let mut r = [Range {
        rate: ONE_PER_SEC * 10,
        active: true,
        ..Range::default()
    }; MAX_CYCLES];
    r[0].low = 20.min(top);
    r[0].high = 31.min(top);
    r[0].rate = 0;
    r[1].low = 3.min(top);
    r[1].high = 7.min(top);
    r
}

/// One tick of cycling (`CycleColors`): ranges whose count passes a step
/// rotate their colors by one. Returns whether anything moved.
pub fn cycle_tick(ranges: &mut [Range; MAX_CYCLES], colors: &mut [Rgb]) -> bool {
    let mut changed = false;
    for cyc in ranges.iter_mut() {
        if !cyc.active || !cyc.is_set() || cyc.rate <= 0 {
            continue;
        }
        cyc.count += cyc.rate;
        if cyc.count >= ONE_PER_TICK {
            changed = true;
            cyc.count -= ONE_PER_TICK;
            let (lo, hi) = (cyc.low as usize, (cyc.high as usize).min(colors.len() - 1));
            if cyc.reverse {
                colors[lo..=hi].rotate_left(1);
            } else {
                colors[lo..=hi].rotate_right(1);
            }
        }
    }
    changed
}

/// The first range holding color `c`, if any (`FindCycle`).
pub fn find_range(ranges: &[Range; MAX_CYCLES], c: crate::bitmap::Pixel) -> Option<usize> {
    ranges.iter().position(|r| r.contains(c))
}

/// The cycling range holding color `c`, if any.
pub fn find_cycle(ranges: &[Range; MAX_CYCLES], c: crate::bitmap::Pixel) -> Option<(u8, u8)> {
    ranges
        .iter()
        .find(|r| r.contains(c) && r.rate > 0)
        .map(|r| (r.low, r.high))
}
