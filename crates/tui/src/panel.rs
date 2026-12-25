//! The side panel: a list under three tabs.
//!
//! The panel is a list component and nothing more. It is given rows to
//! show and says which was chosen; what the rows stand for (a chapter,
//! a bookmark) is the business of whoever made them.

use std::ops::Range;

use cogitata_locale::{line_end, say};

use crate::grid::{fitted, fitted_middle, Grid};
use crate::palette::Palette;
use crate::width::text_width;

/// What the panel lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Contents,
    Bookmarks,
    Highlights,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Contents, Tab::Bookmarks, Tab::Highlights];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Contents => say::CONTENTS.text(),
            Tab::Bookmarks => say::BOOKMARKS.text(),
            Tab::Highlights => say::HIGHLIGHTS.text(),
        }
    }

    /// The tab `steps` after this one, round and round.
    pub fn stepped(self, steps: isize) -> Tab {
        let count = Self::ALL.len() as isize;
        let index = Self::ALL.iter().position(|&tab| tab == self).unwrap_or(0) as isize;
        Self::ALL[(index + steps).rem_euclid(count) as usize]
    }

    /// What an empty list says instead.
    fn hint(self) -> &'static str {
        match self {
            Tab::Contents => say::NO_CONTENTS.text(),
            Tab::Bookmarks => say::NO_BOOKMARKS_HERE.text(),
            Tab::Highlights => say::NO_HIGHLIGHTS_HERE.text(),
        }
    }
}

/// One line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    /// Shown at the right, out of the way: where the row leads.
    pub detail: String,
    /// How far the row is indented (nesting of contents).
    pub depth: usize,
    /// The reader is here now.
    pub current: bool,
    /// Cut too long a text in the middle rather than at the end: its
    /// ending tells it from its neighbours.
    pub keep_end: bool,
}

/// What is at a cell of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Tab(Tab),
    Row(usize),
    Nothing,
}

/// Rows of the panel above its list: the tabs and a rule.
const HEADER_ROWS: usize = 2;

/// The columns of the panel that the titles of its tabs take, each two
/// cells from the one before: where they are drawn, and where a click
/// is on them. Counted in cells, which is not letters in every language.
fn tab_columns<const N: usize>(titles: [&str; N]) -> [Range<usize>; N] {
    let mut left = 1;
    titles.map(|title| {
        let columns = left..left + text_width(title);
        left = columns.end + 2;
        columns
    })
}

#[derive(Debug)]
pub struct Panel {
    tab: Tab,
    rows: Vec<Row>,
    selected: usize,
    /// The first row shown.
    scroll: usize,
}

