//! Pictures coded pixel by pixel: "generic regions", and "refinement
//! regions" that correct a picture already known.
//!
//! Every pixel is one bit of the arithmetic coder. Its context is the
//! pixels around it that are already known - above and to the left -
//! laid out by one of four *templates*; a few of those pixels
//! ("adaptive" ones) can be moved by the writer to where they tell
//! more, such as one period of a dither pattern away.

use super::bitmap::Bitmap;
use super::mq::{Context, Decoder};

/// How many contexts the largest template uses.
pub(crate) const CONTEXTS: usize = 1 << 16;

/// What each template takes from the two rows above, for a context
/// kept from pixel to pixel: the bit a new pixel of the row above
/// enters at and how far right of the current pixel it is, the same for
/// the row two above, and the bits that stay after a shift.
///
/// The pixels of a row sit side by side in the context, the rightmost
/// in the lowest bit, so going one pixel on is one shift.
const SHAPES: [(u32, usize, u32, usize, u32); 4] =
    [(4, 3, 11, 2, 0xf7ee), (3, 3, 9, 2, 0x1df6), (2, 2, 7, 1, 0x037a), (4, 2, 0, 0, 0x03ee)];

/// Where the adaptive pixels are when the writer has not moved them,
/// and their bits in the context.
const NOMINAL: [&[((i32, i32), u32)]; 4] = [
    &[((3, -1), 4), ((-3, -1), 10), ((2, -2), 11), ((-2, -2), 15)],
    &[((3, -1), 3)],
    &[((2, -1), 2)],
    &[((2, -1), 4)],
];

/// The context that says whether a row is the same as the one above.
const SAME_ROW: [usize; 4] = [0x9b25, 0x0795, 0x00e5, 0x0195];

/// How a generic region is coded.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Generic {
    /// 0 to 3: fewer neighbours each (16, 13, 10 and 10).
    pub template: u8,
    /// The adaptive pixels, as steps from the current pixel: four for
    /// template 0, one for the others.
    pub at: [(i32, i32); 4],
    /// Each row starts with a bit that says "the same as the row
    /// above", which costs almost nothing for the white between lines.
    pub typical: bool,
}

impl Generic {
    /// With the adaptive pixels where they usually are.
    pub fn nominal(template: u8) -> Self {
        let mut at = [(0, 0); 4];
        for (place, &(nominal, _)) in at.iter_mut().zip(NOMINAL[usize::from(template & 3)]) {
            *place = nominal;
        }
        Self { template: template & 3, at, typical: false }
    }

