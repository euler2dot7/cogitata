//! Drawing PDF pages: this crate's own renderer.
//!
//! * `raster.rs` - filling outlines with smooth edges; clips; the canvas.
//! * `page.rs` - runs a page's drawing program and draws what it says.
//! * `picture.rs`, `ccitt.rs` - pictures and the fax encoding of scans.
//! * `face.rs`, `outline.rs` - which glyph a character code draws, and
//!   its shape; the font formats are read by `truetype.rs`, `cff.rs`
//!   and `type1.rs`.

mod ccitt;
mod cff;
mod face;
mod glyphs;
mod outline;
mod page;
mod picture;
mod raster;
mod truetype;
mod type1;

pub use face::{FontRequest, SubstituteFonts};
pub use picture::{JpegDecoder, Pixels};

use crate::book::PdfBook;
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
        };
        painter.paint(&job.content, &job.resources, base);
        painter.annotations(job.page, base);
        Some(painter.canvas.into_ppm())
    }
}
