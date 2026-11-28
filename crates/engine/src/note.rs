//! Notes, read where the reference to them is.
//!
//! A reference in the text ("12", "[3]", "*") leads to a note somewhere
//! else in the book. Following it means leaving the page; here the note
//! is taken out of its chapter instead, to be shown beside the text it
//! belongs to. Like the way back from a note (see `marker`), this is
//! decided on the book model, so it is the same for every format.

use cogitata_layout::Page;
use cogitata_model::{Block, Chapter, Inline, Position};

use crate::marker;

/// A note is rarely longer than this many blocks; one that seems to be
/// is cut there, rather than the rest of a chapter shown as a note.
const MOST_BLOCKS: usize = 40;

/// Whether the text of a link is that of a reference to a note: short,
/// as the markers of notes are.
pub(crate) fn is_reference(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && text.chars().count() <= marker::MARKER_MAX_CHARS
}

/// The note at the anchor `id`, as a chapter of its own: the blocks from
/// the one the anchor is in (or the next, if nothing follows the anchor
/// in its own) up to where the next note begins. Its links are the
/// chapter's. `None` if the chapter has no such anchor, or no text there.
pub(crate) fn extract(chapter: &Chapter, id: &str) -> Option<Chapter> {
    let first = chapter.blocks.iter().enumerate().find_map(|(index, block)| {
        let Block::Paragraph(paragraph) = block else {
            return None;
        };
        let at = paragraph
            .inlines
            .iter()
            .position(|item| matches!(item, Inline::Anchor(name) if &**name == id))?;
        // An anchor at the end of a block marks what comes after it.
        let text_follows = paragraph.inlines[at..].iter().any(is_content);
        Some(if text_follows { index } else { index + 1 })
    })?;
    // A note with a marker ends where the next marked one begins; one
    // without, at the next anchor that begins a block. (An anchor may
    // also stand at the end of the block before the one it marks.)
    let marked = marker::find(chapter, id).is_some();
    let begins_marked = |block: &Block| match block {
        Block::Paragraph(paragraph) => paragraph
            .inlines
            .iter()
            .find_map(|item| match item {
                Inline::Text(run) if !run.text.trim().is_empty() => Some(is_reference(&run.text)),
                _ => None,
            })
            .unwrap_or(false),
        Block::Rule => false,
    };
    let anchor_before_text = |block: &Block| match block {
        Block::Paragraph(paragraph) => {
            paragraph.inlines.iter().find(|item| is_content(item) || is_anchor(item)).is_some_and(is_anchor)
        }
        Block::Rule => false,
    };
    let anchor_at_end = |block: &Block| match block {
        Block::Paragraph(paragraph) => paragraph
            .inlines
            .iter()
            .rev()
            .find(|item| is_content(item) || is_anchor(item))
            .is_some_and(is_anchor),
        Block::Rule => false,
    };
    let rest = chapter.blocks.get(first + 1..).unwrap_or_default();
    let mut more = 0;
    for (index, block) in rest.iter().enumerate().take(MOST_BLOCKS - 1) {
        let before = &chapter.blocks[first + index];
        let named = anchor_before_text(block) || (anchor_at_end(before) && has_content(before));
        if named && (!marked || begins_marked(block)) {
            break;
        }
        more = index + 1;
    }
    let mut blocks = chapter.blocks.get(first..first + 1 + more)?.to_vec();
    // A rule or an empty line at the end is what stood between notes.
    while blocks.last().is_some_and(|block| !has_content(block)) {
        blocks.pop();
    }
    for block in &mut blocks {
        if let Block::Paragraph(paragraph) = block {
            // It is read as one piece, wherever its chapter broke pages.
            paragraph.style.break_before = false;
        }
    }
    (!blocks.is_empty()).then(|| Chapter { blocks, links: chapter.links.clone() })
}

fn is_anchor(item: &Inline) -> bool {
    matches!(item, Inline::Anchor(_))
}

/// Whether an inline is something to see: text that is not blank, or
/// anything that is neither text nor an anchor (a picture).
fn is_content(item: &Inline) -> bool {
    match item {
        Inline::Text(run) => !run.text.trim().is_empty(),
        Inline::Anchor(_) => false,
        _ => true,
    }
}

