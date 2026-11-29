//! IW44: the colour layers of a page (the paper behind the print, the
//! pictures, the colour of the ink).
//!
//! The picture is stored as wavelet coefficients: averages of large
//! areas first, then ever finer corrections. They come in *slices* -
//! one bit of precision of one band of detail at a time - spread over
//! several chunks, so that a picture can be shown roughly from the
//! first chunk and sharpened by the rest. Each slice is ZP-coded.
//!
//! The picture is cut into blocks of 32 x 32 pixels with 1024
//! coefficients each, kept in sixty-four *buckets* of sixteen; ten
//! *bands* of buckets go from the coarsest detail to the finest.

use crate::zp::{Context, Decoder};

/// Refuse pictures larger than this (a memory guard).
const MAX_PIXELS: usize = 64_000_000;

/// States of a coefficient or a bucket while a slice is read.
const ZERO: u8 = 1;
const ACTIVE: u8 = 2;
const NEW: u8 = 4;
const UNKNOWN: u8 = 8;

/// The first bucket of each band and how many buckets it has.
const BANDS: [(usize, usize); 10] =
    [(0, 1), (1, 1), (2, 1), (3, 1), (4, 4), (8, 4), (12, 4), (16, 16), (32, 16), (48, 16)];

/// The steps the coefficients are first coded with: of the sixteen of
/// the first bucket, and of the nine other bands.
const QUANT_LOW: [u32; 16] = [
    0x004000, 0x008000, 0x008000, 0x010000, 0x010000, 0x010000, 0x010000, 0x010000, 0x010000, 0x010000,
    0x010000, 0x010000, 0x020000, 0x020000, 0x020000, 0x020000,
];
const QUANT_HIGH: [u32; 10] =
    [0, 0x020000, 0x020000, 0x040000, 0x040000, 0x040000, 0x080000, 0x040000, 0x040000, 0x080000];

/// Where each coefficient of a block lies in it: its row and column.
/// The bits of a coefficient's number are, in turn, bits of its column
/// and of its row.
const PLACES: [(u8, u8); 1024] = {
    let mut places = [(0, 0); 1024];
    let mut number = 0;
    while number < 1024 {
        let (mut column, mut row) = (0, 0);
        let mut bit = 0;
        while bit < 5 {
            column |= (number >> (2 * bit) & 1) << (4 - bit);
            row |= (number >> (2 * bit + 1) & 1) << (4 - bit);
            bit += 1;
        }
        places[number] = (row as u8, column as u8);
        number += 1;
    }
    places
};

/// One colour component being decoded: its coefficients and where the
/// decoding has got to.
struct Plane {
    /// Blocks across and down.
    across: usize,
    down: usize,
    /// 1024 coefficients per block.
    coefficients: Vec<i16>,
    /// Which coefficients are not zero: sixty-four buckets per block,
    /// a bit per coefficient. Most of a picture's coefficients are
    /// zero, and a slice asks about every one of them: the answer for
    /// sixteen at once, without going through the coefficients.
    set: Vec<u16>,
    band: usize,
    /// Slices are still expected.
    live: bool,
    quant_low: [u32; 16],
    quant_high: [u32; 10],
    start: [Context; 32],
    bucket: [[Context; 8]; 10],
    mantissa: Context,
    root: Context,
}

impl Plane {
    fn new(width: usize, height: usize) -> Self {
        let (across, down) = (width.div_ceil(32), height.div_ceil(32));
        Self {
            across,
            down,
            coefficients: vec![0; across * down * 1024],
            set: vec![0; across * down * 64],
            band: 0,
            live: true,
            quant_low: QUANT_LOW,
            quant_high: QUANT_HIGH,
            start: [0; 32],
            bucket: [[0; 8]; 10],
            mantissa: 0,
            root: 0,
        }
    }

