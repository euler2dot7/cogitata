//! Fonts, as far as reading text needs them: what each character code
//! means and how wide it is.

use std::collections::HashMap;

use crate::cmap::CMap;
use crate::file::File;
use crate::glyphs::{glyph_char, Encoding};
use crate::object::{Dict, Object};
use crate::recent::Weighed;

/// The width assumed for a glyph whose font does not say, in 1/1000 em.
const DEFAULT_WIDTH: f32 = 500.0;

#[derive(Debug)]
pub(crate) struct Font {
    /// The font's own table of what its codes mean; preferred.
    to_unicode: Option<CMap>,
    /// For fonts with one-byte codes: the character of each code by its
    /// encoding ('\0': none).
    table: Option<Box<[char; 256]>>,
    /// Codes take two bytes (composite fonts).
    two_bytes: bool,
    /// Two-byte codes are Unicode already (the "UCS2" encodings).
    codes_are_unicode: bool,
    /// Widths of codes, in 1/1000 em.
    widths: HashMap<u32, f32>,
    default_width: f32,
    pub bold: bool,
    pub italic: bool,
    pub monospace: bool,
}

impl Weighed for Font {
    /// Its tables: a few dozen bytes for each code it knows of.
    fn weight(&self) -> usize {
        let codes = self.widths.len() + self.to_unicode.as_ref().map_or(0, CMap::len);
        1024 + codes * 32 + if self.table.is_some() { 1024 } else { 0 }
    }
}

impl Font {
    pub fn load(file: &File, dict: &Dict) -> Self {
        let name = |object: Object| object.as_name().map(str::to_owned);
        let subtype = name(file.value(dict, "Subtype")).unwrap_or_default();
        let composite = subtype == "Type0";
        // A composite font keeps widths and description in a descendant.
        let descendant =
            file.value(dict, "DescendantFonts").as_array().and_then(|fonts| file.dict(fonts.first()?));
        let details = descendant.as_deref().unwrap_or(dict);
        let descriptor = file.dict(&file.value(details, "FontDescriptor"));
        let base_font = name(file.value(dict, "BaseFont")).unwrap_or_default();

        let to_unicode = file
            .stream(&file.value(dict, "ToUnicode"))
            .map(|data| CMap::parse(&data))
            .filter(|map| !map.is_empty());
        let encoding = file.value(dict, "Encoding");
        let flags = descriptor.as_deref().map_or(0, |d| file.value(d, "Flags").as_int().unwrap_or(0));
        let symbolic = flags & 4 != 0;

        let mut font = Self {
            two_bytes: composite,
            codes_are_unicode: composite
                && encoding.as_name().is_some_and(|n| n.contains("UCS2") || n.contains("UTF16")),
            table: None,
            widths: HashMap::new(),
            default_width: DEFAULT_WIDTH,
            bold: false,
            italic: false,
            monospace: flags & 1 != 0,
            to_unicode,
        };
        if let Some(bytes) = font.to_unicode.as_ref().and_then(|map| map.code_bytes) {
            // The table knows best how long its codes are - but a simple
            // font never has two-byte codes.
            font.two_bytes = composite && bytes >= 2;
        }
        if composite {
            font.default_width = file.value(details, "DW").as_number().map_or(1000.0, |w| w as f32);
            font.read_cid_widths(file, &file.value(details, "W"));
        } else {
            font.table = Some(Box::new(simple_table(file, &encoding, &subtype, symbolic)));
            // A font made of drawings (Type 3) has units of its own, set
            // by its matrix, and counts its widths in them: the bitmap
            // fonts of TeX have 0.012 em or so, not a thousandth. Here
            // they are brought to thousandths, as all other widths are.
            let unit = if subtype == "Type3" {
                let matrix = file.value(dict, "FontMatrix");
                let scale = matrix.as_array().and_then(|m| file.resolve(m.first()?).as_number());
                scale.map(|s| s.abs() * 1000.0).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0)
            } else {
                1.0
            };
            let first = file.value(dict, "FirstChar").as_int().unwrap_or(0).max(0) as u32;
            if let Some(widths) = file.value(dict, "Widths").as_array() {
                for (offset, width) in widths.iter().enumerate() {
                    if let Some(width) = file.resolve(width).as_number().filter(|w| *w > 0.0) {
                        font.widths.insert(first + offset as u32, (width * unit) as f32);
                    }
                }
            }
            let missing = descriptor.as_deref().and_then(|d| file.value(d, "MissingWidth").as_number());
            font.default_width = missing.filter(|w| *w > 0.0).map_or(DEFAULT_WIDTH, |w| (w * unit) as f32);
        }

