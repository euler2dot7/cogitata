//! The compressed data read block by block into a plane of samples for
//! each component.

use crate::bits::Bits;
use crate::block::{Kept, Shrink, NOT_KEPT};
use crate::frame::{Component, Frame};
use crate::huffman::Table;

/// How the picture is cut into the units its data is written in, and
/// how much smaller it is being made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Layout {
    /// How many blocks of the finest component a unit holds, across and
    /// down (1 x 1 for a picture of one component).
    pub unit_across: usize,
    pub unit_down: usize,
    pub units_across: usize,
    pub units_down: usize,
    /// How many times smaller the picture is made: 8, 4 or 2.
    pub by: usize,
}

impl Layout {
    pub fn new(frame: &Frame, by: usize) -> Self {
        let alone = frame.components.len() == 1;
        let most = |pick: fn(&Component) -> usize| frame.components.iter().map(pick).max().unwrap_or(1);
        let (unit_across, unit_down) = if alone { (1, 1) } else { (most(|c| c.across), most(|c| c.down)) };
        Self {
            unit_across,
            unit_down,
            units_across: frame.width.div_ceil(8 * unit_across),
            units_down: frame.height.div_ceil(8 * unit_down),
            by,
        }
    }

    /// How many blocks of a component a unit holds, across and down.
    pub fn blocks(&self, component: &Component) -> (usize, usize) {
        if (self.unit_across, self.unit_down) == (1, 1) {
            (1, 1)
        } else {
            (component.across, component.down)
        }
    }

    /// How many pixels each block of a component is made into, across
    /// and down. A component stored more coarsely than the finest (as
    /// colour usually is) is made less small by as much, so that all
    /// come out at the size of the picture - up to half the size of its
    /// blocks: a picture made half its size has colour stored at half
    /// its resolution at half its resolution still, each sample
    /// standing for several pixels, which is how it was stored and
    /// costs a good deal less to work out.
    pub fn block_size(&self, component: &Component) -> (usize, usize) {
        let (across, down) = self.blocks(component);
        let side = 8 / self.by;
        let finer = |unit: usize, own: usize| {
            if unit.is_multiple_of(own) {
                (side * unit / own).min(4)
            } else {
                side
            }
        };
        (finer(self.unit_across, across), finer(self.unit_down, down))
    }
}

/// The samples of one component, already made smaller.
pub(crate) struct Plane {
    pub width: usize,
    pub data: Vec<u8>,
}

/// What reading the blocks of one component takes.
struct Reader<'a> {
    dc: &'a Table,
    ac: &'a Table,
    quantization: &'a [u16; 64],
    shrink: Shrink,
    /// Blocks of the component in a unit, across and down.
    across: usize,
    down: usize,
    /// The average of the last block: each is written as its difference
    /// from the one before.
    last: i32,
}

impl Reader<'_> {
    /// Read the next block: its kept coefficients, multiplied out, into
    /// `kept` (which is empty). `None` if the data is no block.
    #[inline]
    fn block(&mut self, bits: &mut Bits<'_>, kept: &mut Kept) -> Option<()> {
        bits.fill();
        let size = u32::from(self.dc.symbol(bits)?);
        if size > 11 {
            return None;
        }
        self.last = self.last.saturating_add(bits.value(size));
        kept.set(0, self.last.saturating_mul(i32::from(self.quantization[0])));
        let mut at = 1;
        while at < 64 {
            bits.fill();
            // Most coefficients are small, and read at one look.
            if let Some((zeros, value)) = self.ac.coefficient(bits) {
                at += zeros;
                if at > 63 {
                    return None;
                }
                let place = self.shrink.place[at];
                if place != NOT_KEPT {
                    kept.set(place, value * i32::from(self.quantization[at]));
                }
                at += 1;
                continue;
            }
            let symbol = self.ac.symbol(bits)?;
            let (zeros, size) = (usize::from(symbol >> 4), u32::from(symbol & 15));
            if size == 0 {
                // Sixteen zeros - or, with any other count, the end.
                if zeros != 15 {
                    break;
                }
                at += 16;
                continue;
            }
            at += zeros;
            if at > 63 {
                return None;
            }
            let place = self.shrink.place[at];
            if place == NOT_KEPT {
                // Finer than is wanted: its bits are passed over.
                bits.skip(size);
            } else {
                kept.set(place, bits.value(size) * i32::from(self.quantization[at]));
            }
            at += 1;
        }
        Some(())
    }
}

/// Decode the picture's one scan: a plane for each component. Their
/// sizes are whole units, so a little more than the picture at its
/// right and bottom edges. `None` if the data cannot be decoded.
pub(crate) fn decode(jpeg: &[u8], frame: &Frame, layout: &Layout) -> Option<Vec<Plane>> {
    let mut readers = Vec::with_capacity(frame.components.len());
    let mut planes = Vec::with_capacity(frame.components.len());
    for component in &frame.components {
        let (across, down) = layout.blocks(component);
        let (wide, high) = layout.block_size(component);
        readers.push(Reader {
            dc: frame.dc_tables[component.dc_table].as_ref()?,
            ac: frame.ac_tables[component.ac_table].as_ref()?,
            quantization: frame.quantization[component.quantization].as_ref()?,
            shrink: Shrink::new(wide, high),
            across,
            down,
            last: 0,
        });
        let width = layout.units_across * across * wide;
        planes.push(Plane { width, data: vec![128u8; width * layout.units_down * down * high] });
    }

    let mut bits = Bits::new(jpeg, frame.data_at);
    let mut kept = Kept::new();
    let mut until_restart = frame.restart_every;
    for unit_row in 0..layout.units_down {
        for unit in 0..layout.units_across {
            if frame.restart_every > 0 {
                if until_restart == 0 {
                    // A stretch ends: the next starts afresh. Data cut
                    // short here leaves the rest of the picture grey.
                    if !bits.restart() {
                        return Some(planes);
                    }
                    readers.iter_mut().for_each(|reader| reader.last = 0);
                    until_restart = frame.restart_every;
                }
                until_restart -= 1;
            }
            for (reader, plane) in readers.iter_mut().zip(&mut planes) {
                let (wide, high) = (reader.shrink.across, reader.shrink.down);
                for down in 0..reader.down {
                    for across in 0..reader.across {
                        reader.block(&mut bits, &mut kept)?;
                        let x = (unit * reader.across + across) * wide;
                        let y = (unit_row * reader.down + down) * high;
                        reader.shrink.pixels(&kept, &mut plane.data, plane.width, y * plane.width + x);
                        kept.clear();
                    }
                }
            }
        }
    }
    Some(planes)
}
