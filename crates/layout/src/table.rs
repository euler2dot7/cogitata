//! Tables: paragraphs that stand in cells are laid out as a grid.
//!
//! A table in the model is a run of ordinary paragraphs, each of which
//! says in which cell it is ([`cogitata_model::Cell`]). Here the columns
//! get their widths, the text of each cell is broken to its column, and
//! the rows go on the page.
//!
//! * A page ends between two rows. Only a row of many lines is cut,
//!   between two lines of its text, and goes on on the next page.
//! * A table whose columns have no room for their longest words is set
//!   in a smaller size, as far as that stays readable. If that is not
//!   enough, long words are broken in their cells.
//! * Only a table with more columns than the page can hold at all is
//!   shown as text, its cells one below the other.
//!
//! All measures are whole numbers of pixels, and the lines of the grid
//! are one pixel thick. In the terminal a "pixel" is a character cell:
//! the same layout gives a grid of box characters there.

use cogitata_fonts::FontMetrics;
use cogitata_model::{Align, Block, Cell, Inline, Paragraph, Position};

use crate::paginate::{line_height, Paginator};
use crate::paragraph::{break_lines, shape, Content, LineSpan, Shaped};
use crate::{Hyphenator, ImageSizes, LayoutConfig, Rect};

/// Thickness of the lines of the grid.
const LINE: f32 = 1.0;
/// Room between a line of the grid and the text, at the sides, in em.
const SIDE_PADDING_EM: f32 = 0.5;
/// The same above and below the text. (Rounded down: none in the
/// terminal, where the lines of the grid take a row each already.)
const ROW_PADDING_EM: f32 = 0.3;
/// A column is not made narrower than this, in em. A table with so many
/// columns that they would be is shown with its cells one below the
/// other, as text.
const NARROWEST_EM: f32 = 1.5;
/// Space above and below a table, in em.
const SPACING_EM: f32 = 0.8;
/// The sizes a table is tried in, as shares of the size of the text:
/// the first in which no word must be broken is taken.
const SIZES: [f32; 4] = [1.0, 0.9, 0.8, 0.7];
/// A table is not set smaller than this many pixels. (The terminal has
/// one size only; its "pixels" are far below this.)
const SMALLEST_PX: f32 = 9.0;
/// A row of up to this many lines of text is not cut at the end of a
/// page: it goes to the next page whole.
const KEEP_WHOLE_LINES: f32 = 6.0;
/// A row that is cut begins on the page that is being filled only if
/// this many lines of it fit there.
const LINES_TO_BEGIN: f32 = 3.0;

/// A paragraph of a table: its number among the blocks of the chapter,
/// and its cell.
pub(crate) struct InCell<'a> {
    block: u32,
    paragraph: &'a Paragraph,
    cell: Cell,
}

/// The paragraphs of the table that `blocks` begins with, the first of
/// them being block number `first`; none if it does not begin with one.
pub(crate) fn cells_from(blocks: &[Block], first: u32) -> Vec<InCell<'_>> {
    let mut cells: Vec<InCell<'_>> = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let Block::Paragraph(paragraph) = block else {
            break;
        };
        let Some(cell) = paragraph.style.cell else {
            break;
        };
        // The rows of a table go on; a smaller number is another table.
        if cells.last().is_some_and(|last| cell.row < last.cell.row) {
            break;
        }
        cells.push(InCell { block: first + index as u32, paragraph, cell });
    }
    cells
}

/// The width a paragraph would like (all on one line) and the least it
/// can do with (its longest word).
fn wanted_width(shaped: &Shaped<'_>) -> (f32, f32) {
    let (mut widest_line, mut line, mut widest_atom) = (0.0f32, 0.0f32, 0.0f32);
    for (index, atom) in shaped.atoms.iter().enumerate() {
        if atom.forced || index == 0 {
            line = 0.0;
        } else {
            line += atom.space;
        }
        line += atom.width;
        widest_line = widest_line.max(line);
        widest_atom = widest_atom.max(atom.width);
    }
    (widest_line.ceil(), widest_atom.ceil())
}

