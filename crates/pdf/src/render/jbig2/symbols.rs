//! Print stored as letters: "symbol dictionaries" hold each shape of a
//! page once, and "text regions" say where every shape goes.

use std::rc::Rc;

use super::bitmap::{Bitmap, Op};
use super::generic::{Generic, Refinement, CONTEXTS, REFINEMENT_CONTEXTS, REFINEMENT_NOMINAL};
use super::mq::{Context, Decoder, NUMBER_CONTEXTS};
use super::Bytes;

/// Refuse dictionaries with more shapes than this, shapes with a side
/// beyond this, and regions with more shapes placed than this (guards
/// of memory and time; a page of small print has some ten thousand).
const MAX_SYMBOLS: usize = 1 << 20;
const MAX_SIDE: i64 = 1 << 16;
const MAX_INSTANCES: u32 = 1 << 22;
/// All shapes of one dictionary together, and all shapes corrected
/// within one text region, are held to this many pixels.
const MAX_SYMBOL_PIXELS: usize = 1 << 27;
/// A dictionary may have rows of shapes with nothing in them, but not
/// this many one after another: data that has run out reads like that
/// for ever.
const MAX_EMPTY_ROWS: u32 = 1 << 10;

/// The shapes a dictionary gives to the segments that name it.
#[derive(Debug, Default)]
pub(crate) struct Dictionary {
    pub symbols: Vec<Rc<Bitmap>>,
    /// What the coder had learnt about pixels at the end, if the next
    /// dictionary is to go on from there: for generic and for
    /// refinement coding.
    learnt: Option<(Vec<Context>, Vec<Context>)>,
}

/// How many bits the number of a symbol takes when there are `count`.
fn bits_for(count: usize) -> u32 {
    if count <= 1 {
        0
    } else {
        (count - 1).ilog2() + 1
    }
}

