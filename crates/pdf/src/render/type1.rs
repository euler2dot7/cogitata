//! Type 1 fonts: PostScript's own font format.
//!
//! The file is a PostScript program in two parts: a readable one (the
//! font's name, its encoding), and one scrambled with a simple cipher
//! that holds the glyphs - each again scrambled - as small programs
//! for a stack machine, much like those of CFF fonts, which came from
//! them. Nothing is run as PostScript here: the few things needed are
//! found by their names.

use std::collections::HashMap;

use crate::glyphs::{glyph_char, Encoding};

use super::outline::Outline;

const MAX_CALLS: u32 = 12;
const MAX_STEPS: u32 = 100_000;

/// Undo the cipher: each byte is mixed with a running key.
fn unscramble(data: &[u8], key: u16, skip: usize) -> Vec<u8> {
    let mut key = key;
    let plain = data.iter().map(|&byte| {
        let plain = byte ^ (key >> 8) as u8;
        key = (u16::from(byte).wrapping_add(key)).wrapping_mul(52845).wrapping_add(22719);
        plain
    });
    plain.skip(skip).collect()
}

/// Reads the scrambled part word by word, and counted runs of bytes.
struct Words<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Words<'a> {
    fn next(&mut self) -> Option<&'a [u8]> {
        let space = |byte: &u8| byte.is_ascii_whitespace() || *byte == 0;
        while self.data.get(self.at).is_some_and(space) {
            self.at += 1;
        }
        let start = self.at;
        // A name starts a new word even without a space before it.
        while self.data.get(self.at).is_some_and(|byte| !space(byte) && (self.at == start || *byte != b'/')) {
            self.at += 1;
        }
        (self.at > start).then(|| &self.data[start..self.at])
    }

    fn number(&mut self) -> Option<usize> {
        std::str::from_utf8(self.next()?).ok()?.parse().ok()
    }

    /// After a length and the word that announces them ("RD", "-|"):
    /// one space and that many bytes.
    fn bytes(&mut self, length: usize) -> Option<&'a [u8]> {
        self.next()?;
        let bytes = self.data.get(self.at + 1..self.at + 1 + length)?;
        self.at += 1 + length;
        Some(bytes)
    }
}

fn find(data: &[u8], word: &[u8]) -> Option<usize> {
    data.windows(word.len()).position(|window| window == word)
}

#[derive(Debug)]
pub(crate) struct Type1 {
    subroutines: Vec<Vec<u8>>,
    /// Glyph programs, in the file's order, and their names.
    glyphs: Vec<(Box<str>, Vec<u8>)>,
    by_name: HashMap<Box<str>, u32>,
    /// By the character a glyph's name stands for.
    by_char: HashMap<char, u32>,
    /// The font's own encoding where it is not the standard one: the
    /// glyph name of each code.
    encoding: Option<HashMap<u8, Box<str>>>,
    /// Units to em.
    scale: f32,
}

impl Type1 {
    /// How large the font's programs are.
    pub fn bytes(&self) -> usize {
        let programs = |programs: &mut dyn Iterator<Item = &Vec<u8>>| programs.map(Vec::len).sum::<usize>();
        programs(&mut self.subroutines.iter()) + programs(&mut self.glyphs.iter().map(|(_, program)| program))
    }

