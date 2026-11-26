use std::rc::Rc;

use cogitata_fonts::FontBackend;
use cogitata_layout::{Page, Rect};
use cogitata_model::{Block, Chapter, Inline};

use crate::bitmap::Bitmap;
use crate::canvas::Canvas;
use crate::text::draw_text;
use crate::theme::{Color, Theme};

/// Supplies the bitmap for an image key at a requested pixel size.
pub type ImageProvider<'a> = dyn FnMut(&str, u32, u32) -> Option<Rc<Bitmap>> + 'a;

/// Paint a laid-out page.
///
/// * `origin` - where the text area's top-left corner is on the canvas.
/// * `backdrops` - coloured rectangles (in page coordinates) painted
///   behind the text: highlights and the selection.
/// * `image` - returns the bitmap for an image key, already scaled to the
///   requested pixel size. Decoding and caching are the caller's policy.
///
/// The background is not cleared; do that first if needed.
// Each argument is an independent collaborator; bundling them into a
// struct would only move the list.
#[allow(clippy::too_many_arguments)]
pub fn paint_page(
    canvas: &mut Canvas<'_>,
    page: &Page,
    chapter: &Chapter,
    origin: (f32, f32),
    backdrops: &[(Rect, Color)],
    theme: &Theme,
    fonts: &dyn FontBackend,
    image: &mut ImageProvider<'_>,
) {
    let (left, top) = origin;
    let inline = |block: u32, inline: u32| match chapter.blocks.get(block as usize)? {
        Block::Paragraph(paragraph) => paragraph.inlines.get(inline as usize),
        Block::Rule => None,
    };

    for (rect, color) in backdrops {
        // Snap both edges (not the size) so adjacent rectangles meet.
        let x0 = (left + rect.x).round() as i32;
        let y0 = (top + rect.y).round() as i32;
        let x1 = (left + rect.x + rect.w).round() as i32;
        let y1 = (top + rect.y + rect.h).round() as i32;
        canvas.fill_rect(x0, y0, (x1 - x0).max(0) as u32, (y1 - y0).max(0) as u32, *color);
    }

    for item in &page.images {
        let Some(Inline::Image(reference)) = inline(item.block, item.inline) else {
            continue;
        };
        let width = item.rect.w.round().max(1.0) as u32;
        let height = item.rect.h.round().max(1.0) as u32;
        if let Some(bitmap) = image(&reference.src, width, height) {
            canvas.draw_bitmap(
                &bitmap,
                (left + item.rect.x).round() as i32,
                (top + item.rect.y).round() as i32,
            );
        }
    }

    for rule in &page.rules {
        canvas.fill_rect(
            (left + rule.x).round() as i32,
            (top + rule.y).round() as i32,
            rule.w.round() as u32,
            rule.h.round().max(1.0) as u32,
            theme.muted,
        );
    }

    for item in &page.texts {
        let Some(Inline::Text(run)) = inline(item.block, item.inline) else {
            continue;
        };
        // A layout always refers to valid ranges of the chapter it was
        // made from; `get` guards against being handed a different one.
        let Some(text) = run.text.get(item.start as usize..item.end as usize) else {
            continue;
        };
        let color = if item.link { theme.link } else { theme.text };
        let x = left + item.x;
        let baseline = top + item.baseline;
        let mut end = draw_text(canvas, fonts, item.font, item.px, x, baseline, text, color);
        if item.hyphen {
            end = draw_text(canvas, fonts, item.font, item.px, end, baseline, "-", color);
        }
        if item.underline {
            let thickness = (item.px / 14.0).round().max(1.0);
            let y = (baseline + item.px * 0.12).round() as i32;
            canvas.fill_rect(x.round() as i32, y, (end - x).round().max(0.0) as u32, thickness as u32, color);
        }
    }
}
