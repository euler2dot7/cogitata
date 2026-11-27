//! CFF fonts ("Type 1C", and the outlines of OpenType fonts).
//!
//! A compact binary format: indexes of byte strings (the glyph
//! programs, the subroutines they share, names), and dictionaries of
//! numbers that say where everything is. A glyph is a small program
//! for a stack machine ("Type 2 charstring") that draws lines and
//! cubic curves by relative moves.

use std::collections::HashMap;

use super::outline::Outline;

/// Programs call subroutines at most this deep.
const MAX_CALLS: u32 = 12;
/// A guard against programs that loop: operators run per glyph.
const MAX_STEPS: u32 = 100_000;

/// The names every CFF font knows without storing them, by number.
const STANDARD_NAMES: &str = ".notdef space exclam quotedbl numbersign dollar percent ampersand quoteright \
parenleft parenright asterisk plus comma hyphen period slash zero one two three four five six seven eight \
nine colon semicolon less equal greater question at A B C D E F G H I J K L M N O P Q R S T U V W X Y Z \
bracketleft backslash bracketright asciicircum underscore quoteleft a b c d e f g h i j k l m n o p q r s t \
u v w x y z braceleft bar braceright asciitilde exclamdown cent sterling fraction yen florin section \
currency quotesingle quotedblleft guillemotleft guilsinglleft guilsinglright fi fl endash dagger daggerdbl \
periodcentered paragraph bullet quotesinglbase quotedblbase quotedblright guillemotright ellipsis \
perthousand questiondown grave acute circumflex tilde macron breve dotaccent dieresis ring cedilla \
hungarumlaut ogonek caron emdash AE ordfeminine Lslash Oslash OE ordmasculine ae dotlessi lslash oslash oe \
germandbls onesuperior logicalnot mu trademark Eth onehalf plusminus Thorn onequarter divide brokenbar \
degree thorn threequarters twosuperior registered minus eth multiply threesuperior copyright Aacute \
Acircumflex Adieresis Agrave Aring Atilde Ccedilla Eacute Ecircumflex Edieresis Egrave Iacute Icircumflex \
Idieresis Igrave Ntilde Oacute Ocircumflex Odieresis Ograve Otilde Scaron Uacute Ucircumflex Udieresis \
Ugrave Yacute Ydieresis Zcaron aacute acircumflex adieresis agrave aring atilde ccedilla eacute \
ecircumflex edieresis egrave iacute icircumflex idieresis igrave ntilde oacute ocircumflex odieresis \
ograve otilde scaron uacute ucircumflex udieresis ugrave yacute ydieresis zcaron";
/// How many names the format reserves numbers for (those above are the
/// ones for ordinary text; the rest are for expert sets).
const RESERVED_NAMES: usize = 391;

/// A list of byte strings.
#[derive(Debug, Clone, Copy, Default)]
struct Index {
    count: usize,
    offset_size: usize,
    /// Where the offsets start, and the data they point into.
    offsets: usize,
    data: usize,
    /// Where the index ends in the file.
    end: usize,
}

impl Index {
    fn parse(data: &[u8], at: usize) -> Option<Index> {
        let count = usize::from(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?]));
        if count == 0 {
            return Some(Index { end: at + 2, ..Index::default() });
        }
        let offset_size = usize::from(*data.get(at + 2)?);
        if !(1..=4).contains(&offset_size) {
            return None;
        }
        let mut index = Index { count, offset_size, offsets: at + 3, data: 0, end: 0 };
        // Offsets count from one byte before the data.
        index.data = index.offsets + (count + 1) * offset_size - 1;
        index.end = index.data + index.offset(data, count)?;
        (index.end <= data.len()).then_some(index)
    }

    fn offset(&self, data: &[u8], item: usize) -> Option<usize> {
        let at = self.offsets + item * self.offset_size;
        Some(
            data.get(at..at + self.offset_size)?
                .iter()
                .fold(0, |value, &byte| (value << 8) | usize::from(byte)),
        )
    }

    fn get<'a>(&self, data: &'a [u8], item: usize) -> Option<&'a [u8]> {
        if item >= self.count {
            return None;
        }
        data.get(self.data + self.offset(data, item)?..self.data + self.offset(data, item + 1)?)
    }
}

