use std::ops::Range;

use crate::locator::Locator;
use crate::{Chapter, Result, Target};

/// Descriptive information about a book.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metadata {
    pub title: String,
    pub authors: Vec<String>,
    pub language: Option<String>,
    /// Publisher-assigned unique identifier (ISBN, UUID...), if any.
    pub identifier: Option<String>,
}

/// One entry of the table of contents; entries nest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    /// What the book calls it. Empty where the book has no name for it (a
    /// list made of its pages, notes without a heading): a reader then
    /// names it in its own words, by what the chapter it leads to is
    /// ([`BookSource::chapter_kind`]).
    pub title: String,
    pub target: Target,
    pub children: Vec<TocEntry>,
}

impl TocEntry {
    /// Depth-first walk over `entries`, calling `visit(depth, entry)`.
    pub fn walk<'a>(entries: &'a [TocEntry], visit: &mut dyn FnMut(usize, &'a TocEntry)) {
        fn go<'a>(entries: &'a [TocEntry], depth: usize, visit: &mut dyn FnMut(usize, &'a TocEntry)) {
            for entry in entries {
                visit(depth, entry);
                go(&entry.children, depth + 1, visit);
            }
        }
        go(entries, 0, visit);
    }
}

/// What a chapter is: enough for a reader to name one that the book's
/// contents list without a title.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ChapterKind {
    /// A part of the text like any other.
    #[default]
    Section,
    /// These pages of the book as it was printed, counted from 0.
    Pages(Range<usize>),
    /// The notes of the book, gathered in a part of their own.
    Notes,
}

/// The port every book format backend implements.
///
/// The contract is deliberately *lazy*: opening a book reads only its
/// metadata and structure; chapter content and resources are produced on
/// demand and owned by the caller, so the backend never has to keep a whole
/// book in memory.
///
/// The trait is object-safe: the reader works with `Box<dyn BookSource>` and
/// needs no knowledge of the concrete format.
pub trait BookSource {
    fn metadata(&self) -> &Metadata;

    /// Table of contents; may be empty.
    fn toc(&self) -> &[TocEntry];

    /// Number of chapters in reading order.
    fn chapter_count(&self) -> usize;

    /// Parse and return chapter `index` (`0..chapter_count()`).
    fn chapter(&self, index: usize) -> Result<Chapter>;

    /// Relative weight of a chapter (typically its stored size), used only
    /// to estimate reading progress without loading every chapter.
    fn chapter_weight(&self, index: usize) -> u64;

    /// Raw bytes of a resource referenced from content, e.g. the `src` of an
    /// [`crate::ImageRef`].
    fn resource(&self, path: &str) -> Result<Vec<u8>>;

    /// The width and height in pixels of an image resource, if the book
    /// knows them without producing the image. Laying out a chapter needs
    /// the size of every picture in it but the pictures themselves only
    /// for the page in view; a backend for which [`BookSource::resource`]
    /// is costly should answer here. The default is `None`: the size is
    /// then read from the image's own header.
    fn image_size(&self, path: &str) -> Option<(u32, u32)> {
        let _ = path;
        None
    }

    /// An image resource made at exactly this size, by a backend that
    /// draws its pictures rather than stores them (pages of a PDF). The
    /// default is `None`: the stored image is scaled by the reader.
    fn image_scaled(&self, path: &str, width: u32, height: u32) -> Option<Vec<u8>> {
        let _ = (path, width, height);
        None
    }

    /// The picture the book has for its cover, as the bytes of an image
    /// file (JPEG, PNG...), if it names one that is there. It is read when
    /// asked for, not kept. The default is `None`: a reader may then show
    /// the first page instead.
    fn cover(&self) -> Option<Vec<u8>> {
        None
    }

    /// What chapter `index` is. The default is a section like any other.
    fn chapter_kind(&self, index: usize) -> ChapterKind {
        let _ = index;
        ChapterKind::Section
    }

    /// The book as fixed pages, if that is what it is (a PDF shown as
    /// printed). A reader can then show the pages themselves - zoomed,
    /// scrolled, side by side - instead of laying out the content.
    fn pages(&self) -> Option<&dyn PageSource> {
        None
    }
}

/// A piece of text on a fixed page: a rectangle in points, from the
/// page's top-left corner, and what is written in it.
#[derive(Debug, Clone, PartialEq)]
pub struct PageRun {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub text: String,
    /// How far from `x` each character of `text` starts, in points.
    /// May be empty: the characters are then taken to be equally wide.
    pub offsets: Vec<f32>,
}

/// Where a link on a fixed page leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageAim {
    /// Another page of the book, counted from 0.
    Page(usize),
    /// An address outside the book.
    Url(String),
}

/// A clickable rectangle on a fixed page, in points from its top-left
/// corner.
#[derive(Debug, Clone, PartialEq)]
pub struct PageLink {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub aim: PageAim,
}

/// A book of fixed pages that can be drawn at any size.
pub trait PageSource {
    fn page_count(&self) -> usize;

    /// Width and height of a page (counted from 0), in points.
    fn page_size(&self, page: usize) -> Option<(f32, f32)>;

    /// The page drawn at exactly `width` x `height` pixels: three bytes
    /// (red, green, blue) per pixel, row by row. `None` if it could not
    /// be drawn.
    fn draw_page(&self, page: usize, width: u32, height: u32) -> Option<Vec<u8>>;

    /// The text of a page, piece by piece in reading order, each with
    /// the place it has on the page. Empty where a page has no text
    /// (a scan that was never read by a machine) or the book cannot say.
    fn page_text(&self, page: usize) -> Vec<PageRun> {
        let _ = page;
        Vec::new()
    }

    /// The places on a page that lead somewhere when clicked.
    fn page_links(&self, page: usize) -> Vec<PageLink> {
        let _ = page;
        Vec::new()
    }

    /// The reading position that stands for a page, and back.
    fn locator(&self, page: usize) -> Locator;
    fn page_at(&self, locator: &Locator) -> usize;
}
