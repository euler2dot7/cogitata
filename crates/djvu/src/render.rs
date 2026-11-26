//! Putting a page's layers together, at the size it is shown at.
//!
//! The print is the mask: black-and-white, at the scan's full
//! resolution. Shown smaller, each pixel of the result covers several
//! of the mask's, and how many of those are black gives it a shade -
//! which is what makes small print readable. Behind the print lies the
//! background picture, if the page has one; the ink has the colour the
//! foreground gives it.

use crate::document::{Foreground, Layers};
use crate::iw44::Pixmap;
use crate::jb2::Mask;

/// Change the size of a picture of `channels` bytes per pixel. Made
/// smaller, every result pixel is the average of the pixels it covers;
/// made larger, pixels are blended with their neighbours.
pub(crate) fn resample(
    source: &[u8],
    (width, height): (usize, usize),
    channels: usize,
    (to_width, to_height): (usize, usize),
) -> Vec<u8> {
    let mut out = vec![0u8; to_width * to_height * channels];
    if width == 0 || height == 0 || source.len() < width * height * channels {
        return out;
    }
    if to_width >= width && to_height >= height {
        // Larger: between the four nearest pixels.
        for y in 0..to_height {
            let at =
                ((y as f32 + 0.5) * height as f32 / to_height as f32 - 0.5).clamp(0.0, (height - 1) as f32);
            let (y0, fy) = (at as usize, (at.fract() * 256.0) as u32);
            let y1 = (y0 + 1).min(height - 1);
            for x in 0..to_width {
                let at =
                    ((x as f32 + 0.5) * width as f32 / to_width as f32 - 0.5).clamp(0.0, (width - 1) as f32);
                let (x0, fx) = (at as usize, (at.fract() * 256.0) as u32);
                let x1 = (x0 + 1).min(width - 1);
                for channel in 0..channels {
                    let pixel = |x: usize, y: usize| u32::from(source[(y * width + x) * channels + channel]);
                    let top = pixel(x0, y0) * (256 - fx) + pixel(x1, y0) * fx;
                    let bottom = pixel(x0, y1) * (256 - fx) + pixel(x1, y1) * fx;
                    out[(y * to_width + x) * channels + channel] =
                        ((top * (256 - fy) + bottom * fy + (1 << 15)) >> 16) as u8;
                }
            }
        }
        return out;
    }
    // Smaller: sum the columns of each row into the result's columns,
    // and the rows that fall into one result row together.
    let columns: Vec<usize> = (0..=to_width).map(|x| x * width / to_width).collect();
    let mut sums = vec![0u32; to_width * channels];
    for y in 0..to_height {
        let (from, to) =
            (y * height / to_height, ((y + 1) * height / to_height).max(y * height / to_height + 1));
        sums.fill(0);
        for row in from..to.min(height) {
            let line = &source[row * width * channels..(row + 1) * width * channels];
            for x in 0..to_width {
                let (left, right) = (columns[x], columns[x + 1].max(columns[x] + 1).min(width));
                if channels == 1 {
                    sums[x] += line[left..right].iter().map(|&value| u32::from(value)).sum::<u32>();
                } else {
                    for pixel in line[left * channels..right * channels].chunks_exact(channels) {
                        for (sum, &value) in sums[x * channels..].iter_mut().zip(pixel) {
                            *sum += u32::from(value);
                        }
                    }
                }
            }
        }
        let rows = (to.min(height) - from) as u32;
        for x in 0..to_width {
            let count = (columns[x + 1].max(columns[x] + 1).min(width) - columns[x]) as u32 * rows;
            for channel in 0..channels {
                out[(y * to_width + x) * channels + channel] =
                    ((sums[x * channels + channel] + count / 2) / count) as u8;
            }
        }
    }
    out
}

