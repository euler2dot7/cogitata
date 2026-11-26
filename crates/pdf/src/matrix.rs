//! Transformations of the plane, as PDF writes them.

/// [a b c d e f] maps (x, y) to (a·x + c·y + e, b·x + d·y + f).
pub(crate) type Matrix = [f64; 6];

pub(crate) const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// The transformation "first `first`, then `second`".
pub(crate) fn then(first: &Matrix, second: &Matrix) -> Matrix {
    [
        first[0] * second[0] + first[1] * second[2],
        first[0] * second[1] + first[1] * second[3],
        first[2] * second[0] + first[3] * second[2],
        first[2] * second[1] + first[3] * second[3],
        first[4] * second[0] + first[5] * second[2] + second[4],
        first[4] * second[1] + first[5] * second[3] + second[5],
    ]
}

/// Where a point lands.
pub(crate) fn apply(matrix: &Matrix, x: f64, y: f64) -> (f32, f32) {
    ((matrix[0] * x + matrix[2] * y + matrix[4]) as f32, (matrix[1] * x + matrix[3] * y + matrix[5]) as f32)
}

/// The inverse transformation; `None` if the matrix flattens the plane.
pub(crate) fn invert(m: &Matrix) -> Option<Matrix> {
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-12 {
        return None;
    }
    let (a, b, c, d) = (m[3] / det, -m[1] / det, -m[2] / det, m[0] / det);
    Some([a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])])
}

/// How much a matrix enlarges lengths, roughly (the root of its area
/// factor).
pub(crate) fn scale_of(m: &Matrix) -> f64 {
    (m[0] * m[3] - m[1] * m[2]).abs().sqrt()
}

/// A matrix written as an array of six numbers.
pub(crate) fn from_object(file: &crate::file::File, object: &crate::object::Object) -> Option<Matrix> {
    let items = object.as_array().filter(|items| items.len() >= 6)?;
    Some(std::array::from_fn(|i| file.resolve(&items[i]).as_number().unwrap_or(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composes_applies_and_inverts() {
        let m = then(&[2.0, 0.0, 0.0, 2.0, 0.0, 0.0], &[1.0, 0.0, 0.0, 1.0, 5.0, 7.0]);
        assert_eq!(apply(&m, 1.0, 1.0), (7.0, 9.0));
        let back = invert(&m).unwrap();
        assert_eq!(apply(&back, 7.0, 9.0), (1.0, 1.0));
        assert_eq!((scale_of(&m), invert(&[1.0, 1.0, 2.0, 2.0, 0.0, 0.0])), (2.0, None));
    }
}
