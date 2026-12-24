//! Running the drawing program of a page, and drawing what it says.
//!
//! The same program that `content.rs` runs for its text is run here in
//! full: paths are filled and stroked, text is drawn glyph by glyph,
//! pictures are laid in place, all through the current transformation,
//! colour and clip.
//!
//! Left out, for now: shadings and patterns (what they would fill stays
//! empty), soft masks of whole groups, dashed lines (drawn solid) and
//! the finer blend modes.

use std::rc::Rc;

use crate::colour::Space;
use crate::content::{Allowance, Fonts};
use crate::file::File;
use crate::font::Font;
use crate::matrix::{self, apply, scale_of, then, Matrix, IDENTITY};
use crate::object::{Dict, Lexer, Object, Token};

use super::face::{Face, Faces};
use super::glyphs::Glyphs;
use super::picture::{JpegDecoder, Reader};
use super::raster::{Blend, Canvas, Clip, Paint, Path};

/// Forms and glyph programs nest at most this deep.
const MAX_DEPTH: u32 = 12;
/// The thinnest line drawn, in pixels: thinner ones would fade away.
const MIN_LINE: f64 = 0.8;

/// What shapes are filled or stroked with.
#[derive(Clone)]
struct Brush {
    space: Rc<Space>,
    color: [u8; 3],
    opacity: f32,
    /// Patterns and shadings are not drawn: nothing is painted.
    visible: bool,
}

impl Brush {
    fn black() -> Self {
        Self { space: Rc::new(Space::Grey), color: [0; 3], opacity: 1.0, visible: true }
    }

    fn set_space(&mut self, space: Space) {
        self.visible = !matches!(space, Space::Pattern);
        self.color = [0; 3];
        self.space = Rc::new(space);
    }

    fn set(&mut self, space: Space, operands: &[Object]) {
        self.set_space(space);
        self.set_color(operands);
    }

    fn set_color(&mut self, operands: &[Object]) {
        let numbers: Vec<f64> = operands.iter().filter_map(Object::as_number).collect();
        self.visible = !matches!(*self.space, Space::Pattern);
        if self.visible {
            self.color = self.space.rgb_of(&numbers);
        }
    }
}

/// What `q` saves and `Q` restores.
#[derive(Clone)]
struct State {
    ctm: Matrix,
    clip: Clip,
    fill: Brush,
    stroke: Brush,
    blend: Blend,
    line_width: f64,
    font: Option<(Rc<Font>, Rc<Face>)>,
    size: f64,
    char_spacing: f64,
    word_spacing: f64,
    /// Horizontal scaling: 1 is normal.
    stretch: f64,
    leading: f64,
    rise: f64,
    /// How text is drawn: 0 filled, 1 stroked, 2 both, 3 not at all.
    mode: i64,
}

impl State {
    fn initial(ctm: Matrix, clip: Clip) -> Self {
        Self {
            ctm,
            clip,
            fill: Brush::black(),
            stroke: Brush::black(),
            blend: Blend::Normal,
            line_width: 1.0,
            font: None,
            size: 0.0,
            char_spacing: 0.0,
            word_spacing: 0.0,
            stretch: 1.0,
            leading: 0.0,
            rise: 0.0,
            mode: 0,
        }
    }
}

/// Draws pages onto a canvas.
pub(crate) struct Painter<'a> {
    pub file: &'a File,
    pub fonts: &'a Fonts,
    pub faces: &'a Faces,
    pub glyphs: &'a Glyphs,
    pub jpeg: Option<&'a dyn JpegDecoder>,
    pub canvas: Canvas,
    pub nested: Allowance,
}