    /// Read one slice: one more bit of one band, for every block.
    fn slice(&mut self, zp: &mut Decoder<'_>) {
        if !self.live {
            return;
        }
        // A band whose step is not yet small enough is passed over.
        let within = |step: u32| step > 0 && step < 0x8000;
        if self.band == 0 {
            // Which coefficients of the first bucket this slice can touch.
            let states = self.quant_low.map(|step| if within(step) { UNKNOWN } else { ZERO });
            if states.contains(&UNKNOWN) {
                for block in 0..self.across * self.down {
                    self.averages(zp, block, states);
                }
            }
        } else if within(self.quant_high[self.band]) {
            for block in 0..self.across * self.down {
                self.detail(zp, block);
            }
        }
        // On to the next band; after the last, a finer bit of the first.
        self.quant_high[self.band] >>= 1;
        if self.band == 0 {
            self.quant_low.iter_mut().for_each(|step| *step >>= 1);
        }
        self.band += 1;
        if self.band == BANDS.len() {
            self.band = 0;
            self.live = self.quant_high[9] != 0;
        }
    }

    /// Set a coefficient.
    fn put(&mut self, block: usize, bucket: usize, index: usize, value: i16) {
        self.coefficients[block * 1024 + bucket * 16 + index] = value;
        let set = &mut self.set[block * 64 + bucket];
        *set = *set & !(1 << index) | u16::from(value != 0) << index;
    }

    /// A coefficient that becomes set in this slice: a value in the
    /// middle of what is left open, and its sign.
    fn begin(zp: &mut Decoder<'_>, step: u32) -> i16 {
        let half = step >> 1;
        let value = (step + half - (half >> 2)) as i32;
        (if zp.raw_wavelet() { -value } else { value }) as i16
    }

    /// One more bit of a coefficient that was set before.
    fn refine(&mut self, zp: &mut Decoder<'_>, value: i16, step: u32) -> i16 {
        let value = i32::from(value);
        let mut size = value.unsigned_abs();
        // Small values adapt; large ones are a coin toss.
        let up = if size <= 3 * step {
            size += step >> 2;
            zp.decode(&mut self.mantissa)
        } else {
            zp.raw_wavelet()
        };
        size = if up { size + (step >> 1) } else { size + (step >> 1) - step };
        if value < 0 {
            -(size as i32) as i16
        } else {
            size as i16
        }
    }

    /// One block's share of a slice of the first band: its sixteen
    /// coarsest coefficients, each with a step of its own. `states`:
    /// which of them the slice can touch.
    fn averages(&mut self, zp: &mut Decoder<'_>, block: usize, mut states: [u8; 16]) {
        let base = block * 1024;
        // What is known so far: which coefficients are set already.
        let mut all = 0u8;
        for (state, &value) in states.iter_mut().zip(&self.coefficients[base..base + 16]) {
            if *state != ZERO {
                *state = if value != 0 { ACTIVE } else { UNKNOWN };
            }
            all |= *state;
        }
        let known = all & ACTIVE != 0;
        // Does any of them become set in this slice? Which, and with
        // which sign.
        if all & UNKNOWN != 0 && zp.decode(&mut self.bucket[0][if known { 4 } else { 0 }]) {
            let mut unknown = states.iter().filter(|&&state| state & UNKNOWN != 0).count();
            for index in 0..16 {
                if states[index] & UNKNOWN == 0 {
                    continue;
                }
                let context = unknown.min(7) | if known { 8 } else { 0 };
                if zp.decode(&mut self.start[context]) {
                    states[index] |= NEW;
                    let value = Self::begin(zp, self.quant_low[index]);
                    self.put(block, 0, index, value);
                    unknown = 0;
                } else {
                    unknown = unknown.saturating_sub(1);
                }
            }
        }
        // One more bit of the coefficients that were set before.
        if known {
            for index in 0..16 {
                if states[index] & ACTIVE != 0 {
                    let value = self.refine(zp, self.coefficients[base + index], self.quant_low[index]);
                    self.put(block, 0, index, value);
                }
            }
        }
    }

