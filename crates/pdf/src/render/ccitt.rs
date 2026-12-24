//! Fax encoding (CCITT Group 3 and Group 4): how scanned black-and-white
//! pages are stored.
//!
//! A line is a row of runs, white and black in turn. Group 3 writes the
//! length of each run with a fixed code; Group 4 writes each line as its
//! differences from the line above, which for print - where every line
//! of pixels is much like the one before - takes very little.

use std::sync::OnceLock;

/// How the data is laid out; from the stream's parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Params {
    /// Below 0: Group 4. 0: Group 3, each line on its own. Above 0:
    /// Group 3, lines of both kinds.
    pub k: i64,
    pub columns: usize,
    /// How many pixels of each line are wanted, from its start: a
    /// picture can be narrower than the lines it is stored in, and only
    /// what it shows takes memory.
    pub width: usize,
    /// How many lines there are, if the stream says.
    pub rows: usize,
    /// Each line starts at a whole byte.
    pub byte_align: bool,
    /// A set bit in the result is black (otherwise white).
    pub black_is_1: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self { k: 0, columns: 1728, width: 1728, rows: 0, byte_align: false, black_is_1: false }
    }
}

/// Run lengths by code: (code as written, run length), white then black.
const WHITE: &[(&str, u16)] = &[
    ("00110101", 0),
    ("000111", 1),
    ("0111", 2),
    ("1000", 3),
    ("1011", 4),
    ("1100", 5),
    ("1110", 6),
    ("1111", 7),
    ("10011", 8),
    ("10100", 9),
    ("00111", 10),
    ("01000", 11),
    ("001000", 12),
    ("000011", 13),
    ("110100", 14),
    ("110101", 15),
    ("101010", 16),
    ("101011", 17),
    ("0100111", 18),
    ("0001100", 19),
    ("0001000", 20),
    ("0010111", 21),
    ("0000011", 22),
    ("0000100", 23),
    ("0101000", 24),
    ("0101011", 25),
    ("0010011", 26),
    ("0100100", 27),
    ("0011000", 28),
    ("00000010", 29),
    ("00000011", 30),
    ("00011010", 31),
    ("00011011", 32),
    ("00010010", 33),
    ("00010011", 34),
    ("00010100", 35),
    ("00010101", 36),
    ("00010110", 37),
    ("00010111", 38),
    ("00101000", 39),
    ("00101001", 40),
    ("00101010", 41),
    ("00101011", 42),
    ("00101100", 43),
    ("00101101", 44),
    ("00000100", 45),
    ("00000101", 46),
    ("00001010", 47),
    ("00001011", 48),
    ("01010010", 49),
    ("01010011", 50),
    ("01010100", 51),
    ("01010101", 52),
    ("00100100", 53),
    ("00100101", 54),
    ("01011000", 55),
    ("01011001", 56),
    ("01011010", 57),
    ("01011011", 58),
    ("01001010", 59),
    ("01001011", 60),
    ("00110010", 61),
    ("00110011", 62),
    ("00110100", 63),
    ("11011", 64),
    ("10010", 128),
    ("010111", 192),
    ("0110111", 256),
    ("00110110", 320),
    ("00110111", 384),
    ("01100100", 448),
    ("01100101", 512),
    ("01101000", 576),
    ("01100111", 640),
    ("011001100", 704),
    ("011001101", 768),
    ("011010010", 832),
    ("011010011", 896),
    ("011010100", 960),
    ("011010101", 1024),
    ("011010110", 1088),
    ("011010111", 1152),
    ("011011000", 1216),
    ("011011001", 1280),
    ("011011010", 1344),
    ("011011011", 1408),
    ("010011000", 1472),
    ("010011001", 1536),
    ("010011010", 1600),
    ("011000", 1664),
    ("010011011", 1728),
];
const BLACK: &[(&str, u16)] = &[
    ("0000110111", 0),
    ("010", 1),
    ("11", 2),
    ("10", 3),
    ("011", 4),
    ("0011", 5),
    ("0010", 6),
    ("00011", 7),
    ("000101", 8),
    ("000100", 9),
    ("0000100", 10),
    ("0000101", 11),
    ("0000111", 12),
    ("00000100", 13),
    ("00000111", 14),
    ("000011000", 15),
    ("0000010111", 16),
    ("0000011000", 17),
    ("0000001000", 18),
    ("00001100111", 19),
    ("00001101000", 20),
    ("00001101100", 21),
    ("00000110111", 22),
    ("00000101000", 23),
    ("00000010111", 24),
    ("00000011000", 25),
    ("000011001010", 26),
    ("000011001011", 27),
    ("000011001100", 28),
    ("000011001101", 29),
    ("000001101000", 30),
    ("000001101001", 31),
    ("000001101010", 32),
    ("000001101011", 33),
    ("000011010010", 34),
    ("000011010011", 35),
    ("000011010100", 36),
    ("000011010101", 37),
    ("000011010110", 38),
    ("000011010111", 39),
    ("000001101100", 40),
    ("000001101101", 41),
    ("000011011010", 42),
    ("000011011011", 43),
    ("000001010100", 44),
    ("000001010101", 45),
    ("000001010110", 46),
    ("000001010111", 47),
    ("000001100100", 48),
    ("000001100101", 49),
    ("000001010010", 50),
    ("000001010011", 51),
    ("000000100100", 52),
    ("000000110111", 53),
    ("000000111000", 54),
    ("000000100111", 55),
    ("000000101000", 56),
    ("000001011000", 57),
    ("000001011001", 58),
    ("000000101011", 59),
    ("000000101100", 60),
    ("000001011010", 61),
    ("000001100110", 62),
    ("000001100111", 63),
    ("0000001111", 64),
    ("000011001000", 128),
    ("000011001001", 192),
    ("000001011011", 256),
    ("000000110011", 320),
    ("000000110100", 384),
    ("000000110101", 448),
    ("0000001101100", 512),
    ("0000001101101", 576),
    ("0000001001010", 640),
    ("0000001001011", 704),
    ("0000001001100", 768),
    ("0000001001101", 832),
    ("0000001110010", 896),
    ("0000001110011", 960),
    ("0000001110100", 1024),
    ("0000001110101", 1088),
    ("0000001110110", 1152),
    ("0000001110111", 1216),
    ("0000001010010", 1280),
    ("0000001010011", 1344),
    ("0000001010100", 1408),
    ("0000001010101", 1472),
    ("0000001011010", 1536),
    ("0000001011011", 1600),
    ("0000001100100", 1664),
    ("0000001100101", 1728),
];
/// Long runs, the same codes for both colours.
const LONG: &[(&str, u16)] = &[
    ("00000001000", 1792),
    ("00000001100", 1856),
    ("00000001101", 1920),
    ("000000010010", 1984),
    ("000000010011", 2048),
    ("000000010100", 2112),
    ("000000010101", 2176),
    ("000000010110", 2240),
    ("000000010111", 2304),
    ("000000011100", 2368),
    ("000000011101", 2432),
    ("000000011110", 2496),
    ("000000011111", 2560),
];

