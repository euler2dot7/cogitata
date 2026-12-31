//! A small picture to know a book by in a list.

use std::path::Path;

use cogitata_render::{decode_scaled, decode_size, Canvas, Theme};

use crate::reading::Reading;
use crate::view::View;
use crate::wire::record;

/// Paint the picture of a book: its cover, if it names one, or else its
/// first page. What the book is called and by whom comes back; `None`
/// if the file is no book that can be read.
pub fn cover(path: &Path, name: &str, pixels: &mut [u32], width: u32, height: u32) -> Option<String> {
    if width == 0 || height == 0 {
        return None;
    }
    // A page as a phone shows it, made small: 360 points across.
    let view = View {
        width,
        height,
        density: width as f32 / 360.0,
        theme: 0,
        text_size: 18.0,
        spacing: 0,
        margins: 0,
        typeface: 0,
        insets: [0.0; 4],
        align: 1,
        hyphens: true,
        trim: false,
        fit_width: false,
        scroll: false,
        columns: 1,
        foot: true,
    };
    let mut reading = Reading::open(path, name, None, view, None, "", false).ok()?;
    let told = record(&[reading.title(), reading.session.metadata().authors.join(", ")]);
    let own = reading.session.book().cover().and_then(|picture| {
        let (natural_width, natural_height) = decode_size(&picture)?;
        // As large as fits, in its own proportions.
        let scale = (width as f32 / natural_width as f32).min(height as f32 / natural_height as f32);
        let (w, h) =
            ((natural_width as f32 * scale).round() as u32, (natural_height as f32 * scale).round() as u32);
        decode_scaled(&picture, w.clamp(1, width), h.clamp(1, height))
    });
    match own {
        Some(picture) => {
            let mut canvas = Canvas::new(pixels, width, height)?;
            canvas.clear(Theme::LIGHT.background);
            let (x, y) = ((width - picture.width()) / 2, (height - picture.height()) / 2);
            canvas.draw_bitmap(&picture, x as i32, y as i32);
        }
        None => {
            reading.paint(pixels, width, height).then_some(())?;
        }
    }
    Some(told)
}
