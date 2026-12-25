//! A book made fit for a grid of cells.

use cogitata_locale::say;
use cogitata_model::{
    Align, Baseline, Block, BookSource, Chapter, ChapterKind, Inline, Metadata, Result, TextStyle, TocEntry,
};

use crate::width::text_width;

/// Text this much larger than the body is a heading, and is set bold:
/// a terminal has no larger letters to show it with.
const HEADING_SIZE: f32 = 1.15;
/// Blank lines above or below a block, at most.
const MAX_BLANK_LINES: f32 = 2.0;
/// Cells of indent from either side, at most.
const MAX_SIDE_CELLS: f32 = 8.0;
/// The pixels books count in to the cell: sixteen to the em.
const CELL: u32 = 16;

/// What stands where a picture would be: "[image]".
pub fn picture_label() -> &'static str {
    say::PICTURE.text()
}

/// Wraps any book and hands out its chapters with their measures made
/// whole: one size of letter, margins and indents in whole cells and
/// rows, a one-line stand-in for every picture.
///
/// Only the styling changes. Blocks, runs and their text stay exactly
/// where they are, so reading positions, bookmarks and highlights mean
/// the same here as in a front end that shows the book in full.
pub struct Plain {
    inner: Box<dyn BookSource>,
}

impl std::fmt::Debug for Plain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plain").field("title", &self.inner.metadata().title).finish_non_exhaustive()
    }
}

impl Plain {
    pub fn new(inner: Box<dyn BookSource>) -> Self {
        Self { inner }
    }
}

impl BookSource for Plain {
    fn metadata(&self) -> &Metadata {
        self.inner.metadata()
    }

    fn toc(&self) -> &[TocEntry] {
        self.inner.toc()
    }

    fn chapter_count(&self) -> usize {
        self.inner.chapter_count()
    }

    fn chapter(&self, index: usize) -> Result<Chapter> {
        let mut chapter = self.inner.chapter(index)?;
        simplify(&mut chapter);
        Ok(chapter)
    }

    fn chapter_weight(&self, index: usize) -> u64 {
        self.inner.chapter_weight(index)
    }

    fn resource(&self, path: &str) -> Result<Vec<u8>> {
        self.inner.resource(path)
    }

    fn chapter_kind(&self, index: usize) -> ChapterKind {
        self.inner.chapter_kind(index)
    }

    fn cover(&self) -> Option<Vec<u8>> {
        self.inner.cover()
    }

    /// A picture is told to be as wide as what stands for it, and one row
    /// high.
    fn image_size(&self, _: &str) -> Option<(u32, u32)> {
        Some((text_width(picture_label()) as u32 * CELL, CELL))
    }
}

/// Make the measures of a chapter whole numbers of cells and rows.
fn simplify(chapter: &mut Chapter) {
    for block in &mut chapter.blocks {
        let Block::Paragraph(paragraph) = block else { continue };
        let style = &mut paragraph.style;
        let indent = style.text_indent.round();
        // Paragraphs told apart by a sliver of space and nothing else
        // would run together: the sliver becomes a blank line.
        let sliver = style.margin_top > 0.0 && style.margin_top < 0.5;
        let apart = sliver && indent == 0.0 && style.align != Align::Center;
        style.margin_top = if apart { 1.0 } else { style.margin_top.round().clamp(0.0, MAX_BLANK_LINES) };
        style.margin_bottom = style.margin_bottom.round().clamp(0.0, MAX_BLANK_LINES);
        style.margin_left = style.margin_left.round().clamp(0.0, MAX_SIDE_CELLS);
        style.margin_right = style.margin_right.round().clamp(0.0, MAX_SIDE_CELLS);
        style.text_indent = indent.clamp(-MAX_SIDE_CELLS, MAX_SIDE_CELLS);
        for inline in &mut paragraph.inlines {
            if let Inline::Text(run) = inline {
                let bold = run.style.bold || run.style.size >= HEADING_SIZE;
                run.style = TextStyle { size: 1.0, baseline: Baseline::Normal, bold, ..run.style };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use cogitata_model::{BlockStyle, Paragraph, TextRun};

    use super::*;

    #[test]
    fn measures_become_whole_and_text_stays() {
        let run = |text: &str, size: f32, baseline| {
            let style = TextStyle { size, baseline, ..TextStyle::default() };
            Inline::Text(TextRun { text: text.into(), style, link: None })
        };
        let style = BlockStyle { text_indent: 1.5, margin_top: 0.3, margin_left: 30.0, ..Default::default() };
        let loose = BlockStyle { margin_top: 0.3, margin_bottom: 7.0, ..Default::default() };
        let mut chapter = Chapter {
            blocks: vec![
                Block::Paragraph(Paragraph {
                    style,
                    inlines: vec![run("Title", 1.6, Baseline::Normal), run("1", 0.7, Baseline::Superscript)],
                }),
                Block::Rule,
                Block::Paragraph(Paragraph {
                    style: loose,
                    inlines: vec![run("Body", 1.0, Baseline::Normal)],
                }),
            ],
            links: Vec::new(),
        };
        let before = chapter.clone();
        simplify(&mut chapter);

        let Block::Paragraph(first) = &chapter.blocks[0] else { panic!() };
        assert_eq!(
            (first.style.text_indent, first.style.margin_top, first.style.margin_left),
            (2.0, 0.0, 8.0)
        );
        let Inline::Text(title) = &first.inlines[0] else { panic!() };
        assert!(title.style.bold && title.style.size == 1.0, "a heading is bold, not large");
        let Inline::Text(mark) = &first.inlines[1] else { panic!() };
        assert!(!mark.style.bold && mark.style.baseline == Baseline::Normal);
        let Block::Paragraph(second) = &chapter.blocks[2] else { panic!() };
        assert_eq!((second.style.margin_top, second.style.margin_bottom), (1.0, 2.0));

        // Same blocks, same runs, same text: positions keep their meaning.
        let end = cogitata_model::Position { block: 9, inline: 0, byte: 0 };
        assert_eq!(
            chapter.text_between(Default::default(), end),
            before.text_between(Default::default(), end)
        );
        assert_eq!(chapter.blocks.len(), before.blocks.len());
    }
}