/// The longest code, in bits.
const MAX_CODE: usize = 13;

/// For every possible next 13 bits: the run length of the code they
/// start with and the code's length (0: no code).
struct Table(Vec<(u16, u8)>);

impl Table {
    fn build(codes: &[&[(&str, u16)]]) -> Self {
        let mut table = vec![(0u16, 0u8); 1 << MAX_CODE];
        for &(code, run) in codes.iter().copied().flatten() {
            let bits = code.len();
            let value = usize::from_str_radix(code, 2).unwrap_or(0) << (MAX_CODE - bits);
            for entry in &mut table[value..value + (1 << (MAX_CODE - bits))] {
                *entry = (run, bits as u8);
            }
        }
        Self(table)
    }
}

fn tables() -> &'static [Table; 2] {
    static TABLES: OnceLock<[Table; 2]> = OnceLock::new();
    TABLES.get_or_init(|| [Table::build(&[WHITE, LONG]), Table::build(&[BLACK, LONG])])
}

struct Bits<'a> {
    data: &'a [u8],
    /// The next bit to read, counted from the start.
    at: usize,
}

impl Bits<'_> {
    /// The next `count` bits (at most 16) without moving on; zeros past
    /// the end.
    fn peek(&self, count: usize) -> usize {
        let byte = self.at / 8;
        let mut window = 0usize;
        for offset in 0..4 {
            window = (window << 8) | usize::from(self.data.get(byte + offset).copied().unwrap_or(0));
        }
        (window >> (32 - count - self.at % 8)) & ((1 << count) - 1)
    }

    fn ended(&self) -> bool {
        self.at >= self.data.len() * 8
    }

    /// A run of one colour: codes for long stretches add up until one
    /// for less than 64 ends it. `None` if the bits are no code.
    fn run(&mut self, black: bool) -> Option<usize> {
        let table = &tables()[usize::from(black)];
        let mut total = 0usize;
        loop {
            let (run, bits) = table.0[self.peek(MAX_CODE)];
            if bits == 0 {
                return None;
            }
            self.at += usize::from(bits);
            total += usize::from(run);
            if run < 64 {
                return Some(total);
            }
        }
    }

    /// Skip an end-of-line mark (zeros, then a one, twelve bits or more)
    /// if one is next.
    fn skip_end_of_line(&mut self) -> bool {
        let mut zeros = 0;
        while zeros < 64 && !self.ended() && self.peek_from(zeros) == 0 {
            zeros += 1;
        }
        if zeros >= 11 && !self.ended() {
            self.at += zeros + 1;
            return true;
        }
        false
    }

    fn peek_from(&self, offset: usize) -> usize {
        let at = self.at + offset;
        usize::from(self.data.get(at / 8).copied().unwrap_or(0) >> (7 - at % 8)) & 1
    }
}