impl Painter<'_> {
    /// Draw `content`; `base` takes the page's coordinates to pixels.
    pub fn paint(&mut self, content: &[u8], resources: &Dict, base: Matrix) {
        let state = State::initial(base, Clip::whole(self.canvas.width, self.canvas.height));
        self.run(content, resources, state, 0);
    }

    fn run(&mut self, content: &[u8], resources: &Dict, mut state: State, depth: u32) {
        if depth > 0 && !self.nested.take(content) {
            return;
        }
        let file = self.file;
        let lookup = |kind: &str, name: Option<&str>| -> Option<Object> {
            file.dict(&file.value(resources, kind))?.get(name?).cloned()
        };
        let named_space = |name: &str| Space::parse(file, &lookup("ColorSpace", Some(name))?);
        let space_of = |operand: Option<&Object>| -> Option<Space> {
            let name = operand?.as_name()?;
            named_space(name).or_else(|| Space::parse(file, operand?))
        };
        let mut saved: Vec<State> = Vec::new();
        let (mut text, mut line) = (IDENTITY, IDENTITY);
        // The path under construction, in pixels; where it has got to
        // and where its current outline began, in the page's terms.
        let mut path = Path::default();
        let (mut current, mut start) = ((0.0, 0.0), (0.0, 0.0));
        // `W`: the path is to narrow the clip once it has been painted.
        let mut pending_clip: Option<bool> = None;
        let mut operands: Vec<Object> = Vec::with_capacity(8);
        let mut lexer = Lexer::new(content, 0);

        while let Some(token) = lexer.token() {
            let operator = match token {
                Token::Object(object) => {
                    if operands.len() < 64 {
                        operands.push(object);
                    }
                    continue;
                }
                Token::Keyword(operator) => operator,
            };
            let number = |index: usize| operands.get(index).and_then(Object::as_number).unwrap_or(0.0);
            let point = |index: usize| (number(index), number(index + 1));
            match operator {
                // Graphics state.
                b"q" => saved.push(state.clone()),
                b"Q" => state = saved.pop().unwrap_or(state),
                b"cm" if operands.len() >= 6 => {
                    let matrix: Matrix = std::array::from_fn(number);
                    state.ctm = then(&matrix, &state.ctm);
                }
                b"w" => state.line_width = number(0),
                b"gs" => {
                    let name = operands.first().and_then(Object::as_name);
                    if let Some(settings) = lookup("ExtGState", name).and_then(|object| file.dict(&object)) {
                        self.apply_settings(&settings, &mut state);
                    }
                }

                // Building paths.
                b"m" => {
                    current = point(0);
                    start = current;
                    path.move_to(apply(&state.ctm, current.0, current.1));
                }
                b"l" => {
                    current = point(0);
                    path.line_to(apply(&state.ctm, current.0, current.1));
                }
                b"c" | b"v" | b"y" => {
                    let (c1, c2, end) = match operator {
                        b"c" => (point(0), point(2), point(4)),
                        b"v" => (current, point(0), point(2)),
                        _ => (point(0), point(2), point(2)),
                    };
                    let at = |p: (f64, f64)| apply(&state.ctm, p.0, p.1);
                    path.curve_to(at(c1), at(c2), at(end));
                    current = end;
                }
                b"h" => {
                    path.close();
                    current = start;
                }
                b"re" => {
                    let ((x, y), (w, h)) = (point(0), point(2));
                    path.move_to(apply(&state.ctm, x, y));
                    for corner in [(x + w, y), (x + w, y + h), (x, y + h)] {
                        path.line_to(apply(&state.ctm, corner.0, corner.1));
                    }
                    path.close();
                    (current, start) = ((x, y), (x, y));
                }

                // Painting them.
                b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n" => {
                    if matches!(operator, b"s" | b"b" | b"b*") {
                        path.close();
                    }
                    let fill = match operator {
                        b"f" | b"F" | b"B" | b"b" => Some(false),
                        b"f*" | b"B*" | b"b*" => Some(true),
                        _ => None,
                    };
                    let stroke = matches!(operator, b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*");
                    self.paint_path(&state, &path, fill, stroke);
                    if let Some(even_odd) = pending_clip.take() {
                        state.clip = state.clip.narrowed(&path, even_odd);
                    }
                    path.clear();
                }
                b"W" => pending_clip = Some(false),
                b"W*" => pending_clip = Some(true),

                // Colours.
                b"g" => state.fill.set(Space::Grey, &operands),
                b"G" => state.stroke.set(Space::Grey, &operands),
                b"rg" => state.fill.set(Space::Rgb, &operands),
                b"RG" => state.stroke.set(Space::Rgb, &operands),
                b"k" => state.fill.set(Space::Cmyk, &operands),
                b"K" => state.stroke.set(Space::Cmyk, &operands),
                b"cs" | b"CS" => {
                    let brush = if operator == b"cs" { &mut state.fill } else { &mut state.stroke };
                    // A space nothing is known of: paint in black.
                    brush.set_space(space_of(operands.first()).unwrap_or(Space::Grey));
                }
                b"sc" | b"scn" => state.fill.set_color(&operands),
                b"SC" | b"SCN" => state.stroke.set_color(&operands),

                // Text.
                b"BT" => (text, line) = (IDENTITY, IDENTITY),
                b"Tf" => {
                    let reference = lookup("Font", operands.first().and_then(Object::as_name));
                    state.font = reference.and_then(|reference| {
                        let font = self.fonts.get(file, &reference)?;
                        let face = self.faces.get(file, &reference, &font)?;
                        Some((font, face))
                    });
                    state.size = number(1);
                }
                b"Tc" => state.char_spacing = number(0),
                b"Tw" => state.word_spacing = number(0),
                b"Tz" => state.stretch = number(0) / 100.0,
                b"TL" => state.leading = number(0),
                b"Ts" => state.rise = number(0),
                b"Tr" => state.mode = operands.first().and_then(Object::as_int).unwrap_or(0),
                b"Td" | b"TD" => {
                    let (dx, dy) = point(0);
                    if operator == b"TD" {
                        state.leading = -dy;
                    }
                    line = then(&[1.0, 0.0, 0.0, 1.0, dx, dy], &line);
                    text = line;
                }
                b"Tm" if operands.len() >= 6 => {
                    line = std::array::from_fn(number);
                    text = line;
                }
                b"T*" | b"'" | b"\"" => {
                    if operator == b"\"" {
                        state.word_spacing = number(0);
                        state.char_spacing = number(1);
                    }
                    line = then(&[1.0, 0.0, 0.0, 1.0, 0.0, -state.leading], &line);
                    text = line;
                    if operator != b"T*" {
                        self.show(&state, &mut text, operands.last().into_iter(), resources, depth);
                    }
                }
                b"Tj" => self.show(&state, &mut text, operands.first().into_iter(), resources, depth),
                b"TJ" => {
                    let items = operands.first().and_then(Object::as_array).unwrap_or(&[]);
                    self.show(&state, &mut text, items.iter(), resources, depth);
                }

                // Pictures and forms.
                b"Do" => {
                    if let Some(object) = lookup("XObject", operands.first().and_then(Object::as_name)) {
                        self.draw(&object, resources, &state, &named_space, depth);
                    }
                }
                b"BI" => {
                    if let Some((dict, data)) = inline_image(&mut lexer) {
                        let reader =
                            Reader { file, jpeg: self.jpeg, named: &named_space, at: Some(&state.ctm) };
                        if let Some(picture) = reader.read(&dict, data) {
                            picture.draw(&mut self.canvas, &state.ctm, fill_paint(&state), &state.clip);
                        }
                    }
                }
                _ => {}
            }
            operands.clear();
        }
    }

    /// `gs`: settings kept in a dictionary - here, opacity, blending
    /// and line width.
    fn apply_settings(&self, settings: &Dict, state: &mut State) {
        let file = self.file;
        if let Some(opacity) = file.value(settings, "ca").as_number() {
            state.fill.opacity = opacity as f32;
        }
        if let Some(opacity) = file.value(settings, "CA").as_number() {
            state.stroke.opacity = opacity as f32;
        }
        if let Some(width) = file.value(settings, "LW").as_number() {
            state.line_width = width;
        }
        let mode = match file.value(settings, "BM") {
            Object::Array(modes) => modes.first().map(|mode| file.resolve(mode)),
            Object::Null => None,
            mode => Some(mode),
        };
        if let Some(mode) = mode {
            state.blend = match mode.as_name() {
                Some("Multiply" | "Darken" | "ColorBurn") => Blend::Multiply,
                _ => Blend::Normal,
            };
        }
    }

    fn paint_path(&mut self, state: &State, path: &Path, fill: Option<bool>, stroke: bool) {
        if path.is_empty() {
            return;
        }
        if let (Some(even_odd), true) = (fill, state.fill.visible) {
            self.canvas.fill(path, even_odd, fill_paint(state), &state.clip);
        }
        if stroke && state.stroke.visible {
            self.stroke(state, path);
        }
    }

    fn stroke(&mut self, state: &State, path: &Path) {
        let width = (state.line_width * scale_of(&state.ctm)).max(MIN_LINE);
        let paint = Paint { color: state.stroke.color, opacity: state.stroke.opacity, blend: state.blend };
        self.canvas.fill(&path.stroked(width as f32), false, paint, &state.clip);
    }

    /// Show strings (and, between them, the adjustments of a `TJ`) at
    /// the text position, moving it along.
    fn show<'o>(
        &mut self,
        state: &State,
        text: &mut Matrix,
        items: impl Iterator<Item = &'o Object>,
        resources: &Dict,
        depth: u32,
    ) {
        let Some((font, face)) = &state.font else {
            return;
        };
        // From glyph space (1 is the font's size) to pixels.
        let placed = |text: &Matrix| {
            let glyph = [state.size * state.stretch, 0.0, 0.0, state.size, 0.0, state.rise];
            then(&then(&glyph, text), &state.ctm)
        };
        let visible = !matches!(state.mode, 3 | 7);
        // Text that is only filled - nearly all text - is laid down glyph
        // by glyph from the cache; outlined or clipping text is drawn
        // as one path, as before. So is text that does not simply cover
        // what is beneath it (half transparent, or blended): its letters
        // are to be painted as one, not one upon another where they
        // overlap.
        let paint = fill_paint(state);
        let cached =
            state.mode == 0 && state.fill.visible && paint.opacity >= 1.0 && paint.blend == Blend::Normal;
        let mut outlines = Path::default();
        let mut decoded = String::new();
        let mut codes: Vec<(u32, f32, usize)> = Vec::new();
        for item in items {
            let Object::String(bytes) = item else {
                // A number moves the next string back by that many
                // thousandths of the font size.
                if let Some(adjust) = item.as_number() {
                    let shift = -adjust / 1000.0 * state.size * state.stretch;
                    *text = then(&[1.0, 0.0, 0.0, 1.0, shift, 0.0], text);
                }
                continue;
            };
            decoded.clear();
            codes.clear();
            font.decode(bytes, &mut decoded, |code, width, at| codes.push((code, width, at)));
            for &(code, fallback_width, at) in &codes {
                let ch = decoded[at..].chars().next().filter(|ch| *ch != '\u{fffd}');
                if visible {
                    if let Some(type3) = face.type3() {
                        if let (Some(program), true) = (type3.program(file_of(self), code), depth < MAX_DEPTH)
                        {
                            let mut inner = state.clone();
                            inner.ctm = then(&type3.matrix, &placed(text));
                            let own = type3.resources.clone();
                            self.run(&program, own.as_deref().unwrap_or(resources), inner, depth + 1);
                        }
                    } else if let Some(outline) = face.glyph(code, ch) {
                        // A stand-in glyph is made as wide as the room
                        // the file gives it (within reason), so that
                        // letters neither collide nor stand apart.
                        let room = font.declared_width(code).zip(face.advance(code, ch));
                        let misfit = |(room, own): &(f32, f32)| {
                            face.is_substitute()
                                && *room > 0.0
                                && *own > 0.0
                                && (room / own - 1.0).abs() > 0.02
                        };
                        let m = match room.filter(misfit) {
                            Some((room, own)) => {
                                let fitted =
                                    [f64::from((room / own).clamp(0.75, 1.3)), 0.0, 0.0, 1.0, 0.0, 0.0];
                                then(&fitted, &placed(text))
                            }
                            None => placed(text),
                        };
                        let kept = if cached { self.glyphs.get(&outline, &m) } else { None };
                        match kept {
                            Some((Some(drawn), (x, y))) => {
                                let at = (x + drawn.left, y + drawn.top);
                                self.canvas.paint_at(&drawn.coverage, at, paint, &state.clip);
                            }
                            Some((None, _)) => {}
                            None => outline.add_to(&mut outlines, &m),
                        }
                    }
                }
                // The width the file states; else the glyph's own.
                let width =
                    font.declared_width(code).or_else(|| face.advance(code, ch)).unwrap_or(fallback_width);
                let word = if code == 32 && bytes.len() == codes.len() { state.word_spacing } else { 0.0 };
                let advance = (f64::from(width) * state.size + state.char_spacing + word) * state.stretch;
                *text = then(&[1.0, 0.0, 0.0, 1.0, advance, 0.0], text);
            }
        }
        if outlines.is_empty() {
            return;
        }
        if matches!(state.mode, 0 | 2 | 4 | 6) && state.fill.visible {
            self.canvas.fill(&outlines, false, fill_paint(state), &state.clip);
        }
        if matches!(state.mode, 1 | 2 | 5 | 6) && state.stroke.visible {
            self.stroke(state, &outlines);
        }
    }

    /// `Do`: a form (more content, run in place) or a picture.
    fn draw(
        &mut self,
        object: &Object,
        resources: &Dict,
        state: &State,
        named_space: &dyn Fn(&str) -> Option<Space>,
        depth: u32,
    ) {
        let file = self.file;
        let Object::Stream(dict, start) = file.resolve(object) else {
            return;
        };
        match file.value(&dict, "Subtype").as_name() {
            Some("Form") if depth < MAX_DEPTH => self.form(&dict, start, resources, state, depth),
            Some("Image") => {
                let reader = Reader { file, jpeg: self.jpeg, named: named_space, at: Some(&state.ctm) };
                if let Some(picture) = reader.read(&dict, file.raw_stream(&dict, start)) {
                    if picture.channels > 0 || state.fill.visible {
                        picture.draw(&mut self.canvas, &state.ctm, fill_paint(state), &state.clip);
                    }
                }
            }
            _ => {}
        }
    }
}

