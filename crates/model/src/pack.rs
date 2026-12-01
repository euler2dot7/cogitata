//! A chapter as a compact run of bytes, and back.
//!
//! A [`Chapter`] in memory is many small allocations: a string and a
//! style for every run of text, a vector for every paragraph. That is
//! the right form to lay out and search, but a poor one to keep a whole
//! book in, which a backend reading a format that comes in one piece
//! (FB2) must. Packed, a chapter is about the size of its text; a
//! backend can compress that further and unpack a chapter when it is
//! asked for.
//!
//! The form is private to one run of the program - nothing packed is
//! written to disk - so it has no version and need not stay the same.

use crate::{
    Align, Baseline, Block, BlockStyle, Cell, Chapter, FontFamily, ImageRef, Inline, LinkId, LinkTarget,
    Paragraph, Target, TextRun, TextStyle,
};

/// The chapter as bytes.
pub fn pack(chapter: &Chapter) -> Vec<u8> {
    let mut out = Writer(Vec::with_capacity(4096));
    out.number(chapter.blocks.len());
    for block in &chapter.blocks {
        match block {
            Block::Rule => out.byte(0),
            Block::Paragraph(paragraph) => {
                out.byte(1);
                out.block_style(&paragraph.style);
                out.number(paragraph.inlines.len());
                for inline in &paragraph.inlines {
                    out.inline(inline);
                }
            }
        }
    }
    out.number(chapter.links.len());
    for link in &chapter.links {
        match link {
            LinkTarget::Internal(target) => {
                out.byte(0);
                out.number(target.chapter);
                out.optional_text(target.anchor.as_deref());
            }
            LinkTarget::External(url) => {
                out.byte(1);
                out.text(url);
            }
        }
    }
    out.0
}

/// The chapter packed by [`pack`]; `None` if the bytes are not one.
pub fn unpack(bytes: &[u8]) -> Option<Chapter> {
    let mut input = Reader { bytes, at: 0 };
    let blocks = (0..input.count()?)
        .map(|_| match input.byte()? {
            0 => Some(Block::Rule),
            1 => {
                let style = input.block_style()?;
                let inlines = (0..input.count()?).map(|_| input.inline()).collect::<Option<_>>()?;
                Some(Block::Paragraph(Paragraph { style, inlines }))
            }
            _ => None,
        })
        .collect::<Option<_>>()?;
    let links = (0..input.count()?)
        .map(|_| match input.byte()? {
            0 => {
                let chapter = input.number()?;
                let anchor = input.optional_text()?;
                Some(LinkTarget::Internal(Target { chapter, anchor }))
            }
            1 => Some(LinkTarget::External(input.text()?)),
            _ => None,
        })
        .collect::<Option<_>>()?;
    (input.at == bytes.len()).then_some(Chapter { blocks, links })
}

struct Writer(Vec<u8>);

impl Writer {
    fn byte(&mut self, byte: u8) {
        self.0.push(byte);
    }

