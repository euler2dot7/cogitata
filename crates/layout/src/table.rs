//! Tables: paragraphs that stand in cells are laid out as a grid.
//!
//! A table in the model is a run of ordinary paragraphs, each of which
//! says in which cell it is ([`cogitata_model::Cell`]). Here the columns
//! get their widths, the text of each cell is broken to its column, and
//! a row goes on the page as one piece: a page ends between two rows,
//! not inside one.
//!
//! All measures are whole numbers of pixels, and the lines of the grid
//! are one pixel thick. In the terminal a "pixel" is a character cell:
//! the same layout gives a grid of box characters there.

use cogitata_fonts::FontMetrics;
use cogitata_model::{Align, Block, Cell, Inline, Paragraph, Position};

use crate::paginate::{line_height, Paginator};
use crate::paragraph::{break_lines, shape, LineSpan, Shaped};
use crate::{Hyphenator, ImageSizes, Rect};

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
const NARROWEST_EM: f32 = 2.5;
/// Space above and below a table, in em.
const SPACING_EM: f32 = 0.8;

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

/// Share `room` between columns that would like `wanted` each. Those
/// that want less than an equal share get what they want; the others
/// share the rest equally.
fn share(wanted: &[f32], room: f32) -> Vec<f32> {
    let mut widths = vec![0.0; wanted.len()];
    let mut open: Vec<usize> = (0..wanted.len()).collect();
    let mut left = room;
    while !open.is_empty() {
        let each = (left / open.len() as f32).floor();
        let (content, wide): (Vec<usize>, Vec<usize>) =
            open.iter().partition(|&&column| wanted[column] <= each);
        if content.is_empty() {
            wide.iter().for_each(|&column| widths[column] = each.max(1.0));
            break;
        }
        for column in content {
            widths[column] = wanted[column].max(1.0);
            left -= widths[column];
        }
        open = wide;
    }
    widths
}

/// A paragraph broken into the lines of its cell.
struct Set<'a> {
    block: u32,
    cell: Cell,
    align: Align,
    shaped: Shaped<'a>,
    lines: Vec<LineSpan>,
    /// Left edge and width of the text.
    x: f32,
    width: f32,
}