/// Decode a symbol dictionary segment. `inputs`: the dictionaries it
/// names, whose shapes it may build on and pass on.
///
/// The shapes come in rows of one height ("height classes"), each
/// shape a little wider or narrower than the one before, so that sizes
/// cost few bits. `None` for the Huffman-coded kind, which is not read.
pub(crate) fn dictionary(data: &[u8], inputs: &[Rc<Dictionary>]) -> Option<Dictionary> {
    let mut bytes = Bytes::new(data);
    let flags = bytes.u16()?;
    if flags & 1 != 0 {
        return None;
    }
    // A shape is then given as a correction of shapes before it.
    let aggregate = flags & 2 != 0;
    let template = (flags >> 10 & 3) as u8;
    let refinement_template = (flags >> 12 & 1) as u8;
    let mut how = Generic::nominal(template);
    for at in how.at.iter_mut().take(if template == 0 { 4 } else { 1 }) {
        *at = bytes.step()?;
    }
    let mut refinement_at = REFINEMENT_NOMINAL;
    if aggregate && refinement_template == 0 {
        refinement_at = [bytes.step()?, bytes.step()?];
    }
    let exported = bytes.u32()? as usize;
    let new = bytes.u32()? as usize;
    let mut symbols: Vec<Rc<Bitmap>> =
        inputs.iter().flat_map(|input| input.symbols.iter().cloned()).collect();
    if new > MAX_SYMBOLS || symbols.len() > MAX_SYMBOLS {
        return None;
    }
    let total = symbols.len() + new;
    let code_length = bits_for(total);
    let (mut generic_contexts, mut refinement_contexts) =
        match (flags & 0x100 != 0, inputs.last().and_then(|input| input.learnt.clone())) {
            (true, Some(learnt)) => learnt,
            _ => (vec![0; CONTEXTS], Vec::new()),
        };
    let mut text = aggregate.then(|| TextContexts::new(code_length));
    if let Some(text) = &mut text {
        if refinement_contexts.len() == REFINEMENT_CONTEXTS {
            text.refinement = std::mem::take(&mut refinement_contexts);
        }
    }
    let mut coder = Decoder::new(bytes.rest());
    let numbers = || vec![0; NUMBER_CONTEXTS];
    let (mut delta_height, mut delta_width, mut aggregated, mut export_run) =
        (numbers(), numbers(), numbers(), numbers());
    let mut budget = MAX_SYMBOL_PIXELS;
    let mut height = 0i64;
    let mut empty_rows = 0;
    'rows: while symbols.len() < total {
        height += i64::from(coder.number(&mut delta_height)?);
        if !(0..=MAX_SIDE).contains(&height) {
            return None;
        }
        let before = symbols.len();
        let mut width = 0i64;
        // Until "out of band" ends the row.
        while let Some(delta) = coder.number(&mut delta_width) {
            if symbols.len() >= total {
                // More shapes than were promised.
                break 'rows;
            }
            width += i64::from(delta);
            if !(0..=MAX_SIDE).contains(&width) {
                return None;
            }
            let (width, height) = (width as usize, height as usize);
            budget = budget.checked_sub(width.checked_mul(height)?)?;
            let symbol = match &mut text {
                None => how.decode(&mut coder, &mut generic_contexts, width, height)?,
                Some(text) => match coder.number(&mut aggregated)? {
                    // One shape before, corrected.
                    1 => {
                        let id = coder.symbol(&mut text.symbol, code_length);
                        let dx = coder.number(&mut text.refinement_x)?;
                        let dy = coder.number(&mut text.refinement_y)?;
                        let refinement = Refinement {
                            template: refinement_template,
                            at: refinement_at,
                            typical: false,
                            reference: symbols.get(id)?,
                            dx: i64::from(dx),
                            dy: i64::from(dy),
                        };
                        refinement.decode(&mut coder, &mut text.refinement, width, height)?
                    }
                    // Several, set side by side as in a text region.
                    count => {
                        let region = Text {
                            width,
                            height,
                            instances: u32::try_from(count).ok()?.min(MAX_INSTANCES),
                            strip: 1,
                            black: false,
                            op: Op::Or,
                            transposed: false,
                            corner: TOP_LEFT,
                            offset: 0,
                            refine: true,
                            refinement_template,
                            refinement_at,
                            code_length,
                            symbols: &symbols,
                        };
                        region.decode(&mut coder, text, &mut budget)?
                    }
                },
            };
            symbols.push(Rc::new(symbol));
        }
        empty_rows = if symbols.len() == before { empty_rows + 1 } else { 0 };
        if empty_rows > MAX_EMPTY_ROWS {
            return None;
        }
    }
    // Which shapes are passed on: runs of "no" and "yes" in turn.
    let total = symbols.len();
    let mut kept = Vec::with_capacity(exported.min(total));
    let (mut at, mut keep, mut runs) = (0, false, 0);
    while at < total {
        let run = usize::try_from(coder.number(&mut export_run)?).ok()?;
        runs += 1;
        if run > total - at || runs > total + 2 {
            return None;
        }
        if keep {
            kept.extend(symbols[at..at + run].iter().cloned());
        }
        at += run;
        keep = !keep;
    }
    let learnt = (flags & 0x200 != 0)
        .then(|| (generic_contexts, text.map_or(refinement_contexts, |text| text.refinement)));
    Some(Dictionary { symbols: kept, learnt })
}

/// What the coder learns in a text region: contexts for each kind of
/// number in it.
#[derive(Debug)]
pub(crate) struct TextContexts {
    strip: Vec<Context>,
    first: Vec<Context>,
    next: Vec<Context>,
    row: Vec<Context>,
    refined: Vec<Context>,
    refinement_width: Vec<Context>,
    refinement_height: Vec<Context>,
    refinement_x: Vec<Context>,
    refinement_y: Vec<Context>,
    symbol: Vec<Context>,
    refinement: Vec<Context>,
}

impl TextContexts {
    pub fn new(code_length: u32) -> Self {
        let numbers = || vec![0; NUMBER_CONTEXTS];
        Self {
            strip: numbers(),
            first: numbers(),
            next: numbers(),
            row: numbers(),
            refined: numbers(),
            refinement_width: numbers(),
            refinement_height: numbers(),
            refinement_x: numbers(),
            refinement_y: numbers(),
            symbol: vec![0; 1 << code_length],
            refinement: vec![0; REFINEMENT_CONTEXTS],
        }
    }
}

/// The corners of a shape that its place can be given by.
pub(crate) const BOTTOM_LEFT: u8 = 0;
pub(crate) const TOP_LEFT: u8 = 1;
pub(crate) const BOTTOM_RIGHT: u8 = 2;

