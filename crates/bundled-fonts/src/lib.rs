//! The typeface that ships inside the program.
//!
//! Book text is set in Noto Serif, embedded in the binary, so that a book
//! looks the same on every machine and the reader does not depend on
//! which fonts happen to be installed (or on a way to find them, which
//! differs per platform). The four faces are trimmed to Latin, Greek
//! (with polytonic) and Cyrillic, about 700 KB together.
//!
//! [`BundledFonts`] is a [`FontLocator`] that answers only for the
//! generic `serif` family. Everything else - the interface's sans-serif,
//! monospace, and characters Noto Serif does not have - is left to the
//! next locator of a [`cogitata_fonts::Chain`], normally the system's fonts.
//!
//! The fonts are © The Noto Project Authors, under the SIL Open Font
//! License 1.1 (`fonts/OFL.txt`); see `fonts/README.md` for how the files
//! were made.

use cogitata_fonts::{EmbeddedFont, FontLocator, FontQuery, FontSource};

/// The licence of the embedded fonts, for "about" screens and packaging.
pub const LICENSE: &str = include_str!("../fonts/OFL.txt");

/// The generic family name the bundled typeface stands for.
const FAMILY: &str = "serif";

macro_rules! face {
    ($file:literal) => {
        EmbeddedFont { name: $file, data: include_bytes!(concat!("../fonts/", $file)) }
    };
}

const REGULAR: EmbeddedFont = face!("NotoSerif-Regular.ttf");
const ITALIC: EmbeddedFont = face!("NotoSerif-Italic.ttf");
const BOLD: EmbeddedFont = face!("NotoSerif-Bold.ttf");
const BOLD_ITALIC: EmbeddedFont = face!("NotoSerif-BoldItalic.ttf");

/// Provides the embedded serif typeface.
#[derive(Debug, Clone, Copy, Default)]
pub struct BundledFonts;

impl FontLocator for BundledFonts {
    fn locate(&self, query: &FontQuery<'_>) -> Option<FontSource> {
        // A query for a particular character comes when the typeface
        // lacks it: another font has to supply that one.
        if query.family != FAMILY || query.covering.is_some() {
            return None;
        }
        Some(FontSource::Embedded(match (query.bold, query.italic) {
            (false, false) => REGULAR,
            (false, true) => ITALIC,
            (true, false) => BOLD,
            (true, true) => BOLD_ITALIC,
        }))
    }
}

#[cfg(test)]
mod tests {
    use cogitata_fonts::{Family, FontKey, FontMetrics, FontNames, FontSet, GlyphSource};

    use super::*;

    fn query(family: &str, bold: bool, italic: bool, covering: Option<char>) -> FontQuery<'_> {
        FontQuery { family, bold, italic, covering }
    }

    #[test]
    fn answers_for_serif_only() {
        let faces: Vec<_> = [(false, false), (false, true), (true, false), (true, true)]
            .into_iter()
            .map(|(bold, italic)| BundledFonts.locate(&query("serif", bold, italic, None)).unwrap())
            .collect();
        assert!(faces.iter().all(|face| matches!(face, FontSource::Embedded(_))));
        assert!(faces.iter().enumerate().all(|(i, face)| faces[i + 1..].iter().all(|other| other != face)));
        assert!(BundledFonts.locate(&query("sans-serif", false, false, None)).is_none());
        assert!(BundledFonts.locate(&query("monospace", false, false, None)).is_none());
        assert!(BundledFonts.locate(&query("serif", false, false, Some('字'))).is_none());
        assert!(LICENSE.contains("SIL OPEN FONT LICENSE"));
    }

    #[test]
    fn the_faces_load_and_cover_latin_greek_and_cyrillic() {
        // No other locator: whatever is measured comes from the bundle.
        let fonts = FontSet::new(BundledFonts, FontNames::default());
        for (bold, italic) in [(false, false), (false, true), (true, false), (true, true)] {
            let key = FontKey { family: Family::Serif, bold, italic };
            for ch in "AaÀéßЯяёЇαωἀ—«»№".chars() {
                assert!(fonts.advance(key, 20.0, ch) > 0.0, "{ch:?} bold={bold} italic={italic}");
                assert!(fonts.glyph(key, 20.0, ch, 0).is_some(), "{ch:?} has no outline");
            }
        }
        // Bold really is another face.
        let regular = FontKey::regular(Family::Serif);
        let bold = FontKey { bold: true, ..regular };
        assert!(fonts.text_width(bold, 20.0, "Bold text") > fonts.text_width(regular, 20.0, "Bold text"));
    }
}
