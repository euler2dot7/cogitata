//! The bands at the left and right edges of the view, which turn the
//! page.
//!
//! They are not there until the pointer comes to the middle of a side
//! edge: then that edge shows a band the page can be seen through, with
//! an arrow on it, and a click on the band turns the page. A band is as
//! wide as the margin beside the text and no wider, so it covers none of
//! the text; and it keeps to the middle third of the height. A click
//! anywhere else on the page turns nothing.

use cogitata_render::{Canvas, Theme};

use crate::icons::{fill_shape, in_rounded_rect};

/// How wide a band is at most and at least (logical pixels, as all the
/// sizes here). Only a page that leaves less margin than the least has
/// its very edge under a band.
const WIDEST: f32 = 56.0;
const NARROWEST: f32 = 18.0;
/// How much of the height a band takes, and the bounds of that.
const SHARE: f32 = 1.0 / 3.0;
const SHORTEST: f32 = 120.0;
const TALLEST: f32 = 360.0;
/// The rounding of a band's inner corners.
const CORNER: f32 = 9.0;
/// How strong the band's shade is (out of 255), and the arrow on it.
const SHADE: u8 = 44;
const ARROW: u8 = 170;

#[derive(Debug, Default)]
pub struct PageTurner {
    /// The band the pointer is on (`true`: the one that goes forward).
    shown: Option<bool>,
    /// The view's size and scale at the last draw, and the margins left
    /// and right of what is read, for the pointer.
    view: (f32, f32),
    margins: (f32, f32),
    scale: f32,
}

