//! JBIG2: how newer scanners store a black-and-white page.
//!
//! A page is a list of *segments*. Some are pictures coded pixel by
//! pixel (`generic.rs`); most of a page of print is a dictionary of
//! letter shapes and a region that says where each shape goes
//! (`symbols.rs`), which is why the format is so much smaller than the
//! fax encoding. All of it is written with one arithmetic coder
//! (`mq.rs`). Regions are put onto the page one after another, each
//! with a rule for how it meets what is there.
//!
//! In a PDF the segments come in two parts: one stream that several
//! pages share (usually dictionaries), and the page's own.
//!
//! Not read: Huffman-coded dictionaries and text, and halftones. Such
//! a segment is passed over, and what it would have drawn stays blank;
//! the rest of the page is drawn. No file among those this was tried
//! on has any.
//!
//! * `bitmap.rs` - a picture of one bit a pixel, and combining two.
//! * `mq.rs` - the arithmetic decoder; numbers coded with it.
//! * `generic.rs` - generic regions and refinement regions.
//! * `symbols.rs` - symbol dictionaries and text regions.

mod bitmap;
mod generic;
mod mq;
mod symbols;

use std::collections::HashMap;
use std::rc::Rc;

use super::ccitt;
use bitmap::{Bitmap, Op};
use generic::{Generic, Refinement, CONTEXTS, REFINEMENT_CONTEXTS, REFINEMENT_NOMINAL};
use mq::Decoder;
use symbols::Dictionary;

/// Reads numbers off the front of a run of bytes.
#[derive(Debug)]
struct Bytes<'a> {
    data: &'a [u8],
}

impl<'a> Bytes<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.data.split_at_checked(count)?;
        self.data = rest;
        Some(taken)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }

    /// A step from a pixel to another: two signed bytes, across and
    /// down.
    fn step(&mut self) -> Option<(i32, i32)> {
        Some((i32::from(self.u8()? as i8), i32::from(self.u8()? as i8)))
    }

    /// All that is left.
    fn rest(&self) -> &'a [u8] {
        self.data
    }
}

/// What stands before the data of every segment.
#[derive(Debug)]
struct Header {
    number: u32,
    kind: u8,
    /// The segments this one builds on.
    referred: Vec<u32>,
    /// How long the data is; `None` if the segment does not say.
    length: Option<usize>,
}

impl Header {
    fn read(bytes: &mut Bytes<'_>) -> Option<Self> {
        let number = bytes.u32()?;
        let flags = bytes.u8()?;
        // How many segments are named: three bits, or in the long
        // form 29, followed by a bit for each that is not needed here.
        let short = bytes.u8()?;
        let count = if short >> 5 == 7 {
            let rest = bytes.take(3)?;
            let count = u32::from_be_bytes([short & 0x1f, rest[0], rest[1], rest[2]]) as usize;
            bytes.take((count + 8) / 8)?;
            count
        } else {
            usize::from(short >> 5)
        };
        // A name is as long as this segment's own number needs.
        let size = if number <= 256 {
            1
        } else if number <= 65_536 {
            2
        } else {
            4
        };
        let mut names = Bytes::new(bytes.take(count.checked_mul(size)?)?);
        let referred = (0..count)
            .map_while(|_| match size {
                1 => names.u8().map(u32::from),
                2 => names.u16().map(u32::from),
                _ => names.u32(),
            })
            .collect();
        // The page it belongs to: not needed, a PDF stream is one page.
        bytes.take(if flags & 0x40 != 0 { 4 } else { 1 })?;
        let length = bytes.u32()?;
        Some(Self {
            number,
            kind: flags & 0x3f,
            referred,
            length: (length != u32::MAX).then_some(length as usize),
        })
    }
}

/// Where a region goes on the page, and how.
#[derive(Debug, Clone, Copy)]
struct Place {
    width: usize,
    height: usize,
    x: i64,
    y: i64,
    op: Op,
}

