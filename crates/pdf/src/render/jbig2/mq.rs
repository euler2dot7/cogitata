//! The arithmetic decoder of JBIG2 (the "MQ coder") and the numbers
//! coded with it.
//!
//! Each bit is coded with a guess of how likely it is. The guess is
//! kept in a *context* - one byte that says which value is the likelier
//! and how sure that is - and is corrected after every bit. Which
//! context a bit uses is the caller's choice: for a pixel, its
//! neighbours pick one, so that the coder learns what follows what.

/// The steps of sureness: the width given to the less likely value, the
/// step to go to after a more likely and after a less likely bit, and
/// whether the less likely bit swaps which value is the likelier
/// (Table E.1 of the specification).
const STEPS: [(u16, u8, u8, u8); 47] = [
    (0x5601, 1, 1, 1),
    (0x3401, 2, 6, 0),
    (0x1801, 3, 9, 0),
    (0x0ac1, 4, 12, 0),
    (0x0521, 5, 29, 0),
    (0x0221, 38, 33, 0),
    (0x5601, 7, 6, 1),
    (0x5401, 8, 14, 0),
    (0x4801, 9, 14, 0),
    (0x3801, 10, 14, 0),
    (0x3001, 11, 17, 0),
    (0x2401, 12, 18, 0),
    (0x1c01, 13, 20, 0),
    (0x1601, 29, 21, 0),
    (0x5601, 15, 14, 1),
    (0x5401, 16, 14, 0),
    (0x5101, 17, 15, 0),
    (0x4801, 18, 16, 0),
    (0x3801, 19, 17, 0),
    (0x3401, 20, 18, 0),
    (0x3001, 21, 19, 0),
    (0x2801, 22, 19, 0),
    (0x2401, 23, 20, 0),
    (0x2201, 24, 21, 0),
    (0x1c01, 25, 22, 0),
    (0x1801, 26, 23, 0),
    (0x1601, 27, 24, 0),
    (0x1401, 28, 25, 0),
    (0x1201, 29, 26, 0),
    (0x1101, 30, 27, 0),
    (0x0ac1, 31, 28, 0),
    (0x09c1, 32, 29, 0),
    (0x08a1, 33, 30, 0),
    (0x0521, 34, 31, 0),
    (0x0441, 35, 32, 0),
    (0x02a1, 36, 33, 0),
    (0x0221, 37, 34, 0),
    (0x0141, 38, 35, 0),
    (0x0111, 39, 36, 0),
    (0x0085, 40, 37, 0),
    (0x0049, 41, 38, 0),
    (0x0025, 42, 39, 0),
    (0x0015, 43, 40, 0),
    (0x0009, 44, 41, 0),
    (0x0005, 45, 42, 0),
    (0x0001, 45, 43, 0),
    (0x5601, 46, 46, 0),
];

/// A context: the step of sureness, doubled, plus the likelier value.
/// A new one is 0: unsure, with 0 the likelier.
pub(crate) type Context = u8;

/// How many contexts a coded number uses.
pub(crate) const NUMBER_CONTEXTS: usize = 512;

/// The decoder: reads bits out of a run of bytes.
#[derive(Debug)]
pub(crate) struct Decoder<'a> {
    data: &'a [u8],
    /// The byte being read.
    at: usize,
    /// The code: the top 16 bits are compared, the rest are bits of
    /// the data waiting to move up.
    c: u32,
    /// The width of the interval.
    a: u32,
    /// How many of the waiting bits are left.
    count: u32,
}

