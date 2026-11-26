use cogitata_render::Theme;

/// How many pages are shown side by side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageMode {
    /// Two pages when the view is wide enough for two comfortable ones,
    /// otherwise one. Either way the text fills the view.
    #[default]
    Auto,
    /// Always one page: a centred column no wider than
    /// [`ViewSettings::max_line_em`].
    One,
    /// Two pages whenever they fit at all, even narrow ones.
    Two,
}

impl PageMode {
    pub const ALL: [PageMode; 3] = [PageMode::Auto, PageMode::One, PageMode::Two];

    /// The name used in settings files and on the command line.
    pub fn name(self) -> &'static str {
        match self {
            PageMode::Auto => "auto",
            PageMode::One => "1",
            PageMode::Two => "2",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name() == name)
    }

    /// The mode after this one, for a key that cycles through them.
    pub fn next(self) -> Self {
        match self {
            PageMode::Auto => PageMode::One,
            PageMode::One => PageMode::Two,
            PageMode::Two => PageMode::Auto,
        }
    }
}

/// How the page looks. All lengths are in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewSettings {
    /// Base font size.
    pub font_px: f32,
    /// Line height as a multiple of the font size.
    pub line_height: f32,
    /// Minimum space left and right of the text.
    pub margin_x: f32,
    pub margin_top: f32,
    /// Space below the text; a front end may draw a status line here.
    pub margin_bottom: f32,
    /// The widest a page gets in [`PageMode::One`], in em; the column is
    /// centred in a wider view.
    pub max_line_em: f32,
    /// One page or two side by side, like an open book.
    pub pages: PageMode,
    pub theme: Theme,
}

impl ViewSettings {
    pub const MIN_FONT_PX: f32 = 8.0;
    pub const MAX_FONT_PX: f32 = 96.0;
}

impl Default for ViewSettings {
    fn default() -> Self {
        Self {
            font_px: 19.0,
            line_height: 1.4,
            margin_x: 36.0,
            margin_top: 32.0,
            margin_bottom: 44.0,
            max_line_em: 36.0,
            pages: PageMode::Auto,
            theme: Theme::LIGHT,
        }
    }
}
