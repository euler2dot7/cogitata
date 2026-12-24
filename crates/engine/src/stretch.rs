//! Marks on the text of fixed pages.
//!
//! A fixed page is a picture; the text on it is numbered by characters,
//! in reading order. A highlight there is kept like any other - as a
//! range of positions in a chapter - and how the one becomes the other
//! is said here, once, for every front end that reads or makes them.

use cogitata_annotations::Annotation;
use cogitata_model::{Locator, PageSource, Position};

/// Positions in the text of a fixed page have this number for their
/// inline (0 and 1 are the page's anchor and its picture). It is in the
/// files of readers' highlights: it cannot be changed.
const PAGE_TEXT: u32 = 2;

/// A range of characters on a fixed page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stretch {
    pub page: usize,
    pub from: usize,
    pub to: usize,
}

impl Stretch {
    /// The part of a page that a highlight covers. `None` for a bookmark,
    /// and for a mark that was not made on the text of a fixed page.
    pub fn of(annotation: &Annotation, source: &dyn PageSource) -> Option<Self> {
        if annotation.is_bookmark() || annotation.start.inline != PAGE_TEXT {
            return None;
        }
        let page = source.page_at(&Locator { chapter: annotation.chapter, position: annotation.start });
        Some(Self { page, from: annotation.start.byte as usize, to: annotation.end.byte as usize })
    }

    /// The same as a chapter and a range of positions in it.
    pub(crate) fn range(&self, source: &dyn PageSource) -> (usize, Position, Position) {
        let at = source.locator(self.page);
        let position =
            |byte: usize| Position { block: at.position.block, inline: PAGE_TEXT, byte: byte as u32 };
        (at.chapter, position(self.from), position(self.to))
    }
}
