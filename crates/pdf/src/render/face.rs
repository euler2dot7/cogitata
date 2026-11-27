//! The glyphs of a font: which shape each character code draws.
//!
//! A PDF font is a dictionary that says how codes are to be read, and
//! (usually) carries a font file in one of three formats. This module
//! joins the two: from the dictionary's encoding and the file's own
//! tables it works out, once, which glyph each code means; the formats
//! themselves are read by `truetype.rs`, `cff.rs` and `type1.rs`.
//! A font that is not in the file is replaced by one lent from outside,
//! its glyphs chosen by the characters the codes stand for.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::file::File;
use crate::font::{simple_table, Font};
use crate::glyphs::{glyph_char, Encoding};
use crate::matrix::{self, Matrix};
use crate::object::{Dict, Object, ObjectId};
use crate::recent::{Recent, Weighed};

use super::cff::Cff;
use super::outline::Outline;
use super::truetype::TrueType;
use super::type1::Type1;

/// What kind of font is wanted in place of one the file lacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontRequest<'a> {
    /// The missing font's name, as the file gives it ("Helvetica-Bold").
    pub name: &'a str,
    pub bold: bool,
    pub italic: bool,
    pub monospace: bool,
    /// With serifs (like Times) rather than without (like Helvetica).
    pub serif: bool,
}

/// Supplies fonts to draw text whose own font is not in the file.
pub trait SubstituteFonts {
    /// A TrueType font file as near to the request as there is.
    fn font(&self, wanted: &FontRequest<'_>) -> Option<Rc<[u8]>>;
}

/// A font whose glyphs are little drawing programs of the file's own.
#[derive(Debug)]
pub(crate) struct Type3 {
    /// From the glyphs' coordinates to the font's size being 1.
    pub matrix: Matrix,
    pub resources: Option<Rc<Dict>>,
    programs: HashMap<u32, Object>,
}

impl Type3 {
    fn load(file: &File, dict: &Dict) -> Self {
        let procedures = file.dict(&file.value(dict, "CharProcs")).unwrap_or_default();
        let mut programs = HashMap::new();
        for (code, name) in differences(file, &file.value(dict, "Encoding")) {
            if let Some(program) = procedures.get(&name) {
                programs.insert(u32::from(code), program.clone());
            }
        }
        Self {
            matrix: matrix::from_object(file, &file.value(dict, "FontMatrix"))
                .unwrap_or([0.001, 0.0, 0.0, 0.001, 0.0, 0.0]),
            resources: file.dict(&file.value(dict, "Resources")),
            programs,
        }
    }

