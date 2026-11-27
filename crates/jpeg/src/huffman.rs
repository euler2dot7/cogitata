//! The codes compressed data is written in.
//!
//! A table gives the symbols by the length of their codes; the codes
//! themselves follow from that, shorter ones first. Nearly every code
//! met is short, so the next few bits are looked up in a table that
//! says at once which symbol they begin with; the rare long code is
//! found by its length.

use crate::bits::Bits;

/// Codes up to this many bits are looked up at once.
const FAST_BITS: u32 = 9;

pub(crate) struct Table {
    /// For every possible next [`FAST_BITS`] bits: the length of the
    /// code they begin with, and its symbol (`length << 8 | symbol`);
    /// 0 if that code is longer.
    fast: Vec<u16>,
    /// For every possible next [`FAST_BITS`] bits, where a code and
    /// the value after it both lie within them (as most do: small
    /// values have short codes): see [`Table::coefficient`]. 0 where
    /// they do not.
    quick: Vec<i16>,
    /// The symbols, in the order of their codes.
    symbols: Vec<u8>,
    /// For each length of code: the largest code of that length (-1 if
    /// there is none), and what to add to a code to find its symbol.
    largest: [i32; 17],
    offset: [i32; 17],
}

impl Table {
    /// The table for so many codes of each length from 1 to 16 bits,
    /// with these symbols. `None` if they do not make a set of codes.
    pub fn new(counts: &[u8], symbols: &[u8]) -> Option<Self> {
        let counts: &[u8; 16] = counts.try_into().ok()?;
        if counts.iter().map(|&count| usize::from(count)).sum::<usize>() != symbols.len() {
            return None;
        }
        let mut table = Self {
            fast: vec![0; 1 << FAST_BITS],
            quick: vec![0; 1 << FAST_BITS],
            symbols: symbols.to_vec(),
            largest: [-1; 17],
            offset: [0; 17],
        };
        let (mut code, mut index) = (0i32, 0i32);
        for length in 1..=16u32 {
            let count = i32::from(counts[length as usize - 1]);
            if code + count > 1 << length {
                return None;
            }
            table.offset[length as usize] = index - code;
            if count > 0 {
                table.largest[length as usize] = code + count - 1;
            }
            if length <= FAST_BITS {
                for nth in 0..count {
                    let symbol = symbols[(index + nth) as usize];
                    // Every run of bits that begins with this code.
                    let first = ((code + nth) as usize) << (FAST_BITS - length);
                    let entry = (length as u16) << 8 | u16::from(symbol);
                    table.fast[first..first + (1 << (FAST_BITS - length))].fill(entry);
                }
            }
            index += count;
            code = (code + count) << 1;
        }
        table.fill_quick();
        Some(table)
    }

    /// Work out [`Table::quick`] from the table of short codes: a symbol
    /// of a coefficient says how many zeros come before it (its upper
    /// half) and how many bits its value has (its lower half).
    fn fill_quick(&mut self) {
        for (next, quick) in self.quick.iter_mut().enumerate() {
            let entry = self.fast[next];
            let (length, symbol) = (u32::from(entry >> 8), entry & 0xff);
            let (zeros, size) = (symbol >> 4, u32::from(symbol & 15));
            if entry == 0 || size == 0 || length + size > FAST_BITS {
                continue;
            }
            // The value's bits follow the code; the lower half of their
            // range stands for the negative numbers.
            let bits = ((next as u32) >> (FAST_BITS - length - size)) & ((1 << size) - 1);
            let value = if bits < 1 << (size - 1) { bits as i32 - (1 << size) + 1 } else { bits as i32 };
            if (-128..=127).contains(&value) {
                *quick = (value as i16) << 8 | (zeros as i16) << 4 | (length + size) as i16;
            }
        }
    }

    /// If the next bits are a short code for a coefficient together
    /// with its value: how many zeros come before it, its value, and
    /// how many bits that was in all - read at one look, and passed.
    #[inline]
    pub fn coefficient(&self, bits: &mut Bits<'_>) -> Option<(usize, i32)> {
        let quick = self.quick[bits.peek(FAST_BITS) as usize];
        if quick == 0 {
            return None;
        }
        bits.skip((quick & 15) as u32);
        Some((((quick >> 4) & 15) as usize, i32::from(quick >> 8)))
    }

    /// Read the next symbol. At least 16 bits must be held (or the data
    /// have ended). `None` if the bits are no code of the table.
    #[inline]
    pub fn symbol(&self, bits: &mut Bits<'_>) -> Option<u8> {
        let entry = self.fast[bits.peek(FAST_BITS) as usize];
        if entry != 0 {
            bits.skip(u32::from(entry >> 8));
            return Some(entry as u8);
        }
        let next = bits.peek(16) as i32;
        for length in FAST_BITS + 1..=16 {
            let code = next >> (16 - length);
            if code <= self.largest[length as usize] {
                bits.skip(length);
                return self.symbols.get((code + self.offset[length as usize]) as usize).copied();
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_are_read_by_short_codes_and_long() {
        // One code of 2 bits (00), two of 3 (010, 011), one of 11 bits
        // (10000000000) - the codes the counts give, shorter first.
        let mut counts = [0u8; 16];
        (counts[1], counts[2], counts[10]) = (1, 2, 1);
        let table = Table::new(&counts, &[7, 8, 9, 200]).unwrap();
        let data = [0b0001_0011, 0b1000_0000, 0b0000_0000];
        let mut bits = Bits::new(&data, 0);
        bits.fill();
        let read: Vec<_> = (0..4).map(|_| table.symbol(&mut bits)).collect();
        assert_eq!(read, [Some(7), Some(8), Some(9), Some(200)]);
        // Bits that are no code.
        let data = [0xff, 0x00, 0xff, 0x00];
        let mut bits = Bits::new(&data, 0);
        bits.fill();
        assert_eq!(table.symbol(&mut bits), None);
        // A code for "no zeros, a value of 2 bits" (symbol 0x02) and
        // one for "three zeros, a value of 1 bit" (0x31): with their
        // values, read at one look.
        let mut two = [0u8; 16];
        two[1] = 2;
        let table = Table::new(&two, &[0x02, 0x31]).unwrap();
        // 00 + 11 (3), 00 + 01 (-2), 01 + 0 (-1), 01 + 1 (1).
        let data = [0b0011_0001, 0b0100_1100, 0, 0];
        let mut bits = Bits::new(&data, 0);
        bits.fill();
        let read: Vec<_> = (0..4).map(|_| table.coefficient(&mut bits)).collect();
        assert_eq!(read, [Some((0, 3)), Some((0, -2)), Some((3, -1)), Some((3, 1))]);
        // Counts that do not add up, or do not fit their lengths.
        assert!(Table::new(&counts, &[1, 2]).is_none());
        let mut too_many = [0u8; 16];
        too_many[0] = 3;
        assert!(Table::new(&too_many, &[1, 2, 3]).is_none());
        assert!(Table::new(&[0; 5], &[]).is_none());
    }
}