    /// One block's share of a slice of any other band.
    fn detail(&mut self, zp: &mut Decoder<'_>, block: usize) {
        let band = self.band;
        let (first, count) = BANDS[band];
        let step = self.quant_high[band];
        let sets = block * 64;
        // What is known so far: which coefficients are set already.
        let mut before = [0u16; 16];
        before[..count].copy_from_slice(&self.set[sets + first..sets + first + count]);
        let before = &before[..count];
        let known = before.iter().any(|&set| set != 0);
        let open = before.iter().any(|&set| set != u16::MAX);
        // Does anything in the block become set in this slice?
        if !(count < 16 || known || (open && zp.decode(&mut self.root))) {
            return;
        }
        // In which buckets?
        let mut fresh = [false; 16];
        for (index, &set) in before.iter().enumerate() {
            if set == u16::MAX {
                continue;
            }
            // The context: how many of the four coefficients that lie
            // "above" this bucket are set.
            let above = (first + index) << 2;
            let parents = self.set[sets + (above >> 4)] >> (above & 15) & 0xf;
            let context = (parents.count_ones() as usize).min(3) | if known { 4 } else { 0 };
            fresh[index] = zp.decode(&mut self.bucket[band][context]);
        }
        // Which coefficients, and with which sign.
        for (index, &set) in before.iter().enumerate() {
            if !fresh[index] {
                continue;
            }
            let mut unknown = set.count_zeros() as usize;
            let known = if set != 0 { 8 } else { 0 };
            let mut left = !set;
            while left != 0 {
                let i = left.trailing_zeros() as usize;
                left &= left - 1;
                if zp.decode(&mut self.start[unknown.min(7) | known]) {
                    let value = Self::begin(zp, step);
                    self.put(block, first + index, i, value);
                    unknown = 0;
                } else {
                    unknown = unknown.saturating_sub(1);
                }
            }
        }
        // One more bit of the coefficients that were set before.
        for (index, &set) in before.iter().enumerate() {
            let mut left = set;
            while left != 0 {
                let i = left.trailing_zeros() as usize;
                left &= left - 1;
                let at = block * 1024 + (first + index) * 16 + i;
                let value = self.refine(zp, self.coefficients[at], step);
                self.put(block, first + index, i, value);
            }
        }
    }

    /// Turn the coefficients back into a picture of `width` x `height`,
    /// made `reduction` times smaller each way (1, 2, 4, 8 or 16): one
    /// signed value per pixel, `width.div_ceil(reduction)` to a row.
    ///
    /// A wavelet holds the picture at every scale at once: put back
    /// together only down to the scale asked for, a smaller picture
    /// costs a fraction of the whole one - the finest steps are the
    /// most work. `coarse`: the plane holds nothing finer than half
    /// its size (colour), and each of its values stands for two pixels
    /// each way.
    fn picture(&self, width: usize, height: usize, coarse: bool, reduction: usize) -> Vec<i8> {
        let reduction = reduction.clamp(1, 16).next_power_of_two().min(16);
        let finest = reduction.max(if coarse { 2 } else { 1 });
        // Only the places of the finest scale put back are kept: every
        // `finest`-th each way.
        let (stride, rows) = (self.across * 32 / finest, self.down * 32 / finest);
        let mut data = vec![0i16; stride * rows];
        // The coefficients finer than that are not looked at: the
        // first buckets hold the coarsest.
        let buckets = match finest {
            1 => 64,
            2 => 16,
            4 => 4,
            _ => 1,
        };
        let wanted = if finest == 16 { 0x000f } else { u16::MAX };
        for block in 0..self.across * self.down {
            let (left, top) = (block % self.across * 32 / finest, block / self.across * 32 / finest);
            for bucket in 0..buckets {
                let mut set = self.set[block * 64 + bucket] & wanted;
                while set != 0 {
                    let number = bucket * 16 + set.trailing_zeros() as usize;
                    set &= set - 1;
                    let (row, column) = PLACES[number];
                    let (row, column) = (usize::from(row) / finest, usize::from(column) / finest);
                    data[(top + row) * stride + left + column] = self.coefficients[block * 1024 + number];
                }
            }
        }
        // From the coarsest scale to the finest: down the columns, then
        // along the rows.
        let mut scale = 16;
        while scale >= finest {
            let (count_x, count_y) = ((width - 1) / scale + 1, (height - 1) / scale + 1);
            let step = scale / finest;
            lift_down(&mut data, stride, step, count_x, count_y);
            for y in 0..count_y {
                lift(&mut data, y * step * stride, step, count_x);
            }
            scale /= 2;
        }
        // Each value of the result is the one at its place on the grid
        // of the finest scale put back.
        let (to_width, to_height) = (width.div_ceil(reduction), height.div_ceil(reduction));
        let on_grid = |at: usize| at * reduction / finest;
        let mut picture = Vec::with_capacity(to_width * to_height);
        for y in 0..to_height {
            let row = on_grid(y) * stride;
            for x in 0..to_width {
                let value = i32::from(data[row + on_grid(x)]);
                picture.push(((value + 32) >> 6).clamp(-128, 127) as i8);
            }
        }
        picture
    }
}

