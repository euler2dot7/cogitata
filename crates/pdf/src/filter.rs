//! The encodings that stream data comes in.

use miniz_oxide::inflate::core::{decompress, inflate_flags, DecompressorOxide};
use miniz_oxide::inflate::TINFLStatus;

use crate::object::{Dict, Object};

/// Refuse to expand a stream beyond this size (a guard against files
/// built to exhaust memory).
const MAX_DECODED: usize = 256 * 1024 * 1024;

/// Undo one filter. `None` for a filter this reader does not know
/// (image formats, mostly), in which case the data cannot be used as
/// text or structure.
pub(crate) fn decode(filter: &str, data: &[u8], params: Option<&Dict>) -> Option<Vec<u8>> {
    let decoded = match filter {
        "FlateDecode" | "Fl" => inflate(data),
        "LZWDecode" | "LZW" => {
            let early = params.and_then(|p| p.get("EarlyChange")).and_then(Object::as_int).unwrap_or(1) != 0;
            lzw(data, early)
        }
        "ASCIIHexDecode" | "AHx" => ascii_hex(data),
        "ASCII85Decode" | "A85" => ascii85(data),
        "RunLengthDecode" | "RL" => run_length(data),
        // Decryption is not done here: the file does it when it hands
        // out the data of a stream.
        "Crypt" => data.to_vec(),
        _ => return None,
    };
    Some(match params {
        Some(params) => unpredict(decoded, params),
        None => decoded,
    })
}

/// Inflate zlib data, salvaging what can be read of a damaged stream:
/// PDF files with a truncated or slightly corrupt stream are common, and
/// most of a page is better than none of it.
fn inflate(data: &[u8]) -> Vec<u8> {
    let out = inflate_with(data, true);
    // Some writers leave out the zlib header.
    if out.is_empty() && !data.is_empty() {
        return inflate_with(data, false);
    }
    out
}

/// Inflate as far as the data allows; `zlib`: with a zlib header.
fn inflate_with(data: &[u8], zlib: bool) -> Vec<u8> {
    let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF
        | inflate_flags::TINFL_FLAG_IGNORE_ADLER32
        | if zlib { inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER } else { 0 };
    let mut decompressor = DecompressorOxide::new();
    let mut out = vec![0u8; (data.len() * 3).clamp(1024, MAX_DECODED)];
    let (mut read, mut written) = (0, 0);
    loop {
        let (status, consumed, produced) =
            decompress(&mut decompressor, &data[read..], &mut out, written, flags);
        read += consumed;
        written += produced;
        match status {
            // The output buffer is full: make room and go on.
            TINFLStatus::HasMoreOutput if out.len() < MAX_DECODED => {
                let larger = (out.len() * 2).min(MAX_DECODED);
                out.resize(larger, 0);
            }
            // Done, or damaged, or cut short: keep what there is.
            _ => break,
        }
    }
    out.truncate(written);
    out
}

fn ascii_hex(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2);
    let mut high = None;
    for &byte in data.iter().take_while(|&&b| b != b'>') {
        if let Some(value) = (byte as char).to_digit(16) {
            match high.take() {
                Some(first) => out.push((first * 16 + value) as u8),
                None => high = Some(value),
            }
        }
    }
    if let Some(first) = high {
        out.push((first * 16) as u8);
    }
    out
}

fn ascii85(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 5 * 4);
    let mut group = [0u32; 5];
    let mut count = 0;
    let data = data.strip_prefix(b"<~").unwrap_or(data);
    for &byte in data {
        match byte {
            b'~' => break,
            b'z' if count == 0 => out.extend([0; 4]),
            b'!'..=b'u' => {
                group[count] = u32::from(byte - b'!');
                count += 1;
                if count == 5 {
                    let value =
                        group.iter().fold(0u32, |acc, &digit| acc.wrapping_mul(85).wrapping_add(digit));
                    out.extend(value.to_be_bytes());
                    count = 0;
                }
            }
            _ => {}
        }
    }
    // A short last group: pad with the highest digit, keep count-1 bytes.
    if count > 1 {
        group[count..].fill(84);
        let value = group.iter().fold(0u32, |acc, &digit| acc.wrapping_mul(85).wrapping_add(digit));
        out.extend(&value.to_be_bytes()[..count - 1]);
    }
    out
}

fn run_length(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&length) = data.get(i) {
        i += 1;
        match length {
            128 => break,
            0..=127 => {
                let end = (i + usize::from(length) + 1).min(data.len());
                out.extend(&data[i..end]);
                i = end;
            }
            _ => {
                if let Some(&byte) = data.get(i) {
                    out.extend(std::iter::repeat_n(byte, 257 - usize::from(length)));
                }
                i += 1;
            }
        }
    }
    out
}