    /// Read a font file. `clear_length`: how long the readable part is,
    /// if the PDF says.
    pub fn parse(data: &[u8], clear_length: Option<usize>) -> Option<Self> {
        // The scrambled part follows the word "eexec".
        let marker = find(data, b"eexec")?;
        let start = match clear_length.filter(|&length| length > marker && length < data.len()) {
            Some(length) => length,
            None => {
                let mut at = marker + 5;
                while data.get(at).is_some_and(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n')) {
                    at += 1;
                }
                at
            }
        };
        let scrambled = data.get(start..)?;
        // It may be written as hexadecimal digits.
        let private = if scrambled.len() >= 4 && scrambled[..4].iter().all(u8::is_ascii_hexdigit) {
            let digits: Vec<u8> = scrambled.iter().filter(|b| b.is_ascii_hexdigit()).copied().collect();
            let value = |digit: u8| (digit as char).to_digit(16).unwrap_or(0) as u8;
            let bytes: Vec<u8> =
                digits.as_chunks::<2>().0.iter().map(|pair| value(pair[0]) << 4 | value(pair[1])).collect();
            unscramble(&bytes, 55665, 4)
        } else {
            unscramble(scrambled, 55665, 4)
        };
        let clear = &data[..marker];

        // How many random bytes start each scrambled program.
        let padding = find(&private, b"/lenIV")
            .and_then(|at| Words { data: &private, at: at + 6 }.number())
            .unwrap_or(4);
        let program = |bytes: &[u8]| unscramble(bytes, 4330, padding);

        let mut subroutines: Vec<Vec<u8>> = Vec::new();
        let glyphs_at = find(&private, b"/CharStrings")?;
        if let Some(at) = find(&private[..glyphs_at], b"/Subrs") {
            let mut words = Words { data: &private[..glyphs_at], at: at + 6 };
            let count = words.number().unwrap_or(0).min(65_536);
            subroutines.resize(count, Vec::new());
            // "dup 5 23 RD <23 bytes> NP"
            while let Some(word) = words.next() {
                if word != b"dup" {
                    continue;
                }
                let (Some(index), Some(length)) = (words.number(), words.number()) else { break };
                let Some(bytes) = words.bytes(length) else { break };
                if let Some(slot) = subroutines.get_mut(index) {
                    *slot = program(bytes);
                }
            }
        }
        // "/name 45 RD <45 bytes> ND", until "end".
        let mut glyphs: Vec<(Box<str>, Vec<u8>)> = Vec::new();
        let mut words = Words { data: &private, at: glyphs_at + 12 };
        while let Some(word) = words.next() {
            match word {
                b"end" if !glyphs.is_empty() => break,
                [b'/', name @ ..] => {
                    let Some(length) = words.number() else { continue };
                    let Some(bytes) = words.bytes(length) else { break };
                    glyphs.push((String::from_utf8_lossy(name).into(), program(bytes)));
                }
                _ => {}
            }
        }
        if glyphs.is_empty() {
            return None;
        }
        let by_name: HashMap<Box<str>, u32> =
            glyphs.iter().enumerate().map(|(index, (name, _))| (name.clone(), index as u32)).collect();
        let mut by_char = HashMap::new();
        for (index, (name, _)) in glyphs.iter().enumerate() {
            if let Some(ch) = glyph_char(name) {
                by_char.entry(ch).or_insert(index as u32);
            }
        }
        Some(Self {
            subroutines,
            glyphs,
            by_name,
            by_char,
            encoding: own_encoding(clear),
            scale: font_scale(clear),
        })
    }

    pub fn glyph_named(&self, name: &str) -> Option<u32> {
        self.by_name.get(name).copied()
    }

    pub fn glyph_of_char(&self, ch: char) -> Option<u32> {
        self.by_char.get(&ch).copied()
    }

    /// The glyph of a code in the font's own encoding.
    pub fn encoded(&self, code: u8) -> Option<u32> {
        match &self.encoding {
            Some(names) => self.glyph_named(names.get(&code)?),
            None => self.glyph_of_char(Encoding::Standard.char(code)?),
        }
    }

    /// The outline of a glyph, in em.
    pub fn outline(&self, glyph: u32) -> Option<Outline> {
        let mut run = Run {
            font: self,
            outline: Outline::default(),
            stack: Vec::with_capacity(24),
            results: Vec::new(),
            at: (0.0, 0.0),
            origin: (0.0, 0.0),
            side: 0.0,
            flex: None,
            open: false,
            steps: 0,
        };
        run.execute(&self.glyphs.get(glyph as usize)?.1, 0)?;
        run.close();
        Some(run.outline)
    }
}

