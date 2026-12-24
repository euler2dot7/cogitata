//! JB2: the black-and-white layer of a page.
//!
//! A scanned page of print is mostly the same letter shapes over and
//! over. JB2 stores each shape once - as a small bitmap, coded pixel by
//! pixel with the ZP coder, or as the differences from a similar shape
//! already known - and then only says where each goes. Shapes can also
//! come from a dictionary that several pages share.
//!
//! Bitmaps here have their first row at the bottom, as the format
//! counts rows.

use std::rc::Rc;

use crate::zp::{Context, Decoder};

/// Numbers are coded within these bounds.
const BIG_POSITIVE: i32 = 262_142;
const BIG_NEGATIVE: i32 = -262_143;
/// Refuse images and shapes beyond these sizes (memory guards).
const MAX_SIDE: i32 = 32_000;
const MAX_SHAPES: usize = 1 << 20;
/// No shape is placed further from the page's corner than this, many
/// times the size of any page. Each place is told from the last one, so
/// that damaged data could step on until the numbers overflow.
const MAX_DISTANCE: i32 = 1 << 24;

/// A small black-and-white picture: one byte per pixel, 1 is black.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Bitmap {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

impl Bitmap {
    fn new(width: i32, height: i32) -> Option<Self> {
        let fits = (0..=MAX_SIDE).contains(&width) && (0..=MAX_SIDE).contains(&height);
        fits.then(|| Self { width, height, pixels: vec![0; width as usize * height as usize] })
    }

    /// The pixel at a column and row; white outside the bitmap.
    #[inline]
    fn get(&self, x: i32, y: i32) -> usize {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return 0;
        }
        usize::from(self.pixels[(y * self.width + x) as usize])
    }

    /// The box around the black pixels: left, bottom, right, top.
    fn ink(&self) -> [i32; 4] {
        let (mut left, mut bottom, mut right, mut top) = (self.width, self.height, -1, -1);
        for y in 0..self.height {
            let row = &self.pixels[(y * self.width) as usize..((y + 1) * self.width) as usize];
            if let Some(first) = row.iter().position(|&pixel| pixel != 0) {
                let last = row.iter().rposition(|&pixel| pixel != 0).unwrap_or(first);
                left = left.min(first as i32);
                right = right.max(last as i32);
                bottom = bottom.min(y);
                top = y;
            }
        }
        // A shape with no ink has a box of no size (the format counts
        // on exactly this: such a shape takes no room in a line).
        if right < 0 {
            return [0, 0, -1, -1];
        }
        [left, bottom, right, top]
    }
}

/// A shape of the library, with the box around its ink.
#[derive(Debug, Clone)]
struct Shape {
    bitmap: Rc<Bitmap>,
    ink: [i32; 4],
}

/// Shapes shared between pages: a decoded `Djbz` chunk.
#[derive(Debug, Clone, Default)]
pub(crate) struct Dictionary {
    shapes: Vec<Shape>,
}

/// A shape placed on the page: which bitmap, and where its left and
/// bottom edges are.
#[derive(Debug, Clone)]
pub(crate) struct Placed {
    pub bitmap: Rc<Bitmap>,
    pub left: i32,
    pub bottom: i32,
}

/// The black-and-white layer of a page: a decoded `Sjbz` chunk.
#[derive(Debug, Clone, Default)]
pub(crate) struct Mask {
    pub width: i32,
    pub height: i32,
    pub placed: Vec<Placed>,
}

impl Mask {
    /// The whole layer as one picture, first row at the top: one byte
    /// per pixel, 1 is black.
    pub fn pixels(&self) -> Vec<u8> {
        let (width, height) = (self.width.max(0) as usize, self.height.max(0) as usize);
        let mut page = vec![0u8; width * height];
        for placed in &self.placed {
            let bitmap = &placed.bitmap;
            for row in 0..bitmap.height {
                let y = placed.bottom + row;
                if y < 0 || y >= self.height {
                    continue;
                }
                let from = placed.left.max(0);
                let to = (placed.left + bitmap.width).min(self.width);
                if from >= to {
                    continue;
                }
                let source = &bitmap.pixels[(row * bitmap.width + from - placed.left) as usize..]
                    [..(to - from) as usize];
                let line = (height - 1 - y as usize) * width;
                for (pixel, &ink) in page[line + from as usize..line + to as usize].iter_mut().zip(source) {
                    *pixel |= ink;
                }
            }
        }
        page
    }
}

