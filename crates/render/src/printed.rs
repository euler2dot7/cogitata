//! Printed pages (a page of a PDF, a scan) as pictures: what of them is
//! paper and nothing else.

/// How much of a drawn page (RGB, `width` pixels to a row) is empty at
/// its left, top, right and bottom, as shares of its width and height;
/// `None` for a blank page.
pub fn empty_margins(rgb: &[u8], width: usize) -> Option<[f32; 4]> {
    let rows = rgb.len() / (width * 3).max(1);
    let dark = |column: usize, row: usize| {
        let at = (row * width + column) * 3;
        u32::from(rgb[at]) + u32::from(rgb[at + 1]) + u32::from(rgb[at + 2]) < 3 * 200
    };
    // A column or row counts as printed when more than a speck of it
    // is dark (scans have specks).
    let printed_column = |column: usize| {
        let specks = (rows / 200).max(1);
        (0..rows).filter(|&row| dark(column, row)).take(specks + 1).count() > specks
    };
    let printed_row = |row: usize| {
        let specks = (width / 200).max(1);
        (0..width).filter(|&column| dark(column, row)).take(specks + 1).count() > specks
    };
    let left = (0..width).find(|&column| printed_column(column))?;
    let right = (0..width).rev().find(|&column| printed_column(column))?;
    let top = (0..rows).find(|&row| printed_row(row))?;
    let bottom = (0..rows).rev().find(|&row| printed_row(row))?;
    Some([
        left as f32 / width as f32,
        top as f32 / rows as f32,
        (width - 1 - right) as f32 / width as f32,
        (rows - 1 - bottom) as f32 / rows as f32,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A white page of 20 by 10 with a dark block from (4, 2) to (13, 6).
    fn page() -> Vec<u8> {
        let mut rgb = vec![255u8; 20 * 10 * 3];
        for row in 2..=6 {
            for column in 4..=13 {
                let at = (row * 20 + column) * 3;
                rgb[at..at + 3].fill(0);
            }
        }
        rgb
    }

    #[test]
    fn the_empty_edges_of_a_page_are_measured_as_shares() {
        let [left, top, right, bottom] = empty_margins(&page(), 20).unwrap();
        assert_eq!((left, top), (4.0 / 20.0, 2.0 / 10.0));
        assert_eq!((right, bottom), (6.0 / 20.0, 3.0 / 10.0));
    }

    #[test]
    fn a_speck_is_not_print_and_a_blank_page_has_no_margins() {
        let mut rgb = vec![255u8; 20 * 10 * 3];
        assert_eq!(empty_margins(&rgb, 20), None);
        // One dark point in a column and a row: a speck of a scan.
        rgb[..3].fill(0);
        assert_eq!(empty_margins(&rgb, 20), None);
        assert_eq!(empty_margins(&[], 20), None);
    }
}
