//! A block's coarse part made into pixels.
//!
//! A block of 8 x 8 pixels is stored as 64 coefficients: how much of
//! each of 64 patterns, from flat to finest, it holds. The first few of
//! them describe the block as a picture of fewer pixels - 4, 2 or 1
//! across, and as many or fewer down - exactly as well as so few pixels
//! can show it: which is the block made smaller.

/// Where each coefficient lies in a block (its row times 8 plus its
/// column), in the order the file writes them: zigzag, coarse to fine.
pub(crate) const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7,
    14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39,
    46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// A coefficient is held to this, either way: more than any picture
/// has (the largest are sixteen times a shade), and little enough for
/// the sums made of them to stay whole numbers of the usual size.
const COEFFICIENT_LIMIT: i32 = 1 << 15;
/// A coefficient too fine to be kept.
pub(crate) const NOT_KEPT: u8 = u8::MAX;

/// The coefficients of a block that are kept, each at its row times 8
/// plus its column, and how far those other than zero reach.
pub(crate) struct Kept {
    pub values: [i32; 64],
    /// Which places have been given a coefficient: a bit for each.
    set: u64,
}

impl Kept {
    pub fn new() -> Self {
        Self { values: [0; 64], set: 1 }
    }

    /// Put a coefficient in its place.
    #[inline]
    pub fn set(&mut self, place: u8, value: i32) {
        let place = usize::from(place & 63);
        self.values[place] = value.clamp(-COEFFICIENT_LIMIT, COEFFICIENT_LIMIT);
        self.set |= 1 << place;
    }

    /// Whether only the first coefficient, the block's average, is set.
    #[inline]
    pub fn is_flat(&self) -> bool {
        self.set == 1
    }

    /// One more than the last row with a coefficient set.
    #[inline]
    pub fn rows(&self) -> usize {
        (64 - self.set.leading_zeros() as usize).div_ceil(8)
    }

    /// One more than the last column with a coefficient set.
    #[inline]
    pub fn columns(&self) -> usize {
        // All the rows laid over one another.
        let folded = (0..8).fold(0u64, |folded, row| folded | (self.set >> (row * 8))) & 0xff;
        64 - folded.leading_zeros() as usize
    }

    /// Empty it for the next block.
    #[inline]
    pub fn clear(&mut self) {
        let rows = self.rows();
        self.values[..rows * 8].fill(0);
        self.set = 1;
    }
}

/// Makes blocks of `across` x `down` pixels (each 1, 2, 4 or 8) from
/// the coarse coefficients of blocks of 8 x 8.
pub(crate) struct Shrink {
    pub across: usize,
    pub down: usize,
    /// For each coefficient, in the order written: its place among
    /// those kept (its row times 8 plus its column), or [`NOT_KEPT`].
    pub place: [u8; 64],
    /// The patterns of a row, and of a column: for each, how much of
    /// it every pixel holds.
    row_patterns: [[f32; 8]; 8],
    column_patterns: [[f32; 8]; 8],
}

/// The patterns of a line of `side` pixels (the cosines of a transform
/// that size), scaled so that the pixels come out at the brightness the
/// line of 8 had.
fn patterns(side: usize) -> [[f32; 8]; 8] {
    let mut patterns = [[0.0f32; 8]; 8];
    let scale = (side as f32 / 8.0).sqrt();
    for (pattern, shares) in patterns.iter_mut().enumerate().take(side) {
        let norm = if pattern == 0 { (1.0 / side as f32).sqrt() } else { (2.0 / side as f32).sqrt() };
        for (pixel, share) in shares.iter_mut().enumerate().take(side) {
            let angle = (2 * pixel + 1) as f32 * pattern as f32 * std::f32::consts::PI / (2 * side) as f32;
            *share = scale * norm * angle.cos();
        }
    }
    patterns
}

