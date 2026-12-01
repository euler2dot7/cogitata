use crate::{Position, Target};

/// The content of one chapter: a flat sequence of blocks.
///
/// Nested source structure (`div > blockquote > p`) is flattened by the
/// backend into paragraphs carrying accumulated margins. A flat list is
/// cheap to store, trivial to paginate and easy to address by index.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chapter {
    pub blocks: Vec<Block>,
    /// Link destinations; [`LinkId`] indexes into this table.
    pub links: Vec<LinkTarget>,
}

impl Chapter {
    pub fn link(&self, id: LinkId) -> Option<&LinkTarget> {
        self.links.get(id.0 as usize)
    }

    /// The plain text from `start` up to (not including) `end`. Paragraphs
    /// and forced line breaks are separated by a newline.
    pub fn text_between(&self, start: Position, end: Position) -> String {
        let mut out = String::new();
        for (block_index, block) in self.blocks.iter().enumerate().skip(start.block as usize) {
            let block_index = block_index as u32;
            if block_index > end.block {
                break;
            }
            let Block::Paragraph(paragraph) = block else {
                continue;
            };
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            for (inline_index, inline) in paragraph.inlines.iter().enumerate() {
                let at = |byte| Position { block: block_index, inline: inline_index as u32, byte };
                match inline {
                    Inline::Text(run) => {
                        let len = run.text.len() as u32;
                        if at(len) <= start || at(0) >= end {
                            continue;
                        }
                        let from = if start > at(0) { start.byte } else { 0 };
                        let to = if end < at(len) { end.byte } else { len };
                        out.push_str(run.text.get(from as usize..to as usize).unwrap_or(""));
                    }
                    Inline::LineBreak if at(0) > start && at(0) < end => out.push('\n'),
                    _ => {}
                }
            }
        }
        out.trim().replace('\u{ad}', "")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Paragraph(Paragraph),
    /// A horizontal rule.
    Rule,
}

/// A run of inline content laid out as lines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paragraph {
    pub style: BlockStyle,
    pub inlines: Vec<Inline>,
}

/// Block-level formatting. All lengths are in *em of the reader's base font
/// size*, so they scale with the user's font setting.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BlockStyle {
    pub align: Align,
    /// First-line indent; may be negative for hanging indents.
    pub text_indent: f32,
    pub margin_top: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    pub margin_right: f32,
    /// Start this block on a new page.
    pub break_before: bool,
    /// Avoid a page break between this block and the next (headings).
    pub keep_with_next: bool,
    /// The block is in a cell of a table.
    pub cell: Option<Cell>,
}

/// Where a paragraph stands in a table.
///
/// A table is not a block of its own: its cells are ordinary paragraphs,
/// one after another, row by row, and each says in which cell it is.
/// So a place in a table is a place in the text like any other (a
/// bookmark, a highlight and a search find it the same way), and what
/// cannot show a grid shows the cells one below the other. Paragraphs
/// that follow each other with cells belong to one table as long as the
/// rows go on; a row with a smaller number begins another table.
/// Several paragraphs may be in one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cell {
    /// The row, from 0.
    pub row: u16,
    /// The first column the cell is in, from 0.
    pub column: u16,
    /// How many columns it goes over; at least 1.
    pub span: u16,
    /// A cell of a heading row or column.
    pub header: bool,
}

/// Gives the cells of a table their columns as the table is read, row
/// by row: a cell that goes down over several rows takes its columns
/// from those rows too, and their own cells move to the right of it.
#[derive(Debug, Clone, Default)]
pub struct CellPlacer {
    /// For each column, how many more rows a cell from above takes.
    taken: Vec<u16>,
    row: Option<u16>,
    column: u16,
}

/// No table is taken to have more columns than this; a cell beyond
/// stays in the last one.
const MOST_COLUMNS: u16 = 64;

impl CellPlacer {
    /// Begin the next row.
    pub fn next_row(&mut self) {
        if self.row.is_some() {
            self.taken.iter_mut().for_each(|rows| *rows = rows.saturating_sub(1));
        }
        self.row = Some(self.row.map_or(0, |row| row.saturating_add(1)));
        self.column = 0;
    }

