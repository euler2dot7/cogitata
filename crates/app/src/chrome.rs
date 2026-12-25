//! The reader's own interface elements, drawn with the same primitives as
//! the book: the status line, the help screen and the bottom sheet used for
//! notes. The sidebar and the top bar have files of their own.

use std::borrow::Cow;

use cogitata_engine::HelpSection;
use cogitata_fonts::{Family, FontBackend, FontKey};
use cogitata_locale::{line_end, say};
use cogitata_render::{draw_text, Canvas, Color, Theme};

use crate::icons::fill_shape;

pub const UI_FONT: FontKey = FontKey::regular(Family::Sans);
pub const UI_BOLD: FontKey = FontKey { family: Family::Sans, bold: true, italic: false };
const UI_ITALIC: FontKey = FontKey { family: Family::Sans, bold: false, italic: true };
/// Sizes in logical pixels; multiplied by the display scale when drawn.
const STATUS_PX: f32 = 13.0;
const ROW_PX: f32 = 15.0;
pub const PANEL_PADDING: f32 = 28.0;
const HELP_ROW_HEIGHT: f32 = 26.0;
const HELP_MAX_WIDTH: f32 = 980.0;
/// The help screen uses two columns from this panel width up.
const HELP_TWO_COLUMNS: f32 = 720.0;
const SHEET_PX: f32 = 15.0;
const SHEET_PADDING: f32 = 16.0;
const SHEET_MAX_LINES: usize = 8;

/// The background of interface surfaces (bars, panels): the page colour,
/// slightly towards the text colour so that it reads as a separate layer.
pub fn surface(theme: &Theme) -> Color {
    theme.background.mix(theme.text, 12)
}

/// Hairlines that separate a surface from the page.
pub fn border(theme: &Theme) -> Color {
    theme.background.mix(theme.text, 44)
}

/// Fill a rectangle (left, top, width, height) whose corners are rounded
/// at its left and at its right end, as asked. Only the corners are
/// sampled for smooth edges, so a large one costs little.
pub fn fill_rounded(
    canvas: &mut Canvas<'_>,
    (left, top, width, height): (f32, f32, f32, f32),
    (at_left, at_right): (bool, bool),
    radius: f32,
    color: Color,
) {
    let (x0, y0) = (left.round(), top.round());
    let (width, height) = ((left + width).round() - x0, (top + height).round() - y0);
    let size = radius.ceil().min((width / 2.0).floor()).min((height / 2.0).floor()).max(0.0);
    let mut rect = |x: f32, y: f32, w: f32, h: f32| {
        canvas.fill_rect(x as i32, y as i32, w.max(0.0) as u32, h.max(0.0) as u32, color);
    };
    rect(x0, y0 + size, width, height - 2.0 * size);
    let (from, to) = (if at_left { size } else { 0.0 }, if at_right { size } else { 0.0 });
    for y in [y0, y0 + height - size] {
        rect(x0 + from, y, width - from - to, size);
    }
    for (rounded, x, centre_x) in [(at_left, x0, size), (at_right, x0 + width - size, 0.0)] {
        for (y, centre_y) in [(y0, size), (y0 + height - size, 0.0)] {
            if rounded && size > 0.0 {
                fill_shape(canvas, (x, y), (size, size), color, |x, y| {
                    (x - centre_x).hypot(y - centre_y) <= size
                });
            }
        }
    }
}

/// The ground of a box that comes up over the page - a menu, a panel:
/// a surface with a hairline around it and rounded corners.
pub fn draw_popup(canvas: &mut Canvas<'_>, theme: &Theme, scale: f32, frame: (f32, f32, f32, f32)) {
    let round = 8.0 * scale;
    let (left, top, width, height) = frame;
    let outer = (left - 1.0, top - 1.0, width + 2.0, height + 2.0);
    fill_rounded(canvas, outer, (true, true), round + 1.0, border(theme));
    fill_rounded(canvas, frame, (true, true), round, surface(theme));
}

