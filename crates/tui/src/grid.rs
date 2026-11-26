//! A screen of character cells, and writing it to a terminal.
//!
//! [`Grid`] is the model: what is in every cell. Everything that draws,
//! draws into a grid and knows nothing of escape sequences. [`Painter`]
//! is the one place that does: it turns a grid into the bytes that make
//! a terminal show it, sending only the rows that changed.

use std::fmt::Write as _;

use crate::width::{cell_width, is_combining};

/// A colour of text or of its background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Paint {
    /// Whatever the terminal is set to.
    #[default]
    Default,
    /// One of the terminal's own sixteen colours, which follow its scheme.
    Ansi(u8),
    Rgb(u8, u8, u8),
}

/// How a cell is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub fg: Paint,
    pub bg: Paint,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub dim: bool,
    /// Text and background exchanged.
    pub reverse: bool,
}

impl Style {
    pub const PLAIN: Style = Style {
        fg: Paint::Default,
        bg: Paint::Default,
        bold: false,
        italic: false,
        underline: false,
        dim: false,
        reverse: false,
    };

    pub const fn fg(self, fg: Paint) -> Self {
        Self { fg, ..self }
    }

    pub const fn bg(self, bg: Paint) -> Self {
        Self { bg, ..self }
    }

    pub const fn bold(self) -> Self {
        Self { bold: true, ..self }
    }

    pub const fn underline(self) -> Self {
        Self { underline: true, ..self }
    }

    pub const fn dim(self) -> Self {
        Self { dim: true, ..self }
    }

    pub const fn reverse(self) -> Self {
        Self { reverse: true, ..self }
    }

    /// This style laid over `under`, as a highlighter is laid over
    /// print: the colours it names replace those below, and the letters
    /// keep their weight and slant.
    pub fn over(self, under: Style) -> Style {
        Style {
            fg: if self.fg == Paint::Default { under.fg } else { self.fg },
            bg: if self.bg == Paint::Default { under.bg } else { self.bg },
            bold: under.bold || self.bold,
            italic: under.italic || self.italic,
            underline: under.underline || self.underline,
            // A mark must be seen: what it colours is not dim.
            dim: self.dim
                || (under.dim && self.fg == Paint::Default && self.bg == Paint::Default && !self.reverse),
            reverse: under.reverse != self.reverse,
        }
    }
}

/// One cell of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// The character; `'\0'` in the right half of a wide character.
    pub ch: char,
    /// An accent drawn over the character, or `'\0'`.
    pub mark: char,
    pub style: Style,
}

const BLANK: Cell = Cell { ch: ' ', mark: '\0', style: Style::PLAIN };
const CONTINUED: char = '\0';

/// A rectangle of cells. Coordinates are signed, and whatever falls
/// outside is left out, so that callers need not clip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    width: usize,
    height: usize,
    cells: Vec<Cell>,
}

impl Grid {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, cells: vec![BLANK; width * height] }
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// Make every cell a blank of the given style.
    pub fn clear(&mut self, style: Style) {
        self.cells.fill(Cell { style, ..BLANK });
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        let inside = x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height;
        inside.then(|| y as usize * self.width + x as usize)
    }

    pub fn cell(&self, x: i32, y: i32) -> Option<&Cell> {
        self.index(x, y).map(|index| &self.cells[index])
    }

    /// Write text from a cell rightwards, on one row. Returns the column
    /// after the text, whether or not all of it was inside.
    pub fn put(&mut self, x: i32, y: i32, text: &str, style: Style) -> i32 {
        let mut pen = x;
        for ch in text.chars() {
            if is_combining(ch) {
                // Onto the character just written.
                if let Some(index) = self.index(pen - 1, y) {
                    let target = if self.cells[index].ch == CONTINUED { index - 1 } else { index };
                    self.cells[target].mark = ch;
                }
                continue;
            }
            let width = cell_width(ch) as i32;
            if width == 0 {
                continue;
            }
            // A wide character needs both its cells.
            if let (Some(index), true) = (self.index(pen, y), self.index(pen + width - 1, y).is_some()) {
                self.cells[index] = Cell { ch, mark: '\0', style };
                if width == 2 {
                    self.cells[index + 1] = Cell { ch: CONTINUED, mark: '\0', style };
                }
            }
            pen += width;
        }
        pen
    }

    /// Write text into at most `room` cells; what does not fit is cut
    /// and ends in an ellipsis. Returns the column after what was written.
    pub fn put_within(&mut self, x: i32, y: i32, room: usize, text: &str, style: Style) -> i32 {
        self.put(x, y, &fitted(text, room), style)
    }

    /// Fill a rectangle with one character.
    pub fn fill(&mut self, x: i32, y: i32, width: usize, height: usize, ch: char, style: Style) {
        for row in y..y + height as i32 {
            for column in x..x + width as i32 {
                if let Some(index) = self.index(column, row) {
                    self.cells[index] = Cell { ch, mark: '\0', style };
                }
            }
        }
    }

    /// Change the style of `width` cells of a row, keeping what is written.
    pub fn restyle(&mut self, x: i32, y: i32, width: usize, change: impl Fn(Style) -> Style) {
        for column in x..x + width as i32 {
            if let Some(index) = self.index(column, y) {
                self.cells[index].style = change(self.cells[index].style);
            }
        }
    }

    /// The characters of a row, for tests and for looking at.
    pub fn row_text(&self, y: usize) -> String {
        let row = self.cells.chunks(self.width.max(1)).nth(y).unwrap_or(&[]);
        let mut text = String::new();
        for cell in row.iter().filter(|cell| cell.ch != CONTINUED) {
            text.push(cell.ch);
            if cell.mark != '\0' {
                text.push(cell.mark);
            }
        }
        text
    }

    fn row(&self, y: usize) -> &[Cell] {
        &self.cells[y * self.width..(y + 1) * self.width]
    }
}

