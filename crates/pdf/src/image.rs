//! The pictures of a PDF, in a form an image decoder understands.
//!
//! Photographs are stored as JPEG and are handed over as they are.
//! Everything else is raw samples (grey, RGB, CMYK or indexed colours,
//! 1 to 8 bits each), which are repacked as a PNG file.

use miniz_oxide::deflate::compress_to_vec_zlib;

use crate::colour::Space;
use crate::file::File;
use crate::object::{Dict, Object};

/// Refuse pictures with more pixels than this (a memory guard).
const MAX_PIXELS: usize = 40_000_000;

/// How a picture's data can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A JPEG file, complete.
    Jpeg,
    /// Samples to repack.
    Raw,
}

/// Whether, and how, a picture can be shown. Formats made for scans
/// (JBIG2, fax encoding, JPEG 2000) are not read.
pub(crate) fn kind(file: &File, dict: &Dict) -> Option<Kind> {
    if file.value(dict, "ImageMask") == Object::Bool(true) {
        return None;
    }
    let filters = file.filters(dict);
    match filters.last().map(|name| &**name) {
        Some("DCTDecode" | "DCT") => Some(Kind::Jpeg),
        Some("JBIG2Decode" | "CCITTFaxDecode" | "CCF" | "JPXDecode") => None,
        _ => Some(Kind::Raw),
    }
}

/// The picture as an encoded image file (JPEG or PNG).
pub(crate) fn encoded(file: &File, dict: &Dict, start: usize) -> Option<Vec<u8>> {
    match kind(file, dict)? {
        Kind::Jpeg => {
            // Rarely, the JPEG is itself wrapped in another encoding.
            let filters = file.filters(dict);
            let mut data = file.raw_stream(dict, start);
            for name in &filters[..filters.len() - 1] {
                data = crate::filter::decode(name, &data, None)?;
            }
            Some(data)
        }
        Kind::Raw => {
            let int =
                |key: &str| file.value(dict, key).as_int().and_then(|value| usize::try_from(value).ok());
            let (width, height) = (int("Width")?, int("Height")?);
            if width == 0 || height == 0 || width.checked_mul(height)? > MAX_PIXELS {
                return None;
            }
            let bits = int("BitsPerComponent").unwrap_or(8);
            let space = Space::parse(file, &file.value(dict, "ColorSpace"))?;
            let data = file.stream_data(dict, start)?;
            let (channels, pixels) = to_bytes(&data, width, height, bits, &space)?;
            Some(png(&pixels, width, height, channels))
        }
    }
}

/// Samples as one byte per channel: the number of channels (1 grey,
/// 3 RGB) and the pixels, row by row.
pub(crate) fn to_bytes(
    data: &[u8],
    width: usize,
    height: usize,
    bits: usize,
    space: &Space,
) -> Option<(usize, Vec<u8>)> {
    if !matches!(bits, 1 | 2 | 4 | 8) {
        return None;
    }
    let components = space.components();
    let row_bytes = (width * components * bits).div_ceil(8);
    let channels = if matches!(space, Space::Grey) { 1 } else { 3 };
    let mut out = Vec::with_capacity(width * height * channels);
    if bits == 1 && matches!(space, Space::Grey) {
        // Black-and-white scans are large and common: whole bytes at
        // a time.
        for row in data.chunks(row_bytes).take(height) {
            let from = out.len();
            for &byte in row {
                out.extend((0..8).map(|bit| if byte & (0x80 >> bit) != 0 { 255 } else { 0 }));
            }
            out.resize(from + width, 0);
        }
        out.resize(width * height, 255);
        return Some((1, out));
    }
    let mut sample = vec![0u8; components];
    for row in data.chunks(row_bytes).take(height) {
        for x in 0..width {
            for (c, value) in sample.iter_mut().enumerate() {
                let index = x * components + c;
                let raw = match bits {
                    8 => row.get(index).copied().unwrap_or(0),
                    _ => {
                        let bit = index * bits;
                        let byte = row.get(bit / 8).copied().unwrap_or(0);
                        (byte >> (8 - bits - bit % 8)) & ((1 << bits) - 1)
                    }
                };
                // Stretch small samples to the full range, except
                // indices, which are numbers and not shades.
                *value = match (space, bits) {
                    (Space::Indexed(_), _) | (_, 8) => raw,
                    _ => (u16::from(raw) * 255 / ((1 << bits) - 1)) as u8,
                };
            }
            match space {
                Space::Grey => out.push(sample[0]),
                Space::Indexed(colours) => {
                    out.extend(colours.get(usize::from(sample[0])).copied().unwrap_or([0; 3]))
                }
                other => out.extend(other.rgb(&sample)),
            }
        }
    }
    // A picture cut short is padded with white rather than refused.
    out.resize(width * height * channels, 255);
    Some((channels, out))
}

/// Pack pixels (1 or 3 bytes each) as a PNG file.
fn png(pixels: &[u8], width: usize, height: usize, channels: usize) -> Vec<u8> {
    let row = width * channels;
    let mut raw = Vec::with_capacity(pixels.len() + height);
    for line in pixels.chunks_exact(row) {
        raw.push(0);
        raw.extend(line);
    }
    let mut header = Vec::with_capacity(13);
    header.extend((width as u32).to_be_bytes());
    header.extend((height as u32).to_be_bytes());
    header.extend([8, if channels == 1 { 0 } else { 2 }, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &header);
    // Stored, not compressed: the picture is decoded again right away,
    // and squeezing it only to unpack it would be wasted work.
    chunk(&mut out, b"IDAT", &compress_to_vec_zlib(&raw, 0));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(kind);
    out.extend(data);
    let mut crc = 0xffff_ffffu32;
    for &byte in kind.iter().chain(data) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    out.extend((crc ^ 0xffff_ffff).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_of_every_depth_become_bytes() {
        // Two rows of three 1-bit pixels, padded to whole bytes.
        let (channels, pixels) = to_bytes(&[0b1010_0000, 0b0100_0000], 3, 2, 1, &Space::Grey).unwrap();
        assert_eq!((channels, pixels), (1, vec![255, 0, 255, 0, 255, 0]));
        let (_, pixels) = to_bytes(&[0b1100_0110], 4, 1, 2, &Space::Grey).unwrap();
        assert_eq!(pixels, [255, 0, 85, 170]);
        let palette = Space::Indexed(vec![[1, 2, 3], [9, 8, 7]]);
        assert_eq!(to_bytes(&[0b0100_0000], 2, 1, 1, &palette).unwrap(), (3, vec![1, 2, 3, 9, 8, 7]));
        assert_eq!(
            to_bytes(&[0, 0, 0, 255, 255, 0, 0, 0], 2, 1, 8, &Space::Cmyk).unwrap().1,
            [0, 0, 0, 0, 255, 255]
        );
        // Cut short: the rest is white.
        assert_eq!(to_bytes(&[7], 2, 2, 8, &Space::Grey).unwrap().1, [7, 0, 255, 255]);
        assert!(to_bytes(&[], 1, 1, 16, &Space::Grey).is_none());
    }

    #[test]
    fn writes_png_files() {
        let file = png(&[0, 128, 255, 64], 2, 2, 1);
        assert!(file.starts_with(b"\x89PNG\r\n\x1a\n") && file.ends_with(&[0xae, 0x42, 0x60, 0x82]));
        assert_eq!(&file[16..26], [0, 0, 0, 2, 0, 0, 0, 2, 8, 0], "2 x 2, 8 bits, grey");
        assert_eq!(png(&[1, 2, 3], 1, 1, 3)[25], 2, "colour type RGB");
    }
}
