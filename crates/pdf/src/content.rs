//! Running the drawing program of a page, for its text.
//!
//! A page's content is a list of operators: "move here", "use this font",
//! "show these character codes". Running it - without drawing anything -
//! gives every piece of text with the place and size it would appear at.
//! That is all that is needed to put the text back into reading order.

use std::cell::RefCell;
use std::rc::Rc;

use crate::file::File;
use crate::font::Font;
use crate::matrix::{then, Matrix, IDENTITY};
use crate::object::{Dict, Lexer, Object, ObjectId, Token};
use crate::recent::Recent;

/// A piece of text as the page shows it, in page coordinates (points,
/// y upwards).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Span {
    pub x: f32,
    /// The baseline.
    pub y: f32,
    /// Where the pen is after the last character.
    pub end: f32,
    /// The font size as it appears on the page.
    pub size: f32,
    pub text: String,
    /// Where the characters are: for each character code shown, the
    /// byte of `text` its characters start at and how far along the
    /// span (0 at `x`, 1 at `end`) it is drawn.
    pub marks: Vec<(u32, f32)>,
    pub bold: bool,
    pub italic: bool,
    pub monospace: bool,
}

/// A picture placed on the page.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Picture {
    pub id: ObjectId,
    pub x: f32,
    /// Its top edge.
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Default)]
pub(crate) struct PageContent {
    pub spans: Vec<Span>,
    pub pictures: Vec<Picture>,
}

/// What is known of the fonts of a document for reading its text (the
/// meaning and width of their codes) is kept up to this many bytes.
const FONTS_KEPT: usize = 4 * 1024 * 1024;

/// The fonts of a document, each read when it is first used and kept
/// while it is used now and then ([`Recent`]).
#[derive(Debug)]
pub(crate) struct Fonts(RefCell<Recent<ObjectId, Font>>);

impl Default for Fonts {
    fn default() -> Self {
        Self(RefCell::new(Recent::new(FONTS_KEPT)))
    }
}

impl Fonts {
    pub fn get(&self, file: &File, reference: &Object) -> Option<Rc<Font>> {
        let Object::Ref(id) = reference else {
            // Written out in place: nothing to remember it by.
            return file.dict(reference).map(|dict| Rc::new(Font::load(file, &dict)));
        };
        if let Some(font) = self.0.borrow_mut().get(id) {
            return Some(font);
        }
        let font = Rc::new(Font::load(file, &*file.dict(reference)?));
        self.0.borrow_mut().put(*id, Rc::clone(&font));
        Some(font)
    }
}

/// What `q` saves and `Q` restores.
#[derive(Clone)]
struct State {
    ctm: Matrix,
    font: Option<Rc<Font>>,
    size: f64,
    char_spacing: f64,
    word_spacing: f64,
    /// Horizontal scaling: 1 is normal.
    stretch: f64,
    leading: f64,
    rise: f64,
}

/// Forms (content used from within content) nest at most this deep.
const MAX_FORM_DEPTH: u32 = 8;
/// Text turned by more than this (as a ratio of its vertical to its
/// horizontal direction) is not part of the reading text: watermarks,
/// margin notes, labels of figures.
const MAX_SLANT: f64 = 0.3;
/// A gap in a line wider than this share of the font size is a space
/// that the file did not bother to write as one.
const WORD_GAP: f64 = 0.15;

/// How much nested content (forms, glyphs that are drawings) a page may
/// run, counted each time it is run. Forms that draw each other several
/// times over multiply with every level, so that a limit to the depth
/// alone is none.
pub(crate) struct Allowance(usize);

impl Default for Allowance {
    fn default() -> Self {
        Self(64 << 20)
    }
}

impl Allowance {
    /// What running a piece of content takes besides its bytes.
    const EACH: usize = 256;

    /// Whether a piece of nested content may still be run; it is then
    /// taken off.
    pub fn take(&mut self, content: &[u8]) -> bool {
        let left = self.0;
        self.0 = left.saturating_sub(content.len() + Self::EACH);
        left > 0
    }
}

pub(crate) struct Interpreter<'a> {
    file: &'a File,
    fonts: &'a Fonts,
    out: &'a mut PageContent,
    nested: Allowance,
}

impl<'a> Interpreter<'a> {
    pub fn new(file: &'a File, fonts: &'a Fonts, out: &'a mut PageContent) -> Self {
        Self { file, fonts, out, nested: Allowance::default() }
    }

    /// Run `content` with the given resources (fonts, forms, images).
    pub fn run(&mut self, content: &[u8], resources: &Dict) {
        self.run_in(content, resources, IDENTITY, 0);
    }