/// `text` cut to `room` cells, ending in an ellipsis if it was cut.
pub fn fitted(text: &str, room: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let width = cell_width(ch);
        if used + width > room {
            // Make room for the ellipsis.
            while used + 1 > room {
                match out.pop() {
                    Some(last) => used -= cell_width(last),
                    None => return out,
                }
            }
            out.push('…');
            return out;
        }
        out.push(ch);
        used += width;
    }
    out
}

/// `text` cut to `room` cells in the middle, so that both its start and
/// its end are kept: the chapters of a book often differ only at the end
/// ("... part one", "... part two").
pub fn fitted_middle(text: &str, room: usize) -> String {
    let total: usize = text.chars().map(cell_width).sum();
    if total <= room || room < 8 {
        return fitted(text, room);
    }
    // About a third of the room goes to the ending.
    let tail_room = room / 3;
    let mut tail = String::new();
    let mut used = 0;
    for ch in text.chars().rev() {
        if used + cell_width(ch) > tail_room {
            break;
        }
        tail.insert(0, ch);
        used += cell_width(ch);
    }
    let head = fitted(text, room - used);
    format!("{head}{}", tail.trim_start())
}

/// How many colours the terminal can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorDepth {
    /// Any colour (24 bits).
    True,
    /// The 256 colours of xterm: the nearest is chosen.
    Indexed,
}

impl ColorDepth {
    /// What the environment says of the terminal (`$COLORTERM`).
    pub fn detect() -> Self {
        match std::env::var("COLORTERM") {
            Ok(value) if value.contains("truecolor") || value.contains("24bit") => ColorDepth::True,
            _ => ColorDepth::Indexed,
        }
    }
}

/// Writes grids to a terminal as escape sequences, remembering what the
/// terminal already shows.
#[derive(Debug)]
pub struct Painter {
    depth: ColorDepth,
    shown: Option<Grid>,
}

impl Painter {
    pub fn new(depth: ColorDepth) -> Self {
        Self { depth, shown: None }
    }

    /// Forget what the terminal shows: the next frame is sent whole.
    pub fn invalidate(&mut self) {
        self.shown = None;
    }

    /// Append to `out` what makes the terminal show `grid`.
    pub fn frame(&mut self, grid: &Grid, out: &mut String) {
        let same_size =
            self.shown.as_ref().is_some_and(|shown| (shown.width, shown.height) == (grid.width, grid.height));
        // All at once, so that a half-drawn screen is never seen.
        out.push_str("\x1b[?2026h");
        if !same_size {
            out.push_str("\x1b[0m\x1b[2J");
            self.shown = None;
        }
        for y in 0..grid.height {
            let row = grid.row(y);
            if self.shown.as_ref().is_some_and(|shown| shown.row(y) == row) {
                continue;
            }
            let _ = write!(out, "\x1b[{};1H", y + 1);
            let mut current = None;
            for cell in row.iter().filter(|cell| cell.ch != CONTINUED) {
                if current != Some(cell.style) {
                    self.style(cell.style, out);
                    current = Some(cell.style);
                }
                out.push(cell.ch);
                if cell.mark != '\0' {
                    out.push(cell.mark);
                }
            }
        }
        out.push_str("\x1b[0m\x1b[?2026l");
        self.shown = Some(grid.clone());
    }

    fn style(&self, style: Style, out: &mut String) {
        out.push_str("\x1b[0");
        let attributes =
            [(style.bold, 1), (style.dim, 2), (style.italic, 3), (style.underline, 4), (style.reverse, 7)];
        for (_, code) in attributes.iter().filter(|(on, _)| *on) {
            let _ = write!(out, ";{code}");
        }
        self.paint(style.fg, 30, out);
        self.paint(style.bg, 40, out);
        out.push('m');
    }