/// One step of putting a picture back together, along one line of
/// `count` values (`start`, `start + stride`...): the values at even
/// places are corrected by their odd neighbours, and those at odd
/// places are then predicted from the even ones around them.
fn lift(data: &mut [i16], start: usize, stride: usize, count: usize) {
    let at = |index: usize| start + index * stride;
    let get = |data: &[i16], index: isize| -> i32 {
        if index < 0 || index as usize >= count {
            0
        } else {
            i32::from(data[at(index as usize)])
        }
    };
    for index in (0..count).step_by(2) {
        let i = index as isize;
        let near = get(data, i - 1) + get(data, i + 1);
        let far = get(data, i - 3) + get(data, i + 3);
        let value = i32::from(data[at(index)]) - (((near << 3) + near - far + 16) >> 5);
        data[at(index)] = value as i16;
    }
    for index in (1..count).step_by(2) {
        let i = index as isize;
        let change = if index >= 3 && index + 3 < count {
            let near = get(data, i - 1) + get(data, i + 1);
            let far = get(data, i - 3) + get(data, i + 3);
            ((near << 3) + near - far + 8) >> 4
        } else {
            // Near an end: the plain average, the last value counted
            // twice where there is none after it.
            let after = if index + 1 < count { get(data, i + 1) } else { get(data, i - 1) };
            (get(data, i - 1) + after + 1) >> 1
        };
        data[at(index)] = (i32::from(data[at(index)]) + change) as i16;
    }
}

/// The same step as [`lift`] down every column at once: `count_y` rows
/// of `count_x` values, `step` places apart each way in rows of
/// `stride`. Done a row at a time - each row from the rows around it -
/// and not a column at a time: a column goes through memory in leaps,
/// a row lies in one piece.
fn lift_down(data: &mut [i16], stride: usize, step: usize, count_x: usize, count_y: usize) {
    let span = (count_x - 1) * step + 1;
    let nothing = vec![0i16; span];
    let mut changes = vec![0i32; count_x];
    let row = |y: usize| y * step * stride..y * step * stride + span;
    // A row above or below; rows that are not there count as zero.
    fn near<'a>(data: &'a [i16], nothing: &'a [i16], range: Option<std::ops::Range<usize>>) -> &'a [i16] {
        range.map_or(nothing, |range| &data[range])
    }
    let around = |y: usize, away: usize| {
        let above = y.checked_sub(away).map(row);
        let below = (y + away < count_y).then(|| row(y + away));
        (above, below)
    };
    for y in (0..count_y).step_by(2) {
        let ((a, b), (c, d)) = (around(y, 1), around(y, 3));
        let (a, b, c, d) = (
            near(data, &nothing, a),
            near(data, &nothing, b),
            near(data, &nothing, c),
            near(data, &nothing, d),
        );
        for (x, change) in changes.iter_mut().enumerate() {
            let x = x * step;
            let near = i32::from(a[x]) + i32::from(b[x]);
            let far = i32::from(c[x]) + i32::from(d[x]);
            *change = ((near << 3) + near - far + 16) >> 5;
        }
        let range = row(y);
        for (value, change) in data[range].iter_mut().step_by(step).zip(&changes) {
            *value = (i32::from(*value) - change) as i16;
        }
    }
    for y in (1..count_y).step_by(2) {
        let (a, b) = around(y, 1);
        if y >= 3 && y + 3 < count_y {
            let (c, d) = around(y, 3);
            let (a, b, c, d) = (
                near(data, &nothing, a),
                near(data, &nothing, b),
                near(data, &nothing, c),
                near(data, &nothing, d),
            );
            for (x, change) in changes.iter_mut().enumerate() {
                let x = x * step;
                let near = i32::from(a[x]) + i32::from(b[x]);
                let far = i32::from(c[x]) + i32::from(d[x]);
                *change = ((near << 3) + near - far + 8) >> 4;
            }
        } else {
            // Near an end: the plain average, the last row counted
            // twice where there is none after it.
            let (a, b) = (near(data, &nothing, a.clone()), near(data, &nothing, b.or(a)));
            for (x, change) in changes.iter_mut().enumerate() {
                let x = x * step;
                *change = (i32::from(a[x]) + i32::from(b[x]) + 1) >> 1;
            }
        }
        let range = row(y);
        for (value, change) in data[range].iter_mut().step_by(step).zip(&changes) {
            *value = (i32::from(*value) + change) as i16;
        }
    }
}

