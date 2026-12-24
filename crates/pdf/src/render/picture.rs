//! Pictures: reading their samples and laying them on the page.

use std::rc::Rc;

use crate::colour::Space;
use crate::file::File;
use crate::filter;
use crate::matrix::{apply, invert, Matrix};
use crate::object::{Dict, Object};

use super::raster::{Blend, Canvas, Clip, Paint};
use super::{ccitt, jbig2};

/// Refuse pictures with more pixels than this (a memory guard).
const MAX_PIXELS: usize = 100_000_000;

/// Decoded pixels, as a JPEG decoder hands them over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    /// Bytes per pixel: 1 (grey), 3 (red, green, blue) or 4 (cyan,
    /// magenta, yellow, black, as the file stores them).
    pub channels: u8,
    /// Row by row, from the top.
    pub data: Vec<u8>,
}

/// Decodes JPEG files. This crate does not contain a JPEG decoder; the
/// application lends it the one it has.
pub trait JpegDecoder {
    fn decode(&self, jpeg: &[u8]) -> Option<Pixels>;

    /// The photograph made smaller as it is decoded, if the decoder can
    /// do that, but to no less than `width` x `height`: a page shown
    /// small needs no more. By default it is decoded whole.
    fn decode_at_least(&self, jpeg: &[u8], width: u32, height: u32) -> Option<Pixels> {
        let _ = (width, height);
        self.decode(jpeg)
    }
}

/// A picture ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picture {
    pub width: usize,
    pub height: usize,
    /// Bytes per pixel: 1 grey, 3 RGB - or 0 for a stencil, which has
    /// no colours of its own and is painted through with the current one.
    pub channels: usize,
    pub data: Vec<u8>,
    /// How opaque each pixel is, where the picture is not solid.
    pub alpha: Option<Vec<u8>>,
    /// Only black and white (a scan of print): shown smaller, its thin
    /// strokes are kept from fading into grey.
    pub bilevel: bool,
}

/// What reading a picture needs from its surroundings.
pub(crate) struct Reader<'a> {
    pub file: &'a File,
    pub jpeg: Option<&'a dyn JpegDecoder>,
    /// Colour spaces the page has given names to.
    pub named: &'a dyn Fn(&str) -> Option<Space>,
    /// Where the picture will be drawn (the transform that puts the unit
    /// square on the page), if that is known: a black-and-white scan
    /// much finer than the page is then made smaller as it is read,
    /// without ever being unpacked whole.
    pub at: Option<&'a Matrix>,
}

