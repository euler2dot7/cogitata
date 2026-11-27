//! What a JPEG file says of its picture before the picture itself: read
//! from the file's headers into the data the decoder works from.

use crate::huffman::Table;

/// One of the picture's components (brightness, or one of the two
/// colour differences; or red, green, blue).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Component {
    /// How many samples it has for every sample of the coarsest
    /// component, across and down (1 to 4).
    pub across: usize,
    pub down: usize,
    /// Which of the tables it is written with.
    pub quantization: usize,
    pub dc_table: usize,
    pub ac_table: usize,
}

/// What the three components of a colour picture are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Colours {
    Grey,
    /// Brightness and two colour differences, as photographs are stored.
    YCbCr,
    Rgb,
}

/// A picture as its headers describe it.
pub(crate) struct Frame {
    pub width: usize,
    pub height: usize,
    pub components: Vec<Component>,
    pub colours: Colours,
    /// By how much each coefficient of a block is multiplied, in the
    /// order the file writes them (zigzag).
    pub quantization: [Option<[u16; 64]>; 4],
    pub dc_tables: [Option<Table>; 4],
    pub ac_tables: [Option<Table>; 4],
    /// After so many units a restart marker follows (0: none).
    pub restart_every: usize,
    /// Where the compressed data begins.
    pub data_at: usize,
}

/// A segment of the file: its marker, and its content.
struct Segments<'a> {
    jpeg: &'a [u8],
    at: usize,
}

impl<'a> Iterator for Segments<'a> {
    /// The marker, the content, and where the content ends.
    type Item = (u8, &'a [u8], usize);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            // A marker: all ones (any number of such bytes), then its kind.
            if *self.jpeg.get(self.at)? != 0xff {
                return None;
            }
            while *self.jpeg.get(self.at)? == 0xff {
                self.at += 1;
            }
            let marker = self.jpeg[self.at];
            self.at += 1;
            // Markers that stand alone.
            if matches!(marker, 0x01 | 0xd0..=0xd8) {
                continue;
            }
            let length =
                usize::from(u16::from_be_bytes([*self.jpeg.get(self.at)?, *self.jpeg.get(self.at + 1)?]));
            let content = self.jpeg.get(self.at + 2..self.at + length.max(2))?;
            self.at += length.max(2);
            return Some((marker, content, self.at));
        }
    }
}

fn segments(jpeg: &[u8]) -> Option<Segments<'_>> {
    jpeg.starts_with(&[0xff, 0xd8]).then_some(Segments { jpeg, at: 2 })
}

/// The width and height a file's frame header gives, of whatever kind
/// the file is.
pub(crate) fn size(jpeg: &[u8]) -> Option<(usize, usize)> {
    for (marker, content, _) in segments(jpeg)? {
        match marker {
            0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                let number = |at: usize| {
                    Some(usize::from(u16::from_be_bytes([*content.get(at)?, *content.get(at + 1)?])))
                };
                return Some((number(3)?, number(1)?));
            }
            0xd9 | 0xda => return None,
            _ => {}
        }
    }
    None
}

