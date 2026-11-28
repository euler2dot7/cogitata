//! The pages of the book, drawn as characters.
//!
//! The session lays the book out in units that are cells here (see
//! [`crate::CellMetrics`]); this module only has to put each piece of
//! text at its cell and colour what is marked.

use cogitata_engine::Session;
use cogitata_layout::Rect;
use cogitata_model::{Block, Chapter, Inline};

use crate::grid::Grid;
use crate::metrics::CellMetrics;
use crate::palette::Palette;
use crate::plain::PICTURE_LABEL;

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

/// Draw the pages in view, with the view's left edge at column `left`.
/// `focus` is a rectangle of the view to mark as the one the keyboard
/// is on (a link).
pub fn draw_pages(grid: &mut Grid, session: &Session, left: i32, palette: &Palette, focus: Option<Rect>) {
    let chapter = session.chapter();
    let chapter_index = session.locator().chapter;
    let selection = session.selection();

    // The pages of the chapter being read, and - while it is scrolled
    // by lines and its end is in view - the beginning of what follows.
    let reading = session.pages_in_view().map(|(area, page)| (area, page, chapter, chapter_index, selection));
    let following =
        session.following_in_view().map(|(area, page, chapter, index)| (area, page, chapter, index, None));
    for (area, page, chapter, chapter_index, selection) in reading.chain(following) {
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
        for rule in &page.rules {
            let width = (column(x0 + rule.x + rule.w) - column(x0 + rule.x)).max(0) as usize;
            grid.fill(column(x0 + rule.x), row(y0 + rule.y), width, 1, '─', palette.muted);
        }
        for image in &page.images {
            grid.put(column(x0 + image.rect.x), row(y0 + image.rect.y), PICTURE_LABEL, palette.muted);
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