/// "/FontMatrix [0.001 0 0 0.001 0 0]": the first number.
fn font_scale(clear: &[u8]) -> f32 {
    let found = find(clear, b"/FontMatrix").and_then(|at| {
        let rest = &clear[at + 11..];
        let open = rest.iter().position(|&b| b == b'[' || b == b'{')?;
        let text = std::str::from_utf8(rest.get(open + 1..(open + 40).min(rest.len()))?).ok()?;
        text.split_whitespace().next()?.parse::<f32>().ok()
    });
    found.filter(|scale| *scale > 0.0).unwrap_or(0.001)
}

/// The encoding as the font program sets it up: "dup 65 /A put" for
/// each code. `None` if it names the standard encoding.
fn own_encoding(clear: &[u8]) -> Option<HashMap<u8, Box<str>>> {
    let at = find(clear, b"/Encoding")?;
    let mut words = Words { data: clear, at: at + 9 };
    if words.next()? == b"StandardEncoding" {
        return None;
    }
    let mut names = HashMap::new();
    let mut recent: [&[u8]; 3] = [b""; 3];
    while let Some(word) = words.next() {
        if word == b"put" && recent[0] == b"dup" {
            let code = std::str::from_utf8(recent[1]).ok().and_then(|code| code.parse::<u8>().ok());
            if let (Some(code), [b'/', name @ ..]) = (code, recent[2]) {
                names.insert(code, String::from_utf8_lossy(name).into());
            }
        } else if word == b"def" && !names.is_empty() || word == b"currentdict" {
            break;
        }
        recent = [recent[1], recent[2], word];
    }
    Some(names)
}