    /// The adaptive pixels this template has.
    fn adaptive(&self) -> impl Iterator<Item = ((i32, i32), u32)> + '_ {
        let nominal = NOMINAL[usize::from(self.template & 3)];
        self.at.iter().zip(nominal).map(|(&at, &(_, bit))| (at, bit))
    }

    /// An adaptive pixel must be one that is already decoded.
    fn valid(&self) -> bool {
        self.adaptive().all(|((x, y), _)| y < 0 || (y == 0 && x < 0))
    }

    /// Decode a picture of the given size. The contexts ([`CONTEXTS`]
    /// of them) are the caller's, because the shapes of a dictionary
    /// share them.
    pub fn decode(
        &self,
        coder: &mut Decoder<'_>,
        contexts: &mut [Context],
        width: usize,
        height: usize,
    ) -> Option<Bitmap> {
        let mut bitmap = Bitmap::new(width, height)?;
        let contexts: &mut [Context; CONTEXTS] = contexts.get_mut(..CONTEXTS)?.try_into().ok()?;
        if !self.valid() {
            return None;
        }
        // Each template has its own copy of the loop, with its numbers
        // built in: this loop is most of the time a page takes.
        match self.template & 3 {
            0 => self.rows(coder, contexts, &mut bitmap, SHAPES[0]),
            1 => self.rows(coder, contexts, &mut bitmap, SHAPES[1]),
            2 => self.rows(coder, contexts, &mut bitmap, SHAPES[2]),
            _ => self.rows(coder, contexts, &mut bitmap, SHAPES[3]),
        }
        Some(bitmap)
    }

    #[inline(always)]
    fn rows(
        &self,
        coder: &mut Decoder<'_>,
        contexts: &mut [Context; CONTEXTS],
        bitmap: &mut Bitmap,
        (enter_1, ahead_1, enter_2, ahead_2, kept): (u32, usize, u32, usize, u32),
    ) {
        let template = usize::from(self.template & 3);
        let (width, height, stride) = (bitmap.width, bitmap.height, bitmap.stride);
        // If an adaptive pixel is not in its usual place, all of them
        // are looked up one by one, and their bits put in.
        let moved = self.adaptive().zip(NOMINAL[template]).any(|(now, usual)| now.0 != usual.0);
        let adaptive_bits = self.adaptive().fold(0, |bits, (_, bit)| bits | 1 << bit);
        let mut same = false;
        for y in 0..height {
            let (above, rest) = bitmap.data.split_at_mut(y * stride);
            let row = &mut rest[..stride];
            if self.typical {
                same ^= coder.bit(&mut contexts[SAME_ROW[template]]) == 1;
                if same {
                    if y > 0 {
                        row.copy_from_slice(&above[(y - 1) * stride..]);
                    }
                    continue;
                }
            }
            // The rows above; above the first there is white.
            let row_1: &[u8] = if y >= 1 { &above[(y - 1) * stride..] } else { &[] };
            let row_2: &[u8] =
                if y >= 2 && template != 3 { &above[(y - 2) * stride..(y - 1) * stride] } else { &[] };
            // The context before the first pixel: what a shift will
            // move into place.
            let mut near = 0u32;
            for index in 0..ahead_1 {
                near |= bit(row_1, ahead_1 - 1 - index) << (enter_1 + index as u32);
            }
            for index in 0..ahead_2 {
                near |= bit(row_2, ahead_2 - 1 - index) << (enter_2 + index as u32);
            }
            let mut last = 0;
            for at in 0..stride {
                // Sixteen pixels of each row above, from this byte on,
                // moved up so that the next one wanted is bit 15.
                let ahead = |row: &[u8], by: usize| {
                    (u32::from(row.get(at).copied().unwrap_or(0)) << 8
                        | u32::from(row.get(at + 1).copied().unwrap_or(0)))
                        << by
                };
                let (mut window_1, mut window_2) = (ahead(row_1, ahead_1), ahead(row_2, ahead_2));
                let count = (width - at * 8).min(8);
                let mut byte = 0;
                for index in 0..count {
                    near = ((near << 1) & kept)
                        | last
                        | (window_1 >> 15 & 1) << enter_1
                        | (window_2 >> 15 & 1) << enter_2;
                    window_1 <<= 1;
                    window_2 <<= 1;
                    let mut context = near;
                    if moved {
                        context &= !adaptive_bits;
                        let x = (at * 8 + index) as i64;
                        for ((dx, dy), place) in self.adaptive() {
                            // In this row: in the byte being made, or
                            // in one already stored.
                            let (px, py) = (x + i64::from(dx), y as i64 + i64::from(dy));
                            let pixel = if px < 0 || py < 0 || px >= width as i64 {
                                0
                            } else if dy < 0 {
                                bit(&above[py as usize * stride..], px as usize)
                            } else if px as usize / 8 == at {
                                byte >> (7 - px % 8) & 1
                            } else {
                                bit(row, px as usize)
                            };
                            context |= pixel << place;
                        }
                    }
                    last = coder.bit(&mut contexts[(context & 0xffff) as usize]);
                    byte |= last << (7 - index);
                }
                row[at] = byte as u8;
            }
        }
    }
}

/// A pixel of a row; white beyond its end.
#[inline]
fn bit(row: &[u8], x: usize) -> u32 {
    row.get(x / 8).map_or(0, |&byte| u32::from(byte >> (7 - x % 8)) & 1)
}

/// The same, for a place that may be left of the row.
#[inline]
fn bit_at(row: &[u8], x: i64) -> u32 {
    usize::try_from(x).map_or(0, |x| bit(row, x))
}

/// How a refinement is coded: a picture given as corrections to
/// another, the *reference*. The context of a pixel is a few of its
/// own neighbours and the pixels of the reference around the same
/// place, so where the two agree almost nothing is written.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Refinement<'a> {
    /// 0 (13 neighbours) or 1 (10).
    pub template: u8,
    /// The two adaptive pixels of template 0: one in this picture, one
    /// in the reference.
    pub at: [(i32, i32); 2],
    /// Each row starts with a bit that says "where the reference is all
    /// one colour around a pixel, so is this picture".
    pub typical: bool,
    pub reference: &'a Bitmap,
    /// Where the reference lies in this picture.
    pub dx: i64,
    pub dy: i64,
}

/// How many contexts a refinement uses.
pub(crate) const REFINEMENT_CONTEXTS: usize = 1 << 13;