    fn run_in(&mut self, content: &[u8], resources: &Dict, ctm: Matrix, depth: u32) {
        if depth > 0 && !self.nested.take(content) {
            return;
        }
        let file = self.file;
        let font_names = file.dict(&file.value(resources, "Font"));
        let xobjects = file.dict(&file.value(resources, "XObject"));
        let mut state = State {
            ctm,
            font: None,
            size: 0.0,
            char_spacing: 0.0,
            word_spacing: 0.0,
            stretch: 1.0,
            leading: 0.0,
            rise: 0.0,
        };
        let mut saved: Vec<State> = Vec::new();
        // The text matrix, and the one of the start of the current line.
        let (mut text, mut line) = (IDENTITY, IDENTITY);
        // Inside content marked as an artifact (a running header, a page
        // number): how many marked-content levels deep, counted from it.
        let mut artifact: u32 = 0;
        let mut operands: Vec<Object> = Vec::with_capacity(8);
        let mut lexer = Lexer::new(content, 0);

        let number = |operands: &[Object], index: usize| {
            operands.get(index).and_then(Object::as_number).unwrap_or(0.0)
        };
        while let Some(token) = lexer.token() {
            let operator = match token {
                Token::Object(object) => {
                    // Operands never pile up in valid content.
                    if operands.len() < 64 {
                        operands.push(object);
                    }
                    continue;
                }
                Token::Keyword(operator) => operator,
            };
            match operator {
                b"q" => saved.push(state.clone()),
                b"Q" => state = saved.pop().unwrap_or(state),
                b"cm" if operands.len() >= 6 => {
                    let matrix: Matrix = std::array::from_fn(|i| number(&operands, i));
                    state.ctm = then(&matrix, &state.ctm);
                }
                b"BT" => (text, line) = (IDENTITY, IDENTITY),
                b"Tf" => {
                    let name = operands.first().and_then(Object::as_name);
                    let reference = name.and_then(|name| font_names.as_deref()?.get(name));
                    state.font = reference.and_then(|reference| self.fonts.get(file, reference));
                    state.size = number(&operands, 1);
                }
                b"Tc" => state.char_spacing = number(&operands, 0),
                b"Tw" => state.word_spacing = number(&operands, 0),
                b"Tz" => state.stretch = number(&operands, 0) / 100.0,
                b"TL" => state.leading = number(&operands, 0),
                b"Ts" => state.rise = number(&operands, 0),
                b"Td" | b"TD" => {
                    let (dx, dy) = (number(&operands, 0), number(&operands, 1));
                    if operator == b"TD" {
                        state.leading = -dy;
                    }
                    line = then(&[1.0, 0.0, 0.0, 1.0, dx, dy], &line);
                    text = line;
                }
                b"Tm" if operands.len() >= 6 => {
                    line = std::array::from_fn(|i| number(&operands, i));
                    text = line;
                }
                b"T*" | b"'" | b"\"" => {
                    if operator == b"\"" {
                        state.word_spacing = number(&operands, 0);
                        state.char_spacing = number(&operands, 1);
                    }
                    line = then(&[1.0, 0.0, 0.0, 1.0, 0.0, -state.leading], &line);
                    text = line;
                    if operator != b"T*" && artifact == 0 {
                        self.show(&state, &mut text, operands.last().into_iter());
                    }
                }
                b"Tj" if artifact == 0 => self.show(&state, &mut text, operands.first().into_iter()),
                b"TJ" if artifact == 0 => {
                    let items = operands.first().and_then(Object::as_array).unwrap_or(&[]);
                    self.show(&state, &mut text, items.iter());
                }
                b"BMC" | b"BDC" => {
                    let tagged = operands.first().and_then(Object::as_name) == Some("Artifact");
                    if artifact > 0 || tagged {
                        artifact += 1;
                    }
                }
                b"EMC" => artifact = artifact.saturating_sub(1),
                b"Do" => {
                    let name = operands.first().and_then(Object::as_name);
                    let reference = name.and_then(|name| xobjects.as_deref()?.get(name));
                    if let (Some(reference), true) = (reference, artifact == 0) {
                        self.draw(reference, resources, &state.ctm, depth);
                    }
                }
                // An image written into the content: skip its bytes.
                b"BI" => skip_inline_image(&mut lexer),
                _ => {}
            }
            operands.clear();
        }
    }

