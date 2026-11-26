//! What the PDF renderer borrows from the rest of the program: a JPEG
//! decoder and fonts to stand in for those a file does not carry.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use cogitata_fonts::{FontLocator, FontQuery, FontSource};
use cogitata_pdf::{FontRequest, JpegDecoder, Native, Pixels, SubstituteFonts};

/// Decodes photographs with the decoder the reader has for books.
#[derive(Debug, Clone, Copy, Default)]
struct Jpeg;

impl JpegDecoder for Jpeg {
    fn decode(&self, jpeg: &[u8]) -> Option<Pixels> {
        let (width, height, channels, data) = cogitata_render::decode_jpeg(jpeg)?;
        Some(Pixels { width, height, channels, data })
    }

    fn decode_at_least(&self, jpeg: &[u8], width: u32, height: u32) -> Option<Pixels> {
        let (width, height, channels, data) = cogitata_render::decode_jpeg_at_least(jpeg, width, height)?;
        Some(Pixels { width, height, channels, data })
    }
}

/// Finds stand-in fonts where the reader finds its own: the typeface
/// that ships with the program for text with serifs, the system's
/// fonts for the rest. Each is read once.
/// A family with a weight and a slant.
type FontKind = (String, bool, bool);

struct Lent {
    locator: Box<dyn FontLocator>,
    read: RefCell<HashMap<FontKind, Option<Rc<[u8]>>>>,
}

/// The family to ask the system for in place of a font a PDF names but
/// does not carry. The fonts every PDF may take for granted (Helvetica,
/// Times, Courier and the Windows trio like them) are asked for by
/// name: systems have look-alikes with the same letter widths, and
/// only with those does text sit exactly where the file put it. Others
/// are asked for by kind.
fn family_for(wanted: &FontRequest<'_>) -> &'static str {
    // "ABCDEF+Helvetica-Bold" or "TimesNewRoman,Italic": the name itself.
    let name = wanted.name.split_once('+').map_or(wanted.name, |(_, name)| name);
    let name: String = name.split(['-', ',']).next().unwrap_or("").to_lowercase().replace(' ', "");
    match name.as_str() {
        n if n.starts_with("timesnewroman") => "Times New Roman",
        n if n.starts_with("times") => "Times",
        n if n.starts_with("arial") => "Arial",
        n if n.starts_with("helvetica") => "Helvetica",
        n if n.starts_with("couriernew") => "Courier New",
        n if n.starts_with("courier") => "Courier",
        _ if wanted.monospace => "monospace",
        _ if wanted.serif => "serif",
        _ => "sans-serif",
    }
}

impl SubstituteFonts for Lent {
    fn font(&self, wanted: &FontRequest<'_>) -> Option<Rc<[u8]>> {
        let family = family_for(wanted);
        let key = (family.to_owned(), wanted.bold, wanted.italic);
        if let Some(known) = self.read.borrow().get(&key) {
            return known.clone();
        }
        let query = FontQuery { family, bold: wanted.bold, italic: wanted.italic, covering: None };
        let data: Option<Rc<[u8]>> = match self.locator.locate(&query) {
            Some(FontSource::Embedded(font)) => Some(Rc::from(font.data)),
            Some(FontSource::File(file)) => std::fs::read(&file.path).ok().map(Rc::from),
            None => None,
        };
        self.read.borrow_mut().insert(key, data.clone());
        data
    }
}

/// The page renderer, with what it needs lent to it.
pub fn renderer(locator: Box<dyn FontLocator>) -> Native {
    let fonts = Lent { locator, read: RefCell::default() };
    Native::new().with_jpeg(Box::new(Jpeg)).with_fonts(Box::new(fonts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_fonts_are_asked_for_by_name() {
        let family = |name: &str, monospace: bool, serif: bool| {
            family_for(&FontRequest { name, bold: false, italic: false, monospace, serif })
        };
        assert_eq!(family("Helvetica-Bold", false, false), "Helvetica");
        assert_eq!(family("ABCDEF+TimesNewRomanPS-ItalicMT", false, true), "Times New Roman");
        assert_eq!(family("Times-Roman", false, true), "Times");
        assert_eq!(family("ArialMT", false, false), "Arial");
        assert_eq!(family("Courier New,Bold", true, false), "Courier New");
        assert_eq!(
            (family("Garamond", false, true), family("Frutiger", false, false)),
            ("serif", "sans-serif")
        );
        assert_eq!((family("Consolas", true, false), family("", false, true)), ("monospace", "serif"));
    }
}
