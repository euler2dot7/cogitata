//! Filling shapes with anti-aliased edges.
//!
//! Everything a page shows - a letter, a rule, a filled box - is in the
//! end a closed outline to be filled. The outline is walked edge by
//! edge; each edge adds, to the pixels it crosses, the signed area it
//! covers of them, and a running sum along every row then gives the
//! coverage of each pixel. (The method is that of font rasterisers such
//! as font-rs; it needs no sorting and no sub-pixel grid.)

use std::rc::Rc;

/// A point in device space: pixels, y downwards.
pub(crate) type Point = (f32, f32);

/// Outlines as straight edges in device space: curves are flattened as
/// they are added.
#[derive(Debug, Clone, Default)]
pub(crate) struct Path {
    points: Vec<Point>,
    /// Where each outline starts in `points`.
    starts: Vec<usize>,
}

/// Curves are cut into pieces no longer than about this many pixels.
const CURVE_STEP: f32 = 2.5;

impl Path {
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn clear(&mut self) {
        self.points.clear();
        self.starts.clear();
    }

    pub fn move_to(&mut self, point: Point) {
        self.starts.push(self.points.len());
        self.points.push(point);
    }

    pub fn line_to(&mut self, point: Point) {
        if self.starts.is_empty() {
            return self.move_to(point);
        }
        self.points.push(point);
    }

    /// The point the outline has reached.
    pub fn current(&self) -> Option<Point> {
        self.points.last().copied()
    }

    /// A cubic Bézier curve from the current point.
    pub fn curve_to(&mut self, c1: Point, c2: Point, end: Point) {
        let Some(start) = self.current() else {
            return self.move_to(end);
        };
        // The control polygon is at least as long as the curve.
        let length = distance(start, c1) + distance(c1, c2) + distance(c2, end);
        let steps = (length / CURVE_STEP).ceil().clamp(1.0, 64.0) as usize;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.points.push((
                a * start.0 + b * c1.0 + c * c2.0 + d * end.0,
                a * start.1 + b * c1.1 + c * c2.1 + d * end.1,
            ));
        }
    }

    /// A quadratic Bézier curve from the current point (TrueType's kind).
    pub fn quad_to(&mut self, control: Point, end: Point) {
        let Some(start) = self.current() else {
            return self.move_to(end);
        };
        let c1 = (start.0 + 2.0 / 3.0 * (control.0 - start.0), start.1 + 2.0 / 3.0 * (control.1 - start.1));
        let c2 = (end.0 + 2.0 / 3.0 * (control.0 - end.0), end.1 + 2.0 / 3.0 * (control.1 - end.1));
        self.curve_to(c1, c2, end);
    }

    /// Close the current outline: back to where it started.
    pub fn close(&mut self) {
        if let (Some(&start), Some(&last)) = (self.starts.last(), self.points.last()) {
            let first = self.points[start];
            if first != last {
                self.points.push(first);
            }
            // What follows starts a new outline at the same point.
            self.starts.push(self.points.len());
            self.points.push(first);
        }
    }

    /// The outlines, each as its points in order.
    pub fn outlines(&self) -> impl Iterator<Item = &[Point]> {
        let ends = self.starts.iter().skip(1).copied().chain([self.points.len()]);
        self.starts
            .iter()
            .zip(ends)
            .map(|(&start, end)| &self.points[start..end])
            .filter(|outline| outline.len() > 1)
    }

    /// Left, top, right, bottom of everything in the path.
    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let first = *self.points.first()?;
        let mut bounds = (first.0, first.1, first.0, first.1);
        for &(x, y) in &self.points {
            bounds = (bounds.0.min(x), bounds.1.min(y), bounds.2.max(x), bounds.3.max(y));
        }
        Some(bounds)
    }

    /// If the path is one upright rectangle: its left, top, right and
    /// bottom.
    pub fn as_rectangle(&self) -> Option<(f32, f32, f32, f32)> {
        let mut outlines = self.outlines();
        let (outline, None) = (outlines.next()?, outlines.next()) else {
            return None;
        };
        let corners = match outline {
            [corners @ .., last] if *last == outline[0] => corners,
            all => all,
        };
        let upright = |a: Point, b: Point| (a.0 - b.0).abs() < 0.05 || (a.1 - b.1).abs() < 0.05;
        let closed = corners.iter().zip(corners.iter().cycle().skip(1));
        if corners.len() != 4 || !closed.clone().all(|(&a, &b)| upright(a, b)) {
            return None;
        }
        self.bounds()
    }

    /// The outline of this path drawn with a pen `width` pixels wide:
    /// each edge becomes a box, each corner a small polygon that rounds
    /// it. Filled together (non-zero), they are the stroke.
    pub fn stroked(&self, width: f32) -> Path {
        // A line thinner than a pixel is drawn a pixel wide but fainter
        // by the caller; here it only must not vanish.
        let half = width.max(0.3) / 2.0;
        let mut stroke = Path::default();
        // All pieces must turn the same way, or where they overlap they
        // would cancel instead of adding up.
        let polygon = |stroke: &mut Path, corners: &[Point]| {
            let area: f32 =
                corners.iter().zip(corners.iter().cycle().skip(1)).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
            let mut ordered: Vec<Point> = corners.to_vec();
            if area < 0.0 {
                ordered.reverse();
            }
            stroke.move_to(ordered[0]);
            ordered[1..].iter().for_each(|&corner| stroke.line_to(corner));
            stroke.close();
        };
        for outline in self.outlines() {
            for pair in outline.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let length = distance(a, b);
                if length < 1e-4 {
                    continue;
                }
                let (nx, ny) = (-(b.1 - a.1) / length * half, (b.0 - a.0) / length * half);
                polygon(
                    &mut stroke,
                    &[(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)],
                );
            }
            // Round the joins of wide lines; thin ones do not show them.
            if half > 0.75 {
                for &(x, y) in outline {
                    let corner = |k: usize| {
                        let angle = k as f32 * std::f32::consts::FRAC_PI_4;
                        (x + half * angle.cos(), y + half * angle.sin())
                    };
                    let octagon: Vec<Point> = (0..8).map(corner).collect();
                    polygon(&mut stroke, &octagon);
                }
            }
        }
        stroke
    }
}

