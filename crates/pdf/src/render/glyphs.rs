//! Glyphs drawn once and then copied.
//!
//! A page of text is a few thousand glyphs, but only a few dozen
//! different ones: the same letters, in the same fonts, at the same
//! sizes. Turning the outline of each into pixels every time is most of
//! the work of drawing such a page. The cache turns each glyph into
//! coverage once - for its size and shape on the page and for where it
//! falls within a pixel, to a quarter of one - and lays that down
//! wherever the glyph appears again, on this page and on the next.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::matrix::Matrix;

use super::outline::Outline;
use super::raster::{rasterize, Coverage, Path};

/// Positions within a pixel a glyph is drawn at, each way.
const STEPS: f64 = 4.0;
/// How finely the glyph's transform is told apart: sizes that differ
/// by less than this share of a unit draw alike.
const SHAPE_STEPS: f64 = 4096.0;
/// Glyphs larger than this many pixels (headings on a poster) are not
/// kept: they are few and would take much room.
const LARGEST: f64 = 256.0;
/// Nor is a glyph kept whose drawing would be longer than this many
/// pixels on a side, whatever its size says: an outline may reach many
/// ems beyond its square.
const LONGEST_SIDE: f64 = 4.0 * LARGEST;
/// A glyph further from the page's corner than this many pixels is not
/// placed by whole pixels: it is nowhere near the page.
const FARTHEST: f64 = 1e9;
/// Coverage kept at most, in bytes; past it the cache starts afresh.
const BUDGET: usize = 8 * 1024 * 1024;

/// What tells one drawing of a glyph from another: the outline (by its
/// address, which the entry keeps alive and so unique), the transform's
/// scale and slant, and where in a pixel the glyph's origin falls.
type Key = (usize, [i64; 4], u8, u8);

/// What the cache answers for a glyph: its coverage (`None` if it covers
/// nothing) and the pixel its origin falls in.
pub(crate) type Placed = (Option<Rc<Drawn>>, (i64, i64));

/// A glyph's coverage, and where it lies from the pixel its origin is in.
pub(crate) struct Drawn {
    pub coverage: Coverage,
    pub left: i64,
    pub top: i64,
}

struct Entry {
    /// Kept so that its address is not reused while the key stands.
    _outline: Rc<Outline>,
    drawn: Option<Rc<Drawn>>,
}

#[derive(Default)]
pub(crate) struct Glyphs {
    entries: RefCell<HashMap<Key, Entry>>,
    bytes: RefCell<usize>,
}

impl Glyphs {
    /// The glyph drawn by `m` (from its own units to pixels), as
    /// coverage, and the pixel to lay it down at. `None` where it is not
    /// for the cache (too large, or turned so that its pixels would not
    /// line up); `Some((None, ..))` where it covers nothing.
    pub fn get(&self, outline: &Rc<Outline>, m: &Matrix) -> Option<Placed> {
        let scale = m[0].abs().max(m[1].abs()).max(m[2].abs()).max(m[3].abs());
        // (A place that is not a number fails the last test too.)
        if !(scale > 0.0 && scale <= LARGEST) || !(m[4].abs() <= FARTHEST && m[5].abs() <= FARTHEST) {
            return None;
        }
        // The origin: a whole pixel, and a quarter-pixel step within it.
        let place = |at: f64| {
            let steps = (at * STEPS).round();
            let whole = (steps / STEPS).floor();
            (whole as i64, (steps - whole * STEPS) as u8)
        };
        let ((x, step_x), (y, step_y)) = (place(m[4]), place(m[5]));
        let shape = [m[0], m[1], m[2], m[3]].map(|value| (value * SHAPE_STEPS).round() as i64);
        let key = (Rc::as_ptr(outline) as usize, shape, step_x, step_y);
        if let Some(entry) = self.entries.borrow().get(&key) {
            return Some((entry.drawn.clone(), (x, y)));
        }

        let within = [m[0], m[1], m[2], m[3], f64::from(step_x) / STEPS, f64::from(step_y) / STEPS];
        // (Too long a drawing is not kept, nor made: the caller draws
        // the glyph as a path, of which only what is on the page counts.)
        let drawn = draw(outline, &within)?.map(Rc::new);
        let size = drawn.as_ref().map_or(0, |drawn| drawn.coverage.alpha.len());
        if *self.bytes.borrow() + size > BUDGET {
            self.entries.borrow_mut().clear();
            *self.bytes.borrow_mut() = 0;
        }
        *self.bytes.borrow_mut() += size;
        let entry = Entry { _outline: Rc::clone(outline), drawn: drawn.clone() };
        self.entries.borrow_mut().insert(key, entry);
        Some((drawn, (x, y)))
    }
}

