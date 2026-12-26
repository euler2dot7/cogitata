//! How the page looks on this screen: its size, and the reader's choices.

use cogitata_engine::{Arrangement, PageMode, ViewSettings, Zoom};
use cogitata_render::{Color, Theme};

use crate::wire::line;

/// Black as an unlit screen: a screen that lights each point by itself
/// uses no power for it, and a dark room stays dark.
const BLACK: Theme = Theme {
    background: Color(0x00, 0x00, 0x00),
    text: Color(0xB4, 0xB1, 0xAB),
    muted: Color(0x6E, 0x6C, 0x68),
    selection: Color(0x26, 0x3A, 0x55),
    ..Theme::DARK
};

/// The themes, in the order the app numbers them.
pub const THEMES: [Theme; 4] = [Theme::LIGHT, Theme::SEPIA, Theme::DARK, BLACK];
/// Line heights to choose from, as multiples of the text size.
const SPACINGS: [f32; 3] = [1.4, 1.5, 1.6];
/// Space at the sides of the text, in density-independent pixels: on a
/// phone every pixel of width counts, so these are less than a window's.
const MARGINS: [f32; 3] = [14.0, 24.0, 40.0];
/// Space above the text and below it, where the page number stands.
const MARGIN_TOP: f32 = 22.0;
const MARGIN_BOTTOM: f32 = 34.0;
/// The least height of a screen on its side, in density-independent
/// pixels, at which two pictures of pages are shown side by side: that
/// of a tablet, not of a phone.
const TWO_PAGES_FROM: f32 = 520.0;
/// The sizes of text that can be chosen, in density-independent pixels.
pub const TEXT_SIZES: (f32, f32) = (10.0, 40.0);

/// The size of the view and the look the reader chose, as the app sends
/// them: numbers in one line, in the order `wire::line` gives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// In pixels.
    pub width: u32,
    pub height: u32,
    /// Pixels to a density-independent pixel.
    pub density: f32,
    pub theme: usize,
    /// Text size in density-independent pixels.
    pub text_size: f32,
    pub spacing: usize,
    pub margins: usize,
    /// 0: with serifs; 1: without; 2: the reader's own font files.
    pub typeface: usize,
    /// What the screen keeps for itself at the left, top, right and
    /// bottom (a camera's cut-out, rounded corners), in pixels.
    pub insets: [f32; 4],
    /// The right edge of the text is left uneven, not made straight.
    pub ragged: bool,
    /// Words are broken at the ends of lines.
    pub hyphens: bool,
    /// Pages that are pictures are shown without their empty margins.
    pub trim: bool,
    /// A page that is a picture is as wide as the view, not whole in it.
    pub fit_width: bool,
    /// What is read is scrolled as one strip - the text of a book, or
    /// its pages one after another - not turned.
    pub scroll: bool,
    /// The columns the text of a book is set in: 0 as many as are
    /// comfortable to read, 1 one, 2 two wherever two fit.
    pub columns: usize,
}

impl View {
    /// The numbers of a line, each where `wire::line` says it stands.
    /// `None` for anything else.
    pub fn parse(numbers: &str) -> Option<Self> {
        let numbers: Vec<f32> = numbers.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
        if numbers.len() != line::ALL.len() {
            return None;
        }
        let at = |which: i32| numbers[which as usize];
        let (width, height, density, theme) =
            (at(line::WIDTH), at(line::HEIGHT), at(line::DENSITY), at(line::THEME));
        let (size, spacing, margins, typeface) =
            (at(line::SIZE), at(line::SPACING), at(line::MARGINS), at(line::TYPEFACE));
        let (left, top, right, bottom) = (at(line::LEFT), at(line::TOP), at(line::RIGHT), at(line::BOTTOM));
        let sane = |value: f32, most: f32| value.is_finite() && (0.0..=most).contains(&value);
        if !(sane(width, 16_384.0) && sane(height, 16_384.0) && width >= 1.0 && height >= 1.0) {
            return None;
        }
        let inset = |value: f32| if value.is_finite() { value.clamp(0.0, 1024.0) } else { 0.0 };
        Some(Self {
            width: width as u32,
            height: height as u32,
            density: if density.is_finite() { density.clamp(0.5, 8.0) } else { 1.0 },
            theme: (theme.max(0.0) as usize).min(THEMES.len() - 1),
            text_size: if size.is_finite() { size.clamp(TEXT_SIZES.0, TEXT_SIZES.1) } else { 18.0 },
            spacing: (spacing.max(0.0) as usize).min(SPACINGS.len() - 1),
            margins: (margins.max(0.0) as usize).min(MARGINS.len() - 1),
            typeface: (typeface.max(0.0) as usize).min(2),
            insets: [inset(left), inset(top), inset(right), inset(bottom)],
            ragged: at(line::RAGGED) >= 1.0,
            hyphens: at(line::HYPHENS) >= 1.0,
            trim: at(line::TRIM) >= 1.0,
            fit_width: at(line::FIT_WIDTH) >= 1.0,
            scroll: at(line::SCROLL) >= 1.0,
            columns: (at(line::COLUMNS).max(0.0) as usize).min(2),
        })
    }