/// How much of each pixel of a `width` x `height` picture of the page
/// is ink: 0 none, 255 all.
fn ink_coverage(mask: &Mask, width: usize, height: usize) -> Vec<u8> {
    let (mask_width, mask_height) = (mask.width.max(0) as usize, mask.height.max(0) as usize);
    let smaller = width <= mask_width && height <= mask_height;
    let mut ink = if smaller && mask_width > 0 && mask_height > 0 {
        // Smaller than the scan, as nearly always: count, for every
        // pixel of the result, the black pixels of the scan that fall
        // into it. Only the ink is visited - a few per cent of a page.
        let column: Vec<u32> = (0..mask_width).map(|x| (x * width / mask_width) as u32).collect();
        let mut counts = vec![0u16; width * height];
        for placed in &mask.placed {
            let bitmap = &placed.bitmap;
            let from = placed.left.max(0);
            let to = (placed.left + bitmap.width).min(mask.width);
            for row in 0..bitmap.height {
                let y = placed.bottom + row;
                if y < 0 || y >= mask.height || from >= to {
                    continue;
                }
                // The scan's rows count from the bottom.
                let line = (mask_height - 1 - y as usize) * height / mask_height * width;
                let source = &bitmap.pixels[(row * bitmap.width + from - placed.left) as usize..]
                    [..(to - from) as usize];
                for (x, &black) in (from as usize..).zip(source) {
                    if black != 0 {
                        let count = &mut counts[line + column[x] as usize];
                        *count = count.saturating_add(1);
                    }
                }
            }
        }
        // How many pixels of the scan each result pixel covers.
        let across: Vec<u32> = {
            let mut sizes = vec![0u32; width];
            column.iter().for_each(|&x| sizes[x as usize] += 1);
            sizes
        };
        let mut down = vec![0u32; height];
        (0..mask_height).for_each(|y| down[y * height / mask_height] += 1);
        let mut ink = Vec::with_capacity(width * height);
        for (y, row) in counts.chunks_exact(width).enumerate() {
            ink.extend(row.iter().zip(&across).map(|(&count, &columns)| {
                // Shapes laid over each other count twice: no more than all.
                let area = (columns * down[y]).max(1);
                (u32::from(count).min(area) * 255 / area) as u8
            }));
        }
        ink
    } else {
        let mut pixels = mask.pixels();
        pixels.iter_mut().for_each(|pixel| *pixel *= 255);
        resample(&pixels, (mask_width, mask_height), 1, (width, height))
    };
    // Shown smaller, thin strokes would fade to grey: darken the
    // half-covered pixels, as ink spreads on paper.
    for value in &mut ink {
        let clear = 255 - u32::from(*value);
        *value = (255 - clear * clear / 255) as u8;
    }
    ink
}