/// The coverage of an outline placed by `m` near the origin: `None` if
/// that would be too large a drawing to keep, `Some(None)` if the
/// outline covers nothing.
fn draw(outline: &Outline, m: &Matrix) -> Option<Option<Drawn>> {
    let mut path = Path::default();
    outline.add_to(&mut path, m);
    let Some((min_x, min_y, max_x, max_y)) = path.bounds() else {
        return Some(None);
    };
    // (Bounds that are not numbers fail this test as well.)
    if !(f64::from(max_x - min_x) <= LONGEST_SIDE && f64::from(max_y - min_y) <= LONGEST_SIDE) {
        return None;
    }
    // Moved by whole pixels so that all of it is on the "page".
    let (left, top) = (min_x.floor() as i64, min_y.floor() as i64);
    let shifted = [m[0], m[1], m[2], m[3], m[4] - left as f64, m[5] - top as f64];
    let mut path = Path::default();
    outline.add_to(&mut path, &shifted);
    let width = (max_x.ceil() as i64 - left + 1).max(1) as usize;
    let height = (max_y.ceil() as i64 - top + 1).max(1) as usize;
    let Some(coverage) = rasterize(&path, width, height, false) else {
        return Some(None);
    };
    let (left, top) = (left + coverage.left as i64, top + coverage.top as i64);
    Some(Some(Drawn { coverage: Coverage { left: 0, top: 0, ..coverage }, left, top }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square glyph, one unit each way.
    fn square() -> Rc<Outline> {
        let mut outline = Outline::default();
        outline.move_to(0.0, 0.0);
        outline.line_to(1.0, 0.0);
        outline.line_to(1.0, 1.0);
        outline.line_to(0.0, 1.0);
        outline.close();
        Rc::new(outline)
    }

    #[test]
    fn a_glyph_is_drawn_once_for_each_place_in_a_pixel() {
        let glyphs = Glyphs::default();
        let glyph = square();
        // Ten pixels square, its origin at (20, 30) and at (51.02, 7).
        let (drawn, at) = glyphs.get(&glyph, &[10.0, 0.0, 0.0, 10.0, 20.0, 30.0]).unwrap();
        let drawn = drawn.unwrap();
        assert_eq!(at, (20, 30));
        assert_eq!((drawn.left, drawn.top, drawn.coverage.width, drawn.coverage.height), (0, 0, 10, 10));
        assert!(drawn.coverage.alpha.iter().all(|&alpha| alpha == 255));
        let (again, at) = glyphs.get(&glyph, &[10.0, 0.0, 0.0, 10.0, 51.02, 7.0]).unwrap();
        assert_eq!(at, (51, 7));
        assert!(Rc::ptr_eq(&drawn, &again.unwrap()), "the same quarter of a pixel: drawn once");
        assert_eq!(glyphs.entries.borrow().len(), 1);
        // Half a pixel along: drawn again, and spread over eleven columns.
        let (half, at) = glyphs.get(&glyph, &[10.0, 0.0, 0.0, 10.0, 20.5, 30.0]).unwrap();
        let half = half.unwrap();
        assert_eq!((at, half.coverage.width), ((20, 30), 11));
        assert_eq!((half.coverage.alpha[0], half.coverage.alpha[10]), (128, 128));
        assert_eq!(glyphs.entries.borrow().len(), 2);
        // Upside down, as page coordinates are: above its origin.
        let (flipped, _) = glyphs.get(&glyph, &[10.0, 0.0, 0.0, -10.0, 0.0, 0.0]).unwrap();
        assert_eq!(flipped.unwrap().top, -10);
        // Too large to keep.
        assert!(glyphs.get(&glyph, &[1000.0, 0.0, 0.0, 1000.0, 0.0, 0.0]).is_none());
    }

    #[test]
    fn a_glyph_far_larger_than_its_size_says_is_not_for_the_cache() {
        // A font may draw a glyph many ems wide (its units smaller than
        // it says, or its outline damaged): at a modest size of type it
        // would still be a picture of millions of pixels.
        let mut outline = Outline::default();
        outline.move_to(0.0, 0.0);
        outline.line_to(30_000.0, 0.0);
        outline.line_to(30_000.0, 30_000.0);
        outline.line_to(0.0, 30_000.0);
        outline.close();
        let glyphs = Glyphs::default();
        assert!(glyphs.get(&Rc::new(outline), &[12.0, 0.0, 0.0, 12.0, 20.0, 30.0]).is_none());
        assert_eq!(*glyphs.bytes.borrow(), 0);
        // Nor is one whose place on the page cannot be counted in pixels.
        assert!(glyphs.get(&square(), &[10.0, 0.0, 0.0, 10.0, 2e19, 0.0]).is_none());
        assert!(glyphs.get(&square(), &[10.0, 0.0, 0.0, 10.0, 0.0, -2e19]).is_none());
        // One a few ems wide is.
        let mut wide = Outline::default();
        wide.move_to(0.0, 0.0);
        wide.line_to(3.0, 0.0);
        wide.line_to(3.0, 1.0);
        wide.close();
        assert!(glyphs.get(&Rc::new(wide), &[100.0, 0.0, 0.0, 100.0, 0.0, 0.0]).is_some());
    }
}