    /// The place of the next cell of the row, which goes over `across`
    /// columns and `down` rows (1 for an ordinary cell).
    pub fn place(&mut self, across: usize, down: usize, header: bool) -> Cell {
        if self.row.is_none() {
            self.next_row();
        }
        let free = |taken: &[u16], column: u16| taken.get(usize::from(column)).is_none_or(|&rows| rows == 0);
        while self.column < MOST_COLUMNS - 1 && !free(&self.taken, self.column) {
            self.column += 1;
        }
        let column = self.column;
        let span = across.clamp(1, usize::from(MOST_COLUMNS - column)) as u16;
        let end = usize::from(column + span);
        if self.taken.len() < end {
            self.taken.resize(end, 0);
        }
        let down = down.clamp(1, usize::from(u16::MAX)) as u16;
        self.taken[usize::from(column)..end].iter_mut().for_each(|rows| *rows = down);
        self.column = (column + span).min(MOST_COLUMNS - 1);
        Cell { row: self.row.unwrap_or(0), column, span, header }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Right,
    Center,
    Justify,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(TextRun),
    Image(ImageRef),
    /// A named point that links and the table of contents can target.
    Anchor(Box<str>),
    /// A forced line break.
    LineBreak,
}

/// Text sharing one style. Whitespace is already collapsed.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    pub text: String,
    pub style: TextStyle,
    pub link: Option<LinkId>,
}

/// Character-level formatting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// Font size as a multiple of the reader's base font size.
    pub size: f32,
    pub family: FontFamily,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub baseline: Baseline,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 1.0,
            family: FontFamily::Serif,
            bold: false,
            italic: false,
            underline: false,
            baseline: Baseline::Normal,
        }
    }
}

/// Generic font family; the concrete font is the reader's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FontFamily {
    #[default]
    Serif,
    Sans,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Baseline {
    #[default]
    Normal,
    Superscript,
    Subscript,
}

/// An image embedded in the text flow.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageRef {
    /// Key to pass to [`crate::BookSource::resource`].
    pub src: Box<str>,
    pub link: Option<LinkId>,
}

/// Index into [`Chapter::links`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LinkId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// Somewhere inside the book: footnotes, cross-references, contents.
    Internal(Target),
    /// A URL outside the book. The reader never opens these itself.
    External(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> Inline {
        Inline::Text(TextRun { text: text.into(), style: TextStyle::default(), link: None })
    }

    #[test]
    fn extracts_text_between_positions() {
        let paragraph = |inlines| Block::Paragraph(Paragraph { style: BlockStyle::default(), inlines });
        let chapter = Chapter {
            blocks: vec![
                paragraph(vec![run("Hello "), Inline::Anchor("a".into()), run("wide wor\u{ad}ld")]),
                Block::Rule,
                paragraph(vec![run("Second"), Inline::LineBreak, run("line")]),
            ],
            links: Vec::new(),
        };
        let at = |block, inline, byte| Position { block, inline, byte };
        assert_eq!(chapter.text_between(at(0, 0, 0), at(0, 0, 5)), "Hello");
        assert_eq!(chapter.text_between(at(0, 0, 3), at(0, 2, 4)), "lo wide");
        assert_eq!(chapter.text_between(at(0, 2, 5), at(2, 2, 2)), "world\nSecond\nli");
        assert_eq!(chapter.text_between(at(0, 0, 0), at(9, 0, 0)), "Hello wide world\nSecond\nline");
        assert_eq!(chapter.text_between(at(2, 0, 3), at(2, 0, 3)), "");
        // Offsets that are not character boundaries yield nothing rather than panic.
        assert_eq!(chapter.text_between(at(0, 2, 9), at(0, 2, 12)), "");
    }
}

#[cfg(test)]
mod cell_tests {
    use super::*;

    #[test]
    fn cells_take_the_columns_that_are_free() {
        let mut placer = CellPlacer::default();
        let place = |placer: &mut CellPlacer, across, down| {
            let cell = placer.place(across, down, false);
            (cell.row, cell.column, cell.span)
        };
        // The first cell is placed without a row having been begun.
        assert_eq!(place(&mut placer, 1, 2), (0, 0, 1));
        assert_eq!(place(&mut placer, 2, 1), (0, 1, 2));
        assert_eq!(place(&mut placer, 1, 3), (0, 3, 1));
        // The second row: columns 0 and 3 are taken from above.
        placer.next_row();
        assert_eq!(place(&mut placer, 1, 1), (1, 1, 1));
        assert_eq!(place(&mut placer, 1, 1), (1, 2, 1));
        assert_eq!(place(&mut placer, 1, 1), (1, 4, 1));
        // The third: column 0 is free again, column 3 not yet.
        placer.next_row();
        assert_eq!(place(&mut placer, 3, 1), (2, 0, 3));
        assert_eq!(place(&mut placer, 0, 0), (2, 4, 1));
        // Absurd numbers do no harm.
        placer.next_row();
        assert_eq!(place(&mut placer, 1_000_000, 1_000_000), (3, 0, 64));
        assert_eq!(place(&mut placer, 5, 1), (3, 63, 1));
    }
}