impl Panel {
    pub fn new(tab: Tab, rows: Vec<Row>, selected: usize) -> Self {
        let selected = selected.min(rows.len().saturating_sub(1));
        // Until the height is known: `draw` brings the selection into view.
        Self { tab, rows, selected, scroll: 0 }
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// The row the keyboard is on; `None` in an empty list.
    pub fn selected(&self) -> Option<usize> {
        (!self.rows.is_empty()).then_some(self.selected)
    }

    /// Move the selection by `rows` (negative is up), stopping at the ends.
    pub fn move_by(&mut self, rows: isize) {
        let last = self.rows.len().saturating_sub(1) as isize;
        self.selected = (self.selected as isize + rows).clamp(0, last.max(0)) as usize;
    }

    pub fn move_to_end(&mut self, bottom: bool) {
        self.selected = if bottom { self.rows.len().saturating_sub(1) } else { 0 };
    }

    /// Move what is shown without moving the selection (the wheel).
    pub fn scroll_by(&mut self, rows: isize, height: usize) {
        let last = self.rows.len().saturating_sub(list_height(height)) as isize;
        self.scroll = (self.scroll as isize + rows).clamp(0, last.max(0)) as usize;
        // The selection follows only as far as it must to stay in view.
        let shown = self.scroll..self.scroll + list_height(height).max(1);
        self.selected =
            self.selected.clamp(shown.start, shown.end - 1).min(self.rows.len().saturating_sub(1));
    }

    /// What is at a cell, counted from the panel's top-left corner.
    pub fn hit(&self, x: usize, y: usize) -> Hit {
        if y == 0 {
            let columns = tab_columns(Tab::ALL.map(Tab::title));
            let tab = columns.iter().position(|columns| columns.contains(&x));
            return tab.map_or(Hit::Nothing, |tab| Hit::Tab(Tab::ALL[tab]));
        }
        match y.checked_sub(HEADER_ROWS).map(|row| row + self.scroll) {
            Some(row) if row < self.rows.len() => Hit::Row(row),
            _ => Hit::Nothing,
        }
    }

    /// Show other rows (the list changed, or where the reader is did),
    /// leaving the selection where it was as far as there are rows.
    pub fn set_rows(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.scroll = self.scroll.min(self.rows.len().saturating_sub(1));
    }

    /// Select a row by its number.
    pub fn select(&mut self, row: usize) {
        self.selected = row.min(self.rows.len().saturating_sub(1));
    }

    /// Draw the panel in the columns `x..x + width` over the whole height
    /// of `height` rows; the last column is its edge.
    pub fn draw(&mut self, grid: &mut Grid, x: i32, width: usize, height: usize, palette: &Palette) {
        if width < 4 || height == 0 {
            return;
        }
        let inner = width - 1;
        grid.fill(x, 0, inner, height, ' ', palette.panel);
        grid.fill(x + inner as i32, 0, 1, height, '│', palette.muted.over(palette.panel));

        for (tab, columns) in Tab::ALL.into_iter().zip(tab_columns(Tab::ALL.map(Tab::title))) {
            let style = if tab == self.tab {
                palette.accent.over(palette.panel).underline()
            } else {
                palette.muted.over(palette.panel)
            };
            let room = inner.saturating_sub(columns.start);
            grid.put_within(x + columns.start as i32, 0, room, tab.title(), style);
        }
        grid.fill(x, 1, inner, 1, '─', palette.muted.over(palette.panel));

        let list = list_height(height);
        if self.rows.is_empty() {
            let hint = palette.muted.over(palette.panel);
            for (line, text) in wrap(self.tab.hint(), inner.saturating_sub(2)).iter().enumerate().take(list) {
                grid.put(x + 1, (HEADER_ROWS + 1 + line) as i32, text, hint);
            }
            return;
        }
        // Keep the selection in view.
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if list > 0 && self.selected >= self.scroll + list {
            self.scroll = self.selected + 1 - list;
        }
        for (line, (index, row)) in self.rows.iter().enumerate().skip(self.scroll).take(list).enumerate() {
            let y = (HEADER_ROWS + line) as i32;
            let base = if row.current { palette.panel.bold() } else { palette.panel };
            let style = if index == self.selected { palette.focus.over(base) } else { base };
            grid.fill(x, y, inner, 1, ' ', style);
            if row.current {
                grid.put(x, y, "▌", palette.accent.over(style));
            }
            let indent = 1 + 2 * row.depth.min(4);
            let detail = text_width(&row.detail);
            let room = inner.saturating_sub(indent + if detail > 0 { detail + 2 } else { 1 });
            let text = if row.keep_end { fitted_middle(&row.text, room) } else { fitted(&row.text, room) };
            grid.put(x + indent as i32, y, &text, style);
            if detail > 0 && inner > indent + detail + 4 {
                let muted = if index == self.selected { style } else { palette.muted.over(style) };
                grid.put(x + (inner - detail - 1) as i32, y, &row.detail, muted);
            }
        }
    }
}

fn list_height(height: usize) -> usize {
    height.saturating_sub(HEADER_ROWS)
}

/// Break text into lines of at most `width` cells, at spaces where it can.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split_whitespace() {
            let mut word = word;
            loop {
                let needed = text_width(word) + usize::from(used > 0);
                if used + needed <= width {
                    if used > 0 {
                        line.push(' ');
                    }
                    line.push_str(word);
                    used += needed;
                    break;
                }
                if used > 0 {
                    lines.push(std::mem::take(&mut line));
                    used = 0;
                    continue;
                }
                // A word longer than a line is cut where the line ends.
                let mut cells = 0;
                let cut = word
                    .char_indices()
                    .find(|&(_, ch)| {
                        cells += crate::width::cell_width(ch);
                        cells > width
                    })
                    .map_or(word.len(), |(at, _)| at)
                    .max(word.chars().next().map_or(0, char::len_utf8));
                let cut = word[cut..].chars().next().map_or(cut, |next| line_end(&word[..cut], next));
                lines.push(word[..cut].to_owned());
                word = &word[cut..];
                if word.is_empty() {
                    break;
                }
            }
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_that_closes_something_begins_no_line() {
        assert_eq!(wrap("书签、菜单", 4), ["书", "签、", "菜单"]);
        assert_eq!(wrap("书签菜单", 4), ["书签", "菜单"]);
        assert_eq!(wrap("如纸质书），或", 10), ["如纸质", "书），或"]);
        assert_eq!(wrap("a longer word", 6), ["a", "longer", "word"]);
    }