fn distance(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// How much of each pixel of a rectangle of the page a shape covers.
#[derive(Debug, Clone)]
pub(crate) struct Coverage {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
    /// One byte per pixel, row by row: 0 not covered, 255 fully.
    pub alpha: Vec<u8>,
}

/// Work out the coverage of a path on a page of `width` x `height`
/// pixels. `even_odd`: the rule that decides what is inside where
/// outlines overlap. `None` if nothing of it is on the page.
pub(crate) fn rasterize(path: &Path, width: usize, height: usize, even_odd: bool) -> Option<Coverage> {
    let (min_x, min_y, max_x, max_y) = path.bounds()?;
    let left = (min_x.floor().max(0.0) as usize).min(width);
    let top = (min_y.floor().max(0.0) as usize).min(height);
    let right = (max_x.ceil().max(0.0) as usize).min(width);
    let bottom = (max_y.ceil().max(0.0) as usize).min(height);
    if right <= left || bottom <= top {
        return None;
    }
    let (w, h) = (right - left, bottom - top);
    // One spare cell at the end of each row takes what spills over.
    let stride = w + 2;
    let mut area = vec![0.0f32; stride * h];
    for outline in path.outlines() {
        let mut previous = outline[outline.len() - 1];
        // An outline is closed whether or not it says so.
        for &point in outline {
            add_edge(
                &mut area,
                stride,
                w,
                h,
                (previous.0 - left as f32, previous.1 - top as f32),
                (point.0 - left as f32, point.1 - top as f32),
            );
            previous = point;
        }
    }
    let mut alpha = Vec::with_capacity(w * h);
    for row in area.chunks_exact(stride) {
        let mut sum = 0.0f32;
        for &cell in &row[..w] {
            sum += cell;
            let covered = if even_odd {
                // Inside where the outlines wind an odd number of times.
                let turns = sum.abs() % 2.0;
                if turns > 1.0 {
                    2.0 - turns
                } else {
                    turns
                }
            } else {
                sum.abs().min(1.0)
            };
            alpha.push((covered * 255.0 + 0.5) as u8);
        }
    }
    Some(Coverage { left, top, width: w, height: h, alpha })
}

/// Add the signed area an edge covers to the cells it crosses.
fn add_edge(area: &mut [f32], stride: usize, width: usize, height: usize, from: Point, to: Point) {
    if from.1 == to.1 {
        return;
    }
    let (direction, top, bottom) = if from.1 < to.1 { (1.0, from, to) } else { (-1.0, to, from) };
    let slope = (bottom.0 - top.0) / (bottom.1 - top.1);
    let mut x = top.0;
    if top.1 < 0.0 {
        x -= top.1 * slope;
    }
    let first_row = top.1.max(0.0) as usize;
    let last_row = (bottom.1.ceil().max(0.0) as usize).min(height);
    let limit = width as f32;
    for row in first_row..last_row {
        let dy = ((row + 1) as f32).min(bottom.1) - (row as f32).max(top.1);
        let next = x + slope * dy;
        let d = dy * direction;
        // What lies left of the page counts as lying at its edge, what
        // lies right of it is beyond every pixel.
        let (x0, x1) = if x < next { (x, next) } else { (next, x) };
        let (x0, x1) = (x0.clamp(0.0, limit), x1.clamp(0.0, limit));
        let start = row * stride;
        let x0_floor = x0.floor();
        let x0_cell = x0_floor as usize;
        let x1_ceil = x1.ceil();
        let x1_cell = x1_ceil as usize;
        if x1_cell <= x0_cell + 1 {
            // Within one cell: split between it and the next.
            let middle = 0.5 * (x0 + x1) - x0_floor;
            area[start + x0_cell] += d - d * middle;
            area[start + x0_cell + 1] += d * middle;
        } else {
            let s = 1.0 / (x1 - x0);
            let x0_part = x0 - x0_floor;
            let a0 = 0.5 * s * (1.0 - x0_part) * (1.0 - x0_part);
            let x1_part = x1 - x1_ceil + 1.0;
            let a_last = 0.5 * s * x1_part * x1_part;
            area[start + x0_cell] += d * a0;
            if x1_cell == x0_cell + 2 {
                area[start + x0_cell + 1] += d * (1.0 - a0 - a_last);
            } else {
                let a1 = s * (1.5 - x0_part);
                area[start + x0_cell + 1] += d * (a1 - a0);
                for cell in x0_cell + 2..x1_cell - 1 {
                    area[start + cell] += d * s;
                }
                let a2 = a1 + (x1_cell - x0_cell - 3) as f32 * s;
                area[start + x1_cell - 1] += d * (1.0 - a2 - a_last);
            }
            area[start + x1_cell] += d * a_last;
        }
        x = next;
    }
}

/// The region painting is confined to: a box of pixels and, for shapes
/// that are not boxes, a coverage value for every pixel of the page.
/// (Most clips of real pages are plain rectangles, which cost nothing
/// this way.)
#[derive(Debug, Clone)]
pub(crate) struct Clip {
    /// Left, top, right, bottom, in pixels.
    pub bounds: [usize; 4],
    page_width: usize,
    mask: Option<Rc<Vec<u8>>>,
}

impl Clip {
    /// No confinement: the whole page.
    pub fn whole(width: usize, height: usize) -> Self {
        Self { bounds: [0, 0, width, height], page_width: width, mask: None }
    }

    /// Whether the clip is no more than its bounds: every pixel within
    /// them may be painted in full.
    pub fn is_rectangle(&self) -> bool {
        self.mask.is_none()
    }

    /// How much of a pixel may be painted: 0 nothing, 255 all.
    pub fn at(&self, x: usize, y: usize) -> u8 {
        let [left, top, right, bottom] = self.bounds;
        if x < left || x >= right || y < top || y >= bottom {
            return 0;
        }
        self.mask.as_ref().map_or(255, |mask| mask[y * self.page_width + x])
    }

    /// This clip narrowed to the inside of `path`.
    pub fn narrowed(&self, path: &Path, even_odd: bool) -> Clip {
        let [left, top, right, bottom] = self.bounds;
        let within = |bounds: [usize; 4]| {
            let narrowed =
                [bounds[0].max(left), bounds[1].max(top), bounds[2].min(right), bounds[3].min(bottom)];
            // Nothing left: an empty box, wherever.
            if narrowed[0] >= narrowed[2] || narrowed[1] >= narrowed[3] {
                [0; 4]
            } else {
                narrowed
            }
        };
        if let Some((x0, y0, x1, y1)) = path.as_rectangle() {
            let edge = |value: f32| value.round().max(0.0) as usize;
            return Clip { bounds: within([edge(x0), edge(y0), edge(x1), edge(y1)]), ..self.clone() };
        }
        let page_height = self.mask.as_ref().map_or(bottom, |mask| mask.len() / self.page_width.max(1));
        let Some(coverage) = rasterize(path, self.page_width, page_height.max(bottom), even_odd) else {
            return Clip { bounds: [0; 4], ..self.clone() };
        };
        let bounds = within([
            coverage.left,
            coverage.top,
            coverage.left + coverage.width,
            coverage.top + coverage.height,
        ]);
        let mut mask = vec![0u8; self.page_width * bounds[3]];
        for y in bounds[1]..bounds[3] {
            let line = &coverage.alpha[(y - coverage.top) * coverage.width..][..coverage.width];
            for x in bounds[0]..bounds[2] {
                let new = u16::from(line[x - coverage.left]);
                let old = self.mask.as_ref().map_or(255, |mask| u16::from(mask[y * self.page_width + x]));
                mask[y * self.page_width + x] = (new * old / 255) as u8;
            }
        }
        Clip { bounds, page_width: self.page_width, mask: Some(Rc::new(mask)) }
    }
}

/// How colours are laid over what is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Blend {
    /// The new colour covers the old.
    #[default]
    Normal,
    /// Like ink on paper: the result is darker than both (the way a
    /// highlighter is drawn over text).
    Multiply,
}

