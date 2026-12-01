//! Mapping between page coordinates and content positions: which text is
//! under a point, and which rectangles cover a range of text. This is what
//! selection and highlighting are built on.

use cogitata_fonts::FontMetrics;
use cogitata_model::{Block, Chapter, Inline, Position};

use crate::{Page, Rect, TextItem};

/// The characters a text item stands for.
fn text_of<'a>(chapter: &'a Chapter, item: &TextItem) -> Option<&'a str> {
    let Block::Paragraph(paragraph) = chapter.blocks.get(item.block as usize)? else {
        return None;
    };
    let Inline::Text(run) = paragraph.inlines.get(item.inline as usize)? else {
        return None;
    };
    run.text.get(item.start as usize..item.end as usize)
}

fn position(item: &TextItem, byte: u32) -> Position {
    Position { block: item.block, inline: item.inline, byte }
}

/// Distance from `value` to the interval `start..start + length`.
fn distance(value: f32, start: f32, length: f32) -> f32 {
    (start - value).max(value - (start + length)).max(0.0)
}

impl Page {
    /// From the top of the page's first line of text to the bottom of
    /// its last. `None` on a page without text.
    pub fn text_span(&self) -> Option<(f32, f32)> {
        let top = self.texts.iter().map(|item| item.top).min_by(f32::total_cmp)?;
        let bottom = self.texts.iter().map(|item| item.top + item.height).max_by(f32::total_cmp)?;
        Some((top, bottom))
    }

    /// The content position closest to a point: the boundary between two
    /// characters nearest to it, on the nearest line. `None` on a page
    /// without text.
    pub fn position_at(
        &self,
        x: f32,
        y: f32,
        chapter: &Chapter,
        fonts: &dyn FontMetrics,
    ) -> Option<Position> {
        // In a cell of a table, only the text of that cell is meant:
        // the lines of the cells beside it are as near.
        let cell = self.cells.iter().find(|cell| cell.contains(x, y));
        let meant = |item: &&TextItem| cell.is_none_or(|cell| cell.contains(item.x, item.top));
        let nearest = self
            .texts
            .iter()
            .filter(meant)
            .min_by(|a, b| distance(y, a.top, a.height).total_cmp(&distance(y, b.top, b.height)))?;
        let line_top = nearest.top;
        let mut result = None;
        for item in self.texts.iter().filter(meant).filter(|item| item.top == line_top) {
            if x < item.x {
                // In the gap before this item (or left of the line).
                return result.or(Some(position(item, item.start)));
            }
            let text = text_of(chapter, item)?;
            let mut pen = item.x;
            let mut previous = None;
            for (at, ch) in text.char_indices() {
                if let Some(left) = previous {
                    pen += fonts.kerning(item.font, item.px, left, ch);
                }
                let advance = fonts.advance(item.font, item.px, ch);
                if x < pen + advance / 2.0 {
                    return Some(position(item, item.start + at as u32));
                }
                pen += advance;
                previous = Some(ch);
            }
            // Past this item: its end, unless a later item claims the point.
            result = Some(position(item, item.end));
            if x < pen {
                break;
            }
        }
        result
    }

    /// Rectangles covering the text from `start` up to (not including)
    /// `end` on this page, one per line.
    pub fn range_rects(
        &self,
        start: Position,
        end: Position,
        chapter: &Chapter,
        fonts: &dyn FontMetrics,
    ) -> Vec<Rect> {
        let mut rects: Vec<Rect> = Vec::new();
        if start >= end {
            return rects;
        }
        // Whether the previous item was covered right up to its end, so the
        // space between it and the next item belongs to the range too.
        let mut continues = false;
        let mut block = None;
        for item in &self.texts {
            let (item_start, item_end) = (position(item, item.start), position(item, item.end));
            if item_end <= start || item_start >= end {
                continue;
            }
            let Some(text) = text_of(chapter, item) else {
                continue;
            };
            let from = if start > item_start { start.byte } else { item.start };
            let to = if end < item_end { end.byte } else { item.end };
            let width_to = |byte: u32| {
                text.get(..(byte - item.start) as usize)
                    .map(|head| fonts.text_width(item.font, item.px, head))
            };
            let (Some(x0), Some(x1)) = (width_to(from), width_to(to)) else {
                continue;
            };
            let (x0, x1) = (item.x + x0, item.x + x1);
            match rects.last_mut() {
                // (Not from one paragraph to another: two cells of a
                // table have lines at one height.)
                Some(last)
                    if continues && from == item.start && last.y == item.top && block == Some(item.block) =>
                {
                    last.w = x1 - last.x
                }
                _ => rects.push(Rect { x: x0, y: item.top, w: x1 - x0, h: item.height }),
            }
            continues = to == item.end;
            block = Some(item.block);
        }
        rects
    }
}