/// Share `room` between columns that would like `wanted` each and need
/// at least `least` (their longest words). Columns that want little get
/// what they want; the others get equal widths, as wide as the room
/// allows - but none less than it needs, if there is room for that.
fn share(wanted: &[f32], least: &[f32], room: f32) -> Vec<f32> {
    let needed = |column: usize| if least.iter().sum::<f32>() <= room { least[column] } else { 0.0 };
    // With every wide column at `level`: the widths, and their sum.
    let at = |level: f32| -> Vec<f32> {
        (0..wanted.len()).map(|column| wanted[column].min(needed(column).max(level)).max(1.0)).collect()
    };
    // The highest level that the room allows.
    let (mut low, mut high) = (0.0f32, room.max(0.0));
    while high - low >= 1.0 {
        let middle = ((low + high) / 2.0).ceil();
        if at(middle).iter().sum::<f32>() <= room {
            low = middle;
        } else {
            high = middle - 1.0;
        }
    }
    at(low)
}

/// A table in one size: the widths of its columns and what goes with
/// them.
struct Measures {
    /// The layout in the size of the table.
    config: LayoutConfig,
    /// Where the line on the left of each column is, and that on the
    /// right of the last.
    edges: Vec<f32>,
    /// Room between a line of the grid and the text, at the sides.
    side: f32,
    /// No word must be broken to fit its column.
    whole_words: bool,
}

/// A paragraph broken into the lines of its cell.
struct Set<'a> {
    block: u32,
    cell: Cell,
    align: Align,
    shaped: Shaped<'a>,
    /// Left edge and width of the text.
    x: f32,
    width: f32,
}

/// A line of a cell: of which paragraph of the row, which atoms, and
/// how much room it takes down the page.
#[derive(Clone, Copy)]
struct CellLine {
    set: usize,
    span: LineSpan,
    height: f32,
}