/// Shorten `text` with an ellipsis so it is at most `max_width` wide.
pub fn elide<'a>(
    fonts: &dyn FontBackend,
    font: FontKey,
    px: f32,
    text: &'a str,
    max_width: f32,
) -> Cow<'a, str> {
    if fonts.text_width(font, px, text) <= max_width {
        return Cow::Borrowed(text);
    }
    let mut budget = max_width - fonts.advance(font, px, '…');
    let mut end = 0;
    for (at, ch) in text.char_indices() {
        budget -= fonts.advance(font, px, ch);
        if budget < 0.0 {
            break;
        }
        end = at + ch.len_utf8();
    }
    Cow::Owned(format!("{}…", text[..end].trim_end()))
}

/// Break `text` into lines at most `width` wide. Explicit newlines are
/// kept; words longer than a line are split.
pub fn wrap(fonts: &dyn FontBackend, font: FontKey, px: f32, text: &str, width: f32) -> Vec<String> {
    let space = fonts.advance(font, px, ' ');
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut used = 0.0;
        for word in paragraph.split(' ') {
            let word_width = fonts.text_width(font, px, word);
            if !line.is_empty() && used + space + word_width > width {
                lines.push(std::mem::take(&mut line));
                used = 0.0;
            }
            if !line.is_empty() {
                line.push(' ');
                used += space;
            }
            for ch in word.chars() {
                let advance = fonts.advance(font, px, ch);
                // Only a word longer than a line is taken apart.
                if word_width > width && used + advance > width && !line.is_empty() {
                    let next = line.split_off(line_end(&line, ch));
                    lines.push(std::mem::replace(&mut line, next));
                    used = fonts.text_width(font, px, &line);
                }
                line.push(ch);
                used += advance;
            }
        }
        lines.push(line);
    }
    lines
}

/// Draw the status line in the bottom margin: `left` at the left edge of
/// the text column, `right` at its right edge.
#[allow(clippy::too_many_arguments)]
pub fn draw_status(
    canvas: &mut Canvas<'_>,
    fonts: &dyn FontBackend,
    theme: &Theme,
    scale: f32,
    column: (f32, f32),
    baseline: f32,
    left: &str,
    right: &str,
) {
    let px = STATUS_PX * scale;
    let (x, width) = column;
    let right_width = fonts.text_width(UI_FONT, px, right);
    draw_text(canvas, fonts, UI_FONT, px, x + width - right_width, baseline, right, theme.muted);
    let left = elide(fonts, UI_FONT, px, left, width - right_width - 2.0 * px);
    draw_text(canvas, fonts, UI_FONT, px, x, baseline, &left, theme.muted);
}

/// What a bottom sheet shows.
pub struct Sheet<'a> {
    /// Colour of the bar beside the quote (the highlight's colour).
    pub accent: Color,
    /// The highlighted text; shown on one line, shortened to fit.
    pub quote: &'a str,
    /// The note. When `editing`, a caret is drawn after it.
    pub body: &'a str,
    pub editing: bool,
    /// Key hints.
    pub hint: &'a str,
}