/// One glyph program being run.
struct Run<'a> {
    font: &'a Type1,
    outline: Outline,
    stack: Vec<f32>,
    /// What PostScript procedures called from the program left behind.
    results: Vec<f32>,
    at: (f32, f32),
    /// Where the glyph is drawn from (moved for the accent of a
    /// composed glyph).
    origin: (f32, f32),
    /// The glyph's left side bearing.
    side: f32,
    /// Points collected for a "flex" (two curves that are nearly a
    /// straight line), while one is being described.
    flex: Option<Vec<(f32, f32)>>,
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
        self.at = (self.at.0 + dx, self.at.1 + dy);
        // Within a flex, moves only mark points.
        if self.flex.is_some() {
            return;
        }
        self.close();
        let (x, y) = self.scaled(self.at);
        self.outline.move_to(x, y);
        self.open = true;
    }

    fn line_by(&mut self, dx: f32, dy: f32) {
        self.at = (self.at.0 + dx, self.at.1 + dy);
        let (x, y) = self.scaled(self.at);
        self.outline.line_to(x, y);
    }

    fn curve_by(&mut self, d1: (f32, f32), d2: (f32, f32), d3: (f32, f32)) {
        let c1 = (self.at.0 + d1.0, self.at.1 + d1.1);
        let c2 = (c1.0 + d2.0, c1.1 + d2.1);
        self.at = (c2.0 + d3.0, c2.1 + d3.1);
        self.outline.curve_to(self.scaled(c1), self.scaled(c2), self.scaled(self.at));
    }

    /// Run a program. `Some(true)`: the glyph is finished.
    fn execute(&mut self, program: &[u8], depth: u32) -> Option<bool> {
        let mut at = 0;
        while let Some(&byte) = program.get(at) {
            at += 1;
            self.steps += 1;
            if self.steps > MAX_STEPS || self.stack.len() > 256 {
                return None;
            }
            let arg = |stack: &[f32], index: usize| stack.get(index).copied().unwrap_or(0.0);
            match byte {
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
                    self.stack.push(i32::from_be_bytes(bytes) as f32);
                    at += 4;
                }
                // Side bearing and width: the pen starts at the bearing.
                13 => {
                    self.side = arg(&self.stack, 0);
                    self.at = (self.side, 0.0);
                    self.stack.clear();
                }
                9 => {
                    self.close();
                    self.stack.clear();
                }
                21 | 22 | 4 => {
                    let (dx, dy) = match byte {
                        21 => (arg(&self.stack, 0), arg(&self.stack, 1)),
                        22 => (arg(&self.stack, 0), 0.0),
                        _ => (0.0, arg(&self.stack, 0)),
                    };
                    self.move_by(dx, dy);
                    self.stack.clear();
                }
                5..=7 => {
                    let (dx, dy) = match byte {
                        5 => (arg(&self.stack, 0), arg(&self.stack, 1)),
                        6 => (arg(&self.stack, 0), 0.0),
                        _ => (0.0, arg(&self.stack, 0)),
                    };
                    self.line_by(dx, dy);
                    self.stack.clear();
                }
                8 | 30 | 31 => {
                    let s = std::mem::take(&mut self.stack);
                    match byte {
                        8 => self.curve_by(
                            (arg(&s, 0), arg(&s, 1)),
                            (arg(&s, 2), arg(&s, 3)),
                            (arg(&s, 4), arg(&s, 5)),
                        ),
                        30 => self.curve_by((0.0, arg(&s, 0)), (arg(&s, 1), arg(&s, 2)), (arg(&s, 3), 0.0)),
                        _ => self.curve_by((arg(&s, 0), 0.0), (arg(&s, 1), arg(&s, 2)), (0.0, arg(&s, 3))),
                    }
                }
                10 => {
                    let number = self.stack.pop()? as usize;
                    let routine = self.font.subroutines.get(number)?;
                    if depth >= MAX_CALLS || self.execute(routine, depth + 1)? {
                        return Some(true);
                    }
                }
                11 => return Some(false),
                14 => {
                    self.close();
                    return Some(true);
                }
                12 => {
                    let operator = *program.get(at)?;
                    at += 1;
                    match operator {
                        // An accented letter: a base glyph and an
                        // accent, by their codes in the standard
                        // encoding, the accent moved into place.
                        6 => {
                            let s = std::mem::take(&mut self.stack);
                            let (bearing, dx, dy) = (arg(&s, 0), arg(&s, 1), arg(&s, 2));
                            let side = self.side;
                            for (code, origin) in
                                [(arg(&s, 3), (0.0, 0.0)), (arg(&s, 4), (dx - bearing + side, dy))]
                            {
                                let part = Encoding::Standard
                                    .char(code as u8)
                                    .and_then(|ch| self.font.glyph_of_char(ch));
                                if let (Some(part), true) = (part, depth < MAX_CALLS) {
                                    self.close();
                                    self.origin = origin;
                                    let program = &self.font.glyphs[part as usize].1;
                                    self.execute(program, depth + 1);
                                }
                            }
                            self.close();
                            return Some(true);
                        }
                        7 => {
                            self.side = arg(&self.stack, 0);
                            self.at = (self.side, arg(&self.stack, 1));
                            self.stack.clear();
                        }
                        12 => {
                            let (b, a) = (self.stack.pop()?, self.stack.pop()?);
                            self.stack.push(if b != 0.0 { a / b } else { 0.0 });
                        }
                        // A call out to PostScript; the ones fonts use
                        // are known by number.
                        16 => {
                            let (routine, count) =
                                (self.stack.pop()? as i32, self.stack.pop()?.max(0.0) as usize);
                            let from = self.stack.len().saturating_sub(count);
                            let arguments = self.stack.split_off(from);
                            match routine {
                                1 => self.flex = Some(Vec::with_capacity(7)),
                                2 => {
                                    let at = self.at;
                                    if let Some(points) = &mut self.flex {
                                        points.push(at);
                                    }
                                }
                                0 => {
                                    // The first point only steers; the
                                    // other six are two curves.
                                    if let Some(points) = self.flex.take().filter(|points| points.len() >= 7)
                                    {
                                        let p: Vec<(f32, f32)> =
                                            points.iter().map(|&point| self.scaled(point)).collect();
                                        self.outline.curve_to(p[1], p[2], p[3]);
                                        self.outline.curve_to(p[4], p[5], p[6]);
                                        self.at = points[6];
                                    }
                                    self.results = vec![self.at.1, self.at.0];
                                }
                                // Changing hints: hands back the
                                // subroutine that does it.
                                3 => self.results = vec![3.0],
                                _ => self.results = arguments.into_iter().rev().collect(),
                            }
                        }
                        17 => {
                            let value = self.results.pop().unwrap_or(0.0);
                            self.stack.push(value);
                        }
                        33 => {
                            self.at = (arg(&self.stack, 0), arg(&self.stack, 1));
                            self.stack.clear();
                        }
                        _ => self.stack.clear(),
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

    /// Scramble, the way font files are written.
    fn scramble(data: &[u8], key: u16, padding: usize) -> Vec<u8> {
        let mut key = key;
        let padded = std::iter::repeat_n(&b'x', padding).chain(data);
        padded
            .map(|&plain| {
                let byte = plain ^ (key >> 8) as u8;
                key = (u16::from(byte).wrapping_add(key)).wrapping_mul(52845).wrapping_add(22719);
                byte
            })
            .collect()
    }

    fn number(value: i32) -> Vec<u8> {
        match value {
            -107..=107 => vec![(value + 139) as u8],
            108..=1131 => vec![((value - 108) / 256 + 247) as u8, ((value - 108) % 256) as u8],
            -1131..=-108 => vec![((-value - 108) / 256 + 251) as u8, ((-value - 108) % 256) as u8],
            _ => [vec![255], value.to_be_bytes().to_vec()].concat(),
        }
    }

    fn program(steps: &[(&[i32], &[u8])]) -> Vec<u8> {
        let plain: Vec<u8> = steps
            .iter()
            .flat_map(|(numbers, operator)| {
                numbers.iter().flat_map(|&n| number(n)).chain(operator.iter().copied()).collect::<Vec<u8>>()
            })
            .collect();
        scramble(&plain, 4330, 4)
    }

    /// A font with "A" (a square of 500 at a bearing of 50, one side
    /// drawn by a subroutine), "acute" (a small square) and "Aacute"
    /// (the two together).
    pub(crate) fn sample(hex: bool) -> Vec<u8> {
        let side = program(&[(&[500], &[7]), (&[], &[11])]);
        let a = program(&[
            (&[50, 600], &[13]),
            (&[0], &[22]),
            (&[0], &[10]),
            (&[500], &[6]),
            (&[-500], &[7]),
            (&[], &[9]),
            (&[], &[14]),
        ]);
        let acute = program(&[
            (&[100, 300], &[13]),
            (&[600], &[4]),
            (&[100], &[6]),
            (&[100], &[7]),
            (&[-100], &[6]),
            (&[], &[9, 14]),
        ]);
        // seac: accent bearing 100, moved by (150, 0); "A" is code 65,
        // "acute" code 194 of the standard encoding.
        let aacute = program(&[(&[50, 600], &[13]), (&[100, 150, 0, 65, 194], &[12, 6])]);
        let mut private = b"dup /Private 8 dict dup begin /lenIV 4 def /Subrs 1 array\ndup 0 ".to_vec();
        private.extend(format!("{} RD ", side.len()).bytes());
        private.extend(&side);
        private.extend(b" NP\nND\n2 index /CharStrings 3 dict dup begin\n");
        for (name, glyph) in [("A", &a), ("acute", &acute), ("Aacute", &aacute)] {
            private.extend(format!("/{name} {} RD ", glyph.len()).bytes());
            private.extend(glyph);
            private.extend(b" ND\n");
        }
        private.extend(b"end\nend\n");
        let scrambled = scramble(&private, 55665, 4);
        let mut font = b"%!PS-AdobeFont-1.0: Test\n/FontMatrix [0.001 0 0 0.001 0 0] readonly def\n\
            /Encoding 256 array\n0 1 255 {1 index exch /.notdef put} for\ndup 1 /A put\ndup 2 /Aacute put\n\
            readonly def\ncurrentfile eexec\n"
            .to_vec();
        if hex {
            font.extend(scrambled.iter().flat_map(|byte| format!("{byte:02x}").into_bytes()));
        } else {
            font.extend(scrambled);
        }
        font
    }

    fn area(outline: &Outline) -> f32 {
        use crate::render::raster::{rasterize, Path};
        let mut path = Path::default();
        outline.add_to(&mut path, &[100.0, 0.0, 0.0, 100.0, 0.0, 0.0]);
        rasterize(&path, 200, 200, false).map_or(0.0, |c| c.alpha.iter().map(|&a| f32::from(a) / 255.0).sum())
    }

    #[test]
    fn reads_glyphs_subroutines_and_encoding() {
        for hex in [false, true] {
            let font = Type1::parse(&sample(hex), None).unwrap();
            assert_eq!(
                (font.glyph_named("A"), font.glyph_named("acute"), font.glyph_named("B")),
                (Some(0), Some(1), None)
            );
            assert_eq!(
                (font.glyph_of_char('Á'), font.encoded(1), font.encoded(2), font.encoded(65)),
                (Some(2), Some(0), Some(2), None)
            );
            let square = area(&font.outline(0).unwrap());
            assert!((square - 2500.0).abs() < 2.0, "{square}");
            // The accented letter: the square and, above it, the accent.
            let accented = area(&font.outline(2).unwrap());
            assert!((accented - 2600.0).abs() < 2.0, "{accented}");
            assert!(font.outline(3).is_none());
        }
        assert!(Type1::parse(b"no font here", None).is_none());
    }

    #[test]
    fn flex_becomes_two_curves() {
        // A flex across the top of a shape: seven marked points, then
        // the end handed back for "setcurrentpoint".
        let mut steps: Vec<(&[i32], &[u8])> = Vec::new();
        steps.push((&[0, 500], &[13]));
        steps.push((&[0, 0], &[21]));
        steps.push((&[0, 1], &[12, 16]));
        for step in [[250, 0], [-150, 20], [50, 0], [100, 0], [100, 0], [50, 0], [100, -20]] {
            let numbers: &'static [i32] = Vec::leak(step.to_vec());
            steps.push((numbers, &[21]));
            steps.push((&[0, 2], &[12, 16]));
        }
        steps.push((&[50, 500, 0, 3, 0], &[12, 16]));
        steps.push((&[], &[12, 17, 12, 17, 12, 33]));
        steps.push((&[-300], &[7]));
        steps.push((&[], &[9, 14]));
        let glyph = program(&steps);
        let mut private = b"/CharStrings 1 dict dup begin\n/A ".to_vec();
        private.extend(format!("{} -| ", glyph.len()).bytes());
        private.extend(&glyph);
        private.extend(b" |-\nend\n");
        let mut font = b"/Encoding StandardEncoding def\ncurrentfile eexec\n".to_vec();
        font.extend(scramble(&private, 55665, 4));
        let font = Type1::parse(&font, None).unwrap();
        assert_eq!(font.encoded(65), Some(0), "the standard encoding");
        // Roughly a triangle from (0,0) over (500,0) down to (500,-300).
        let outline = font.outline(0).unwrap();
        let mut path = crate::render::raster::Path::default();
        outline.add_to(&mut path, &[100.0, 0.0, 0.0, -100.0, 0.0, 10.0]);
        let covered = crate::render::raster::rasterize(&path, 100, 100, false).unwrap();
        let area: f32 = covered.alpha.iter().map(|&a| f32::from(a) / 255.0).sum();
        assert!((600.0..900.0).contains(&area), "{area}");
    }
}