/// Where the adaptive pixels of a refinement usually are.
pub(crate) const REFINEMENT_NOMINAL: [(i32, i32); 2] = [(-1, -1), (-1, -1)];

impl Refinement<'_> {
    pub fn decode(
        &self,
        coder: &mut Decoder<'_>,
        contexts: &mut [Context],
        width: usize,
        height: usize,
    ) -> Option<Bitmap> {
        let mut bitmap = Bitmap::new(width, height)?;
        // The first adaptive pixel must be one already decoded; the
        // second is in the reference, which is all known.
        let (ax, ay) = self.at[0];
        if (self.template == 0 && !(ay < 0 || (ay == 0 && ax < 0))) || contexts.len() < REFINEMENT_CONTEXTS {
            return None;
        }
        let moved = self.template == 0 && self.at != REFINEMENT_NOMINAL;
        let reference = self.reference;
        let reference_row = |y: i64| -> &[u8] {
            if y < 0 || y >= reference.height as i64 {
                &[]
            } else {
                reference.row(y as usize)
            }
        };
        let stride = bitmap.stride;
        let mut typical = false;
        for y in 0..height {
            if self.typical {
                typical ^= coder.bit(&mut contexts[if self.template == 0 { 0x10 } else { 0x08 }]) == 1;
            }
            let (above, rest) = bitmap.data.split_at_mut(y * stride);
            let row = &mut rest[..stride];
            let row_above: &[u8] = if y >= 1 { &above[(y - 1) * stride..] } else { &[] };
            let ry = y as i64 - self.dy;
            let (up, level, down) = (reference_row(ry - 1), reference_row(ry), reference_row(ry + 1));
            // Three pixels of each row, around the current one; a new
            // pixel comes in on the right at every step.
            let before = |row: &[u8]| bit_at(row, -self.dx - 1) << 1 | bit_at(row, -self.dx);
            let (mut near, mut near_up, mut near_level, mut near_down) =
                (bit(row_above, 0), before(up), before(level), before(down));
            let mut last = 0;
            for x in 0..width {
                let rx = x as i64 - self.dx + 1;
                near = (near << 1 | bit(row_above, x + 1)) & 7;
                near_up = (near_up << 1 | bit_at(up, rx)) & 7;
                near_level = (near_level << 1 | bit_at(level, rx)) & 7;
                near_down = (near_down << 1 | bit_at(down, rx)) & 7;
                // All one colour in the reference: nothing is coded.
                if typical && near_up == near_level && near_level == near_down && matches!(near_level, 0 | 7)
                {
                    last = near_level & 1;
                } else {
                    let mut context = if self.template == 0 {
                        last | near << 1 | near_down << 4 | near_level << 7 | near_up << 10
                    } else {
                        last | near << 1 | (near_down & 3) << 4 | near_level << 6 | (near_up >> 1 & 1) << 9
                    };
                    if moved {
                        let (px, py) = (x as i64 + i64::from(ax), y as i64 + i64::from(ay));
                        let own = if px < 0 || py < 0 || px >= width as i64 {
                            0
                        } else if ay < 0 {
                            bit(&above[py as usize * stride..], px as usize)
                        } else {
                            bit(row, px as usize)
                        };
                        let other = reference
                            .get(x as i64 - self.dx + i64::from(self.at[1].0), ry + i64::from(self.at[1].1));
                        context = (context & !0x1008) | own << 3 | other << 12;
                    }
                    last = coder.bit(&mut contexts[context as usize]);
                }
                row[x / 8] |= (last << (7 - x % 8)) as u8;
            }
        }
        Some(bitmap)
    }
}

/// The matching encoders, to make data for the tests. They work out
/// each context from the picture as the specification draws it, pixel
/// by pixel, so they also check the contexts the decoders keep.
#[cfg(test)]
pub(crate) mod encode {
    use super::super::mq::Encoder;
    use super::*;