/// A dictionary: operators with the numbers that came before them.
fn dict(data: &[u8]) -> HashMap<u16, Vec<f64>> {
    let mut entries = HashMap::new();
    let mut operands = Vec::new();
    let mut at = 0;
    while let Some(&byte) = data.get(at) {
        at += 1;
        match byte {
            0..=21 => {
                let operator = if byte == 12 {
                    at += 1;
                    1200 + u16::from(data.get(at - 1).copied().unwrap_or(0))
                } else {
                    u16::from(byte)
                };
                entries.insert(operator, std::mem::take(&mut operands));
            }
            28 => {
                operands.push(f64::from(i16::from_be_bytes([at_or_0(data, at), at_or_0(data, at + 1)])));
                at += 2;
            }
            29 => {
                let bytes =
                    [at_or_0(data, at), at_or_0(data, at + 1), at_or_0(data, at + 2), at_or_0(data, at + 3)];
                operands.push(f64::from(i32::from_be_bytes(bytes)));
                at += 4;
            }
            // A real number, written as decimal digits in half bytes.
            30 => {
                let mut text = String::new();
                'number: while let Some(&byte) = data.get(at) {
                    at += 1;
                    for nibble in [byte >> 4, byte & 15] {
                        match nibble {
                            0..=9 => text.push(char::from(b'0' + nibble)),
                            10 => text.push('.'),
                            11 => text.push('E'),
                            12 => text.push_str("E-"),
                            14 => text.push('-'),
                            _ => break 'number,
                        }
                    }
                }
                operands.push(text.parse().unwrap_or(0.0));
            }
            32..=246 => operands.push(f64::from(byte) - 139.0),
            247..=250 => {
                operands.push((f64::from(byte) - 247.0) * 256.0 + f64::from(at_or_0(data, at)) + 108.0);
                at += 1;
            }
            251..=254 => {
                operands.push(-(f64::from(byte) - 251.0) * 256.0 - f64::from(at_or_0(data, at)) - 108.0);
                at += 1;
            }
            _ => {}
        }
    }
    entries
}

fn at_or_0(data: &[u8], at: usize) -> u8 {
    data.get(at).copied().unwrap_or(0)
}

#[derive(Debug)]
pub(crate) struct Cff {
    data: Vec<u8>,
    glyphs: Index,
    global_subroutines: Index,
    /// The subroutines of each of the font's parts (one part, unless
    /// the font is keyed by character ids).
    local_subroutines: Vec<Index>,
    /// Which part each glyph belongs to.
    parts: Vec<u8>,
    /// The name number (or character id) of each glyph.
    charset: Vec<u16>,
    names: Index,
    /// Glyphs are found by character id, not by name.
    pub cid_keyed: bool,
    /// The font's own encoding: the glyph of each code, if it has one
    /// that is not the standard.
    encoding: Option<Box<[u16; 256]>>,
    /// Units to em.
    scale: f32,
}

impl Cff {
    /// How large the font's data is.
    pub fn bytes(&self) -> usize {
        self.data.len()
    }

    pub fn parse(data: Vec<u8>) -> Option<Self> {
        let header = usize::from(*data.get(2)?);
        let font_names = Index::parse(&data, header)?;
        let top_dicts = Index::parse(&data, font_names.end)?;
        let names = Index::parse(&data, top_dicts.end)?;
        let global_subroutines = Index::parse(&data, names.end)?;
        let top = dict(top_dicts.get(&data, 0)?);
        let number = |entries: &HashMap<u16, Vec<f64>>, key: u16, index: usize| {
            entries.get(&key).and_then(|values| values.get(index)).map(|&value| value as usize)
        };
        let glyphs = Index::parse(&data, number(&top, 17, 0)?)?;
        // Subroutines hang off a "private" dictionary.
        let local = |entries: &HashMap<u16, Vec<f64>>| -> Index {
            let found = || {
                let (size, at) = (number(entries, 18, 0)?, number(entries, 18, 1)?);
                let private = dict(data.get(at..at + size)?);
                Index::parse(&data, at + number(&private, 19, 0)?)
            };
            found().unwrap_or_default()
        };
        let cid_keyed = top.contains_key(&1230);
        let mut local_subroutines = vec![local(&top)];
        let mut parts = Vec::new();
        if let Some(array) = number(&top, 1236, 0).and_then(|at| Index::parse(&data, at)) {
            local_subroutines = (0..array.count)
                .map(|part| array.get(&data, part).map(|d| local(&dict(d))).unwrap_or_default())
                .collect();
            parts = number(&top, 1237, 0)
                .and_then(|at| part_of_each(&data, at, glyphs.count))
                .unwrap_or_default();
        }
        let charset = match number(&top, 15, 0) {
            Some(at) if at > 2 => read_charset(&data, at, glyphs.count),
            _ => (0..glyphs.count.min(1 << 16)).map(|glyph| glyph as u16).collect(),
        };
        let encoding = number(&top, 16, 0).filter(|&at| at > 1).and_then(|at| read_encoding(&data, at));
        let scale = top.get(&1207).and_then(|matrix| matrix.first()).map_or(0.001, |&scale| scale as f32);
        Some(Self {
            glyphs,
            global_subroutines,
            local_subroutines,
            parts,
            charset,
            names,
            cid_keyed,
            encoding,
            scale: if scale > 0.0 { scale } else { 0.001 },
            data,
        })
    }