impl Paginator<'_> {
    /// The table in the size `scale` of the text; `None` if it has more
    /// columns than the page has room for in that size.
    fn measures(
        &self,
        cells: &[InCell<'_>],
        columns: usize,
        scale: f32,
        fonts: &dyn FontMetrics,
        images: &dyn ImageSizes,
    ) -> Option<Measures> {
        let config = LayoutConfig { base_px: self.config.base_px * scale, ..*self.config };
        let em = config.base_px;
        let side = (SIDE_PADDING_EM * em).round().max(1.0);
        // What each column takes besides its text: the padding and the
        // line on its left; and the table, the line on its right.
        let around = 2.0 * side + LINE;
        let room = (config.width - LINE - around * columns as f32).floor();
        if room < columns as f32 * (NARROWEST_EM * em).ceil() {
            return None;
        }
        // The widths of the columns: from the cells in one column
        // first; a cell over several columns then widens them if it
        // must.
        let (mut wanted, mut least) = (vec![0.0f32; columns], vec![0.0f32; columns]);
        let mut over_several = Vec::new();
        for entry in cells {
            let (width, word) = wanted_width(&shape(entry.paragraph, &config, fonts, images, room));
            let (column, span) = (usize::from(entry.cell.column), usize::from(entry.cell.span.max(1)));
            if span == 1 {
                wanted[column] = wanted[column].max(width);
                least[column] = least[column].max(word);
            } else {
                over_several.push((column, span, width));
            }
        }
        for (column, span, width) in over_several {
            let have: f32 = wanted[column..column + span].iter().sum::<f32>() + around * (span - 1) as f32;
            let more = ((width - have) / span as f32).ceil().max(0.0);
            wanted[column..column + span].iter_mut().for_each(|wanted| *wanted += more);
        }
        let whole_words = least.iter().sum::<f32>() <= room;
        let widths = if wanted.iter().sum::<f32>() <= room { wanted } else { share(&wanted, &least, room) };
        let total = widths.iter().sum::<f32>() + around * columns as f32 + LINE;
        // A table narrower than the page stands in the middle of it.
        let left = ((config.width - total) / 2.0).floor().max(0.0);
        let mut edges = vec![left];
        for width in &widths {
            edges.push(edges[edges.len() - 1] + width + around);
        }
        Some(Measures { config, edges, side, whole_words })
    }

    /// Lay out the paragraphs of one table.
    pub(crate) fn table(
        &mut self,
        cells: &[InCell<'_>],
        fonts: &dyn FontMetrics,
        images: &dyn ImageSizes,
        hyphenator: &dyn Hyphenator,
    ) {
        let columns = cells.iter().map(|entry| usize::from(entry.cell.column + entry.cell.span.max(1))).max();
        let columns = columns.unwrap_or(1);
        // The largest size in which no word is broken; failing that,
        // the smallest that is allowed.
        let mut measures = None;
        for scale in SIZES {
            if scale < 1.0 && self.config.base_px * scale < SMALLEST_PX {
                break;
            }
            let Some(tried) = self.measures(cells, columns, scale, fonts, images) else {
                continue;
            };
            let done = tried.whole_words;
            measures = Some(tried);
            if done {
                break;
            }
        }
        let Some(Measures { config, edges, side, .. }) = measures else {
            // Too many columns for the page: the cells as text.
            for entry in cells {
                self.paragraph(entry.block, entry.paragraph, false, fonts, images, hyphenator);
            }
            return;
        };
        let em = config.base_px;
        let (left, total) = (edges[0], edges[columns] + LINE - edges[0]);
        let pad = (ROW_PADDING_EM * em).floor();
        let page_height = self.config.height;

        let spacing = (SPACING_EM * self.config.base_px).round();
        self.block_gap(spacing);
        let mut closed_at = None;
        let mut rest = cells;
        while let Some(first) = rest.first() {
            let count = rest.iter().take_while(|entry| entry.cell.row == first.cell.row).count();
            let (row, after) = rest.split_at(count);
            rest = after;
            // The lines of each column of the row, from all the
            // paragraphs in it.
            let mut sets: Vec<Set<'_>> = Vec::with_capacity(row.len());
            let mut lines: Vec<Vec<CellLine>> = vec![Vec::new(); columns];
            for entry in row {
                let (column, span) = (usize::from(entry.cell.column), usize::from(entry.cell.span.max(1)));
                let x = edges[column] + LINE + side;
                let width = edges[column + span] - side - x;
                let mut shaped = shape(entry.paragraph, &config, fonts, images, width);
                let text_of = |inline: u32| match &entry.paragraph.inlines[inline as usize] {
                    Inline::Text(run) => run.text.as_str(),
                    _ => "",
                };
                let broken = break_lines(&mut shaped, fonts, hyphenator, text_of, width, width);
                let align = match entry.paragraph.style.align {
                    _ if entry.cell.header => Align::Center,
                    // Narrow columns are not justified.
                    Align::Justify => Align::Left,
                    other => other,
                };
                lines[column].extend(broken.into_iter().map(|span| CellLine {
                    set: sets.len(),
                    span,
                    height: line_height(&shaped.atoms[span.start..span.end]),
                }));
                self.pending_anchors.extend(shaped.anchors.iter().map(|(_, id)| Box::from(*id)));
                sets.push(Set { block: entry.block, cell: entry.cell, align, shaped, x, width });
            }
            // What the grid takes of a part of the row besides its
            // text: the padding, and the lines above and below.
            let frame = 2.0 * pad + 2.0 * LINE;
            let whole = lines.iter().map(|column| column.iter().map(|line| line.height).sum::<f32>());
            let whole = whole.fold((em * config.line_height).ceil(), f32::max).ceil();
            // A row stays in one piece if it fits on what is left of the
            // page; a short row that does not goes to the next page
            // whole. A long one is cut where the page ends: moved
            // whole, it would leave most of a page empty.
            let fits_here = !self.page_used || self.y.ceil() + whole + frame <= page_height;
            let short = whole <= (KEEP_WHOLE_LINES * em * config.line_height).ceil();
            let in_one_piece = whole + frame <= page_height && (fits_here || short);
            // The row goes on the page in parts: one, unless it is cut.
            let mut next = vec![0usize; columns];
            loop {
                let left_over =
                    |next: &[usize]| (0..columns).any(|column| next[column] < lines[column].len());
                let mut take = lines.iter().map(Vec::len).collect::<Vec<_>>();
                let mut text = whole;
                if !in_one_piece {
                    // As many lines of each column as the page has
                    // room for; on a new page if that is too few.
                    self.y = self.y.ceil();
                    let first_lines = (0..columns).filter_map(|column| lines[column].get(next[column]));
                    let needed = first_lines.map(|line| line.height).fold(0.0, f32::max);
                    let enough = needed.max(LINES_TO_BEGIN * em * config.line_height);
                    if self.page_used && self.y + enough + frame > page_height {
                        self.new_page();
                    }
                    let room = page_height - self.y - frame;
                    text = 0.0;
                    for column in 0..columns {
                        let mut used = 0.0;
                        let mut end = next[column];
                        while let Some(line) = lines[column].get(end) {
                            // (A line longer than the page is taken
                            // all the same: it will not get shorter.)
                            if used + line.height > room && end > next[column] {
                                break;
                            }
                            used += line.height;
                            end += 1;
                            if used >= room {
                                break;
                            }
                        }
                        take[column] = end;
                        text = text.max(used);
                    }
                    text = text.ceil().max((em * config.line_height).ceil());
                }
                // Where the part begins in the text: its first line.
                let first_line = (0..columns).find_map(|column| lines[column].get(next[column]));
                let start = match first_line {
                    Some(line) => {
                        let set = &sets[line.set];
                        match set.shaped.atoms[line.span.start].content {
                            Content::Text { inline, start, .. } => {
                                Position { block: set.block, inline, byte: start }
                            }
                            Content::Image { inline } => Position { block: set.block, inline, byte: 0 },
                        }
                    }
                    None => Position { block: first.block, inline: 0, byte: 0 },
                };
                // The part with the line above it and the line below;
                // what follows begins on the line below. On whole
                // pixels, so that the lines of the grid meet.
                let height = text + 2.0 * pad;
                self.y = self.y.ceil();
                let top = self.reserve(LINE + height + LINE, start);
                self.y -= LINE;
                let bottom = top + LINE + height;
                let page = self.pages.len();
                let across = |y: f32| Rect { x: left, y, w: total, h: LINE };
                if closed_at != Some((page, top)) {
                    self.page.rules.push(across(top));
                }
                self.page.rules.push(across(bottom));
                closed_at = Some((page, bottom));
                // The lines between the columns, but not through a cell
                // that goes over several.
                for (column, &edge) in edges.iter().enumerate() {
                    let inside = |set: &Set<'_>| {
                        let from = usize::from(set.cell.column);
                        from < column && column < from + usize::from(set.cell.span.max(1))
                    };
                    if !sets.iter().any(inside) {
                        self.page.rules.push(Rect { x: edge, y: top, w: LINE, h: height + 2.0 * LINE });
                    }
                }
                for column in 0..columns {
                    let part = &lines[column][next[column]..take[column]];
                    let Some(set) = lines[column].first().map(|line| &sets[line.set]) else {
                        continue;
                    };
                    let right = edges[column + usize::from(set.cell.span.max(1))];
                    self.page.cells.push(Rect {
                        x: edges[column],
                        y: top,
                        w: right - edges[column],
                        h: height + LINE,
                    });
                    let mut y = top + LINE + pad;
                    for line in part {
                        let set = &sets[line.set];
                        self.line_at(
                            set.block,
                            &set.shaped.atoms,
                            line.span,
                            (set.x, y),
                            set.width,
                            set.align,
                        );
                        y += line.height;
                    }
                    next[column] = take[column];
                }
                if !left_over(&next) {
                    break;
                }
            }
        }
        // The last line of the grid is part of the table.
        if closed_at.is_some() {
            self.y += LINE;
        }
        self.margin_below = spacing;
    }
}