impl Place {
    fn read(bytes: &mut Bytes<'_>) -> Option<Self> {
        let (width, height) = (bytes.u32()? as usize, bytes.u32()? as usize);
        let (x, y) = (i64::from(bytes.u32()?), i64::from(bytes.u32()?));
        let op = Op::from_code(bytes.u8()? & 7).unwrap_or(Op::Or);
        Some(Self { width, height, x, y, op })
    }
}

/// What a segment leaves for later ones to build on.
#[derive(Debug)]
enum Stored {
    Symbols(Rc<Dictionary>),
    /// A region kept aside, not put on the page.
    Region(Bitmap),
}

#[derive(Debug)]
struct Page {
    bitmap: Bitmap,
    /// The height was not said: the page grows as regions arrive.
    grows: bool,
    /// What is not drawn on is black, not white.
    black: bool,
}

/// The decoding of one page.
#[derive(Debug)]
struct Document {
    stored: HashMap<u32, Stored>,
    page: Option<Page>,
    /// The size to give the page if the data does not say.
    size: (usize, usize),
    ended: bool,
}

impl Document {
    /// Decode a run of segments.
    fn read(&mut self, data: &[u8]) {
        let mut bytes = Bytes::new(data);
        while !self.ended {
            let Some(header) = Header::read(&mut bytes) else { break };
            let left = bytes.rest();
            let mut rows = None;
            let body = match header.length {
                // A segment cut short is decoded as far as it goes.
                Some(length) => bytes.take(length.min(left.len())).unwrap_or(&[]),
                None => {
                    // Only a generic region may leave its length out:
                    // it then runs to the mark that ends its data, and
                    // the number of its rows follows.
                    // (The mark cannot come within arithmetic data;
                    // the adaptive pixels before it are stepped over.)
                    let flags = left.get(17).copied().unwrap_or(0);
                    let (mark, start): (&[u8], usize) = match (flags & 1, flags >> 1 & 3) {
                        (1, _) => (&[0, 0], 18),
                        (_, 0) => (&[0xff, 0xac], 26),
                        _ => (&[0xff, 0xac], 20),
                    };
                    let end =
                        left.get(start..).and_then(|coded| coded.windows(2).position(|pair| pair == mark));
                    let length = end.map_or(left.len(), |end| start + end + 2);
                    let body = bytes.take(length).unwrap_or(&[]);
                    rows = bytes.u32().map(|rows| rows as usize);
                    body
                }
            };
            // A segment that cannot be read is passed over.
            let _ = self.segment(&header, body, rows);
        }
    }