/// Draw a sheet across the bottom of the view, with its content aligned
/// to the text column.
pub fn draw_sheet(
    canvas: &mut Canvas<'_>,
    fonts: &dyn FontBackend,
    theme: &Theme,
    scale: f32,
    column: (f32, f32),
    sheet: &Sheet<'_>,
) {
    let px = SHEET_PX * scale;
    let small = STATUS_PX * scale;
    let padding = SHEET_PADDING * scale;
    let line_height = (px * 1.45).round();
    let (x, width) = column;

    let body = if sheet.body.is_empty() && !sheet.editing { say::NO_NOTE_YET.text() } else { sheet.body };
    let mut lines = wrap(fonts, UI_FONT, px, body, width);
    // While typing, the end of the note is what must stay visible.
    let hidden = lines.len().saturating_sub(SHEET_MAX_LINES);
    lines.drain(..hidden);

    let height = padding * 2.0 + line_height * (lines.len() as f32 + 1.0) + small * 2.2;
    let top = (canvas.height() as f32 - height).max(0.0).round();
    canvas.fill_rect(
        0,
        top as i32,
        canvas.width(),
        height.ceil() as u32 + 1,
        theme.background.mix(theme.text, 16),
    );
    canvas.fill_rect(0, top as i32, canvas.width(), 1, theme.muted);

    // Quote, with a bar in the highlight colour.
    let mut baseline = top + padding + px;
    let bar = (4.0 * scale).round();
    canvas.fill_rect(x as i32, (baseline - px) as i32, bar as u32, (px * 1.3) as u32, sheet.accent);
    let quote = sheet.quote.replace('\n', " ");
    let quote = elide(fonts, UI_ITALIC, px, &quote, width - bar - px);
    draw_text(canvas, fonts, UI_ITALIC, px, x + bar + px * 0.6, baseline, &quote, theme.muted);

    let body_color = if sheet.body.is_empty() && !sheet.editing { theme.muted } else { theme.text };
    let mut end = x;
    for line in &lines {
        baseline += line_height;
        end = draw_text(canvas, fonts, UI_FONT, px, x, baseline, line, body_color);
    }
    if sheet.editing {
        canvas.fill_rect(
            end.round() as i32 + 1,
            (baseline - px * 0.85) as i32,
            (scale * 1.5).max(1.0) as u32,
            px as u32,
            theme.text,
        );
    }
    baseline += small * 2.0;
    let hint = elide(fonts, UI_FONT, small, sheet.hint, width);
    draw_text(canvas, fonts, UI_FONT, small, x, baseline, &hint, theme.muted);
}

/// Clear the view and draw a panel's heading with a rule under it.
/// Returns the panel's left edge, its width and the y of the rule.
/// The heading of a screen that has the whole window, with a rule under
/// it. Returns the column the screen has (left edge, width) and where
/// the rule is.
pub fn draw_panel_heading(
    canvas: &mut Canvas<'_>,
    fonts: &dyn FontBackend,
    theme: &Theme,
    scale: f32,
    max_width: f32,
    heading: &str,
) -> (f32, f32, f32) {
    let padding = PANEL_PADDING * scale;
    let panel_width = (canvas.width() as f32 - 2.0 * padding).min(max_width * scale).max(1.0);
    let x = ((canvas.width() as f32 - panel_width) / 2.0).round();
    canvas.clear(theme.background);
    let heading_px = ROW_PX * scale * 1.25;
    let heading = elide(fonts, UI_BOLD, heading_px, heading, panel_width);
    draw_text(canvas, fonts, UI_BOLD, heading_px, x, padding + heading_px, &heading, theme.text);
    let rule_y = (padding + heading_px * 1.6).round();
    canvas.fill_rect(x as i32, rule_y as i32, panel_width as u32, 1, theme.muted);
    (x, panel_width, rule_y)
}