    /// The drawing program of a character code.
    pub fn program(&self, file: &File, code: u32) -> Option<Vec<u8>> {
        file.stream(self.programs.get(&code)?)
    }
}

/// The names an encoding gives to codes one by one ("Differences").
fn differences(file: &File, encoding: &Object) -> Vec<(u8, Rc<str>)> {
    let list = match encoding {
        Object::Dict(dict) => file.value(dict, "Differences"),
        _ => Object::Null,
    };
    let mut named = Vec::new();
    let mut code = 0i64;
    for item in list.as_array().unwrap_or(&[]) {
        match file.resolve(item) {
            Object::Int(start) => code = start,
            Object::Name(name) => {
                if let Ok(code) = u8::try_from(code) {
                    named.push((code, name));
                }
                code += 1;
            }
            _ => {}
        }
    }
    named
}

/// The font file inside the PDF, read.
#[derive(Debug)]
enum Program {
    None,
    TrueType(TrueType),
    Cff(Cff),
    Type1(Type1),
    /// An OpenType file whose outlines are CFF: the glyphs from the
    /// one, the character map and widths from the other (stand-ins).
    OpenType(TrueType, Cff),
}

/// How the codes of a composite font (two bytes each) find glyphs.
#[derive(Debug)]
enum Cids {
    /// The code is the glyph's number.
    Identity,
    /// A table of two bytes per code.
    Table(Vec<u8>),
    /// The font's own list of which glyph has which character id.
    Map(HashMap<u32, u32>),
    /// By the character the code stands for (substituted fonts).
    ByChar,
}

const NO_GLYPH: u32 = u32::MAX;

#[derive(Debug)]
pub(crate) struct Face {
    program: Program,
    /// For fonts with one-byte codes: the glyph of each.
    simple: Option<Box<[u32; 256]>>,
    cids: Cids,
    /// Not the file's own font but a stand-in.
    substitute: bool,
    type3: Option<Type3>,
    outlines: RefCell<HashMap<u32, Option<Rc<Outline>>>>,
}

impl Face {
    fn load(file: &File, dict: &Dict, font: &Font, substitutes: Option<&dyn SubstituteFonts>) -> Self {
        let mut face = Self {
            program: Program::None,
            simple: None,
            cids: Cids::Identity,
            substitute: false,
            type3: None,
            outlines: RefCell::default(),
        };
        let subtype = file.value(dict, "Subtype");
        let subtype = subtype.as_name().unwrap_or("");
        if subtype == "Type3" {
            face.type3 = Some(Type3::load(file, dict));
            return face;
        }
        let composite = subtype == "Type0";
        let descendant =
            file.value(dict, "DescendantFonts").as_array().and_then(|fonts| file.dict(fonts.first()?));
        let details = descendant.as_deref().unwrap_or(dict);
        let descriptor = file.dict(&file.value(details, "FontDescriptor")).unwrap_or_default();
        let symbolic = file.value(&descriptor, "Flags").as_int().unwrap_or(0) & 4 != 0;
        let encoding = file.value(dict, "Encoding");

        let embedded = |key: &str| file.stream(&file.value(&descriptor, key));
        if let Some(truetype) = embedded("FontFile2").and_then(|data| TrueType::parse(data.into())) {
            face.program = Program::TrueType(truetype);
        } else if let Some(data) = embedded("FontFile3") {
            // Bare CFF, or an OpenType file around CFF or TrueType
            // outlines.
            face.program = match TrueType::parse(Rc::from(&data[..])) {
                Some(wrapper) => match wrapper.cff().map(<[u8]>::to_vec).and_then(Cff::parse) {
                    Some(cff) => Program::Cff(cff),
                    None => Program::TrueType(wrapper),
                },
                None => Cff::parse(data).map_or(Program::None, Program::Cff),
            };
        } else if let Some(data) = embedded("FontFile") {
            let clear = file
                .dict(&file.value(&descriptor, "FontFile"))
                .and_then(|d| file.value(&d, "Length1").as_int());
            let clear = clear.and_then(|length| usize::try_from(length).ok());
            face.program = Type1::parse(&data, clear).map_or(Program::None, Program::Type1);
        }
        if matches!(face.program, Program::None) {
            // Not in the file (or not readable): a stand-in.
            let name = file.value(dict, "BaseFont");
            let name = name.as_name().unwrap_or("");
            // Whether it has serifs: the name says, or else a flag.
            let lower = name.to_lowercase();
            let sans = ["arial", "helvetica", "sans", "verdana", "tahoma", "calibri", "segoe", "gothic"];
            let with = ["times", "serif", "georgia", "garamond", "palatino", "minion", "century", "book"];
            let flagged = file.value(&descriptor, "Flags").as_int().map(|flags| flags & 2 != 0);
            let serif = if sans.iter().any(|word| lower.contains(word)) && !lower.contains("sansserif") {
                lower.contains("serif") && !lower.contains("sans")
            } else {
                with.iter().any(|word| lower.contains(word)) || flagged.unwrap_or(true)
            };
            let wanted =
                FontRequest { name, bold: font.bold, italic: font.italic, monospace: font.monospace, serif };
            let lend = |wanted: &FontRequest<'_>| {
                let tables = substitutes?.font(wanted).and_then(TrueType::parse)?;
                if tables.has_outlines() {
                    return Some(Program::TrueType(tables));
                }
                let outlines = tables.cff().map(<[u8]>::to_vec).and_then(Cff::parse)?;
                Some(Program::OpenType(tables, outlines))
            };
            // Whatever is to hand is better than nothing.
            let plain = FontRequest { name: "", monospace: false, serif: true, ..wanted };
            if let Some(program) = lend(&wanted).or_else(|| lend(&plain)) {
                face.program = program;
                face.substitute = true;
            }
        }