impl<'a> Decoder<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        let mut decoder = Self { data, at: 0, c: 0, a: 0x8000, count: 0 };
        decoder.c = decoder.byte(0) << 16;
        decoder.next_byte();
        decoder.c <<= 7;
        decoder.count -= 7;
        decoder
    }

    /// A byte of the data. After its end the data reads as the mark
    /// that ends it (0xFF and a byte above 0x8F), for ever: a stream
    /// cut short then decodes to something, and never fails.
    fn byte(&self, at: usize) -> u32 {
        self.data.get(at).map_or(0xff, |&byte| u32::from(byte))
    }

    /// Take the next byte into the code. After a byte 0xFF the writer
    /// has left a bit free, and a byte above 0x8F there is a mark, not
    /// data.
    fn next_byte(&mut self) {
        if self.byte(self.at) == 0xff {
            let following = self.byte(self.at + 1);
            if following > 0x8f {
                self.c += 0xff00;
                self.count = 8;
            } else {
                self.at += 1;
                self.c += following << 9;
                self.count = 7;
            }
        } else {
            self.at += 1;
            self.c += self.byte(self.at) << 8;
            self.count = 8;
        }
    }

    /// Double the interval until it is wide enough again.
    #[inline]
    fn renormalise(&mut self) {
        loop {
            if self.count == 0 {
                self.next_byte();
            }
            self.a <<= 1;
            self.c <<= 1;
            self.count -= 1;
            if self.a & 0x8000 != 0 {
                break;
            }
        }
    }

    /// Decode one bit with a context, and correct the context.
    #[inline(always)]
    pub fn bit(&mut self, context: &mut Context) -> u32 {
        let (width, more, less, swap) = STEPS[usize::from(*context >> 1)];
        let likelier = *context & 1;
        let width = u32::from(width);
        self.a -= width;
        if (self.c >> 16) < width {
            // The lower part of the interval: the less likely value,
            // unless the two parts have changed places in size.
            let value = if self.a < width {
                *context = more << 1 | likelier;
                likelier
            } else {
                *context = less << 1 | (likelier ^ swap);
                likelier ^ 1
            };
            self.a = width;
            self.renormalise();
            return u32::from(value);
        }
        self.c -= width << 16;
        if self.a & 0x8000 != 0 {
            return u32::from(likelier);
        }
        let value = if self.a < width {
            *context = less << 1 | (likelier ^ swap);
            likelier ^ 1
        } else {
            *context = more << 1 | likelier;
            likelier
        };
        self.renormalise();
        u32::from(value)
    }

    /// Decode a whole number (Annex A of the specification): a sign,
    /// then how long the number is, then its bits. Each kind of number
    /// has contexts of its own ([`NUMBER_CONTEXTS`] of them), picked by
    /// the bits read so far. `None` is the special value "out of
    /// band", which ends a list.
    pub fn number(&mut self, contexts: &mut [Context]) -> Option<i32> {
        let mut previous = 1usize;
        let mut bit = |decoder: &mut Self| {
            let value = decoder.bit(&mut contexts[previous]);
            previous = if previous < 256 {
                previous << 1 | value as usize
            } else {
                ((previous << 1 | value as usize) & 511) | 256
            };
            value
        };
        let negative = bit(self) == 1;
        // Longer numbers have a longer prefix of ones.
        let (length, base) = if bit(self) == 0 {
            (2, 0)
        } else if bit(self) == 0 {
            (4, 4)
        } else if bit(self) == 0 {
            (6, 20)
        } else if bit(self) == 0 {
            (8, 84)
        } else if bit(self) == 0 {
            (12, 340)
        } else {
            (32, 4436)
        };
        let mut value = 0i64;
        for _ in 0..length {
            value = value << 1 | i64::from(bit(self));
        }
        let value = (value + base).min(i64::from(i32::MAX)) as i32;
        match (negative, value) {
            (false, _) => Some(value),
            (true, 0) => None,
            (true, _) => Some(-value),
        }
    }

    /// Decode the number of a symbol: `length` bits, each with a
    /// context picked by the bits before it. `contexts` holds two to
    /// the power `length`.
    pub fn symbol(&mut self, contexts: &mut [Context], length: u32) -> usize {
        let mut previous = 1usize;
        for _ in 0..length {
            previous = previous << 1 | self.bit(&mut contexts[previous]) as usize;
        }
        previous - (1 << length)
    }
}

/// The matching encoder, to make data for the tests.
#[cfg(test)]
#[derive(Debug)]
pub(crate) struct Encoder {
    /// The bytes so far; the first is not part of the data.
    out: Vec<u8>,
    c: u32,
    a: u32,
    count: u32,
}

#[cfg(test)]
impl Encoder {
    pub fn new() -> Self {
        Self { out: vec![0], c: 0, a: 0x8000, count: 12 }
    }

    fn byte_out(&mut self) {
        let last = self.out.len() - 1;
        if self.out[last] != 0xff && self.c >= 0x800_0000 {
            // A carry into the byte written before.
            self.out[last] += 1;
            if self.out[last] == 0xff {
                self.c &= 0x7ff_ffff;
            }
        }
        if self.out[last] == 0xff {
            self.out.push((self.c >> 20) as u8);
            self.c &= 0xf_ffff;
            self.count = 7;
        } else {
            self.out.push((self.c >> 19) as u8);
            self.c &= 0x7_ffff;
            self.count = 8;
        }
    }

    fn renormalise(&mut self) {
        loop {
            self.a <<= 1;
            self.c <<= 1;
            self.count -= 1;
            if self.count == 0 {
                self.byte_out();
            }
            if self.a & 0x8000 != 0 {
                break;
            }
        }
    }

    pub fn bit(&mut self, context: &mut Context, value: u32) {
        let (width, more, less, swap) = STEPS[usize::from(*context >> 1)];
        let likelier = *context & 1;
        let width = u32::from(width);
        self.a -= width;
        if value == u32::from(likelier) {
            if self.a & 0x8000 != 0 {
                self.c += width;
                return;
            }
            if self.a < width {
                self.a = width;
            } else {
                self.c += width;
            }
            *context = more << 1 | likelier;
        } else {
            if self.a < width {
                self.c += width;
            } else {
                self.a = width;
            }
            *context = less << 1 | (likelier ^ swap);
        }
        self.renormalise();
    }