    pub fn theme(&self) -> Theme {
        THEMES[self.theme]
    }

    /// What the session is told, in pixels. Pages that are pictures
    /// (`fixed`) have no margins of ours: they bring their own.
    pub fn settings(&self, fixed: bool) -> ViewSettings {
        let [left, top, right, bottom] = self.insets;
        let side = if fixed { 0.0 } else { MARGINS[self.margins] * self.density };
        ViewSettings {
            font_px: self.text_size * self.density,
            line_height: SPACINGS[self.spacing],
            margin_x: side + left.max(right),
            margin_top: if fixed { 0.0 } else { MARGIN_TOP * self.density } + top,
            margin_bottom: MARGIN_BOTTOM * self.density + bottom,
            pages: self.pages(fixed),
            theme: self.theme(),
            ..ViewSettings::default()
        }
    }

    /// One page or two. Text is the session's to judge, unless the reader
    /// has chosen: two columns where both are comfortable to read - or
    /// always one, or two wherever two fit at all, as on a tablet held
    /// upright. Pages that are pictures lie side by
    /// side only on a wide screen turned on its side, like an open book;
    /// upright, or on a phone, one page is as large as it can be.
    fn pages(&self, fixed: bool) -> PageMode {
        let wide = self.width > self.height && self.height as f32 / self.density >= TWO_PAGES_FROM;
        match (fixed, wide) {
            (false, _) => [PageMode::Auto, PageMode::One, PageMode::Two][self.columns],
            (true, true) => PageMode::Two,
            (true, false) => PageMode::One,
        }
    }

    /// The part of the view that pages which are pictures may fill: all
    /// but what the screen keeps and the line of the page number. Its
    /// left, top, width and height in whole pixels.
    pub fn page_area(&self) -> (u32, u32, u32, u32) {
        let [left, top, right, bottom] = self.insets;
        let below = MARGIN_BOTTOM * self.density + bottom;
        let (width, height) = (self.width as f32 - left - right, self.height as f32 - top - below);
        (left.round() as u32, top.round() as u32, width.max(1.0) as u32, height.max(1.0) as u32)
    }

    /// How high the line of progress along the foot of the view is, in
    /// pixels, and how much of the view is above its foot: what the
    /// screen keeps at the bottom is below it.
    pub fn progress_line(&self) -> (f32, u32) {
        (self.density, (self.height as f32 - self.insets[3]).max(1.0) as u32)
    }

    /// How the reader has pages that are pictures fitted.
    pub fn fit(&self) -> Zoom {
        if self.fit_width {
            Zoom::FitWidth
        } else {
            Zoom::FitPage
        }
    }

