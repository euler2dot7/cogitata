//! Opening a book: which format a file is, and what each format borrows.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use cogitata_djvu::DjvuBook;
use cogitata_epub::EpubBook;
use cogitata_fb2::Fb2Book;
use cogitata_fonts::{FontLocator, FontQuery, FontSource};
use cogitata_model::{
    Align, Block, BookSource, Chapter, ChapterKind, Metadata, PageSource, Result, TocEntry,
};
use cogitata_pdf::{FontRequest, JpegDecoder, Native, PdfBook, PdfPages, Pixels, SubstituteFonts};

use crate::fonts::DeviceFonts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Epub,
    Fb2,
    Pdf,
    Djvu,
}

/// The formats: what each is called, whether its pages are pictures
/// (shown as printed), and whether it can be read as text laid out anew
/// instead. The app has this table from here (`wire.rs`).
pub const FORMATS: [(Format, &str, bool, bool); 4] = [
    (Format::Epub, "EPUB", false, false),
    (Format::Fb2, "FB2", false, false),
    (Format::Pdf, "PDF", true, true),
    (Format::Djvu, "DjVu", true, false),
];

/// The endings of a file's name that say it is a book, and of which
/// format. The app lists the files of a folder by this table.
pub const ENDINGS: [(&str, Format); 7] = [
    (".fb2", Format::Fb2),
    (".fb2.zip", Format::Fb2),
    (".fbz", Format::Fb2),
    (".djvu", Format::Djvu),
    (".djv", Format::Djvu),
    (".pdf", Format::Pdf),
    (".epub", Format::Epub),
];

/// The format a file's name says it has. Android hands a book over as a
/// descriptor without a name, so the name comes beside it. What says
/// nothing is taken for an EPUB, and opening it says if it is not.
pub fn format_of(name: &str) -> Format {
    let name = name.to_lowercase();
    ENDINGS.iter().find(|(ending, _)| name.ends_with(ending)).map_or(Format::Epub, |&(_, format)| format)
}

