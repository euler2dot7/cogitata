//! A black-and-white picture, one bit a pixel.

/// Refuse pictures beyond this many pixels (a memory guard): a page
/// scanned at 1200 dots to the inch is within it.
pub(crate) const MAX_PIXELS: usize = 100_000_000;

/// How a picture is put onto what is already there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Or,
    And,
    Xor,
    Xnor,
    Replace,
}

impl Op {
    /// By the number the format gives it.
    pub fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => Self::Or,
            1 => Self::And,
            2 => Self::Xor,
            3 => Self::Xnor,
            4 => Self::Replace,
            _ => return None,
        })
    }
}

/// Rows of pixels, first row at the top, each padded to whole bytes;
/// the first pixel of a row is the highest bit of its first byte. A set
/// bit is black. The padding bits are always 0: the decoders count on
/// reading white beyond the right edge.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Bitmap {
    pub width: usize,
    pub height: usize,
    /// Bytes in a row.
    pub stride: usize,
    pub data: Vec<u8>,
}

impl Bitmap {
    /// A white picture; `None` if it is too large.
    pub fn new(width: usize, height: usize) -> Option<Self> {
        if width.checked_mul(height).is_none_or(|pixels| pixels > MAX_PIXELS) {
            return None;
        }
        let stride = width.div_ceil(8);
        Some(Self { width, height, stride, data: vec![0; stride * height] })
    }

    #[inline]
    pub fn row(&self, y: usize) -> &[u8] {
        &self.data[y * self.stride..(y + 1) * self.stride]
    }

    /// The pixel at a column and row; white outside the picture.
    #[inline]
    pub fn get(&self, x: i64, y: i64) -> u32 {
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return 0;
        }
        let (x, y) = (x as usize, y as usize);
        u32::from(self.data[y * self.stride + x / 8] >> (7 - x % 8)) & 1
    }

    /// Make every pixel black.
    pub fn blacken(&mut self) {
        self.data.fill(0xff);
        self.clear_padding(0);
    }

    /// Put the padding bits of the rows from `first` on back to 0.
    fn clear_padding(&mut self, first: usize) {
        if !self.width.is_multiple_of(8) {
            let keep = 0xffu8 << (8 - self.width % 8);
            for row in self.data.chunks_exact_mut(self.stride).skip(first) {
                row[self.stride - 1] &= keep;
            }
        }
    }

    /// Make the picture taller (never shorter); the new rows are white
    /// or black. `false` if it would be too large.
    pub fn grow(&mut self, height: usize, black: bool) -> bool {
        if height <= self.height {
            return true;
        }
        if self.width.checked_mul(height).is_none_or(|pixels| pixels > MAX_PIXELS) {
            return false;
        }
        let old = self.height;
        self.data.resize(self.stride * height, if black { 0xff } else { 0 });
        self.height = height;
        if black {
            self.clear_padding(old);
        }
        true
    }

    /// Put another picture onto this one, its top left corner at a
    /// column and row. The parts that fall outside are left out.
    pub fn combine(&mut self, other: &Bitmap, x: i64, y: i64, op: Op) {
        let left = x.max(0);
        let right = x.saturating_add(other.width as i64).min(self.width as i64);
        let top = y.max(0);
        let bottom = y.saturating_add(other.height as i64).min(self.height as i64);
        if left >= right || top >= bottom {
            return;
        }
        let (left, right) = (left as usize, right as usize);
        // A letter set down whole on a page, the usual case: each of
        // its bytes falls on two of the page's. (Its padding is white,
        // which changes nothing with these two rules.)
        if matches!(op, Op::Or | Op::Xor) && x >= 0 && right - left == other.width {
            let (first, shift) = (left / 8, left as u32 % 8);
            for row in top..bottom {
                let from = other.row((row - y) as usize);
                let to = &mut self.data[row as usize * self.stride..][first..][..self.stride - first];
                let mut carried = 0u8;
                for (target, &byte) in to.iter_mut().zip(from.iter().chain(&[0])) {
                    let bits = carried | byte >> shift;
                    carried = if shift == 0 { 0 } else { byte << (8 - shift) };
                    *target = if op == Op::Or { *target | bits } else { *target ^ bits };
                }
            }
            return;
        }
        // Whole bytes of this picture at a time. The two ends of a row
        // are parts of bytes, kept apart by a mask.
        let (first, last) = (left / 8, (right - 1) / 8);
        let head = 0xffu8 >> (left % 8);
        let tail = 0xffu8 << (7 - (right - 1) % 8);
        // Where in a row of the other picture the bits for the byte
        // `first` begin: up to seven bits before its start.
        let start = first as i64 * 8 - x;
        let index = start.div_euclid(8);
        let shift = start.rem_euclid(8) as u32;
        for row in top..bottom {
            let from = other.row((row - y) as usize);
            let to = &mut self.data[row as usize * self.stride..][first..=last];
            let byte = |at: i64| usize::try_from(at).ok().and_then(|at| from.get(at)).copied().unwrap_or(0);
            let mut next = byte(index);
            for (offset, target) in to.iter_mut().enumerate() {
                let here = next;
                next = byte(index + offset as i64 + 1);
                let mut mask = 0xff;
                if offset == 0 {
                    mask &= head;
                }
                if offset == last - first {
                    mask &= tail;
                }
                let bits = (((u16::from(here) << 8 | u16::from(next)) >> (8 - shift)) as u8) & mask;
                *target = match op {
                    Op::Or => *target | bits,
                    Op::And => *target & (bits | !mask),
                    Op::Xor => *target ^ bits,
                    Op::Xnor => (*target & !mask) | (!(*target ^ bits) & mask),
                    Op::Replace => (*target & !mask) | bits,
                };
            }
        }
    }
}

