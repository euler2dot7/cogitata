//! The bands at the left and right edges of the view, which turn the
//! page.
//!
//! They are not there until the pointer comes to an edge: then that
//! edge shows a band the page can be seen through, with an arrow on it,
//! and a click on the band turns the page. A click anywhere else on the
//! page turns nothing, so text can be clicked and selected without the
//! page going away.

use cogitata_render::{Canvas, Theme};

use crate::icons::fill_shape;

/// How wide a band is (logical pixels, as all the sizes here).
const BAND: f32 = 56.0;
/// How much of the page a band hides: most at the window's edge, fading
/// to nothing at its inner side (out of 255).
const SHADE: f32 = 70.0;
/// The arrow's strength on the band, and its box.
const ARROW: u8 = 170;
const ARROW_BOX: f32 = 28.0;

#[derive(Debug, Default)]
pub struct PageTurner {
    /// The band the pointer is on (`true`: the one that goes forward).
    shown: Option<bool>,
    /// The view's size and scale at the last draw, for the pointer.
    view: (f32, f32),
    scale: f32,
}

impl PageTurner {
    /// The pointer moved; `true` if the bands look different now.
    pub fn pointer(&mut self, x: f32, y: f32) -> bool {
        let (width, height) = self.view;
        let band = self.band();
        let inside = width > 0.0 && (0.0..=width).contains(&x) && (0.0..=height).contains(&y);
        let shown = match () {
            () if !inside => None,
            () if x < band => Some(false),
            () if x >= width - band => Some(true),
            () => None,
        };
        std::mem::replace(&mut self.shown, shown) != shown
    }

    /// The pointer is elsewhere (off the page, or on something drawn
    /// over it); `true` if a band went away.
    pub fn leave(&mut self) -> bool {
        self.shown.take().is_some()
    }

    /// Which way a click would turn the page (`true`: forward), while
    /// the pointer is on a band.
    pub fn aimed(&self) -> Option<bool> {
        self.shown
    }

    /// The width of a band in pixels: never so wide that the two leave
    /// little of a narrow window between them.
    fn band(&self) -> f32 {
        (BAND * self.scale).min(self.view.0 / 5.0).round()
    }

    /// Draw the band the pointer is on, if any.
    pub fn draw(&mut self, canvas: &mut Canvas<'_>, theme: &Theme, scale: f32) {
        (self.view, self.scale) = ((canvas.width() as f32, canvas.height() as f32), scale);
        let Some(forward) = self.shown else {
            return;
        };
        let (width, height) = self.view;
        let band = self.band();
        let (columns, rows) = (band as usize, height as usize);
        if columns == 0 || rows == 0 {
            return;
        }
        // A shade in the colour of the text, through which the page
        // shows: every row the same, strongest at the window's edge.
        let row: Vec<u8> = (0..columns)
            .map(|column| {
                let inwards = if forward { columns - 1 - column } else { column };
                (SHADE * (1.0 - inwards as f32 / columns as f32)) as u8
            })
            .collect();
        let left = if forward { width - band } else { 0.0 };
        let shade = row.repeat(rows);
        canvas.blend_mask(left as i32, 0, columns as u32, rows as u32, &shade, theme.text);
        // The arrow, half-way down: two strokes that meet at the point -
        // mirrored in y, so one is enough, and in x to point back.
        let size = ARROW_BOX * scale;
        let corner = ((left + (band - size) / 2.0).round(), ((height - size) / 2.0).round());
        let direction = if forward { 1.0 } else { -1.0 };
        let arrow = theme.background.mix(theme.text, ARROW);
        fill_shape(canvas, corner, (size, size), arrow, |x, y| {
            let (x, y) = ((x - size / 2.0) / scale * direction, ((y - size / 2.0) / scale).abs());
            near_segment((x, y), (4.5, 0.0), (-4.0, 10.0)) <= 1.4
        });
    }
}

/// How far a point is from the segment `from`..`to`.
fn near_segment((x, y): (f32, f32), from: (f32, f32), to: (f32, f32)) -> f32 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let along = (((x - from.0) * dx + (y - from.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - (from.0 + along * dx)).hypot(y - (from.1 + along * dy))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(turner: &mut PageTurner) -> Vec<u32> {
        let mut pixels = vec![Theme::LIGHT.background.to_pixel(); 400 * 300];
        let mut canvas = Canvas::new(&mut pixels, 400, 300).unwrap();
        turner.draw(&mut canvas, &Theme::LIGHT, 1.0);
        pixels
    }

    #[test]
    fn a_band_comes_up_at_an_edge_and_only_a_click_on_it_turns() {
        let mut turner = PageTurner::default();
        let background = Theme::LIGHT.background.to_pixel();
        // Nothing until the view's size is known, and nothing at rest.
        assert!(!turner.pointer(5.0, 150.0));
        assert!(drawn(&mut turner).iter().all(|pixel| *pixel == background));
        // At the right edge, at any height: the band, and forward.
        assert!(turner.pointer(390.0, 20.0));
        assert_eq!(turner.aimed(), Some(true));
        let pixels = drawn(&mut turner);
        let at = |x: usize, y: usize| pixels[y * 400 + x];
        assert_ne!(at(398, 10), background, "shaded from top...");
        assert_ne!(at(398, 295), background, "...to bottom");
        assert_eq!((at(340, 10), at(5, 150)), (background, background), "and nowhere else");
        // The page shows through: the shade is light, and fades inwards.
        let red = |pixel: u32| (pixel >> 16) & 0xff;
        assert!(red(background) - red(at(398, 10)) < 80);
        assert!(red(at(398, 10)) < red(at(350, 10)));
        assert!(!turner.pointer(380.0, 200.0), "nothing changed: nothing to redraw");
        // The left edge goes back; the middle of the page has no band.
        assert!(turner.pointer(20.0, 150.0));
        assert_eq!(turner.aimed(), Some(false));
        assert!(turner.pointer(200.0, 150.0));
        assert_eq!(turner.aimed(), None);
        assert!(drawn(&mut turner).iter().all(|pixel| *pixel == background));
        // Leaving takes the band away, once.
        turner.pointer(20.0, 150.0);
        assert!(turner.leave() && !turner.leave());
    }

    #[test]
    fn the_arrows_point_away_from_each_other() {
        let mut turner = PageTurner::default();
        drawn(&mut turner);
        // Darkest in the middle row of a band is the arrow's point.
        let point = |pixels: &[u32], columns: std::ops::Range<usize>| {
            columns.min_by_key(|x| pixels[150 * 400 + x] & 0xff).unwrap()
        };
        turner.pointer(380.0, 150.0);
        let forward = point(&drawn(&mut turner), 344..400);
        assert!((375..=378).contains(&forward), "{forward}: right of the band's middle");
        turner.pointer(20.0, 150.0);
        let back = point(&drawn(&mut turner), 0..56);
        assert!((21..=25).contains(&back), "{back}: left of the band's middle");
    }
}