/// A decoded picture: three bytes (red, green, blue) per pixel, the
/// first row at the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pixmap {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// A picture being put together from its chunks.
pub(crate) struct Wavelet {
    width: usize,
    height: usize,
    /// Brightness; and, for a colour picture, the two colour
    /// differences.
    planes: Vec<Plane>,
    /// Colour starts this many slices after brightness.
    colour_delay: usize,
    /// Colour is stored at half the resolution.
    colour_coarse: bool,
    slices: usize,
}

impl Wavelet {
    /// Start from the first chunk of a picture.
    pub fn new(chunk: &[u8]) -> Option<Self> {
        let [serial, _, major, minor, w0, w1, h0, h1, ..] = *chunk else {
            return None;
        };
        let (width, height) =
            (usize::from(w0) << 8 | usize::from(w1), usize::from(h0) << 8 | usize::from(h1));
        if serial != 0 || width == 0 || height == 0 || width * height > MAX_PIXELS {
            return None;
        }
        let grey = major & 0x80 != 0;
        let delay = if minor >= 2 { chunk.get(8).copied().unwrap_or(0) } else { 0 };
        let planes = if grey { 1 } else { 3 };
        let mut picture = Self {
            width,
            height,
            planes: (0..planes).map(|_| Plane::new(width, height)).collect(),
            colour_delay: usize::from(delay & 0x7f),
            colour_coarse: minor >= 2 && delay & 0x80 == 0,
            slices: 0,
        };
        picture.add(chunk);
        Some(picture)
    }

    /// Take in the next chunk: more slices, a sharper picture.
    pub fn add(&mut self, chunk: &[u8]) {
        let (Some(&serial), Some(&slices)) = (chunk.first(), chunk.get(1)) else {
            return;
        };
        // The first chunk has a longer header.
        let header = match serial {
            0 if chunk.get(3).is_some_and(|&minor| minor >= 2) => 9,
            0 => 8,
            _ => 2,
        };
        let mut zp = Decoder::new(chunk.get(header..).unwrap_or(&[]));
        for _ in 0..slices {
            if zp.exhausted() {
                break;
            }
            let (brightness, colour) = self.planes.split_at_mut(1);
            brightness[0].slice(&mut zp);
            if self.slices >= self.colour_delay {
                colour.iter_mut().for_each(|plane| plane.slice(&mut zp));
            }
            self.slices += 1;
        }
    }

    /// The picture as it stands.
    #[cfg(test)]
    pub fn pixmap(&self) -> Pixmap {
        self.pixmap_reduced(1)
    }

    /// How many times smaller the picture can be made each way (a power
    /// of two) and still be at least `width` pixels wide: no more of it
    /// is put together than a page shown that wide needs.
    pub fn reduction_for(&self, width: usize) -> usize {
        let mut reduction = 1;
        while reduction < 16 && self.width / (reduction * 2) >= width.max(1) {
            reduction *= 2;
        }
        reduction
    }