fn has_content(block: &Block) -> bool {
    match block {
        Block::Paragraph(paragraph) => paragraph.inlines.iter().any(is_content),
        Block::Rule => false,
    }
}

/// A piece of the book laid out by itself, as one column however long:
/// a note to be shown in a box or on a page of its own.
#[derive(Debug)]
pub struct Excerpt {
    pub(crate) chapter: Chapter,
    pub(crate) page: Page,
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// What is selected in it, as (where the drag began, where it is).
    pub(crate) selection: Option<(Position, Position)>,
}

impl Excerpt {
    /// The width it was laid out to, and how high that made it, in pixels.
    pub fn size(&self) -> (f32, f32) {
        (self.width, self.height)
    }

    /// The selected range in reading order, widened to whole words.
    pub fn selection(&self) -> Option<(Position, Position)> {
        let (a, b) = self.selection?;
        crate::session::whole_words(&self.chapter, a, b)
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection().map(|(start, end)| self.chapter.text_between(start, end))
    }

    pub fn clear_selection(&mut self) {
        self.selection = None;
    }
}

#[cfg(test)]
mod tests {
    use cogitata_model::{Paragraph, TextRun, TextStyle};

    use super::*;

    fn text(s: &str) -> Inline {
        Inline::Text(TextRun { text: s.into(), style: TextStyle::default(), link: None })
    }

    fn anchor(id: &str) -> Inline {
        Inline::Anchor(id.into())
    }

    fn paragraph(inlines: Vec<Inline>) -> Block {
        Block::Paragraph(Paragraph { style: Default::default(), inlines })
    }

    fn words(chapter: &Chapter) -> Vec<String> {
        let texts = |block: &Block| match block {
            Block::Paragraph(paragraph) => paragraph
                .inlines
                .iter()
                .filter_map(|item| match item {
                    Inline::Text(run) => Some(run.text.as_str()),
                    _ => None,
                })
                .collect::<String>(),
            Block::Rule => "---".into(),
        };
        chapter.blocks.iter().map(texts).collect()
    }

    #[test]
    fn a_note_runs_from_its_anchor_to_the_next_note() {
        let chapter = Chapter {
            blocks: vec![
                paragraph(vec![text("Notes")]),
                paragraph(vec![anchor("n1"), text("1"), text(" The first note.")]),
                // A paragraph of the same note, though it has a name.
                paragraph(vec![anchor("p7"), text("It goes on at some length here.")]),
                Block::Rule,
                paragraph(vec![anchor("n2"), text("2"), text(" The second.")]),
                // The anchor may sit at the end of the block before.
                paragraph(vec![text("filler"), anchor("n3")]),
                paragraph(vec![text("[3] "), text("The third, and last.")]),
            ],
            links: Vec::new(),
        };
        let note = |id| extract(&chapter, id).map(|note| words(&note));
        assert_eq!(note("n1").unwrap(), ["1 The first note.", "It goes on at some length here."]);
        assert_eq!(note("n2").unwrap(), ["2 The second.", "filler"]);
        assert_eq!(note("n3").unwrap(), ["[3] The third, and last."]);
        assert_eq!(note("missing"), None);
        // Without markers, any named block is the next note.
        let plain = Chapter {
            blocks: vec![
                paragraph(vec![anchor("a"), text("A note without a number.")]),
                paragraph(vec![text("Its second paragraph.")]),
                paragraph(vec![anchor("b"), text("Another note.")]),
                paragraph(vec![anchor("end")]),
            ],
            links: Vec::new(),
        };
        let note = |id| extract(&plain, id).map(|note| words(&note));
        assert_eq!(note("a").unwrap(), ["A note without a number.", "Its second paragraph."]);
        assert_eq!(note("b").unwrap(), ["Another note."]);
        assert_eq!(note("end"), None, "nothing there");
        assert!(
            is_reference(" [12] ")
                && is_reference("*")
                && !is_reference("see chapter 3")
                && !is_reference(" ")
        );
    }
}