/// A picture from rows of `#` (black) and anything else, for tests.
#[cfg(test)]
pub(crate) fn drawn(rows: &[&str]) -> Bitmap {
    let mut bitmap = Bitmap::new(rows.first().map_or(0, |row| row.len()), rows.len()).unwrap();
    for (y, row) in rows.iter().enumerate() {
        for (x, pixel) in row.bytes().enumerate() {
            if pixel == b'#' {
                bitmap.data[y * bitmap.stride + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    bitmap
}

/// A picture of noise, the same for the same seed, for tests.
#[cfg(test)]
pub(crate) fn noise(width: usize, height: usize, seed: u32) -> Bitmap {
    let mut bitmap = Bitmap::new(width, height).unwrap();
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    for y in 0..height {
        for x in 0..width {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            if state >> 16 & 1 == 1 {
                bitmap.data[y * bitmap.stride + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    bitmap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combining_is_the_same_as_pixel_by_pixel() {
        // Odd sizes and every place, also partly and wholly outside.
        let base = noise(21, 5, 1);
        for width in [1, 7, 8, 9, 19, 30] {
            let other = noise(width, 3, width as u32);
            for op in [Op::Or, Op::And, Op::Xor, Op::Xnor, Op::Replace] {
                for x in -32..24 {
                    for y in [-4, -1, 0, 3, 6] {
                        let mut got = base.clone();
                        got.combine(&other, x, y, op);
                        let mut expected = base.clone();
                        for row in 0..base.height as i64 {
                            for column in 0..base.width as i64 {
                                let (ox, oy) = (column - x, row - y);
                                if ox < 0 || oy < 0 || ox >= other.width as i64 || oy >= other.height as i64 {
                                    continue;
                                }
                                let (a, b) = (base.get(column, row), other.get(ox, oy));
                                let value = match op {
                                    Op::Or => a | b,
                                    Op::And => a & b,
                                    Op::Xor => a ^ b,
                                    Op::Xnor => 1 - (a ^ b),
                                    Op::Replace => b,
                                };
                                let at = row as usize * expected.stride + column as usize / 8;
                                let bit = 0x80u8 >> (column % 8);
                                expected.data[at] =
                                    (expected.data[at] & !bit) | if value == 1 { bit } else { 0 };
                            }
                        }
                        assert_eq!(got, expected, "{op:?} of width {width} at {x}, {y}");
                    }
                }
            }
        }
    }

    #[test]
    fn grows_and_refuses_what_is_too_large() {
        let mut bitmap = Bitmap::new(3, 1).unwrap();
        assert!(bitmap.grow(3, true));
        assert_eq!(bitmap.data, [0x00, 0xe0, 0xe0], "new rows black, padding clear");
        bitmap.blacken();
        assert_eq!(bitmap.data, [0xe0; 3]);
        assert!(!bitmap.grow(usize::MAX / 2, false));
        assert!(Bitmap::new(100_000, 100_000).is_none());
        assert!(Bitmap::new(usize::MAX, 2).is_none());
        assert!(Bitmap::new(0, 0).is_some());
        assert_eq!(drawn(&["#.#"]).data, [0xa0]);
    }
}