    /// Write a whole number, or with `None` the value "out of band".
    pub fn number(&mut self, contexts: &mut [Context], number: Option<i32>) {
        let mut previous = 1usize;
        let mut bit = |encoder: &mut Self, value: u32| {
            encoder.bit(&mut contexts[previous], value);
            previous = if previous < 256 {
                previous << 1 | value as usize
            } else {
                ((previous << 1 | value as usize) & 511) | 256
            };
        };
        bit(self, u32::from(number.is_none_or(|number| number < 0)));
        let size = i64::from(number.unwrap_or(0)).abs();
        let (prefix, length, base) = match size {
            0..4 => (1, 2, 0),
            4..20 => (2, 4, 4),
            20..84 => (3, 6, 20),
            84..340 => (4, 8, 84),
            340..4436 => (5, 12, 340),
            _ => (5, 32, 4436),
        };
        for index in 1..=prefix {
            // Ones, then a zero; the longest prefix has no zero.
            let one = index < prefix || length == 32;
            bit(self, u32::from(one));
        }
        for index in (0..length).rev() {
            bit(self, ((size - base) >> index & 1) as u32);
        }
    }

    pub fn symbol(&mut self, contexts: &mut [Context], length: u32, symbol: usize) {
        let mut previous = 1usize;
        for index in (0..length).rev() {
            let value = symbol >> index & 1;
            self.bit(&mut contexts[previous], value as u32);
            previous = previous << 1 | value;
        }
    }

    /// End the data: write out what is left, and the mark 0xFF 0xAC.
    pub fn finish(mut self) -> Vec<u8> {
        let limit = self.c + self.a;
        self.c |= 0xffff;
        if self.c >= limit {
            self.c -= 0x8000;
        }
        self.c <<= self.count;
        self.byte_out();
        self.c <<= self.count;
        self.byte_out();
        if self.out.last() != Some(&0xff) {
            self.out.push(0xff);
        }
        self.out.push(0xac);
        self.out.remove(0);
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test sequence of the specification (Annex H.2): what is
    /// coded, and the bytes it becomes. All bits use one context.
    const PLAIN: [u8; 32] = [
        0x00, 0x02, 0x00, 0x51, 0x00, 0x00, 0x00, 0xc0, 0x03, 0x52, 0x87, 0x2a, 0xaa, 0xaa, 0xaa, 0xaa, 0x82,
        0xc0, 0x20, 0x00, 0xfc, 0xd7, 0x9e, 0xf6, 0xbf, 0x7f, 0xed, 0x90, 0x4f, 0x46, 0xa3, 0xbf,
    ];
    const CODED: [u8; 30] = [
        0x84, 0xc7, 0x3b, 0xfc, 0xe1, 0xa1, 0x43, 0x04, 0x02, 0x20, 0x00, 0x00, 0x41, 0x0d, 0xbb, 0x86, 0xf4,
        0x31, 0x7f, 0xff, 0x88, 0xff, 0x37, 0x47, 0x1a, 0xdb, 0x6a, 0xdf, 0xff, 0xac,
    ];

    #[test]
    fn decodes_the_test_sequence_of_the_specification() {
        let mut decoder = Decoder::new(&CODED);
        let mut context = 0;
        let mut plain = [0u8; 32];
        for index in 0..256 {
            plain[index / 8] |= (decoder.bit(&mut context) as u8) << (7 - index % 8);
        }
        assert_eq!(plain, PLAIN);
    }

    #[test]
    fn the_test_encoder_writes_the_test_sequence() {
        let mut encoder = Encoder::new();
        let mut context = 0;
        for index in 0..256 {
            encoder.bit(&mut context, u32::from(PLAIN[index / 8] >> (7 - index % 8) & 1));
        }
        assert_eq!(encoder.finish(), CODED);
    }

    #[test]
    fn numbers_come_back_as_written() {
        let numbers = [
            Some(0),
            Some(1),
            Some(-1),
            None,
            Some(3),
            Some(4),
            Some(-19),
            Some(20),
            Some(83),
            Some(-84),
            Some(339),
            Some(340),
            Some(-4435),
            Some(4436),
            Some(1_000_000),
            Some(i32::MAX),
            Some(-i32::MAX),
            None,
        ];
        let mut encoder = Encoder::new();
        let mut contexts = vec![0; NUMBER_CONTEXTS];
        let mut symbols = vec![0; 1 << 5];
        for (index, &number) in numbers.iter().enumerate() {
            encoder.number(&mut contexts, number);
            encoder.symbol(&mut symbols, 5, index);
        }
        let coded = encoder.finish();
        let mut decoder = Decoder::new(&coded);
        let mut contexts = vec![0; NUMBER_CONTEXTS];
        let mut symbols = vec![0; 1 << 5];
        for (index, &number) in numbers.iter().enumerate() {
            assert_eq!(decoder.number(&mut contexts), number);
            assert_eq!(decoder.symbol(&mut symbols, 5), index);
        }
        // No bits at all is the symbol 0.
        assert_eq!(decoder.symbol(&mut symbols, 0), 0);
    }

    #[test]
    fn data_cut_short_decodes_to_something() {
        for length in 0..CODED.len() {
            let mut decoder = Decoder::new(&CODED[..length]);
            let mut contexts = vec![0; NUMBER_CONTEXTS];
            for _ in 0..1000 {
                decoder.number(&mut contexts);
            }
        }
    }
}
