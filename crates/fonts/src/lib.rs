//! Fonts: finding them, measuring text and rasterising glyphs.
//!
//! The crate exposes two narrow traits, split by who needs what:
//!
//! * [`FontMetrics`] - sizes only. This is all the layout engine uses, so
//!   layout can be tested with a fake that needs no font files.
//! * [`GlyphSource`] - pixels. Used only by the renderer.
//!
//! [`FontSet`] implements both on top of `ab_glyph`, with per-character and
//! per-glyph caches and automatic fallback to other fonts for characters the
//! chosen font lacks. *Where* font files live is a third concern, hidden
//! behind [`FontLocator`]; [`Fontconfig`] is the standard Linux
//! implementation and [`CachedLocator`] wraps any locator with an on-disk
//! cache.

mod cache;
mod locate;
mod recast;
#[cfg(feature = "truetype")]
mod set;

use std::rc::Rc;

pub use cache::CachedLocator;
pub use locate::{Chain, EmbeddedFont, FontFile, FontLocator, FontQuery, FontSource, Fontconfig};
pub use recast::Recast;
#[cfg(feature = "truetype")]
pub use set::{FontNames, FontSet};

/// Generic family of a face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Serif,
    Sans,
    Mono,
}

/// Identifies one face of the reader's font configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontKey {
    pub family: Family,
    pub bold: bool,
    pub italic: bool,
}

impl FontKey {
    pub const fn regular(family: Family) -> Self {
        Self { family, bold: false, italic: false }
    }
}

/// Vertical metrics of a face at some size, in pixels. All values positive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VMetrics {
    /// Distance from the baseline up to the top of tall glyphs.
    pub ascent: f32,
    /// Distance from the baseline down to the bottom of hanging glyphs.
    pub descent: f32,
}

/// Text measurement. `px` is always the font size in pixels per em.
pub trait FontMetrics {
    fn v_metrics(&self, font: FontKey, px: f32) -> VMetrics;

    /// Horizontal advance of one character.
    fn advance(&self, font: FontKey, px: f32, ch: char) -> f32;

    /// Kerning adjustment between two adjacent characters (usually <= 0).
    fn kerning(&self, font: FontKey, px: f32, left: char, right: char) -> f32;

    /// Width of a string laid out on one line.
    fn text_width(&self, font: FontKey, px: f32, text: &str) -> f32 {
        let mut width = 0.0;
        let mut previous = None;
        for ch in text.chars() {
            if let Some(left) = previous {
                width += self.kerning(font, px, left, ch);
            }
            width += self.advance(font, px, ch);
            previous = Some(ch);
        }
        width
    }
}

/// Number of horizontal sub-pixel positions glyphs are rasterised at.
/// More steps give more even letter spacing at the cost of cache size.
pub const SUBPIXEL_STEPS: u8 = 4;

/// An 8-bit coverage mask of one glyph.
#[derive(Debug)]
pub struct GlyphBitmap {
    /// Offset of the bitmap's left edge from the pen position.
    pub left: i32,
    /// Offset of the bitmap's top edge from the baseline (negative = above).
    pub top: i32,
    pub width: u32,
    pub height: u32,
    /// `width * height` coverage values, row by row.
    pub coverage: Box<[u8]>,
}

/// Glyph rasterising.
pub trait GlyphSource {
    /// The glyph for `ch`, rasterised with the pen at a horizontal offset of
    /// `subpixel / SUBPIXEL_STEPS` pixels. `None` if there is nothing to
    /// draw (whitespace, or no font has the character).
    fn glyph(&self, font: FontKey, px: f32, ch: char, subpixel: u8) -> Option<Rc<GlyphBitmap>>;
}

/// Everything a renderer needs: metrics to position text, glyphs to draw it.
pub trait FontBackend: FontMetrics + GlyphSource {}

impl<T: FontMetrics + GlyphSource> FontBackend for T {}