        if composite {
            face.cids = match &face.program {
                _ if face.substitute => Cids::ByChar,
                Program::Cff(cff) if cff.cid_keyed => Cids::Map(
                    (0..cff.glyph_count()).filter_map(|glyph| Some((cff.cid(glyph)?, glyph))).collect(),
                ),
                _ => match file.stream(&file.value(details, "CIDToGIDMap")) {
                    Some(table) => Cids::Table(table),
                    None => Cids::Identity,
                },
            };
            return face;
        }
        let chars = simple_table(file, &encoding, subtype, symbolic);
        let char_of = |code: usize| Some(chars[code]).filter(|ch| *ch != '\0');
        let mut glyphs = Box::new([NO_GLYPH; 256]);
        match &face.program {
            Program::TrueType(font) | Program::OpenType(font, _) if face.substitute => {
                for (code, glyph) in glyphs.iter_mut().enumerate() {
                    *glyph = char_of(code).and_then(|ch| font.unicode(ch)).unwrap_or(NO_GLYPH);
                }
            }
            Program::TrueType(font) => {
                // A font of symbols numbers its glyphs its own way;
                // a font of text is asked by character.
                let own_codes = symbolic || matches!(encoding, Object::Null);
                for (code, glyph) in glyphs.iter_mut().enumerate() {
                    let by_char = || char_of(code).and_then(|ch| font.unicode(ch));
                    let direct = || {
                        let code = code as u32;
                        font.lookup(3, 0, code)
                            .or_else(|| font.lookup(3, 0, 0xf000 + code))
                            .or_else(|| font.lookup(1, 0, code))
                            .or_else(|| font.lookup(3, 1, code))
                    };
                    let found = if own_codes { direct().or_else(by_char) } else { by_char().or_else(direct) };
                    *glyph = found.unwrap_or(NO_GLYPH);
                }
            }
            // Fonts whose glyphs have names: the encoding names the
            // glyph of each code.
            Program::Cff(font) => {
                let names: HashMap<&str, u32> =
                    (0..font.glyph_count()).filter_map(|glyph| Some((font.name(glyph)?, glyph))).collect();
                let mut by_char: HashMap<char, u32> = HashMap::new();
                for glyph in 0..font.glyph_count() {
                    if let Some(ch) = font.name(glyph).and_then(glyph_char) {
                        by_char.entry(ch).or_insert(glyph);
                    }
                }
                let own = |code: u8| match font.has_own_encoding() {
                    true => font.encoded(code),
                    false => Encoding::Standard.char(code).and_then(|ch| by_char.get(&ch).copied()),
                };
                let named = Named {
                    by_name: &|name| names.get(name).copied(),
                    by_char: &|ch| by_char.get(&ch).copied(),
                    own: &own,
                };
                named.fill(&mut glyphs, file, &encoding, &chars);
            }
            Program::Type1(font) => {
                let named = Named {
                    by_name: &|name| font.glyph_named(name),
                    by_char: &|ch| font.glyph_of_char(ch),
                    own: &|code| font.encoded(code),
                };
                named.fill(&mut glyphs, file, &encoding, &chars);
            }
            Program::None | Program::OpenType(..) => {}
        }
        face.simple = Some(glyphs);
        face
    }

    /// The glyph number a character code means.
    fn glyph_id(&self, code: u32, ch: Option<char>) -> Option<u32> {
        if let Some(simple) = &self.simple {
            return Some(simple[(code & 0xff) as usize]).filter(|&glyph| glyph != NO_GLYPH);
        }
        match (&self.cids, &self.program) {
            (Cids::Identity, _) => Some(code),
            (Cids::Table(table), _) => {
                let at = code as usize * 2;
                Some(u32::from(u16::from_be_bytes([*table.get(at)?, *table.get(at + 1)?])))
            }
            (Cids::Map(glyphs), _) => glyphs.get(&code).copied(),
            (Cids::ByChar, Program::TrueType(font) | Program::OpenType(font, _)) => font.unicode(ch?),
            (Cids::ByChar, _) => None,
        }
    }

