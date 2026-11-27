//! The compressed data of a scan as a run of bits.
//!
//! In it a byte of all ones is followed by a zero byte that is not data
//! (so that no two bytes look like a marker); a byte of all ones
//! followed by anything else is a marker, and the data ends there.

/// Reads bits, the first of each byte first.
pub(crate) struct Bits<'a> {
    data: &'a [u8],
    /// The next byte to take.
    at: usize,
    /// Bits taken from the data and not yet read: the next at the top.
    held: u64,
    count: u32,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8], at: usize) -> Self {
        Self { data, at, held: 0, count: 0 }
    }

    /// Take bytes until more than 32 bits are held (enough for any code
    /// and the value after it), or the data ends (at a marker, or at
    /// the end of the file): past the end, the bits read are zeros.
    #[inline]
    pub fn fill(&mut self) {
        if self.count > 32 {
            return;
        }
        // Four bytes at once, where none of them is all ones (which
        // would be stuffing, or a marker): nearly always.
        if let Some(&[a, b, c, d]) = self.data.get(self.at..self.at + 4) {
            let word = u32::from_be_bytes([a, b, c, d]);
            let all_ones = (!word).wrapping_sub(0x0101_0101) & word & 0x8080_8080;
            if all_ones == 0 {
                self.held |= u64::from(word) << (32 - self.count);
                self.count += 32;
                self.at += 4;
                return;
            }
        }
        self.fill_slowly();
    }

    fn fill_slowly(&mut self) {
        while self.count <= 56 {
            let Some(&byte) = self.data.get(self.at) else { return };
            if byte == 0xff {
                match self.data.get(self.at + 1) {
                    Some(0) => self.at += 2,
                    _ => return,
                }
            } else {
                self.at += 1;
            }
            self.held |= u64::from(byte) << (56 - self.count);
            self.count += 8;
        }
    }

    /// The next `count` bits (16 at most), not yet read.
    #[inline]
    pub fn peek(&self, count: u32) -> u32 {
        (self.held >> (64 - count)) as u32
    }

    #[inline]
    pub fn skip(&mut self, count: u32) {
        self.held <<= count;
        self.count = self.count.saturating_sub(count);
    }

    /// A number written in `size` bits (16 at most) the way JPEG writes
    /// the values of coefficients: the lower half of the range stands
    /// for the negative numbers.
    #[inline]
    pub fn value(&mut self, size: u32) -> i32 {
        if size == 0 {
            return 0;
        }
        let bits = self.peek(size) as i32;
        self.skip(size);
        if bits < 1 << (size - 1) {
            bits - (1 << size) + 1
        } else {
            bits
        }
    }

    /// The data is cut into stretches that can each be decoded alone,
    /// with a marker between them: go on to the next. `false` if no
    /// such marker follows.
    pub fn restart(&mut self) -> bool {
        (self.held, self.count) = (0, 0);
        // Usually it is right here; in damaged data, the next one is
        // where decoding can be taken up again.
        while let Some(found) = self.data.get(self.at..).and_then(|rest| rest.iter().position(|&b| b == 0xff))
        {
            self.at += found;
            match self.data.get(self.at + 1) {
                Some(0xd0..=0xd7) => {
                    self.at += 2;
                    return true;
                }
                // More of the same filler, or stuffed data: look on.
                Some(0xff) => self.at += 1,
                Some(0) => self.at += 2,
                _ => return false,
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_come_first_bit_first_and_stuffing_is_passed_over() {
        let data = [0b1010_0000, 0xff, 0x00, 0x0f, 0xff, 0xd9, 0x55];
        let mut bits = Bits::new(&data, 0);
        bits.fill();
        assert_eq!((bits.peek(3), bits.peek(4)), (0b101, 0b1010));
        bits.skip(4);
        assert_eq!(bits.peek(12), 0x0ff);
        bits.skip(12);
        // The stuffed zero is not data; the marker ends it, and what
        // lies past the end reads as zeros.
        assert_eq!(bits.peek(8), 0x0f);
        bits.skip(8);
        bits.fill();
        assert_eq!(bits.peek(16), 0);
        bits.skip(16);
        assert_eq!(bits.peek(5), 0);
    }

    #[test]
    fn values_have_their_negative_half() {
        // In 3 bits: 000 to 011 are -7 to -4, 100 to 111 are 4 to 7.
        let data = [0b0001_0011, 0b1000_0000];
        let mut bits = Bits::new(&data, 0);
        bits.fill();
        assert_eq!(bits.value(3), -7);
        assert_eq!(bits.value(3), 4);
        assert_eq!(bits.value(3), 7);
        assert_eq!(bits.value(0), 0);
        assert_eq!(bits.value(1), -1);
    }

    #[test]
    fn a_restart_goes_on_after_the_next_marker() {
        let data = [0xaa, 0xff, 0xd3, 0x12, 0x34, 0xff, 0x00, 0xff, 0xff, 0xd0, 0x56, 0xff, 0xd9];
        let mut bits = Bits::new(&data, 0);
        bits.fill();
        assert!(bits.restart());
        bits.fill();
        assert_eq!(bits.peek(16), 0x1234);
        // Past data left unread, stuffing and filler, to the marker.
        assert!(bits.restart());
        bits.fill();
        assert_eq!(bits.peek(8), 0x56);
        assert!(!bits.restart(), "the end of the picture is no restart");
    }
}