/// A line of the help screen.
enum HelpLine {
    Title(&'static str),
    /// Keys, and what they do beside them. Either goes on in the lines
    /// below where it is long, and is empty where it has ended.
    Entry(String, String),
    /// Keys alone, in a narrow window: what they do is under them.
    Keys(Cow<'static, str>),
    Under(String),
    Blank,
}

/// The keys of an entry in lines of at most `width`. Keys stand two spaces
/// apart ("PgDn  Right"): a line ends between two of them if it can.
fn wrap_keys(fonts: &dyn FontBackend, px: f32, keys: &str, width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for key in keys.split("  ") {
        if let Some(line) = lines.last_mut() {
            let longer = format!("{line}  {key}");
            if fonts.text_width(UI_FONT, px, &longer) <= width {
                *line = longer;
                continue;
            }
        }
        lines.extend(wrap(fonts, UI_FONT, px, key, width));
    }
    lines
}

/// Draw the help screen: every section with its keys and what they do, in
/// two columns where the view is wide enough. `scroll` is the first row
/// shown; it is clamped to what can actually be scrolled.
pub fn draw_help(
    canvas: &mut Canvas<'_>,
    fonts: &dyn FontBackend,
    theme: &Theme,
    scale: f32,
    sections: &[HelpSection],
    scroll: &mut usize,
) {
    let heading = say::HELP_TITLE.text();
    let (x, panel_width, rule_y) = draw_panel_heading(canvas, fonts, theme, scale, HELP_MAX_WIDTH, heading);
    let px = ROW_PX * scale;
    let small = STATUS_PX * scale;
    let row_height = (HELP_ROW_HEIGHT * scale).round();
    let padding = PANEL_PADDING * scale;

    let entries = sections.iter().flat_map(|section| section.entries);
    let widest_keys =
        entries.map(|entry| fonts.text_width(UI_FONT, px, &entry.0.words())).fold(0.0, f32::max);
    // In a narrow window keys and what they do do not fit side by side:
    // the key goes above its description, each on a line of its own.
    let stacked = panel_width < widest_keys + px * 1.4 + 150.0 * scale;
    let two_columns = panel_width >= HELP_TWO_COLUMNS * scale && sections.len() > 1;
    let column_gap = px * 2.5;
    let column_width = if two_columns { (panel_width - column_gap) / 2.0 } else { panel_width };
    let key_width = widest_keys.min(column_width * 0.5) + px * 1.4;
    let indent = px * 0.9;

    let set = |section: &HelpSection| {
        let mut lines = vec![HelpLine::Title(section.title.text())];
        for (press, action) in section.entries {
            let keys = press.words();
            if stacked {
                lines.push(HelpLine::Keys(keys));
                let parts = wrap(fonts, UI_FONT, px, action.text(), column_width - indent);
                lines.extend(parts.into_iter().map(HelpLine::Under));
            } else {
                let mut keys = wrap_keys(fonts, px, &keys, key_width - px).into_iter();
                let mut parts = wrap(fonts, UI_FONT, px, action.text(), column_width - key_width).into_iter();
                loop {
                    let (keys, part) = (keys.next(), parts.next());
                    if keys.is_none() && part.is_none() {
                        break;
                    }
                    lines.push(HelpLine::Entry(keys.unwrap_or_default(), part.unwrap_or_default()));
                }
            }
        }
        lines.push(HelpLine::Blank);
        lines
    };
    let set: Vec<Vec<HelpLine>> = sections.iter().map(set).collect();
    // With two columns, the first takes whole sections up to half the rows.
    let rows = |sections: &[Vec<HelpLine>]| sections.iter().map(Vec::len).sum::<usize>();
    let half = |&n: &usize| rows(&set[..n]) * 2 >= rows(&set);
    let split = if two_columns { (1..set.len()).find(half).unwrap_or(set.len()) } else { set.len() };
    let columns = [&set[..split], &set[split..]];

    let list_y = rule_y + row_height * 0.5;
    let footer = small * 2.4;
    let visible =
        ((canvas.height() as f32 - list_y - padding - footer) / row_height).floor().max(1.0) as usize;
    let tallest = columns.iter().map(|column| rows(column).saturating_sub(1)).max().unwrap_or(0);
    *scroll = (*scroll).min(tallest.saturating_sub(visible));

    for (index, column) in columns.iter().enumerate() {
        let left = x + index as f32 * (column_width + column_gap);
        for (row, line) in
            column.iter().flat_map(|lines| lines.iter()).skip(*scroll).take(visible).enumerate()
        {
            let y = list_y + row as f32 * row_height + (row_height + px * 0.7) / 2.0;
            let mut write =
                |font, x, y, text: &str, color| draw_text(canvas, fonts, font, px, x, y, text, color);
            match line {
                HelpLine::Title(title) => _ = write(UI_BOLD, left, y, title, theme.text),
                HelpLine::Entry(keys, action) => {
                    write(UI_FONT, left, y, keys, theme.link);
                    write(UI_FONT, left + key_width, y, action, theme.text);
                }
                HelpLine::Keys(keys) => {
                    let keys = elide(fonts, UI_FONT, px, keys, column_width);
                    write(UI_FONT, left, y, &keys, theme.link);
                }
                // Nearer to its key than to the next one.
                HelpLine::Under(action) => {
                    write(UI_FONT, left + indent, y - row_height * 0.18, action, theme.text);
                }
                HelpLine::Blank => {}
            }
        }
    }

    let hint = if tallest > visible { say::HELP_FOOT_SCROLL } else { say::HELP_FOOT };
    let baseline = canvas.height() as f32 - padding;
    draw_text(canvas, fonts, UI_FONT, small, x, baseline, hint.text(), theme.muted);
}

#[cfg(test)]
pub(crate) mod tests {
    use std::rc::Rc;

    use cogitata_fonts::{FontMetrics, GlyphBitmap, GlyphSource, VMetrics};

    use super::*;

    #[test]
    fn a_line_ends_between_words_and_never_before_a_closing_mark() {
        let wrapped = |text: &str, letters: usize| {
            let letter = BlockFont.advance(UI_FONT, 10.0, 'a');
            wrap(&BlockFont, UI_FONT, 10.0, text, letter * letters as f32 + 0.1)
        };
        assert_eq!(wrapped("the lower edge", 10), ["the lower", "edge"]);
        assert_eq!(wrapped("extraordinary", 10), ["extraordin", "ary"]);
        assert_eq!(wrapped("书签、菜单", 2), ["书", "签、", "菜单"]);
        assert_eq!(wrapped("如纸质书），或", 5), ["如纸质", "书），或"]);
        let keys = |keys: &str, letters: usize| {
            wrap_keys(&BlockFont, 10.0, keys, BlockFont.advance(UI_FONT, 10.0, 'a') * letters as f32 + 0.1)
        };
        assert_eq!(keys("Shift+Space  PgUp  Left", 17), ["Shift+Space  PgUp", "Left"]);
    }

    /// A font for tests: every character half as wide as it is tall.
    pub(crate) struct BlockFont;

    impl FontMetrics for BlockFont {
        fn v_metrics(&self, _: FontKey, px: f32) -> VMetrics {
            VMetrics { ascent: px * 0.8, descent: px * 0.2 }
        }
        fn advance(&self, _: FontKey, px: f32, _: char) -> f32 {
            px * 0.5
        }
        fn kerning(&self, _: FontKey, _: f32, _: char, _: char) -> f32 {
            0.0
        }
    }

    impl GlyphSource for BlockFont {
        fn glyph(&self, _: FontKey, _: f32, ch: char, _: u8) -> Option<Rc<GlyphBitmap>> {
            (!ch.is_whitespace()).then(|| {
                Rc::new(GlyphBitmap { left: 0, top: -4, width: 3, height: 4, coverage: vec![255; 12].into() })
            })
        }
    }

    #[test]
    fn elides_and_wraps() {
        // Ten pixels a character at 20 px.
        assert_eq!(elide(&BlockFont, UI_FONT, 20.0, "short", 100.0), "short");
        assert_eq!(elide(&BlockFont, UI_FONT, 20.0, "a longer title", 80.0), "a longe…");
        assert_eq!(wrap(&BlockFont, UI_FONT, 20.0, "one two three", 70.0), ["one two", "three"]);
        assert_eq!(wrap(&BlockFont, UI_FONT, 20.0, "a\nb", 70.0), ["a", "b"]);
    }
}