impl Shrink {
    /// For blocks made into `across` x `down` pixels.
    pub fn new(across: usize, down: usize) -> Self {
        let mut place = [NOT_KEPT; 64];
        for (written, &natural) in ZIGZAG.iter().enumerate() {
            let (row, column) = (usize::from(natural) / 8, usize::from(natural) % 8);
            if row < down && column < across {
                place[written] = natural;
            }
        }
        Self { across, down, place, row_patterns: patterns(across), column_patterns: patterns(down) }
    }

    /// The pixels of a block from its kept coefficients (already
    /// multiplied out), written into `out`: a plane `stride` wide, the
    /// block's corner at `at`.
    #[inline]
    pub fn pixels(&self, kept: &Kept, out: &mut [u8], stride: usize, at: usize) {
        let (across, down) = (self.across, self.down);
        // A pixel is 128 more than what the patterns add up to; the
        // first coefficient is eight times the block's average.
        if kept.is_flat() {
            let value = ((kept.values[0] + 1024 + 4) >> 3).clamp(0, 255) as u8;
            for row in 0..down {
                out[at + row * stride..][..across].fill(value);
            }
            return;
        }
        match (across, down) {
            (4, 4) => four_by_four(kept, out, stride, at),
            (2, 2) => two_by_two(kept, out, stride, at),
            _ => self.any_size(kept, out, stride, at),
        }
    }

    /// The pixels of a block of any of the sizes, by the patterns
    /// themselves: every coefficient's share of every pixel.
    fn any_size(&self, kept: &Kept, out: &mut [u8], stride: usize, at: usize) {
        let (across, down) = (self.across, self.down);
        let (rows, columns) = (kept.rows(), kept.columns());
        // Across each row of patterns that holds anything: every
        // coefficient adds its pattern, scaled, to the row's pixels.
        let mut lines = [[0.0f32; 8]; 8];
        for (row, line) in lines.iter_mut().enumerate().take(rows) {
            for column in 0..columns {
                let value = kept.values[row * 8 + column];
                if value != 0 {
                    let (pattern, value) = (&self.row_patterns[column], value as f32);
                    line.iter_mut().zip(pattern).for_each(|(sum, weight)| *sum += weight * value);
                }
            }
        }
        // Then down each column: every row of patterns adds itself,
        // scaled, to each row of pixels.
        for pixel_row in 0..down {
            let mut sums = [128.5f32; 8];
            for (row, line) in lines.iter().enumerate().take(rows) {
                let weight = self.column_patterns[row][pixel_row];
                sums.iter_mut().zip(line).for_each(|(sum, part)| *sum += weight * part);
            }
            let shades = sums.map(|sum| sum.clamp(0.0, 255.0) as i32 as u8);
            out[at + pixel_row * stride..][..across].copy_from_slice(&shades[..across]);
        }
    }
}

/// The patterns of four pixels, as whole numbers of 8192nds: flat (and,
/// with its sign changing, the third), and the two halves of the second
/// and fourth.
const FLAT: i32 = 2896;
const NEAR: i32 = 3784;
const FAR: i32 = 1567;

/// Four pixels from the four coefficients of their patterns: the two
/// even patterns and the two odd ones are worked out apart, and each
/// pair of pixels is their sum and their difference.
#[inline]
fn four(c: [i32; 4]) -> [i32; 4] {
    let (even, odd) = ((c[0] + c[2]) * FLAT, (c[0] - c[2]) * FLAT);
    let (outer, inner) = (c[1] * NEAR + c[3] * FAR, c[1] * FAR - c[3] * NEAR);
    [even + outer, odd + inner, odd - inner, even - outer]
}

/// A block made 4 x 4 pixels - half its size, the commonest case, and
/// with a photograph's detail in nearly every block: worth doing by
/// the shortest way, in whole numbers.
#[inline]
fn four_by_four(kept: &Kept, out: &mut [u8], stride: usize, at: usize) {
    // Across the rows of patterns, to a quarter of a shade.
    let mut lines = [[0i32; 4]; 4];
    for (row, line) in lines.iter_mut().enumerate().take(kept.rows()) {
        let c = &kept.values[row * 8..row * 8 + 4];
        *line = four([c[0], c[1], c[2], c[3]]).map(|sum| (sum + (1 << 10)) >> 11);
    }
    // Then down the columns.
    let mut pixels = [[0u8; 4]; 4];
    for column in 0..4 {
        let sums = four([lines[0][column], lines[1][column], lines[2][column], lines[3][column]]);
        for (row, sum) in sums.into_iter().enumerate() {
            pixels[row][column] = ((sum + (128 << 15) + (1 << 14)) >> 15).clamp(0, 255) as u8;
        }
    }
    for (row, line) in pixels.iter().enumerate() {
        out[at + row * stride..][..4].copy_from_slice(line);
    }
}