/// What a shape is painted with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Paint {
    pub color: [u8; 3],
    pub opacity: f32,
    pub blend: Blend,
}

/// The page being painted: RGB, three bytes per pixel, starting white.
#[derive(Debug, Clone)]
pub(crate) struct Canvas {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, rgb: vec![255; width * height * 3] }
    }

    /// Lay a colour over one pixel, `alpha` (0 to 255) strong.
    #[inline]
    pub fn put(&mut self, x: usize, y: usize, color: [u8; 3], alpha: u32, blend: Blend) {
        let at = (y * self.width + x) * 3;
        if alpha >= 255 && blend == Blend::Normal {
            self.rgb[at..at + 3].copy_from_slice(&color);
            return;
        }
        for (channel, &wanted) in self.rgb[at..at + 3].iter_mut().zip(&color) {
            let old = u32::from(*channel);
            let new = match blend {
                Blend::Normal => u32::from(wanted),
                Blend::Multiply => old * u32::from(wanted) / 255,
            };
            *channel = ((old * (255 - alpha) + new * alpha + 127) / 255) as u8;
        }
    }

    /// Paint through a coverage and the clip.
    pub fn paint(&mut self, coverage: &Coverage, paint: Paint, clip: &Clip) {
        self.paint_at(coverage, (coverage.left as i64, coverage.top as i64), paint, clip);
    }

    /// Paint through a coverage laid with its top left corner at `at`,
    /// which may be off the page (a glyph from the cache at the edge).
    pub fn paint_at(&mut self, coverage: &Coverage, (at_x, at_y): (i64, i64), paint: Paint, clip: &Clip) {
        let opacity = (paint.opacity.clamp(0.0, 1.0) * 256.0) as u32;
        let [left, top, right, bottom] = clip.bounds.map(|edge| edge as i64);
        let (x0, x1) = (at_x.max(left), (at_x + coverage.width as i64).min(right));
        let (y0, y1) = (at_y.max(top), (at_y + coverage.height as i64).min(bottom));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let (x0, x1) = (x0 as usize, x1 as usize);
        for y in y0 as usize..y1 as usize {
            let line = &coverage.alpha[(y as i64 - at_y) as usize * coverage.width..][..coverage.width];
            for x in x0..x1 {
                let alpha = line[(x as i64 - at_x) as usize];
                if alpha == 0 {
                    continue;
                }
                let mut a = (u32::from(alpha) * opacity) >> 8;
                if clip.mask.is_some() {
                    a = a * u32::from(clip.at(x, y)) / 255;
                }
                self.put(x, y, paint.color, a, paint.blend);
            }
        }
    }

    /// Fill a path.
    pub fn fill(&mut self, path: &Path, even_odd: bool, paint: Paint, clip: &Clip) {
        if let Some(coverage) = rasterize(path, self.width, self.height, even_odd) {
            self.paint(&coverage, paint, clip);
        }
    }

    /// The page as a binary PPM file.
    pub fn into_ppm(self) -> Vec<u8> {
        let mut out = format!("P6\n{} {}\n255\n", self.width, self.height).into_bytes();
        out.extend(self.rgb);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(left: f32, top: f32, right: f32, bottom: f32) -> Path {
        let mut path = Path::default();
        path.move_to((left, top));
        path.line_to((right, top));
        path.line_to((right, bottom));
        path.line_to((left, bottom));
        path.close();
        path
    }

    fn alpha_at(coverage: &Coverage, x: usize, y: usize) -> u8 {
        if x < coverage.left
            || y < coverage.top
            || x >= coverage.left + coverage.width
            || y >= coverage.top + coverage.height
        {
            return 0;
        }
        coverage.alpha[(y - coverage.top) * coverage.width + x - coverage.left]
    }

    #[test]
    fn covers_pixels_by_the_area_inside() {
        // From (1.5, 1) to (4, 3.5): half of column 1, half of row 3.
        let coverage = rasterize(&square(1.5, 1.0, 4.0, 3.5), 8, 8, false).unwrap();
        assert_eq!(alpha_at(&coverage, 2, 2), 255);
        assert_eq!(alpha_at(&coverage, 1, 2), 128);
        assert_eq!(alpha_at(&coverage, 2, 3), 128);
        assert_eq!(alpha_at(&coverage, 1, 3), 64);
        assert_eq!(
            (alpha_at(&coverage, 0, 2), alpha_at(&coverage, 4, 2), alpha_at(&coverage, 2, 0)),
            (0, 0, 0)
        );
        // Drawn the other way round, it covers the same.
        let mut reversed = Path::default();
        for point in [(1.5, 1.0), (1.5, 3.5), (4.0, 3.5), (4.0, 1.0)] {
            reversed.line_to(point);
        }
        assert_eq!(rasterize(&reversed, 8, 8, false).unwrap().alpha, coverage.alpha);
        // Off the page: clipped, or nothing.
        assert_eq!(alpha_at(&rasterize(&square(-5.0, -5.0, 2.0, 2.0), 8, 8, false).unwrap(), 1, 1), 255);
        assert!(rasterize(&square(20.0, 20.0, 30.0, 30.0), 8, 8, false).is_none());
        assert!(rasterize(&Path::default(), 8, 8, false).is_none());
    }

    #[test]
    fn overlapping_outlines_follow_the_rule() {
        // A square inside a square, both drawn the same way round.
        let mut nested = square(0.0, 0.0, 8.0, 8.0);
        for point in [(2.0, 2.0), (6.0, 2.0), (6.0, 6.0), (2.0, 6.0)] {
            if point == (2.0, 2.0) {
                nested.move_to(point);
            } else {
                nested.line_to(point);
            }
        }
        nested.close();
        let non_zero = rasterize(&nested, 8, 8, false).unwrap();
        let even_odd = rasterize(&nested, 8, 8, true).unwrap();
        assert_eq!((alpha_at(&non_zero, 4, 4), alpha_at(&non_zero, 1, 1)), (255, 255));
        assert_eq!(
            (alpha_at(&even_odd, 4, 4), alpha_at(&even_odd, 1, 1)),
            (0, 255),
            "the inner square is a hole"
        );
    }

    #[test]
    fn curves_and_strokes() {
        // A circle of radius 10 from four cubic curves.
        let (c, r, k) = (16.0f32, 10.0f32, 5.5228f32);
        let mut circle = Path::default();
        circle.move_to((c + r, c));
        circle.curve_to((c + r, c + k), (c + k, c + r), (c, c + r));
        circle.curve_to((c - k, c + r), (c - r, c + k), (c - r, c));
        circle.curve_to((c - r, c - k), (c - k, c - r), (c, c - r));
        circle.curve_to((c + k, c - r), (c + r, c - k), (c + r, c));
        let coverage = rasterize(&circle, 32, 32, false).unwrap();
        let area: f32 = coverage.alpha.iter().map(|&a| f32::from(a) / 255.0).sum();
        assert!((area - std::f32::consts::PI * r * r).abs() < 3.0, "{area}");
        // A horizontal line 3 pixels wide.
        let mut line = Path::default();
        line.move_to((2.0, 10.5));
        line.line_to((20.0, 10.5));
        let stroke = rasterize(&line.stroked(3.0), 32, 32, false).unwrap();
        assert_eq!(
            (alpha_at(&stroke, 10, 10), alpha_at(&stroke, 10, 9), alpha_at(&stroke, 10, 12)),
            (255, 255, 0)
        );
        assert_eq!(alpha_at(&stroke, 10, 8), 0);
        // A closed outline and a quadratic curve end where they should.
        let mut quad = Path::default();
        quad.move_to((0.0, 0.0));
        quad.quad_to((10.0, 0.0), (10.0, 10.0));
        assert_eq!(quad.current(), Some((10.0, 10.0)));
    }

    #[test]
    fn paints_through_opacity_and_clip() {
        let black = Paint { color: [0, 0, 0], opacity: 1.0, blend: Blend::Normal };
        let mut canvas = Canvas::new(4, 1);
        let whole = Clip::whole(4, 1);
        // A rectangle narrows the clip's box and needs no mask.
        let clip = whole.narrowed(&square(0.0, 0.0, 2.0, 1.0), false);
        assert_eq!((clip.bounds, clip.mask.is_none()), ([0, 0, 2, 1], true));
        canvas.fill(&square(0.0, 0.0, 4.0, 1.0), false, black, &clip);
        assert_eq!(canvas.rgb, [0, 0, 0, 0, 0, 0, 255, 255, 255, 255, 255, 255], "only inside the clip");
        let red = Paint { color: [255, 0, 0], opacity: 0.5, blend: Blend::Normal };
        canvas.fill(&square(2.0, 0.0, 3.0, 1.0), false, red, &whole);
        assert_eq!(&canvas.rgb[6..9], [255, 128, 128], "half-transparent red over white");
        // Multiplying darkens: yellow over red leaves red, over white yellow.
        let yellow = Paint { color: [255, 255, 0], opacity: 1.0, blend: Blend::Multiply };
        canvas.fill(&square(2.0, 0.0, 4.0, 1.0), false, yellow, &whole);
        assert_eq!(&canvas.rgb[6..12], [255, 128, 0, 255, 255, 0]);
        assert!(canvas.into_ppm().starts_with(b"P6\n4 1\n255\n"));
    }

    #[test]
    fn clips_of_any_shape() {
        // A triangle covering the lower left half of a 4 x 4 page.
        let mut triangle = Path::default();
        for point in [(0.0, 0.0), (4.0, 4.0), (0.0, 4.0)] {
            triangle.line_to(point);
        }
        assert!(triangle.as_rectangle().is_none());
        let whole = Clip::whole(4, 4);
        let clip = whole.narrowed(&triangle, false);
        assert_eq!((clip.at(0, 3), clip.at(3, 0), clip.at(1, 1)), (255, 0, 128));
        // Narrowed again by a box: the overlap of both.
        let both = clip.narrowed(&square(0.0, 0.0, 4.0, 2.0), false);
        assert_eq!((both.at(0, 1), both.at(0, 3), both.at(1, 1)), (255, 0, 128));
        let both = whole.narrowed(&square(0.0, 2.0, 4.0, 4.0), false).narrowed(&triangle, false);
        assert_eq!((both.at(0, 3), both.at(0, 1), both.at(3, 3)), (255, 0, 128));
        // Nothing in common: nothing may be painted.
        let nothing = clip.narrowed(&square(10.0, 10.0, 12.0, 12.0), false);
        assert_eq!((nothing.bounds, nothing.at(0, 3)), ([0; 4], 0));
    }
}