/// Draw a page at `width` x `height`: three bytes (red, green, blue)
/// per pixel, the first row at the top.
pub(crate) fn render(layers: &Layers, width: usize, height: usize) -> Vec<u8> {
    let size = (width, height);
    // How much of each pixel is ink.
    let ink = layers.mask.as_ref().map(|mask| ink_coverage(mask, width, height));
    let scaled = |picture: &Pixmap| resample(&picture.rgb, (picture.width, picture.height), 3, size);
    let mut page = match &layers.background {
        Some(background) => scaled(background),
        None => vec![255u8; width * height * 3],
    };
    let Some(ink) = ink else {
        return page;
    };
    // The colour of the ink, place by place - black unless said.
    let colour: Option<Vec<u8>> = match (&layers.foreground, &layers.mask) {
        (Foreground::Picture(picture), _) => Some(scaled(picture)),
        (Foreground::Palette { colours, of_shape }, Some(mask)) if !colours.is_empty() => {
            // Each shape has a colour: fill the box of each with it.
            let mut colour = vec![0u8; width * height * 3];
            let (sx, sy) =
                (width as f32 / mask.width.max(1) as f32, height as f32 / mask.height.max(1) as f32);
            for (index, placed) in mask.placed.iter().enumerate() {
                let which = of_shape.get(index).map_or(0, |&which| usize::from(which));
                let Some(rgb) = colours.get(which) else { continue };
                let top = mask.height - placed.bottom - placed.bitmap.height;
                let (x0, x1) = (
                    (placed.left as f32 * sx).floor().max(0.0) as usize,
                    (((placed.left + placed.bitmap.width) as f32 * sx).ceil() as usize).min(width),
                );
                let (y0, y1) = (
                    (top as f32 * sy).floor().max(0.0) as usize,
                    (((top + placed.bitmap.height) as f32 * sy).ceil() as usize).min(height),
                );
                for y in y0..y1 {
                    for pixel in
                        colour[(y * width + x0.min(width)) * 3..(y * width + x1) * 3].as_chunks_mut::<3>().0
                    {
                        pixel.copy_from_slice(rgb);
                    }
                }
            }
            Some(colour)
        }
        _ => None,
    };
    for (index, (pixel, &amount)) in page.as_chunks_mut::<3>().0.iter_mut().zip(&ink).enumerate() {
        if amount == 0 {
            continue;
        }
        let amount = u32::from(amount);
        for (channel, value) in pixel.iter_mut().enumerate() {
            let ink = colour.as_ref().map_or(0, |colour| u32::from(colour[index * 3 + channel]));
            *value = ((u32::from(*value) * (255 - amount) + ink * amount + 127) / 255) as u8;
        }
    }
    page
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::jb2::{Bitmap, Placed};

    #[test]
    fn resampling_averages_down_and_blends_up() {
        // 4 x 2 to 2 x 1: each result pixel averages a 2 x 2 block.
        assert_eq!(resample(&[0, 0, 255, 255, 0, 100, 255, 255], (4, 2), 1, (2, 1)), [25, 255]);
        // Colour keeps its channels apart.
        assert_eq!(resample(&[10, 20, 30, 30, 40, 50], (2, 1), 3, (1, 1)), [20, 30, 40]);
        // Twice as wide: the ends stay, the middle blends.
        let wide = resample(&[0, 200], (2, 1), 1, (4, 1));
        assert_eq!((wide[0], wide[3]), (0, 200));
        assert!(wide[1] < wide[2] && wide[1] > 0 && wide[2] < 200);
        assert_eq!(resample(&[], (0, 0), 1, (2, 2)), [0; 4]);
    }

    fn page(mask: Option<Mask>, background: Option<Pixmap>, foreground: Foreground) -> Layers {
        Layers { mask, background, foreground }
    }

    #[test]
    fn layers_come_together() {
        // A mask with its left half black.
        let bitmap = Rc::new(Bitmap { width: 2, height: 2, pixels: vec![1; 4] });
        let mask = || Mask {
            width: 4,
            height: 2,
            placed: vec![Placed { bitmap: Rc::clone(&bitmap), left: 0, bottom: 0 }],
        };
        // Black on white.
        let plain = render(&page(Some(mask()), None, Foreground::Black), 4, 2);
        assert_eq!(&plain[..12], [0, 0, 0, 0, 0, 0, 255, 255, 255, 255, 255, 255]);
        // Shown at half the width: the first pixel is all ink, the second none.
        assert_eq!(render(&page(Some(mask()), None, Foreground::Black), 2, 1), [0, 0, 0, 255, 255, 255]);
        // Red ink on a blue background.
        let blue = Pixmap { width: 1, height: 1, rgb: vec![0, 0, 255] };
        let red = Foreground::Palette { colours: vec![[255, 0, 0]], of_shape: vec![0] };
        let coloured = render(&page(Some(mask()), Some(blue.clone()), red), 4, 2);
        assert_eq!((&coloured[..3], &coloured[9..12]), (&[255, 0, 0][..], &[0, 0, 255][..]));
        // No mask: the background alone; nothing at all: white paper.
        assert_eq!(render(&page(None, Some(blue), Foreground::Black), 1, 1), [0, 0, 255]);
        assert_eq!(render(&page(None, None, Foreground::Black), 1, 1), [255; 3]);
    }
}
