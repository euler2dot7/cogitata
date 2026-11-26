//! The list of keys, in a box over the page.

use crate::command::HELP;
use crate::grid::{Grid, Style};
use crate::palette::Palette;
use crate::panel::wrap;
use crate::width::text_width;

/// Below this many columns inside the box, what a key does is written
/// under the key instead of beside it.
const SIDE_BY_SIDE: usize = 56;
const KEYS_COLUMN: usize = 26;
const WIDEST: usize = 78;

/// Every line of the help, set for a box `width` cells wide inside.
fn lines(width: usize, palette: &Palette) -> Vec<(String, Style)> {
    let plain = palette.panel;
    let keys = palette.accent.over(palette.panel);
    let mut out = Vec::new();
    for section in HELP {
        if !out.is_empty() {
            out.push((String::new(), plain));
        }
        out.push((section.title.to_owned(), plain.bold().underline()));
        for &(key, what) in section.entries {
            if width >= SIDE_BY_SIDE {
                let pad = KEYS_COLUMN.saturating_sub(text_width(key));
                let room = width.saturating_sub(KEYS_COLUMN + 2);
                for (number, part) in wrap(what, room).into_iter().enumerate() {
                    let lead = if number == 0 {
                        format!("{key}{}", " ".repeat(pad))
                    } else {
                        " ".repeat(KEYS_COLUMN)
                    };
                    out.push((format!("{lead}  {part}"), if number == 0 { keys } else { plain }));
                }
            } else {
                out.push((key.to_owned(), keys));
                out.extend(
                    wrap(what, width.saturating_sub(2)).into_iter().map(|part| (format!("  {part}"), plain)),
                );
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
    let all = lines(inner, palette);
    let shown = all.len().min(rows - 4);
    let furthest = all.len() - shown;
    let scroll = scroll.min(furthest);
    let (width, height) = (inner + 4, shown + 2);
    let (x, y) = (((columns - width) / 2) as i32, ((rows - height) / 2) as i32);

    let frame = palette.muted.over(palette.panel);
    grid.fill(x, y, width, height, ' ', palette.panel);
    grid.fill(x, y, width, 1, '─', frame);
    grid.fill(x, y + height as i32 - 1, width, 1, '─', frame);
    grid.put(x + 2, y, " Keys and mouse ", palette.panel.bold());
    let foot = if furthest > 0 { " Up, Down: more · Esc: close " } else { " Esc: close " };
    grid.put_within(x + 2, y + height as i32 - 1, width.saturating_sub(4), foot, frame);

    for (line, (text, style)) in all.iter().skip(scroll).take(shown).enumerate() {
        // The keys stand out; what they do is ordinary text beside them.
        let row = y + 1 + line as i32;
        let split = if inner >= SIDE_BY_SIDE && *style != palette.panel.bold().underline() {
            text.char_indices().nth(KEYS_COLUMN).map_or(text.len(), |(at, _)| at)
        } else {
            text.len()
        };
        let pen = grid.put_within(x + 2, row, inner, &text[..split], *style);
        let room = (x + 2 + inner as i32 - pen).max(0) as usize;
        grid.put_within(pen, row, room, &text[split..], palette.panel);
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