fn lzw(data: &[u8], early_change: bool) -> Vec<u8> {
    const CLEAR: usize = 256;
    const END: usize = 257;
    let mut out = Vec::new();
    // Each entry: the entry it extends, and the byte it adds.
    let mut table: Vec<(u16, u8)> = Vec::with_capacity(4096);
    let reset = |table: &mut Vec<(u16, u8)>| {
        table.clear();
        table.extend((0..258u16).map(|code| (u16::MAX, code as u8)));
    };
    reset(&mut table);
    let (mut bits, mut buffer, mut width) = (0u32, 0u32, 9u32);
    let mut previous: Option<usize> = None;
    let mut scratch = Vec::new();
    let expand = |table: &[(u16, u8)], mut code: usize, scratch: &mut Vec<u8>| {
        scratch.clear();
        while code != usize::from(u16::MAX) && code < table.len() {
            scratch.push(table[code].1);
            code = usize::from(table[code].0);
        }
        scratch.reverse();
    };
    for &byte in data {
        buffer = (buffer << 8) | u32::from(byte);
        bits += 8;
        while bits >= width {
            bits -= width;
            let code = ((buffer >> bits) & ((1 << width) - 1)) as usize;
            match code {
                CLEAR => {
                    reset(&mut table);
                    width = 9;
                    previous = None;
                    continue;
                }
                END => return out,
                _ => {}
            }
            if code < table.len() {
                expand(&table, code, &mut scratch);
            } else if let Some(previous) = previous {
                // The code being defined right now: previous + its first byte.
                expand(&table, previous, &mut scratch);
                let first = scratch.first().copied().unwrap_or(0);
                scratch.push(first);
            } else {
                return out;
            }
            out.extend(&scratch);
            if let (Some(previous), true) = (previous, table.len() < 4096) {
                table.push((previous as u16, scratch[0]));
            }
            previous = Some(code);
            let limit = table.len() + usize::from(early_change);
            width = match limit {
                0..=511 => 9,
                512..=1023 => 10,
                1024..=2047 => 11,
                _ => 12,
            };
            if out.len() > MAX_DECODED {
                return out;
            }
        }
    }
    out
}

/// Undo a predictor: rows stored as differences from their neighbours,
/// which compresses better. Used by cross-reference streams and images.
fn unpredict(data: Vec<u8>, params: &Dict) -> Vec<u8> {
    let int = |key: &str, default: i64| params.get(key).and_then(Object::as_int).unwrap_or(default);
    let predictor = int("Predictor", 1);
    if predictor < 2 {
        return data;
    }
    let colors = int("Colors", 1).clamp(1, 32) as usize;
    let depth = int("BitsPerComponent", 8).clamp(1, 16) as usize;
    let columns = int("Columns", 1).clamp(1, 1 << 20) as usize;
    let pixel = (colors * depth).div_ceil(8);
    let row = (colors * depth * columns).div_ceil(8);
    if predictor == 2 {
        // TIFF: each sample is the difference from the one to its left.
        let mut out = data;
        if depth == 8 {
            for line in out.chunks_mut(row) {
                for i in pixel..line.len() {
                    line[i] = line[i].wrapping_add(line[i - pixel]);
                }
            }
        }
        return out;
    }
    // PNG: every row starts with a byte saying how it was filtered.
    let mut out = Vec::with_capacity(data.len());
    let mut previous = vec![0u8; row];
    for line in data.chunks(row + 1) {
        let (kind, encoded) = (line[0], &line[1..]);
        let mut current = vec![0u8; row];
        for i in 0..encoded.len().min(row) {
            let left = if i >= pixel { current[i - pixel] } else { 0 };
            let up = previous[i];
            let up_left = if i >= pixel { previous[i - pixel] } else { 0 };
            let predicted = match kind {
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => {
                    let estimate = i32::from(left) + i32::from(up) - i32::from(up_left);
                    let distance = |value: u8| (estimate - i32::from(value)).abs();
                    if distance(left) <= distance(up) && distance(left) <= distance(up_left) {
                        left
                    } else if distance(up) <= distance(up_left) {
                        up
                    } else {
                        up_left
                    }
                }
                _ => 0,
            };
            current[i] = encoded[i].wrapping_add(predicted);
        }
        out.extend(&current);
        previous = current;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_encodings() {
        assert_eq!(decode("ASCIIHexDecode", b"48 65 6c 6C 6f 2>", None).unwrap(), b"Hello ");
        assert_eq!(decode("ASCII85Decode", b"<~87cURD]i,\"Ebo7~>", None).unwrap(), b"Hello World");
        assert_eq!(decode("ASCII85Decode", b"z!!~>", None).unwrap(), [0, 0, 0, 0, 0]);
        assert_eq!(
            decode("RunLengthDecode", &[2, b'a', b'b', b'c', 254, b'x', 128, 9], None).unwrap(),
            b"abcxxx"
        );
        assert!(decode("DCTDecode", b"", None).is_none());
    }

    #[test]
    fn flate_with_and_without_damage() {
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(b"some text some text some text", 6);
        assert_eq!(decode("FlateDecode", &packed, None).unwrap(), b"some text some text some text");
        // Cut short: what was read so far is kept.
        let long: Vec<u8> = (0..60_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
        let packed_long = miniz_oxide::deflate::compress_to_vec_zlib(&long, 6);
        let partial = decode("FlateDecode", &packed_long[..packed_long.len() / 2], None).unwrap();
        assert!(long.starts_with(&partial) && partial.len() > 1_000, "{} bytes", partial.len());
        let raw = miniz_oxide::deflate::compress_to_vec(b"no header", 6);
        assert_eq!(decode("FlateDecode", &raw, None).unwrap(), b"no header");
    }

    #[test]
    fn lzw_as_pdf_writes_it() {
        // The example of the PDF reference: 45 45 45 45 45 65 45 45 45 66.
        let encoded = [0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01];
        assert_eq!(decode("LZWDecode", &encoded, None).unwrap(), [45, 45, 45, 45, 45, 65, 45, 45, 45, 66]);
    }

    #[test]
    fn png_predictor() {
        let params = Dict(vec![("Predictor".into(), Object::Int(12)), ("Columns".into(), Object::Int(3))]);
        // Row 1 unfiltered; row 2 as differences from the row above ("up").
        let rows = vec![0, 1, 2, 3, 2, 1, 1, 1];
        assert_eq!(unpredict(rows, &params), [1, 2, 3, 2, 3, 4]);
        let tiff = Dict(vec![("Predictor".into(), Object::Int(2)), ("Columns".into(), Object::Int(4))]);
        assert_eq!(unpredict(vec![1, 1, 1, 1], &tiff), [1, 2, 3, 4]);
    }
}