    /// `base` is 30 for text and 40 for the background.
    fn paint(&self, paint: Paint, base: u8, out: &mut String) {
        let _ = match (paint, self.depth) {
            (Paint::Default, _) => Ok(()),
            (Paint::Ansi(n), _) if n < 8 => write!(out, ";{}", base + n),
            (Paint::Ansi(n), _) => write!(out, ";{}", base + 60 + (n & 7)),
            (Paint::Rgb(r, g, b), ColorDepth::True) => write!(out, ";{};2;{r};{g};{b}", base + 8),
            (Paint::Rgb(r, g, b), ColorDepth::Indexed) => write!(out, ";{};5;{}", base + 8, indexed(r, g, b)),
        };
    }
}

/// The nearest of xterm's 256 colours: its 6x6x6 cube or its grey ramp.
fn indexed(r: u8, g: u8, b: u8) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let level = |value: u8| (0..6).min_by_key(|&i| LEVELS[i].abs_diff(value)).unwrap_or(0);
    let (ri, gi, bi) = (level(r), level(g), level(b));
    let cube = (LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    let mean = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
    let step = (mean.saturating_sub(8) + 5) / 10;
    let step = step.min(23) as u8;
    let grey = 8 + 10 * step;
    let distance = |(x, y, z): (u8, u8, u8)| {
        u32::from(x.abs_diff(r)).pow(2) + u32::from(y.abs_diff(g)).pow(2) + u32::from(z.abs_diff(b)).pow(2)
    };
    if distance((grey, grey, grey)) < distance(cube) {
        232 + step
    } else {
        (16 + 36 * ri + 6 * gi + bi) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_clipped_and_wide_characters_take_two_cells() {
        let mut grid = Grid::new(6, 2);
        assert_eq!(grid.put(-2, 0, "abcdef", Style::PLAIN), 4);
        assert_eq!(grid.row_text(0), "cdef  ");
        assert_eq!(grid.put(0, 1, "漢a\u{301}字字", Style::PLAIN), 7);
        // The last character has only one cell left and is left out.
        assert_eq!(grid.row_text(1), "漢a\u{301}字 ");
        grid.put(0, 9, "nowhere", Style::PLAIN);
    }

    #[test]
    fn long_text_ends_in_an_ellipsis() {
        assert_eq!(fitted("Глава первая", 20), "Глава первая");
        assert_eq!(fitted("Глава первая", 8), "Глава п…");
        assert_eq!(fitted("漢字漢字", 5), "漢字…");
        assert_eq!(fitted("abc", 0), "");
        let one = fitted_middle("Глава четвёртая. Скептические сомнения. Часть первая", 30);
        let two = fitted_middle("Глава четвёртая. Скептические сомнения. Часть вторая", 30);
        assert_eq!(one, "Глава четвёртая. Ск…сть первая");
        assert_ne!(one, two);
        assert_eq!(fitted_middle("short", 30), "short");
    }

    #[test]
    fn a_mark_keeps_the_letters_and_takes_the_colours() {
        let text = Style::PLAIN.bold().fg(Paint::Ansi(4));
        let mark = Style::PLAIN.fg(Paint::Ansi(0)).bg(Paint::Ansi(3));
        let both = mark.over(text);
        assert!(both.bold);
        assert_eq!((both.fg, both.bg), (Paint::Ansi(0), Paint::Ansi(3)));
        assert!(Style::PLAIN.reverse().over(Style::PLAIN).reverse);
        assert!(!Style::PLAIN.reverse().over(Style::PLAIN.dim()).dim);
    }

    #[test]
    fn only_changed_rows_are_sent() {
        let mut painter = Painter::new(ColorDepth::True);
        let mut grid = Grid::new(4, 2);
        grid.put(0, 0, "one", Style::PLAIN);
        grid.put(0, 1, "two", Style::PLAIN.bold().fg(Paint::Rgb(1, 2, 3)));
        let mut first = String::new();
        painter.frame(&grid, &mut first);
        assert!(first.contains("\x1b[2J") && first.contains("\x1b[1;1H") && first.contains("one"));
        assert!(first.contains("\x1b[0;1;38;2;1;2;3mtwo"));

        grid.put(0, 1, "TWO", Style::PLAIN);
        let mut second = String::new();
        painter.frame(&grid, &mut second);
        assert!(!second.contains("one") && !second.contains("\x1b[2J"));
        assert!(second.contains("\x1b[2;1H\x1b[0mTWO"));

        let mut third = String::new();
        painter.frame(&grid, &mut third);
        assert_eq!(third, "\x1b[?2026h\x1b[0m\x1b[?2026l", "nothing changed");
    }

    #[test]
    fn colours_fall_back_to_the_nearest_of_256() {
        assert_eq!(indexed(255, 255, 255), 231);
        assert_eq!(indexed(0, 0, 0), 16);
        assert_eq!(indexed(128, 128, 128), 244);
        assert_eq!(indexed(255, 0, 0), 196);
        let mut out = String::new();
        Painter::new(ColorDepth::Indexed)
            .style(Style::PLAIN.bg(Paint::Rgb(255, 0, 0)).fg(Paint::Ansi(9)), &mut out);
        assert_eq!(out, "\x1b[0;91;48;5;196m");
    }
}
