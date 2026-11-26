//! The shape of a glyph, as its font draws it.

use crate::matrix::{apply, Matrix};

use super::raster::Path;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Segment {
    Move(f32, f32),
    Line(f32, f32),
    /// Control point, end.
    Quad(f32, f32, f32, f32),
    /// Two control points, end.
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

/// A glyph's outlines in em units (the font's size is 1), y upwards.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Outline {
    segments: Vec<Segment>,
}

impl Outline {
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    pub fn move_to(&mut self, x: f32, y: f32) {
        self.segments.push(Segment::Move(x, y));
    }

    pub fn line_to(&mut self, x: f32, y: f32) {
        self.segments.push(Segment::Line(x, y));
    }

    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.segments.push(Segment::Quad(cx, cy, x, y));
    }

    pub fn curve_to(&mut self, c1: (f32, f32), c2: (f32, f32), end: (f32, f32)) {
        self.segments.push(Segment::Cubic(c1.0, c1.1, c2.0, c2.1, end.0, end.1));
    }

    pub fn close(&mut self) {
        if !matches!(self.segments.last(), None | Some(Segment::Close)) {
            self.segments.push(Segment::Close);
        }
    }

    /// Add another outline, transformed (parts of a composed glyph).
    pub fn extend(&mut self, other: &Outline, m: &Matrix) {
        let at = |x: f32, y: f32| apply(m, f64::from(x), f64::from(y));
        self.segments.extend(other.segments.iter().map(|segment| match *segment {
            Segment::Move(x, y) => {
                let p = at(x, y);
                Segment::Move(p.0, p.1)
            }
            Segment::Line(x, y) => {
                let p = at(x, y);
                Segment::Line(p.0, p.1)
            }
            Segment::Quad(cx, cy, x, y) => {
                let (c, p) = (at(cx, cy), at(x, y));
                Segment::Quad(c.0, c.1, p.0, p.1)
            }
            Segment::Cubic(ax, ay, bx, by, x, y) => {
                let (a, b, p) = (at(ax, ay), at(bx, by), at(x, y));
                Segment::Cubic(a.0, a.1, b.0, b.1, p.0, p.1)
            }
            Segment::Close => Segment::Close,
        }));
    }

    /// Draw the outline into a path, placed by `m`.
    pub fn add_to(&self, path: &mut Path, m: &Matrix) {
        let at = |x: f32, y: f32| apply(m, f64::from(x), f64::from(y));
        for segment in &self.segments {
            match *segment {
                Segment::Move(x, y) => path.move_to(at(x, y)),
                Segment::Line(x, y) => path.line_to(at(x, y)),
                Segment::Quad(cx, cy, x, y) => path.quad_to(at(cx, cy), at(x, y)),
                Segment::Cubic(ax, ay, bx, by, x, y) => path.curve_to(at(ax, ay), at(bx, by), at(x, y)),
                Segment::Close => path.close(),
            }
        }
    }
}