impl Reader<'_> {
    /// Read a picture from its dictionary and its data as stored.
    pub fn read(&self, dict: &Dict, stored: Vec<u8>) -> Option<Picture> {
        self.read_at(dict, stored, 0)
    }

    fn read_at(&self, dict: &Dict, stored: Vec<u8>, depth: u32) -> Option<Picture> {
        let file = self.file;
        let int = |key: &str| file.value(dict, key).as_int().and_then(|value| usize::try_from(value).ok());
        let (mut width, mut height) = (int("Width")?, int("Height")?);
        if width == 0 || height == 0 || width.checked_mul(height)? > MAX_PIXELS {
            return None;
        }
        let stencil = file.value(dict, "ImageMask") == Object::Bool(true);
        // "Decode [1 0]" turns the samples upside down.
        let inverted = file
            .value(dict, "Decode")
            .as_array()
            .and_then(|range| {
                Some(file.resolve(range.first()?).as_number()? > file.resolve(range.get(1)?).as_number()?)
            })
            .unwrap_or(false);
        let (data, format) = self.unfilter(dict, stored)?;
        let mut bits = if stencil { 1 } else { int("BitsPerComponent").unwrap_or(8) };
        let (channels, mut pixels) = match format.as_ref().map(|(name, _)| &**name) {
            Some("DCTDecode" | "DCT") => {
                let jpeg = self.jpeg?;
                // A photograph shown much smaller than it is, and not
                // masked (a mask has the picture's own size), is made
                // smaller as it is decoded.
                let small = match self.at {
                    Some(at) if depth == 0 && !self.masked(dict) => Some(shown_size(at)),
                    _ => None,
                };
                let mut decoded = match small {
                    Some((across, down)) => jpeg.decode_at_least(&data, across, down)?,
                    None => jpeg.decode(&data)?,
                };
                let channels = usize::from(decoded.channels);
                let size = (decoded.width as usize, decoded.height as usize);
                // Its own size, or that made 2, 4 or 8 times smaller.
                let fits = [1, 2, 4, 8].iter().any(|&k| size == (width.div_ceil(k), height.div_ceil(k)));
                if !fits || decoded.data.len() != size.0 * size.1 * channels {
                    return None;
                }
                (width, height) = size;
                if channels == 4 {
                    // Four inks: mixed as the picture's colour space
                    // says.
                    if inverted {
                        decoded.data.iter_mut().for_each(|value| *value = 255 - *value);
                    }
                    let space = self.space(&file.value(dict, "ColorSpace")).filter(|s| s.components() == 4);
                    let space = space.unwrap_or(Space::Cmyk);
                    (3, decoded.data.as_chunks::<4>().0.iter().flat_map(|inks| space.rgb(inks)).collect())
                } else {
                    (channels, decoded.data)
                }
            }
            Some("CCITTFaxDecode" | "CCF") => {
                let params = format.as_ref().and_then(|(_, params)| params.as_deref());
                let value = |key: &str| params.and_then(|p| file.value(p, key).as_int());
                let flag = |key: &str| params.is_some_and(|p| file.value(p, key) == Object::Bool(true));
                let fax = ccitt::Params {
                    k: value("K").unwrap_or(0),
                    columns: value("Columns").map_or(1728, |c| c.max(1) as usize),
                    width,
                    rows: height,
                    byte_align: flag("EncodedByteAlign"),
                    black_is_1: flag("BlackIs1"),
                };
                bits = 1;
                let rows = ccitt::decode(&data, &fax);
                if fax.columns >= width {
                    if let Some(small) = self.small_scan(dict, &rows, width, height, stencil, inverted, depth)
                    {
                        return Some(small);
                    }
                }
                self.samples(dict, &rows, fax.columns.min(width), width, height, bits, stencil)?
            }
            Some("JBIG2Decode") => {
                // The segments that pages share are a stream of their
                // own.
                let params = format.as_ref().and_then(|(_, params)| params.as_deref());
                let globals = params.and_then(|p| file.stream(&file.value(p, "JBIG2Globals")));
                bits = 1;
                let rows = jbig2::decode(globals.as_deref().unwrap_or(&[]), &data, width, height)?;
                if let Some(small) = self.small_scan(dict, &rows, width, height, stencil, inverted, depth) {
                    return Some(small);
                }
                self.samples(dict, &rows, width, width, height, bits, stencil)?
            }
            Some(_) => return None,
            None => {
                if bits == 16 {
                    // The finer half of each sample is more than a
                    // screen shows.
                    let coarse: Vec<u8> = data.iter().step_by(2).copied().collect();
                    bits = 8;
                    self.samples(dict, &coarse, width, width, height, bits, stencil)?
                } else {
                    if bits == 1 {
                        if let Some(small) =
                            self.small_scan(dict, &data, width, height, stencil, inverted, depth)
                        {
                            return Some(small);
                        }
                    }
                    self.samples(dict, &data, width, width, height, bits, stencil)?
                }
            }
        };
        if stencil {
            // Painted where the sample is 0 (or 1, if turned round).
            if !inverted {
                pixels.iter_mut().for_each(|value| *value = 255 - *value);
            }
            return Some(Picture {
                width,
                height,
                channels: 0,
                data: Vec::new(),
                alpha: Some(pixels),
                bilevel: true,
            });
        }
        if inverted && channels == 1 {
            pixels.iter_mut().for_each(|value| *value = 255 - *value);
        }
        let alpha = if depth == 0 { self.alpha(dict, width, height) } else { None };
        Some(Picture { width, height, channels, data: pixels, alpha, bilevel: bits == 1 && channels == 1 })
    }

    /// A black-and-white picture (one bit a pixel, rows padded to whole
    /// bytes) that will be shown much smaller, made smaller now: each
    /// block of pixels that becomes one is counted straight from the
    /// bits. Unpacking a scanned page to a byte a pixel first would take
    /// tens of megabytes and most of the time. The result is the same
    /// as [`Picture::draw`] makes of the whole picture. `None` where
    /// this does not apply (not much smaller, a mask, colours).
    #[allow(clippy::too_many_arguments)]
    fn small_scan(
        &self,
        dict: &Dict,
        rows: &[u8],
        width: usize,
        height: usize,
        stencil: bool,
        inverted: bool,
        depth: u32,
    ) -> Option<Picture> {
        let (nx, ny) = reduction(self.at?, width, height);
        if stencil || depth > 0 || self.masked(dict) || (nx < 2 && ny < 2) {
            return None;
        }
        if !matches!(self.space(&self.file.value(dict, "ColorSpace"))?, Space::Grey) {
            return None;
        }
        let mut picture = Picture {
            width: width.div_ceil(nx),
            height: height.div_ceil(ny),
            channels: 1,
            data: count_bits(rows, (width, height), (nx, ny), inverted),
            alpha: None,
            bilevel: true,
        };
        picture.embolden();
        // Made smaller already: drawing it does not do so again.
        picture.bilevel = false;
        Some(picture)
    }

    /// Whether a picture comes with a mask of its own.
    fn masked(&self, dict: &Dict) -> bool {
        !matches!(self.file.value(dict, "SMask"), Object::Null)
            || !matches!(self.file.value(dict, "Mask"), Object::Null)
    }

    /// Undo the stream's filters up to an image format, which is left
    /// for its own decoder: the data, and that format with its
    /// parameters.
    #[allow(clippy::type_complexity)]
    fn unfilter(
        &self,
        dict: &Dict,
        stored: Vec<u8>,
    ) -> Option<(Vec<u8>, Option<(Rc<str>, Option<Rc<Dict>>)>)> {
        let file = self.file;
        let filters = file.filters(dict);
        let params = file.value(dict, "DecodeParms");
        let mut data = stored;
        for (index, name) in filters.iter().enumerate() {
            let own = match &params {
                Object::Dict(own) if index == 0 => Some(Rc::clone(own)),
                Object::Array(all) => all.get(index).and_then(|own| file.dict(own)),
                _ => None,
            };
            let image_format = matches!(
                &**name,
                "DCTDecode" | "DCT" | "CCITTFaxDecode" | "CCF" | "JBIG2Decode" | "JPXDecode"
            );
            if image_format {
                return (index + 1 == filters.len()).then(|| (data, Some((Rc::clone(name), own))));
            }
            data = filter::decode(name, &data, own.as_deref())?;
        }
        Some((data, None))
    }

    /// Raw samples as bytes: the number of channels and the pixels.
    /// `stored_width`: how many pixels a row of the data holds.
    #[allow(clippy::too_many_arguments)]
    fn samples(
        &self,
        dict: &Dict,
        data: &[u8],
        stored_width: usize,
        width: usize,
        height: usize,
        bits: usize,
        stencil: bool,
    ) -> Option<(usize, Vec<u8>)> {
        let space = if stencil { Space::Grey } else { self.space(&self.file.value(dict, "ColorSpace"))? };
        if stored_width == width {
            return crate::image::to_bytes(data, width, height, bits, &space);
        }
        // A fax narrower than the picture says it is: pad each row.
        let (channels, narrow) = crate::image::to_bytes(data, stored_width, height, bits, &space)?;
        let mut wide = vec![255u8; width * height * channels];
        for (from, to) in
            narrow.chunks_exact(stored_width * channels).zip(wide.chunks_exact_mut(width * channels))
        {
            to[..from.len()].copy_from_slice(from);
        }
        Some((channels, wide))
    }

    fn space(&self, object: &Object) -> Option<Space> {
        if let Some(space) = object.as_name().and_then(|name| (self.named)(name)) {
            return Some(space);
        }
        Space::parse(self.file, object)
    }

    /// The opacity of a picture's pixels, from its soft mask or its
    /// stencil mask.
    fn alpha(&self, dict: &Dict, width: usize, height: usize) -> Option<Vec<u8>> {
        let file = self.file;
        let (mask, soft) = match (file.value(dict, "SMask"), file.value(dict, "Mask")) {
            (Object::Stream(mask, start), _) => ((mask, start), true),
            (_, Object::Stream(mask, start)) => ((mask, start), false),
            _ => return None,
        };
        let picture = self.read_at(&mask.0, file.raw_stream(&mask.0, mask.1), 1)?;
        let values = match (soft, picture.channels) {
            (true, 1) => &picture.data,
            (false, 0) => picture.alpha.as_ref()?,
            _ => return None,
        };
        if (picture.width, picture.height) == (width, height) {
            return Some(values.clone());
        }
        // A mask of another size: stretch it over the picture.
        let mut alpha = Vec::with_capacity(width * height);
        for y in 0..height {
            let row = &values[(y * picture.height / height) * picture.width..][..picture.width];
            alpha.extend((0..width).map(|x| row[x * picture.width / width]));
        }
        Some(alpha)
    }
}