/// The contexts of a number: a tree that grows as numbers are read,
/// each node the context of one decision.
#[derive(Default, Clone, Copy)]
struct Node {
    context: Context,
    left: u32,
    right: u32,
}

struct Codec<'a> {
    zp: Decoder<'a>,
    /// All number trees share one store of nodes; 0 means "no node".
    nodes: Vec<Node>,
    // The roots of the trees, one per kind of number.
    record_type: u32,
    match_index: u32,
    abs_loc_x: u32,
    abs_loc_y: u32,
    abs_size_x: u32,
    abs_size_y: u32,
    image_size: u32,
    inherited_shapes: u32,
    rel_loc_x_current: u32,
    rel_loc_x_last: u32,
    rel_loc_y_current: u32,
    rel_loc_y_last: u32,
    rel_size_dx: u32,
    rel_size_dy: u32,
    comment_length: u32,
    comment_byte: u32,
    // Contexts of single decisions.
    offset_type: Context,
    refinement: Context,
    direct: Vec<Context>,
    cross: Vec<Context>,
    // Where the last shapes were placed: positions are coded relative
    // to them.
    image_width: i32,
    image_height: i32,
    last_left: i32,
    last_right: i32,
    last_bottom: i32,
    last_row_left: i32,
    last_row_bottom: i32,
    recent_bottoms: [i32; 3],
    recent_at: usize,
    started: bool,
    library: Vec<Shape>,
}