    impl Generic {
        fn context_of(&self, bitmap: &Bitmap, x: i64, y: i64) -> usize {
            let get = |dx: i64, dy: i64| bitmap.get(x + dx, y + dy);
            let at = |index: usize| get(i64::from(self.at[index].0), i64::from(self.at[index].1));
            // The neighbours of each template in the order of their
            // bits, lowest first.
            let pixels: Vec<u32> = match self.template {
                0 => vec![
                    get(-1, 0),
                    get(-2, 0),
                    get(-3, 0),
                    get(-4, 0),
                    at(0),
                    get(2, -1),
                    get(1, -1),
                    get(0, -1),
                    get(-1, -1),
                    get(-2, -1),
                    at(1),
                    at(2),
                    get(1, -2),
                    get(0, -2),
                    get(-1, -2),
                    at(3),
                ],
                1 => vec![
                    get(-1, 0),
                    get(-2, 0),
                    get(-3, 0),
                    at(0),
                    get(2, -1),
                    get(1, -1),
                    get(0, -1),
                    get(-1, -1),
                    get(-2, -1),
                    get(2, -2),
                    get(1, -2),
                    get(0, -2),
                    get(-1, -2),
                ],
                2 => vec![
                    get(-1, 0),
                    get(-2, 0),
                    at(0),
                    get(1, -1),
                    get(0, -1),
                    get(-1, -1),
                    get(-2, -1),
                    get(1, -2),
                    get(0, -2),
                    get(-1, -2),
                ],
                _ => vec![
                    get(-1, 0),
                    get(-2, 0),
                    get(-3, 0),
                    get(-4, 0),
                    at(0),
                    get(1, -1),
                    get(0, -1),
                    get(-1, -1),
                    get(-2, -1),
                    get(-3, -1),
                ],
            };
            pixels.iter().rev().fold(0, |context, &pixel| context << 1 | pixel as usize)
        }

        pub fn encode(&self, coder: &mut Encoder, contexts: &mut [Context], bitmap: &Bitmap) {
            let mut same = false;
            for y in 0..bitmap.height {
                if self.typical {
                    let now = if y == 0 {
                        bitmap.row(0).iter().all(|&byte| byte == 0)
                    } else {
                        bitmap.row(y) == bitmap.row(y - 1)
                    };
                    coder.bit(&mut contexts[SAME_ROW[usize::from(self.template)]], u32::from(now != same));
                    same = now;
                    if same {
                        continue;
                    }
                }
                for x in 0..bitmap.width {
                    let context = self.context_of(bitmap, x as i64, y as i64);
                    coder.bit(&mut contexts[context], bitmap.get(x as i64, y as i64));
                }
            }
        }
    }