/// How many pixels of a picture `width` x `height` fall on one pixel of
/// the page, across and down, when `ctm` puts it there: the factors it
/// is averaged down by before it is drawn.
fn reduction(ctm: &Matrix, width: usize, height: usize) -> (usize, usize) {
    let across = ctm[0].hypot(ctm[1]).max(1e-6);
    let down = ctm[2].hypot(ctm[3]).max(1e-6);
    (((width as f64 / across) as usize).max(1), ((height as f64 / down) as usize).max(1))
}

/// Each bit of a byte as a byte of its own, 0 or 1, in the order the
/// pixels lie (the first pixel is the byte's highest bit): eight pixels
/// of a row can then be added to eight counts with one addition.
const SPREAD: [u64; 256] = {
    let mut table = [0u64; 256];
    let mut byte = 0;
    while byte < 256 {
        let mut lanes = [0u8; 8];
        let mut bit = 0;
        while bit < 8 {
            lanes[bit] = ((byte >> (7 - bit)) & 1) as u8;
            bit += 1;
        }
        table[byte] = u64::from_ne_bytes(lanes);
        byte += 1;
    }
    table
};
/// So many rows can be added up before a count of a byte overflows.
const ROWS_AT_ONCE: usize = 255;

/// How many pixels of the page the picture spans, across and down, when
/// `ctm` puts it there.
fn shown_size(ctm: &Matrix) -> (u32, u32) {
    let pixels = |x: f64, y: f64| x.hypot(y).ceil().clamp(1.0, f64::from(u16::MAX)) as u32;
    (pixels(ctm[0], ctm[1]), pixels(ctm[2], ctm[3]))
}

/// A one-bit picture (rows padded to whole bytes, a set bit white)
/// averaged down by `nx` x `ny`: the shade of each block, 0 black to
/// 255 white (`inverted`: the other way round).
///
/// The rows of a block are added up first, eight pixels at a time
/// ([`SPREAD`]), into a count for every column; the columns of each
/// block are added once for the block, not once for each of its rows.
/// A scanned page is tens of millions of pixels, and this is most of
/// the work of showing one.
fn count_bits(
    rows: &[u8],
    (width, height): (usize, usize),
    (nx, ny): (usize, usize),
    inverted: bool,
) -> Vec<u8> {
    let row_bytes = width.div_ceil(8);
    let to_width = width.div_ceil(nx);
    let mut out = Vec::with_capacity(to_width * height.div_ceil(ny));
    // How many white pixels each column has, over the rows added so
    // far: eight columns to a word, a byte each.
    let mut columns = vec![0u64; row_bytes];
    // The same counts, a byte each, in a row.
    let mut counts = vec![0u8; row_bytes * 8];
    let mut white = vec![0u32; to_width];
    // The shade of a whole block by how many of its pixels are white:
    // looked up, where dividing for every block would take as long as
    // counting it.
    let shade = |light: u32, pixels: u32| ((light * 255 + pixels / 2) / pixels) as u8;
    let whole = (nx * ny) as u32;
    let shades: Vec<u8> = (0..=whole).map(|light| shade(light, whole)).collect();
    for block in 0..height.div_ceil(ny) {
        white.fill(0);
        let span = (block * ny)..((block + 1) * ny).min(height);
        // Rows the data lacks are white, as a damaged fax ends.
        let present = span.end.min(rows.len() / row_bytes.max(1)).max(span.start);
        let lacking = (span.end - present) as u32;
        let there = rows.get(span.start * row_bytes..present * row_bytes).unwrap_or(&[]);
        for some in there.chunks(ROWS_AT_ONCE * row_bytes) {
            columns.fill(0);
            for row in some.chunks_exact(row_bytes) {
                for (count, &bits) in columns.iter_mut().zip(row) {
                    *count += SPREAD[usize::from(bits)];
                }
            }
            // Across: the columns of each block together.
            for (lanes, word) in counts.as_chunks_mut::<8>().0.iter_mut().zip(&columns) {
                *lanes = word.to_ne_bytes();
            }
            add_blocks(&mut white, &counts[..width], nx);
        }
        for (x, &count) in white.iter().enumerate() {
            let across = (((x + 1) * nx).min(width) - x * nx) as u32;
            let pixels = across * span.len() as u32;
            let count = count + across * lacking;
            // Turned round, the black pixels are the light ones.
            let light = if inverted { pixels - count } else { count };
            // (Blocks at the right and bottom edges may be smaller.)
            out.push(if pixels == whole { shades[light as usize] } else { shade(light, pixels) });
        }
    }
    out
}

