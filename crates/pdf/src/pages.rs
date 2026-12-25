//! A PDF shown as its pages.
//!
//! [`PdfPages`] presents every page as a picture and has a
//! [`PageRenderer`] draw it when the page comes into view, at the size
//! it is shown at. The renderer is this crate's own ([`crate::Native`]);
//! the trait keeps the book of pages apart from how they are drawn.
//!
//! The file's structure (page sizes, bookmarks, chapters) is read as
//! for the text view, so opening is as quick and the table of contents
//! is the same.

use cogitata_model::paged::{
    chapter_of_pages, default_size, locator_of_page, nominal_size, page_of_key, page_of_locator,
};
use cogitata_model::{
    BookError, BookSource, Chapter, ChapterKind, Locator, Metadata, PageLink, PageRun, PageSource, Result,
    TocEntry,
};

use crate::book::PdfBook;

/// Draws the pages of a PDF.
pub trait PageRenderer {
    /// The page of `book` (counted from 0) as an image file of exactly `width` x
    /// `height` pixels, in a format the reader can decode (PPM, PNG or
    /// JPEG). `None` if it could not be drawn.
    fn render(&self, book: &PdfBook, page: usize, width: u32, height: u32) -> Option<Vec<u8>>;
}

/// A PDF as a book of page images. See the module documentation.
#[derive(Debug)]
pub struct PdfPages<R> {
    book: PdfBook,
    renderer: R,
}

impl<R: PageRenderer> PdfPages<R> {
    pub fn new(book: PdfBook, renderer: R) -> Self {
        Self { book, renderer }
    }

    /// The page a picture's name means.
    fn page_of(&self, key: &str) -> Option<usize> {
        page_of_key(key, self.book.page_count())
    }
}

impl<R: PageRenderer> BookSource for PdfPages<R> {
    fn metadata(&self) -> &Metadata {
        self.book.metadata()
    }

    fn toc(&self) -> &[TocEntry] {
        self.book.toc()
    }

    fn chapter_count(&self) -> usize {
        self.book.chapter_count()
    }

    fn chapter(&self, index: usize) -> Result<Chapter> {
        let pages =
            self.book.chapter_pages(index).ok_or_else(|| BookError::NotFound(format!("chapter {index}")))?;
        Ok(chapter_of_pages(pages))
    }

    fn chapter_weight(&self, index: usize) -> u64 {
        self.book.chapter_weight(index)
    }

    fn chapter_kind(&self, index: usize) -> ChapterKind {
        self.book.chapter_kind(index)
    }

    fn image_size(&self, path: &str) -> Option<(u32, u32)> {
        Some(nominal_size(self.book.page_size(self.page_of(path)?)?))
    }

    fn image_scaled(&self, path: &str, width: u32, height: u32) -> Option<Vec<u8>> {
        self.renderer.render(&self.book, self.page_of(path)?, width, height)
    }

    fn pages(&self) -> Option<&dyn PageSource> {
        Some(self)
    }

    fn resource(&self, path: &str) -> Result<Vec<u8>> {
        let page = self.page_of(path).ok_or_else(|| BookError::NotFound(path.to_owned()))?;
        let (width, height) = default_size(self.book.page_size(page).unwrap_or((1.0, 1.0)));
        self.renderer
            .render(&self.book, page, width, height)
            .ok_or_else(|| BookError::Unsupported(format!("page {} could not be drawn", page + 1)))
    }
}

impl<R: PageRenderer> PageSource for PdfPages<R> {
    fn page_count(&self) -> usize {
        self.book.page_count()
    }

    fn page_size(&self, page: usize) -> Option<(f32, f32)> {
        self.book.page_size(page)
    }

    fn draw_page(&self, page: usize, width: u32, height: u32) -> Option<Vec<u8>> {
        let drawn = self.renderer.render(&self.book, page, width, height)?;
        // A PPM file: three lines of header, then the pixels.
        let header = drawn.iter().enumerate().filter(|(_, byte)| **byte == b'\n').nth(2)?.0 + 1;
        let pixels = drawn.get(header..)?;
        (drawn.starts_with(b"P6") && pixels.len() == width as usize * height as usize * 3)
            .then(|| pixels.to_vec())
    }

    fn page_text(&self, page: usize) -> Vec<PageRun> {
        self.book.page_runs(page)
    }

    fn page_links(&self, page: usize) -> Vec<PageLink> {
        self.book.page_links(page)
    }

    fn locator(&self, page: usize) -> Locator {
        locator_of_page(page, self.book.chapters())
    }

    fn page_at(&self, locator: &Locator) -> usize {
        page_of_locator(locator, self.book.chapters(), self.book.page_count())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use cogitata_model::{Block, Inline};

    use super::*;

    /// Records what it is asked for and answers with a label.
    #[derive(Default)]
    struct Recorder(RefCell<Vec<(usize, u32, u32)>>);

    impl PageRenderer for &Recorder {
        fn render(&self, _book: &PdfBook, page: usize, width: u32, height: u32) -> Option<Vec<u8>> {
            self.0.borrow_mut().push((page, width, height));
            (page != 1).then(|| format!("page {page}").into_bytes())
        }
    }

    #[test]
    fn pages_are_pictures_drawn_on_demand() {
        let texts = ["one", "two", "three"];
        let recorder = Recorder::default();
        let pages = PdfPages::new(
            PdfBook::from_bytes(crate::book::tests::pdf(&texts, &[("Second", 1)])).unwrap(),
            &recorder,
        );
        assert_eq!(
            (pages.chapter_count(), pages.toc().len(), pages.metadata().title.as_str()),
            (2, 1, "A Test Book")
        );
        // The second chapter holds pages 2 and 3: a picture each, the
        // second on a new page of the reader.
        let chapter = pages.chapter(1).unwrap();
        let shown: Vec<(String, bool)> = chapter
            .blocks
            .iter()
            .map(|block| {
                let Block::Paragraph(p) = block else { panic!() };
                let [Inline::Anchor(anchor), Inline::Image(image)] = &p.inlines[..] else { panic!() };
                assert_eq!(&**anchor, &*image.src);
                (image.src.to_string(), p.style.break_before)
            })
            .collect();
        assert_eq!(shown, [("page-2".to_owned(), false), ("page-3".to_owned(), true)]);
        // Sizes come from the file, pictures from the renderer - only
        // when asked for, at the size asked for.
        assert_eq!(pages.image_size("page-1"), Some((3200, 4800)), "400 x 600 points");
        assert!(recorder.0.borrow().is_empty(), "nothing is drawn for layout");
        assert_eq!(pages.image_scaled("page-3", 500, 750).as_deref(), Some(&b"page 2"[..]));
        assert_eq!(pages.resource("page-1").unwrap(), b"page 0");
        assert_eq!(*recorder.0.borrow(), [(2, 500, 750), (0, 1200, 1800)]);
        assert!(pages.resource("page-2").is_err(), "a page the renderer cannot draw");
        assert!(pages.resource("page-9").is_err() && pages.image_size("picture").is_none());
    }
}