    /// How pages that are pictures are arranged in this view. Pairs
    /// begin with the first page: a phone has no left and right.
    pub fn arrangement(&self) -> Arrangement {
        Arrangement { zoom: self.fit(), mode: self.pages(true), trim: self.trim, cover: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_is_a_line_of_numbers_and_nothing_else() {
        let view = View::parse("1080 2400 2.625 2 18 1 0 1 0 96 0 48 0 1 0 0 0 0").unwrap();
        assert_eq!((view.width, view.height, view.theme, view.typeface), (1080, 2400, 2, 1));
        let settings = view.settings(false);
        assert_eq!((settings.font_px, settings.line_height), (47.25, 1.5));
        assert_eq!(settings.margin_x, 14.0 * 2.625);
        assert_eq!(settings.margin_top, 22.0 * 2.625 + 96.0);
        assert_eq!(settings.theme, Theme::DARK);
        // Pictures of pages go to the edges, but not under the camera.
        assert_eq!((view.settings(true).margin_x, view.settings(true).margin_top), (0.0, 96.0));
        assert_eq!(view.page_area(), (0, 96, 1080, (2400.0 - 96.0 - 34.0 * 2.625 - 48.0) as u32));
        // Pictures of pages: two on a tablet on its side, else one.
        let pages = |line: &str| View::parse(line).unwrap().settings(true).pages;
        assert_eq!(pages("2560 1600 2 0 18 0 0 0 0 0 0 0 0 1 0 0 0 0"), PageMode::Two);
        assert_eq!(pages("1600 2560 2 0 18 0 0 0 0 0 0 0 0 1 0 0 0 0"), PageMode::One);
        assert_eq!(
            pages("2400 1080 2.625 0 18 0 0 0 0 0 0 0 0 1 0 0 0 0"),
            PageMode::One,
            "a phone on its side"
        );
        assert_eq!(view.settings(false).pages, PageMode::Auto);
        // R29: the columns of text are the session's to judge, or as the reader chose - upright
        // too. Pictures of pages are not text: the choice is not for them.
        let upright = |columns: u8| format!("1200 2000 1.75 0 18 0 0 0 0 0 0 0 0 1 0 0 0 {columns}");
        let chosen = |columns: u8, fixed: bool| View::parse(&upright(columns)).unwrap().settings(fixed).pages;
        assert_eq!(
            [chosen(0, false), chosen(1, false), chosen(2, false)],
            [PageMode::Auto, PageMode::One, PageMode::Two]
        );
        assert_eq!([chosen(1, true), chosen(2, true)], [PageMode::One, PageMode::One]);
        for bad in
            ["", "1080 2400", "a b c d e f g h i j k l m n o p q r", "0 0 1 0 18 0 0 0 0 0 0 0 0 1 0 0 0 0"]
        {
            assert_eq!(View::parse(bad), None, "{bad}");
        }
        // What is out of range is brought into it, not refused.
        let odd = View::parse("100 100 99 9 900 9 9 9 -5 NaN 0 0 7 0 1 0 0 9").unwrap();
        assert_eq!((odd.theme, odd.text_size, odd.spacing, odd.margins, odd.density), (3, 40.0, 2, 2, 8.0));
        assert_eq!((odd.typeface, odd.ragged, odd.hyphens, odd.trim), (2, true, false, true));
        assert_eq!(odd.columns, 2);
        assert_eq!(THEMES[3].background, Color(0, 0, 0));
        // How pictures of pages are fitted: whole, or as wide as the view; too few numbers are no view.
        assert_eq!(
            (view.fit(), view.arrangement().trim, view.arrangement().cover),
            (Zoom::FitPage, false, false)
        );
        let wide = View::parse("1080 2400 2.625 2 18 1 0 1 0 96 0 48 0 1 1 1 0 0").unwrap();
        assert_eq!((wide.fit(), wide.arrangement().trim), (Zoom::FitWidth, true));
        assert_eq!(View::parse("1080 2400 2.625 2 18 1 0 1 0 96 0 48 0 1 1 1"), None, "a number is missing");
        // Scrolled or turned; and where the line of progress is: above what the screen keeps at its foot.
        assert!(
            !wide.scroll && View::parse("1080 2400 2.625 2 18 1 0 1 0 96 0 48 0 1 1 1 1 0").unwrap().scroll
        );
        assert_eq!(wide.progress_line(), (2.625, 2400 - 48));
        assert_eq!(odd.insets, [0.0; 4]);
    }
}