/// Add to each of `sums` the next `nx` of `counts` (the last may get
/// fewer). For the few sizes of block that nearly all scans come to,
/// the size is known where the loop is compiled, and the loop is as
/// fast as it can be made.
fn add_blocks(sums: &mut [u32], counts: &[u8], nx: usize) {
    fn sized<const N: usize>(sums: &mut [u32], counts: &[u8]) {
        let (blocks, rest) = counts.as_chunks::<N>();
        for (sum, block) in sums.iter_mut().zip(blocks) {
            *sum += block.iter().map(|&count| u32::from(count)).sum::<u32>();
        }
        if let Some(sum) = sums.get_mut(blocks.len()) {
            *sum += rest.iter().map(|&count| u32::from(count)).sum::<u32>();
        }
    }
    match nx {
        1 => sized::<1>(sums, counts),
        2 => sized::<2>(sums, counts),
        3 => sized::<3>(sums, counts),
        4 => sized::<4>(sums, counts),
        5 => sized::<5>(sums, counts),
        6 => sized::<6>(sums, counts),
        7 => sized::<7>(sums, counts),
        8 => sized::<8>(sums, counts),
        _ => {
            for (sum, block) in sums.iter_mut().zip(counts.chunks(nx)) {
                *sum += block.iter().map(|&count| u32::from(count)).sum::<u32>();
            }
        }
    }
}

/// `data` (`width` x `height` pixels of `channels` bytes) with every
/// `nx` x `ny` pixels averaged into one.
///
/// Rows are added up first, a whole row at a time into a row of sums,
/// and each block of rows is then divided once: the inner loops run
/// over plain slices, which is several times faster than going pixel
/// by pixel with a group of sums for each.
fn average(
    data: &[u8],
    (width, height): (usize, usize),
    channels: usize,
    (nx, ny): (usize, usize),
) -> Vec<u8> {
    let (to_width, to_height) = (width.div_ceil(nx), height.div_ceil(ny));
    let row_bytes = width * channels;
    let mut out = Vec::with_capacity(to_width * to_height * channels);
    // Sums down each column of the source, over one block of rows.
    let mut columns = vec![0u32; row_bytes];
    for block in 0..to_height {
        columns.fill(0);
        let rows = (block * ny)..((block + 1) * ny).min(height);
        for row in data[rows.start * row_bytes..rows.end * row_bytes].chunks_exact(row_bytes) {
            for (sum, &value) in columns.iter_mut().zip(row) {
                *sum += u32::from(value);
            }
        }
        // Then across: `nx` columns of sums make one pixel.
        let count_rows = rows.len() as u32;
        for x in 0..to_width {
            let (from, to) = (x * nx, ((x + 1) * nx).min(width));
            let count = (to - from) as u32 * count_rows;
            for channel in 0..channels {
                let total: u32 =
                    columns[from * channels + channel..to * channels].iter().step_by(channels).sum();
                out.push(((total + count / 2) / count) as u8);
            }
        }
    }
    out
}

impl Picture {
    /// The picture with every `nx` x `ny` pixels averaged into one.
    fn reduced(&self, nx: usize, ny: usize) -> Picture {
        Picture {
            width: self.width.div_ceil(nx),
            height: self.height.div_ceil(ny),
            channels: self.channels,
            data: if self.channels > 0 {
                average(&self.data, (self.width, self.height), self.channels, (nx, ny))
            } else {
                Vec::new()
            },
            alpha: self.alpha.as_ref().map(|alpha| average(alpha, (self.width, self.height), 1, (nx, ny))),
            bilevel: self.bilevel,
        }
    }

    /// Darken the greys that averaging black and white has made (ink
    /// spreads on paper, too): a pixel half covered comes out three
    /// quarters dark.
    fn embolden(&mut self) {
        for value in &mut self.data {
            let light = u16::from(*value);
            *value = (light * light / 255) as u8;
        }
        for value in self.alpha.iter_mut().flatten() {
            let clear = 255 - u16::from(*value);
            *value = (255 - clear * clear / 255) as u8;
        }
    }