/// A block made 2 x 2 pixels: each is an eighth of the four coefficients
/// added or taken away.
#[inline]
fn two_by_two(kept: &Kept, out: &mut [u8], stride: usize, at: usize) {
    let c = &kept.values;
    let (top, bottom) = ((c[0] + c[8], c[1] + c[9]), (c[0] - c[8], c[1] - c[9]));
    let shade = |sum: i32| ((sum + 1024 + 4) >> 3).clamp(0, 255) as u8;
    out[at..at + 2].copy_from_slice(&[shade(top.0 + top.1), shade(top.0 - top.1)]);
    out[at + stride..at + stride + 2]
        .copy_from_slice(&[shade(bottom.0 + bottom.1), shade(bottom.0 - bottom.1)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(shrink: &Shrink, coefficients: &[(u8, i32)]) -> Vec<u8> {
        let mut kept = Kept::new();
        for &(place, value) in coefficients {
            kept.set(place, value);
        }
        let mut out = vec![0u8; shrink.across * shrink.down];
        shrink.pixels(&kept, &mut out, shrink.across, 0);
        out
    }

    #[test]
    fn the_coarse_coefficients_are_kept_in_their_places() {
        let eighth = Shrink::new(1, 1);
        assert_eq!((eighth.place[0], eighth.place[1]), (0, NOT_KEPT));
        // Written first, second, third and fifth: the corner of 2 x 2.
        let quarter = Shrink::new(2, 2);
        assert_eq!(quarter.place[..6], [0, 1, 8, NOT_KEPT, 9, NOT_KEPT]);
        let half = Shrink::new(4, 4);
        assert_eq!(half.place.iter().filter(|&&place| place != NOT_KEPT).count(), 16);
        // Wider than high: four columns of two rows.
        let wide = Shrink::new(4, 2);
        assert_eq!(wide.place.iter().filter(|&&place| place != NOT_KEPT).count(), 8);
        assert!(Shrink::new(8, 8).place.iter().all(|&place| place != NOT_KEPT));
    }

    #[test]
    fn what_is_kept_is_let_go_for_the_next_block() {
        let mut kept = Kept::new();
        kept.set(0, 5);
        assert!(kept.is_flat() && (kept.columns(), kept.rows()) == (1, 1));
        kept.set(8 * 2 + 3, 7);
        kept.set(8 + 6, -7);
        assert!(!kept.is_flat() && (kept.columns(), kept.rows()) == (7, 3));
        kept.set(63, 1);
        assert_eq!((kept.columns(), kept.rows()), (8, 8));
        kept.clear();
        assert!(kept.values.iter().all(|&value| value == 0) && kept.is_flat());
    }

    #[test]
    fn a_flat_block_is_its_average_at_any_size() {
        for (across, down) in [(1, 1), (2, 2), (4, 4), (8, 8), (4, 2), (2, 8)] {
            let shrink = Shrink::new(across, down);
            // The first coefficient is eight times the average, less 128.
            let flat = block(&shrink, &[(0, (200 - 128) * 8)]);
            assert_eq!(flat, vec![200u8; across * down]);
            // Worked out in full (a second coefficient that is nothing).
            if across > 1 {
                let mut kept = Kept::new();
                kept.set(0, (200 - 128) * 8);
                kept.set(1, 0);
                let mut out = vec![0u8; across * down];
                shrink.pixels(&kept, &mut out, across, 0);
                assert_eq!(out, flat, "{across} x {down}");
            }
        }
    }

    #[test]
    fn a_slope_across_a_block_is_a_slope_across_the_small_one() {
        // Brighter to the right: the second pattern of a row.
        for (across, down) in [(4, 4), (8, 2), (2, 4)] {
            let pixels = block(&Shrink::new(across, down), &[(1, -200)]);
            let row = &pixels[..across];
            assert!(row.windows(2).all(|pair| pair[0] < pair[1]), "{row:?}");
            assert_eq!((i32::from(row[0]) + i32::from(row[across - 1])) / 2, 128, "about the middle");
            assert!(pixels.chunks(across).all(|other| other == row), "the same in every row");
        }
        // Brighter downwards: the second pattern of a column.
        let pixels = block(&Shrink::new(2, 4), &[(8, -200)]);
        assert!(pixels.chunks(2).all(|row| row[0] == row[1]));
        assert!(pixels.chunks(2).collect::<Vec<_>>().windows(2).all(|pair| pair[0][0] < pair[1][0]));
        // Far too bright or too dark: held to what a pixel can be.
        let shrink = Shrink::new(4, 4);
        assert_eq!(block(&shrink, &[(0, 100_000), (1, 5)]), [255; 16]);
        assert_eq!(block(&shrink, &[(0, -100_000)]), [0; 16]);
    }

    #[test]
    fn the_short_ways_give_what_the_patterns_give() {
        // Blocks of 4 x 4 and 2 x 2 by their own shorter working, and
        // by the patterns as any size is worked out: a shade apart at
        // most, for coefficients of every kind.
        for (side, seeds) in [(4usize, 0..40u32), (2, 0..40)] {
            let shrink = Shrink::new(side, side);
            for seed in seeds {
                let mut kept = Kept::new();
                let mut state = seed.wrapping_mul(2_654_435_761) % 65_521 + 1;
                for row in 0..side {
                    for column in 0..side {
                        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                        // Large averages, smaller detail; some left out.
                        let size = if row + column == 0 { 4000 } else { 600 };
                        let value = (state >> 8) as i32 % (2 * size + 1) - size;
                        if (state >> 4) % 4 != 0 || row + column == 0 {
                            kept.set((row * 8 + column) as u8, value);
                        }
                    }
                }
                kept.set(1, kept.values[1].max(1));
                let (mut short, mut general) = (vec![0u8; side * side], vec![0u8; side * side]);
                shrink.pixels(&kept, &mut short, side, 0);
                shrink.any_size(&kept, &mut general, side, 0);
                let apart = short.iter().zip(&general).map(|(a, b)| a.abs_diff(*b)).max();
                assert!(apart <= Some(1), "{side} x {side}, seed {seed}: {short:?} {general:?}");
            }
        }
    }

    #[test]
    fn a_block_in_full_is_the_block_the_file_holds() {
        // All 64 patterns of a block worked out by the definition of
        // the transform, against the same block made 8 x 8.
        let coefficients: Vec<(u8, i32)> = (0..64u8)
            .map(|place| (place, (i32::from(place) * 37 % 61 - 30) * if place == 0 { 20 } else { 3 }))
            .collect();
        let pixels = block(&Shrink::new(8, 8), &coefficients);
        for y in 0..8 {
            for x in 0..8 {
                let mut sum = 0.0f64;
                for &(place, value) in &coefficients {
                    let (v, u) = (f64::from(place / 8), f64::from(place % 8));
                    let scale = |n: f64| if n == 0.0 { (0.5f64).sqrt() } else { 1.0 };
                    let pi = std::f64::consts::PI;
                    sum += scale(u)
                        * scale(v)
                        * f64::from(value)
                        * ((2.0 * x as f64 + 1.0) * u * pi / 16.0).cos()
                        * ((2.0 * y as f64 + 1.0) * v * pi / 16.0).cos();
                }
                let expected = (sum / 4.0 + 128.0).round().clamp(0.0, 255.0) as i32;
                assert!((i32::from(pixels[y * 8 + x]) - expected).abs() <= 1, "at {x}, {y}");
            }
        }
    }
}