impl Painter<'_> {
    /// Run a form: content with a matrix, a box and resources of its own.
    fn form(&mut self, dict: &Dict, start: usize, resources: &Dict, state: &State, depth: u32) {
        let file = self.file;
        let Some(content) = file.stream_data(dict, start) else {
            return;
        };
        let mut inner = state.clone();
        let own = matrix::from_object(file, &file.value(dict, "Matrix")).unwrap_or(IDENTITY);
        inner.ctm = then(&own, &state.ctm);
        // A form draws only inside its box.
        if let Some([x0, y0, x1, y1]) = rectangle(file, &file.value(dict, "BBox")) {
            let mut bounds = Path::default();
            for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
                bounds.line_to(apply(&inner.ctm, x, y));
            }
            bounds.close();
            inner.clip = inner.clip.narrowed(&bounds, false);
        }
        // A form without resources of its own uses the page's.
        let own = file.dict(&file.value(dict, "Resources"));
        self.run(&content, own.as_deref().unwrap_or(resources), inner, depth + 1);
    }

    /// Draw what was added on top of a page - highlights, notes,
    /// stamps, filled-in fields - each by the appearance it carries.
    pub fn annotations(&mut self, page: &Dict, base: Matrix) {
        let file = self.file;
        let annotations = file.value(page, "Annots");
        for annotation in annotations.as_array().unwrap_or(&[]).iter().take(2000) {
            let Some(annotation) = file.dict(annotation) else { continue };
            // Hidden, or not for the screen.
            let flags = file.value(&annotation, "F").as_int().unwrap_or(0);
            let kind = file.value(&annotation, "Subtype");
            if flags & (2 | 32) != 0 || kind.as_name() == Some("Popup") {
                continue;
            }
            // The normal appearance; where there are several (a ticked
            // and an empty box), the one in force.
            let appearance = file.dict(&file.value(&annotation, "AP")).map(|ap| file.value(&ap, "N"));
            let appearance = match appearance {
                Some(Object::Dict(states)) => match file.value(&annotation, "AS").as_name() {
                    Some(state) => file.value(&states, state),
                    None => continue,
                },
                Some(other @ Object::Stream(..)) => other,
                // Marks on text often come without an appearance: only
                // the places and the colour.
                _ => {
                    self.text_mark(&annotation, kind.as_name().unwrap_or(""), base);
                    continue;
                }
            };
            let (Object::Stream(form, start), Some(target)) =
                (appearance, rectangle(file, &file.value(&annotation, "Rect")))
            else {
                continue;
            };
            // The form's box, as its matrix places it, is fitted to
            // the annotation's rectangle.
            let own = matrix::from_object(file, &file.value(&form, "Matrix")).unwrap_or(IDENTITY);
            let Some([x0, y0, x1, y1]) = rectangle(file, &file.value(&form, "BBox")) else { continue };
            let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| apply(&own, x, y));
            let low =
                |pick: fn(&(f32, f32)) -> f32| f64::from(corners.iter().map(pick).fold(f32::MAX, f32::min));
            let high =
                |pick: fn(&(f32, f32)) -> f32| f64::from(corners.iter().map(pick).fold(f32::MIN, f32::max));
            let (left, bottom, right, top) = (low(|p| p.0), low(|p| p.1), high(|p| p.0), high(|p| p.1));
            if right - left < 1e-6 || top - bottom < 1e-6 {
                continue;
            }
            let (sx, sy) =
                ((target[2] - target[0]) / (right - left), (target[3] - target[1]) / (top - bottom));
            let fit = [sx, 0.0, 0.0, sy, target[0] - left * sx, target[1] - bottom * sy];
            let mut state =
                State::initial(then(&fit, &base), Clip::whole(self.canvas.width, self.canvas.height));
            // A highlighter lets the text show through.
            if kind.as_name() == Some("Highlight") {
                state.blend = Blend::Multiply;
            }
            self.form(&form, start, &Dict::default(), &state, 0);
        }
    }
}

