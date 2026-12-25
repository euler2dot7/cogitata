//! How a book of text looks, as choices a reader makes: each has a few
//! values, a name it is saved by, a word for the panel, and what it
//! means in numbers.

use std::rc::Rc;

use cogitata_fonts::{Family, FontBackend, Recast};
use cogitata_locale::say;

/// The typeface of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Typeface {
    /// As the book has it, which is nearly always with serifs.
    #[default]
    Serif,
    /// What the book sets with serifs is set without them.
    Sans,
}

/// The height of a line of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Spacing {
    #[default]
    Close,
    Middle,
    Open,
}

/// The least space at the sides of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Margins {
    Narrow,
    #[default]
    Medium,
    Wide,
}

impl Typeface {
    pub const ALL: [Self; 2] = [Self::Serif, Self::Sans];

    /// What it is saved by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Serif => "serif",
            Self::Sans => "sans",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Serif => say::FONT_SERIF.text(),
            Self::Sans => say::FONT_SANS.text(),
        }
    }

    /// The fonts that set the text in this typeface.
    pub fn dress(self, fonts: &Rc<dyn FontBackend>) -> Rc<dyn FontBackend> {
        match self {
            Self::Serif => Rc::clone(fonts),
            Self::Sans => Rc::new(Recast::new(Rc::clone(fonts), Family::Serif, Family::Sans)),
        }
    }
}

impl Spacing {
    pub const ALL: [Self; 3] = [Self::Close, Self::Middle, Self::Open];

    /// What it is saved by: a number.
    pub fn name(self) -> &'static str {
        match self {
            Self::Close => "1.4",
            Self::Middle => "1.5",
            Self::Open => "1.6",
        }
    }

    /// The same number, as it is written in the language spoken.
    pub fn label(self) -> String {
        self.name().replace('.', say::DECIMAL_POINT.text())
    }

    /// Line height as a multiple of the text size.
    pub fn factor(self) -> f32 {
        match self {
            Self::Close => 1.4,
            Self::Middle => 1.5,
            Self::Open => 1.6,
        }
    }
}

impl Margins {
    pub const ALL: [Self; 3] = [Self::Narrow, Self::Medium, Self::Wide];

    /// What it is saved by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Narrow => "narrow",
            Self::Medium => "medium",
            Self::Wide => "wide",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Narrow => say::MARGINS_NARROW.text(),
            Self::Medium => say::MARGINS_MEDIUM.text(),
            Self::Wide => say::MARGINS_WIDE.text(),
        }
    }

    /// Logical pixels on either side.
    pub fn width(self) -> f32 {
        match self {
            Self::Narrow => 16.0,
            Self::Medium => 36.0,
            Self::Wide => 80.0,
        }
    }
}

/// The value saved by a name.
pub fn named<T: Copy>(all: &[T], name_of: impl Fn(T) -> &'static str, name: &str) -> Option<T> {
    all.iter().copied().find(|&value| name_of(value).eq_ignore_ascii_case(name))
}
