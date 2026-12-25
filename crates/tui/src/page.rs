//! The pages of the book, drawn as characters.
//!
//! The session lays the book out in units that are cells here (see
//! [`crate::CellMetrics`]); this module only has to put each piece of
//! text at its cell and colour what is marked.

use std::collections::HashMap;

use cogitata_engine::Session;
use cogitata_layout::Rect;
use cogitata_model::{Block, Chapter, Inline};

use crate::grid::Grid;
use crate::metrics::CellMetrics;
use crate::palette::Palette;
use crate::plain::picture_label;

/// The column a horizontal measure falls on. Justified lines put words
/// at fractions of a cell: each goes to the nearest.
pub fn column(x: f32) -> i32 {
    x.round() as i32
}

/// The row a vertical measure falls in. Lines are a row high and at
/// least a row apart, so no two share a row.
pub fn row(y: f32) -> i32 {
    (y + 0.01).floor() as i32
}

/// Draw the lines of a page - rules between parts of the text, and the
/// grids of tables - with box characters. A line across takes a row of
/// cells and a line down a column of them; where lines meet, the cell
/// gets the character that joins them.
fn draw_rules(grid: &mut Grid, rules: &[Rect], (x0, y0): (f32, f32), palette: &Palette) {
    const LEFT: u8 = 1;
    const RIGHT: u8 = 2;
    const UP: u8 = 4;
    const DOWN: u8 = 8;
    // To which sides the line in each cell goes on.
    let mut joins: HashMap<(i32, i32), u8> = HashMap::new();
    for rule in rules {
        let (left, top) = (column(x0 + rule.x), row(y0 + rule.y));
        if rule.h > 1.0 {
            let bottom = row(y0 + rule.y + rule.h) - 1;
            for y in top..=bottom {
                let sides = if y > top { UP } else { 0 } | if y < bottom { DOWN } else { 0 };
                *joins.entry((left, y)).or_default() |= sides;
            }
        } else {
            let right = column(x0 + rule.x + rule.w) - 1;
            for x in left..=right {
                let sides = if x > left { LEFT } else { 0 } | if x < right { RIGHT } else { 0 };
                *joins.entry((x, top)).or_default() |= sides;
            }
        }
    }
    for ((x, y), sides) in joins {
        // In the order of the bits: left, right, up, down.
        const LINES: [char; 16] =
            ['─', '─', '─', '─', '│', '┘', '└', '┴', '│', '┐', '┌', '┬', '│', '┤', '├', '┼'];
        grid.fill(x, y, 1, 1, LINES[usize::from(sides)], palette.muted);
    }
}

/// Draw the pages in view, with the view's left edge at column `left`.
/// `focus` is a rectangle of the view to mark as the one the keyboard
/// is on (a link).
pub fn draw_pages(grid: &mut Grid, session: &Session, left: i32, palette: &Palette, focus: Option<Rect>) {
    let chapter = session.chapter();
    let chapter_index = session.locator().chapter;
    let selection = session.selection();

    for (area, page) in session.pages_in_view() {
        let (x0, y0) = (left as f32 + area.x, area.y);

        for item in &page.texts {
            let Some(text) = run_text(chapter, item.block, item.inline)
                .and_then(|text| text.get(item.start as usize..item.end as usize))
            else {
                continue;
            };
            let mut style = if item.link { palette.link } else { palette.text };
            style.bold |= item.font.bold;
            style.italic |= item.font.italic;
            style.underline |= item.underline;
            let y = row(y0 + item.top);
            let end = grid.put(column(x0 + item.x), y, text, style);
            if item.hyphen {
                grid.put(end, y, "-", style);
            }
        }
        draw_rules(grid, &page.rules, (x0, y0), palette);
        for image in &page.images {
            grid.put(column(x0 + image.rect.x), row(y0 + image.rect.y), picture_label(), palette.muted);
        }

        // Highlights lie over the text, and the selection over them.
        let mark = |grid: &mut Grid, rects: &[Rect], style| {
            for rect in rects {
                let from = column(x0 + rect.x);
                let width = (column(x0 + rect.x + rect.w) - from).max(0) as usize;
                grid.restyle(from, row(y0 + rect.y), width, |under| crate::grid::Style::over(style, under));
            }
        };
        let highlights = session.annotations().in_chapter(chapter_index).filter(|a| !a.is_bookmark());
        for annotation in highlights {
            let rects = page.range_rects(annotation.start, annotation.end, chapter, &CellMetrics);
            mark(grid, &rects, palette.highlights[annotation.color.index()]);
            if annotation.has_note() {
                // A bar in the margin: these lines carry a note.
                for rect in &rects {
                    grid.put(column(x0) - 1, row(y0 + rect.y), "▐", palette.accent);
                }
            }
        }
        if let Some((start, end)) = selection {
            mark(grid, &page.range_rects(start, end, chapter, &CellMetrics), palette.selection);
        }
    }

    if let Some(rect) = focus {
        let from = column(left as f32 + rect.x);
        let width = (column(left as f32 + rect.x + rect.w) - from).max(1) as usize;
        grid.restyle(from, row(rect.y), width, |under| palette.focus.over(under));
    }
}

fn run_text(chapter: &Chapter, block: u32, inline: u32) -> Option<&str> {
    match chapter.blocks.get(block as usize)? {
        Block::Paragraph(paragraph) => match paragraph.inlines.get(inline as usize)? {
            Inline::Text(run) => Some(&run.text),
            _ => None,
        },
        Block::Rule => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_of_a_table_are_joined_where_they_meet() {
        // Two rows; the first has two cells, the second one cell over
        // both. And a rule of the text below, which is a line only.
        let across = |y: f32| Rect { x: 1.0, y, w: 7.0, h: 1.0 };
        let down = |x: f32, y: f32| Rect { x, y, w: 1.0, h: 3.0 };
        let rules = [
            across(0.0),
            across(2.0),
            across(4.0),
            down(1.0, 0.0),
            down(4.0, 0.0),
            down(7.0, 0.0),
            down(1.0, 2.0),
            down(7.0, 2.0),
            Rect { x: 2.0, y: 6.0, w: 4.0, h: 1.0 },
        ];
        let mut grid = Grid::new(9, 7);
        draw_rules(&mut grid, &rules, (0.0, 0.0), &Palette::terminal());
        let rows: Vec<String> = (0..7).map(|y| grid.row_text(y).trim_end().to_string()).collect();
        assert_eq!(rows, [" ┌──┬──┐", " │  │  │", " ├──┴──┤", " │     │", " └─────┘", "", "  ────"]);
    }
}
