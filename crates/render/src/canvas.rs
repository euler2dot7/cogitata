use crate::bitmap::Bitmap;
use crate::theme::Color;

/// A borrowed pixel buffer of `0x00RRGGBB` values, row by row.
///
/// Every operation clips to the buffer, so callers may draw partly or
/// wholly outside it.
#[derive(Debug)]
pub struct Canvas<'a> {
    pixels: &'a mut [u32],
    width: u32,
    height: u32,
}

impl<'a> Canvas<'a> {
    /// Wrap a buffer. Returns `None` if it is too small for the size.
    pub fn new(pixels: &'a mut [u32], width: u32, height: u32) -> Option<Self> {
        (pixels.len() >= width as usize * height as usize).then_some(Self { pixels, width, height })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Some rows of the canvas - `height` of them from `top` on - as a
    /// canvas of their own: what is painted there cannot leave them.
    pub fn rows(&mut self, top: u32, height: u32) -> Canvas<'_> {
        let top = top.min(self.height);
        let height = height.min(self.height - top);
        let (from, to) = (top as usize * self.width as usize, (top + height) as usize * self.width as usize);
        Canvas { pixels: &mut self.pixels[from..to], width: self.width, height }
    }

    pub fn clear(&mut self, color: Color) {
        self.pixels.fill(color.to_pixel());
    }

    /// Clip a rectangle to the canvas: `(x0, y0, x1, y1)`, or `None` if
    /// nothing is visible.
    fn clip(&self, x: i32, y: i32, width: u32, height: u32) -> Option<(usize, usize, usize, usize)> {
        let x0 = x.max(0) as i64;
        let y0 = y.max(0) as i64;
        let x1 = (i64::from(x) + i64::from(width)).min(i64::from(self.width));
        let y1 = (i64::from(y) + i64::from(height)).min(i64::from(self.height));
        (x0 < x1 && y0 < y1).then_some((x0 as usize, y0 as usize, x1 as usize, y1 as usize))
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, width: u32, height: u32, color: Color) {
        let Some((x0, y0, x1, y1)) = self.clip(x, y, width, height) else {
            return;
        };
        let pixel = color.to_pixel();
        for row in y0..y1 {
            let start = row * self.width as usize;
            self.pixels[start + x0..start + x1].fill(pixel);
        }
    }

    /// Paint `color` through an 8-bit coverage mask (a glyph).
    pub fn blend_mask(&mut self, x: i32, y: i32, width: u32, height: u32, coverage: &[u8], color: Color) {
        if coverage.len() < width as usize * height as usize {
            return;
        }
        let Some((x0, y0, x1, y1)) = self.clip(x, y, width, height) else {
            return;
        };
        for row in y0..y1 {
            let mask_row = (row as i64 - i64::from(y)) as usize * width as usize;
            let mask_start = mask_row + (x0 as i64 - i64::from(x)) as usize;
            let mask = &coverage[mask_start..mask_start + (x1 - x0)];
            let start = row * self.width as usize;
            for (pixel, &alpha) in self.pixels[start + x0..start + x1].iter_mut().zip(mask) {
                match alpha {
                    0 => {}
                    255 => *pixel = color.to_pixel(),
                    _ => *pixel = blend(*pixel, color, u32::from(alpha)),
                }
            }
        }
    }

    /// Copy opaque pixels (`0x00RRGGBB`, `width` to a row) with their
    /// top-left corner at `(x, y)`.
    pub fn blit(&mut self, source: &[u32], width: u32, x: i32, y: i32) {
        let height = if width == 0 { 0 } else { (source.len() / width as usize) as u32 };
        self.blit_part(source, width, (0, 0, width, height), x, y);
    }

    /// Copy a rectangle (`left`, `top`, `width`, `height`) out of opaque
    /// pixels that are `source_width` to a row, to `(x, y)`.
    pub fn blit_part(
        &mut self,
        source: &[u32],
        source_width: u32,
        part: (u32, u32, u32, u32),
        x: i32,
        y: i32,
    ) {
        let (left, top, width, height) = part;
        let rows = if source_width == 0 { 0 } else { (source.len() / source_width as usize) as u32 };
        let width = width.min(source_width.saturating_sub(left));
        let height = height.min(rows.saturating_sub(top));
        let Some((x0, y0, x1, y1)) = self.clip(x, y, width, height) else {
            return;
        };
        for row in y0..y1 {
            let source_row = (row as i64 - i64::from(y)) as usize + top as usize;
            let from =
                source_row * source_width as usize + left as usize + (x0 as i64 - i64::from(x)) as usize;
            let start = row * self.width as usize;
            self.pixels[start + x0..start + x1].copy_from_slice(&source[from..from + (x1 - x0)]);
        }
    }