/// How a text region is coded.
///
/// The shapes are placed in *strips*: rows of text. Along a strip (the
/// direction "S") each shape follows the one before, so only the gap
/// between them is written; across (the direction "T") a strip is 1,
/// 2, 4 or 8 pixels high and a shape says where in it it sits.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Text<'a> {
    pub width: usize,
    pub height: usize,
    /// How many shapes are placed.
    pub instances: u32,
    /// The height of a strip.
    pub strip: i64,
    /// The region starts black, not white.
    pub black: bool,
    /// How a shape is put onto the ones already there.
    pub op: Op,
    /// Strips run down the page, not across.
    pub transposed: bool,
    /// The corner of a shape that its place is given by.
    pub corner: u8,
    /// Added to every gap between shapes.
    pub offset: i64,
    /// A shape may be corrected where it is placed.
    pub refine: bool,
    pub refinement_template: u8,
    pub refinement_at: [(i32, i32); 2],
    /// How many bits the number of a symbol takes.
    pub code_length: u32,
    pub symbols: &'a [Rc<Bitmap>],
}

impl Text<'_> {
    /// Decode the region. Data that ends early or goes wrong gives the
    /// shapes placed up to there. `budget`: how many pixels of
    /// corrected shapes may still be made.
    pub fn decode(
        &self,
        coder: &mut Decoder<'_>,
        contexts: &mut TextContexts,
        budget: &mut usize,
    ) -> Option<Bitmap> {
        let mut region = Bitmap::new(self.width, self.height)?;
        if self.black {
            region.blacken();
        }
        if contexts.symbol.len() >> self.code_length != 0 {
            self.place(coder, contexts, budget, &mut region);
        }
        Some(region)
    }

    fn place(
        &self,
        coder: &mut Decoder<'_>,
        contexts: &mut TextContexts,
        budget: &mut usize,
        region: &mut Bitmap,
    ) -> Option<()> {
        let right = self.corner >= BOTTOM_RIGHT;
        let bottom = self.corner == BOTTOM_LEFT || self.corner == BOTTOM_RIGHT;
        let mut strip_t = -i64::from(coder.number(&mut contexts.strip)?) * self.strip;
        let mut first_s = 0i64;
        let mut placed = 0;
        while placed < self.instances {
            strip_t += i64::from(coder.number(&mut contexts.strip)?) * self.strip;
            first_s += i64::from(coder.number(&mut contexts.first)?);
            let mut s = first_s;
            loop {
                let within = if self.strip == 1 { 0 } else { coder.number(&mut contexts.row)? };
                let t = strip_t + i64::from(within);
                let id = coder.symbol(&mut contexts.symbol, self.code_length);
                let known = self.symbols.get(id).map(|symbol| &**symbol);
                let corrected = if self.refine && coder.number(&mut contexts.refined)? != 0 {
                    // The shape, changed a little for this one place:
                    // its size, and where the known shape lies in it.
                    let dw = i64::from(coder.number(&mut contexts.refinement_width)?);
                    let dh = i64::from(coder.number(&mut contexts.refinement_height)?);
                    let dx = i64::from(coder.number(&mut contexts.refinement_x)?);
                    let dy = i64::from(coder.number(&mut contexts.refinement_y)?);
                    let reference = known?;
                    let (width, height) = (reference.width as i64 + dw, reference.height as i64 + dh);
                    if !(0..=MAX_SIDE).contains(&width) || !(0..=MAX_SIDE).contains(&height) {
                        return None;
                    }
                    *budget = budget.checked_sub(usize::try_from(width * height).ok()?)?;
                    let refinement = Refinement {
                        template: self.refinement_template,
                        at: self.refinement_at,
                        typical: false,
                        reference,
                        dx: (dw >> 1) + dx,
                        dy: (dh >> 1) + dy,
                    };
                    Some(refinement.decode(
                        coder,
                        &mut contexts.refinement,
                        width as usize,
                        height as usize,
                    )?)
                } else {
                    None
                };
                // A number no symbol has places nothing.
                if let Some(symbol) = corrected.as_ref().or(known) {
                    let (width, height) = (symbol.width as i64, symbol.height as i64);
                    // S moves on by the size of the shape: before it
                    // is placed if its far corner gives its place, and
                    // after if its near corner does.
                    let (along, far) = if self.transposed { (height, bottom) } else { (width, right) };
                    if far {
                        s += along - 1;
                    }
                    let (x, y) = if self.transposed { (t, s) } else { (s, t) };
                    let x = if right { x - width + 1 } else { x };
                    let y = if bottom { y - height + 1 } else { y };
                    region.combine(symbol, x, y, self.op);
                    if !far {
                        s += along - 1;
                    }
                }
                placed += 1;
                // "Out of band" ends the strip - also the last one,
                // and it must be read there too: in a dictionary more
                // data follows it.
                let gap = coder.number(&mut contexts.next);
                match gap {
                    Some(gap) if placed < self.instances => s += i64::from(gap) + self.offset,
                    Some(_) => return None,
                    None => break,
                }
            }
        }
        Some(())
    }
}