    pub fn glyph_count(&self) -> u32 {
        self.glyphs.count as u32
    }

    /// The character id of a glyph (fonts keyed that way).
    pub fn cid(&self, glyph: u32) -> Option<u32> {
        self.charset.get(glyph as usize).map(|&cid| u32::from(cid))
    }

    /// The name of a glyph (fonts keyed by name).
    pub fn name(&self, glyph: u32) -> Option<&str> {
        let number = usize::from(*self.charset.get(glyph as usize)?);
        if number < RESERVED_NAMES {
            return STANDARD_NAMES.split_ascii_whitespace().nth(number);
        }
        std::str::from_utf8(self.names.get(&self.data, number - RESERVED_NAMES)?).ok()
    }

    /// The glyph of a code in the font's own encoding; `None` where
    /// the font uses the standard encoding or has no glyph there.
    pub fn encoded(&self, code: u8) -> Option<u32> {
        self.encoding.as_ref().map(|table| u32::from(table[usize::from(code)])).filter(|&glyph| glyph != 0)
    }

    pub fn has_own_encoding(&self) -> bool {
        self.encoding.is_some()
    }

    /// The program of the glyph a code of the standard encoding names.
    fn standard_glyph(&self, code: u8) -> Option<&[u8]> {
        let wanted = crate::glyphs::Encoding::Standard.char(code)?;
        let glyph = (0..self.glyph_count())
            .find(|&glyph| self.name(glyph).and_then(crate::glyphs::glyph_char) == Some(wanted))?;
        self.glyphs.get(&self.data, glyph as usize)
    }

    /// The outline of a glyph, in em.
    pub fn outline(&self, glyph: u32) -> Option<Outline> {
        let program = self.glyphs.get(&self.data, glyph as usize)?;
        let part = self.parts.get(glyph as usize).map_or(0, |&part| usize::from(part));
        let mut run = Run {
            font: self,
            local: self.local_subroutines.get(part).copied().unwrap_or_default(),
            outline: Outline::default(),
            stack: Vec::with_capacity(48),
            at: (0.0, 0.0),
            origin: (0.0, 0.0),
            stems: 0,
            width_read: false,
            open: false,
            steps: 0,
        };
        run.execute(program, 0)?;
        run.close();
        Some(run.outline)
    }
}

/// Which part each glyph is in ("FDSelect").
fn part_of_each(data: &[u8], at: usize, glyphs: usize) -> Option<Vec<u8>> {
    let word = |at: usize| Some(usize::from(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?])));
    match *data.get(at)? {
        0 => data.get(at + 1..at + 1 + glyphs).map(<[u8]>::to_vec),
        3 => {
            let mut parts = vec![0u8; glyphs];
            let ranges = word(at + 1)?;
            for range in 0..ranges {
                let record = at + 3 + range * 3;
                let (first, part, next) = (word(record)?, *data.get(record + 2)?, word(record + 3)?);
                parts.get_mut(first..next.min(glyphs))?.fill(part);
            }
            Some(parts)
        }
        _ => None,
    }
}

fn read_charset(data: &[u8], at: usize, glyphs: usize) -> Vec<u16> {
    let word = |at: usize| Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?]));
    // Glyph 0 is always ".notdef".
    let mut charset = vec![0u16];
    let format = data.get(at).copied().unwrap_or(0);
    let mut at = at + 1;
    while charset.len() < glyphs {
        let Some(first) = word(at) else { break };
        let more = match format {
            0 => 0,
            1 => usize::from(data.get(at + 2).copied().unwrap_or(0)),
            _ => usize::from(word(at + 2).unwrap_or(0)),
        };
        at += [2, 3, 4][usize::from(format.min(2))];
        for step in 0..=more.min(glyphs - charset.len() - 1) {
            charset.push(first.wrapping_add(step as u16));
        }
    }
    charset.resize(glyphs, 0);
    charset
}