    fn rows(count: usize) -> Vec<Row> {
        (0..count)
            .map(|n| Row {
                text: format!("Chapter {n}"),
                detail: format!("{n}%"),
                depth: 0,
                current: n == 2,
                keep_end: true,
            })
            .collect()
    }

    #[test]
    fn a_tab_is_where_its_title_is_drawn_in_any_alphabet() {
        // Cyrillic letters are two bytes and one cell each, Chinese ones
        // three bytes and two cells.
        assert_eq!(tab_columns(["Оглавление", "Закладки", "Цитаты"]), [1..11, 13..21, 23..29]);
        assert_eq!(tab_columns(["目录", "书签", "高亮"]), [1..5, 7..11, 13..17]);
        let panel = Panel::new(Tab::Contents, Vec::new(), 0);
        assert_eq!((panel.hit(0, 0), panel.hit(9, 0)), (Hit::Nothing, Hit::Nothing), "between two titles");
        assert_eq!(
            (panel.hit(11, 0), panel.hit(22, 0)),
            (Hit::Tab(Tab::Bookmarks), Hit::Tab(Tab::Highlights))
        );
    }

    #[test]
    fn the_selection_stays_in_view() {
        let palette = Palette::terminal();
        let mut grid = Grid::new(30, 6);
        let mut panel = Panel::new(Tab::Contents, rows(10), 7);
        panel.draw(&mut grid, 0, 30, 6, &palette);
        // Four rows of list: rows 4 to 7 are shown.
        assert!(grid.row_text(0).starts_with(" Contents  Bookmarks  Highli"));
        assert!(grid.row_text(2).contains("Chapter 4") && grid.row_text(5).contains("Chapter 7"));
        assert!(grid.row_text(5).contains("7%") && grid.row_text(5).ends_with('│'));
        assert_eq!(panel.hit(3, 5), Hit::Row(7));
        assert_eq!(panel.hit(3, 0), Hit::Tab(Tab::Contents));
        assert_eq!(panel.hit(12, 0), Hit::Tab(Tab::Bookmarks));
        assert_eq!(panel.hit(3, 1), Hit::Nothing);

        panel.move_by(-100);
        assert_eq!(panel.selected(), Some(0));
        panel.draw(&mut grid, 0, 30, 6, &palette);
        assert!(grid.row_text(2).contains("Chapter 0"));
        panel.scroll_by(3, 6);
        assert_eq!(panel.selected(), Some(3), "the selection is carried along, no further than needed");
        panel.move_to_end(true);
        panel.draw(&mut grid, 0, 30, 6, &palette);
        assert!(grid.row_text(5).contains("Chapter 9"));
    }

    #[test]
    fn an_empty_list_explains_itself() {
        let mut grid = Grid::new(40, 8);
        let mut panel = Panel::new(Tab::Bookmarks, Vec::new(), 0);
        panel.draw(&mut grid, 0, 40, 8, &Palette::terminal());
        assert!(grid.row_text(3).contains("No bookmarks yet."));
        assert_eq!(panel.selected(), None);
        assert_eq!(Tab::Contents.stepped(-1), Tab::Highlights);
    }

    #[test]
    fn wrapping() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij kl", 4), ["abcd", "efgh", "ij", "kl"]);
        assert_eq!(wrap("a\n\nb", 9), ["a", "", "b"]);
    }
}
