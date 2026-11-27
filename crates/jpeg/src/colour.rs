//! The planes of the components made into the pixels of the picture.

use crate::frame::{Colours, Frame};
use crate::scan::{Layout, Plane};
use crate::Picture;

/// Put the picture together from the planes of its components. A plane
/// coarser than the picture (a component stored so coarsely that even
/// whole blocks do not make it up) has each of its samples stand for
/// several pixels.
pub(crate) fn assemble(frame: &Frame, planes: &[Plane], layout: &Layout) -> Picture {
    let (width, height) = (frame.width.div_ceil(layout.by), frame.height.div_ceil(layout.by));
    let side = 8 / layout.by;
    // For each component: which of its samples each column of the
    // picture takes, and how to find the row.
    let columns: Vec<Vec<usize>> = frame
        .components
        .iter()
        .map(|component| {
            let (blocks, wide) = (layout.blocks(component).0, layout.block_size(component).0);
            (0..width).map(|x| x * blocks * wide / (layout.unit_across * side)).collect()
        })
        .collect();
    let row = |index: usize, y: usize| {
        let component = &frame.components[index];
        let (blocks, high) = (layout.blocks(component).1, layout.block_size(component).1);
        let plane = &planes[index];
        let start = (y * blocks * high / (layout.unit_down * side)) * plane.width;
        &plane.data[start..start + plane.width]
    };

    if frame.colours == Colours::Grey {
        let mut data = Vec::with_capacity(width * height);
        for y in 0..height {
            data.extend_from_slice(&row(0, y)[..width]);
        }
        return Picture { width: width as u32, height: height as u32, channels: 1, data };
    }

    let mut data = vec![0u8; width * height * 3];
    let tables = Tables::new();
    // A plane as fine as the picture gives its samples one after
    // another; a coarser one, by the column.
    let direct = columns.iter().all(|columns| columns.last().is_none_or(|&last| last + 1 == width));
    for (y, out) in data.chunks_exact_mut(width * 3).enumerate() {
        let (first, second, third) = (row(0, y), row(1, y), row(2, y));
        let pixels = out.as_chunks_mut::<3>().0.iter_mut();
        match (frame.colours, direct) {
            (Colours::Rgb, _) => {
                let samples = columns[0].iter().zip(&columns[1]).zip(&columns[2]);
                for (pixel, ((&a, &b), &c)) in pixels.zip(samples) {
                    *pixel = [first[a], second[b], third[c]];
                }
            }
            (_, true) => {
                let samples = first[..width].iter().zip(&second[..width]).zip(&third[..width]);
                for (pixel, ((&y, &cb), &cr)) in pixels.zip(samples) {
                    *pixel = tables.rgb(y, cb, cr);
                }
            }
            (_, false) => {
                let samples = columns[0].iter().zip(&columns[1]).zip(&columns[2]);
                for (pixel, ((&a, &b), &c)) in pixels.zip(samples) {
                    *pixel = tables.rgb(first[a], second[b], third[c]);
                }
            }
        }
    }
    Picture { width: width as u32, height: height as u32, channels: 3, data }
}

/// Brightness and two colour differences as red, green and blue, the
/// way JPEG files define them - by tables: what each colour difference
/// adds to each colour (in 65536ths, for green, which takes both), and
/// what a sum that may lie outside a byte comes to as one.
struct Tables {
    red: [i32; 256],
    blue: [i32; 256],
    green_cb: [i32; 256],
    green_cr: [i32; 256],
    /// For sums from -256 to 511.
    held: [u8; 768],
}

impl Tables {
    fn new() -> Self {
        let scaled = |factor: i32, half: i32| {
            let mut table = [0i32; 256];
            for (value, entry) in table.iter_mut().enumerate() {
                *entry = factor * (value as i32 - 128) + half;
            }
            table
        };
        let mut held = [0u8; 768];
        for (sum, entry) in held.iter_mut().enumerate() {
            *entry = (sum as i32 - 256).clamp(0, 255) as u8;
        }
        let whole = |table: [i32; 256]| table.map(|value| value >> 16);
        Self {
            red: whole(scaled(91_881, 1 << 15)),
            blue: whole(scaled(116_130, 1 << 15)),
            green_cb: scaled(-22_554, 1 << 15),
            green_cr: scaled(-46_802, 0),
            held,
        }
    }

    #[inline]
    fn rgb(&self, y: u8, cb: u8, cr: u8) -> [u8; 3] {
        let (y, cb, cr) = (i32::from(y), usize::from(cb), usize::from(cr));
        let held = |sum: i32| self.held[(sum + 256).clamp(0, 767) as usize];
        [
            held(y + self.red[cr]),
            held(y + ((self.green_cb[cb] + self.green_cr[cr]) >> 16)),
            held(y + self.blue[cb]),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_those_of_the_definition() {
        let tables = Tables::new();
        let rgb = |y, cb, cr| tables.rgb(y, cb, cr);
        // The definition, worked out for every colour that can be stored.
        for y in (0..=255u8).step_by(5) {
            for cb in (0..=255u8).step_by(3) {
                for cr in (0..=255u8).step_by(3) {
                    let (l, b, r) = (f64::from(y), f64::from(cb) - 128.0, f64::from(cr) - 128.0);
                    let exact = [l + 1.402 * r, l - 0.344_136 * b - 0.714_136 * r, l + 1.772 * b];
                    let got = rgb(y, cb, cr);
                    for (channel, value) in exact.into_iter().enumerate() {
                        let expected = value.round().clamp(0.0, 255.0) as i32;
                        assert!((i32::from(got[channel]) - expected).abs() <= 1, "{y} {cb} {cr}: {got:?}");
                    }
                }
            }
        }
        assert_eq!(rgb(128, 128, 128), [128, 128, 128]);
        assert_eq!(rgb(255, 128, 128), [255, 255, 255]);
        assert_eq!(rgb(0, 128, 128), [0, 0, 0]);
        // Pure red, green and blue, as they are stored.
        assert_eq!(rgb(76, 85, 255), [254, 0, 0]);
        assert_eq!(rgb(150, 44, 21), [0, 255, 1]);
        assert_eq!(rgb(29, 255, 107), [0, 0, 254]);
    }
}
