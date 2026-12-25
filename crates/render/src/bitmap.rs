#[cfg(feature = "images")]
use std::io::Cursor;

#[cfg(feature = "images")]
use image::imageops::FilterType;
#[cfg(feature = "images")]
use image::{ImageFormat, ImageReader};

/// Refuse to decode images with more pixels than this (memory guard).
#[cfg(feature = "images")]
const MAX_PIXELS: u64 = 64 * 1024 * 1024;

/// A decoded image: 8-bit RGBA, not premultiplied.
#[derive(Debug, Clone)]
pub struct Bitmap {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Bitmap {
    /// A picture from its bytes, for tests of what is done with one.
    #[cfg(test)]
    pub(crate) fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        (rgba.len() == width as usize * height as usize * 4).then_some(Self { width, height, rgba })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// `width * height * 4` bytes.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// Heap size in bytes, for cache accounting.
    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }
}

/// The pixels of a JPEG file as they are, not scaled: width, height,
/// bytes per pixel and the pixels row by row. One byte per pixel is
/// grey, three are red, green and blue, four are the file's cyan,
/// magenta, yellow and black channels as stored - whether those are
/// amounts of ink or of light is for the caller to know (in a PDF, the
/// picture's dictionary says).
#[cfg(feature = "images")]
pub fn decode_jpeg(encoded: &[u8]) -> Option<(u32, u32, u8, Vec<u8>)> {
    use zune_jpeg::zune_core::bytestream::ZCursor;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;

    let mut decoder = zune_jpeg::JpegDecoder::new(ZCursor::new(encoded));
    decoder.decode_headers().ok()?;
    let (width, height) = decoder.dimensions()?;
    if (width as u64) * (height as u64) > MAX_PIXELS {
        return None;
    }
    let stored = decoder.input_colorspace()?;
    let wanted = match stored {
        ColorSpace::Luma => ColorSpace::Luma,
        ColorSpace::CMYK | ColorSpace::YCCK => stored,
        _ => ColorSpace::RGB,
    };
    decoder.set_options(DecoderOptions::default().jpeg_set_out_colorspace(wanted));
    let mut pixels = decoder.decode().ok()?;
    if wanted == ColorSpace::YCCK {
        // Three of the four channels are packed the way colour
        // photographs are; unpacked, they are the complement of the
        // cyan, magenta and yellow.
        let byte = |value: f32| 255 - value.clamp(0.0, 255.0) as u8;
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let (y, cb, cr) = (f32::from(pixel[0]), f32::from(pixel[1]) - 128.0, f32::from(pixel[2]) - 128.0);
            pixel[0] = byte(y + 1.402 * cr);
            pixel[1] = byte(y - 0.344_136 * cb - 0.714_136 * cr);
            pixel[2] = byte(y + 1.772 * cb);
        }
    }
    let channels = pixels.len() / (width * height).max(1);
    let whole = pixels.len() == width * height * channels && matches!(channels, 1 | 3 | 4);
    whole.then_some((width as u32, height as u32, channels as u8, pixels))
}

/// The pixels of a JPEG file made smaller as it is decoded, to a half,
/// a quarter or an eighth of its size, but no smaller than `width` x
/// `height`: decoded from the coarse part of each block, which is
/// several times faster than decoding it whole and averaging it down.
/// Grey and colour photographs only; those of four inks, and any that
/// would not be made smaller, are decoded whole ([`decode_jpeg`]).
///
/// Three decoders share the work, each doing what it does best (as
/// measured on some 1500 photographs and scans): files of the ordinary
/// kind (baseline) are decoded small by `cogitata-jpeg`, on one thread;
/// progressive ones, and large ordinary ones wanted at half their size
/// (where its helper threads pay), by `jpeg-decoder`; and whatever is
/// decoded whole by `zune-jpeg`.
#[cfg(feature = "images")]
pub fn decode_jpeg_at_least(encoded: &[u8], width: u32, height: u32) -> Option<(u32, u32, u8, Vec<u8>)> {
    use jpeg_decoder::{Decoder, PixelFormat};

    if !large_at_half_size(encoded, width, height) {
        if let Some(small) = cogitata_jpeg::decode_at_least(encoded, width, height) {
            return Some((small.width, small.height, small.channels, small.data));
        }
    }

    let mut decoder = Decoder::new(encoded);
    let whole = || decode_jpeg(encoded);
    let Ok(()) = decoder.read_info() else { return whole() };
    let Some(info) = decoder.info() else { return whole() };
    let channels = match info.pixel_format {
        PixelFormat::L8 => 1,
        PixelFormat::RGB24 => 3,
        _ => return whole(),
    };
    let wanted = |size: u32| size.clamp(1, u32::from(u16::MAX)) as u16;
    let Ok((to_width, to_height)) = decoder.scale(wanted(width), wanted(height)) else { return whole() };
    if (to_width, to_height) == (info.width, info.height) {
        return whole();
    }
    let pixels = decoder.decode().ok()?;
    let (to_width, to_height) = (u32::from(to_width), u32::from(to_height));
    (pixels.len() == (to_width * to_height) as usize * channels).then_some((
        to_width,
        to_height,
        channels as u8,
        pixels,
    ))
}