    /// Lay the picture on the page: `ctm` puts the unit square, which
    /// the picture fills, in its place. `paint`: opacity and blending,
    /// and for stencils the colour.
    pub fn draw(&self, canvas: &mut Canvas, ctm: &Matrix, paint: Paint, clip: &Clip) {
        let Some(inverse) = invert(ctm) else { return };
        // The pixels of the page the picture can touch.
        let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(x, y)| apply(ctm, x, y));
        let low = |pick: fn(&(f32, f32)) -> f32| corners.iter().map(pick).fold(f32::MAX, f32::min);
        let high = |pick: fn(&(f32, f32)) -> f32| corners.iter().map(pick).fold(f32::MIN, f32::max);
        let [left, top, right, bottom] = clip.bounds;
        let x0 = (low(|p| p.0).floor().max(0.0) as usize).max(left);
        let y0 = (low(|p| p.1).floor().max(0.0) as usize).max(top);
        let x1 = (high(|p| p.0).ceil().max(0.0) as usize).min(right).min(canvas.width);
        let y1 = (high(|p| p.1).ceil().max(0.0) as usize).min(bottom).min(canvas.height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        // A picture finer than the page is first averaged down, or
        // picking single samples would lose most of them (thin strokes
        // of a scan would break up).
        let across = ctm[0].hypot(ctm[1]).max(1e-6);
        let down = ctm[2].hypot(ctm[3]).max(1e-6);
        let (nx, ny) = reduction(ctm, self.width, self.height);
        let reduced;
        let picture = if nx > 1 || ny > 1 {
            let mut smaller = self.reduced(nx.max(1), ny.max(1));
            if self.bilevel {
                smaller.embolden();
            }
            reduced = smaller;
            &reduced
        } else {
            self
        };
        let (width, height) = (picture.width as f64, picture.height as f64);
        let opacity = (paint.opacity.clamp(0.0, 1.0) * 256.0) as u32;
        // Half a pixel of the page, in the picture's terms: this much
        // beyond its edge still counts as the edge.
        let slack = 0.5 / across.min(down);
        // Where a pixel of the page falls in the picture: the two
        // samples it lies between and how near the second it is (in
        // 256ths); `None` outside the picture.
        let (max_x, max_y) = (picture.width - 1, picture.height - 1);
        let between = |place: f64, share: f64, last: usize, size: f64| -> Option<(usize, usize, u32)> {
            if share < -slack || share > 1.0 + slack {
                return None;
            }
            let place = (place * size - 0.5).clamp(0.0, last as f64);
            let first = place as usize;
            Some((first, (first + 1).min(last), ((place - first as f64) * 256.0) as u32))
        };
        let put = |canvas: &mut Canvas,
                   x: usize,
                   y: usize,
                   across: (usize, usize, u32),
                   down: (usize, usize, u32)| {
            let (color, alpha) = picture.sample(across, down, paint.color);
            let mut a = (alpha * opacity) >> 8;
            if a == 0 {
                return;
            }
            let allowed = u32::from(clip.at(x, y));
            if allowed < 255 {
                a = a * allowed / 255;
            }
            canvas.put(x, y, color, a, paint.blend);
        };
        if ctm[1] == 0.0 && ctm[2] == 0.0 {
            // Upright, as nearly every picture is: columns and rows
            // can be worked out once each.
            let columns: Vec<Option<(usize, usize, u32)>> = (x0..x1)
                .map(|x| {
                    let u = inverse[0] * (x as f64 + 0.5) + inverse[4];
                    between(u, u, max_x, width)
                })
                .collect();
            // A picture that simply covers what is beneath it, confined
            // by no shape - a scanned page, a photograph: nearly all the
            // pixels there are to draw - is written row by row straight
            // onto the page.
            let solid = picture.channels > 0
                && picture.alpha.is_none()
                && opacity >= 256
                && paint.blend == Blend::Normal
                && clip.is_rectangle();
            for y in y0..y1 {
                let v = inverse[3] * (y as f64 + 0.5) + inverse[5];
                // The picture's first row is at the top of the square.
                let Some(down) = between(1.0 - v, v, max_y, height) else { continue };
                if solid {
                    let row = &mut canvas.rgb[(y * canvas.width + x0) * 3..(y * canvas.width + x1) * 3];
                    picture.solid_row(row, &columns, down);
                    continue;
                }
                for (x, across) in (x0..x1).zip(&columns) {
                    if let Some(across) = *across {
                        put(canvas, x, y, across, down);
                    }
                }
            }
            return;
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let u = inverse[0] * px + inverse[2] * py + inverse[4];
                let v = inverse[1] * px + inverse[3] * py + inverse[5];
                if let (Some(across), Some(down)) =
                    (between(u, u, max_x, width), between(1.0 - v, v, max_y, height))
                {
                    put(canvas, x, y, across, down);
                }
            }
        }
    }

    /// One row of the page, `out` (three bytes a pixel), from a picture
    /// that has colours and no opacity of its own: for each pixel the
    /// samples it lies between across (`columns`; `None`: outside the
    /// picture, left as it is) and, the same for the whole row, `down`.
    /// What [`Picture::sample`] gives, pixel for pixel, without the
    /// questions a picture of any kind needs asked of each.
    fn solid_row(&self, out: &mut [u8], columns: &[Option<(usize, usize, u32)>], down: (usize, usize, u32)) {
        let (y0, y1, fy) = down;
        let channels = self.channels;
        let stride = self.width * channels;
        let (upper, lower) = (&self.data[y0 * stride..][..stride], &self.data[y1 * stride..][..stride]);
        let (near, far) = (256 - fy, fy);
        for (pixel, across) in out.as_chunks_mut::<3>().0.iter_mut().zip(columns) {
            let Some((x0, x1, fx)) = *across else { continue };
            let weights = [(256 - fx) * near, fx * near, (256 - fx) * far, fx * far];
            let mix = |channel: usize| {
                let (a, b) = (x0 * channels + channel, x1 * channels + channel);
                let total = u32::from(upper[a]) * weights[0]
                    + u32::from(upper[b]) * weights[1]
                    + u32::from(lower[a]) * weights[2]
                    + u32::from(lower[b]) * weights[3];
                ((total + (1 << 15)) >> 16) as u8
            };
            *pixel = if channels == 1 { [mix(0); 3] } else { [mix(0), mix(1), mix(2)] };
        }
    }

    /// The colour and opacity between samples: the four around the
    /// place, weighed by nearness.
    #[inline]
    fn sample(
        &self,
        (x0, x1, fx): (usize, usize, u32),
        (y0, y1, fy): (usize, usize, u32),
        stencil_color: [u8; 3],
    ) -> ([u8; 3], u32) {
        let weights = [(256 - fx) * (256 - fy), fx * (256 - fy), (256 - fx) * fy, fx * fy];
        let places = [y0 * self.width + x0, y0 * self.width + x1, y1 * self.width + x0, y1 * self.width + x1];
        let mix = |data: &[u8], channels: usize, channel: usize| {
            let total: u32 = places
                .iter()
                .zip(weights)
                .map(|(&at, weight)| u32::from(data[at * channels + channel]) * weight)
                .sum();
            (total + (1 << 15)) >> 16
        };
        let alpha = self.alpha.as_ref().map_or(255, |alpha| mix(alpha, 1, 0));
        let color = match self.channels {
            0 => stencil_color,
            1 => [mix(&self.data, 1, 0) as u8; 3],
            _ => [0, 1, 2].map(|channel| mix(&self.data, 3, channel) as u8),
        };
        (color, alpha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::tests::{build, stream};
    use crate::render::raster::Blend;

    fn read(objects: &[&[u8]]) -> Option<Picture> {
        read_shown(objects, None, None)
    }

    /// Read the picture that is object 2, with a JPEG decoder and the
    /// place it will be drawn at, if given.
    fn read_shown(objects: &[&[u8]], jpeg: Option<&dyn JpegDecoder>, at: Option<&Matrix>) -> Option<Picture> {
        let mut all: Vec<&[u8]> = vec![b"<< /Type /Catalog /P 2 0 R >>"];
        all.extend(objects);
        let file = File::load(build(&all)).unwrap();
        let Object::Stream(dict, start) = file.resolve(file.root().unwrap().get("P").unwrap()) else {
            panic!()
        };
        let named = |name: &str| (name == "Cs1").then_some(Space::Rgb);
        Reader { file: &file, jpeg, named: &named, at }.read(&dict, file.raw_stream(&dict, start))
    }

    /// Pretends to decode a 16 x 8 grey photograph: whole, or as small
    /// as it is allowed to make it (no less than asked, by 2, 4 or 8).
    struct Photo;

    impl JpegDecoder for Photo {
        fn decode(&self, _: &[u8]) -> Option<Pixels> {
            Some(Pixels { width: 16, height: 8, channels: 1, data: vec![100; 128] })
        }
        fn decode_at_least(&self, _: &[u8], width: u32, height: u32) -> Option<Pixels> {
            let k = [8, 4, 2].into_iter().find(|&k| 16 / k >= width && 8 / k >= height).unwrap_or(1);
            Some(Pixels {
                width: 16 / k,
                height: 8 / k,
                channels: 1,
                data: vec![100; 128 / (k * k) as usize],
            })
        }
    }

    #[test]
    fn a_photograph_shown_small_is_decoded_small() {
        let photo = stream("/Width 16 /Height 8 /ColorSpace /DeviceGray /Filter /DCTDecode", b"..");
        // Shown 4 x 2 pixels: decoded a quarter of its size each way.
        let small = read_shown(&[&photo], Some(&Photo), Some(&[4.0, 0.0, 0.0, 2.0, 0.0, 0.0])).unwrap();
        assert_eq!((small.width, small.height, small.data.len()), (4, 2, 8));
        // Shown larger than it is, or where it goes is not known: whole.
        let large = read_shown(&[&photo], Some(&Photo), Some(&[40.0, 0.0, 0.0, 20.0, 0.0, 0.0])).unwrap();
        assert_eq!((large.width, large.height), (16, 8));
        assert_eq!(read_shown(&[&photo], Some(&Photo), None).unwrap().width, 16);
        // A masked photograph keeps its size, which its mask has too.
        let masked =
            stream("/Width 16 /Height 8 /ColorSpace /DeviceGray /Filter /DCTDecode /SMask 3 0 R", b"..");
        let mask = stream("/Width 16 /Height 8 /BitsPerComponent 8 /ColorSpace /DeviceGray", &[255; 128]);
        let kept =
            read_shown(&[&masked, &mask], Some(&Photo), Some(&[4.0, 0.0, 0.0, 2.0, 0.0, 0.0])).unwrap();
        assert_eq!((kept.width, kept.alpha.map(|alpha| alpha.len())), (16, Some(128)));
    }

    #[test]
    fn a_scan_shown_small_is_counted_from_its_bits_as_it_is_read() {
        // 16 x 2, the left half black: shown 2 x 1, one black and one
        // white pixel - the black one darkened as print is.
        let scan = stream(
            "/Width 16 /Height 2 /BitsPerComponent 1 /ColorSpace /DeviceGray",
            &[0x00, 0xff, 0x00, 0xff],
        );
        let small = read_shown(&[&scan], None, Some(&[2.0, 0.0, 0.0, 1.0, 0.0, 0.0])).unwrap();
        assert_eq!((small.width, small.height, &small.data[..], small.bilevel), (2, 1, &[0, 255][..], false));
        // Not much smaller: as it was.
        let whole = read_shown(&[&scan], None, Some(&[16.0, 0.0, 0.0, 2.0, 0.0, 0.0])).unwrap();
        assert_eq!((whole.width, whole.bilevel), (16, true));
    }

    const SOLID: Paint = Paint { color: [9, 9, 9], opacity: 1.0, blend: Blend::Normal };

    #[test]
    fn a_scan_counted_from_its_bits_is_the_scan_averaged() {
        let (width, height) = (21usize, 9usize);
        let row_bytes = width.div_ceil(8);
        let rows: Vec<u8> = (0..row_bytes * height).map(|i| (i * 73 % 256) as u8).collect();
        let (_, bytes) = crate::image::to_bytes(&rows, width, height, 1, &Space::Grey).unwrap();
        for (nx, ny) in [(2, 2), (3, 4), (8, 1), (5, 3), (21, 9)] {
            assert_eq!(
                count_bits(&rows, (width, height), (nx, ny), false),
                average(&bytes, (width, height), 1, (nx, ny))
            );
            let flipped: Vec<u8> = bytes.iter().map(|value| 255 - value).collect();
            assert_eq!(
                count_bits(&rows, (width, height), (nx, ny), true),
                average(&flipped, (width, height), 1, (nx, ny)),
                "turned round, {nx} x {ny}"
            );
        }
        // Rows the data lacks count as white.
        assert_eq!(count_bits(&[0, 0], (16, 2), (16, 2), false), [128]);
        // Blocks of every width a loop is made for and wider, and
        // taller than the rows that are added up at one go.
        let (width, height) = (131usize, 530usize);
        let row_bytes = width.div_ceil(8);
        let rows: Vec<u8> = (0..row_bytes * height).map(|i| (i * 151 % 251) as u8).collect();
        let (_, bytes) = crate::image::to_bytes(&rows, width, height, 1, &Space::Grey).unwrap();
        for nx in 1..=17 {
            for ny in [1, 2, 7, 255, 256, 300, 530] {
                assert_eq!(
                    count_bits(&rows, (width, height), (nx, ny), false),
                    average(&bytes, (width, height), 1, (nx, ny)),
                    "{nx} x {ny}"
                );
            }
        }
        // Cut short in the middle of a block: the rest of it is white.
        let cut = &rows[..row_bytes * 3];
        let mut padded = bytes[..width * 3].to_vec();
        padded.resize(width * 8, 255);
        assert_eq!(count_bits(cut, (width, 8), (5, 4), false), average(&padded, (width, 8), 1, (5, 4)));
    }

    #[test]
    fn a_solid_picture_written_row_by_row_is_the_picture_drawn_pixel_by_pixel() {
        // A clip that is a shape - one that happens to leave the whole
        // page free - has every pixel asked about; a plain one lets the
        // picture be written in rows. The page must come out the same.
        let mut shape = super::super::raster::Path::default();
        shape.move_to((-100.0, -100.0));
        shape.line_to((300.0, -100.0));
        shape.line_to((-100.0, 300.0));
        shape.close();
        let (plain, shaped) = (Clip::whole(23, 17), Clip::whole(23, 17).narrowed(&shape, false));
        assert!(plain.is_rectangle() && !shaped.is_rectangle());
        for channels in [1usize, 3] {
            let data: Vec<u8> = (0..7 * 5 * channels).map(|i| (i * 37 % 256) as u8).collect();
            let picture = Picture { width: 7, height: 5, channels, data, alpha: None, bilevel: false };
            // Larger than the picture, smaller, and partly off the page.
            for ctm in [
                [23.0, 0.0, 0.0, -17.0, 0.0, 17.0],
                [5.0, 0.0, 0.0, -3.0, 2.0, 9.0],
                [30.0, 0.0, 0.0, -30.0, -9.5, 20.25],
                [11.3, 0.0, 0.0, 6.7, 3.2, 1.1],
            ] {
                let (mut rows, mut pixels) = (Canvas::new(23, 17), Canvas::new(23, 17));
                picture.draw(&mut rows, &ctm, SOLID, &plain);
                picture.draw(&mut pixels, &ctm, SOLID, &shaped);
                assert!(rows.rgb.iter().any(|&value| value != 255), "something was drawn");
                assert_eq!(rows.rgb, pixels.rgb, "{channels} channels at {ctm:?}");
            }
        }
    }

    #[test]
    fn averaging_down_matches_pixel_by_pixel() {
        // Odd sizes, so that the last blocks are short both ways.
        let (width, height) = (11, 7);
        for channels in [1, 3] {
            let data: Vec<u8> = (0..width * height * channels).map(|i| (i * 37 % 251) as u8).collect();
            for (nx, ny) in [(1, 1), (2, 2), (3, 2), (4, 3), (11, 7), (20, 20)] {
                let got = average(&data, (width, height), channels, (nx, ny));
                let mut expected = Vec::new();
                for by in 0..height.div_ceil(ny) {
                    for bx in 0..width.div_ceil(nx) {
                        for channel in 0..channels {
                            let (mut total, mut count) = (0u32, 0u32);
                            for y in by * ny..((by + 1) * ny).min(height) {
                                for x in bx * nx..((bx + 1) * nx).min(width) {
                                    total += u32::from(data[(y * width + x) * channels + channel]);
                                    count += 1;
                                }
                            }
                            expected.push(((total + count / 2) / count) as u8);
                        }
                    }
                }
                assert_eq!(got, expected, "{channels} channels, {nx} x {ny}");
            }
        }
    }

    #[test]
    fn reads_samples_masks_and_faxes() {
        let rgb = stream("/Width 2 /Height 1 /BitsPerComponent 8 /ColorSpace /Cs1", &[1, 2, 3, 4, 5, 6]);
        let picture = read(&[&rgb]).unwrap();
        assert_eq!(
            (picture.channels, &picture.data[..], &picture.alpha),
            (3, &[1, 2, 3, 4, 5, 6][..], &None)
        );
        // Sixteen bits: the coarse half. Turned round by "Decode".
        let deep = stream(
            "/Width 2 /Height 1 /BitsPerComponent 16 /ColorSpace /DeviceGray /Decode [1 0]",
            &[10, 99, 20, 99],
        );
        assert_eq!(read(&[&deep]).unwrap().data, [245, 235]);
        // A stencil paints where its bits are 0.
        let stencil = stream("/Width 4 /Height 1 /ImageMask true", &[0b0101_0000]);
        let picture = read(&[&stencil]).unwrap();
        assert_eq!((picture.channels, picture.alpha.as_deref()), (0, Some(&[255, 0, 255, 0][..])));
        // A soft mask of another size is stretched over the picture.
        let masked =
            stream("/Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray /SMask 3 0 R", &[0; 4]);
        let mask = stream("/Width 1 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray", &[255, 7]);
        assert_eq!(read(&[&masked, &mask]).unwrap().alpha.as_deref(), Some(&[255, 255, 7, 7][..]));
        // A fax: one line, 3 white, 2 black, 3 white.
        let fax = stream(
            "/Width 8 /Height 1 /BitsPerComponent 1 /ColorSpace /DeviceGray /Filter /CCITTFaxDecode /DecodeParms << /K -1 /Columns 8 >>",
            &[0b0011_0001, 0b1100_0000],
        );
        assert_eq!(read(&[&fax]).unwrap().data, [255, 255, 255, 0, 0, 255, 255, 255]);
        // A fax of longer lines than the picture is wide: their start.
        let long = stream(
            "/Width 4 /Height 2 /BitsPerComponent 1 /ColorSpace /DeviceGray /Filter /CCITTFaxDecode /DecodeParms << /K -1 /Columns 24 >>",
            &[0b0011_0001, 0b1111_1111],
        );
        assert_eq!(read(&[&long]).unwrap().data, [255, 255, 255, 0].repeat(2));
        // A photograph needs a decoder lent from outside; a format
        // nothing here reads, and data that is no picture, give none.
        let jpeg = stream("/Width 1 /Height 1 /ColorSpace /DeviceRGB /Filter /DCTDecode", b"..");
        let jpx = stream("/Width 1 /Height 1 /ColorSpace /DeviceGray /Filter /JPXDecode", b"..");
        let jbig = stream("/Width 1 /Height 1 /ColorSpace /DeviceGray /Filter /JBIG2Decode", b"..");
        assert!(read(&[&jpeg]).is_none() && read(&[&jpx]).is_none() && read(&[&jbig]).is_none());
    }

    #[test]
    fn reads_jbig2_with_the_segments_pages_share() {
        // Letters from a dictionary in a stream of its own. Black is 0
        // in the picture, though it is 1 in the JBIG2 data.
        let (globals, page, rows) = jbig2::tests::sample();
        let (width, height) = (rows[0].len(), rows.len());
        let black: Vec<bool> = rows.iter().flat_map(|row| row.bytes().map(|pixel| pixel == b'#')).collect();
        assert!(black.contains(&true) && black.contains(&false));
        let dict = format!(
            "/Width {width} /Height {height} /BitsPerComponent 1 /ColorSpace /DeviceGray \
             /Filter /JBIG2Decode /DecodeParms << /JBIG2Globals 3 0 R >>"
        );
        let shared = stream("", &globals);
        let picture = read(&[&stream(&dict, &page), &shared]).unwrap();
        assert_eq!((picture.width, picture.height, picture.channels), (width, height, 1));
        let wanted: Vec<u8> = black.iter().map(|&black| if black { 0 } else { 255 }).collect();
        assert_eq!(picture.data, wanted);
        // As a stencil: painted where the letters are.
        let dict = format!(
            "/Width {width} /Height {height} /ImageMask true \
             /Filter [/JBIG2Decode] /DecodeParms [<< /JBIG2Globals 3 0 R >>]"
        );
        let picture = read(&[&stream(&dict, &page), &shared]).unwrap();
        let wanted: Vec<u8> = black.iter().map(|&black| if black { 255 } else { 0 }).collect();
        assert_eq!(picture.alpha.as_deref(), Some(&wanted[..]));
        // Without the dictionary the letters are missing, the page is
        // still there; a picture larger than the page is white around.
        let dict = format!(
            "/Width {} /Height {} /BitsPerComponent 1 /ColorSpace /DeviceGray /Filter /JBIG2Decode",
            width + 3,
            height + 1
        );
        let picture = read(&[&stream(&dict, &page)]).unwrap();
        assert_eq!(picture.data, vec![255; (width + 3) * (height + 1)]);
    }

    #[test]
    fn draws_scaled_and_turned() {
        // Two pixels, black and white, over a page of 4 x 2: each
        // becomes 2 x 2.
        let picture =
            Picture { width: 2, height: 1, channels: 1, data: vec![0, 255], alpha: None, bilevel: false };
        let mut canvas = Canvas::new(4, 2);
        picture.draw(&mut canvas, &[4.0, 0.0, 0.0, -2.0, 0.0, 2.0], SOLID, &Clip::whole(4, 2));
        let greys: Vec<u8> = canvas.rgb.chunks(3).map(|pixel| pixel[0]).collect();
        assert_eq!(greys, [0, 64, 191, 255, 0, 64, 191, 255], "blended where they meet");
        // Four times finer than the page: averaged, not picked.
        let fine = Picture {
            width: 4,
            height: 4,
            channels: 1,
            data: [0, 255].repeat(8),
            alpha: None,
            bilevel: false,
        };
        let mut canvas = Canvas::new(1, 1);
        fine.draw(&mut canvas, &[1.0, 0.0, 0.0, -1.0, 0.0, 1.0], SOLID, &Clip::whole(1, 1));
        assert_eq!(canvas.rgb, [128; 3]);
        // A stencil takes the paint's colour; the first row is on top.
        let stencil = Picture {
            width: 1,
            height: 2,
            channels: 0,
            data: Vec::new(),
            alpha: Some(vec![255, 0]),
            bilevel: false,
        };
        let mut canvas = Canvas::new(1, 2);
        stencil.draw(&mut canvas, &[1.0, 0.0, 0.0, -2.0, 0.0, 2.0], SOLID, &Clip::whole(1, 2));
        assert_eq!(canvas.rgb, [9, 9, 9, 255, 255, 255]);
        // Outside the clip nothing lands.
        let mut canvas = Canvas::new(4, 2);
        picture.draw(
            &mut canvas,
            &[4.0, 0.0, 0.0, -2.0, 0.0, 2.0],
            SOLID,
            &Clip::whole(4, 2).narrowed(&Default::default(), false),
        );
        assert!(canvas.rgb.iter().all(|&value| value == 255));
    }
}
