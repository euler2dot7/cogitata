use crate::bitmap::Bitmap;
use crate::theme::Color;

/// How the colours of a pixel lie in its 32 bits. Whoever shows the
/// pixels says which it wants; painted so from the first, they need not
/// be gone through once more to be put in another order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PixelOrder {
    /// `0x00RRGGBB`: what the buffer of a window takes.
    #[default]
    Rgb,
    /// Red in the lowest byte, then green, then blue, and every bit of
    /// the highest byte set: the bytes red, green, blue, alpha of an
    /// opaque Android bitmap, on processors that keep the lowest byte
    /// first (all that Android runs on).
    Rgba,
}

impl PixelOrder {
    /// A colour as a pixel in this order.
    pub fn of(self, color: Color) -> u32 {
        match self {
            PixelOrder::Rgb => color.to_pixel(),
            PixelOrder::Rgba => {
                0xFF00_0000 | u32::from(color.2) << 16 | u32::from(color.1) << 8 | u32::from(color.0)
            }
        }
    }

    /// A pixel of `0x00RRGGBB` in this order.
    pub fn from_rgb(self, pixel: u32) -> u32 {
        match self {
            PixelOrder::Rgb => pixel,
            PixelOrder::Rgba => {
                0xFF00_0000 | (pixel & 0x0000_FF00) | ((pixel & 0xFF) << 16) | ((pixel >> 16) & 0xFF)
            }
        }
    }
}

/// A borrowed pixel buffer, row by row: of `0x00RRGGBB` values, unless
/// another order is asked for ([`Canvas::new_as`]).
///
/// Every operation clips to the buffer, so callers may draw partly or
/// wholly outside it.
#[derive(Debug)]
pub struct Canvas<'a> {
    pixels: &'a mut [u32],
    width: u32,
    height: u32,
    order: PixelOrder,
}

impl<'a> Canvas<'a> {
    /// Wrap a buffer. Returns `None` if it is too small for the size.
    pub fn new(pixels: &'a mut [u32], width: u32, height: u32) -> Option<Self> {
        Self::new_as(pixels, width, height, PixelOrder::Rgb)
    }

    /// Wrap a buffer whose pixels are to be in another order than a
    /// window's. Colours are given as ever; only what is copied in as
    /// pixels ([`Canvas::blit`]) must be in that order already.
    pub fn new_as(pixels: &'a mut [u32], width: u32, height: u32, order: PixelOrder) -> Option<Self> {
        (pixels.len() >= width as usize * height as usize).then_some(Self { pixels, width, height, order })
    }

    /// The order the pixels of this canvas are in.
    pub fn order(&self) -> PixelOrder {
        self.order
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
        Canvas { pixels: &mut self.pixels[from..to], width: self.width, height, order: self.order }
    }

    pub fn clear(&mut self, color: Color) {
        self.pixels.fill(self.order.of(color));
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
        let pixel = self.order.of(color);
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
        let color = self.order.of(color);
        for row in y0..y1 {
            let mask_row = (row as i64 - i64::from(y)) as usize * width as usize;
            let mask_start = mask_row + (x0 as i64 - i64::from(x)) as usize;
            let mask = &coverage[mask_start..mask_start + (x1 - x0)];
            let start = row * self.width as usize;
            for (pixel, &alpha) in self.pixels[start + x0..start + x1].iter_mut().zip(mask) {
                match alpha {
                    0 => {}
                    255 => *pixel = color,
                    _ => *pixel = blend(*pixel, color, u32::from(alpha)),
                }
            }
        }
    }

    /// Copy opaque pixels (in the order of this canvas, `width` to a row) with their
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
        let color = self.order.of(color);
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
                let color = self.order.of(Color(rgba[0], rgba[1], rgba[2]));
                match rgba[3] {
                    0 => {}
                    255 => *pixel = color,
                    alpha => *pixel = blend(*pixel, color, u32::from(alpha)),
                }
            }
        }
    }
}

/// `dst + (src - dst) * alpha / 255` per channel, with rounding. Both
/// are pixels of one order, whichever it is: the three colours are
/// blended each where it lies, and the highest byte is the source's.
fn blend(dst: u32, src: u32, alpha: u32) -> u32 {
    let channel = |shift: u32| {
        let (d, s) = ((dst >> shift) & 0xFF, (src >> shift) & 0xFF);
        ((d * (255 - alpha) + s * alpha + 127) / 255) << shift
    };
    (src & 0xFF00_0000) | channel(16) | channel(8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color(255, 0, 0);

    #[test]
    fn a_canvas_in_another_order_holds_the_same_picture() {
        // Everything a canvas can do, on one of each order: the pixels of the one are those of
        // the other, each put in its order - as if they had been gone through afterwards.
        let scene = |canvas: &mut Canvas<'_>| {
            let order = canvas.order();
            canvas.clear(Color(250, 240, 230));
            canvas.fill_rect(1, 1, 5, 3, Color(10, 120, 200));
            canvas.blend_mask(2, 0, 3, 2, &[0, 255, 128, 64, 1, 254], Color(200, 30, 90));
            canvas.tint_rect(0, 2, 8, 2, Color(255, 220, 0), 120);
            let source: Vec<u32> = (0..6u8).map(|n| order.of(Color(n * 40, 255 - n * 40, n))).collect();
            canvas.blit(&source, 3, 4, 3);
            canvas.blit_part(&source, 3, (1, 0, 2, 2), 0, 4);
            let rgba = vec![255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 0, 9, 8, 7, 200];
            canvas.draw_bitmap(&Bitmap::from_rgba(2, 2, rgba).unwrap(), 6, 0);
            canvas.rows(4, 2).fill_rect(7, 0, 1, 9, Color(1, 2, 3));
        };
        let mut rgb = vec![0u32; 8 * 6];
        scene(&mut Canvas::new(&mut rgb, 8, 6).unwrap());
        let mut rgba = vec![0u32; 8 * 6];
        scene(&mut Canvas::new_as(&mut rgba, 8, 6, PixelOrder::Rgba).unwrap());
        let put: Vec<u32> = rgb.iter().map(|pixel| PixelOrder::Rgba.from_rgb(*pixel)).collect();
        assert_eq!(rgba, put);
        // In memory that is the bytes red, green, blue, alpha, opaque.
        assert_eq!(PixelOrder::Rgba.of(Color(1, 2, 3)).to_le_bytes(), [1, 2, 3, 255]);
        assert_eq!(PixelOrder::Rgb.of(Color(1, 2, 3)), 0x0001_0203);
        assert_eq!(PixelOrder::Rgb.from_rgb(0x0001_0203), 0x0001_0203);
        assert!(rgba.iter().all(|pixel| pixel >> 24 == 0xFF) && rgb.iter().all(|pixel| pixel >> 24 == 0));
    }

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