    /// Seven bits at a time, the last byte without its high bit.
    fn number(&mut self, mut value: usize) {
        while value >= 0x80 {
            self.0.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.0.push(value as u8);
    }

    fn real(&mut self, value: f32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn text(&mut self, text: &str) {
        self.number(text.len());
        self.0.extend_from_slice(text.as_bytes());
    }

    fn optional_text(&mut self, text: Option<&str>) {
        match text {
            Some(text) => {
                self.byte(1);
                self.text(text);
            }
            None => self.byte(0),
        }
    }

    fn link(&mut self, link: Option<LinkId>) {
        self.number(link.map_or(0, |LinkId(id)| id as usize + 1));
    }

    fn block_style(&mut self, style: &BlockStyle) {
        let align = match style.align {
            Align::Left => 0,
            Align::Right => 1,
            Align::Center => 2,
            Align::Justify => 3,
        };
        let cell = style.cell;
        self.byte(
            align
                | u8::from(style.break_before) << 2
                | u8::from(style.keep_with_next) << 3
                | u8::from(cell.is_some()) << 4
                | u8::from(cell.is_some_and(|cell| cell.header)) << 5,
        );
        for value in
            [style.text_indent, style.margin_top, style.margin_bottom, style.margin_left, style.margin_right]
        {
            self.real(value);
        }
        if let Some(cell) = cell {
            for value in [cell.row, cell.column, cell.span] {
                self.number(usize::from(value));
            }
        }
    }

    fn inline(&mut self, inline: &Inline) {
        match inline {
            Inline::Text(run) => {
                self.byte(0);
                self.text(&run.text);
                self.text_style(&run.style);
                self.link(run.link);
            }
            Inline::Image(image) => {
                self.byte(1);
                self.text(&image.src);
                self.link(image.link);
            }
            Inline::Anchor(name) => {
                self.byte(2);
                self.text(name);
            }
            Inline::LineBreak => self.byte(3),
        }
    }

    fn text_style(&mut self, style: &TextStyle) {
        let family = match style.family {
            FontFamily::Serif => 0,
            FontFamily::Sans => 1,
            FontFamily::Mono => 2,
        };
        let baseline = match style.baseline {
            Baseline::Normal => 0,
            Baseline::Superscript => 1,
            Baseline::Subscript => 2,
        };
        let flags = u8::from(style.bold) | u8::from(style.italic) << 1 | u8::from(style.underline) << 2;
        self.byte(family | baseline << 2 | flags << 4);
        self.real(style.size);
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(byte)
    }

    fn number(&mut self) -> Option<usize> {
        let mut value = 0usize;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            value |= usize::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }

    /// A number of things to follow, each at least a byte long: no more
    /// than there are bytes left, whatever the data says.
    fn count(&mut self) -> Option<usize> {
        self.number().filter(|&count| count <= self.bytes.len() - self.at)
    }

    fn real(&mut self) -> Option<f32> {
        let bytes = self.bytes.get(self.at..self.at + 4)?;
        self.at += 4;
        Some(f32::from_le_bytes(bytes.try_into().ok()?))
    }

    fn text(&mut self) -> Option<String> {
        let length = self.number()?;
        let bytes = self.bytes.get(self.at..self.at.checked_add(length)?)?;
        self.at += length;
        String::from_utf8(bytes.to_vec()).ok()
    }

    fn optional_text(&mut self) -> Option<Option<String>> {
        match self.byte()? {
            0 => Some(None),
            1 => self.text().map(Some),
            _ => None,
        }
    }

    fn link(&mut self) -> Option<Option<LinkId>> {
        Some(self.number()?.checked_sub(1).map(|id| LinkId(id as u32)))
    }

    fn block_style(&mut self) -> Option<BlockStyle> {
        let flags = self.byte()?;
        let align = match flags & 3 {
            0 => Align::Left,
            1 => Align::Right,
            2 => Align::Center,
            _ => Align::Justify,
        };
        let mut style = BlockStyle {
            align,
            break_before: flags & 4 != 0,
            keep_with_next: flags & 8 != 0,
            text_indent: self.real()?,
            margin_top: self.real()?,
            margin_bottom: self.real()?,
            margin_left: self.real()?,
            margin_right: self.real()?,
            cell: None,
        };
        if flags & 16 != 0 {
            let mut number = || self.number().and_then(|value| u16::try_from(value).ok());
            let (row, column, span) = (number()?, number()?, number()?);
            style.cell = Some(Cell { row, column, span, header: flags & 32 != 0 });
        }
        Some(style)
    }

    fn inline(&mut self) -> Option<Inline> {
        Some(match self.byte()? {
            0 => {
                let text = self.text()?;
                let style = self.text_style()?;
                Inline::Text(TextRun { text, style, link: self.link()? })
            }
            1 => {
                let src = self.text()?.into();
                Inline::Image(ImageRef { src, link: self.link()? })
            }
            2 => Inline::Anchor(self.text()?.into()),
            3 => Inline::LineBreak,
            _ => return None,
        })
    }

    fn text_style(&mut self) -> Option<TextStyle> {
        let packed = self.byte()?;
        let family = match packed & 3 {
            0 => FontFamily::Serif,
            1 => FontFamily::Sans,
            2 => FontFamily::Mono,
            _ => return None,
        };
        let baseline = match packed >> 2 & 3 {
            0 => Baseline::Normal,
            1 => Baseline::Superscript,
            2 => Baseline::Subscript,
            _ => return None,
        };
        let flags = packed >> 4;
        Some(TextStyle {
            size: self.real()?,
            family,
            bold: flags & 1 != 0,
            italic: flags & 2 != 0,
            underline: flags & 4 != 0,
            baseline,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chapter() -> Chapter {
        let style = TextStyle {
            size: 1.25,
            family: FontFamily::Mono,
            bold: true,
            italic: false,
            underline: true,
            baseline: Baseline::Superscript,
        };
        let paragraph = Paragraph {
            style: BlockStyle {
                align: Align::Justify,
                text_indent: -1.5,
                margin_top: 0.5,
                margin_bottom: 2.0,
                margin_left: 3.0,
                margin_right: 0.25,
                break_before: true,
                keep_with_next: false,
                cell: Some(Cell { row: 300, column: 2, span: 3, header: true }),
            },
            inlines: vec![
                Inline::Anchor("n1".into()),
                Inline::Text(TextRun {
                    text: "Сноска «один»".into(), style, link: Some(LinkId(1))
                }),
                Inline::LineBreak,
                Inline::Image(ImageRef { src: "cover.jpg".into(), link: None }),
                Inline::Text(TextRun { text: "x".repeat(300), style: TextStyle::default(), link: None }),
            ],
        };
        Chapter {
            blocks: vec![Block::Paragraph(paragraph), Block::Rule, Block::Paragraph(Paragraph::default())],
            links: vec![
                LinkTarget::Internal(Target { chapter: 70_000, anchor: Some("n1".into()) }),
                LinkTarget::Internal(Target { chapter: 0, anchor: None }),
                LinkTarget::External("https://example.org/".into()),
            ],
        }
    }

    #[test]
    fn a_chapter_comes_back_as_it_was() {
        let chapter = chapter();
        let packed = pack(&chapter);
        assert_eq!(unpack(&packed), Some(chapter));
        assert_eq!(unpack(&pack(&Chapter::default())), Some(Chapter::default()));
    }

    #[test]
    fn damaged_bytes_are_refused() {
        let packed = pack(&chapter());
        for length in 0..packed.len() {
            assert_eq!(unpack(&packed[..length]), None, "cut at {length}");
        }
        let mut longer = packed.clone();
        longer.push(0);
        assert_eq!(unpack(&longer), None);
        assert_eq!(unpack(&[0xff; 12]), None);
    }
}
