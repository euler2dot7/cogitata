//! Small anti-aliased shapes: the icons of the top bar and the bookmark
//! ribbon.
//!
//! A shape is a predicate over points ("is this point inside?"). It is
//! sampled 4x4 times per pixel into a coverage mask and painted like a
//! glyph, so edges are smooth at any display scale and no image files or
//! icon fonts are needed.

use cogitata_render::{Canvas, Color};

/// Samples per pixel along each axis.
const SAMPLES: usize = 4;
/// Icons are designed in a box of this many units; one unit is one
/// logical pixel.
pub const ICON_BOX: f32 = 20.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// A window with its side panel filled.
    Sidebar,
    /// A bookmark ribbon, outlined or solid.
    Bookmark { solid: bool },
    /// Three dots, one above another: the menu.
    More,
    /// A pin, pushed in (solid) or not.
    Pin { solid: bool },
    /// A folder.
    Folder,
    /// A sheet with lines on it: a book's file.
    Page,
    /// An arrow up: the folder this one is in.
    Up,
    /// An arrow to the left: back to a list.
    Back,
}

/// Paint the shape `inside` in the box at (`x`, `y`) of `width` x `height`
/// pixels. The predicate gets points relative to the box's corner.
pub fn fill_shape(
    canvas: &mut Canvas<'_>,
    (x, y): (f32, f32),
    (width, height): (f32, f32),
    color: Color,
    inside: impl Fn(f32, f32) -> bool,
) {
    let (left, top) = (x.floor(), y.floor());
    let columns = ((x + width).ceil() - left).max(0.0) as usize;
    let rows = ((y + height).ceil() - top).max(0.0) as usize;
    let step = 1.0 / SAMPLES as f32;
    let mut coverage = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let mut hits = 0;
            for sample_y in 0..SAMPLES {
                let point_y = top + row as f32 + (sample_y as f32 + 0.5) * step - y;
                for sample_x in 0..SAMPLES {
                    let point_x = left + column as f32 + (sample_x as f32 + 0.5) * step - x;
                    hits += usize::from(inside(point_x, point_y));
                }
            }
            coverage.push((hits * 255 / (SAMPLES * SAMPLES)) as u8);
        }
    }
    canvas.blend_mask(left as i32, top as i32, columns as u32, rows as u32, &coverage, color);
}

/// Whether a point is in the rectangle `x0..x1` x `y0..y1` with corners
/// rounded by `radius`.
pub fn in_rounded_rect(x: f32, y: f32, (x0, y0, x1, y1): (f32, f32, f32, f32), radius: f32) -> bool {
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let dx = (x0 + radius - x).max(x - (x1 - radius)).max(0.0);
    let dy = (y0 + radius - y).max(y - (y1 - radius)).max(0.0);
    dx * dx + dy * dy <= radius * radius
}

/// Whether a point is in a ribbon `x0..x1` x `y0..y1` whose bottom edge is
/// notched upwards by `notch` in the middle.
pub fn in_ribbon(x: f32, y: f32, (x0, y0, x1, y1): (f32, f32, f32, f32), notch: f32) -> bool {
    let half = (x1 - x0) / 2.0;
    let from_middle = (x - (x0 + half)).abs();
    from_middle <= half && y >= y0 && y <= y1 - notch * (1.0 - from_middle / half)
}

/// Draw an icon centred on (`cx`, `cy`).
pub fn draw_icon(canvas: &mut Canvas<'_>, icon: Icon, (cx, cy): (f32, f32), scale: f32, color: Color) {
    let size = ICON_BOX * scale;
    let corner = ((cx - size / 2.0).round(), (cy - size / 2.0).round());
    fill_shape(canvas, corner, (size, size), color, |x, y| {
        let (x, y) = (x / scale, y / scale);
        match icon {
            Icon::Sidebar => {
                let frame = in_rounded_rect(x, y, (2.5, 4.0, 17.5, 16.0), 2.2);
                let hollow = in_rounded_rect(x, y, (3.9, 5.4, 16.1, 14.6), 0.9);
                frame && (!hollow || x <= 8.2)
            }
            Icon::Bookmark { solid } => {
                let ribbon = in_ribbon(x, y, (5.5, 3.0, 14.5, 17.0), 4.0);
                // The hollow follows the outline at stroke distance.
                let hollow = in_ribbon(x, y + 1.9, (6.9, 6.3, 13.1, 17.0), 4.0 * 3.1 / 4.5);
                ribbon && (solid || !hollow)
            }
            Icon::More => [5.0, 10.0, 15.0].iter().any(|&dot| (x - 10.0).hypot(y - dot) <= 1.55),
            Icon::Pin { solid } => {
                // A round head on a short needle.
                let head = (x - 10.0).hypot(y - 7.6);
                let needle = (x - 10.0).abs() <= 0.7 && (11.0..=17.0).contains(&y);
                (head <= 4.4 && (solid || head >= 3.0)) || needle
            }
            Icon::Folder => {
                let tab = in_rounded_rect(x, y, (3.0, 4.5, 9.5, 9.0), 1.3);
                tab || in_rounded_rect(x, y, (3.0, 6.6, 17.0, 15.6), 1.5)
            }
            Icon::Page => {
                let sheet = in_rounded_rect(x, y, (5.2, 3.2, 14.8, 16.8), 1.6);
                let hollow = in_rounded_rect(x, y, (6.5, 4.5, 13.5, 15.5), 0.6);
                let line = |at: f32| (y - at).abs() <= 0.55 && (8.2..=11.8).contains(&x);
                sheet && (!hollow || line(7.6) || line(10.0) || line(12.4))
            }
            // A shaft and a head, pointing up, or the same turned to the left.
            Icon::Up | Icon::Back => {
                let (along, across) = if icon == Icon::Up { (y, x) } else { (x, y) };
                let shaft = (across - 10.0).abs() <= 0.75 && (6.0..=15.5).contains(&along);
                let head = (4.5..=9.3).contains(&along) && (across - 10.0).abs() <= (along - 4.5) * 0.95;
                let hollow = along > 6.4 && (across - 10.0).abs() <= (along - 6.4) * 0.95;
                shaft || (head && !hollow)
            }
        }
    });
}
