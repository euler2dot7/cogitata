//! The list of keys, in a box over the page.

use std::borrow::Cow;

use cogitata_locale::say;

use crate::command::HELP;
use crate::grid::Grid;
use crate::palette::Palette;
use crate::panel::wrap;
use crate::width::text_width;

/// Below this many columns inside the box, what a key does is written
/// under the key instead of beside it.
const SIDE_BY_SIDE: usize = 56;
/// The least width of the column of keys; wider if a language needs it.
const KEYS_COLUMN: usize = 26;
const WIDEST: usize = 78;

/// A line of the help: what stands first, in a style that makes it stand
/// out, and what stands `at` a column beside it.
#[derive(Debug, Default)]
struct Line {
    lead: Cow<'static, str>,
    title: bool,
    at: usize,
    rest: String,
}

/// Every line of the help, set for a box `width` cells wide inside.
fn lines(width: usize) -> Vec<Line> {
    let presses = HELP.iter().flat_map(|section| section.entries).map(|(press, _)| press.words());
    let widest = presses.map(|words| text_width(&words)).max().unwrap_or(0);
    let column = widest.clamp(KEYS_COLUMN, (width / 2).max(KEYS_COLUMN)) + 2;
    let mut out = Vec::new();
    for section in HELP {
        if !out.is_empty() {
            out.push(Line::default());
        }
        out.push(Line { lead: section.title.text().into(), title: true, ..Line::default() });
        for (press, what) in section.entries {
            let mut lead = press.words();
            let at = if width >= SIDE_BY_SIDE { column } else { 2 };
            if width < SIDE_BY_SIDE {
                out.push(Line { lead: std::mem::take(&mut lead), ..Line::default() });
            }
            for rest in wrap(what.text(), width.saturating_sub(at)) {
                out.push(Line { lead: std::mem::take(&mut lead), title: false, at, rest });
            }
        }
    }
    out
}

/// Draw the help from its line `scroll` on. Returns the furthest it can
/// be scrolled, so that the caller can keep `scroll` within it.
pub fn draw_help(grid: &mut Grid, scroll: usize, palette: &Palette) -> usize {
    let (columns, rows) = (grid.width(), grid.height());
    if columns < 12 || rows < 5 {
        return 0;
    }
    let inner = (columns - 6).min(WIDEST);
    let all = lines(inner);
    let shown = all.len().min(rows - 4);
    let furthest = all.len() - shown;
    let scroll = scroll.min(furthest);
    let (width, height) = (inner + 4, shown + 2);
    let (x, y) = (((columns - width) / 2) as i32, ((rows - height) / 2) as i32);

    let frame = palette.muted.over(palette.panel);
    grid.fill(x, y, width, height, ' ', palette.panel);
    grid.fill(x, y, width, 1, '─', frame);
    grid.fill(x, y + height as i32 - 1, width, 1, '─', frame);
    let title = format!(" {} ", say::HELP_TITLE);
    grid.put_within(x + 2, y, inner, &title, palette.panel.bold());
    let foot = format!(" {} ", if furthest > 0 { say::HELP_MORE } else { say::HELP_CLOSE });
    grid.put_within(x + 2, y + height as i32 - 1, inner, &foot, frame);

    for (number, line) in all.iter().skip(scroll).take(shown).enumerate() {
        // The keys stand out; what they do is ordinary text beside them.
        let row = y + 1 + number as i32;
        let style = match line.title {
            true => palette.panel.bold().underline(),
            false => palette.accent.over(palette.panel),
        };
        let room = if line.rest.is_empty() { inner } else { line.at.saturating_sub(1) };
        grid.put_within(x + 2, row, room, &line.lead, style);
        let rest = inner.saturating_sub(line.at);
        grid.put_within(x + 2 + line.at as i32, row, rest, &line.rest, palette.panel);
    }
    furthest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_beside_their_meaning_when_wide_and_above_it_when_narrow() {
        let palette = Palette::terminal();
        let mut wide = Grid::new(90, 60);
        assert_eq!(draw_help(&mut wide, 0, &palette), 0, "everything fits");
        let text: Vec<String> = (0..60).map(|y| wide.row_text(y)).collect();
        assert!(text.iter().any(|line| line.contains("Space  PgDn  Right") && line.contains("Next page")));

        let mut narrow = Grid::new(40, 12);
        let furthest = draw_help(&mut narrow, 0, &palette);
        assert!(furthest > 0);
        let text: Vec<String> = (0..12).map(|y| narrow.row_text(y)).collect();
        let keys = text.iter().position(|line| line.contains("Space  PgDn  Right")).unwrap();
        assert!(text[keys + 1].contains("Next page") && !text[keys].contains("Next page"));
        // Scrolled to the end, the last entry is in view.
        draw_help(&mut narrow, usize::MAX, &palette);
        assert!((0..12).any(|y| narrow.row_text(y).contains("Quit")));
    }
}
