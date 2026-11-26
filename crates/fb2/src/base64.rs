/// What each byte of base64 text stands for: its six bits, or one of
/// the two marks below.
const VALUES: [u8; 256] = {
    let mut table = [SKIP; 256];
    let mut byte = 0;
    while byte < 256 {
        let b = byte as u8;
        table[byte] = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => END,
            _ => SKIP,
        };
        byte += 1;
    }
    table
};
/// Not part of the alphabet: a line break, or damage.
const SKIP: u8 = 0xff;
/// The padding that ends the data.
const END: u8 = 0xfe;

/// Decode base64 text (as bytes, which is what a file holds). Line breaks
/// and any other characters outside the alphabet are skipped, and
/// decoding stops at the padding, so slightly damaged data still yields
/// what can be read of it.
pub(crate) fn decode(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 3);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &byte in text {
        let value = VALUES[usize::from(byte)];
        if value >= END {
            if value == END {
                break;
            }
            continue;
        }
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits == 24 {
            out.extend_from_slice(&buffer.to_be_bytes()[1..]);
            bits = 0;
        }
    }
    // What is left of the last group: one or two whole bytes.
    match bits {
        12 => out.push((buffer >> 4) as u8),
        18 => out.extend_from_slice(&[(buffer >> 10) as u8, (buffer >> 2) as u8]),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn decodes_with_padding_and_line_breaks() {
        assert_eq!(decode(b"aGVsbG8="), b"hello");
        assert_eq!(decode(b"aGVs\r\n bG8h"), b"hello!");
        assert_eq!(decode(b"/+8="), [0xff, 0xef]);
        assert_eq!(decode(b""), b"");
        // Every length of ending, with and without padding.
        assert_eq!(decode(b"YQ=="), b"a");
        assert_eq!(decode(b"YWI"), b"ab");
        assert_eq!(decode(b"YWJj"), b"abc");
        assert_eq!(decode(b"YWJjZA"), b"abcd");
        assert_eq!(decode(b"YWJj=ZA"), b"abc", "nothing after the padding");
        assert_eq!(decode(b"Y"), b"", "six bits are not a byte");
    }
}