    fn segment(&mut self, header: &Header, body: &[u8], rows: Option<usize>) -> Option<()> {
        // Whether the region goes on the page or is kept aside.
        let aside = matches!(header.kind, 4 | 20 | 36 | 40);
        let mut bytes = Bytes::new(body);
        match header.kind {
            0 => {
                let inputs: Vec<Rc<Dictionary>> = self.dictionaries(header);
                let dictionary = symbols::dictionary(body, &inputs)?;
                self.stored.insert(header.number, Stored::Symbols(Rc::new(dictionary)));
            }
            4 | 6 | 7 => {
                let place = Place::read(&mut bytes)?;
                let symbols: Vec<Rc<Bitmap>> = self
                    .dictionaries(header)
                    .iter()
                    .flat_map(|dictionary| dictionary.symbols.iter().cloned())
                    .collect();
                let region = symbols::text_region(bytes.rest(), place.width, place.height, &symbols)?;
                self.put(header, aside, region, place);
            }
            36 | 38 | 39 => {
                let mut place = Place::read(&mut bytes)?;
                if let Some(rows) = rows {
                    place.height = place.height.min(rows);
                }
                // Rows below the foot of the page are not seen: they
                // need not be decoded.
                if let (false, Some(Page { bitmap, grows: false, .. })) = (aside, &self.page) {
                    let seen = (bitmap.height as i64).saturating_sub(place.y).max(0) as usize;
                    place.height = place.height.min(seen);
                }
                let flags = bytes.u8()?;
                let region = if flags & 1 != 0 {
                    fax(bytes.rest(), place.width, place.height)?
                } else {
                    let template = flags >> 1 & 3;
                    let mut how = Generic { typical: flags & 8 != 0, ..Generic::nominal(template) };
                    // A wider set of adaptive pixels, which nothing
                    // writes, is not read.
                    if flags & 0x10 != 0 {
                        return None;
                    }
                    for at in how.at.iter_mut().take(if template == 0 { 4 } else { 1 }) {
                        *at = bytes.step()?;
                    }
                    let mut coder = Decoder::new(bytes.rest());
                    how.decode(&mut coder, &mut vec![0; CONTEXTS], place.width, place.height)?
                };
                self.put(header, aside, region, place);
            }
            40 | 42 | 43 => {
                let place = Place::read(&mut bytes)?;
                let flags = bytes.u8()?;
                let template = flags & 1;
                let mut at = REFINEMENT_NOMINAL;
                if template == 0 {
                    for pair in &mut at {
                        *pair = bytes.step()?;
                    }
                }
                // What is corrected: a region kept aside, or what the
                // page has in this place.
                let named = header.referred.iter().find_map(|number| match self.stored.get(number) {
                    Some(Stored::Region(region)) => Some(region),
                    _ => None,
                });
                let from_page;
                let reference = match named {
                    Some(region) => region,
                    None => {
                        let mut copy = Bitmap::new(place.width, place.height)?;
                        copy.combine(&self.page.as_ref()?.bitmap, -place.x, -place.y, Op::Replace);
                        from_page = copy;
                        &from_page
                    }
                };
                let how = Refinement { template, at, typical: flags & 2 != 0, reference, dx: 0, dy: 0 };
                let mut coder = Decoder::new(bytes.rest());
                let region =
                    how.decode(&mut coder, &mut vec![0; REFINEMENT_CONTEXTS], place.width, place.height)?;
                self.put(header, aside, region, place);
            }
            48 => {
                // Only the first counts: a PDF stream is one page.
                if self.page.is_some() {
                    return None;
                }
                let (width, height) = (bytes.u32()?, bytes.u32()?);
                bytes.take(8)?;
                let black = bytes.u8()? & 4 != 0;
                let grows = height == u32::MAX;
                let mut bitmap = Bitmap::new(width as usize, if grows { 0 } else { height as usize })?;
                if black {
                    bitmap.blacken();
                }
                self.page = Some(Page { bitmap, grows, black });
            }
            // The end of a stripe says how far down the page has come.
            50 => {
                let row = bytes.u32()? as usize;
                if let Some(page) = &mut self.page {
                    if page.grows {
                        page.bitmap.grow(row.checked_add(1)?, page.black);
                    }
                }
            }
            // The end of the page, or of the file.
            49 | 51 => self.ended = true,
            // Pattern dictionaries and halftones (16, 20, 22, 23) are
            // not read; tables of codes (53) are for the Huffman
            // kinds; the rest (profiles, comments) draw nothing.
            _ => {}
        }
        Some(())
    }

    /// The dictionaries a segment names, in the order it names them.
    fn dictionaries(&self, header: &Header) -> Vec<Rc<Dictionary>> {
        let named = header.referred.iter().filter_map(|number| match self.stored.get(number) {
            Some(Stored::Symbols(dictionary)) => Some(Rc::clone(dictionary)),
            _ => None,
        });
        named.collect()
    }

    /// Keep a decoded region aside, or put it on the page.
    fn put(&mut self, header: &Header, aside: bool, region: Bitmap, place: Place) {
        if aside {
            self.stored.insert(header.number, Stored::Region(region));
            return;
        }
        if self.page.is_none() {
            // No word about the page: the size the PDF gives.
            let Some(bitmap) = Bitmap::new(self.size.0, self.size.1) else { return };
            self.page = Some(Page { bitmap, grows: false, black: false });
        }
        let Some(page) = &mut self.page else { return };
        if page.grows {
            let foot = place.y.saturating_add(region.height as i64).max(0) as usize;
            if !page.bitmap.grow(foot, page.black) {
                return;
            }
        }
        page.bitmap.combine(&region, place.x, place.y, place.op);
    }
}

