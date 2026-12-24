//! Drawing PDF pages: this crate's own renderer.
//!
//! * `raster.rs` - filling outlines with smooth edges; clips; the canvas.
//! * `page.rs` - runs a page's drawing program and draws what it says.
//! * `picture.rs` - pictures; `ccitt.rs` and `jbig2/` - the two ways
//!   scanned black-and-white pages are stored.
//! * `face.rs`, `outline.rs` - which glyph a character code draws, and
//!   its shape; the font formats are read by `truetype.rs`, `cff.rs`
//!   and `type1.rs`.

mod ccitt;
mod cff;
mod face;
mod glyphs;
mod jbig2;
mod outline;
mod page;
mod picture;
mod raster;
mod truetype;
mod type1;

pub use face::{FontRequest, SubstituteFonts};
pub use picture::{JpegDecoder, Pixels};

/// Decode a JBIG2 picture as a PDF stores it: the segments its pages
/// share (may be empty) and those of one page. Gives the width, the
/// height, and rows of pixels, one bit each, padded to whole bytes; a
/// set bit is black. This is for the `jbig2` example, which is how the
/// decoder is compared with others.
#[doc(hidden)]
pub fn decode_jbig2(globals: &[u8], page: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    jbig2::decode_plain(globals, page)
}

use crate::book::PdfBook;
use crate::content::Allowance;
use crate::pages::PageRenderer;

/// The renderer built into this crate. See the module documentation
/// for what it draws; what it needs from outside (a JPEG decoder, fonts
/// to stand in for those a file does not carry) is lent to it.
#[derive(Default)]
pub struct Native {
    faces: face::Faces,
    /// Glyphs drawn, kept from page to page.
    glyphs: glyphs::Glyphs,
    jpeg: Option<Box<dyn JpegDecoder>>,
}

impl std::fmt::Debug for Native {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Native").finish_non_exhaustive()
    }
}

impl Native {
    pub fn new() -> Self {
        Self::default()
    }

    /// Photographs are drawn with this decoder (without one, not at all).
    #[must_use]
    pub fn with_jpeg(mut self, decoder: Box<dyn JpegDecoder>) -> Self {
        self.jpeg = Some(decoder);
        self
    }

    /// Text in fonts the file does not contain is drawn with these.
    #[must_use]
    pub fn with_fonts(mut self, fonts: Box<dyn SubstituteFonts>) -> Self {
        self.faces.substitutes = Some(fonts);
        self
    }
}