/// How a line of Group 4 goes on from where it is.
enum Mode {
    /// The run above has no counterpart here: go past it.
    Pass,
    /// Two runs, written out.
    Horizontal,
    /// The colour changes this far from where it does above.
    Vertical(i32),
}

fn mode(bits: &mut Bits<'_>) -> Option<Mode> {
    let (mode, length) = match bits.peek(7) {
        v if v >> 6 == 1 => (Mode::Vertical(0), 1),
        v if v >> 4 == 0b011 => (Mode::Vertical(1), 3),
        v if v >> 4 == 0b010 => (Mode::Vertical(-1), 3),
        v if v >> 4 == 0b001 => (Mode::Horizontal, 3),
        v if v >> 3 == 0b0001 => (Mode::Pass, 4),
        v if v >> 1 == 0b000011 => (Mode::Vertical(2), 6),
        v if v >> 1 == 0b000010 => (Mode::Vertical(-2), 6),
        0b0000011 => (Mode::Vertical(3), 7),
        0b0000010 => (Mode::Vertical(-3), 7),
        _ => return None,
    };
    bits.at += length;
    Some(mode)
}

/// Decode fax data into rows of pixels, one bit each: as many of a line
/// as there are and are wanted, every row padded to whole bytes. Damaged data gives the rows up to the damage.
pub(crate) fn decode(data: &[u8], params: &Params) -> Vec<u8> {
    let columns = params.columns.clamp(1, 1 << 16);
    let width = columns.min(params.width);
    let row_bytes = width.div_ceil(8);
    let mut bits = Bits { data, at: 0 };
    let mut out = Vec::with_capacity(row_bytes * params.rows.min(1 << 16));
    // Where the colour changes in the line above and in this one; a
    // line starts white. The line above the first is all white.
    let mut above: Vec<usize> = Vec::new();
    let mut line: Vec<usize> = Vec::new();
    let mut rows = 0;
    while (params.rows == 0 || rows < params.rows) && !bits.ended() {
        if params.byte_align {
            bits.at = bits.at.div_ceil(8) * 8;
        }
        line.clear();
        let ended = bits.skip_end_of_line();
        let two_dimensional = match params.k {
            k if k < 0 => {
                // Two end-of-line marks end a Group 4 picture.
                if ended {
                    break;
                }
                true
            }
            0 => false,
            // After each mark, a bit says which kind of line follows.
            _ => {
                let tag = bits.peek(1);
                bits.at += 1;
                tag == 0
            }
        };
        let complete = if two_dimensional {
            line_by_differences(&mut bits, &above, &mut line, columns)
        } else {
            line_of_runs(&mut bits, &mut line, columns)
        };
        if !complete && line.is_empty() {
            break;
        }
        write_row(&mut out, &line, width, params.black_is_1);
        rows += 1;
        std::mem::swap(&mut above, &mut line);
        if !complete {
            break;
        }
    }
    out
}