/// Decode a text region segment (what follows the region's place and
/// size) with the shapes of the dictionaries it names. `None` for the
/// Huffman-coded kind, which is not read.
pub(crate) fn text_region(
    data: &[u8],
    width: usize,
    height: usize,
    symbols: &[Rc<Bitmap>],
) -> Option<Bitmap> {
    let mut bytes = Bytes::new(data);
    let flags = bytes.u16()?;
    if flags & 1 != 0 || symbols.len() > 2 * MAX_SYMBOLS {
        return None;
    }
    let refine = flags & 2 != 0;
    let refinement_template = (flags >> 15) as u8;
    let mut refinement_at = REFINEMENT_NOMINAL;
    if refine && refinement_template == 0 {
        refinement_at = [bytes.step()?, bytes.step()?];
    }
    // Five bits with a sign.
    let offset = i64::from(flags >> 10 & 31);
    let code_length = bits_for(symbols.len());
    let region = Text {
        width,
        height,
        instances: bytes.u32()?.min(MAX_INSTANCES),
        strip: 1 << (flags >> 2 & 3),
        black: flags >> 9 & 1 != 0,
        op: Op::from_code((flags >> 7 & 3) as u8)?,
        transposed: flags >> 6 & 1 != 0,
        corner: (flags >> 4 & 3) as u8,
        offset: if offset >= 16 { offset - 32 } else { offset },
        refine,
        refinement_template,
        refinement_at,
        code_length,
        symbols,
    };
    let mut coder = Decoder::new(bytes.rest());
    region.decode(&mut coder, &mut TextContexts::new(code_length), &mut MAX_SYMBOL_PIXELS.clone())
}

/// The matching encoders, to make data for the tests.
#[cfg(test)]
pub(crate) mod encode {
    use super::super::mq::Encoder;
    use super::*;

    /// A shape placed in a text region: its number and where its top
    /// left corner is to be. If it is corrected in place: the picture
    /// it becomes, and where the known shape lies in that.
    #[derive(Debug, Clone)]
    pub(crate) struct Instance {
        pub id: usize,
        pub x: i64,
        pub y: i64,
        pub corrected: Option<(Bitmap, i64, i64)>,
    }

    impl Instance {
        pub fn plain(id: usize, x: i64, y: i64) -> Self {
            Self { id, x, y, corrected: None }
        }
    }