impl PageRenderer for Native {
    fn render(&self, book: &PdfBook, page: usize, width: u32, height: u32) -> Option<Vec<u8>> {
        let job = book.page_job(page)?;
        let (width, height) = (width.clamp(1, 16_384) as usize, height.clamp(1, 16_384) as usize);
        // From the page's points (y upwards, the page perhaps turned)
        // to pixels (y downwards).
        let [left, bottom, right, top] = job.bounds.map(f64::from);
        let (across, down) = ((right - left).max(1.0), (top - bottom).max(1.0));
        let base = match job.quarter_turns % 4 {
            0 => {
                let (sx, sy) = (width as f64 / across, height as f64 / down);
                [sx, 0.0, 0.0, -sy, -left * sx, top * sy]
            }
            1 => {
                let (sx, sy) = (width as f64 / down, height as f64 / across);
                [0.0, sy, sx, 0.0, -bottom * sx, -left * sy]
            }
            2 => {
                let (sx, sy) = (width as f64 / across, height as f64 / down);
                [-sx, 0.0, 0.0, sy, right * sx, -bottom * sy]
            }
            _ => {
                let (sx, sy) = (width as f64 / down, height as f64 / across);
                [0.0, -sy, -sx, 0.0, top * sx, right * sy]
            }
        };
        let mut painter = page::Painter {
            file: job.file,
            fonts: job.fonts,
            faces: &self.faces,
            glyphs: &self.glyphs,
            jpeg: self.jpeg.as_deref(),
            canvas: raster::Canvas::new(width, height),
            nested: Allowance::default(),
        };
        painter.paint(&job.content, &job.resources, base);
        painter.annotations(job.page, base);
        Some(painter.canvas.into_ppm())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::tests::{build, stream};

    /// A page of 200 x 200 points with this content, drawn at a pixel
    /// to the point. Its font `F` has one glyph, code 1: a square half
    /// an em wide and high, standing on the baseline a twentieth of an
    /// em from the origin, with an advance of 0.6 em. `G` makes what is
    /// filled half transparent, `M` multiplies it onto what is there.
    fn drawn(content: &str) -> Vec<u8> {
        let font = type1::tests::sample(false);
        let objects: [Vec<u8>; 7] = [
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << \
              /Font << /F 5 0 R >> /ExtGState << /G << /ca 0.5 >> /M << /BM /Multiply >> >> >> >>"
                .to_vec(),
            stream("", content.as_bytes()),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Test /FirstChar 1 /Widths [600] \
              /FontDescriptor 6 0 R >>"
                .to_vec(),
            b"<< /Type /FontDescriptor /FontName /Test /Flags 4 /FontFile 7 0 R >>".to_vec(),
            stream("", &font),
        ];
        let objects: Vec<&[u8]> = objects.iter().map(Vec::as_slice).collect();
        let book = PdfBook::from_bytes(build(&objects)).unwrap();
        // (The picture comes with a few bytes of heading before it.)
        let picture = Native::new().render(&book, 0, 200, 200).unwrap();
        picture[picture.len() - 200 * 200 * 3..].to_vec()
    }

    /// How dark the page is at a pixel (its red; the pages are grey).
    fn at(page: &[u8], x: usize, y: usize) -> u8 {
        page[(y * 200 + x) * 3]
    }

    #[test]
    fn text_is_drawn_from_its_embedded_font() {
        // At 100 points the square is 50 pixels: from 15 to 65 across,
        // from 50 to 100 down.
        let page = drawn("BT /F 100 Tf 10 100 Td <01> Tj ET");
        assert_eq!((at(&page, 40, 75), at(&page, 40, 40), at(&page, 80, 75)), (0, 255, 255));
    }

    #[test]
    fn letters_that_overlap_do_not_darken_each_other() {
        // Two squares, the second moved back so that it lies over the
        // last 15 pixels of the first (50 to 65 across). Half
        // transparent, they are one grey: text is painted as a whole,
        // not letter upon letter.
        let page = drawn("/G gs BT /F 100 Tf 10 100 Td [<01> 250 <01>] TJ ET");
        let (first, both, second) = (at(&page, 30, 75), at(&page, 57, 75), at(&page, 80, 75));
        assert!((126..=129).contains(&first) && first == second, "{first} {second}");
        assert_eq!(both, first, "where they overlap");
        // The same for a blend that is not plain covering: grey
        // multiplied onto white once, not twice.
        let page = drawn("/M gs 0.5 g BT /F 100 Tf 10 100 Td [<01> 250 <01>] TJ ET");
        assert_eq!(at(&page, 57, 75), at(&page, 30, 75));
    }

    #[test]
    fn forms_that_draw_themselves_come_to_an_end() {
        let form = stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 200 200] /Resources << /XObject << /X 5 0 R >> >>",
            "0 0 20 20 re f /X Do /X Do /X Do /X Do /X Do /X Do /X Do /X Do".as_bytes(),
        );
        let book = PdfBook::from_bytes(build(&[
            b"<< /Type /Catalog /Pages 2 0 R >>",
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /XObject << /X 5 0 R >> >> >>",
            &stream("", b"/X Do 100 100 20 20 re f"),
            &form,
        ]))
        .unwrap();
        let picture = Native::new().render(&book, 0, 200, 200).unwrap();
        let page = &picture[picture.len() - 200 * 200 * 3..];
        // The form, and what the page draws after it.
        assert_eq!((at(page, 10, 190), at(page, 110, 90), at(page, 60, 60)), (0, 0, 255));
        assert!(book.page_runs(0).is_empty());
    }

    #[test]
    fn text_placed_absurdly_far_away_is_simply_not_on_the_page() {
        let far = "20000000000000000000";
        for far in [
            format!("{far} 0"),
            format!("0 {far}"),
            format!("-{far} 0"),
            format!("0 -{far}"),
            "2000000000000 2000000000000".to_owned(),
        ] {
            let page = drawn(&format!("BT /F 100 Tf 1 0 0 1 {far} Tm <01> Tj ET"));
            let dark: Vec<(usize, usize)> =
                (0..200 * 200).filter(|i| page[i * 3] != 255).map(|i| (i % 200, i / 200)).collect();
            assert!(
                dark.is_empty(),
                "{far}: {} dark, from {:?} to {:?}",
                dark.len(),
                dark.first(),
                dark.last()
            );
        }
    }
}