impl PageTurner {
    /// The pointer moved; `true` if the bands look different now.
    pub fn pointer(&mut self, x: f32, y: f32) -> bool {
        let on = |forward: bool| {
            let (x0, y0, x1, y1) = self.band(forward);
            x1 > x0 && (x0..x1).contains(&x) && (y0..y1).contains(&y)
        };
        let shown = [false, true].into_iter().find(|forward| on(*forward));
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

    /// Where a band is: left, top, right, bottom, in pixels.
    fn band(&self, forward: bool) -> (f32, f32, f32, f32) {
        let (width, height) = self.view;
        let margin = if forward { self.margins.1 } else { self.margins.0 };
        let wide = margin.clamp(NARROWEST * self.scale, WIDEST * self.scale).min(width / 5.0).round();
        let tall = (height * SHARE).clamp(SHORTEST * self.scale, TALLEST * self.scale).min(height).round();
        let top = ((height - tall) / 2.0).round();
        let left = if forward { width - wide } else { 0.0 };
        (left, top, left + wide, top + tall)
    }

    /// Draw the band the pointer is on, if any. `margins` are the widths
    /// in pixels left and right of what is read: the bands keep to them.
    pub fn draw(&mut self, canvas: &mut Canvas<'_>, theme: &Theme, scale: f32, margins: (f32, f32)) {
        (self.view, self.scale) = ((canvas.width() as f32, canvas.height() as f32), scale);
        self.margins = margins;
        let Some(forward) = self.shown else {
            return;
        };
        let (x0, y0, x1, y1) = self.band(forward);
        let (wide, tall) = (x1 - x0, y1 - y0);
        if wide < 1.0 || tall < 1.0 {
            return;
        }
        // A shade in the colour of the text, through which the page
        // shows. Its corners are round where it faces the page: the
        // other two are out past the window's edge.
        let corner = CORNER * scale;
        let outline = if forward { (0.0, 0.0, wide + corner, tall) } else { (-corner, 0.0, wide, tall) };
        fill_shape(canvas, (x0, y0), (wide, tall), theme.background.mix(theme.text, SHADE), |x, y| {
            in_rounded_rect(x, y, outline, corner)
        });
        // The arrow, half-way down: two strokes that meet at the point -
        // mirrored in y, so one is enough, and in x to point back.
        let direction = if forward { 1.0 } else { -1.0 };
        let arrow = theme.background.mix(theme.text, ARROW);
        fill_shape(canvas, (x0, y0), (wide, tall), arrow, |x, y| {
            let (x, y) = ((x - wide / 2.0) / scale * direction, ((y - tall / 2.0) / scale).abs());
            near_segment((x, y), (4.0, 0.0), (-3.5, 9.0)) <= 1.4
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

    /// A view of 400 x 600 with margins of 40 pixels beside the text.
    fn drawn(turner: &mut PageTurner) -> Vec<u32> {
        let mut pixels = vec![Theme::LIGHT.background.to_pixel(); 400 * 600];
        let mut canvas = Canvas::new(&mut pixels, 400, 600).unwrap();
        turner.draw(&mut canvas, &Theme::LIGHT, 1.0, (40.0, 40.0));
        pixels
    }

    #[test]
    fn a_band_comes_up_in_the_middle_of_an_edge_and_keeps_to_the_margin() {
        let mut turner = PageTurner::default();
        let background = Theme::LIGHT.background.to_pixel();
        // Nothing until the view's size is known, and nothing at rest.
        assert!(!turner.pointer(5.0, 300.0));
        assert!(drawn(&mut turner).iter().all(|pixel| *pixel == background));
        // At the right edge, but near the top: no band there.
        assert!(!turner.pointer(390.0, 20.0));
        assert_eq!(turner.aimed(), None);
        // In the middle third of the right edge: the band, and forward.
        assert!(turner.pointer(390.0, 250.0));
        assert_eq!(turner.aimed(), Some(true));
        let pixels = drawn(&mut turner);
        let at = |x: usize, y: usize| pixels[y * 400 + x];
        assert_ne!(at(398, 205), background, "shaded from a third of the way down...");
        assert_ne!(at(398, 395), background, "...to two thirds");
        assert_eq!((at(398, 195), at(398, 405)), (background, background), "not above or below");
        assert_ne!(at(362, 300), background, "as wide as the margin...");
        assert_eq!(at(358, 300), background, "...and none of it on the text");
        assert_eq!(at(361, 200), background, "the corner towards the page is round");
        assert_eq!(at(5, 300), background, "nothing at the other side");
        // The page shows through: the shade is light.
        let red = |pixel: u32| (pixel >> 16) & 0xff;
        assert!(red(background) - red(at(398, 210)) < 60);
        assert!(!turner.pointer(380.0, 350.0), "nothing changed: nothing to redraw");
        // Beside the band, on the text, there is nothing to click.
        assert!(turner.pointer(350.0, 300.0));
        assert_eq!(turner.aimed(), None);
        // The left edge goes back.
        assert!(turner.pointer(20.0, 300.0));
        assert_eq!(turner.aimed(), Some(false));
        // Leaving takes the band away, once.
        assert!(turner.leave() && !turner.leave());
        assert!(drawn(&mut turner).iter().all(|pixel| *pixel == background));
    }

    #[test]
    fn a_band_is_never_wider_than_wanted_nor_too_thin_to_hit() {
        let mut turner = PageTurner::default();
        let mut pixels = vec![0u32; 400 * 600];
        let mut draw = |turner: &mut PageTurner, margins| {
            let mut canvas = Canvas::new(&mut pixels, 400, 600).unwrap();
            turner.draw(&mut canvas, &Theme::LIGHT, 1.0, margins);
        };
        // Wide margins: the band stays at the edge.
        draw(&mut turner, (150.0, 150.0));
        assert!(!turner.pointer(100.0, 300.0));
        assert!(turner.pointer(50.0, 300.0));
        // No margin at all (a page that fills the window): a thin band.
        draw(&mut turner, (0.0, 0.0));
        assert!(turner.pointer(30.0, 300.0), "gone from there");
        assert!(turner.pointer(385.0, 300.0));
        assert_eq!(turner.aimed(), Some(true));
    }

    #[test]
    fn the_arrows_point_away_from_each_other() {
        let mut turner = PageTurner::default();
        drawn(&mut turner);
        // Darkest in the middle row of a band is the arrow's point.
        let point = |pixels: &[u32], columns: std::ops::Range<usize>| {
            columns.min_by_key(|x| pixels[300 * 400 + x] & 0xff).unwrap()
        };
        turner.pointer(380.0, 300.0);
        let forward = point(&drawn(&mut turner), 360..400);
        assert!((382..=385).contains(&forward), "{forward}: right of the band's middle");
        turner.pointer(20.0, 300.0);
        let back = point(&drawn(&mut turner), 0..40);
        assert!((14..=18).contains(&back), "{back}: left of the band's middle");
    }
}