/// A generic region written with the fax encoding (Group 4) in place
/// of the arithmetic coder.
fn fax(data: &[u8], width: usize, height: usize) -> Option<Bitmap> {
    let mut bitmap = Bitmap::new(width, height)?;
    // The fax decoder takes lines up to this wide.
    if width == 0 || width > 1 << 16 {
        return None;
    }
    let params =
        ccitt::Params { k: -1, columns: width, width, rows: height, byte_align: false, black_is_1: true };
    let rows = ccitt::decode(data, &params);
    let count = rows.len().min(bitmap.data.len());
    bitmap.data[..count].copy_from_slice(&rows[..count]);
    Some(bitmap)
}

/// Decode a page: the segments the pages share (may be empty), then
/// the page's own. `size`: the width and height to take if the data
/// does not say. `None` if nothing was drawn at all.
pub(crate) fn page(globals: &[u8], data: &[u8], size: (usize, usize)) -> Option<Bitmap> {
    let mut document = Document { stored: HashMap::new(), page: None, size, ended: false };
    document.read(globals);
    // An end written in the shared part does not end the page.
    document.ended = false;
    document.read(data);
    document.page.map(|page| page.bitmap)
}

/// Decode a page into the samples of a PDF picture: rows of `width`
/// pixels, one bit each, padded to whole bytes, where - the other way
/// round from JBIG2 itself - a set bit is white. Always `height` rows:
/// what the data does not give is white. `None` if the data has no
/// page at all.
pub(crate) fn decode(globals: &[u8], data: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let bitmap = page(globals, data, (width, height))?;
    let stride = width.div_ceil(8);
    let mut out = vec![0xff; stride * height];
    let padding = if width.is_multiple_of(8) { 0 } else { 0xff >> (width % 8) };
    if stride > 0 && bitmap.stride > 0 {
        for (to, from) in out.chunks_exact_mut(stride).zip(bitmap.data.chunks_exact(bitmap.stride)) {
            // Past the right edge of a narrower page the bits are 0,
            // which turns to white.
            to.iter_mut().zip(from).for_each(|(to, from)| *to = !from);
            // Of a wider page, nothing is left in the padding.
            to[stride - 1] |= padding;
        }
    }
    Some(out)
}

