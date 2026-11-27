//! The arrows at the left and right edges of the view, which turn the
//! page.
//!
//! They are not there until the pointer comes near an edge: then that
//! edge's arrow appears, and a click on it turns the page. A click
//! anywhere else on the page turns nothing, so text can be clicked and
//! selected right up to the margins without the page going away.

use cogitata_render::{Canvas, Theme};

use crate::icons::fill_shape;

/// The pointer brings an arrow up this close to a side edge (logical
/// pixels, as all the sizes here).
const REACH: f32 = 72.0;
/// The arrow's round button: its radius, and how far its centre is from
/// the edge.
const RADIUS: f32 = 22.0;
const INSET: f32 = 34.0;
/// A click this far outside the button still counts as on it.
const SLACK: f32 = 5.0;

#[derive(Debug, Default)]
pub struct PageTurner {
    /// The arrow in view (`true`: the one that goes forward), and
    /// whether the pointer is on it.
    shown: Option<(bool, bool)>,
    /// The view's size and scale at the last draw, for the pointer.
    view: (f32, f32),
    scale: f32,
}

impl PageTurner {
    /// The pointer moved; `true` if the arrows look different now.
    pub fn pointer(&mut self, x: f32, y: f32) -> bool {
        let (width, height) = self.view;
        let reach = (REACH * self.scale).min(width / 4.0);
        let inside = width > 0.0 && (0.0..=width).contains(&x) && (0.0..=height).contains(&y);
        let forward = match () {
            () if !inside => None,
            () if x < reach => Some(false),
            () if x > width - reach => Some(true),
            () => None,
        };
        let shown = forward.map(|forward| {
            let (cx, cy) = self.centre(forward);
            (forward, (x - cx).hypot(y - cy) <= (RADIUS + SLACK) * self.scale)
        });
        std::mem::replace(&mut self.shown, shown) != shown
    }

    /// The pointer is elsewhere (off the page, or on something drawn
    /// over it); `true` if an arrow went away.
    pub fn leave(&mut self) -> bool {
        self.shown.take().is_some()
    }

    /// Which way a click would turn the page (`true`: forward), while
    /// the pointer is on an arrow.
    pub fn aimed(&self) -> Option<bool> {
        self.shown.filter(|(_, on)| *on).map(|(forward, _)| forward)
    }

    fn centre(&self, forward: bool) -> (f32, f32) {
        let inset = INSET * self.scale;
        (if forward { self.view.0 - inset } else { inset }, (self.view.1 / 2.0).round())
    }

    /// Draw the arrow the pointer has brought up, if any.
    pub fn draw(&mut self, canvas: &mut Canvas<'_>, theme: &Theme, scale: f32) {
        (self.view, self.scale) = ((canvas.width() as f32, canvas.height() as f32), scale);
        let Some((forward, on)) = self.shown else {
            return;
        };
        let (cx, cy) = self.centre(forward);
        let radius = RADIUS * scale;
        // A disc that stands out from the page whatever is under it,
        // stronger under the pointer; on it, a chevron in the page's
        // own colour.
        let disc = theme.background.mix(theme.text, if on { 150 } else { 80 });
        let corner = (cx - radius, cy - radius);
        fill_shape(canvas, corner, (2.0 * radius, 2.0 * radius), disc, |x, y| {
            (x - radius).hypot(y - radius) <= radius
        });
        let direction = if forward { 1.0 } else { -1.0 };
        fill_shape(canvas, corner, (2.0 * radius, 2.0 * radius), theme.background, |x, y| {
            // Two strokes that meet at the point: mirrored in y, so one
            // is enough, and in x for the arrow that goes back.
            let (x, y) = ((x - radius) / scale * direction, ((y - radius) / scale).abs());
            let (from, to) = ((4.0, 0.0), (-3.5, 8.0));
            near_segment((x, y), from, to) <= 1.5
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
    fn an_arrow_comes_up_near_an_edge_and_only_a_click_on_it_turns() {
        let mut turner = PageTurner::default();
        let background = Theme::LIGHT.background.to_pixel();
        // Nothing until the view's size is known, and nothing at rest.
        assert!(!turner.pointer(5.0, 150.0));
        assert!(drawn(&mut turner).iter().all(|pixel| *pixel == background));
        // Near the right edge the arrow appears - but the pointer is
        // not on it yet, so a click turns nothing.
        assert!(turner.pointer(390.0, 20.0));
        assert_eq!(turner.aimed(), None);
        let pixels = drawn(&mut turner);
        assert_ne!(pixels[140 * 400 + 366], background, "the disc, right of the middle");
        assert_eq!(pixels[150 * 400 + 34], background, "no arrow on the other side");
        // On the arrow: forward, and it looks different.
        assert!(turner.pointer(366.0, 150.0));
        assert_eq!(turner.aimed(), Some(true));
        assert_ne!(drawn(&mut turner)[140 * 400 + 366], pixels[140 * 400 + 366]);
        assert!(!turner.pointer(367.0, 151.0), "nothing changed: nothing to redraw");
        // The left edge goes back; the middle of the page has no arrow.
        assert!(turner.pointer(34.0, 150.0));
        assert_eq!(turner.aimed(), Some(false));
        assert!(turner.pointer(200.0, 150.0));
        assert_eq!(turner.aimed(), None);
        assert!(drawn(&mut turner).iter().all(|pixel| *pixel == background));
        // Leaving takes the arrow away, once.
        turner.pointer(34.0, 150.0);
        assert!(turner.leave() && !turner.leave());
    }

    #[test]
    fn the_arrows_point_away_from_each_other() {
        let mut turner = PageTurner::default();
        drawn(&mut turner);
        let background = Theme::LIGHT.background.to_pixel();
        // The chevron's point is in the page's colour, on the disc.
        turner.pointer(366.0, 150.0);
        let forward = drawn(&mut turner);
        assert_eq!(forward[150 * 400 + 370], background, "the point, to the right");
        assert_ne!(forward[150 * 400 + 362], background);
        turner.pointer(34.0, 150.0);
        let back = drawn(&mut turner);
        assert_eq!(back[150 * 400 + 30], background, "the point, to the left");
        assert_ne!(back[150 * 400 + 38], background);
    }
}
