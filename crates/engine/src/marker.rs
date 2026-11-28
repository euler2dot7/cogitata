//! Finding the marker of a note.
//!
//! When a link is followed to a footnote, the note's number (or asterisk,
//! or "[1]") becomes the way back. That is decided here, on the book
//! model, so it works the same for every format: no backend has to know
//! about it, and books that carry no back-links of their own get them.

use cogitata_model::{Block, Chapter, Inline, TextRun};

/// A note's marker is short: "12", "[3]", "*", "a)". Anything longer is
/// ordinary text (a heading, the note itself) and is left alone.
pub(crate) const MARKER_MAX_CHARS: usize = 6;

/// The marker of the note at the anchor `id`: the first text after the
/// anchor, if it is short enough to be one. Returns where the run is, as
/// (block, inline).
pub(crate) fn find(chapter: &Chapter, id: &str) -> Option<(usize, usize)> {
    let paragraphs = chapter.blocks.iter().enumerate().filter_map(|(index, block)| match block {
        Block::Paragraph(paragraph) => Some((index, paragraph)),
        Block::Rule => None,
    });
    let mut anchor_seen = false;
    for (block, paragraph) in paragraphs {
        for (inline, item) in paragraph.inlines.iter().enumerate() {
            match item {
                Inline::Anchor(name) if &**name == id => anchor_seen = true,
                // The first text after the anchor decides.
                Inline::Text(run) if anchor_seen => {
                    return is_marker(run).then_some((block, inline));
                }
                _ => {}
            }
        }
    }
    None
}

fn is_marker(run: &TextRun) -> bool {
    let text = run.text.trim();
    !text.is_empty() && text.chars().count() <= MARKER_MAX_CHARS
}

/// The run at (block, inline), if it is text.
pub(crate) fn run_mut(chapter: &mut Chapter, (block, inline): (usize, usize)) -> Option<&mut TextRun> {
    match chapter.blocks.get_mut(block)? {
        Block::Paragraph(paragraph) => match paragraph.inlines.get_mut(inline)? {
            Inline::Text(run) => Some(run),
            _ => None,
        },
        Block::Rule => None,
    }
}

#[cfg(test)]
mod tests {
    use cogitata_model::{Paragraph, TextStyle};

    use super::*;

    fn text(s: &str) -> Inline {
        Inline::Text(TextRun { text: s.into(), style: TextStyle::default(), link: None })
    }

    fn anchor(id: &str) -> Inline {
        Inline::Anchor(id.into())
    }

    #[test]
    fn the_first_short_text_after_the_anchor_is_the_marker() {
        let paragraph = |inlines| Block::Paragraph(Paragraph { style: Default::default(), inlines });
        let chapter = Chapter {
            blocks: vec![
                paragraph(vec![text("Notes"), anchor("n1"), text("1"), text(" The first note.")]),
                // The anchor may sit at the end of the block before the note.
                paragraph(vec![text("filler"), anchor("n2")]),
                Block::Rule,
                paragraph(vec![text(" [2] "), text("The second.")]),
                paragraph(vec![anchor("heading"), text("A long heading")]),
                paragraph(vec![anchor("last")]),
            ],
            links: Vec::new(),
        };
        assert_eq!(find(&chapter, "n1"), Some((0, 2)));
        assert_eq!(find(&chapter, "n2"), Some((3, 0)));
        assert_eq!(find(&chapter, "heading"), None, "not a marker: too long");
        assert_eq!(find(&chapter, "last"), None, "nothing follows");
        assert_eq!(find(&chapter, "missing"), None);
    }
}