    /// Lay a colour over a rectangle, `alpha` (0 to 255) strong: what
    /// is under it shows through.
    pub fn tint_rect(&mut self, x: i32, y: i32, width: u32, height: u32, color: Color, alpha: u8) {
        let Some((x0, y0, x1, y1)) = self.clip(x, y, width, height) else {
            return;
        };
        for row in y0..y1 {
            let start = row * self.width as usize;
            for pixel in &mut self.pixels[start + x0..start + x1] {
                *pixel = blend(*pixel, color, u32::from(alpha));
            }
        }
    }

    /// Draw an RGBA bitmap with its top-left corner at `(x, y)`.
    pub fn draw_bitmap(&mut self, bitmap: &Bitmap, x: i32, y: i32) {
        let Some((x0, y0, x1, y1)) = self.clip(x, y, bitmap.width(), bitmap.height()) else {
            return;
        };
        let source = bitmap.rgba();
        for row in y0..y1 {
            let src_row = (row as i64 - i64::from(y)) as usize * bitmap.width() as usize;
            let src_start = (src_row + (x0 as i64 - i64::from(x)) as usize) * 4;
            let src = &source[src_start..src_start + (x1 - x0) * 4];
            let start = row * self.width as usize;
            for (pixel, rgba) in self.pixels[start + x0..start + x1].iter_mut().zip(src.as_chunks::<4>().0) {
                let color = Color(rgba[0], rgba[1], rgba[2]);
                match rgba[3] {
                    0 => {}
                    255 => *pixel = color.to_pixel(),
                    alpha => *pixel = blend(*pixel, color, u32::from(alpha)),
                }
            }
        }
    }
}

/// `dst + (src - dst) * alpha / 255` per channel, with rounding.
fn blend(dst: u32, src: Color, alpha: u32) -> u32 {
    let channel = |shift: u32, value: u8| {
        let d = (dst >> shift) & 0xFF;
        ((d * (255 - alpha) + u32::from(value) * alpha + 127) / 255) << shift
    };
    channel(16, src.0) | channel(8, src.1) | channel(0, src.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color(255, 0, 0);

    #[test]
    fn rows_are_a_canvas_that_keeps_what_is_painted_inside_them() {
        let mut pixels = vec![0u32; 4 * 5];
        let mut canvas = Canvas::new(&mut pixels, 4, 5).unwrap();
        let mut band = canvas.rows(1, 2);
        assert_eq!((band.width(), band.height()), (4, 2));
        // Painted larger than the band: only the band takes it.
        band.fill_rect(-3, -3, 20, 20, Color(0, 0, 1));
        assert_eq!(pixels[..4], [0; 4]);
        assert_eq!(pixels[4..12], [1; 8]);
        assert_eq!(pixels[12..], [0; 8]);
        // Rows asked for beyond the canvas are not there.
        let mut canvas = Canvas::new(&mut pixels, 4, 5).unwrap();
        assert_eq!((canvas.rows(4, 9).height(), canvas.rows(7, 2).height()), (1, 0));
    }

    #[test]
    fn fill_rect_clips_to_the_canvas() {
        let mut pixels = vec![0u32; 12];
        let mut canvas = Canvas::new(&mut pixels, 4, 3).unwrap();
        canvas.fill_rect(-2, -1, 4, 3, RED);
        canvas.fill_rect(3, 2, 100, 100, RED);
        canvas.fill_rect(10, 10, 5, 5, RED);
        canvas.fill_rect(i32::MAX, i32::MIN, u32::MAX, u32::MAX, RED);
        let r = RED.to_pixel();
        assert_eq!(pixels, [r, r, 0, 0, r, r, 0, 0, 0, 0, 0, r]);
    }

    #[test]
    fn blend_mask_mixes_by_coverage() {
        let mut pixels = vec![0x00FF_FFFFu32; 4];
        let mut canvas = Canvas::new(&mut pixels, 4, 1).unwrap();
        // Mask is 3 wide, placed at x = 2: the last column is clipped.
        canvas.blend_mask(2, 0, 3, 1, &[255, 128, 255], Color(0, 0, 0));
        canvas.blend_mask(0, 0, 1, 1, &[0], Color(0, 0, 0));
        assert_eq!(pixels, [0x00FF_FFFF, 0x00FF_FFFF, 0, 0x007F_7F7F]);
    }

    #[test]
    fn rejects_short_buffers() {
        let mut pixels = vec![0u32; 5];
        assert!(Canvas::new(&mut pixels, 3, 2).is_none());
    }
}