/// A line written as runs, white first. `false` if the data went wrong.
fn line_of_runs(bits: &mut Bits<'_>, line: &mut Vec<usize>, columns: usize) -> bool {
    let (mut at, mut black) = (0, false);
    while at < columns {
        let Some(run) = bits.run(black) else {
            return false;
        };
        at = (at + run).min(columns);
        line.push(at);
        black = !black;
    }
    true
}

/// A line written by reference to the one above.
fn line_by_differences(bits: &mut Bits<'_>, above: &[usize], line: &mut Vec<usize>, columns: usize) -> bool {
    // Where this line has got to (-1: before its start) and its colour.
    let (mut at, mut black) = (-1i64, false);
    // The first change above that has not been looked at.
    let mut next = 0usize;
    while at < columns as i64 {
        // b1: the first change above, right of here, to the other
        // colour (changes to black sit at even places). b2: the next.
        while next > 0 && above.get(next - 1).is_some_and(|&change| change as i64 > at) {
            next -= 1;
        }
        while above.get(next).is_some_and(|&change| change as i64 <= at) || next % 2 != usize::from(black) {
            if next >= above.len() {
                break;
            }
            next += 1;
        }
        let change = |index: usize| above.get(index).copied().unwrap_or(columns);
        let (b1, b2) = (change(next), change(next + 1));
        match mode(bits) {
            Some(Mode::Pass) => at = b2 as i64,
            Some(Mode::Horizontal) => {
                let (Some(first), Some(second)) = (bits.run(black), bits.run(!black)) else {
                    return false;
                };
                let a1 = (at.max(0) as usize + first).min(columns);
                let a2 = (a1 + second).min(columns);
                line.extend([a1, a2]);
                at = a2 as i64;
            }
            Some(Mode::Vertical(offset)) => {
                let a1 = (b1 as i64 + i64::from(offset)).clamp(at.max(0), columns as i64);
                line.push(a1 as usize);
                at = a1;
                black = !black;
            }
            None => return false,
        }
    }
    true
}

