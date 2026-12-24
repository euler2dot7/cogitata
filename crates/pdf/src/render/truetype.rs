//! TrueType fonts: glyph outlines and character maps.
//!
//! A TrueType file is a set of tables. The ones read here: `head` and
//! `maxp` (sizes), `loca` and `glyf` (where each glyph is, and its
//! outline as points on and off quadratic curves), `cmap` (which glyph
//! a character has), `hhea` and `hmtx` (how wide glyphs are). Hinting
//! instructions are not run: at the sizes of a screen today, smooth
//! edges do better without.

use std::rc::Rc;

use crate::matrix::Matrix;

use super::outline::Outline;

/// Glyphs made of other glyphs nest at most this deep.
const MAX_PARTS_DEPTH: u32 = 6;
/// And have at most this many parts in all, those of their parts included.
const MAX_PARTS: u32 = 512;

#[derive(Debug)]
pub(crate) struct TrueType {
    data: Rc<[u8]>,
    glyf: usize,
    loca: usize,
    /// `loca` holds 32-bit offsets (otherwise 16-bit, halved).
    long_offsets: bool,
    glyphs: u32,
    units_per_em: f32,
    /// Character maps: platform, encoding, where.
    maps: Vec<(u16, u16, usize)>,
    /// The table of widths and how many glyphs have one of their own.
    widths: Option<(usize, u32)>,
    /// The `CFF ` table: an OpenType font with outlines of that kind.
    cff: Option<(usize, usize)>,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    u16_at(data, at).map(|value| value as i16)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

impl TrueType {
    /// How large the font file is.
    pub fn bytes(&self) -> usize {
        self.data.len()
    }

    /// Read a font file's tables. `None` if it is not a font with
    /// glyphs to draw (outlines of either kind).
    pub fn parse(data: Rc<[u8]>) -> Option<Self> {
        // A collection of fonts: take the first.
        let base = if data.get(..4)? == b"ttcf" { u32_at(&data, 12)? as usize } else { 0 };
        let count = usize::from(u16_at(&data, base + 4)?);
        let table = |tag: &[u8; 4]| -> Option<(usize, usize)> {
            (0..count.min(128)).map(|index| base + 12 + index * 16).find_map(|record| {
                (data.get(record..record + 4)? == tag).then(|| {
                    Some((u32_at(&data, record + 8)? as usize, u32_at(&data, record + 12)? as usize))
                })?
            })
        };
        let cff = table(b"CFF ")
            .filter(|&(at, length)| at.checked_add(length).is_some_and(|end| end <= data.len()));
        let head = table(b"head").map(|(at, _)| at);
        let outlines = table(b"glyf").zip(table(b"loca")).map(|((glyf, _), (loca, _))| (glyf, loca));
        if outlines.is_none() && cff.is_none() {
            return None;
        }
        let mut maps = Vec::new();
        if let Some((cmap, _)) = table(b"cmap") {
            for index in 0..usize::from(u16_at(&data, cmap + 2).unwrap_or(0)).min(32) {
                let record = cmap + 4 + index * 8;
                if let (Some(platform), Some(encoding), Some(offset)) =
                    (u16_at(&data, record), u16_at(&data, record + 2), u32_at(&data, record + 4))
                {
                    maps.push((platform, encoding, cmap + offset as usize));
                }
            }
        }
        let widths = table(b"hmtx")
            .zip(table(b"hhea"))
            .and_then(|((hmtx, _), (hhea, _))| Some((hmtx, u32::from(u16_at(&data, hhea + 34)?))))
            .filter(|&(_, count)| count > 0);
        let (glyf, loca) = outlines.unwrap_or((0, 0));
        Some(Self {
            glyf,
            loca,
            long_offsets: head.and_then(|head| i16_at(&data, head + 50)) == Some(1),
            glyphs: table(b"maxp").and_then(|(maxp, _)| u16_at(&data, maxp + 4)).map_or(0, u32::from),
            units_per_em: head
                .and_then(|head| u16_at(&data, head + 18))
                .filter(|&u| u > 0)
                .map_or(1000.0, f32::from),
            maps,
            widths,
            cff,
            data,
        })
    }