    /// The outline a character code draws; `ch` is the character it
    /// stands for, where that is known.
    pub fn glyph(&self, code: u32, ch: Option<char>) -> Option<Rc<Outline>> {
        let glyph = self.glyph_id(code, ch)?;
        if let Some(known) = self.outlines.borrow().get(&glyph) {
            return known.clone();
        }
        let outline = match &self.program {
            Program::TrueType(font) => font.outline(glyph),
            Program::Cff(font) => font.outline(glyph),
            Program::Type1(font) => font.outline(glyph),
            Program::OpenType(_, outlines) => outlines.outline(glyph),
            Program::None => None,
        };
        let outline = outline.filter(|outline| !outline.is_empty()).map(Rc::new);
        self.outlines.borrow_mut().insert(glyph, outline.clone());
        outline
    }

    /// How far the glyph moves the pen, in em, by the font's own
    /// account.
    pub fn advance(&self, code: u32, ch: Option<char>) -> Option<f32> {
        match &self.program {
            Program::TrueType(font) | Program::OpenType(font, _) => font.advance(self.glyph_id(code, ch)?),
            _ => None,
        }
    }

    /// Whether this is a stand-in for a font the file does not carry.
    pub fn is_substitute(&self) -> bool {
        self.substitute
    }

    pub fn type3(&self) -> Option<&Type3> {
        self.type3.as_ref()
    }
}

/// How a font with named glyphs is asked for them.
struct Named<'a> {
    by_name: &'a dyn Fn(&str) -> Option<u32>,
    /// By the character a glyph's name stands for.
    by_char: &'a dyn Fn(char) -> Option<u32>,
    /// By the font's own encoding.
    own: &'a dyn Fn(u8) -> Option<u32>,
}

impl Named<'_> {
    /// Work out the glyph of each code: a name the PDF gives the code
    /// comes first, then the PDF's named encoding, then the font's own.
    fn fill(&self, glyphs: &mut [u32; 256], file: &File, encoding: &Object, chars: &[char; 256]) {
        let renamed: HashMap<u8, Rc<str>> = differences(file, encoding).into_iter().collect();
        let named_base = match encoding {
            Object::Name(_) => true,
            Object::Dict(dict) => dict.get("BaseEncoding").is_some(),
            _ => false,
        };
        for (code, glyph) in glyphs.iter_mut().enumerate() {
            let code = code as u8;
            let by_table = || Some(chars[usize::from(code)]).filter(|ch| *ch != '\0').and_then(self.by_char);
            let found = match renamed.get(&code) {
                Some(name) => (self.by_name)(name).or_else(|| glyph_char(name).and_then(self.by_char)),
                None if named_base => by_table().or_else(|| (self.own)(code)),
                None => (self.own)(code).or_else(by_table),
            };
            *glyph = found.unwrap_or(NO_GLYPH);
        }
    }
}

/// The font files of a document, read and with the glyphs drawn from
/// them, are kept up to this many bytes.
const FACES_KEPT: usize = 16 * 1024 * 1024;
/// What a face takes besides its font file: its tables of glyphs, and
/// the outlines of those that were drawn.
const FACE_OVERHEAD: usize = 16 * 1024;

impl Weighed for Face {
    fn weight(&self) -> usize {
        let program = match &self.program {
            Program::None => 0,
            Program::TrueType(font) => font.bytes(),
            Program::Cff(font) => font.bytes(),
            Program::Type1(font) => font.bytes(),
            Program::OpenType(tables, outlines) => tables.bytes() + outlines.bytes(),
        };
        program + FACE_OVERHEAD
    }
}

/// The faces of a document, each read when it is first used and kept
/// while it is used now and then ([`Recent`]).
pub(crate) struct Faces {
    loaded: RefCell<Recent<ObjectId, Face>>,
    pub substitutes: Option<Box<dyn SubstituteFonts>>,
}

impl Default for Faces {
    fn default() -> Self {
        Self { loaded: RefCell::new(Recent::new(FACES_KEPT)), substitutes: None }
    }
}

impl Faces {
    pub fn get(&self, file: &File, reference: &Object, font: &Font) -> Option<Rc<Face>> {
        let load =
            || Some(Rc::new(Face::load(file, &*file.dict(reference)?, font, self.substitutes.as_deref())));
        let Object::Ref(id) = reference else {
            return load();
        };
        if let Some(face) = self.loaded.borrow_mut().get(id) {
            return Some(face);
        }
        let face = load()?;
        self.loaded.borrow_mut().put(*id, Rc::clone(&face));
        Some(face)
    }
}
