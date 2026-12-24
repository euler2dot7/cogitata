//! What books of fixed pages have in common, whatever their format: a
//! page is shown as one picture, named by its number, and a chapter is
//! a run of such pictures.

use std::ops::Range;

use crate::{Align, Block, BlockStyle, Chapter, ImageRef, Inline, Locator, Paragraph, Position};

/// Pages are said to be this many times their size in points, which is
/// more than any screen shows: a reader that lays them out as pictures
/// then scales each down to fit its view, and asks for it at that size.
const NOMINAL_SCALE: f32 = 8.0;
/// The width a page is drawn at when no size is asked for.
const DEFAULT_WIDTH: u32 = 1200;

/// The name a page's picture goes by, and its anchor: "page-12" for
/// the twelfth page (`page` counts from 0).
pub fn page_key(page: usize) -> String {
    format!("page-{}", page + 1)
}

/// The page (counted from 0) that a name made by [`page_key`] means,
/// if the book has `count` pages or more.
pub fn page_of_key(key: &str, count: usize) -> Option<usize> {
    let number: usize = key.strip_prefix("page-")?.parse().ok()?;
    number.checked_sub(1).filter(|&page| page < count)
}

/// A chapter that shows some pages: for each an anchor to land on and
/// its picture, each on a page of the reader to itself.
pub fn chapter_of_pages(pages: Range<usize>) -> Chapter {
    let block = |(position, page): (usize, usize)| {
        let name = page_key(page);
        let style = BlockStyle { align: Align::Center, break_before: position > 0, ..BlockStyle::default() };
        let inlines = vec![
            Inline::Anchor(name.as_str().into()),
            Inline::Image(ImageRef { src: name.into(), link: None }),
        ];
        Block::Paragraph(Paragraph { style, inlines })
    };
    Chapter { blocks: pages.enumerate().map(block).collect(), links: Vec::new() }
}

/// The size a page's picture is said to have, in pixels, from the
/// page's size in points.
pub fn nominal_size((width, height): (f32, f32)) -> (u32, u32) {
    ((width * NOMINAL_SCALE).round() as u32, (height * NOMINAL_SCALE).round() as u32)
}

/// The size to draw a page at when none is asked for, in pixels, from
/// the page's size in points.
pub fn default_size((width, height): (f32, f32)) -> (u32, u32) {
    (DEFAULT_WIDTH, (DEFAULT_WIDTH as f32 * height / width).round().max(1.0) as u32)
}

/// The chapter that holds a page, `chapters` being the pages of each, in
/// order; the last one for a page beyond them.
pub fn chapter_of_page(page: usize, chapters: &[Range<usize>]) -> usize {
    chapters.partition_point(|pages| pages.end <= page).min(chapters.len().saturating_sub(1))
}

/// The place in the book where a page begins: in a chapter made by
/// [`chapter_of_pages`], each page is a block.
pub fn locator_of_page(page: usize, chapters: &[Range<usize>]) -> Locator {
    let chapter = chapter_of_page(page, chapters);
    let first = chapters.get(chapter).map_or(0, |pages| pages.start);
    Locator {
        chapter,
        position: Position { block: page.saturating_sub(first) as u32, ..Position::default() },
    }
}

/// The page a place is on, in a book of `count` pages: the other way
/// round from [`locator_of_page`]. A place beyond its chapter is on the
/// chapter's last page, one beyond the book on the book's.
pub fn page_of_locator(locator: &Locator, chapters: &[Range<usize>], count: usize) -> usize {
    let last = count.saturating_sub(1);
    match chapters.get(locator.chapter) {
        Some(pages) => (pages.start + locator.position.block as usize).min(pages.end.saturating_sub(1)),
        None => last,
    }
    .min(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_have_names_and_chapters_show_them() {
        assert_eq!((page_key(0), page_key(11)), ("page-1".to_owned(), "page-12".to_owned()));
        assert_eq!((page_of_key("page-12", 20), page_of_key("page-12", 11)), (Some(11), None));
        assert_eq!((page_of_key("page-0", 5), page_of_key("cover", 5)), (None, None));
        let chapter = chapter_of_pages(3..5);
        let [Block::Paragraph(first), Block::Paragraph(second)] = &chapter.blocks[..] else { panic!() };
        assert!(matches!(&first.inlines[1], Inline::Image(image) if &*image.src == "page-4"));
        assert!(!first.style.break_before && second.style.break_before);
    }

    #[test]
    fn pages_have_places_in_chapters_and_back() {
        let chapters = [0..4, 4..10, 10..12];
        for page in 0..12 {
            assert_eq!(page_of_locator(&locator_of_page(page, &chapters), &chapters, 12), page);
        }
        let place = |chapter, block| Locator { chapter, position: Position { block, ..Position::default() } };
        assert_eq!(
            (locator_of_page(0, &chapters), locator_of_page(6, &chapters)),
            (place(0, 0), place(1, 2))
        );
        assert_eq!(chapter_of_page(99, &chapters), 2);
        // Places the book does not have.
        assert_eq!(page_of_locator(&place(0, 50), &chapters, 12), 3);
        assert_eq!(page_of_locator(&place(7, 0), &chapters, 12), 11);
        assert_eq!((locator_of_page(3, &[]), page_of_locator(&place(0, 0), &[], 0)), (place(0, 3), 0));
    }

    #[test]
    fn pages_have_sizes_in_pixels() {
        assert_eq!(
            (nominal_size((400.0, 600.0)), default_size((400.0, 600.0))),
            ((3200, 4800), (1200, 1800))
        );
        assert_eq!(default_size((9000.0, 1.0)), (1200, 1), "never nothing");
    }
}