    /// The font's outlines in the other format, if it has those.
    pub fn cff(&self) -> Option<&[u8]> {
        self.cff.map(|(at, length)| &self.data[at..at + length])
    }

    /// Whether the glyphs are in the format read here.
    pub fn has_outlines(&self) -> bool {
        self.glyf != 0
    }

    /// The glyph a code has in one of the font's character maps.
    pub fn lookup(&self, platform: u16, encoding: u16, code: u32) -> Option<u32> {
        let &(_, _, at) = self.maps.iter().find(|&&(p, e, _)| (p, e) == (platform, encoding))?;
        self.mapped(at, code).filter(|&glyph| glyph != 0)
    }

    /// The glyph of a character.
    pub fn unicode(&self, ch: char) -> Option<u32> {
        // Full Unicode first, then the common 16-bit maps.
        [(3, 10), (0, 4), (0, 6), (3, 1), (0, 3), (0, 2), (0, 1), (0, 0)]
            .into_iter()
            .find_map(|(platform, encoding)| self.lookup(platform, encoding, ch as u32))
    }

    fn mapped(&self, at: usize, code: u32) -> Option<u32> {
        let data = &*self.data;
        match u16_at(data, at)? {
            0 => (code < 256).then(|| data.get(at + 6 + code as usize).copied().map(u32::from))?,
            4 => {
                let code = u16::try_from(code).ok()?;
                let segments = usize::from(u16_at(data, at + 6)?) / 2;
                let (ends, starts) = (at + 14, at + 16 + segments * 2);
                let (deltas, ranges) = (starts + segments * 2, starts + segments * 4);
                // Segments are sorted by their last code: find by halving.
                let (mut low, mut high) = (0, segments);
                while low < high {
                    let middle = (low + high) / 2;
                    if u16_at(data, ends + middle * 2)? < code {
                        low = middle + 1;
                    } else {
                        high = middle;
                    }
                }
                let segment = low;
                let start = u16_at(data, starts + segment * 2)?;
                if segment >= segments || code < start {
                    return None;
                }
                let delta = u16_at(data, deltas + segment * 2)?;
                let range = usize::from(u16_at(data, ranges + segment * 2)?);
                if range == 0 {
                    return Some(u32::from(code.wrapping_add(delta)));
                }
                let glyph = u16_at(data, ranges + segment * 2 + range + usize::from(code - start) * 2)?;
                Some(if glyph == 0 { 0 } else { u32::from(glyph.wrapping_add(delta)) })
            }
            6 => {
                let (first, count) = (u32::from(u16_at(data, at + 6)?), u32::from(u16_at(data, at + 8)?));
                let index = code.checked_sub(first).filter(|&index| index < count)?;
                u16_at(data, at + 10 + index as usize * 2).map(u32::from)
            }
            12 => {
                let groups = u32_at(data, at + 12)? as usize;
                let (mut low, mut high) = (0, groups);
                while low < high {
                    let middle = (low + high) / 2;
                    let group = at + 16 + middle * 12;
                    let (start, end) = (u32_at(data, group)?, u32_at(data, group + 4)?);
                    if code > end {
                        low = middle + 1;
                    } else if code < start {
                        high = middle;
                    } else {
                        return Some(u32_at(data, group + 8)? + (code - start));
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// How far a glyph moves the pen, in em.
    pub fn advance(&self, glyph: u32) -> Option<f32> {
        let (table, count) = self.widths?;
        let width = u16_at(&self.data, table + glyph.min(count - 1) as usize * 4)?;
        Some(f32::from(width) / self.units_per_em)
    }

    /// The bytes of a glyph's description; empty for a glyph that
    /// draws nothing.
    fn glyph_data(&self, glyph: u32) -> Option<&[u8]> {
        if glyph >= self.glyphs.max(1) && self.glyphs > 0 {
            return None;
        }
        let offset = |index: usize| -> Option<usize> {
            Some(if self.long_offsets {
                u32_at(&self.data, self.loca + index * 4)? as usize
            } else {
                usize::from(u16_at(&self.data, self.loca + index * 2)?) * 2
            })
        };
        let (from, to) = (offset(glyph as usize)?, offset(glyph as usize + 1)?);
        self.data.get(self.glyf.checked_add(from)?..self.glyf.checked_add(to.max(from))?)
    }

    /// The outline of a glyph, in em.
    pub fn outline(&self, glyph: u32) -> Option<Outline> {
        if self.glyf == 0 {
            return None;
        }
        let mut outline = Outline::default();
        self.add_glyph(glyph, &mut outline, 0, &mut 0)?;
        Some(outline)
    }

    fn add_glyph(&self, glyph: u32, outline: &mut Outline, depth: u32, parts: &mut u32) -> Option<()> {
        let data = self.glyph_data(glyph)?;
        if data.len() < 10 {
            return Some(());
        }
        let contours = i16_at(data, 0)?;
        if contours < 0 {
            return if depth < MAX_PARTS_DEPTH { self.add_parts(data, outline, depth, parts) } else { None };
        }
        let contours = contours as usize;
        let last_point = |contour: usize| u16_at(data, 10 + contour * 2).map(usize::from);
        let points = if contours == 0 { 0 } else { last_point(contours - 1)? + 1 };
        let instructions = usize::from(u16_at(data, 10 + contours * 2)?);
        let mut at = 12 + contours * 2 + instructions;
        // Flags, one per point; a flag may say it repeats.
        let mut flags = Vec::with_capacity(points);
        while flags.len() < points {
            let flag = *data.get(at)?;
            at += 1;
            flags.push(flag);
            if flag & 8 != 0 {
                let repeats = usize::from(*data.get(at)?);
                at += 1;
                flags.extend(std::iter::repeat_n(flag, repeats.min(points - flags.len())));
            }
        }
        // Then all x steps, then all y steps: a byte, a word, or none
        // (the same as before), as the flag says.
        let mut steps = |short: u8, same: u8| -> Option<Vec<f32>> {
            let mut value = 0i32;
            let mut values = Vec::with_capacity(points);
            for &flag in &flags {
                if flag & short != 0 {
                    let step = i32::from(*data.get(at)?);
                    at += 1;
                    value += if flag & same != 0 { step } else { -step };
                } else if flag & same == 0 {
                    value += i32::from(i16_at(data, at)?);
                    at += 2;
                }
                values.push(value as f32 / self.units_per_em);
            }
            Some(values)
        };
        let (xs, ys) = (steps(2, 16)?, steps(4, 32)?);
        let mut first = 0;
        for contour in 0..contours {
            let last = last_point(contour)?.min(points.checked_sub(1)?);
            if last >= first {
                let point = |index: usize| (xs[index], ys[index], flags[index] & 1 != 0);
                contour_to_outline(&(first..=last).map(point).collect::<Vec<_>>(), outline);
            }
            first = last + 1;
        }
        Some(())
    }

    /// A glyph put together from others, each moved and perhaps scaled.
    /// `parts`: how many the whole glyph has so far.
    fn add_parts(&self, data: &[u8], outline: &mut Outline, depth: u32, parts: &mut u32) -> Option<()> {
        let mut at = 10;
        loop {
            let (flags, glyph) = (u16_at(data, at)?, u16_at(data, at + 2)?);
            at += 4;
            let (dx, dy) = if flags & 1 != 0 {
                at += 4;
                (f32::from(i16_at(data, at - 4)?), f32::from(i16_at(data, at - 2)?))
            } else {
                at += 2;
                (f32::from(*data.get(at - 2)? as i8), f32::from(*data.get(at - 1)? as i8))
            };
            // The two numbers may instead name points to line up;
            // rare, and then the part is left where it is.
            let (dx, dy) = if flags & 2 != 0 { (dx, dy) } else { (0.0, 0.0) };
            let mut fixed = || -> Option<f64> {
                at += 2;
                Some(f64::from(i16_at(data, at - 2)?) / 16384.0)
            };
            let (a, b, c, d) = if flags & 0x08 != 0 {
                let scale = fixed()?;
                (scale, 0.0, 0.0, scale)
            } else if flags & 0x40 != 0 {
                (fixed()?, 0.0, 0.0, fixed()?)
            } else if flags & 0x80 != 0 {
                (fixed()?, fixed()?, fixed()?, fixed()?)
            } else {
                (1.0, 0.0, 0.0, 1.0)
            };
            let placed: Matrix =
                [a, b, c, d, f64::from(dx / self.units_per_em), f64::from(dy / self.units_per_em)];
            *parts += 1;
            if *parts > MAX_PARTS {
                return Some(());
            }
            let mut part = Outline::default();
            if self.add_glyph(u32::from(glyph), &mut part, depth + 1, parts).is_some() {
                outline.extend(&part, &placed);
            }
            if flags & 0x20 == 0 {
                return Some(());
            }
        }
    }
}

/// One closed contour: points on the curve joined by lines, points off
/// it bending the way between their neighbours; between two points off
/// the curve, a point on it is implied half-way.
fn contour_to_outline(points: &[(f32, f32, bool)], outline: &mut Outline) {
    let count = points.len();
    if count < 2 {
        return;
    }
    let middle = |a: (f32, f32, bool), b: (f32, f32, bool)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    // Start at a point on the curve; if there is none, half-way
    // between the first two.
    let (start, from, steps) = match points.iter().position(|point| point.2) {
        Some(on) => ((points[on].0, points[on].1), on + 1, count - 1),
        None => (middle(points[0], points[1]), 1, count),
    };
    outline.move_to(start.0, start.1);
    let mut control: Option<(f32, f32, bool)> = None;
    for step in 0..steps {
        let point = points[(from + step) % count];
        match (control, point.2) {
            (Some(c), true) => {
                outline.quad_to(c.0, c.1, point.0, point.1);
                control = None;
            }
            (None, true) => outline.line_to(point.0, point.1),
            (Some(c), false) => {
                let between = middle(c, point);
                outline.quad_to(c.0, c.1, between.0, between.1);
                control = Some(point);
            }
            (None, false) => control = Some(point),
        }
    }
    if let Some(c) = control {
        outline.quad_to(c.0, c.1, start.0, start.1);
    }
    outline.close();
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::render::raster::{rasterize, Path};

    /// A font file from tables.
    pub(crate) fn font(tables: &[(&[u8; 4], Vec<u8>)]) -> Rc<[u8]> {
        let mut out = vec![0, 1, 0, 0, 0, tables.len() as u8, 0, 0, 0, 0, 0, 0];
        let mut at = 12 + tables.len() * 16;
        for (tag, data) in tables {
            out.extend(*tag);
            out.extend([0; 4]);
            out.extend((at as u32).to_be_bytes());
            out.extend((data.len() as u32).to_be_bytes());
            at += data.len();
        }
        tables.iter().for_each(|(_, data)| out.extend(data));
        out.into()
    }

    fn words(values: &[i32]) -> Vec<u8> {
        values.iter().flat_map(|&value| (value as i16).to_be_bytes()).collect()
    }

    /// Three glyphs: nothing; a square of 500 units with a round
    /// corner; and that square twice, the second half size and moved.
    pub(crate) fn sample() -> Rc<[u8]> {
        let mut head = vec![0u8; 54];
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut maxp = vec![0u8; 6];
        maxp[5] = 3;
        // The square: 5 points, the fourth off the curve.
        let mut square = words(&[1, 0, 0, 500, 500, 4, 0]);
        square.extend([1, 1, 1, 0, 1]);
        square.extend(words(&[0, 500, 0, -500, 0]));
        square.extend(words(&[0, 0, 400, 100, 0]));
        // (Steps from point to point: (0,0) (500,0) (500,400), off the
        // curve at (0,500), and (0,500).) Glyphs start at even places.
        square.push(0);
        let mut both = words(&[-1, 0, 0, 0, 0]);
        both.extend(words(&[0x0023, 1, 0, 0]));
        both.extend(words(&[0x000b, 1, 600, 0, 8192]));
        let loca = words(&[0, 0, (square.len() / 2) as i32, ((square.len() + both.len()) / 2) as i32]);
        let mut glyf = square;
        glyf.extend(both);
        // Character maps: bytes (Macintosh), and Unicode by segments:
        // "A".."B" are glyphs 1..2.
        let mut bytes = words(&[0, 262, 0]);
        bytes.extend((0..=255u8).map(|code| u8::from(code == b'a')));
        let segments = words(&[4, 32, 0, 4, 0, 0, 0, 0x42, 0xffff, 0, 0x41, 0xffff, -0x40, 1, 0, 0]);
        let mut cmap = words(&[0, 2, 1, 0, 0, 20, 3, 1, 0, 20 + bytes.len() as i32]);
        cmap.extend(bytes);
        cmap.extend(segments);
        let mut hhea = vec![0u8; 36];
        hhea[35] = 2;
        let hmtx = words(&[250, 0, 600, 0, 0]);
        font(&[
            (b"head", head),
            (b"maxp", maxp),
            (b"loca", loca),
            (b"glyf", glyf),
            (b"cmap", cmap),
            (b"hhea", hhea),
            (b"hmtx", hmtx),
        ])
    }

    fn area(outline: &Outline) -> f32 {
        let mut path = Path::default();
        outline.add_to(&mut path, &[100.0, 0.0, 0.0, 100.0, 0.0, 0.0]);
        rasterize(&path, 200, 200, false).map_or(0.0, |c| c.alpha.iter().map(|&a| f32::from(a) / 255.0).sum())
    }

    #[test]
    fn reads_outlines_maps_and_widths() {
        let font = TrueType::parse(sample()).unwrap();
        assert!(font.outline(0).unwrap().is_empty(), "a glyph of nothing");
        // The square, 50 x 50 pixels at this size, less what the slanted
        // top cuts off.
        let square = area(&font.outline(1).unwrap());
        assert!((2200.0..2300.0).contains(&square), "{square}");
        // With a second one at half size: a quarter more.
        let both = area(&font.outline(2).unwrap());
        assert!((both - square * 1.25).abs() < 20.0, "{both} {square}");
        assert!(font.outline(3).is_none());
        assert_eq!((font.unicode('A'), font.unicode('B'), font.unicode('C')), (Some(1), Some(2), None));
        assert_eq!((font.lookup(1, 0, u32::from(b'a')), font.lookup(1, 0, 0x41)), (Some(1), None));
        assert_eq!((font.advance(0), font.advance(1), font.advance(2)), (Some(0.25), Some(0.6), Some(0.6)));
        assert!(font.cff().is_none());
        assert!(TrueType::parse(Rc::from(&b"not a font"[..])).is_none());
    }

    #[test]
    fn a_glyph_made_of_itself_comes_to_an_end() {
        // The glyph of two squares, made to consist of itself, twice.
        let mut data = sample().to_vec();
        for part in [[0, 0x23, 0, 1], [0, 0x0b, 0, 1]] {
            let at = data.windows(4).rposition(|bytes| bytes == part).unwrap();
            data[at + 3] = 2;
        }
        let font = TrueType::parse(data.into()).unwrap();
        assert!(font.outline(2).unwrap().is_empty());
        // With a hundred parts to each level, a limit to the depth
        // alone would never be reached.
        let mut parts = 0;
        let mut many = words(&[-1, 0, 0, 0, 0]);
        (0..100).for_each(|_| many.extend(words(&[0x0023, 2, 0, 0])));
        many.extend(words(&[0x0003, 2, 0, 0]));
        font.add_parts(&many, &mut Outline::default(), 0, &mut parts);
        assert!(parts > 100 && parts <= MAX_PARTS + 200, "{parts}");
    }

    #[test]
    fn contours_without_a_point_on_the_curve() {
        // Four control points around a centre: a round shape.
        let corners = [(0.0, 0.0, false), (1.0, 0.0, false), (1.0, 1.0, false), (0.0, 1.0, false)];
        let mut outline = Outline::default();
        contour_to_outline(&corners, &mut outline);
        let round = area(&outline);
        assert!((6000.0..9000.0).contains(&round), "{round}");
    }
}