impl Painter<'_> {
    /// A highlight, underline or strike-through given only as the
    /// four corners of each stretch of text it marks.
    fn text_mark(&mut self, annotation: &Dict, kind: &str, base: Matrix) {
        let file = self.file;
        let numbers = |key: &str| -> Vec<f64> {
            let value = file.value(annotation, key);
            value.as_array().unwrap_or(&[]).iter().filter_map(|n| file.resolve(n).as_number()).collect()
        };
        let color = match numbers("C")[..] {
            [grey] => Space::Grey.rgb_of(&[grey]),
            [r, g, b] => Space::Rgb.rgb_of(&[r, g, b]),
            [c, m, y, k] => Space::Cmyk.rgb_of(&[c, m, y, k]),
            _ => [255, 255, 0],
        };
        let opacity = file.value(annotation, "CA").as_number().unwrap_or(1.0) as f32;
        let clip = Clip::whole(self.canvas.width, self.canvas.height);
        // Each stretch: top left, top right, bottom left, bottom right.
        for quad in numbers("QuadPoints").as_chunks::<8>().0 {
            let corner = |index: usize| (quad[index * 2], quad[index * 2 + 1]);
            let between =
                |a: (f64, f64), b: (f64, f64), t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let (top_left, top_right, bottom_left, bottom_right) =
                (corner(0), corner(1), corner(2), corner(3));
            let mut path = Path::default();
            let (corners, blend) = match kind {
                "Highlight" => ([top_left, top_right, bottom_right, bottom_left], Blend::Multiply),
                // A line a fifteenth of the text's height: under it, or
                // through its middle.
                "Underline" | "Squiggly" | "StrikeOut" => {
                    let (from, to) = if kind == "StrikeOut" { (0.5, 0.57) } else { (0.9, 0.97) };
                    let side =
                        |t: f64| (between(top_left, bottom_left, t), between(top_right, bottom_right, t));
                    let ((a, b), (d, c)) = (side(from), side(to));
                    ([a, b, c, d], Blend::Normal)
                }
                _ => return,
            };
            for (x, y) in corners {
                path.line_to(apply(&base, x, y));
            }
            self.canvas.fill(&path, false, Paint { color, opacity, blend }, &clip);
        }
    }
}

