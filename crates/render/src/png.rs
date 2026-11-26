//! Writing a PNG file without any library.
//!
//! The pixels are stored as they are, not compressed: PNG allows that,
//! and it needs nothing but two checksums. Files come out large (three
//! bytes per pixel), which is fine for a screenshot of a window; where
//! the `images` feature brings in a real encoder, that one is used.

/// Encode a `0x00RRGGBB` pixel buffer as an (uncompressed) PNG file.
pub fn encode_png_plain(pixels: &[u32], width: u32, height: u32) -> Option<Vec<u8>> {
    let count = width as usize * height as usize;
    let pixels = pixels.get(..count).filter(|_| width > 0 && height > 0)?;
    // Each row: a filter byte (0: none), then its pixels as RGB.
    let mut raw = Vec::with_capacity(count * 3 + height as usize);
    for row in pixels.chunks_exact(width as usize) {
        raw.push(0);
        raw.extend(row.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    }

    // A zlib stream of "stored" blocks, at most 65535 bytes each.
    let mut data = Vec::with_capacity(raw.len() + raw.len() / 65535 * 5 + 16);
    data.extend([0x78, 0x01]);
    let mut blocks = raw.chunks(65535).peekable();
    while let Some(block) = blocks.next() {
        let length = block.len() as u16;
        data.push(u8::from(blocks.peek().is_none()));
        data.extend(length.to_le_bytes());
        data.extend((!length).to_le_bytes());
        data.extend(block);
    }
    data.extend(adler32(&raw).to_be_bytes());

    let mut header = Vec::with_capacity(13);
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    // 8 bits per channel, colour type 2 (RGB), default compression,
    // filtering and no interlacing.
    header.extend([8, 2, 0, 0, 0]);

    let mut out = Vec::with_capacity(data.len() + 64);
    out.extend(b"\x89PNG\r\n\x1a\n");
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &data);
    chunk(&mut out, b"IEND", &[]);
    Some(out)
}

/// A PNG chunk: length, type, data, and a checksum of type and data.
fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(kind);
    out.extend(data);
    let crc = crc32(data, crc32(kind, 0xffff_ffff)) ^ 0xffff_ffff;
    out.extend(crc.to_be_bytes());
}

/// CRC-32 as PNG uses it, continued from `crc` (bit by bit: the data is
/// small and this runs once).
fn crc32(data: &[u8], mut crc: u32) -> u32 {
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // 5552 bytes is the most that can be summed before the modulo is due.
    for block in data.chunks(5552) {
        for &byte in block {
            a += u32::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums() {
        assert_eq!(
            crc32(b"IEND", 0xffff_ffff) ^ 0xffff_ffff,
            0xae42_6082,
            "the well-known last four bytes of a PNG"
        );
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn writes_a_well_formed_file() {
        // More than one stored block: 200 x 200 x 3 bytes.
        let pixels: Vec<u32> = (0..200u32 * 200).map(|i| i.wrapping_mul(0x01_0203) & 0xff_ffff).collect();
        let png = encode_png_plain(&pixels, 200, 200).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n") && png.ends_with(&[0xae, 0x42, 0x60, 0x82]));
        assert_eq!(&png[16..24], [0, 0, 0, 200, 0, 0, 0, 200], "width and height");
        assert!(png.len() > 200 * 200 * 3);
        assert!(encode_png_plain(&pixels, 300, 300).is_none(), "more pixels asked for than given");
        assert!(encode_png_plain(&[], 0, 0).is_none());
    }

    #[cfg(feature = "images")]
    #[test]
    fn a_real_decoder_reads_it_back() {
        let pixels: Vec<u32> = (0..70u32 * 50).map(|i| i.wrapping_mul(0x03_0507) & 0xff_ffff).collect();
        let png = encode_png_plain(&pixels, 70, 50).unwrap();
        let decoded = image::load_from_memory(&png).unwrap().into_rgb8();
        assert_eq!((decoded.width(), decoded.height()), (70, 50));
        for (pixel, rgb) in pixels.iter().zip(decoded.pixels()) {
            assert_eq!([(pixel >> 16) as u8, (pixel >> 8) as u8, *pixel as u8], rgb.0);
        }
    }
}
