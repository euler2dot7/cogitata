//! Format-independent book model.
//!
//! This crate is the centre of the dependency graph: it has no dependencies
//! and knows nothing about EPUB, fonts, pixels or windows. Format backends
//! (EPUB today; FB2, MOBI... tomorrow) produce these types, and the layout
//! engine consumes them. Neither side knows about the other.
//!
//! * [`BookSource`] - the port a format backend implements.
//! * [`Chapter`] / [`Block`] / [`Inline`] - the content of one chapter as a
//!   flat list of styled paragraphs.
//! * [`Locator`] - a reading position that survives re-layout (font size or
//!   window size changes).

mod book;
mod content;
mod error;
mod locator;
pub mod pack;
pub mod paged;

pub use book::{BookSource, ChapterKind, Metadata, PageAim, PageLink, PageRun, PageSource, TocEntry};
pub use content::{
    Align, Baseline, Block, BlockStyle, Cell, CellPlacer, Chapter, FontFamily, ImageRef, Inline, LinkId,
    LinkTarget, Paragraph, TextRun, TextStyle,
};
pub use error::{BookError, Result};
pub use locator::{Locator, Position, Target};
