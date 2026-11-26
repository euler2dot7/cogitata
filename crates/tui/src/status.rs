//! The two lines under the page: how far the book is read, and where
//! the reader is.

use crate::grid::Grid;
use crate::palette::Palette;
use crate::width::text_width;

/// A line across the screen that fills as the book is read, with a tick
/// where each part of the book begins.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Progress {
    /// How much is read, 0 to 1.
    pub fraction: f32,
    /// Where the parts begin, 0 to 1.
    pub marks: Vec<f32>,
}

/// Cells left free at either end of the progress line.
const INSET: usize = 1;

impl Progress {
    fn cells(width: usize) -> usize {
        width.saturating_sub(2 * INSET)
    }

    /// The share of the book a column of a line `width` cells long
    /// stands for, counted from the line's left end.
    pub fn fraction_at(x: usize, width: usize) -> f32 {
        let last = Self::cells(width).saturating_sub(1).max(1);
        (x.saturating_sub(INSET).min(last) as f32 / last as f32).clamp(0.0, 1.0)
    }

    /// Draw the line in the columns `x..x + width` of a row.
    pub fn draw(&self, grid: &mut Grid, x: i32, y: i32, width: usize, palette: &Palette) {
        let cells = Self::cells(width);
        if cells < 2 {
            return;
        }
        let at = |fraction: f32| (fraction.clamp(0.0, 1.0) * (cells - 1) as f32).round() as usize;
        let here = at(self.fraction);
        let mut ticks = vec![false; cells];
        for &mark in self.marks.iter().filter(|&&mark| mark > 0.0) {
            ticks[at(mark)] = true;
        }
        for (cell, &tick) in ticks.iter().enumerate() {
            let done = cell < here;
            let ch = match (cell == here, tick, done) {
                (true, _, _) => '●',
                (_, true, true) => '╋',
                (_, true, false) => '┼',
                (_, false, true) => '━',
                (_, false, false) => '─',
            };
            let style = if done || cell == here { palette.accent } else { palette.muted };
            let mut buffer = [0; 4];
            grid.put(x + (INSET + cell) as i32, y, ch.encode_utf8(&mut buffer), style);
        }
    }
}

/// Draw the status line: `left` from the left edge, cut if it must be,
/// and `right` whole at the right.
pub fn draw_status(grid: &mut Grid, y: i32, left: &str, right: &str, palette: &Palette) {
    let width = grid.width();
    grid.fill(0, y, width, 1, ' ', palette.bar);
    let right_width = text_width(right);
    let shown = right_width + 2 <= width;
    if shown {
        grid.put((width - right_width - 1) as i32, y, right, palette.bar);
    }
    let room = width.saturating_sub(if shown { right_width + 3 } else { 1 });
    grid.put_within(1, y, room, left, palette.bar);
}

/// Draw a line of typing: a label, the text typed (its end, if it is
/// too long to show whole) and a cursor.
pub fn draw_prompt(grid: &mut Grid, y: i32, label: &str, typed: &str, palette: &Palette) {
    let width = grid.width();
    grid.fill(0, y, width, 1, ' ', palette.bar);
    let pen = grid.put_within(1, y, width.saturating_sub(4), label, palette.bar.bold());
    let room = (width as i32 - pen - 2).max(0) as usize;
    // The end of the text is what is being typed: show that.
    let mut tail = typed;
    while text_width(tail) > room {
        let Some(first) = tail.chars().next() else { break };
        tail = &tail[first.len_utf8()..];
    }
    let pen = grid.put(pen, y, tail, palette.bar);
    grid.put(pen, y, " ", crate::grid::Style::over(palette.focus, palette.bar).reverse());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_fills_and_shows_the_parts() {
        let mut grid = Grid::new(12, 1);
        let progress = Progress { fraction: 0.5, marks: vec![0.0, 0.25, 0.8] };
        progress.draw(&mut grid, 0, 0, 12, &Palette::terminal());
        // Ten cells: the reader at 0.5 is on cell 5 (rounded up from 4.5).
        assert_eq!(grid.row_text(0), " ━━╋━━●─┼── ");
        assert_eq!(Progress::fraction_at(1, 12), 0.0);
        assert_eq!(Progress::fraction_at(10, 12), 1.0);
        assert_eq!(Progress::fraction_at(99, 12), 1.0);
    }

    #[test]
    fn the_status_line_cuts_the_left_and_keeps_the_right() {
        let mut grid = Grid::new(24, 1);
        draw_status(&mut grid, 0, "Chapter the first, of many", "3/9  41%", &Palette::terminal());
        assert_eq!(grid.row_text(0), " Chapter the … 3/9  41% ");
        draw_prompt(&mut grid, 0, "Search: ", "a long thing to look for", &Palette::terminal());
        assert_eq!(grid.row_text(0), " Search: g to look for  ");
    }
}
