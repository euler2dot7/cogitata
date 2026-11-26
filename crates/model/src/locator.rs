/// A point inside one chapter's content.
///
/// Ordered lexicographically, so positions compare in reading order. It
/// addresses the *content*, not a page, which is what lets a reading
/// position survive a change of font size or window size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Position {
    /// Index into [`crate::Chapter::blocks`].
    pub block: u32,
    /// Index into [`crate::Paragraph::inlines`].
    pub inline: u32,
    /// Byte offset into the text of that inline.
    pub byte: u32,
}

/// A reading position within a whole book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Locator {
    /// Index of the chapter in reading order.
    pub chapter: usize,
    pub position: Position,
}

impl Locator {
    /// The very beginning of `chapter`.
    pub fn chapter_start(chapter: usize) -> Self {
        Self { chapter, position: Position::default() }
    }
}

/// Destination of an internal link or a table-of-contents entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Target {
    /// Index of the chapter in reading order.
    pub chapter: usize,
    /// Named anchor inside the chapter; `None` means its beginning.
    pub anchor: Option<String>,
}
