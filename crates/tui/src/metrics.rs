//! The "font" of a terminal: every character is as wide as its cells and
//! every line is one row high.
//!
//! This is what lets the layout engine set a book for a terminal without
//! knowing that it does: it is told that the font is one unit in size,
//! and one unit is one cell.

use std::rc::Rc;

use cogitata_fonts::{FontKey, FontMetrics, GlyphBitmap, GlyphSource, VMetrics};

use crate::width::cell_width;

/// Measures text in cells. The size asked for is ignored: a terminal has
/// one size of letter.
#[derive(Debug, Clone, Copy, Default)]
pub struct CellMetrics;

impl FontMetrics for CellMetrics {
    fn v_metrics(&self, _: FontKey, _: f32) -> VMetrics {
        VMetrics { ascent: 1.0, descent: 0.0 }
    }

    fn advance(&self, _: FontKey, _: f32, ch: char) -> f32 {
        cell_width(ch) as f32
    }

    fn kerning(&self, _: FontKey, _: f32, _: char, _: char) -> f32 {
        0.0
    }
}

/// A terminal draws its own letters: there are no glyphs to hand out.
impl GlyphSource for CellMetrics {
    fn glyph(&self, _: FontKey, _: f32, _: char, _: u8) -> Option<Rc<GlyphBitmap>> {
        None
    }
}