    /// Show strings (and, between them, the adjustments of a `TJ`) at
    /// the text position, moving it along.
    fn show<'o>(&mut self, state: &State, text: &mut Matrix, items: impl Iterator<Item = &'o Object>) {
        let Some(font) = &state.font else {
            return;
        };
        // From text space to the page: font size and stretch, then the
        // text matrix, then the page's transformation.
        let to_page = |text: &Matrix| {
            let glyph = [state.size * state.stretch, 0.0, 0.0, state.size, 0.0, state.rise];
            then(&then(&glyph, text), &state.ctm)
        };
        let mut shown = String::new();
        let mut advance = 0.0f64;
        // Where the first character goes: after any adjustment that
        // comes before it ("[-300 (word)] TJ" starts with a space).
        let mut lead = 0.0f64;
        let mut marks: Vec<(u32, f32)> = Vec::new();
        for item in items {
            match item {
                Object::String(bytes) => {
                    font.decode(bytes, &mut shown, |code, width, at| {
                        marks.push((at as u32, advance as f32));
                        let word = if code == 32 { state.word_spacing } else { 0.0 };
                        advance +=
                            (f64::from(width) * state.size + state.char_spacing + word) * state.stretch;
                    });
                }
                other => {
                    // A number moves the next string back by that many
                    // thousandths of the font size; a large move forward
                    // is a space.
                    let Some(adjust) = other.as_number() else { continue };
                    let shift = -adjust / 1000.0 * state.size * state.stretch;
                    if shown.is_empty() {
                        lead += shift;
                        continue;
                    }
                    advance += shift;
                    if shift > WORD_GAP * state.size && !shown.ends_with(' ') {
                        shown.push(' ');
                    }
                }
            }
        }
        *text = then(&[1.0, 0.0, 0.0, 1.0, lead, 0.0], text);
        let start = to_page(text);
        let size = start[2].hypot(start[3]);
        let slanted = start[1].abs() > MAX_SLANT * start[0].abs() || start[0] <= 0.0;
        *text = then(&[1.0, 0.0, 0.0, 1.0, advance, 0.0], text);
        let end = to_page(text);
        if slanted || size < 1.0 || shown.is_empty() {
            return;
        }
        self.out.spans.push(Span {
            x: start[4] as f32,
            y: start[5] as f32,
            end: end[4] as f32,
            size: size as f32,
            text: shown,
            marks: marks.into_iter().map(|(at, along)| (at, along / (advance as f32).max(1e-6))).collect(),
            bold: font.bold,
            italic: font.italic,
            monospace: font.monospace,
        });
    }

    /// `Do`: a form (more content, run in place) or an image.
    fn draw(&mut self, reference: &Object, resources: &Dict, ctm: &Matrix, depth: u32) {
        let file = self.file;
        let Object::Stream(dict, start) = file.resolve(reference) else {
            return;
        };
        match file.value(&dict, "Subtype").as_name() {
            Some("Form") if depth < MAX_FORM_DEPTH => {
                let matrix = match file.value(&dict, "Matrix").as_array() {
                    Some(items) if items.len() >= 6 => {
                        std::array::from_fn(|i| file.resolve(&items[i]).as_number().unwrap_or(0.0))
                    }
                    _ => IDENTITY,
                };
                // A form without resources of its own uses the page's.
                let own = file.dict(&file.value(&dict, "Resources"));
                let Some(content) = file.stream_data(&dict, start) else {
                    return;
                };
                self.run_in(&content, own.as_deref().unwrap_or(resources), then(&matrix, ctm), depth + 1);
            }
            Some("Image") => {
                // An image fills the unit square, which the page's
                // transformation puts in place.
                let Object::Ref(id) = reference else { return };
                let (width, height) = (ctm[0].hypot(ctm[1]), ctm[2].hypot(ctm[3]));
                let (left, top) =
                    (ctm[4].min(ctm[4] + ctm[0] + ctm[2]), ctm[5].max(ctm[5] + ctm[1] + ctm[3]));
                self.out.pictures.push(Picture {
                    id: *id,
                    x: left as f32,
                    y: top as f32,
                    width: width as f32,
                    height: height as f32,
                });
            }
            _ => {}
        }
    }
}