    impl Refinement<'_> {
        pub fn encode(&self, coder: &mut Encoder, contexts: &mut [Context], bitmap: &Bitmap) {
            let mut typical = false;
            for y in 0..bitmap.height as i64 {
                let other = |x: i64, dx: i64, dy: i64| self.reference.get(x - self.dx + dx, y - self.dy + dy);
                // Whether the reference is one colour around a pixel.
                let flat = |x: i64| {
                    let first = other(x, -1, -1);
                    (-1..=1).all(|dy| (-1..=1).all(|dx| other(x, dx, dy) == first))
                };
                if self.typical {
                    // The row may say so if every such pixel agrees.
                    let now =
                        (0..bitmap.width as i64).all(|x| !flat(x) || bitmap.get(x, y) == other(x, 0, 0));
                    let context = if self.template == 0 { 0x10 } else { 0x08 };
                    coder.bit(&mut contexts[context], u32::from(now != typical));
                    typical = now;
                }
                for x in 0..bitmap.width as i64 {
                    if typical && flat(x) {
                        continue;
                    }
                    let own = |dx: i64, dy: i64| bitmap.get(x + dx, y + dy);
                    let pixels: Vec<u32> = if self.template == 0 {
                        vec![
                            own(-1, 0),
                            own(1, -1),
                            own(0, -1),
                            own(i64::from(self.at[0].0), i64::from(self.at[0].1)),
                            other(x, 1, 1),
                            other(x, 0, 1),
                            other(x, -1, 1),
                            other(x, 1, 0),
                            other(x, 0, 0),
                            other(x, -1, 0),
                            other(x, 1, -1),
                            other(x, 0, -1),
                            other(x, i64::from(self.at[1].0), i64::from(self.at[1].1)),
                        ]
                    } else {
                        vec![
                            own(-1, 0),
                            own(1, -1),
                            own(0, -1),
                            own(-1, -1),
                            other(x, 1, 1),
                            other(x, 0, 1),
                            other(x, 1, 0),
                            other(x, 0, 0),
                            other(x, -1, 0),
                            other(x, 0, -1),
                        ]
                    };
                    let context =
                        pixels.iter().rev().fold(0, |context, &pixel| context << 1 | pixel as usize);
                    coder.bit(&mut contexts[context], bitmap.get(x, y));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bitmap::{drawn, noise};
    use super::super::mq::Encoder;
    use super::*;

    /// A picture like print: rows of blobs with white between, so that
    /// whole rows repeat and the coder has something to learn.
    fn print(width: usize, height: usize) -> Bitmap {
        let mut bitmap = Bitmap::new(width, height).unwrap();
        for y in 0..height {
            for x in 0..width {
                let inked = y % 9 >= 3 && (x * 7 + (y / 9) * 3) % 11 < 5 && (x + y) % 13 != 0;
                if inked {
                    bitmap.data[y * bitmap.stride + x / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        bitmap
    }

    fn coded(how: &Generic, bitmap: &Bitmap) -> Vec<u8> {
        let mut coder = Encoder::new();
        how.encode(&mut coder, &mut vec![0; CONTEXTS], bitmap);
        coder.finish()
    }

    #[test]
    fn generic_regions_come_back_as_written() {
        let pictures =
            [print(67, 40), print(8, 3), print(1, 1), noise(33, 9, 3), noise(64, 5, 4), noise(0, 3, 0)];
        for template in 0..4 {
            for typical in [false, true] {
                for moved in [false, true] {
                    let mut how = Generic { typical, ..Generic::nominal(template) };
                    if moved {
                        // In this row, far left, far right, far up.
                        how.at = [(-7, 0), (-100, -1), (9, -2), (-1, -5)];
                    }
                    for picture in &pictures {
                        let data = coded(&how, picture);
                        let got = how.decode(
                            &mut Decoder::new(&data),
                            &mut vec![0; CONTEXTS],
                            picture.width,
                            picture.height,
                        );
                        assert_eq!(got.as_ref(), Some(picture), "template {template} {typical} {moved}");
                    }
                }
            }
        }
    }

    #[test]
    fn refinements_come_back_as_written() {
        let reference = print(40, 27);
        // The same picture with a few pixels changed, and unlike ones.
        let mut touched = reference.clone();
        for at in [3, 40, 77, 100] {
            touched.data[at] ^= 0x14;
        }
        let pictures = [touched, print(45, 20), noise(31, 33, 5), reference.clone(), noise(3, 0, 0)];
        for template in 0..2 {
            for typical in [false, true] {
                for (at, dx, dy) in
                    [(REFINEMENT_NOMINAL, 0, 0), (REFINEMENT_NOMINAL, 2, -3), ([(-3, 0), (4, 5)], -1, 1)]
                {
                    for picture in &pictures {
                        let how = Refinement { template, at, typical, reference: &reference, dx, dy };
                        let mut coder = Encoder::new();
                        how.encode(&mut coder, &mut vec![0; REFINEMENT_CONTEXTS], picture);
                        let data = coder.finish();
                        let got = how.decode(
                            &mut Decoder::new(&data),
                            &mut vec![0; REFINEMENT_CONTEXTS],
                            picture.width,
                            picture.height,
                        );
                        assert_eq!(got.as_ref(), Some(picture), "template {template} {typical} {dx} {dy}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_refinement_of_the_same_picture_is_almost_nothing() {
        let reference = print(200, 100);
        let how = Refinement {
            template: 0,
            at: REFINEMENT_NOMINAL,
            typical: true,
            reference: &reference,
            dx: 0,
            dy: 0,
        };
        let mut coder = Encoder::new();
        how.encode(&mut coder, &mut vec![0; REFINEMENT_CONTEXTS], &reference);
        assert!(coder.finish().len() < 200);
    }

    #[test]
    fn bad_parameters_and_data_are_refused_or_decoded_without_failing() {
        // An adaptive pixel that is not decoded yet.
        let mut how = Generic::nominal(0);
        how.at[0] = (1, 0);
        assert!(how.decode(&mut Decoder::new(&[]), &mut vec![0; CONTEXTS], 4, 4).is_none());
        // Too large.
        let how = Generic::nominal(0);
        assert!(how.decode(&mut Decoder::new(&[]), &mut vec![0; CONTEXTS], 1 << 20, 1 << 20).is_none());
        // Data cut anywhere, and damaged, gives some picture.
        let picture = print(50, 30);
        let how = Generic { typical: true, ..Generic::nominal(1) };
        let data = coded(&how, &picture);
        for length in 0..data.len() {
            assert!(how.decode(&mut Decoder::new(&data[..length]), &mut vec![0; CONTEXTS], 50, 30).is_some());
        }
        for at in 0..data.len() {
            let mut damaged = data.clone();
            damaged[at] ^= 0x5a;
            assert!(how.decode(&mut Decoder::new(&damaged), &mut vec![0; CONTEXTS], 50, 30).is_some());
        }
        assert_eq!(drawn(&["#"]).get(0, 0), 1);
    }
}