impl Frame {
    /// Read the headers of a file, up to its compressed data. `None` if
    /// the file is not a baseline JPEG of one scan, grey or of three
    /// components.
    pub fn parse(jpeg: &[u8]) -> Option<Self> {
        let mut frame = Self {
            width: 0,
            height: 0,
            components: Vec::new(),
            colours: Colours::Grey,
            quantization: [None; 4],
            dc_tables: [None, None, None, None],
            ac_tables: [None, None, None, None],
            restart_every: 0,
            data_at: 0,
        };
        // The numbers the frame header gives its components, and what
        // an Adobe program has said of the colours, if one wrote the file.
        let mut names: Vec<u8> = Vec::new();
        let mut adobe_transform: Option<u8> = None;
        for (marker, content, end) in segments(jpeg)? {
            match marker {
                // Baseline, or the same with tables of any number.
                0xc0 | 0xc1 => {
                    let [precision, h1, h0, w1, w0, count, rest @ ..] = content else { return None };
                    if *precision != 8 || !frame.components.is_empty() || rest.len() < usize::from(*count) * 3
                    {
                        return None;
                    }
                    frame.height = usize::from(u16::from_be_bytes([*h1, *h0]));
                    frame.width = usize::from(u16::from_be_bytes([*w1, *w0]));
                    for [name, sampling, table] in rest.as_chunks::<3>().0.iter().take(usize::from(*count)) {
                        let (across, down) = (usize::from(sampling >> 4), usize::from(sampling & 15));
                        if !(1..=4).contains(&across) || !(1..=4).contains(&down) || *table > 3 {
                            return None;
                        }
                        names.push(*name);
                        frame.components.push(Component {
                            across,
                            down,
                            quantization: usize::from(*table),
                            dc_table: 0,
                            ac_table: 0,
                        });
                    }
                }
                // Any other kind of frame: progressive, lossless, arithmetic.
                0xc2..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => return None,
                0xc4 => frame.read_code_tables(content)?,
                0xdb => frame.read_quantization(content)?,
                0xdd => {
                    frame.restart_every =
                        usize::from(u16::from_be_bytes([*content.first()?, *content.get(1)?]))
                }
                0xee if content.starts_with(b"Adobe") => adobe_transform = content.get(11).copied(),
                0xda => {
                    frame.read_scan_header(content, &names)?;
                    frame.data_at = end;
                    break;
                }
                0xd9 => return None,
                _ => {}
            }
        }
        frame.colours = match (frame.components.len(), adobe_transform) {
            (1, _) => Colours::Grey,
            (3, Some(0)) => Colours::Rgb,
            (3, None) if names == *b"RGB" => Colours::Rgb,
            (3, _) => Colours::YCbCr,
            _ => return None,
        };
        let complete = frame.data_at > 0 && frame.width > 0 && frame.height > 0;
        let tables = frame.components.iter().all(|component| {
            frame.quantization[component.quantization].is_some()
                && frame.dc_tables[component.dc_table].is_some()
                && frame.ac_tables[component.ac_table].is_some()
        });
        (complete && tables).then_some(frame)
    }

    /// Tables of codes: one or more, each for the averages of blocks
    /// (class 0) or for the rest (class 1).
    fn read_code_tables(&mut self, mut content: &[u8]) -> Option<()> {
        while !content.is_empty() {
            let (which, counts) = (*content.first()?, content.get(1..17)?);
            let total: usize = counts.iter().map(|&count| usize::from(count)).sum();
            let symbols = content.get(17..17 + total)?;
            let (class, slot) = (which >> 4, usize::from(which & 15));
            let table = Table::new(counts, symbols)?;
            match class {
                0 => *self.dc_tables.get_mut(slot)? = Some(table),
                1 => *self.ac_tables.get_mut(slot)? = Some(table),
                _ => return None,
            }
            content = &content[17 + total..];
        }
        Some(())
    }

    /// Tables of multipliers: one or more, of one byte a number or two.
    fn read_quantization(&mut self, mut content: &[u8]) -> Option<()> {
        while !content.is_empty() {
            let which = *content.first()?;
            let (wide, slot) = (which >> 4 != 0, usize::from(which & 15));
            let mut table = [0u16; 64];
            let size = if wide { 128 } else { 64 };
            let numbers = content.get(1..1 + size)?;
            for (index, entry) in table.iter_mut().enumerate() {
                *entry = if wide {
                    u16::from_be_bytes([numbers[index * 2], numbers[index * 2 + 1]])
                } else {
                    u16::from(numbers[index])
                };
            }
            *self.quantization.get_mut(slot)? = Some(table);
            content = &content[1 + size..];
        }
        Some(())
    }

    /// The header of the scan: which tables of codes each component
    /// uses. All the components must be in this one scan, in order, and
    /// each block written whole.
    fn read_scan_header(&mut self, content: &[u8], names: &[u8]) -> Option<()> {
        let count = usize::from(*content.first()?);
        if count != self.components.len() || count == 0 {
            return None;
        }
        let entries = content.get(1..1 + count * 2)?;
        for ((component, name), [named, tables]) in
            self.components.iter_mut().zip(names).zip(entries.as_chunks::<2>().0)
        {
            if named != name || tables >> 4 > 3 || tables & 15 > 3 {
                return None;
            }
            component.dc_table = usize::from(tables >> 4);
            component.ac_table = usize::from(tables & 15);
        }
        // From the first coefficient to the last, at full precision.
        (content.get(1 + count * 2..)? == [0, 63, 0]).then_some(())
    }
}