/// Turn the changes of a line into its pixels.
fn write_row(out: &mut Vec<u8>, changes: &[usize], columns: usize, black_is_1: bool) {
    let start = out.len();
    // White everywhere, then the black runs.
    out.resize(start + columns.div_ceil(8), if black_is_1 { 0x00 } else { 0xff });
    let row = &mut out[start..];
    for pair in changes.chunks(2) {
        let (from, to) = (pair[0].min(columns), pair.get(1).copied().unwrap_or(columns).min(columns));
        if from >= to {
            continue;
        }
        // The two ends of a run are parts of bytes, set through a mask;
        // the bytes between them are black whole.
        let (first, last) = (from / 8, (to - 1) / 8);
        let head = 0xffu8 >> (from % 8);
        let tail = 0xffu8 << (7 - (to - 1) % 8);
        let mut blacken = |byte: usize, mask: u8| {
            if black_is_1 {
                row[byte] |= mask;
            } else {
                row[byte] &= !mask;
            }
        };
        if first == last {
            blacken(first, head & tail);
        } else {
            blacken(first, head);
            blacken(last, tail);
            row[first + 1..last].fill(if black_is_1 { 0xff } else { 0x00 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Write bits given as text ("0011 1") into bytes.
    fn pack(bits: &str) -> Vec<u8> {
        let bits: Vec<u8> = bits.bytes().filter(|b| matches!(b, b'0' | b'1')).map(|b| b - b'0').collect();
        bits.chunks(8)
            .map(|byte| byte.iter().enumerate().fold(0, |value, (i, bit)| value | bit << (7 - i)))
            .collect()
    }

    #[test]
    fn runs_are_written_the_same_whole_bytes_or_parts_of_them() {
        // Every run in a row of 40 pixels, against setting it bit by bit.
        for black_is_1 in [false, true] {
            for from in 0..40 {
                for to in from..=40 {
                    let mut row = Vec::new();
                    write_row(&mut row, &[from, to], 40, black_is_1);
                    let mut expected = vec![if black_is_1 { 0x00u8 } else { 0xff }; 5];
                    for x in from..to {
                        if black_is_1 {
                            expected[x / 8] |= 0x80 >> (x % 8);
                        } else {
                            expected[x / 8] &= !(0x80 >> (x % 8));
                        }
                    }
                    assert_eq!(row, expected, "{from}..{to}");
                }
            }
        }
        // Several runs, the last open to the end of the row; changes
        // past the end count as the end.
        let mut row = Vec::new();
        write_row(&mut row, &[1, 3, 9, 99, 100], 20, true);
        assert_eq!(row, [0b0110_0000, 0b0111_1111, 0b1111_0000]);
    }

    #[test]
    fn no_code_starts_another() {
        for codes in [[WHITE, LONG], [BLACK, LONG]] {
            let all: Vec<&str> = codes.iter().copied().flatten().map(|&(code, _)| code).collect();
            for (i, a) in all.iter().enumerate() {
                for (j, b) in all.iter().enumerate() {
                    assert!(i == j || !b.starts_with(a), "{a} begins {b}");
                }
            }
        }
        assert_eq!((WHITE.len(), BLACK.len()), (91, 91));
    }

    #[test]
    fn group_3_lines_of_runs() {
        // 8 columns: 3 white, 2 black, 3 white; then all black (a white
        // run of nothing first).
        let data = pack("1000 11 1000  00110101 000101");
        let params = Params { columns: 8, width: 8, rows: 2, ..Params::default() };
        assert_eq!(decode(&data, &params), [0b1110_0111, 0b0000_0000]);
        let params = Params { black_is_1: true, ..params };
        assert_eq!(decode(&data, &params), [0b0001_1000, 0b1111_1111]);
        // Long runs add up: 64 + 6 white of 72, then 2 black.
        let data = pack("11011 1110 11");
        let row = decode(&data, &Params { columns: 72, rows: 1, ..Params::default() });
        assert_eq!(row, [255, 255, 255, 255, 255, 255, 255, 255, 0b1111_1100]);
    }

    #[test]
    fn group_4_lines_by_difference() {
        let params = Params { k: -1, columns: 8, width: 8, rows: 3, ..Params::default() };
        // Line 1, horizontal: 3 white, 2 black; then the rest white
        // (vertical 0 at the end of the line above, which is the edge).
        // Line 2: the same as above - three times "vertical 0".
        // Line 3: black starts one to the left and ends one to the right.
        let data = pack("001 1000 11  1   1 1 1   010 011 1");
        assert_eq!(decode(&data, &params), [0b1110_0111, 0b1110_0111, 0b1100_0011]);
        // A blank line (one "vertical 0"), then a pass over nothing much.
        let data = pack("1  001 1011 11 1   0001 1");
        assert_eq!(decode(&data, &params), [0xff, 0b1111_0011, 0xff]);
        // Cut short: the lines that were read.
        assert_eq!(decode(&pack("1 1"), &params).len(), 2);
        assert!(decode(&[], &params).is_empty());
        // Of lines longer than the picture is wide, what it shows: here
        // its first 5 pixels of 65536, whatever follows them.
        let data = pack("001 1000 11  1");
        let long = Params { columns: 1 << 16, width: 5, rows: 1, ..params };
        assert_eq!(decode(&data, &long), [0b1110_0111]);
        // A blank line is one bit: a small file must not fill memory.
        let blank = decode(&[0xff; 1000], &Params { rows: 8000, ..long });
        assert_eq!((blank.len(), blank.iter().all(|&byte| byte == 0xff)), (8000, true));
    }
}
