//! Pictures: reading their samples and laying them on the page.

use std::rc::Rc;

use crate::colour::Space;
use crate::file::File;
use crate::filter;
use crate::matrix::{apply, invert, Matrix};
use crate::object::{Dict, Object};

use super::ccitt;
use super::raster::{Canvas, Clip, Paint};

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
}

impl Reader<'_> {
    /// Read a picture from its dictionary and its data as stored.
    pub fn read(&self, dict: &Dict, stored: Vec<u8>) -> Option<Picture> {
        self.read_at(dict, stored, 0)
    }

    fn read_at(&self, dict: &Dict, stored: Vec<u8>, depth: u32) -> Option<Picture> {
        let file = self.file;
        let int = |key: &str| file.value(dict, key).as_int().and_then(|value| usize::try_from(value).ok());
        let (width, height) = (int("Width")?, int("Height")?);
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
                let mut decoded = self.jpeg?.decode(&data)?;
                let channels = usize::from(decoded.channels);
                let fits = (decoded.width as usize, decoded.height as usize) == (width, height);
                if !fits || decoded.data.len() != width * height * channels {
                    return None;
                }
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
                    rows: height,
                    byte_align: flag("EncodedByteAlign"),
                    black_is_1: flag("BlackIs1"),
                };
                bits = 1;
                let rows = ccitt::decode(&data, &fax);
                self.samples(dict, &rows, fax.columns.min(width), width, height, bits, stencil)?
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

impl Picture {
    /// The picture with every `nx` x `ny` pixels averaged into one.
    fn reduced(&self, nx: usize, ny: usize) -> Picture {
        let (width, height) = (self.width.div_ceil(nx), self.height.div_ceil(ny));
        let average = |data: &[u8], channels: usize| {
            let mut out = Vec::with_capacity(width * height * channels);
            let mut sums = vec![0u32; width * channels];
            for block in 0..height {
                sums.fill(0);
                let rows = (block * ny)..((block + 1) * ny).min(self.height);
                for y in rows.clone() {
                    let row = &data[y * self.width * channels..][..self.width * channels];
                    // Each sum takes the next `nx` pixels of the row.
                    for (sum, group) in sums.chunks_exact_mut(channels).zip(row.chunks(nx * channels)) {
                        if channels == 1 {
                            sum[0] += group.iter().map(|&value| u32::from(value)).sum::<u32>();
                        } else {
                            for pixel in group.chunks_exact(channels) {
                                for (sum, &value) in sum.iter_mut().zip(pixel) {
                                    *sum += u32::from(value);
                                }
                            }
                        }
                    }
                }
                for (x, sum) in sums.chunks_exact(channels).enumerate() {
                    let columns = ((x + 1) * nx).min(self.width) - x * nx;
                    let count = (columns * rows.len()) as u32;
                    out.extend(sum.iter().map(|&total| ((total + count / 2) / count) as u8));
                }
            }
            out
        };
        Picture {
            width,
            height,
            channels: self.channels,
            data: if self.channels > 0 { average(&self.data, self.channels) } else { Vec::new() },
            alpha: self.alpha.as_ref().map(|alpha| average(alpha, 1)),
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
        let (nx, ny) = ((self.width as f64 / across) as usize, (self.height as f64 / down) as usize);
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
            for y in y0..y1 {
                let v = inverse[3] * (y as f64 + 0.5) + inverse[5];
                // The picture's first row is at the top of the square.
                let Some(down) = between(1.0 - v, v, max_y, height) else { continue };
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
        let mut all: Vec<&[u8]> = vec![b"<< /Type /Catalog /P 2 0 R >>"];
        all.extend(objects);
        let file = File::load(build(&all)).unwrap();
        let Object::Stream(dict, start) = file.resolve(file.root().unwrap().get("P").unwrap()) else {
            panic!()
        };
        let named = |name: &str| (name == "Cs1").then_some(Space::Rgb);
        Reader { file: &file, jpeg: None, named: &named }.read(&dict, file.raw_stream(&dict, start))
    }

    const SOLID: Paint = Paint { color: [9, 9, 9], opacity: 1.0, blend: Blend::Normal };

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
        // Formats nothing here reads.
        let jpeg = stream("/Width 1 /Height 1 /ColorSpace /DeviceRGB /Filter /DCTDecode", b"..");
        let jbig = stream("/Width 1 /Height 1 /ColorSpace /DeviceGray /Filter /JBIG2Decode", b"..");
        assert!(read(&[&jpeg]).is_none() && read(&[&jbig]).is_none());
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
