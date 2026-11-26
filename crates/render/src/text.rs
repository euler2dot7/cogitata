use cogitata_fonts::{FontBackend, FontKey, SUBPIXEL_STEPS};

use crate::canvas::Canvas;
use crate::theme::Color;

/// Draw one line of text with its pen starting at `x` on `baseline`.
/// Returns the pen position after the last character.
///
/// Glyphs are positioned on a quarter-pixel grid horizontally (so letter
/// spacing stays even at small sizes) and on whole pixels vertically (so
/// baselines stay crisp).
#[allow(clippy::too_many_arguments)]
pub fn draw_text(
    canvas: &mut Canvas<'_>,
    fonts: &dyn FontBackend,
    font: FontKey,
    px: f32,
    x: f32,
    baseline: f32,
    text: &str,
    color: Color,
) -> f32 {
    let steps = f32::from(SUBPIXEL_STEPS);
    let row = baseline.round() as i32;
    let mut pen = x;
    let mut previous = None;
    for ch in text.chars() {
        if let Some(left) = previous {
            pen += fonts.kerning(font, px, left, ch);
        }
        let snapped = (pen * steps).round();
        let column = (snapped / steps).floor();
        let subpixel = (snapped - column * steps) as u8;
        if let Some(glyph) = fonts.glyph(font, px, ch, subpixel) {
            canvas.blend_mask(
                column as i32 + glyph.left,
                row + glyph.top,
                glyph.width,
                glyph.height,
                &glyph.coverage,
                color,
            );
        }
        pen += fonts.advance(font, px, ch);
        previous = Some(ch);
    }
    pen
}