/// Pictures of at least this many pixels count as large.
#[cfg(feature = "images")]
const LARGE_JPEG_PIXELS: u64 = 1_000_000;

/// Whether a JPEG file is a large picture that, to be at least `width`
/// x `height`, can be made no smaller than half its size.
#[cfg(feature = "images")]
fn large_at_half_size(encoded: &[u8], width: u32, height: u32) -> bool {
    cogitata_jpeg::size(encoded).is_some_and(|(full_width, full_height)| {
        let quarter_will_do = full_width.div_ceil(4) >= width && full_height.div_ceil(4) >= height;
        !quarter_will_do && u64::from(full_width) * u64::from(full_height) >= LARGE_JPEG_PIXELS
    })
}

/// Read only the dimensions of an encoded image (cheap: header only).
#[cfg(feature = "images")]
pub fn decode_size(encoded: &[u8]) -> Option<(u32, u32)> {
    if let Some((width, height, _)) = ppm(encoded) {
        return Some((width, height));
    }
    ImageReader::new(Cursor::new(encoded)).with_guessed_format().ok()?.into_dimensions().ok()
}

/// Decode an image and scale it to exactly `width` x `height`.
#[cfg(feature = "images")]
pub fn decode_scaled(encoded: &[u8], width: u32, height: u32) -> Option<Bitmap> {
    if width == 0 || height == 0 {
        return None;
    }
    let (natural_width, natural_height) = decode_size(encoded)?;
    if u64::from(natural_width) * u64::from(natural_height) > MAX_PIXELS {
        return None;
    }
    let image = match ppm(encoded) {
        // Raw pixels, as page renderers write them. At the size asked
        // for - the usual case - they are used as they are.
        Some((ppm_width, ppm_height, rgb)) => {
            let rgba: Vec<u8> = rgb.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
            if (ppm_width, ppm_height) == (width, height) {
                return Some(Bitmap { width, height, rgba });
            }
            image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(ppm_width, ppm_height, rgba)?)
        }
        None => image::load_from_memory(encoded).ok()?,
    };
    let scaled = if natural_width >= width * 2 {
        // Large reductions: box sampling is both faster and alias-free.
        image.thumbnail_exact(width, height)
    } else if (natural_width, natural_height) == (width, height) {
        image
    } else {
        image.resize_exact(width, height, FilterType::Triangle)
    };
    Some(Bitmap { width, height, rgba: scaled.into_rgba8().into_raw() })
}

/// Read a binary PPM file ("P6": a short text header, then RGB bytes):
/// its width, height and pixels. `None` if the data is not one, or not
/// one with 8 bits per channel.
#[cfg(feature = "images")]
fn ppm(data: &[u8]) -> Option<(u32, u32, &[u8])> {
    let rest = data.strip_prefix(b"P6")?;
    let mut position = 0;
    // Three numbers separated by whitespace; "#" starts a comment line.
    let mut number = || {
        loop {
            match rest.get(position)? {
                b'#' => position += rest[position..].iter().position(|&b| b == b'\n')?,
                byte if byte.is_ascii_whitespace() => position += 1,
                _ => break,
            }
        }
        let digits = rest[position..].iter().take_while(|b| b.is_ascii_digit()).count();
        let value = std::str::from_utf8(&rest[position..position + digits]).ok()?.parse::<u32>().ok()?;
        position += digits;
        Some(value)
    };
    let (width, height, depth) = (number()?, number()?, number()?);
    // One whitespace byte ends the header.
    let pixels = rest.get(position + 1..)?;
    let length = (width as usize).checked_mul(height as usize)?.checked_mul(3)?;
    (depth == 255 && width > 0 && height > 0 && u64::from(width) * u64::from(height) <= MAX_PIXELS)
        .then(|| pixels.get(..length))
        .flatten()
        .map(|pixels| (width, height, pixels))
}