        // Weight and slant are rarely declared; the name usually says.
        let lower = base_font.to_lowercase();
        let angle =
            descriptor.as_deref().and_then(|d| file.value(d, "ItalicAngle").as_number()).unwrap_or(0.0);
        font.bold = flags & (1 << 18) != 0
            || ["bold", "black", "heavy", "semibold", "demi"].iter().any(|w| lower.contains(w));
        font.italic =
            flags & 64 != 0 || angle != 0.0 || lower.contains("italic") || lower.contains("oblique");
        font.monospace |= lower.contains("courier") || lower.contains("mono");
        font
    }

    /// The `W` array of a composite font: "c [w1 w2 ...]" gives widths to
    /// consecutive codes from c, "c1 c2 w" one width to a range.
    fn read_cid_widths(&mut self, file: &File, widths: &Object) {
        let Some(items) = widths.as_array() else {
            return;
        };
        let mut i = 0;
        while i + 1 < items.len() {
            let Some(first) = file.resolve(&items[i]).as_int().and_then(|c| u32::try_from(c).ok()) else {
                break;
            };
            match file.resolve(&items[i + 1]) {
                Object::Array(list) => {
                    for (offset, width) in list.iter().enumerate() {
                        if let Some(width) = file.resolve(width).as_number() {
                            self.widths.insert(first + offset as u32, width as f32);
                        }
                    }
                    i += 2;
                }
                last => {
                    let last = last.as_int().and_then(|c| u32::try_from(c).ok());
                    let width = items.get(i + 2).and_then(|w| file.resolve(w).as_number());
                    if let (Some(last), Some(width)) = (last, width) {
                        for code in first..=last.min(first.saturating_add(65_535)) {
                            self.widths.insert(code, width as f32);
                        }
                    }
                    i += 3;
                }
            }
        }
    }

    /// The width the file states for a code, in em; `None` where it
    /// leaves that to the font.
    pub fn declared_width(&self, code: u32) -> Option<f32> {
        let stated = self.widths.get(&code).copied();
        // Composite fonts always have a default width.
        stated.or_else(|| self.table.is_none().then_some(self.default_width)).map(|width| width / 1000.0)
    }

    /// Read a string shown with this font: for every character code, its
    /// width in em and its text appended to `out`. `each` gets the code,
    /// the width and where in `out` its text starts. Codes the font
    /// gives no meaning to become U+FFFD.
    pub fn decode(&self, bytes: &[u8], out: &mut String, mut each: impl FnMut(u32, f32, usize)) {
        let step = if self.two_bytes { 2 } else { 1 };
        for chunk in bytes.chunks(step) {
            let code = chunk.iter().fold(0u32, |value, &byte| (value << 8) | u32::from(byte));
            let start = out.len();
            let known = self.to_unicode.as_ref().is_some_and(|map| map.write(code, out));
            if !known {
                let ch = match &self.table {
                    Some(table) => Some(table[(code & 0xff) as usize]).filter(|ch| *ch != '\0'),
                    None if self.codes_are_unicode => char::from_u32(code),
                    None => None,
                };
                out.push(ch.unwrap_or('\u{fffd}'));
            }
            let width = self.widths.get(&code).copied().unwrap_or(self.default_width) / 1000.0;
            each(code, width, start);
        }
    }
}

