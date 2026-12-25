//! The colours of the reader, as styles of cells.

use cogitata_locale::{say, Text};
use cogitata_render::{Color, Theme};

use crate::grid::{Paint, Style};

/// The names of the colour schemes, in the order a key steps through
/// them. The first leaves the colours to the terminal.
pub const THEMES: [&str; 4] = ["terminal", "light", "sepia", "dark"];

/// What the reader is told a colour scheme is called.
pub fn theme_label(index: usize) -> Text {
    [say::THEME_TERMINAL, say::THEME_LIGHT, say::THEME_SEPIA, say::THEME_DARK][index % THEMES.len()]
}

/// How each kind of thing on screen is drawn. Parts of the interface ask
/// for a style by what it is for and never name a colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// The text of the book, and the page it is on.
    pub text: Style,
    pub link: Style,
    /// What should not draw the eye: rules, page numbers, hints.
    pub muted: Style,
    /// Laid over selected text ([`Style::over`]).
    pub selection: Style,
    /// Laid over highlighted text: yellow, green, blue, pink.
    pub highlights: [Style; 4],
    /// The status line and the headings of panels.
    pub bar: Style,
    /// The side panel and boxes that lie over the page.
    pub panel: Style,
    /// Laid over the row or the link the keyboard is on.
    pub focus: Style,
    /// What is done or current: progress, the chapter in view.
    pub accent: Style,
}

impl Palette {
    /// The scheme by its place in [`THEMES`]; out of range is the first.
    pub fn by_index(index: usize) -> Self {
        match index {
            1 => Self::from_theme(&Theme::LIGHT),
            2 => Self::from_theme(&Theme::SEPIA),
            3 => Self::from_theme(&Theme::DARK),
            _ => Self::terminal(),
        }
    }

    /// The terminal's own colours: whoever set them up chose them to
    /// read by. Only its sixteen named colours and attributes are used.
    pub fn terminal() -> Self {
        let plain = Style::PLAIN;
        let marker = |colour| plain.fg(Paint::Ansi(0)).bg(Paint::Ansi(colour));
        Self {
            text: plain,
            link: plain.fg(Paint::Ansi(4)).underline(),
            muted: plain.dim(),
            selection: plain.reverse(),
            highlights: [marker(3), marker(2), marker(6), marker(5)],
            bar: plain.reverse(),
            panel: plain,
            focus: plain.reverse(),
            accent: plain.fg(Paint::Ansi(4)).bold(),
        }
    }

    /// The colours of one of the reader's own themes, the same as in
    /// its window.
    pub fn from_theme(theme: &Theme) -> Self {
        let paint = |Color(r, g, b): Color| Paint::Rgb(r, g, b);
        let on = |background: Color| Style::PLAIN.fg(paint(theme.text)).bg(paint(background));
        let page = on(theme.background);
        let raised = theme.background.mix(theme.text, 18);
        Self {
            text: page,
            link: page.fg(paint(theme.link)).underline(),
            muted: page.fg(paint(theme.muted)),
            selection: on(theme.selection),
            highlights: theme.highlights.map(on),
            bar: on(raised),
            panel: on(theme.background.mix(theme.text, 8)),
            focus: on(theme.selection),
            accent: page.fg(paint(theme.link)).bold(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_scheme_names_no_colour_of_its_own() {
        let palette = Palette::by_index(0);
        assert_eq!(palette.text, Style::PLAIN);
        assert!(palette.selection.reverse && palette.muted.dim);
        assert_eq!(Palette::by_index(99), palette);
    }

    #[test]
    fn a_theme_gives_its_colours() {
        let palette = Palette::by_index(3);
        let Color(r, g, b) = Theme::DARK.background;
        assert_eq!(palette.text.bg, Paint::Rgb(r, g, b));
        assert_ne!(palette.bar.bg, palette.text.bg);
        assert_ne!(palette.highlights[0].bg, palette.highlights[1].bg);
    }
}