/// What a book that does not name itself goes by: its file's name,
/// tidied.
pub fn title_of(name: &str) -> String {
    let stem =
        Path::new(name).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    stem.replace(['_', '-'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Open the book in a file whose name (as the reader knows it) is `name`.
/// `as_text`: a PDF is read as text laid out anew, not as its pages.
pub fn open(path: &Path, name: &str, password: &str, as_text: bool) -> Result<Box<dyn BookSource>> {
    Ok(match format_of(name) {
        Format::Djvu => Box::new(DjvuBook::open(path)?),
        Format::Pdf if as_text => Box::new(PdfBook::open_with(path, password, false)?),
        Format::Pdf => {
            let book = PdfBook::open_with(path, password, true)?;
            Box::new(PdfPages::new(book, renderer()))
        }
        Format::Fb2 => Box::new(Fb2Book::open(path)?),
        Format::Epub => Box::new(EpubBook::open(path)?),
    })
}

/// A book whose text is set as the reader wants it: with the right edge
/// straight, as the book asks, or `ragged`. Only the alignment changes,
/// so places in the text mean the same either way.
pub struct Set {
    inner: Box<dyn BookSource>,
    ragged: Rc<Cell<bool>>,
}

impl std::fmt::Debug for Set {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Set").field("ragged", &self.ragged.get()).finish_non_exhaustive()
    }
}

impl Set {
    /// `ragged` is shared with whoever changes it while the book is read.
    pub fn new(inner: Box<dyn BookSource>, ragged: Rc<Cell<bool>>) -> Self {
        Self { inner, ragged }
    }
}

impl BookSource for Set {
    fn metadata(&self) -> &Metadata {
        self.inner.metadata()
    }

    fn toc(&self) -> &[TocEntry] {
        self.inner.toc()
    }

    fn chapter_count(&self) -> usize {
        self.inner.chapter_count()
    }

    fn chapter(&self, index: usize) -> Result<Chapter> {
        let mut chapter = self.inner.chapter(index)?;
        if self.ragged.get() {
            for block in &mut chapter.blocks {
                if let Block::Paragraph(paragraph) = block {
                    if paragraph.style.align == Align::Justify {
                        paragraph.style.align = Align::Left;
                    }
                }
            }
        }
        Ok(chapter)
    }

    fn chapter_weight(&self, index: usize) -> u64 {
        self.inner.chapter_weight(index)
    }

    fn resource(&self, path: &str) -> Result<Vec<u8>> {
        self.inner.resource(path)
    }

    fn image_size(&self, path: &str) -> Option<(u32, u32)> {
        self.inner.image_size(path)
    }

    fn image_scaled(&self, path: &str, width: u32, height: u32) -> Option<Vec<u8>> {
        self.inner.image_scaled(path, width, height)
    }

    fn chapter_kind(&self, index: usize) -> ChapterKind {
        self.inner.chapter_kind(index)
    }

    fn cover(&self) -> Option<Vec<u8>> {
        self.inner.cover()
    }

    fn pages(&self) -> Option<&dyn PageSource> {
        self.inner.pages()
    }
}

/// Decodes photographs with the decoder the reader has for books.
#[derive(Debug, Clone, Copy)]
struct Jpeg;

impl JpegDecoder for Jpeg {
    fn decode(&self, jpeg: &[u8]) -> Option<Pixels> {
        let (width, height, channels, data) = cogitata_render::decode_jpeg(jpeg)?;
        Some(Pixels { width, height, channels, data })
    }

    fn decode_at_least(&self, jpeg: &[u8], width: u32, height: u32) -> Option<Pixels> {
        let (width, height, channels, data) = cogitata_render::decode_jpeg_at_least(jpeg, width, height)?;
        Some(Pixels { width, height, channels, data })
    }
}

/// A family with a weight and a slant.
type FontKind = (String, bool, bool);

/// Fonts of the device to stand in for those a PDF names but does not
/// carry. Each is read once.
#[derive(Debug)]
struct Lent {
    fonts: DeviceFonts,
    read: RefCell<HashMap<FontKind, Option<Rc<[u8]>>>>,
}

impl SubstituteFonts for Lent {
    fn font(&self, wanted: &FontRequest<'_>) -> Option<Rc<[u8]>> {
        // "ABCDEF+Helvetica-Bold" or "TimesNewRoman,Italic": the name
        // itself says the kind (the device's fonts answer to these
        // names), and else what the file says of the font.
        let name = wanted.name.split_once('+').map_or(wanted.name, |(_, name)| name);
        let family = match (wanted.monospace, wanted.serif) {
            _ if ["times", "arial", "helvetica", "courier"]
                .iter()
                .any(|known| name.to_lowercase().starts_with(known)) =>
            {
                name
            }
            (true, _) => "monospace",
            (_, true) => "serif",
            _ => "sans-serif",
        };
        let key = (family.to_lowercase(), wanted.bold, wanted.italic);
        if let Some(known) = self.read.borrow().get(&key) {
            return known.clone();
        }
        let query = FontQuery { family, bold: wanted.bold, italic: wanted.italic, covering: None };
        let data: Option<Rc<[u8]>> = match self.fonts.locate(&query) {
            Some(FontSource::File(file)) => std::fs::read(&file.path).ok().map(Rc::from),
            Some(FontSource::Embedded(font)) => Some(Rc::from(font.data)),
            None => None,
        };
        self.read.borrow_mut().insert(key, data.clone());
        data
    }
}

/// The page renderer of PDF, with what it needs lent to it.
fn renderer() -> Native {
    let fonts = Lent { fonts: DeviceFonts::system(), read: RefCell::default() };
    Native::new().with_jpeg(Box::new(Jpeg)).with_fonts(Box::new(fonts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_says_the_format_and_gives_a_title() {
        assert_eq!(format_of("War and Peace.FB2.ZIP"), Format::Fb2);
        assert_eq!(
            (format_of("a.djvu"), format_of("b.PDF"), format_of("c.fbz")),
            (Format::Djvu, Format::Pdf, Format::Fb2)
        );
        assert_eq!(
            (format_of("d.epub"), format_of("document"), format_of("")),
            (Format::Epub, Format::Epub, Format::Epub)
        );
        assert_eq!(title_of("Hume_David-An_Enquiry.epub"), "Hume David An Enquiry");
        assert_eq!(title_of("___.pdf"), "");
    }
}