impl<'a> Codec<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            zp: Decoder::new(data),
            nodes: vec![Node::default()],
            record_type: 0,
            match_index: 0,
            abs_loc_x: 0,
            abs_loc_y: 0,
            abs_size_x: 0,
            abs_size_y: 0,
            image_size: 0,
            inherited_shapes: 0,
            rel_loc_x_current: 0,
            rel_loc_x_last: 0,
            rel_loc_y_current: 0,
            rel_loc_y_last: 0,
            rel_size_dx: 0,
            rel_size_dy: 0,
            comment_length: 0,
            comment_byte: 0,
            offset_type: 0,
            refinement: 0,
            direct: vec![0; 1024],
            cross: vec![0; 2048],
            image_width: 0,
            image_height: 0,
            last_left: 0,
            last_right: 0,
            last_bottom: 0,
            last_row_left: 0,
            last_row_bottom: 0,
            recent_bottoms: [0; 3],
            recent_at: 0,
            started: false,
            library: Vec::new(),
        }
    }

    /// Forget what was learnt about numbers (the file asks for this
    /// from time to time, to bound the memory the trees take).
    fn reset_numbers(&mut self) {
        self.nodes.truncate(1);
        for root in [
            &mut self.record_type,
            &mut self.match_index,
            &mut self.abs_loc_x,
            &mut self.abs_loc_y,
            &mut self.abs_size_x,
            &mut self.abs_size_y,
            &mut self.image_size,
            &mut self.inherited_shapes,
            &mut self.rel_loc_x_current,
            &mut self.rel_loc_x_last,
            &mut self.rel_loc_y_current,
            &mut self.rel_loc_y_last,
            &mut self.rel_size_dx,
            &mut self.rel_size_dy,
            &mut self.comment_length,
            &mut self.comment_byte,
        ] {
            *root = 0;
        }
    }

    /// Read a number between `low` and `high`: its sign, then its size
    /// by doubling, then its value by halving - each decision in the
    /// node of the tree that the decisions before lead to.
    fn number(&mut self, mut low: i32, mut high: i32, root: fn(&mut Self) -> &mut u32) -> Option<i32> {
        let (mut negative, mut cutoff, mut phase, mut range) = (false, 0i32, 1, u32::MAX);
        // Where the current node's number is kept: in a root, or in
        // the left or right link of a node.
        let mut at: Option<(u32, bool)> = None;
        while range != 1 {
            let slot = match at {
                None => *root(self),
                Some((node, right)) if right => self.nodes[node as usize].right,
                Some((node, _)) => self.nodes[node as usize].left,
            };
            let node = if slot == 0 {
                if self.nodes.len() > 4_000_000 {
                    return None;
                }
                self.nodes.push(Node::default());
                let new = (self.nodes.len() - 1) as u32;
                match at {
                    None => *root(self) = new,
                    Some((node, true)) => self.nodes[node as usize].right = new,
                    Some((node, false)) => self.nodes[node as usize].left = new,
                }
                new
            } else {
                slot
            };
            // A decision the bounds already settle is not in the data.
            let decision = if low >= cutoff {
                true
            } else if high >= cutoff {
                self.zp.decode(&mut self.nodes[node as usize].context)
            } else {
                false
            };
            at = Some((node, decision));
            match phase {
                1 => {
                    negative = !decision;
                    if negative {
                        (low, high) = (-high - 1, -low - 1);
                    }
                    phase = 2;
                    cutoff = 1;
                }
                2 => {
                    if decision {
                        cutoff = 2 * cutoff + 1;
                    } else {
                        phase = 3;
                        range = ((cutoff + 1) / 2) as u32;
                        if range == 1 {
                            cutoff = 0;
                        } else {
                            cutoff -= (range / 2) as i32;
                        }
                    }
                }
                _ => {
                    range /= 2;
                    if range != 1 {
                        if decision {
                            cutoff += (range / 2) as i32;
                        } else {
                            cutoff -= (range / 2) as i32;
                        }
                    } else if !decision {
                        cutoff -= 1;
                    }
                }
            }
            if self.zp.exhausted() {
                return None;
            }
        }
        Some(if negative { -cutoff - 1 } else { cutoff })
    }

    /// A shape coded pixel by pixel: each pixel in the context of ten
    /// pixels already known, above it and to its left.
    fn bitmap_directly(&mut self, width: i32, height: i32) -> Option<Bitmap> {
        let mut bitmap = Bitmap::new(width, height)?;
        let (w, h) = (width as usize, height as usize);
        // The shape with white around it - two pixels at each side and
        // two rows above - so that neighbours need no looking for.
        let padded = w + 4;
        let mut work = vec![0u8; padded * (h + 2)];
        for y in (0..h).rev() {
            let (row, above) = work[y * padded..].split_at_mut(padded);
            let (up1, up2) = (&above[..padded], &above[padded..2 * padded]);
            for x in 0..w {
                let context = usize::from(up2[x + 1]) << 9
                    | usize::from(up2[x + 2]) << 8
                    | usize::from(up2[x + 3]) << 7
                    | usize::from(up1[x]) << 6
                    | usize::from(up1[x + 1]) << 5
                    | usize::from(up1[x + 2]) << 4
                    | usize::from(up1[x + 3]) << 3
                    | usize::from(up1[x + 4]) << 2
                    | usize::from(row[x]) << 1
                    | usize::from(row[x + 1]);
                row[x + 2] = u8::from(self.zp.decode(&mut self.direct[context]));
            }
            bitmap.pixels[y * w..(y + 1) * w].copy_from_slice(&row[2..2 + w]);
            if self.zp.exhausted() {
                return None;
            }
        }
        Some(bitmap)
    }

    /// A shape coded as a variation on a shape of the library: each
    /// pixel in the context of its known neighbours and of the pixels
    /// around the same place in the other shape, the two laid centre
    /// on centre.
    fn bitmap_by_refinement(&mut self, width: i32, height: i32, like: &Shape) -> Option<Bitmap> {
        let mut bitmap = Bitmap::new(width, height)?;
        let (w, h) = (width as usize, height as usize);
        let other = &*like.bitmap;
        let [left, bottom, right, top] = like.ink;
        let dx = (width / 2 - width + 1) - ((right - left + 1) / 2 - right);
        let dy = (height / 2 - height + 1) - ((top - bottom + 1) / 2 - top);
        // The other shape, moved to where it is compared, with a pixel
        // of margin all round; and the new shape with white beside and
        // above it.
        let padded = w + 2;
        let mut aligned = vec![0u8; padded * (h + 2)];
        for y in 0..h + 2 {
            for x in 0..padded {
                aligned[y * padded + x] = other.get(x as i32 - 1 + dx, y as i32 - 1 + dy) as u8;
            }
        }
        let mut work = vec![0u8; padded * (h + 1)];
        for y in (0..h).rev() {
            let (row, above) = work[y * padded..].split_at_mut(padded);
            let above = &above[..padded];
            let (below, level, over) =
                (&aligned[y * padded..], &aligned[(y + 1) * padded..], &aligned[(y + 2) * padded..]);
            for x in 0..w {
                let context = usize::from(above[x]) << 10
                    | usize::from(above[x + 1]) << 9
                    | usize::from(above[x + 2]) << 8
                    | usize::from(row[x]) << 7
                    | usize::from(over[x + 1]) << 6
                    | usize::from(level[x]) << 5
                    | usize::from(level[x + 1]) << 4
                    | usize::from(level[x + 2]) << 3
                    | usize::from(below[x]) << 2
                    | usize::from(below[x + 1]) << 1
                    | usize::from(below[x + 2]);
                row[x + 1] = u8::from(self.zp.decode(&mut self.cross[context]));
            }
            bitmap.pixels[y * w..(y + 1) * w].copy_from_slice(&row[1..1 + w]);
            if self.zp.exhausted() {
                return None;
            }
        }
        Some(bitmap)
    }

    /// Where a shape of `width` x `height` goes: on the line in hand,
    /// after the shape before it, or at the start of a new line.
    fn relative_location(&mut self, width: i32, height: i32) -> Option<(i32, i32)> {
        let new_line = self.zp.decode(&mut self.offset_type);
        let (left, bottom);
        if new_line {
            let dx = self.number(BIG_NEGATIVE, BIG_POSITIVE, |c| &mut c.rel_loc_x_last)?;
            let dy = self.number(BIG_NEGATIVE, BIG_POSITIVE, |c| &mut c.rel_loc_y_last)?;
            left = self.last_row_left + dx;
            let top = self.last_row_bottom + dy;
            bottom = top - height + 1;
            self.last_row_left = left;
            self.last_row_bottom = bottom;
            self.recent_bottoms = [bottom; 3];
            self.recent_at = 0;
            self.last_bottom = bottom;
        } else {
            let dx = self.number(BIG_NEGATIVE, BIG_POSITIVE, |c| &mut c.rel_loc_x_current)?;
            let dy = self.number(BIG_NEGATIVE, BIG_POSITIVE, |c| &mut c.rel_loc_y_current)?;
            left = self.last_right + dx;
            bottom = self.last_bottom + dy;
            // The line's level is taken as the middle one of the last
            // three bottoms: a comma or a "g" does not drag it along.
            self.recent_at = (self.recent_at + 1) % 3;
            self.recent_bottoms[self.recent_at] = bottom;
            let mut sorted = self.recent_bottoms;
            sorted.sort_unstable();
            self.last_bottom = sorted[1];
        }
        if left.abs().max(bottom.abs()) > MAX_DISTANCE {
            return None;
        }
        self.last_left = left;
        self.last_right = left + width - 1;
        Some((left - 1, bottom - 1))
    }

    fn add(&mut self, bitmap: Bitmap) -> Option<Shape> {
        if self.library.len() >= MAX_SHAPES {
            return None;
        }
        let shape = Shape { ink: bitmap.ink(), bitmap: Rc::new(bitmap) };
        self.library.push(shape.clone());
        Some(shape)
    }

    /// Read records until the end of the data. `inherited`: the shapes
    /// of a shared dictionary; `place`: called for every shape that
    /// goes on the page.
    fn run(&mut self, inherited: Option<&Dictionary>, mut place: impl FnMut(Placed)) -> Option<()> {
        loop {
            let record = self.number(0, 11, |c| &mut c.record_type)?;
            match record {
                // The start: the image's size.
                0 => {
                    self.image_width = self.number(0, BIG_POSITIVE, |c| &mut c.image_size)?;
                    self.image_height = self.number(0, BIG_POSITIVE, |c| &mut c.image_size)?;
                    let _later_refinement = self.zp.decode(&mut self.refinement);
                    self.last_left = 1 + self.image_width;
                    self.last_row_bottom = self.image_height;
                    self.last_row_left = 0;
                    self.last_right = 0;
                    self.recent_bottoms = [self.last_row_bottom; 3];
                    self.recent_at = 0;
                    self.last_bottom = self.last_row_bottom;
                    self.started = true;
                }
                // A new shape, coded outright: for the library and the
                // page (1), the library only (2), the page only (3).
                1..=3 => {
                    let width = self.number(0, BIG_POSITIVE, |c| &mut c.abs_size_x)?;
                    let height = self.number(0, BIG_POSITIVE, |c| &mut c.abs_size_y)?;
                    let bitmap = self.bitmap_directly(width, height)?;
                    let shape = if record == 3 {
                        Shape { ink: [0; 4], bitmap: Rc::new(bitmap) }
                    } else {
                        self.add(bitmap)?
                    };
                    if record != 2 {
                        let (left, bottom) = self.relative_location(width, height)?;
                        place(Placed { bitmap: shape.bitmap, left, bottom });
                    }
                }
                // A new shape, coded as a variation on a known one.
                4..=6 => {
                    let like = self.known_shape()?;
                    // Its size is given as the difference from the size of
                    // the other shape's ink (not of its bitmap).
                    let [ink_left, ink_bottom, ink_right, ink_top] = like.ink;
                    let wider = self.number(BIG_NEGATIVE, BIG_POSITIVE, |c| &mut c.rel_size_dx)?;
                    let taller = self.number(BIG_NEGATIVE, BIG_POSITIVE, |c| &mut c.rel_size_dy)?;
                    let (width, height) =
                        (ink_right - ink_left + 1 + wider, ink_top - ink_bottom + 1 + taller);
                    let bitmap = self.bitmap_by_refinement(width, height, &like)?;
                    let shape = if record == 6 {
                        Shape { ink: [0; 4], bitmap: Rc::new(bitmap) }
                    } else {
                        self.add(bitmap)?
                    };
                    if record != 5 {
                        let (left, bottom) = self.relative_location(width, height)?;
                        place(Placed { bitmap: shape.bitmap, left, bottom });
                    }
                }
                // A known shape again: placed by the box of its ink.
                7 => {
                    let shape = self.known_shape()?;
                    let [ink_left, ink_bottom, ink_right, ink_top] = shape.ink;
                    let (left, bottom) =
                        self.relative_location(ink_right - ink_left + 1, ink_top - ink_bottom + 1)?;
                    place(Placed {
                        bitmap: shape.bitmap,
                        left: left - ink_left,
                        bottom: bottom - ink_bottom,
                    });
                }
                // Something that is not a letter (a drawing, a smudge):
                // coded outright and placed by its corner.
                8 => {
                    let width = self.number(0, BIG_POSITIVE, |c| &mut c.abs_size_x)?;
                    let height = self.number(0, BIG_POSITIVE, |c| &mut c.abs_size_y)?;
                    let bitmap = self.bitmap_directly(width, height)?;
                    let left = self.number(1, self.image_width.max(1), |c| &mut c.abs_loc_x)?;
                    let top = self.number(1, self.image_height.max(1), |c| &mut c.abs_loc_y)?;
                    place(Placed { bitmap: Rc::new(bitmap), left: left - 1, bottom: top - height });
                }
                // Before the start: how many shapes come from the
                // shared dictionary. After it: forget the numbers.
                9 => {
                    if self.started {
                        self.reset_numbers();
                    } else {
                        let count = self.number(0, BIG_POSITIVE, |c| &mut c.inherited_shapes)? as usize;
                        let shapes = inherited.map(|dictionary| &dictionary.shapes[..]).unwrap_or(&[]);
                        self.library.extend(shapes.iter().take(count).cloned());
                        if self.library.len() < count {
                            return None;
                        }
                    }
                }
                // A comment: read and dropped.
                10 => {
                    let length = self.number(0, BIG_POSITIVE, |c| &mut c.comment_length)?;
                    for _ in 0..length {
                        self.number(0, 255, |c| &mut c.comment_byte)?;
                    }
                }
                _ => return Some(()),
            }
        }
    }

    /// The shape of the library that the next number names.
    fn known_shape(&mut self) -> Option<Shape> {
        let last = i32::try_from(self.library.len()).ok()?.checked_sub(1).filter(|&last| last >= 0)?;
        let index = self.number(0, last, |c| &mut c.match_index)?;
        self.library.get(index as usize).cloned()
    }
}