    /// The picture as it stands, made `reduction` times smaller each way
    /// (see [`Wavelet::reduction_for`]).
    pub fn pixmap_reduced(&self, reduction: usize) -> Pixmap {
        let reduction = reduction.clamp(1, 16).next_power_of_two().min(16);
        // The components are put together side by side: a third of the
        // wait for a picture in colour.
        let colour = |plane: &Plane| plane.picture(self.width, self.height, self.colour_coarse, reduction);
        let (brightness, colours) = std::thread::scope(|scope| {
            let colours: Vec<_> =
                self.planes[1..].iter().map(|plane| scope.spawn(move || colour(plane))).collect();
            let brightness = self.planes[0].picture(self.width, self.height, false, reduction);
            let finish = |thread: std::thread::ScopedJoinHandle<'_, Vec<i8>>| {
                thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            };
            (brightness, colours.into_iter().map(finish).collect::<Vec<_>>())
        });
        let (width, height) = (self.width.div_ceil(reduction), self.height.div_ceil(reduction));
        let mut rgb = vec![0u8; width * height * 3];
        // Stored from the bottom row up.
        let rows = |plane: &[i8], y: usize| -> std::ops::Range<usize> {
            let _ = plane;
            (height - 1 - y) * width..(height - y) * width
        };
        if self.planes.len() < 3 {
            for y in 0..height {
                let source = &brightness[rows(&brightness, y)];
                for (pixel, &value) in rgb[y * width * 3..].as_chunks_mut::<3>().0.iter_mut().zip(source) {
                    pixel.fill((127 - i32::from(value)).clamp(0, 255) as u8);
                }
            }
            return Pixmap { width, height, rgb };
        }
        let (blue, red) = (&colours[0], &colours[1]);
        for y in 0..height {
            let range = rows(&brightness, y);
            let source = brightness[range.clone()].iter().zip(&blue[range.clone()]).zip(&red[range]);
            for (pixel, ((&y, &b), &r)) in rgb[y * width * 3..].as_chunks_mut::<3>().0.iter_mut().zip(source)
            {
                let (y, b, r) = (i32::from(y), i32::from(b), i32::from(r));
                let t2 = r + (r >> 1);
                let t3 = y + 128 - (b >> 2);
                pixel[0] = (y + 128 + t2).clamp(0, 255) as u8;
                pixel[1] = (t3 - (t2 >> 1)).clamp(0, 255) as u8;
                pixel[2] = (t3 + (b << 1)).clamp(0, 255) as u8;
            }
        }
        Pixmap { width, height, rgb }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_picture_comes_from_its_averages_alone() {
        // Only the coarsest coefficient of each block set, all alike:
        // every pixel gets that value.
        let mut plane = Plane::new(64, 32);
        plane.put(0, 0, 0, 64 * 40);
        plane.put(1, 0, 0, 64 * 40);
        let picture = plane.picture(64, 32, false, 1);
        assert!(picture.iter().all(|&value| (39..=41).contains(&value)), "{:?}", &picture[..16]);
        // Unlike: the picture runs smoothly from one to the other.
        plane.put(1, 0, 0, 64 * -20);
        let picture = plane.picture(64, 32, false, 1);
        assert!(
            picture[..32].windows(2).all(|pair| pair[0] >= pair[1]) && picture[0] == 40 && picture[32] == -20
        );
        // Coarse: every pixel twice each way.
        let coarse = plane.picture(64, 32, true, 1);
        assert!(coarse.chunks(2).all(|pair| pair[0] == pair[1]));
        // Made smaller: the same picture, at every other (fourth...)
        // place of the coarse one.
        let half = plane.picture(64, 32, false, 2);
        assert_eq!(half.len(), 32 * 16);
        assert_eq!((half[0], half[16]), (40, -20));
        assert!(half[..17].windows(2).all(|pair| pair[0] >= pair[1]));
        let smallest = plane.picture(64, 32, false, 16);
        // Every sixteenth place: the two averages, and between them
        // what the coarsest step predicts there, halfway.
        assert_eq!(smallest, [40, 10, -20, -20, 40, 10, -20, -20]);
    }