/// After `BI`: skip the image's properties, the keyword `ID`, its data
/// and the closing `EI`.
fn skip_inline_image(lexer: &mut Lexer<'_>) {
    while let Some(token) = lexer.token() {
        if token == Token::Keyword(b"ID") {
            break;
        }
    }
    // The data is binary: its end is "EI" between whitespace.
    let rest = lexer.data.get(lexer.pos..).unwrap_or(&[]);
    let end = rest
        .windows(4)
        .position(|w| w[0].is_ascii_whitespace() && &w[1..3] == b"EI" && w[3].is_ascii_whitespace());
    lexer.pos += end.map_or(rest.len(), |at| at + 3);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::tests::{build, stream};

    /// Run content against a page with fonts F1 (regular) and F2 (bold),
    /// both with 500-unit glyphs, and a form Fm1.
    fn run(content: &str) -> PageContent {
        let form = stream(
            "/Type /XObject /Subtype /Form /Matrix [1 0 0 1 100 0]",
            b"BT /F1 10 Tf 0 0 Td (in form) Tj ET",
        );
        let image = stream("/Type /XObject /Subtype /Image /Width 2 /Height 2", b"....");
        let file = File::load(build(&[
            b"<< /Type /Catalog /R 2 0 R >>",
            b"<< /Font << /F1 3 0 R /F2 4 0 R >> /XObject << /Fm1 5 0 R /Im1 6 0 R >> >>",
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /WinAnsiEncoding >>",
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Bold /Encoding /WinAnsiEncoding >>",
            &form,
            &image,
        ]))
        .unwrap();
        let resources = file.dict(file.root().unwrap().get("R").unwrap()).unwrap();
        let fonts = Fonts::default();
        let mut out = PageContent::default();
        Interpreter::new(&file, &fonts, &mut out).run(content.as_bytes(), &resources);
        out
    }

    fn texts(content: &PageContent) -> Vec<(&str, f32, f32)> {
        content.spans.iter().map(|span| (span.text.as_str(), span.x, span.y)).collect()
    }

    #[test]
    fn text_lands_where_the_operators_put_it() {
        let page = run("BT /F1 12 Tf 72 700 Td (Hello) Tj 0 -14 Td (next line) Tj T* (third) Tj ET");
        assert_eq!(
            texts(&page),
            [("Hello", 72.0, 700.0), ("next line", 72.0, 686.0), ("third", 72.0, 686.0)]
        );
        // Five glyphs of half an em at 12 points.
        assert_eq!((page.spans[0].end, page.spans[0].size), (102.0, 12.0));
        // Tm sets the place outright; the page's transformation scales it.
        let page = run("2 0 0 2 10 20 cm BT /F2 10 Tf 1 0 0 1 5 5 Tm (big) Tj ET");
        assert_eq!(texts(&page), [("big", 20.0, 30.0)]);
        assert_eq!((page.spans[0].size, page.spans[0].bold), (20.0, true));
        // The pen moves on within a line; q and Q keep state apart.
        let page = run("BT /F1 10 Tf 0 0 Td (ab) Tj (cd) Tj ET q 1 0 0 1 0 50 cm BT /F1 10 Tf (up) Tj ET Q BT /F1 10 Tf (down) Tj ET");
        assert_eq!(
            texts(&page),
            [("ab", 0.0, 0.0), ("cd", 10.0, 0.0), ("up", 0.0, 50.0), ("down", 0.0, 0.0)]
        );
    }

    #[test]
    fn adjustments_become_spaces_only_when_wide() {
        let page = run("BT /F1 10 Tf [(Ke) 20 (rned) -300 (word) -100 (s)] TJ ET");
        assert_eq!(texts(&page), [("Kerned words", 0.0, 0.0)]);
        // 11 glyphs of 5 points, less 0.2, plus 3 and 1.
        assert!((page.spans[0].end - 58.8).abs() < 0.01, "{}", page.spans[0].end);
        // An adjustment before the first string moves where it starts.
        let page = run("BT /F1 10 Tf (one) Tj [-300 (two)] TJ ET");
        assert_eq!(texts(&page), [("one", 0.0, 0.0), ("two", 18.0, 0.0)]);
        // Character and word spacing move the pen too.
        let page = run("BT /F1 10 Tf 1 Tc 2 Tw (a b) Tj ET");
        assert_eq!(page.spans[0].end, 20.0);
    }

    #[test]
    fn forms_images_and_what_is_left_out() {
        let page = run("/Fm1 Do q 200 0 0 100 50 400 cm /Im1 Do Q BT /F1 10 Tf (after) Tj ET");
        assert_eq!(texts(&page), [("in form", 100.0, 0.0), ("after", 0.0, 0.0)]);
        assert_eq!(page.pictures, [Picture { id: 6, x: 50.0, y: 500.0, width: 200.0, height: 100.0 }]);
        // Page furniture marked as such, turned text, and inline images.
        let page = run("/Artifact << /Type /Pagination >> BDC BT /F1 10 Tf (Page 7) Tj ET EMC \
             BT /F1 10 Tf 0 1 -1 0 0 0 Tm (sideways) Tj ET \
             BI /W 1 /H 1 ID \x00\x01 Tj ET EI BT /F1 10 Tf (kept) Tj ET");
        assert_eq!(texts(&page), [("kept", 0.0, 0.0)]);
        // Nothing to show with: no text, no panic.
        assert!(run("BT (no font) Tj /Missing 9 Tf (x) Tj ET /Nothing Do").spans.is_empty());
    }
}