/// A rectangle written as four numbers: left, bottom, right, top.
fn rectangle(file: &File, object: &Object) -> Option<[f64; 4]> {
    let numbers: Vec<f64> = object.as_array()?.iter().filter_map(|n| file.resolve(n).as_number()).collect();
    let [a, b, c, d] = numbers[..] else { return None };
    Some([a.min(c), b.min(d), a.max(c), b.max(d)])
}

fn file_of<'a>(painter: &Painter<'a>) -> &'a File {
    painter.file
}

fn fill_paint(state: &State) -> Paint {
    Paint { color: state.fill.color, opacity: state.fill.opacity, blend: state.blend }
}

/// After `BI`: a picture written into the content itself - its
/// properties (under short names), the keyword `ID`, its data and the
/// closing `EI`.
fn inline_image(lexer: &mut Lexer<'_>) -> Option<(Dict, Vec<u8>)> {
    let mut entries: Vec<(Rc<str>, Object)> = Vec::new();
    let mut key: Option<Rc<str>> = None;
    loop {
        match lexer.token()? {
            Token::Keyword(b"ID") => break,
            Token::Keyword(_) => {}
            Token::Object(Object::Name(name)) if key.is_none() => {
                key = Some(match &*name {
                    "BPC" => "BitsPerComponent".into(),
                    "CS" => "ColorSpace".into(),
                    "D" => "Decode".into(),
                    "DP" => "DecodeParms".into(),
                    "F" => "Filter".into(),
                    "H" => "Height".into(),
                    "IM" => "ImageMask".into(),
                    "W" => "Width".into(),
                    _ => name,
                });
            }
            Token::Object(value) => {
                if let Some(key) = key.take() {
                    entries.push((key, value));
                }
            }
        }
    }
    let dict = Dict(entries);
    // One byte of white space, then the data.
    let from = (lexer.pos + 1).min(lexer.data.len());
    let rest = &lexer.data[from..];
    let ends_at = |at: usize| {
        rest.get(at..at + 2) == Some(b"EI")
            && rest.get(at + 2).is_none_or(|b| b.is_ascii_whitespace())
            && (at == 0 || rest[at - 1].is_ascii_whitespace() || dict.get("Filter").is_none())
    };
    // Unpacked data has a length that can be worked out; packed data
    // ends at the first "EI" standing alone.
    let int = |key: &str| dict.get(key).and_then(Object::as_int).and_then(|v| usize::try_from(v).ok());
    let components = match dict.get("ColorSpace").and_then(Object::as_name) {
        _ if dict.get("ImageMask") == Some(&Object::Bool(true)) => Some(1),
        Some("DeviceGray" | "G") => Some(1),
        Some("DeviceRGB" | "RGB") => Some(3),
        Some("DeviceCMYK" | "CMYK") => Some(4),
        _ => None,
    };
    let exact = match (dict.get("Filter"), components, int("Width"), int("Height")) {
        (None, Some(components), Some(width), Some(height)) => {
            let bits = int("BitsPerComponent").unwrap_or(if components == 1 { 1 } else { 8 });
            let length = (width * components * bits).div_ceil(8) * height;
            (length..length + 3).find(|&at| ends_at(at)).map(|at| (length, at))
        }
        _ => None,
    };
    let (length, end) = match exact {
        Some(found) => found,
        None => {
            let end = (0..rest.len()).find(|&at| ends_at(at)).unwrap_or(rest.len());
            (end.saturating_sub(usize::from(end > 0 && rest[end - 1].is_ascii_whitespace())), end)
        }
    };
    let data = rest[..length.min(rest.len())].to_vec();
    lexer.pos = (from + end + 2).min(lexer.data.len());
    Some((dict, data))
}