    #[test]
    fn a_picture_is_put_together_no_finer_than_needed() {
        let picture = Wavelet::new(&[0, 0, 0x81, 2, 0x04, 0, 0x03, 0, 0]).unwrap();
        assert_eq!((picture.width, picture.height), (1024, 768));
        assert_eq!(picture.reduction_for(1200), 1);
        assert_eq!(picture.reduction_for(512), 2);
        assert_eq!(picture.reduction_for(300), 2);
        assert_eq!(picture.reduction_for(1), 16);
        let small = picture.pixmap_reduced(4);
        assert_eq!((small.width, small.height, small.rgb.len()), (256, 192, 256 * 192 * 3));
    }

    #[test]
    fn lifting_keeps_a_constant_and_smooths_a_step() {
        let mut flat = vec![100i16, 0, 100, 0, 100, 0, 100, 0];
        // Odd places hold corrections (zero): prediction fills them in.
        lift(&mut flat, 0, 1, 8);
        assert!(flat.iter().all(|&value| value == 100), "{flat:?}");
        // Along a stride: every other value is left alone.
        let mut spaced = vec![64i16, 7, 0, 7, 64, 7];
        lift(&mut spaced, 0, 2, 3);
        assert_eq!(spaced, [64, 7, 64, 7, 64, 7]);
    }

    #[test]
    fn all_columns_at_once_are_lifted_as_each_alone() {
        // Rows of 16 with 11 x 9 values two places apart, and other
        // values between them that must stay as they are.
        let (stride, step, count_x, count_y) = (32, 2, 11, 9);
        let start: Vec<i16> = (0..stride * 20).map(|at| (at * 7919 % 2001) as i16 - 1000).collect();
        for count_y in [1, 2, 3, 4, 6, 7, count_y] {
            let (mut one_by_one, mut at_once) = (start.clone(), start.clone());
            for x in 0..count_x {
                lift(&mut one_by_one, x * step, step * stride, count_y);
            }
            lift_down(&mut at_once, stride, step, count_x, count_y);
            assert_eq!(one_by_one, at_once, "{count_y} rows");
        }
    }

    #[test]
    fn the_record_of_set_coefficients_follows_them() {
        let mut plane = Plane::new(64, 32);
        plane.put(1, 5, 3, -7);
        plane.put(1, 5, 9, 2);
        assert_eq!((plane.coefficients[1024 + 5 * 16 + 3], plane.set[64 + 5]), (-7, 1 << 3 | 1 << 9));
        plane.put(1, 5, 3, 0);
        assert_eq!(plane.set[64 + 5], 1 << 9);
        // Where a coefficient lies: the first four are the corners of
        // the coarsest grid, the last is the last pixel.
        assert_eq!((PLACES[0], PLACES[1], PLACES[2], PLACES[3]), ((0, 0), (0, 16), (16, 0), (16, 16)));
        assert_eq!(PLACES[1023], (31, 31));
    }

    #[test]
    fn headers_are_checked() {
        assert!(Wavelet::new(&[]).is_none());
        assert!(Wavelet::new(&[1, 1, 1, 2, 0, 8, 0, 8, 0]).is_none(), "not a first chunk");
        assert!(Wavelet::new(&[0, 1, 1, 2, 0, 0, 0, 8, 0]).is_none(), "no width");
        // A grey picture of 8 x 8 with nothing in it: mid grey.
        let picture = Wavelet::new(&[0, 0, 0x81, 2, 0, 8, 0, 8, 0]).unwrap().pixmap();
        assert_eq!((picture.width, picture.height, picture.rgb[0], picture.rgb.len()), (8, 8, 127, 192));
        // In colour: mid grey as well.
        let picture = Wavelet::new(&[0, 0, 1, 2, 0, 8, 0, 8, 0]).unwrap().pixmap();
        assert_eq!(&picture.rgb[..3], [128, 128, 128]);
    }
}
