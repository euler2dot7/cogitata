use std::rc::Rc;

use crate::{Family, FontBackend, FontKey, FontMetrics, GlyphBitmap, GlyphSource, VMetrics};

/// Fonts with one family standing in for another: a book's serif text
/// set in a sans-serif typeface, say. A decorator: whoever measures or
/// draws with it need not know.
pub struct Recast {
    fonts: Rc<dyn FontBackend>,
    from: Family,
    to: Family,
}

impl std::fmt::Debug for Recast {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recast").field("from", &self.from).field("to", &self.to).finish_non_exhaustive()
    }
}

impl Recast {
    pub fn new(fonts: Rc<dyn FontBackend>, from: Family, to: Family) -> Self {
        Self { fonts, from, to }
    }

    fn key(&self, font: FontKey) -> FontKey {
        let family = if font.family == self.from { self.to } else { font.family };
        FontKey { family, ..font }
    }
}

impl FontMetrics for Recast {
    fn v_metrics(&self, font: FontKey, px: f32) -> VMetrics {
        self.fonts.v_metrics(self.key(font), px)
    }

    fn advance(&self, font: FontKey, px: f32, ch: char) -> f32 {
        self.fonts.advance(self.key(font), px, ch)
    }

    fn kerning(&self, font: FontKey, px: f32, left: char, right: char) -> f32 {
        self.fonts.kerning(self.key(font), px, left, right)
    }

    fn text_width(&self, font: FontKey, px: f32, text: &str) -> f32 {
        self.fonts.text_width(self.key(font), px, text)
    }
}

impl GlyphSource for Recast {
    fn glyph(&self, font: FontKey, px: f32, ch: char, subpixel: u8) -> Option<Rc<GlyphBitmap>> {
        self.fonts.glyph(self.key(font), px, ch, subpixel)
    }
}
