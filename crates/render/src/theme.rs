/// An opaque sRGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    /// Pack as `0x00RRGGBB`.
    pub const fn to_pixel(self) -> u32 {
        ((self.0 as u32) << 16) | ((self.1 as u32) << 8) | self.2 as u32
    }

    /// Linear blend towards `other`; `amount` 0 keeps `self`, 255 gives `other`.
    pub const fn mix(self, other: Color, amount: u8) -> Color {
        const fn channel(a: u8, b: u8, t: u8) -> u8 {
            ((a as u32 * (255 - t as u32) + b as u32 * t as u32 + 127) / 255) as u8
        }
        Color(
            channel(self.0, other.0, amount),
            channel(self.1, other.1, amount),
            channel(self.2, other.2, amount),
        )
    }
}

/// The colours of a reading surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub background: Color,
    pub text: Color,
    pub link: Color,
    /// Secondary text: page numbers, rules.
    pub muted: Color,
    /// Selected text and the highlighted row in lists.
    pub selection: Color,
    /// Highlighter shades: yellow, green, blue, pink. Chosen per theme so
    /// that the theme's text colour stays readable on top of them.
    pub highlights: [Color; 4],
}

impl Theme {
    /// The colour of a point of a printed page (a page of a PDF, a scan)
    /// as this theme shows it. On a light theme the page is printed on
    /// the theme's paper: white becomes the background colour. On a dark
    /// one, light and dark change places - white paper becomes the dark
    /// background, black ink the light text - while colours keep their
    /// hue, so that a red stays red.
    pub fn printed(&self, pixel: [u8; 3]) -> [u8; 3] {
        let (paper, ink) = (
            [self.background.0, self.background.1, self.background.2],
            [self.text.0, self.text.1, self.text.2],
        );
        let dark = u32::from(paper[0]) + u32::from(paper[1]) + u32::from(paper[2]) < 3 * 128;
        if !dark {
            return [0, 1, 2].map(|c| (u16::from(pixel[c]) * u16::from(paper[c]) / 255) as u8);
        }
        // Brightness as the eye weighs it: a yellow highlighter is nearly
        // as bright as paper and has to become nearly as dark, or the text
        // under it - now light - could not be read.
        let brightness =
            (299 * i32::from(pixel[0]) + 587 * i32::from(pixel[1]) + 114 * i32::from(pixel[2])) / 1000;
        let shift = 255 - 2 * brightness;
        [0, 1, 2].map(|c| {
            let turned = (i32::from(pixel[c]) + shift).clamp(0, 255);
            (i32::from(paper[c]) + turned * (i32::from(ink[c]) - i32::from(paper[c])) / 255) as u8
        })
    }

    pub const LIGHT: Theme = Theme {
        background: Color(0xFB, 0xFA, 0xF7),
        text: Color(0x1E, 0x1E, 0x1E),
        link: Color(0x1A, 0x5F, 0xB4),
        muted: Color(0x8A, 0x88, 0x84),
        selection: Color(0xC9, 0xDA, 0xF2),
        highlights: [
            Color(0xFF, 0xEC, 0x94),
            Color(0xCB, 0xEE, 0xC0),
            Color(0xC6, 0xE0, 0xFB),
            Color(0xFB, 0xD0, 0xE0),
        ],
    };

    pub const SEPIA: Theme = Theme {
        background: Color(0xF4, 0xEC, 0xD8),
        text: Color(0x43, 0x34, 0x22),
        link: Color(0x8A, 0x4B, 0x12),
        muted: Color(0x9A, 0x8A, 0x70),
        selection: Color(0xDD, 0xC9, 0x9E),
        highlights: [
            Color(0xF6, 0xD9, 0x6B),
            Color(0xC6, 0xDD, 0x9F),
            Color(0xBC, 0xD3, 0xDC),
            Color(0xEE, 0xBD, 0xBA),
        ],
    };

    pub const DARK: Theme = Theme {
        background: Color(0x1B, 0x1C, 0x1E),
        text: Color(0xD6, 0xD3, 0xCD),
        link: Color(0x7F, 0xB4, 0xF0),
        muted: Color(0x77, 0x77, 0x77),
        selection: Color(0x33, 0x45, 0x5E),
        highlights: [
            Color(0x5C, 0x50, 0x14),
            Color(0x23, 0x50, 0x2B),
            Color(0x1E, 0x43, 0x66),
            Color(0x62, 0x29, 0x44),
        ],
    };
}