/// Decode a page as JBIG2 itself has it: the width, the height, and
/// rows of pixels padded to whole bytes, a set bit black.
pub(crate) fn decode_plain(globals: &[u8], data: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let bitmap = page(globals, data, (0, 0))?;
    Some((bitmap.width, bitmap.height, bitmap.data))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::bitmap::{drawn, noise};
    use super::mq::Encoder;
    use super::symbols::encode::{self, Instance, Shape};
    use super::symbols::tests::{expected, letters, region};
    use super::*;

    /// A segment: its number, its kind, the segments it names and its
    /// data.
    fn segment(number: u32, kind: u8, referred: &[u32], body: &[u8]) -> Vec<u8> {
        let mut out = number.to_be_bytes().to_vec();
        out.push(kind);
        if referred.len() <= 4 {
            out.push((referred.len() as u8) << 5);
        } else {
            out.extend((0xe000_0000 | referred.len() as u32).to_be_bytes());
            out.extend(vec![0; (referred.len() + 8) / 8]);
        }
        for &name in referred {
            match number {
                ..=256 => out.push(name as u8),
                257..=65_536 => out.extend((name as u16).to_be_bytes()),
                _ => out.extend(name.to_be_bytes()),
            }
        }
        out.push(1);
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(body);
        out
    }

    fn page_info(width: u32, height: u32, black: bool) -> Vec<u8> {
        let mut body = [width.to_be_bytes(), height.to_be_bytes(), [0; 4], [0; 4]].concat();
        body.extend([u8::from(black) << 2, 0, 0]);
        segment(0, 48, &[], &body)
    }

    /// The place of a region, as its segment begins.
    fn place(width: usize, height: usize, x: u32, y: u32, op: u8) -> Vec<u8> {
        let mut out = [(width as u32).to_be_bytes(), (height as u32).to_be_bytes()].concat();
        out.extend([x.to_be_bytes(), y.to_be_bytes()].concat());
        out.push(op);
        out
    }

    /// The data of a generic region segment.
    fn generic_region(how: &Generic, picture: &Bitmap, x: u32, y: u32, op: u8) -> Vec<u8> {
        let mut out = place(picture.width, picture.height, x, y, op);
        out.push(how.template << 1 | u8::from(how.typical) << 3);
        let pairs = if how.template == 0 { 4 } else { 1 };
        out.extend(how.at[..pairs].iter().flat_map(|&(x, y)| [x as u8, y as u8]));
        let mut coder = Encoder::new();
        how.encode(&mut coder, &mut vec![0; CONTEXTS], picture);
        out.extend(coder.finish());
        out
    }

    /// The data of a refinement region segment.
    fn refinement_region(how: &Refinement<'_>, picture: &Bitmap, x: u32, y: u32, op: u8) -> Vec<u8> {
        let mut out = place(picture.width, picture.height, x, y, op);
        out.push(how.template | u8::from(how.typical) << 1);
        if how.template == 0 {
            out.extend(how.at.iter().flat_map(|&(x, y)| [x as u8, y as u8]));
        }
        let mut coder = Encoder::new();
        how.encode(&mut coder, &mut vec![0; REFINEMENT_CONTEXTS], picture);
        out.extend(coder.finish());
        out
    }

    fn plain(shapes: &[Rc<Bitmap>]) -> Vec<Shape> {
        shapes.iter().map(|shape| Shape::Plain((**shape).clone())).collect()
    }

    /// A small page of letters: the part pages share (a dictionary),
    /// the page's own part, and what it looks like.
    pub(crate) fn sample() -> (Vec<u8>, Vec<u8>, Vec<&'static str>) {
        let letters = letters();
        let (dictionary, _) = encode::dictionary(
            &Generic::nominal(0),
            (0, REFINEMENT_NOMINAL),
            &[],
            &plain(&letters),
            &[true; 5],
        );
        let globals = segment(1, 0, &[], &dictionary);
        let instances = [Instance::plain(0, 1, 2), Instance::plain(1, 7, 1), Instance::plain(2, 14, 1)];
        let mut text = place(16, 7, 2, 1, 0);
        text.extend(encode::text_region(&region(&letters, 16, 7), &instances));
        let page = [page_info(19, 8, false), segment(2, 6, &[1], &text), segment(3, 49, &[], &[])].concat();
        let looks = vec![
            "...................",
            "...................",
            "..........###...#..",
            "...#..#..#...#..#..",
            "...####..#####..#..",
            "...#..#..#......#..",
            "..........###...#..",
            "...................",
        ];
        (globals, page, looks)
    }

    #[test]
    fn a_page_of_letters() {
        let (globals, data, looks) = sample();
        assert_eq!(page(&globals, &data, (0, 0)), Some(drawn(&looks)));
        // As PDF samples: white is 1; cut or padded to the size asked.
        let rows = decode(&globals, &data, 21, 5).unwrap();
        assert_eq!(rows.len(), 3 * 5);
        assert_eq!(rows[3 * 3..3 * 4], [!0b0001_0010, !0b0100_0100, !0b1000_0000]);
        assert_eq!(decode(&globals, &data, 3, 10).unwrap(), [0xff; 10]);
        assert_eq!(decode(&globals, &data, 0, 0).unwrap(), []);
        assert_eq!(decode_plain(&globals, &data).unwrap().0, 19);
        // Nothing that is a page.
        assert_eq!(decode(&globals, &[], 4, 4), None);
        assert_eq!(decode(&globals, b"not JBIG2 at all, only some words", 4, 4), None);
    }

    #[test]
    fn regions_meet_the_page_each_in_its_way() {
        let how = Generic { typical: true, ..Generic::nominal(0) };
        let (first, second, third) = (noise(20, 10, 1), noise(17, 9, 2), noise(15, 12, 3));
        for (black, ops) in [(false, [0, 2, 4]), (true, [1, 3, 2]), (false, [7, 0, 1])] {
            let mut data = page_info(40, 30, black);
            data.extend(segment(1, 38, &[], &generic_region(&how, &first, 3, 2, ops[0])));
            data.extend(segment(2, 39, &[], &generic_region(&Generic::nominal(3), &second, 10, 5, ops[1])));
            // Partly below and right of the page.
            data.extend(segment(3, 38, &[], &generic_region(&Generic::nominal(2), &third, 30, 25, ops[2])));
            // A kind of segment that is not read, and one unheard of.
            data.extend(segment(4, 22, &[], &[1, 2, 3]));
            data.extend(segment(5, 60, &[], &[]));
            data.extend(segment(6, 49, &[], &[]));
            // After the end of the page nothing counts.
            data.extend(segment(7, 38, &[], &generic_region(&how, &first, 0, 0, 0)));
            let mut wanted = Bitmap::new(40, 30).unwrap();
            if black {
                wanted.blacken();
            }
            for (picture, x, y, op) in
                [(&first, 3, 2, ops[0]), (&second, 10, 5, ops[1]), (&third, 30, 25, ops[2])]
            {
                wanted.combine(picture, x, y, Op::from_code(op).unwrap_or(Op::Or));
            }
            assert_eq!(page(&[], &data, (0, 0)), Some(wanted), "{black} {ops:?}");
        }
    }

    #[test]
    fn dictionaries_build_on_dictionaries() {
        // The shared part has letters; the page adds two, passes on
        // one of them and three of the shared, and a third dictionary
        // makes shapes out of those. The text uses all of it. Segment
        // numbers above 256 are named with two bytes.
        let letters = letters();
        let nominal = (0, REFINEMENT_NOMINAL);
        let (shared, _) =
            encode::dictionary(&Generic::nominal(1), nominal, &[], &plain(&letters), &[true; 5]);
        let globals = segment(1, 0, &[], &shared);
        let own = [Shape::Plain(noise(6, 6, 1)), Shape::Plain(noise(4, 6, 2))];
        let kept = [true, false, true, true, false, false, true];
        let (second, all) = encode::dictionary(&Generic::nominal(0), nominal, &letters, &own, &kept);
        let passed: Vec<Rc<Bitmap>> =
            all.iter().zip(kept).filter(|(_, kept)| *kept).map(|(symbol, _)| symbol.clone()).collect();
        let made = [
            Shape::Corrected(noise(7, 6, 5), 3, 1, 0),
            Shape::Composed(12, 7, vec![Instance::plain(0, 0, 0), Instance::plain(4, 5, 1)]),
        ];
        let (third, all) = encode::dictionary(&Generic::nominal(0), nominal, &passed, &made, &[true; 6]);
        // The text names the shared letters, then the third.
        let symbols: Vec<Rc<Bitmap>> = letters.iter().chain(&all).cloned().collect();
        let instances: Vec<Instance> = (0..symbols.len())
            .map(|id| Instance::plain(id, 2 + 13 * (id as i64 % 5), 1 + 9 * (id as i64 / 5)))
            .collect();
        let text = region(&symbols, 70, 30);
        let mut body = place(70, 30, 5, 4, 0);
        body.extend(encode::text_region(&text, &instances));
        let data = [
            page_info(80, 40, false),
            segment(300, 0, &[1], &second),
            segment(301, 0, &[300], &third),
            segment(302, 6, &[1, 301], &body),
        ]
        .concat();
        let mut wanted = Bitmap::new(80, 40).unwrap();
        wanted.combine(&expected(&text, &instances), 5, 4, Op::Or);
        assert_eq!(page(&globals, &data, (0, 0)), Some(wanted));
    }

    #[test]
    fn many_dictionaries_are_named_in_the_long_form() {
        let letters = letters();
        let nominal = (0, REFINEMENT_NOMINAL);
        let mut data = page_info(40, 10, false);
        for (index, letter) in letters.iter().enumerate() {
            let (one, _) = encode::dictionary(
                &Generic::nominal(0),
                nominal,
                &[],
                &plain(std::slice::from_ref(letter)),
                &[true],
            );
            data.extend(segment(index as u32 + 1, 0, &[], &one));
        }
        let instances: Vec<Instance> = (0..5).map(|id| Instance::plain(4 - id, 8 * id as i64, 1)).collect();
        // Named in another order than they came.
        let order = [3, 1, 5, 2, 4];
        let symbols: Vec<Rc<Bitmap>> = order.iter().map(|&number| letters[number - 1].clone()).collect();
        let text = region(&symbols, 40, 10);
        let mut body = place(40, 10, 0, 0, 0);
        body.extend(encode::text_region(&text, &instances));
        data.extend(segment(9, 7, &order.map(|number| number as u32), &body));
        assert_eq!(page(&[], &data, (0, 0)), Some(expected(&text, &instances)));
    }

    #[test]
    fn regions_are_corrected() {
        let before = noise(24, 16, 4);
        let mut after = before.clone();
        after.data[5] ^= 0x3c;
        after.data[20] ^= 0x81;
        let how = Generic::nominal(0);
        for template in 0..2 {
            // A region kept aside, and its correction put on the page.
            let refinement = Refinement {
                template,
                at: REFINEMENT_NOMINAL,
                typical: true,
                reference: &before,
                dx: 0,
                dy: 0,
            };
            let data = [
                page_info(30, 20, false),
                segment(1, 36, &[], &generic_region(&how, &before, 0, 0, 0)),
                segment(2, 42, &[1], &refinement_region(&refinement, &after, 4, 3, 0)),
            ]
            .concat();
            let mut wanted = Bitmap::new(30, 20).unwrap();
            wanted.combine(&after, 4, 3, Op::Or);
            assert_eq!(page(&[], &data, (0, 0)), Some(wanted.clone()), "template {template}");
            // The same, correcting what is on the page already.
            let refinement = Refinement { at: [(-2, 0), (1, -1)], typical: false, ..refinement };
            let data = [
                page_info(30, 20, false),
                segment(1, 38, &[], &generic_region(&how, &before, 4, 3, 0)),
                segment(2, 43, &[], &refinement_region(&refinement, &after, 4, 3, 4)),
            ]
            .concat();
            assert_eq!(page(&[], &data, (0, 0)), Some(wanted), "template {template}");
        }
    }

    #[test]
    fn a_page_and_a_region_of_unknown_length() {
        // The page does not say its height, the region not how long
        // its data is: the rows it has are counted after its data.
        let picture = noise(20, 9, 6);
        let how = Generic::nominal(1);
        let mut body = generic_region(&how, &picture, 2, 3, 0);
        // The region claims more rows than it has.
        body[7] += 30;
        let mut region = segment(1, 38, &[], &body);
        let length = region.len() - body.len() - 4;
        region[length..length + 4].copy_from_slice(&[0xff; 4]);
        region.extend(9u32.to_be_bytes());
        let stripe_end = segment(2, 50, &[], &15u32.to_be_bytes());
        let data = [page_info(30, u32::MAX, false), region, stripe_end, segment(3, 49, &[], &[])].concat();
        let mut wanted = Bitmap::new(30, 16).unwrap();
        wanted.combine(&picture, 2, 3, Op::Or);
        assert_eq!(page(&[], &data, (0, 0)), Some(wanted));
    }

    #[test]
    fn a_region_in_the_fax_encoding() {
        // One line: 3 white, 2 black, 3 white.
        let mut body = place(8, 1, 1, 1, 0);
        body.extend([1, 0b0011_0001, 0b1100_0000]);
        let data = [page_info(10, 3, false), segment(1, 38, &[], &body)].concat();
        assert_eq!(page(&[], &data, (0, 0)), Some(drawn(&["..........", "....##....", ".........."])));
    }

    #[test]
    fn a_page_without_its_own_size_takes_the_one_given() {
        let picture = noise(6, 4, 2);
        let data = segment(1, 38, &[], &generic_region(&Generic::nominal(0), &picture, 1, 1, 0));
        let mut wanted = Bitmap::new(9, 7).unwrap();
        wanted.combine(&picture, 1, 1, Op::Or);
        assert_eq!(page(&[], &data, (9, 7)), Some(wanted));
    }

    #[test]
    fn what_is_too_large_is_refused() {
        // A page of a million pixels each way.
        assert_eq!(page(&[], &page_info(1_000_000, 1_000_000, false), (0, 0)), None);
        // A region like that on a small page: passed over.
        let mut body = generic_region(&Generic::nominal(0), &noise(6, 4, 2), 0, 0, 0);
        body[..8].copy_from_slice(&[0, 0x0f, 0, 0, 0, 0x0f, 0, 0]);
        let data = [page_info(8, 8, false), segment(1, 36, &[], &body)].concat();
        assert_eq!(page(&[], &data, (0, 0)), Bitmap::new(8, 8));
        // A segment that names more segments than there is data.
        let mut header = segment(1, 0, &[], &[]);
        header[5..6].copy_from_slice(&[0xff]);
        header.extend([0xff; 3]);
        assert_eq!(page(&[], &header, (0, 0)), None);
    }

    #[test]
    fn damaged_pages_do_not_fail() {
        // Every kind of segment that is read, in one page.
        let (globals, mut data, _) = sample();
        data.truncate(data.len() - 11);
        let before = noise(12, 9, 4);
        let how = Generic { typical: true, ..Generic::nominal(2) };
        let refinement = Refinement {
            template: 0,
            at: REFINEMENT_NOMINAL,
            typical: true,
            reference: &before,
            dx: 0,
            dy: 0,
        };
        let letters = letters();
        let made = [Shape::Composed(12, 7, vec![Instance::plain(0, 0, 0), Instance::plain(4, 5, 1)])];
        let (second, _) =
            encode::dictionary(&Generic::nominal(0), (1, REFINEMENT_NOMINAL), &letters, &made, &[true; 6]);
        let mut fax = place(8, 1, 1, 1, 0);
        fax.extend([1, 0b0011_0001, 0b1100_0000]);
        data.extend(segment(4, 36, &[], &generic_region(&how, &before, 0, 0, 0)));
        data.extend(segment(5, 42, &[4], &refinement_region(&refinement, &noise(12, 9, 5), 4, 3, 2)));
        data.extend(segment(6, 43, &[], &refinement_region(&refinement, &before, 1, 0, 4)));
        data.extend(segment(7, 0, &[1], &second));
        data.extend(segment(8, 39, &[], &fax));
        data.extend(segment(9, 50, &[], &7u32.to_be_bytes()));
        data.extend(segment(10, 49, &[], &[]));
        assert!(page(&globals, &data, (0, 0)).is_some());
        for length in 0..data.len() {
            let _ = page(&globals, &data[..length], (19, 8));
            let _ = decode(&globals[..length.min(globals.len())], &data, 19, 8);
        }
        for at in 0..data.len() {
            for change in [0x01, 0x10, 0x80, 0xff] {
                let mut damaged = data.clone();
                damaged[at] ^= change;
                let _ = page(&globals, &damaged, (19, 8));
            }
        }
        for at in 0..globals.len() {
            let mut damaged = globals.clone();
            damaged[at] ^= 0xff;
            let _ = page(&damaged, &data, (19, 8));
        }
    }
}