    impl Text<'_> {
        /// Write the shapes in the order given; those that follow one
        /// another in the same strip share it.
        pub fn encode(&self, coder: &mut Encoder, contexts: &mut TextContexts, instances: &[Instance]) {
            let right = self.corner >= BOTTOM_RIGHT;
            let bottom = self.corner == BOTTOM_LEFT || self.corner == BOTTOM_RIGHT;
            let (far, strip) = (if self.transposed { bottom } else { right }, self.strip);
            // Where each shape is along and across the strips, by the
            // corner that counts, and how long it is along.
            let places: Vec<(i64, i64, i64)> = instances
                .iter()
                .map(|instance| {
                    let shape = instance.corrected.as_ref().map_or(&*self.symbols[instance.id], |c| &c.0);
                    let (width, height) = (shape.width as i64, shape.height as i64);
                    let x = if right { instance.x + width - 1 } else { instance.x };
                    let y = if bottom { instance.y + height - 1 } else { instance.y };
                    if self.transposed {
                        (y, x, height)
                    } else {
                        (x, y, width)
                    }
                })
                .collect();
            let strip_of = |index: usize| places[index].1.div_euclid(strip) * strip;
            coder.number(&mut contexts.strip, Some(1));
            let (mut strip_t, mut first_s) = (-strip, 0);
            let mut index = 0;
            while index < instances.len() {
                let this = strip_of(index);
                coder.number(&mut contexts.strip, Some(((this - strip_t) / strip) as i32));
                strip_t = this;
                let mut after = None;
                while index < instances.len() && strip_of(index) == this {
                    let (instance, (s, t, along)) = (&instances[index], places[index]);
                    let before = if far { s - (along - 1) } else { s };
                    match after {
                        None => {
                            coder.number(&mut contexts.first, Some((before - first_s) as i32));
                            first_s = before;
                        }
                        Some(after) => {
                            coder.number(&mut contexts.next, Some((before - after - self.offset) as i32));
                        }
                    }
                    if strip != 1 {
                        coder.number(&mut contexts.row, Some((t - this) as i32));
                    }
                    coder.symbol(&mut contexts.symbol, self.code_length, instance.id);
                    if self.refine {
                        coder.number(&mut contexts.refined, Some(i32::from(instance.corrected.is_some())));
                    }
                    if let Some((picture, dx, dy)) = &instance.corrected {
                        let reference = &self.symbols[instance.id];
                        let dw = picture.width as i64 - reference.width as i64;
                        let dh = picture.height as i64 - reference.height as i64;
                        coder.number(&mut contexts.refinement_width, Some(dw as i32));
                        coder.number(&mut contexts.refinement_height, Some(dh as i32));
                        coder.number(&mut contexts.refinement_x, Some((dx - (dw >> 1)) as i32));
                        coder.number(&mut contexts.refinement_y, Some((dy - (dh >> 1)) as i32));
                        let refinement = Refinement {
                            template: self.refinement_template,
                            at: self.refinement_at,
                            typical: false,
                            reference,
                            dx: *dx,
                            dy: *dy,
                        };
                        refinement.encode(coder, &mut contexts.refinement, picture);
                    }
                    after = Some(if far { s } else { s + along - 1 });
                    index += 1;
                }
                coder.number(&mut contexts.next, None);
            }
        }
    }

    /// The data of a text region segment, after the region's place.
    pub(crate) fn text_region(region: &Text<'_>, instances: &[Instance]) -> Vec<u8> {
        let op = match region.op {
            Op::Or => 0,
            Op::And => 1,
            Op::Xor => 2,
            _ => 3,
        };
        let flags = u16::from(region.refine) << 1
            | (region.strip.ilog2() as u16) << 2
            | u16::from(region.corner) << 4
            | u16::from(region.transposed) << 6
            | op << 7
            | u16::from(region.black) << 9
            | ((region.offset & 31) as u16) << 10
            | u16::from(region.refinement_template) << 15;
        let mut out = flags.to_be_bytes().to_vec();
        if region.refine && region.refinement_template == 0 {
            out.extend(region.refinement_at.iter().flat_map(|&(x, y)| [x as u8, y as u8]));
        }
        out.extend((instances.len() as u32).to_be_bytes());
        let mut coder = Encoder::new();
        region.encode(&mut coder, &mut TextContexts::new(region.code_length), instances);
        out.extend(coder.finish());
        out
    }

    /// How a shape of a dictionary is given.
    #[derive(Debug, Clone)]
    pub(crate) enum Shape {
        /// Pixel by pixel.
        Plain(Bitmap),
        /// As a correction of the symbol with a number: the picture,
        /// and where that symbol lies in it.
        Corrected(Bitmap, usize, i64, i64),
        /// As symbols set side by side in a picture of a size.
        Composed(usize, usize, Vec<Instance>),
    }

    /// The data of a symbol dictionary segment, and all its symbols
    /// (those it was given, then its own). Shapes of one height that
    /// follow one another make a row. If any shape is not plain, none
    /// may be: that is the other kind of dictionary.
    pub(crate) fn dictionary(
        how: &Generic,
        refinement: (u8, [(i32, i32); 2]),
        inputs: &[Rc<Bitmap>],
        shapes: &[Shape],
        exported: &[bool],
    ) -> (Vec<u8>, Vec<Rc<Bitmap>>) {
        let aggregate = shapes.iter().any(|shape| !matches!(shape, Shape::Plain(_)));
        let flags = u16::from(aggregate) << 1 | u16::from(how.template) << 10 | u16::from(refinement.0) << 12;
        let mut out = flags.to_be_bytes().to_vec();
        let pairs = if how.template == 0 { 4 } else { 1 };
        out.extend(how.at[..pairs].iter().flat_map(|&(x, y)| [x as u8, y as u8]));
        if aggregate && refinement.0 == 0 {
            out.extend(refinement.1.iter().flat_map(|&(x, y)| [x as u8, y as u8]));
        }
        out.extend((exported.iter().filter(|&&kept| kept).count() as u32).to_be_bytes());
        out.extend((shapes.len() as u32).to_be_bytes());
        let mut symbols = inputs.to_vec();
        let code_length = bits_for(inputs.len() + shapes.len());
        let mut coder = Encoder::new();
        let mut generic_contexts = vec![0; CONTEXTS];
        let mut text = TextContexts::new(code_length);
        let numbers = || vec![0; NUMBER_CONTEXTS];
        let (mut delta_height, mut delta_width, mut aggregated, mut export_run) =
            (numbers(), numbers(), numbers(), numbers());
        let size = |shape: &Shape| match shape {
            Shape::Plain(picture) | Shape::Corrected(picture, ..) => (picture.width, picture.height),
            Shape::Composed(width, height, _) => (*width, *height),
        };
        let mut height = 0;
        let mut index = 0;
        while index < shapes.len() {
            let row_height = size(&shapes[index]).1;
            coder.number(&mut delta_height, Some(row_height as i32 - height as i32));
            height = row_height;
            let mut last_width = 0;
            while index < shapes.len() && size(&shapes[index]).1 == height {
                let width = size(&shapes[index]).0;
                coder.number(&mut delta_width, Some(width as i32 - last_width as i32));
                last_width = width;
                let symbol = match &shapes[index] {
                    Shape::Plain(picture) => {
                        how.encode(&mut coder, &mut generic_contexts, picture);
                        picture.clone()
                    }
                    Shape::Corrected(picture, id, dx, dy) => {
                        coder.number(&mut aggregated, Some(1));
                        coder.symbol(&mut text.symbol, code_length, *id);
                        coder.number(&mut text.refinement_x, Some(*dx as i32));
                        coder.number(&mut text.refinement_y, Some(*dy as i32));
                        let refinement = Refinement {
                            template: refinement.0,
                            at: refinement.1,
                            typical: false,
                            reference: &symbols[*id],
                            dx: *dx,
                            dy: *dy,
                        };
                        refinement.encode(&mut coder, &mut text.refinement, picture);
                        picture.clone()
                    }
                    Shape::Composed(width, height, instances) => {
                        coder.number(&mut aggregated, Some(instances.len() as i32));
                        let region = Text {
                            width: *width,
                            height: *height,
                            instances: instances.len() as u32,
                            strip: 1,
                            black: false,
                            op: Op::Or,
                            transposed: false,
                            corner: TOP_LEFT,
                            offset: 0,
                            refine: true,
                            refinement_template: refinement.0,
                            refinement_at: refinement.1,
                            code_length,
                            symbols: &symbols,
                        };
                        region.encode(&mut coder, &mut text, instances);
                        let mut picture = Bitmap::new(*width, *height).unwrap();
                        for instance in instances {
                            let shape = instance.corrected.as_ref().map_or(&*symbols[instance.id], |c| &c.0);
                            picture.combine(shape, instance.x, instance.y, Op::Or);
                        }
                        picture
                    }
                };
                symbols.push(Rc::new(symbol));
                index += 1;
            }
            coder.number(&mut delta_width, None);
        }
        // Runs of symbols not passed on and passed on, in turn.
        let (mut at, mut keep) = (0, false);
        while at < exported.len() {
            let run = exported[at..].iter().take_while(|&&kept| kept == keep).count();
            coder.number(&mut export_run, Some(run as i32));
            at += run;
            keep = !keep;
        }
        out.extend(coder.finish());
        (out, symbols)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::bitmap::{drawn, noise};
    use super::encode::{Instance, Shape};
    use super::*;

    /// A few letter shapes of different sizes.
    pub(crate) fn letters() -> Vec<Rc<Bitmap>> {
        let shapes = [
            drawn(&["#..#", "####", "#..#"]),
            drawn(&[".###.", "#...#", "#####", "#....", ".###."]),
            drawn(&["#", "#", "#", "#", "#"]),
            noise(9, 7, 1),
            drawn(&["##"]),
        ];
        shapes.into_iter().map(Rc::new).collect()
    }

    pub(crate) fn region(symbols: &[Rc<Bitmap>], width: usize, height: usize) -> Text<'_> {
        Text {
            width,
            height,
            instances: 0,
            strip: 1,
            black: false,
            op: Op::Or,
            transposed: false,
            corner: TOP_LEFT,
            offset: 0,
            refine: false,
            refinement_template: 0,
            refinement_at: REFINEMENT_NOMINAL,
            code_length: bits_for(symbols.len()),
            symbols,
        }
    }

    /// What a region must look like: the shapes put where they belong.
    pub(crate) fn expected(region: &Text<'_>, instances: &[Instance]) -> Bitmap {
        let mut picture = Bitmap::new(region.width, region.height).unwrap();
        if region.black {
            picture.blacken();
        }
        for instance in instances {
            let shape = instance.corrected.as_ref().map_or(&*region.symbols[instance.id], |c| &c.0);
            picture.combine(shape, instance.x, instance.y, region.op);
        }
        picture
    }

    #[test]
    fn text_comes_back_as_written_from_every_corner() {
        let symbols = letters();
        // Two lines of text, shapes over the edges, one out of sight.
        let instances = [
            Instance::plain(0, 2, 3),
            Instance::plain(1, 8, 1),
            Instance::plain(3, 15, 0),
            Instance::plain(2, 27, 2),
            Instance::plain(1, -2, 14),
            Instance::plain(1, 5, 15),
            Instance::plain(4, 12, 17),
            Instance::plain(0, 37, 16),
            Instance::plain(3, 3, 26),
            Instance::plain(2, 300, 5),
        ];
        for corner in 0..4 {
            for transposed in [false, true] {
                for (strip, offset) in [(1, 0), (2, 3), (8, -16), (4, 15)] {
                    for (op, black) in [(Op::Or, false), (Op::Xor, false), (Op::And, true), (Op::Xnor, true)]
                    {
                        let region =
                            Text { corner, transposed, strip, offset, op, black, ..region(&symbols, 40, 30) };
                        let data = encode::text_region(&region, &instances);
                        let got = text_region(&data, 40, 30, &symbols);
                        let what = format!("corner {corner} {transposed} strip {strip} {op:?}");
                        assert_eq!(got, Some(expected(&region, &instances)), "{what}");
                    }
                }
            }
        }
    }

    #[test]
    fn shapes_are_corrected_where_they_are_placed() {
        let symbols = letters();
        let mut thicker = Bitmap::new(7, 6).unwrap();
        thicker.combine(&symbols[1], 1, 0, Op::Or);
        thicker.combine(&symbols[1], 2, 1, Op::Or);
        let instances = [
            Instance::plain(0, 1, 1),
            Instance { id: 1, x: 8, y: 2, corrected: Some((thicker, 1, 0)) },
            Instance { id: 3, x: 18, y: 0, corrected: Some((noise(6, 9, 8), -2, 1)) },
            Instance::plain(2, 30, 4),
            Instance { id: 4, x: 3, y: 12, corrected: Some((noise(0, 0, 0), 0, 0)) },
        ];
        for refinement_template in 0..2 {
            for refinement_at in [REFINEMENT_NOMINAL, [(-2, -1), (1, 1)]] {
                for corner in 0..4 {
                    let region = Text {
                        refine: true,
                        refinement_template,
                        refinement_at,
                        corner,
                        ..region(&symbols, 40, 20)
                    };
                    let data = encode::text_region(&region, &instances);
                    let got = text_region(&data, 40, 20, &symbols);
                    assert_eq!(got, Some(expected(&region, &instances)), "{refinement_template} {corner}");
                }
            }
        }
    }

    #[test]
    fn dictionaries_come_back_as_written() {
        // Rows of one height; a shape of no width; all four templates.
        let shapes: Vec<Shape> =
            [noise(5, 4, 1), noise(9, 4, 2), noise(0, 4, 3), noise(3, 11, 4), noise(30, 2, 5)]
                .into_iter()
                .map(Shape::Plain)
                .collect();
        for template in 0..4 {
            let mut how = Generic::nominal(template);
            if template == 2 {
                how.at[0] = (-3, -2);
            }
            let (data, all) = encode::dictionary(&how, (0, REFINEMENT_NOMINAL), &[], &shapes, &[true; 5]);
            let got = dictionary(&data, &[]).unwrap();
            assert_eq!(got.symbols, all, "template {template}");
        }
        // Passing on only some, of its own and of those it was given.
        let how = Generic::nominal(0);
        let given = Rc::new(Dictionary { symbols: letters(), learnt: None });
        let kept = [false, true, true, false, false, true, false, true, true, false];
        let (data, all) = encode::dictionary(&how, (0, REFINEMENT_NOMINAL), &given.symbols, &shapes, &kept);
        let got = dictionary(&data, &[Rc::clone(&given)]).unwrap();
        let wanted: Vec<Rc<Bitmap>> =
            all.iter().zip(kept).filter(|(_, kept)| *kept).map(|(symbol, _)| symbol.clone()).collect();
        assert_eq!(got.symbols, wanted);
        // None at all.
        let (data, _) = encode::dictionary(&how, (0, REFINEMENT_NOMINAL), &[], &[], &[]);
        assert_eq!(dictionary(&data, &[]).unwrap().symbols, []);
    }

    #[test]
    fn shapes_are_made_from_other_shapes() {
        let given = Rc::new(Dictionary { symbols: letters(), learnt: None });
        let mut bolder = (*given.symbols[1]).clone();
        bolder.data[2] |= 0x70;
        let shapes = [
            // One shape, corrected.
            Shape::Corrected(bolder.clone(), 1, 0, 0),
            Shape::Corrected(noise(6, 5, 3), 3, -1, 1),
            // Two side by side, one of them corrected in place; the
            // second is a shape of this same dictionary.
            Shape::Composed(
                12,
                6,
                vec![
                    Instance::plain(0, 0, 1),
                    Instance { id: 5, x: 5, y: 0, corrected: Some((bolder, 0, 0)) },
                ],
            ),
            Shape::Composed(
                11,
                6,
                vec![Instance::plain(2, 0, 0), Instance::plain(7, 1, 0), Instance::plain(2, 3, 1)],
            ),
            Shape::Corrected(noise(12, 6, 9), 7, 0, 0),
        ];
        for refinement_template in 0..2 {
            let refinement = (refinement_template, [(-1, -1), (2, 0)]);
            let how = Generic::nominal(1);
            let (data, all) = encode::dictionary(&how, refinement, &given.symbols, &shapes, &[true; 10]);
            let got = dictionary(&data, &[Rc::clone(&given)]).unwrap();
            assert_eq!(got.symbols, all, "template {refinement_template}");
        }
    }

    #[test]
    fn damaged_dictionaries_and_text_do_not_fail() {
        let given = Rc::new(Dictionary { symbols: letters(), learnt: None });
        let shapes = [
            Shape::Corrected(noise(6, 5, 3), 3, -1, 1),
            Shape::Composed(11, 6, vec![Instance::plain(2, 0, 0), Instance::plain(5, 1, 0)]),
        ];
        let nominal = (0, REFINEMENT_NOMINAL);
        let (data, _) =
            encode::dictionary(&Generic::nominal(0), nominal, &given.symbols, &shapes, &[true; 7]);
        let plain: Vec<Shape> = letters().iter().map(|shape| Shape::Plain((**shape).clone())).collect();
        let (plain, _) = encode::dictionary(&Generic::nominal(2), nominal, &[], &plain, &[true; 5]);
        let symbols = letters();
        let instances = [
            Instance::plain(0, 1, 1),
            Instance { id: 3, x: 18, y: 0, corrected: Some((noise(6, 9, 8), -2, 1)) },
            Instance::plain(2, 30, 4),
        ];
        let text =
            encode::text_region(&Text { refine: true, strip: 4, ..region(&symbols, 40, 20) }, &instances);
        for (data, inputs) in [(&data, vec![given]), (&plain, vec![])] {
            for length in 0..data.len() {
                let _ = dictionary(&data[..length], &inputs);
            }
            for at in 0..data.len() {
                for change in [0x01, 0x80, 0xff] {
                    let mut damaged = data.clone();
                    damaged[at] ^= change;
                    let _ = dictionary(&damaged, &inputs);
                }
            }
        }
        for length in 0..text.len() {
            let _ = text_region(&text[..length], 40, 20, &symbols);
            // The symbols may be fewer than the data counts on.
            let _ = text_region(&text[..length], 40, 20, &symbols[..length % 5]);
        }
        for at in 0..text.len() {
            for change in [0x01, 0x80, 0xff] {
                let mut damaged = text.clone();
                damaged[at] ^= change;
                let _ = text_region(&damaged, 40, 20, &symbols);
            }
        }
        // Counts that promise more than anything could hold.
        let mut huge = plain.clone();
        huge[4..12].copy_from_slice(&[0xff; 8]);
        assert!(dictionary(&huge, &[]).is_none());
    }
}