/// The meaning of the 256 codes of a simple font: a named encoding,
/// changed by a list of differences.
pub(crate) fn simple_table(file: &File, encoding: &Object, subtype: &str, symbolic: bool) -> [char; 256] {
    let named = |object: &Object| object.as_name().and_then(Encoding::from_name);
    let (base, differences) = match encoding {
        Object::Dict(dict) => (named(&file.value(dict, "BaseEncoding")), file.value(dict, "Differences")),
        other => (named(other), Object::Null),
    };
    // Without a named encoding, TrueType fonts are Windows fonts and the
    // rest follow Adobe's standard. Symbol fonts have their own codes,
    // which nothing here knows; Windows' is the least wrong guess.
    let base = base.unwrap_or(if subtype == "TrueType" || symbolic {
        Encoding::WinAnsi
    } else {
        Encoding::Standard
    });
    let mut table = base.table();
    // "32 /space /exclam 65 /A": names for consecutive codes from a number.
    let mut code = 0usize;
    for item in differences.as_array().unwrap_or(&[]) {
        match file.resolve(item) {
            Object::Int(start) => code = start.clamp(0, 255) as usize,
            Object::Name(name) => {
                if let (Some(ch), true) = (glyph_char(&name), code < 256) {
                    table[code] = ch;
                }
                code += 1;
            }
            _ => {}
        }
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::tests::{build, stream};

    fn decode(font: &Font, bytes: &[u8]) -> (String, Vec<f32>) {
        let mut text = String::new();
        let mut widths = Vec::new();
        font.decode(bytes, &mut text, |_, width, _| widths.push(width));
        (text, widths)
    }

    fn load(objects: &[&[u8]]) -> Font {
        let mut all: Vec<&[u8]> = vec![b"<< /Type /Catalog /F 2 0 R >>"];
        all.extend(objects);
        let file = File::load(build(&all)).unwrap();
        let dict = file.dict(file.root().unwrap().get("F").unwrap()).unwrap();
        Font::load(&file, &dict)
    }

    #[test]
    fn simple_fonts_use_encodings_and_differences() {
        let font = load(&[
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-BoldItalic /Encoding /WinAnsiEncoding \
            /FirstChar 65 /Widths [700 600] >>",
        ]);
        assert_eq!(decode(&font, b"AB\xe9\x93"), ("ABé“".to_owned(), vec![0.7, 0.6, 0.5, 0.5]));
        assert!(font.bold && font.italic && !font.monospace);
        // Differences rename codes; unknown names keep the base encoding.
        let font = load(&[b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier \
            /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /afii10017 /afii10018 /g99 100 /eacute] >> >>"]);
        assert_eq!(decode(&font, b"ABCd").0, "АБCé");
        assert!(font.monospace);
        // No encoding at all: Adobe's standard one.
        let font = load(&[b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>"]);
        assert_eq!(decode(&font, b"a\xae\x27").0, "aﬁ’");
    }

    #[test]
    fn widths_of_a_font_made_of_drawings_are_in_its_own_units() {
        // As pdfTeX writes a bitmap font: glyphs drawn in units of
        // 0.012 em (the FontMatrix), and widths counted in those.
        let font =
            load(&[b"<< /Type /Font /Subtype /Type3 /FontMatrix [0.012 0 0 -0.012 0 0] /FirstChar 65 \
            /Widths [50 25] /Encoding << /Differences [65 /A /B] >> /CharProcs << >> >>"]);
        let (text, widths) = decode(&font, b"AB");
        assert_eq!(text, "AB");
        assert!((widths[0] - 0.6).abs() < 1e-6 && (widths[1] - 0.3).abs() < 1e-6, "{widths:?}");
        assert!((font.declared_width(65).unwrap() - 0.6).abs() < 1e-6);
        // In thousandths, as other fonts have it and some programs write
        // these too: as before.
        let font = load(&[
            b"<< /Type /Font /Subtype /Type3 /FontMatrix [0.001 0 0 0.001 0 0] /FirstChar 65 /Widths [700] >>",
        ]);
        assert!((decode(&font, b"A").1[0] - 0.7).abs() < 1e-6);
    }

    #[test]
    fn composite_fonts_use_their_unicode_table() {
        let table = stream("", b"1 begincodespacerange <0000> <FFFF> endcodespacerange 2 beginbfchar <0001> <041F> <0002> <0440> endbfchar");
        let font = load(&[
            b"<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+Some-Italic /Encoding /Identity-H /DescendantFonts [3 0 R] /ToUnicode 4 0 R >>",
            b"<< /Type /Font /Subtype /CIDFontType2 /DW 800 /W [1 [610 520] 5 7 333] >>",
            &table,
        ]);
        let (text, widths) = decode(&font, &[0, 1, 0, 2, 0, 6, 0, 9]);
        assert_eq!(text, "Пр\u{fffd}\u{fffd}", "codes the table lacks are marked, not guessed");
        assert_eq!(widths, [0.61, 0.52, 0.333, 0.8]);
        assert!(font.italic && !font.bold);
        // An encoding whose codes are Unicode needs no table.
        let font = load(&[
            b"<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /UniGB-UCS2-H /DescendantFonts [3 0 R] >>",
            b"<< /Type /Font /Subtype /CIDFontType0 >>",
        ]);
        assert_eq!(decode(&font, &[0x4e, 0x2d, 0x00, 0x41]).0, "中A");
    }
}