impl Paginator<'_> {
    /// Lay out the paragraphs of one table.
    pub(crate) fn table(
        &mut self,
        cells: &[InCell<'_>],
        fonts: &dyn FontMetrics,
        images: &dyn ImageSizes,
        hyphenator: &dyn Hyphenator,
    ) {
        let config = self.config;
        let em = config.base_px;
        let side = (SIDE_PADDING_EM * em).round().max(1.0);
        let columns = cells.iter().map(|entry| usize::from(entry.cell.column + entry.cell.span.max(1))).max();
        let columns = columns.unwrap_or(1);
        // What each column takes besides its text: the padding and the
        // line on its left; and the table, the line on its right.
        let around = 2.0 * side + LINE;
        let room = (config.width - LINE - around * columns as f32).floor();
        if room < columns as f32 * (NARROWEST_EM * em).ceil() {
            // Too many columns for the page: the cells as text.
            for entry in cells {
                self.paragraph(entry.block, entry.paragraph, fonts, images, hyphenator);
            }
            return;
        }

        // The widths of the columns: from the cells in one column
        // first; a cell over several columns then widens them if it
        // must.
        let mut wanted = vec![0.0f32; columns];
        let mut over_several = Vec::new();
        for entry in cells {
            let (width, _) = wanted_width(&shape(entry.paragraph, config, fonts, images, room));
            let (column, span) = (usize::from(entry.cell.column), usize::from(entry.cell.span.max(1)));
            if span == 1 {
                wanted[column] = wanted[column].max(width);
            } else {
                over_several.push((column, span, width));
            }
        }
        for (column, span, width) in over_several {
            let have: f32 = wanted[column..column + span].iter().sum::<f32>() + around * (span - 1) as f32;
            let more = ((width - have) / span as f32).ceil().max(0.0);
            wanted[column..column + span].iter_mut().for_each(|wanted| *wanted += more);
        }
        let widths = if wanted.iter().sum::<f32>() <= room { wanted } else { share(&wanted, room) };
        let total = widths.iter().sum::<f32>() + around * columns as f32 + LINE;
        // A table narrower than the page stands in the middle of it.
        let left = ((config.width - total) / 2.0).floor().max(0.0);
        // Where the line on the left of each column is, and that on the
        // right of the last.
        let mut edges = vec![left];
        for width in &widths {
            edges.push(edges[edges.len() - 1] + width + around);
        }

        let spacing = (SPACING_EM * em).round();
        self.block_gap(spacing);
        let mut closed_at = None;
        let mut rest = cells;
        while let Some(first) = rest.first() {
            let count = rest.iter().take_while(|entry| entry.cell.row == first.cell.row).count();
            let (row, after) = rest.split_at(count);
            rest = after;
            let sets: Vec<Set<'_>> = row
                .iter()
                .map(|entry| {
                    let (column, span) =
                        (usize::from(entry.cell.column), usize::from(entry.cell.span.max(1)));
                    let x = edges[column] + LINE + side;
                    let width = edges[column + span] - side - x;
                    let mut shaped = shape(entry.paragraph, config, fonts, images, width);
                    let text_of = |inline: u32| match &entry.paragraph.inlines[inline as usize] {
                        Inline::Text(run) => run.text.as_str(),
                        _ => "",
                    };
                    let lines = break_lines(&mut shaped, fonts, hyphenator, text_of, width, width);
                    let align = match entry.paragraph.style.align {
                        _ if entry.cell.header => Align::Center,
                        // Narrow columns are not justified.
                        Align::Justify => Align::Left,
                        other => other,
                    };
                    Set { block: entry.block, cell: entry.cell, align, shaped, lines, x, width }
                })
                .collect();
            // How far down the text of each column of the row goes.
            let height_of = |set: &Set<'_>| -> f32 {
                set.lines.iter().map(|line| line_height(&set.shaped.atoms[line.start..line.end])).sum()
            };
            let mut filled = vec![0.0f32; columns];
            for set in &sets {
                filled[usize::from(set.cell.column)] += height_of(set).ceil();
            }
            let pad = (ROW_PADDING_EM * em).floor();
            let text = filled.iter().copied().fold((em * config.line_height).ceil(), f32::max);
            let height = text + 2.0 * pad;
            if LINE + height + LINE > config.height {
                // A row longer than a page cannot stay in one piece:
                // its cells as text.
                for entry in row {
                    self.paragraph(entry.block, entry.paragraph, fonts, images, hyphenator);
                }
                closed_at = None;
                continue;
            }
            for set in &sets {
                self.pending_anchors.extend(set.shaped.anchors.iter().map(|(_, id)| Box::from(*id)));
            }
            // The row with the line above it and the line below; the
            // next row begins on the line below this one.
            // On whole pixels, so that the lines of the grid meet.
            self.y = self.y.ceil();
            let start = Position { block: first.block, inline: 0, byte: 0 };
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
            let mut filled = vec![0.0f32; columns];
            for set in &sets {
                let column = usize::from(set.cell.column);
                if filled[column] == 0.0 {
                    let right = edges[column + usize::from(set.cell.span.max(1))];
                    self.page.cells.push(Rect {
                        x: edges[column],
                        y: top,
                        w: right - edges[column],
                        h: height + LINE,
                    });
                }
                let mut y = top + LINE + pad + filled[column];
                for line in &set.lines {
                    self.line_at(set.block, &set.shaped.atoms, *line, (set.x, y), set.width, set.align);
                    y += line_height(&set.shaped.atoms[line.start..line.end]);
                }
                filled[column] += height_of(set).ceil();
            }
        }
        // The last line of the grid is part of the table.
        if closed_at.is_some() {
            self.y += LINE;
        }
        self.margin_below = spacing;
    }
}