impl Dictionary {
    /// Decode a `Djbz` chunk. Damaged data gives the shapes read before
    /// the damage.
    pub fn decode(data: &[u8]) -> Self {
        let mut codec = Codec::new(data);
        codec.run(None, |_| {});
        Self { shapes: codec.library }
    }
}

impl Mask {
    /// Decode an `Sjbz` chunk, with the dictionary the page includes,
    /// if any. Damaged data gives what was placed before the damage.
    pub fn decode(data: &[u8], dictionary: Option<&Dictionary>) -> Self {
        let mut codec = Codec::new(data);
        let mut placed = Vec::new();
        codec.run(dictionary, |shape| placed.push(shape));
        Self {
            width: codec.image_width.clamp(0, MAX_SIDE),
            height: codec.image_height.clamp(0, MAX_SIDE),
            placed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bitmap(rows: &[&str]) -> Bitmap {
        // Written top row first; stored bottom row first.
        let width = rows[0].len() as i32;
        let pixels = rows.iter().rev().flat_map(|row| row.bytes().map(|b| u8::from(b == b'#'))).collect();
        Bitmap { width, height: rows.len() as i32, pixels }
    }

    #[test]
    fn bitmaps_know_their_ink() {
        let shape = bitmap(&["....", ".##.", ".#..", "...."]);
        assert_eq!(shape.ink(), [1, 1, 2, 2]);
        assert_eq!(
            (shape.get(1, 1), shape.get(2, 1), shape.get(2, 2), shape.get(-1, 0), shape.get(0, 9)),
            (1, 0, 1, 0, 0)
        );
        assert_eq!(bitmap(&["...", "..."]).ink(), [0, 0, -1, -1]);
        assert!(Bitmap::new(-1, 5).is_none() && Bitmap::new(40_000, 5).is_none());
    }

    #[test]
    fn shapes_are_laid_on_the_page_from_the_bottom_up() {
        let shape = Rc::new(bitmap(&["#.", "##"]));
        let mask = Mask {
            width: 4,
            height: 3,
            placed: vec![
                Placed { bitmap: Rc::clone(&shape), left: 0, bottom: 0 },
                // Partly off the page: clipped.
                Placed { bitmap: shape, left: 3, bottom: 2 },
            ],
        };
        assert_eq!(mask.pixels(), [0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0, 0]);
    }

    #[test]
    fn damaged_data_gives_nothing_rather_than_a_crash() {
        for data in [&[][..], &[0x00; 40], &[0xff; 40], &[0x5a, 0x12, 0x9c, 0x44, 0x01, 0x77, 0x30]] {
            let mask = Mask::decode(data, None);
            assert!(mask.placed.len() < 1000);
            assert!(Dictionary::decode(data).shapes.len() < 1000);
        }
    }

    #[test]
    fn shapes_that_step_off_without_end_stop_at_a_distance() {
        // A page of 100 x 50 with a shape of 4 x 4 at a corner, and 9000
        // more, each as far as can be from the one before: to the right,
        // to the left, up, down. (Start, how many bytes of ones, end.)
        let pages: [(&[u8], usize, &[u8]); 4] = [
            (
                &[
                    0x81, 0x6a, 0xb5, 0xd0, 0xe7, 0x27, 0xaf, 0xc2, 0x30, 0x70, 0x42, 0x00, 0x00, 0x00, 0x79,
                    0xb4, 0x5f,
                ],
                48,
                &[0xfd, 0x3a, 0xe7, 0xff, 0xff],
            ),
            (
                &[
                    0x81, 0x6a, 0xb5, 0xd0, 0xe7, 0x27, 0xaf, 0xc2, 0x30, 0x74, 0xdf, 0xc0, 0x00, 0x00, 0x79,
                    0xb4, 0x5f,
                ],
                48,
                &[0xfd, 0x3a, 0xe7, 0xff, 0xff],
            ),
            (
                &[
                    0x81, 0x6a, 0xb5, 0xd0, 0xe7, 0x27, 0xaf, 0xc2, 0x30, 0x7e, 0x1b, 0x40, 0x00, 0x00, 0x2f,
                    0x4d, 0x23,
                ],
                43,
                &[0xf7, 0xa3, 0x9f, 0xff, 0xff],
            ),
            (
                &[
                    0x81, 0x6a, 0xb5, 0xd0, 0xe7, 0x27, 0xaf, 0xc2, 0x30, 0x80, 0xfd, 0xd8, 0x00, 0x00, 0xc0,
                    0x21, 0xaf,
                ],
                42,
                &[0xf9, 0x92, 0x8f, 0xff, 0xff],
            ),
        ];
        for (start, ones, end) in pages {
            let data = [start, &vec![0xff; ones], end].concat();
            let mask = Mask::decode(&data, None);
            // What came before the damage is kept.
            assert_eq!((mask.width, mask.height), (100, 50));
            assert_eq!((mask.placed[0].left, mask.placed[0].bottom), (9, 36));
            assert!((50..100).contains(&mask.placed.len()), "{}", mask.placed.len());
            assert_eq!(mask.pixels().iter().filter(|&&ink| ink != 0).count(), 16);
        }
    }
}
