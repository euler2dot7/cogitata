//! Layout: turns a [`Chapter`] into pages of positioned items.
//!
//! Layout is a pure function of its inputs - content, page size, font size
//! and font metrics. Changing the font size is therefore just "run it again
//! with another number"; the reading position survives because it is kept
//! as a content [`Position`], not as a page number.
//!
//! The engine depends only on abstractions: [`FontMetrics`] for measuring
//! text, [`ImageSizes`] for image dimensions and [`Hyphenator`] for word
//! breaks. It never touches font
//! files, pixels or the book file, which is what makes it unit-testable
//! with a ten-line fake.
//!
//! To stay small in memory, laid-out text is not copied: a [`TextItem`]
//! refers back into the chapter by `(block, inline, byte range)`.
//!
//! Pipeline: `paragraph::shape` splits a paragraph into unbreakable *atoms*
//! and measures them, `paragraph::break_lines` groups atoms into lines, and
//! `paginate` stacks lines into pages.

mod hit;
mod paginate;
mod paragraph;
mod table;

use std::collections::HashMap;

use cogitata_fonts::{Family, FontKey, FontMetrics};
use cogitata_model::{Chapter, FontFamily, LinkId, Position, TextStyle};

/// Page geometry and typography for one layout run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutConfig {
    /// Width of the text area in pixels (page margins excluded).
    pub width: f32,
    /// Height of the text area in pixels.
    pub height: f32,
    /// Base font size in pixels; all model lengths in em scale with it.
    pub base_px: f32,
    /// Line height as a multiple of the font size.
    pub line_height: f32,
    /// Start a new page at the first line at or after this position.
    /// This is what scrolling by lines is made of: any line can be put at
    /// the top of a page, and the pages after it follow from there.
    pub break_at: Option<Position>,
}

/// Finds the places where a word may be broken with a hyphen.
///
/// Hyphenation is language knowledge, not layout knowledge, so the layout
/// engine only defines what it needs and leaves the rules to implementors.
pub trait Hyphenator {
    /// Append to `breaks` the byte offsets inside `word` (letters only, no
    /// punctuation) before which a hyphenated line break is acceptable, in
    /// ascending order.
    fn hyphenate(&self, word: &str, breaks: &mut Vec<usize>);
}

/// A [`Hyphenator`] that never breaks words.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoHyphenation;

impl Hyphenator for NoHyphenation {
    fn hyphenate(&self, _word: &str, _breaks: &mut Vec<usize>) {}
}

/// Natural pixel sizes of images, by the key in [`cogitata_model::ImageRef`].
pub trait ImageSizes {
    fn size(&self, src: &str) -> Option<(u32, u32)>;
}

/// An [`ImageSizes`] that knows no images; they are left out of the layout.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoImages;

impl ImageSizes for NoImages {
    fn size(&self, _src: &str) -> Option<(u32, u32)> {
        None
    }
}

/// An axis-aligned rectangle in page coordinates (origin: top-left of the
/// text area, y grows downwards).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// A piece of text on one line in one style. The characters are
/// `chapter.blocks[block].inlines[inline].text[start..end]`.
#[derive(Debug, Clone, PartialEq)]
pub struct TextItem {
    pub x: f32,
    pub baseline: f32,
    /// Top and height of the line the item sits on (for selections).
    pub top: f32,
    pub height: f32,
    /// Font size in pixels.
    pub px: f32,
    pub font: FontKey,
    pub block: u32,
    pub inline: u32,
    pub start: u32,
    pub end: u32,
    pub underline: bool,
    pub link: bool,
    /// Draw a hyphen after the text (line broken at a soft hyphen).
    pub hyphen: bool,
}

/// A placed image: `chapter.blocks[block].inlines[inline]`.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageItem {
    pub rect: Rect,
    pub block: u32,
    pub inline: u32,
}

/// A clickable region.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkArea {
    pub rect: Rect,
    pub link: LinkId,
}

/// One page of positioned content.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page {
    /// Content position of the first line on the page.
    pub start: Position,
    /// Where each line of the page starts, top to bottom.
    pub line_starts: Vec<Position>,
    /// The top of each of those lines, from the top of the page.
    pub line_tops: Vec<f32>,
    /// Where the last line ends: how much of the page is filled.
    pub height: f32,
    /// The space that would lie above the first line if the page did not
    /// begin there (the gap between two paragraphs; none within one).
    /// With [`Page::height`] it lets pages be laid end to end as one
    /// strip, every line as far from the one before as in a single page.
    pub gap_above: f32,
    pub texts: Vec<TextItem>,
    pub images: Vec<ImageItem>,
    pub rules: Vec<Rect>,
    pub links: Vec<LinkArea>,
    /// The cells of tables on the page: the text of a cell is found
    /// from a point in it, not from the nearest line of the page.
    pub cells: Vec<Rect>,
}

impl Page {
    /// The link under a point, if any.
    pub fn link_at(&self, x: f32, y: f32) -> Option<LinkId> {
        self.links.iter().find(|area| area.rect.contains(x, y)).map(|area| area.link)
    }
}

/// The result of laying out one chapter. Always has at least one page.
#[derive(Debug, Clone, Default)]
pub struct ChapterLayout {
    pub pages: Vec<Page>,
    anchors: HashMap<Box<str>, u32>,
}

impl ChapterLayout {
    /// Index of the page on which a named anchor falls.
    pub fn page_of_anchor(&self, id: &str) -> Option<usize> {
        self.anchors.get(id).map(|&page| page as usize)
    }

    /// Index of the page that shows the given content position.
    pub fn page_at(&self, position: Position) -> usize {
        self.pages.partition_point(|page| page.start <= position).saturating_sub(1)
    }
}

/// The font face used for a text style.
pub fn font_key(style: &TextStyle) -> FontKey {
    let family = match style.family {
        FontFamily::Serif => Family::Serif,
        FontFamily::Sans => Family::Sans,
        FontFamily::Mono => Family::Mono,
    };
    FontKey { family, bold: style.bold, italic: style.italic }
}

/// Lay out a whole chapter.
pub fn layout_chapter(
    chapter: &Chapter,
    config: &LayoutConfig,
    fonts: &dyn FontMetrics,
    images: &dyn ImageSizes,
    hyphenator: &dyn Hyphenator,
) -> ChapterLayout {
    paginate::run(chapter, config, fonts, images, hyphenator)
}

#[cfg(test)]
mod tests;
