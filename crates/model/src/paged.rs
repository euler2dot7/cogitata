//! What books of fixed pages have in common, whatever their format: a
//! page is shown as one picture, named by its number, and a chapter is
//! a run of such pictures.

use std::ops::Range;

use crate::{Align, Block, BlockStyle, Chapter, ImageRef, Inline, Paragraph};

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
}