/// Encode a `0x00RRGGBB` pixel buffer as a PNG file.
#[cfg(feature = "images")]
pub fn encode_png(pixels: &[u32], width: u32, height: u32) -> Option<Vec<u8>> {
    let count = width as usize * height as usize;
    let rgb: Vec<u8> =
        pixels.get(..count)?.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    let mut out = Vec::new();
    image::RgbImage::from_raw(width, height, rgb)?
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// Encode a `0x00RRGGBB` pixel buffer as a PNG file. Without the `images`
/// feature there is no compressor: the file is valid but large.
#[cfg(not(feature = "images"))]
pub fn encode_png(pixels: &[u32], width: u32, height: u32) -> Option<Vec<u8>> {
    crate::png::encode_png_plain(pixels, width, height)
}

#[cfg(all(test, feature = "images"))]
mod tests {
    use super::*;

    #[test]
    fn png_round_trip_and_scaling() {
        // 4x2 image: left half red, right half blue.
        let pixels: Vec<u32> = [0xFF0000, 0xFF0000, 0x0000FF, 0x0000FF].repeat(2);
        let png = encode_png(&pixels, 4, 2).unwrap();
        assert_eq!(decode_size(&png), Some((4, 2)));

        let same = decode_scaled(&png, 4, 2).unwrap();
        assert_eq!(&same.rgba()[..4], [255, 0, 0, 255]);
        assert_eq!(&same.rgba()[12..16], [0, 0, 255, 255]);

        let half = decode_scaled(&png, 2, 1).unwrap();
        assert_eq!((half.width(), half.height(), half.byte_len()), (2, 1, 8));
        assert_eq!(half.rgba(), [255, 0, 0, 255, 0, 0, 255, 255]);
    }

    #[test]
    fn rejects_garbage_and_empty_targets() {
        assert_eq!(decode_size(b"not an image"), None);
        assert!(decode_scaled(b"not an image", 10, 10).is_none());
        let png = encode_png(&[0], 1, 1).unwrap();
        assert!(decode_scaled(&png, 0, 5).is_none());
        assert!(encode_png(&[0; 3], 2, 2).is_none());
    }

    #[test]
    fn reads_raw_ppm_pages() {
        let mut file = b"P6\n# made by a renderer\n2 1\n255\n".to_vec();
        file.extend([255, 0, 0, 0, 0, 255]);
        assert_eq!(decode_size(&file), Some((2, 1)));
        let same = decode_scaled(&file, 2, 1).unwrap();
        assert_eq!(same.rgba(), [255, 0, 0, 255, 0, 0, 255, 255], "used as it is at its own size");
        let larger = decode_scaled(&file, 4, 2).unwrap();
        assert_eq!((larger.width(), larger.height(), larger.rgba().len()), (4, 2, 32));
        // Cut short, or not 8 bits per channel: not read.
        assert_eq!(decode_size(&file[..file.len() - 1]), None);
        assert_eq!(decode_size(b"P6 1 1 65535 \0\0\0\0\0\0"), None);
    }
}

#[cfg(all(test, feature = "images"))]
mod jpeg_tests {
    use super::*;

    /// A JPEG file of a picture of bands of colour, `width` x `height`.
    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let picture = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([
                (x * 255 / width) as u8,
                (y * 255 / height) as u8,
                ((x / 40 + y / 40) % 2 * 200) as u8,
            ])
        });
        let mut file = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 85).encode_image(&picture).unwrap();
        file
    }

    #[test]
    fn a_photograph_is_made_small_as_it_is_decoded_whichever_decoder_does_it() {
        // A small picture, and one of more than a million pixels: for
        // the second, wanted at half its size, another decoder is used
        // than for the rest. Either way the size is the one asked for,
        // and the picture the same as the whole one made smaller.
        for (width, height) in [(400u32, 300u32), (1280, 900)] {
            let file = jpeg(width, height);
            let (full_width, full_height, channels, whole) = decode_jpeg(&file).unwrap();
            assert_eq!((full_width, full_height, channels), (width, height, 3));
            assert_eq!(large_at_half_size(&file, width / 2, height / 2), width * height >= 1_000_000);
            assert!(!large_at_half_size(&file, width / 4, height / 4), "a quarter will do");
            for by in [2u32, 4, 8] {
                let (w, h, c, small) = decode_jpeg_at_least(&file, width / by, height / by).unwrap();
                assert_eq!((w, h, c), (width.div_ceil(by), height.div_ceil(by), 3), "1/{by} of {width}");
                // Against the whole picture, at the middle of each block.
                let mut apart = 0u64;
                for y in 0..h {
                    for x in 0..w {
                        let at = (((y * by + by / 2).min(height - 1) * width
                            + (x * by + by / 2).min(width - 1))
                            * 3) as usize;
                        let here = ((y * w + x) * 3) as usize;
                        apart +=
                            (0..3).map(|i| u64::from(small[here + i].abs_diff(whole[at + i]))).sum::<u64>();
                    }
                }
                let mean = apart as f64 / small.len() as f64;
                assert!(mean < 6.0, "1/{by} of {width} x {height}: {mean} apart on average");
            }
            // Wanted larger than half: decoded whole.
            assert_eq!(decode_jpeg_at_least(&file, width - 1, height - 1).unwrap().0, width);
        }
        assert!(decode_jpeg_at_least(b"not a jpeg", 10, 10).is_none());
        assert!(!large_at_half_size(b"not a jpeg", 10, 10));
    }
}