fn read_encoding(data: &[u8], at: usize) -> Option<Box<[u16; 256]>> {
    let mut table = Box::new([0u16; 256]);
    let count = usize::from(*data.get(at + 1)?);
    match data.get(at)? & 0x7f {
        // Codes of glyphs 1, 2, 3...
        0 => {
            for glyph in 0..count {
                table[usize::from(*data.get(at + 2 + glyph)?)] = glyph as u16 + 1;
            }
        }
        // Ranges of codes for consecutive glyphs.
        1 => {
            let mut glyph = 1u16;
            for range in 0..count {
                let (first, more) = (*data.get(at + 2 + range * 2)?, *data.get(at + 3 + range * 2)?);
                for step in 0..=u16::from(more) {
                    if let Some(entry) = table.get_mut(usize::from(first) + usize::from(step)) {
                        *entry = glyph;
                    }
                    glyph += 1;
                }
            }
        }
        _ => return None,
    }
    Some(table)
}

/// One glyph program being run.
struct Run<'a> {
    font: &'a Cff,
    local: Index,
    outline: Outline,
    stack: Vec<f32>,
    /// The pen, in the font's units.
    at: (f32, f32),
    /// Where the glyph is drawn from (moved for the accent of a
    /// composed glyph).
    origin: (f32, f32),
    /// Hints declared so far (they set how long a hint mask is).
    stems: usize,
    /// The first operator may carry the glyph's width: once only.
    width_read: bool,
    open: bool,
    steps: u32,
}

impl Run<'_> {
    fn close(&mut self) {
        if self.open {
            self.outline.close();
            self.open = false;
        }
    }

    fn scaled(&self, point: (f32, f32)) -> (f32, f32) {
        ((point.0 + self.origin.0) * self.font.scale, (point.1 + self.origin.1) * self.font.scale)
    }

    fn move_by(&mut self, dx: f32, dy: f32) {
        self.close();
        self.at = (self.at.0 + dx, self.at.1 + dy);
        let (x, y) = self.scaled(self.at);
        self.outline.move_to(x, y);
        self.open = true;
    }

    fn line_by(&mut self, dx: f32, dy: f32) {
        self.at = (self.at.0 + dx, self.at.1 + dy);
        let (x, y) = self.scaled(self.at);
        self.outline.line_to(x, y);
    }

    /// A curve by three relative moves: to the first control point,
    /// from it to the second, from that to the end.
    fn curve_by(&mut self, d1: (f32, f32), d2: (f32, f32), d3: (f32, f32)) {
        let c1 = (self.at.0 + d1.0, self.at.1 + d1.1);
        let c2 = (c1.0 + d2.0, c1.1 + d2.1);
        self.at = (c2.0 + d3.0, c2.1 + d3.1);
        self.outline.curve_to(self.scaled(c1), self.scaled(c2), self.scaled(self.at));
    }

    /// Drop a leading width from the stack, if the operator has one
    /// number more than it needs.
    fn skip_width(&mut self, has_width: bool) {
        if !self.width_read && has_width && !self.stack.is_empty() {
            self.stack.remove(0);
        }
        self.width_read = true;
    }

    /// Run a program. `Some(true)`: the glyph is finished.
    fn execute(&mut self, program: &[u8], depth: u32) -> Option<bool> {
        let mut at = 0;
        while let Some(&byte) = program.get(at) {
            at += 1;
            self.steps += 1;
            if self.steps > MAX_STEPS || self.stack.len() > 512 {
                return None;
            }
            let count = self.stack.len();
            match byte {
                // Numbers.
                28 => {
                    self.stack
                        .push(f32::from(i16::from_be_bytes([*program.get(at)?, *program.get(at + 1)?])));
                    at += 2;
                }
                32..=246 => self.stack.push(f32::from(byte) - 139.0),
                247..=250 => {
                    self.stack.push((f32::from(byte) - 247.0) * 256.0 + f32::from(*program.get(at)?) + 108.0);
                    at += 1;
                }
                251..=254 => {
                    self.stack
                        .push(-(f32::from(byte) - 251.0) * 256.0 - f32::from(*program.get(at)?) - 108.0);
                    at += 1;
                }
                255 => {
                    let bytes: [u8; 4] = program.get(at..at + 4)?.try_into().ok()?;
                    self.stack.push(i32::from_be_bytes(bytes) as f32 / 65536.0);
                    at += 4;
                }
                // Hints: counted, not used.
                1 | 3 | 18 | 23 => {
                    self.skip_width(count % 2 == 1);
                    self.stems += self.stack.len() / 2;
                    self.stack.clear();
                }
                19 | 20 => {
                    self.skip_width(count % 2 == 1);
                    self.stems += self.stack.len() / 2;
                    self.stack.clear();
                    at += self.stems.div_ceil(8);
                }
                // Moves.
                21 => {
                    self.skip_width(count > 2);
                    let (dx, dy) = (*self.stack.first()?, *self.stack.get(1)?);
                    self.move_by(dx, dy);
                    self.stack.clear();
                }
                22 | 4 => {
                    self.skip_width(count > 1);
                    let d = *self.stack.first()?;
                    if byte == 22 {
                        self.move_by(d, 0.0);
                    } else {
                        self.move_by(0.0, d);
                    }
                    self.stack.clear();
                }
                // Lines.
                5 => {
                    let stack = std::mem::take(&mut self.stack);
                    stack.as_chunks::<2>().0.iter().for_each(|d| self.line_by(d[0], d[1]));
                }
                6 | 7 => {
                    let stack = std::mem::take(&mut self.stack);
                    for (index, &d) in stack.iter().enumerate() {
                        if (index % 2 == 0) == (byte == 6) {
                            self.line_by(d, 0.0);
                        } else {
                            self.line_by(0.0, d);
                        }
                    }
                }
                // Curves.
                8 => {
                    let stack = std::mem::take(&mut self.stack);
                    stack
                        .as_chunks::<6>()
                        .0
                        .iter()
                        .for_each(|d| self.curve_by((d[0], d[1]), (d[2], d[3]), (d[4], d[5])));
                }
                24 => {
                    let stack = std::mem::take(&mut self.stack);
                    let curves = stack.len().saturating_sub(2) / 6 * 6;
                    stack[..curves]
                        .as_chunks::<6>()
                        .0
                        .iter()
                        .for_each(|d| self.curve_by((d[0], d[1]), (d[2], d[3]), (d[4], d[5])));
                    if let [dx, dy] = stack[curves..] {
                        self.line_by(dx, dy);
                    }
                }
                25 => {
                    let stack = std::mem::take(&mut self.stack);
                    let lines = stack.len().saturating_sub(6) / 2 * 2;
                    stack[..lines].as_chunks::<2>().0.iter().for_each(|d| self.line_by(d[0], d[1]));
                    if let [a, b, c, d, e, f] = stack[lines..] {
                        self.curve_by((a, b), (c, d), (e, f));
                    }
                }
                // Curves that start and end upright or level; an odd
                // first number bends the start.
                26 | 27 => {
                    let stack = std::mem::take(&mut self.stack);
                    let (mut bend, rest) =
                        if stack.len() % 4 == 1 { (stack[0], &stack[1..]) } else { (0.0, &stack[..]) };
                    for d in rest.as_chunks::<4>().0 {
                        if byte == 26 {
                            self.curve_by((bend, d[0]), (d[1], d[2]), (0.0, d[3]));
                        } else {
                            self.curve_by((d[0], bend), (d[1], d[2]), (d[3], 0.0));
                        }
                        bend = 0.0;
                    }
                }
                // Curves that start level and end upright, or the
                // other way, in turn; a last odd number bends the end.
                30 | 31 => {
                    let stack = std::mem::take(&mut self.stack);
                    let mut level = byte == 31;
                    let mut rest = &stack[..];
                    while rest.len() >= 4 {
                        let last = if rest.len() == 5 { rest[4] } else { 0.0 };
                        if level {
                            self.curve_by((rest[0], 0.0), (rest[1], rest[2]), (last, rest[3]));
                        } else {
                            self.curve_by((0.0, rest[0]), (rest[1], rest[2]), (rest[3], last));
                        }
                        level = !level;
                        rest = &rest[4..];
                    }
                }
                // Subroutines.
                10 | 29 => {
                    let index = if byte == 10 { self.local } else { self.font.global_subroutines };
                    let bias = match index.count {
                        0..=1239 => 107,
                        1240..=33899 => 1131,
                        _ => 32768,
                    };
                    let number = self.stack.pop()? as i32 + bias;
                    let routine = index.get(&self.font.data, usize::try_from(number).ok()?)?;
                    if depth >= MAX_CALLS || self.execute(routine, depth + 1)? {
                        return Some(true);
                    }
                }
                11 => return Some(false),
                14 => {
                    self.close();
                    // With four numbers left: an accented letter made
                    // of two other glyphs, named by their codes in the
                    // standard encoding, the second moved into place.
                    if let (&[.., dx, dy, base, accent], true) = (&self.stack[..], depth < MAX_CALLS) {
                        let font = self.font;
                        for (code, origin) in [(base, (0.0, 0.0)), (accent, (dx, dy))] {
                            let Some(program) = font.standard_glyph(code as u8) else { continue };
                            self.stack.clear();
                            (self.at, self.origin, self.width_read) = ((0.0, 0.0), origin, false);
                            self.execute(program, depth + 1);
                            self.close();
                        }
                    }
                    return Some(true);
                }
                12 => {
                    let operator = *program.get(at)?;
                    at += 1;
                    let stack = std::mem::take(&mut self.stack);
                    let start = self.at;
                    match (operator, &stack[..]) {
                        // "Flex": two curves that are nearly a line.
                        (34, &[d1, d2, e2, d3, d4, d5, d6]) => {
                            self.curve_by((d1, 0.0), (d2, e2), (d3, 0.0));
                            self.curve_by((d4, 0.0), (d5, -e2), (d6, 0.0));
                        }
                        (35, &[a, b, c, d, e, f, g, h, i, j, k, l, ..]) => {
                            self.curve_by((a, b), (c, d), (e, f));
                            self.curve_by((g, h), (i, j), (k, l));
                        }
                        (36, &[d1, e1, d2, e2, d3, d4, d5, e5, d6]) => {
                            self.curve_by((d1, e1), (d2, e2), (d3, 0.0));
                            self.curve_by((d4, 0.0), (d5, e5), (d6, -(e1 + e2 + e5)));
                        }
                        (37, &[d1, e1, d2, e2, d3, e3, d4, e4, d5, e5, d6]) => {
                            let (dx, dy) = (d1 + d2 + d3 + d4 + d5, e1 + e2 + e3 + e4 + e5);
                            self.curve_by((d1, e1), (d2, e2), (d3, e3));
                            // The last move is along the longer way;
                            // the other way returns to the start.
                            let end = if dx.abs() > dy.abs() {
                                (d6, start.1 - (self.at.1 + e4 + e5))
                            } else {
                                (start.0 - (self.at.0 + d4 + d5), d6)
                            };
                            self.curve_by((d4, e4), (d5, e5), end);
                        }
                        // Arithmetic and the like: not found in fonts
                        // as they are made.
                        _ => {}
                    }
                }
                _ => self.stack.clear(),
            }
        }
        Some(false)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn index(items: &[&[u8]]) -> Vec<u8> {
        let mut out = (items.len() as u16).to_be_bytes().to_vec();
        if items.is_empty() {
            return out;
        }
        out.push(1);
        let mut offset = 1u8;
        out.push(offset);
        for item in items {
            offset += item.len() as u8;
            out.push(offset);
        }
        items.iter().for_each(|item| out.extend(*item));
        out
    }

    /// A number as a dictionary writes it (always five bytes).
    fn int(value: i32) -> Vec<u8> {
        let mut out = vec![29];
        out.extend(value.to_be_bytes());
        out
    }

    fn number(value: i32) -> Vec<u8> {
        match value {
            -107..=107 => vec![(value + 139) as u8],
            108..=1131 => vec![((value - 108) / 256 + 247) as u8, ((value - 108) % 256) as u8],
            _ => {
                let mut out = vec![28];
                out.extend((value as i16).to_be_bytes());
                out
            }
        }
    }

    fn program(steps: &[(&[i32], &[u8])]) -> Vec<u8> {
        steps
            .iter()
            .flat_map(|(numbers, operator)| {
                numbers.iter().flat_map(|&n| number(n)).chain(operator.iter().copied()).collect::<Vec<u8>>()
            })
            .collect()
    }

    /// A font of three glyphs: nothing, "A" (a square of 500, drawn
    /// through a subroutine) and one named "box" (a curved shape).
    pub(crate) fn sample() -> Vec<u8> {
        let square = program(&[(&[300, 100, 50], &[21]), (&[-107], &[10]), (&[], &[14])]);
        let curved = program(&[
            (&[0, 0], &[21]),
            (&[0, 500, 500, 0, 0, -500], &[8]),
            (&[100, 100, 100, 100, -100, 100, -200], &[12, 34]),
            (&[], &[14]),
        ]);
        let side = program(&[(&[500, 500, -500], &[6]), (&[], &[11])]);
        let glyphs = index(&[&[14], &square, &curved]);
        let subroutines = index(&[&side]);
        let names = index(&[b"box"]);
        // Glyph 1 is name 34 ("A"), glyph 2 the font's first own name.
        let charset = [&[0u8][..], &34u16.to_be_bytes(), &391u16.to_be_bytes()].concat();
        // The font's own encoding: code 65 is glyph 1, code 1 glyph 2.
        let encoding = [0u8, 2, 65, 1];
        // Private dictionary: subroutines start right after it.
        let private = [int(6), vec![19]].concat();
        let head = [vec![1, 0, 4, 1], index(&[b"Test"])].concat();
        // The top dictionary has a fixed size, so places can be worked
        // out before it is written.
        let top_size = 5 * 5 + 4;
        let after = head.len() + 2 + 1 + 2 + top_size + names.len() + 2;
        let places = [after, after + charset.len(), after + charset.len() + encoding.len()];
        let private_at = places[2] + glyphs.len();
        let top = [
            int(places[0] as i32),
            vec![15],
            int(places[1] as i32),
            vec![16],
            int(places[2] as i32),
            vec![17],
            int(private.len() as i32),
            int(private_at as i32),
            vec![18],
        ]
        .concat();
        assert_eq!(top.len(), top_size);
        [
            head,
            index(&[&top]),
            names,
            index(&[]),
            charset.to_vec(),
            encoding.to_vec(),
            glyphs,
            private,
            subroutines,
        ]
        .concat()
    }

    fn area(outline: &Outline) -> f32 {
        use crate::render::raster::{rasterize, Path};
        let mut path = Path::default();
        outline.add_to(&mut path, &[100.0, 0.0, 0.0, 100.0, 0.0, 0.0]);
        rasterize(&path, 200, 200, false).map_or(0.0, |c| c.alpha.iter().map(|&a| f32::from(a) / 255.0).sum())
    }

    #[test]
    fn reads_glyphs_names_and_encoding() {
        let font = Cff::parse(sample()).unwrap();
        assert_eq!((font.glyph_count(), font.cid_keyed), (3, false));
        assert_eq!(
            (font.name(0), font.name(1), font.name(2), font.name(3)),
            (Some(".notdef"), Some("A"), Some("box"), None)
        );
        assert_eq!((font.encoded(65), font.encoded(1), font.encoded(66)), (Some(1), Some(2), None));
        assert!(font.outline(0).unwrap().is_empty());
        // The square: 50 x 50 pixels at this size (the leading 300 was
        // its width, not part of the move).
        let square = area(&font.outline(1).unwrap());
        assert!((square - 2500.0).abs() < 2.0, "{square}");
        // A quarter-round shape of radius 50 and the bump after it.
        let curved = area(&font.outline(2).unwrap());
        assert!(curved > 1500.0 && curved < 3500.0, "{curved}");
        assert!(font.outline(3).is_none() && Cff::parse(vec![1, 0, 4, 1, 0]).is_none());
    }

    #[test]
    fn standard_names_are_all_there() {
        let names: Vec<&str> = STANDARD_NAMES.split_ascii_whitespace().collect();
        assert_eq!(
            (names.len(), names[1], names[34], names[109], names[228]),
            (229, "space", "A", "fi", "zcaron")
        );
    }

    #[test]
    fn dictionaries_hold_numbers_of_every_form() {
        // 100, 1000, -1000, a 16-bit and a 32-bit number, 0.25 as a
        // real, then operator 12 7.
        let data = [239, 250, 124, 254, 124, 28, 0x12, 0x34, 29, 0, 1, 0, 0, 30, 0x0a, 0x25, 0xff, 12, 7];
        assert_eq!(dict(&data)[&1207], [100.0, 1000.0, -1000.0, 4660.0, 65536.0, 0.25]);
    }
}
